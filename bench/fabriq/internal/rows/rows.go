// Package rows holds what gets measured. Each Case is one row of the plan, or
// one way of doing a row, and checks every answer it gets.
package rows

import (
	"cmp"
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"math"
	"os"
	"os/exec"
	"regexp"
	"runtime/debug"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/core/command"
	"github.com/xraph/fabriq/core/livequery"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// Plan is what to measure and how. It is passed on to child programs as JSON.
type Plan struct {
	Size   string             `json:"size"`
	Shape  stack.Shape        `json:"shape"`
	Remote *box.Remote        `json:"remote,omitempty"` // set inside a container
	Rounds int                `json:"rounds"`
	Length time.Duration      `json:"length"`
	WarmUp time.Duration      `json:"warm_up"`
	Share  float64            `json:"share"` // of the most it can do, for the steady half
	Rates  map[string]float64 `json:"rates"` // fixed steady rates, by row
	Only   string             `json:"only"`
	Others float64            `json:"max_others"` // cores that other programs may use, on average and in any one second
	Try    bool               `json:"try"`
	Head   *result.Head       `json:"head"` // what the launcher found out
	Run    string             `json:"run"`
}

// Boxes is how this program reaches Docker.
func (p Plan) Boxes() box.Boxes {
	if p.Remote != nil {
		return *p.Remote
	}
	return box.Docker{}
}

// Figures are the numbers that only the Mac knows.
var Figures = box.Figures{"load": machine.Load, "busy": machine.Busy}

// figure asks for one of them. A container can't look for itself.
func (p Plan) figure(name string) float64 {
	if p.Remote == nil {
		return Figures[name]()
	}
	var n float64
	must.Get(fmt.Sscan(p.Remote.Do(box.Ask{Do: name}), &n))
	return n
}

// Env is what a row works with.
type Env struct {
	Ctx  context.Context
	Plan Plan
	E    *stack.Engines
	S    data.Size
	V    *data.Vectors
	Q    data.Questions
	F    *stack.Fabric // open, with its worker running
	Say  stack.Say
	// Cards has what every card of workspace 0 must look like.
	Cards book

	// How the rows reach what they need. The tests have others.
	below   below
	open    func(stack.Want) *stack.Fabric
	live    func(context.Context, *stack.Fabric, livequery.LiveQuery) (livequery.Snapshot, <-chan livequery.LiveDelta, func(), error)
	updates func(ctx context.Context, page string) (<-chan query.Delta, error)
}

// troubleKey stores per-row memoized worker and engine error checks on the row
// context so draining F.Errs once does not turn later failures into lost changes.
type troubleKey struct{}
type engineKey struct{}

// connect has the rows use fabriq and the containers.
func (e *Env) connect() {
	run := e.Ctx // what is open here outlives a row
	e.below = tables{run, e.E}
	e.open = func(w stack.Want) *stack.Fabric { return e.E.Open(run, w) }
	e.live = func(ctx context.Context, f *stack.Fabric, q livequery.LiveQuery) (livequery.Snapshot, <-chan livequery.LiveDelta, func(), error) {
		snap, deltas, handle, err := f.LiveQuery(ctx, q)
		return snap, deltas, handle.Close, err
	}
	e.updates = func(ctx context.Context, page string) (<-chan query.Delta, error) {
		return e.F.SubscribeDocument(ctx, page)
	}
}

// Case is one thing to measure.
type Case struct {
	ID      string
	Row     string // the name of the row in benchmarks.md, or why it's here
	Forms   []string
	Clients int                // how many at once. 1 when left out
	Most    int64              // most calls in a half. 0 is no limit
	Rate    func(*Env) float64 // for the steady half, when the plan decides it
	Correct bool               // a test of correctness: one round is enough
	Reads   string             // the engine whose reads from the disk are printed with the time
	Open    func(*Env) Work
}

// Work is an open Case. It has Op, which is called many times, or Once, which
// is a whole round.
type Work struct {
	Op    measure.Op
	Most  int64 // most calls in a half, when an open Case knows better
	Once  func() map[string]float64
	Rest  func()                    // after each round, not timed
	Check func() map[string]float64 // after the last round
	Close func()
}

// Both and the others are the forms a row runs in.
var (
	Both   = []string{stack.FormPostgres, stack.FormFull}
	Full   = []string{stack.FormFull}
	Totals = []string{stack.FormTotals}
)

// All lists every case, in the order they run. The ones that disturb the
// containers come last.
func All() []Case {
	return slices.Concat(reads(), access(), others(), totals(), writes(), live(), correct(), life())
}

// Pick lists the cases of a form that match only, or all of them.
func Pick(form, only string) []Case {
	re := must.Get(regexp.Compile(only))
	var out []Case
	for _, c := range All() {
		if slices.Contains(c.Forms, form) && re.MatchString(c.ID) {
			out = append(out, c)
		}
	}
	return out
}

// Measure loads the data when it isn't there yet and measures every case.
func Measure(ctx context.Context, p Plan, out *result.File, say stack.Say) {
	size, ok := data.ByName(p.Size)
	must.True(ok, "there is no size %q", p.Size)
	cases := Pick(p.Shape.Form, p.Only)
	must.True(len(cases) > 0, "no row of the form %q matches %q", p.Shape.Form, p.Only)
	sameBuild(p.Head.Modules, Modules())

	e := &Env{Ctx: ctx, Plan: p, E: stack.Find(p.Boxes(), p.Shape), S: size, V: data.NewVectors(), Say: say}
	e.connect()
	if !e.E.Loaded(ctx, size) {
		say("loading the %s size", size.Name)
		e.E.Load(ctx, size, say)
	}
	if p.Shape.Form != stack.FormTotals {
		say("working out the right answers")
		e.Q, e.Cards = size.Ask(e.V), newBook(size)
	}
	e.Reopen()
	defer must.After(func() { e.F.Close() })

	head := *p.Head
	head.Load = p.figure("load")
	head.Settings, head.Versions = e.E.Settings(ctx)
	head.Images, head.RoundTrip = map[string][]string{}, map[string]map[string]any{}
	for _, s := range e.E.Specs {
		head.Images[s.Name] = slices.Concat(s.Env, s.Args)
	}
	for engine, took := range e.E.RoundTrip(ctx, 2_000) {
		slices.Sort(took)
		head.RoundTrip[engine] = map[string]any{"p50": measure.At(took, 0.5), "p99": measure.At(took, 0.99)}
	}
	// Nothing else happens here for three seconds, so this is what others do
	// and how far off the timer is.
	others := e.watch()
	head.Timer = measure.Idle(ctx, 3*time.Second)
	head.Others = others()
	head.Flush, head.Disk, head.Memory = e.E.Flush(), e.E.Disk(), e.memory()
	e.all(cases, head, out)
}

// all measures cases one after the other and writes what report needs: the
// head, which says what is planned, every row, and the end.
func (e *Env) all(cases []Case, head result.Head, out *result.File) {
	head.Planned, head.Correct, head.Rates = names(cases), names(correctIn(e.Plan.Shape.Form)), e.Plan.Rates
	out.Put(result.Line{Head: &head})
	for i, c := range cases {
		e.Say("%d of %d: %s", i+1, len(cases), c.ID)
		row := e.measure(c, out)
		out.Put(result.Line{Row: &row})
		must.Do(e.Ctx.Err())
		if row.Kind != "" {
			e.Say("  no result, %s: %s", row.Kind, row.Wrong)
		}
	}
	out.Put(result.Line{End: &result.End{Rows: len(cases)}})
}

func names(cases []Case) []string {
	out := []string{}
	for _, c := range cases {
		out = append(out, c.ID)
	}
	return out
}

// correctIn lists the tests of correctness that a form has to pass.
func correctIn(form string) []Case {
	return slices.DeleteFunc(Pick(form, ""), func(c Case) bool { return !c.Correct })
}

// sameBuild makes sure that the program which measures has the same fabriq in it
// as the one that started it and looked up which that is. go.mod may have been
// changed in between.
func sameBuild(outside, inside map[string]string) {
	must.True(maps.Equal(outside, inside), "this program was built with %v, and the one that started it with %v", inside, outside)
}

// Modules lists the versions of the Go modules built into this program. The
// ones that come from a checkout have its commit in the head instead.
func Modules() map[string]string {
	out := map[string]string{}
	info, _ := debug.ReadBuildInfo()
	for _, m := range info.Deps {
		if strings.HasPrefix(m.Path, "github.com/xraph/") || strings.HasPrefix(m.Path, "github.com/jackc/") {
			out[m.Path] = m.Version
			if m.Replace != nil {
				out[m.Path] = "from the checkout"
			}
		}
	}
	return out
}

// Reopen opens fabriq, again when it was open.
func (e *Env) Reopen() {
	e.F.Close()
	e.F = e.open(stack.Want{Worker: e.Plan.Shape.Form != stack.FormTotals})
}

func (e *Env) memory() map[string]int64 {
	out := e.E.Memory()
	out["fabriq"] = machine.Resident()
	return out
}

// longest is how long anything may take that isn't one of many calls: a whole
// round of a Case that has Once, the wait after a half, or the last check.
var longest = 30 * time.Minute

// closeLimit is how long closing a row may take before it counts as too slow.
var closeLimit = time.Minute

func (e *Env) measure(c Case, out *result.File) result.Row {
	clients := max(c.Clients, 1)
	row := result.Row{ID: c.ID, Row: c.Row, Form: e.Plan.Shape.Form, Try: e.Plan.Try, Clients: clients, Fixed: e.Plan.Rates[c.ID]}
	// A call that was given up is still under way. It ends with its row, so that
	// it can't write anything while the next one looks.
	run := e.Ctx
	var troubleMu sync.Mutex
	var firstTrouble error
	check := func() error {
		troubleMu.Lock()
		defer troubleMu.Unlock()
		if firstTrouble == nil && e.F != nil {
			firstTrouble = e.F.Trouble()
		}
		return firstTrouble
	}
	checkEngine := func() error {
		if err := check(); err != nil {
			return err
		}
		troubleMu.Lock()
		defer troubleMu.Unlock()
		if firstTrouble == nil && e.E != nil {
			firstTrouble = e.E.CheckRedis(run)
		}
		return firstTrouble
	}
	mineCtx := context.WithValue(context.WithValue(run, troubleKey{}, check), engineKey{}, checkEngine)
	mine, stop := context.WithCancel(mineCtx)
	e.Ctx = mine
	defer func() { stop(); e.Ctx = run }()
	var rounds []result.Round
	var w Work
	err := must.Catch(func() {
		w = c.Open(e)
		most := cmp.Or(w.Most, c.Most)
		rest := func() {
			// Before too, because some rows open fabriq again when they rest,
			// and what went wrong in the old one would be gone.
			must.Do(e.checkTrouble())
			if e.F == nil {
				must.Do(e.F.Trouble())
			}
			if w.Rest != nil {
				must.Do(measure.Within(longest, w.Rest))
			}
			must.Do(e.checkTrouble())
			if e.F == nil {
				must.Do(e.F.Trouble())
			}
		}
		if why := e.refused(w, most, row.Fixed); why != "" {
			must.Stop(must.Refused, "%s", why)
		}
		var rate float64
		if w.Op != nil {
			others := e.watch()
			warm := measure.Closed(e.Ctx, clients, e.Plan.WarmUp, most, w.Op)
			row.WarmUp = others()
			if warm.Failed > 0 {
				if warm.Lost > 0 || must.Broke.Worse(warm.Kind) {
					if err := e.checkEngine(); err != nil {
						if must.Broke.Worse(warm.Kind) {
							must.Stop(must.Broke, "%d calls failed in the warm-up, and the engine broke down: %v", warm.Failed, err)
						}
						warm.Lost = 0
					}
				}
				row.Lost = warm.Lost
				must.Stop(warm.Kind, "%d calls failed in the warm-up, the first with: %s", warm.Failed, warm.FirstFail)
			}
			rate = e.rate(c, warm)
			if raw := warm.PerSecond * e.Plan.Share; c.Rate == nil && e.Plan.Rates[c.ID] == 0 && rate > raw {
				row.Raised = raw
			}
			if slower := e.longEnough(most, rate); slower < rate {
				row.Lowered = rate
				rate = slower
			}
			rest()
		}
		count := e.Plan.Rounds
		if c.Correct {
			count = 1
		}
		for n := range count {
			r := result.Round{ID: c.ID, Form: row.Form, N: n + 1, Before: e.Plan.figure("load"), Noise: map[string]result.Noise{}, Read: map[string]int64{}}
			watched := func(what string, run func()) {
				before, known := e.E.FromDisk(c.Reads)
				others := e.watch()
				defer must.After(func() {
					noise := others()
					if after, still := e.E.FromDisk(c.Reads); known && still {
						r.Read[what] = after - before
					}
					r.Noise[what] = noise
					r.Others, r.Highest = max(r.Others, noise.Average), max(r.Highest, noise.Highest)
				})
				run()
			}
			if w.Op != nil {
				var closed, steady measure.Round
				watched("closed", func() { closed = measure.Closed(e.Ctx, clients, e.Plan.Length, most, w.Op) })
				r.Closed = &closed
				if closed.Failed == 0 {
					rest()
					watched("steady", func() { steady = measure.Steady(e.Ctx, clients, rate, e.steadyLength(most, rate), w.Op) })
					r.Steady = &steady
				}
			} else {
				watched("once", func() { must.Do(measure.Within(longest, func() { r.Once = w.Once() })) })
			}
			r.After = e.Plan.figure("load")
			r.Noisy = r.Others > e.Plan.Others || r.Highest > e.Plan.Others
			r.Memory = e.memory()
			if r.Failed() > 0 {
				// It has no result any more, and a call that hangs would hang
				// again. The next row shouldn't get the blame for any of it.
				if restErr := must.Catch(rest); restErr != nil {
					trouble := e.checkEngine()
					if trouble != nil || must.Of(restErr) == must.Broke {
						for _, half := range []*measure.Round{r.Closed, r.Steady} {
							if half != nil && half.Lost > 0 {
								half.Lost = 0
								if half.Kind == must.Lost {
									half.Kind = must.Broke
									half.FirstFail = cmp.Or(trouble, restErr).Error()
								}
							}
						}
					}
				}
				rounds = append(rounds, r)
				out.Put(result.Line{Round: &r})
				return
			}
			rounds = append(rounds, r)
			out.Put(result.Line{Round: &r})
			rest()
		}
		if w.Check != nil {
			must.Do(measure.Within(longest, func() { row.Checks = w.Check() }))
		}
	})
	switch {
	case e.Ctx.Err() != nil:
		row.Fail(must.Stopped, "the run was stopped")
	case err != nil:
		row.Fail(must.Of(err), "%v", err)
		if must.Has(err, must.Lost) {
			row.Lost = max(row.Lost, 1)
		}
	}
	row = row.Sum(rounds)
	// Closing comes after the row has been judged, so nothing that goes wrong
	// here can take the place of what was wrong before.
	stopped := e.Ctx.Err() != nil
	if w.Close != nil {
		err = measure.Within(closeLimit, w.Close)
	} else {
		err = nil
	}
	if e.Ctx.Err() != nil && !stopped {
		err = must.Error(must.Stopped, "the run was stopped")
	}
	return row.Closed(err)
}

// checkEngine returns the first worker error or Redis failure recorded during this row.
func (e *Env) checkEngine() error {
	if e.Ctx != nil {
		if fn, ok := e.Ctx.Value(engineKey{}).(func() error); ok {
			return fn()
		}
	}
	if err := e.checkTrouble(); err != nil {
		return err
	}
	if e.E != nil {
		return e.E.CheckRedis(e.Ctx)
	}
	return nil
}

// checkTrouble returns the first worker error recorded during this row.
func (e *Env) checkTrouble() error {
	if e.Ctx != nil {
		if fn, ok := e.Ctx.Value(troubleKey{}).(func() error); ok {
			return fn()
		}
	}
	if e.F != nil {
		return e.F.Trouble()
	}
	return nil
}

// rate is how many calls a second the steady half sends: a number from the
// plan, or a share of what the warm-up managed, floored at one call per half
// (and never below measure.Lowest).
func (e *Env) rate(c Case, warm measure.Round) float64 {
	if fixed := e.Plan.Rates[c.ID]; fixed > 0 {
		return fixed
	}
	if c.Rate != nil {
		return c.Rate(e)
	}
	floor := measure.Lowest
	if e.Plan.Length > 0 {
		floor = max(floor, 1/e.Plan.Length.Seconds())
	}
	return max(warm.PerSecond*e.Plan.Share, floor)
}

// longEnough gives a rate at which the calls that a row may have in a half
// last five seconds or more. In a shorter half a system could fall behind and
// be done before anybody notices.
func (e *Env) longEnough(most int64, rate float64) float64 {
	least := min(measure.Real, e.Plan.Length)
	if most == 0 || e.steadyLength(most, rate) >= least {
		return rate
	}
	return float64(most) / least.Seconds()
}

// refused says why a row can't have the rate that -rates gives it, or gives "".
func (e *Env) refused(w Work, most int64, fixed float64) string {
	switch {
	case fixed == 0:
		return ""
	case w.Op == nil:
		return "it has no steady half, so -rates can't give it a rate"
	}
	if highest := e.longEnough(most, fixed); highest < fixed {
		return fmt.Sprintf("a half of this row has %d calls at most, so -rates can't give it more than %g a second", most, math.Floor(highest))
	}
	return ""
}

// steadyLength keeps the steady half within the most calls it may have.
func (e *Env) steadyLength(most int64, rate float64) time.Duration {
	if most == 0 {
		return e.Plan.Length
	}
	return min(e.Plan.Length, time.Duration(math.Round(float64(most)/rate*float64(time.Second))))
}

// ChildEnv is the variable that tells this program to be a child.
const ChildEnv = "LOTAKI_BENCH_CHILD"

// child starts this program again to do one job in a process of its own.
func (e *Env) child(job string) *exec.Cmd {
	plan := must.Get(json.Marshal(e.Plan))
	cmd := exec.CommandContext(e.Ctx, must.Get(os.Executable()))
	cmd.Env = append(os.Environ(), ChildEnv+"="+job, "LOTAKI_BENCH_PLAN="+string(plan))
	cmd.Stderr = os.Stderr
	return cmd
}

// Child does the job that the environment asks for. It says false when this
// program isn't a child.
func Child() bool {
	job, ok := os.LookupEnv(ChildEnv)
	if !ok {
		return false
	}
	var p Plan
	must.Do(json.Unmarshal([]byte(os.Getenv("LOTAKI_BENCH_PLAN")), &p))
	size, _ := data.ByName(p.Size)
	e := &Env{Ctx: context.Background(), Plan: p, E: stack.Find(p.Boxes(), p.Shape), S: size}
	map[string]func(*Env){"serve": serve, "write": writeUntilKilled}[job](e)
	return true
}

// in is the context of a workspace.
func (e *Env) in(w int) context.Context { return stack.In(e.Ctx, w) }

// repo opens typed access to one kind of row.
func repo[T any](e *Env) *query.Repo[T] { return must.Get(fabriq.For[T](e.F.Fabriq)) }

// caughtUp waits until fabriq has published and applied everything so far.
// Events are applied in order, so one last change is enough to know.
func (e *Env) caughtUp() {
	card := e.S.Card(e.S.Cards() - 1)
	ctx, stop := context.WithTimeout(e.in(card.Workspace), 10*time.Minute)
	defer stop()
	last := card.ID
	r := must.Get(e.F.Exec(ctx, command.Command{
		Entity: "card", Op: command.OpPatch, AggID: last, Patch: map[string]any{"lane": "done"},
	}))
	e.F.Seen(ctx, "graph", "card", last, r.Version)
	e.F.Seen(ctx, "search", "card", last, r.Version)
}

func ms(d time.Duration) float64 { return float64(d.Microseconds()) / 1000 }

// same says whether two lists of IDs are equal, whatever their order.
func same(a, b []string) bool {
	return slices.Equal(slices.Sorted(slices.Values(a)), slices.Sorted(slices.Values(b)))
}

// share is how many of want are in got, from 0 to 1.
func share(got, want []string) float64 {
	if len(want) == 0 {
		return 1
	}
	return float64(rightOnes(got, want)) / float64(len(want))
}

// rightOnes is how many of want are in got.
func rightOnes(got, want []string) (n int) {
	for _, w := range want {
		if slices.Contains(got, w) {
			n++
		}
	}
	return n
}

func cardIDs(cards []*stack.Card) []string {
	out := make([]string, len(cards))
	for i, c := range cards {
		out[i] = c.ID
	}
	return out
}
