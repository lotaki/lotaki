package measure

import (
	"context"
	"math"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/must"
)

func TestClosedCountsAndNumbers(t *testing.T) {
	var mu sync.Mutex
	var seen []int64
	workers := map[int]bool{}
	r := Closed(t.Context(), 4, time.Minute, 100, func(c *Call) {
		mu.Lock()
		defer mu.Unlock()
		seen = append(seen, c.N)
		workers[c.Worker] = true
	})
	slices.Sort(seen)
	for i, n := range seen {
		if int64(i) != n {
			t.Fatalf("call %d has number %d", i, n)
		}
	}
	if r.Mode != "closed" || r.Clients != 4 || r.Calls != 100 || len(seen) != 100 || r.Failed != 0 || r.PerSecond <= 0 {
		t.Errorf("got %+v with %d calls", r, len(seen))
	}
}

func TestClosedStopsInTimeOrWhenTold(t *testing.T) {
	begin := time.Now()
	r := Closed(t.Context(), 2, 50*time.Millisecond, 0, func(*Call) { time.Sleep(time.Millisecond) })
	if r.Calls == 0 || time.Since(begin) > 5*time.Second {
		t.Errorf("got %+v after %v", r, time.Since(begin))
	}
	ctx, stop := context.WithCancel(t.Context())
	stop()
	if r := Closed(ctx, 2, time.Minute, 0, func(*Call) {}); r.Calls != 0 || r.P50 != 0 {
		t.Errorf("a stopped round made calls: %+v", r)
	}
}

func TestOnlyWhatIsBetweenStartAndStopCounts(t *testing.T) {
	r := Closed(t.Context(), 1, time.Minute, 5, func(c *Call) {
		time.Sleep(30 * time.Millisecond) // preparing
		c.Start()
		c.Stop()
		time.Sleep(30 * time.Millisecond) // checking
	})
	if r.Max >= 30_000 {
		t.Errorf("preparing or checking was counted: %+v", r)
	}
}

func TestFailuresAreCountedAndNotTimed(t *testing.T) {
	r := Closed(t.Context(), 1, time.Minute, 10, func(c *Call) { must.True(c.N%2 == 0, "call %d is wrong", c.N) })
	if r.Calls != 5 || r.Failed != 5 || r.FirstFail != "measure_test.go:62: call 1 is wrong" {
		t.Errorf("got %+v", r)
	}
	r = Steady(t.Context(), 1, 1000, 10*time.Millisecond, func(*Call) { must.True(false, "no") })
	if r.Calls != 0 || r.Failed != 10 {
		t.Errorf("got %+v", r)
	}
}

func TestSteadyCountsWaiting(t *testing.T) {
	// One client, 100 calls a second, and the first takes 200 ms. The calls
	// that were due meanwhile start late, and that has to show.
	r := Steady(t.Context(), 1, 100, 300*time.Millisecond, func(c *Call) {
		if c.N == 0 {
			time.Sleep(200 * time.Millisecond)
		}
	})
	if r.Mode != "steady" || r.Calls != 30 || r.Offered != 100 || r.Unsent != 0 {
		t.Errorf("got %+v", r)
	}
	if r.P50 < 20_000 || r.Max < 190_000 {
		t.Errorf("the wait doesn't show: %+v", r)
	}
	if r.Seconds < 0.28 {
		t.Errorf("the calls came too early: %+v", r)
	}
}

// Every field of a round has its own percentile, and closed and steady rounds
// say what they are.
func TestARoundHoldsTheRightPercentiles(t *testing.T) {
	var all tally
	for i := 10_000; i > 0; i-- { // not in order
		all.took = append(all.took, time.Duration(i)*time.Microsecond)
	}
	all.fail("first")
	all.fail("second")
	want := Round{
		Mode: "steady", Clients: 3, Calls: 10_000, Failed: 2, FirstFail: "first", Seconds: 2, PerSecond: 5_000,
		P50: 5_000, P90: 9_000, P99: 9_900, P999: 9_990, Max: 10_000,
	}
	if got := all.round("steady", 3, 2*time.Second); got != want {
		t.Errorf("got  %+v\nwant %+v", got, want)
	}
}

// That a client which slept has its lateness counted is what
// TestReviewLatenessAgainstThePlan shows. This is the part that's the timer's.
func TestIdleMeasuresTheTimer(t *testing.T) {
	idle := Idle(t.Context(), 100*time.Millisecond)
	if idle.Mode != "steady" || idle.Offered != 500 || idle.Calls+int(idle.Unsent) != 50 || idle.P50 <= 0 {
		t.Errorf("the idle program gives %+v", idle)
	}
}

func TestACallThatTakesTooLong(t *testing.T) {
	if Limit != time.Minute {
		t.Errorf("a call may take %v, and the README says a minute", Limit)
	}
	old := Limit
	defer func() { Limit = old }()
	Limit = 40 * time.Millisecond
	r := Closed(t.Context(), 1, time.Minute, 2, func(c *Call) {
		if c.N == 0 {
			time.Sleep(50 * time.Millisecond)
		}
	})
	if r.Calls != 1 || r.Failed != 1 || !strings.Contains(r.FirstFail, "and 40ms is the limit") {
		t.Errorf("a slow call gave %+v", r)
	}
	// One of these never comes back. The half ends all the same, without a
	// number, and what the lost call says later changes nothing.
	lost := make(chan struct{})
	begin := time.Now()
	r = Closed(t.Context(), 3, time.Hour, 0, func(c *Call) {
		if c.N == 5 {
			<-lost
			must.True(false, "far too late")
		}
		time.Sleep(time.Millisecond)
	})
	close(lost)
	if r.Failed != 1 || r.FirstFail != "a call didn't come back in 80ms" || time.Since(begin) > 20*time.Second {
		t.Errorf("a lost call gave %+v after %v", r, time.Since(begin))
	}
	time.Sleep(20 * time.Millisecond)
}

func TestWithin(t *testing.T) {
	if err := Within(time.Minute, func() {}); err != nil {
		t.Error(err)
	}
	if err := Within(time.Minute, func() { must.True(false, "no") }); err == nil || !strings.Contains(err.Error(), "no") {
		t.Errorf("a failure gave %v", err)
	}
	lost := make(chan struct{})
	defer close(lost)
	if err := Within(time.Millisecond, func() { <-lost }); err == nil || err.Error() != "it didn't end in 1ms" {
		t.Errorf("no end gave %v", err)
	}
}

func TestSteadyGivesUp(t *testing.T) {
	ctx, stop := context.WithCancel(t.Context())
	r := Steady(ctx, 1, 1000, 50*time.Millisecond, func(c *Call) {
		if c.N == 9 {
			stop()
		}
	})
	if r.Calls != 10 || r.Unsent != 40 {
		t.Errorf("got %+v", r)
	}
	if r := Steady(t.Context(), 1, 0.001, time.Millisecond, func(*Call) {}); r.Calls != 1 {
		t.Errorf("a very low rate has to send one call: %+v", r)
	}
}

func TestAt(t *testing.T) {
	var times []time.Duration
	for i := 1; i <= 1000; i++ {
		times = append(times, time.Duration(i)*time.Microsecond)
	}
	for p, want := range map[float64]float64{0: 1, 0.5: 500, 0.99: 990, 0.999: 999, 1: 1000} {
		if got := At(times, p); got != want {
			t.Errorf("At(%v) is %v, want %v", p, got, want)
		}
	}
	if At(nil, 0.5) != 0 {
		t.Error("no times should give 0")
	}
}

func TestOf(t *testing.T) {
	for _, c := range []struct {
		in   []float64
		want Spread
	}{
		{nil, Spread{}},
		{[]float64{7}, Spread{7, 7, 7, 0}},
		{[]float64{30, 10, 20}, Spread{20, 10, 30, 1}},
		{[]float64{4, 1, 3, 2}, Spread{2.5, 1, 4, 1.2}},
		{[]float64{0, 0}, Spread{}},
	} {
		got := Of(c.in)
		if got.Middle != c.want.Middle || got.Low != c.want.Low || got.High != c.want.High || math.Abs(got.Share-c.want.Share) > 1e-9 {
			t.Errorf("Of(%v) is %+v, want %+v", c.in, got, c.want)
		}
	}
}

func TestSlackIsATwentieth(t *testing.T) {
	for length, want := range map[time.Duration]time.Duration{
		10 * time.Second: 500 * time.Millisecond, time.Minute: 3 * time.Second, 20 * time.Millisecond: 250 * time.Millisecond,
	} {
		if got := slack(length); got != want {
			t.Errorf("a half of %v has %v of slack, want %v", length, got, want)
		}
	}
}
