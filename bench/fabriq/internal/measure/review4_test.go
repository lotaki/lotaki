package measure

import (
	"context"
	"sync/atomic"
	"testing"
	"time"
)

// Nobody ever waits here: the system is free half of the time and answers
// every call. The second answer only takes a bit longer than the first.
func TestReview4AFreeSystemIsntBehind(t *testing.T) {
	for _, c := range []struct {
		rate  float64
		takes []time.Duration
	}{
		{0.4, []time.Duration{1000 * time.Millisecond, 1400 * time.Millisecond}},
		{2, []time.Duration{100, 100, 100, 100, 100, 100, 100, 100, 100, 450}},
	} {
		if c.takes[0] < time.Millisecond {
			for i := range c.takes {
				c.takes[i] *= time.Millisecond
			}
		}
		r := Steady(context.Background(), 1, c.rate, 5*time.Second, func(c2 *Call) { time.Sleep(c.takes[c2.N]) })
		if r.Unsent != 0 || r.PerSecond < Enough*r.Offered {
			t.Errorf("%d calls at %g a second, none waited, and it's said to do %.3f of them (%.1f%%)", r.Calls, c.rate, r.PerSecond, 100*r.PerSecond/r.Offered)
		}
	}
}

// How many calls a half gets that is as long as 10,000 calls take.
func TestReview4TenThousandCalls(t *testing.T) {
	short := 0
	for i := range 1000 {
		rate := 137.31 + float64(i)*0.7731
		length := time.Duration(float64(10_000) / rate * float64(time.Second)) // see steadyLength, which also rounds
		if Due(rate, length) != 10_000 {
			short++
		}
	}
	if short > 0 {
		t.Errorf("%d of 1000", short)
	}
}

// A rate that -rates takes and that has no end.
func TestReview4RatesThatAreTooMuch(t *testing.T) {
	old := Limit
	defer func() { Limit = old }()
	for _, rate := range []float64{1e10, 1e300, 1e-10} {
		ctx, stop := context.WithTimeout(context.Background(), time.Second)
		var n atomic.Int64
		done := make(chan Round, 1)
		go func() { done <- Steady(ctx, 4, rate, 100*time.Millisecond, func(*Call) { n.Add(1) }) }()
		select {
		case r := <-done:
			t.Logf("rate %g: %d calls, %d unsent, %g a second of %g", rate, r.Calls, r.Unsent, r.PerSecond, r.Offered)
			if r.PerSecond < 0 {
				t.Errorf("rate %g: %g a second", rate, r.PerSecond)
			}
		case <-time.After(5 * time.Second):
			t.Errorf("rate %g: a half of 100 ms, told to stop after 1 s, still goes on after 5 s with %d calls done", rate, n.Load())
		}
		stop()
	}
}
