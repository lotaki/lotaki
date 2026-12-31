package stack

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"net"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/adapters/postgres"
	"github.com/xraph/fabriq/adapters/wardenauthz"
	"github.com/xraph/fabriq/cachequery"
	"github.com/xraph/fabriq/core/policy"
	"github.com/xraph/fabriq/core/projection"
	"github.com/xraph/fabriq/core/query"
	"github.com/xraph/fabriq/core/registry"
	"github.com/xraph/fabriq/core/tenant"
	"github.com/xraph/warden"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/must"
)

// Want says which fabriq to open.
type Want struct {
	Cached   bool     // keep cards in the row cache, in Redis
	Local    bool     // and in this program's memory too
	Worker   bool     // run the relay and the projections, like `fabriq serve`
	Settings []string // more settings for Postgres, as name=value
}

// Fabric is an open fabriq.
type Fabric struct {
	*fabriq.Fabriq
	Stores *fabriq.Stores
	Reg    *registry.Registry

	// Errs has what went wrong in the worker and wasn't asked about yet.
	Errs chan error

	stop    context.CancelFunc
	workers sync.WaitGroup
	closers []func()
}

// PollEvery is how often fabriq looks whether a projection has caught up. Its
// default is 25 ms, which would add 12 ms to every wait here, on average.
const PollEvery = 2 * time.Millisecond

// Config is the configuration of a form, with Postgres's settings added.
func (e *Engines) Config(w Want) fabriq.Config {
	cfg := fabriq.Config{
		Postgres:    fabriq.PostgresConfig{DSN: e.App(w.Settings...), PoolSize: e.Shape.Pool},
		Projections: fabriq.ProjectionsConfig{Graph: true, Search: true},
	}
	if e.Shape.Form != FormFull {
		cfg.Postgres.NativeFallback = true
		return cfg
	}
	cfg.Redis.Addr = e.address("redis")
	cfg.FalkorDB.Addr = e.address("falkordb")
	cfg.Elasticsearch.Addrs = []string{"http://" + e.address("elasticsearch")}
	cfg.Cache.L1Enabled = w.Local
	return cfg
}

// Hold keeps an open fabriq together with what the rows need of it. It has no
// worker, and Close runs closers as well.
func Hold(f *fabriq.Fabriq, stores *fabriq.Stores, reg *registry.Registry, closers ...func()) *Fabric {
	return &Fabric{Fabriq: f, Stores: stores, Reg: reg, Errs: make(chan error, 8), stop: func() {}, closers: closers}
}

// Open opens fabriq. Close it when done.
func (e *Engines) Open(ctx context.Context, w Want) *Fabric {
	reg := Registry(w.Cached)
	f, stores, err := fabriq.Open(ctx, reg, e.Config(w), fabriq.WithWaitPollInterval(PollEvery))
	must.Do(err)
	out := Hold(f, stores, reg)
	run, stop := context.WithCancel(ctx)
	out.stop = stop
	if w.Worker {
		out.work(run)
	}
	return out
}

// work runs what fabriq's worker runs: one relay, and one consumer for each
// projection.
func (f *Fabric) work(ctx context.Context) {
	relay := postgres.NewRelay(f.Stores.Postgres, f.Reg, f.Stores.EventPublisher())
	elector := postgres.NewElector(f.Stores.Postgres, postgres.LockKeyRelay)
	graph := must.Get(f.Stores.GraphEngine(f.Reg, f.Upcasters()))
	search := must.Get(f.Stores.SearchEngine(f.Reg, f.Upcasters()))
	f.supervise(ctx, func() error { return elector.Run(ctx, relay.Run) })
	for _, engine := range []*projection.Engine{graph, search} {
		f.supervise(ctx, func() error { return engine.Run(ctx, "bench") })
	}
}

// supervise starts a part of the worker again when it stops, and keeps the
// reason, because a worker that keeps falling over isn't a fair one. A panic
// counts as stopping: whatever runs `fabriq serve` would start it again too.
func (f *Fabric) supervise(ctx context.Context, run func() error) {
	try := func() (err error) {
		defer func() {
			if r := recover(); r != nil {
				err = fmt.Errorf("fabriq panicked: %v", r)
			}
		}()
		return run()
	}
	f.workers.Go(func() {
		for ctx.Err() == nil {
			if err := try(); err != nil && ctx.Err() == nil {
				select {
				case f.Errs <- err:
				default:
				}
				time.Sleep(100 * time.Millisecond)
			}
		}
	})
}

// Trouble is what went wrong in the worker so far.
func (f *Fabric) Trouble() error {
	if f == nil {
		return errors.New("fabriq isn't open")
	}
	var all []error
	for {
		select {
		case err := <-f.Errs:
			all = append(all, err)
		default:
			return errors.Join(all...)
		}
	}
}

// Close stops the worker and closes fabriq, if it's open.
func (f *Fabric) Close() {
	if f == nil {
		return
	}
	f.stop()
	f.workers.Wait()
	must.All(append(f.closers, func() { must.Do(f.Fabriq.Close()) })...)
}

// Forget takes cards out of the row cache, out of Redis and out of this
// program's memory, so that they have to be read from Postgres again.
func (f *Fabric) Forget(ctx context.Context, ids []string) {
	card, _ := f.Reg.Get("card")
	for some := range slices.Chunk(ids, 1_000) {
		must.Do(f.Stores.Cache.Invalidate(ctx, cachequery.EntityRowKeyspace(card), some...))
	}
}

// Answers is what Warden remembers, and counts how often it was looked at.
type Answers struct {
	warden.Cache
	Asked atomic.Int64
}

// Get looks an answer up.
func (a *Answers) Get(ctx context.Context, tenant, path string, req *warden.CheckRequest) (*warden.CheckResult, bool) {
	a.Asked.Add(1)
	return a.Cache.Get(ctx, tenant, path, req)
}

// remember is Warden's own memory for answers, made the way Warden makes it.
func remember(cfg warden.Config) *Answers {
	return &Answers{Cache: warden.NewMemoryCache(warden.WithCacheTTL(cfg.CacheTTL), warden.WithCacheMaxSize(cfg.CacheMaxSize))}
}

// As gives a fabric that only shows what Warden lets a person see. Warden
// keeps its rules in the same Postgres and may remember its answers for five
// minutes, as in the example in its docs. fabriq only asks for such an answer
// before it writes. For every read it works out anew what the person may see.
func (f *Fabric) As(ctx context.Context, e *Engines, person string) (query.Fabric, *Answers) {
	store, done := e.warden(ctx, e.App())
	f.closers = append(f.closers, done)
	cfg := warden.DefaultConfig()
	cfg.CacheTTL = 5 * time.Minute
	answers := remember(cfg)
	engine := must.Get(warden.NewEngine(warden.WithStore(store), warden.WithConfig(cfg), warden.WithCache(answers)))
	plane := wardenauthz.NewDataPlane(
		engine,
		wardenauthz.WithRegistry(f.Reg),
		wardenauthz.WithRelational(f.Relational()),
		wardenauthz.WithDataPlaneSubjectFunc(func(context.Context) warden.Subject {
			return warden.Subject{Kind: warden.SubjectUser, ID: person}
		}),
	)
	return policy.Wrap(f.Fabriq, f.Reg, plane), answers
}

// In puts a workspace on the context.
func In(ctx context.Context, w int) context.Context { return Tenant(ctx, data.Tenant(w)) }

// Tenant puts any tenant on the context.
func Tenant(ctx context.Context, name string) context.Context {
	return must.Get(tenant.WithTenant(ctx, name))
}

// Seen waits until a projection has applied a change.
func (f *Fabric) Seen(ctx context.Context, projection, entity, id string, version int64) {
	must.Do(f.WaitForProjection(ctx, projection, entity, id, version))
}

// Skip drops the backlog of the relay and of the projections. Rows that only
// add comments use it between rounds: neither the graph nor search has any use
// for comments, and stepping through them one by one takes far longer than
// writing them did. fabriq has to be closed.
func (e *Engines) Skip(ctx context.Context) {
	e.run(ctx, `UPDATE fabriq_outbox SET published_at = now() WHERE published_at IS NULL`)
	if e.Shape.Form != FormFull {
		e.run(ctx, `UPDATE fabriq_pg_consumer_offsets c SET last_seq = greatest(last_seq,
			(SELECT coalesce(max(seq), 0) FROM fabriq_pg_streams s WHERE s.channel = c.channel))`)
		return
	}
	conn := must.Get(net.Dial("tcp", e.address("redis")))
	defer func() { _ = conn.Close() }()
	answers := bufio.NewReader(conn)
	for _, group := range []string{"proj:graph", "proj:search"} {
		must.Get(fmt.Fprintf(conn, "XGROUP DESTROY %s %s\r\nXGROUP CREATE %s %s $\r\n", registry.StreamKey(), group, registry.StreamKey(), group))
		must.Get(answers.ReadString('\n'))
		made := must.Get(answers.ReadString('\n'))
		must.True(strings.HasPrefix(made, "+OK"), "redis says %q", made)
	}
}

func (s Shape) String() string {
	return fmt.Sprintf("%s with %d MB and cores %s", s.Form, s.Memory, s.Cores)
}
