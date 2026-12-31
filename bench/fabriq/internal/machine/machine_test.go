package machine

import (
	"os"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/must"
)

func TestThisMachine(t *testing.T) {
	i := Describe()
	if i.Name == "" || i.Cores != runtime.NumCPU() || i.Memory < 1<<30 || i.System == "" || i.Docker == "" || i.Go != runtime.Version() {
		t.Errorf("got %+v", i)
	}
	if Load() <= 0 {
		t.Error("the load can't be zero while this runs")
	}
	if r := Resident(); r < 1<<20 || r > 1<<33 {
		t.Errorf("this program holds %d bytes", r)
	}
}

// Two busy loops have to show in what the Mac counts and in what this program
// counts about itself.
func TestBusy(t *testing.T) {
	Busy()
	time.Sleep(1500 * time.Millisecond) // the first line is about the past
	start, all, own := time.Now(), Busy(), Own()
	var done sync.WaitGroup
	for range 2 {
		done.Go(func() {
			// Longer on a machine that has no time for them.
			for time.Since(start) < 2500*time.Millisecond || Own()-own < 0.5 && time.Since(start) < time.Minute {
			}
		})
	}
	done.Wait()
	all, own = Busy()-all, Own()-own
	took := time.Since(start).Seconds()
	if own <= 0.2 || own > 2*took+1 {
		t.Errorf("this program used %v core-seconds", own)
	}
	if all <= 0.2 || all > (took+2.5)*float64(runtime.NumCPU()) {
		t.Errorf("the Mac used %v core-seconds", all)
	}
}

// In a container the counter of its own group counts, wherever that is.
func TestOwnInAContainer(t *testing.T) {
	oldOwn, oldGroups := cgroup, groups
	defer func() { cgroup, groups = oldOwn, oldGroups }()
	dir := t.TempDir()
	cgroup, groups = filepath.Join(dir, "self"), dir
	must.Do(os.MkdirAll(filepath.Join(dir, "docker", "me"), 0o700))
	must.Do(os.WriteFile(cgroup, []byte("0::/docker/me\n"), 0o600))
	must.Do(os.WriteFile(filepath.Join(dir, "cpu.stat"), []byte("usage_usec 9000000"), 0o600))
	must.Do(os.WriteFile(filepath.Join(dir, "docker", "me", "cpu.stat"), []byte("usage_usec 2000000"), 0o600))
	if got := Own(); got != 2 {
		t.Errorf("this program used %v core-seconds, and the whole machine used 9", got)
	}
}

func TestCount(t *testing.T) {
	var got []float64
	lines := "      cpu    load average\n us sy id   1m   5m   15m\n 1 1 98 1.0 1.0 1.0\n\n 30 20 50 1 1 1\n 0 0 100 1 1 1\n25 0 75 1 1 1\n"
	count(strings.NewReader(lines), func(share float64) { got = append(got, share) })
	if !slices.Equal(got, []float64{0.5, 0, 0.25}) {
		t.Errorf("got %v", got)
	}
	if got := Used("usage_usec 2500000\nuser_usec 7"); got != 2.5 {
		t.Errorf("got %v", got)
	}
}

func TestFirstNumber(t *testing.T) {
	for text, want := range map[string]float64{"{ 3.25 4.00 }": 3.25, "{ 3,25 4,00 }": 3.25, "   1234 kB\nother 5": 1234} {
		if got := firstNumber(text); got != want {
			t.Errorf("%q gave %v", text, got)
		}
	}
	if err := must.Catch(func() { firstNumber("none") }); err == nil {
		t.Error("no number has to be an error")
	}
	if err := must.Catch(func() { say("false") }); err == nil {
		t.Error("a program that fails has to be an error")
	}
}

// A stand-in for git, so no real repository is needed. It checks that nothing
// is locked, and answers with what it was asked.
func TestCheckout(t *testing.T) {
	bin := t.TempDir()
	script := `#!/bin/sh
[ "$1 $2 $3" = "--no-optional-locks -C /some/code" ] || exit 1
case "$4" in
rev-parse) echo 0123abcd ;;
describe) echo v1.2.3-4-g0123abcd ;;
status) printf "$CHANGES" ;;
*) exit 1 ;; # a clean checkout has nothing else to say
esac
`
	if err := os.WriteFile(filepath.Join(bin, "git"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":/bin:/usr/bin")
	t.Setenv("CHANGES", "")
	want := Fabriq{Dir: "code", Commit: "0123abcd", Near: "v1.2.3-4-g0123abcd", Clean: true}
	if got := Checkout("/some/code"); got != want {
		t.Errorf("got %+v", got)
	}
}

// Another stand-in, for a checkout with changes: the difference is what the test
// says, and the new files are in a folder of the test. It refuses to read a
// folder's own settings for differences, which could start a program.
func TestChangesHaveAName(t *testing.T) {
	bin, code := t.TempDir(), t.TempDir()
	script := `#!/bin/sh
[ "$1 $2 $3" = "--no-optional-locks -C $CODE" ] || exit 1
shift 3
case "$*" in
"rev-parse HEAD") echo 0123abcd ;;
"rev-parse --show-toplevel") echo "$CODE" ;;
describe*) echo v1.2.3 ;;
"status --porcelain") echo " M old" ;;
"diff HEAD --binary --no-ext-diff --no-textconv") echo "$DIFF" ;;
"ls-files --others --exclude-standard --full-name -z :/") printf "$FILES" ;;
*) exit 1 ;;
esac
`
	must.Do(os.WriteFile(filepath.Join(bin, "git"), []byte(script), 0o755))
	t.Setenv("PATH", bin+":/bin:/usr/bin")
	t.Setenv("CODE", code)
	put := func(name, text string) { must.Do(os.WriteFile(filepath.Join(code, name), []byte(text), 0o600)) }
	put("new", "one")
	put("other", "one")
	must.Do(os.Mkdir(filepath.Join(code, "inner"), 0o700))
	must.Do(os.Symlink("nowhere", filepath.Join(code, "link")))
	known := map[string]string{}
	look := func(what, diff, files string) Fabriq {
		t.Helper()
		t.Setenv("DIFF", diff)
		t.Setenv("FILES", files)
		f := Checkout(code)
		if f.Clean || len(f.Changes) != 12 || f.Name() != "0123abcd with changes "+f.Changes {
			t.Errorf("%s: %+v is called %q", what, f, f.Name())
		}
		if same, ok := known[f.Changes]; ok {
			t.Errorf("%s has the same name as %s", what, same)
		}
		known[f.Changes] = what
		return f
	}
	first := look("a changed file", "+a", "")
	look("another change", "+b", "")
	look("a new file", "+a", `new\000`)
	look("a new file with another name", "+a", `other\000`)
	look("two new files", "+a", `new\000other\000`)
	look("a repository inside", "+a", `inner/\000`)
	look("a link", "+a", `link\000`)
	put("new", "two")
	look("a new file with other words", "+a", `new\000`)
	must.Do(os.Remove(filepath.Join(code, "link")))
	must.Do(os.Symlink("elsewhere", filepath.Join(code, "link")))
	look("a link to something else", "+a", `link\000`)
	t.Setenv("DIFF", "+a")
	t.Setenv("FILES", "")
	if again := Checkout(code); again != first {
		t.Errorf("the same changes are %+v and then %+v", first, again)
	}
	t.Setenv("FILES", `gone\000`)
	if err := must.Catch(func() { Checkout(code) }); err == nil {
		t.Error("a file that can't be read has to be an error")
	}
	if got := (Fabriq{Commit: "abc", Clean: true}).Name(); got != "abc" {
		t.Errorf("a clean checkout is called %q", got)
	}
}

// On Linux the memory comes from a file, where other numbers stand before it.
func TestResidentOnLinux(t *testing.T) {
	old := status
	defer func() { status = old }()
	status = filepath.Join(t.TempDir(), "status")
	must.Do(os.WriteFile(status, []byte("VmHWM:\t   99 kB\nVmRSS:\t   12 kB\nRssAnon:\t   7 kB\n"), 0o600))
	if got := Resident(); got != 12*1024 {
		t.Errorf("this program holds %d bytes", got)
	}
}
