package rows

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"runtime"
	"slices"
	"sync"
	"time"

	"github.com/xraph/fabriq/core/livequery"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func live() []Case {
	return []Case{
		{ID: "live/delay", Row: "Write until a live client sees it", Forms: Both, Most: 10_000, Open: liveDelay},
		{ID: "live/clients", Row: "10,000 live clients on one table", Forms: Both, Open: liveClients},
	}
}

// boardQuery is the live view of one board, in the order of its places.
func boardQuery(board string, limit int) livequery.LiveQuery {
	return livequery.LiveQuery{
		Entity: "card", Where: query.Where{query.Eq("board", board)},
		Sort: []livequery.SortKey{{Column: "position"}}, Limit: limit,
	}
}

// patience is how long a change may take to reach a live view.
var patience = 20 * time.Second

// awaitChange waits up to within for wait to report a change. When the first
// window expires it checks ctx and trouble, then waits one more window so a
// broken engine reports broke down and a late change reports too slow.
func awaitChange(ctx context.Context, within time.Duration, trouble func() error, wait func(time.Duration) bool) {
	start := time.Now()
	awaitChangeUntil(ctx, start.Add(within), start.Add(2*within), within, trouble, func(until time.Time) bool {
		return wait(time.Until(until))
	})
}

// awaitChangeUntil shares explicit first and second deadlines across waiters.
func awaitChangeUntil(ctx context.Context, first, second time.Time, within time.Duration, trouble func() error, wait func(time.Time) bool) {
	if wait(first) {
		return
	}
	check := func() {
		if ctx != nil && ctx.Err() != nil {
			must.Stop(must.Stopped, "the run was stopped")
		}
		if trouble != nil {
			if err := trouble(); err != nil {
				must.Stop(must.Broke, "the engine broke down while waiting for a change: %v", err)
			}
		}
	}
	check()
	if wait(second) {
		must.Stop(must.Slow, "a change arrived late: not within %v, arrived during the second %v wait", within, within)
	}
	check()
	must.Stop(must.Lost, "a change never arrived: no change arrived in %v (nor in a second %v wait)", within, within)
}

// hear waits for the next change of a live view.
func hear(deltas <-chan livequery.LiveDelta, within time.Duration) livequery.LiveDelta {
	return hearWith(context.Background(), nil, deltas, within)
}

// hearWith waits for the next change of a live view, checking ctx and trouble
// before reporting a change as lost.
func hearWith(ctx context.Context, trouble func() error, deltas <-chan livequery.LiveDelta, within time.Duration) livequery.LiveDelta {
	start := time.Now()
	return hearUntil(ctx, trouble, deltas, start.Add(within), start.Add(2*within), within)
}

// hearUntil waits for the next change of a live view using shared deadlines.
func hearUntil(ctx context.Context, trouble func() error, deltas <-chan livequery.LiveDelta, first, second time.Time, within time.Duration) livequery.LiveDelta {
	var d livequery.LiveDelta
	open := true
	awaitChangeUntil(ctx, first, second, within, trouble, func(until time.Time) bool {
		select {
		case d, open = <-deltas: // it's there already, and that counts even when the time is up
			return true
		default:
			select {
			case d, open = <-deltas:
				return true
			case <-time.After(time.Until(until)):
				return false
			}
		}
	})
	must.True(open, "fabriq closed the live view")
	return d
}

// heard is what fabriq said about a change: the version it made, and what the
// live view got.
type heard struct {
	version int64
	last    livequery.LiveDelta
}

// liveDelay changes a card on a board that somebody is looking at, and waits
// until they have the change.
func liveDelay(e *Env) Work {
	card := e.ownCard(0, 0)
	ctx, stop := context.WithCancel(e.in(card.Workspace))
	_, deltas, end, err := e.live(ctx, e.F, boardQuery(card.Board, data.CardsPerBoard))
	must.Do(err)
	was := e.below.card(card.ID) // before each half, from the table
	want, changes := was, int64(0)
	return Work{
		Rest: func() {
			e.caughtUp()
			now := e.below.card(card.ID)
			must.Right(now == want && now.Title != was.Title, "%s was changed from %+v to %+v and the table has %+v", card.ID, was, want, now)
			must.Right(now.Version == was.Version+changes, "%d changes made version %d out of %d", changes, now.Version, was.Version)
			was, changes = now, 0
		},
		Op: clocked(func(*measure.Call) changing {
			title := fmt.Sprintf("live %d", time.Now().UnixNano())
			return changing{word: title, command: patch(card, map[string]any{"title": title})}
		}, func(it changing) (got heard, err error) {
			r, err := e.F.Exec(ctx, it.command)
			answered(err)
			for got.version = r.Version; got.last.AggID != card.ID || got.last.Version < r.Version; {
				got.last = hearWith(ctx, e.checkEngine, deltas, patience)
			}
			return got, nil
		}, func(it changing, got heard) {
			// A call before may have broken down after its change was made. So
			// the version is counted in the end, when nothing has.
			want.Title, want.Version = it.word, got.version
			changes++
			checkChange(got.last, want)
		}),
		Close: func() { stop(); end() },
	}
}

// everybody wants every view to have heard of a change. A view that hasn't says
// why, and the worst of that counts. Silence is said first, because it's the one
// thing that mustn't get lost when another view broke down.
func everybody(never []error) {
	views := len(never)
	never = slices.DeleteFunc(never, func(err error) bool { return err == nil })
	if len(never) > 0 {
		says := never[0]
		for _, err := range slices.Backward(never) {
			if must.Has(err, must.Lost) {
				says = err
			}
		}
		must.Stop(must.Of(errors.Join(never...)), "%d of %d live views never got it, and one says: %w", len(never), views, says)
	}
}

// checkChange wants a change to have the whole card in it, as it is now.
func checkChange(d livequery.LiveDelta, want stack.Card) {
	var row stack.Card
	must.Do(json.Unmarshal(d.Row, &row))
	must.Right(d.AggID == want.ID && d.Version == want.Version && fingerprint(&row) == fingerprint(&want),
		"version %d of %s came as %+v, and it should be %+v", d.Version, d.AggID, row, want)
}

// heap is how much memory this program needs, without what it could give back.
func heap() float64 {
	runtime.GC()
	runtime.GC()
	var m runtime.MemStats
	runtime.ReadMemStats(&m)
	return float64(m.HeapAlloc + m.StackInuse)
}

// view wants a live view to begin with the first cards of its board, right in
// every column. The cards of a board are numbered in the order of their places.
func (b book) view(snap livequery.Snapshot, board int) {
	want := make([]string, data.Page)
	for i := range want {
		want[i] = data.CardID(board*data.CardsPerBoard + i)
	}
	cards := make([]*stack.Card, len(snap.Rows))
	for i, r := range snap.Rows {
		cards[i] = &stack.Card{}
		must.Do(json.Unmarshal(r.Raw, cards[i]))
	}
	b.list(cards, want)
}

// shown lists the IDs that a view starts with.
func shown(snap livequery.Snapshot) []string {
	var ids []string
	for _, r := range snap.Rows {
		ids = append(ids, r.AggID)
	}
	return ids
}

// liveClients opens many live views in one program, measures what they hold,
// and then changes one card to see that everybody who should hears of it.
// Each view shows the first 50 cards of one of the boards of workspace 0.
func liveClients(e *Env) Work {
	return Work{Once: func() map[string]float64 {
		f := e.open(stack.Want{})
		defer must.After(f.Close)
		ctx, stop := context.WithCancel(e.in(0))
		defer stop()
		before, boxes := heap(), e.E.Memory()
		channels := make([]<-chan livequery.LiveDelta, e.S.Watchers)
		ends := make([]func(), e.S.Watchers)
		snaps := make([]livequery.Snapshot, e.S.Watchers)
		start := time.Now()
		var opening sync.WaitGroup
		errs := make([]error, 32)
		for w := range errs {
			opening.Go(func() {
				errs[w] = must.Catch(func() {
					for i := w; i < len(channels); i += len(errs) {
						var err error
						snaps[i], channels[i], ends[i], err = e.live(ctx, f, boardQuery(data.BoardID(i%e.S.BigBoards), data.Page))
						must.Do(err)
					}
				})
			})
		}
		opening.Wait()
		must.Do(errors.Join(errs...))
		out := map[string]float64{"opening took ms": ms(time.Since(start)), "clients": float64(len(channels))}
		for i, snap := range snaps {
			e.Cards.view(snap, i%e.S.BigBoards)
		}
		snaps = nil // a client doesn't keep it
		out["bytes a client in fabriq"] = (heap() - before) / float64(len(channels))
		sum := func(m map[string]int64) (total float64) {
			for _, n := range m {
				total += float64(n)
			}
			return total
		}
		out["bytes a client in the containers"] = (sum(e.E.Memory()) - sum(boxes)) / float64(len(channels))

		// The first card of board 0 gets the lane it already has: a real
		// write that leaves the answers of the other rows alone.
		card := e.S.Card(0)
		start = time.Now()
		r := must.Get(f.Exec(ctx, patch(card, map[string]any{"lane": card.Lane})))
		var all []livequery.LiveDelta
		var never []error
		var troubleMu sync.Mutex
		var firstTrouble error
		check := func() error {
			troubleMu.Lock()
			defer troubleMu.Unlock()
			if firstTrouble == nil {
				if firstTrouble = f.Trouble(); firstTrouble == nil {
					firstTrouble = e.checkEngine()
				}
			}
			return firstTrouble
		}
		first, second := start.Add(patience), start.Add(2*patience)
		for i := 0; i < len(channels); i += e.S.BigBoards {
			// All of them wait together, so one that hears nothing takes no
			// time away from the others.
			never = append(never, must.Catch(func() {
				all = append(all, hearUntil(ctx, check, channels[i], first, second, patience))
			}))
		}
		out["until all on one board knew ms"] = ms(time.Since(start))
		want := *stored(card)
		want.Version = r.Version
		for _, d := range all {
			checkChange(d, want)
		}
		everybody(never)
		for _, end := range ends {
			end()
		}
		return out
	}, Rest: e.caughtUp}
}
