package box

import (
	"bytes"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/must"
)

// standIn puts a program called docker first on the PATH. It writes down how it
// was called, one line each, and answers with what the test wants.
func standIn(t *testing.T, script string) (calls func() []string) {
	t.Helper()
	bin := t.TempDir()
	log := filepath.Join(bin, "calls")
	text := "#!/bin/sh\necho \"$@\" >> " + log + "\n" + script
	if err := os.WriteFile(filepath.Join(bin, "docker"), []byte(text), 0o755); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PATH", bin+":/bin:/usr/bin")
	return func() []string {
		all, _ := os.ReadFile(log)
		return strings.Split(strings.TrimSpace(string(all)), "\n")
	}
}

func TestOnlyOurOwnContainers(t *testing.T) {
	calls := standIn(t, "exit 0\n")
	for _, name := range []string{"", "a b", "../x", "A", "x;y", "*"} {
		for _, do := range []string{"stop", "kill", "again", "exec", "logs", "memory", "usage", "reads", "id"} {
			if err := must.Catch(func() { Docker{}.Do(Ask{Do: do, Name: name}) }); err == nil {
				t.Errorf("%s of %q was let through", do, name)
			}
		}
	}
	if got := calls(); got[0] != "" {
		t.Errorf("docker was called: %v", got)
	}
}

func TestWhatDockerIsTold(t *testing.T) {
	calls := standIn(t, "echo ' answer '\n")
	spec := Spec{
		Name: "pg-x", Image: "some:1", Env: []string{"A=1"}, Args: []string{"run", "me"}, Port: "5432", Memory: 100,
		Cores: "0-3", Mounts: []string{"/a:/b"}, Options: []string{"--ulimit", "nofile=1"},
	}
	for _, c := range []struct {
		ask  Ask
		want string
	}{
		{Ask{Do: "start", Spec: spec}, "run --detach --pull=never --name lotaki-bench-fabriq-pg-x --label lotaki.bench=fabriq --network lotaki-bench-fabriq-net --hostname pg-x --cpuset-cpus 0-3 --memory 100m --memory-swap 100m --shm-size 100m --publish 127.0.0.1::5432 --env A=1 --volume /a:/b --ulimit nofile=1 some:1 run me"},
		{Ask{Do: "start", Spec: Spec{Name: "y", Image: "i"}}, "run --detach --pull=never --name lotaki-bench-fabriq-y --label lotaki.bench=fabriq --network lotaki-bench-fabriq-net --hostname y --cpuset-cpus  --memory 0m --memory-swap 0m --shm-size 0m i"},
		{Ask{Do: "stop", Name: "x"}, "rm --force --volumes lotaki-bench-fabriq-x"},
		{Ask{Do: "kill", Name: "x"}, "kill --signal KILL lotaki-bench-fabriq-x"},
		{Ask{Do: "again", Name: "x"}, "start lotaki-bench-fabriq-x"},
		{Ask{Do: "exec", Name: "x", Args: []string{"du", "-s"}}, "exec lotaki-bench-fabriq-x du -s"},
		{Ask{Do: "logs", Name: "x"}, "logs --tail 30 lotaki-bench-fabriq-x"},
		{Ask{Do: "memory", Name: "x"}, "stats --no-stream --format {{.MemUsage}} lotaki-bench-fabriq-x"},
		{Ask{Do: "digest", Spec: spec}, "image inspect --format {{.Id}} some:1"},
		{Ask{Do: "usage", Name: "x"}, "exec lotaki-bench-fabriq-x cat /sys/fs/cgroup/cpu.stat"},
		{Ask{Do: "reads", Name: "x"}, "exec lotaki-bench-fabriq-x cat /sys/fs/cgroup/io.stat"},
		{Ask{Do: "id", Name: "x"}, "inspect --format {{.Id}} lotaki-bench-fabriq-x"},
		{Ask{Do: "names"}, "ps --all --filter label=lotaki.bench=fabriq --filter name=^/lotaki-bench-fabriq- --format {{.Names}}"},
	} {
		if got := (Docker{}).Do(c.ask); got != "answer" {
			t.Errorf("%s gave %q", c.ask.Do, got)
		}
		if all := calls(); all[len(all)-1] != c.want {
			t.Errorf("%s told docker\n%s, want\n%s", c.ask.Do, all[len(all)-1], c.want)
		}
	}
	if got := (Docker{}).Address("x", "80"); got != "answer" {
		t.Errorf("the address is %q", got)
	}
	if err := must.Catch(func() { Docker{}.Do(Ask{Do: "prune"}) }); err == nil || !strings.Contains(err.Error(), "don't know how") {
		t.Errorf("an unknown request gave %v", err)
	}
}

func TestDockerSaysWhy(t *testing.T) {
	standIn(t, "echo 'no such thing' >&2; exit 3\n")
	err := must.Catch(func() { Docker{}.Do(Ask{Do: "names"}) })
	if err == nil || !strings.Contains(err.Error(), "docker ps: exit status 3: no such thing") {
		t.Errorf("got %v", err)
	}
}

func TestNetworkIsMadeOnce(t *testing.T) {
	calls := standIn(t, "[ \"$2\" = ls ] && [ -n \"$THERE\" ] && echo id\nexit 0\n")
	Docker{}.Do(Ask{Do: "network"})
	t.Setenv("THERE", "1")
	Docker{}.Do(Ask{Do: "network"})
	want := []string{
		"network ls --filter name=^lotaki-bench-fabriq-net$ --quiet", "network create lotaki-bench-fabriq-net",
		"network ls --filter name=^lotaki-bench-fabriq-net$ --quiet",
	}
	if got := calls(); !slices.Equal(got, want) {
		t.Errorf("got %q", got)
	}
}

func TestClean(t *testing.T) {
	calls := standIn(t, "[ \"$1\" = ps ] && printf 'lotaki-bench-fabriq-a\\nlotaki-bench-fabriq-b\\n'\n[ \"$2\" = ls ] && echo id\nexit 0\n")
	if got := Clean(Docker{}); !slices.Equal(got, []string{"lotaki-bench-fabriq-a", "lotaki-bench-fabriq-b"}) {
		t.Errorf("removed %v", got)
	}
	got := calls()
	if !slices.Equal(got[1:3], []string{"rm --force --volumes lotaki-bench-fabriq-a", "rm --force --volumes lotaki-bench-fabriq-b"}) ||
		got[len(got)-1] != "network rm lotaki-bench-fabriq-net" {
		t.Errorf("docker was told %q", got)
	}
}

func TestFollow(t *testing.T) {
	standIn(t, "[ \"$1\" = logs ] && echo line && echo problem >&2\n[ \"$1\" = wait ] && echo 7\nexit 0\n")
	var out bytes.Buffer
	if code := (Docker{}).Follow(t.Context(), "x", &out); code != "7" || !strings.Contains(out.String(), "line\n") || !strings.Contains(out.String(), "problem\n") {
		t.Errorf("code %q and output %q", code, out.String())
	}
}

func TestBytes(t *testing.T) {
	for text, want := range map[string]int64{
		"512B / 1GiB": 512, "1.5KiB / 1GiB": 1536, "2MiB / 1GiB": 2 << 20, "1.5GiB / 4GiB": 3 << 29, "1TiB": 1 << 40,
	} {
		if got := Bytes(text); got != want {
			t.Errorf("%q is %d, want %d", text, got, want)
		}
	}
	if err := must.Catch(func() { Bytes("--") }); err == nil {
		t.Error("no size has to be an error")
	}
}

// one is a Docker that knows the IDs of its containers, and counts how often it
// was asked for more.
type one struct {
	id    string
	asked int
}

func (o *one) Do(a Ask) string {
	if a.Do == "id" {
		return o.id
	}
	o.asked++
	return "usage_usec 1"
}
func (*one) Address(string, string) string { return "" }

// A program in a container reads what its neighbours use by itself, and asks
// when it can't.
func TestUsageFromInside(t *testing.T) {
	oldGroups, oldOwn := groups, own
	defer func() { groups, own = oldGroups, oldOwn }()
	dir := t.TempDir()
	groups, own = dir, filepath.Join(dir, "self")
	mine, first, second := strings.Repeat("a1", 32), strings.Repeat("b2", 32), strings.Repeat("c3", 32)
	put := func(name, text string) {
		must.Do(os.MkdirAll(filepath.Dir(filepath.Join(dir, name)), 0o700))
		must.Do(os.WriteFile(filepath.Join(dir, name), []byte(text), 0o600))
	}
	docker := &one{id: first}
	s := Serve(docker, nil)
	defer s.Close()
	r := Remote{URL: strings.Replace(s.URL, "host.docker.internal", "127.0.0.1", 1), Key: s.Key}
	is := func(name, want string, asked int) {
		t.Helper()
		if got := r.Do(Ask{Do: "usage", Name: name}); got != want || docker.asked != asked {
			t.Errorf("got %q after asking %d times, want %q and %d", got, docker.asked, want, asked)
		}
	}
	is("n1", "usage_usec 1", 1) // not in a container
	put("self", "0::/\n")
	is("n1", "usage_usec 1", 2) // in one that can't see the others
	put("self", "0::/docker/"+mine+"\n")
	put("docker/"+first+"/cpu.stat", "usage_usec 77")
	is("n1", "usage_usec 77", 2)
	must.Do(os.RemoveAll(filepath.Join(dir, "docker", first)))
	docker.id = second
	put("docker/"+second+"/cpu.stat", "usage_usec 88")
	is("n1", "usage_usec 1", 3) // it was started again, as another one
	is("n1", "usage_usec 88", 3)
}

type echo struct{}

func (echo) Do(a Ask) string {
	must.True(a.Do != "fail", "it went wrong")
	return a.Do + " " + a.Name
}
func (echo) Address(string, string) string { return "" }

func TestServer(t *testing.T) {
	s := Serve(echo{}, Figures{"load": func() float64 { return 3.456 }})
	// Only a container knows this name, so the test uses the machine's own.
	r := Remote{URL: strings.Replace(s.URL, "host.docker.internal", "127.0.0.1", 1), Key: s.Key}
	if got := r.Do(Ask{Do: "stop", Name: "x"}); got != "stop x" {
		t.Errorf("got %q", got)
	}
	if got := r.Do(Ask{Do: "load"}); got != "3.46" {
		t.Errorf("the load is %q", got)
	}
	if err := must.Catch(func() { r.Do(Ask{Do: "fail"}) }); err == nil || !strings.Contains(err.Error(), "it went wrong") {
		t.Errorf("a failure gave %v", err)
	}
	if err := must.Catch(func() { Remote{URL: r.URL, Key: "guess"}.Do(Ask{Do: "load"}) }); err == nil || !strings.Contains(err.Error(), "wrong key") {
		t.Errorf("a wrong key gave %v", err)
	}
	if r.Address("pg-postgres", "5432") != "lotaki-bench-fabriq-pg-postgres:5432" {
		t.Errorf("the address is %q", r.Address("pg-postgres", "5432"))
	}
	s.Close()
	if _, err := http.Get(r.URL); err == nil {
		t.Error("it still listens")
	}
	if text, err := json.Marshal(Ask{Do: "x"}); err != nil || !strings.Contains(string(text), `"do":"x"`) {
		t.Errorf("%s %v", text, err)
	}
}

// Containers on Linux come in at the address that this machine has on their
// network. With Docker Desktop it has none, or there's no network, or no Docker.
func TestWhereContainersKnock(t *testing.T) {
	for answer, want := range map[string]string{
		"echo 127.0.0.1": "http://127.0.0.1:", "echo ::1": "http://[::1]:",
		"echo 192.0.2.1": "http://host.docker.internal:", "echo '<no value>'": "http://host.docker.internal:", "echo": "http://host.docker.internal:", "exit 1": "http://host.docker.internal:",
	} {
		calls := standIn(t, answer+"\n")
		s := Serve(echo{}, nil)
		if got := calls(); got[0] != "network inspect --format {{(index .IPAM.Config 0).Gateway}} lotaki-bench-fabriq-net" {
			t.Errorf("docker was asked %q", got)
		}
		if !strings.HasPrefix(s.URL, want) {
			t.Errorf("%q leads to %s, want %s", answer, s.URL, want)
		}
		r := Remote{URL: strings.Replace(s.URL, "host.docker.internal", "127.0.0.1", 1), Key: s.Key}
		if got := r.Do(Ask{Do: "stop", Name: "x"}); got != "stop x" {
			t.Errorf("%q: nobody answers at %s: %q", answer, s.URL, got)
		}
		s.Close()
	}
}

func TestHoldLock(t *testing.T) {
	t.Setenv("TMPDIR", t.TempDir())
	release := Hold("wait")
	if err := must.Catch(func() { Hold("busy") }); err == nil || !strings.Contains(err.Error(), "busy") {
		t.Errorf("second Hold gave %v", err)
	}
	release()
	Hold("free again")()
}
