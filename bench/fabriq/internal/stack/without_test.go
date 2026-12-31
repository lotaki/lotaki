package stack

import (
	"bufio"
	"io"
	"net"
	"net/http"
	"net/http/httptest"
	"slices"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/must"
)

// places are containers that somebody in this test stands in for.
type places struct {
	at     map[string]string // by the port
	answer func(a box.Ask) string
}

func (p places) Do(a box.Ask) string           { return p.answer(a) }
func (p places) Address(_, port string) string { return p.at[port] }

// speak answers like Redis, a line for each line, with what says gives.
func speak(t *testing.T, says func(line string) string) string {
	t.Helper()
	listen := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	t.Cleanup(func() { _ = listen.Close() })
	go func() {
		for {
			conn, err := listen.Accept()
			if err != nil {
				return
			}
			go func() {
				defer func() { _ = conn.Close() }()
				for in := bufio.NewScanner(conn); in.Scan(); {
					_, _ = io.WriteString(conn, says(in.Text())+"\r\n")
				}
			}()
		}
	}()
	return listen.Addr().String()
}

// Every engine but Postgres can be asked for a sign of life here.
func TestRoundTrips(t *testing.T) {
	asked := map[string]int{}
	web := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		asked[r.URL.Path]++
		if r.URL.Path != "/_cluster/health" && r.URL.Path != "/ping" {
			w.WriteHeader(http.StatusTeapot)
		}
	}))
	defer web.Close()
	at := strings.TrimPrefix(web.URL, "http://")
	says := "+PONG"
	redis := speak(t, func(string) string { return says })
	for _, form := range []string{FormFull, FormTotals} {
		e := Find(places{at: map[string]string{"6379": redis, "9200": at, "8123": at}}, Shape{Form: form, Memory: 1000})
		e.Specs = e.Specs[1:]
		e.Ready(t.Context())
		got := e.RoundTrip(t.Context(), 20)
		if len(got) != len(e.Specs) {
			t.Errorf("%s: %d engines answered", form, len(got))
		}
		for engine, took := range got {
			if len(took) != 20 || slices.Min(took) <= 0 {
				t.Errorf("%s took %v", engine, took)
			}
		}
	}
	if asked["/_cluster/health"] < 20 || asked["/ping"] < 20 {
		t.Errorf("asked %v", asked)
	}
	says = "-LOADING"
	e := Find(places{at: map[string]string{"6379": redis}}, Shape{Form: FormFull, Memory: 1000})
	if err := must.Catch(e.trip(t.Context(), "redis").once); err == nil || !strings.Contains(err.Error(), `redis says "-LOADING`) {
		t.Errorf("a Redis that isn't ready: %v", err)
	}
}

func TestClickHouseGetsStatementAndRows(t *testing.T) {
	status, rows := http.StatusOK, ""
	web := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		rows = string(must.Get(io.ReadAll(r.Body)))
		w.WriteHeader(status)
		_, _ = io.WriteString(w, r.URL.Query().Get("user")+" "+r.URL.Query().Get("database")+" "+r.URL.Query().Get("query")+"\n")
	}))
	defer web.Close()
	e := Find(places{at: map[string]string{"8123": strings.TrimPrefix(web.URL, "http://")}}, Shape{Form: FormTotals, Memory: 1000})
	if got := e.ClickHouse("SELECT 1 & 2", strings.NewReader("1,2\n")); got != "bench bench SELECT 1 & 2" || rows != "1,2\n" {
		t.Errorf("it got %q with %q", got, rows)
	}
	status = http.StatusBadRequest
	if err := must.Catch(func() { e.ClickHouse("nonsense", nil) }); err == nil || !strings.Contains(err.Error(), "clickhouse: bench bench nonsense") {
		t.Errorf("a wrong statement: %v", err)
	}
	if err := must.Catch(func() { Fetch(http.MethodGet, web.URL, "") }); err == nil || !strings.Contains(err.Error(), "400 Bad Request") {
		t.Errorf("a wrong request: %v", err)
	}
}

func TestDiskAndFlush(t *testing.T) {
	asked := ""
	e := Find(places{answer: func(a box.Ask) string {
		if asked = strings.Join(a.Args, " "); a.Args[0] == "du" {
			return "12\t/data"
		}
		return "   fdatasync     100.5 ops/sec    9950 usecs/op\n   fsync   50 ops/sec  20000 usecs/op\n"
	}}, Shape{Form: FormPostgres, Memory: 1000})
	if got := e.Disk(); got["postgres"] != 12*1024 || !strings.HasPrefix(asked, "du -sk "+e.Specs[0].Data) {
		t.Errorf("%q gives %v", asked, got)
	}
	if got := e.Flush(); !slices.Equal(got, []string{"fdatasync 100.5 ops/sec 9950 usecs/op", "fsync 50 ops/sec 20000 usecs/op"}) {
		t.Errorf("flushing gives %q", got)
	}
	if !strings.Contains(asked, "rm -f "+e.Specs[0].Data+"/flush-test") {
		t.Errorf("the file stays: %s", asked)
	}
}

// Without its policy a table would show every workspace's rows, and fabriq
// would be measured without the work that keeps them apart.
func TestTablesKeepWorkspacesApart(t *testing.T) {
	all := strings.Join(tables(), ";\n")
	made := 0
	for _, sql := range tables() {
		if rest, ok := strings.CutPrefix(sql, "CREATE TABLE "); ok {
			name, columns, _ := strings.Cut(rest, " ")
			made++
			for _, want := range []string{"ALTER TABLE " + name + " ENABLE ROW LEVEL SECURITY", "ALTER TABLE " + name + " FORCE ROW LEVEL SECURITY", "CREATE POLICY tenant_isolation ON " + name + "\n"} {
				if !strings.Contains(all, want) || !strings.Contains(columns, "tenant_id TEXT NOT NULL") {
					t.Errorf("%s has no %q", name, want)
				}
			}
		}
	}
	if made != 5 {
		t.Errorf("there are %d tables", made)
	}
}
