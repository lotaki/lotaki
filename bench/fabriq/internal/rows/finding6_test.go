package rows

import (
	"slices"
	"strings"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// typing must send 5 letters a second for each person.
func TestReview5TypingRate(t *testing.T) {
	e, _ := play(t)
	cases := Pick(stack.FormFull, "^typing$")
	if len(cases) != 1 {
		t.Fatalf("expected 1 typing case, got %d", len(cases))
	}
	want := 5 * float64(e.S.Typists)
	if got := cases[0].Rate(e); got != want {
		t.Errorf("typing rate = %g, want %g", got, want)
	}
}

// hours must rotate across sensors rather than querying the same one each time.
func TestReview5HoursRotatesSensors(t *testing.T) {
	e, w := play(t)
	if e.S.Sensors < 2 {
		t.Fatalf("need at least 2 sensors, got %d", e.S.Sensors)
	}
	work := hours(e)
	for n := range int64(e.S.Sensors) {
		_ = must.Catch(func() { work.Op(&measure.Call{Ctx: e.Ctx, N: n}) })
	}
	seen := map[any]bool{}
	for _, args := range w.queries {
		if len(args) >= 2 {
			seen[args[1]] = true
		}
	}
	if len(seen) < 2 {
		t.Errorf("hours only queried %d distinct sensor(s): %v", len(seen), seen)
	}
}

// A write row's Rest must call skip() to drop the backlog before the next round.
func TestReview5WriteRestCallsSkip(t *testing.T) {
	for _, id := range []string{"write/1", "write/one-tenant/64"} {
		e, w := play(t)
		cases := Pick(stack.FormFull, "^"+id+"$")
		if len(cases) != 1 {
			t.Fatalf("expected %s, got %d", id, len(cases))
		}
		work := cases[0].Open(e)
		if work.Rest == nil {
			t.Fatalf("%s has no Rest", id)
		}
		work.Rest()
		if w.skipped != 1 {
			t.Errorf("%s: expected skip() to be called once, got %d", id, w.skipped)
		}
	}
}

// A comment saved in the wrong workspace must fail write/1 and write/one-tenant/64.
func TestReview5WriteChecksCommentWorkspace(t *testing.T) {
	for _, id := range []string{"write/1", "write/one-tenant/64"} {
		e, w := play(t)
		e.Plan.WarmUp = 50 * time.Millisecond
		e.Plan.Length = 50 * time.Millisecond
		w.write = func(_ string, row map[string]any) {
			if _, ok := row["body"]; ok {
				row["tenant_id"] = "wrong-workspace"
			}
		}
		var buf strings.Builder
		row := e.measure(Pick(stack.FormPostgres, "^"+id+"$")[0], result.NewFile(&buf, "r"))
		if row.Kind != must.Wrong {
			t.Errorf("%s wrong workspace gave kind=%q (want %q): %s", id, row.Kind, must.Wrong, row.Wrong)
		}
	}
}

// Raised steady rates must be recorded on result.Row.
func TestReview5RaisedRateIsRecorded(t *testing.T) {
	e, _ := play(t)
	e.Plan.WarmUp = 60 * time.Millisecond
	e.Plan.Length = 100 * time.Millisecond
	e.Plan.Share = 0.01 // forces warm.PerSecond*0.01 well below 1/0.1s=10/s
	var buf strings.Builder
	row := e.measure(Case{
		ID:    "very/slow",
		Row:   "very slow",
		Forms: []string{stack.FormPostgres},
		Open: func(*Env) Work {
			return Work{Op: func(*measure.Call) { time.Sleep(40 * time.Millisecond) }}
		},
	}, result.NewFile(&buf, "r"))
	if row.Raised == 0 {
		t.Errorf("expected Raised > 0 when share falls below 1/length floor, got row=%+v", row)
	}
	if !slices.Contains([]must.Kind{"", must.Slow}, row.Kind) {
		t.Errorf("unexpected kind %q: %s", row.Kind, row.Wrong)
	}
}

// tenant/shared must divide elapsed time by NewTenants.
func TestReview5TenantSharedDividesByCount(t *testing.T) {
	e, w := play(t)
	e.S.NewTenants = 4
	w.slow = 15 * time.Millisecond
	got := tenantShared(e).Once()["ms a tenant"]
	if got <= 0 || got >= 45 {
		t.Errorf("expected per-tenant time between 0 and 45ms for 4 tenants (15ms per get), got %.2fms", got)
	}
}
