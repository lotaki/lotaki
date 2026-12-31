package rows

import (
	"strings"
	"sync"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
)

// README: "A system that does less than 95% of the calls a second that it was
// sent has no result." This one does 10 a second. It's sent 16, for five
// seconds, and 64 clients can hold everything that it can't do.
func TestReview3HalfTheRateHasAResult(t *testing.T) {
	var one sync.Mutex
	serve := func(*measure.Call) {
		one.Lock()
		defer one.Unlock()
		time.Sleep(100 * time.Millisecond)
	}
	begin := time.Now()
	steady := measure.Steady(t.Context(), 64, 16, 5*time.Second, serve)
	took := time.Since(begin).Seconds()
	row := result.Row{}.Sum([]result.Round{{Closed: &measure.Round{Calls: 100, PerSecond: 10}, Steady: &steady}})
	t.Logf("%d calls in %.1f s are %.1f a second, and the row says %.1f of %.1f, slow: %v, %q",
		steady.Calls, took, float64(steady.Calls)/took, steady.PerSecond, steady.Offered, row.Kind == must.Slow, row.Wrong)
	if row.Kind != must.Slow {
		t.Errorf("it did %.0f%% of the rate and has a result", 100*float64(steady.Calls)/took/steady.Offered)
	}
}

// Is there any half that counts in which Offered finds something that Unsent
// doesn't? Adapted: it only printed, and now both have to be too slow.
func TestReview3WhichCheckOfTheRateWorks(t *testing.T) {
	for _, clients := range []int{1, 8} {
		var one sync.Mutex
		steady := measure.Steady(t.Context(), clients, 100, 5*time.Second, func(*measure.Call) {
			one.Lock()
			defer one.Unlock()
			time.Sleep(12 * time.Millisecond) // 80 a second or less
		})
		t.Logf("%d clients: %d unsent, %.1f a second of 100", clients, steady.Unsent, steady.PerSecond)
		if row := (result.Row{}).Sum([]result.Round{{Closed: &measure.Round{Calls: 100, PerSecond: 80}, Steady: &steady}}); row.Kind != must.Slow {
			t.Errorf("%d clients did 80 calls a second of 100, and the row says %q", clients, row.Kind)
		}
	}
}

// A machine that stops for a minute makes a call too slow. That's no answer at
// all, and report takes it for a wrong one that no later run makes right.
func TestReview3ASlowCallIsAWrongAnswerForGood(t *testing.T) {
	old := measure.Limit
	defer func() { measure.Limit = old }()
	measure.Limit = 200 * time.Millisecond
	e := still(t, nobodyElse)
	row, _ := run(e, Case{ID: "x", Open: func(*Env) Work {
		return Work{Op: func(*measure.Call) { time.Sleep(250 * time.Millisecond) }}
	}})
	if row.Wrong == "" || row.Kind != must.Slow {
		t.Errorf("%q is only slow, and the row says %q", row.Wrong, row.Kind)
	}
}

// A half in which the clock runs out before the card comes around: every card
// of a half once, in any size.
func TestReview3EveryCardOnceInAHalf(t *testing.T) {
	for _, s := range []data.Size{data.Small, data.Middle, data.Full} {
		e := &Env{S: s}
		most := min(mostMoves, int64(e.others()))
		for _, from := range []int64{0, most, 7 * most} {
			ids := map[int]bool{}
			for n := from; n < from+most; n++ {
				ids[e.othersCard(n).Number] = true
			}
			if int64(len(ids)) != most {
				t.Errorf("%s: %d cards for %d calls", s.Name, len(ids), most)
			}
		}
	}
}

// The likeness that a search gives is wrong for one card in every answer, by a
// little more than rounding, or there is none at all.
func TestReview3Likeness(t *testing.T) {
	e := small()
	j := e.judge()
	got := closest(e, 0, e.Q.Vectors[0].Site)[:10]
	got[3].Score = 0
	if err := must.Catch(func() { j.answer(0, got, true) }); err == nil || !strings.Contains(err.Error(), "is said to be") {
		t.Errorf("no likeness at all, and it says %v", err)
	}
}
