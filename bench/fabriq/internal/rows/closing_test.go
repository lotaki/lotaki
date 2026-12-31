package rows

import (
	"context"
	"errors"
	"slices"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/xraph/fabriq/core/livequery"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// Whatever a row fails with, and wherever, a closing that fails too only adds
// its text. When nothing else failed, it's the closing that counts.
func TestClosingNeverHidesTheFirstFailure(t *testing.T) {
	e, _ := play(t)
	for _, kind := range []must.Kind{"", must.Slow, must.Lost, must.Broke, must.Wrong} {
		fails := func() {
			if kind != "" {
				must.Stop(kind, "the first one")
			}
		}
		once := func() map[string]float64 { fails(); return map[string]float64{"a": 1} }
		nth := func(want int64) Work {
			calls := int64(0)
			return Work{Op: func(*measure.Call) {
				if calls++; calls > want {
					fails()
				}
			}}
		}
		for name, w := range map[string]Work{
			"once": {Once: once}, "check": {Op: nap, Check: once}, "rest": {Op: nap, Rest: fails}, "warm-up": nth(0), "round": nth(20),
		} {
			for _, closing := range []must.Kind{"", must.Slow, must.Broke, must.Wrong} {
				closed := 0
				w.Close = func() {
					if closed++; closing != "" {
						must.Stop(closing, "the closing one")
					}
				}
				row, _ := run(e, Case{ID: "x", Most: 20, Open: func(*Env) Work { return w }})
				if strings.Contains(row.Wrong, "it couldn't keep up: ") {
					continue // another program had the machine
				}
				want := kind
				if kind == "" {
					want = closing
				}
				if closed != 1 || row.Kind != want || strings.Contains(row.Wrong, "the first one") != (kind != "") || strings.Contains(row.Wrong, "the closing one") != (closing != "") ||
					strings.Contains(row.Wrong, "closing it failed too: ") != (kind != "" && closing != "") || (row.Middle != nil) != (want == "") {
					t.Errorf("%s fails with %q and closing with %q: closed %d times, %q: %s", name, kind, closing, closed, row.Kind, row.Wrong)
				}
				if lost := row.Lost > 0; lost != (kind == must.Lost) {
					t.Errorf("%s fails with %q: %d changes lost", name, kind, row.Lost)
				}
			}
		}
	}
}

// Being told to stop while a good row is closed leaves no result, and it doesn't
// take the place of a wrong answer.
func TestAStopDuringTheClosing(t *testing.T) {
	for kind, want := range map[must.Kind]must.Kind{"": must.Stopped, must.Wrong: must.Wrong, must.Broke: must.Broke} {
		e, _ := play(t)
		ctx, stop := context.WithCancel(t.Context())
		e.Ctx = ctx
		row, _ := run(e, Case{ID: "x", Open: func(*Env) Work {
			return Work{Close: stop, Once: func() map[string]float64 {
				if kind != "" {
					must.Stop(kind, "the first one")
				}
				return nil
			}}
		}})
		if row.Kind != want || !strings.Contains(row.Wrong, "the run was stopped") {
			t.Errorf("%q and then a stop: %q: %s", kind, row.Kind, row.Wrong)
		}
	}
}

// A row that opens a fabriq of its own closes it itself, and that may fail after
// a wrong answer or after a change that never arrived.
func TestARowThatClosesItsOwnFabriq(t *testing.T) {
	old := patience
	defer func() { patience = old }()
	patience = 2 * time.Second
	for name, c := range map[string]struct {
		spoil func(*world)
		want  must.Kind
	}{
		"right": {func(*world) {}, must.Broke},
		"wrong": {func(w *world) { w.snapshot = func(r []livequery.Row) []livequery.Row { slices.Reverse(r); return r } }, must.Wrong},
		"deaf and wrong": {func(w *world) {
			w.deaf = func(view int) bool { return view == 0 }
			w.delta = func(d *livequery.LiveDelta) { d.Version++ }
		}, must.Wrong},
		"deaf": {func(w *world) { w.deaf = func(int) bool { return true } }, must.Lost},
	} {
		e, w := play(t)
		c.spoil(w)
		var closed atomic.Int64 // one that fails doesn't keep the others from closing
		w.closers = []func(){func() { closed.Add(1); must.Do(errBroken) }, func() { closed.Add(1); must.True(false, "the second one is stuck") }}
		row, _ := run(e, named(t, "live/clients"))
		if row.Kind != c.want || !strings.Contains(row.Wrong, errBroken.Error()) || strings.Contains(row.Wrong, "closing it failed too: ") != (name != "right") {
			t.Errorf("%s: %q: %s", name, row.Kind, row.Wrong)
		}
		if closed.Load() != 2 || !strings.Contains(row.Wrong, "the second one is stuck") {
			t.Errorf("%s: %d of 2 were closed: %s", name, closed.Load(), row.Wrong)
		}
		if name == "deaf" && (row.Lost != 1 || !strings.Contains(row.Wrong, "a change never arrived")) {
			t.Errorf("%d changes lost: %s", row.Lost, row.Wrong)
		}
	}
}

// The views wait together, so many that hear nothing take no longer than one.
func TestDeafViewsShareTheirWait(t *testing.T) {
	old := patience
	defer func() { patience = old }()
	patience = time.Second
	e, w := play(t)
	w.deaf = func(int) bool { return true }
	begin := time.Now()
	row, _ := run(e, named(t, "live/clients"))
	if took := time.Since(begin); row.Kind != must.Lost || took > 6*time.Second {
		t.Errorf("%q after %v: %s", row.Kind, took, row.Wrong)
	}
}

func TestEverybodyHasToHear(t *testing.T) {
	lost, broke, wrong := must.Error(must.Lost, "silence"), errors.New("it closed"), must.Error(must.Wrong, "it lied")
	for name, c := range map[string]struct {
		never []error
		want  must.Kind
		says  []string
	}{
		"all heard":          {[]error{nil, nil}, "", nil},
		"one didn't":         {[]error{nil, lost}, must.Lost, []string{"1 of 2 live views", "silence"}},
		"another broke down": {[]error{broke, lost, nil}, must.Broke, []string{"2 of 3 live views", "silence"}},
		"one only broke":     {[]error{broke}, must.Broke, []string{"1 of 1 live views", "it closed"}},
		"a wrong one":        {[]error{lost, wrong}, must.Wrong, []string{"2 of 2 live views", "silence"}},
	} {
		err := must.Catch(func() { everybody(slices.Clone(c.never)) })
		if must.Of(err) != c.want || must.Has(err, must.Lost) != slices.Contains(c.never, lost) {
			t.Errorf("%s: %q: %v", name, must.Of(err), err)
		}
		for _, says := range c.says {
			if !strings.Contains(err.Error(), says) {
				t.Errorf("%s: %q isn't in %v", name, says, err)
			}
		}
	}
	e, _ := play(t)
	row, _ := run(e, Case{ID: "x", Open: func(*Env) Work {
		return Work{Once: func() map[string]float64 { everybody([]error{broke, lost}); return nil }}
	}})
	if row.Kind != must.Broke || row.Lost != 1 {
		t.Errorf("%q, %d changes lost", row.Kind, row.Lost)
	}
}

// disk is a Docker whose containers read a bit more each time it's asked.
type disk struct{ asked, until int }

func (r *disk) Do(a box.Ask) string {
	if a.Do != "reads" {
		return quiet{}.Do(a)
	}
	r.asked++
	must.True(r.until == 0 || r.asked <= r.until, "no such file")
	return "8:0 rbytes=" + strings.Repeat("9", r.asked) + " wbytes=1"
}

func (*disk) Address(string, string) string { return "" }

// The rows with totals say how much was read from the disk in each half.
func TestWhatARowReadsFromTheDisk(t *testing.T) {
	for _, c := range Pick("totals", "") {
		if engine := strings.Split(c.ID, "/")[1]; c.Reads != engine {
			t.Errorf("%s looks at the disk of %q", c.ID, c.Reads)
		}
	}
	measured := func(boxes *disk, engine string) result.Round {
		e := still(t, nobodyElse)
		e.E = stack.Find(boxes, stack.Shape{Form: stack.FormTotals})
		e.Plan.Rounds = 1
		_, rounds := run(e, Case{ID: "x", Reads: engine, Open: func(*Env) Work { return Work{Op: nap} }})
		return rounds[0]
	}
	if r := measured(&disk{}, "postgres"); r.Read["closed"] != 90 || r.Read["steady"] != 9000 {
		t.Errorf("read %v", r.Read)
	}
	if r := measured(&disk{until: 3}, "postgres"); r.Read["closed"] != 90 || len(r.Read) != 1 {
		t.Errorf("the last one is unknown, and it read %v", r.Read)
	}
	if r := measured(&disk{}, ""); len(r.Read) != 0 {
		t.Errorf("nobody asked, and it read %v", r.Read)
	}
}

// Every change that a call waited for in vain is counted, in the warm-up too, and
// also when other calls failed in a worse way.
func TestLostChangesOfTheWarmUpAreCounted(t *testing.T) {
	e := still(t, nobodyElse)
	row, _ := run(e, Case{ID: "x", Most: 20, Open: func(*Env) Work {
		return Work{Op: func(c *measure.Call) {
			if c.N < 7 {
				must.Stop(must.Lost, "a change never arrived")
			}
			must.True(c.N > 9, "broken")
		}}
	}})
	if row.Kind != must.Broke || row.Lost != 7 {
		t.Errorf("%q, %d changes lost: %s", row.Kind, row.Lost, row.Wrong)
	}
}
