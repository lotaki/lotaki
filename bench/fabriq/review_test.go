package main

import (
	"strings"
	"testing"
)

// Each of these gets as far as the check of the load, so on a quiet machine it
// would run and leave a file that `report` prints as a result.
func TestReviewRunsThatCannotBeResults(t *testing.T) {
	for name, args := range map[string][]string{
		"the small size":          {"-size", "small"},
		"rounds of a millisecond": {"-length", "1ms", "-warm-up", "1ms"},
		"a rate for no row":       {"-rates", "get/plan/1=5000"},
		"a rate of zero":          {"-rates", "get/plain/1=0"},
	} {
		code, _, errs := call(t, append([]string{"run", "-max-load", "0"}, args...)...)
		if code != 1 || strings.Contains(errs, "and the limit is 0.0") {
			t.Errorf("%s is let through: %s", name, strings.TrimSpace(errs))
		}
	}
}
