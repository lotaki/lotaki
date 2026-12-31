package rows

import (
	"context"
	"encoding/json"
	"fmt"
	"math"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgxpool"
	"github.com/xraph/fabriq/core/query"
	"github.com/xraph/grove/crdt"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func others() []Case {
	const save, hour = "Save sensor readings in batches of 1,000, compared with TimescaleDB", "Average per hour over a month of readings"
	var out []Case
	for _, n := range []int{1, 16} {
		out = append(
			out,
			Case{ID: fmt.Sprintf("sensors/fabriq/%d", n), Row: save, Forms: Both, Clients: n, Open: sensorsThroughFabriq},
			Case{ID: fmt.Sprintf("sensors/timescaledb/%d", n), Row: save, Forms: Both, Clients: n, Open: sensorsDirect},
			Case{ID: fmt.Sprintf("hours/%d", n), Row: hour, Forms: Both, Clients: n, Open: hours},
			Case{ID: fmt.Sprintf("near/%d", n), Row: "Things within 1 km, with a filter", Forms: Both, Clients: n, Open: near},
		)
	}
	return append(out, Case{
		ID: "typing", Row: "50 people typing in one document, until everyone sees each edit", Forms: Full,
		Clients: data.Full.Typists, Most: 10_000, Open: typing,
		// Everybody types five times a second.
		Rate: func(e *Env) float64 { return 5 * float64(e.S.Typists) },
	})
}

// batch is how many readings are saved at once.
const batch = 1_000

// firstReading is when batch 0 begins: in the month after the one that is asked
// about.
func firstReading() time.Time { return time.Unix(data.FirstDue+(data.Days+1)*86400, 0) }

// readings makes batch n: ten new readings of a hundred sensors.
func readings(n int64) []query.Point {
	start := firstReading()
	out := make([]query.Point, batch)
	for i := range out {
		at := start.Add(time.Duration(n*10+int64(i%10)) * time.Second)
		out[i] = query.Point{Key: "new" + data.SensorID(i/10), At: at, Value: float64(i)}
	}
	return out
}

// counting hands out batches that no earlier round or row has saved, and checks
// at the end that every reading arrived as it was sent. ready makes a batch
// before the clock starts.
func (e *Env) counting(ready func(n int64) []query.Point, save func(points []query.Point) error) Work {
	stored, before := e.below.stored(), e.below.lastBatch()
	var next atomic.Int64
	next.Store(before)
	return Work{
		Op: clocked(
			func(*measure.Call) []query.Point { return ready(next.Add(1)) },
			func(points []query.Point) (int, error) { return len(points), save(points) },
			func([]query.Point, int) {}, // looked at together in the end
		),
		Check: func() map[string]float64 {
			all, good := e.below.between(before, next.Load())
			checkReadings(next.Load()-before, all, good, e.below.stored()-stored)
			return map[string]float64{"readings a call": batch}
		},
	}
}

// checkReadings compares what was saved with what is there. good readings have
// the right workspace, sensor, time and value. New ones at any other time than
// the batches had would be more than were saved.
func checkReadings(batches, readings, good, more int64) {
	want := batches * batch
	must.Right(readings == want && more == want, "%d readings were saved, and %d are there at their times and %d in all", want, readings, more)
	must.Right(good == want, "%d of the %d readings aren't what was saved", want-good, want)
}

func sensorsThroughFabriq(e *Env) Work {
	ctx := e.in(0)
	return e.counting(readings, func(points []query.Point) error { return e.F.Timeseries().BulkWrite(ctx, "tag_readings", points) })
}

// directPool has as many connections as fabriq has. Left alone, it would have
// one for each core.
func directPool(e *Env) (*pgxpool.Pool, error) {
	cfg := must.Get(pgxpool.ParseConfig(e.E.Owner()))
	cfg.MaxConns = int32(e.Plan.Shape.Pool)
	return pgxpool.NewWithConfig(e.Ctx, cfg)
}

// sensorsDirect uses COPY, the quickest way into TimescaleDB.
func sensorsDirect(e *Env) Work {
	pool := must.Get(directPool(e))
	w := e.counting(readings, func(points []query.Point) error {
		_, err := pool.CopyFrom(e.Ctx, pgx.Identifier{"tag_readings"}, []string{"time", "tenant_id", "tag_id", "value", "quality"},
			pgx.CopyFromSlice(len(points), func(i int) ([]any, error) {
				return []any{points[i].At, data.Tenant(0), points[i].Key, points[i].Value, 0}, nil
			}))
		return err
	})
	w.Close = pool.Close
	return w
}

// Hour is the average of an hour.
type Hour struct {
	Hour    time.Time `grove:"hour" json:"hour"`
	Average float64   `grove:"average" json:"average"`
}

// hours is plain SQL for TimescaleDB, sent through fabriq, whose own grouping
// by time isn't built.
func hours(e *Env) Work {
	const sql = `SELECT time_bucket('1 hour', time) AS hour, avg(value) AS average FROM tag_readings
		WHERE tenant_id = $1 AND tag_id = $2 AND time >= $3 AND time < $4 GROUP BY 1 ORDER BY 1`
	from := time.Unix(data.FirstDue, 0)
	to, ctx := from.AddDate(0, 0, data.Days), e.in(0)
	want := make([][]float64, e.S.Sensors)
	for sensor := range want {
		want[sensor] = averages(e.S, sensor)
	}
	sensor := func(n int64) int { return int(n % int64(e.S.Sensors)) }
	return Work{Op: timed(func(n int64) (got []*Hour, err error) {
		err = e.F.Relational().Query(ctx, &got, sql, data.Tenant(0), data.SensorID(sensor(n)), from, to)
		return got, err
	}, func(n int64, got []*Hour) { checkHours(got, want[sensor(n)], from) })}
}

// averages works out the average of every hour of a sensor.
func averages(s data.Size, sensor int) []float64 {
	out := make([]float64, data.Days*24)
	perHour := 3600 / s.Every
	for r := range s.ReadingsPerSensor() {
		_, value := s.Reading(sensor, r)
		out[r/perHour] += value / float64(perHour)
	}
	return out
}

func checkHours(got []*Hour, want []float64, from time.Time) {
	must.Right(len(got) == len(want), "there are %d hours", len(got))
	for i, h := range got {
		at := from.Add(time.Duration(i) * time.Hour)
		must.Right(h.Hour.Equal(at) && math.Abs(h.Average-want[i]) < 1e-6, "the average at %v is %f, and it should be %f at %v", h.Hour, h.Average, want[i], at)
	}
}

func near(e *Env) Work {
	ctx := e.in(0)
	return Work{Op: timed(func(n int64) (got []query.SpatialMatch, err error) {
		q := each(e.Q.Points, n)
		err = e.F.Spatial().Within(ctx, query.SpatialQuery{
			Entity: "card", Center: query.Geometry{WKT: fmt.Sprintf("POINT(%f %f)", q.X, q.Y), SRID: stack.Planar},
			RadiusM: data.Radius, K: data.Page, Filter: map[string]string{"kind": q.Kind},
		}, &got)
		return got, err
	}, func(n int64, got []query.SpatialMatch) { checkNear(e.S, got, each(e.Q.Points, n)) })}
}

// checkNear wants the right things, the closest first, with the right
// distances.
func checkNear(s data.Size, got []query.SpatialMatch, q data.Place) {
	ids := make([]string, len(got))
	for i, m := range got {
		ids[i] = m.ID
	}
	must.Right(slices.Equal(ids, q.Want), "%d things are near and %d should be: %v", len(ids), len(q.Want), ids)
	for _, m := range got {
		card := s.Card(numberOf(m.ID))
		far := math.Hypot(card.X-q.X, card.Y-q.Y)
		must.Right(math.Abs(m.DistanceM-far) < 1e-3, "%s is %f m away, and not %f", m.ID, far, m.DistanceM)
	}
}

// edits keeps track of who still has to see which edit.
type edits struct {
	mu   sync.Mutex
	sent map[string]*edit
}

// spoil says to everybody who waits that a reader got something unreadable.
func (s *edits) spoil(reader int, err error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for id, e := range s.sent {
		e.wrong = fmt.Sprintf("reader %d got nonsense: %v", reader, err)
		close(e.done)
		delete(s.sent, id)
	}
}

// edit is one letter that somebody typed.
type edit struct {
	content string
	left    map[int]bool  // the readers who don't have it yet
	done    chan struct{} // closed when all have it
	wrong   string        // what somebody got instead
}

func (s *edits) add(id, content string, readers int) *edit {
	e := &edit{content: content, left: map[int]bool{}, done: make(chan struct{})}
	for r := range readers {
		e.left[r] = true
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	s.sent[id] = e
	return e
}

// seen notes that a reader has an edit. fabriq may send one twice, and that
// doesn't stand in for somebody else.
func (s *edits) seen(reader int, id, content string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	e, ok := s.sent[id]
	if !ok || !e.left[reader] {
		return
	}
	if content != e.content {
		e.wrong = fmt.Sprintf("reader %d got %q", reader, content)
	}
	if delete(e.left, reader); len(e.left) == 0 {
		close(e.done)
		delete(s.sent, id)
	}
}

// typed is an edit on its way.
type typed struct {
	update []byte
	*edit
}

// check wants everybody to have got what was typed.
func (e *edit) check() { must.Right(e.wrong == "", "%q was typed, and %s", e.content, e.wrong) }

// letter is what a change puts into the text of a page.
func letter(c crdt.ChangeRecord) string {
	if c.TextOp == nil {
		return ""
	}
	return c.Table + "/" + c.PK + "/" + c.Field + ": " + c.TextOp.Content
}

// typingLimit is the duration of each of the two wait windows for an edit,
// keeping the total wait within measure.Limit so tally.stuck() cannot preempt lost.
var typingLimit = measure.Limit / 2

// typing has everybody type into one page. An edit is done when all of them,
// the writer included, have been told about it.
func typing(e *Env) Work {
	page := fmt.Sprintf("page/typing%d", time.Now().UnixNano())
	ctx, stop := context.WithCancel(e.in(0))
	people := e.S.Typists
	waiting := &edits{sent: map[string]*edit{}}
	var readers sync.WaitGroup
	for reader := range people {
		updates := must.Get(e.updates(ctx, page))
		readers.Go(func() {
			for u := range updates {
				var changes []crdt.ChangeRecord
				if err := json.Unmarshal(u.Payload, &changes); err != nil {
					waiting.spoil(reader, err)
				}
				for _, c := range changes {
					waiting.seen(reader, c.NodeID+fmt.Sprint(c.HLC.Timestamp), letter(c))
				}
			}
		})
	}
	// Each person has a copy of what they typed, and types on at its end.
	type person struct {
		mu    sync.Mutex
		text  *crdt.TextState
		clock int64
		end   crdt.TextRef // their last letter
	}
	all := make([]person, people)
	for i := range all {
		all[i].text = crdt.NewTextState()
	}
	var count atomic.Int64
	op := clocked(func(c *measure.Call) typed {
		me := &all[c.Worker%people]
		me.clock++
		name := fmt.Sprintf("p%03d-", c.Worker%people)
		now := crdt.HLC{Timestamp: me.clock, NodeID: name}
		op := must.Get(me.text.Insert(me.end, string(alphabet[(me.clock-1)%26]), name, now))
		me.end = crdt.TextRef{Origin: op.Origin, Offset: me.text.Len() - 1}
		change := crdt.ChangeRecord{
			Table: "pages", PK: strings.TrimPrefix(page, "page/"), Field: "body", CRDTType: crdt.TypeText,
			HLC: now, NodeID: name, TextOp: op,
		}
		update := must.Get(json.Marshal([]crdt.ChangeRecord{change}))
		return typed{update, waiting.add(name+fmt.Sprint(me.clock), letter(change), people)}
	}, func(it typed) (*edit, error) {
		must.Do(e.F.Document().ApplyUpdate(ctx, page, it.update))
		awaitChange(ctx, typingLimit, e.checkEngine, func(limit time.Duration) bool {
			select {
			case <-it.done:
				return true
			default:
				select {
				case <-it.done:
					return true
				case <-time.After(limit):
					return false
				}
			}
		})
		return it.edit, nil
	}, func(_ typed, mine *edit) {
		mine.check()
		count.Add(1)
	})
	return Work{
		Op: func(c *measure.Call) { // nobody types two letters at once
			me := &all[c.Worker%people]
			me.mu.Lock()
			defer me.mu.Unlock()
			op(c)
		},
		Check: func() map[string]float64 {
			state := must.Get(e.F.Document().Snapshot(ctx, page))
			var now struct{ Body string }
			must.Do(json.Unmarshal(state.Snapshot, &now))
			checkPage(now.Body, int(count.Load()), people)
			return map[string]float64{"edits": float64(count.Load())}
		},
		Close: func() { stop(); readers.Wait() },
	}
}

const alphabet = "abcdefghijklmnopqrstuvwxyz"

// checkPage wants a page to have every letter, and each person's letters in one
// piece and in order. Everybody types the alphabet, over and over. So a letter
// comes after the one before it in the alphabet, or it's an a and somebody's
// first one.
func checkPage(page string, edits, people int) {
	must.Right(len(page) == edits, "%d letters were typed, and the page has %d", edits, len(page))
	pieces, last := 0, -1
	for i := range len(page) {
		now := strings.IndexByte(alphabet, page[i])
		if last < 0 || now != (last+1)%len(alphabet) {
			pieces++
			must.Right(now == 0, "letter %d of the page is out of order: %.60s", i, page[max(0, i-30):])
		}
		last = now
	}
	must.Right(pieces <= people, "%d people typed, and the page has %d pieces", people, pieces)
}
