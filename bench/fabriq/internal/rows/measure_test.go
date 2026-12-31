package rows

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"slices"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// still has a Mac where nobody else does anything, unless busy says otherwise.
func still(t *testing.T, busy func() float64) *Env {
	old := Figures
	t.Cleanup(func() { Figures = old })
	Figures = box.Figures{"load": func() float64 { return 1 }, "busy": busy}
	e := reviewEnv(t)
	e.F = &stack.Fabric{Errs: make(chan error, 8)}
	e.Plan.Length, e.Plan.Rounds = 20*time.Millisecond, 3
	return e
}

func nobodyElse() float64 { return 0 }

// run measures a Case and gives its row and the rounds in the file.
func run(e *Env, c Case) (result.Row, []result.Round) {
	var file bytes.Buffer
	row := e.measure(c, result.NewFile(&file, "x"))
	var rounds []result.Round
	for in := json.NewDecoder(&file); ; {
		var l result.Line
		if err := in.Decode(&l); errors.Is(err, io.EOF) {
			return row, rounds
		}
		rounds = append(rounds, *l.Round)
	}
}

func nap(*measure.Call) { time.Sleep(100 * time.Microsecond) }

func TestMeasureKeepsWhatItMeasured(t *testing.T) {
	e := still(t, nobodyElse)
	e.Plan.Try = true
	rests, closed := 0, 0
	row, rounds := run(e, Case{ID: "x", Row: "what", Clients: 2, Open: func(*Env) Work {
		return Work{Op: nap, Rest: func() { rests++ }, Check: func() map[string]float64 { return map[string]float64{"right": 1} }, Close: func() { closed++ }}
	}})
	if row.ID != "x" || row.Row != "what" || row.Form != "pg" || !row.Try || row.Clients != 2 || row.Rounds != 3 || row.Noisy != 0 || row.Wrong != "" || row.Checks["right"] != 1 {
		t.Errorf("got %+v", row)
	}
	if rests != 7 || closed != 1 { // after the warm-up and after each half
		t.Errorf("rested %d times and closed %d times", rests, closed)
	}
	if len(rounds) != 3 {
		t.Fatalf("there are %d rounds", len(rounds))
	}
	for i, r := range rounds {
		if r.N != i+1 || r.Closed.Mode != "closed" || r.Steady.Mode != "steady" || r.Closed.Calls == 0 || r.Steady.Calls == 0 || r.Before != 1 || r.After != 1 || len(r.Noise) != 2 || r.Memory["fabriq"] == 0 {
			t.Errorf("round %d is %+v with %+v and %+v", i, r, r.Closed, r.Steady)
		}
	}
	e.Plan.Try = false
	if row, _ := run(e, Case{ID: "x", Correct: true, Open: func(*Env) Work { return Work{Op: nap} }}); row.Rounds != 1 || row.Try {
		t.Errorf("a test of correctness took %d rounds", row.Rounds)
	}
}

func TestMeasureStopsAtAMistake(t *testing.T) {
	e := still(t, nobodyElse)
	e.Plan.WarmUp, e.Plan.Length = 900*time.Millisecond, 900*time.Millisecond // but five calls are enough
	for from, want := range map[int64]struct {
		text   string
		rounds int
	}{3: {"calls failed in the warm-up, the first with: ", 0}, 8: {"calls failed, the first with: ", 1}, 18: {"calls failed, the first with: ", 2}} {
		var calls atomic.Int64
		row, rounds := run(e, Case{ID: "x", Most: 5, Open: func(*Env) Work {
			return Work{Op: func(c *measure.Call) {
				nap(c)
				must.True(calls.Add(1) < from, "a wrong answer")
			}}
		}})
		if !strings.Contains(row.Wrong, want.text) || !strings.Contains(row.Wrong, "a wrong answer") || row.Middle != nil || len(rounds) != want.rounds {
			t.Errorf("wrong from call %d on gave %q after %d rounds, want %q after %d", from, row.Wrong, len(rounds), want.text, want.rounds)
		}
	}
	// The closed half is wrong, so there is no steady one and no other round.
	halves := 0
	row, rounds := run(e, Case{ID: "x", Most: 1, Open: func(*Env) Work {
		return Work{Op: func(c *measure.Call) {
			if halves++; halves == 2 {
				must.True(false, "wrong")
			}
		}}
	}})
	if row.Wrong == "" || len(rounds) != 1 || rounds[0].Steady != nil || halves != 2 {
		t.Errorf("after %d halves: %q with %d rounds", halves, row.Wrong, len(rounds))
	}
	for want, open := range map[string]func(*Env) Work{
		"it doesn't open": func(*Env) Work { must.Do(errors.New("it doesn't open")); return Work{} },
		"the end is wrong": func(*Env) Work {
			return Work{Op: nap, Check: func() map[string]float64 { must.Do(errors.New("the end is wrong")); return nil }}
		},
		"after the half": func(*Env) Work { return Work{Op: nap, Rest: func() { must.Do(errors.New("after the half")) }} },
		"once is wrong": func(*Env) Work {
			return Work{Once: func() map[string]float64 { must.Do(errors.New("once is wrong")); return nil }}
		},
	} {
		if row, _ := run(e, Case{ID: "x", Open: open}); !strings.Contains(row.Wrong, want) || row.Middle != nil {
			t.Errorf("got %q with %v, want %q", row.Wrong, row.Middle, want)
		}
	}
}

// What goes wrong in fabriq's worker counts, whenever it happens, and also when
// the row opens fabriq again in its rest.
func TestTroubleInTheWorkerSpoilsTheRow(t *testing.T) {
	for name, open := range map[string]func(*Env) Work{
		"in a call": func(e *Env) Work {
			return Work{Op: func(*measure.Call) {
				time.Sleep(5 * time.Millisecond)
				select {
				case e.F.Errs <- errors.New("the worker fell over"):
				default:
				}
			}, Rest: func() { e.F = &stack.Fabric{Errs: make(chan error, 1)} }}
		},
		"in the rest": func(e *Env) Work {
			return Work{Op: nap, Rest: func() { e.F.Errs <- errors.New("the worker fell over") }}
		},
		"in a whole round": func(e *Env) Work {
			return Work{Once: func() map[string]float64 { e.F.Errs <- errors.New("the worker fell over"); return nil }}
		},
	} {
		if row, _ := run(still(t, nobodyElse), Case{ID: "x", Open: open}); !strings.Contains(row.Wrong, "the worker fell over") {
			t.Errorf("%s: %+v", name, row)
		}
	}
}

func TestRowsWithoutCalls(t *testing.T) {
	e := still(t, nobodyElse)
	whole := Case{ID: "x", Open: func(*Env) Work { return Work{Once: func() map[string]float64 { return map[string]float64{"ms": 5} }} }}
	if row, rounds := run(e, whole); row.Middle["ms"].Middle != 5 || row.Rounds != 3 || rounds[0].Closed != nil || len(rounds[0].Noise) != 1 {
		t.Errorf("got %+v and %+v", row, rounds)
	}
	e.Plan.Rates = map[string]float64{"x": 5}
	if row, _ := run(e, whole); !strings.Contains(row.Wrong, "it has no steady half") {
		t.Errorf("a rate for nothing gave %+v", row)
	}
	e.Plan.Rates = nil
	old := longest
	defer func() { longest = old }()
	longest = 10 * time.Millisecond
	hang := func(*Env) Work { return Work{Once: func() map[string]float64 { time.Sleep(time.Second); return nil }} }
	if row, _ := run(e, Case{ID: "x", Open: hang}); !strings.Contains(row.Wrong, "didn't end in 10ms") {
		t.Errorf("a round that hangs gave %+v", row)
	}
}

// worked is a Docker whose containers have used some core-seconds each.
type worked struct{ seconds func() float64 }

func (u worked) Do(box.Ask) string {
	return fmt.Sprintf("usage_usec %d\nuser_usec 1", int(u.seconds()*1e6))
}
func (worked) Address(string, string) string { return "" }

// The Mac counts once a second, like here. One second of the four is loud, and
// what the containers do is this tool's own work.
func TestTheHighestSecond(t *testing.T) {
	start := time.Now()
	second := func() int { return int(time.Since(start).Seconds()) }
	containers := func() float64 { return 40 * float64(second()) }
	e := still(t, func() float64 {
		others := 1 * float64(second())
		if second() >= 3 {
			others += 9
		}
		return others + containers()
	})
	e.E = stack.Find(worked{containers}, stack.Shape{Form: "pg", Memory: 100})
	e.Plan.Length = time.Second
	stop := e.watch()
	time.Sleep(3500 * time.Millisecond)
	got := stop()
	if got.Average < 1.5 || got.Average > 5 || got.Highest < 7 || got.Highest > 12 || !got.Noisy {
		t.Errorf("got %+v, and it's 1 core with 10 in one second", got)
	}
	e.Plan.Others = 20
	if stop := e.watch(); stop().Noisy {
		t.Error("the limit doesn't count")
	}
	if got := (moment{at: start, busy: 1, ours: 5}).since(moment{at: start.Add(-time.Second)}); got != 0 {
		t.Errorf("others can't use less than nothing: %v", got)
	}
}

// Each half is looked at alone, and so is the warm-up.
func TestNoiseIsNoticedWhereverItIs(t *testing.T) {
	for loud, want := range map[int]string{1: "warm-up", 2: "closed", 3: "steady"} {
		half, busy := 0, 0.0
		e := still(t, func() float64 { return busy })
		e.Plan.Rounds, e.Plan.WarmUp = 1, 20*time.Millisecond
		var in atomic.Bool
		row, rounds := run(e, Case{ID: "x", Most: 1, Open: func(*Env) Work {
			return Work{Op: func(*measure.Call) {
				if half++; half == loud {
					busy += 50
				}
				in.Store(true)
				time.Sleep(20 * time.Millisecond)
			}}
		}})
		got := map[string]bool{"warm-up": row.WarmUp.Noisy, "closed": rounds[0].Noise["closed"].Noisy, "steady": rounds[0].Noise["steady"].Noisy}
		for what, noisy := range got {
			if noisy != (what == want) {
				t.Errorf("the %s was loud, and %s is noisy: %v", want, what, noisy)
			}
		}
		if (row.Noisy == 1) != (loud > 1) || rounds[0].Noisy != (loud > 1) {
			t.Errorf("the %s was loud, and %d rounds are noisy", want, row.Noisy)
		}
	}
}

func TestNamesOfARun(t *testing.T) {
	tests := names(correctIn("pg"))
	if len(tests) != 6 || slices.ContainsFunc(tests, func(id string) bool { return !result.IsTest(id) }) {
		t.Errorf("the tests of correctness are %v", tests)
	}
	for _, c := range All() {
		if c.Correct != result.IsTest(c.ID) {
			t.Errorf("the report would take %s for something else", c.ID)
		}
	}
	if got := names(correctIn("totals")); got == nil || len(got) != 0 {
		t.Errorf("totals have %v", got)
	}
}
