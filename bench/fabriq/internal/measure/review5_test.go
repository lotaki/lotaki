package measure

import (
	"context"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

// When stuck() returns while an in-flight call later finishes, writing and
// reading lastLate must not race.
func TestReview5StuckWorkerNoRaceOnLastLate(t *testing.T) {
	old := Limit
	Limit = 20 * time.Millisecond
	defer func() { Limit = old }()

	release := make(chan struct{})
	var finished atomic.Bool
	r := Steady(context.Background(), 1, 2, 100*time.Millisecond, func(c *Call) {
		if c.N == 0 {
			time.Sleep(80 * time.Millisecond)
			<-release
			finished.Store(true)
		}
	})
	close(release)
	time.Sleep(30 * time.Millisecond)
	if r.Failed == 0 {
		t.Fatalf("expected stuck failure, got %+v", r)
	}
	_ = finished.Load()
}

// With more clients than calls, a serialized backend that is 5x too slow still
// accepts every call on time and finishes late. kept must notice that.
func TestReview5FiveTimesTooSlowWithFewCalls(t *testing.T) {
	var mu sync.Mutex
	r := Steady(context.Background(), 16, 5, 2*time.Second, func(*Call) {
		mu.Lock()
		defer mu.Unlock()
		time.Sleep(1 * time.Second)
	})
	if r.PerSecond >= Enough*r.Offered {
		t.Errorf("16 clients, %d calls at %g/s serialized at 1/s: PerSecond=%.3f (should be below %.3f)",
			r.Calls, r.Offered, r.PerSecond, Enough*r.Offered)
	}
}

// Below 20 calls, queued calls whose last start ran late must fail Enough,
// while calls that started on time with one slower answer still report the
// offered rate.
func TestReview5QueuedCallsBelowTwentyFailAndOnTimeCallsPass(t *testing.T) {
	// Queued: 1 client, 4 calls at 1/s taking 1.5s each.
	queued := Steady(context.Background(), 1, 1.0, 4*time.Second, func(*Call) {
		time.Sleep(1500 * time.Millisecond)
	})
	if queued.Unsent == 0 && queued.PerSecond >= Enough*queued.Offered {
		t.Errorf("queued calls below Few passed: calls=%d unsent=%d PerSecond=%.3f offered=%.3f",
			queued.Calls, queued.Unsent, queued.PerSecond, queued.Offered)
	}
	// On time: 1 client, 2 calls at 0.4/s where only the second is slightly slower.
	onTime := Steady(context.Background(), 1, 0.4, 5*time.Second, func(c *Call) {
		if c.N == 0 {
			time.Sleep(1000 * time.Millisecond)
		} else {
			time.Sleep(1400 * time.Millisecond)
		}
	})
	if onTime.Unsent != 0 || onTime.PerSecond < Enough*onTime.Offered {
		t.Errorf("on-time calls below Few failed: calls=%d unsent=%d PerSecond=%.3f offered=%.3f",
			onTime.Calls, onTime.Unsent, onTime.PerSecond, onTime.Offered)
	}
}

// One client that cannot keep up below 20 calls queues later calls behind
// earlier ones. kept must notice that instead of echoing the offered rate.
func TestReview5HowSlowOneClientMayGet(t *testing.T) {
	for _, c := range []struct {
		name  string
		rate  float64
		len   time.Duration
		sleep time.Duration
	}{
		{"2 calls 2x slow", 0.4, 5 * time.Second, 5000 * time.Millisecond},
		{"3 calls 1.6x slow", 0.6, 5 * time.Second, 2670 * time.Millisecond},
		{"5 calls 1.4x slow", 1.0, 5 * time.Second, 1400 * time.Millisecond},
		{"10 calls 1.2x slow", 2.0, 5 * time.Second, 600 * time.Millisecond},
	} {
		t.Run(c.name, func(t *testing.T) {
			r := Steady(context.Background(), 1, c.rate, c.len, func(*Call) {
				time.Sleep(c.sleep)
			})
			if r.Unsent == 0 && r.PerSecond >= Enough*r.Offered {
				t.Errorf("%s: %d calls at %g/s, unsent=%d, PerSecond=%.3f (should be below %.3f)",
					c.name, r.Calls, r.Offered, r.Unsent, r.PerSecond, Enough*r.Offered)
			}
		})
	}
}

// A single slow first call must not inflate usual and hide sustained slowness
// in the remaining calls below Few.
func TestReview6SlowFirstCallDoesNotHideSlowness(t *testing.T) {
	half := tally{}
	gap := time.Second
	for i := range 10 {
		due := time.Duration(i) * gap
		took := 1400 * time.Millisecond
		if i == 0 {
			took = 5 * time.Second
		} else {
			took += time.Duration(i) * 400 * time.Millisecond // serialized 1.4x slow
		}
		half.calls = append(half.calls, ended{at: due + took, took: took})
	}
	if got := half.kept(gap); got >= Enough {
		t.Errorf("slow calls[0] hid sustained slowness: got=%.4f (want < %.4f)", got, Enough)
	}
}

// With 2 calls and 1 client running 1.24x slow, lastLate must be caught.
func TestReview6TwoCallsSlowOneClientFails(t *testing.T) {
	half := tally{lastDue: 1, lastLate: 600 * time.Millisecond}
	gap := 2500 * time.Millisecond
	half.calls = []ended{
		{at: 3100 * time.Millisecond, took: 3100 * time.Millisecond},
		{at: 6200 * time.Millisecond, took: 3700 * time.Millisecond},
	}
	offered := 1 / gap.Seconds()
	if got := half.kept(gap); got >= Enough*offered {
		t.Errorf("2 calls 1.24x slow passed: got=%.4f offered=%.4f", got, offered)
	}
}
