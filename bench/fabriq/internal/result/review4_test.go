package result

import (
	"bytes"
	"strings"
	"testing"

	"lotaki.dev/bench/fabriq/internal/must"
)

// A run that was killed halfway through a line, put before a good one with a
// tool that ends every line, as awk 1, grep -h "" and sed do.
func TestReview4HalfALineWithAnEnd(t *testing.T) {
	good := only("good", 1, true, nil, "fine", "correct/kill").String()
	head, _, _ := strings.Cut(only("bad", 0, false, nil, "fine").String(), "\n")
	for name, between := range map[string]string{"none": "", "an end of line": "\n"} {
		all := bytes.NewBufferString(head + "\n" + `{"run":"bad","at":"2026-12-30T22:00:00Z","round":{"id":"fi` + between + good)
		if err := must.Catch(func() { Report(new(bytes.Buffer), all) }); err != nil {
			t.Errorf("%s: there's no report at all: %v", name, err)
		}
	}
}
