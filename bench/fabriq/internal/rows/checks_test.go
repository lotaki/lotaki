package rows

import (
	"context"
	"errors"
	"fmt"
	"math"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/core/agent"
	"github.com/xraph/fabriq/core/catalog"
	"github.com/xraph/fabriq/core/command"
	"github.com/xraph/fabriq/core/fabriqtest"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

var small = sync.OnceValue(func() *Env {
	v := data.NewVectors()
	return &Env{S: data.Small, V: v, Q: data.Small.Ask(v), Cards: newBook(data.Small)}
})

// card is a right answer: a card the way it's in the table, but not as new.
func card(id string) *stack.Card {
	c := stored(data.Small.Card(numberOf(id)))
	c.Version = 7
	return c
}

func cards(ids []string) []*stack.Card {
	out := make([]*stack.Card, len(ids))
	for i, id := range ids {
		out[i] = card(id)
	}
	return out
}

// refuses runs a check that has to pass, and then ones that mustn't.
func refuses(t *testing.T, what string, good func(), bad map[string]func()) {
	t.Helper()
	if err := must.Catch(good); err != nil {
		t.Errorf("%s: a right answer is refused: %v", what, err)
	}
	for name, check := range bad {
		if must.Catch(check) == nil {
			t.Errorf("%s: %s is let through", what, name)
		}
	}
}

func TestWrongCardsAreNoticed(t *testing.T) {
	e := small()
	for name, spoil := range map[string]func(*stack.Card){
		"the ID": func(c *stack.Card) { c.ID = data.CardID(9) }, "the workspace": func(c *stack.Card) { c.TenantID = data.Tenant(1) },
		"the board": func(c *stack.Card) { c.Board += "x" }, "the lane": func(c *stack.Card) { c.Lane += "x" }, "the place": func(c *stack.Card) { c.Position++ },
		"the title": func(c *stack.Card) { c.Title += "x" }, "the body": func(c *stack.Card) { c.Body += "x" }, "the person": func(c *stack.Card) { c.Assignee += "x" },
		"the site": func(c *stack.Card) { c.Site += "x" }, "the kind": func(c *stack.Card) { c.Kind += "x" }, "the date": func(c *stack.Card) { c.Due++ },
		"the blocker": func(c *stack.Card) { c.BlockedBy += "x" },
	} {
		c := card(data.CardID(8))
		if !e.Cards.has(c) || !e.isCard(c, 8) || e.isCard(c, 7) {
			t.Fatal("a right card isn't right")
		}
		if spoil(c); e.Cards.has(c) {
			t.Errorf("%s can be wrong", name)
		}
	}
	for _, id := range []string{"", "x", "c-0000001", data.CardID(e.S.BigCards())} {
		if e.Cards.has(&stack.Card{ID: id}) {
			t.Errorf("there is no card %q in the workspace", id)
		}
	}
	plain := &Env{S: data.Small} // without a book
	want := data.Small.Card(3)
	if !plain.isCard(&stack.Card{ID: want.ID, Title: want.Title}, 3) || plain.isCard(&stack.Card{ID: want.ID}, 3) || plain.isCard(&stack.Card{Title: want.Title}, 3) {
		t.Error("the ID and the title have to be right")
	}
}

func TestWrongListsAreNoticed(t *testing.T) {
	b := small().Cards
	ids := []string{data.CardID(3), data.CardID(1), data.CardID(2)}
	turned := []string{ids[1], ids[0], ids[2]}
	spoiled := cards(ids)
	spoiled[2].Body = "other"
	refuses(t, "a list", func() { b.list(cards(ids), ids) }, map[string]func(){
		"another order": func() { b.list(cards(turned), ids) }, "a short one": func() { b.list(cards(ids[:2]), ids) },
		"nothing": func() { b.list(nil, ids) }, "a wrong value": func() { b.list(spoiled, ids) },
	})
	refuses(t, "a set", func() { b.set(cards(turned), ids) }, map[string]func(){
		"a short one": func() { b.set(cards(ids[:2]), ids) }, "a wrong value": func() { b.set(spoiled, ids) },
		"one twice": func() { b.set(cards([]string{ids[0], ids[0], ids[2]}), ids) },
	})
}

func TestWrongTextsAreNoticed(t *testing.T) {
	e := small()
	i := slices.IndexFunc(e.Q.Texts, func(q data.Text) bool { return q.Total > 1 && q.Total < data.Hits })
	q := e.Q.Texts[i]
	var right, others []string
	for n := range e.S.BigCards() {
		if c := e.S.Card(n); c.Kind == q.Kind && c.Has(q.Word) {
			right = append(right, c.ID)
		} else if c.Kind != q.Kind && c.Has(q.Word) || c.Kind == q.Kind {
			others = append(others, c.ID)
		}
	}
	with := func(id string) []*stack.Card { return cards(append(slices.Clone(right[1:]), id)) }
	spoiled := cards(right)
	spoiled[0].Assignee = "nobody"
	refuses(t, "a text search", func() { e.Cards.texts(cards(right), q) }, map[string]func(){
		"a short answer": func() { e.Cards.texts(cards(right[1:]), q) }, "a card twice": func() { e.Cards.texts(with(right[1]), q) },
		"a wrong card": func() { e.Cards.texts(with(others[0]), q) }, "nothing": func() { e.Cards.texts(nil, q) },
		"a wrong value": func() { e.Cards.texts(spoiled, q) },
	})
}

func TestBoardOrder(t *testing.T) {
	got := inBoardOrder(data.Small, 1)
	if len(got) != data.CardsPerBoard {
		t.Fatalf("there are %d cards", len(got))
	}
	for i := range got[1:] {
		a, b := card(got[i]), card(got[i+1])
		if a.Board != data.BoardID(1) || a.Lane > b.Lane || a.Lane == b.Lane && a.Position >= b.Position {
			t.Errorf("%+v comes before %+v", a, b)
		}
	}
}

// The share counts every answer, and each question the same.
func TestTally(t *testing.T) {
	want := []string{"a", "b"}
	c := newTally()
	if must.Catch(func() { c.found() }) == nil {
		t.Error("there is no share of nothing")
	}
	c.add(0, []string{"a", "b"}, want, 2)
	c.add(0, []string{"a", "x"}, want, 2)
	c.add(1, []string{"x"}, want, 2)
	if found, full := c.found(); found != 0.375 || full != 2.0/3 || c.size() != 5.0/3 {
		t.Errorf("found %v, full %v, size %v", found, full, c.size())
	}
	refuses(t, "an answer", func() { c.add(0, want, want, 2) }, map[string]func(){
		"too many": func() { c.add(0, []string{"a", "b", "c"}, want, 2) }, "one twice": func() { c.add(0, []string{"a", "a"}, want, 2) },
	})
}

func TestQuality(t *testing.T) {
	e := small()
	right := func(q int) []string { return e.Q.Vectors[q].Want }
	nonsense := func(int) []string { return strings.Split("a b c d e f g h i j", " ") }
	for name, c := range map[string]struct {
		ask          func(int) []string
		found, whole float64
	}{
		"right": {right, 1, 1}, "nonsense": {nonsense, 0, 1}, "nothing": {func(int) []string { return nil }, 0, 0},
		"half": {func(q int) []string { return right(q)[:data.Nearest/2] }, 0.5, 0},
	} {
		if found, whole := e.quality(c.ask); math.Abs(found-c.found) > 1e-9 || whole != c.whole {
			t.Errorf("%s: found %v, whole %v", name, found, whole)
		}
	}
}

func TestOtherWrongAnswersAreNoticed(t *testing.T) {
	e := small()
	var three atomic.Int64
	three.Store(3)
	refuses(t, "written rows", func() { checkWritten(3, &three, 2, 2); checkWritten(3, &three, 3, 100) }, map[string]func(){
		"a lost one": func() { checkWritten(2, &three, 2, 2) }, "one too many": func() { checkWritten(4, &three, 2, 2) },
		"one workspace of two": func() { checkWritten(3, &three, 1, 2) },
	})
	refuses(t, "a new row", func() { checkNew(command.Result{Version: 1, AggID: "x"}) }, map[string]func(){
		"no version": func() { checkNew(command.Result{AggID: "x"}) }, "no ID": func() { checkNew(command.Result{Version: 1}) },
	})
	refuses(t, "survivors", func() { checkSurvived([]string{"a", "b"}, 2, 2, 0) }, map[string]func(){
		"a lost write": func() { checkSurvived([]string{"a", "b"}, 1, 1, 0) }, "a lost event": func() { checkSurvived([]string{"a", "b"}, 2, 1, 0) },
		"a row without an event": func() { checkSurvived([]string{"a", "b"}, 2, 2, 1) },
	})
	const all = 2 * batch
	refuses(t, "readings", func() { checkReadings(2, all, all, all) }, map[string]func(){
		"a lost one": func() { checkReadings(2, all-1, all-1, all-1) }, "a wrong value": func() { checkReadings(2, all, all-1, all) },
		"one at another time": func() { checkReadings(2, all, all, all+1) },
	})
	entry := catalog.Entry{State: catalog.StateActive, Version: "1"}
	refuses(t, "a tenant", func() { checkTenant(entry, 5) }, map[string]func(){
		"one without tables": func() { checkTenant(entry, 0) }, "one that isn't ready": func() { checkTenant(catalog.Entry{Version: "1"}, 5) },
		"one without a version": func() { checkTenant(catalog.Entry{State: catalog.StateActive}, 5) },
	})
	refuses(t, "additions", func() { checkAdded(5, 5, 5) }, map[string]func(){
		"a lost one": func() { checkAdded(5, 4, 5) }, "a lost version": func() { checkAdded(5, 5, 4) },
	})
	one, two := Total{1, 2, 3}, Total{2, 3, 4}
	want := map[int]Total{1: one, 2: two}
	refuses(t, "totals", func() { checkTotals([]Total{two, one}, want) }, map[string]func(){
		"a wrong sum": func() { checkTotals([]Total{{1, 2, 4}, two}, want) }, "a group too few": func() { checkTotals([]Total{one}, want) },
		"a group twice": func() { checkTotals([]Total{one, two, one}, want) }, "nothing": func() { checkTotals(nil, want) },
	})
	own := slices.IndexFunc(make([]int, e.S.Boards), func(int) bool { return false })
	for b := range e.S.Boards {
		if e.S.WorkspaceOf(b) == 1 {
			own = b * data.CardsPerBoard
		}
	}
	refuses(t, "workspace 1", func() { e.ownOnly("x", []string{data.CardID(own)}); nothing("x", 0) }, map[string]func(){
		"a card of workspace 0": func() { e.ownOnly("x", []string{data.CardID(own), data.CardID(0)}) }, "any row": func() { nothing("x", 1) },
	})
	refuses(t, "a person", func() { allAllowed("x", []string{"a"}, func(id string) bool { return id == "a" }) }, map[string]func(){
		"a hidden card": func() { allAllowed("x", []string{"a", "b"}, func(id string) bool { return id == "a" }) },
	})
	refuses(t, "Warden", func() { nothingRemembered(0) }, map[string]func(){"a remembered answer": func() { nothingRemembered(1) }})
	fine, broken := make([]error, 5), []error{nil, errBroken}
	refuses(t, "views", func() { checkViews(0, fine) }, map[string]func(){
		"a wrong one": func() { checkViews(1, fine) },
	})
	if err := must.Catch(func() { checkViews(1, broken) }); must.Of(err) != must.Wrong || !errors.Is(err, errBroken) {
		t.Errorf("a wrong view next to a broken one is %q: %v", must.Of(err), err)
	}
	if err := must.Catch(func() { checkViews(0, broken) }); must.Of(err) != must.Broke || !errors.Is(err, errBroken) {
		t.Errorf("a broken view is %q: %v", must.Of(err), err)
	}
	const twice = alphabet + alphabet
	refuses(t, "a page", func() { checkPage("", 0, 1); checkPage(twice+"abc"+"abcd"+"a", 60, 4) }, map[string]func(){
		"a lost edit": func() { checkPage(twice, 53, 4) }, "one edit too many": func() { checkPage(twice, 51, 4) },
		"two letters the wrong way around": func() { checkPage("abdc", 4, 4) }, "a text from back to front": func() { checkPage("cba", 3, 4) },
		"another letter first": func() { checkPage("bcd", 3, 4) }, "a letter that nobody typed": func() { checkPage("ab?", 3, 4) },
		"more pieces than people": func() { checkPage("abababab", 8, 3) },
	})
	refuses(t, "one thing", func() { only("x", []string{"a"}, "a") }, map[string]func(){
		"another": func() { only("x", []string{"b"}, "a") }, "two": func() { only("x", []string{"a", "b"}, "a") }, "nothing": func() { only("x", nil, "a") },
	})
	pack := agent.ContextPack{Items: []agent.ContextItem{{Entity: "board", Row: []byte(`{"id":"b1"}`)}, {Entity: "card", Row: []byte(`{"id":"c1"}`)}}}
	refuses(t, "a recall", func() { must.True(slices.Equal(cardIDs(inPack(pack)), []string{"c1"}), "lost") }, map[string]func(){
		"one with a warning": func() { inPack(agent.ContextPack{Warnings: []string{"no search"}}) },
	})
	if got := cardIDs(once(cards([]string{data.CardID(1), data.CardID(2)}), nil, cards([]string{data.CardID(2), data.CardID(3)}))); len(got) != 3 {
		t.Errorf("once keeps %v", got)
	}
}

func TestWrongHoursFilesAndPlacesAreNoticed(t *testing.T) {
	e := small()
	from := time.Unix(data.FirstDue, 0)
	want := averages(e.S, 2)
	var sum float64 // the slow way, for one hour in the middle
	for r := range e.S.ReadingsPerSensor() {
		if at, value := e.S.Reading(2, r); (at-data.FirstDue)/3600 == 400 {
			sum += value
		}
	}
	if len(want) != 720 || math.Abs(want[400]-sum/float64(3600/e.S.Every)) > 1e-9 {
		t.Fatalf("hour 400 of %d is %v", len(want), want[400])
	}
	hours := func(spoil func([]*Hour)) func() {
		return func() {
			got := make([]*Hour, len(want))
			for i := range got {
				got[i] = &Hour{Hour: from.Add(time.Duration(i) * time.Hour), Average: want[i]}
			}
			spoil(got)
			checkHours(got, want, from)
		}
	}
	refuses(t, "hours", hours(func([]*Hour) {}), map[string]func(){
		"a wrong last one": hours(func(h []*Hour) { h[719].Average++ }), "a wrong time": hours(func(h []*Hour) { h[300].Hour = from }),
		"an hour too few": func() { checkHours(nil, want, from) },
	})

	q := e.Q.Folders[0]
	files := func(spoil func([]*File) []*File) func() {
		return func() {
			var got []*File
			for _, id := range q.Want {
				var folder, n int
				must.Get(fmt.Sscanf(id, "f%4d%4d", &folder, &n))
				got = append(got, &File{ID: id, Name: data.FileName(folder, n)})
			}
			checkFiles(spoil(got), q)
		}
	}
	refuses(t, "files", files(func(f []*File) []*File { return f }), map[string]func(){
		"one too few": files(func(f []*File) []*File { return f[1:] }), "another order": files(func(f []*File) []*File { slices.Reverse(f); return f }),
		"a wrong name": files(func(f []*File) []*File { f[0].Name = "x"; return f }),
	})

	i := slices.IndexFunc(e.Q.Points, func(p data.Place) bool { return len(p.Want) > 1 })
	p := e.Q.Points[i]
	near := func(spoil func([]query.SpatialMatch) []query.SpatialMatch) func() {
		return func() {
			var got []query.SpatialMatch
			for _, id := range p.Want {
				c := e.S.Card(numberOf(id))
				got = append(got, query.SpatialMatch{ID: id, DistanceM: math.Hypot(c.X-p.X, c.Y-p.Y)})
			}
			checkNear(e.S, spoil(got), p)
		}
	}
	refuses(t, "near things", near(func(m []query.SpatialMatch) []query.SpatialMatch { return m }), map[string]func(){
		"one too few":      near(func(m []query.SpatialMatch) []query.SpatialMatch { return m[1:] }),
		"another order":    near(func(m []query.SpatialMatch) []query.SpatialMatch { slices.Reverse(m); return m }),
		"a wrong distance": near(func(m []query.SpatialMatch) []query.SpatialMatch { m[0].DistanceM++; return m }),
	})
	member := func() *stack.Member {
		return &stack.Member{ID: data.MemberID(0, 3), TenantID: data.Tenant(0), Email: data.MemberID(0, 3) + "@example.test", Name: data.Word(3) + " " + data.Word(0)}
	}
	for i, spoil := range []func(*stack.Member){
		func(*stack.Member) {}, func(m *stack.Member) { m.ID = data.MemberID(0, 4) }, func(m *stack.Member) { m.TenantID = "x" },
		func(m *stack.Member) { m.Email = "x" }, func(m *stack.Member) { m.Name = "x" },
	} {
		m := member()
		if spoil(m); isMember(m, data.MemberID(0, 3)) != (i == 0) {
			t.Errorf("member %d: %+v", i, m)
		}
	}
}

// The silent ones stand in for fabriq's engines. They have no error and no
// answer.
type (
	silentRows   struct{ query.RelationalQuerier }
	silentGraph  struct{ query.GraphQuerier }
	silentSearch struct{ query.SearchQuerier }
	silentVector struct{ query.VectorQuerier }
	silentPlaces struct{ query.SpatialQuerier }
)

func (silentRows) Get(context.Context, string, string, any) error                         { return nil }
func (silentRows) GetMany(context.Context, string, []string, any) error                   { return nil }
func (silentRows) List(context.Context, string, query.ListQuery, any) error               { return nil }
func (silentRows) Query(context.Context, any, string, ...any) error                       { return nil }
func (silentGraph) Query(context.Context, string, map[string]any, any) error              { return nil }
func (silentGraph) TraverseAndHydrate(context.Context, string, map[string]any, any) error { return nil }
func (silentSearch) Search(context.Context, query.SearchQuery, any) error                 { return nil }
func (silentVector) Similar(context.Context, query.VectorQuery, any) error                { return nil }
func (silentPlaces) Within(context.Context, query.SpatialQuery, any) error                { return nil }

// A system that answers every question with nothing, very quickly, mustn't get
// through any of the rows that read.
func TestNoRowTakesNothingForAnAnswer(t *testing.T) {
	reg := stack.Registry(false)
	e := *small()
	e.Ctx = t.Context()
	e.F = &stack.Fabric{Reg: reg, Fabriq: must.Get(fabriq.New(reg, fabriq.Ports{
		Store: fabriqtest.NewWorld(reg).Store, Relational: silentRows{}, Graph: silentGraph{}, Search: silentSearch{}, Vector: silentVector{}, Spatial: silentPlaces{},
	}))}
	for _, id := range []string{
		"list/1", "text/1", "graph/2/1", "graph/3/1", "graph/sql/2/1", "graph/sql/3/1", "recall/toolkit/1", "recall/by-hand/1", "board/1",
		"access/list-everything/1", "access/many-shares-sql/1", "access/folders/1", "hours/1", "near/1",
	} {
		w := Pick("pg", "^"+id+"$")[0].Open(&e)
		// More than one call, since the right answer to some questions is nothing.
		if r := measure.Closed(t.Context(), 1, time.Minute, 20, w.Op); r.Failed == 0 {
			t.Errorf("%s has %d right answers from a system that says nothing", id, r.Calls)
		}
	}
	w := e.vectorWork(e.F, accurate, nil)
	if r := measure.Closed(t.Context(), 1, time.Minute, 20, w.Op); r.Failed != 20 || !strings.Contains(r.FirstFail, "0 cards came back, and there should be 10") {
		t.Errorf("a vector search that finds nothing: %+v", r)
	}
	// As it's shipped, a short answer isn't an error. It's counted.
	w = e.vectorWork(e.F, 0, nil)
	if r := measure.Closed(t.Context(), 1, time.Minute, 20, w.Op); r.Failed > 0 {
		t.Errorf("a short answer is counted, and not an error: %s", r.FirstFail)
	}
	if got := w.Check(); got["share of the right cards"] != 0 || got["share of full answers"] != 0 {
		t.Errorf("a vector search that finds nothing has %v", got)
	}
	op := e.getOp(func(ctx context.Context, id string, into *stack.Card) error {
		return e.F.Relational().Get(ctx, "card", id, into)
	})
	if r := measure.Closed(t.Context(), 1, time.Minute, 20, op); r.Failed != 20 {
		t.Errorf("get takes nothing for a card %d times", 20-r.Failed)
	}
}

// brokenRows is a Postgres that fails every time.
type brokenRows struct{ query.RelationalQuerier }

var errBroken = errors.New("the engine fell over")

func (brokenRows) List(context.Context, string, query.ListQuery, any) error { return errBroken }
func (brokenRows) Query(context.Context, any, string, ...any) error         { return errBroken }

// When an engine fails, the row says why, and not that an answer is wrong.
func TestFailuresAreNamed(t *testing.T) {
	reg := stack.Registry(false)
	e := *small()
	e.Ctx = t.Context()
	e.F = &stack.Fabric{Reg: reg, Fabriq: must.Get(fabriq.New(reg, fabriq.Ports{Store: fabriqtest.NewWorld(reg).Store, Relational: brokenRows{}}))}
	for _, id := range []string{"list/1", "board/1", "access/list-everything/1", "access/many-shares-sql/1", "access/folders/1", "hours/1"} {
		r := measure.Closed(t.Context(), 1, time.Minute, 5, Pick("pg", "^"+id+"$")[0].Open(&e).Op)
		if r.Failed != 5 || !strings.Contains(r.FirstFail, errBroken.Error()) {
			t.Errorf("%s: %d calls failed, the first with: %s", id, r.Failed, r.FirstFail)
		}
	}
}

// Recall has a share, and the card itself has to be there.
func TestRecallCountsWhatItFound(t *testing.T) {
	e := small()
	answer := func(n int64) []string { return each(e.Q.Recalls, n).Want }
	work := func(cut int) Work {
		return recallWork(e, func(n int64) ([]string, error) { return answer(n)[cut:], nil }, cards)
	}
	w := work(0)
	if r := measure.Closed(t.Context(), 1, time.Minute, 20, w.Op); r.Failed > 0 {
		t.Fatal(r.FirstFail)
	}
	if got := w.Check()["share of the right things recalled"]; got != 1 {
		t.Errorf("all of it is %v", got)
	}
	if r := measure.Closed(t.Context(), 1, time.Minute, 20, work(1).Op); r.Failed != 20 || !strings.Contains(r.FirstFail, "isn't among") {
		t.Errorf("the card is missing and %d calls failed: %s", r.Failed, r.FirstFail)
	}
}

func TestHotAndCold(t *testing.T) {
	refuses(t, "temperature", func() { checkTemperature(true, "x", 0.95); checkTemperature(false, "x", 0.05) }, map[string]func(){
		"a lukewarm hot row": func() { checkTemperature(true, "x", 0.94) }, "a lukewarm cold row": func() { checkTemperature(false, "x", 0.06) },
	})
	if got := cacheShares(true, 100, 40, 10); got["share of reads without Postgres"] != 0.9 || got["share of reads without Redis"] != 0.6 {
		t.Errorf("got %v", got)
	}
	if got := cacheShares(true, 100, 300, 100); got["share of reads without Redis"] != 0 {
		t.Errorf("three GETs for each read gave %v", got)
	}
	if got := cacheShares(false, 0, 0, 0); len(got) != 1 {
		t.Errorf("got %v", got)
	}
	base := *small()
	e := &base
	e.Ctx = t.Context()
	for _, hot := range []bool{true, false} {
		kept := map[string]bool{} // a cache that never forgets by itself, and has something from the row before
		for n := range int64(300) {
			kept[data.CardID(e.newCard(n))] = !hot
		}
		asked, known, forgotten := 0, 0, 0
		w := e.through(remembered{
			get: func(_ context.Context, id string, into *stack.Card) error {
				asked++
				if kept[id] {
					known++
				}
				kept[id] = true
				*into = *card(id)
				return nil
			},
			forget: func(ids []string) {
				forgotten += len(ids)
				for _, id := range ids {
					delete(kept, id)
				}
			},
			shares: func(int64) map[string]float64 {
				defer func() { asked, known = 0, 0 }()
				return map[string]float64{"x": float64(known) / float64(max(asked, 1))}
			},
		}, hot)
		for range 3 { // rounds as long as they may be
			if r := measure.Closed(t.Context(), 1, time.Minute, max(w.Most, 1000), w.Op); r.Failed > 0 {
				t.Fatal(r.FirstFail)
			}
			if w.Rest != nil {
				w.Rest()
			}
		}
		if err := must.Catch(func() { w.Check() }); err != nil {
			t.Errorf("hot is %v: %v", hot, err)
		}
		if !hot && (w.Most != int64(e.S.BigCards()) || forgotten != 4*e.S.BigCards() || len(kept) != 0) {
			t.Errorf("hot is %v: %d cards are kept and %d were forgotten", hot, len(kept), forgotten)
		}
	}
}

func TestIndexesHaveSomethingToDo(t *testing.T) {
	before := state{Lane: "a", Assignee: "m1", Site: "s", BlockedBy: "c1", Position: 1, Due: 1}
	after := state{Lane: "b", Assignee: "m2", Site: "s", BlockedBy: "c2", Position: 2, Due: 2}
	if err := changedAll(step{before, after}); err != nil {
		t.Error(err)
	}
	for column, spoil := range map[string]func(*state){
		"position": func(s *state) { s.Position = 1 }, "assignee": func(s *state) { s.Assignee = "m1" },
		"due": func(s *state) { s.Due = 1 }, "blocked_by": func(s *state) { s.BlockedBy = "c1" },
	} {
		s := after
		spoil(&s)
		if err := changedAll(step{before, s}); err == nil || !strings.Contains(err.Error(), column+" didn't change") {
			t.Errorf("%s: %v", column, err)
		}
	}
	lane, place := after, after
	lane.Lane, place.Position = before.Lane, before.Position
	if movedPlace(step{before, after}) != nil || movedPlace(step{before, lane}) == nil || movedPlace(step{before, place}) == nil {
		t.Error("a card moves when its lane and its place are other ones")
	}
	log := steps{last: map[string]step{}}
	log.add("c", step{before, after})
	made := log.take()
	if len(made) != 1 || len(log.take()) != 0 {
		t.Error("steps are looked at once")
	}
	refuses(t, "the table", func() { inTable(made, map[string]state{"c": after}, changedAll) }, map[string]func(){
		"the old card": func() { inTable(made, map[string]state{"c": before}, changedAll) }, "no card": func() { inTable(made, nil, changedAll) },
		"no change": func() { inTable(map[string]step{"c": {after, after}}, map[string]state{"c": after}, changedAll) },
	})
}

// A row asks on where it stopped, whatever half it's in, and checks what it got
// against the same question.
func TestTimedCountsThroughTheRow(t *testing.T) {
	var asked, checked []int64
	op := timed(func(n int64) (int64, error) {
		asked = append(asked, n)
		return n * 10, nil
	}, func(n, got int64) {
		checked = append(checked, n)
		must.True(got == n*10 && n != 7, "wrong")
	})
	first := measure.Closed(t.Context(), 1, time.Minute, 5, op)
	second := measure.Closed(t.Context(), 1, time.Minute, 5, op)
	want := []int64{0, 1, 2, 3, 4, 5, 6, 7, 8, 9}
	if !slices.Equal(asked, want) || !slices.Equal(checked, want) || first.Failed != 0 || second.Failed != 1 {
		t.Errorf("asked %v, checked %v, and %d and %d calls failed", asked, checked, first.Failed, second.Failed)
	}
	if r := measure.Closed(t.Context(), 1, time.Minute, 1, timed(func(int64) (int, error) { return 0, errors.New("no") }, func(int64, int) {})); r.Failed != 1 {
		t.Error("an error is an answer")
	}
	if each([]string{"a", "b", "c"}, 4) != "b" {
		t.Error("questions are taken in turn")
	}
}

// At the small size a row soon comes back to the same cards, and each time they
// have to go somewhere else.
func TestCardsThatComeAroundAgain(t *testing.T) {
	e := small()
	changed := map[string]state{}
	from := int64(data.CardsPerBoard) * 1024 // no card is behind that
	again := 0
	for n := range int64(e.others()) + 200 {
		c := e.othersCard(n)
		now, ok := changed[c.ID]
		if ok {
			again++
		} else {
			now = state{c.Lane, c.Assignee, c.Site, c.BlockedBy, c.Position, c.Due}
		}
		next := e.reindexed(c, now, from, n)
		if err := errors.Join(changedAll(step{now, next}), movedPlace(step{now, next})); err != nil {
			t.Fatal(err)
		}
		if next.BlockedBy == c.ID || next.Site != c.Site || numberOf(next.BlockedBy)/data.CardsPerBoard != c.Number/data.CardsPerBoard {
			t.Fatalf("%s waits for %s", c.ID, next.BlockedBy)
		}
		changed[c.ID] = next
	}
	if again != 200 {
		t.Errorf("only %d cards were changed twice", again)
	}
	for _, s := range []data.Size{data.Small, data.Middle, data.Full} {
		e, seen := &Env{S: s}, map[int]bool{}
		for n := range int64(e.others()) {
			c := e.othersCard(n)
			if seen[c.Number] = true; c.Workspace == 0 || c.Number >= s.Cards()-data.CardsPerBoard {
				t.Fatalf("%s: move takes card %d", s.Name, c.Number)
			}
		}
		if len(seen) != e.others() {
			t.Errorf("%s: %d different cards of %d", s.Name, len(seen), e.others())
		}
	}
}
