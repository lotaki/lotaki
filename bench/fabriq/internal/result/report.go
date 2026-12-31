package result

import (
	"bufio"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"text/tabwriter"
	"time"

	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
)

// run is what one run wrote.
type run struct {
	name  string // with the file, when that is called something else
	at    time.Time
	head  *Head
	rows  []Row
	ended bool
}

// read takes a file apart, by the run that each line is from: files with lines
// of JSON are made to be put together. The last line of a program that was
// killed may be cut off, and that is the same as a file without an end.
func read(f io.Reader) []*run {
	var runs []*run
	known := map[string]*run{}
	in := bufio.NewReader(f)
	for {
		text, err := in.ReadBytes('\n')
		if err != nil {
			must.True(errors.Is(err, io.EOF), "%v", err)
			break
		}
		var l Line
		must.Do(json.Unmarshal(text, &l))
		r := known[l.Run]
		if r == nil || l.Head != nil && r.head != nil {
			r = &run{name: l.Run, at: l.At}
			known[l.Run] = r
			runs = append(runs, r)
		}
		switch {
		case l.Head != nil:
			r.head = l.Head
		case l.Row != nil:
			r.rows = append(r.rows, *l.Row)
		case l.End != nil:
			r.ended = true
		}
	}
	if len(runs) == 0 {
		runs = append(runs, &run{name: "a file with nothing in it"})
	}
	if file, ok := f.(interface{ Name() string }); ok {
		base := filepath.Base(file.Name())
		for _, r := range runs {
			if base != r.name+".jsonl" {
				r.name += " in " + base
			}
		}
	}
	return runs
}

// unfit lists why nothing in this run is a result.
func (r *run) unfit() []string {
	if r.head == nil {
		return []string{"nothing says how it was measured"}
	}
	return r.head.Unfit()
}

// system is what was measured: a form of one version of fabriq. Changes that
// nobody can name may be any, so a run with those is a system of its own.
type system struct{ form, version string }

func (r *run) system(form string) system {
	if r.head == nil {
		return system{form, "unknown in " + r.name}
	}
	f := r.head.Fabriq
	if !f.Clean && f.Changes == "" {
		return system{form, f.Commit + " with unknown changes in " + r.name}
	}
	return system{form, f.Name()}
}

// settings is all that has to be equal before a row of one run can stand in for
// a row of another: the whole head, but not which rows were planned nor what the
// machine and the containers were like at the time.
func (r *run) settings() string {
	if r.head == nil {
		return r.name
	}
	h := *r.head
	h.Planned, h.Correct, h.MaxLoad, h.Load, h.Others, h.Timer = nil, nil, 0, 0, Noise{}, measure.Round{}
	h.RoundTrip, h.Flush, h.Disk, h.Memory = nil, nil, nil, nil
	return fmt.Sprintf("%v %s", r.system(h.Shape.Form), must.Get(json.Marshal(h)))
}

// group is the runs of one system with the same settings, the oldest first.
type group []*run

// together puts the runs that belong together into groups.
func together(runs []*run) []group {
	slices.SortStableFunc(runs, func(a, b *run) int { return a.at.Compare(b.at) })
	var out []group
	where := map[string]int{}
	for _, r := range runs {
		key := r.settings()
		i, ok := where[key]
		if !ok {
			i = len(out)
			where[key] = i
			out = append(out, nil)
		}
		out[i] = append(out[i], r)
	}
	return out
}

// verdict is what all runs together say about a system.
type verdict struct {
	wrong  map[string]string // the rows that gave a wrong answer, and where
	passed map[string]bool   // the tests of correctness that passed, in runs that can give results
}

// failed lists the tests of correctness among the wrong rows.
func (v verdict) failed() []string {
	return slices.DeleteFunc(slices.Sorted(maps.Keys(v.wrong)), func(id string) bool { return !IsTest(id) })
}

// verdicts looks at the rows of all runs. One wrong answer is enough, also in a
// try-out: it's wrong at any size, and no later run makes it right.
func verdicts(runs []*run) map[system]verdict {
	out := map[system]verdict{}
	for _, r := range runs {
		for _, row := range r.rows {
			s := r.system(row.Form)
			if _, ok := out[s]; !ok {
				out[s] = verdict{map[string]string{}, map[string]bool{}}
			}
			switch {
			case row.Wrong != "" && !row.Slow && !row.Refused:
				if _, known := out[s].wrong[row.ID]; !known {
					out[s].wrong[row.ID] = row.Wrong + ", in " + r.name
				}
			case row.Wrong == "" && row.test() && len(r.unfit()) == 0:
				out[s].passed[row.ID] = true
			}
		}
	}
	return out
}

// found is a row and the run it's from.
type found struct {
	Row
	from *run
}

// key is what rows that measure the same have in common. One with a fixed rate
// can't stand in for one without.
func (r Row) key() string { return fmt.Sprintf("%s %s %g", r.Form, r.ID, r.Fixed) }

// bad says why a row can't count and has to be run again, or gives "".
func (f found) bad() string {
	switch {
	case f.Slow, f.Refused:
		return f.Wrong
	case !f.test() && (f.WarmUp.Noisy || f.Noisy > 0): // a test isn't about speed
		return noisy(f.Row)
	}
	return ""
}

// how is a word or two for what bad says.
func (f found) how() string {
	switch {
	case f.Slow:
		return "was too slow"
	case f.Refused:
		return "was refused"
	}
	return "was noisy"
}

// rows gives every row once, in the order they were first run: the latest one
// that can count, or the latest when none can. instead says what is wrong with
// the others.
func (g group) rows() (best []found, instead map[string][]string) {
	var order []string
	all := map[string][]found{}
	for _, r := range g {
		for _, row := range r.rows {
			key := row.key()
			if len(all[key]) == 0 {
				order = append(order, key)
			}
			all[key] = append(all[key], found{row, r})
		}
	}
	instead = map[string][]string{}
	for _, key := range order {
		at := len(all[key]) - 1
		for i, f := range all[key] {
			if f.bad() == "" {
				at = i
			}
		}
		b := all[key][at]
		for i, f := range all[key] {
			if why := f.bad(); i != at && why != "" {
				instead[key] = append(instead[key], f.from.name+": "+why)
			}
		}
		best = append(best, b)
	}
	return best, instead
}

// planned lists the rows that any of the runs was meant to have, and correct the
// tests that have to pass.
func (g group) planned() (planned, correct []string) {
	add := func(to *[]string, ids []string) {
		for _, id := range ids {
			if !slices.Contains(*to, id) {
				*to = append(*to, id)
			}
		}
	}
	for _, r := range g {
		if r.head != nil {
			add(&planned, r.head.Planned)
			add(&correct, r.head.Correct)
		}
	}
	return planned, correct
}

func (g group) names() string {
	var out []string
	for _, r := range g {
		out = append(out, r.name)
	}
	return strings.Join(out, ", ")
}

// Report prints the rows of files with results as a table. Runs of the same
// system with the same settings are one result: a later good row stands in for
// one that was noisy, stopped or missing. Rows that can't count are listed
// without their numbers. It returns what is missing before the files can be used
// as results, and nothing when they're complete.
func Report(w io.Writer, files ...io.Reader) (missing []string) {
	var runs []*run
	for _, f := range files {
		runs = append(runs, read(f)...)
	}
	tests := verdicts(runs)
	out := tabwriter.NewWriter(w, 0, 0, 2, ' ', 0)
	for _, g := range together(runs) {
		missing = append(missing, g.print(out, tests)...)
	}
	must.Do(out.Flush())
	return missing
}

// release is the name that git gives to a commit with exactly a version's tag.
var release = regexp.MustCompile(`^v\d+\.\d+\.\d+$`)

// about prints what a group has in common, and then what is different.
func (g group) about(say func(string, ...any)) {
	say("\nRun %s\n", g.names())
	h := g[0].head
	if h == nil {
		return
	}
	say("%s size, form %s, %d rounds of 2 times %g s after a warm-up of %g s, the steady one at %g%% of the most, fabriq %s\n",
		h.Size.Name, h.Shape.Form, h.Rounds, h.Length, h.WarmUp, 100*h.Share,
		map[bool]string{true: "in a container", false: "on the " + h.Where}[h.Where == "inside"])
	say("fabriq %s, commit %s, on %s, %d MB of memory and cores %s for all containers, %d connections to Postgres\n",
		h.Fabriq.Near, h.Fabriq.Name(), h.Machine.Name, h.Shape.Memory, h.Shape.Cores, h.Shape.Pool)
	for _, r := range g {
		say("before the first row others used %.1f cores, %.1f in the highest second. The timer alone was late by %.1f us in the middle, %.1f us at p99 and %.1f us at most\n",
			r.head.Others.Average, r.head.Others.Highest, r.head.Timer.P50, r.head.Timer.P99, r.head.Timer.Max)
	}
	if h.MaxOthers != mostOthers {
		say("CAREFUL: a round was noisy when others used more than %g cores, and the limit is usually %g\n", h.MaxOthers, mostOthers)
	}
	if !h.Fabriq.Clean {
		say("CAREFUL: the checkout of fabriq had changes that aren't in any commit\n")
	}
	if !release.MatchString(h.Fabriq.Near) {
		say("CAREFUL: this isn't a released version of fabriq\n")
	}
}

func (g group) print(out io.Writer, tests map[system]verdict) (missing []string) {
	say := func(format string, args ...any) { _, _ = fmt.Fprintf(out, format, args...) }
	lacks := func(name, format string, args ...any) {
		text := fmt.Sprintf(format, args...)
		missing = append(missing, strings.TrimSpace(name+" "+text))
		say("INCOMPLETE: %s\n", text)
	}
	g.about(say)
	unfit := g[0].unfit() // the same for all, since it's about the settings
	if len(unfit) > 0 {
		say("NO RESULTS: %s\n", strings.Join(unfit, ". "))
	}
	// Which rows are missing is worked out over all runs. So a run that was
	// stopped takes nothing away when another one got to its end.
	if last := g[len(g)-1]; !slices.ContainsFunc(g, func(r *run) bool { return r.ended }) {
		lacks(last.name, "the run was stopped before the end")
	}
	best, instead := g.rows()
	planned, correct := g.planned()
	gone := slices.DeleteFunc(slices.Clone(planned), func(id string) bool {
		return slices.ContainsFunc(best, func(f found) bool { return f.ID == id })
	})
	if len(gone) > 0 {
		lacks(g.names(), "%d of %d rows are missing: %s", len(gone), len(planned), strings.Join(gone, ", "))
	}
	unproven := map[system]bool{}
	for _, row := range best {
		say("\n%s\t%s\t%s\t", row.ID, row.Form, row.Row.Row)
		s := row.from.system(row.Form)
		wrong, failed := tests[s].wrong[row.ID], tests[s].failed()
		from := ""
		if len(g) > 1 {
			from = ", from " + row.from.name
		}
		switch {
		case wrong != "":
			say("NO RESULT: %s\n", wrong)
			continue
		case len(unfit) > 0 && row.Wrong != "":
			say("%s%s\n", row.Wrong, from)
			continue
		case len(unfit) > 0:
			say("worked, but this run gives no numbers%s\n", from)
			continue
		case len(failed) > 0 && !row.test():
			say("NO RESULT: this form gives wrong answers, see %s\n", strings.Join(failed, ", "))
			continue
		case row.bad() != "":
			say("NO RESULT: %s, so run it again%s\n", row.bad(), from)
			missing = append(missing, fmt.Sprintf("%s %s %s: %s", row.from.name, row.ID, row.how(), row.bad()))
			continue
		case row.test():
			say("passed%s\n", from)
		default:
			unproven[s] = true
			say("%d rounds%s\n", row.Rounds, from)
		}
		for _, why := range instead[row.key()] {
			say("\t\tinstead of the one from %s\n", why)
		}
		if row.Fixed > 0 {
			say("\t\tthe steady rate was fixed at %g a second\n", row.Fixed)
		}
		if row.Lowered > 0 {
			say("\t\tthe steady rate would have been %.0f a second, and was lowered so that a half takes %v\n", row.Lowered, measure.Real)
		}
		row.numbers(say)
	}
	for _, s := range slices.SortedFunc(maps.Keys(unproven), func(a, b system) int { return strings.Compare(a.form, b.form) }) {
		open := slices.DeleteFunc(slices.Clone(correct), func(id string) bool { return tests[s].passed[id] })
		if len(open) > 0 {
			say("\n")
			lacks(g.names(), "these speeds count only when %s also passes these: %s", s.form, strings.Join(open, ", "))
		}
	}
	return missing
}

// numbers prints what a row that counts has measured.
func (f found) numbers(say func(string, ...any)) {
	for _, name := range slices.Sorted(maps.Keys(f.Middle)) {
		if strings.HasPrefix(name, "memory ") {
			continue
		}
		s := f.Middle[name]
		say("\t\t%s\t%.1f\t(%.1f to %.1f)%s\n", name, s.Middle, s.Low, s.High, f.from.beside(name))
	}
	for _, name := range slices.Sorted(maps.Keys(f.Calls)) {
		say("\t\t%s calls a round\t%d\tor more\n", name, f.Calls[name])
	}
	for _, name := range slices.Sorted(maps.Keys(f.Checks)) {
		say("\t\t%s\t%.3f\n", name, f.Checks[name])
	}
}

// noisy says what was noisy about a row.
func noisy(r Row) string {
	var out []string
	if r.WarmUp.Noisy {
		out = append(out, "the warm-up was noisy")
	}
	if r.Noisy > 0 {
		out = append(out, fmt.Sprintf("%d of %d rounds were noisy", r.Noisy, r.Rounds))
	}
	return strings.Join(out, " and ")
}

// beside gives the error of the timer for a time of a steady half, because
// that error is in it. A closed half has no planned starts to be late for. The
// timer is measured with too few calls for p99.9, and there its highest error
// says how much it can be.
func (r *run) beside(name string) string {
	half, p, _ := strings.Cut(name, " ")
	if half != "steady" || !strings.HasPrefix(p, "p") || p == "per second" {
		return ""
	}
	if off, ok := percentiles(&r.head.Timer)[p]; ok {
		return fmt.Sprintf("\tof which %.1f may be the timer", off)
	}
	return fmt.Sprintf("\tof which %.1f at most may be the timer", r.head.Timer.Max)
}
