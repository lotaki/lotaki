package must

import (
	"cmp"
	"errors"
	"fmt"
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
		"Do":             {func() { Do(broken) }, "must_test.go:18: broken"},
		"Get":            {func() { Get(1, broken) }, "must_test.go:19: broken"},
		"True":           {func() { True(false, "%d rows", 3) }, "must_test.go:20: 3 rows"},
		"the first wins": {func() { Do(broken); True(false, "later") }, "must_test.go:21: broken"},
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

// The kind is given where something fails, and no wrapping, joining or passing
// on changes it.
func TestEveryFailureHasAKind(t *testing.T) {
	plain := errors.New("the network is gone")
	wrong := Catch(func() { Right(false, "%d and not %d", 3, 4) })
	slow := Catch(func() { Stop(Slow, "over %d s", 60) })
	for name, c := range map[string]struct {
		err  error
		want Kind
	}{
		"none":                      {nil, ""},
		"an error of someone else":  {plain, Broke},
		"Do":                        {Catch(func() { Do(plain) }), Broke},
		"True":                      {Catch(func() { True(false, "no data") }), Broke},
		"Right":                     {wrong, Wrong},
		"Right and it's right":      {Catch(func() { Right(true, "no") }), ""},
		"Stop":                      {slow, Slow},
		"Error":                     {Error(Refused, "no"), Refused},
		"passed on with Do":         {Catch(func() { Do(wrong) }), Wrong},
		"passed on with Get":        {Catch(func() { Get(1, slow) }), Slow},
		"with more text":            {fmt.Errorf("row 3: %w", wrong), Wrong},
		"with more text and none":   {fmt.Errorf("row 3: %w", plain), Broke},
		"the first of several":      {errors.Join(wrong, plain, slow), Wrong},
		"the last of several":       {errors.Join(plain, slow, wrong), Wrong},
		"several and passed on":     {Catch(func() { Do(errors.Join(slow, plain)) }), Broke},
		"several, and one is worse": {errors.Join(Error(Refused, "a"), slow, Error(Refused, "b")), Slow},
	} {
		if got := Of(c.err); got != c.want {
			t.Errorf("%s is %q, want %q", name, got, c.want)
		}
	}
	if wrong.Error() != "must_test.go:"+line(wrong)+": 3 and not 4" || slow.Error() != "must_test.go:"+line(slow)+": over 60 s" {
		t.Errorf("got %q and %q", wrong, slow)
	}
	kinds := []Kind{"", Refused, Slow, Lost, Broke, Stopped, Wrong}
	if Kind("").Known() || Kind("tired").Known() || !Refused.Known() || !Wrong.Known() {
		t.Error("the kinds aren't the ones that there are")
	}
	for i, a := range kinds {
		for j, b := range kinds {
			if a.Worse(b) != (i > j) {
				t.Errorf("%q is worse than %q: %v", a, b, a.Worse(b))
			}
		}
	}
}

// Whatever a deferred step says, what failed before it stays what it was.
func TestAfterKeepsTheFirstFailure(t *testing.T) {
	fails := func(kind Kind, text string) func() {
		return func() {
			if kind != "" {
				Stop(kind, "%s", text)
			}
		}
	}
	for _, first := range append(order, "") {
		for _, closing := range append(order, "") {
			ran := false
			err := Catch(func() {
				defer After(func() { ran = true; fails(closing, "the door is stuck")() })
				fails(first, "it lied")()
			})
			want := cmp.Or(first, closing)
			if Of(err) != want || !ran {
				t.Errorf("%q and then %q is %q, want %q, closed: %v", first, closing, Of(err), want, ran)
			}
			text := fmt.Sprint(err)
			if strings.Contains(text, "it lied") != (first != "") || strings.Contains(text, "the door is stuck") != (closing != "") ||
				strings.Contains(text, ", and closing it failed too: ") != (first != "" && closing != "") {
				t.Errorf("%q and then %q says %q", first, closing, text)
			}
		}
	}
	// Two of them, as in a function that opens two things.
	err := Catch(func() {
		defer After(fails(Stopped, "one"))
		defer After(fails(Broke, "two"))
		fails(Slow, "three")()
	})
	if text := err.Error(); Of(err) != Slow || strings.Index(text, "three") > strings.Index(text, "two") || strings.Index(text, "two") > strings.Index(text, "one") {
		t.Errorf("%q: %s", Of(err), text)
	}
	// A bug in the tool stays a bug, and what is open gets closed.
	closed := false
	defer func() {
		if r := recover(); r != "a bug" || !closed {
			t.Errorf("got %v, closed: %v", r, closed)
		}
	}()
	_ = Catch(func() {
		defer After(func() { closed = true; fails(Broke, "x")() })
		panic("a bug")
	})
}

func TestAllRunsEveryStep(t *testing.T) {
	ran := 0
	step := func(kind Kind) func() {
		return func() {
			if ran++; kind != "" {
				Stop(kind, "step %d", ran)
			}
		}
	}
	err := Catch(func() { All(step(Slow), step(""), step(Broke), step("")) })
	if ran != 4 || Of(err) != Broke || !strings.Contains(err.Error(), "step 1") || !strings.Contains(err.Error(), "step 3") {
		t.Errorf("%d ran, %q: %v", ran, Of(err), err)
	}
	if err := Catch(func() { All(step(""), step("")); All() }); err != nil || ran != 6 {
		t.Errorf("%d ran: %v", ran, err)
	}
}

// line is the number in the place that an error starts with.
func line(err error) string { return strings.Split(err.Error(), ":")[1] }

func TestHasLooksBelowAWorseOne(t *testing.T) {
	lost := Error(Lost, "silence")
	for name, c := range map[string]struct {
		err  error
		want bool
	}{
		"nothing": {nil, false}, "another": {errors.New("x"), false}, "another kind": {Error(Broke, "x"), false}, "itself": {lost, true},
		"below another kind": {Error(Broke, "x: %w", lost), true}, "wrapped": {fmt.Errorf("x: %w", lost), true},
		"with others": {errors.Join(errors.New("x"), Error(Wrong, "y"), lost), true}, "among others": {errors.Join(errors.New("x"), Error(Wrong, "y")), false},
	} {
		if got := Has(c.err, Lost); got != c.want {
			t.Errorf("%s: %v", name, got)
		}
	}
}

// Also keeps the kind of what failed first.
func TestAlso(t *testing.T) {
	first, closing := Error(Wrong, "it lied"), errors.New("stuck")
	if got := Also(first, closing); Of(got) != Wrong || !errors.Is(got, closing) || got.Error() != "it lied, and closing it failed too: stuck" {
		t.Errorf("%q: %v", Of(got), got)
	}
	if got := Also(closing, first); Of(got) != Broke || !errors.Is(got, first) {
		t.Errorf("%q: %v", Of(got), got)
	}
	if !errors.Is(Also(first, nil), first) || !errors.Is(Also(nil, closing), closing) || Also(nil, nil) != nil {
		t.Error("one alone stays what it is")
	}
}
