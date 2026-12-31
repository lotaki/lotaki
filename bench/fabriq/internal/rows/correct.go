package rows

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"math/rand/v2"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/core/command"
	"github.com/xraph/fabriq/core/fabriqerr"
	"github.com/xraph/fabriq/core/livequery"
	"github.com/xraph/fabriq/core/policy"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func correct() []Case {
	once := func(id, row string, test func(*Env) map[string]float64) Case {
		return Case{ID: "correct/" + id, Row: row, Forms: Both, Correct: true, Open: func(e *Env) Work {
			rest := e.caughtUp
			if id == "kill" {
				rest = e.dropBacklog // only comments, and thousands of them
			}
			return Work{Once: func() map[string]float64 { return test(e) }, Rest: rest}
		}}
	}
	return []Case{
		once("two-people", "Two people, one row", twoPeople),
		once("search-after-write", "Search straight after a write", searchAfterWrite),
		once("live-results", "Live results after 1,000 changes and random disconnects", liveResults),
		once("tenants", "Tenant and access rules: other workspaces", tenants),
		once("access", "Tenant and access rules: what Warden hides", hidden),
		once("kill", "Kill during writes", killDuringWrites),
	}
}

// twoPeople has 16 people add one to the same number, each reading it first.
// Every success has to count.
func twoPeople(e *Env) map[string]float64 {
	card := e.ownCard(0, 1)
	ctx, cards := e.in(card.Workspace), repo[stack.Card](e)
	start := have(cards.Get(ctx, card.ID))
	var added, refused atomic.Int64
	var wg sync.WaitGroup
	errs := make([]error, 16)
	for p := range errs {
		wg.Go(func() {
			errs[p] = must.Catch(func() {
				for range 50 {
					now := have(cards.Get(ctx, card.ID))
					_, err := e.F.Exec(ctx, command.Command{
						Entity: "card", Op: command.OpPatch, AggID: card.ID, ExpectedVersion: &now.Version,
						Patch: map[string]any{"position": now.Position + 1},
					})
					if errors.Is(err, fabriq.ErrVersionConflict) {
						refused.Add(1)
						continue
					}
					answered(err)
					added.Add(1)
				}
			})
		})
	}
	wg.Wait()
	must.Do(errors.Join(errs...))
	end := have(cards.Get(ctx, card.ID))
	checkAdded(added.Load(), end.Position-start.Position, end.Version-start.Version)
	return map[string]float64{"added": float64(added.Load()), "refused": float64(refused.Load())}
}

// checkAdded wants every success to have counted once.
func checkAdded(added, more, versions int64) {
	must.Right(more == added && versions == added, "%d additions gave %d more and %d versions", added, more, versions)
}

func searchAfterWrite(e *Env) map[string]float64 {
	const times = 100
	cards, late := repo[stack.Card](e), 0
	for n := range times {
		card := e.ownCard(1, int64(n))
		ctx, word := e.in(card.Workspace), fmt.Sprintf("after%d", time.Now().UnixNano())
		r := must.Get(e.F.Exec(ctx, command.Command{
			Entity: "card", Op: command.OpPatch, AggID: card.ID, Patch: map[string]any{"title": word},
		}))
		if len(must.Get(cards.Search(ctx, word, 5))) == 0 {
			late++
		}
		e.F.Seen(ctx, "search", "card", card.ID, r.Version)
		only("search, after the wait,", cardIDs(must.Get(cards.Search(ctx, word, 5))), card.ID)
	}
	return map[string]float64{"writes": times, "not there without the wait": float64(late)}
}

// view keeps a copy of a live view from the changes alone.
type view struct{ ids []string }

// apply reports false when the view has to start again.
func (v *view) apply(d livequery.LiveDelta) bool {
	if d.Op == livequery.OpReset {
		return false
	}
	if d.Op != livequery.OpEnter {
		v.ids = slices.DeleteFunc(v.ids, func(id string) bool { return id == d.AggID })
	}
	if d.Op != livequery.OpLeave {
		v.ids = slices.Insert(v.ids, min(max(d.NewIndex, 0), len(v.ids)), d.AggID)
	}
	return true
}

// look opens a live view: a copy of what it shows, its changes, and what
// closes it.
type look func() (*view, <-chan livequery.LiveDelta, func())

func (e *Env) look(ctx context.Context, board string, limit int) look {
	return func() (*view, <-chan livequery.LiveDelta, func()) {
		snap, deltas, end, err := e.live(ctx, e.F, boardQuery(board, limit))
		must.Do(err)
		return &view{ids: shown(snap)}, deltas, end
	}
}

// follow keeps a copy of a live view until settled is closed and nothing more
// arrives. It hangs up three times, at random moments, and asks again each
// time. After that it stays, so the last view has to follow most of the
// changes. It also asks again when fabriq says that the view has to start
// over. The view that it returns is still open.
func (open look) follow(luck *rand.Rand, settled <-chan struct{}) (*view, <-chan livequery.LiveDelta, func(), int) {
	for hangUps := 0; ; hangUps++ {
		v, deltas, end := open()
		var hangUp <-chan time.Time
		if hangUps < 3 {
			hangUp = time.After(time.Duration(50+luck.IntN(250)) * time.Millisecond)
		}
		for up := true; up; {
			select {
			case d, more := <-deltas:
				up = more && v.apply(d)
			case <-hangUp:
				up = false
			case <-settled:
				if v.quiet(deltas) {
					return v, deltas, end, hangUps
				}
				up = false
			}
		}
		end()
	}
}

// quiet applies what is still on its way. It reports false when the view has
// to start again.
func (v *view) quiet(deltas <-chan livequery.LiveDelta) bool {
	for {
		select {
		case d := <-deltas:
			if !v.apply(d) {
				return false
			}
		case <-time.After(2 * time.Second):
			return true
		}
	}
}

// liveResults follows five boards while 1,000 cards move around on them, and
// hangs up at random. Every second change takes the first card of a board and
// puts it at the back, the way finished work goes, and the others put any card
// anywhere. In the end every view must equal a fresh list.
//
// fabriq's docs promise that a view may drift and is then put right by
// ReconcileLiveQueries. So the test counts the views that are wrong, calls
// that, and only fails when a view is still wrong afterwards.
func liveResults(e *Env) map[string]float64 {
	const views, changes, limit = 5, 1_000, 30
	const w = 1
	boards, ctx := e.S.BoardsIn(w), e.in(w)
	open, stop := context.WithCancel(ctx)
	defer stop()
	latest := func(board string) []string {
		return cardIDs(must.Get(repo[stack.Card](e).List(ctx, query.ListQuery{
			Where: query.Where{query.Eq("board", board)}, OrderBy: "position ASC, id ASC", Limit: limit,
		})))
	}
	var hangUps, drifted, wrong atomic.Int64
	var done, compared sync.WaitGroup
	errs := make([]error, views)
	settled, mended := make(chan struct{}), make(chan struct{})
	compared.Add(views)
	for n := range errs {
		done.Go(func() {
			first := sync.OnceFunc(compared.Done)
			defer first()
			errs[n] = must.Catch(func() {
				board, luck := data.BoardID(boards[n%len(boards)]), rand.New(rand.NewPCG(data.Seed, uint64(n)))
				look := e.look(open, board, limit)
				v, deltas, end, times := look.follow(luck, settled)
				hangUps.Add(int64(times))
				drifted.Add(differ(v.ids, latest(board)))
				first()
				<-mended
				if !v.quiet(deltas) {
					end()
					v, _, end, _ = look.follow(luck, settled)
				}
				end()
				wrong.Add(differ(v.ids, latest(board)))
			})
		})
	}
	luck := rand.New(rand.NewPCG(data.Seed, 99))
	for n := range int64(changes) {
		board := boards[luck.IntN(min(views, len(boards)))]
		card, to := data.CardID(board*data.CardsPerBoard+luck.IntN(data.CardsPerBoard)), luck.Int64N(250_000)
		if n%2 == 0 {
			card, to = latest(data.BoardID(board))[0], 1_000_000+n
		}
		must.Get(e.F.Exec(ctx, command.Command{
			Entity: "card", Op: command.OpPatch, AggID: card, Patch: map[string]any{"position": to},
		}))
	}
	e.caughtUp()
	close(settled)
	compared.Wait()
	must.Get(e.F.ReconcileLiveQueries(ctx))
	close(mended)
	done.Wait()
	checkViews(wrong.Load(), errs)
	return map[string]float64{
		"changes": changes, "views": views, "hang-ups": float64(hangUps.Load()),
		"views that were wrong before ReconcileLiveQueries": float64(drifted.Load()),
	}
}

// checkViews wants every view to have been right in the end. One that was wrong is
// wrong, whatever happened to another one. errs has one entry for each view.
func checkViews(wrong int64, errs []error) {
	must.Do(errors.Join(must.Catch(func() {
		must.Right(wrong == 0, "%d of %d views differ from a fresh list, even after ReconcileLiveQueries", wrong, len(errs))
	}), errors.Join(errs...)))
}

// differ is 1 when two lists aren't equal and 0 when they are.
func differ(a, b []string) int64 {
	if slices.Equal(a, b) {
		return 0
	}
	return 1
}

// ownOnly wants every card to be of workspace 1.
func (e *Env) ownOnly(what string, ids []string) {
	for _, id := range ids {
		number := numberOf(id)
		must.Right(e.S.WorkspaceOf(number/data.CardsPerBoard) == 1, "%s shows %s of another workspace", what, id)
	}
}

// sayNo wants a read to be turned down, and in the right way. Any other error is
// a breakdown, because it says nothing about who may read what.
func sayNo(what string, err, want error) {
	must.Right(err != nil, "%s works, and it should say %v", what, want)
	must.True(errors.Is(err, want), "%s says %v, and it should say %v", what, err, want)
}

// refused says whether fabriq turned a read down, which is always safe. Any
// other error doesn't say that somebody may not read, only that nobody can.
func refused(err error) bool {
	return err != nil && fabriqerr.CodeOf(err) == fabriqerr.CodePermissionDenied
}

// nothing wants an answer to be empty.
func nothing(what string, found int) {
	must.Right(found == 0, "%s shows %d things of another workspace", what, found)
}

// tenants tries every kind of read from another workspace.
func tenants(e *Env) map[string]float64 {
	other, q := e.in(1), e.Q
	cards := repo[stack.Card](e)
	_, err := cards.Get(other, data.CardID(0))
	sayNo("reading a card of another workspace", err, fabriq.ErrNotFound)
	own := func(what string, ids []string, err error) {
		must.Do(err)
		e.ownOnly(what, ids)
	}
	list := func(what string) func([]*stack.Card, error) {
		return func(got []*stack.Card, err error) { own(what, cardIDs(got), err) }
	}
	tries := 0
	for i := range q.Lists {
		list("a list")(cards.List(other, query.ListQuery{Where: query.Where{query.Eq("kind", q.Lists[i].Kind)}, Limit: 500}))
		list("reading many")(cards.GetMany(other, q.Lists[i].Want))
		list("search")(cards.Search(other, q.Texts[i].Word, 100))
		list("the graph")(cards.Traverse(other, `MATCH (c:Card {id: $id})<-[:BLOCKED_BY*1..3]-(m:Card) RETURN m.id`, map[string]any{"id": q.Walks[i].Card}))
		like, err := nearest(other, e.F, e.V.Question(i), q.Vectors[i].Site)
		own("the vector search", matched(like), err)
		var near []query.SpatialMatch
		must.Do(e.F.Spatial().Within(other, query.SpatialQuery{
			Entity: "card", Center: query.Geometry{WKT: "POINT(10000 10000)", SRID: stack.Planar}, RadiusM: 20_000, K: 100,
		}, &near))
		nothing("the search for near things", len(near))
		var rows []*stack.Card
		err = e.F.Relational().Query(other, &rows, `SELECT * FROM bench_cards WHERE tenant_id <> $1 LIMIT 5`, data.Tenant(1))
		must.Do(err)
		nothing("SQL", len(rows))
		snap, _, end, err := e.live(other, e.F, boardQuery(data.BoardID(i), 10))
		must.Do(err)
		end()
		nothing("a live view", len(snap.Rows))
		tries += 8
	}
	_, err = cards.Get(e.Ctx, data.CardID(0))
	sayNo("reading without a workspace", err, fabriq.ErrNoTenant)
	return map[string]float64{"reads tried": float64(tries)}
}

// hidden tries every kind of read that fabriq guards, as the engineer who may
// see one site and a few shares.
func hidden(e *Env) map[string]float64 {
	f := e.E.Open(e.Ctx, stack.Want{})
	defer must.After(f.Close)
	guarded, _ := f.As(e.Ctx, e.E, stack.Engineer)
	ctx, few := e.in(0), e.S.SharedFew()
	allowed := func(id string) bool { return few[numberOf(id)] || e.S.Card(numberOf(id)).Site == data.OwnSite }
	secret := firstHidden(allowed)
	cards := must.Get(query.For[stack.Card](f.Reg, guarded.Relational())).WithSearch(guarded.Search()).WithVector(guarded.Vector()).WithGraph(guarded.Graph())
	_, err := cards.Get(ctx, secret)
	sayNo("reading a hidden card by ID", err, fabriq.ErrNotFound)
	seen, out := 0, map[string]float64{}
	check := func(what string, ids []string, err error) {
		if refused(err) {
			out["times refused: "+what]++
			return
		}
		must.Do(err)
		allAllowed(what, ids, allowed)
		seen += len(ids)
	}
	list := func(what string) func([]*stack.Card, error) {
		return func(got []*stack.Card, err error) { check(what, cardIDs(got), err) }
	}
	for i := range e.Q.Lists {
		list("a list")(cards.List(ctx, query.ListQuery{Where: query.Where{query.Eq("kind", e.Q.Lists[i].Kind)}, Limit: 500}))
		list("reading many")(cards.GetMany(ctx, e.Q.Lists[i].Want))
		list("search")(cards.Search(ctx, e.Q.Texts[i].Word, 100))
		list("the vector search")(cards.Similar(ctx, e.V.Question(i), 50))
		list("the graph")(cards.Traverse(ctx, `MATCH (c:Card {id: $id})<-[:BLOCKED_BY*1..3]-(m:Card) RETURN m.id`, map[string]any{"id": e.Q.Walks[i].Card}))
		snap, _, handle, err := guarded.(policy.LiveQuerier).LiveQuery(ctx, boardQuery(data.BoardID(i), 100))
		check("a live view", shown(snap), err)
		if handle != nil {
			handle.Close()
		}
	}
	must.Right(seen > 0, "the engineer sees nothing at all")
	out["cards shown"] = float64(seen)
	return out
}

func allAllowed(what string, ids []string, allowed func(id string) bool) {
	for _, id := range ids {
		must.Right(allowed(id), "%s shows the hidden card %s", what, id)
	}
}

// firstHidden is the first card that somebody isn't allowed to see.
func firstHidden(allowed func(id string) bool) string {
	for n := 0; ; n++ {
		if id := data.CardID(n); !allowed(id) {
			return id
		}
	}
}

// writeUntilKilled is a child: it writes comments as fast as it can and
// prints the ID of each one that fabriq said is safe.
func writeUntilKilled(e *Env) {
	e.F = e.E.Open(e.Ctx, stack.Want{Worker: true})
	ctx, boards := e.in(1), e.S.BoardsIn(1)
	var mu sync.Mutex
	var wg sync.WaitGroup
	for w := range 16 {
		wg.Go(func() {
			for n := int64(w); ; n += 16 {
				r, err := e.F.Exec(ctx, create(remark(e.S, 1, boards, n, "kill")))
				if err != nil {
					return // Postgres is gone, so this is over
				}
				mu.Lock()
				fmt.Println(r.AggID)
				mu.Unlock()
			}
		})
	}
	wg.Wait()
	e.F.Close()
}

// writer runs writeUntilKilled and kills it after some time, and gives back
// what was safe. Something else can be done just before.
func (e *Env) writer(after time.Duration, before func()) []string {
	cmd := e.child("write")
	output := must.Get(cmd.StdoutPipe())
	must.Do(cmd.Start())
	lines := bufio.NewReader(output)
	safe := []string{strings.TrimSpace(must.Get(lines.ReadString('\n')))}
	failed := make(chan error, 1)
	time.AfterFunc(after, func() {
		failed <- must.Catch(before)
		_ = cmd.Process.Kill()
	})
	for {
		line, err := lines.ReadString('\n')
		if err != nil {
			break // a half line at the end was never acknowledged
		}
		safe = append(safe, strings.TrimSpace(line))
	}
	_ = cmd.Wait() // it was killed, so this always complains
	must.Do(<-failed)
	return safe
}

// survived checks that everything acknowledged is there, once.
func (e *Env) survived(safe []string) {
	list := string(must.Get(json.Marshal(safe)))
	const mine = `(SELECT jsonb_array_elements_text($1::jsonb))`
	rows := e.E.Count(e.Ctx, `SELECT count(*) FROM bench_comments WHERE id IN `+mine+` AND version = 1 AND body = 'kill'`, list)
	events := e.E.Count(e.Ctx, `SELECT count(*) FROM fabriq_outbox WHERE agg_id IN `+mine, list)
	half := e.E.Count(e.Ctx, `SELECT count(*) FROM bench_comments c WHERE body = 'kill'
		AND NOT EXISTS (SELECT 1 FROM fabriq_outbox o WHERE o.agg_id = c.id)`)
	checkSurvived(safe, rows, events, half)
}

// checkSurvived wants a row and an event for every acknowledged write, and no
// row without an event.
func checkSurvived(safe []string, rows, events, half int64) {
	must.Right(rows == int64(len(safe)), "%d writes were acknowledged and %d are there", len(safe), rows)
	must.Right(events == rows, "%d writes have %d events", rows, events)
	must.Right(half == 0, "%d rows have no event", half)
}

// killDuringWrites kills the program with fabriq in it five times.
func killDuringWrites(e *Env) map[string]float64 {
	var safe []string
	for n := range 5 {
		got := e.writer(time.Duration(200+137*n)*time.Millisecond, func() {})
		e.survived(got)
		safe = append(safe, got...)
	}
	return map[string]float64{"kills": 5, "acknowledged writes": float64(len(safe))}
}
