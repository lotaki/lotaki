package measure

import (
	"runtime"
	"slices"
	"sync"
	"testing"
	"time"
)

// A call that starts late because the program with fabriq in it was busy must
// have that wait counted. Steady drops it whenever the client slept first. Here
// every operation notes how long after its planned start it was done.
func TestReviewLatenessAgainstThePlan(t *testing.T) {
	old := runtime.GOMAXPROCS(1)
	defer runtime.GOMAXPROCS(old)
	var mu sync.Mutex
	var real []time.Duration
	begin := time.Now()
	r := Steady(t.Context(), 20, 100, 200*time.Millisecond, func(c *Call) {
		if c.N%5 == 0 { // the only core is busy for 40 ms, four times
			for end := time.Now().Add(40 * time.Millisecond); time.Now().Before(end); {
			}
		}
		mu.Lock()
		defer mu.Unlock()
		real = append(real, time.Since(begin.Add(time.Duration(c.N)*10*time.Millisecond)))
	})
	slices.Sort(real)
	t.Logf("from the planned start: p50 %.0f us, max %.0f us. Steady says: p50 %.0f us, max %.0f us", At(real, 0.5), At(real, 1), r.P50, r.Max)
	if r.P50 < At(real, 0.5)/2 {
		t.Error("most of the waiting isn't counted")
	}
}

// README: "a rate it can't keep up with, and the row has no numbers at all".
func TestReviewARateItCannotKeepUpWith(t *testing.T) {
	r := Steady(t.Context(), 1, 200, 500*time.Millisecond, func(*Call) { time.Sleep(10 * time.Millisecond) })
	t.Logf("offered %.0f, managed %.0f, unsent %d", r.Offered, r.PerSecond, r.Unsent)
	if r.PerSecond < 0.9*r.Offered && r.Unsent == 0 && r.Failed == 0 {
		t.Error("it managed half of the rate and nothing says so")
	}
}
