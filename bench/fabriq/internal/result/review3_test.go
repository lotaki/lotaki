package result

import (
	"bytes"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/must"
)

// A run that was killed while it wrote leaves half a line. read knows that at
// the end of a file. Joined with the next run, that half and the next head are
// one line, and report gives up on everything.
func TestReview3AKilledRunJoinedWithTheNext(t *testing.T) {
	killed := only("a", 0, false, nil, "fine", "correct/kill")
	killed.WriteString(`{"run":"a","at":"2026-12-30T22:00:00Z","round":{"id":"fi`)
	good := only("b", 1, true, nil, "fine", "correct/kill")
	if got, missing := text(bytes.NewReader(killed.Bytes()), bytes.NewReader(good.Bytes())); len(missing) != 1 || !strings.HasPrefix(missing[0], "line 6 of file 1 was left out") || !strings.Contains(got, "per second") {
		t.Fatalf("in files of their own: %q\n%s", missing, got)
	}
	defer func() {
		if r := recover(); r != nil {
			t.Errorf("in one file: %v", r)
		}
	}()
	text(bytes.NewReader(append(killed.Bytes(), good.Bytes()...)))
}

// report.go: "One with a fixed rate can't stand in for one without". The row was
// never measured without, and nothing is missing.
func TestReview3AFixedRateHidesAMissingRow(t *testing.T) {
	stopped := only("a", 0, false, func(h *Head, _ []Row) { h.Planned = []string{"fine", "correct/kill"} }, "correct/kill")
	fixed := only("b", 1, true, func(_ *Head, r []Row) { r[0].Fixed = 50 }, "fine")
	got, missing := text(stopped, fixed)
	if len(missing) == 0 {
		t.Errorf("run a planned the row at 70%%, it was only measured at 50 a second, and nothing is missing:\n%s", got)
	}
}

// Nothing here is a wrong answer: what a slow or broken machine does to a row.
func TestReview3ABadDayIsNotAWrongAnswer(t *testing.T) {
	for _, why := range []string{
		"3 of 9000 calls failed, the first with: a call took 1m2s, and 1m0s is the limit",
		"1 of 40 calls failed, the first with: no change arrived in 20s",
		"1 of 40 calls failed, the first with: failed to connect to `user=bench_app`: dial tcp: connection refused",
		"containers: postgres didn't start: it ran out of memory",
	} {
		try := only("a", 0, true, func(h *Head, r []Row) { h.Try, r[0].Wrong, r[0].Kind, r[0].Middle = true, why, must.Broke, nil }, "fine")
		good := only("b", 1, true, nil, "fine", "correct/kill")
		if got, _ := text(try, good); !strings.Contains(got, "per second") {
			t.Errorf("a try-out had a bad day (%s), and no run of this version can ever give a number for the row", why)
		}
	}
}
