package stack

import (
	"context"
	"errors"
	"io"
	"net"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/xraph/fabriq/core/tenant"
	"github.com/xraph/warden"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
)

// nobody stands in for Docker with containers that never answer.
type nobody struct{ asked *[]string }

func (n nobody) Do(a box.Ask) string {
	must.True(a.Do != "kill", "it won't die")
	if n.asked != nil {
		*n.asked = append(*n.asked, a.Do+" "+a.Name)
	}
	return "out of memory"
}

func (nobody) Address(string, string) string { return "127.0.0.1:1" }

func TestEverybodySharesTheSameMemory(t *testing.T) {
	for _, form := range []string{FormPostgres, FormFull, FormTotals} {
		s := Shape{Form: form, Memory: 10_000, Cores: "0-3"}
		all := s.Part("fabriq")
		if all < 1000 {
			t.Errorf("%s leaves fabriq %d MB", form, all)
		}
		specs := s.Containers()
		for _, c := range specs {
			all += c.Memory
			if c.Cores != "0-3" || !strings.HasPrefix(c.Name, form+"-") || c.Memory == 0 || c.Data == "" {
				t.Errorf("%+v isn't complete", c)
			}
		}
		if all != s.Memory {
			t.Errorf("%s uses %d MB of %d", form, all, s.Memory)
		}
		if specs[0].Name != form+"-postgres" {
			t.Errorf("the first container is %s", specs[0].Name)
		}
	}
	spare := Shape{Form: "pg", Spare: true}
	if got := spare.Containers()[0].Name; got != "pg-spare-postgres" {
		t.Errorf("the spare one is called %s", got)
	}
}

// Comparing Lotaki with a Postgres that doesn't flush would be cheating.
func TestPostgresFlushesBeforeItAnswers(t *testing.T) {
	args := strings.Join(Shape{Form: FormPostgres, Memory: 1000}.Containers()[0].Args, " ")
	for _, want := range []string{"fsync=on", "synchronous_commit=on", "full_page_writes=on"} {
		if !strings.Contains(args, want) {
			t.Errorf("%s isn't set: %s", want, args)
		}
	}
}

// Redis keeps fabriq's streams of changes, so losing them would be cheating too.
// And one connection for 64 users would make fabriq look slow, or a graph that
// refuses all of them but 25.
func TestFabriqGetsWhatItNeeds(t *testing.T) {
	s := Shape{Form: FormFull, Memory: 1000, Pool: 17}
	for _, c := range s.Containers() {
		if c.Name == "full-redis" && !slices.Equal(c.Args, []string{"redis-server", "--appendonly", "yes", "--appendfsync", "everysec"}) {
			t.Errorf("redis is started with %v", c.Args)
		}
		if c.Name == "full-falkordb" && !strings.Contains(strings.Join(c.Env, " "), "FALKORDB_ARGS=MAX_QUEUED_QUERIES 1000 ") {
			t.Errorf("falkordb is started with %v", c.Env)
		}
	}
	e := Find(nobody{}, s)
	if got := e.Config(Want{Local: true}); got.Postgres.PoolSize != 17 || !got.Cache.L1Enabled || got.Redis.Addr == "" || got.FalkorDB.Addr == "" || len(got.Elasticsearch.Addrs) != 1 || got.Postgres.NativeFallback {
		t.Errorf("the full form gets %+v", got)
	}
	s.Form = FormPostgres
	if got := Find(nobody{}, s).Config(Want{}); got.Postgres.PoolSize != 17 || !got.Postgres.NativeFallback || got.Cache.L1Enabled || got.Redis.Addr != "" {
		t.Errorf("the form with only Postgres gets %+v", got)
	}
}

// The plan's rows need these: five for a card besides the key, one for each
// other list, and one for the vectors. Somebody who takes one away has to say
// so here too.
func TestIndexes(t *testing.T) {
	want := []string{
		"CREATE UNIQUE INDEX bench_members_email ON bench_members (tenant_id, email)",
		"CREATE INDEX bench_boards_tenant ON bench_boards (tenant_id)",
		"CREATE INDEX bench_cards_place ON bench_cards (tenant_id, board, lane, position)",
		"CREATE INDEX bench_cards_assignee ON bench_cards (tenant_id, assignee)",
		"CREATE INDEX bench_cards_site ON bench_cards (tenant_id, site, kind, due DESC, id)",
		"CREATE INDEX bench_cards_kind ON bench_cards (tenant_id, kind, due DESC, id)",
		"CREATE INDEX bench_cards_blocked ON bench_cards (tenant_id, blocked_by)",
		"CREATE INDEX bench_comments_card ON bench_comments (tenant_id, card, at)",
		"CREATE INDEX fabriq_embeddings_hnsw_idx ON fabriq_embeddings USING hnsw (embedding vector_cosine_ops)",
	}
	if !slices.Equal(indexes, want) {
		t.Errorf("the indexes are\n%s", strings.Join(indexes, "\n"))
	}
}

// meters is a Docker with a counter for each container that is there.
type meters struct {
	mu   sync.Mutex
	used map[string]int
}

func (m *meters) Do(a box.Ask) string {
	m.mu.Lock()
	defer m.mu.Unlock()
	used, there := m.used[a.Name]
	must.True(a.Do != "usage" || there, "no such container")
	return "usage_usec " + strconv.Itoa(used*1_000_000)
}

func (*meters) Address(string, string) string { return "" }

// A counter that begins again, or that's gone, mustn't make this tool's own
// work look like somebody else's.
func TestUsedNeverGoesDown(t *testing.T) {
	m := &meters{used: map[string]int{"totals-postgres": 5, "totals-clickhouse": 7}}
	e := Find(m, Shape{Form: FormTotals})
	is := func(want float64) {
		t.Helper()
		if got := e.Used(); got != want {
			t.Errorf("%v core-seconds, want %v", got, want)
		}
	}
	is(12)
	m.used["totals-postgres"] = 10
	e.Kill() // looks once more before
	m.used["totals-postgres"], m.used["totals-clickhouse"] = 1, 0
	is(10 + 7 + 1)
	delete(m.used, "totals-postgres")
	is(18)
	m.used["totals-postgres"] = 0
	is(18)
	spare := Find(m, Shape{Form: FormTotals, Spare: true})
	done := e.Borrow(spare)
	m.used["totals-spare-postgres"] = 4
	is(22)
	delete(m.used, "totals-spare-postgres")
	is(22)
	done()
	is(22)
}

func TestCallsInRedis(t *testing.T) {
	got := calls("# Commandstats\r\ncmdstat_get:calls=12,usec=34,usec_per_call=2.8\r\ncmdstat_config|get:calls=3,usec=1\r\n+OK\r\n")
	if got["get"] != 12 || got["config|get"] != 3 || len(got) != 2 {
		t.Errorf("got %v", got)
	}
}

// Containers that -keep left are only used again when they are what this run
// asks for.
func TestWhatIsLoaded(t *testing.T) {
	e := Find(nobody{}, Shape{Form: FormPostgres, Memory: 6144, Cores: "0-3", Pool: 64, Built: "abc"})
	if !e.holds(data.Small, "small", e.specs()) || e.holds(data.Full, "small", e.specs()) || e.holds(data.Small, "", "") {
		t.Error("the size has to be the same")
	}
	for name, s := range map[string]Shape{
		"memory":  {Form: FormPostgres, Memory: 16384, Cores: "0-3", Pool: 64, Built: "abc"},
		"cores":   {Form: FormPostgres, Memory: 6144, Cores: "0-7", Pool: 64, Built: "abc"},
		"pool":    {Form: FormPostgres, Memory: 6144, Cores: "0-3", Pool: 8, Built: "abc"},
		"version": {Form: FormPostgres, Memory: 6144, Cores: "0-3", Pool: 64, Built: "abc with changes 123"},
	} {
		if err := must.Catch(func() { Find(nobody{}, s).holds(data.Small, "small", e.specs()) }); err == nil || !strings.Contains(err.Error(), "other settings") {
			t.Errorf("other %s: %v", name, err)
		}
	}
}

func TestAnswersAreCounted(t *testing.T) {
	cfg := warden.DefaultConfig()
	cfg.CacheTTL = time.Minute
	a, req := remember(cfg), &warden.CheckRequest{Resource: warden.Resource{Type: "card", ID: "c"}}
	if _, known := a.Get(t.Context(), "w0000", "", req); known {
		t.Error("it knows what nobody told it")
	}
	a.Set(t.Context(), "w0000", "", req, &warden.CheckResult{})
	if _, known := a.Get(t.Context(), "w0000", "", req); !known || a.Asked.Load() != 2 {
		t.Errorf("it remembers: %v, and was asked %d times", known, a.Asked.Load())
	}
}

func TestLogins(t *testing.T) {
	e := Find(nobody{}, Shape{Form: FormPostgres})
	if got, want := e.App("a.b=1", "c=x y"), "postgres://bench_app:bench@127.0.0.1:1/bench?options=-c%20a.b%3D1%20-c%20c%3Dx%20y&sslmode=disable"; got != want {
		t.Errorf("got  %s\nwant %s", got, want)
	}
	if got, want := e.Owner(), "postgres://bench:bench@127.0.0.1:1/bench?sslmode=disable"; got != want {
		t.Errorf("got  %s\nwant %s", got, want)
	}
	if e.Cluster() != e.Owner() {
		t.Errorf("got %s", e.Cluster())
	}
	if got := e.address("redis"); got != "" {
		t.Errorf("this form has no redis, and it's at %s", got)
	}
}

func TestContainersThatDoNotAnswer(t *testing.T) {
	before := Wait
	defer func() { Wait = before }()
	Wait = 120 * time.Millisecond
	for _, form := range []string{FormPostgres, FormFull, FormTotals} {
		err := must.Catch(func() { Find(nobody{}, Shape{Form: form}).Ready(t.Context()) })
		if err == nil || !strings.Contains(err.Error(), "didn't start") || !strings.Contains(err.Error(), "out of memory") {
			t.Errorf("%s: %v", form, err)
		}
	}
	if err := must.Catch(func() { Find(nobody{}, Shape{Form: FormFull}).Kill() }); err == nil {
		t.Error("a failure in one container was lost")
	}
	var asked []string
	Find(nobody{&asked}, Shape{Form: FormPostgres}).Stop()
	if !slices.Equal(asked, []string{"stop pg-postgres"}) {
		t.Errorf("asked %v", asked)
	}
	if Find(nobody{}, Shape{Form: FormPostgres}).Loaded(t.Context(), data.Small) {
		t.Error("nothing can be loaded there")
	}
}

func TestTheWorkerStartsAgainAndSaysWhy(t *testing.T) {
	f := &Fabric{Errs: make(chan error, 2)}
	ctx, stop := context.WithCancel(t.Context())
	runs := 0
	f.supervise(ctx, func() error {
		switch runs++; runs {
		case 1:
			panic("no good")
		case 4:
			stop()
			return ctx.Err()
		}
		return errors.New("fell over")
	})
	f.workers.Wait()
	if err := f.Trouble(); runs != 4 || err == nil || err.Error() != "fabriq panicked: no good\nfell over" {
		t.Errorf("after %d runs: %v", runs, err)
	}
	if err := f.Trouble(); err != nil {
		t.Errorf("the same trouble twice: %v", err)
	}
	var closed *Fabric
	closed.Close()
	if closed.Trouble() == nil {
		t.Error("a closed fabriq can't be fine")
	}
}

func TestRowsStopWhenTold(t *testing.T) {
	v := data.NewVectors()
	for row := range vectorRows(data.Small, v, 1, 4).Rows {
		if row[2] != data.CardID(1) || !strings.HasPrefix(row[3], "[") || strings.Count(row[3], ",") != data.Dims-1 {
			t.Errorf("got %.200v", row)
		}
		break
	}
	n := 0
	for row := range reshape(data.Small.BoardRows(), []string{"name"}, func(r []string) []string { return r[3:] }).Rows {
		if n++; len(row) != 1 || !strings.HasPrefix(row[0], "Board ") {
			t.Errorf("got %v", row)
		}
		break
	}
	if n != 1 {
		t.Error("there are no rows")
	}
}

func TestTogetherStopsWithAFailure(t *testing.T) {
	ran := false
	err := must.Catch(func() {
		together(func() { must.True(false, "first") }, func() { ran = true })
	})
	if err == nil || !strings.Contains(err.Error(), "first") || !ran {
		t.Errorf("got %v, and the other one ran: %v", err, ran)
	}
}

// disk is a Docker that counts what the containers read, or can't.
type disk map[string]string

func (d disk) Do(a box.Ask) string {
	text, ok := d[a.Do+" "+a.Name]
	must.True(ok, "cat: /sys/fs/cgroup/io.stat: No such file or directory")
	return text
}

func (disk) Address(string, string) string { return "" }

func TestWhatIsReadFromTheDisk(t *testing.T) {
	e := Find(disk{"reads totals-postgres": "8:0 rbytes=7 wbytes=9"}, Shape{Form: FormTotals})
	for engine, want := range map[string]int64{"postgres": 7, "clickhouse": -1, "": -1} {
		if got, known := e.FromDisk(engine); known != (want >= 0) || known && got != want {
			t.Errorf("%q read %d, %v, want %d", engine, got, known, want)
		}
	}
}

// each tells about every container that failed, and not just about the last.
func TestEveryContainerThatFailsIsNamed(t *testing.T) {
	e := Find(disk{}, Shape{Form: FormFull})
	err := must.Catch(func() {
		e.each(func(s box.Spec) { must.True(strings.HasSuffix(s.Name, "redis"), "no %s", s.Name) })
	})
	for _, name := range []string{"no full-postgres", "no full-falkordb", "no full-elasticsearch"} {
		if err == nil || !strings.Contains(err.Error(), name) {
			t.Errorf("%q isn't in %v", name, err)
		}
	}
}

type staticBoxes struct {
	addr string
	mem  string
}

func (s staticBoxes) Do(a box.Ask) string {
	if a.Do == "memory" {
		return s.mem
	}
	return ""
}

func (s staticBoxes) Address(name, _ string) string {
	if strings.HasSuffix(name, "redis") {
		return s.addr
	}
	return ""
}

func TestStackHelpersOffline(t *testing.T) {
	if card, ok := Registry(false).Get("card"); !ok || card.Spec.Cache != nil {
		t.Fatalf("Registry(false) card=%+v ok=%v", card, ok)
	}
	if card, ok := Registry(true).Get("card"); !ok || card.Spec.Cache == nil {
		t.Fatalf("Registry(true) card=%+v ok=%v", card, ok)
	}
	if got := (Shape{Form: FormFull, Memory: 1024, Cores: "0-3"}).String(); got != "full with 1024 MB and cores 0-3" {
		t.Errorf("Shape.String() = %q", got)
	}
	if got, err := tenant.Require(In(t.Context(), 2)); err != nil || got != data.Tenant(2) {
		t.Errorf("In(2) gave %q, %v", got, err)
	}
	if got, err := tenant.Require(Tenant(t.Context(), "custom")); err != nil || got != "custom" {
		t.Errorf("Tenant gave %q, %v", got, err)
	}
	if got := unixTime("0"); got != "1970-01-01T00:00:00Z" {
		t.Errorf("unixTime(0) = %q", got)
	}
	out := must.Get(io.ReadAll(stream(data.Table{
		Columns: []string{"a", "b"},
		Rows: func(yield func([]string) bool) {
			yield([]string{"1", "two"})
		},
	})))
	if string(out) != "1,two\n" {
		t.Errorf("stream() = %q", out)
	}

	e := Find(staticBoxes{mem: "2MiB / 4MiB"}, Shape{Form: FormPostgres})
	if mem := e.Memory(); mem["postgres"] != 2<<20 {
		t.Errorf("Memory() = %v", mem)
	}
	if err := e.CheckRedis(t.Context()); err != nil {
		t.Errorf("CheckRedis on pg form gave %v", err)
	}

	// Empty address in full form must fail CheckRedis.
	if err := Find(staticBoxes{}, Shape{Form: FormFull}).CheckRedis(t.Context()); err == nil {
		t.Error("CheckRedis with empty address returned nil")
	}

	// Closed listener must fail CheckRedis; +PONG listener must pass; commandstats must parse in Redis().
	ln := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	closedAddr := ln.Addr().String()
	_ = ln.Close()
	if err := Find(staticBoxes{addr: closedAddr}, Shape{Form: FormFull}).CheckRedis(t.Context()); err == nil {
		t.Error("CheckRedis with closed port returned nil")
	}

	srv := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	t.Cleanup(func() { _ = srv.Close() })
	go func() {
		for {
			conn, err := srv.Accept()
			if err != nil {
				return
			}
			buf := make([]byte, 64)
			n, _ := conn.Read(buf)
			if strings.HasPrefix(string(buf[:n]), "PING") {
				_, _ = io.WriteString(conn, "+PONG\r\n")
			} else {
				_, _ = io.WriteString(conn, "cmdstat_get:calls=5,usec=1\r\ncmdstat_set:calls=2,usec=1\r\n")
			}
			_ = conn.Close()
		}
	}()
	full := Find(staticBoxes{addr: srv.Addr().String()}, Shape{Form: FormFull})
	if err := full.CheckRedis(t.Context()); err != nil {
		t.Errorf("CheckRedis with +PONG gave %v", err)
	}
	if stats := full.Redis(); stats["get"] != 5 || stats["set"] != 2 {
		t.Errorf("Redis() = %v", stats)
	}

	h := Hold(nil, nil, Registry(false))
	if h.Errs == nil || h.Reg == nil {
		t.Errorf("Hold returned incomplete Fabric: %+v", h)
	}
}

func TestReview6CheckRedisRespectsCancelledContext(t *testing.T) {
	srv := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	t.Cleanup(func() { _ = srv.Close() })
	go func() {
		for {
			conn, err := srv.Accept()
			if err != nil {
				return
			}
			_, _ = io.WriteString(conn, "+PONG\r\n")
			_ = conn.Close()
		}
	}()
	full := Find(staticBoxes{addr: srv.Addr().String()}, Shape{Form: FormFull})
	ctx, cancel := context.WithCancel(t.Context())
	cancel()
	if err := full.CheckRedis(ctx); !errors.Is(err, context.Canceled) {
		t.Errorf("CheckRedis with cancelled ctx gave %v, want context.Canceled", err)
	}

	hang := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	t.Cleanup(func() { _ = hang.Close() })
	go func() {
		conn, err := hang.Accept()
		if err != nil {
			return
		}
		defer func() { _ = conn.Close() }()
		<-t.Context().Done()
	}()
	hangFull := Find(staticBoxes{addr: hang.Addr().String()}, Shape{Form: FormFull})
	shortCtx, shortCancel := context.WithTimeout(t.Context(), 50*time.Millisecond)
	defer shortCancel()
	if err := hangFull.CheckRedis(shortCtx); err == nil || !strings.Contains(err.Error(), "timeout") {
		t.Errorf("CheckRedis with 50ms deadline gave %v, want i/o timeout", err)
	}
}
