package result

import (
	"bufio"
	"bytes"
	"cmp"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"math"
	"path/filepath"
	"slices"
	"strconv"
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
	// Rows whose own line hasn't come yet, and which gave a wrong answer or
	// waited for a change that never arrived. A run that is stopped then never
	// writes that line.
	open map[string]Row
	gone string // a field that its head lacks
}

// start is how every line begins. No text inside a line has it, because JSON
// writes the quotes there in another way.
const start = `{"run":`

// lines reads the objects of one line. That's one, unless the program that wrote
// it was killed halfway and the next file was put behind it. What can't be read,
// or lacks what it needs, is left out, and broken says why. What comes after it
// is read all the same.
func lines(text []byte) (out []Line, broken []error) {
	for len(bytes.TrimSpace(text)) > 0 {
		var l Line
		in := json.NewDecoder(bytes.NewReader(text))
		in.DisallowUnknownFields() // nobody knows what they would have said
		err := in.Decode(&l)
		if err == nil {
			l.gone = missingIn(text[:in.InputOffset()], l)
			text = text[in.InputOffset():]
			if err = l.lacks(); err == nil {
				out = append(out, l)
			} else {
				broken = append(broken, err)
			}
			continue
		}
		broken = append(broken, fmt.Errorf("it can't be read: %w", err))
		next := bytes.Index(text[1:], []byte(start))
		if next < 0 {
			break
		}
		text = text[1+next:]
	}
	return out, broken
}

// missingIn gives the first field that the text of a line should have and hasn't,
// or "". Go reads such a line without a word and takes 0 or false for the field,
// so a round that was noisy would be a quiet one.
func missingIn(text []byte, l Line) string {
	var is, should any
	must.Do(json.Unmarshal(text, &is))
	must.Do(json.Unmarshal(must.Get(json.Marshal(l)), &should))
	return without(is, should)
}

// without looks at objects in objects. The lists in a line only have texts in them.
func without(is, should any) string {
	all, _ := should.(map[string]any)
	some, _ := is.(map[string]any)
	for _, key := range slices.Sorted(maps.Keys(all)) {
		value, there := some[key]
		if !there {
			return strconv.Quote(key)
		}
		if below := without(value, all[key]); below != "" {
			return below + " in " + strconv.Quote(key)
		}
	}
	return ""
}

// read takes a file apart, by the run that each line is from: files with lines
// of JSON are made to be put together. Lines that can't be read are left out, and
// so is the last one of a program that was killed, if it's cut off. broken names
// them, because nobody knows what was in them.
func read(name string, f io.Reader) (runs []*run, broken []string) {
	known := map[string]*run{}
	in := bufio.NewReader(f)
	for n := 1; ; n++ {
		text, end := in.ReadBytes('\n')
		all, errs := lines(text)
		if end != nil && !errors.Is(end, io.EOF) {
			errs = append(errs, fmt.Errorf("nothing from here on can be read: %w", end))
		}
		for _, l := range all {
			r := known[l.Run]
			if r == nil || l.Head != nil && r.head != nil {
				r = &run{name: l.Run, at: l.At, open: map[string]Row{}}
				known[l.Run] = r
				runs = append(runs, r)
			}
			if err := r.take(l); err != nil {
				errs = append(errs, err)
			}
		}
		for _, err := range errs {
			broken = append(broken, fmt.Sprintf("line %d of %s was left out: %v", n, name, err))
		}
		if end != nil {
			break
		}
	}
	for _, r := range runs {
		for _, id := range slices.Sorted(maps.Keys(r.open)) {
			r.rows = append(r.rows, r.open[id])
		}
	}
	if len(runs) == 0 {
		runs = append(runs, &run{name: "a file with nothing in it"})
	}
	if _, ok := f.(named); ok {
		for _, r := range runs {
			if name != r.name+".jsonl" {
				r.name += " in " + name
			}
		}
	}
	return runs, broken
}

// named is a file, and not just something to read from.
type named interface{ Name() string }

// take adds a line of the run, or says why it can't.
func (r *run) take(l Line) error {
	switch {
	case l.Head != nil:
		r.head, r.gone = l.Head, l.gone
	case l.Round != nil:
		row := Row{ID: l.Round.ID, Form: l.Round.Form}.Sum([]Round{*l.Round})
		if kind, _ := row.fate(); kind == must.Wrong || row.Lost > 0 {
			r.open[row.ID] = row
		}
	case l.Row != nil:
		if kind, _ := l.Row.fate(); kind == "" && !l.Row.test() && r.head != nil && l.Row.Rounds < r.head.Rounds {
			return fmt.Errorf("%s has %d rounds, and its run has %d", l.Row.ID, l.Row.Rounds, r.head.Rounds)
		}
		delete(r.open, l.Row.ID)
		r.rows = append(r.rows, *l.Row)
	case l.End != nil:
		r.ended = true
	}
	return nil
}

// unfit lists why nothing in this run is a result.
func (r *run) unfit() []string {
	if r.head == nil {
		return []string{"nothing says how it was measured"}
	}
	var out []string
	if r.gone != "" {
		out = append(out, "nothing says "+r.gone)
	}
	for what, there := range map[string]bool{
		"the form": r.head.Shape.Form != "", "the version of fabriq": r.head.Fabriq.Commit != "",
		"the planned rows": len(r.head.Planned) > 0, "the tests of correctness": r.head.Correct != nil,
	} {
		if !there {
			out = append(out, "nothing says "+what)
		}
	}
	slices.Sort(out)
	return append(out, r.head.Unfit()...)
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
// a row of another: the whole head, but not which rows were planned and at what
// rate, nor what the machine and the containers were like at the time.
func (r *run) settings() string {
	if r.head == nil {
		return r.name
	}
	h := *r.head
	h.Planned, h.Correct, h.MaxLoad, h.Load, h.Others, h.Timer = nil, nil, 0, 0, Noise{}, measure.Round{}
	h.Rates, h.RoundTrip, h.Flush, h.Disk, h.Memory = nil, nil, nil, nil, nil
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

// noise is the one reason against a row that isn't a failure: nothing went
// wrong, but others used too many cores.
const noise must.Kind = "noisy"

// fate decides what a row is worth, and it's the only place that does. A row
// without a kind counts. One with a wrong answer never will, and no other run of
// the same system makes up for it. Any other kind says that the row has to be
// run again, and a later good one takes its place.
//
// The kind comes from where the failure happened. A row that has a reason and no
// kind wasn't written by this program, so it's taken for the worst.
func (r Row) fate() (kind must.Kind, why string) {
	switch {
	case r.Kind != "" || r.Wrong != "":
		return cmp.Or(r.Kind, must.Wrong), r.Wrong
	case !r.test() && (r.WarmUp.Noisy || r.Noisy > 0): // a test isn't about speed
		return noise, noisy(r)
	}
	return "", ""
}

// did is what a row of each kind did, for a sentence.
var did = map[must.Kind]string{
	noise: "was noisy", must.Stopped: "was stopped", must.Refused: "was refused",
	must.Slow: "was too slow", must.Lost: "lost a change", must.Broke: "broke down", must.Wrong: "gave a wrong answer",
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
			kind, why := row.fate()
			switch {
			case kind == must.Wrong:
				if _, known := out[s].wrong[row.ID]; !known {
					out[s].wrong[row.ID] = why + ", in " + r.name
				}
			case kind == "" && row.test() && len(r.unfit()) == 0:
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
type key struct {
	form, id string
	rate     float64
}

func (r Row) key() key { return key{r.Form, r.ID, r.Fixed} }

func (k key) String() string {
	if k.rate > 0 {
		return fmt.Sprintf("%s at %g a second", k.id, k.rate)
	}
	return k.id
}

// rows gives every row once, in the order they were first run: the latest one
// that can count, or the latest when none can. instead says what is wrong with
// the others.
func (g group) rows() (best []found, instead map[key][]string) {
	var order []key
	all := map[key][]found{}
	for _, r := range g {
		for _, row := range r.rows {
			key := row.key()
			if len(all[key]) == 0 {
				order = append(order, key)
			}
			all[key] = append(all[key], found{row, r})
		}
	}
	instead = map[key][]string{}
	for _, key := range order {
		at := len(all[key]) - 1
		for i, f := range all[key] {
			if kind, _ := f.fate(); kind == "" {
				at = i
			}
		}
		b := all[key][at]
		for i, f := range all[key] {
			if _, why := f.fate(); i != at && why != "" {
				instead[key] = append(instead[key], f.from.name+": "+why)
			}
		}
		best = append(best, b)
	}
	return best, instead
}

// planned lists the rows that any of the runs was meant to have, with the rate
// that -rates fixed for them, and correct the tests that have to pass.
func (g group) planned() (planned []key, correct []string) {
	for _, r := range g {
		if r.head == nil {
			continue
		}
		for _, id := range r.head.Planned {
			if k := (key{r.head.Shape.Form, id, r.head.Rates[id]}); !slices.Contains(planned, k) {
				planned = append(planned, k)
			}
		}
		for _, id := range r.head.Correct {
			if !slices.Contains(correct, id) {
				correct = append(correct, id)
			}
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
// any that has to be run again. Rows that can't count are listed without their
// numbers. It returns what is wrong or missing before the files can be used as
// results, and nothing when they're complete.
func Report(w io.Writer, files ...io.Reader) (missing []string) {
	var runs []*run
	out := tabwriter.NewWriter(w, 0, 0, 2, ' ', 0)
	for i, f := range files {
		name := fmt.Sprintf("file %d", i+1)
		if file, ok := f.(named); ok {
			name = filepath.Base(file.Name())
		}
		more, broken := read(name, f)
		runs, missing = append(runs, more...), append(missing, broken...)
	}
	for _, text := range missing {
		_, _ = fmt.Fprintf(out, "CAREFUL: %s\n", text)
	}
	tests := verdicts(runs)
	for _, g := range together(runs) {
		missing = append(missing, g.print(out, tests)...)
	}
	must.Do(out.Flush())
	return missing
}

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
	if h.Fabriq.Released {
		say("fabriq %s, a released version\n", h.Fabriq.Name())
	} else {
		say("CAREFUL: this isn't a released version of fabriq. It was built from %s\n", h.Fabriq.Source())
	}
	say("on %s, %d MB of memory and cores %s for all containers, %d connections to Postgres\n",
		h.Machine.Name, h.Shape.Memory, h.Shape.Cores, h.Shape.Pool)
	for _, r := range g {
		say("before the first row others used %.1f cores, %.1f in the highest second. The timer alone was late by %.1f us in the middle, %.1f us at p99 and %.1f us at most\n",
			r.head.Others.Average, r.head.Others.Highest, r.head.Timer.P50, r.head.Timer.P99, r.head.Timer.Max)
		say("after loading they held %s of memory and %s of disk\n", megabytes(r.head.Memory), megabytes(r.head.Disk))
		if len(r.head.Rates) > 0 {
			say("steady rates that -rates fixed: %s\n", listed(r.head.Rates, func(rate float64) string { return fmt.Sprintf("%g a second", rate) }))
		}
	}
	if h.MaxOthers != mostOthers {
		say("CAREFUL: a round was noisy when others used more than %g cores, and the limit is usually %g\n", h.MaxOthers, mostOthers)
	}
}

// lost names the rows in which somebody waited for a change that never arrived,
// and how often, in all runs together. A later good run takes the place of such a
// row, but it doesn't make the change arrive.
func (g group) lost(say func(string, ...any)) {
	times, where := map[string]int64{}, map[string][]string{}
	for _, r := range g {
		for _, row := range r.rows {
			if row.Lost > 0 {
				id := row.key().String()
				times[id] += row.Lost
				where[id] = append(where[id], fmt.Sprintf("%d in %s", row.Lost, r.name))
			}
		}
	}
	for _, id := range slices.Sorted(maps.Keys(times)) {
		say("CAREFUL: a change never arrived in %s. That's %d in all: %s (after waiting twice the limit for that row)\n", id, times[id], strings.Join(where[id], ", "))
	}
}

// listed writes a map as a list, in the order of the names.
func listed[V any](m map[string]V, value func(V) string) string {
	var out []string
	for _, name := range slices.Sorted(maps.Keys(m)) {
		out = append(out, name+" "+value(m[name]))
	}
	return strings.Join(out, ", ")
}

// megabytes lists sizes by name.
func megabytes(of map[string]int64) string {
	return listed(of, func(bytes int64) string { return fmt.Sprintf("%.0f MB", float64(bytes)/(1<<20)) })
}

func (g group) print(out io.Writer, tests map[system]verdict) (missing []string) {
	say := func(format string, args ...any) { _, _ = fmt.Fprintf(out, format, args...) }
	lacks := func(name, format string, args ...any) {
		text := fmt.Sprintf(format, args...)
		missing = append(missing, strings.TrimSpace(name+" "+text))
		say("INCOMPLETE: %s\n", text)
	}
	g.about(say)
	g.lost(say)
	unfit := g[0].unfit() // the same for all, since it's about the settings
	if len(unfit) > 0 {
		say("NO RESULTS: %s\n", strings.Join(unfit, ". "))
		missing = append(missing, fmt.Sprintf("%s gives no results: %s", g.names(), strings.Join(unfit, ". ")))
	}
	// Which rows are missing is worked out over all runs. So a run that was
	// stopped takes nothing away when another one got to its end.
	if last := g[len(g)-1]; !slices.ContainsFunc(g, func(r *run) bool { return r.ended }) {
		lacks(last.name, "the run was stopped before the end")
	}
	best, instead := g.rows()
	planned, correct := g.planned()
	var gone []string
	for _, k := range planned {
		if !slices.ContainsFunc(best, func(f found) bool { return f.ID == k.id && f.Fixed == k.rate }) {
			gone = append(gone, k.String())
		}
	}
	if len(gone) > 0 {
		lacks(g.names(), "%d of %d rows are missing: %s", len(gone), len(planned), strings.Join(gone, ", "))
	}
	unproven := map[system]bool{}
	for _, row := range best {
		say("\n%s\t%s\t%s\t", row.ID, row.Form, row.Row.Row)
		s := row.from.system(row.Form)
		kind, why := row.fate()
		wrong, failed := tests[s].wrong[row.ID], tests[s].failed()
		if wrong != "" {
			kind = must.Wrong // in this run or in any other
		}
		if kind != "" {
			missing = append(missing, fmt.Sprintf("%s %s %s: %s", row.from.name, row.key(), did[kind], cmp.Or(wrong, why)))
		}
		from := ""
		if len(g) > 1 {
			from = ", from " + row.from.name
		}
		switch {
		case kind == must.Wrong:
			say("NO RESULT: %s\n", wrong)
			continue
		case kind != "":
			say("NO RESULT: %s, so run it again%s\n", why, from)
			continue
		case len(unfit) > 0:
			say("worked, but this run gives no numbers%s\n", from)
			continue
		case len(failed) > 0 && !row.test():
			say("NO RESULT: this form gives wrong answers, see %s\n", strings.Join(failed, ", "))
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
		if row.Raised > 0 {
			why := "so that a half has at least one call"
			if row.from.head != nil && row.from.head.Length > 0 && 1/row.from.head.Length < measure.Lowest {
				why = fmt.Sprintf("to the lowest allowed rate of %g a second", measure.Lowest)
			}
			say("\t\tthe steady rate would have been %.4g a second, and was raised %s\n", row.Raised, why)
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
		calls := f.Calls[name]
		say("\t\t%s calls a round\t%d\tor more\n", name, calls)
		if name == "steady" && calls < measure.Few {
			say("\t\tthat's fewer than %d, so a slow final answer does not fail the rate by itself (for 3 or more calls), while queued starts or sustained slowness can\n", measure.Few)
		}
		for _, p := range percentileNeeds {
			need := beyond * p.share
			if calls < need {
				label := strings.TrimSuffix(p.name, " us")
				hint := ""
				if f.from.head != nil && f.from.head.Length > 0 && calls > 0 {
					hint = fmt.Sprintf(" (try -length %.0fs)", math.Ceil(f.from.head.Length*float64(need)/float64(calls)))
				}
				say("\t\t%s has no %s: %d calls a round, and it takes %d%s\n", name, label, calls, need, hint)
			}
		}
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
