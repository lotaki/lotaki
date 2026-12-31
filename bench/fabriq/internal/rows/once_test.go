package rows

import (
	"encoding/json"
	"io"
	"net/http"
	"net/http/httptest"
	"regexp"
	"strconv"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// Rows that don't time single answers, against the stand-in: right without a
// mistake and refused with one.
func TestRowsAsARoundRefuseMistakes(t *testing.T) {
	leaks := map[string]func(*world){}
	for way, says := range map[string]string{
		"a card": "reading a card of another workspace works", "a list": "a list shows", "reading many": "reading many shows", "search": "search shows",
		"the graph": "the graph shows", "the vector search": "the vector search shows", "the search for near things": "the search for near things shows",
		"SQL": "SQL shows", "a live view": "a live view shows",
	} {
		leaks[says] = func(w *world) { w.leak = way }
	}
	var writes atomic.Int64
	wrongTeam := func(w *world) { w.write = func(_ string, row map[string]any) { row["site"] = "elsewhere" } }
	for id, mistakes := range map[string]map[string]func(*world){
		"correct/two-people": {
			"additions gave": func(w *world) {
				writes.Store(0)
				w.write = func(_ string, row map[string]any) {
					if writes.Add(1) == 1 {
						row["position"] = must.Get(strconv.ParseFloat(strconv.Itoa(int(row["position"].(int64))-1), 64))
					}
				}
			},
		},
		"correct/search-after-write": {
			"search, after the wait,": func(w *world) { w.lag["index"] = time.Hour },
		},
		"correct/tenants": leaks,
		"tenant/shared":   {"the first card is": wrongTeam},
		"idle/tenants":    {"the first card is": wrongTeam},
		"idle/memory":     {},
	} {
		mistakes[""] = func(*world) {}
		for says, spoil := range mistakes {
			t.Run(id+"/"+says, func(t *testing.T) {
				e, w := play(t)
				w.strict = id == "correct/tenants"
				spoil(w)
				row, _ := run(e, named(t, id))
				if says == "" {
					if row.Wrong != "" || len(row.Middle) == 0 {
						t.Errorf("wrong: %q, numbers: %v", row.Wrong, row.Middle)
					}
				} else if !strings.Contains(row.Wrong, says) {
					t.Errorf("wrong: %q, numbers: %v", row.Wrong, row.Middle)
				}
			})
		}
	}
}

// A search that comes too early is counted, and the wait makes it right.
func TestSearchBeforeTheIndexIsDone(t *testing.T) {
	e, w := play(t)
	w.lag["index"], w.lag["search"] = 10*time.Millisecond, 20*time.Millisecond
	if got := searchAfterWrite(e); got["writes"] != 100 || got["not there without the wait"] < 1 {
		t.Errorf("got %v", got)
	}
}

// Both totals rows, with a stand-in for ClickHouse that adds up what it's asked.
func TestTotalsRefuseAWrongSum(t *testing.T) {
	for _, id := range []string{"totals/postgres/all", "totals/postgres/half", "totals/clickhouse/all", "totals/clickhouse/half"} {
		for _, wrong := range []bool{false, true} {
			e, w := play(t)
			web := httptest.NewServer(http.HandlerFunc(func(out http.ResponseWriter, r *http.Request) {
				teams := must.Get(strconv.Atoi(regexp.MustCompile(`team < (\d+)`).FindStringSubmatch(r.URL.Query().Get("query"))[1]))
				for _, sum := range w.totals(teams) {
					_, _ = io.WriteString(out, string(must.Get(json.Marshal(sum)))+"\n")
				}
			}))
			e.Plan.Shape.Form = stack.FormTotals
			e.E = stack.Find(elsewhere{address: strings.TrimPrefix(web.URL, "http://")}, stack.Shape{Form: stack.FormTotals, Memory: 1000})
			if wrong {
				w.total = func(sums []Total) { sums[0].Amount++ }
			}
			row, _ := finish(e, find(t, stack.FormTotals, id))
			web.Close()
			if (row.Wrong == "") == wrong || wrong && !strings.Contains(row.Wrong, "the totals are wrong") {
				t.Errorf("%s: wrong sum %v, and it says %q", id, wrong, row.Wrong)
			}
		}
	}
}

// elsewhere is a Docker whose containers are at one address.
type elsewhere struct {
	quiet
	address string
}

func (e elsewhere) Address(string, string) string { return e.address }

var _ box.Boxes = elsewhere{}

func find(t *testing.T, form, id string) Case {
	t.Helper()
	cases := Pick(form, "^"+id+"$")
	if len(cases) != 1 {
		t.Fatalf("%d rows are called %s", len(cases), id)
	}
	return cases[0]
}
