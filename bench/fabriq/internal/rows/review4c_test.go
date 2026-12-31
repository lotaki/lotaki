package rows

import (
	"testing"

	"lotaki.dev/bench/fabriq/internal/must"
)

// A wrong answer is there for good, also when closing fabriq fails after it.
func TestReview4AWrongAnswerSurvivesClosing(t *testing.T) {
	e, _ := play(t)
	wrong := func() map[string]float64 { must.Right(false, "it lied"); return nil }
	for name, w := range map[string]Work{"once": {Once: wrong}, "check": {Op: nap, Check: wrong}} {
		for _, breaks := range []bool{false, true} {
			w.Close = func() {
				if breaks {
					must.Do(errBroken) // as in Fabric.Close
				}
			}
			row, _ := run(e, Case{ID: "x", Row: "x", Open: func(*Env) Work { return w }})
			if row.Kind != must.Wrong {
				t.Errorf("%s, closing fails %t: %q: %s", name, breaks, row.Kind, row.Wrong)
			}
		}
	}
}
