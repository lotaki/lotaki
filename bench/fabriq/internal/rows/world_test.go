package rows

import (
	"context"
	"encoding/json"
	"fmt"
	"maps"
	"net"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/cachequery"
	"github.com/xraph/fabriq/core/cache"
	"github.com/xraph/fabriq/core/command"
	"github.com/xraph/fabriq/core/document"
	"github.com/xraph/fabriq/core/event"
	"github.com/xraph/fabriq/core/fabriqtest"
	"github.com/xraph/fabriq/core/livequery"
	"github.com/xraph/fabriq/core/query"
	"github.com/xraph/fabriq/core/registry"
	"github.com/xraph/fabriq/core/tenant"
	"github.com/xraph/grove/crdt"

	"lotaki.dev/bench/fabriq/internal/box"
	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// world stands in for all of fabriq's engines and holds the data of the small
// size. The real fabriq runs on top of it. It does what it's asked unless a test
// sets one of the fields that make it slow or let it lie, so a whole row can be
// run against it.
type world struct {
	e   *Env
	reg *registry.Registry

	mu       sync.Mutex
	rows     map[string]map[string]any // what was written, by ID
	kinds    map[string]string         // and which entity it is
	versions map[string]int64
	since    map[string]time.Time
	vectors  map[string][]float32
	points   []query.Point
	watching map[string][]chan livequery.LiveDelta // by board
	snapshot func(rows []livequery.Row) []livequery.Row
	closers  []func() // what closing any fabriq from now on does as well
	readers  []chan query.Delta
	page     *crdt.TextState
	gets     int64 // of Redis
	sets     int64
	opened   int // how many fabriqs were opened
	skipped  int
	queries  [][]any

	lag     map[string]time.Duration          // how long a projection, live or the slowest reader takes
	slow    time.Duration                     // how long every read takes
	write   func(id string, v map[string]any) // changes what gets into the table
	top     int64                             // what the highest place is said to be
	older   int64                             // readings from long ago
	broken  func() error                      // what goes wrong with a write
	deaf    func(view int) bool               // which live views never hear of a change
	echo    bool                              // live views hear of every change twice
	opening error                             // what goes wrong with a live view
	read    func(c *stack.Card)               // changes what a read gives
	member  func(m *stack.Member)             // and what a read of a person gives
	similar func(q query.VectorQuery) []query.VectorMatch
	waiting func(ids []string) []string // changes what the graph says
	delta   func(d *livequery.LiveDelta)
	save    func(p []query.Point) []query.Point
	letter  func(reader int, payload []byte) [][]byte // what a reader gets instead of an edit
	forgets bool                                      // the cache never knows anything
	keep    func(ids []string) []string               // which cards the cache forgets
	total   func(t []Total)                           // changes the totals
	strict  bool                                      // workspaces only see what's theirs
	leak    string                                    // except in this way of reading
}

// hidden says whether a way of reading must keep a card from a workspace.
func (w *world) hidden(ctx context.Context, way, id string) bool {
	return w.strict && w.leak != way && w.card(id).TenantID != must.Get(tenant.Require(ctx))
}

// shows leaves out the cards that a way of reading must hide.
func (w *world) shows(ctx context.Context, way string, ids []string) []string {
	return slices.DeleteFunc(slices.Clone(ids), func(id string) bool { return w.hidden(ctx, way, id) })
}

// play runs rows against a world.
func play(t *testing.T) (*Env, *world) {
	t.Helper()
	e := still(t, nobodyElse)
	from := small()
	e.S, e.V, e.Q, e.Cards = from.S, from.V, from.Q, from.Cards
	e.Plan.Rounds = 1
	w := &world{
		e: e, reg: stack.Registry(false), rows: map[string]map[string]any{}, kinds: map[string]string{}, versions: map[string]int64{},
		since: map[string]time.Time{}, vectors: map[string][]float32{}, lag: map[string]time.Duration{}, watching: map[string][]chan livequery.LiveDelta{},
		page: crdt.NewTextState(),
	}
	e.below = w
	e.open = w.open
	e.live = w.live
	e.updates = func(ctx context.Context, _ string) (<-chan query.Delta, error) {
		ch := make(chan query.Delta, 1000)
		w.mu.Lock()
		defer w.mu.Unlock()
		w.readers = append(w.readers, ch)
		out := make(chan query.Delta)
		go func() {
			defer close(out)
			for {
				select {
				case d := <-ch:
					out <- d
				case <-ctx.Done():
					return
				}
			}
		}()
		return out, nil
	}
	e.F = w.open(stack.Want{Worker: true})
	return e, w
}

func (w *world) open(want stack.Want) *stack.Fabric {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.opened++
	reg, stores := stack.Registry(want.Cached), &fabriq.Stores{}
	var rel query.RelationalQuerier = worldRows{w: w}
	if want.Cached {
		stores.Cache = counted{fabriqtest.NewFakeCache(), w}
		rel = cachequery.New(rel, stores.Cache, reg)
	}
	return stack.Hold(must.Get(fabriq.New(reg, fabriq.Ports{
		Store: w, Relational: rel, Search: worldSearch{w: w}, Graph: worldGraph{w: w}, Vector: worldVectors{w: w},
		Timeseries: worldTimes{w: w}, ProjectionState: w, Documents: worldPages{w: w}, Spatial: worldPlaces{w: w},
	}, fabriq.WithWaitPollInterval(time.Millisecond))), stores, reg, w.closers...)
}

// AppliedVersion is what the projections have done: everything that is older
// than their lag.
func (w *world) AppliedVersion(_ context.Context, _, projection, _, id string) (int64, error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if time.Since(w.since[id]) < w.lag[projection] {
		return 0, nil
	}
	return w.versions[id], nil
}

func columns(row any) (out map[string]any) {
	must.Do(json.Unmarshal(must.Get(json.Marshal(row)), &out))
	return out
}

func as[T any](columns map[string]any) (out T) {
	must.Do(json.Unmarshal(must.Get(json.Marshal(columns)), &out))
	return out
}

// row is what the table has. The caller holds the lock.
func (w *world) row(id string) map[string]any {
	if row, ok := w.rows[id]; ok {
		return row
	}
	if n := numberOf(id); n >= 0 && n < w.e.S.Cards() {
		return columns(stored(w.e.S.Card(n)))
	}
	return nil
}

func (w *world) version(id string) int64 {
	if v, ok := w.versions[id]; ok {
		return v
	}
	if w.row(id) != nil {
		return 1
	}
	return 0
}

// InTenantTx lets one transaction after the other in. None of them fails here.
func (w *world) InTenantTx(ctx context.Context, fn func(context.Context, command.Tx) error) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.broken != nil {
		if err := w.broken(); err != nil {
			return err
		}
	}
	return fn(ctx, worldTx{w: w, tenant: must.Get(tenant.Require(ctx))})
}

type worldTx struct {
	command.Tx
	w      *world
	tenant string
}

func (t worldTx) CurrentVersion(_ context.Context, _ *registry.Entity, id string) (int64, error) {
	return t.w.version(id), nil
}

func (t worldTx) CurrentRow(_ context.Context, _ *registry.Entity, id string) (map[string]any, error) {
	return maps.Clone(t.w.row(id)), nil
}

func (worldTx) AppendOutbox(context.Context, event.Envelope) error { return nil }

func (t worldTx) ApplyChange(_ context.Context, ent *registry.Entity, _ command.Op, id string, version int64, vals map[string]any) error {
	w, row := t.w, t.w.row(id)
	if row == nil {
		row = map[string]any{}
	}
	maps.Copy(row, vals)
	row["id"], row["tenant_id"], row["version"] = id, t.tenant, version
	if w.write != nil {
		w.write(id, row)
	}
	w.rows[id], w.kinds[id], w.versions[id], w.since[id] = row, ent.Spec.Name, version, time.Now()
	if ent.Spec.Name == "card" {
		d := livequery.LiveDelta{Op: livequery.OpUpdate, AggID: id, Version: version, Row: must.Get(json.Marshal(as[stack.Card](row)))}
		if w.delta != nil {
			w.delta(&d)
		}
		for i, ch := range w.watching[row["board"].(string)] {
			if w.deaf != nil && w.deaf(i) {
				continue
			}
			time.AfterFunc(w.lag["live"], func() {
				ch <- d
				if w.echo {
					ch <- d
				}
			})
		}
	}
	return nil
}

func (w *world) live(ctx context.Context, _ *stack.Fabric, q livequery.LiveQuery) (snap livequery.Snapshot, deltas <-chan livequery.LiveDelta, end func(), err error) {
	if w.opening != nil {
		return snap, nil, nil, w.opening
	}
	board := q.Where[0].Value.(string)
	if n := must.Get(strconv.Atoi(board[1:])); w.hidden(ctx, "a live view", data.CardID(n*data.CardsPerBoard)) {
		return snap, nil, func() {}, nil
	}
	w.mu.Lock()
	defer w.mu.Unlock()
	for n := 0; len(snap.Rows) < q.Limit; n++ {
		if c := stored(w.e.S.Card(n)); c.Board == board {
			snap.Rows = append(snap.Rows, livequery.Row{AggID: c.ID, Raw: must.Get(json.Marshal(c))})
		}
	}
	if w.snapshot != nil {
		snap.Rows = w.snapshot(snap.Rows)
	}
	ch := make(chan livequery.LiveDelta, 1000)
	w.watching[board] = append(w.watching[board], ch)
	return snap, ch, func() {}, nil
}

// The tables as their owner sees them.

func (w *world) states(ids []string) map[string]state {
	w.mu.Lock()
	defer w.mu.Unlock()
	out := map[string]state{}
	for _, id := range ids {
		c := as[stack.Card](w.row(id))
		out[id] = state{Lane: c.Lane, Assignee: c.Assignee, Site: c.Site, BlockedBy: c.BlockedBy, Position: c.Position, Due: c.Due}
	}
	return out
}

func (w *world) highest() int64 {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.top > 0 {
		return w.top
	}
	top := w.e.S.Card(data.CardsPerBoard - 1).Position // every board ends there
	for id := range w.rows {
		if w.kinds[id] == "card" {
			top = max(top, as[stack.Card](w.row(id)).Position)
		}
	}
	return top
}

func (w *world) card(id string) stack.Card {
	w.mu.Lock()
	defer w.mu.Unlock()
	return as[stack.Card](w.row(id))
}

func (w *world) comments(ids []string) map[string]stack.Comment {
	w.mu.Lock()
	defer w.mu.Unlock()
	out := map[string]stack.Comment{}
	for _, id := range ids {
		if row, ok := w.rows[id]; ok {
			out[id] = as[stack.Comment](row)
		}
	}
	return out
}

func (w *world) marked(mark string) (rows, workspaces int64) {
	w.mu.Lock()
	defer w.mu.Unlock()
	in := map[any]bool{}
	for id, row := range w.rows {
		if w.kinds[id] == "comment" && strings.HasSuffix(fmt.Sprint(row["body"]), mark) {
			rows++
			in[row["tenant_id"]] = true
		}
	}
	return rows, int64(len(in))
}

func (w *world) stored() int64 {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.older + int64(len(w.points))
}

// lastBatch looks at every reading, like the real one.
func (w *world) lastBatch() (last int64) {
	w.mu.Lock()
	defer w.mu.Unlock()
	for _, p := range w.points {
		last = max(last, (p.At.Unix()-firstReading().Unix())/10)
	}
	return last
}

func (w *world) between(from, to int64) (all, good int64) {
	w.mu.Lock()
	defer w.mu.Unlock()
	right := map[query.Point]bool{}
	for n := from + 1; n <= to; n++ {
		for _, p := range readings(n) {
			right[p] = true
		}
	}
	first, last := readings(from + 1)[0].At, readings(to + 1)[0].At
	for _, p := range w.points {
		if !p.At.Before(first) && p.At.Before(last) {
			all++
			if right[p] {
				good++
				delete(right, p)
			}
		}
	}
	return all, good
}

func (w *world) skip() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.skipped++
}

// The ways in which fabriq reads.

type worldRows struct {
	query.RelationalQuerier
	w *world
}

func (r worldRows) one(id string) *stack.Card {
	time.Sleep(r.w.slow)
	c := r.w.card(id)
	if r.w.read != nil {
		r.w.read(&c)
	}
	return &c
}

func (r worldRows) Get(ctx context.Context, _, id string, into any) error {
	if _, err := tenant.Require(ctx); err != nil {
		return err
	}
	if r.w.hidden(ctx, "a card", id) {
		return fabriq.ErrNotFound
	}
	*into.(*stack.Card) = *r.one(id)
	return nil
}

// GetMany also reads the first card, which search and the graph find when they
// are meant to leak.
func (r worldRows) GetMany(ctx context.Context, _ string, ids []string, into any) error {
	if found := r.w.leak == "search" || r.w.leak == "the graph"; !found || !slices.Equal(ids, []string{data.CardID(0)}) {
		ids = r.w.shows(ctx, "reading many", ids)
	}
	return r.many(ids, into)
}

func (r worldRows) many(ids []string, into any) error {
	if people, ok := into.(*[]*stack.Member); ok {
		for _, id := range ids {
			m := &stack.Member{ID: id, TenantID: data.Tenant(0), Email: id + "@example.test", Name: data.Word(numberOf(id[5:])) + " " + data.Word(0)}
			if r.w.member != nil {
				r.w.member(m)
			}
			*people = append(*people, m)
		}
		return nil
	}
	for _, id := range ids {
		cards := into.(*[]*stack.Card)
		*cards = append(*cards, r.one(id))
	}
	return nil
}

// List answers the questions of the row "list", and those without the site.
func (r worldRows) List(ctx context.Context, _ string, q query.ListQuery, into any) error {
	for _, l := range r.w.e.Q.Lists {
		asked := fmt.Sprint(q.Where)
		if asked == fmt.Sprint(query.Where{query.Eq("site", l.Site), query.Eq("kind", l.Kind)}) || asked == fmt.Sprint(query.Where{query.Eq("kind", l.Kind)}) {
			return r.many(r.w.shows(ctx, "a list", l.Want), into)
		}
	}
	return errBroken
}

// Query adds up totals, and gives a card to whoever asks for those of others.
func (r worldRows) Query(ctx context.Context, into any, _ string, args ...any) error {
	r.w.mu.Lock()
	r.w.queries = append(r.w.queries, slices.Clone(args))
	r.w.mu.Unlock()
	if cards, ok := into.(*[]*stack.Card); ok {
		if !r.w.hidden(ctx, "SQL", data.CardID(0)) {
			*cards = append(*cards, r.one(data.CardID(0)))
		}
		return nil
	}
	if hours, ok := into.(*[]*Hour); ok {
		from := args[2].(time.Time)
		for i, avg := range averages(r.w.e.S, numberOf(args[1].(string))) {
			*hours = append(*hours, &Hour{Hour: from.Add(time.Duration(i) * time.Hour), Average: avg})
		}
		return nil
	}
	for _, t := range r.w.totals(args[1].(int)) {
		*into.(*[]*Total) = append(*into.(*[]*Total), &t)
	}
	return nil
}

func (w *world) totals(teams int) []Total {
	out := slices.Collect(maps.Values(totalsOf(w.e.S.Facts, teams)))
	if w.total != nil {
		w.total(out)
	}
	return out
}

type worldPlaces struct {
	query.SpatialQuerier
	w *world
}

func (p worldPlaces) Within(ctx context.Context, _ query.SpatialQuery, into any) error {
	if !p.w.hidden(ctx, "the search for near things", data.CardID(0)) {
		*into.(*[]query.SpatialMatch) = []query.SpatialMatch{{ID: data.CardID(0)}}
	}
	return nil
}

type worldSearch struct {
	query.SearchQuerier
	w *world
}

// Search finds cards with a title that was written, once the index has it, and
// one card of the first workspace when others mustn't see it.
func (s worldSearch) Search(ctx context.Context, q query.SearchQuery, into any) error {
	if s.w.strict && !s.w.hidden(ctx, "search", data.CardID(0)) {
		*into.(*[]map[string]any) = []map[string]any{{"id": data.CardID(0)}}
	}
	s.w.mu.Lock()
	defer s.w.mu.Unlock()
	for id, row := range s.w.rows {
		if s.w.kinds[id] == "card" && row["title"] == q.Query && time.Since(s.w.since[id]) >= s.w.lag["index"] {
			hits := into.(*[]map[string]any)
			*hits = append(*hits, map[string]any{"id": id})
		}
	}
	return nil
}

type worldGraph struct {
	query.GraphQuerier
	w *world
}

func (g worldGraph) TraverseAndHydrate(ctx context.Context, _ string, params map[string]any, into any) error {
	var ids []string
	g.w.mu.Lock()
	for id, row := range g.w.rows {
		if g.w.kinds[id] == "card" && row["blocked_by"] == params["id"] && time.Since(g.w.since[id]) >= g.w.lag["graph"] {
			ids = append(ids, id)
		}
	}
	g.w.mu.Unlock()
	if g.w.waiting != nil {
		ids = g.w.waiting(ids)
	}
	if g.w.strict {
		ids = g.w.shows(ctx, "the graph", []string{data.CardID(0)})
	}
	return worldRows{w: g.w}.GetMany(ctx, "card", ids, into)
}

type worldVectors struct {
	query.VectorQuerier
	w *world
}

func (v worldVectors) Upsert(_ context.Context, _, id string, vector []float32, _ map[string]any) error {
	v.w.mu.Lock()
	defer v.w.mu.Unlock()
	v.w.vectors[id] = vector
	return nil
}

func (v worldVectors) Similar(ctx context.Context, q query.VectorQuery, into any) error {
	hits := into.(*[]query.VectorMatch)
	if v.w.strict {
		for _, id := range v.w.shows(ctx, "the vector search", []string{data.CardID(0)}) {
			*hits = append(*hits, query.VectorMatch{ID: id})
		}
		return nil
	}
	if v.w.similar != nil {
		*hits = v.w.similar(q)
		return nil
	}
	v.w.mu.Lock()
	defer v.w.mu.Unlock()
	for id, vector := range v.w.vectors {
		if slices.Equal(vector, q.Embedding) {
			*hits = append(*hits, query.VectorMatch{ID: id, Score: 1})
		}
	}
	return nil
}

type worldTimes struct {
	query.TSQuerier
	w *world
}

func (s worldTimes) BulkWrite(_ context.Context, _ string, points []query.Point) error {
	time.Sleep(s.w.slow)
	if s.w.save != nil {
		points = s.w.save(slices.Clone(points))
	}
	s.w.mu.Lock()
	defer s.w.mu.Unlock()
	s.w.points = append(s.w.points, points...)
	return nil
}

type worldPages struct {
	document.Store
	w *world
}

// ApplyUpdate tells all readers at once, and the last one after the lag.
func (p worldPages) ApplyUpdate(_ context.Context, _ string, update []byte) error {
	p.w.mu.Lock()
	defer p.w.mu.Unlock()
	var changes []crdt.ChangeRecord
	must.Do(json.Unmarshal(update, &changes))
	must.Do(p.w.page.Apply(changes[0].TextOp, changes[0].NodeID, changes[0].HLC))
	for i, ch := range p.w.readers {
		payloads, lag := [][]byte{update}, time.Duration(0)
		if p.w.letter != nil {
			payloads = p.w.letter(i, update)
		}
		if i == len(p.w.readers)-1 {
			lag = p.w.lag["reader"]
		}
		time.AfterFunc(lag, func() {
			for _, b := range payloads {
				ch <- query.Delta{Payload: b}
			}
		})
	}
	return nil
}

func (p worldPages) Snapshot(context.Context, string) (document.Materialized, error) {
	p.w.mu.Lock()
	defer p.w.mu.Unlock()
	return document.Materialized{Snapshot: must.Get(json.Marshal(map[string]string{"body": p.w.page.Value()}))}, nil
}

// retype gives an edit with another text.
func retype(payload []byte, text string) []byte {
	var changes []crdt.ChangeRecord
	must.Do(json.Unmarshal(payload, &changes))
	changes[0].TextOp.Content = text
	return must.Get(json.Marshal(changes))
}

// counted counts like Redis does.
type counted struct {
	cache.Cache
	w *world
}

func (c counted) count(gets, sets int64) {
	c.w.mu.Lock()
	defer c.w.mu.Unlock()
	c.w.gets, c.w.sets = c.w.gets+gets, c.w.sets+sets
}

func (c counted) Get(ctx context.Context, ks cache.Keyspace, key string) ([]byte, bool, error) {
	c.count(1, 0)
	if c.w.forgets {
		return nil, false, nil
	}
	return c.Cache.Get(ctx, ks, key)
}

func (c counted) Set(ctx context.Context, ks cache.Keyspace, key string, val []byte) error {
	c.count(0, 1)
	return c.Cache.Set(ctx, ks, key, val)
}

func (c counted) GetOrLoad(ctx context.Context, ks cache.Keyspace, key string, load func(context.Context) ([]byte, error)) ([]byte, error) {
	c.count(1, 0)
	if c.w.forgets {
		must.Do(c.Cache.Invalidate(ctx, ks, key))
	}
	return c.Cache.GetOrLoad(ctx, ks, key, func(ctx context.Context) ([]byte, error) {
		c.count(0, 1)
		return load(ctx)
	})
}

func (c counted) Invalidate(ctx context.Context, ks cache.Keyspace, keys ...string) error {
	if c.w.keep != nil {
		keys = c.w.keep(keys)
	}
	return c.Cache.Invalidate(ctx, ks, keys...)
}

// redis is a Docker in which the container of Redis answers with the counters
// of a world.
type redis struct {
	quiet
	address string
}

func (r redis) Address(string, string) string { return r.address }

func (w *world) redis(t *testing.T) box.Boxes {
	listen := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	t.Cleanup(func() { _ = listen.Close() })
	go func() {
		for {
			conn, err := listen.Accept()
			if err != nil {
				return
			}
			w.mu.Lock()
			_, _ = fmt.Fprintf(conn, "cmdstat_get:calls=%d,usec=1\r\ncmdstat_set:calls=%d,usec=1\r\n", w.gets, w.sets)
			w.mu.Unlock()
			// Until the other side has said what it wants, or it may lose the answer.
			_, _ = conn.Read(make([]byte, 100))
			_ = conn.Close()
		}
	}()
	return redis{address: listen.Addr().String()}
}
