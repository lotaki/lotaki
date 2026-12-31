package result

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"maps"
	"slices"
	"strings"
	"testing"
	"time"

	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
)

// Every way a row can end, in a try-out and in a run that counts, before and
// after a good run and without one, in files of their own, in one file, and in
// one file behind half a line. Only a wrong answer is there for good.
func TestWhatEveryKindOfFailureComesTo(t *testing.T) {
	const why = "this is why"
	broken := func(kind must.Kind) func(*Row) {
		return func(r *Row) { r.Kind, r.Wrong, r.Middle, r.Calls = kind, why, nil, nil }
	}
	for name, c := range map[string]struct {
		spoil func(*Row)
		kind  must.Kind
		says  string // of the row
		did   string // in the list of what is missing
	}{
		"wrong":          {broken(must.Wrong), must.Wrong, why, "gave a wrong answer: " + why},
		"unknown":        {broken(""), must.Wrong, why, "gave a wrong answer: " + why},
		"broke down":     {broken(must.Broke), must.Broke, why, "broke down: " + why},
		"too slow":       {broken(must.Slow), must.Slow, why, "was too slow: " + why},
		"lost":           {broken(must.Lost), must.Lost, why, "lost a change: " + why},
		"refused":        {broken(must.Refused), must.Refused, why, "was refused: " + why},
		"stopped":        {broken(must.Stopped), must.Stopped, why, "was stopped: " + why},
		"noisy":          {func(r *Row) { r.Noisy = 1 }, noise, "1 of 5 rounds were noisy", "was noisy: 1 of 5 rounds were noisy"},
		"a noisy warmup": {func(r *Row) { r.WarmUp.Noisy = true }, noise, "the warm-up was noisy", "was noisy: the warm-up was noisy"},
	} {
		for _, id := range []string{"fine", "correct/kill"} {
			for _, try := range []bool{false, true} {
				for _, when := range []string{"before", "after", "alone"} {
					for _, how := range []string{"own files", "one file", "behind half a line"} {
						hour := map[string]int{"before": 0, "after": 2}[when]
						bad := only("bad", hour, c.kind != must.Stopped, func(h *Head, r []Row) {
							h.Try = try
							c.spoil(&r[0])
						}, id)
						in := []*bytes.Buffer{bad}
						if when != "alone" {
							in = append(in, only("good", 1, true, nil, "fine", "correct/kill"))
						}
						if when == "after" {
							in[0], in[1] = in[1], in[0]
						}
						files := []io.Reader{}
						var all bytes.Buffer
						for _, f := range in {
							files = append(files, bytes.NewReader(f.Bytes()))
							all.Write(f.Bytes())
							if how == "behind half a line" {
								all.WriteString(`{"run":"half","at":"2026-12-30T22:00:00Z","round":{"id":"fi`)
							}
						}
						if how != "own files" {
							files = []io.Reader{&all}
						}
						got, missing := text(files...)
						where := strings.Join([]string{name, id, map[bool]string{true: "in a try-out", false: "in a run"}[try], when, how}, ", ")

						want := struct {
							numbers bool     // of the row "fine"
							says    []string // in the report
							missing []string // all there is
						}{numbers: when != "alone"}
						testPasses := c.kind == noise && id == "correct/kill" // it isn't about speed
						if try {
							want.missing = append(want.missing, "bad gives no results: it's a try-out")
						}
						switch {
						case c.kind == must.Wrong:
							want.numbers = false
							want.says = append(want.says, id+" pg NO RESULT: "+why+", in bad")
							want.missing = append(want.missing, id+" "+c.did+", in bad")
							if id != "fine" && when != "alone" {
								want.says = append(want.says, "fine pg NO RESULT: this form gives wrong answers, see correct/kill")
							}
						case testPasses:
							if when == "alone" && !try {
								want.says = append(want.says, "correct/kill pg passed")
							}
						case when == "alone" || try:
							want.says = append(want.says, id+" pg NO RESULT: "+c.says+", so run it again")
							want.missing = append(want.missing, "bad "+id+" "+c.did)
						default:
							want.says = append(want.says, ", from good instead of the one from bad: "+c.says)
						}
						if when == "alone" && c.kind == must.Stopped {
							want.missing = append(want.missing, "bad the run was stopped before the end")
						}
						if try && when != "alone" && c.kind == must.Stopped {
							want.missing = append(want.missing, "bad the run was stopped before the end")
						}
						if strings.Contains(got, "per second") != want.numbers {
							t.Errorf("%s: numbers %v, want %v:\n%s", where, !want.numbers, want.numbers, got)
						}
						for _, says := range want.says {
							if !strings.Contains(got, says) {
								t.Errorf("%s: %q isn't in the report:\n%s", where, says, got)
							}
						}
						text := strings.Join(missing, "\n")
						for _, m := range want.missing {
							if !strings.Contains(text, m) {
								t.Errorf("%s: %q isn't in what is missing: %q", where, m, missing)
							}
						}
						lines := len(want.missing)
						if how == "behind half a line" {
							lines += len(in) // each of them is named
							if n := strings.Count(text, "of file 1 was left out: it can't be read: "); n != len(in) || strings.Count(got, "CAREFUL: line ") != n {
								t.Errorf("%s: %d half lines, and named are %d: %q", where, len(in), n, missing)
							}
						}
						if c.kind == must.Wrong && try && when != "alone" {
							lines++ // it's there in both groups
						}
						if len(missing) != lines {
							t.Errorf("%s: missing %q, want %q", where, missing, want.missing)
						}
					}
				}
			}
		}
	}
}

// A run that was killed after a wrong answer, before it could write the row.
func TestAWrongAnswerCountsWithoutItsRow(t *testing.T) {
	head, _ := goodRun()
	head.Planned = head.Planned[:1]
	half := func(kind must.Kind) *bytes.Buffer {
		f := file("bad", &head, nil, false)
		NewFile(f, "bad").Put(Line{Round: &Round{ID: "fine", Form: "pg", Closed: &measure.Round{Calls: 9, Failed: 1, Kind: kind, FirstFail: "it lied"}}})
		return f
	}
	good := func() io.Reader { return only("good", 1, true, nil, "fine", "correct/kill") }
	got, missing := text(half(must.Wrong), good())
	if strings.Contains(got, "per second") || len(missing) != 1 || !strings.Contains(missing[0], "fine gave a wrong answer: 1 of 10 calls failed, the first with: it lied, in bad") {
		t.Errorf("missing %q:\n%s", missing, got)
	}
	if got, missing := text(half(must.Broke), good()); !strings.Contains(got, "per second") || len(missing) != 0 {
		t.Errorf("missing %q:\n%s", missing, got)
	}
	// The row came after all, and there's nothing to add to it.
	f := half(must.Wrong)
	NewFile(f, "bad").Put(Line{Row: &Row{ID: "fine", Form: "pg", Kind: must.Wrong, Wrong: "the whole story"}})
	if got, _ := text(f); !strings.Contains(got, "NO RESULT: the whole story, in bad") || strings.Contains(got, "it lied") {
		t.Errorf("got\n%s", got)
	}
}

// What can be in one line, what comes out, and how much is left out.
func TestLinesThatWereCutOff(t *testing.T) {
	whole := `{"run":"b","at":"2026-12-30T22:00:00Z","end":{"rows":1}}`
	for text, want := range map[string][2]int{
		whole: {1, 0}, whole + whole: {2, 0}, " ": {0, 0}, whole + "\r": {1, 0},
		whole[:20] + whole: {1, 1}, whole[:1] + whole: {1, 1}, whole[:len(whole)-1] + whole: {1, 1},
		`{"run":"a","at":"2026-12-30T22:00:00Z","round":` + whole: {1, 1}, whole + whole[:9] + whole + " ": {2, 1},
		"{": {0, 1}, "nonsense": {0, 1}, whole + "nonsense": {1, 1}, whole[:30]: {0, 1}, "nonsense" + whole: {1, 1}, whole[:9] + whole[:19] + whole: {1, 2},
	} {
		got, broken := lines([]byte(text))
		if len(got) != want[0] || len(broken) != want[1] {
			t.Errorf("%s has %d lines and %v, want %v", text, len(got), broken, want)
		}
		for _, l := range got {
			if l.Run != "b" || l.End == nil {
				t.Errorf("%s gave %+v", text, l)
			}
		}
	}
	// The last line may lack its newline and be whole all the same.
	f := only("a", 0, true, nil, "fine", "correct/kill")
	f.Truncate(f.Len() - 1)
	if _, missing := text(f); len(missing) != 0 {
		t.Errorf("missing %q", missing)
	}
}

// A line that can't be read may be the first, the last or in the middle, may end
// or not, and may be cut anywhere. It's named, it's the only thing that is
// missing apart from what was in it, and everything else is still reported.
func TestOneBrokenLineTakesNothingElseAway(t *testing.T) {
	good := strings.SplitAfter(only("a", 0, true, nil, "fine", "correct/kill").String(), "\n")
	half := `{"run":"half","at":"2026-12-30T22:00:00Z","round":{"id":"fi`
	for _, broken := range []string{half, half[:1], half[:47], "==> a.jsonl <==", "\x00\x00\x00", `{"run":"x","at":"2026-12-30T22:00:00Z","rwo":{}}`, "null", "[1]", "7"} {
		for at := range len(good) {
			for _, end := range []string{"", "\n", "\r\n"} {
				in := strings.Join(good[:at], "") + broken + end + strings.Join(good[at:], "")
				got, missing := text(strings.NewReader(in))
				if len(missing) != 1 || !strings.HasPrefix(missing[0], fmt.Sprintf("line %d of file 1 was left out: it ", at+1)) || !strings.Contains(got, "per second") {
					t.Errorf("%q and %q as line %d: missing %q\n%s", broken, end, at+1, missing, got)
				}
			}
		}
	}
}

// A line that is good JSON and lacks something is no result either. Everything
// that a result needs is taken away here, one thing at a time.
func TestALineThatLacksSomethingIsNoResult(t *testing.T) {
	spoil := map[string]func(line map[string]any, in func(string) map[string]any){
		"the name of its run":                  func(l map[string]any, _ func(string) map[string]any) { delete(l, "run") },
		"its time":                             func(l map[string]any, _ func(string) map[string]any) { delete(l, "at") },
		"one thing in it":                      func(l map[string]any, _ func(string) map[string]any) { delete(l, "row") },
		"one thing in it, a":                   func(l map[string]any, _ func(string) map[string]any) { l["end"] = map[string]any{"rows": 1} },
		"which row and":                        func(_ map[string]any, in func(string) map[string]any) { delete(in("row"), "id") },
		"which row and which":                  func(_ map[string]any, in func(string) map[string]any) { delete(in("row"), "form") },
		"a round":                              func(_ map[string]any, in func(string) map[string]any) { delete(in("row"), "rounds") },
		"a number":                             func(_ map[string]any, in func(string) map[string]any) { delete(in("row"), "numbers") },
		"the steady half":                      func(_ map[string]any, in func(string) map[string]any) { delete(in("numbers"), "steady per second") },
		"the closed half":                      func(_ map[string]any, in func(string) map[string]any) { delete(in("calls"), "closed") },
		"a kind of failure":                    func(_ map[string]any, in func(string) map[string]any) { in("row")["failure"] = "tired" },
		"a middle for \"clos":                  func(_ map[string]any, in func(string) map[string]any) { delete(in("closed per second"), "middle") },
		"unknown field \"faliure\"":            func(_ map[string]any, in func(string) map[string]any) { in("row")["faliure"] = "wrong answer" },
		"fine has 4 rounds, and its run has 5": func(_ map[string]any, in func(string) map[string]any) { in("row")["rounds"] = 4 },
	}
	for want, change := range spoil {
		all := strings.SplitAfter(only("a", 0, true, nil, "fine", "correct/kill").String(), "\n")
		var line map[string]any
		must.Do(json.Unmarshal([]byte(all[2]), &line))
		change(line, func(name string) map[string]any {
			row := line["row"].(map[string]any)
			for _, within := range []map[string]any{line, row, row["numbers"].(map[string]any)} {
				if found, ok := within[name].(map[string]any); ok {
					return found
				}
			}
			t.Fatalf("there is no %q", name)
			return nil
		})
		all[2] = string(must.Get(json.Marshal(line))) + "\n"
		got, missing := text(strings.NewReader(strings.Join(all, "")))
		if len(missing) != 2 || !strings.HasPrefix(missing[0], "line 3 of file 1 was left out: ") || !strings.Contains(missing[0], want) ||
			missing[1] != "a 1 of 2 rows are missing: fine" || strings.Contains(got, "closed per second 1") {
			t.Errorf("%s: missing %q\n%s", want, missing, got)
		}
	}
	for _, l := range []Line{{Round: &Round{ID: "x", Form: "pg"}}, {Round: &Round{Form: "pg", N: 1}}, {End: &End{}}} {
		l.Run, l.At = "a", time.Now()
		if l.lacks() == nil {
			t.Errorf("%+v is enough", l)
		}
	}
	// A head that says too little spoils its run, and the rest of it is printed.
	for want, change := range map[string]func(*Head){
		"nothing says the form": func(h *Head) { h.Shape.Form = "" }, "nothing says the version of fabriq": func(h *Head) { h.Fabriq.Commit = "" },
		"nothing says the planned rows": func(h *Head) { h.Planned = nil }, "nothing says the tests of correctness": func(h *Head) { h.Correct = nil },
	} {
		got, missing := text(only("a", 0, true, func(h *Head, _ []Row) { change(h) }, "fine", "correct/kill"))
		if len(missing) == 0 || strings.Contains(got, "per second") {
			t.Errorf("%s: missing %q\n%s", want, missing, got)
		}
		if want != "nothing says the planned rows" { // only never leaves that at nil
			has(t, got, "NO RESULTS: "+want, "fine pg worked, but this run gives no numbers")
		}
	}
}

// A change that never arrived has to be said, with how often, whatever comes of
// the row: also when it was run again and is good, or never got a line.
func TestALostChangeIsAlwaysSaid(t *testing.T) {
	lost := func(times int64, kind must.Kind) func(*Head, []Row) {
		return func(_ *Head, r []Row) {
			r[0].Kind, r[0].Wrong, r[0].Middle, r[0].Lost = kind, "this is why", nil, times
		}
	}
	good := func(hour int) *bytes.Buffer { return only("good", hour, true, nil, "fine", "correct/kill") }
	one, two := only("one", 1, true, lost(1, must.Lost), "fine"), only("two", 2, true, lost(3, must.Broke), "fine")
	for name, files := range map[string][]io.Reader{"before": {good(0), one, two}, "after": {one, two, good(3)}} {
		all := []io.Reader{}
		for _, f := range files {
			all = append(all, bytes.NewReader(f.(*bytes.Buffer).Bytes()))
		}
		got, missing := text(all...)
		has(t, got, "CAREFUL: a change never arrived in fine. That's 4 in all: 1 in one, 3 in two", "closed per second 100.0")
		if len(missing) != 0 {
			t.Errorf("a good run %s: missing %q", name, missing)
		}
	}
	head, _ := goodRun()
	killed := file("killed", &head, nil, false)
	NewFile(killed, "killed").Put(Line{Round: &Round{ID: "fine", Form: "pg", Steady: &measure.Round{Calls: 9, Failed: 3, Lost: 2, Kind: must.Broke, FirstFail: "x"}}})
	got, missing := text(killed, good(1))
	has(t, got, "CAREFUL: a change never arrived in fine. That's 2 in all: 2 in killed", "closed per second 100.0")
	if len(missing) != 0 {
		t.Errorf("missing %q", missing)
	}
	if got, _ := text(good(0)); strings.Contains(got, "never arrived") {
		t.Errorf("nothing was lost:\n%s", got)
	}
}

// Below 20 calls the report says that the rate proves little, and it prints what
// was read from the disk.
func TestWhatIsPrintedNextToTheTime(t *testing.T) {
	few := func(steady int) string {
		r := round(1, false)
		r.Closed.Calls, r.Steady.Calls = 2, steady
		r.Read = map[string]int64{"closed": 3 << 20, "steady": 0}
		got, _ := text(only("a", 0, true, func(_ *Head, rows []Row) { rows[0] = Row{ID: "fine", Form: "pg"}.Sum(slices.Repeat([]Round{r}, 5)) }, "fine", "correct/kill"))
		return got
	}
	const says = "that's fewer than 20, so a slow final answer does not fail the rate by itself (for 3 or more calls), while queued starts or sustained slowness can"
	got := few(19)
	has(t, got, "closed MB read from disk a call 1.5 (1.5 to 1.5)", "steady MB read from disk a call 0.0 (0.0 to 0.0)", "steady calls a round 19 or more "+says)
	if strings.Count(got, says) != 1 || strings.Contains(few(20), says) {
		t.Errorf("it's about the steady half, and only below 20:\n%s", got)
	}
	none := Round{Read: map[string]int64{"closed": 5, "steady": 5}, Steady: &measure.Round{}}
	if n := none.numbers(); len(n) != 1 {
		t.Errorf("no call read anything: %v", n)
	}
}

// What the head says about sizes and rates, for every run.
func TestTheReportPrintsTheHead(t *testing.T) {
	f := only("a", 0, true, func(h *Head, _ []Row) {
		h.Rates = map[string]float64{"fine": 50, "correct/kill": 2.5}
		h.Memory, h.Disk = map[string]int64{"postgres": 3 << 20, "fabriq": 1 << 19}, map[string]int64{"postgres": 7 << 30}
	}, "fine", "correct/kill")
	got, missing := text(f)
	has(t, got, "after loading they held fabriq 0 MB, postgres 3 MB of memory and postgres 7168 MB of disk", "steady rates that -rates fixed: correct/kill 2.5 a second, fine 50 a second")
	if len(missing) != 1 || !strings.Contains(missing[0], "2 of 2 rows are missing: fine at 50 a second, correct/kill at 2.5 a second") {
		t.Errorf("the rows were measured at another rate than planned, and missing is %q", missing)
	}
	if got, _ := text(only("a", 0, true, nil, "fine")); strings.Contains(got, "-rates") {
		t.Errorf("there are no rates:\n%s", got)
	}
}

// Every field of a good row and of a head is taken away, one after the other. No
// such line may give a result, unless the field is one that may be left out.
func TestEveryFieldIsNeeded(t *testing.T) {
	all := strings.SplitAfter(only("a", 0, true, nil, "fine", "correct/kill").String(), "\n")
	optional := []string{"wrong", "failure", "checks"}
	tried := 0
	for at, what := range map[int]string{0: "head", 2: "row"} {
		var whole map[string]any
		must.Do(json.Unmarshal([]byte(all[at]), &whole))
		var each func(in map[string]any, path string)
		each = func(in map[string]any, path string) {
			for _, key := range slices.Sorted(maps.Keys(in)) {
				value := in[key]
				delete(in, key)
				lines := slices.Clone(all)
				lines[at] = string(must.Get(json.Marshal(whole))) + "\n"
				in[key] = value
				tried++
				got, missing := text(strings.NewReader(strings.Join(lines, "")))
				if (len(missing) == 0 || strings.Contains(got, "closed per second 1")) && !slices.Contains(optional, key) && path != "row/numbers/" && path != "row/checks/" { // one less is printed then
					t.Errorf("without %s%s it's a result: missing %q", path, key, missing)
				}
				if below, ok := value.(map[string]any); ok {
					each(below, path+key+"/")
				}
			}
		}
		each(whole[what].(map[string]any), what+"/")
	}
	if tried < 60 {
		t.Errorf("only %d were tried", tried)
	}
	// A failure counts, whatever is left of its line.
	head, rows := goodRun()
	f := file("a", &head, rows, true).String() + `{"run":"a","at":"2026-12-31T01:00:00Z","row":{"id":"fine","form":"pg","wrong":"it lied"}}`
	if got, missing := text(strings.NewReader(f)); !strings.Contains(strings.Join(missing, "\n"), "it lied") || strings.Contains(got, "closed per second 1") {
		t.Errorf("missing %q\n%s", missing, got)
	}
}

// The rounds of a row stand in for its own line only when that never came.
func TestARowIsThereOnce(t *testing.T) {
	head, _ := goodRun()
	half := measure.Round{Calls: 9, Failed: 3, Lost: 2, Kind: must.Lost, FirstFail: "a change never arrived"}
	f := file("a", &head, nil, false)
	out := NewFile(f, "a")
	round := Round{ID: "fine", Form: "pg", Steady: &half}
	row := Row{ID: "fine", Form: "pg"}.Sum([]Round{round})
	out.Put(Line{Round: &round})
	out.Put(Line{Row: &row})
	got, _ := text(f)
	has(t, got, "CAREFUL: a change never arrived in fine. That's 2 in all: 2 in a")
	if n := strings.Count(got, "NO RESULT: "); n != 1 || strings.Contains(got, "instead of") {
		t.Errorf("the row is there %d times:\n%s", n, got)
	}
}

// Below 20 calls a slow answer doesn't matter, and a call that was never sent
// still does.
func TestUnsentCallsAlwaysCount(t *testing.T) {
	for _, calls := range []int{1, 19, 20, 5000} {
		for unsent, want := range map[int64]must.Kind{0: "", 1: must.Slow} {
			half := measure.Round{Calls: calls, Unsent: unsent, Offered: 2, PerSecond: 2, Planned: 10}
			if row := (Row{ID: "x"}).Sum([]Round{{Steady: &half}}); row.Kind != want {
				t.Errorf("%d calls and %d unsent: %q", calls, unsent, row.Kind)
			}
		}
	}
}

// Nobody knows what a run measured when its head can't be read. Its wrong answers
// are named, and they don't count against a system that is known.
func TestAWrongAnswerWithoutAHead(t *testing.T) {
	bad := only("bad", 1, true, func(_ *Head, r []Row) { r[0].Kind, r[0].Wrong, r[0].Middle = must.Wrong, "it lied", nil }, "fine").String()
	got, missing := text(only("good", 0, true, nil, "fine", "correct/kill"), strings.NewReader(bad[9:]))
	all := strings.Join(missing, "\n")
	if !strings.HasPrefix(all, "line 1 of file 2 was left out: it can't be read: ") || !strings.Contains(all, "bad gives no results: nothing says how it was measured") ||
		!strings.Contains(all, "bad fine gave a wrong answer: it lied, in bad") || !strings.Contains(got, "closed per second 100.0") {
		t.Errorf("missing %q\n%s", missing, got)
	}
}
