package rows

import (
	"bytes"
	"encoding/json"
	"maps"
	"runtime"
	"sync"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
)

func totals() []Case {
	const all, half = "Total by group over 100 million rows", "Total by group, for someone who can see half the rows"
	return []Case{
		{ID: "totals/postgres/all", Reads: "postgres", Row: all, Forms: Totals, Open: totalsIn(postgresTotals, data.Teams)},
		{ID: "totals/clickhouse/all", Reads: "clickhouse", Row: all, Forms: Totals, Open: totalsIn(clickhouseTotals, data.Teams)},
		{ID: "totals/postgres/half", Reads: "postgres", Row: half, Forms: Totals, Open: totalsIn(postgresTotals, data.Teams/2)},
		{ID: "totals/clickhouse/half", Reads: "clickhouse", Row: half, Forms: Totals, Open: totalsIn(clickhouseTotals, data.Teams/2)},
	}
}

// Total is one group.
type Total struct {
	Grp    int   `grove:"grp" json:"grp"`
	Rows   int64 `grove:"n" json:"n"`
	Amount int64 `grove:"amount" json:"amount"`
}

// totalsOf adds everything up here, to compare with.
func totalsOf(facts, teams int) map[int]Total {
	out := map[int]Total{}
	var mu sync.Mutex
	var wg sync.WaitGroup
	workers := runtime.GOMAXPROCS(0)
	for w := range workers {
		wg.Go(func() {
			var mine [data.Groups]Total
			for i := w; i < facts; i += workers {
				if g, team, amount := data.Fact(i); team < teams {
					mine[g].Rows++
					mine[g].Amount += int64(amount)
				}
			}
			mu.Lock()
			defer mu.Unlock()
			for g, t := range mine {
				out[g] = Total{Grp: g, Rows: out[g].Rows + t.Rows, Amount: out[g].Amount + t.Amount}
			}
		})
	}
	wg.Wait()
	return out
}

func totalsIn(ask func(*Env, int) []Total, teams int) func(*Env) Work {
	return func(e *Env) Work {
		want := totalsOf(e.S.Facts, teams)
		return Work{Op: timed(
			func(int64) ([]Total, error) { return ask(e, teams), nil },
			func(_ int64, got []Total) { checkTotals(got, want) },
		)}
	}
}

// checkTotals wants every group once, with the right number of rows and the
// right sum.
func checkTotals(answer []Total, want map[int]Total) {
	got := map[int]Total{}
	for _, t := range answer {
		got[t.Grp] = t
	}
	must.Right(len(answer) == len(want) && maps.Equal(got, want), "the totals are wrong: %d groups, %+v", len(answer), answer)
}

func postgresTotals(e *Env, teams int) []Total {
	var got []*Total
	must.Do(e.F.Relational().Query(e.in(0), &got, `SELECT grp, count(*) AS n, sum(amount)::bigint AS amount FROM bench_facts
		WHERE tenant_id = $1 AND team < $2 GROUP BY grp`, data.Tenant(0), teams))
	out := make([]Total, len(got))
	for i, t := range got {
		out[i] = *t
	}
	return out
}

func clickhouseTotals(e *Env, teams int) []Total {
	text := e.E.ClickHouse(`SELECT grp, toInt64(count()) AS n, toInt64(sum(amount)) AS amount FROM bench_facts WHERE team < `+
		string(must.Get(json.Marshal(teams)))+` GROUP BY grp FORMAT JSONEachRow SETTINGS output_format_json_quote_64bit_integers = 0`, nil)
	var out []Total
	for in := json.NewDecoder(bytes.NewBufferString(text)); in.More(); {
		var t Total
		must.Do(in.Decode(&t))
		out = append(out, t)
	}
	return out
}
