package result

import (
	"errors"
	"slices"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
)

// A row without enough calls for a percentile must say which percentile is
// missing, how many calls a round had, how many it takes, and what -length
// would reach that count.
func TestReview5AMissingPercentileIsNamed(t *testing.T) {
	r := round(1, false)
	r.Closed.Calls = 150
	r.Steady.Calls = 500
	row := Row{ID: "slow", Form: "pg"}.Sum(slices.Repeat([]Round{r}, 5))
	got, missing := text(only("a", 0, true, func(h *Head, rows []Row) {
		h.Length = 10
		rows[0] = row
		rows[0].ID = "fine"
	}, "fine", "correct/kill"))

	for _, want := range []string{
		"closed has no p99: 150 calls a round, and it takes 1000 (try -length 67s)",
		"closed has no p99.9: 150 calls a round, and it takes 10000 (try -length 667s)",
		"steady has no p99: 500 calls a round, and it takes 1000 (try -length 20s)",
		"steady has no p99.9: 500 calls a round, and it takes 10000 (try -length 200s)",
	} {
		if !strings.Contains(got, want) {
			t.Errorf("report is missing %q:\n%s", want, got)
		}
	}
	for _, unexpected := range []string{
		"closed has no p50:",
		"closed has no p90:",
		"steady has no p50:",
		"steady has no p90:",
	} {
		if strings.Contains(got, unexpected) {
			t.Errorf("report unexpectedly contains %q:\n%s", unexpected, got)
		}
	}
	if len(missing) != 0 {
		t.Errorf("missing should stay empty until the owner chooses otherwise: %q", missing)
	}

	// A row with 10,000+ calls prints no missing-percentile notes.
	full := round(1, false)
	full.Closed.Calls, full.Steady.Calls = 10_000, 10_000
	gotFull, _ := text(only("a", 0, true, func(_ *Head, rows []Row) {
		rows[0] = Row{ID: "fine", Form: "pg"}.Sum(slices.Repeat([]Round{full}, 5))
	}, "fine", "correct/kill"))
	if strings.Contains(gotFull, "has no p") {
		t.Errorf("full row should not report missing percentiles:\n%s", gotFull)
	}

	// Very few calls (< 20) reports p50 as missing too.
	tiny := round(1, false)
	tiny.Closed.Calls, tiny.Steady.Calls = 5, 5
	gotTiny, _ := text(only("a", 0, true, func(h *Head, rows []Row) {
		h.Length = 60
		rows[0] = Row{ID: "fine", Form: "pg"}.Sum(slices.Repeat([]Round{tiny}, 5))
	}, "fine", "correct/kill"))
	if !strings.Contains(gotTiny, "steady has no p50: 5 calls a round, and it takes 20 (try -length 240s)") {
		t.Errorf("tiny row did not report missing p50:\n%s", gotTiny)
	}

	// A raised steady rate is printed in the report, including very small rates.
	gotRaised, _ := text(only("a", 0, true, func(_ *Head, rows []Row) {
		rows[0].Raised = 0.0078
	}, "fine", "correct/kill"))
	const wantRaised = "the steady rate would have been 0.0078 a second, and was raised so that a half has at least one call"
	if !strings.Contains(gotRaised, wantRaised) {
		t.Errorf("raised row missing %q:\n%s", wantRaised, gotRaised)
	}
	gotTinyRaised, _ := text(only("a", 0, true, func(_ *Head, rows []Row) {
		rows[0].Raised = 0.00002
	}, "fine", "correct/kill"))
	if strings.Contains(gotTinyRaised, "0.0000 a second") || !strings.Contains(gotTinyRaised, "2e-05 a second") {
		t.Errorf("tiny raised rate lost precision:\n%s", gotTinyRaised)
	}

	// Below Few calls, report must not claim that only unsent calls detect falling behind.
	belowFew := round(1, false)
	belowFew.Steady.Calls = measure.Few - 1
	gotFew, _ := text(only("a", 0, true, func(_ *Head, rows []Row) {
		rows[0] = Row{ID: "fine", Form: "pg"}.Sum(slices.Repeat([]Round{belowFew}, 5))
	}, "fine", "correct/kill"))
	if strings.Contains(gotFew, "only a call that was never sent would show") {
		t.Errorf("report printed stale below-Few text:\n%s", gotFew)
	}
}

func TestRowClosed(t *testing.T) {
	base := Row{ID: "x", Calls: map[string]int{"closed": 1}, Middle: map[string]measure.Spread{"a": {Middle: 1}}}
	if got := base.Closed(nil); got.Kind != "" || got.Middle == nil {
		t.Errorf("Closed(nil) altered row: %+v", got)
	}
	if got := base.Closed(must.Error(must.Slow, "hung")); got.Kind != must.Slow || got.Calls != nil || got.Middle != nil || !strings.Contains(got.Wrong, "hung") {
		t.Errorf("Closed on healthy row gave %+v", got)
	}
	failed := Row{ID: "x", Kind: must.Wrong, Wrong: "bad answer"}
	if got := failed.Closed(errors.New("close err")); got.Kind != must.Wrong || !strings.Contains(got.Wrong, "bad answer") || !strings.Contains(got.Wrong, "close err") {
		t.Errorf("Closed on failed row gave %+v", got)
	}
}

// When Length > 1000s, floor is measure.Lowest (0.001/s), not 1 call per half.
func TestReview6RaisedMessageForLongHalf(t *testing.T) {
	got, _ := text(only("a", 0, true, func(h *Head, rows []Row) {
		h.Length = 3600
		rows[0].Raised = 0.00035
	}, "fine", "correct/kill"))
	if strings.Contains(got, "at least one call") || !strings.Contains(got, "to the lowest allowed rate of 0.001 a second") {
		t.Errorf("wrong raised message for 3600s half:\n%s", got)
	}
}
