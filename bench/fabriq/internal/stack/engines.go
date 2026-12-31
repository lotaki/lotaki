package stack

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/url"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/jackc/pgx/v5"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/must"
)

// The forms fabriq is measured in.
const (
	FormPostgres = "pg"     // Postgres and nothing else
	FormFull     = "full"   // with Redis, FalkorDB and Elasticsearch
	FormTotals   = "totals" // Postgres and ClickHouse, for large totals only
)

// Shape says how the containers are set up.
type Shape struct {
	Form   string `json:"form"`
	Spare  bool   `json:"spare"`     // a second set, for the rows that start from nothing
	Memory int    `json:"memory_mb"` // for all containers and fabriq together
	Cores  string `json:"cores"`     // shared by all of them
	Pool   int    `json:"postgres_pool"`
	Built  string `json:"built"`       // which fabriq loads the data
	Shards int    `json:"most_shards"` // Elasticsearch's own limit is 1,000
}

// share gives each engine its part of the memory, in hundredths. What is left
// is for the program with fabriq in it. FalkorDB gets a fifth because it takes
// more than a megabyte for each workspace.
var share = map[string]map[string]int{
	FormPostgres: {"postgres": 85},
	FormFull:     {"postgres": 37, "elasticsearch": 22, "falkordb": 20, "redis": 7},
	FormTotals:   {"postgres": 42, "clickhouse": 43},
}

// Part is the memory of one engine, or of fabriq's own program under
// "fabriq", in megabytes.
func (s Shape) Part(name string) int {
	left := 100
	for engine, part := range share[s.Form] {
		if engine == name {
			return s.Memory * part / 100
		}
		left -= part
	}
	return s.Memory * left / 100
}

// set is the start of the names of the containers.
func (s Shape) set() string {
	if s.Spare {
		return s.Form + "-spare-"
	}
	return s.Form + "-"
}

const password = "bench" // for containers that only listen on this machine

// Containers lists what the form needs. They use the images that fabriq's own
// tests use. Postgres is always the first.
func (s Shape) Containers() []box.Spec {
	mb := s.Part("postgres")
	specs := []box.Spec{{
		Name: "postgres", Image: "timescale/timescaledb-ha:pg16-all", Port: "5432", Data: "/home/postgres/pgdata",
		Env: []string{"POSTGRES_USER=bench", "POSTGRES_PASSWORD=" + password, "POSTGRES_DB=bench"},
		Args: []string{
			"postgres",
			"-c", fmt.Sprintf("shared_buffers=%dMB", mb/4),
			"-c", fmt.Sprintf("effective_cache_size=%dMB", mb*3/4),
			"-c", fmt.Sprintf("maintenance_work_mem=%dMB", mb/8),
			"-c", "work_mem=16MB", "-c", "max_connections=400", "-c", "random_page_cost=1.1",
			"-c", "effective_io_concurrency=200", "-c", "max_wal_size=8GB", "-c", "checkpoint_completion_target=0.9",
			"-c", "fsync=on", "-c", "synchronous_commit=on", "-c", "full_page_writes=on",
			"-c", "shared_preload_libraries=timescaledb",
		},
	}}
	if s.Form == FormFull {
		heap := s.Part("elasticsearch") / 2
		specs = append(
			specs,
			box.Spec{
				Name: "redis", Image: "redis:7-alpine", Port: "6379", Data: "/data",
				Args: []string{"redis-server", "--appendonly", "yes", "--appendfsync", "everysec"},
			},
			// The image lets 25 queries wait and refuses the next one, which is
			// too few for 64 clients. The other two are as they come.
			box.Spec{
				Name: "falkordb", Image: "falkordb/falkordb:v4.2.2", Port: "6379", Data: "/data",
				Env: []string{"FALKORDB_ARGS=MAX_QUEUED_QUERIES 1000 TIMEOUT 1000 RESULTSET_SIZE 10000"},
			},
			box.Spec{
				Name: "elasticsearch", Image: "elasticsearch:9.4.1", Port: "9200", Data: "/usr/share/elasticsearch/data",
				Env: []string{
					"discovery.type=single-node", "xpack.security.enabled=false",
					fmt.Sprintf("ES_JAVA_OPTS=-Xms%dm -Xmx%dm", heap, heap),
					"cluster.max_shards_per_node=" + strconv.Itoa(s.Shards),
				},
			},
		)
	}
	if s.Form == FormTotals {
		specs = append(specs, box.Spec{
			Name: "clickhouse", Image: "clickhouse/clickhouse-server:24.3", Port: "8123", Data: "/var/lib/clickhouse",
			Env:     []string{"CLICKHOUSE_USER=bench", "CLICKHOUSE_PASSWORD=" + password, "CLICKHOUSE_DB=bench"},
			Options: []string{"--ulimit", "nofile=262144:262144"},
		})
	}
	for i := range specs {
		specs[i].Memory, specs[i].Cores = s.Part(specs[i].Name), s.Cores
		specs[i].Name = s.set() + specs[i].Name
	}
	return specs
}

// Engines are the running containers of one form.
type Engines struct {
	Shape Shape
	Boxes box.Boxes
	Specs []box.Spec

	mu    sync.Mutex
	last  map[string]float64 // what each container had used when last asked
	gone  float64            // by containers that aren't there any more
	spare *Engines           // the second set, while a row works with it
}

// Find describes the containers of a form without starting them.
func Find(b box.Boxes, s Shape) *Engines {
	return &Engines{Shape: s, Boxes: b, Specs: s.Containers(), last: map[string]float64{}}
}

// Start starts the containers, all at once, and waits until they answer.
func (e *Engines) Start(ctx context.Context) {
	e.Boxes.Do(box.Ask{Do: "network"})
	e.each(func(s box.Spec) { e.Boxes.Do(box.Ask{Do: "start", Spec: s}) })
	e.Ready(ctx)
}

// Stop removes the containers and what they stored.
func (e *Engines) Stop() {
	e.each(func(s box.Spec) { e.Boxes.Do(box.Ask{Do: "stop", Name: s.Name}) })
}

// Kill ends the containers without a warning, like a power cut would. Their
// counters begin again at zero after that, so they're read once more before.
func (e *Engines) Kill() {
	e.Used()
	e.each(func(s box.Spec) { e.Boxes.Do(box.Ask{Do: "kill", Name: s.Name}) })
}

// Again starts killed containers and waits until they answer.
func (e *Engines) Again(ctx context.Context) {
	e.each(func(s box.Spec) { e.Boxes.Do(box.Ask{Do: "again", Name: s.Name}) })
	e.Ready(ctx)
}

// each does something to all containers at the same time.
func (e *Engines) each(do func(box.Spec)) {
	failed := make(chan error, len(e.Specs))
	for _, s := range e.Specs {
		go func() { failed <- must.Catch(func() { do(s) }) }()
	}
	var all []error
	for range e.Specs {
		all = append(all, <-failed)
	}
	must.Do(errors.Join(all...))
}

// address finds the container of an engine, or gives "" when the form has none.
func (e *Engines) address(engine string) string {
	for _, s := range e.Specs {
		if s.Name == e.Shape.set()+engine {
			return e.Boxes.Address(s.Name, s.Port)
		}
	}
	return ""
}

// Owner is how to log in as the owner of the tables. Extra settings go on the
// end, each as name=value.
func (e *Engines) Owner(settings ...string) string { return e.login("bench", settings) }

// App is how fabriq logs in: as a role that has to obey row level security.
func (e *Engines) App(settings ...string) string { return e.login("bench_app", settings) }

func (e *Engines) login(user string, settings []string) string {
	q := url.Values{"sslmode": {"disable"}}
	var options []string
	for _, s := range settings {
		options = append(options, "-c "+s)
	}
	if len(options) > 0 {
		q.Set("options", strings.Join(options, " "))
	}
	// Postgres reads a plus sign in the options as a plus sign.
	query := strings.ReplaceAll(q.Encode(), "+", "%20")
	return fmt.Sprintf("postgres://%s:%s@%s/bench?%s", user, password, e.address("postgres"), query)
}

// Cluster is how to log in as the owner without naming a database.
func (e *Engines) Cluster() string {
	return fmt.Sprintf("postgres://bench:%s@%s/bench?sslmode=disable", password, e.address("postgres"))
}

// Wait is how long an engine may take to start.
var Wait = 100 * time.Second

// Ready waits until every engine takes requests.
func (e *Engines) Ready(ctx context.Context) {
	e.each(func(s box.Spec) {
		trip := e.trip(ctx, strings.TrimPrefix(s.Name, e.Shape.set()))
		defer trip.close()
		var err error
		for end := time.Now().Add(Wait); time.Now().Before(end); time.Sleep(50 * time.Millisecond) {
			if err = must.Catch(trip.once); err == nil {
				return
			}
			trip.close()
		}
		must.True(false, "%s didn't start: %v: %s", s.Name, err, e.Boxes.Do(box.Ask{Do: "logs", Name: s.Name}))
	})
}

// trip asks an engine the smallest thing it can answer.
type trip struct {
	once  func()
	close func()
}

func (e *Engines) trip(ctx context.Context, engine string) trip {
	switch engine {
	case "postgres":
		var conn *pgx.Conn
		return trip{func() {
			if conn == nil {
				conn = must.Get(pgx.Connect(ctx, e.Owner()))
			}
			must.Get(conn.Exec(ctx, "SELECT 1"))
		}, func() {
			if conn != nil {
				_ = conn.Close(ctx)
			}
			conn = nil
		}}
	case "elasticsearch":
		return web("http://%s/_cluster/health?wait_for_status=yellow&timeout=1s", e, engine)
	case "clickhouse":
		return web("http://%s/ping", e, engine)
	}
	// Redis and FalkorDB speak the same language.
	var conn net.Conn
	return trip{func() {
		if conn == nil {
			dialer := net.Dialer{Timeout: time.Second}
			conn = must.Get(dialer.DialContext(ctx, "tcp", e.address(engine)))
		}
		deadline := time.Now().Add(time.Second)
		if d, ok := ctx.Deadline(); ok && d.Before(deadline) {
			deadline = d
		}
		must.Do(conn.SetDeadline(deadline))
		must.Get(conn.Write([]byte("PING\r\n")))
		answer := make([]byte, 64)
		n := must.Get(conn.Read(answer))
		must.True(strings.HasPrefix(string(answer[:n]), "+PONG"), "%s says %q", engine, answer[:n])
	}, func() {
		if conn != nil {
			_ = conn.Close()
		}
		conn = nil
	}}
}

func web(form string, e *Engines, engine string) trip {
	return trip{func() { Fetch(http.MethodGet, fmt.Sprintf(form, e.address(engine)), "") }, func() {}}
}

// Fetch asks a web address and returns the answer.
func Fetch(method, address, body string) string {
	req := must.Get(http.NewRequest(method, address, strings.NewReader(body)))
	req.Header.Set("Content-Type", "application/json")
	res := must.Get(http.DefaultClient.Do(req))
	defer func() { _ = res.Body.Close() }()
	text := string(must.Get(io.ReadAll(res.Body)))
	must.True(res.StatusCode < 300, "%s answered %s: %.300s", address, res.Status, text)
	return text
}

// ClickHouse runs a statement in ClickHouse, with rows to insert if there are any.
func (e *Engines) ClickHouse(statement string, rows io.Reader) string {
	q := url.Values{"query": {statement}, "user": {"bench"}, "password": {password}, "database": {"bench"}}
	res := must.Get(http.Post("http://"+e.address("clickhouse")+"/?"+q.Encode(), "text/plain", rows))
	defer func() { _ = res.Body.Close() }()
	text := string(must.Get(io.ReadAll(res.Body)))
	must.True(res.StatusCode == http.StatusOK, "clickhouse: %.300s", text)
	return strings.TrimSpace(text)
}

// RoundTrip times the smallest request to every engine, one after another.
func (e *Engines) RoundTrip(ctx context.Context, times int) map[string][]time.Duration {
	out := map[string][]time.Duration{}
	for _, s := range e.Specs {
		engine := strings.TrimPrefix(s.Name, e.Shape.set())
		t := e.trip(ctx, engine)
		for range times / 10 {
			t.once() // warm up
		}
		for range times {
			start := time.Now()
			t.once()
			out[engine] = append(out[engine], time.Since(start))
		}
		t.close()
	}
	return out
}

// Memory is how much each container holds, in bytes.
func (e *Engines) Memory() map[string]int64 {
	return e.sizes(func(s box.Spec) int64 {
		return box.Bytes(e.Boxes.Do(box.Ask{Do: "memory", Name: s.Name}))
	})
}

// Disk is how much each container has stored, in bytes.
func (e *Engines) Disk() map[string]int64 {
	return e.sizes(func(s box.Spec) int64 {
		text := e.Boxes.Do(box.Ask{Do: "exec", Name: s.Name, Args: []string{"du", "-sk", s.Data}})
		return 1024 * must.Get(strconv.ParseInt(strings.Fields(text)[0], 10, 64))
	})
}

// FromDisk is how much a container has read from the disk since it started, in
// bytes. What it finds in memory isn't in it. It says false when there is no such
// container, or when Docker doesn't count that.
func (e *Engines) FromDisk(engine string) (bytes int64, known bool) {
	if engine == "" {
		return 0, false
	}
	err := must.Catch(func() {
		bytes = machine.FromDisk(e.Boxes.Do(box.Ask{Do: "reads", Name: e.Shape.set() + engine}))
	})
	return bytes, err == nil
}

// sizes asks about every container at the same time, because Docker takes
// about two seconds for each answer.
func (e *Engines) sizes(of func(box.Spec) int64) map[string]int64 {
	out := map[string]int64{}
	var mu sync.Mutex
	e.each(func(s box.Spec) {
		bytes := of(s)
		mu.Lock()
		defer mu.Unlock()
		out[strings.TrimPrefix(s.Name, e.Shape.set())] = bytes
	})
	return out
}

// Used is how many core-seconds the containers have used so far, the spare
// ones included. It never goes down: a container that isn't there keeps what
// it had, and one that began again at zero is added to that.
func (e *Engines) Used() float64 {
	e.each(func(s box.Spec) {
		_ = must.Catch(func() { // it may not be there
			used := machine.Used(e.Boxes.Do(box.Ask{Do: "usage", Name: s.Name}))
			e.mu.Lock()
			defer e.mu.Unlock()
			if used < e.last[s.Name] {
				e.gone += e.last[s.Name]
			}
			e.last[s.Name] = used
		})
	})
	e.mu.Lock()
	defer e.mu.Unlock()
	total := e.gone
	for _, used := range e.last {
		total += used
	}
	if e.spare != nil {
		total += e.spare.Used()
	}
	return total
}

// Borrow counts what a second set of containers uses as this tool's own work,
// until the function that it returns is called.
func (e *Engines) Borrow(spare *Engines) (done func()) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.spare = spare
	return func() {
		e.mu.Lock()
		defer e.mu.Unlock()
		e.gone += e.spare.Used()
		e.spare = nil
	}
}

// Redis says how often each of its commands was called, since it started.
func (e *Engines) Redis() map[string]int64 {
	conn := must.Get(net.Dial("tcp", e.address("redis")))
	defer func() { _ = conn.Close() }()
	must.Get(io.WriteString(conn, "INFO commandstats\r\nQUIT\r\n"))
	return calls(string(must.Get(io.ReadAll(conn))))
}

// CheckRedis checks that Redis still answers in the full form.
func (e *Engines) CheckRedis(ctx context.Context) error {
	if e.Shape.Form != FormFull {
		return nil
	}
	return must.Catch(func() {
		must.True(e.address("redis") != "", "redis has no running address")
		trip := e.trip(ctx, "redis")
		defer trip.close()
		trip.once()
	})
}

// calls reads lines like cmdstat_get:calls=12,usec=34.
func calls(info string) map[string]int64 {
	out := map[string]int64{}
	for line := range strings.Lines(info) {
		name, rest, found := strings.Cut(strings.TrimPrefix(line, "cmdstat_"), ":calls=")
		if n, _, _ := strings.Cut(rest, ","); found {
			out[name] = must.Get(strconv.ParseInt(n, 10, 64))
		}
	}
	return out
}

// Flush is what Postgres's own tool says about flushing one block to disk, as
// it prints it. Every write has to wait for at least one of these.
func (e *Engines) Flush() []string {
	file := e.Specs[0].Data + "/flush-test"
	text := e.Boxes.Do(box.Ask{Do: "exec", Name: e.Specs[0].Name, Args: []string{
		"sh", "-c", "pg_test_fsync -s 1 -f " + file + " 2>&1 | grep -m 5 usecs/op; rm -f " + file, // stops after one block
	}})
	var out []string
	for line := range strings.Lines(text) {
		out = append(out, strings.Join(strings.Fields(line), " "))
	}
	return out
}

// Settings are the settings of Postgres that aren't its defaults, and the
// versions of everything that's running.
func (e *Engines) Settings(ctx context.Context) (settings, versions map[string]string) {
	settings, versions = map[string]string{}, map[string]string{}
	conn := must.Get(pgx.Connect(ctx, e.Owner()))
	defer func() { _ = conn.Close(ctx) }()
	pairs := func(into map[string]string, sql string) {
		var k, v string
		must.Get(pgx.ForEachRow(must.Get(conn.Query(ctx, sql)), []any{&k, &v}, func() error { into[k] = v; return nil }))
	}
	pairs(settings, `SELECT name, setting || coalesce(' ' || unit, '') FROM pg_settings
		WHERE source NOT IN ('default', 'override', 'client') AND name !~ '(directory|file|_path|locale|lc_|TimeZone|timezone)'`)
	pairs(versions, `SELECT 'postgres', current_setting('server_version') UNION ALL
		SELECT extname::text, extversion FROM pg_extension WHERE extname IN ('timescaledb', 'vector', 'postgis')`)
	for _, s := range e.Specs {
		versions["image "+s.Image] = e.Boxes.Do(box.Ask{Do: "digest", Spec: s})
	}
	if at := e.address("elasticsearch"); at != "" {
		var es struct{ Version struct{ Number string } }
		must.Do(json.Unmarshal([]byte(Fetch(http.MethodGet, "http://"+at, "")), &es))
		versions["elasticsearch"] = es.Version.Number
	}
	return settings, versions
}
