package rows

import (
	"context"
	"fmt"
	"maps"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/xraph/fabriq/core/command"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func writes() []Case {
	const one, many = "Write one row, one user", "Write one row, 256 users"
	out := []Case{{ID: "write/1", Row: one, Forms: Both, Most: 50_000, Open: write(1)}}
	for _, n := range []int{64, 256} {
		out = append(
			out,
			Case{ID: fmt.Sprintf("write/one-tenant/%d", n), Row: many, Forms: Both, Clients: n, Most: 50_000, Open: write(1)},
			Case{ID: fmt.Sprintf("write/spread/%d", n), Row: many, Forms: Both, Clients: n, Most: 50_000, Open: write(100)},
		)
	}
	for _, n := range []int{1, 64} {
		out = append(out, Case{
			ID: fmt.Sprintf("move/%d", n), Row: "Move a card (storage-core-plan.md)", Forms: Both, Clients: n, Most: mostMoves, Open: move,
		})
	}
	return append(
		out,
		Case{ID: "seen", Row: "Update a row with 5 indexes, search and a vector, until all can be read", Forms: Both, Most: mostSeen, Open: seen},
		Case{ID: "behind", Row: "How far search and graph fall behind a burst of writes (extra)", Forms: Both, Open: behind},
	)
}

// Most calls in a half. After each half search and the graph have to catch up,
// which takes longer than the writing did. At 70% of what fabriq can do these
// still last five seconds and more, see longEnough.
const (
	mostMoves = 20_000
	mostSeen  = 10_000
)

// remark is comment n of a workspace: on another card each time, by one of its
// people after the other.
func remark(s data.Size, w int, boards []int, n int64, body string) stack.Comment {
	card := boards[n%int64(len(boards))]*data.CardsPerBoard + int(n%data.CardsPerBoard)
	return stack.Comment{
		Card: data.CardID(card), Author: data.MemberID(w, int(n%int64(s.MembersIn(w)))), Body: body, At: data.FirstDue + n,
	}
}

// create is the command that adds a comment.
func create(c stack.Comment) command.Command {
	return command.Command{Entity: "comment", Op: command.OpCreate, Payload: &c}
}

// dropBacklog forgets what the relay and the projections didn't get to yet,
// after a row that only adds comments. They work while the clock runs, as they
// always do, but comments are of no use to them, and waiting for them to step
// through so many would take most of the day. The row "behind" says how fast
// they are.
func (e *Env) dropBacklog() {
	e.F.Close()
	e.below.skip()
	e.F = e.open(stack.Want{Worker: true})
}

// spread says where comment n of a row goes when several workspaces take
// turns: the workspace, and how many it got before.
func spread(n int64, workspaces int) (w int, before int64) {
	return int(n % int64(workspaces)), n / int64(workspaces)
}

// writing is a comment on its way.
type writing struct {
	w       int
	row     stack.Comment
	command command.Command
}

// write adds comments, in one workspace or spread over many. fabriq answers
// after Postgres has flushed the row and its event to disk.
func write(tenants int) func(*Env) Work {
	return func(e *Env) Work {
		tenants := min(tenants, e.S.Workspaces)
		contexts, boards := make([]context.Context, tenants), make([][]int, tenants)
		for w := range contexts {
			contexts[w], boards[w] = e.in(w), e.S.BoardsIn(w)
		}
		mark := fmt.Sprintf("written %d", time.Now().UnixNano())
		var next, good atomic.Int64
		sent := noted[stack.Comment]{last: map[string]stack.Comment{}}
		return Work{
			Op: clocked(func(*measure.Call) writing {
				w, before := spread(next.Add(1)-1, tenants)
				row := remark(e.S, w, boards[w], before, mark)
				return writing{w, row, create(row)}
			}, func(it writing) (command.Result, error) {
				return e.F.Exec(contexts[it.w], it.command)
			}, func(it writing, r command.Result) {
				checkNew(r)
				good.Add(1)
				it.row.ID, it.row.TenantID, it.row.Version = r.AggID, data.Tenant(it.w), 1
				sent.add(r.AggID, it.row)
			}),
			Rest: func() {
				rows := sent.take()
				checkRemarks(rows, e.below.comments(slices.Collect(maps.Keys(rows))))
				e.dropBacklog()
			},
			Check: func() map[string]float64 {
				n, in := e.below.marked(mark)
				checkWritten(n, &good, in, tenants)
				return map[string]float64{"rows": float64(n), "workspaces written to": float64(in)}
			},
		}
	}
}

func checkNew(r command.Result) {
	must.Right(r.Version == 1 && r.AggID != "", "the new row has version %d", r.Version)
}

// checkRemarks compares every comment that was sent with the one in the table:
// the workspace, the card, the author, the text and the time.
func checkRemarks(sent, table map[string]stack.Comment) {
	for id, want := range sent {
		must.Right(table[id] == want, "%s was sent as %+v and the table has %+v", id, want, table[id])
	}
}

// checkWritten compares the rows in the table with the ones that fabriq said
// it wrote, and the workspaces they are in with the ones that were meant.
func checkWritten(n int64, good *atomic.Int64, in int64, workspaces int) {
	must.Right(n == good.Load(), "%d rows were written and %d are there", good.Load(), n)
	must.Right(in == min(int64(workspaces), n), "the rows are in %d workspaces instead of %d", in, workspaces)
}

// othersCard goes through all cards outside workspace 0 and only then repeats
// one. The questions keep their answers, nobody waits for anybody's row, and the
// next card is never on the same page.
func (e *Env) othersCard(n int64) data.Card {
	return e.S.Card(e.S.BigCards() + int(uint64(n)*7919%uint64(e.others())))
}

// others is how many cards there are outside workspace 0, without the last
// board, which is for caughtUp.
func (e *Env) others() int { return e.S.Cards() - e.S.BigCards() - data.CardsPerBoard }

// ownCard is a card outside workspace 0 that only this worker touches, so
// that the questions keep their answers and nobody waits for anybody's row.
func (e *Env) ownCard(worker int, n int64) data.Card {
	mine := e.others() / 64
	return e.S.Card(e.S.BigCards() + worker*mine + int(n%int64(mine)))
}

// state is what the five indexes of a card hold, apart from the board and the
// kind, which nothing here changes.
type state struct {
	Lane, Assignee, Site, BlockedBy string
	Position, Due                   int64
}

// step is a change of a card.
type step struct{ before, after state }

// noted keeps what clients wrote, by the ID of the row, until it's looked up in
// the table.
type noted[T any] struct {
	mu   sync.Mutex
	last map[string]T
}

// steps are changes of cards.
type steps = noted[step]

func (s *noted[T]) add(id string, change T) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.last[id] = change
}

// take gives what there is so far and starts again.
func (s *noted[T]) take() map[string]T {
	s.mu.Lock()
	defer s.mu.Unlock()
	last := s.last
	s.last = map[string]T{}
	return last
}

// inTable compares what a row wrote with what the table holds. changed says
// what has to be different from before. A card always has a lane, so a state
// without one didn't come from the table, and nothing can be compared with it.
func inTable(made map[string]step, table map[string]state, changed func(step) error) {
	for id, s := range made {
		must.True(s.before.Lane != "", "nobody looked up what %s was before it was changed: %+v", id, s.before)
		must.Right(table[id] == s.after, "%s was changed to %+v and the table has %+v", id, s.after, table[id])
		must.Do(changed(s))
	}
}

// changes follows the cards that a row changes in one half, each of them once.
// What a card was before comes from the table, read before the clock starts,
// and what it is after is compared with the table when the clock has stopped.
type changes struct {
	below  below
	pick   func(n int64) data.Card // the card of call n
	most   int64                   // calls in a half, which all get a card of their own
	from   int64                   // the highest position before the row, so no card is put where one is already
	next   atomic.Int64
	before map[string]state
	made   steps
}

func (e *Env) changes(pick func(n int64) data.Card, most int64) *changes {
	c := &changes{below: e.below, pick: pick, most: most, from: e.below.highest(), made: steps{last: map[string]step{}}}
	c.look()
	return c
}

// look reads the cards of the coming half from the table.
func (c *changes) look() {
	var ids []string
	for n := c.next.Load(); n < c.next.Load()+c.most; n++ {
		ids = append(ids, c.pick(n).ID)
	}
	c.before = c.below.states(ids)
}

// changing is a change on its way.
type changing struct {
	n       int64
	card    data.Card
	ctx     context.Context
	now, to state
	word    string // the new title, if it gets one
	vector  []float32
	command command.Command
}

// take gives the next call its number and its card, and what that is now.
func (c *changes) take() changing {
	n := c.next.Add(1) - 1
	card := c.pick(n)
	return changing{n: n, card: card, now: c.before[card.ID]}
}

// patch is the command that changes a card.
func patch(card data.Card, columns map[string]any) command.Command {
	return command.Command{Entity: "card", Op: command.OpPatch, AggID: card.ID, Patch: columns}
}

// check compares the changes of a half with the table, and then reads the cards
// of the next one.
func (c *changes) check(changed func(step) error) {
	made := c.made.take()
	inTable(made, c.below.states(slices.Collect(maps.Keys(made))), changed)
	c.look()
}

// moved is where call n of a row that moves cards puts one: in the lane after
// its own, behind all others. from is the highest position there was before.
func moved(now state, from, n int64) state {
	now.Lane, now.Position = after(data.Lanes, now.Lane), from+1+n
	return now
}

// movedPlace says no when a card is still in its lane or at its place.
func movedPlace(s step) error {
	if s.before.Lane == s.after.Lane || s.before.Position == s.after.Position {
		return must.Error(must.Wrong, "the card didn't change place: %+v and then %+v", s.before, s.after)
	}
	return nil
}

// move puts a card in another lane, at another place.
func move(e *Env) Work {
	contexts := make([]context.Context, e.S.Workspaces)
	for w := range contexts {
		contexts[w] = e.in(w)
	}
	most := min(mostMoves, int64(e.others()))
	cards := e.changes(e.othersCard, most)
	return Work{
		Most: most,
		Op: clocked(func(*measure.Call) changing {
			it := cards.take()
			it.ctx, it.to = contexts[it.card.Workspace], moved(it.now, cards.from, it.n)
			it.command = patch(it.card, map[string]any{"lane": it.to.Lane, "position": it.to.Position})
			return it
		}, func(it changing) (command.Result, error) {
			return e.F.Exec(it.ctx, it.command)
		}, func(it changing, r command.Result) {
			must.Right(r.Version > 1, "the moved card has version %d", r.Version)
			cards.made.add(it.card.ID, step{it.now, it.to})
		}),
		Rest: func() {
			e.caughtUp()
			cards.check(movedPlace)
		},
	}
}

// after is the next one in a list, and the first one after the last.
func after(list []string, now string) string { return list[(slices.Index(list, now)+1)%len(list)] }

// reindexed changes a card so that each of its five indexes has something to
// do: the place on the board, the person, the due date, which is in two of
// them, and the card it waits for.
func (e *Env) reindexed(card data.Card, now state, from, n int64) state {
	people := make([]string, e.S.MembersIn(card.Workspace))
	for m := range people {
		people[m] = data.MemberID(card.Workspace, m)
	}
	var others []string
	first := card.Number - card.Number%data.CardsPerBoard
	for c := first; c < first+data.CardsPerBoard; c++ {
		if c != card.Number {
			others = append(others, data.CardID(c))
		}
	}
	to := moved(now, from, n)
	to.Due, to.Assignee, to.BlockedBy = now.Due+1, after(people, now.Assignee), after(others, now.BlockedBy)
	return to
}

// changedAll says no when one of the five indexes had nothing to do.
func changedAll(s step) error {
	for column, same := range map[string]bool{
		"position": s.before.Position == s.after.Position, "assignee": s.before.Assignee == s.after.Assignee,
		"due": s.before.Due == s.after.Due, "blocked_by": s.before.BlockedBy == s.after.BlockedBy,
	} {
		if same {
			return must.Error(must.Wrong, "%s didn't change, so its index had nothing to do: %+v", column, s.after)
		}
	}
	return nil
}

// seen changes a card in a way that touches all five indexes, the search index
// and the vector, and waits until all of them can be read. The vector is
// written on its own, since fabriq's commands don't carry one. The change goes
// to the graph too. That is checked, but the row doesn't name it, so waiting
// for it isn't in the time.
func seen(e *Env) Work {
	cards := repo[stack.Card](e)
	most := min(mostSeen, int64(e.others()))
	changed := e.changes(e.othersCard, most)
	return Work{Most: most, Op: clocked(func(*measure.Call) changing {
		it := changed.take()
		it.to = e.reindexed(it.card, it.now, changed.from, it.n)
		it.ctx, it.word, it.vector = e.in(it.card.Workspace), fmt.Sprintf("seen%d", time.Now().UnixNano()), e.V.Question(int(it.to.Position))
		it.command = patch(it.card, map[string]any{
			"title": it.word, "lane": it.to.Lane, "position": it.to.Position, "assignee": it.to.Assignee,
			"site": it.to.Site, "due": it.to.Due, "blocked_by": it.to.BlockedBy,
		})
		return it
	}, func(it changing) (command.Result, error) {
		id := it.card.ID
		r, err := e.F.Exec(it.ctx, it.command)
		answered(err)
		must.Do(e.F.Vector().Upsert(it.ctx, "card", id, it.vector, map[string]any{"site": it.card.Site, "kind": it.card.Kind}))
		e.F.Seen(it.ctx, "search", "card", id, r.Version)
		return r, nil
	}, func(it changing, r command.Result) {
		id := it.card.ID
		changed.made.add(id, step{it.now, it.to})
		found := must.Get(cards.Search(it.ctx, it.word, 5))
		only("search", cardIDs(found), id)
		must.Right(found[0].Title == it.word, "%s should be called %q and is called %q", id, it.word, found[0].Title)
		e.F.Seen(it.ctx, "graph", "card", id, r.Version)
		waits := cardIDs(must.Get(cards.Traverse(it.ctx, `MATCH (c:Card {id: $id})<-[:BLOCKED_BY]-(m:Card) RETURN m.id`, map[string]any{"id": it.to.BlockedBy})))
		must.Right(slices.Contains(waits, id), "the graph has %v", waits)
		var like []query.VectorMatch
		must.Do(e.F.Vector().Similar(it.ctx, query.VectorQuery{Entity: "card", Embedding: it.vector, K: 1}, &like))
		only("the vector search", matched(like), id)
	}), Rest: func() { changed.check(changedAll) }}
}

// only stops when an answer isn't exactly one thing.
func only(what string, got []string, want string) {
	must.Right(slices.Equal(got, []string{want}), "%s finds %v and should find %s", what, got, want)
}

// matched lists the IDs that a vector search found.
func matched(hits []query.VectorMatch) []string {
	ids := make([]string, len(hits))
	for i, h := range hits {
		ids[i] = h.ID
	}
	return ids
}

// behind writes a burst and then waits for search and the graph.
func behind(e *Env) Work {
	moves := move(e)
	burst := min(2_000, moves.Most)
	return Work{Rest: moves.Rest, Once: func() map[string]float64 {
		round := measure.Closed(e.Ctx, 64, time.Hour, burst, moves.Op)
		if round.Failed > 0 {
			must.Stop(round.Kind, "%d writes failed, the first with: %s", round.Failed, round.FirstFail)
		}
		start := time.Now()
		e.caughtUp()
		after := time.Since(start)
		return map[string]float64{
			"writes": float64(burst), "writing took ms": round.Seconds * 1000, "catching up took ms": ms(after),
			"changes applied per second": float64(burst) / (round.Seconds + after.Seconds()),
		}
	}}
}
