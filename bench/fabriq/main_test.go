package main

import (
	"bytes"
	"go/ast"
	"go/parser"
	"go/printer"
	"go/token"
	"io/fs"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime/debug"
	"strings"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	measuring "lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// call runs a command the way a shell does.
func call(t *testing.T, args ...string) (code int, out, errs string) {
	t.Helper()
	var o, e bytes.Buffer
	code = start(t.Context(), args, &o, &e)
	return code, o.String(), e.String()
}

func TestCommands(t *testing.T) {
	for _, args := range [][]string{{}, {"nonsense"}} {
		if code, _, errs := call(t, args...); code != 2 || !strings.Contains(errs, "list the rows") {
			t.Errorf("%v gave %d and %q", args, code, errs)
		}
	}
	code, out, _ := call(t, "rows")
	if code != 0 || strings.Count(out, "\n") != 83 || !strings.Contains(out, "access/list-warden/64") {
		t.Errorf("rows gave %d and\n%s", code, out)
	}
	dir := t.TempDir()
	if code, out, errs := call(t, "data", "-out", dir); code != 0 || !strings.Contains(out, "cards.csv") {
		t.Errorf("data gave %d, %q and %q", code, out, errs)
	}
	if _, err := os.Stat(filepath.Join(dir, "manifest.json")); err != nil {
		t.Error(err)
	}
	// What report says is tested where it is. Here it's about the exit code.
	line := func(l result.Line) string {
		var out strings.Builder
		result.NewFile(&out, "x").Put(l)
		return out.String()
	}
	head := line(result.Line{Head: &result.Head{
		Fabriq: machine.Fabriq{Released: true, Clean: true, Commit: "v1.2.3"}, Where: "inside", Size: data.Full, Shape: stack.Shape{Form: "pg"},
		Planned: []string{"a"}, Correct: []string{}, Rounds: 5, Length: 10, WarmUp: 10, MaxOthers: 3,
	}})
	row := line(result.Line{Row: &result.Row{ID: "a", Form: "pg", Kind: must.Wrong, Wrong: "it lied"}})
	good := line(result.Line{Row: &result.Row{ID: "a", Form: "pg", Rounds: 5, Middle: map[string]measuring.Spread{"n": {Low: 1, Middle: 2, High: 3}}}})
	end := line(result.Line{End: &result.End{Rows: 1}})
	for name, c := range map[string]struct {
		text string
		code int
		out  string
	}{
		"complete":     {head + good + end, 0, "a  pg"},
		"wrong":        {head + row + end, 1, "NO RESULT: it lied"},
		"half a line":  {head + good + end + good[:40], 1, "CAREFUL: line 4 of x.jsonl was left out: "},
		"no line":      {"nonsense", 1, "CAREFUL: line 1 of x.jsonl was left out: "},
		"lacks an end": {head + good, 1, "INCOMPLETE: the run was stopped"},
	} {
		file := filepath.Join(dir, "x.jsonl")
		must.Do(os.WriteFile(file, []byte(c.text), 0o600))
		code, out, errs := call(t, "report", file)
		if code != c.code || !strings.Contains(out, c.out) || strings.Contains(errs, "these aren't complete results") != (code != 0) {
			t.Errorf("report of a file that is %s gave %d, %q and %q", name, code, out, errs)
		}
	}
}

// built is the fabriq in this test: a release, or the checkout in go.mod.
func built() machine.Fabriq {
	info, _ := debug.ReadBuildInfo()
	return machine.Built(info, "")
}

func TestWhatIsRefused(t *testing.T) {
	last := "a result needs a released version of fabriq, and this was built from the checkout fabriq at v"
	if built().Released {
		last = "the limit is 0.0. Wait until it's quiet"
	}
	for flag, values := range map[string][]string{
		"-share": {"0", "-1", "1.01", "NaN", "Inf"}, "-max-others": {"-1", "NaN", "-Inf", "Inf"}, "-max-load": {"-1", "NaN", "-Inf", "Inf"},
		"-rounds": {"0", "-1"}, "-length": {"0", "-1s"}, "-warm-up": {"0", "-1s"}, "-memory": {"0", "-1"}, "-pool": {"0", "-1"},
	} {
		for _, value := range values {
			code, _, errs := call(t, "run", "-max-load", "0", flag, value)
			if code != 1 || !strings.Contains(errs, flag) || !strings.Contains(errs, " 0") || strings.Contains(errs, "Wait until") {
				t.Errorf("%s %s gave %d and %q", flag, value, code, errs)
			}
		}
	}
	for _, args := range [][]string{
		{"run", "-try", "-max-others", "inf"},
		{"run", "-try", "-max-load", "inf"},
		{"run", "-try", "-max-others", "-inf"},
	} {
		code, _, errs := call(t, args...)
		if code != 1 || !strings.Contains(errs, "finite") {
			t.Errorf("%v gave %d and %q", args, code, errs)
		}
	}
	for want, args := range map[string][]string{
		"flag provided but not defined": {"rows", "-x"},
		"give a -size":                  {"data", "-size", "huge", "-out", "x"},
		"a folder with -out":            {"data"},
		"give the files":                {"report"},
		"no such file":                  {"report", "/not/there"},
		`no size "huge"`:                {"run", "-size", "huge"},
		`no form "big"`:                 {"run", "-form", "big"},
		"-where is":                     {"run", "-where", "moon"},
		"five rounds or more":           {"run", "-rounds", "4"},
		`has "fast" for get/plain/1`:    {"run", "-rates", "get/plain/1=fast"},
		`has "0" for get/plain/1`:       {"run", "-rates", "text/1=1,get/plain/1=0"},
		`has "-1" for get/plain/1`:      {"run", "-rates", "get/plain/1=-1"},
		`has "Inf" for get/plain/1`:     {"run", "-rates", "get/plain/1=Inf"},
		`has "NaN" for get/plain/1`:     {"run", "-rates", "get/plain/1=NaN"},
		`has "" for get/plain/1`:        {"run", "-rates", "get/plain/1"},
		`has "1e10" for get/plain/1. It takes calls a second, from 0.1 to 1000000, `: {"run", "-rates", "get/plain/1=1e10"},
		`has "1000000.1" for get/plain/1`:                                            {"run", "-rates", "get/plain/1=1000000.1"},
		`has "1e999" for get/plain/1`:                                                {"run", "-rates", "get/plain/1=1e999"},
		`has "1e-10" for get/plain/1`:                                                {"run", "-rates", "get/plain/1=1e-10"},
		`has "0.099" for get/plain/1`:                                                {"run", "-rates", "get/plain/1=0.099"},
		`has "0.04" for get/plain/1. It takes calls a second, from 0.05 to`:          {"run", "-length", "20s", "-rates", "get/plain/1=0.04"},
		`has "0.0009" for get/plain/1. It takes calls a second, from 0.001 to`:       {"run", "-length", "1h", "-rates", "get/plain/1=0.0009"},
		`has "typing", which is no row`:                                              {"run", "-rates", "typing=1"},
		`has "text/1", which is no row`:                                              {"run", "-only", "^get", "-rates", "text/1=1"},
		"halves of 10 seconds":                                                       {"run", "-length", "9s"},
		"warm-up of 10 seconds":                                                      {"run", "-warm-up", "9s"},
		"needs the full size":                                                        {"run", "-size", "middle"},
		"in a container":                                                             {"run", "-where", "host"},
		"may use 3 cores at most":                                                    {"run", "-max-others", "3.5"},
		// Everything about this one is right, apart from a load above none. With a
		// checkout in go.mod it doesn't even get there.
		last: {"run", "-rates", "get/plain/1=5", "-max-load", "0"},
	} {
		if code, _, errs := call(t, args...); code != 1 || !strings.Contains(errs, want) {
			t.Errorf("%v gave %d and %q, want %q", args, code, errs, want)
		}
	}
}

func TestWaitingForAQuietMachine(t *testing.T) {
	begin := time.Now()
	err := must.Catch(func() { calm(false, 0, 50*time.Millisecond) })
	if err == nil || !strings.Contains(err.Error(), "and the limit is 0.0. Wait until") || time.Since(begin) < 50*time.Millisecond {
		t.Errorf("got %v after %v", err, time.Since(begin))
	}
	begin = time.Now()
	calm(true, 0, time.Hour)
	calm(false, 1e9, time.Hour)
	if took := time.Since(begin); took > time.Minute {
		t.Errorf("there was nothing to wait for, and it took %v", took)
	}
}

// Two runs at once would spoil both.
func TestOneRunAtATime(t *testing.T) {
	bin := t.TempDir()
	script := "#!/bin/sh\n[ \"$1\" = ps ] && echo lotaki-bench-fabriq-pg-client\nexit 0\n"
	if err := os.WriteFile(filepath.Join(bin, "docker"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	t.Setenv("TMPDIR", t.TempDir()) // a real run may be going on
	run := []string{"run", "-try", "-out", t.TempDir()}
	if code, _, errs := call(t, run...); code != 1 || !strings.Contains(errs, "is still there from a run that broke off") {
		t.Errorf("got %d and %q", code, errs)
	}
	release := box.Hold("")
	for _, args := range [][]string{run, {"clean"}} {
		if code, out, errs := call(t, args...); code != 1 || !strings.Contains(errs, "a run is measuring at this moment") || out != "" {
			t.Errorf("%v during another run gave %d, %q and %q", args, code, out, errs)
		}
	}
	if code, out, _ := call(t, "clean", "-running"); code != 0 || !strings.Contains(out, "removed lotaki-bench-fabriq-pg-client") {
		t.Errorf("clean -running gave %d and %q", code, out)
	}
	release()
	if code, out, _ := call(t, "clean"); code != 0 || !strings.Contains(out, "removed lotaki-bench-fabriq-pg-client") {
		t.Errorf("clean gave %d and %q", code, out)
	}
}

func TestAPlanThatIsBroken(t *testing.T) {
	t.Setenv(planEnv, "{")
	if code, _, errs := call(t); code != 1 || !strings.Contains(errs, "unexpected end of JSON") {
		t.Errorf("got %d and %q", code, errs)
	}
}

// The containers have to know which fabriq fills them, so that -keep never
// hands them to another one. This Docker can't start any.
func TestARunSaysWhichFabriqItIs(t *testing.T) {
	bin := t.TempDir()
	script := "#!/bin/sh\n[ \"$1\" = run ] && exit 1\nexit 0\n"
	if err := os.WriteFile(filepath.Join(bin, "docker"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":"+os.Getenv("PATH"))
	t.Setenv("TMPDIR", t.TempDir())
	name := built().Name()
	if !built().Released {
		name = machine.Checkout("../../../../TwinOS/fabriq").Name()
	}
	want := " for fabriq " + name + "\n"
	if code, _, errs := call(t, "run", "-try", "-out", t.TempDir()); code != 1 || !strings.Contains(errs, want) {
		t.Errorf("got %d and %q, want %q", code, errs, want)
	}
}

// The tool builds itself, and must not download anything for that. A module in
// GOPRIVATE is the hard case. The host doesn't exist, so nothing is asked of
// anybody if this fails.
func TestBuildingStaysOffline(t *testing.T) {
	dir := t.TempDir()
	must.Do(os.WriteFile(filepath.Join(dir, "go.mod"), []byte("module probe\n\ngo 1.24\n"), 0o600))
	ask := exec.Command("go", "list", "-m", "private.invalid/x@v1.0.0")
	ask.Dir = dir
	ask.Env = append(append(os.Environ(), "GOPRIVATE=private.invalid/*", "GONOPROXY=", "GOVCS=", "GOMODCACHE="+filepath.Join(dir, "cache")), offline...)
	if out, err := ask.CombinedOutput(); err == nil || !strings.Contains(string(out), "disabled by GOPROXY=off") {
		t.Errorf("Go looked for it: %v %s", err, out)
	}
}

// A plain defer of something that can fail lets that failure take the place of
// the first one. So whatever is deferred here either can't fail, or drops what
// it says, or goes through must.After.
func TestWhatIsDeferredHidesNothing(t *testing.T) {
	harmless := regexp.MustCompile(`^(must\.After\((?s:.*)|[\w.]+\.Unlock\(\)|stop\(\)|look\.Stop\(\)|first\(\)|trip\.close\(\)|box\.Hold\(.*\)\(\)|func\(\) \{ (_ = [^;]*|stop\(\); e\.Ctx = run|before = now) \}\(\)|func\(\) \{\s+(switch|if) r := recover\(\)(?s:.*))$`)
	found := 0
	must.Do(filepath.WalkDir(".", func(path string, _ fs.DirEntry, err error) error {
		if err != nil || !strings.HasSuffix(path, ".go") || strings.HasSuffix(path, "_test.go") {
			return err
		}
		files := token.NewFileSet()
		ast.Inspect(must.Get(parser.ParseFile(files, path, nil, 0)), func(n ast.Node) bool {
			if d, ok := n.(*ast.DeferStmt); ok {
				var text strings.Builder
				must.Do(printer.Fprint(&text, files, d.Call))
				found++
				if !harmless.MatchString(text.String()) {
					t.Errorf("%s defers %s", files.Position(d.Pos()), text.String())
				}
			}
			return true
		})
		return nil
	}))
	if found < 40 {
		t.Errorf("only %d were found", found)
	}
}
