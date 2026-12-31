package rows

import (
	"context"
	"encoding/json"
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
		{ID: "live/delay", Row: "Write until a live client sees it", Forms: Both, Most: 5_000, Open: liveDelay},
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

// hear waits for the next change of a live view.
func hear(deltas <-chan livequery.LiveDelta, within time.Duration) livequery.LiveDelta {
	var d livequery.LiveDelta
	open := true
	select {
	case d, open = <-deltas:
	case <-time.After(within):
		must.True(false, "no change arrived in %v", within)
	}
	must.True(open, "fabriq closed the live view")
	return d
}

// liveDelay changes a card on a board that somebody is looking at, and waits
// until they have the change.
func liveDelay(e *Env) Work {
	card := e.ownCard(0, 0)
	ctx, stop := context.WithCancel(e.in(card.Workspace))
	_, deltas, end, err := e.live(ctx, e.F, boardQuery(card.Board, data.CardsPerBoard))
	must.Do(err)
	was := e.below.card(card.ID) // before each half, from the table
	want := was
	return Work{
		Rest: func() {
			e.caughtUp()
			now := e.below.card(card.ID)
			must.True(now == want && now.Title != was.Title, "%s was changed from %+v to %+v and the table has %+v", card.ID, was, want, now)
			was = now
		},
		Op: clocked(func(*measure.Call) changing {
			title := fmt.Sprintf("live %d", time.Now().UnixNano())
			return changing{word: title, command: patch(card, map[string]any{"title": title})}
		}, func(it changing) (last livequery.LiveDelta, err error) {
			r, err := e.F.Exec(ctx, it.command)
			must.Do(err)
			for last.AggID != card.ID || last.Version < r.Version {
				last = hear(deltas, 20*time.Second)
			}
			return last, nil
		}, func(it changing, last livequery.LiveDelta) {
			want.Title, want.Version = it.word, want.Version+1
			checkChange(last, want)
		}),
		Close: func() { end(); stop() },
	}
}

// checkChange wants a change to have the whole card in it, as it is now.
func checkChange(d livequery.LiveDelta, want stack.Card) {
	var row stack.Card
	must.Do(json.Unmarshal(d.Row, &row))
	must.True(d.AggID == want.ID && d.Version == want.Version && fingerprint(&row) == fingerprint(&want),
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
		defer f.Close()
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
		must.Do(slices.MaxFunc(errs, func(a, b error) int { return len(fmt.Sprint(a)) - len(fmt.Sprint(b)) }))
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
		var heard []livequery.LiveDelta
		for i := 0; i < len(channels); i += e.S.BigBoards {
			heard = append(heard, hear(channels[i], 30*time.Second))
		}
		out["until all on one board knew ms"] = ms(time.Since(start))
		want := *stored(card)
		want.Version = r.Version
		for _, d := range heard {
			checkChange(d, want)
		}
		for _, end := range ends {
			end()
		}
		return out
	}, Rest: e.caughtUp}
}
