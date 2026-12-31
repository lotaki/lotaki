package machine

import (
	"fmt"
	"math"
	"os"
	"path/filepath"
	"runtime"
	"runtime/debug"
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
	put := func(name, text string) {
		must.Do(os.MkdirAll(filepath.Dir(filepath.Join(dir, name)), 0o700))
		must.Do(os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600))
	}
	put("cpu.stat", "usage_usec 9000000000")
	put("user.slice/me.scope/cpu.stat", "usage_usec 8000000000")
	id := strings.Repeat("0a", 32)
	for i, group := range []string{"docker/" + id, "system.slice/docker-" + id + ".scope"} { // the two ways to name it
		put("self", "0::/"+group+"\n")
		put(group+"/cpu.stat", fmt.Sprintf("usage_usec %d000000", 1002+i))
		if got := Own(); got != float64(1002+i) {
			t.Errorf("in %s this program used %v core-seconds", group, got)
		}
	}
	put("self", "0::/user.slice/me.scope\n")
	if got := Own(); got > 1000 {
		t.Errorf("%v core-seconds are those of everybody who is logged in", got)
	}
}

// What a Linux in a virtual machine on a Mac said, and one on an ordinary PC.
const (
	armCPU = "processor\t: 0\nBogoMIPS\t: 48.00\nFeatures\t: fp asimd\nCPU implementer\t: 0x61\nCPU architecture: 8\nCPU variant\t: 0x0\nCPU part\t: 0x000\nCPU revision\t: 0\n\n" +
		"processor\t: 1\nBogoMIPS\t: 48.00\nFeatures\t: fp asimd\nCPU implementer\t: 0x61\nCPU architecture: 8\nCPU variant\t: 0x0\nCPU part\t: 0x001\nCPU revision\t: 0\n\n"
	pcCPU = "processor\t: 0\nvendor_id\t: AuthenticAMD\ncpu family\t: 25\nmodel\t\t: 97\nmodel name\t: AMD Ryzen 9 7950X 16-Core Processor\nstepping\t: 2\ncore id\t\t: 0\ncpu cores\t: 16\n\n" +
		"processor\t: 1\nmodel name\t: AMD Ryzen 9 7950X 16-Core Processor\n\nprocessor\t: 2\nmodel name\t: AMD Ryzen 9 7950X 16-Core Processor\n\n"
	someMemory = "MemTotal:       32808744 kB\nMemFree:        21326216 kB\nMemAvailable:   27786240 kB\nBuffers:         1476704 kB\n"
	someStat   = "cpu  706546 2 319285 14323446 428611 10 124853 5 77 7\ncpu0 35690 0 27903 771687 24945 0 32465 0 0 0\nintr 1\n"
	someLoad   = "1.49 2.50 2.45 2/1289 22\n"
)

// asLinux has this program read those instead of asking the machine.
func asLinux(t *testing.T, files map[string]string) {
	t.Helper()
	old := proc
	t.Cleanup(func() { proc = old })
	proc = t.TempDir()
	for name, text := range files {
		must.Do(os.WriteFile(filepath.Join(proc, name), []byte(text), 0o600))
	}
}

func TestOnLinux(t *testing.T) {
	asLinux(t, map[string]string{"cpuinfo": pcCPU, "meminfo": someMemory, "stat": someStat, "loadavg": someLoad})
	i := Describe()
	if i.Name != "AMD Ryzen 9 7950X 16-Core Processor" || i.Cores != 3 || i.Memory != 32808744*1024 || i.System == "" || i.Docker == "" || i.Go != runtime.Version() || i.Threads == 0 {
		t.Errorf("got %+v", i)
	}
	if got := Load(); got != 1.49 {
		t.Errorf("the load is %v", got)
	}
	if got := Busy(); math.Abs(got-11507.01) > 1e-6 { // 706546 + 2 + 319285 + 10 + 124853 + 5 of a hundredth
		t.Errorf("it was busy for %v core-seconds", got)
	}
	if name, cores := processors(armCPU); name != "processor 0x000 of maker 0x61" || cores != 2 {
		t.Errorf("got %q and %d", name, cores)
	}
	for what, read := range map[string]func(){
		"no processors": func() { processors("vendor_id : x\n") }, "no memory": func() { installed("Buffers: 7 kB\n") },
		"no cores": func() { spent("intr 1 2 3 4 5 6 7 8 9\n") }, "too few numbers": func() { spent("cpu 1 2 3 4 5 6 7\n") },
		"no numbers": func() { spent("cpu a b c d e f g h\n") }, "nothing": func() { spent("") },
	} {
		if err := must.Catch(read); err == nil {
			t.Errorf("%s has to be an error", what)
		}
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
// is locked, and that git isn't asked for what its settings can change.
func TestCheckout(t *testing.T) {
	bin := t.TempDir()
	script := `#!/bin/sh
[ "$1 $2 $3" = "--no-optional-locks -C /some/code" ] || exit 1
shift 3
case "$*" in
"rev-parse HEAD") echo 0123abcd ;;
"rev-parse --show-toplevel") echo /some/code ;;
describe*) echo v1.2.3-4-g0123abcd ;;
"diff HEAD --binary --no-ext-diff --no-textconv" | "ls-files --full-name -z --others --exclude-standard :/") ;;
"ls-files --full-name -z --others --ignored --exclude-standard :/") printf 'bin/tool\000.x/a.go\000a/_b/c.go\000vendor/a.go\000a/testdata/b.go\000go.sum.old\000' ;;
"ls-files --full-name -z -v :/") printf 'H a.go\000H b c.go\000' ;;
*) exit 1 ;;
esac
`
	if err := os.WriteFile(filepath.Join(bin, "git"), []byte(script), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":/bin:/usr/bin")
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
"diff HEAD --binary --no-ext-diff --no-textconv") echo "$DIFF" ;;
"ls-files --full-name -z --others --exclude-standard :/") printf "$FILES" ;;
"ls-files --full-name -z --others --ignored --exclude-standard :/") printf "$IGNORED" ;;
"ls-files --full-name -z -v :/") ;;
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
	look("a file that git still names and that's gone", "+a", `gone\000`)
	look("a new file and nothing else", "", `new\000`)
	for _, name := range []string{"a.go", "deep/b.s", "go.mod", "x/go.sum", "c.syso"} {
		t.Setenv("IGNORED", name+`\000`)
		look("the ignored file "+name, "", "")
	}
	t.Setenv("IGNORED", "")
	must.Do(os.Mkdir(filepath.Join(code, "shut"), 0))
	t.Setenv("FILES", `shut/x\000`)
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

// repository makes one with two files in it.
func repository(t *testing.T, name string) (dir string) {
	t.Helper()
	dir = filepath.Join(t.TempDir(), name)
	must.Do(os.Mkdir(dir, 0o700))
	for _, name := range []string{"a b.go", "c.go"} {
		must.Do(os.WriteFile(filepath.Join(dir, name), []byte("package a\n"), 0o600))
	}
	for _, args := range [][]string{{"init", "-q"}, {"add", "-A"}, {"commit", "-qm", "one"}} {
		say("git", append([]string{"-C", dir, "-c", "user.name=a", "-c", "user.email=a@example.test"}, args...)...)
	}
	return dir
}

// The same with git itself, for the files that it was told not to look at.
func TestFilesThatGitDoesNotLookAt(t *testing.T) {
	dir := t.TempDir()
	git := func(args ...string) {
		say("git", append([]string{"-C", dir, "-c", "user.name=a", "-c", "user.email=a@example.test"}, args...)...)
	}
	put := func(name, text string) { must.Do(os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600)) }
	git("init", "-q")
	put("a b.go", "package a\n")
	put("c.go", "package a\n")
	git("add", "-A")
	git("commit", "-qm", "one")
	first := Checkout(dir)
	git("update-index", "--skip-worktree", "a b.go")
	git("update-index", "--assume-unchanged", "c.go")
	if got := Checkout(dir); got != first || !got.Clean || got.Changes != "" {
		t.Errorf("nothing has changed, and %+v is now %+v", first, got)
	}
	names := map[string]bool{first.Name(): true}
	for what, change := range map[string]func(){
		"one is changed":  func() { put("a b.go", "package a // slower\n") },
		"both":            func() { put("a b.go", "package a // slower\n"); put("c.go", "package a // slower\n") },
		"another is gone": func() { must.Do(os.Remove(filepath.Join(dir, "c.go"))) },
	} {
		change()
		got := Checkout(dir)
		if got.Clean || names[got.Name()] {
			t.Errorf("%s: %+v", what, got)
		}
		names[got.Name()] = true
		put("a b.go", "package a\n")
		put("c.go", "package a\n")
	}
}

// What Go notes in a program about the modules in it decides whether this is a
// release. One module from a checkout, or of another version, and it isn't.
func TestBuilt(t *testing.T) {
	mod := func(path, version string, replace *debug.Module) *debug.Module {
		return &debug.Module{Path: path, Version: version, Replace: replace}
	}
	const fabriq, core, other = "github.com/xraph/fabriq", "github.com/xraph/fabriq/core", "github.com/xraph/fabriqs"
	for name, c := range map[string]struct {
		deps []*debug.Module
		want Fabriq
	}{
		"a release": {
			[]*debug.Module{mod(fabriq, "v1.10.6", nil), mod(core, "v1.10.6", nil), mod(other, "v3.0.0", &debug.Module{Path: "/x"})},
			Fabriq{Released: true, Commit: "v1.10.6", Near: "v1.10.6", Clean: true},
		},
		"a commit": {
			[]*debug.Module{mod(fabriq, "v1.10.7-0.20261230012842-d7516738c0a1", nil)},
			Fabriq{Commit: "v1.10.7-0.20261230012842-d7516738c0a1", Near: "v1.10.7-0.20261230012842-d7516738c0a1", Clean: true},
		},
		"two versions": {
			[]*debug.Module{mod(fabriq, "v1.10.6", nil), mod(core, "v1.10.5", nil)},
			Fabriq{Commit: "v1.10.6 and v1.10.5", Near: "v1.10.6 and v1.10.5", Clean: true},
		},
		"a copy of somebody else": {
			[]*debug.Module{mod(fabriq, "v1.10.6", &debug.Module{Path: "example.test/fork", Version: "v1.10.6"})},
			Fabriq{Commit: "example.test/fork v1.10.6", Near: "example.test/fork v1.10.6", Clean: true},
		},
		"no fabriq": {[]*debug.Module{mod(other, "v3.0.0", nil)}, Fabriq{Clean: true}},
	} {
		got := Built(&debug.BuildInfo{Deps: c.deps}, "")
		if got != c.want {
			t.Errorf("%s: got %+v, want %+v", name, got, c.want)
		}
		if got.Source() != c.want.Commit {
			t.Errorf("%s comes from %q", name, got.Source())
		}
	}
	// One module out of a folder is enough, and then the folder says what it is.
	here, moved := repository(t, "here"), repository(t, "moved")
	for _, version := range []string{"", "(devel)"} { // Go gives a folder the second one
		for elsewhere, want := range map[string]string{"": "here", moved: "moved"} {
			got := Built(&debug.BuildInfo{Deps: []*debug.Module{
				mod(fabriq, "v1.10.6", nil), mod(core, "v1.10.6", &debug.Module{Path: here, Version: version}),
			}}, elsewhere)
			if got.Released || got.Dir != want || !got.Clean || len(got.Commit) != 40 {
				t.Errorf("version %q and -fabriq %q: got %+v", version, elsewhere, got)
			}
		}
	}
	f := Fabriq{Dir: "fabriq", Commit: "abc", Near: "v1.2.3-4-gabc", Changes: "123"}
	if got := f.Source(); got != "the checkout fabriq at v1.2.3-4-gabc, commit abc with changes 123" {
		t.Errorf("it comes from %q", got)
	}
}

func TestReadFromTheDisk(t *testing.T) {
	for text, want := range map[string]int64{
		"": 0, "254:0 rbytes=24576 wbytes=128671744 rios=6 wios=61 dbytes=0 dios=0": 24576,
		"8:0 rbytes=1 wbytes=2 rios=3\n8:16 wbytes=5 rbytes=40\n253:1 rios=7\n": 41,
	} {
		if got := FromDisk(text); got != want {
			t.Errorf("%q gave %d, want %d", text, got, want)
		}
	}
}
