package rows

import (
	"context"
	"slices"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/core/fabriqtest"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// told is a vector search that gives the answers it's told to.
type told struct {
	query.VectorQuerier
	answer func(q query.VectorQuery) []query.VectorMatch
}

func (v told) Similar(_ context.Context, q query.VectorQuery, into any) error {
	*(into.(*[]query.VectorMatch)) = v.answer(q)
	return nil
}

// The goal is "2 times faster, and always the full count", and claim 3 is that
// no empty or reversed answer gets a number. vector/tuned looks only at the
// average share of the right IDs, in any order, and never at the site that the
// question filters by.
func TestReview2WrongVectorAnswersGetNumbers(t *testing.T) {
	size := data.Small
	size.Questions = data.Full.Questions // 40, as in a real run
	v := data.NewVectors()
	q := size.Ask(v)
	question := func(vq query.VectorQuery) int {
		return indexOf(v, len(q.Vectors), vq.Embedding)
	}
	hits := func(ids []string) []query.VectorMatch {
		out := []query.VectorMatch{}
		for _, id := range ids {
			out = append(out, query.VectorMatch{ID: id})
		}
		return out
	}
	other := func(site string) string { // a card of another site, so the filter was ignored
		for n := range size.BigCards() {
			if c := size.Card(n); c.Site != site {
				return c.ID
			}
		}
		return ""
	}
	for name, answer := range map[string]func(query.VectorQuery) []query.VectorMatch{
		"every answer farthest first": func(vq query.VectorQuery) []query.VectorMatch {
			ids := slices.Clone(q.Vectors[question(vq)].Want)
			slices.Reverse(ids)
			return hits(ids)
		},
		"two questions of 40 always empty": func(vq query.VectorQuery) []query.VectorMatch {
			if n := question(vq); n >= 2 {
				return hits(q.Vectors[n].Want)
			}
			return nil
		},
		"every third answer has a card of another site": func(vq query.VectorQuery) []query.VectorMatch {
			n := question(vq)
			ids := slices.Clone(q.Vectors[n].Want)
			if n%3 == 0 {
				ids[0] = other(q.Vectors[n].Site)
			}
			return hits(ids)
		},
		"every third answer has a card that doesn't exist": func(vq query.VectorQuery) []query.VectorMatch {
			n := question(vq)
			ids := slices.Clone(q.Vectors[n].Want)
			if n%3 == 0 {
				ids[0] = "nonsense"
			}
			return hits(ids)
		},
	} {
		reg := stack.Registry(false)
		e := still(t, nobodyElse)
		e.S, e.V, e.Q = size, v, q
		e.F.Fabriq = must.Get(fabriq.New(reg, fabriq.Ports{Store: fabriqtest.NewWorld(reg).Store, Relational: silentRows{}, Vector: told{answer: answer}}))
		row, _ := run(e, Case{ID: "vector/tuned/1", Most: 400, Open: func(e *Env) Work {
			w := e.vectorWork(e.F, accurate, nil)
			w.Close = nil
			return w
		}})
		t.Logf("%s: wrong=%q checks=%v, numbers=%d", name, row.Wrong, row.Checks, len(row.Middle))
		if row.Wrong == "" {
			t.Errorf("%s, and vector/tuned has a result", name)
		}
	}
}

func indexOf(v *data.Vectors, n int, vector []float32) int {
	for i := range n {
		if slices.Equal(v.Question(i), vector) {
			return i
		}
	}
	return -1
}

// "After each half of move, the tool looks into Postgres to see that ... the
// indexed columns aren't what they were before." This is what move() puts in
// its list when a card goes twice to the same place: the state before is always
// the highest place at the start, never where the card was.
func TestReview2TheCheckOfMoveCannotFail(t *testing.T) {
	const from = 1000
	made := steps{last: map[string]step{}}
	stands := state{Lane: "todo", Position: from + 1} // the card is there already
	made.add("c1", step{state{Position: from}, stands})
	err := must.Catch(func() { inTable(made.take(), map[string]state{"c1": stands}, movedPlace) })
	if err == nil {
		t.Error("the card is where it was, and the check of move says nothing")
	}
}

// The comment of move says "in another lane, at another place", and place()
// gives lane position%4. A client has 12,496 cards at the full size, which is
// a multiple of 4, so a card that comes around gets the lane it has.
func TestReview2MoveChangesTheLane(t *testing.T) {
	e := &Env{Ctx: t.Context(), S: data.Full}
	lanes, stays, again := map[string]string{}, 0, 0
	// Adapted: it takes the cards the way move() does now, and calls moved
	// instead of place.
	for n := range int64(11 * 2_000) { // the warm-up and five rounds
		id := e.othersCard(n).ID
		before, ok := lanes[id]
		if !ok {
			before = e.othersCard(n).Lane
		} else {
			again++
		}
		lane := moved(state{Lane: before}, 204_800, n).Lane
		if before == lane {
			stays++
		}
		lanes[id] = lane
	}
	t.Logf("%d of 22000 moves leave the card in its lane, %d of them are second moves", stays, again)
	if stays > 0 {
		t.Errorf("%d of 22000 moves don't change the lane", stays)
	}
}

// README, "New questions": "no round repeats what the warm-up asked".
func TestReview2RoundsRepeatWhatTheWarmUpAsked(t *testing.T) {
	e := &Env{Ctx: t.Context(), S: data.Full}
	var mu sync.Mutex
	seen, repeated, calls := map[string]bool{}, 0, 0
	// Adapted: the README says it of the cold rows only now, so this reads the
	// cards that a cold row reads. The other rows do repeat themselves.
	op := e.getCards(e.newCard, new(atomic.Int64), func(_ context.Context, id string, into *stack.Card) error {
		mu.Lock()
		defer mu.Unlock()
		calls++
		if seen[id] {
			repeated++
		}
		seen[id] = true
		*into = stack.Card{ID: id, Title: e.S.Card(numberOf(id)).Title}
		return nil
	})
	const half = 50_000 // 5,000 a second for 10 seconds, and four of these are all cards
	measure.Closed(t.Context(), 4, time.Minute, half, op)
	for name := range 3 {
		repeated, calls = 0, 0
		measure.Closed(t.Context(), 4, time.Minute, half, op)
		t.Logf("a cold row, half %d: %d of %d reads are of a card read before in this row", name+1, repeated, calls)
	}
	if repeated > 0 {
		t.Errorf("%d of %d reads repeat an earlier one", repeated, calls)
	}
	asked := map[int64]bool{}
	for n := range int64(2_000) { // list, vector, graph and others go around 40 questions
		asked[n%int64(e.S.Questions)] = true
	}
	t.Logf("2000 calls of list/1 ask %d questions", len(asked))
}

// measure.go: "a system that does less than 95% of the rate always has some
// [unsent]. Halves under 5 seconds are only for trying things out". But rows
// with a most number of calls have such halves at the full size.
func TestReview2ShortSteadyHalvesOfARealRun(t *testing.T) {
	e := still(t, nobodyElse)
	e.S = data.Full
	e.Plan.Length, e.Plan.Rounds = 10*time.Second, 1 // as in a real run
	i := slices.IndexFunc(All(), func(c Case) bool { return c.ID == "move/64" })
	c := All()[i]
	const rate = 2_000.0
	length := e.steadyLength(c.Most, rate)
	// A system that does 1,700 a second, whatever it's asked.
	var mu sync.Mutex
	free := time.Now()
	r := measure.Steady(t.Context(), 64, rate, length, func(*measure.Call) {
		mu.Lock()
		if now := time.Now(); free.Before(now.Add(-100 * time.Millisecond)) {
			free = now
		}
		free = free.Add(time.Second / 1_700)
		done := free
		mu.Unlock()
		time.Sleep(time.Until(done))
	})
	t.Logf("%s: a steady half of %v at the full size, %.0f a second offered, %.0f done (%.0f%%), %d unsent", c.ID, length, rate, r.PerSecond, 100*r.PerSecond/rate, r.Unsent)
	if length < 5*time.Second {
		t.Errorf("a half of a real run takes %v", length)
	}
	if r.PerSecond < 0.95*rate && r.Unsent == 0 {
		t.Errorf("%.0f%% of the rate, and nothing is unsent", 100*r.PerSecond/rate)
	}
}

// 380 of 400 right cards is 95%, which is enough. The shares are added up in
// the order of a map, so the sum is sometimes a hair less.
func TestReview2ExactlyEnough(t *testing.T) {
	refused := 0
	for range 200 {
		c := newTally()
		want := []string{"a", "b", "c", "d", "e", "f", "g", "h", "i", "j"}
		for q := range int64(40) {
			c.add(q, want[q%2:], want, 10) // nine of ten for every second question
		}
		if right, _ := c.found(); right < accurate {
			refused++
		}
	}
	if refused > 0 {
		t.Errorf("95%% of the right cards were found, and %d of 200 times that's under 95%%", refused)
	}
}
