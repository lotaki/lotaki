package must

import (
	"errors"
	"strings"
	"testing"
)

func TestCatch(t *testing.T) {
	broken := errors.New("broken")
	for name, c := range map[string]struct {
		run  func()
		want string
	}{
		"nothing wrong":  {func() { Do(nil); True(true, "no"); _ = Get(1, nil) }, ""},
		"Do":             {func() { Do(broken) }, "must_test.go:16: broken"},
		"Get":            {func() { Get(1, broken) }, "must_test.go:17: broken"},
		"True":           {func() { True(false, "%d rows", 3) }, "must_test.go:18: 3 rows"},
		"the first wins": {func() { Do(broken); True(false, "later") }, "must_test.go:19: broken"},
	} {
		err := Catch(c.run)
		if c.want == "" && err != nil || c.want != "" && (err == nil || err.Error() != c.want) {
			t.Errorf("%s: got %v, want %q", name, err, c.want)
		}
	}
	if err := Catch(func() { Do(broken) }); !errors.Is(err, broken) {
		t.Errorf("the cause is lost: %v", err)
	}
	if got := Get("value", nil); got != "value" {
		t.Errorf("Get gave %q", got)
	}
}

func TestCatchLeavesBugsAlone(t *testing.T) {
	defer func() {
		if r := recover(); r == nil || !strings.Contains(r.(error).Error(), "index out of range") {
			t.Errorf("got %v", r)
		}
	}()
	none := []int{}
	_ = Catch(func() { _ = none[len(none)] })
	t.Error("a bug was swallowed")
}
