// Package result keeps what was measured as JSON lines, one thing a line, and
// turns those lines into a table.
package result

import (
	"encoding/json"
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
	// Calls is the lowest number of timed calls that a half of a round had.
	Calls  map[string]int            `json:"calls,omitempty"`
	Middle map[string]measure.Spread `json:"numbers,omitempty"`
	Checks map[string]float64        `json:"checks,omitempty"`
	// Wrong says why there is no result. A row with it has no numbers.
	Wrong string `json:"wrong,omitempty"`
	// Slow says that nothing was wrong but the speed: it couldn't keep up.
	Slow bool `json:"slow,omitempty"`
	// Refused says that it was never measured, because of what -rates asked.
	Refused bool `json:"refused,omitempty"`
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

// percentiles lists the ones that a half has enough calls for.
func percentiles(half *measure.Round) map[string]float64 {
	out := map[string]float64{}
	for _, p := range []struct {
		name  string
		share int // one call in so many is slower
		value float64
	}{{"p50 us", 2, half.P50}, {"p90 us", 10, half.P90}, {"p99 us", 100, half.P99}, {"p99.9 us", 1000, half.P999}} {
		if half.Calls >= beyond*p.share {
			out[p.name] = p.value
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
	return !short && half.PerSecond < 0.95*half.Offered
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
			if half.Failed > 0 && r.Wrong == "" {
				r.Wrong = fmt.Sprintf("%d of %d calls failed, the first with: %s", half.Failed, half.Calls+int(half.Failed), half.FirstFail)
			}
			if half.Unsent > 0 && r.Wrong == "" {
				r.Wrong, r.Slow = fmt.Sprintf("it couldn't keep up: %d calls were never sent", half.Unsent), true
			}
			if behind(half) && r.Wrong == "" {
				r.Wrong, r.Slow = fmt.Sprintf("it couldn't keep up: it did %.1f calls a second of %.1f", half.PerSecond, half.Offered), true
			}
			if least, ok := calls[name]; !ok || half.Calls < least {
				calls[name] = half.Calls
			}
		}
		for name, value := range round.numbers() {
			all[name] = append(all[name], value)
		}
	}
	if r.Wrong != "" {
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
