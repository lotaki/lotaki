package rows

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"net"
	"os"
	"slices"
	"strings"
	"sync"
	"sync/atomic"

	"github.com/xraph/fabriq/core/agent"
	"github.com/xraph/fabriq/core/query"
	"github.com/xraph/fabriq/remote"
	remotegrpc "github.com/xraph/fabriq/remote/grpc"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// byHand marks a row where plain SQL does better than fabriq's own way.
const byHand = ", with the SQL you'd write by hand"

func reads() []Case {
	const byID, net, list = "Read one row by ID, embedded", "Read one row by ID, over the network", "Filtered list of 50 with a related row"
	const text, near = "Text search with a filter", "Vector search with a narrow filter, at 95% accuracy"
	const comes = "Vector search with a narrow filter, the way fabriq comes, whatever it finds"
	const hot, cold = ", the same 200 rows over and over", ", a row it hasn't read before"
	const steps, recall = "Relationships, 2 and 3 steps", "Search, vectors and relationships together (recall)"
	var out []Case
	for _, n := range []int{1, 64} {
		out = append(
			out,
			Case{ID: fmt.Sprintf("get/plain/%d", n), Row: byID, Forms: Both, Clients: n, Open: getPlain},
			Case{ID: fmt.Sprintf("get/redis-cache/hot/%d", n), Row: byID + hot, Forms: Full, Clients: n, Open: getCached(false, true)},
			Case{ID: fmt.Sprintf("get/redis-cache/cold/%d", n), Row: byID + cold, Forms: Full, Clients: n, Open: getCached(false, false)},
			Case{ID: fmt.Sprintf("get/local-cache/hot/%d", n), Row: byID + hot, Forms: Full, Clients: n, Open: getCached(true, true)},
			Case{ID: fmt.Sprintf("get/local-cache/cold/%d", n), Row: byID + cold, Forms: Full, Clients: n, Open: getCached(true, false)},
			Case{ID: fmt.Sprintf("get/network/%d", n), Row: net, Forms: Both, Clients: n, Open: getOverNetwork},
			Case{ID: fmt.Sprintf("list/%d", n), Row: list, Forms: Both, Clients: n, Open: list50},
			Case{ID: fmt.Sprintf("text/%d", n), Row: text, Forms: Both, Clients: n, Open: search},
			Case{ID: fmt.Sprintf("vector/as-shipped/%d", n), Row: comes, Forms: Both, Clients: n, Open: vectorAsShipped},
			Case{ID: fmt.Sprintf("vector/tuned/%d", n), Row: near, Forms: Both, Clients: n, Open: vectorTuned},
			Case{ID: fmt.Sprintf("graph/2/%d", n), Row: steps, Forms: Both, Clients: n, Open: walk(2)},
			Case{ID: fmt.Sprintf("graph/3/%d", n), Row: steps, Forms: Both, Clients: n, Open: walk(3)},
			Case{ID: fmt.Sprintf("graph/sql/2/%d", n), Row: steps + byHand, Forms: []string{stack.FormPostgres}, Clients: n, Open: walkBySQL(2)},
			Case{ID: fmt.Sprintf("graph/sql/3/%d", n), Row: steps + byHand, Forms: []string{stack.FormPostgres}, Clients: n, Open: walkBySQL(3)},
			Case{ID: fmt.Sprintf("recall/toolkit/%d", n), Row: recall, Forms: Both, Clients: n, Open: recallAbout},
			Case{ID: fmt.Sprintf("recall/by-hand/%d", n), Row: recall, Forms: Both, Clients: n, Open: recallByHand},
			Case{ID: fmt.Sprintf("board/%d", n), Row: "Load a board of 200 cards (storage-core-plan.md)", Forms: Both, Clients: n, Open: board},
		)
	}
	return out
}

// anyCard picks a card of workspace 0 for call n. Any is as likely as any
// other, so at the full size most aren't among the ones read lately.
func (e *Env) anyCard(n int64) int { return int(data.Mix(uint64(n)) % uint64(e.S.BigCards())) }

// newCard goes through all cards of workspace 0 and only then repeats one. It
// takes big steps, so that the next card is never on the same page.
func (e *Env) newCard(n int64) int { return int(uint64(n) * 7919 % uint64(e.S.BigCards())) }

// hotCards is how many cards the rows with "hot" in their name read. fabriq's
// cache in memory has room for 10,000.
const hotCards = 200

func (e *Env) hotCard(n int64) int { return e.newCard(int64(data.Mix(uint64(n)) % hotCards)) }

// getOp reads one card of workspace 0 after another and checks each.
func (e *Env) getOp(get func(ctx context.Context, id string, into *stack.Card) error) measure.Op {
	return e.getCards(e.anyCard, new(atomic.Int64), get)
}

// getCards is getOp with a choice of cards. next counts the calls of the whole
// row, so that a round goes on where the one before it ended.
func (e *Env) getCards(pick func(n int64) int, next *atomic.Int64, get func(ctx context.Context, id string, into *stack.Card) error) measure.Op {
	ctx := e.in(0)
	type wanted struct {
		n  int
		id string
	}
	return clocked(func(*measure.Call) wanted {
		n := pick(next.Add(1) - 1)
		return wanted{n, data.CardID(n)}
	}, func(w wanted) (*stack.Card, error) {
		var got stack.Card
		err := get(ctx, w.id, &got)
		return &got, err
	}, func(w wanted, got *stack.Card) {
		must.Right(e.isCard(got, w.n), "asked for %s and got %+v", w.id, *got)
	})
}

// isCard compares a card with the formulas. Without the book it looks at the ID
// and the title only.
func (e *Env) isCard(got *stack.Card, n int) bool {
	if e.Cards != nil {
		return got.ID == data.CardID(n) && e.Cards.has(got)
	}
	want := e.S.Card(n)
	return got.ID == want.ID && got.Title == want.Title
}

func getPlain(e *Env) Work {
	f := e.open(stack.Want{})
	return Work{Close: f.Close, Op: e.getOp(func(ctx context.Context, id string, into *stack.Card) error {
		return f.Relational().Get(ctx, "card", id, into)
	})}
}

// remembered is something that keeps answers, like fabriq's two caches.
type remembered struct {
	get    func(ctx context.Context, id string, into *stack.Card) error
	forget func(ids []string)                   // drops what it keeps about these cards
	shares func(asked int64) map[string]float64 // of the answers since the last time: how many each layer had
}

// through reads cards through something that remembers. A hot row reads the
// same few cards, all of them known before the clock starts. A cold row never
// reads a card again before it's forgotten. The row has no result when the
// share of remembered answers doesn't fit its name.
func (e *Env) through(m remembered, hot bool) Work {
	var next atomic.Int64
	w := Work{Op: e.getCards(e.hotCard, &next, m.get)}
	if hot {
		for n := range int64(hotCards) {
			var got stack.Card
			answered(m.get(e.in(0), data.CardID(e.newCard(n)), &got))
		}
	} else {
		w.Op, w.Most = e.getCards(e.newCard, &next, m.get), int64(e.S.BigCards())
		from := int64(0)
		forget := func(to int64) {
			var ids []string
			for n := from; n < to; n++ {
				ids = append(ids, data.CardID(e.newCard(n)))
			}
			m.forget(ids)
		}
		forget(w.Most) // all of them, because another row may have read some
		w.Rest = func() {
			forget(next.Load())
			from = next.Load()
		}
	}
	m.shares(0) // counts from here
	w.Check = func() map[string]float64 {
		shares := m.shares(next.Load())
		for what, share := range shares {
			checkTemperature(hot, what, share)
		}
		return shares
	}
	return w
}

// checkTemperature stops a hot row that wasn't hot, and a cold one that wasn't
// cold.
func checkTemperature(hot bool, what string, share float64) {
	must.True(!hot || share >= 0.95, "a hot row, and %s is only %.1f%%", what, 100*share)
	must.True(hot || share <= 0.05, "a cold row, and %s is %.1f%%", what, 100*share)
}

// getCached reads through fabriq's row cache in Redis, with or without the
// second one in this program's memory. fabriq reads a row from Redis with GET,
// and saves one that wasn't there with SET, so Redis's own counters say how
// many reads each layer answered.
func getCached(local, hot bool) func(*Env) Work {
	return func(e *Env) Work {
		f := e.open(stack.Want{Cached: true, Local: local})
		var before map[string]int64
		w := e.through(remembered{
			get: func(ctx context.Context, id string, into *stack.Card) error {
				return f.Relational().Get(ctx, "card", id, into)
			},
			forget: func(ids []string) { f.Forget(e.in(0), ids) },
			shares: func(asked int64) map[string]float64 {
				now := e.E.Redis()
				defer func() { before = now }()
				return cacheShares(local, asked, now["get"]-before["get"], now["set"]-before["set"])
			},
		}, hot)
		w.Close = f.Close
		return w
	}
}

// cacheShares turns the number of reads, and of GETs and SETs in Redis, into
// the share that didn't need Postgres and the share that didn't need Redis. A
// read that isn't in memory can take several GETs, so the second share may be
// higher than this says, but never lower.
func cacheShares(local bool, asked, gets, sets int64) map[string]float64 {
	out := map[string]float64{"share of reads without Postgres": 1 - float64(sets)/float64(max(asked, 1))}
	if local {
		out["share of reads without Redis"] = max(0, 1-float64(gets)/float64(max(asked, 1)))
	}
	return out
}

// serve is a child: fabriq behind gRPC, for one workspace. It ends when its
// input does.
func serve(e *Env) {
	f := e.E.Open(e.Ctx, stack.Want{})
	defer must.After(f.Close)
	listen := must.Get(net.Listen("tcp", "127.0.0.1:0"))
	server := remotegrpc.NewServer(remote.NewHandler(f.Fabriq, f.Reg), remotegrpc.TenantOnly(
		func(context.Context) (string, error) { return data.Tenant(0), nil },
	))
	var done sync.WaitGroup
	done.Go(func() { must.Do(server.Serve(listen)) })
	fmt.Println(listen.Addr())
	_, _ = io.Copy(io.Discard, os.Stdin)
	server.Stop()
	done.Wait()
}

func getOverNetwork(e *Env) Work {
	server := e.child("serve")
	input := must.Get(server.StdinPipe())
	output := must.Get(server.StdoutPipe())
	must.Do(server.Start())
	address := strings.TrimSpace(must.Get(bufio.NewReader(output).ReadString('\n')))
	f := must.Get(remotegrpc.Dial(e.Ctx, "fabriq+grpc://bench@"+address+"?tls=false"))
	return Work{
		Op: e.getOp(func(ctx context.Context, id string, into *stack.Card) error {
			return f.Relational().Get(ctx, "card", id, into)
		}),
		Close: func() { must.All(func() { must.Do(input.Close()) }, func() { must.Do(server.Wait()) }) },
	}
}

func board(e *Env) Work {
	cards, ctx := repo[stack.Card](e), e.in(0)
	want := make([][]string, e.S.BigBoards)
	for b := range want {
		want[b] = inBoardOrder(e.S, b)
	}
	pick := func(n int64) int { return data.Pick(int(n), 1, e.S.BigBoards) }
	return Work{Op: timed(func(n int64) ([]*stack.Card, error) {
		return cards.List(ctx, query.ListQuery{
			Where:   query.Where{query.Eq("board", data.BoardID(pick(n)))},
			OrderBy: "lane ASC, position ASC", Limit: data.CardsPerBoard,
		})
	}, func(n int64, got []*stack.Card) { e.Cards.list(got, want[pick(n)]) })}
}

// page is a list of cards together with the people on them.
type page struct {
	cards  []*stack.Card
	people *query.Preloaded
}

func list50(e *Env) Work {
	cards, ctx := repo[stack.Card](e), e.in(0)
	return Work{Op: timed(func(n int64) (page, error) {
		q := each(e.Q.Lists, n)
		got, err := cards.List(ctx, query.ListQuery{
			Where:   query.Where{query.Eq("site", q.Site), query.Eq("kind", q.Kind)},
			OrderBy: "due DESC, id ASC", Limit: data.Page,
		})
		if err != nil {
			return page{}, err
		}
		people, err := cards.Preload(ctx, e.F.Reg, got, "ASSIGNED_TO")
		return page{got, people}, err
	}, func(n int64, got page) {
		e.Cards.list(got.cards, each(e.Q.Lists, n).Want)
		for _, card := range got.cards {
			who, ok := query.PreloadAs[stack.Member](got.people, "ASSIGNED_TO", card.Assignee)
			must.Right(ok && isMember(who, card.Assignee), "the person of %s is missing or wrong: %+v", card.ID, who)
		}
	})}
}

// isMember compares a member of workspace 0 with the formulas.
func isMember(got *stack.Member, id string) bool {
	return got.ID == id && got.TenantID == data.Tenant(0) && got.Email == id+"@example.test" && got.Name == data.Word(numberOf(id[5:]))+" "+data.Word(0)
}

func search(e *Env) Work {
	cards, ctx := repo[stack.Card](e), e.in(0)
	return Work{Op: timed(func(n int64) ([]*stack.Card, error) {
		q := each(e.Q.Texts, n)
		return cards.SearchWith(ctx, query.SearchRequest{
			Query: q.Word, Filter: query.Where{query.Eq("kind", q.Kind)}, Limit: data.Hits,
		})
	}, func(n int64, got []*stack.Card) { e.Cards.texts(got, each(e.Q.Texts, n)) })}
}

// nearest asks fabriq for the 10 closest cards of a site.
func nearest(ctx context.Context, f *stack.Fabric, vector []float32, site string) (hits []query.VectorMatch, err error) {
	err = f.Vector().Similar(ctx, query.VectorQuery{
		Entity: "card", Embedding: vector, K: data.Nearest, Filter: map[string]string{"site": site},
	}, &hits)
	return hits, err
}

// quality says how good a vector search is: the share of the right cards that
// it finds, and the share of the answers that have all 10. Each question is
// asked once.
func (e *Env) quality(ask func(question int) []string) (right, whole float64) {
	counted := newTally()
	for i, q := range e.Q.Vectors {
		counted.add(int64(i), ask(i), q.Want, data.Nearest)
	}
	return counted.found()
}

// vectorWork measures one way of searching. Every timed answer is judged by
// itself. How many of the right cards came back is counted on top of that, and
// the row has no result when it's under least. Where a share is asked for, every
// answer also has to be full.
func (e *Env) vectorWork(f *stack.Fabric, least float64, more map[string]float64) Work {
	ctx, judge := e.in(0), e.judge()
	counted := newTally()
	return Work{
		Close: f.Close,
		Op: timed(func(n int64) ([]query.VectorMatch, error) {
			return nearest(ctx, f, each(judge.questions, n), each(e.Q.Vectors, n).Site)
		}, func(n int64, got []query.VectorMatch) {
			question := n % int64(len(judge.questions))
			judge.answer(int(question), got, least > 0)
			counted.add(question, matched(got), each(e.Q.Vectors, n).Want, data.Nearest)
		}),
		Check: func() map[string]float64 {
			right, whole := counted.found()
			must.True(right >= least, "only %.1f%% of the right cards came back, and %.0f%% is the least", 100*right, 100*least)
			out := map[string]float64{
				"share of the right cards": right, "share of the right cards in the worst answer": counted.worst(), "share of full answers": whole,
			}
			maps.Copy(out, more)
			return out
		},
	}
}

// vectorAsShipped uses fabriq as it comes. It has no setting for this, so the
// answers may be short and miss some of the right cards, and the checks say by
// how much.
func vectorAsShipped(e *Env) Work { return e.vectorWork(e.open(stack.Want{}), 0, nil) }

// accurate is the share of the right cards that a vector search has to find.
const accurate = 0.95

// vectorTuned gives Postgres the two settings that pgvector's docs have for
// narrow filters, through the connection, and takes the cheapest value that
// finds 95% of the right cards.
func vectorTuned(e *Env) Work {
	with := func(ef int) *stack.Fabric {
		return e.open(stack.Want{Settings: []string{
			"hnsw.iterative_scan=strict_order", "hnsw.max_scan_tuples=200000", "hnsw.scan_mem_multiplier=4",
			fmt.Sprintf("hnsw.ef_search=%d", ef),
		}})
	}
	judge := e.judge()
	ef := goodEnough([]int{40, 100, 200, 400, 1000}, func(ef int) (right, whole float64) {
		f := with(ef)
		defer must.After(f.Close)
		return e.quality(func(q int) []string {
			got := must.Get(nearest(e.in(0), f, judge.questions[q], e.Q.Vectors[q].Site))
			judge.answer(q, got, false) // a short one means that ef is too low
			return matched(got)
		})
	})
	return e.vectorWork(with(ef), accurate, map[string]float64{"hnsw.ef_search": float64(ef)})
}

// goodEnough is the first value with which every answer is full and 95% of the
// right cards are found.
func goodEnough(values []int, quality func(int) (right, whole float64)) (value int) {
	best := 0.0
	for _, v := range values {
		right, whole := quality(v)
		if right >= accurate && whole == 1 {
			return v
		}
		best = max(best, right)
	}
	must.True(false, "no setting finds 95%% of the right cards: %.2f is the best", best)
	return 0
}

func walk(steps int) func(*Env) Work {
	cypher := fmt.Sprintf(`MATCH (c:Card {id: $id})<-[:BLOCKED_BY*1..%d]-(m:Card) RETURN m.id`, steps)
	return walkWith(steps, func(e *Env) func(card string) ([]*stack.Card, error) {
		cards, ctx := repo[stack.Card](e), e.in(0)
		return func(card string) ([]*stack.Card, error) {
			return cards.Traverse(ctx, cypher, map[string]any{"id": card})
		}
	})
}

// walkBySQL goes through the table of cards itself. With only Postgres,
// fabriq's own walk begins at every edge of the workspace and picks out the
// card that was asked for at the end.
func walkBySQL(steps int) func(*Env) Work {
	const sql = `WITH RECURSIVE waits AS (
			SELECT id, 1 AS step FROM bench_cards WHERE tenant_id = $1 AND blocked_by = $2
			UNION ALL
			SELECT c.id, w.step + 1 FROM waits w JOIN bench_cards c ON c.tenant_id = $1 AND c.blocked_by = w.id WHERE w.step < $3
		) SELECT c.* FROM waits w JOIN bench_cards c ON c.id = w.id`
	return walkWith(steps, func(e *Env) func(card string) ([]*stack.Card, error) {
		ctx := e.in(0)
		return func(card string) (got []*stack.Card, err error) {
			err = e.F.Relational().Query(ctx, &got, sql, data.Tenant(0), card, steps)
			return got, err
		}
	})
}

// walkWith measures one way of walking. ready gives the question, with all that
// it needs already there.
func walkWith(steps int, ready func(e *Env) func(card string) ([]*stack.Card, error)) func(*Env) Work {
	return func(e *Env) Work {
		ask := ready(e)
		return Work{Op: timed(
			func(n int64) ([]*stack.Card, error) { return ask(each(e.Q.Walks, n).Card) },
			func(n int64, got []*stack.Card) {
				q := each(e.Q.Walks, n)
				e.Cards.set(got, map[int][]string{2: q.Two, 3: q.Three}[steps])
			},
		)}
	}
}

// known stands in for a model that makes vectors: it knows the questions. So
// the time of a model isn't part of anything here.
type known map[string][]float32

func (k known) Dims() int { return data.Dims }

func (k known) Embed(_ context.Context, texts []string) ([][]float32, error) {
	out := make([][]float32, len(texts))
	for i, t := range texts {
		out[i] = k[t]
	}
	return out, nil
}

// recallMost is more than any recall returns: 10 cards by vector and 10 by
// words, and all the neighbours of those.
const recallMost = 1_000

// recallWork measures one way of recalling what is known about a card. The
// right things are the 10 cards closest to the question's vector and the cards
// that wait for the card. A quick way may find fewer of them, so the row says
// how many it found, and that number belongs to its speed.
func recallWork[T any](e *Env, ask func(question int64) (T, error), cards func(T) []*stack.Card) Work {
	counted := newTally()
	return Work{
		Op: timed(ask, func(n int64, answer T) {
			q, got := each(e.Q.Recalls, n), cards(answer)
			e.Cards.real(got)
			ids := cardIDs(got)
			must.Right(slices.Contains(ids, q.Card), "%s isn't among the %d cards recalled", q.Card, len(ids))
			counted.add(n%int64(len(e.Q.Recalls)), ids, q.Want, recallMost)
		}),
		Check: func() map[string]float64 {
			right, _ := counted.found()
			return map[string]float64{
				"share of the right things recalled": right, "share recalled in the worst answer": counted.worst(), "cards in an answer": counted.size(),
			}
		},
	}
}

func recallAbout(e *Env) Work {
	ctx, vectors := e.in(0), known{}
	for _, q := range e.Q.Recalls {
		vectors[q.Text] = e.V.About(q.Number)
	}
	kit := must.Get(agent.NewToolkit(e.F.Fabriq, e.F.Reg, vectors, agent.Config{}))
	return recallWork(e, func(n int64) (agent.ContextPack, error) {
		return kit.Recall(ctx, agent.RecallRequest{Query: each(e.Q.Recalls, n).Text, Budget: 4_000, Entities: []string{"card"}, K: 10, Hops: 1})
	}, inPack)
}

// inPack reads the cards out of what fabriq's recall gives. The graph also
// leads it to boards and people, and those aren't what was asked for.
func inPack(pack agent.ContextPack) []*stack.Card {
	must.True(len(pack.Warnings) == 0, "recall warns: %v", pack.Warnings)
	var out []*stack.Card
	for _, item := range pack.Items {
		if item.Entity == "card" {
			var c stack.Card
			must.Do(json.Unmarshal(item.Row, &c))
			out = append(out, &c)
		}
	}
	return out
}

// recallByHand asks the vector search and the text search at the same time,
// then the graph about the closest card, and has all rows. It's what is left
// when fabriq's own recall can't be used.
func recallByHand(e *Env) Work {
	cards, ctx := repo[stack.Card](e), e.in(0)
	vectors := make([][]float32, len(e.Q.Recalls))
	for i, q := range e.Q.Recalls {
		vectors[i] = e.V.About(q.Number)
	}
	return recallWork(e, func(n int64) ([]*stack.Card, error) {
		var like, words []*stack.Card
		var likeErr, wordsErr error
		var wg sync.WaitGroup
		wg.Go(func() { like, likeErr = cards.Similar(ctx, each(vectors, n), 10) })
		wg.Go(func() { words, wordsErr = cards.Search(ctx, each(e.Q.Recalls, n).Text, 10) })
		wg.Wait()
		if err := errors.Join(likeErr, wordsErr); err != nil || len(like) == 0 {
			return nil, err
		}
		around, err := cards.Traverse(ctx, `MATCH (c:Card {id: $id})<-[:BLOCKED_BY]-(m:Card) RETURN m.id`, map[string]any{"id": like[0].ID})
		return once(like, words, around), err
	}, func(got []*stack.Card) []*stack.Card { return got })
}

// once puts lists of cards together and leaves out the ones that are there
// already.
func once(lists ...[]*stack.Card) []*stack.Card {
	var out []*stack.Card
	seen := map[string]bool{}
	for _, c := range slices.Concat(lists...) {
		if !seen[c.ID] {
			out = append(out, c)
		}
		seen[c.ID] = true
	}
	return out
}
