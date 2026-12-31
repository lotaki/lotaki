package rows

import (
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/result"
)

// README: "p99.9 needs 10,000" calls, and 10,000 is the most for seen,
// live/delay and typing. Most rates are no round number, because they're 70% of
// what the warm-up did. A half that is long enough for all 10,000 sends how many?
func TestReview4TenThousandCallsAreTenThousand(t *testing.T) {
	e := &Env{Plan: Plan{Length: 100 * time.Second}}
	short, rate := 0, 0.0
	for i := range 1000 {
		r := e.longEnough(10_000, (137.31+float64(i)*0.7731)*0.7)
		if r < 100 {
			continue // the longest half there is has fewer calls at this rate
		}
		if due := measure.Due(r, e.steadyLength(10_000, r)); due < 10_000 {
			short, rate = short+1, r
		}
	}
	if short > 0 {
		t.Errorf("%d of 1000 rates send 9,999 calls, and then there's no p99.9 at any length, like %g", short, rate)
	}
	// The real thing, once, with a tenth of the calls, where p99 needs 1,000.
	e.Plan.Length = 10 * time.Second
	rate = 0
	for i := 0; rate == 0; i++ {
		r := 333.31 + float64(i)*0.7731
		if int64(r*e.steadyLength(1_000, r).Seconds()) < 1_000 {
			rate = r
		}
	}
	half := measure.Steady(t.Context(), 4, rate, e.steadyLength(1_000, rate), func(*measure.Call) {})
	row := result.Row{ID: "x"}.Sum([]result.Round{{Steady: &half}})
	_, there := row.Middle["steady p99 us"]
	if half.Calls != 1_000 || !there {
		t.Errorf("a row with 1,000 calls at most, at %g a second: %d calls, p99 there: %v", rate, half.Calls, there)
	}
}
