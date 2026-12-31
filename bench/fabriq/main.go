// This program measures fabriq on this machine, so that the speed goals for
// Lotaki can be fixed. The README says how to use it.
package main

import (
	"context"
	"encoding/json"
	"flag"
	"fmt"
	"io"
	"math"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"runtime"
	"runtime/debug"
	"slices"
	"strconv"
	"strings"
	"syscall"
	"time"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	measuring "lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/rows"
	"lotaki.dev/bench/fabriq/internal/stack"
)

const usage = `Use one of these, and -h after it for its settings:

  rows     list the rows, and the forms of fabriq they run in
  data     write the test data and the right answers to files
  run      start fabriq's containers, load the data and measure
  report   print the results in files that run wrote
  clean    remove the containers of this tool and their data
`

// planEnv holds the plan of a run inside a container.
const planEnv = "LOTAKI_BENCH_INSIDE"

func main() {
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	code := start(ctx, os.Args[1:], os.Stdout, os.Stderr)
	stop()
	os.Exit(code)
}

// start runs a command and returns the exit code.
func start(ctx context.Context, args []string, out, errs io.Writer) int {
	code := 0
	err := must.Catch(func() {
		if rows.Child() {
			return
		}
		if plan, ok := os.LookupEnv(planEnv); ok {
			inside(ctx, plan, errs)
			return
		}
		name := ""
		if len(args) > 0 {
			name, args = args[0], args[1:]
		}
		command, ok := map[string]func(context.Context, *flag.FlagSet, []string, io.Writer, io.Writer){
			"rows": list, "data": write, "run": run, "report": report, "clean": clean,
		}[name]
		if !ok {
			_, _ = io.WriteString(errs, usage)
			code = 2
			return
		}
		set := flag.NewFlagSet(name, flag.ContinueOnError)
		set.SetOutput(errs)
		command(ctx, set, args, out, errs)
	})
	if err != nil {
		_, _ = fmt.Fprintln(errs, "stopped:", err)
		return 1
	}
	return code
}

func list(_ context.Context, set *flag.FlagSet, args []string, out, _ io.Writer) {
	must.Do(set.Parse(args))
	for _, c := range rows.All() {
		_, _ = fmt.Fprintf(out, "%-32s %-10s %s\n", c.ID, strings.Join(c.Forms, ","), c.Row)
	}
}

func write(_ context.Context, set *flag.FlagSet, args []string, out, _ io.Writer) {
	name := set.String("size", "small", "small, middle or full")
	dir := set.String("out", "", "the folder to write to")
	facts := set.Bool("facts", false, "also write the table for totals, about 2 GB at the full size")
	must.Do(set.Parse(args))
	size, ok := data.ByName(*name)
	must.True(ok && *dir != "", "give a -size (small, middle or full) and a folder with -out")
	manifest := data.Write(*dir, size, *facts)
	for file, f := range manifest.Files {
		_, _ = fmt.Fprintf(out, "%-22s %12d rows %14d bytes\n", file, f.Rows, f.Bytes)
	}
}

func clean(_ context.Context, set *flag.FlagSet, args []string, out, _ io.Writer) {
	running := set.Bool("running", false, "also while a run is measuring, which ends that run")
	must.Do(set.Parse(args))
	if !*running {
		defer box.Hold("Wait until it's done, or use clean -running to end it")()
	}
	for _, name := range box.Clean(box.Docker{}) {
		_, _ = fmt.Fprintln(out, "removed", name)
	}
}

func report(_ context.Context, set *flag.FlagSet, args []string, out, _ io.Writer) {
	must.Do(set.Parse(args))
	must.True(set.NArg() > 0, "give the files that run wrote")
	var files []io.Reader
	for _, name := range set.Args() {
		f := must.Get(os.Open(name))
		defer func() { _ = f.Close() }()
		files = append(files, f)
	}
	missing := result.Report(out, files...)
	must.True(len(missing) == 0, "these aren't complete results:\n  %s", strings.Join(missing, "\n  "))
}

func run(ctx context.Context, set *flag.FlagSet, args []string, out, errs io.Writer) {
	var p rows.Plan
	set.StringVar(&p.Shape.Form, "form", "pg", "pg, full or totals")
	set.StringVar(&p.Size, "size", "full", "small, middle or full")
	set.IntVar(&p.Rounds, "rounds", 5, "rounds for each row, five or more")
	set.DurationVar(&p.Length, "length", 10*time.Second, "the time for each half of a round")
	set.DurationVar(&p.WarmUp, "warm-up", 10*time.Second, "the time before the first round of a row")
	set.Float64Var(&p.Share, "share", 0.7, "the steady half sends this share of the most that fabriq managed in the warm-up")
	rates := set.String("rates", "", "fixed rates for the steady half, like get/plain/1=5000,text/1=200, from one call in a half to 1000000 a second")
	set.StringVar(&p.Only, "only", "", "measure only the rows whose name matches this regular expression")
	maxLoad := set.Float64("max-load", 4, "don't start when the machine's load average is above this")
	wait := set.Duration("wait", 0, "how long to wait for the load to come down before giving up")
	set.Float64Var(&p.Others, "max-others", 3, "a round is noisy when other programs use more cores than this, on average or in any one second. More than 3 only with -try")
	set.BoolVar(&p.Try, "try", false, "try the tool out: any load and any number of rounds, and no results")
	set.IntVar(&p.Shape.Memory, "memory", 16384, "the memory for all containers and fabriq together, in MB")
	set.StringVar(&p.Shape.Cores, "cores", "0-7", "the cores that all of them share")
	set.IntVar(&p.Shape.Pool, "pool", 64, "fabriq's connections to Postgres")
	where := set.String("where", "inside", "where fabriq runs: inside a container next to the others, or on the host")
	dir := set.String("out", "results", "the folder for the results")
	fabriq := set.String("fabriq", "", "where the fabriq checkout is, when it's no longer where go.mod points to")
	keep := set.Bool("keep", false, "leave the containers running, so the next run needn't load the data again")
	must.Do(set.Parse(args))
	size, ok := data.ByName(p.Size)
	must.True(ok, "there is no size %q", p.Size)
	must.True(slices.Contains([]string{stack.FormPostgres, stack.FormFull, stack.FormTotals}, p.Shape.Form), "there is no form %q", p.Shape.Form)
	must.True(*where == "inside" || *where == "host", "-where is inside or host")
	must.True(p.Share > 0 && p.Share <= 1, "-share is above 0 and 1 at most")
	must.True(p.Others >= 0 && !math.IsInf(p.Others, 0) && *maxLoad >= 0 && !math.IsInf(*maxLoad, 0), "-max-others and -max-load are finite numbers of 0 or more") // and not NaN or Inf
	must.True(p.Rounds > 0 && p.Length > 0 && p.WarmUp > 0 && p.Shape.Memory > 0 && p.Shape.Pool > 0, "-rounds, -length, -warm-up, -memory and -pool are above 0")
	p.Shape.Shards = 3*size.Workspaces + 5*size.Idle + 1000
	p.Rates = readRates(*rates, rows.Pick(p.Shape.Form, p.Only), p.Length)
	p.Head = &result.Head{
		Try: p.Try, Where: *where, Size: size, Shape: p.Shape, Rounds: p.Rounds, Length: p.Length.Seconds(),
		WarmUp: p.WarmUp.Seconds(), Share: p.Share, MaxLoad: *maxLoad, MaxOthers: p.Others,
	}
	info, _ := debug.ReadBuildInfo()
	p.Head.Fabriq, p.Head.Modules = machine.Built(info, *fabriq), rows.Modules()
	p.Shape.Built = p.Head.Fabriq.Name()
	p.Head.Shape = p.Shape
	unfit := p.Head.Unfit()
	must.True(p.Try || len(unfit) == 0, "%s. Use -try to try the tool out without results", strings.Join(unfit, ". "))

	calm(p.Try, *maxLoad, *wait)
	defer box.Hold("Wait until it's done")()
	machine.Busy() // starts counting
	p.Head.Machine = machine.Describe()
	folder := must.Get(filepath.Abs(*dir))
	must.Do(os.MkdirAll(folder, 0o755))
	p.Run = fmt.Sprintf("%s-%s-%s", time.Now().UTC().Format("20060102-150405"), p.Shape.Form, p.Size)
	file := filepath.Join(folder, p.Run+".jsonl")

	for _, name := range strings.Fields(box.Docker{}.Do(box.Ask{Do: "names"})) {
		must.True(!strings.HasSuffix(name, "-client"), "%s is still there from a run that broke off. Use clean", name)
	}
	engines := stack.Find(box.Docker{}, p.Shape)
	if !engines.Loaded(ctx, size) {
		_, _ = fmt.Fprintf(errs, "starting %v for fabriq %s\n", p.Shape, p.Shape.Built)
		engines.Stop()
		engines.Start(ctx)
	}
	defer must.After(func() {
		spare := p.Shape
		spare.Spare = true
		stack.Find(box.Docker{}, spare).Stop() // there when a run ends halfway
		if !*keep {
			engines.Stop()
		}
	})
	if *where == "host" {
		measure(ctx, p, file, errs)
	} else {
		launch(ctx, p, folder, errs)
	}
	_, _ = fmt.Fprintln(out, file)
}

// calm waits until the machine is quiet enough, but no longer than wait. A
// try-out doesn't need that.
func calm(try bool, limit float64, wait time.Duration) {
	load := machine.Load()
	for end := time.Now().Add(wait); !try && load > limit && time.Now().Before(end); load = machine.Load() {
		time.Sleep(min(wait, 5*time.Second))
	}
	must.True(try || load <= limit, "the load on this machine is %.1f and the limit is %.1f. Wait until it's quiet, or set -wait or -max-load", load, limit)
}

// readRates reads rates like get/plain/1=5000,text/1=200 for some of the rows. A
// half has to have one call at least.
func readRates(text string, cases []rows.Case, half time.Duration) map[string]float64 {
	out, lowest := map[string]float64{}, max(measuring.Lowest, 1/half.Seconds())
	for _, pair := range strings.FieldsFunc(text, func(r rune) bool { return r == ',' }) {
		id, number, _ := strings.Cut(pair, "=")
		must.True(slices.ContainsFunc(cases, func(c rows.Case) bool { return c.ID == id }), "-rates has %q, which is no row of this run", id)
		rate, err := strconv.ParseFloat(number, 64)
		must.True(err == nil && rate >= lowest && rate <= measuring.Highest,
			"-rates has %q for %s. It takes calls a second, from %g to %d, and that's one in a half or more", number, id, lowest, measuring.Highest)
		out[id] = rate
	}
	return out
}

// measure does the measuring and writes the results to a file.
func measure(ctx context.Context, p rows.Plan, file string, errs io.Writer) {
	f := must.Get(os.Create(file))
	defer must.After(func() { must.Do(f.Close()) })
	begin := time.Now()
	rows.Measure(ctx, p, result.NewFile(f, p.Run), func(format string, args ...any) {
		_, _ = fmt.Fprintf(errs, "%7.1fs  %s\n", time.Since(begin).Seconds(), fmt.Sprintf(format, args...))
	})
}

// inside is what this program does in a container.
func inside(ctx context.Context, plan string, errs io.Writer) {
	var p rows.Plan
	must.Do(json.Unmarshal([]byte(plan), &p))
	must.Do(os.Unsetenv(planEnv)) // its children do other things
	measure(ctx, p, "/results/"+p.Run+".jsonl", errs)
}

// offline keeps Go from downloading a module. GOPROXY=off isn't enough, because
// Go gets the modules in GOPRIVATE with git, whatever GOPROXY says.
var offline = []string{"GOWORK=off", "GOFLAGS=-mod=mod", "GOPROXY=off", "GONOPROXY=none", "GOVCS=*:off", "GOTOOLCHAIN=local"}

// launch builds this program for Linux and runs it in a container on the same
// network as the others. From the Mac every request would go through Docker
// Desktop's port forwarding, which is slower than a real network and would
// make fabriq look bad.
func launch(ctx context.Context, p rows.Plan, folder string, errs io.Writer) {
	binary := filepath.Join(folder, p.Run+".bench")
	build := exec.CommandContext(ctx, "go", append(append([]string{"build"}, strings.Fields(os.Getenv("LOTAKI_BENCH_BUILD"))...), "-o", binary, ".")...)
	build.Env = append(os.Environ(), "GOOS=linux", "GOARCH="+runtime.GOARCH, "CGO_ENABLED=0")
	build.Env = append(build.Env, offline...)
	build.Stdout, build.Stderr = errs, errs
	must.Do(build.Run())
	defer func() { _ = os.Remove(binary) }()

	docker := box.Docker{}
	server := box.Serve(docker, rows.Figures)
	defer must.After(server.Close)
	p.Remote = &box.Remote{URL: server.URL, Key: server.Key}
	spec := box.Spec{
		Name: p.Shape.Form + "-client", Image: "redis:7-alpine", // any small Linux will do
		Memory: p.Shape.Part("fabriq"), Cores: p.Shape.Cores,
		Env:    []string{planEnv + "=" + string(must.Get(json.Marshal(p)))},
		Mounts: []string{binary + ":/bench:ro", folder + ":/results"},
		// It has to see what the other containers use, see box.Remote.
		Options: []string{"--entrypoint", "/bench", "--ulimit", "nofile=1048576:1048576", "--cgroupns", "host"},
	}
	if covers := os.Getenv("GOCOVERDIR"); covers != "" {
		spec.Env, spec.Mounts = append(spec.Env, "GOCOVERDIR=/covers"), append(spec.Mounts, covers+":/covers")
	}
	defer must.After(func() { docker.Do(box.Ask{Do: "stop", Name: spec.Name}) }) // also when it doesn't start
	docker.Do(box.Ask{Do: "start", Spec: spec})
	must.True(docker.Follow(ctx, spec.Name, errs) == "0", "the measuring failed, see above")
}
