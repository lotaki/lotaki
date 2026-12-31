package rows

import (
	"context"
	"fmt"
	"slices"

	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func access() []Case {
	const three, open = "The same list with a role, a share and a condition, against fabriq with Warden", "The same, against Lotaki with full access"
	const byID, many = "Reading one row by ID with roles only, against full access", "A person with 100,000 shares"
	var out []Case
	for _, n := range []int{1, 64} {
		add := func(id, row string, open func(*Env) Work) {
			out = append(out, Case{ID: id + map[int]string{1: "/1", 64: "/64"}[n], Row: row, Forms: Both, Clients: n, Open: open})
		}
		add("access/list-warden", three, func(e *Env) Work {
			return e.guarded(stack.Engineer, func(q data.Questions) []data.List { return q.Own })
		})
		add("access/list-everything", open, listEverything)
		add("access/get-role", byID, getThroughRole)
		add("access/many-shares-warden", many, func(e *Env) Work { return e.guarded(stack.Many, func(q data.Questions) []data.List { return q.Many }) })
		add("access/many-shares-sql", many+byHand, manyBySQL)
		add("access/folders", "Folders 10 deep, a million files", folders)
	}
	return out
}

// newest is a list of 50 cards of a kind, latest due first.
func newest(kind string) query.ListQuery {
	return query.ListQuery{Where: query.Where{query.Eq("kind", kind)}, OrderBy: "due DESC, id ASC", Limit: data.Page}
}

// lists makes the operation of a row that lists cards by kind.
func (e *Env) lists(questions []data.List, ask func(kind string) ([]*stack.Card, error)) measure.Op {
	return timed(
		func(n int64) ([]*stack.Card, error) { return ask(each(questions, n).Kind) },
		func(n int64, got []*stack.Card) { e.Cards.list(got, each(questions, n).Want) },
	)
}

// guarded lists cards as somebody whose access Warden decides.
func (e *Env) guarded(person string, questions func(data.Questions) []data.List) Work {
	f := e.open(stack.Want{})
	fabric, _ := f.As(e.Ctx, e.E, person)
	cards, ctx := must.Get(query.For[stack.Card](f.Reg, fabric.Relational())), e.in(0)
	return Work{Close: f.Close, Op: e.lists(questions(e.Q), func(kind string) ([]*stack.Card, error) {
		return cards.List(ctx, newest(kind))
	})}
}

// listEverything is the same list for someone who may see it all.
func listEverything(e *Env) Work {
	cards, ctx := repo[stack.Card](e), e.in(0)
	return Work{Op: e.lists(e.Q.All, func(kind string) ([]*stack.Card, error) { return cards.List(ctx, newest(kind)) })}
}

// getThroughRole is get/plain for somebody with a role that reads all cards. It
// needs no hot and cold rows, because fabriq doesn't use what Warden remembers
// when it reads. The row has no result when that changes.
func getThroughRole(e *Env) Work {
	f := e.open(stack.Want{})
	fabric, answers := f.As(e.Ctx, e.E, stack.Reader)
	return Work{Close: f.Close, Op: e.getOp(func(ctx context.Context, id string, into *stack.Card) error {
		return fabric.Relational().Get(ctx, "card", id, into)
	}), Check: func() map[string]float64 {
		nothingRemembered(answers.Asked.Load())
		return nil
	}}
}

func nothingRemembered(asked int64) {
	must.True(asked == 0, "Warden was asked %d times for an answer that it may remember, so this needs a hot and a cold row", asked)
}

// manyBySQL joins the cards with Warden's table of shares. It walks the cards
// in order and looks each one up among the shares, which is quick for someone
// with many.
func manyBySQL(e *Env) Work {
	const sql = `SELECT c.* FROM bench_cards c
		WHERE c.tenant_id = $1 AND c.kind = $2 AND EXISTS (
			SELECT 1 FROM warden_relations r WHERE r.tenant_id = c.tenant_id AND r.object_type = 'card' AND r.object_id = c.id
			AND r.relation = 'viewer' AND r.subject_type = 'user' AND r.subject_id = $3 AND r.subject_relation = '')
		ORDER BY c.due DESC, c.id LIMIT 50`
	ctx := e.in(0)
	return Work{Op: e.lists(e.Q.Many, func(kind string) (got []*stack.Card, err error) {
		err = e.F.Relational().Query(ctx, &got, sql, data.Tenant(0), kind, stack.Many)
		return got, err
	})}
}

// File is a file as the row about folders asks for it.
type File struct {
	ID   string `grove:"id" json:"id"`
	Name string `grove:"name" json:"name"`
}

// folders lists the first 50 files that somebody may see through a grant on a
// folder. fabriq keeps such grants but doesn't follow them down the folders,
// so this is SQL that you'd write yourself: it finds the folders below, takes
// the first 50 files of each from the index, and then the first 50 of those.
func folders(e *Env) Work {
	const sql = `WITH RECURSIVE under AS (
			SELECT n.id FROM fabriq_fs_nodes n JOIN fabriq_fs_permissions p ON p.tenant_id = n.tenant_id AND p.node_id = n.id
			WHERE n.tenant_id = $1 AND p.principal_type = 'user' AND p.principal_id = $2 AND p.permission = 'read'
			UNION ALL
			SELECT n.id FROM under u JOIN fabriq_fs_nodes n ON n.tenant_id = $1 AND n.parent_id = u.id
			WHERE n.node_type = 'folder' AND n.deleted_at IS NULL
		)
		SELECT f.id, f.name FROM under u CROSS JOIN LATERAL (
			SELECT n.id, n.name FROM fabriq_fs_nodes n
			WHERE n.tenant_id = $1 AND n.parent_id = u.id AND n.deleted_at IS NULL AND n.node_type = 'file'
			ORDER BY n.name LIMIT 50
		) f ORDER BY f.name LIMIT 50`
	ctx := e.in(0)
	return Work{Op: timed(func(n int64) (got []*File, err error) {
		err = e.F.Relational().Query(ctx, &got, sql, data.Tenant(0), "user-"+each(e.Q.Folders, n).Folder)
		return got, err
	}, func(n int64, got []*File) { checkFiles(got, each(e.Q.Folders, n)) })}
}

// checkFiles compares files with the right ones, their names included.
func checkFiles(got []*File, q data.Folder) {
	ids := make([]string, len(got))
	for i, f := range got {
		ids[i] = f.ID
	}
	must.Right(slices.Equal(ids, q.Want), "the files under %s are wrong: %v", q.Folder, ids)
	for _, f := range got {
		var folder, number int
		must.Get(fmt.Sscanf(f.ID, "f%4d%4d", &folder, &number))
		must.Right(f.Name == data.FileName(folder, number), "%s is called %q", f.ID, f.Name)
	}
}
