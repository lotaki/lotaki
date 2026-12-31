package rows

import (
	"context"
	"fmt"
	"os"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/xraph/fabriq/core/catalog"
	"github.com/xraph/fabriq/core/livequery"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// Some rows start this program again to do a job.
func TestMain(m *testing.M) {
	if Child() {
		return
	}
	os.Exit(m.Run())
}

// quick is Docker without the questions that take it two seconds each. They're
// about memory and cores, and nothing here is.
type quick struct{ box.Docker }

func (q quick) Do(a box.Ask) string {
	switch a.Do {
	case "memory":
		return "1MiB / 1GiB"
	case "usage":
		return "usage_usec 1"
	}
	return q.Docker.Do(a)
}

// real opens fabriq with the small size in a Postgres of its own. The names of
// its containers are those of the second set, which a run only has while it
// holds the same lock.
func real(t *testing.T) *Env {
	t.Helper()
	release := box.Hold("Test again when it's done")
	t.Cleanup(release)
	from := small()
	shape := stack.Shape{Form: stack.FormPostgres, Spare: true, Memory: 3_000, Cores: "0-7", Pool: 16}
	e := &Env{
		Ctx: context.Background(), S: from.S, V: from.V, Q: from.Q, Cards: from.Cards, E: stack.Find(quick{}, shape),
		Say:  func(format string, args ...any) { t.Logf(format, args...) },
		Plan: Plan{Size: "small", Shape: shape, Rounds: 1, Length: 100 * time.Millisecond, WarmUp: 100 * time.Millisecond, Share: 0.5, Others: 1e9, Try: true},
	}
	e.connect()
	e.E.Stop()
	t.Cleanup(e.E.Stop)
	e.E.Start(e.Ctx)
	e.E.Load(e.Ctx, e.S, e.Say)
	e.Reopen()
	t.Cleanup(func() { e.F.Close() })
	return e
}

// lie is a mistake that Postgres makes: a change of what is in its tables, or
// of every row on its way in.
type lie struct{ begin, end string }

// always changes every row that's written to a table.
func always(table, change string) lie {
	return lie{`CREATE FUNCTION lie() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN ` + change + `; RETURN NEW; END $$;
		CREATE TRIGGER lie BEFORE INSERT OR UPDATE ON ` + table + ` FOR EACH ROW EXECUTE FUNCTION lie()`, `DROP FUNCTION lie CASCADE`}
}

// The rows ask Postgres itself what is in its tables. Each of these questions
// has to notice when that isn't what was sent. So the real rows run here
// against a real Postgres that makes one mistake at a time.
func TestARealPostgresThatLies(t *testing.T) {
	if testing.Short() {
		t.Skip("it starts a container")
	}
	e := real(t)
	conn := must.Get(pgx.Connect(e.Ctx, e.E.Owner()))
	defer func() { _ = conn.Close(e.Ctx) }()
	sql := func(statements string) { must.Get(conn.Exec(e.Ctx, statements, pgx.QueryExecModeSimpleProtocol)) }
	t.Run("correct/access without an answer from Warden", func(t *testing.T) {
		// When Warden can't answer, nobody was refused and nothing was shown.
		sql(`ALTER TABLE warden_relations RENAME TO gone`)
		if row, _ := run(e, named(t, "correct/access")); row.Kind != must.Broke || !strings.Contains(row.Wrong, "warden_relations") {
			t.Errorf("without Warden's table: %q %q", row.Kind, row.Wrong)
		}
		sql(`ALTER TABLE gone RENAME TO warden_relations`)
	})
	t.Run("questions", func(t *testing.T) { questionsToPostgres(t, e, sql) })
	card := func(change string) lie {
		return always("bench_cards", `IF NEW.lane <> 'done' OR NEW.id <> '`+data.CardID(e.S.Cards()-1)+`' THEN `+change+`; END IF`)
	}
	comment := func(change string) lie { return always("bench_comments", change) }
	reading := func(change string) lie { return always("tag_readings", change) }
	big := ` WHERE tenant_id = '` + data.Tenant(0) + `'`
	bodies := lie{`UPDATE bench_cards SET body = body || 'x'` + big, `UPDATE bench_cards SET body = left(body, -1)` + big}
	shares := func(person string) lie {
		return lie{`UPDATE warden_relations SET subject_id = 'x' || subject_id WHERE subject_id = '` + person + `'`,
			`UPDATE warden_relations SET subject_id = '` + person + `' WHERE subject_id = 'x` + person + `'`}
	}
	few := e.S.SharedFew()
	hiddenIn := func(ids []string) string {
		return ids[slices.IndexFunc(ids, func(id string) bool { return !few[numberOf(id)] && e.S.Card(numberOf(id)).Site != data.OwnSite })]
	}
	share := func(id string) lie {
		return lie{`INSERT INTO warden_relations (id, tenant_id, object_type, object_id, relation, subject_type, subject_id)
			VALUES ('leak', '` + data.Tenant(0) + `', 'card', '` + id + `', 'viewer', 'user', '` + stack.Engineer + `')`, `DELETE FROM warden_relations WHERE id = 'leak'`}
	}
	readings := map[string]lie{
		"another value": reading(`NEW.value = NEW.value + 1`), "another quality": reading(`NEW.quality = 1`), "another sensor": reading(`NEW.tag_id = 'news0999'`),
		"another workspace": reading(`NEW.tenant_id = 'w0001'`), "a second later": reading(`NEW.time = NEW.time + interval '1 second'`),
		"a sensor that nobody has": reading(`IF NEW.tag_id = 'news0007' THEN NEW.tag_id = 'news0107'; NEW.value = NEW.value + 1000; END IF`),
		"one in a batch is lost":   reading(`IF NEW.value = 77 THEN RETURN NULL; END IF`),
	}
	for _, c := range []struct {
		id   string
		says string // of every lie, when it's the same
		lies map[string]lie
	}{
		{"sensors/timescaledb/1", "", readings},
		{"sensors/fabriq/1", "", readings},
		{"write/1", "", map[string]lie{
			"another card": comment(`NEW.card = 'c00000001'`), "another author": comment(`NEW.author = 'm00000001'`), "another kind of author": comment(`NEW.author = 'x' || substring(NEW.author from 2)`), "another text": comment(`NEW.body = 'x'`),
			"another time": comment(`NEW.at = 5`), "another version": comment(`NEW.version = 2`),
		}},
		{"move/1", "the table has", map[string]lie{
			"the lane": card(`NEW.lane = 'nowhere'`), "the place": card(`NEW.position = 1`), "the person": card(`NEW.assignee = 'x'`), "the site": card(`NEW.site = 'x'`),
			"the date": card(`NEW.due = 1`), "what it waits for": card(`NEW.blocked_by = 'x'`),
		}},
		{"seen", "the table has", map[string]lie{"the person": card(`NEW.assignee = 'x'`), "what it waits for": card(`NEW.blocked_by = 'x'`)}},
		{"live/delay", "", map[string]lie{"the title": card(`NEW.title = 'x'`), "the text": card(`NEW.body = 'x'`), "the version": card(`NEW.version = NEW.version + 1`)}},
		{"get/plain/1", "asked for", map[string]lie{"another text": bodies}},
		{"get/network/1", "asked for", map[string]lie{"another text": bodies}},
		{"access/get-role/1", "asked for", map[string]lie{"another text": bodies}},
		{"list/1", "", map[string]lie{"another text": bodies, "another name": {
			`UPDATE bench_members SET name = 'x' || name` + big, `UPDATE bench_members SET name = substring(name from 2)` + big,
		}}},
		{"board/1", "", map[string]lie{"another text": bodies, "another order": {
			`UPDATE bench_cards SET position = -position` + big, `UPDATE bench_cards SET position = -position` + big,
		}}},
		{"text/1", "", map[string]lie{"another text": bodies}},
		{"graph/2/1", "", map[string]lie{"another text": bodies}},
		{"graph/3/1", "", map[string]lie{"another text": bodies}},
		{"graph/sql/2/1", "", map[string]lie{"another text": bodies, "nobody waits": {
			`UPDATE bench_cards SET blocked_by = 'x' || blocked_by` + big, `UPDATE bench_cards SET blocked_by = substring(blocked_by from 2)` + big,
		}}},
		{"recall/by-hand/1", "", map[string]lie{"another text": bodies}},
		{"access/list-warden/1", "", map[string]lie{"another text": bodies, "the shares are gone": shares(stack.Engineer), "a share too many": share(hiddenIn(e.Q.All[0].Want))}},
		{"access/list-everything/1", "", map[string]lie{"another text": bodies}},
		{"access/many-shares-sql/1", "", map[string]lie{"another text": bodies, "the shares are gone": shares(stack.Many)}},
		{"access/folders/1", "", map[string]lie{
			"another name": {`UPDATE fabriq_fs_nodes SET name = name || 'x' WHERE node_type = 'file'`, `UPDATE fabriq_fs_nodes SET name = left(name, -1) WHERE node_type = 'file'`},
			"no grants":    {`UPDATE fabriq_fs_permissions SET permission = 'none'`, `UPDATE fabriq_fs_permissions SET permission = 'read'`},
		}},
		{"hours/1", "the average at", map[string]lie{"another value": {
			`UPDATE tag_readings SET value = value + 1 WHERE tag_id NOT LIKE 'new%'`, `UPDATE tag_readings SET value = value - 1 WHERE tag_id NOT LIKE 'new%'`,
		}}},
		{"near/1", "", map[string]lie{"another place": {
			`UPDATE fabriq_geometries SET geom = ST_Translate(geom, 3, 0)`, `UPDATE fabriq_geometries SET geom = ST_Translate(geom, -3, 0)`,
		}}},
		{"correct/two-people", "additions gave", map[string]lie{"a lost addition": card(`IF NEW.version % 10 = 0 THEN NEW.position = OLD.position; END IF`)}},
		{"correct/tenants", "SQL shows", map[string]lie{"no rules in Postgres": {`ALTER TABLE bench_cards DISABLE ROW LEVEL SECURITY`, `ALTER TABLE bench_cards ENABLE ROW LEVEL SECURITY`}}},
		{"correct/access", "", map[string]lie{
			"the first hidden card is shared": share(firstHidden(func(id string) bool { return few[numberOf(id)] || e.S.Card(numberOf(id)).Site == data.OwnSite })),
			"another one is shared":           share(hiddenIn(e.Q.Lists[0].Want)),
		}},
		{"correct/kill", "are there", map[string]lie{"a lost write": comment(`IF abs(hashtext(NEW.id)) % 4 = 0 THEN NEW.body = 'lost'; END IF`)}},
	} {
		t.Run(c.id, func(t *testing.T) {
			check := func(name string, right bool) {
				row, _ := finish(e, named(t, c.id))
				switch {
				case right && row.Wrong != "":
					t.Errorf("%s: %s: %s", c.id, name, row.Wrong)
				case !right && (row.Kind != must.Wrong || !strings.Contains(row.Wrong, c.says)):
					t.Errorf("%s: %s: %q %q", c.id, name, row.Kind, row.Wrong)
				}
			}
			check("no lie", true)
			for name, l := range c.lies {
				sql(l.begin)
				check(name, false)
				sql(l.end)
			}
		})
	}
}

// questionsToPostgres are the ones that no single row can show to be right.
func questionsToPostgres(t *testing.T, e *Env, sql func(string)) {
	is := func(what string, got, want any) {
		t.Helper()
		if got != want {
			t.Errorf("%s is %v, and it should be %v", what, got, want)
		}
	}
	add := func(id string, workspace, version int, body string) {
		sql(fmt.Sprintf(`INSERT INTO bench_comments (id, tenant_id, version, card, author, body, at) VALUES ('%s', '%s', %d, 'c', 'a', '%s', 7)`, id, data.Tenant(workspace), version, body))
	}
	event := func(id string) {
		sql(`INSERT INTO fabriq_outbox (id, tenant_id, aggregate, agg_id, version, type, published_at)
			SELECT 'event-' || id, tenant_id, 'comment', id, 1, 'comment.created', now() FROM bench_comments WHERE id = '` + id + `'`)
	}

	// Where the cards and the comments are.
	top := e.S.Card(data.CardsPerBoard - 1).Position
	is("the highest place", e.below.highest(), top)
	sql(`UPDATE bench_cards SET position = 77000000 WHERE id = 'c00000003'`)
	is("the highest place", e.below.highest(), int64(77000000))
	is("the place of that card", e.below.card("c00000003").Position, int64(77000000))
	is("the place of that card", e.below.states([]string{"c00000003", "c00000004"})["c00000003"].Position, int64(77000000))
	sql(fmt.Sprintf(`UPDATE bench_cards SET position = %d WHERE id = 'c00000003'`, e.S.Card(3).Position))
	is("a card that isn't there", e.below.card("c99999999"), stack.Card{})
	add("m1", 1, 1, "mark")
	add("m2", 2, 1, "mark")
	add("m3", 2, 1, "mark")
	add("m4", 3, 1, "another mark")
	rows, workspaces := e.below.marked("mark")
	is("the rows", rows, int64(3))
	is("their workspaces", workspaces, int64(2))
	is("the comments", len(e.below.comments([]string{"m1", "m4", "m5"})), 2)

	// What a program that was killed had written.
	survived := func(ids ...string) string { return fmt.Sprint(must.Catch(func() { e.survived(ids) })) }
	says := func(what, got, want string) {
		t.Helper()
		if !strings.Contains(got, want) {
			t.Errorf("%s: it says %q, and should say %q", what, got, want)
		}
	}
	for _, id := range []string{"k1", "k2"} {
		add(id, 1, 1, "kill")
		event(id)
	}
	is("what is wrong with all there", survived("k1", "k2"), "<nil>")
	says("one is gone", survived("k1", "k2", "k3"), "3 writes were acknowledged and 2 are there")
	sql(`INSERT INTO fabriq_outbox (id, tenant_id, aggregate, agg_id, version, type, published_at) VALUES ('twice', 'w0001', 'comment', 'k2', 2, 'comment.updated', now())`)
	says("an event is there twice", survived("k1", "k2"), "2 writes have 3 events")
	sql(`DELETE FROM fabriq_outbox WHERE id = 'twice'`)
	add("k4", 1, 1, "kill")
	says("nobody was told about a row", survived("k1", "k2"), "1 rows have no event")
	event("k4")
	sql(`UPDATE bench_comments SET version = 2 WHERE id = 'k2'`)
	says("a row was applied twice", survived("k1", "k2"), "2 writes were acknowledged and 1 are there")
	sql(`DELETE FROM bench_comments WHERE id ~ '^[km]'; DELETE FROM fabriq_outbox WHERE id LIKE 'event-%'`)

	// Readings: a batch, one of them twice, and one that isn't of the batch.
	is("the last batch", e.below.lastBatch(), int64(0))
	var values []string
	for _, p := range readings(3) {
		values = append(values, fmt.Sprintf(`('w0000', '%s', '%s', %f, 0)`, p.Key, p.At.UTC().Format(time.RFC3339), p.Value))
	}
	sql(`INSERT INTO tag_readings (tenant_id, tag_id, time, value, quality) VALUES ` + strings.Join(values, ", "))
	is("the last batch", e.below.lastBatch(), int64(3))
	is("the new readings", e.below.stored(), int64(batch))
	all, good := e.below.between(2, 3)
	is("the readings of the batch", all, int64(batch))
	is("the right ones", good, int64(batch))
	all, _ = e.below.between(3, 4)
	is("the readings of the next one", all, int64(0))
	sql(`INSERT INTO tag_readings SELECT * FROM tag_readings WHERE tag_id = 'news0007'`)
	all, good = e.below.between(0, 3)
	is("the readings with ten of them twice", all, int64(batch+10))
	is("the right ones", good, int64(batch))
	sql(`DELETE FROM tag_readings WHERE tag_id LIKE 'new%'`)

	// Whether a tenant has tables of its own.
	is("the tables of a schema that isn't there", e.tablesOf(catalog.Entry{Database: "bench", Schema: "nowhere"}), int64(0))
	if n := e.tablesOf(catalog.Entry{Database: "bench"}); n < 5 {
		t.Errorf("fabriq has %d tables", n)
	}

	// What the relay didn't get to yet is dropped, and nothing else is.
	e.F.Close()
	e.F = e.open(stack.Want{})
	must.Get(e.F.Exec(e.in(1), create(remark(e.S, 1, e.S.BoardsIn(1), 0, "late"))))
	waiting := func() int64 { return e.E.Count(e.Ctx, `SELECT count(*) FROM fabriq_outbox WHERE published_at IS NULL`) }
	is("the backlog", waiting(), int64(1))
	e.dropBacklog()
	is("the backlog", waiting(), int64(0))
	e.caughtUp()

	// A live view that isn't told who leaves it, or that it has to start again, is
	// wrong in the end.
	live := e.live
	is("what is wrong with live results", fmt.Sprint(must.Catch(func() { t.Log(liveResults(e)) })), "<nil>")
	e.live = func(ctx context.Context, f *stack.Fabric, q livequery.LiveQuery) (livequery.Snapshot, <-chan livequery.LiveDelta, func(), error) {
		snap, deltas, end, err := live(ctx, f, q)
		some := make(chan livequery.LiveDelta)
		go func() {
			defer close(some)
			for d := range deltas {
				if d.Op != livequery.OpLeave && d.Op != livequery.OpReset {
					select {
					case some <- d:
					case <-ctx.Done():
						return
					}
				}
			}
		}()
		return snap, some, end, err
	}
	says("a view that misses changes", fmt.Sprint(must.Catch(func() { liveResults(e) })), "differ from a fresh list")
	e.live = live
}
