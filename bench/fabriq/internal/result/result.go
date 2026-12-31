// Package result keeps what was measured as JSON lines, one thing a line, and
// turns those lines into a table.
package result

import (
	"cmp"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"slices"
	"strings"
	"time"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// Line is one line of a file with results. Exactly one of the pointers is set.
type Line struct {
	Run   string    `json:"run"` // the same for every line of one run
	At    time.Time `json:"at"`
	Head  *Head     `json:"head,omitempty"`
	Round *Round    `json:"round,omitempty"`
	Row   *Row      `json:"row,omitempty"`
	End   *End      `json:"end,omitempty"`

	// gone is a field that every line of this sort has, and this one hadn't when
	// it was read.
	gone string
}

// Head says what was measured, on what, and how.
type Head struct {
	Try       bool                      `json:"try"` // a try-out: never a result
	Where     string                    `json:"where"`
	Size      data.Size                 `json:"size"`
	Shape     stack.Shape               `json:"shape"`
	Rounds    int                       `json:"rounds"`
	Length    float64                   `json:"round_seconds"`
	WarmUp    float64                   `json:"warm_up_seconds"`
	Share     float64                   `json:"steady_share"`
	Rates     map[string]float64        `json:"fixed_rates,omitempty"` // from -rates, by row
	MaxLoad   float64                   `json:"max_load"`
	MaxOthers float64                   `json:"max_others_cores"`
	Load      float64                   `json:"load"`
	Others    Noise                     `json:"others"`  // with nothing being measured
	Timer     measure.Round             `json:"timer"`   // calls that do nothing, at the same time
	Planned   []string                  `json:"planned"` // the rows of this run
	Correct   []string                  `json:"correct"` // the tests of correctness that this form has
	Machine   machine.Info              `json:"machine"`
	Fabriq    machine.Fabriq            `json:"fabriq"`
	Modules   map[string]string         `json:"modules"`
	Versions  map[string]string         `json:"versions"`
	Settings  map[string]string         `json:"postgres_settings"`
	Images    map[string][]string       `json:"container_settings"`
	RoundTrip map[string]map[string]any `json:"round_trip_us"`
	Flush     []string                  `json:"disk_flush"`
	Disk      map[string]int64          `json:"disk_bytes"`
	Memory    map[string]int64          `json:"memory_bytes"`
}

// mostOthers is how many cores others may use in a round that counts.
const mostOthers = 3.0

// shortest is the least time for a half of a round, and for the warm-up.
const shortest = 10.0

// Unfit lists why a run like this can't give results.
func (h Head) Unfit() []string {
	var out []string
	add := func(unfit bool, format string, args ...any) {
		if unfit {
			out = append(out, fmt.Sprintf(format, args...))
		}
	}
	add(h.Try, "it's a try-out")
	add(h.Size.Name != data.Full.Name, "a result needs the full size, and this is %s", h.Size.Name)
	add(h.Rounds < 5, "a result needs five rounds or more, and this has %d", h.Rounds)
	add(h.Length < shortest, "a result needs halves of 10 seconds or more, and these take %g", h.Length)
	add(h.WarmUp < shortest, "a result needs a warm-up of 10 seconds or more, and this takes %g", h.WarmUp)
	add(h.MaxOthers > mostOthers, "in a result others may use %g cores at most, and here the limit was %g", mostOthers, h.MaxOthers)
	add(h.Where != "inside", "a result needs fabriq in a container, and this ran on the %s", h.Where)
	add(!h.Fabriq.Released, "a result needs a released version of fabriq, and this was built from %s", h.Fabriq.Source())
	return out
}

// Noise is how many cores other programs used while something was measured.
type Noise struct {
	Average float64 `json:"average_cores"`
	Highest float64 `json:"highest_second_cores"`
	Noisy   bool    `json:"noisy"` // too many
}

// Round is one round of a row.
type Round struct {
	ID      string             `json:"id"`
	Form    string             `json:"form"`
	N       int                `json:"n"`
	Before  float64            `json:"load_before"`
	After   float64            `json:"load_after"`
	Noise   map[string]Noise   `json:"noise"`                // for each half on its own
	Others  float64            `json:"others_cores"`         // the worst average of them
	Highest float64            `json:"others_highest_cores"` // and the worst second
	Noisy   bool               `json:"noisy"`                // others used too many
	Closed  *measure.Round     `json:"closed,omitempty"`
	Steady  *measure.Round     `json:"steady,omitempty"`
	Once    map[string]float64 `json:"once,omitempty"`
	Memory  map[string]int64   `json:"memory_bytes"`
	// Read is what an engine read from the disk in each half, for the rows whose
	// data may or may not fit into its memory.
	Read map[string]int64 `json:"read_bytes,omitempty"`
}

// End is the last line of a run that got to the end. A file without it is from
// a run that was stopped.
type End struct {
	Rows int `json:"rows"`
}

// Row is what all rounds of a row come to.
type Row struct {
	ID      string `json:"id"`
	Row     string `json:"row"` // what the plan calls it
	Form    string `json:"form"`
	Try     bool   `json:"try"`
	Rounds  int    `json:"rounds"`
	WarmUp  Noise  `json:"warm_up_noise"` // the steady half gets its rate from the warm-up
	Noisy   int    `json:"noisy_rounds"`
	Clients int    `json:"clients"`
	// Fixed is the steady rate that -rates gave, if it gave one.
	Fixed float64 `json:"fixed_rate,omitempty"`
	// Lowered is the steady rate that the row would have had, if its calls
	// hadn't been gone too soon at that rate.
	Lowered float64 `json:"rate_lowered_from,omitempty"`
	// Raised is the steady rate that the row would have had, if it hadn't been
	// raised so that a half has at least one call.
	Raised float64 `json:"rate_raised_from,omitempty"`
	// Calls is the lowest number of timed calls that a half of a round had.
	Calls  map[string]int            `json:"calls,omitempty"`
	Middle map[string]measure.Spread `json:"numbers,omitempty"`
	Checks map[string]float64        `json:"checks,omitempty"`
	// Lost is how often somebody waited for a change that never arrived. It's
	// kept beside the kind, because it has to be said even when the row is run
	// again and is good.
	Lost int64 `json:"lost_changes,omitempty"`
	// Kind is what sort of failure a row had, if it had one. It's given where
	// the failure happens, and nothing else decides what the row is worth.
	Kind must.Kind `json:"failure,omitempty"`
	// Wrong says why there is no result. A row with it has no numbers.
	Wrong string `json:"wrong,omitempty"`
}

// Fail notes a failure. The worst one counts, and the first of those.
func (r *Row) Fail(kind must.Kind, format string, args ...any) {
	if kind.Worse(r.Kind) {
		r.Kind, r.Wrong = kind, fmt.Sprintf(format, args...)
	}
}

// Closed adds what went wrong when the row was closed. That never takes the
// place of what failed before.
func (r Row) Closed(err error) Row {
	switch {
	case err == nil:
	case r.Kind != "":
		r.Wrong = must.Also(errors.New(r.Wrong), err).Error()
	default:
		r.Kind, r.Wrong, r.Calls, r.Middle = must.Of(err), err.Error(), nil, nil
	}
	return r
}

// halves lists the timed halves of a round.
func (r Round) halves() map[string]*measure.Round {
	out := map[string]*measure.Round{"closed": r.Closed, "steady": r.Steady}
	maps.DeleteFunc(out, func(_ string, half *measure.Round) bool { return half == nil })
	return out
}

// Failed is how many calls of the round failed.
func (r Round) Failed() (n int64) {
	for _, half := range r.halves() {
		n += half.Failed
	}
	return n
}

// beyond is how many calls have to be slower than a percentile. With fewer it
// says more about those calls than about the system.
const beyond = 10

// percentileNeeds lists each percentile reported and the fraction denominator
// (1 in share calls is slower) used to check whether a half has enough calls.
var percentileNeeds = []struct {
	name  string
	share int
}{{"p50 us", 2}, {"p90 us", 10}, {"p99 us", 100}, {"p99.9 us", 1000}}

// percentiles lists the ones that a half has enough calls for.
func percentiles(half *measure.Round) map[string]float64 {
	out := map[string]float64{}
	for _, p := range percentileNeeds {
		var value float64
		switch p.name {
		case "p50 us":
			value = half.P50
		case "p90 us":
			value = half.P90
		case "p99 us":
			value = half.P99
		case "p99.9 us":
			value = half.P999
		}
		if half.Calls >= beyond*p.share {
			out[p.name] = value
		}
	}
	return out
}

// numbers lists what one round measured.
func (r Round) numbers() map[string]float64 {
	out := map[string]float64{}
	maps.Copy(out, r.Once)
	for name, half := range r.halves() {
		out[name+" per second"] = half.PerSecond
		for p, value := range percentiles(half) {
			out[name+" "+p] = value
		}
		if bytes, known := r.Read[name]; known && half.Calls > 0 {
			out[name+" MB read from disk a call"] = float64(bytes) / (1 << 20) / float64(half.Calls)
		}
	}
	for name, bytes := range r.Memory {
		out["memory "+name+" bytes"] = float64(bytes)
	}
	return out
}

// behind says whether a steady half did less than 95% of the calls a second that
// it was sent. Halves that are too short to count aren't held to that, because
// one short stop of a busy machine is more than 5% of them.
func behind(half *measure.Round) bool {
	short := half.Planned > 0 && half.Planned < measure.Real.Seconds()
	return !short && half.PerSecond < measure.Enough*half.Offered
}

// judge notes what was wrong with a half.
func (r *Row) judge(half *measure.Round) {
	if half.Failed > 0 {
		r.Fail(cmp.Or(half.Kind, must.Broke), "%d of %d calls failed, the first with: %s", half.Failed, half.Calls+int(half.Failed), half.FirstFail)
	}
	if half.Unsent > 0 {
		r.Fail(must.Slow, "it couldn't keep up: %d calls were never sent", half.Unsent)
	}
	if behind(half) {
		r.Fail(must.Slow, "it couldn't keep up: it did %.1f calls a second of %.1f", half.PerSecond, half.Offered)
	}
}

// Sum fills in the numbers of a row from its rounds. One failed or wrong
// answer is enough to leave a row without numbers.
func (r Row) Sum(rounds []Round) Row {
	all := map[string][]float64{}
	calls := map[string]int{}
	for _, round := range rounds {
		r.Rounds++
		if round.Noisy {
			r.Noisy++
		}
		for _, name := range slices.Sorted(maps.Keys(round.halves())) {
			half := round.halves()[name]
			r.Lost += half.Lost
			r.judge(half)
			if least, ok := calls[name]; !ok || half.Calls < least {
				calls[name] = half.Calls
			}
		}
		for name, value := range round.numbers() {
			all[name] = append(all[name], value)
		}
	}
	if r.Kind != "" {
		return r
	}
	r.Calls, r.Middle = calls, map[string]measure.Spread{}
	for name, values := range all {
		if len(values) == len(rounds) { // a percentile that some rounds don't have is no percentile
			r.Middle[name] = measure.Of(values)
		}
	}
	return r
}

// test says whether a row is a test of correctness.
func (r Row) test() bool { return IsTest(r.ID) }

// IsTest says whether a row with this name is a test of correctness.
func IsTest(id string) bool { return strings.HasPrefix(id, "correct/") }

// lacks says what a line would need before anything can be made of it, or gives
// nil. A line can be good JSON and still have lost what matters.
func (l Line) lacks() error {
	things := 0
	for _, there := range []bool{l.Head != nil, l.Round != nil, l.Row != nil, l.End != nil} {
		if there {
			things++
		}
	}
	what := ""
	switch {
	case l.Run == "":
		what = "the name of its run"
	case l.At.IsZero():
		what = "its time"
	case things != 1:
		what = "one thing in it, a head, a round, a row or an end"
	case l.Head != nil: // what it lacks counts against the whole run, see unfit
	case l.Round != nil:
		what = l.Round.lacks()
	case l.Row != nil:
		// A failure counts with whatever is left of it. Only a result has to be whole.
		if what = l.Row.lacks(); what == "" && l.Row.Kind == "" && l.Row.Wrong == "" {
			what = l.gone
		}
	case l.End.Rows < 1:
		what = "the number of rows"
	}
	if what == "" {
		return nil
	}
	return fmt.Errorf("it has no sign of %s", what)
}

func (r Round) lacks() string {
	switch {
	case r.ID == "" || r.Form == "":
		return "which row and which form it's about"
	case len(r.halves()) == 0 && r.Once == nil && r.Memory == nil:
		return "anything that was measured"
	}
	return ""
}

func (r Row) lacks() string {
	switch {
	case r.ID == "" || r.Form == "":
		return "which row and which form it's about"
	case r.Kind != "" && !r.Kind.Known():
		return fmt.Sprintf("a kind of failure that this program knows, only %q", r.Kind)
	case r.Kind != "" || r.Wrong != "": // it's no result, so it needs no numbers
		return ""
	case r.Rounds < 1:
		return "a round"
	case len(r.Middle) == 0:
		return "a number"
	}
	for name, s := range r.Middle {
		if !(s.Low <= s.Middle && s.Middle <= s.High) {
			return fmt.Sprintf("a middle for %q that lies between the lowest and the highest", name)
		}
	}
	for _, half := range []string{"closed", "steady"} {
		_, calls := r.Calls[half]
		_, rate := r.Middle[half+" per second"]
		if len(r.Calls) > 0 && !calls || calls != rate {
			return "the " + half + " half"
		}
	}
	return ""
}

// File writes lines.
type File struct {
	Run string
	enc *json.Encoder
}

// NewFile starts a file of results.
func NewFile(w io.Writer, run string) *File { return &File{Run: run, enc: json.NewEncoder(w)} }

// Put adds a line.
func (f *File) Put(l Line) {
	l.Run, l.At = f.Run, time.Now().UTC()
	must.Do(f.enc.Encode(l))
}
