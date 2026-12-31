package rows

import (
	"context"
	"fmt"
	"math"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/xraph/fabriq/core/fabriqerr"

	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// With -keep the readings stay, and their number once decided at which time the
// next batch begins. Ten seconds for each reading is more nanoseconds than fit
// in 64 bits after 922,337,203 of them, which are 922,338 batches. The next one
// then went 292 years back and not forward.
func TestSavingGoesOnAfterManyReadings(t *testing.T) {
	const most = math.MaxInt64 / (10 * int64(time.Second))
	if last := firstReading().Add(time.Duration(most*10) * time.Second); most != 922_337_203 || last.Year() < 2300 {
		t.Errorf("batch %d begins at %v", int64(most), last)
	}
	e, w := play(t)
	w.older = 2_000_000_000
	for range 2 { // and the second time behind the first
		before := w.lastBatch()
		row, _ := finish(e, named(t, "sensors/fabriq/1"))
		if first := w.points[len(w.points)-batch].At; row.Wrong != "" || w.lastBatch() <= before || first.Year() > firstReading().Year()+1 {
			t.Errorf("%q, and the last batch is %d after %d, at %v", row.Wrong, w.lastBatch(), before, first)
		}
	}
}

// What behind says about catching up has the wait in it.
func TestBehindWaitsForSearch(t *testing.T) {
	const long = 300 * time.Millisecond
	e, w := play(t)
	w.lag["search"] = long
	row, rounds := finish(e, named(t, "behind"))
	if row.Wrong != "" || rounds[0].Once["catching up took ms"] < float64(long.Milliseconds()) {
		t.Errorf("%q, and %v", row.Wrong, rounds[0].Once)
	}
}

// A try-out may have more rounds than there are tenants to add. It adds one in
// each then, and nothing is divided by none.
func TestMoreRoundsThanTenants(t *testing.T) {
	e, _ := play(t)
	e.Plan.Rounds = e.S.Idle + 1
	e.Plan.Shape.Form = stack.FormFull
	for name, n := range idleTenants(e).Once() {
		if math.IsNaN(n) || math.IsInf(n, 0) || name == "tenants added" && n != 1 {
			t.Errorf("%s is %v", name, n)
		}
	}
}

// Memory with nothing happening comes before anything that adds tenants, or it
// would be the memory of a system with many more of them.
func TestMemoryComesBeforeTheTenants(t *testing.T) {
	var ids []string
	for _, c := range All() {
		ids = append(ids, c.ID)
	}
	idle := slices.Index(ids, "idle/memory")
	for i, id := range ids {
		if i < idle && (id == "idle/tenants" || strings.HasPrefix(id, "tenant/")) {
			t.Errorf("%s comes before idle/memory", id)
		}
	}
}

// A row that lets 10,000 calls into a half can have a p99.9, when it's given
// the time.
func TestEveryRowCanHaveEnoughCalls(t *testing.T) {
	for _, c := range All() {
		if c.Most > 0 && c.Most < 10_000 {
			t.Errorf("%s has %d calls at most", c.ID, c.Most)
		}
	}
}

// Direct saving has as many connections as fabriq. The pool is made before
// anything connects, so this needs no Postgres.
func TestDirectSavingHasThePoolOfFabriq(t *testing.T) {
	e, _ := play(t)
	e.Plan.Shape.Pool = 37
	e.E = stack.Find(elsewhere{address: "127.0.0.1:1"}, stack.Shape{Form: stack.FormPostgres, Memory: 1000})
	pool := must.Get(directPool(e))
	defer pool.Close()
	if got := pool.Config().MaxConns; got != 37 {
		t.Errorf("it has %d connections", got)
	}
}

// fabriq may tell a live view about a change twice. The second time comes when
// the row waits for its next change, and it mustn't take one for the other.
func TestAnOldChangeIsNotTheNewOne(t *testing.T) {
	e, w := play(t)
	w.echo = true
	if row, _ := finish(e, named(t, "live/delay")); row.Wrong != "" || row.Middle == nil {
		t.Errorf("%q: %q", row.Kind, row.Wrong)
	}
}

// Only fabriq's own no is a no. Anything else that goes wrong while somebody
// tries to read says nothing about who may read what.
func TestWhatIsARefusal(t *testing.T) {
	denied := fabriqerr.New(fabriqerr.CodePermissionDenied, "not you")
	for err, want := range map[error]bool{
		denied: true, fmt.Errorf("a list: %w", denied): true,
		errBroken: false, context.Canceled: false, fabriqerr.New(fabriqerr.CodeUnavailable, "come back later"): false,
	} {
		if refused(err) != want {
			t.Errorf("%v: %t", err, !want)
		}
	}
	if refused(nil) {
		t.Error("nothing went wrong, and it's a refusal")
	}
}
