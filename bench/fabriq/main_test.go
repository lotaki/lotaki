package main

import (
	"bytes"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/machine"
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
	file := filepath.Join(dir, "x.jsonl")
	if err := os.WriteFile(file, []byte(`{"row":{"id":"get/plain/1","wrong":"it lied"}}`+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if code, out, errs := call(t, "report", file); code != 1 || !strings.Contains(out, "NO RESULT: it lied") || !strings.Contains(errs, "these aren't complete results") {
		t.Errorf("report gave %d, %q and %q", code, out, errs)
	}
	head := `{"head":{"where":"inside","size":{"name":"full"},"rounds":5,"round_seconds":10,"warm_up_seconds":10,"max_others_cores":3}}` + "\n"
	if err := os.WriteFile(file, []byte(head+`{"end":{}}`+"\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	if code, _, errs := call(t, "report", file); code != 0 {
		t.Errorf("a run with nothing missing gave %d and %q", code, errs)
	}
}

func TestWhatIsRefused(t *testing.T) {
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
		`has "typing", which is no row`: {"run", "-rates", "typing=1"},
		`has "text/1", which is no row`: {"run", "-only", "^get", "-rates", "text/1=1"},
		"halves of 10 seconds":          {"run", "-length", "9s"},
		"warm-up of 10 seconds":         {"run", "-warm-up", "9s"},
		"needs the full size":           {"run", "-size", "middle"},
		"in a container":                {"run", "-where", "host"},
		"may use 3 cores at most":       {"run", "-max-others", "3.5"},
		"and the limit is 0.0":          {"run", "-rates", "get/plain/1=5", "-max-load", "0", "-wait", "10ms"},
	} {
		if code, _, errs := call(t, args...); code != 1 || !strings.Contains(errs, want) {
			t.Errorf("%v gave %d and %q, want %q", args, code, errs, want)
		}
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
	release := hold("")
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
	want := " for fabriq " + machine.Checkout("../../../../TwinOS/fabriq").Name() + "\n"
	if code, _, errs := call(t, "run", "-try", "-out", t.TempDir()); code != 1 || !strings.Contains(errs, want) {
		t.Errorf("got %d and %q, want %q", code, errs, want)
	}
}
