package rows

import (
	"bytes"
	"context"
	"fmt"
	"sync"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// Every round starts again at key number 0, so a round reads exactly what the
// warm-up already put in the cache. The comment in getOp says the opposite.
func TestReviewRoundsReadNewKeys(t *testing.T) {
	e := &Env{Ctx: t.Context(), S: data.Full}
	var mu sync.Mutex
	seen := map[string]bool{}
	hits, calls := 0, 0
	op := e.getOp(func(_ context.Context, id string, into *stack.Card) error {
		mu.Lock()
		defer mu.Unlock()
		calls++
		if seen[id] {
			hits++
		}
		seen[id] = true
		var n int
		_, _ = fmt.Sscanf(id, "c%d", &n)
		*into = stack.Card{ID: id, Title: e.S.Card(n).Title}
		return nil
	})
	measure.Closed(t.Context(), 8, time.Minute, 20_000, op) // the warm-up
	hits, calls = 0, 0
	if r := measure.Closed(t.Context(), 8, time.Minute, 20_000, op); r.Failed > 0 {
		t.Fatal(r.FirstFail)
	}
	t.Logf("a cache that keeps everything it saw hits %d of %d reads of the first round", hits, calls)
	if share := float64(hits) / float64(calls); share > 0.2 { // 20,000 of 200,000 cards is a tenth
		t.Errorf("%.0f%% of the reads repeat what the warm-up read", 100*share)
	}
}

// "Update a row with 5 indexes" writes the same values to the same cards in
// every round, so from the second round on no index has anything to do.
func TestReviewSeenChangesTheIndexedColumns(t *testing.T) {
	e := &Env{Ctx: t.Context(), S: data.Full}
	// Adapted: it calls reindexed, which seen() uses, counts the calls the way
	// seen() does, across the rounds, and wants every indexed column to change.
	from := int64(data.CardsPerBoard)
	last := map[string]state{}
	same, next := 0, int64(0)
	for range 2 { // the warm-up and the first round, with the most calls that a round may have
		same = 0
		for range 500 {
			card := e.ownCard(0, 2*next)
			before, ok := last[card.ID]
			if !ok {
				before = state{card.Lane, card.Assignee, card.Site, card.BlockedBy, card.Position, card.Due}
			}
			last[card.ID] = e.reindexed(card, before, from, next)
			if changedAll(step{before, last[card.ID]}) != nil {
				same++
			}
			next++
		}
	}
	if same > 0 {
		t.Errorf("%d of 500 updates of the first round change no indexed column", same)
	}
}

// README: write/spread is "over 100 tenants, with 64 and 256 users".
func TestReviewSpreadIsOverAHundredTenants(t *testing.T) {
	for _, clients := range []int{64, 256} {
		// Adapted: it calls spread, which write() uses, for as many calls as a
		// second of the slowest of these rows has. The workspace doesn't depend
		// on the worker any more.
		used := map[int]int{}
		for n := range int64(10 * clients) {
			w, _ := spread(n, 100)
			used[w]++
		}
		if len(used) != 100 {
			t.Errorf("%d users write to %d tenants", clients, len(used))
		}
	}
}

// quiet is a Docker with one container that does nothing.
type quiet struct{}

func (quiet) Do(a box.Ask) string {
	if a.Do == "memory" {
		return "1MiB / 2MiB"
	}
	return "usage_usec 0"
}
func (quiet) Address(string, string) string { return "" }

func reviewEnv(t *testing.T) *Env {
	return &Env{
		Ctx: t.Context(), F: &stack.Fabric{}, S: data.Full, Say: func(string, ...any) {},
		E:    stack.Find(quiet{}, stack.Shape{Form: "pg", Memory: 100}),
		Plan: Plan{Rounds: 1, Length: 200 * time.Millisecond, WarmUp: 10 * time.Millisecond, Share: 0.5, Others: 3, Shape: stack.Shape{Form: "pg"}},
	}
}

// Other programs use 12 cores in both timed halves. The wait for the
// projections in between isn't timed, and it hides them.
func TestReviewNoiseWhileMeasuring(t *testing.T) {
	old := Figures
	defer func() { Figures = old }()
	var mu sync.Mutex
	busy, at, loud := 0.0, time.Now(), false
	tick := func(next bool) float64 {
		mu.Lock()
		defer mu.Unlock()
		if loud {
			busy += 12 * time.Since(at).Seconds()
		}
		at, loud = time.Now(), next
		return busy
	}
	Figures = box.Figures{"load": func() float64 { return 1 }, "busy": func() float64 { mu.Lock(); l := loud; mu.Unlock(); return tick(l) }}
	e := reviewEnv(t)
	var out bytes.Buffer
	row := e.measure(Case{ID: "x", Open: func(*Env) Work {
		return Work{
			Op:   func(*measure.Call) { tick(true); time.Sleep(time.Millisecond) },
			Rest: func() { tick(false); time.Sleep(3 * time.Second) },
		}
	}}, result.NewFile(&out, "x"))
	t.Logf("%s", out.String())
	if row.Noisy == 0 {
		t.Error("12 cores of others in every timed second, and the round isn't noisy")
	}
}

// The steady rate comes from the warm-up, so others who are busy just then
// change the load of all rounds. Nothing looks at them.
func TestReviewNoiseInTheWarmUp(t *testing.T) {
	old := Figures
	defer func() { Figures = old }()
	asked := 0
	Figures = box.Figures{"load": func() float64 { return 1 }, "busy": func() float64 { asked++; return 0 }}
	e := reviewEnv(t)
	first := -1
	e.measure(Case{ID: "x", Open: func(*Env) Work {
		return Work{Op: func(*measure.Call) { time.Sleep(time.Millisecond) }, Rest: func() {
			if first < 0 {
				first = asked
			}
		}}
	}}, result.NewFile(&bytes.Buffer{}, "x"))
	if first == 0 {
		t.Error("nobody asked how busy others were in the warm-up")
	}
}

// How many different questions a row asks, and how many have an empty answer.
func TestReviewQuestions(t *testing.T) {
	for _, s := range []data.Size{data.Small, data.Middle, data.Full} {
		s := s
		lists, own, empty, short := map[string]bool{}, map[string]bool{}, 0, 0
		var cards []data.Card
		for i := range s.BigCards() {
			cards = append(cards, s.Card(i))
		}
		for i := range s.Questions {
			site, kind := data.SiteName(data.Pick(i, 1, s.Sites)), data.Kinds[data.Pick(i, 2, len(data.Kinds))]
			lists[site+kind], own[kind] = true, true
			word, total := data.Word(s.Words/10+data.Pick(i, 3, s.Words/2)), 0
			for _, c := range cards {
				if c.Kind == kind && c.Has(word) {
					total++
				}
			}
			if total == 0 {
				empty++
			}
			if total < data.Hits {
				short++
			}
		}
		t.Logf("%s: %d questions, %d different lists, %d different lists for Warden, text: %d find nothing, %d find under 20",
			s.Name, s.Questions, len(lists), len(own), empty, short)
	}
}

// "Move a card": one client moves the same cards to the same places in every round.
func TestReviewMoveMoves(t *testing.T) {
	e := &Env{Ctx: t.Context(), S: data.Full}
	// Adapted: it calls moved, which move() uses, and takes the cards and counts
	// the calls the way move() does, across the rounds.
	last, same, next := map[string]state{}, 0, int64(0)
	for range 2 {
		same = 0
		for range 2_000 {
			card := e.othersCard(next)
			before, ok := last[card.ID]
			if !ok {
				before = state{Lane: card.Lane, Position: card.Position}
			}
			last[card.ID] = moved(before, data.CardsPerBoard*1024, next)
			if last[card.ID] == before {
				same++
			}
			next++
		}
	}
	if same > 0 {
		t.Errorf("%d of 2000 cards of the first round are already where they're moved to", same)
	}
}
