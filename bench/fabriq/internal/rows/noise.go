package rows

import (
	"time"

	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
)

// moment is what the whole Mac and this tool had used at some time, in
// core-seconds.
type moment struct {
	at         time.Time
	busy, ours float64
}

// since is how many cores other programs used between two moments. What Docker
// itself needs counts as others.
func (m moment) since(before moment) float64 {
	others := (m.busy - before.busy) - (m.ours - before.ours)
	return max(0, others) / max(m.at.Sub(before.at).Seconds(), 1e-3)
}

func (e *Env) now() moment {
	busy := e.Plan.figure("busy")
	return moment{at: time.Now(), busy: busy, ours: e.E.Used() + machine.Own()}
}

// second waits until the Mac's own count goes on, which it does once a second.
// Anything measured between two of those moments is right to a few hundredths
// of a second, where any other moment could be a whole second off.
func (e *Env) second() {
	was := e.Plan.figure("busy")
	for end := time.Now().Add(1200 * time.Millisecond); time.Now().Before(end) && e.Plan.figure("busy") == was; {
		time.Sleep(20 * time.Millisecond)
	}
}

// watch looks at what other programs use, every second, until the function
// that it returns is called. That gives the average and the highest second.
// The load can't tell, because the work of this tool is in it.
//
// Halves of less than a second are only for trying things out. They get one
// look at the start and one at the end.
func (e *Env) watch() (stop func() result.Noise) {
	long := e.Plan.Length >= time.Second
	if long {
		e.second()
	}
	first := e.now()
	last, highest := first, 0.0
	look := func() {
		now := e.now()
		highest, last = max(highest, now.since(last)), now
	}
	quit, done := make(chan struct{}), make(chan error, 1)
	go func() {
		done <- must.Catch(func() {
			for {
				select {
				case <-quit:
					return
				case <-time.After(900 * time.Millisecond):
				}
				e.second()
				look()
			}
		})
	}()
	return func() result.Noise {
		close(quit)
		must.Do(<-done)
		if long {
			e.second()
		}
		look()
		n := result.Noise{Average: last.since(first), Highest: highest}
		n.Noisy = max(n.Average, n.Highest) > e.Plan.Others
		return n
	}
}
