package rows

import (
	"cmp"
	"context"
	"fmt"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/xraph/fabriq/adapters/postgres"
	"github.com/xraph/fabriq/core/catalog"
	"github.com/xraph/fabriq/core/command"
	"github.com/xraph/fabriq/core/provision"

	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

func life() []Case {
	const add = "Add a tenant"
	return []Case{
		{ID: "idle/memory", Row: "Memory with nothing happening", Forms: Both, Open: idleMemory},
		{ID: "idle/tenants", Row: "10,000 mostly idle tenants", Forms: Both, Open: idleTenants},
		{ID: "tenant/shared", Row: add, Forms: Both, Open: tenantShared},
		{ID: "tenant/schema", Row: add, Forms: []string{stack.FormPostgres}, Open: tenantOwn("schema")},
		{ID: "tenant/database", Row: add, Forms: []string{stack.FormPostgres}, Open: tenantOwn("database")},
		{ID: "start", Row: "Start from nothing", Forms: Both, Open: startFromNothing},
		{ID: "restart", Row: "Restart after a crash", Forms: Both, Open: restart},
	}
}

// fresh names a tenant that isn't there yet.
func fresh() string { return fmt.Sprintf("t%d", time.Now().UnixNano()) }

// settle writes the first rows of a tenant and reads one back.
func settle(ctx context.Context, f *stack.Fabric, tenant string) (last string, version int64) {
	inside := stack.Tenant(ctx, tenant)
	put := func(entity string, row any) command.Result {
		return must.Get(f.Exec(inside, command.Command{Entity: entity, Op: command.OpCreate, Payload: row}))
	}
	who := put("member", &stack.Member{Email: "one@example.test", Name: "One"})
	board := put("board", &stack.Board{Name: "First"})
	want := stack.Card{Board: board.AggID, Lane: "todo", Title: "first", Body: "card", Assignee: who.AggID, Site: "site00", Kind: "task"}
	row := want
	card := put("card", &row)
	var got stack.Card
	answered(f.Relational().Get(inside, "card", card.AggID, &got))
	want.ID, want.TenantID, want.Version = card.AggID, tenant, 1
	must.Right(got == want, "the first card is %+v, and it should be %+v", got, want)
	return card.AggID, card.Version
}

// mostIdleFull is how many idle tenants the form with Elasticsearch gets in
// all. Every tenant has an index there and a graph in FalkorDB, and ten
// thousand of those don't fit in the memory they have.
const mostIdleFull = 500

// idleTenants adds tenants with a board and a card each, a part every round,
// and looks at how much more memory everything holds once it's quiet again.
func idleTenants(e *Env) Work {
	all := e.S.Idle
	if e.Plan.Shape.Form == stack.FormFull {
		all = min(all, mostIdleFull)
	}
	each := max(all/e.Plan.Rounds, 1) // a try-out may have more rounds than tenants
	return Work{Once: func() map[string]float64 {
		before := e.memory()
		for range each {
			name := fresh()
			card, version := settle(e.Ctx, e.F, name)
			e.F.Seen(stack.Tenant(e.Ctx, name), "search", "card", card, version)
		}
		e.caughtUp()
		time.Sleep(e.Plan.WarmUp)
		out, all := map[string]float64{"tenants added": float64(each)}, 0.0
		for name, now := range e.memory() {
			grown := float64(now-before[name]) / float64(each)
			out["bytes a tenant in "+name] = grown
			all += grown
		}
		out["bytes a tenant"] = all
		return out
	}}
}

func idleMemory(e *Env) Work {
	e.caughtUp()
	return Work{Once: func() map[string]float64 {
		time.Sleep(e.Plan.WarmUp)
		out, all := map[string]float64{}, 0.0
		for name, bytes := range e.memory() {
			out["bytes in "+name] = float64(bytes)
			all += float64(bytes)
		}
		out["bytes"] = all
		return out
	}}
}

// tenantShared is a tenant in the ordinary form: rows in shared tables. There
// is nothing to set up, so this is the time until its first rows are read.
func tenantShared(e *Env) Work {
	return Work{Once: func() map[string]float64 {
		start := time.Now()
		for range e.S.NewTenants {
			settle(e.Ctx, e.F, fresh())
		}
		return map[string]float64{"ms a tenant": ms(time.Since(start)) / float64(e.S.NewTenants)}
	}, Rest: e.caughtUp}
}

// tenantOwn gives each tenant its own schema or its own database, one after
// another, until fabriq's catalog says that it's ready. The databases go into
// the same Postgres and are dropped when the row is done.
func tenantOwn(kind string) func(*Env) Work {
	return func(e *Env) Work {
		conn := must.Get(pgx.Connect(e.Ctx, e.E.Owner()))
		run := func(sql string) { must.Get(conn.Exec(e.Ctx, sql)) }
		run(`DROP DATABASE IF EXISTS bench_schemas WITH (FORCE)`)
		run(`CREATE DATABASE bench_schemas`)
		cat := must.Get(postgres.OpenCatalog(e.Ctx, e.E.Owner()))
		ops := postgres.NewClusterOps(map[string]string{"c1": e.E.Cluster()})
		schemas, databases := provision.NewSchemaProvisioner(cat, ops, "fabriq_shared"), provision.New(cat, ops)
		if kind == "schema" {
			// The first one prepares the database for all, so it isn't timed.
			_, err := schemas.Provision(e.Ctx, fresh(), "c1", "bench_schemas")
			must.Do(err)
		}
		var made []string // databases to drop
		return Work{
			Once: func() map[string]float64 {
				var ready []catalog.Entry
				start := time.Now()
				for range e.S.NewTenants {
					if kind == "schema" {
						ready = append(ready, must.Get(schemas.Provision(e.Ctx, fresh(), "c1", "bench_schemas")))
						continue
					}
					entry := must.Get(databases.Provision(e.Ctx, fresh(), "c1"))
					ready, made = append(ready, entry), append(made, entry.Database)
				}
				took := ms(time.Since(start)) / float64(e.S.NewTenants)
				for _, entry := range ready {
					checkTenant(entry, e.tablesOf(entry))
				}
				return map[string]float64{"ms a tenant": took}
			},
			Close: func() {
				steps := []func(){func() { must.Do(cat.Close()) }}
				for _, name := range append(made, "bench_schemas") {
					steps = append(steps, func() { run(`DROP DATABASE ` + pgx.Identifier{name}.Sanitize() + ` WITH (FORCE)`) })
				}
				must.All(append(steps, func() { must.Do(conn.Close(e.Ctx)) })...)
			},
		}
	}
}

// tablesOf counts fabriq's tables in the place that a tenant got.
func (e *Env) tablesOf(entry catalog.Entry) (n int64) {
	cfg := must.Get(pgx.ParseConfig(e.E.Cluster()))
	cfg.Database = entry.Database
	conn := must.Get(pgx.ConnectConfig(e.Ctx, cfg))
	defer func() { _ = conn.Close(e.Ctx) }()
	must.Do(conn.QueryRow(e.Ctx, `SELECT count(*) FROM pg_tables WHERE schemaname = $1 AND tablename LIKE 'fabriq\_%'`,
		cmp.Or(entry.Schema, "public")).Scan(&n))
	return n
}

// checkTenant wants a new tenant to be in use, with tables of its own.
func checkTenant(entry catalog.Entry, tables int64) {
	must.Right(entry.State == catalog.StateActive && entry.Version != "" && tables > 0, "%+v has %d tables", entry, tables)
}

// startFromNothing starts a second set of containers with nothing in them and
// goes on until the first rows are written and read. The images are already
// on the machine.
func startFromNothing(e *Env) Work {
	shape := e.Plan.Shape
	shape.Spare = true
	spare := stack.Find(e.Plan.Boxes(), shape)
	return Work{Close: e.E.Borrow(spare), Once: func() map[string]float64 {
		spare.Stop()
		defer must.After(func() {
			spare.Used() // once more, while they're there
			spare.Stop()
		})
		out := map[string]float64{}
		start := time.Now()
		spare.Start(e.Ctx)
		out["containers answer after ms"] = ms(time.Since(start))
		spare.Prepare(e.Ctx)
		out["tables are there after ms"] = ms(time.Since(start))
		f := spare.Open(e.Ctx, stack.Want{Worker: true})
		defer must.After(f.Close)
		card, version := settle(e.Ctx, f, "first")
		out["first rows read after ms"] = ms(time.Since(start))
		f.Seen(stack.Tenant(e.Ctx, "first"), "search", "card", card, version)
		out["found by search after ms"] = ms(time.Since(start))
		return out
	}}
}

// restart kills every container and the program at the same moment, in the
// middle of writing, and starts them again. Killing a container isn't pulling
// the plug: what the system had yet to put on the disk still gets there.
func restart(e *Env) Work {
	return Work{Once: func() map[string]float64 {
		e.F.Close()
		e.F = nil
		safe := e.writer(time.Second, e.E.Kill)
		start := time.Now()
		e.E.Again(e.Ctx)
		out := map[string]float64{"containers answer after ms": ms(time.Since(start))}
		e.Reopen()
		settle(e.Ctx, e.F, fresh())
		out["writing and reading after ms"] = ms(time.Since(start))
		e.caughtUp()
		out["search and graph caught up after ms"] = ms(time.Since(start))
		e.survived(safe)
		out["acknowledged writes"] = float64(len(safe))
		return out
	}}
}
