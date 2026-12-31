package result

import (
	"bytes"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
)

// JSON lines are made to be put together: cat results/*.jsonl > all.jsonl.
// Every line says which run it is from, and the report doesn't look.
func TestReview2TwoRunsInOneFile(t *testing.T) {
	good, rows := goodRun()
	try, small := goodRun()
	try.Try, try.Size, try.Where, try.Planned = true, data.Small, "host", []string{"tried"}
	small = small[:1]
	small[0].ID, small[0].Try = "tried", true
	var both bytes.Buffer
	both.Write(file("run-1-try", &try, small, false).Bytes()) // and it was stopped
	both.Write(file("run-2", &good, rows, true).Bytes())
	got, missing := text(&both)
	if strings.Contains(got, "tried pg 1 rounds") {
		t.Errorf("a stopped try-out at the small size on the host has numbers, and missing is %q:\n%s", missing, got)
	}
}

// README: "A row that was noisy [...] Run that row again." and "Give all the
// files to report together".
func TestReview2ANoisyRowThatWasRunAgain(t *testing.T) {
	head, rows := goodRun()
	rows[0].Noisy = 1
	first := file("run-1", &head, rows, true)
	head2, again := goodRun()
	head2.Planned = head2.Planned[:1]
	_, missing := text(first, file("run-2", &head2, again[:1], true))
	if len(missing) != 0 {
		t.Errorf("the row was run again and is fine, and the files are still incomplete: %q", missing)
	}
}

// The same for a run that was stopped, whose other rows were run later.
func TestReview2AStoppedRunThatWasFinishedLater(t *testing.T) {
	head, rows := goodRun()
	head2, _ := goodRun()
	head2.Planned = head2.Planned[1:]
	_, missing := text(file("run-1", &head, rows[:1], false), file("run-2", &head2, rows[1:], true))
	if len(missing) != 0 {
		t.Errorf("all rows are there, and the files are still incomplete: %q", missing)
	}
}

// The same row in two files, once wrong and once right, or with other numbers.
func TestReview2ARowThatIsThereTwice(t *testing.T) {
	head, rows := goodRun()
	wrong := rows[0]
	wrong.Middle, wrong.Calls, wrong.Wrong = nil, nil, "1 of 9000 calls failed, the first with: asked for c1 and got c2"
	head1, _ := goodRun()
	head1.Planned = head1.Planned[:1]
	got, missing := text(file("run-1", &head1, []Row{wrong}, true), file("run-2", &head, rows, true))
	if strings.Contains(got, "per second") && len(missing) == 0 {
		t.Errorf("a row that gave a wrong answer in one file has numbers in the other, and the files are complete:\n%s", got)
	}
}

// README: "report prints it beside each steady time". Rule 8 of benchmarks.md
// wants p99.9, and the timer is measured with 1,500 calls.
func TestReview2TheTimerBesideP999(t *testing.T) {
	timer := measure.Idle(t.Context(), 3e9)
	head, rows := goodRun()
	head.Timer = timer
	got, _ := text(file("run-1", &head, rows, true))
	_, after, _ := strings.Cut(got, "steady p99.9 us")
	if at, _, _ := strings.Cut(after, "steady per second"); !strings.Contains(at, "the timer") {
		t.Errorf("the timer had %d calls, and p99.9 has nothing beside it: %q", timer.Calls, at)
	}
}

// A run with -max-others 77 calls nothing noisy.
func TestReview2AnotherLimitForNoise(t *testing.T) {
	head, rows := goodRun()
	head.MaxOthers = 77
	rows[0].WarmUp = Noise{Average: 40, Highest: 60}
	got, missing := text(file("run-1", &head, rows, true))
	if strings.Contains(got, "per second") && len(missing) == 0 && !strings.Contains(got, "77") {
		t.Errorf("others used 60 cores, the limit was 77, and the report says neither:\n%s", got)
	}
}

// Two checkouts of the same commit with other changes in them.
func TestReview2TwoChangedCheckouts(t *testing.T) {
	head, rows := goodRun()
	head.Fabriq.Clean, head.Planned = false, head.Planned[:1]
	tests, _ := goodRun()
	tests.Fabriq.Clean, tests.Planned = false, tests.Planned[1:] // but other changes than the first
	_, missing := text(file("speed", &head, rows[:1], true), file("tests", &tests, rows[1:], true))
	if len(missing) == 0 {
		t.Error("the tests of one changed checkout count for another, and nothing in the head tells them apart")
	}
}
