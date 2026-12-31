package result

import (
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/must"
)

// Not a try-out this time: the run that counts, nine hours of it. One row
// waited too long once, or Docker didn't answer. README: "If a row is there
// more than once, the latest good one counts." This one can't be replaced.
func TestReview3OneBadMinuteInTheRealRun(t *testing.T) {
	long := only("a", 0, true, func(_ *Head, r []Row) {
		r[0].Wrong, r[0].Kind, r[0].Middle = "docker stats: exit status 1", must.Broke, nil
	}, "fine", "correct/kill")
	again := only("b", 1, true, nil, "fine")
	if got, missing := text(long, again); !strings.Contains(got, "per second") {
		t.Errorf("the row was run again and was good, and there's still no result: %q\n%s", missing, got)
	}
}

// A test of correctness that Docker spoiled takes away every row of the form.
func TestReview3OneBadMinuteInATest(t *testing.T) {
	long := only("a", 0, true, func(_ *Head, r []Row) {
		r[1].Wrong, r[1].Kind = "no change arrived in 20s", must.Slow
	}, "fine", "correct/kill")
	again := only("b", 1, true, nil, "correct/kill")
	if got, _ := text(long, again); !strings.Contains(got, "per second") {
		t.Errorf("the test passed when it was run again, and no row of the form has a result:\n%s", got)
	}
}
