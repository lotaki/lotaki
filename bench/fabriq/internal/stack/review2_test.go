package stack

import (
	"testing"

	"lotaki.dev/bench/fabriq/internal/box"
)

// README: "Use the same -memory, -cores and -pool each time. The tool refuses
// containers that were started with others."
func TestReview2AnotherPoolIsRefused(t *testing.T) {
	with := func(pool int) string {
		return Find(box.Docker{}, Shape{Form: FormFull, Memory: 16384, Cores: "0-7", Pool: pool, Shards: 1}).specs()
	}
	if with(64) == with(8) {
		t.Error("containers left by a run with -pool 64 are taken by one with -pool 8")
	}
}
