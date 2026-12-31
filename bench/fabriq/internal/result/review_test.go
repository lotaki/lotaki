package result

import (
	"bytes"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/measure"
)

func reviewReport(t *testing.T, lines ...Line) string {
	t.Helper()
	var file, out bytes.Buffer
	f := NewFile(&file, "r")
	for _, l := range lines {
		f.Put(l)
	}
	Report(&out, &file)
	t.Log("\n" + out.String())
	return out.String()
}

func reviewRow(id string) Line {
	r := Row{ID: id, Form: "pg", Row: "x"}.Sum([]Round{round(100, false), round(100, false), round(100, false), round(100, false), round(100, false)})
	return Line{Row: &r}
}

// A run that was stopped after its first row leaves this file. Nothing in it or
// in the report says that 69 rows are missing.
func TestReviewStoppedRun(t *testing.T) {
	text := strings.ToLower(reviewReport(t, Line{Head: &Head{Rounds: 5}}, reviewRow("get/plain/1")))
	for _, word := range []string{"stopped", "incomplete", "missing", "not finished"} {
		if strings.Contains(text, word) {
			return
		}
	}
	t.Error("the report doesn't say that the run never finished")
}

// Five rounds at the small size, on the host, with a changed checkout, are not a result.
func TestReviewReportHidesTheHead(t *testing.T) {
	head := &Head{Rounds: 5, Where: "host", Size: data.Small, Length: 0.001, Fabriq: machine.Fabriq{Clean: false, Near: "v1.10.6-55-gd751673"}}
	text := reviewReport(t, Line{Head: head}, reviewRow("get/plain/1"))
	for _, want := range []string{"small", "host"} {
		if !strings.Contains(text, want) {
			t.Errorf("the report prints numbers and doesn't say %q", want)
		}
	}
}

// Rule 9 of benchmarks.md: a system that fails a correctness test has no speed result.
func TestReviewWrongSystemHasNoSpeed(t *testing.T) {
	bad := Row{ID: "correct/kill", Form: "pg", Wrong: "3 writes are missing"}
	text := reviewReport(t, Line{Head: &Head{}}, reviewRow("write/1"), Line{Row: &bad})
	if strings.Contains(text, "closed per second") {
		t.Error("the form lost writes and still has a speed")
	}
}

// Rule 8 wants p99.9. With fewer than 1,000 calls it's just the slowest one.
func TestReviewP999OfAHandful(t *testing.T) {
	five := &measure.Round{Mode: "steady", Calls: 5, P50: 1, P99: 9, P999: 9}
	r := Row{ID: "totals/postgres/all"}.Sum([]Round{{Steady: five}})
	if text := reviewReport(t, Line{Row: &r}); strings.Contains(text, "p99.9") && !strings.Contains(text, "calls") {
		t.Error("p99.9 of five calls is printed without saying it's five calls")
	}
}
