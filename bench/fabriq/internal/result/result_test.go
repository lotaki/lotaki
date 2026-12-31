package result

import (
	"bytes"
	"encoding/json"
	"errors"
	"io"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"testing/iotest"
	"time"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func round(perSecond float64, noisy bool) Round {
	return Round{
		Noisy:  noisy,
		Closed: &measure.Round{Mode: "closed", Calls: 1000, PerSecond: perSecond, P50: 1, P90: 1.5, P99: 2, P999: 2.5},
		Steady: &measure.Round{Mode: "steady", Calls: 10_000, PerSecond: perSecond * 0.7, P50: 3, P90: 3.5, P99: 4, P999: 5},
		Memory: map[string]int64{"postgres": 1000},
	}
}

func TestSum(t *testing.T) {
	r := Row{ID: "a"}.Sum([]Round{round(100, false), round(300, true), round(200, false)})
	if r.Rounds != 3 || r.Noisy != 1 || r.Wrong != "" || !maps.Equal(r.Calls, map[string]int{"closed": 1000, "steady": 10_000}) {
		t.Errorf("got %+v", r)
	}
	if got := r.Middle["closed per second"]; got != (measure.Spread{Middle: 200, Low: 100, High: 300, Share: 1}) {
		t.Errorf("closed per second: %+v", got)
	}
	want := map[string]float64{
		"closed per second": 200, "closed p50 us": 1, "closed p90 us": 1.5, "closed p99 us": 2, "steady per second": 140,
		"steady p50 us": 3, "steady p90 us": 3.5, "steady p99 us": 4, "steady p99.9 us": 5, "memory postgres bytes": 1000,
	}
	for name, value := range want {
		if r.Middle[name].Middle != value {
			t.Errorf("%s is %v, want %v", name, r.Middle[name].Middle, value)
		}
	}
	if len(r.Middle) != len(want) { // p99.9 of 1,000 calls is one call
		t.Errorf("there is more than was measured: %v", r.Middle)
	}
	once := Row{}.Sum([]Round{{Once: map[string]float64{"ms": 5}}})
	if once.Middle["ms"].Middle != 5 || len(once.Middle) != 1 {
		t.Errorf("got %+v", once.Middle)
	}
}

func TestPercentilesNeedTenSlowerCalls(t *testing.T) {
	for calls, want := range map[int]string{
		19: "", 20: "p50 us", 99: "p50 us", 100: "p50 us,p90 us", 999: "p50 us,p90 us", 1000: "p50 us,p90 us,p99 us",
		9999: "p50 us,p90 us,p99 us", 10_000: "p50 us,p90 us,p99 us,p99.9 us",
	} {
		got := strings.Join(slices.Sorted(maps.Keys(percentiles(&measure.Round{Calls: calls}))), ",")
		if got != want {
			t.Errorf("%d calls have %q, want %q", calls, got, want)
		}
	}
	few := round(1, false)
	few.Closed.Calls = 999
	r := Row{}.Sum([]Round{round(1, false), few, round(1, false)})
	if _, ok := r.Middle["closed p99 us"]; ok || r.Calls["closed"] != 999 {
		t.Errorf("one round has no p99, and the row has: %v, %v", r.Middle, r.Calls)
	}
}

func TestAFastWrongAnswerCannotCount(t *testing.T) {
	failed, slow, late, short := round(100, false), round(100, false), round(100, false), round(100, false)
	late.Steady.Offered, late.Steady.Planned = 74, 5 // it did 70
	short.Steady.Offered, short.Steady.Planned = 74, 4.9
	failed.Closed.Calls, failed.Closed.Failed, failed.Closed.FirstFail = 10, 2, "the network is gone"
	wrong := round(100, false)
	wrong.Steady.Failed, wrong.Steady.Kind, wrong.Steady.FirstFail = 1, must.Wrong, "card c1 is missing"
	slow.Steady.Unsent = 9
	const says, unsent = "2 of 12 calls failed, the first with: the network is gone", "it couldn't keep up: 9 calls were never sent"
	for name, c := range map[string]struct {
		row    Row
		rounds []Round
		kind   must.Kind
		want   string
	}{
		"broken":                      {Row{}, []Round{round(1, false), failed}, must.Broke, says},
		"slow":                        {Row{}, []Round{slow, slow}, must.Slow, unsent},
		"late":                        {Row{}, []Round{round(1, false), late}, must.Slow, "it couldn't keep up: it did 70.0 calls a second of 74.0"},
		"slow and then broken":        {Row{}, []Round{slow, failed}, must.Broke, says},
		"broken and then slow":        {Row{}, []Round{failed, slow}, must.Broke, says},
		"slow, wrong and broken":      {Row{}, []Round{slow, wrong, failed}, must.Wrong, "1 of 10001 calls failed, the first with: card c1 is missing"},
		"wrong, and closing it broke": {Row{Kind: must.Broke, Wrong: "docker"}, []Round{wrong}, must.Wrong, "1 of 10001 calls failed, the first with: card c1 is missing"},
		"the last check was wrong":    {Row{Kind: must.Wrong, Wrong: "the check failed"}, []Round{failed, slow}, must.Wrong, "the check failed"},
	} {
		if r := c.row.Sum(c.rounds); r.Wrong != c.want || r.Kind != c.kind || r.Middle != nil || r.Calls != nil {
			t.Errorf("%s: %q, %q with %v, want %q, %q", name, r.Kind, r.Wrong, r.Middle, c.kind, c.want)
		}
	}
	late.Steady.Offered = 73.6 // 95% of that is 69.9
	for _, fine := range []Round{short, late} {
		if r := (Row{}).Sum([]Round{fine}); r.Wrong != "" || r.Kind != "" {
			t.Errorf("%+v is close enough, or too short to tell, and says %q", fine.Steady, r.Wrong)
		}
	}
	if failed.Failed() != 2 || slow.Failed() != 0 || (Round{}).Failed() != 0 {
		t.Error("the failed calls of a round are counted wrong")
	}
}

func TestWhatMakesAResult(t *testing.T) {
	fit := Head{Where: "inside", Size: data.Full, Rounds: 5, Length: 10, WarmUp: 10, Fabriq: machine.Fabriq{Released: true}}
	if got := fit.Unfit(); len(got) != 0 {
		t.Errorf("a good run is unfit: %v", got)
	}
	for want, change := range map[string]func(*Head){
		"it's a try-out":                              func(h *Head) { h.Try = true },
		"the full size, and this is small":            func(h *Head) { h.Size = data.Small },
		"five rounds or more, and this has 4":         func(h *Head) { h.Rounds = 4 },
		"seconds or more, and these take 9.99":        func(h *Head) { h.Length = 9.99 },
		"warm-up of 10 seconds or more":               func(h *Head) { h.WarmUp = 9.99 },
		"and this ran on the host":                    func(h *Head) { h.Where = "host" },
		"3 cores at most, and here the limit was 3.5": func(h *Head) { h.MaxOthers = 3.5 },
		"a released version of fabriq, and this was built from the checkout x at v1.2.3, commit abc": func(h *Head) {
			h.Fabriq = machine.Fabriq{Dir: "x", Near: "v1.2.3", Commit: "abc", Clean: true}
		},
	} {
		h := fit
		change(&h)
		if got := h.Unfit(); len(got) != 1 || !strings.Contains(got[0], want) {
			t.Errorf("got %q, want %q", got, want)
		}
	}
}

// a good run of two rows and the only test of correctness of its form.
func goodRun() (Head, []Row) {
	head := Head{
		Where: "inside", Size: data.Full, Rounds: 5, Length: 10, WarmUp: 10, MaxOthers: 3, Shape: stack.Shape{Form: "pg"},
		Planned: []string{"fine", "correct/kill"}, Correct: []string{"correct/kill"},
		Timer:  measure.Round{Calls: 1500, P50: 7, P90: 8, P99: 9, Max: 30},
		Fabriq: machine.Fabriq{Near: "v1.2.3", Commit: "v1.2.3", Clean: true, Released: true},
	}
	fine := Row{ID: "fine", Form: "pg", Checks: map[string]float64{"right": 1}}.Sum(slices.Repeat([]Round{round(100, false)}, 5))
	return head, []Row{fine, Row{ID: "correct/kill", Form: "pg"}.Sum([]Round{{Noisy: true, Once: map[string]float64{"kills": 3}}})}
}

func file(name string, head *Head, rows []Row, ended bool) *bytes.Buffer {
	var out bytes.Buffer
	f := NewFile(&out, name)
	f.Put(Line{Head: head})
	for _, r := range rows {
		f.Put(Line{Round: &Round{ID: r.ID, Form: r.Form, Memory: map[string]int64{"postgres": 1}}})
		f.Put(Line{Row: &r})
	}
	if ended {
		f.Put(Line{End: &End{Rows: len(rows)}})
	}
	return &out
}

func text(files ...io.Reader) (string, []string) {
	var out bytes.Buffer
	missing := Report(&out, files...)
	return strings.Join(strings.Fields(out.String()), " "), missing
}

func has(t *testing.T, text string, wants ...string) {
	t.Helper()
	for _, want := range wants {
		if !strings.Contains(text, want) {
			t.Errorf("%q isn't in the report:\n%s", want, text)
		}
	}
}

func TestReport(t *testing.T) {
	head, rows := goodRun()
	good := file("run-1", &head, rows, true)
	var first Line
	if err := json.Unmarshal(bytes.SplitN(good.Bytes(), []byte("\n"), 2)[0], &first); err != nil || first.Run != "run-1" || first.At.IsZero() || first.Head == nil {
		t.Errorf("the first line is %+v, %v", first, err)
	}
	got, missing := text(good)
	has(t, got, "Run run-1 full size, form pg, 5 rounds of 2 times 10 s", "in a container", "fabriq v1.2.3, a released version on ", "9.0 us at p99",
		"fine pg 5 rounds", "closed p50 us 1.0 (1.0 to 1.0) closed p90", "steady p50 us 3.0 (3.0 to 3.0) of which 7.0 may be the timer",
		"steady p99.9 us 5.0 (5.0 to 5.0) of which 30.0 at most may be the timer steady per second", "30.0 us at most", "closed calls a round 1000 or more", "right 1.000", "correct/kill pg passed kills 3.0")
	if len(missing) != 0 {
		t.Errorf("a complete run lacks %v", missing)
	}
	for _, no := range []string{"memory postgres", "CAREFUL", "NO RESULT", "INCOMPLETE"} {
		if strings.Contains(got, no) {
			t.Errorf("%q is in the report:\n%s", no, got)
		}
	}
}

func TestReportHoldsNumbersBack(t *testing.T) {
	for want, change := range map[string]func(*Head, []Row) []Row{
		"NO RESULTS: it's a try-out fine pg worked, but this run gives no numbers correct/kill": func(h *Head, r []Row) []Row { h.Try = true; return r },
		"1 of 5 rounds were noisy, so run it again":                                             func(_ *Head, r []Row) []Row { r[0].Noisy = 1; return r },
		"the warm-up was noisy, so run it again":                                                func(_ *Head, r []Row) []Row { r[0].WarmUp.Noisy = true; return r },
		"the warm-up was noisy and 1 of 5 rounds":                                               func(_ *Head, r []Row) []Row { r[0].WarmUp.Noisy, r[0].Noisy = true, 1; return r },
		"fine pg NO RESULT: it lied":                                                            func(_ *Head, r []Row) []Row { r[0].Wrong = "it lied"; return r },
		"NO RESULT: this form gives wrong answers, see correct/kill correct":                    func(_ *Head, r []Row) []Row { r[1].Wrong = "gone"; return r },
	} {
		head, rows := goodRun()
		got, _ := text(file("run-1", &head, change(&head, rows), true))
		has(t, got, want)
		if strings.Contains(got, "per second") {
			t.Errorf("%q and there are numbers:\n%s", want, got)
		}
	}
	head, rows := goodRun()
	head.Fabriq = machine.Fabriq{Dir: "fabriq", Commit: "abc", Near: "v1.2.3-4-gabc", Changes: "123"}
	got, missing := text(file("run-1", &head, rows, true))
	const from = "built from the checkout fabriq at v1.2.3-4-gabc, commit abc with changes 123"
	has(t, got, "CAREFUL: this isn't a released version of fabriq. It was "+from, "NO RESULTS: a result needs a released version of fabriq, and this was "+from, "worked, but")
	if strings.Contains(got, "per second") || len(missing) != 1 || !strings.Contains(missing[0], "run-1 gives no results: a result needs a released") {
		t.Errorf("a checkout counts, and missing is %q:\n%s", missing, got)
	}
}

func TestReportSaysWhatIsMissing(t *testing.T) {
	head, rows := goodRun()
	noisy := slices.Clone(rows)
	noisy[0].Noisy = 1
	cut := file("run-1", &head, rows, true)
	cut.Truncate(cut.Len() - 5) // the program was killed while it wrote the last line
	for want, f := range map[string]*bytes.Buffer{
		"run-1 the run was stopped before the end":                    file("run-1", &head, rows, false),
		"run-1 the run was stopped before the end ":                   cut,
		"run-1 1 of 2 rows are missing: fine":                         file("run-1", &head, rows[1:], true),
		"run-1 these speeds count only when pg also passes these: co": file("run-1", &head, rows[:1], true),
		"run-1 fine was noisy":                                        file("run-1", &head, noisy, true),
		"the run was stopped before the end":                          {},
	} {
		got, missing := text(f)
		if !strings.Contains(strings.Join(missing, "\n")+" ", want) {
			t.Errorf("%q isn't in %q:\n%s", want, missing, got)
		}
	}
	// What can't be read is named, and the rest is there all the same.
	got, missing := text(strings.NewReader("{\n"), iotest.ErrReader(errors.New("the disk is gone")), file("run-1", &head, rows, true))
	has(t, got, "fine pg 5 rounds", "CAREFUL: line 1 of file 1 was left out: it can't be read: ")
	if len(missing) != 4 || !strings.HasPrefix(missing[0], "line 1 of file 1 was left out") || missing[1] != "line 1 of file 2 was left out: nothing from here on can be read: the disk is gone" {
		t.Errorf("missing %q", missing)
	}
	if err := must.Catch(func() { NewFile(full{}, "x").Put(Line{}) }); err == nil {
		t.Error("a full disk has to be an error")
	}
}

// The tests of correctness may be in another file, but not from another form
// or another commit, and a try-out can fail one but can't pass it.
func TestCorrectnessCountsForTheSameSystem(t *testing.T) {
	failed := func(r []Row) { r[0].Wrong, r[0].Kind = "gone", must.Wrong }
	const lacks = "these speeds count only when pg also passes these: correct/kill"
	for name, c := range map[string]struct {
		change  func(*Head)
		row     func([]Row)
		numbers bool
		missing string
	}{
		"passed":                    {numbers: true},
		"failed":                    {row: failed, missing: "tests correct/kill gave a wrong answer: gone, in tests"},
		"broke down":                {row: func(r []Row) { r[0].Wrong, r[0].Kind = "docker", must.Broke }, numbers: true, missing: "tests correct/kill broke down: docker"},
		"failed in a try-out":       {row: failed, change: func(h *Head) { h.Try = true }, missing: "tests correct/kill gave a wrong answer: gone, in tests"},
		"passed in a try-out":       {change: func(h *Head) { h.Try = true }, numbers: true, missing: lacks},
		"passed at another commit":  {change: func(h *Head) { h.Fabriq.Commit = "def" }, numbers: true, missing: lacks},
		"failed at another commit":  {change: func(h *Head) { h.Fabriq.Commit = "def" }, row: failed, numbers: true, missing: lacks},
		"passed with other changes": {change: func(h *Head) { h.Fabriq.Clean = false }, numbers: true, missing: lacks},
		"passed in another form":    {row: func(r []Row) { r[0].Form = "full" }, numbers: true, missing: lacks},
	} {
		head, rows := goodRun()
		head.Planned = head.Planned[:1]
		speed := file("speed", &head, rows[:1], true)
		other, _ := goodRun()
		other.Planned = other.Planned[1:]
		if c.change != nil {
			c.change(&other)
		}
		if c.row != nil {
			c.row(rows[1:])
		}
		got, missing := text(speed, file("tests", &other, rows[1:], true))
		if all := strings.Join(missing, "\n"); strings.Contains(got, "per second") != c.numbers || (all == "") != (c.missing == "") || !strings.Contains(all, c.missing) {
			t.Errorf("%s: missing %q\n%s", name, missing, got)
		}
	}
}

type full struct{}

func (full) Write([]byte) (int, error) { return 0, errors.New("the disk is full") }

// later gives a file whose first line is from a later time than the others.
func later(f *bytes.Buffer, hours int) *bytes.Buffer {
	var out bytes.Buffer
	enc := json.NewEncoder(&out)
	for in := json.NewDecoder(f); ; {
		var l Line
		if err := in.Decode(&l); err != nil {
			return &out
		}
		l.At = l.At.Add(time.Duration(hours) * time.Hour)
		_ = enc.Encode(l)
	}
}

// only gives a run of some of the rows.
func only(name string, hours int, ended bool, change func(*Head, []Row), ids ...string) *bytes.Buffer {
	head, rows := goodRun()
	keep := func(id string) bool { return slices.Contains(ids, id) }
	head.Planned = slices.DeleteFunc(head.Planned, func(id string) bool { return !keep(id) })
	rows = slices.DeleteFunc(rows, func(r Row) bool { return !keep(r.ID) })
	if change != nil {
		change(&head, rows)
	}
	for i := range rows { // each says it too, the way real ones do
		rows[i].Try = head.Try
	}
	return later(file(name, &head, rows, ended), hours)
}

// Runs of the same system with the same settings are one result. What stands in
// for what doesn't depend on the order of the files, only on the time.
func TestALaterRunStandsIn(t *testing.T) {
	const fine, kill = "fine", "correct/kill"
	noisy := func(_ *Head, r []Row) { r[0].Noisy = 1 }
	slow := func(_ *Head, r []Row) {
		r[0].Wrong, r[0].Kind, r[0].Middle = "it couldn't keep up: 9 calls were never sent", must.Slow, nil
	}
	wrong := func(_ *Head, r []Row) { r[0].Wrong, r[0].Kind, r[0].Middle = "it lied", must.Wrong, nil }
	faster := func(_ *Head, r []Row) {
		r[0] = Row{ID: fine, Form: "pg"}.Sum(slices.Repeat([]Round{round(777, false)}, 5))
	}
	for name, c := range map[string]struct {
		files   []*bytes.Buffer
		has     []string
		hasNot  []string
		missing string
	}{
		"a noisy one": {
			files: []*bytes.Buffer{only("a", 0, true, noisy, fine, kill), only("b", 1, true, nil, fine)},
			has:   []string{"Run a in ", "5 rounds, from b", "instead of the one from a", "1 of 5 rounds were noisy", "closed per second 100.0", "passed, from a"},
		},
		"a slow one": {
			files: []*bytes.Buffer{only("a", 0, true, slow, fine, kill), only("b", 1, true, nil, fine)},
			has:   []string{"5 rounds, from b", "instead of the one from a: it couldn't keep up: 9 calls", "per second"},
		},
		"a stopped one": {
			files: []*bytes.Buffer{only("a", 0, false, nil, fine), only("b", 1, true, nil, kill)},
			has:   []string{"5 rounds, from a", "passed, from b", "per second"}, hasNot: []string{"stopped"},
		},
		"the second was stopped": {
			files: []*bytes.Buffer{only("a", 0, true, nil, fine, kill), only("b", 1, false, nil, fine)},
			has:   []string{"per second"}, hasNot: []string{"stopped"},
		},
		"both were stopped": {
			files:   []*bytes.Buffer{only("a", 0, false, nil, fine), only("b", 1, false, nil, kill)},
			missing: "b the run was stopped before the end",
		},
		"what the stopped one planned is missing": {
			files:   []*bytes.Buffer{only("a", 0, false, func(h *Head, _ []Row) { h.Planned = append(h.Planned, "gone") }, fine), only("b", 1, true, nil, kill)},
			missing: "a, b 1 of 3 rows are missing: gone",
		},
		"the second is noisy": {
			files:  []*bytes.Buffer{only("a", 0, true, nil, fine, kill), only("b", 1, true, noisy, fine)},
			has:    []string{"5 rounds, from a", "instead of the one from b", "per second"},
			hasNot: []string{"run it again"},
		},
		"both are noisy": {
			files:   []*bytes.Buffer{only("a", 0, true, noisy, fine, kill), only("b", 1, true, noisy, fine)},
			has:     []string{"so run it again, from b"},
			missing: "b fine was noisy: 1 of 5 rounds were noisy",
		},
		"both are good, and the later one counts": {
			files: []*bytes.Buffer{only("b", 1, true, faster, fine), only("a", 0, true, nil, fine, kill)},
			has:   []string{"Run a in ", "5 rounds, from b", "closed per second 777.0"}, hasNot: []string{"instead of", "100.0"},
		},
		"the first gave a wrong answer": {
			files: []*bytes.Buffer{only("a", 0, true, wrong, fine, kill), only("b", 1, true, nil, fine)},
			has:   []string{"NO RESULT: it lied, in a"}, hasNot: []string{"per second"}, missing: "b fine gave a wrong answer: it lied, in a",
		},
		"a try-out gave a wrong answer": {
			files: []*bytes.Buffer{only("a", 0, true, nil, fine, kill), only("b", 1, true, func(h *Head, r []Row) {
				wrong(h, r)
				h.Try, h.Size = true, data.Small
			}, fine)},
			has: []string{"NO RESULT: it lied, in b"}, hasNot: []string{"per second"}, missing: "a fine gave a wrong answer: it lied, in b",
		},
		"a try-out was slow": {
			files: []*bytes.Buffer{only("a", 0, true, nil, fine, kill), only("b", 1, true, func(h *Head, r []Row) { slow(h, r); h.Try = true }, fine)},
			has:   []string{"per second 100.0", "couldn't keep up: 9 calls were never sent"}, missing: "b gives no results: it's a try-out",
		},
		"another commit gave a wrong answer": {
			files: []*bytes.Buffer{only("a", 0, true, nil, fine, kill), only("b", 1, true, func(h *Head, r []Row) { wrong(h, r); h.Fabriq.Commit = "def" }, fine)},
			has:   []string{"per second 100.0", "NO RESULT: it lied"}, missing: "b fine gave a wrong answer: it lied, in b",
		},
		"other settings": {
			files:   []*bytes.Buffer{only("a", 0, true, noisy, fine, kill), only("b", 1, true, func(h *Head, _ []Row) { h.Shape.Memory = 5 }, fine)},
			has:     []string{"NO RESULT: 1 of 5 rounds were noisy, so run it again"},
			missing: "a fine was noisy",
		},
		"another rate": {
			files:   []*bytes.Buffer{only("a", 0, true, noisy, fine, kill), only("b", 1, true, func(_ *Head, r []Row) { r[0].Fixed = 50 }, fine)},
			has:     []string{"the steady rate was fixed at 50 a second"},
			missing: "a fine was noisy",
		},
		"one that is only slow": {
			files:   []*bytes.Buffer{only("a", 0, true, slow, fine, kill)},
			has:     []string{"NO RESULT: it couldn't keep up: 9 calls were never sent, so run it again"},
			missing: "a fine was too slow: it couldn't keep up",
		},
		"one that was refused": {
			files: []*bytes.Buffer{only("a", 0, true, func(_ *Head, r []Row) {
				r[0].Wrong, r[0].Kind, r[0].Middle = "-rates can't give it more than 4", must.Refused, nil
			}, fine, kill)},
			has:     []string{"NO RESULT: -rates can't give it more than 4, so run it again"},
			missing: "a fine was refused: -rates",
		},
		"a slow test has not passed": {
			files:   []*bytes.Buffer{only("a", 0, true, nil, fine), only("b", 1, true, slow, kill)},
			has:     []string{"NO RESULT: it couldn't keep up"},
			hasNot:  []string{"passed,"},
			missing: "these speeds count only when pg also passes these: correct/kill",
		},
	} {
		var files []io.Reader
		var all bytes.Buffer
		for _, f := range c.files {
			all.Write(f.Bytes())
			files = append(files, f)
		}
		for how, in := range map[string][]io.Reader{"in files of their own": files, "in one file": {&all}} {
			got, missing := text(in...)
			has(t, strings.ReplaceAll(got, "Run a, b ", "Run a in "), c.has...)
			for _, no := range c.hasNot {
				if strings.Contains(got, no) {
					t.Errorf("%s, %s: %q is in the report:\n%s", name, how, no, got)
				}
			}
			if all := strings.Join(missing, "\n"); (all == "") != (c.missing == "") || !strings.Contains(all, c.missing) {
				t.Errorf("%s, %s: missing %q, want %q\n%s", name, how, missing, c.missing, got)
			}
		}
	}
}

// Everything that makes two runs different, apart from when and how they went.
func TestWhichRunsBelongTogether(t *testing.T) {
	group := func(change func(*Head)) int {
		head, _ := goodRun()
		one := run{name: "a", head: &head}
		head2, _ := goodRun()
		change(&head2)
		return len(together([]*run{&one, {name: "b", head: &head2}}))
	}
	for name, change := range map[string]func(*Head){
		"the same": func(*Head) {}, "another load": func(h *Head) { h.Load = 9 }, "another timer": func(h *Head) { h.Timer.P50 = 9 }, "other rates": func(h *Head) { h.Rates = map[string]float64{"fine": 5} }, "other rows": func(h *Head) { h.Planned = nil },
	} {
		if group(change) != 1 {
			t.Errorf("%s: they belong together", name)
		}
	}
	for name, change := range map[string]func(*Head){
		"try": func(h *Head) { h.Try = true }, "where": func(h *Head) { h.Where = "host" }, "size": func(h *Head) { h.Size = data.Small }, "form": func(h *Head) { h.Shape.Form = "full" },
		"pool": func(h *Head) { h.Shape.Pool = 7 }, "rounds": func(h *Head) { h.Rounds = 7 }, "length": func(h *Head) { h.Length = 11 }, "warm-up": func(h *Head) { h.WarmUp = 11 },
		"share": func(h *Head) { h.Share = 0.5 }, "limit": func(h *Head) { h.MaxOthers = 2 }, "machine": func(h *Head) { h.Machine.Name = "x" },
		"modules": func(h *Head) { h.Modules = map[string]string{"a": "1"} }, "versions": func(h *Head) { h.Versions = map[string]string{"a": "1"} },
		"settings": func(h *Head) { h.Settings = map[string]string{"a": "1"} }, "images": func(h *Head) { h.Images = map[string][]string{"a": {"1"}} },
		"commit": func(h *Head) { h.Fabriq.Commit = "def" }, "changes": func(h *Head) { h.Fabriq.Clean, h.Fabriq.Changes = false, "123" }, "cores": func(h *Head) { h.Shape.Cores = "0-1" }, "memory": func(h *Head) { h.Shape.Memory = 7 },
	} {
		if group(change) != 2 {
			t.Errorf("another %s: they don't belong together", name)
		}
	}
	changed := func(changes string) Head {
		h, _ := goodRun()
		h.Fabriq.Clean, h.Fabriq.Changes = false, changes
		return h
	}
	for name, c := range map[string]struct {
		a, b string
		want int
	}{"the same changes": {"1", "1", 1}, "other changes": {"1", "2", 2}, "changes that nobody knows": {"", "", 2}} {
		a, b := changed(c.a), changed(c.b)
		if got := len(together([]*run{{name: "a", head: &a}, {name: "b", head: &b}})); got != c.want {
			t.Errorf("%s: %d systems, want %d", name, got, c.want)
		}
	}
}

// Two runs with one name are still two, a file that is called something else is
// named, and limits that aren't the usual ones are said.
func TestWhatTheReportSaysAboutRuns(t *testing.T) {
	dir := t.TempDir()
	open := func(name string, f *bytes.Buffer) *os.File {
		path := filepath.Join(dir, name)
		must.Do(os.WriteFile(path, f.Bytes(), 0o600))
		in := must.Get(os.Open(path))
		t.Cleanup(func() { _ = in.Close() })
		return in
	}
	got, _ := text(open("a.jsonl", only("a", 0, true, nil, "correct/kill")), open("other.jsonl", only("b", 1, true, nil, "fine")))
	has(t, got, "Run a, b in other.jsonl full size", "5 rounds, from b in other.jsonl", "passed, from a")
	both := only("a", 0, true, nil, "correct/kill")
	both.Write(only("a", 1, true, nil, "fine").Bytes())
	got, missing := text(both)
	if has(t, got, "Run a, a full size"); len(missing) != 0 {
		t.Errorf("missing %q", missing)
	}
	got, missing = text(only("a", 0, true, func(h *Head, r []Row) {
		h.MaxOthers, h.Share = 1.5, 0.4
		r[0].Lowered = 9000
		h.Others = Noise{Average: 0.5, Highest: 1.25}
	}, "fine", "correct/kill"))
	has(t, got, "used more than 1.5 cores, and the limit is usually 3", "the steady one at 40% of the most", "rate would have been 9000 a second, and was lowered so that a half takes 5s",
		"others used 0.5 cores, 1.2 in the highest second", "per second")
	if len(missing) != 0 {
		t.Errorf("missing %q", missing)
	}
	got, _ = text(only("a", 0, true, func(h *Head, _ []Row) { h.MaxOthers = 77 }, "fine", "correct/kill"))
	if has(t, got, "NO RESULTS: in a result others may use 3 cores at most, and here the limit was 77"); strings.Contains(got, "per second") {
		t.Errorf("there are numbers:\n%s", got)
	}
}

// Each form has to pass its own tests, and what is missing comes in one order.
func TestEachFormNeedsItsOwnTests(t *testing.T) {
	f := only("a", 0, true, func(h *Head, r []Row) {
		h.Planned = append(h.Planned, "other")
		r[0].Form = "pg"
	}, "fine")
	good := Row{ID: "other", Form: "full"}.Sum(slices.Repeat([]Round{round(100, false)}, 5))
	must.Do(json.NewEncoder(f).Encode(Line{Run: "a", At: time.Now(), Row: &good}))
	_, missing := text(f)
	if len(missing) != 2 || !strings.Contains(missing[0], "only when full also passes") || !strings.Contains(missing[1], "only when pg also passes") {
		t.Errorf("missing %q", missing)
	}
}
