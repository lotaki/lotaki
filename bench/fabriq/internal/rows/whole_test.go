package rows

import (
	"bytes"
	"cmp"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"math"
	"slices"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/xraph/fabriq/core/livequery"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/machine"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/result"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// named gives a row by its name.
func named(t *testing.T, id string) Case {
	t.Helper()
	for _, c := range All() {
		if c.ID == id {
			return c
		}
	}
	t.Fatalf("there is no row %q", id)
	return Case{}
}

// finish runs a row again when it couldn't keep up. A machine that is busy with
// other things may do that to any row, and it isn't what these tests are about.
// A change that never arrives isn't tried again.
func finish(e *Env, c Case) (row result.Row, rounds []result.Round) {
	for range 20 {
		if row, rounds = run(e, c); !strings.Contains(row.Wrong, "it couldn't keep up: ") {
			break
		}
	}
	return row, rounds
}

// Every row here runs as a whole against a fabriq that does its work, and then
// against ones that make a single mistake each. A mistake mustn't get a number.
func TestAMistakeLeavesTheRowWithoutANumber(t *testing.T) {
	column := func(name string, value any) func(*world) {
		return func(w *world) {
			w.write = func(_ string, row map[string]any) {
				if _, ok := row[name]; ok {
					row[name] = value
				}
			}
		}
	}
	other := func(change func(*livequery.LiveDelta)) func(*world) { return func(w *world) { w.delta = change } }
	oneView := func(which int) func(*world) { // the one that opens as number which
		return func(w *world) {
			n := 0
			w.snapshot = func(r []livequery.Row) []livequery.Row {
				if n++; n == which {
					return r[1:]
				}
				return r
			}
		}
	}
	row := func(change func(map[string]any)) func(*world) {
		return other(func(d *livequery.LiveDelta) {
			var c map[string]any
			must.Do(json.Unmarshal(d.Row, &c))
			change(c)
			d.Row = must.Get(json.Marshal(c))
		})
	}
	point := func(change func(*query.Point)) func(*world) {
		return func(w *world) {
			w.save = func(p []query.Point) []query.Point { change(&p[500]); return p }
		}
	}
	for id, mistakes := range map[string]map[string]func(*world){
		"move/1": {
			"the lane stays": column("lane", "todo"), "the place stays": column("position", int64(1)),
			"the person changes too": column("assignee", "m0000"), "the site changes too": column("site", "x"), "the date changes too": column("due", int64(1)),
		},
		"move/64": {"the lane stays": column("lane", "todo")},
		"behind": {
			"the lane stays": column("lane", "todo"),
			"some writes fail": func(w *world) {
				n := 0
				w.broken = func() error {
					if n++; n%100 == 0 {
						return errBroken
					}
					return nil
				}
			},
		},
		"seen": {
			"the lane is another": column("lane", "nowhere"), "the place is another": column("position", int64(1)), "the person is another": column("assignee", "x"),
			"the date is another":       column("due", int64(1)),
			"search gives an old title": func(w *world) { w.read = func(c *stack.Card) { c.Title = "old" } },
			"search gives another card": func(w *world) { w.read = func(c *stack.Card) { c.ID = data.CardID(5) } },
			"the graph has no edge":     func(w *world) { w.waiting = func([]string) []string { return nil } },
			"the vector isn't found":    func(w *world) { w.similar = func(query.VectorQuery) []query.VectorMatch { return nil } },
		},
		"write/1": {
			"another card": column("card", data.CardID(1)), "another author": column("author", data.MemberID(0, 1)), "another time": column("at", int64(5)),
			"another text": func(w *world) {
				w.write = func(_ string, row map[string]any) {
					if body, ok := row["body"].(string); ok && row["author"] != nil {
						row["body"] = "x" + body
					}
				}
			},
			"another workspace": column("tenant_id", data.Tenant(3)),
		},
		"write/spread/64": {"another author": column("author", data.MemberID(0, 1)), "one workspace": column("tenant_id", data.Tenant(0))},
		"live/delay": {
			"the old title":   row(func(c map[string]any) { c["title"] = "old" }),
			"another person":  row(func(c map[string]any) { c["assignee"] = "x" }),
			"another version": other(func(d *livequery.LiveDelta) { d.Version++ }),
			"the table keeps something else": func(w *world) {
				was := ""
				w.write = func(_ string, row map[string]any) {
					if title := row["title"].(string); strings.HasPrefix(title, "live") {
						was, row["title"] = title, "lost"
					}
				}
				w.delta = func(d *livequery.LiveDelta) { d.Row = bytes.Replace(d.Row, []byte("lost"), []byte(was), 1) }
			},
			"the text changes too": func(w *world) {
				w.write = func(_ string, row map[string]any) { row["body"] = "x" }
			},
		},
		"sensors/fabriq/1": {
			"a wrong value": point(func(p *query.Point) { p.Value++ }), "a wrong sensor": point(func(p *query.Point) { p.Key = "news0000" }),
			"a wrong time": point(func(p *query.Point) { p.At = p.At.Add(time.Second) }), "a time far away": point(func(p *query.Point) { p.At = p.At.AddDate(5, 0, 0) }),
			"a lost one": func(w *world) { w.save = func(p []query.Point) []query.Point { return p[1:] } },
			"one twice":  func(w *world) { w.save = func(p []query.Point) []query.Point { return append(p[1:], p[1]) } },
		},
		"typing": {
			"one gets another letter": func(w *world) {
				w.letter = func(reader int, b []byte) [][]byte {
					if reader == 3 {
						return [][]byte{retype(b, "y")}
					}
					return [][]byte{b}
				}
			},
			"one gets it twice and another never": func(w *world) {
				w.letter = func(reader int, b []byte) [][]byte {
					return [][]byte{b, b, b}[:map[int]int{3: 2, 4: 0}[reader]+map[bool]int{true: 1}[reader != 3 && reader != 4]]
				}
			},
			"one gets nonsense": func(w *world) {
				w.letter = func(reader int, b []byte) [][]byte {
					if reader == 3 {
						return [][]byte{[]byte("{")}
					}
					return [][]byte{b}
				}
			},
		},
		"live/clients": {
			"a view of another board": func(w *world) {
				w.snapshot = func(r []livequery.Row) []livequery.Row {
					r[0].Raw = must.Get(json.Marshal(stored(w.e.S.Card(900))))
					return r
				}
			},
			"a view in another order": func(w *world) { w.snapshot = func(r []livequery.Row) []livequery.Row { slices.Reverse(r); return r } },
			// Two lies each, since the views open in any order. A check that looks at
			// only one of them can notice one lie at most.
			"the first view is wrong":          oneView(1),
			"the second view is wrong":         oneView(2),
			"the first one never hears of it":  func(w *world) { w.deaf = func(view int) bool { return view == 0 } },
			"the second one never hears of it": func(w *world) { w.deaf = func(view int) bool { return view == 1 } },
			"nobody can look":                  func(w *world) { w.opening = errBroken },
			"an empty view":                    func(w *world) { w.snapshot = func([]livequery.Row) []livequery.Row { return nil } },
			"another person":                   row(func(c map[string]any) { c["assignee"] = "x" }),
		},
		"list/1": {
			"a wrong name": func(w *world) { w.member = func(m *stack.Member) { m.Name = "x" } },
			"a wrong mail": func(w *world) { w.member = func(m *stack.Member) { m.Email = "x" } },
			"a wrong card": func(w *world) { w.read = func(c *stack.Card) { c.Body = "x" } },
		},
		"get/plain/1": {
			"a wrong card": func(w *world) { w.read = func(c *stack.Card) { c.Body = "x" } }, "another card": func(w *world) { w.read = func(c *stack.Card) { *c = *card(data.CardID(5)) } },
		},
	} {
		mistakes["none"] = func(*world) {}
		// What never arrives isn't an answer, and neither is an error.
		kinds := map[string]must.Kind{
			"none": "", "the first one never hears of it": must.Lost, "the second one never hears of it": must.Lost, "nobody can look": must.Broke, "some writes fail": must.Broke,
			"one gets it twice and another never": must.Lost,
		}
		for name, spoil := range mistakes {
			t.Run(id+"/"+name, func(t *testing.T) {
				old, oldPatience := typingLimit, patience
				defer func() { typingLimit, patience = old, oldPatience }()
				if name != "none" {
					typingLimit, patience = 300*time.Millisecond, 2*time.Second
				}
				e, w := play(t)
				spoil(w)
				got, rounds := finish(e, named(t, id))
				kind, special := kinds[name]
				if !special {
					kind = must.Wrong // for good
				}
				if got.Kind != kind || (got.Wrong == "") != (name == "none") || (got.Middle != nil) != (name == "none") {
					t.Errorf("%q and not %q: %q, numbers: %v, after %d rounds", got.Kind, kind, got.Wrong, got.Middle, len(rounds))
				}
				if strings.Contains(got.Wrong, "nil pointer") || strings.Contains(got.Wrong, "couldn't keep up") {
					t.Errorf("it stopped for another reason: %s", got.Wrong)
				}
			})
		}
	}
}

// With -keep, a row finds the cards where the last run left them. It has to go
// on behind them, or it would put some at a place that is taken, or was theirs.
func TestARowGoesOnWhereTheLastRunEnded(t *testing.T) {
	for _, id := range []string{"move/1", "seen"} {
		e, w := play(t)
		for range 2 {
			before := w.highest()
			lowest, taken := int64(math.MaxInt64), map[int64]string{}
			w.write = func(card string, row map[string]any) {
				if numberOf(card) == e.S.Cards()-1 {
					return // caughtUp writes that one, and leaves it where it is
				}
				place := as[stack.Card](row).Position
				if other, ok := taken[place]; ok {
					t.Errorf("%s: %s and %s both go to %d", id, other, card, place)
				}
				lowest, taken[place] = min(lowest, place), card
			}
			if row, _ := finish(e, named(t, id)); row.Wrong != "" || lowest <= before || len(taken) < 2 {
				t.Errorf("%s: %q, and a card went to %d, where %d was taken before", id, row.Wrong, lowest, before)
			}
		}
	}
}

// A card that is already where it's put didn't move, whatever the row thinks.
// What it was before has to come from the table for that to be noticed.
func TestACardThatIsAlreadyThere(t *testing.T) {
	e, w := play(t)
	card := *stored(e.othersCard(3))
	w.top = card.Position - 4 // so the fourth call puts it where it is
	if row, _ := finish(e, named(t, "move/1")); !strings.Contains(row.Wrong, "the card didn't change place") {
		t.Errorf("%s stays at %d, and the row says %q", card.ID, card.Position, row.Wrong)
	}
}

// What a row waits for is in its time, and what comes before and after isn't.
// Everything here takes 200 ms, and the rest of a call a small part of that.
func TestWhatIsInTheTime(t *testing.T) {
	const long = 200 * time.Millisecond
	behind := func(what string) func(*world) { return func(w *world) { w.lag[what] = long } }
	slow := func(w *world) { w.slow = long }
	for name, c := range map[string]struct {
		id   string
		slow func(*world)
		in   bool
	}{
		"the graph is not part of seen":     {"seen", behind("graph"), false},
		"search is part of seen":            {"seen", behind("search"), true},
		"looking is not part of seen":       {"seen", slow, false},
		"the change is part of live":        {"live/delay", behind("live"), true},
		"the last reader is part of typing": {"typing", behind("reader"), true},
		"reading is all of get":             {"get/plain/1", slow, true},
		"saving is all of sensors":          {"sensors/fabriq/1", slow, true},
		"the projections aren't in a move":  {"move/1", behind("search"), false},
		"and not in a write":                {"write/1", behind("graph"), false},
	} {
		e, w := play(t)
		e.Plan.Rates = map[string]float64{c.id: 1}
		c.slow(w)
		row, rounds := finish(e, named(t, c.id))
		if len(rounds) != 1 || rounds[0].Steady == nil {
			t.Errorf("%s: %q", name, row.Wrong)
			continue
		}
		for _, half := range []*measure.Round{rounds[0].Closed, rounds[0].Steady} {
			// The middle, since one call may be slow on a busy machine.
			if in := half.P50 >= float64(long.Microseconds()); in != c.in {
				t.Errorf("%s: a %s call takes %.0f us", name, half.Mode, half.P50)
			}
		}
	}
}

func TestOnlyTheAskingIsClocked(t *testing.T) {
	e := still(t, nobodyElse)
	nap := func() { time.Sleep(300 * time.Millisecond) }
	_, rounds := run(e, Case{ID: "x", Most: 1, Open: func(*Env) Work {
		return Work{Op: clocked(func(*measure.Call) int { nap(); return 1 }, func(int) (int, error) {
			time.Sleep(20 * time.Millisecond)
			return 1, nil
		}, func(int, int) { nap() })}
	}})
	if got := rounds[0].Closed.P50; got < 20_000 || got > 250_000 {
		t.Errorf("a call takes %.0f us, and asking takes 20,000", got)
	}

	// A batch of readings takes a while to make, and that's not saving it.
	e, _ = play(t)
	row, rounds := finish(e, Case{ID: "x", Most: 1, Open: func(e *Env) Work {
		return e.counting(func(n int64) []query.Point { nap(); return readings(n) }, func(points []query.Point) error {
			return e.F.Timeseries().BulkWrite(e.in(0), "tag_readings", points)
		})
	}})
	if row.Wrong != "" || rounds[0].Closed.P50 > 250_000 {
		t.Errorf("%q, and saving a batch takes %.0f us", row.Wrong, rounds[0].Closed.P50)
	}
}

// closest compares a question with every card of a site, the slow way.
func closest(e *Env, question int, site string) []query.VectorMatch {
	var out []query.VectorMatch
	vector := e.V.Question(question)
	for n := range e.S.BigCards() {
		if c := e.S.Card(n); c.Site == site {
			out = append(out, query.VectorMatch{ID: c.ID, Score: data.Dot(vector, e.V.Of(n))})
		}
	}
	slices.SortFunc(out, func(a, b query.VectorMatch) int { return cmp.Compare(b.Score, a.Score) })
	return out
}

// An engine may be good while the setting is chosen and worse when it's timed,
// so every timed answer is judged, and each by itself.
func TestVectorAnswersAreJudgedOneByOne(t *testing.T) {
	base := small()
	questions := base.judge().questions
	all := make([][]query.VectorMatch, len(questions))
	for q := range all {
		all[q] = closest(base, q, base.Q.Vectors[q].Site)
		if !slices.Equal(matched(all[q][:data.Nearest]), base.Q.Vectors[q].Want) {
			t.Fatalf("question %d has other answers here", q)
		}
	}
	asked := func(vector []float32) int {
		return slices.IndexFunc(questions, func(q []float32) bool { return slices.Equal(q, vector) })
	}
	elsewhere := func(q int) query.VectorMatch {
		for n := 0; ; n++ {
			if c := base.S.Card(n); c.Site != base.Q.Vectors[q].Site {
				return query.VectorMatch{ID: c.ID, Score: data.Dot(base.V.Question(q), base.V.Of(n))}
			}
		}
	}
	type answer = func(q int, right []query.VectorMatch) []query.VectorMatch
	last := func(change func(q int, m query.VectorMatch) query.VectorMatch) answer {
		return func(q int, r []query.VectorMatch) []query.VectorMatch {
			r[9] = change(q, r[9])
			return r[:10]
		}
	}
	for name, c := range map[string]struct {
		answer  answer
		tuned   string // what the row says, or "" when it has a result
		shipped string
	}{
		"right": {answer: func(_ int, r []query.VectorMatch) []query.VectorMatch { return r[:10] }},
		"two of ten are missed": {
			func(_ int, r []query.VectorMatch) []query.VectorMatch { return r[2:12] }, "only 80.0% of the right cards", "",
		},
		"one question is always short": {func(q int, r []query.VectorMatch) []query.VectorMatch {
			if q == 0 {
				return r[:9]
			}
			return r[:10]
		}, "9 cards came back", ""},
		"turned around": {func(_ int, r []query.VectorMatch) []query.VectorMatch {
			slices.Reverse(r[:10])
			return r[:10]
		}, "is closer than the one before", "is closer than the one before"},
		"eleven": {func(_ int, r []query.VectorMatch) []query.VectorMatch { return r[:11] }, "11 cards came back", "11 cards came back"},
		"one twice": {func(_ int, r []query.VectorMatch) []query.VectorMatch {
			r[9] = r[8]
			return r[:10]
		}, "came back twice", "came back twice"},
		"another site": {last(func(q int, _ query.VectorMatch) query.VectorMatch { return elsewhere(q) }), "and the question was about", "and the question was about"},
		"no card":      {last(func(int, query.VectorMatch) query.VectorMatch { return query.VectorMatch{ID: "nonsense"} }), "isn't a card", "isn't a card"},
		"a card of another workspace": {last(func(int, query.VectorMatch) query.VectorMatch {
			return query.VectorMatch{ID: data.CardID(base.S.BigCards())}
		}), "isn't a card", "isn't a card"},
		"another spelling": {last(func(_ int, m query.VectorMatch) query.VectorMatch {
			m.ID = "c" + strings.TrimLeft(m.ID[1:], "0")
			return m
		}), "isn't a card", "isn't a card"},
		"a wrong likeness": {last(func(_ int, m query.VectorMatch) query.VectorMatch { m.Score -= 1e-3; return m }), "is said to be", "is said to be"},
	} {
		for id, want := range map[string]string{"vector/tuned/1": c.tuned, "vector/as-shipped/1": c.shipped} {
			e, w := play(t)
			first := w.opened + 1 // the fabriq that vector/tuned chooses its setting with
			w.similar = func(vq query.VectorQuery) []query.VectorMatch {
				q := asked(vq.Embedding)
				must.True(vq.Filter["site"] == base.Q.Vectors[q].Site && vq.K == data.Nearest, "asked for %d cards of %v", vq.K, vq.Filter)
				right := slices.Clone(all[q][:20])
				if w.opened == first && id == "vector/tuned/1" {
					return right[:10]
				}
				return c.answer(q, right)
			}
			wanted := named(t, id)
			wanted.Most = 16 // each question twice in every half
			e.Plan.WarmUp, e.Plan.Length = 5*time.Second, 100*time.Millisecond
			e.Plan.Rates = map[string]float64{id: 160}
			row := result.Row{Kind: must.Slow}
			for tries := 0; row.Kind == must.Slow && tries < 20; tries++ {
				first = w.opened + 1
				row, _ = run(e, wanted)
			}
			if want == "" && (row.Wrong != "" || row.Middle == nil) || want != "" && !strings.Contains(row.Wrong, want) {
				t.Errorf("%s, %s: %q with %d numbers, want %q", name, id, row.Wrong, len(row.Middle), want)
			}
		}
	}
}

// A tuned search may already lie while the setting is chosen.
func TestALieWhileTheSettingIsChosen(t *testing.T) {
	e, w := play(t)
	w.similar = func(query.VectorQuery) []query.VectorMatch { return []query.VectorMatch{{ID: "nonsense"}} }
	if row, _ := finish(e, named(t, "vector/tuned/1")); !strings.Contains(row.Wrong, "isn't a card") {
		t.Errorf("got %q", row.Wrong)
	}
}

// A recall may miss things, and then its row says how many. It may not make any
// up, nor leave out the card that it's about.
func TestRecallSaysWhatItMissed(t *testing.T) {
	base := small()
	cards := make([]query.VectorMatch, base.S.BigCards())
	near := map[string][]query.VectorMatch{} // by the title that's asked with
	about := map[string][]float32{}
	for _, q := range base.Q.Recalls {
		about[q.Text] = base.V.About(q.Number)
		for n := range cards {
			cards[n] = query.VectorMatch{ID: data.CardID(n), Score: data.Dot(about[q.Text], base.V.Of(n))}
		}
		slices.SortFunc(cards, func(a, b query.VectorMatch) int { return cmp.Compare(b.Score, a.Score) })
		near[q.Text] = slices.Clone(cards[:11])
	}
	for name, c := range map[string]struct {
		from    int // the first card that the vector search gives
		nobody  bool
		all     bool
		refused string
	}{
		"everything": {all: true}, "nobody waits": {nobody: true}, "without the card itself": {from: 1, refused: "isn't among the"},
	} {
		e, w := play(t)
		for n := range e.S.BigCards() {
			id := data.CardID(n)
			w.rows[id], w.kinds[id] = columns(stored(e.S.Card(n))), "card"
			w.rows[id]["title"] = "" // so that only the vectors and the graph find anything
		}
		w.read = func(c *stack.Card) { c.Title = e.S.Card(numberOf(c.ID)).Title }
		w.similar = func(vq query.VectorQuery) []query.VectorMatch {
			for text, vector := range about {
				if slices.Equal(vector, vq.Embedding) {
					return near[text][c.from : c.from+10]
				}
			}
			return nil
		}
		if c.nobody {
			w.waiting = func([]string) []string { return nil }
		}
		wanted := named(t, "recall/by-hand/1")
		wanted.Most = int64(len(e.Q.Recalls))
		e.Plan.WarmUp = 10 * time.Second
		row, _ := finish(e, wanted)
		if c.refused != "" {
			if !strings.Contains(row.Wrong, c.refused) {
				t.Errorf("%s: %q", name, row.Wrong)
			}
			continue
		}
		found, worst := row.Checks["share of the right things recalled"], row.Checks["share recalled in the worst answer"]
		if row.Wrong != "" || (found == 1) != c.all || (worst == 1) != c.all || found < 0.6 {
			t.Errorf("%s: %q with %v", name, row.Wrong, row.Checks)
		}
	}
}

// The cached rows, with fabriq's own cache in front of the world and counters
// where Redis has them.
func TestCachedRowsAreAsHotAsTheirName(t *testing.T) {
	for _, c := range []struct {
		id    string
		spoil func(*world)
		want  string
	}{
		{"get/redis-cache/cold/1", nil, ""},
		{"get/redis-cache/hot/1", nil, ""},
		{"get/redis-cache/cold/1", func(w *world) { w.keep = func([]string) []string { return nil } }, "a cold row, and share of reads without Postgres"},
		{"get/redis-cache/hot/1", func(w *world) { w.forgets = true }, "a hot row, and share of reads without Postgres"},
	} {
		e, w := play(t)
		e.Plan.Shape.Form = "full"
		e.E = stack.Find(w.redis(t), stack.Shape{Form: "full", Memory: 1000})
		e.S.BigBoards = 2 // 200 cards, so that a half goes through all of them
		if c.spoil != nil {
			c.spoil(w)
		}
		e.Plan.Rates = map[string]float64{c.id: 2_000}
		e.Plan.WarmUp, e.Plan.Length = 2*time.Second, 100*time.Millisecond
		wanted := named(t, c.id)
		row, _ := finish(e, wanted)
		if c.want == "" && row.Wrong != "" || !strings.Contains(row.Wrong, c.want) {
			t.Errorf("%s: %q, want %q", c.id, row.Wrong, c.want)
		}
		if row.Wrong == "" {
			t.Logf("%s: %v", c.id, row.Checks)
		}
	}
}

// Others may do more than their share for a second and less in all. One loud
// second is enough to make a round noisy.
func TestOneLoudSecondIsEnough(t *testing.T) {
	var loud atomic.Pointer[time.Time]
	start := time.Now()
	e := still(t, func() float64 {
		busy := 0.01 * math.Floor(time.Since(start).Seconds()) // the Mac counts once a second
		if at := loud.Load(); at != nil && time.Since(*at) > 1500*time.Millisecond {
			busy += 6 // all of it in one second
		}
		return busy
	})
	e.Plan.Rounds, e.Plan.Length, e.Plan.WarmUp = 1, 4*time.Second, 10*time.Millisecond
	halves := 0
	row, rounds := run(e, Case{ID: "x", Open: func(*Env) Work {
		return Work{Op: nap, Rest: func() {
			if halves++; halves == 1 {
				now := time.Now()
				loud.Store(&now)
			}
		}}
	}})
	closed := rounds[0].Noise["closed"]
	if closed.Average > e.Plan.Others || closed.Highest <= e.Plan.Others || !closed.Noisy || !rounds[0].Noisy || row.Noisy != 1 {
		t.Errorf("6 cores for one second of four gave %+v, and the row has %d noisy rounds", closed, row.Noisy)
	}
}

// What this program does itself isn't noise. The Mac counts it too.
func TestItsOwnWorkIsNotNoise(t *testing.T) {
	e := still(t, machine.Own)
	e.Plan.Others, e.Plan.Rounds, e.Plan.Length = 0.1, 1, 400*time.Millisecond
	row, rounds := run(e, Case{ID: "x", Open: func(*Env) Work {
		return Work{Op: func(*measure.Call) {
			for end := time.Now().Add(20 * time.Millisecond); time.Now().Before(end); {
			}
		}}
	}})
	if row.WarmUp.Noisy || row.Noisy != 0 || rounds[0].Others > 0.1 {
		t.Errorf("this program is the only one, and %v cores of others are noise", rounds[0].Others)
	}
}

// What a run writes is what the report needs: which rows there should be, which
// tests have to pass, and whether it got to the end.
func TestARunAndItsReport(t *testing.T) {
	report := func(file *bytes.Buffer) (string, []string) {
		var out bytes.Buffer
		missing := result.Report(&out, file)
		return out.String(), missing
	}
	fine := func(id string) Case { return Case{ID: id, Open: func(*Env) Work { return Work{Op: nap} }} }
	head := result.Head{Where: "inside", Size: data.Full, Rounds: 5, Length: 10, WarmUp: 10, MaxOthers: 3, Shape: stack.Shape{Form: "pg"}}
	head.Fabriq = machine.Fabriq{Near: "v1.2.3", Commit: "v1.2.3", Clean: true, Released: true}

	e, _ := play(t)
	var said []string
	e.Say = func(format string, args ...any) { said = append(said, fmt.Sprintf(format, args...)) }
	var whole, cut bytes.Buffer
	e.Plan.Rounds = head.Rounds
	e.all([]Case{fine("a"), fine("b")}, head, result.NewFile(&whole, "whole"))
	e.all([]Case{{ID: "c", Open: func(*Env) Work { must.True(false, "broken"); return Work{} }}}, head, result.NewFile(io.Discard, "broken"))
	if last := said[len(said)-1]; !strings.Contains(last, "no result, broke down: ") || !strings.Contains(last, "broken") {
		t.Errorf("it says %q", said)
	}
	text, missing := report(&whole)
	if !strings.Contains(text, "closed per second") || len(missing) != 1 || !strings.Contains(missing[0], "these speeds count only when pg also passes these: correct/two-people,") {
		t.Errorf("a whole run lacks %q:\n%s", missing, text)
	}

	// It's stopped in the second of three rows, which then has no result, and
	// nothing is wrong with it either.
	e, _ = play(t)
	e.Plan.Rounds = head.Rounds
	ctx, stop := context.WithCancel(t.Context())
	defer stop()
	e.Ctx = ctx
	halfway := Case{ID: "b", Open: func(*Env) Work { stop(); return Work{Op: nap} }}
	if err := must.Catch(func() { e.all([]Case{fine("a"), halfway, fine("c")}, head, result.NewFile(&cut, "cut")) }); err == nil {
		t.Error("a run that was told to stop goes on")
	}
	text, missing = report(&cut)
	all := strings.Join(missing, "\n")
	if !strings.Contains(all, "cut the run was stopped before the end") || !strings.Contains(all, "cut 1 of 3 rows are missing: c") ||
		!strings.Contains(all, "cut b was stopped: the run was stopped") || !strings.Contains(text, "NO RESULT: the run was stopped, so run it again") {
		t.Errorf("a stopped run lacks %q:\n%s", missing, text)
	}
}

// What a system can't do in five seconds doesn't count, also when the row has
// too few calls for five seconds at that rate.
func TestAShortHalfIsMadeLonger(t *testing.T) {
	e := still(t, nobodyElse)
	e.Plan.Length, e.Plan.Rounds, e.Plan.WarmUp = 500*time.Millisecond, 1, 200*time.Millisecond
	row, rounds := finish(e, Case{ID: "x", Most: 20, Open: func(*Env) Work { return Work{Op: nap} }})
	if row.Wrong != "" || row.Lowered <= 40 || math.Abs(rounds[0].Steady.Offered-40) > 0.1 || rounds[0].Steady.Planned != 0.5 {
		t.Errorf("%q, lowered from %v to %+v", row.Wrong, row.Lowered, rounds[0].Steady)
	}
	e.Plan.Rates = map[string]float64{"x": 41}
	if row, _ := run(e, Case{ID: "x", Most: 20, Open: func(*Env) Work { return Work{Op: nap} }}); !strings.Contains(row.Wrong, "can't give it more than 40 a second") || row.Fixed != 41 || row.Kind != must.Refused {
		t.Errorf("a fixed rate that is too high: %+v", row)
	}
}
