package rows

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/jackc/pgx/v5"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// below is what the tables hold, reached without fabriq. The checks of writes
// take from here what was there before the clock starts and what is there after
// it has stopped, and never from what a row thinks it wrote. The tests have one
// of their own.
type below interface {
	states(ids []string) map[string]state
	highest() int64 // the highest position that any card has
	card(id string) stack.Card
	comments(ids []string) map[string]stack.Comment
	marked(mark string) (rows, workspaces int64)
	stored() int64                                 // how many new readings there are
	lastBatch() int64                              // the number of the latest batch among them
	between(from, to int64) (readings, good int64) // of the batches after from, up to to
	skip()                                         // drops the backlog of the relay and the projections
}

// tables is the real one. It logs in as the owner of the tables.
type tables struct {
	ctx context.Context
	e   *stack.Engines
}

// eachRow reads rows that match a list of IDs, or anything else.
func (p tables) eachRow(sql string, arg any, into []any, keep func()) {
	conn := must.Get(pgx.Connect(p.ctx, p.e.Owner()))
	defer func() { _ = conn.Close(p.ctx) }()
	must.Get(pgx.ForEachRow(must.Get(conn.Query(p.ctx, sql, arg)), into, func() error { keep(); return nil }))
}

const inList = ` WHERE id IN (SELECT jsonb_array_elements_text($1::jsonb))`

func (p tables) states(ids []string) map[string]state {
	out := map[string]state{}
	var id string
	var s state
	p.eachRow(`SELECT id, lane, assignee, site, coalesce(blocked_by, ''), position, due FROM bench_cards`+inList, string(must.Get(json.Marshal(ids))),
		[]any{&id, &s.Lane, &s.Assignee, &s.Site, &s.BlockedBy, &s.Position, &s.Due}, func() { out[id] = s })
	return out
}

func (p tables) highest() int64 {
	return p.e.Count(p.ctx, `SELECT coalesce(max(position), 0) FROM bench_cards`)
}

func (p tables) card(id string) (c stack.Card) {
	var row string
	p.eachRow(`SELECT to_jsonb(c)::text FROM bench_cards c WHERE id = $1`, id, []any{&row}, func() { must.Do(json.Unmarshal([]byte(row), &c)) })
	return c
}

func (p tables) comments(ids []string) map[string]stack.Comment {
	out := map[string]stack.Comment{}
	var c stack.Comment
	p.eachRow(`SELECT id, tenant_id, version, card, author, body, at FROM bench_comments`+inList, string(must.Get(json.Marshal(ids))),
		[]any{&c.ID, &c.TenantID, &c.Version, &c.Card, &c.Author, &c.Body, &c.At}, func() { out[c.ID] = c })
	return out
}

func (p tables) marked(mark string) (rows, workspaces int64) {
	p.eachRow(`SELECT count(*), count(DISTINCT tenant_id) FROM bench_comments WHERE body = $1`, mark, []any{&rows, &workspaces}, func() {})
	return rows, workspaces
}

func (p tables) stored() int64 {
	return p.e.Count(p.ctx, `SELECT count(*) FROM tag_readings WHERE tag_id LIKE 'news%'`)
}

func (p tables) lastBatch() int64 {
	return p.e.Count(p.ctx, `SELECT coalesce((extract(epoch FROM max(time))::bigint - $1) / 10, 0) FROM tag_readings WHERE tag_id LIKE 'news%'`,
		firstReading().Unix())
}

// between works out for each reading what readings gave it: ten of each sensor
// in a batch, a second apart, and values that go up through the batch. Good
// ones are right in every column, and one that is there twice counts once.
func (p tables) between(from, to int64) (readings, good int64) {
	sql := fmt.Sprintf(`SELECT count(*), count(DISTINCT (tag_id, time)) FILTER (WHERE tenant_id = '%s' AND quality = 0
			AND substring(tag_id from 5)::int < %d AND value = substring(tag_id from 5)::int * 10 + extract(epoch FROM time)::bigint %% 10)
		FROM tag_readings WHERE tag_id LIKE 'news%%' AND time >= to_timestamp(%d) AND time < to_timestamp($1::bigint)`,
		data.Tenant(0), batch/10, firstReading().Unix()+10*(from+1))
	p.eachRow(sql, firstReading().Unix()+10*(to+1), []any{&readings, &good}, func() {})
	return readings, good
}

func (p tables) skip() { p.e.Skip(p.ctx) }
