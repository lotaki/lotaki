// Package machine says what the numbers were measured on.
package machine

import (
	"bufio"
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

// Describe asks the Mac what it is. It runs on the Mac, never in a container.
func Describe() Info {
	return Info{
		Name:   say("sysctl", "-n", "machdep.cpu.brand_string"),
		Cores:  must.Get(strconv.Atoi(say("sysctl", "-n", "hw.ncpu"))),
		Memory: must.Get(strconv.ParseInt(say("sysctl", "-n", "hw.memsize"), 10, 64)),
		System: say("uname", "-srm"),
		Docker: say("docker", "version", "--format", "{{.Server.Version}} with {{.Server.Os}}/{{.Server.Arch}}"),
		Go:     runtime.Version(), Threads: runtime.GOMAXPROCS(0),
	}
}

var number = regexp.MustCompile(`[0-9]+([.,][0-9]+)?`)

// firstNumber reads the first number in text.
func firstNumber(text string) float64 {
	return must.Get(strconv.ParseFloat(strings.Replace(number.FindString(text), ",", ".", 1), 64))
}

// Load is how many programs wanted a core, on average, in the last minute.
func Load() float64 { return firstNumber(say("sysctl", "-n", "vm.loadavg")) }

var (
	watch sync.Once
	mu    sync.Mutex
	busy  float64
)

// Busy is how many core-seconds everything on the Mac has used since the first
// call, to the second. Like Load it only works on the Mac itself.
func Busy() float64 {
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

// Own is how many core-seconds this program and its finished children have
// used. In a container it counts the whole container.
func Own() float64 {
	if me, err := os.ReadFile(cgroup); err == nil {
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

// Fabriq is the version of the fabriq checkout that was built in.
type Fabriq struct {
	Dir    string `json:"dir"`
	Commit string `json:"commit"`
	Near   string `json:"describe"`
	Clean  bool   `json:"clean"`
	// Changes is a hash of all that isn't in the commit, so that two checkouts
	// with other changes aren't taken for the same. It's empty in a clean one.
	Changes string `json:"changes,omitempty"`
}

// Name says which fabriq this is: the commit, and the changes if there are any.
func (f Fabriq) Name() string {
	if f.Clean {
		return f.Commit
	}
	return f.Commit + " with changes " + f.Changes
}

// Checkout reads the version of a git checkout without changing it.
func Checkout(dir string) Fabriq {
	git := func(args ...string) string {
		return say("git", append([]string{"--no-optional-locks", "-C", dir}, args...)...)
	}
	f := Fabriq{
		Dir: filepath.Base(dir), Commit: git("rev-parse", "HEAD"),
		Near: git("describe", "--tags", "--always", "--match", "v*"), Clean: git("status", "--porcelain") == "",
	}
	if !f.Clean {
		sum := sha256.New()
		_, _ = io.WriteString(sum, git("diff", "HEAD", "--binary", "--no-ext-diff", "--no-textconv"))
		top := git("rev-parse", "--show-toplevel")
		for _, name := range strings.FieldsFunc(git("ls-files", "--others", "--exclude-standard", "--full-name", "-z", ":/"), func(r rune) bool { return r == 0 }) {
			_, _ = fmt.Fprintf(sum, "\x00%s\x00", name)
			// A link counts with where it points, since that may not be a file.
			if to, err := os.Readlink(filepath.Join(top, name)); err == nil {
				_, _ = io.WriteString(sum, to)
				continue
			}
			text, err := os.ReadFile(filepath.Join(top, name))
			must.True(err == nil || errors.Is(err, syscall.EISDIR), "%v", err) // a repository inside this one counts by its name
			_, _ = sum.Write(text)
		}
		f.Changes = hex.EncodeToString(sum.Sum(nil))[:12]
	}
	return f
}
