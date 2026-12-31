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
	"cmp"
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
	Mode    string  `json:"mode"` // "closed" or "steady"
	Clients int     `json:"clients"`
	Offered float64 `json:"offered_per_second,omitempty"` // steady only
	Calls   int     `json:"calls"`
	Failed  int64   `json:"failed"`
	Lost    int64   `json:"lost,omitempty"`   // how many of those waited for a change that never arrived
	Unsent  int64   `json:"unsent,omitempty"` // steady only: due but not started in time
	// Kind is the worst kind of failure there was, and FirstFail what the first
	// call that failed in that way said.
	Kind      must.Kind `json:"failure,omitempty"`
	FirstFail string    `json:"first_failure,omitempty"`
	Planned   float64   `json:"planned_seconds,omitempty"` // steady only: how long calls were due
	Seconds   float64   `json:"seconds"`
	PerSecond float64   `json:"per_second"`
	P50       float64   `json:"p50_us"`
	P90       float64   `json:"p90_us"`
	P99       float64   `json:"p99_us"`
	P999      float64   `json:"p999_us"`
	Max       float64   `json:"max_us"`
}

// Limit is how long one call may take. A call that takes longer has failed. One
// that never comes back is left behind, and so is the rest of its half.
var Limit = time.Minute

// ended is a call that came back: when, counted from the start of the half, and
// how long it took.
type ended struct{ at, took time.Duration }

// due is when the call was due, or began when nothing was planned.
func (e ended) due() time.Duration { return e.at - e.took }

type tally struct {
	begin    time.Time
	calls    []ended
	lastDue  int64         // sequence number of the latest due call recorded
	lastLate time.Duration // how late that call started
	mu       sync.Mutex    // of calls, lastDue, lastLate
	failed   int64
	lost     int64
	kind     must.Kind
	first    string
	bad      sync.Mutex     // of the four above
	since    []atomic.Int64 // when the call of each client began, or 0
	givenUp  atomic.Bool
}

func (t *tally) fail(kind must.Kind, text string) {
	t.bad.Lock()
	defer t.bad.Unlock()
	t.failed++
	if kind == must.Lost {
		t.lost++
	}
	if kind.Worse(t.kind) {
		t.kind, t.first = kind, text
	}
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
	case err != nil && c.Ctx.Err() != nil: // half an answer isn't a wrong one
		t.fail(must.Stopped, err.Error())
		return 0, false
	case err != nil:
		t.fail(must.Of(err), err.Error())
		return 0, false
	case c.took > Limit:
		t.fail(must.Slow, fmt.Sprintf("a call took %v, and %v is the limit", c.took.Round(time.Millisecond), Limit))
		return 0, false
	}
	return c.took, true
}

func (t *tally) round(mode string, clients int) Round {
	elapsed := time.Since(t.begin).Seconds()
	took := make([]time.Duration, len(t.calls))
	for i, c := range t.calls {
		took[i] = c.took
	}
	slices.Sort(took)
	t.bad.Lock()
	defer t.bad.Unlock()
	return Round{
		Mode: mode, Clients: clients, Calls: len(took), Failed: t.failed, Lost: t.lost, Kind: t.kind, FirstFail: t.first,
		Seconds: elapsed, PerSecond: float64(len(took)) / elapsed,
		P50: At(took, 0.50), P90: At(took, 0.90), P99: At(took, 0.99), P999: At(took, 0.999), Max: At(took, 1),
	}
}

// Few is the number of calls below which a half says nothing about the rate. One
// call in so many may be missing, and with fewer calls that's none of them. Then
// one answer that takes a bit longer would look like a system that is behind.
const Few = 20

// Enough is the share of the calls it was sent that a system has to take, or it
// couldn't keep up.
const Enough = 1 - 1.0/Few

// kept is how many calls a second a system took that was sent one every gap. It
// counts the answers, not the calls, because calls can pile up in the clients
// where nobody sees them.
//
// An answer that takes long doesn't make a system behind: when every one takes
// a second, they all come a second later, and just as many each second. So the
// time of a call that nobody queued for is taken off. That's the middle of the
// first tenth. The last calls of all are left out as well, as many as may be
// missing, or one slow answer at the end would count as if nothing had been done
// while everybody waited for it.
//
// Below Few calls, one slow outlier answer must not look like falling behind,
// while queued starts or sustained slowness across earlier calls still fail.
func (t *tally) kept(gap time.Duration) float64 {
	if len(t.calls) == 0 {
		return 0
	}
	offered := 1 / gap.Seconds()
	if len(t.calls) == 1 {
		return offered
	}
	calls := slices.SortedFunc(slices.Values(t.calls), func(a, b ended) int { return cmp.Compare(a.due(), b.due()) })
	first := calls[:(len(calls)+9)/10]
	slices.SortFunc(first, func(a, b ended) int { return cmp.Compare(a.took, b.took) })
	usual := first[len(first)/2].took
	slices.SortFunc(calls, func(a, b ended) int { return cmp.Compare(a.at, b.at) })
	if len(calls) < Few {
		t.mu.Lock()
		lastLate := t.lastLate
		t.mu.Unlock()
		usual = slices.MinFunc(calls[:min(len(calls), 3)], func(a, b ended) int { return cmp.Compare(a.took, b.took) }).took
		planned := time.Duration(len(calls)-1) * gap
		actual := float64(len(calls)) / (max(calls[len(calls)-1].at-usual, planned).Seconds() + gap.Seconds())
		if lastLate > max(gap/10, 20*time.Millisecond) {
			return actual
		}
		if len(calls) == 2 {
			if actual < 0.8*offered {
				return actual
			}
			return offered
		}
		m := len(calls) - 1
		pm := time.Duration(m-1) * gap
		withoutLast := float64(m) / (max(calls[m-1].at-usual, pm).Seconds() + gap.Seconds())
		limit := Enough * offered
		if len(calls) == 3 {
			limit = 0.8 * offered
		}
		if withoutLast < limit {
			return withoutLast
		}
		return offered
	}
	n := len(calls) - len(calls)/Few
	planned := time.Duration(n-1) * gap // nothing can be taken before it's sent
	return float64(n) / (max(calls[n-1].at-usual, planned).Seconds() + gap.Seconds())
}

func (t *tally) clients(n int, body func(worker int, keep func(ended))) {
	t.since = make([]atomic.Int64, n)
	var wg sync.WaitGroup
	for w := range n {
		wg.Go(func() {
			var mine []ended
			body(w, func(e ended) { mine = append(mine, e) })
			t.mu.Lock()
			defer t.mu.Unlock()
			if !t.givenUp.Load() {
				t.calls = append(t.calls, mine...)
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
		t.fail(must.Slow, fmt.Sprintf("a call didn't come back in %v", 2*Limit))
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
		return must.Error(must.Slow, "it didn't end in %v", limit)
	}
}

// Closed keeps clients busy for the given time, or until most calls have been
// started when most is above zero.
func Closed(ctx context.Context, clients int, length time.Duration, most int64, op Op) Round {
	t := tally{begin: time.Now()}
	var next atomic.Int64
	t.clients(clients, func(w int, keep func(ended)) {
		for time.Since(t.begin) < length && ctx.Err() == nil && !t.givenUp.Load() {
			n := next.Add(1) - 1
			if most > 0 && n >= most {
				return
			}
			if d, ok := t.call(&Call{Ctx: ctx, Worker: w, N: n}, op); ok {
				keep(ended{took: d})
			}
		}
	})
	return t.round("closed", clients)
}

// Real is the least time for a steady half that counts. Shorter ones are only
// for trying things out.
const Real = 5 * time.Second

// slack is how much longer than its length a steady half may go on starting
// calls. What isn't started by then is counted in Unsent. Shorter halves than
// Real get 250 ms, because a busy machine can stop everything for that long.
// Unsent alone doesn't say whether a system kept up: with many clients all calls
// can be started and still wait. That's what kept is for.
func slack(length time.Duration) time.Duration { return max(length/20, 250*time.Millisecond) }

// The rates that make sense. Nothing here gets near the highest one, and one call
// a day is no rate.
const (
	Lowest  = 0.001
	Highest = 1_000_000
)

// farthest is more than any count or time here, and can be added to without an
// overflow.
const farthest = 1 << 61

// Due is how many calls a rate makes due in a time: the nearest whole number,
// and one at least. Rounding down would lose the last call of most halves, and
// 9,999 calls have no p99.9.
func Due(rate float64, length time.Duration) int64 {
	if n := math.Round(rate * length.Seconds()); n > 1 {
		return int64(min(n, farthest))
	}
	return 1
}

// between is the time from one call to the next at a rate.
func between(rate float64) time.Duration {
	if gap := math.Round(float64(time.Second) / rate); gap > 1 {
		return time.Duration(min(gap, farthest))
	}
	return 1
}

// Steady makes rate calls due every second for the given time. At most
// clients of them run at once. Every call is measured from the moment when it
// was due, not from the moment when a client got to it.
func Steady(ctx context.Context, clients int, rate float64, length time.Duration, op Op) Round {
	t := tally{begin: time.Now()}
	var next, sent atomic.Int64
	due, gap := Due(rate, length), between(rate)
	t.clients(clients, func(w int, keep func(ended)) {
		for {
			n := next.Add(1) - 1
			if n >= due {
				return
			}
			at := t.begin.Add(time.Duration(n) * gap)
			if time.Since(t.begin) > length+slack(length) || !until(ctx, at) || t.givenUp.Load() {
				return // nobody counts through the rest, however many there are
			}
			sent.Add(1)
			// fabriq runs in this program and its engines share the cores. So a
			// client that wakes up late may well have waited for them, and
			// only the plan says when the call was due.
			late := time.Since(at)
			c := &Call{Ctx: ctx, Worker: w, N: n}
			if d, ok := t.call(c, op); ok {
				t.mu.Lock()
				if !t.givenUp.Load() && n >= t.lastDue {
					t.lastDue, t.lastLate = n, late
				}
				t.mu.Unlock()
				keep(ended{at: c.start.Add(d).Sub(t.begin), took: d + late})
			}
		}
	})
	r := t.round("steady", clients)
	r.Offered, r.Unsent, r.Planned = rate, due-sent.Load(), length.Seconds()
	r.PerSecond = t.kept(gap)
	return r
}

// until waits for a moment and says true, or false as soon as ctx ends. The last
// bit is a plain sleep, because that wakes up closer to the moment.
func until(ctx context.Context, at time.Time) bool {
	if early := time.Until(at) - 20*time.Millisecond; early > 0 {
		select {
		case <-ctx.Done():
		case <-time.After(early):
		}
	}
	if ctx.Err() != nil {
		return false
	}
	time.Sleep(time.Until(at))
	return true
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
