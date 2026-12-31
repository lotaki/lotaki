package stack

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"iter"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/xraph/fabriq/core/projection"
	"github.com/xraph/fabriq/domain"
	"github.com/xraph/fabriq/migrations"
	"github.com/xraph/grove"
	"github.com/xraph/grove/drivers/pgdriver"
	"github.com/xraph/warden/assignment"
	"github.com/xraph/warden/id"
	"github.com/xraph/warden/permission"
	"github.com/xraph/warden/policy"
	"github.com/xraph/warden/role"
	wardenpg "github.com/xraph/warden/store/postgres"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
)

// Say reports progress.
type Say func(format string, args ...any)

// People are who asks, in the rows about access.
const (
	Reader   = "reader"   // may read every card, through a role
	Engineer = "engineer" // the role, the shares and the condition together
	Many     = "many"     // no role, only a lot of shares
)

// run carries out statements one by one as the owner of the tables.
func (e *Engines) run(ctx context.Context, statements ...string) {
	conn := must.Get(pgx.Connect(ctx, e.Owner()))
	defer func() { _ = conn.Close(ctx) }()
	for _, s := range statements {
		must.Get(conn.Exec(ctx, s))
	}
}

// Count asks for one number as the owner of the tables.
func (e *Engines) Count(ctx context.Context, sql string, args ...any) (n int64) {
	conn := must.Get(pgx.Connect(ctx, e.Owner()))
	defer func() { _ = conn.Close(ctx) }()
	must.Do(conn.QueryRow(ctx, sql, args...).Scan(&n))
	return n
}

// Prepare makes the tables that fabriq and the task board need, and the role
// that fabriq logs in with. This is what the row "start" waits for.
func (e *Engines) Prepare(ctx context.Context) {
	orch, done, err := migrations.OpenOrchestrator(ctx, e.Owner())
	must.Do(err)
	must.Get(orch.Migrate(ctx))
	must.Do(done())
	e.run(ctx, domain.PagesDDL()...)
	e.run(ctx, tables()...)
	must.Do(migrations.EnsureAppRole(ctx, e.Owner(), "bench_app", password))
}

// extras makes the tables that only some rows need: Warden's, and the one for
// sensor readings. The role that fabriq logs in with may use them too.
func (e *Engines) extras(ctx context.Context) {
	warden, end := e.warden(ctx, e.Owner())
	must.Do(warden.Migrate(ctx))
	end()
	for _, s := range domain.DemoDDL() {
		if strings.Contains(s, "tag_readings") { // the only table of it that's used
			e.run(ctx, s)
		}
	}
	must.Do(migrations.EnsureAppRole(ctx, e.Owner(), "bench_app", password))
}

// warden opens Warden's store in the same Postgres.
func (e *Engines) warden(ctx context.Context, dsn string) (store *wardenpg.Store, done func()) {
	pg := pgdriver.New()
	must.Do(pg.Open(ctx, dsn))
	db := must.Get(grove.Open(pg))
	return wardenpg.New(db), func() { must.Do(db.Close()) }
}

// stream writes a table as CSV while it's being read.
func stream(t data.Table) io.Reader {
	r, w := io.Pipe()
	go func() { _ = w.CloseWithError(must.Catch(func() { data.WriteCSV(w, t, false) })) }()
	return r
}

// copyIn sends rows to Postgres in the form it takes them fastest.
func (e *Engines) copyIn(ctx context.Context, table string, t data.Table) {
	conn := must.Get(pgx.Connect(ctx, e.Owner()))
	defer func() { _ = conn.Close(ctx) }()
	sql := fmt.Sprintf(`COPY %s (%s) FROM STDIN WITH (FORMAT csv, NULL '\N')`, table, strings.Join(t.Columns, ", "))
	must.Get(conn.PgConn().CopyFrom(ctx, stream(t), sql))
}

// reshape turns the rows of a table into rows of another.
func reshape(t data.Table, columns []string, row func([]string) []string) data.Table {
	return data.Table{Name: t.Name, Columns: columns, Rows: func(yield func([]string) bool) {
		for r := range t.Rows {
			if !yield(row(r)) {
				return
			}
		}
	}}
}

// together runs jobs at the same time and stops when one fails.
func together(jobs ...func()) {
	errs := make([]error, len(jobs))
	var wg sync.WaitGroup
	for i, job := range jobs {
		wg.Go(func() { errs[i] = must.Catch(job) })
	}
	wg.Wait()
	for _, err := range errs {
		must.Do(err)
	}
}

// Planar is the map projection of the points: metres on a flat map. fabriq can
// only use its index for near things when the points are flat.
const Planar = 32631

// vectorRows makes every parts-th row of the vectors, starting at part.
func vectorRows(s data.Size, v *data.Vectors, part, parts int) data.Table {
	var rows iter.Seq[[]string] = func(yield func([]string) bool) {
		for c := part; c < s.BigCards(); c += parts {
			card := s.Card(c)
			meta := `{"site":"` + card.Site + `","kind":"` + card.Kind + `"}`
			if !yield([]string{data.Tenant(0), "card", card.ID, Literal(v.Of(c)), meta}) {
				return
			}
		}
	}
	return data.Table{Columns: []string{"tenant_id", "entity", "id", "embedding", "meta"}, Rows: rows}
}

// Literal writes a vector the way pgvector reads it.
func Literal(v []float32) string {
	out := []byte{'['}
	for i, f := range v {
		if i > 0 {
			out = append(out, ',')
		}
		out = strconv.AppendFloat(out, float64(f), 'g', -1, 32)
	}
	return string(append(out, ']'))
}

// Loaded says whether the containers are there and hold data of this size. It
// stops when they were started with other settings, because then the file with
// the results would describe containers that don't exist.
func (e *Engines) Loaded(ctx context.Context, s data.Size) bool {
	var size, specs string
	_ = must.Catch(func() {
		conn := must.Get(pgx.Connect(ctx, e.Owner()))
		defer func() { _ = conn.Close(ctx) }()
		must.Do(conn.QueryRow(ctx, `SELECT size, specs FROM bench_loaded`).Scan(&size, &specs))
	})
	return e.holds(s, size, specs)
}

// holds compares what was loaded, and into which containers, with what is
// wanted now.
func (e *Engines) holds(want data.Size, size, specs string) bool {
	if size != want.Name {
		return false
	}
	must.True(specs == e.specs(), "the containers that -keep left were started with other settings, like -memory, -cores or -pool, or their data was loaded by another version of fabriq. Use the same ones, or clean first")
	return true
}

// specs is all there is to know about the containers and who filled them, as
// text.
func (e *Engines) specs() string {
	return string(must.Get(json.Marshal(struct {
		Specs []box.Spec
		Pool  int
		Built string
	}{e.Specs, e.Shape.Pool, e.Shape.Built})))
}

// Load makes the tables and fills what the form needs.
func (e *Engines) Load(ctx context.Context, s data.Size, say Say) {
	say("making the tables")
	e.Prepare(ctx)
	e.extras(ctx)
	if e.Shape.Form == FormTotals {
		e.facts(ctx, s, say)
	} else {
		e.board(ctx, s, say)
	}
	e.run(ctx, `VACUUM ANALYZE`, `CHECKPOINT`, `CREATE TABLE bench_loaded (size TEXT, specs TEXT)`)
	e.run(ctx, `INSERT INTO bench_loaded VALUES ('`+s.Name+`', $specs$`+e.specs()+`$specs$)`)
}

// facts fills the table for totals, in Postgres and in ClickHouse. ClickHouse
// keeps its rows sorted, and this order is the one its docs advise: the
// columns that are filtered and grouped by.
func (e *Engines) facts(ctx context.Context, s data.Size, say Say) {
	e.ClickHouse(`CREATE TABLE bench_facts (id UInt64, grp UInt16, team UInt16, amount UInt32)
		ENGINE = MergeTree ORDER BY (team, grp)`, nil)
	const parts = 8
	for _, engine := range []string{"postgres", "clickhouse"} {
		say("copying the rows into %s", engine)
		var jobs []func()
		for p := range parts {
			jobs = append(jobs, func() {
				if engine == "postgres" {
					e.copyIn(ctx, "bench_facts", s.FactRows(p, parts))
					return
				}
				e.ClickHouse(`INSERT INTO bench_facts (id, grp, team, amount) FORMAT CSV`, stream(s.FactRows(p, parts)))
			})
		}
		together(jobs...)
	}
	e.ClickHouse(`OPTIMIZE TABLE bench_facts FINAL`, nil)
}

// board fills the task board. It writes straight to Postgres, because a million
// commands one by one would take hours, and builds the graph and the search
// index with fabriq's own rebuild, which is meant for exactly this.
func (e *Engines) board(ctx context.Context, s data.Size, say Say) {
	e.run(ctx, `DROP INDEX fabriq_embeddings_hnsw_idx`)

	say("copying the rows")
	tenant := data.Tenant(0)
	v := data.NewVectors()
	jobs := []func(){
		func() { e.copyIn(ctx, "bench_members", s.MemberRows()) },
		func() { e.copyIn(ctx, "bench_boards", s.BoardRows()) },
		func() { e.copyIn(ctx, "bench_cards", s.CardRows()) },
		func() { e.copyIn(ctx, "bench_comments", s.CommentRows()) },
		func() {
			e.copyIn(ctx, "tag_readings", reshape(s.Readings(), []string{"tenant_id", "tag_id", "time", "value"}, func(r []string) []string {
				return []string{tenant, r[0], unixTime(r[1]), r[2]}
			}))
		},
		func() {
			e.copyIn(ctx, "fabriq_geometries", reshape(s.Points(), []string{"tenant_id", "entity", "id", "geom", "srid", "meta"}, func(r []string) []string {
				where := fmt.Sprintf("SRID=%d;POINT(%s %s)", Planar, r[1], r[2])
				return []string{tenant, "card", r[0], where, strconv.Itoa(Planar), `{"kind":"` + r[3] + `"}`}
			}))
		},
		func() { e.folders(ctx, s) },
		func() { e.access(ctx, s) },
	}
	const parts = 4
	for part := range parts {
		jobs = append(jobs, func() { e.copyIn(ctx, "fabriq_embeddings", vectorRows(s, v, part, parts)) })
	}
	together(jobs...)

	say("making the indexes")
	together(
		func() { e.run(ctx, indexes[:4]...) },
		func() { e.run(ctx, indexes[4:8]...) },
		func() { e.run(ctx, `SET max_parallel_maintenance_workers = 6`, indexes[8]) },
	)
	e.run(ctx, `VACUUM ANALYZE`)

	say("building the graph and the search index")
	e.project(ctx, s)
}

func unixTime(seconds string) string {
	return time.Unix(must.Get(strconv.ParseInt(seconds, 10, 64)), 0).UTC().Format(time.RFC3339)
}

// folders puts the files in fabriq's own table for them, with one grant for
// each folder that is asked about.
func (e *Engines) folders(ctx context.Context, s data.Size) {
	columns := []string{"tenant_id", "version", "node_type", "id", "parent_id", "name"}
	as := func(kind string) func([]string) []string {
		return func(r []string) []string { return []string{data.Tenant(0), "1", kind, r[0], r[1], r[2]} }
	}
	e.copyIn(ctx, "fabriq_fs_nodes", reshape(s.FolderRows(), columns, as("folder")))
	e.copyIn(ctx, "fabriq_fs_nodes", reshape(s.FileRows(), columns, as("file")))
	e.run(ctx, `INSERT INTO fabriq_fs_permissions (id, tenant_id, version, node_id, principal_type, principal_id, permission)
		SELECT 'grant-' || id, tenant_id, 1, id, 'user', 'user-' || id, 'read' FROM fabriq_fs_nodes WHERE node_type = 'folder'`)
}

// access fills Warden: a role that may read every card, a role that may read
// the cards of one site, and the shares.
func (e *Engines) access(ctx context.Context, s data.Size) {
	store, done := e.warden(ctx, e.Owner())
	defer must.After(done)
	tenant := data.Tenant(0)
	give := func(slug, person string) id.RoleID {
		r := id.NewRoleID()
		must.Do(store.CreateRole(ctx, &role.Role{ID: r, TenantID: tenant, Name: slug, Slug: slug}))
		must.Do(store.CreateAssignment(ctx, &assignment.Assignment{
			ID: id.NewAssignmentID(), TenantID: tenant, RoleID: r, SubjectKind: "user", SubjectID: person,
		}))
		return r
	}
	give("site-engineer", Engineer)
	must.Do(store.CreatePolicy(ctx, &policy.Policy{
		ID: id.NewPolicyID(), TenantID: tenant, Name: "engineers-read-own-site", Effect: policy.EffectAllow, IsActive: true,
		Subjects: []policy.SubjectMatch{{Role: "site-engineer"}}, Actions: []string{"read"}, Resources: []string{"card"},
		Conditions: []policy.Condition{{
			ID: id.NewConditionID(), Field: "resource.site", Operator: policy.OpEquals, Value: data.OwnSite,
		}},
	}))
	reader := give("card-reader", Reader)
	must.Do(store.CreatePermission(ctx, &permission.Permission{
		ID: id.NewPermissionID(), TenantID: tenant, Name: "card:read", Resource: "card", Action: "read",
	}))
	must.Do(store.AttachPermission(ctx, tenant, reader, permission.Ref{Name: "card:read"}))

	person := map[string]string{"few": Engineer, "many": Many}
	columns := []string{"id", "tenant_id", "object_type", "object_id", "relation", "subject_type", "subject_id"}
	n := 0
	e.copyIn(ctx, "warden_relations", reshape(s.ShareRows(), columns, func(r []string) []string {
		n++
		return []string{fmt.Sprintf("share%09d", n), tenant, "card", r[0], "viewer", "user", person[r[1]]}
	}))
}

// project builds the graph and the search index of every workspace, the large
// one first because it takes the longest. Loading isn't timed and ends with a
// checkpoint, so nothing here has to wait for the disk.
func (e *Engines) project(ctx context.Context, s data.Size) {
	f := e.Open(ctx, Want{Settings: []string{"synchronous_commit=off"}})
	defer must.After(f.Close)
	graph := must.Get(f.Stores.GraphRebuilder(f.Reg))
	search := must.Get(f.Stores.SearchRebuilder(f.Reg))
	type job struct {
		of     *projection.Rebuilder
		tenant string
	}
	todo := make(chan job, 2*s.Workspaces)
	for w := range s.Workspaces {
		todo <- job{graph, data.Tenant(w)}
		todo <- job{search, data.Tenant(w)}
	}
	close(todo)
	together(slices.Repeat([]func(){func() {
		for j := range todo {
			_, _, err := j.of.Rebuild(ctx, j.tenant)
			must.Do(err)
		}
	}}, 8)...)
}
