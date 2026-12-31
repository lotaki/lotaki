// Package measure runs one operation over and over and says how long it took.
//
// Closed answers "how much can it do": every client starts the next call when
// the last one returns. Steady answers "how long do people wait": calls are
// due at a fixed rate whether or not earlier ones have come back, and a call
// that starts late has its lateness counted, whatever made it late. Without
// that, a stall of one second shows up as a single slow call instead of a
// second of slow calls. Idle says how much of that is the timer's own.
package measure

import (
	"context"
	"fmt"
	"math"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"lotaki.dev/bench/fabriq/internal/must"
)

// Call is one run of an operation.
type Call struct {
	Ctx    context.Context
	Worker int   // which client is calling, from 0
	N      int64 // the number of this call, from 0 in every half of a round

	start time.Time
	took  time.Duration
}

// Start restarts the clock, for an operation that first has to prepare.
func (c *Call) Start() { c.start, c.took = time.Now(), 0 }

// Stop stops the clock, so checking the answer isn't counted.
func (c *Call) Stop() {
	if c.took == 0 {
		c.took = max(time.Since(c.start), 1)
	}
}

// Op is one operation. It stops with the must package when it fails or when
// the answer is wrong.
type Op func(*Call)

// Round is what one round gave.
type Round struct {
	Mode      string  `json:"mode"` // "closed" or "steady"
	Clients   int     `json:"clients"`
	Offered   float64 `json:"offered_per_second,omitempty"` // steady only
	Calls     int     `json:"calls"`
	Failed    int64   `json:"failed"`
	Unsent    int64   `json:"unsent,omitempty"` // steady only: due but not started in time
	FirstFail string  `json:"first_failure,omitempty"`
	Planned   float64 `json:"planned_seconds,omitempty"` // steady only: how long calls were due
	Seconds   float64 `json:"seconds"`
	PerSecond float64 `json:"per_second"`
	P50       float64 `json:"p50_us"`
	P90       float64 `json:"p90_us"`
	P99       float64 `json:"p99_us"`
	P999      float64 `json:"p999_us"`
	Max       float64 `json:"max_us"`
}

// Limit is how long one call may take. A call that takes longer has failed. One
// that never comes back is left behind, and so is the rest of its half.
var Limit = time.Minute

type tally struct {
	took    []time.Duration
	failed  atomic.Int64
	first   atomic.Pointer[string]
	mu      sync.Mutex
	since   []atomic.Int64 // when the call of each client began, or 0
	givenUp atomic.Bool
}

func (t *tally) fail(text string) {
	t.failed.Add(1)
	t.first.CompareAndSwap(nil, &text)
}

func (t *tally) call(c *Call, op Op) (time.Duration, bool) {
	c.Start()
	t.since[c.Worker].Store(c.start.UnixNano())
	err := must.Catch(func() { op(c) })
	c.Stop()
	t.since[c.Worker].Store(0)
	switch {
	case t.givenUp.Load(): // it was counted as failed already
		return 0, false
	case err != nil:
		t.fail(err.Error())
		return 0, false
	case c.took > Limit:
		t.fail(fmt.Sprintf("a call took %v, and %v is the limit", c.took.Round(time.Millisecond), Limit))
		return 0, false
	}
	return c.took, true
}

func (t *tally) round(mode string, clients int, elapsed time.Duration) Round {
	slices.Sort(t.took)
	r := Round{
		Mode: mode, Clients: clients, Calls: len(t.took), Failed: t.failed.Load(),
		Seconds:   elapsed.Seconds(),
		PerSecond: float64(len(t.took)) / elapsed.Seconds(),
		P50:       At(t.took, 0.50), P90: At(t.took, 0.90), P99: At(t.took, 0.99),
		P999: At(t.took, 0.999), Max: At(t.took, 1),
	}
	if first := t.first.Load(); first != nil {
		r.FirstFail = *first
	}
	return r
}

func (t *tally) clients(n int, body func(worker int, keep func(time.Duration))) {
	t.since = make([]atomic.Int64, n)
	var wg sync.WaitGroup
	for w := range n {
		wg.Go(func() {
			var mine []time.Duration
			body(w, func(d time.Duration) { mine = append(mine, d) })
			t.mu.Lock()
			defer t.mu.Unlock()
			if !t.givenUp.Load() {
				t.took = append(t.took, mine...)
			}
		})
	}
	done := make(chan struct{})
	go func() { wg.Wait(); close(done) }()
	look := time.NewTicker(max(Limit/20, time.Millisecond))
	defer look.Stop()
	for {
		select {
		case <-done:
			return
		case <-look.C:
			if t.stuck() {
				return
			}
		}
	}
}

// stuck gives the half up when a call has gone on for twice the limit: it isn't
// coming back.
func (t *tally) stuck() bool {
	late := time.Now().Add(-2 * Limit).UnixNano()
	n := 0
	for i := range t.since {
		if began := t.since[i].Load(); began != 0 && began < late {
			n++
		}
	}
	if n == 0 {
		return false
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	t.givenUp.Store(true)
	for range n {
		t.fail(fmt.Sprintf("a call didn't come back in %v", 2*Limit))
	}
	return true
}

// Within runs fn and returns what stopped it. When it takes longer than limit,
// it's left behind and that is the error.
func Within(limit time.Duration, fn func()) error {
	done := make(chan error, 1)
	go func() { done <- must.Catch(fn) }()
	select {
	case err := <-done:
		return err
	case <-time.After(limit):
		return fmt.Errorf("it didn't end in %v", limit)
	}
}

// Closed keeps clients busy for the given time, or until most calls have been
// started when most is above zero.
func Closed(ctx context.Context, clients int, length time.Duration, most int64, op Op) Round {
	var t tally
	var next atomic.Int64
	begin := time.Now()
	t.clients(clients, func(w int, keep func(time.Duration)) {
		for time.Since(begin) < length && ctx.Err() == nil && !t.givenUp.Load() {
			n := next.Add(1) - 1
			if most > 0 && n >= most {
				return
			}
			if d, ok := t.call(&Call{Ctx: ctx, Worker: w, N: n}, op); ok {
				keep(d)
			}
		}
	})
	return t.round("closed", clients, time.Since(begin))
}

// Real is the least time for a steady half that counts. Shorter ones are only
// for trying things out.
const Real = 5 * time.Second

// slack is how much longer than its length a steady half may go on starting
// calls. What isn't started by then is counted in Unsent. That's 5% of the
// length, so in a half that counts, a system that does less than 95% of the
// rate always has some. Shorter halves get 250 ms, because a busy machine can
// stop everything for that long. In those, a system may do much less than the
// rate and have nothing left over.
func slack(length time.Duration) time.Duration { return max(length/20, 250*time.Millisecond) }

// Steady makes rate calls due every second for the given time. At most
// clients of them run at once. Every call is measured from the moment when it
// was due, not from the moment when a client got to it. The calls per second
// are counted until the last one was started. The wait for the last answers says
// how slow they are, and not how many the system can take.
func Steady(ctx context.Context, clients int, rate float64, length time.Duration, op Op) Round {
	var t tally
	var next, unsent, last atomic.Int64
	due := int64(math.Max(1, rate*length.Seconds()))
	gap := time.Duration(float64(time.Second) / rate)
	begin := time.Now()
	t.clients(clients, func(w int, keep func(time.Duration)) {
		for {
			n := next.Add(1) - 1
			if n >= due {
				return
			}
			at := begin.Add(time.Duration(n) * gap)
			if time.Since(begin) > length+slack(length) || ctx.Err() != nil || t.givenUp.Load() {
				unsent.Add(1)
				continue
			}
			// fabriq runs in this program and its engines share the cores. So a
			// client that wakes up late may well have waited for them, and
			// only the plan says when the call was due.
			time.Sleep(time.Until(at))
			late := time.Since(at)
			for now := int64(time.Since(begin)); ; {
				if was := last.Load(); was >= now || last.CompareAndSwap(was, now) {
					break
				}
			}
			if d, ok := t.call(&Call{Ctx: ctx, Worker: w, N: n}, op); ok {
				keep(d + late)
			}
		}
	})
	r := t.round("steady", clients, time.Since(begin))
	r.Offered, r.Unsent, r.Planned = rate, unsent.Load(), length.Seconds()
	r.PerSecond = float64(r.Calls) / (time.Duration(last.Load()) + gap).Seconds()
	return r
}

// Idle measures the error of the timer itself: calls that do nothing, in a
// program that does nothing else. Steady numbers have this error in them.
func Idle(ctx context.Context, length time.Duration) Round {
	return Steady(ctx, 1, 500, length, func(*Call) {})
}

// At returns the value below which the share p of the sorted times fall, in
// microseconds.
func At(sorted []time.Duration, p float64) float64 {
	if len(sorted) == 0 {
		return 0
	}
	i := int(math.Ceil(p*float64(len(sorted)))) - 1
	return float64(sorted[max(i, 0)].Nanoseconds()) / 1000
}

// Spread is the middle of several rounds and how far apart they were.
type Spread struct {
	Middle float64 `json:"middle"`
	Low    float64 `json:"low"`
	High   float64 `json:"high"`
	// Share is (high - low) / middle. A difference between two systems that is
	// smaller than this counts as no difference.
	Share float64 `json:"spread"`
}

// Of works out the spread of values. It returns the zero Spread for none.
func Of(values []float64) Spread {
	if len(values) == 0 {
		return Spread{}
	}
	v := slices.Sorted(slices.Values(values))
	s := Spread{Middle: v[len(v)/2], Low: v[0], High: v[len(v)-1]}
	if len(v)%2 == 0 {
		s.Middle = (v[len(v)/2-1] + v[len(v)/2]) / 2
	}
	if s.Middle != 0 {
		s.Share = (s.High - s.Low) / s.Middle
	}
	return s
}
