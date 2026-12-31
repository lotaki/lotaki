package rows

import (
	"context"
	"encoding/json"
	"errors"
	"math/rand/v2"
	"net"
	"slices"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/xraph/fabriq/core/livequery"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// A slow row must not be forced up to 0.1 calls/s when its steady share is
// lower and one call fits in a half. With 60s halves and 12s calls (0.083/s),
// 70% is 0.0583/s, not 0.1/s (120%).
func TestReview5NoMoreThanTheShare(t *testing.T) {
	e := &Env{Plan: Plan{Length: 60 * time.Second, Share: 0.7}}
	got := e.rate(Case{ID: "totals/postgres/1"}, measure.Round{PerSecond: 1.0 / 12.0})
	if got > 0.06 || got < 0.05 {
		t.Errorf("expected ~0.0583/s for 60s half at 70%% of 0.0833/s, got %g", got)
	}
	// When even 70% is below one call per half, the floor is 1/length (not 0.1).
	floorGot := e.rate(Case{ID: "totals/postgres/1"}, measure.Round{PerSecond: 1.0 / 90.0})
	wantFloor := 1.0 / 60.0
	if floorGot != wantFloor {
		t.Errorf("expected floor %g/s for 60s half, got %g", wantFloor, floorGot)
	}
}

// A worker that broke down while a live view was waiting must be reported as
// broke down, not lost, and must record 0 lost changes.
func TestReview5AWorkerThatFellOverLosesNothing(t *testing.T) {
	old := patience
	patience = 50 * time.Millisecond
	defer func() { patience = old }()

	e, w := play(t)
	e.Plan.WarmUp = 200 * time.Millisecond
	e.Plan.Length = 200 * time.Millisecond
	w.deaf = func(int) bool { return true }
	e.F.Errs = make(chan error, 1)
	e.F.Errs <- errors.New("redis connection lost")

	var buf strings.Builder
	row := e.measure(Case{ID: "live/delay", Row: "delay", Forms: []string{stack.FormFull}, Open: liveDelay}, result.NewFile(&buf, "r"))
	if row.Kind != must.Broke || row.Lost != 0 {
		t.Errorf("broken engine reported kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Broke, row.Wrong)
	}
}

// A change that arrives after patience (but within the second wait window) is
// too slow, not lost.
func TestReview5LateIsNotLost(t *testing.T) {
	old := patience
	patience = 60 * time.Millisecond
	defer func() { patience = old }()

	e, w := play(t)
	e.Plan.WarmUp = 200 * time.Millisecond
	e.Plan.Length = 200 * time.Millisecond
	w.lag["live"] = 90 * time.Millisecond // after first 60ms wait, before second 60ms wait

	var buf strings.Builder
	row := e.measure(Case{ID: "live/delay", Row: "delay", Open: liveDelay}, result.NewFile(&buf, "r"))
	if row.Kind != must.Slow || row.Lost != 0 {
		t.Errorf("late change reported kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Slow, row.Wrong)
	}
}

// A row whose Close hangs must end with must.Slow instead of blocking forever.
func TestReview5AClosingThatHangsEnds(t *testing.T) {
	old := closeLimit
	closeLimit = 50 * time.Millisecond
	defer func() { closeLimit = old }()

	e, _ := play(t)
	block := make(chan struct{})
	defer close(block)
	done := make(chan result.Row, 1)
	var buf strings.Builder
	go func() {
		done <- e.measure(Case{
			ID: "hang/close",
			Open: func(*Env) Work {
				return Work{
					Once:  func() map[string]float64 { return map[string]float64{"n": 1} },
					Close: func() { <-block },
				}
			},
		}, result.NewFile(&buf, "r"))
	}()
	select {
	case row := <-done:
		if row.Kind != must.Slow {
			t.Errorf("hung Close gave kind=%q (want %q): %s", row.Kind, must.Slow, row.Wrong)
		}
	case <-time.After(3 * time.Second):
		t.Fatalf("measure hung waiting for Close")
	}
}

// live/delay Close must cancel its context before calling end().
func TestReview5LiveDelayStopsBeforeEnd(t *testing.T) {
	e, _ := play(t)
	var ctxWasDone bool
	e.live = func(ctx context.Context, _ *stack.Fabric, _ livequery.LiveQuery) (livequery.Snapshot, <-chan livequery.LiveDelta, func(), error) {
		ch := make(chan livequery.LiveDelta)
		return livequery.Snapshot{}, ch, func() { ctxWasDone = ctx.Err() != nil }, nil
	}
	w := liveDelay(e)
	w.Close()
	if !ctxWasDone {
		t.Errorf("liveDelay called end() before cancelling ctx")
	}
}

// awaitChange reports must.Stopped when ctx is cancelled before giving up as lost.
func TestReview5AwaitChangeStopped(t *testing.T) {
	ctx, cancel := context.WithCancel(t.Context())
	cancel()
	err := must.Catch(func() {
		awaitChange(ctx, time.Millisecond, nil, func(time.Duration) bool { return false })
	})
	if must.Of(err) != must.Stopped {
		t.Errorf("cancelled awaitChange gave %q: %v", must.Of(err), err)
	}
}

// A round failure followed by a broken-engine error during rest must be
// classified as broke down with 0 lost changes.
func TestReview5RoundRestTroubleClearsLost(t *testing.T) {
	e, _ := play(t)
	e.Plan.WarmUp = 40 * time.Millisecond
	e.Plan.Length = 40 * time.Millisecond
	e.F.Errs = make(chan error, 1)
	var inRound bool
	var buf strings.Builder
	row := e.measure(Case{
		ID:    "round/trouble",
		Row:   "round trouble",
		Forms: []string{stack.FormPostgres},
		Open: func(*Env) Work {
			return Work{
				Op: func(*measure.Call) {
					if inRound {
						must.Stop(must.Lost, "a change never arrived")
					}
				},
				Rest: func() {
					if !inRound {
						inRound = true
						return
					}
					e.F.Errs <- errors.New("worker crashed")
				},
			}
		},
	}, result.NewFile(&buf, "r"))
	if row.Kind != must.Broke || row.Lost != 0 {
		t.Errorf("expected broke down and 0 lost, got kind=%q lost=%d: %s", row.Kind, row.Lost, row.Wrong)
	}
}

// checkTrouble falls back safely when called outside e.measure.
func TestReview5CheckTroubleFallback(t *testing.T) {
	if err := (&Env{}).checkTrouble(); err != nil {
		t.Errorf("empty Env returned %v", err)
	}
	e, _ := play(t)
	e.F.Errs = make(chan error, 1)
	if err := e.checkTrouble(); err != nil {
		t.Errorf("healthy Env returned %v", err)
	}
	e.F.Errs <- errors.New("boom")
	if err := e.checkTrouble(); err == nil || !strings.Contains(err.Error(), "boom") {
		t.Errorf("expected boom, got %v", err)
	}
}

// liveClients opens a Fabric without a worker while e.F runs the worker.
// Both e.F's trouble and f's trouble must be checked and memoized so multiple
// views never report lost changes when the engine broke down.
func TestReview5LiveClientsChecksWorkerTrouble(t *testing.T) {
	old := patience
	patience = 40 * time.Millisecond
	defer func() { patience = old }()

	e, w := play(t)
	w.deaf = func(int) bool { return true }
	e.F.Errs = make(chan error, 1)
	e.F.Errs <- errors.New("relay crashed")

	var buf strings.Builder
	row := e.measure(named(t, "live/clients"), result.NewFile(&buf, "r"))
	if row.Kind != must.Broke || row.Lost != 0 {
		t.Errorf("live/clients with crashed e.F worker gave kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Broke, row.Wrong)
	}

	// Also when f itself has one error across multiple deaf views on board 0.
	e2, w2 := play(t)
	w2.deaf = func(int) bool { return true }
	e2.open = func(want stack.Want) *stack.Fabric {
		f := w2.open(want)
		f.Errs = make(chan error, 1)
		f.Errs <- errors.New("local view error")
		return f
	}
	var buf2 strings.Builder
	row2 := e2.measure(named(t, "live/clients"), result.NewFile(&buf2, "r"))
	if row2.Kind != must.Broke || row2.Lost != 0 {
		t.Errorf("live/clients with single f.Errs error gave kind=%q lost=%d (want %q and 0): %s", row2.Kind, row2.Lost, must.Broke, row2.Wrong)
	}
}

// rest() must see an error that e.checkTrouble() already drained and memoized.
func TestReview5RestPreservesMemoizedTrouble(t *testing.T) {
	e, _ := play(t)
	e.Plan.WarmUp = 20 * time.Millisecond
	e.Plan.Length = 20 * time.Millisecond
	e.F.Errs = make(chan error, 1)
	e.F.Errs <- errors.New("early worker error")
	var buf strings.Builder
	row := e.measure(Case{
		ID:    "memoized/rest",
		Row:   "memoized rest",
		Forms: []string{stack.FormPostgres},
		Open: func(e *Env) Work {
			return Work{
				Op: func(c *measure.Call) {
					if c.N == 0 {
						// Drain F.Errs into the row-scoped memoized check without aborting Op.
						_ = e.checkTrouble()
					}
				},
			}
		},
	}, result.NewFile(&buf, "r"))
	if row.Kind != must.Broke || !strings.Contains(row.Wrong, "early worker error") {
		t.Errorf("rest() forgot memoized trouble: kind=%q wrong=%q", row.Kind, row.Wrong)
	}
}

type deadRedisBoxes struct{ addr string }

func (d deadRedisBoxes) Do(a box.Ask) string { return quiet{}.Do(a) }
func (d deadRedisBoxes) Address(name, _ string) string {
	if strings.HasSuffix(name, "redis") {
		return d.addr
	}
	return ""
}

// In the full form, a dead Redis must classify a silent live view as broke down
// even if F.Errs has not received a worker error yet.
func TestReview5LiveDelayChecksRedisInFullForm(t *testing.T) {
	old := patience
	patience = 40 * time.Millisecond
	defer func() { patience = old }()

	ln := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	addr := ln.Addr().String()
	_ = ln.Close() // closed port guarantees immediate connection refusal

	e, w := play(t)
	e.Plan.Shape.Form = stack.FormFull
	e.E = stack.Find(deadRedisBoxes{addr: addr}, stack.Shape{Form: stack.FormFull, Memory: 100})
	e.Plan.WarmUp = 200 * time.Millisecond
	e.Plan.Length = 200 * time.Millisecond
	w.deaf = func(int) bool { return true }

	var buf strings.Builder
	row := e.measure(Case{ID: "live/delay", Row: "delay", Forms: []string{stack.FormFull}, Open: liveDelay}, result.NewFile(&buf, "r"))
	if row.Kind != must.Broke || row.Lost != 0 {
		t.Errorf("dead Redis in full form gave kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Broke, row.Wrong)
	}
}

// Cover checkEngine fallback paths, Reopen, connect, child, and follow hang-up.
func TestRowsHelpersCoverage(t *testing.T) {
	if err := (&Env{}).checkEngine(); err != nil {
		t.Errorf("empty Env.checkEngine() = %v", err)
	}
	e, _ := play(t)
	e.F.Errs = make(chan error, 1)
	e.F.Errs <- errors.New("worker down")
	if err := e.checkEngine(); err == nil || !strings.Contains(err.Error(), "worker down") {
		t.Errorf("expected worker down, got %v", err)
	}
	ln := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	closedAddr := ln.Addr().String()
	_ = ln.Close()
	eFull := &Env{Ctx: t.Context(), E: stack.Find(deadRedisBoxes{addr: closedAddr}, stack.Shape{Form: stack.FormFull})}
	if err := eFull.checkEngine(); err == nil {
		t.Error("checkEngine fallback with dead Redis returned nil")
	}

	e2, w2 := play(t)
	before := w2.opened
	e2.Reopen()
	if w2.opened != before+1 {
		t.Errorf("Reopen did not open a new Fabric: %d -> %d", before, w2.opened)
	}
	cmd := e2.child("serve")
	if !slices.Contains(cmd.Env, ChildEnv+"=serve") {
		t.Errorf("child env missing %s=serve: %v", ChildEnv, cmd.Env)
	}
	e2.connect()
	if e2.below == nil || e2.open == nil || e2.live == nil || e2.updates == nil {
		t.Errorf("connect left nil hooks on Env")
	}

	// Verify correct() wires dropBacklog for kill.
	killCases := Pick(stack.FormPostgres, "^correct/kill$")
	if len(killCases) != 1 {
		t.Fatalf("expected 1 correct/kill case, got %d", len(killCases))
	}
	e3, w3 := play(t)
	killCases[0].Open(e3).Rest()
	if w3.skipped != 1 {
		t.Errorf("correct/kill Rest expected skip() once, got %d", w3.skipped)
	}

	// Verify look.follow triggers hang-up before settled closes.
	settled := make(chan struct{})
	opened := 0
	l := look(func() (*view, <-chan livequery.LiveDelta, func()) {
		opened++
		if opened == 2 {
			close(settled)
		}
		return &view{ids: []string{"a"}}, make(chan livequery.LiveDelta), func() {}
	})
	_, _, end, hangUps := l.follow(rand.New(rand.NewPCG(1, 2)), settled)
	end()
	if hangUps < 1 {
		t.Errorf("expected at least 1 hang-up, got %d", hangUps)
	}
}

// Warm-up failures that are worse than broke down (such as wrong answer) must
// never be downgraded when checkEngine also reports an error.
func TestReview6WarmUpPreservesWrongAndClearsLostOnTrouble(t *testing.T) {
	t.Run("wrong without lost stays wrong", func(t *testing.T) {
		e, _ := play(t)
		e.F.Errs = make(chan error, 1)
		e.F.Errs <- errors.New("worker crashed")
		var buf strings.Builder
		row := e.measure(Case{
			ID:    "warm/wrong",
			Row:   "warm wrong",
			Forms: []string{stack.FormPostgres},
			Open: func(*Env) Work {
				return Work{Op: func(*measure.Call) {
					must.Right(false, "bad value")
				}}
			},
		}, result.NewFile(&buf, "r"))
		if row.Kind != must.Wrong || row.Lost != 0 {
			t.Errorf("got kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Wrong, row.Wrong)
		}
	})

	t.Run("wrong with earlier lost stays wrong and clears lost", func(t *testing.T) {
		e, _ := play(t)
		e.F.Errs = make(chan error, 1)
		e.F.Errs <- errors.New("worker crashed")
		var buf strings.Builder
		row := e.measure(Case{
			ID:    "warm/wrong-and-lost",
			Row:   "warm wrong and lost",
			Forms: []string{stack.FormPostgres},
			Open: func(*Env) Work {
				return Work{Op: func(c *measure.Call) {
					if c.N == 0 {
						must.Stop(must.Lost, "silence")
					}
					must.Right(false, "bad value")
				}}
			},
		}, result.NewFile(&buf, "r"))
		if row.Kind != must.Wrong || row.Lost != 0 {
			t.Errorf("got kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Wrong, row.Wrong)
		}
	})

	t.Run("lost becomes broke on engine trouble", func(t *testing.T) {
		e, _ := play(t)
		e.F.Errs = make(chan error, 1)
		e.F.Errs <- errors.New("worker crashed")
		var buf strings.Builder
		row := e.measure(Case{
			ID:    "warm/lost",
			Row:   "warm lost",
			Forms: []string{stack.FormPostgres},
			Open: func(*Env) Work {
				return Work{Op: func(*measure.Call) {
					must.Stop(must.Lost, "silence")
				}}
			},
		}, result.NewFile(&buf, "r"))
		if row.Kind != must.Broke || row.Lost != 0 {
			t.Errorf("got kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Broke, row.Wrong)
		}
	})

	t.Run("rest fails cleanly when Fabric is closed before or during rest", func(t *testing.T) {
		e1, _ := play(t)
		e1.Plan.WarmUp = 20 * time.Millisecond
		e1.Plan.Length = 20 * time.Millisecond
		var buf1 strings.Builder
		row1 := e1.measure(Case{
			ID: "rest/nil-before",
			Open: func(e *Env) Work {
				return Work{Op: func(*measure.Call) {
					e.F = nil
				}}
			},
		}, result.NewFile(&buf1, "r"))
		if row1.Kind != must.Broke || !strings.Contains(row1.Wrong, "fabriq isn't open") {
			t.Errorf("nil before rest gave kind=%q wrong=%q", row1.Kind, row1.Wrong)
		}

		e2, _ := play(t)
		e2.Plan.WarmUp = 20 * time.Millisecond
		e2.Plan.Length = 20 * time.Millisecond
		var buf2 strings.Builder
		row2 := e2.measure(Case{
			ID: "rest/nil-after",
			Open: func(e *Env) Work {
				return Work{
					Op:   func(*measure.Call) {},
					Rest: func() { e.F = nil },
				}
			},
		}, result.NewFile(&buf2, "r"))
		if row2.Kind != must.Broke || !strings.Contains(row2.Wrong, "fabriq isn't open") {
			t.Errorf("nil after rest gave kind=%q wrong=%q", row2.Kind, row2.Wrong)
		}
	})
}

// A genuine lost change in live/delay during a timed round must stay must.Lost
// with Lost > 0 even when liveDelay.Rest detects the uncommitted want state.
func TestReview6LiveDelayGenuineLostInRound(t *testing.T) {
	old := patience
	patience = 40 * time.Millisecond
	defer func() { patience = old }()

	e, w := play(t)
	e.Plan.WarmUp = 40 * time.Millisecond
	e.Plan.Length = 120 * time.Millisecond
	var drop atomic.Bool
	w.deaf = func(int) bool { return drop.Load() }
	base := named(t, "live/delay")
	var buf strings.Builder
	row := e.measure(Case{
		ID:    base.ID,
		Row:   base.Row,
		Forms: base.Forms,
		Open: func(e *Env) Work {
			work := base.Open(e)
			origRest := work.Rest
			work.Rest = func() {
				origRest()
				drop.Store(true) // turn deaf after warm-up passes
			}
			return work
		},
	}, result.NewFile(&buf, "r"))
	if row.Kind != must.Lost || row.Lost == 0 {
		t.Errorf("live/delay genuine lost in round gave kind=%q lost=%d (want %q and >=1): %s", row.Kind, row.Lost, must.Lost, row.Wrong)
	}
}

// typing's double wait must finish well before measure.Limit and 2*measure.Limit
// so a genuinely lost edit is reported as must.Lost rather than tally.stuck().
func TestReview6TypingLostDoesNotRaceWithStuck(t *testing.T) {
	oldLimit, oldTyping := measure.Limit, typingLimit
	if typingLimit > measure.Limit/2 {
		t.Fatalf("typingLimit (%v) exceeds measure.Limit/2 (%v), so double wait races with tally.stuck()", typingLimit, measure.Limit/2)
	}
	measure.Limit = 200 * time.Millisecond
	typingLimit = oldTyping * measure.Limit / oldLimit
	defer func() {
		measure.Limit = oldLimit
		typingLimit = oldTyping
	}()

	e, w := play(t)
	e.Plan.WarmUp = 150 * time.Millisecond
	e.Plan.Length = 150 * time.Millisecond
	w.letter = func(reader int, b []byte) [][]byte {
		if reader == 0 {
			return nil
		}
		return [][]byte{b}
	}
	var buf strings.Builder
	row := e.measure(named(t, "typing"), result.NewFile(&buf, "r"))
	if row.Kind != must.Lost || row.Lost == 0 {
		t.Errorf("typing lost gave kind=%q lost=%d (want %q and >=1): %s", row.Kind, row.Lost, must.Lost, row.Wrong)
	}
}

// live/clients must share the first and second wait deadlines across views so
// a late view arriving after another late view reports too slow, not lost.
func TestReview6LiveClientsSharedDeadlines(t *testing.T) {
	old := patience
	patience = 60 * time.Millisecond
	defer func() { patience = old }()

	e, w := play(t)
	e.S.Watchers = 2
	e.S.BigBoards = 1
	var seen atomic.Int64
	w.deaf = func(int) bool { return true }
	baseLive := w.live
	e.live = func(ctx context.Context, f *stack.Fabric, q livequery.LiveQuery) (livequery.Snapshot, <-chan livequery.LiveDelta, func(), error) {
		snap, _, end, err := baseLive(ctx, f, q)
		idx := seen.Add(1)
		ch := make(chan livequery.LiveDelta, 1)
		delay := 85 * time.Millisecond
		if idx == 2 {
			delay = 105 * time.Millisecond
		}
		time.AfterFunc(delay, func() {
			ch <- livequery.LiveDelta{
				Op:      livequery.OpUpdate,
				AggID:   data.CardID(0),
				Version: 2,
				Row:     must.Get(json.Marshal(stack.Card{ID: data.CardID(0), TenantID: data.Tenant(0), Board: data.BoardID(0), Lane: stored(e.S.Card(0)).Lane, Title: stored(e.S.Card(0)).Title, Body: stored(e.S.Card(0)).Body, Assignee: stored(e.S.Card(0)).Assignee, Site: stored(e.S.Card(0)).Site, Kind: stored(e.S.Card(0)).Kind, Position: stored(e.S.Card(0)).Position, Due: stored(e.S.Card(0)).Due, BlockedBy: stored(e.S.Card(0)).BlockedBy, Version: 2})),
			}
		})
		return snap, ch, end, err
	}
	var buf strings.Builder
	row := e.measure(named(t, "live/clients"), result.NewFile(&buf, "r"))
	if row.Kind != must.Slow || row.Lost != 0 {
		t.Errorf("live/clients late views gave kind=%q lost=%d (want %q and 0): %s", row.Kind, row.Lost, must.Slow, row.Wrong)
	}
}

// live/clients must not eagerly drain e.F.Errs when f.Trouble() already returned an error.
func TestReview6LiveClientsDoesNotDrainOuterErrs(t *testing.T) {
	old := patience
	patience = 40 * time.Millisecond
	defer func() { patience = old }()

	e, w := play(t)
	w.deaf = func(int) bool { return true }
	e.F.Errs = make(chan error, 1)
	e.F.Errs <- errors.New("outer error")
	e.open = func(want stack.Want) *stack.Fabric {
		f := w.open(want)
		f.Errs = make(chan error, 1)
		f.Errs <- errors.New("local error")
		return f
	}
	var buf strings.Builder
	row := e.measure(named(t, "live/clients"), result.NewFile(&buf, "r"))
	if row.Kind != must.Broke || !strings.Contains(row.Wrong, "local error") {
		t.Errorf("got kind=%q wrong=%q", row.Kind, row.Wrong)
	}
	select {
	case err := <-e.F.Errs:
		if err.Error() != "outer error" {
			t.Errorf("unexpected remaining error: %v", err)
		}
	default:
		t.Error("e.F.Errs was eagerly drained even though f.Trouble() returned an error")
	}
}
