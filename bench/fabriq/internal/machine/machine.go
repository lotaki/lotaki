// Package machine says what the numbers were measured on.
package machine

import (
	"bufio"
	"cmp"
	"crypto/sha256"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"runtime"
	"runtime/debug"
	"slices"
	"strconv"
	"strings"
	"sync"
	"syscall"

	"lotaki.dev/bench/fabriq/internal/must"
)

// Info describes the machine.
type Info struct {
	Name    string `json:"cpu"`
	Cores   int    `json:"cores"`
	Memory  int64  `json:"memory_bytes"`
	System  string `json:"system"`
	Go      string `json:"go"`
	Docker  string `json:"docker"`
	Threads int    `json:"gomaxprocs"`
}

// say runs a program and returns what it printed.
func say(name string, args ...string) string {
	return strings.TrimSpace(string(must.Get(exec.Command(name, args...).Output())))
}

// proc is where Linux says what it is and does. A Mac has no such folder, and is
// asked with its own programs.
var proc = "/proc"

func linux(file string) (text string, ok bool) {
	all, err := os.ReadFile(filepath.Join(proc, file))
	return string(all), err == nil
}

// Describe asks the machine what it is. It runs on the machine itself, never in
// a container.
func Describe() Info {
	i := Info{
		System: say("uname", "-srm"),
		Docker: say("docker", "version", "--format", "{{.Server.Version}} with {{.Server.Os}}/{{.Server.Arch}}"),
		Go:     runtime.Version(), Threads: runtime.GOMAXPROCS(0),
	}
	if cpus, ok := linux("cpuinfo"); ok {
		i.Name, i.Cores = processors(cpus)
		memory, _ := linux("meminfo")
		i.Memory = installed(memory)
		return i
	}
	i.Name = say("sysctl", "-n", "machdep.cpu.brand_string")
	i.Cores = must.Get(strconv.Atoi(say("sysctl", "-n", "hw.ncpu")))
	i.Memory = must.Get(strconv.ParseInt(say("sysctl", "-n", "hw.memsize"), 10, 64))
	return i
}

// processors reads Linux's cpuinfo: one part for each core. An ARM chip has no
// name there, only the numbers of its maker and its kind.
func processors(cpuinfo string) (name string, cores int) {
	first := map[string]string{}
	for line := range strings.Lines(cpuinfo) {
		key, value, _ := strings.Cut(line, ":")
		key = strings.TrimSpace(key)
		if key == "processor" {
			cores++
		}
		if _, known := first[key]; !known {
			first[key] = strings.TrimSpace(value)
		}
	}
	must.True(cores > 0, "cpuinfo has no processor in it")
	return cmp.Or(first["model name"], fmt.Sprintf("processor %s of maker %s", first["CPU part"], first["CPU implementer"])), cores
}

// installed reads the memory in bytes from Linux's meminfo.
func installed(meminfo string) int64 {
	_, rest, _ := strings.Cut(meminfo, "MemTotal:")
	return int64(firstNumber(rest)) * 1024
}

// ticks is how many parts of a second Linux counts in for programs, on every
// machine that this can run on.
const ticks = 100

// spent reads the core-seconds that a machine was busy from Linux's stat. Its
// first line has the ticks of all cores together: in programs, in programs that
// give way, in the system, idle, waiting for the disk, two for interrupts, and
// what the host of a virtual machine kept for itself. The last two are in the
// first two already.
func spent(stat string) float64 {
	fields := strings.Fields(strings.SplitN(stat, "\n", 2)[0])
	must.True(len(fields) >= 9 && fields[0] == "cpu", "stat begins with %q", fields)
	var sum float64
	for i, field := range fields[1:9] {
		if i != 3 && i != 4 { // idle, and idle until the disk answers
			sum += must.Get(strconv.ParseFloat(field, 64))
		}
	}
	return sum / ticks
}

var number = regexp.MustCompile(`[0-9]+([.,][0-9]+)?`)

// firstNumber reads the first number in text.
func firstNumber(text string) float64 {
	return must.Get(strconv.ParseFloat(strings.Replace(number.FindString(text), ",", ".", 1), 64))
}

// Load is how many programs wanted a core, on average, in the last minute.
func Load() float64 {
	if text, ok := linux("loadavg"); ok {
		return firstNumber(text)
	}
	return firstNumber(say("sysctl", "-n", "vm.loadavg"))
}

var (
	watch sync.Once
	mu    sync.Mutex
	busy  float64
)

// Busy is how many core-seconds everything on the machine has used since some
// moment, which is always the same. A Mac only knows it to the second. Like Load
// it only works on the machine itself.
func Busy() float64 {
	if text, ok := linux("stat"); ok {
		return spent(text)
	}
	watch.Do(func() {
		cmd := exec.Command("iostat", "-C", "-n", "0", "-w", "1") // goes on until this program ends
		out := must.Get(cmd.StdoutPipe())
		must.Do(cmd.Start())
		go count(out, func(share float64) {
			mu.Lock()
			defer mu.Unlock()
			busy += share * float64(runtime.NumCPU())
		})
	})
	mu.Lock()
	defer mu.Unlock()
	return busy
}

// count passes on what iostat prints every second: the shares of time spent in
// programs, in the system and idle. Its first line is about the time before.
func count(lines io.Reader, add func(share float64)) {
	first := true
	for in := bufio.NewScanner(lines); in.Scan(); {
		fields := strings.Fields(in.Text())
		if len(fields) < 3 {
			continue
		}
		idle, err := strconv.ParseFloat(fields[2], 64)
		if err != nil {
			continue // a heading
		}
		if !first {
			add((100 - idle) / 100)
		}
		first = false
	}
}

// Where Linux says which group this program is in, and what groups have used.
var cgroup, groups = "/proc/self/cgroup", "/sys/fs/cgroup"

// container is the part of a group's name that says it's a container's.
var container = regexp.MustCompile(`[0-9a-f]{64}`)

// Own is how many core-seconds this program and its finished children have
// used. In a container it counts the whole container. Outside of one the group
// may have other programs in it, so there it isn't asked.
func Own() float64 {
	if me, err := os.ReadFile(cgroup); err == nil && container.Match(me) {
		_, path, _ := strings.Cut(strings.TrimSpace(string(me)), "::")
		return Used(string(must.Get(os.ReadFile(filepath.Join(groups, path, "cpu.stat")))))
	}
	var total float64
	for _, who := range []int{syscall.RUSAGE_SELF, syscall.RUSAGE_CHILDREN} {
		var u syscall.Rusage
		must.Do(syscall.Getrusage(who, &u))
		total += float64(u.Utime.Nano()+u.Stime.Nano()) / 1e9
	}
	return total
}

// Used reads the core-seconds from the file that Linux keeps for a container.
func Used(stat string) float64 { return firstNumber(stat) / 1e6 }

var reads = regexp.MustCompile(`\brbytes=(\d+)`)

// FromDisk adds up what a container has read from all disks, in the file that
// Linux keeps for it. A container that has read nothing yet has an empty one.
func FromDisk(stat string) (bytes int64) {
	for _, m := range reads.FindAllStringSubmatch(stat, -1) {
		bytes += must.Get(strconv.ParseInt(m[1], 10, 64))
	}
	return bytes
}

// status is where Linux says what this program holds.
var status = "/proc/self/status"

// Resident is how much memory this program holds right now.
func Resident() int64 {
	if text, err := os.ReadFile(status); err == nil {
		_, rest, _ := strings.Cut(string(text), "VmRSS:")
		return int64(firstNumber(rest)) * 1024
	}
	return int64(firstNumber(say("ps", "-o", "rss=", "-p", strconv.Itoa(os.Getpid())))) * 1024
}

// Fabriq is the version of fabriq that was built in.
type Fabriq struct {
	// Released says that all of fabriq's modules are one released version, from
	// Go's module cache. Then that version is all there is to know. If not, the
	// rest is about the checkout that they were built from.
	Released bool `json:"released"`

	Dir    string `json:"dir,omitempty"`
	Commit string `json:"commit"`
	Near   string `json:"describe"`
	Clean  bool   `json:"clean"`
	// Changes is a hash of all that isn't in the commit, so that two checkouts
	// with other changes aren't taken for the same. It's empty in a clean one.
	Changes string `json:"changes,omitempty"`
}

// module is fabriq's own Go module. The others have names that go on from it.
const module = "github.com/xraph/fabriq"

// release is what the versions look like that somebody released. One that Go
// made up for a commit has more behind it.
var release = regexp.MustCompile(`^v\d+\.\d+\.\d+$`)

// Built says which fabriq a program has in it, from what Go noted when it built
// the program. If go.mod points to a checkout, that's what gets described. dir
// is for one that has moved since.
func Built(info *debug.BuildInfo, dir string) Fabriq {
	var versions []string
	for _, m := range info.Deps {
		if m.Path != module && !strings.HasPrefix(m.Path, module+"/") {
			continue
		}
		version := m.Version
		if r := m.Replace; r != nil {
			if r.Version == "" || r.Version == "(devel)" { // a folder has no version
				return Checkout(cmp.Or(dir, r.Path))
			}
			version = r.Path + " " + r.Version
		}
		if !slices.Contains(versions, version) {
			versions = append(versions, version)
		}
	}
	name := strings.Join(versions, " and ")
	return Fabriq{Commit: name, Near: name, Clean: true, Released: release.MatchString(name)}
}

// Source says where a fabriq that isn't a release comes from.
func (f Fabriq) Source() string {
	if f.Dir == "" {
		return f.Name()
	}
	return fmt.Sprintf("the checkout %s at %s, commit %s", f.Dir, f.Near, f.Name())
}

// Name says which fabriq this is: the release, or the commit and the changes if
// there are any.
func (f Fabriq) Name() string {
	if f.Clean {
		return f.Commit
	}
	return f.Commit + " with changes " + f.Changes
}

// source finds the files that Go takes into a program, and aside the ones among
// them that it never looks at.
var (
	source = regexp.MustCompile(`\.(go|c|cc|cpp|cxx|m|h|hh|hpp|hxx|f|F|for|f90|s|S|sx|swig|swigcxx|syso)$|(^|/)go\.(mod|sum)$`)
	aside  = regexp.MustCompile(`(^|/)([._]|(vendor|testdata)/)`)
)

// Checkout reads the version of a git checkout without changing it. Git can be
// told not to show a change, by its settings or by the repository. Go builds it
// all the same, so nothing here goes by what git shows as it is.
func Checkout(dir string) Fabriq {
	git := func(args ...string) string {
		return say("git", append([]string{"--no-optional-locks", "-C", dir}, args...)...)
	}
	files := func(args ...string) []string {
		all := git(append(append([]string{"ls-files", "--full-name", "-z"}, args...), ":/")...)
		return strings.FieldsFunc(all, func(r rune) bool { return r == 0 })
	}
	top := git("rev-parse", "--show-toplevel")
	sum, changed := sha256.New(), false
	add := func(name string) {
		changed = true
		_, _ = fmt.Fprintf(sum, "\x00%s\x00", name)
		// A link counts with where it points, since that may not be a file.
		if to, err := os.Readlink(filepath.Join(top, name)); err == nil {
			_, _ = io.WriteString(sum, to)
			return
		}
		text, err := os.ReadFile(filepath.Join(top, name))
		// A repository inside this one counts by its name, and so does a file that
		// git thinks is there and isn't.
		must.True(err == nil || errors.Is(err, syscall.EISDIR) || errors.Is(err, os.ErrNotExist), "%v", err)
		_, _ = sum.Write(text)
	}
	if diff := git("diff", "HEAD", "--binary", "--no-ext-diff", "--no-textconv"); diff != "" {
		changed = true
		_, _ = io.WriteString(sum, diff)
	}
	for _, name := range files("--others", "--exclude-standard") {
		add(name)
	}
	for _, name := range files("--others", "--ignored", "--exclude-standard") {
		if source.MatchString(name) && !aside.MatchString(name) {
			add(name)
		}
	}
	// The letter before a name is H for a file that git looks at. With any other
	// it was told not to, so the difference above doesn't have it.
	for _, line := range files("-v") {
		name := line[2:]
		if line[0] == 'H' {
			continue
		}
		if _, err := os.Lstat(filepath.Join(top, name)); err != nil || git("hash-object", filepath.Join(top, name)) != git("rev-parse", ":"+name) {
			add(name)
		}
	}
	f := Fabriq{
		Dir: filepath.Base(top), Commit: git("rev-parse", "HEAD"),
		Near: git("describe", "--tags", "--always", "--match", "v*"), Clean: !changed,
	}
	if changed {
		f.Changes = hex.EncodeToString(sum.Sum(nil))[:12]
	}
	return f
}
