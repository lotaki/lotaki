package rows

import (
	"math/rand/v2"
	"os"
	"runtime/debug"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/xraph/fabriq/core/livequery"
	"github.com/xraph/grove/crdt"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func TestEveryRowHasItsOwnName(t *testing.T) {
	seen := map[string]bool{}
	for _, c := range All() {
		if seen[c.ID] || c.Row == "" || len(c.Forms) == 0 || c.Open == nil {
			t.Errorf("%q is there twice, or isn't complete", c.ID)
		}
		seen[c.ID] = true
	}
	if got := Pick(stack.FormTotals, "clickhouse"); len(got) != 2 {
		t.Errorf("%d rows match", len(got))
	}
	if got := Pick(stack.FormPostgres, "^typing$"); len(got) != 0 {
		t.Error("typing doesn't run without Redis")
	}
	if err := must.Catch(func() { Pick("pg", "(") }); err == nil {
		t.Error("a broken expression has to be an error")
	}
}

func TestWhatIsRefused(t *testing.T) {
	for want, p := range map[string]Plan{
		`no size "huge"`:      {Size: "huge"},
		`matches "nonsense"`:  {Size: "small", Shape: stack.Shape{Form: "pg"}, Only: "nonsense"},
		`the form "big" matc`: {Size: "small", Shape: stack.Shape{Form: "big"}},
		"], and the one that started it with map[github.com/xraph/fabriq:v1.10.6]": {
			Size: "small", Shape: stack.Shape{Form: "pg"}, Head: &result.Head{Modules: map[string]string{"github.com/xraph/fabriq": "v1.10.6"}},
		},
	} {
		if err := must.Catch(func() { Measure(t.Context(), p, nil, nil) }); err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("got %v, want %q", err, want)
		}
	}
}

func TestPlan(t *testing.T) {
	if _, ok := (Plan{}).Boxes().(box.Docker); !ok {
		t.Error("without a server, Docker is asked directly")
	}
	if (Plan{}).figure("load") <= 0 {
		t.Error("the load can't be zero while this runs")
	}
	server := box.Serve(box.Docker{}, box.Figures{"load": func() float64 { return 2.5 }})
	defer server.Close()
	p := Plan{Remote: &box.Remote{URL: strings.Replace(server.URL, "host.docker.internal", "127.0.0.1", 1), Key: server.Key}}
	if _, ok := p.Boxes().(box.Remote); !ok || p.figure("load") != 2.5 {
		t.Errorf("the load is %v", p.figure("load"))
	}
}

func TestRate(t *testing.T) {
	e := &Env{Plan: Plan{Share: 0.5, Rates: map[string]float64{"fixed": 7}, Length: 10 * time.Second}}
	warm := measure.Round{PerSecond: 100}
	own := func(*Env) float64 { return 30 }
	for want, c := range map[float64]Case{7: {ID: "fixed", Rate: own}, 30: {ID: "own", Rate: own}, 50: {ID: "other"}} {
		if got := e.rate(c, warm); got != want {
			t.Errorf("%s: %v calls a second, want %v", c.ID, got, want)
		}
	}
	if got := e.rate(Case{}, measure.Round{}); got != 0.1 {
		t.Errorf("a rate can't be zero: %v", got)
	}
	for _, c := range []struct {
		most       int64
		length     time.Duration
		rate, want float64
	}{
		{0, 10 * time.Second, 100, 100}, {450, 10 * time.Second, 90, 90}, {100, 10 * time.Second, 50, 20}, {100, 2 * time.Second, 90, 50},
	} {
		if got := (&Env{Plan: Plan{Length: c.length}}).longEnough(c.most, c.rate); got != c.want {
			t.Errorf("%d calls in %v go at %v a second, want %v", c.most, c.length, got, c.want)
		}
	}
	for want, most := range map[time.Duration]int64{10 * time.Second: 0, 2 * time.Second: 100, 9 * time.Second: 450} {
		if got := e.steadyLength(most, 50); got != want {
			t.Errorf("%v long, want %v", got, want)
		}
	}
}

func TestGoodEnough(t *testing.T) {
	quality := map[int][2]float64{1: {0.99, 0.9}, 2: {0.94, 1}, 3: {0.95, 1}, 4: {1, 1}}
	ask := func(v int) (float64, float64) { return quality[v][0], quality[v][1] }
	if v := goodEnough([]int{1, 2, 3, 4}, ask); v != 3 {
		t.Errorf("took %d", v)
	}
	err := must.Catch(func() { goodEnough([]int{2, 1}, ask) })
	if err == nil || !strings.Contains(err.Error(), "0.99 is the best") {
		t.Errorf("got %v", err)
	}
}

func TestComparing(t *testing.T) {
	a, b := []string{"x", "y"}, []string{"y", "x"}
	if differ(a, a) != 0 || differ(a, b) != 1 || !same(a, b) || same(a, a[:1]) {
		t.Error("differ minds the order and same doesn't")
	}
	for want, c := range map[float64][2][]string{1: {a, nil}, 0.5: {a, {"x", "z"}}, 0: {nil, a}} {
		if got := share(c[0], c[1]); got != want {
			t.Errorf("share(%v, %v) is %v", c[0], c[1], got)
		}
	}
	if got := firstHidden(func(id string) bool { return id < data.CardID(3) }); got != data.CardID(3) {
		t.Errorf("the first hidden card is %s", got)
	}
}

func change(op livequery.DeltaOp, id string, at int) livequery.LiveDelta {
	return livequery.LiveDelta{Op: op, AggID: id, NewIndex: at}
}

func TestView(t *testing.T) {
	v := &view{ids: []string{"a", "b", "c"}}
	for _, step := range []struct {
		d    livequery.LiveDelta
		want string
	}{
		{change(livequery.OpEnter, "d", 1), "adbc"},
		{change(livequery.OpLeave, "b", -1), "adc"},
		{change(livequery.OpMove, "a", 2), "dca"},
		{change(livequery.OpUpdate, "c", 1), "dca"},
		{change(livequery.OpEnter, "e", 99), "dcae"},
	} {
		if !v.apply(step.d) || strings.Join(v.ids, "") != step.want {
			t.Errorf("after %+v: %v, want %s", step.d, v.ids, step.want)
		}
	}
	if v.apply(change(livequery.OpReset, "", 0)) {
		t.Error("a reset has to start the view again")
	}
}

// A view that is told to start over just as things settle has to be opened
// again, or the comparison would use a stale one.
func TestFollowOpensAgain(t *testing.T) {
	settled := make(chan struct{})
	close(settled)
	opened, closed := 0, 0
	open := look(func() (*view, <-chan livequery.LiveDelta, func()) {
		opened++
		deltas := make(chan livequery.LiveDelta, 100)
		if opened <= 40 {
			// Whichever the loop sees first, the reset or that all is
			// settled, this view is over.
			deltas <- change(livequery.OpReset, "", 0)
		} else {
			deltas <- change(livequery.OpEnter, "new", 0)
		}
		return &view{ids: []string{"old"}}, deltas, func() { closed++ }
	})
	v, _, _, times := open.follow(rand.New(rand.NewPCG(1, 1)), settled)
	if opened != 41 || closed != 40 || times != 40 || !slices.Equal(v.ids, []string{"new", "old"}) {
		t.Errorf("opened %d, closed %d, hung up %d times, and shows %v", opened, closed, times, v.ids)
	}
}

func TestHear(t *testing.T) {
	deltas := make(chan livequery.LiveDelta, 1)
	deltas <- change(livequery.OpEnter, "a", 0)
	if d := hear(deltas, time.Minute); d.AggID != "a" {
		t.Errorf("heard %+v", d)
	}
	if err := must.Catch(func() { hear(deltas, time.Millisecond) }); err == nil || !strings.Contains(err.Error(), "no change arrived in 1ms") {
		t.Errorf("silence gave %v", err)
	}
	// What is there counts, however late somebody looks.
	for range 100 {
		deltas <- change(livequery.OpEnter, "b", 0)
		if d := hear(deltas, -time.Second); d.AggID != "b" {
			t.Fatalf("heard %+v", d)
		}
	}
	if err := must.Catch(func() { hear(deltas, -time.Second) }); must.Of(err) != must.Lost || !strings.Contains(err.Error(), "a change never arrived: ") {
		t.Errorf("silence gave %v", err)
	}
	close(deltas)
	if err := must.Catch(func() { hear(deltas, time.Minute) }); err == nil || !strings.Contains(err.Error(), "closed the live view") {
		t.Errorf("a closed view gave %v", err)
	}
}

func TestChildNeedsAPlan(t *testing.T) {
	if Child() {
		t.Error("this isn't a child")
	}
	t.Setenv(ChildEnv, "serve")
	t.Setenv("LOTAKI_BENCH_PLAN", "{")
	if err := must.Catch(func() { Child() }); err == nil {
		t.Error("a broken plan has to be an error")
	}
	if _, there := os.LookupEnv(ChildEnv); !there {
		t.Error("the test didn't set what it says")
	}
}

func TestReadingsAreNeverTheSame(t *testing.T) {
	seen := map[string]bool{}
	for n := range int64(3) {
		for _, p := range readings(n) {
			seen[p.Key+p.At.String()] = true
		}
	}
	if len(seen) != 3*batch {
		t.Errorf("%d different readings of %d", len(seen), 3*batch)
	}
	if firstReading().Unix()%10 != 0 || !firstReading().After(time.Unix(data.FirstDue, 0).AddDate(0, 0, data.Days)) {
		t.Errorf("the first one is at %v", firstReading())
	}
}

func TestTotalsOf(t *testing.T) {
	want := map[int]Total{}
	for i := range 1000 {
		g, team, amount := data.Fact(i)
		if team < 50 {
			want[g] = Total{Grp: g, Rows: want[g].Rows + 1, Amount: want[g].Amount + int64(amount)}
		}
	}
	got := totalsOf(1000, 50)
	for g, w := range want {
		if got[g] != w {
			t.Errorf("group %d: %+v, want %+v", g, got[g], w)
		}
	}
}

// The head of a file says which modules were built in, and which of them came
// from a checkout and not from a release.
func TestModules(t *testing.T) {
	got, fabriq := Modules(), "from the checkout"
	info, _ := debug.ReadBuildInfo()
	if made := machine.Built(info, ""); made.Released { // go.mod names a release
		fabriq = made.Commit
	}
	if got["github.com/xraph/fabriq"] != fabriq || !strings.HasPrefix(got["github.com/jackc/pgx/v5"], "v5.") || got["golang.org/x/sync"] != "" {
		t.Errorf("built with %v", got)
	}
}

// Somebody who changes something other than text into a page didn't type.
func TestLetter(t *testing.T) {
	if got := letter(crdt.ChangeRecord{Table: "pages", PK: "a", Field: "body"}); got != "" {
		t.Errorf("it's %q", got)
	}
	want := []string{"a", "b"}
	if got := shown(livequery.Snapshot{Rows: []livequery.Row{{AggID: "a"}, {AggID: "b"}}}); !slices.Equal(got, want) {
		t.Errorf("a view shows %v", got)
	}
}
