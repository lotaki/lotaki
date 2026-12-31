package measure

import (
	"context"
	"math"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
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
	if r.Calls != 5 || r.Failed != 5 || r.FirstFail != "measure_test.go:63: call 1 is wrong" {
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
	all := tally{begin: time.Now().Add(-2 * time.Second)}
	for i := 10_000; i > 0; i-- { // not in order
		all.calls = append(all.calls, ended{took: time.Duration(i) * time.Microsecond})
	}
	all.fail(must.Broke, "first")
	all.fail(must.Broke, "second")
	got := all.round("steady", 3)
	if got.Seconds < 2 || got.PerSecond != 10_000/got.Seconds {
		t.Errorf("10,000 calls in %.3f s are %.1f a second", got.Seconds, got.PerSecond)
	}
	got.Seconds, got.PerSecond = 0, 0
	want := Round{
		Mode: "steady", Clients: 3, Calls: 10_000, Failed: 2, Kind: must.Broke, FirstFail: "first",
		P50: 5_000, P90: 9_000, P99: 9_900, P999: 9_990, Max: 10_000,
	}
	if got != want {
		t.Errorf("got  %+v\nwant %+v", got, want)
	}
}

// Whatever comes first, the worst kind of failure in a half is the one that it
// tells, with what the first call of that kind said.
func TestAHalfTellsItsWorstFailure(t *testing.T) {
	old := Limit
	defer func() { Limit = old }()
	Limit = 40 * time.Millisecond
	slow := func() { time.Sleep(50 * time.Millisecond) }
	broke := func() { must.True(false, "the network is gone") }
	wrong := func() { must.Right(false, "3 and not 4") }
	for name, c := range map[string]struct {
		calls []func()
		kind  must.Kind
		says  string
	}{
		"nothing":                       {[]func(){func() {}}, "", ""},
		"slow":                          {[]func(){slow}, must.Slow, "is the limit"},
		"broken":                        {[]func(){broke, broke}, must.Broke, "the network is gone"},
		"wrong":                         {[]func(){wrong}, must.Wrong, "3 and not 4"},
		"slow, broken and wrong":        {[]func(){slow, broke, wrong}, must.Wrong, "3 and not 4"},
		"wrong, broken and slow":        {[]func(){wrong, broke, slow}, must.Wrong, "3 and not 4"},
		"slow and broken":               {[]func(){slow, broke}, must.Broke, "the network is gone"},
		"wrong twice":                   {[]func(){wrong, func() { must.Right(false, "5 and not 6") }}, must.Wrong, "3 and not 4"},
		"a wrong answer that took long": {[]func(){func() { slow(); wrong() }}, must.Wrong, "3 and not 4"},
	} {
		r := Closed(t.Context(), 1, time.Hour, int64(len(c.calls)), func(call *Call) { c.calls[call.N]() })
		if r.Kind != c.kind || !strings.Contains(r.FirstFail, c.says) || (c.kind == "") != (r.Failed == 0) {
			t.Errorf("%s: got %q and %q, want %q and %q", name, r.Kind, r.FirstFail, c.kind, c.says)
		}
	}
}

// What a call says after somebody stopped the run is no finding: it may have
// got half an answer.
func TestAStoppedCallIsNoFinding(t *testing.T) {
	ctx, stop := context.WithCancel(t.Context())
	r := Closed(ctx, 1, time.Minute, 0, func(*Call) {
		stop()
		must.Right(false, "half a list")
	})
	if r.Kind != must.Stopped || r.Failed != 1 {
		t.Errorf("got %+v", r)
	}
}

// calls makes a half in which one call is due every gap. back says when each
// came back.
func calls(n int, gap time.Duration, back func(i int, due time.Duration) time.Duration) *tally {
	t := &tally{}
	for i := range n {
		due := time.Duration(i) * gap
		at := back(i, due)
		t.calls = append(t.calls, ended{at, at - due})
	}
	return t
}

func TestWhatASystemTakes(t *testing.T) {
	// served is a system that can do a call every so often, one after another.
	served := func(every time.Duration) func(int, time.Duration) time.Duration {
		free := time.Duration(0)
		return func(_ int, due time.Duration) time.Duration {
			free = max(free, due) + every
			return free
		}
	}
	const gap = 10 * time.Millisecond // 100 a second, for ten seconds
	for name, c := range map[string]struct {
		half      *tally
		low, high float64
	}{
		"at once":             {calls(1000, gap, func(_ int, due time.Duration) time.Duration { return due }), 100, 100},
		"each after a second": {calls(1000, gap, func(_ int, due time.Duration) time.Duration { return due + time.Second }), 100, 100},
		"half of the rate":    {calls(1000, gap, served(20*time.Millisecond)), 50, 54},
		"94% of the rate":     {calls(1000, gap, served(10638*time.Microsecond)), 93.9, 94.5},
		"96% of the rate":     {calls(1000, gap, served(10417*time.Microsecond)), 95.9, 96.5},
		"16 a second to one that does 10, with 64 clients to wait": {calls(80, time.Second/16, served(100*time.Millisecond)), 9.9, 10.5},
		"the last answer takes 9 seconds": {calls(1000, gap, func(i int, due time.Duration) time.Duration {
			return due + map[bool]time.Duration{true: 9 * time.Second}[i == 999]
		}), 100, 100},
		"nothing more from 9 seconds to 14": {calls(1000, gap, func(_ int, due time.Duration) time.Duration {
			return map[bool]time.Duration{true: due, false: 14 * time.Second}[due < 9*time.Second]
		}), 60, 70},
		"it starts slowly": {calls(100, gap, func(i int, due time.Duration) time.Duration {
			return due + map[bool]time.Duration{true: time.Minute}[i < 10]
		}), 100, 100.0001},
		"one call": {calls(1, gap, served(time.Second)), 100, 100},
		"none":     {&tally{}, 0, 0},
	} {
		if got := c.half.kept(gap); got < c.low-1e-9 || got > c.high+1e-9 {
			t.Errorf("%s: %.2f a second, want %.1f to %.1f", name, got, c.low, c.high)
		}
	}
}

// Calls that aren't due for a long time don't keep a run from ending.
func TestWaitingForTheNextCallCanBeStopped(t *testing.T) {
	ctx, stop := context.WithCancel(t.Context())
	time.AfterFunc(50*time.Millisecond, stop)
	begin := time.Now()
	r := Steady(ctx, 2, 0.01, 200*time.Second, func(*Call) {}) // the second is due after 100 s
	if took := time.Since(begin); took > 20*time.Second || r.Calls != 1 || r.Unsent != 1 {
		t.Errorf("it ended after %v with %+v", took, r)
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
	if r.Failed != 1 || r.Kind != must.Slow || r.FirstFail != "a call didn't come back in 80ms" || time.Since(begin) > 20*time.Second {
		t.Errorf("a lost call gave %+v after %v", r, time.Since(begin))
	}
	time.Sleep(20 * time.Millisecond)
}

func TestWithin(t *testing.T) {
	if err := Within(time.Minute, func() {}); err != nil {
		t.Error(err)
	}
	if err := Within(time.Minute, func() { must.Right(false, "no") }); must.Of(err) != must.Wrong || !strings.Contains(err.Error(), "no") {
		t.Errorf("a failure gave %v", err)
	}
	lost := make(chan struct{})
	defer close(lost)
	if err := Within(time.Millisecond, func() { <-lost }); must.Of(err) != must.Slow || err.Error() != "it didn't end in 1ms" {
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

// A rate and a time make a whole number of calls, and it's the nearest one.
func TestHowManyCallsAreDue(t *testing.T) {
	for _, c := range []struct {
		rate   float64
		length time.Duration
		want   int64
	}{
		{100, time.Second, 100}, {0.1, 10 * time.Second, 1}, {0.24, 10 * time.Second, 2}, {0.26, 10 * time.Second, 3}, {1, time.Millisecond, 1},
		{474.7, time.Duration(math.Round(10_000 / 474.7 * 1e9)), 10_000}, {1e300, time.Hour, farthest}, {math.Inf(1), time.Second, farthest},
		{0, time.Second, 1}, {-5, time.Second, 1}, {math.NaN(), time.Second, 1}, {1e-300, time.Second, 1},
	} {
		if got := Due(c.rate, c.length); got != c.want {
			t.Errorf("%g a second for %v is %d calls, want %d", c.rate, c.length, got, c.want)
		}
	}
	short := 0
	for _, most := range []int64{1_000, 10_000, 20_000, 50_000} {
		for i := range 20_000 {
			rate := 13.31 + float64(i)*0.7731
			if Due(rate, time.Duration(math.Round(float64(most)/rate*1e9))) != most {
				short++
			}
		}
	}
	if short > 0 {
		t.Errorf("%d halves that are long enough have another number of calls", short)
	}
	for rate, want := range map[float64]time.Duration{
		1: time.Second, 3: 333_333_333, 700_000: 1429, Highest: 1000, Lowest: 1000 * time.Second, 1e10: 1, 1e300: 1, 1e-10: farthest, 0: farthest, -1: 1,
	} {
		if got := between(rate); got != want {
			t.Errorf("%g a second leaves %d ns, want %d", rate, got, want)
		}
	}
}

// Whatever the rate, a half ends when its time is over or when it's told to, and
// all that was due and never sent is counted.
func TestAHalfEndsAtAnyRate(t *testing.T) {
	for _, rate := range []float64{0.001, 1e-10, 1e-300, 0, -1, math.NaN(), 1e6, 1e10, 1e18, 1e300, math.Inf(1)} {
		for _, told := range []bool{false, true} {
			ctx, stop := context.WithCancel(t.Context())
			length := 50 * time.Millisecond
			if told {
				length = time.Hour
				time.AfterFunc(length/72_000, stop)
			}
			begin := time.Now()
			r := Steady(ctx, 4, rate, length, func(*Call) {})
			stop()
			if took := time.Since(begin); took > 5*time.Second {
				t.Errorf("%g a second, told %v: it took %v", rate, told, took)
			}
			if r.Failed != 0 || int64(r.Calls)+r.Unsent != Due(rate, length) || !(r.PerSecond >= 0) || math.IsInf(r.PerSecond, 0) {
				t.Errorf("%g a second, told %v: %+v", rate, told, r)
			}
		}
	}
}

// Below 20 calls, one slow outlier answer does not fail the half by itself,
// while sustained slowness across earlier calls or a queued last call does.
func TestAHalfWithFewCalls(t *testing.T) {
	for n := 1; n <= 2*Few; n++ {
		half := tally{}
		for i := range n { // every answer takes as long as three calls are apart
			at := time.Duration(i) * time.Second
			if i > 0 {
				at += time.Duration(3*i) * time.Second
			}
			half.calls = append(half.calls, ended{at: at + time.Second, took: at + time.Second - time.Duration(i)*time.Second})
		}
		if got := half.kept(time.Second); (got >= Enough) != (n == 1) {
			t.Errorf("%d calls: it did %.2f of 1", n, got)
		}
	}
	for n := 2; n < Few; n++ {
		half := tally{}
		for i := range n {
			due := time.Duration(i) * time.Second
			took := time.Second
			if i == n-1 {
				if n == 2 {
					took = 1400 * time.Millisecond
				} else {
					took = 3 * time.Second
				}
			}
			half.calls = append(half.calls, ended{at: due + took, took: took})
		}
		if got := half.kept(time.Second); got < Enough {
			t.Errorf("%d calls with one slow final answer: it did %.2f of 1", n, got)
		}
	}
	r := Steady(t.Context(), 1, 20, 500*time.Millisecond, func(*Call) { time.Sleep(200 * time.Millisecond) })
	if r.Unsent == 0 || r.Calls+int(r.Unsent) != 10 {
		t.Errorf("ten calls were due, four at most fit, and it says %+v", r)
	}
	// As many may be missing as before, without the rounding of 0.95 times n.
	for n := Few; n < 5000; n++ {
		if left := n - n/Few; float64(left) < Enough*float64(n)-1e-6 || float64(left) >= Enough*float64(n)+1 {
			t.Errorf("%d of %d calls count", left, n)
		}
	}
}

func TestLostChangesAreCounted(t *testing.T) {
	r := Closed(t.Context(), 1, time.Minute, 6, func(c *Call) {
		if c.N < 3 {
			must.Stop(must.Lost, "nothing came")
		}
		must.True(c.N > 3, "broken")
	})
	if r.Failed != 4 || r.Lost != 3 || r.Kind != must.Broke || r.Calls != 2 {
		t.Errorf("got %+v", r)
	}
}

// When one call never comes back, the half is given up. The other clients stop
// then as well, or they'd still be at work while the next row is measured.
func TestAHalfThatIsGivenUpEndsForAll(t *testing.T) {
	old := Limit
	defer func() { Limit = old }()
	Limit = 40 * time.Millisecond
	for name, half := range map[string]func(Op) Round{
		"closed": func(op Op) Round { return Closed(t.Context(), 4, time.Hour, 0, op) },
		"steady": func(op Op) Round { return Steady(t.Context(), 4, 200, time.Hour, op) },
	} {
		never, returned := make(chan struct{}), make(chan struct{})
		var calls atomic.Int64
		r := half(func(c *Call) {
			calls.Add(1)
			if c.Worker == 0 {
				defer close(returned)
				<-never
				return
			}
			time.Sleep(time.Millisecond)
		})
		time.Sleep(50 * time.Millisecond) // for those that were under way
		before := calls.Load()
		time.Sleep(200 * time.Millisecond)
		if after := calls.Load(); after != before || r.Failed != 1 || r.Kind != must.Slow {
			t.Errorf("%s: %d more calls after it was given up, and it says %+v", name, after-before, r)
		}
		close(never)
		<-returned
	}
}

// A call that is due may start a bit after the half is over, because a busy
// machine can stop everything for a moment.
func TestALateCallIsStillSent(t *testing.T) {
	var r Round
	for range 20 { // that moment may come here too
		r = Steady(t.Context(), 1, 20, 200*time.Millisecond, func(*Call) { time.Sleep(90 * time.Millisecond) })
		if r.Unsent == 0 {
			break
		}
	}
	if r.Unsent != 0 || r.Calls != 4 {
		t.Errorf("4 calls were due, and the last one could start 70 ms after the end: %+v", r)
	}
}
