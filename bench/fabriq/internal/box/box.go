// Package box starts, watches and removes the containers of this tool, and
// never touches any other. Every name gets the prefix below, and a name with
// anything odd in it is refused.
package box

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"sync"

	"lotaki.dev/bench/fabriq/internal/must"
)

// Prefix starts the name of every container and network of this tool.
const Prefix = "lotaki-bench-fabriq-"

// label is on every container of this tool. One without it isn't ours, whatever
// it's called.
const label = "lotaki.bench=fabriq"

// Spec is one container.
type Spec struct {
	Name    string   `json:"name"` // without the prefix
	Image   string   `json:"image"`
	Env     []string `json:"env"`
	Args    []string `json:"args"`
	Port    string   `json:"port"`   // the port inside the container
	Memory  int      `json:"memory"` // in megabytes
	Cores   string   `json:"cores"`  // the cores it may run on, like "0-7"
	Mounts  []string `json:"mounts"`
	Data    string   `json:"data"`    // the folder that holds its data
	Options []string `json:"options"` // more arguments for docker run
}

// Ask is one request to Docker.
type Ask struct {
	Do   string   `json:"do"`
	Name string   `json:"name"`
	Spec Spec     `json:"spec"`
	Args []string `json:"args"`
}

// Boxes is where requests go: straight to Docker, or to a Server that does.
type Boxes interface {
	Do(ask Ask) string
	// Address is where a program that uses these Boxes can reach a container.
	Address(name, port string) string
}

// Docker runs the docker program on this machine.
type Docker struct{}

var plain = regexp.MustCompile(`^[a-z0-9-]+$`)

func full(name string) string {
	must.True(plain.MatchString(name), "box: %q can't be the name of a container", name)
	return Prefix + name
}

func docker(args ...string) string {
	var errs bytes.Buffer
	cmd := exec.Command("docker", args...)
	cmd.Stderr = &errs
	out, err := cmd.Output()
	must.True(err == nil, "docker %s: %v: %s", args[0], err, strings.TrimSpace(errs.String()))
	return strings.TrimSpace(string(out))
}

// Do carries out one request.
func (Docker) Do(ask Ask) string {
	switch ask.Do {
	case "start":
		return docker(runArgs(ask.Spec)...)
	case "stop":
		return docker("rm", "--force", "--volumes", full(ask.Name))
	case "kill":
		return docker("kill", "--signal", "KILL", full(ask.Name))
	case "again":
		return docker("start", full(ask.Name))
	case "exec":
		return docker(append([]string{"exec", full(ask.Name)}, ask.Args...)...)
	case "logs":
		return docker("logs", "--tail", "30", full(ask.Name))
	case "usage":
		return docker("exec", full(ask.Name), "cat", "/sys/fs/cgroup/cpu.stat")
	case "id":
		return docker("inspect", "--format", "{{.Id}}", full(ask.Name))
	case "memory":
		return docker("stats", "--no-stream", "--format", "{{.MemUsage}}", full(ask.Name))
	case "digest":
		return docker("image", "inspect", "--format", "{{.Id}}", ask.Spec.Image)
	case "names":
		return docker("ps", "--all", "--filter", "label="+label, "--filter", "name=^/"+Prefix, "--format", "{{.Names}}")
	case "network":
		if docker("network", "ls", "--filter", "name=^"+Prefix+"net$", "--quiet") == "" {
			return docker("network", "create", Prefix+"net")
		}
		return ""
	}
	must.True(false, "box: don't know how to %q", ask.Do)
	return ""
}

func runArgs(s Spec) []string {
	args := []string{
		"run", "--detach", "--pull=never", "--name", full(s.Name), "--label", label,
		"--network", Prefix + "net", "--hostname", s.Name, "--cpuset-cpus", s.Cores,
		"--memory", strconv.Itoa(s.Memory) + "m", "--memory-swap", strconv.Itoa(s.Memory) + "m",
		"--shm-size", strconv.Itoa(s.Memory) + "m", // Postgres builds indexes in it, and it counts as memory
	}
	if s.Port != "" {
		args = append(args, "--publish", "127.0.0.1::"+s.Port)
	}
	for _, e := range s.Env {
		args = append(args, "--env", e)
	}
	for _, m := range s.Mounts {
		args = append(args, "--volume", m)
	}
	args = append(args, s.Options...)
	return append(append(args, s.Image), s.Args...)
}

// Follow copies what a container prints to w until it ends, and returns its
// exit code.
func (Docker) Follow(ctx context.Context, name string, w io.Writer) string {
	cmd := exec.CommandContext(ctx, "docker", "logs", "--follow", full(name))
	cmd.Stdout, cmd.Stderr = w, w
	must.Do(cmd.Run())
	return docker("wait", full(name))
}

// Address is the port on this machine that leads to the container.
func (Docker) Address(name, port string) string {
	first, _, _ := strings.Cut(docker("port", full(name), port), "\n")
	return first
}

// Clean removes every container of this tool, and its network.
func Clean(b Boxes) []string {
	names := strings.Fields(b.Do(Ask{Do: "names"}))
	for _, name := range names {
		b.Do(Ask{Do: "stop", Name: strings.TrimPrefix(name, Prefix)})
	}
	if docker("network", "ls", "--filter", "name=^"+Prefix+"net$", "--quiet") != "" {
		docker("network", "rm", Prefix+"net")
	}
	return names
}

var size = regexp.MustCompile(`^([0-9.]+)([KMGT]?)i?B`)

// Bytes reads a size the way Docker writes it, like "1.5GiB / 4GiB".
func Bytes(text string) int64 {
	m := size.FindStringSubmatch(text)
	must.True(m != nil, "box: %q isn't a size", text)
	unit := int64(1) << (10 * max(strings.Index(" KMGT", m[2]), 0))
	return int64(must.Get(strconv.ParseFloat(m[1], 64)) * float64(unit))
}

// Server lets a program inside a container ask for the same things. It
// listens on this machine only, and every request needs the key.
type Server struct {
	URL string
	Key string
	srv *http.Server
}

// Figures are asked for through the same door, because only the Mac knows them.
type Figures map[string]func() float64

// Serve starts a Server in front of b.
func Serve(b Boxes, figures Figures) *Server {
	l := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	s := &Server{Key: rand.Text()}
	s.URL = fmt.Sprintf("http://host.docker.internal:%d", l.Addr().(*net.TCPAddr).Port)
	s.srv = &http.Server{Handler: http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Key") != s.Key {
			http.Error(w, "wrong key", http.StatusForbidden)
			return
		}
		var text string
		err := must.Catch(func() {
			var ask Ask
			must.Do(json.NewDecoder(r.Body).Decode(&ask))
			if figure, ok := figures[ask.Do]; ok {
				text = strconv.FormatFloat(figure(), 'f', 2, 64)
				return
			}
			text = b.Do(ask)
		})
		if err != nil {
			http.Error(w, err.Error(), http.StatusTeapot)
			return
		}
		_, _ = io.WriteString(w, text)
	})}
	go func() { _ = s.srv.Serve(l) }()
	return s
}

// Close stops listening.
func (s *Server) Close() { must.Do(s.srv.Shutdown(context.Background())) }

// Remote sends requests to a Server.
type Remote struct{ URL, Key string }

// ids remembers which container has which name, and groups is where Linux
// keeps what each of them used.
var (
	ids    sync.Map
	groups = "/sys/fs/cgroup"
	own    = "/proc/self/cgroup"
	oneID  = regexp.MustCompile(`[0-9a-f]{64}`)
)

// usage reads what a container has used, straight from Linux. It's asked for
// every second while something is measured, and going through Docker for it
// would keep a core of the Mac busy. This program's own container has to see
// the groups of the others, which is what --cgroupns host is for.
func (r Remote) usage(name string) (string, bool) {
	id, known := ids.Load(name)
	if !known {
		id = r.ask(Ask{Do: "id", Name: name})
		ids.Store(name, id)
	}
	me, _ := os.ReadFile(own)
	_, path, _ := strings.Cut(strings.TrimSpace(string(me)), "::")
	stat, err := os.ReadFile(filepath.Join(groups, oneID.ReplaceAllString(path, id.(string)), "cpu.stat"))
	if err != nil || !oneID.MatchString(path) {
		ids.Delete(name) // it may have been started again since
		return "", false
	}
	return string(stat), true
}

// Do carries out one request on the machine where the Server runs.
func (r Remote) Do(ask Ask) string {
	if ask.Do == "usage" {
		if stat, ok := r.usage(ask.Name); ok {
			return stat
		}
	}
	return r.ask(ask)
}

func (r Remote) ask(ask Ask) string {
	req := must.Get(http.NewRequest(http.MethodPost, r.URL, bytes.NewReader(must.Get(json.Marshal(ask)))))
	req.Header.Set("Key", r.Key)
	res := must.Get(http.DefaultClient.Do(req))
	defer func() { _ = res.Body.Close() }()
	text := string(must.Get(io.ReadAll(res.Body)))
	must.True(res.StatusCode == http.StatusOK, "%s", strings.TrimSpace(text))
	return text
}

// Address is the container's own name: both sit on the same network.
func (Remote) Address(name, port string) string { return net.JoinHostPort(full(name), port) }
