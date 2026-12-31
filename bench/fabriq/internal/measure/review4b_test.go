package measure

import (
	"math/rand/v2"
	"testing"
	"time"
)

// One client, work that takes 70% of the time, and answers that take 10% more
// or less than usual. Nothing ever queues for long. How many rows of five
// rounds have a half with less than Enough, by the number of calls in a half?
func TestReview4HowOftenAFreeSystemIsTooSlow(t *testing.T) {
	const length = 60 * time.Second
	luck := rand.New(rand.NewPCG(1, 2))
	for _, n := range []int{2, 3, 5, 10, 19, 20, 40, 100, 1000} {
		gap := length / time.Duration(n)
		rows := 0
		for range 2000 {
			bad := false
			for range 5 {
				var ta tally
				free := time.Duration(0)
				for i := range n {
					due := time.Duration(i) * gap
					start := max(due, free)
					free = start + time.Duration(0.7*float64(gap)*(0.9+0.2*luck.Float64()))
					ta.calls = append(ta.calls, ended{at: free, took: free - due})
				}
				bad = bad || ta.kept(gap) < Enough/gap.Seconds()
			}
			if bad {
				rows++
			}
		}
		t.Logf("%4d calls a half: %5.1f%% of rows are too slow", n, float64(rows)/20)
		if n < 20 && rows > 20 {
			t.Errorf("%d calls a half: %.1f%% of the rows of a system that is free 30%% of the time are too slow", n, float64(rows)/20)
		}
	}
}
