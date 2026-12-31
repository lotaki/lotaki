package rows

import (
	"errors"
	"hash/maphash"
	"math"
	"math/big"
	"runtime"
	"slices"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"

	"github.com/xraph/fabriq"
	"github.com/xraph/fabriq/core/query"

	"lotaki.dev/bench/fabriq/internal/data"
	"lotaki.dev/bench/fabriq/internal/measure"
	"lotaki.dev/bench/fabriq/internal/must"
	"lotaki.dev/bench/fabriq/internal/stack"
)

// answered takes an error from fabriq. When fabriq says that a row isn't there,
// about one that is, that's an answer and a wrong one. Any other error says that
// something broke down.
func answered(err error) {
	must.Right(!errors.Is(err, fabriq.ErrNotFound), "fabriq doesn't find a row that is there: %v", err)
	must.Do(err)
}

// have is answered for a value.
func have[T any](v T, err error) T {
	answered(err)
	return v
}

// clocked makes the operation of a row out of three parts: what has to be ready
// before, what is timed, and the check of the answer. Every row with calls is
// made here, so there is one place where the clock starts and stops, and
// neither getting ready nor checking is ever in a time.
func clocked[Q, A any](ready func(c *measure.Call) Q, ask func(Q) (A, error), check func(Q, A)) measure.Op {
	return func(c *measure.Call) {
		question := ready(c)
		c.Start()
		answer, err := ask(question)
		c.Stop()
		answered(err)
		check(question, answer)
	}
}

// timed is clocked for questions that have a number. n counts the calls of the
// whole row, across the warm-up, the halves and the rounds, so every half goes
// on where the one before it ended. A row with a few questions still comes back
// to them.
func timed[T any](ask func(n int64) (T, error), check func(n int64, got T)) measure.Op {
	var next atomic.Int64
	return clocked(func(*measure.Call) int64 { return next.Add(1) - 1 }, ask, check)
}

// each takes the questions in turn.
func each[Q any](questions []Q, n int64) Q { return questions[n%int64(len(questions))] }

// book has a fingerprint of every card of workspace 0, worked out from the
// formulas. Comparing these is much quicker than making a card again for
// every answer, and what the checks use is taken from the same cores.
type book []uint64

var seed = maphash.MakeSeed()

// fingerprint covers every column of a card but its version, which goes up
// when a row writes a card back as it was.
func fingerprint(c *stack.Card) uint64 {
	return maphash.Comparable(seed, [12]string{
		c.ID, c.TenantID, c.Board, c.Lane, strconv.FormatInt(c.Position, 10), c.Title, c.Body,
		c.Assignee, c.Site, c.Kind, strconv.FormatInt(c.Due, 10), c.BlockedBy,
	})
}

// stored is a card the way it's in the table.
func stored(c data.Card) *stack.Card {
	return &stack.Card{
		ID: c.ID, TenantID: data.Tenant(c.Workspace), Version: 1, Board: c.Board, Lane: c.Lane, Position: c.Position,
		Title: c.Title, Body: c.Body, Assignee: c.Assignee, Site: c.Site, Kind: c.Kind, Due: c.Due, BlockedBy: c.BlockedBy,
	}
}

func newBook(s data.Size) book {
	b := make(book, s.BigCards())
	var wg sync.WaitGroup
	workers := runtime.GOMAXPROCS(0)
	for w := range workers {
		wg.Go(func() {
			for n := w; n < len(b); n += workers {
				b[n] = fingerprint(stored(s.Card(n)))
			}
		})
	}
	wg.Wait()
	return b
}

// numberOf reads the number in an ID like c00000012, or gives -1.
func numberOf(id string) int {
	n, err := strconv.Atoi(strings.TrimPrefix(id, "c"))
	if err != nil {
		return -1
	}
	return n
}

// has says whether a card is one of workspace 0 and is right in every column.
func (b book) has(c *stack.Card) bool {
	n := numberOf(c.ID)
	return n >= 0 && n < len(b) && fingerprint(c) == b[n]
}

// real stops at the first card that isn't what the formulas say.
func (b book) real(got []*stack.Card) {
	for _, c := range got {
		must.Right(b.has(c), "%s has a wrong value, or isn't a card of this workspace: %+v", c.ID, *c)
	}
}

// list checks an answer that has an order.
func (b book) list(got []*stack.Card, want []string) {
	must.Right(slices.Equal(cardIDs(got), want), "the list is wrong: %v, with %.0f%% of the right ones", cardIDs(got), 100*share(cardIDs(got), want))
	b.real(got)
}

// set checks an answer whose order doesn't matter.
func (b book) set(got []*stack.Card, want []string) {
	must.Right(same(cardIDs(got), want), "there are %d cards and there should be %d: %v", len(got), len(want), cardIDs(got))
	b.real(got)
}

// texts checks what a text search found: enough cards, each once, and each
// with the word and of the right kind. Which 20 come first is up to the
// engine.
func (b book) texts(got []*stack.Card, q data.Text) {
	must.Right(len(got) == min(q.Total, data.Hits), "%q finds %d cards and there are %d", q.Word, len(got), q.Total)
	must.Right(len(slices.Compact(slices.Sorted(slices.Values(cardIDs(got))))) == len(got), "%q finds a card twice: %v", q.Word, cardIDs(got))
	for _, card := range got {
		has := data.Card{Title: card.Title, Body: card.Body}.Has(q.Word)
		must.Right(card.Kind == q.Kind && has, "%s shouldn't be found by %q", card.ID, q.Word)
	}
	b.real(got)
}

// judge looks at every answer of a vector search by itself: its cards have to
// be real ones of workspace 0 and of the site that was asked for, each there
// once, the closest first, and as close as the search says. A search may still
// miss some of the right ones. That is counted, and not decided here.
type judge struct {
	e         *Env
	questions [][]float32
	mu        sync.Mutex
	known     map[[2]int]stand // by question and card, worked out once
}

// stand is what is known about a card when a question is asked.
type stand struct {
	site string
	like float64 // how alike the question and the card are, from the vectors
}

func (e *Env) judge() *judge {
	j := &judge{e: e, known: map[[2]int]stand{}}
	for i := range e.Q.Vectors {
		j.questions = append(j.questions, e.V.Question(i))
	}
	return j
}

func (j *judge) stand(question, card int) stand {
	j.mu.Lock()
	defer j.mu.Unlock()
	key := [2]int{question, card}
	s, ok := j.known[key]
	if !ok {
		s = stand{j.e.S.Card(card).Site, data.Dot(j.questions[question], j.e.V.Of(card))}
		j.known[key] = s
	}
	return s
}

// rounding is how far a likeness may be off. pgvector adds up 768 numbers of 32
// bits, and here they have 64.
const rounding = 1e-5

// answer checks one answer. With full it also has to have all 10 cards.
func (j *judge) answer(question int, got []query.VectorMatch, full bool) {
	site, last := j.e.Q.Vectors[question].Site, math.Inf(1)
	seen := map[string]bool{}
	for _, hit := range got {
		n := numberOf(hit.ID)
		must.Right(n >= 0 && n < j.e.S.BigCards() && hit.ID == data.CardID(n), "%q isn't a card of this workspace", hit.ID)
		must.Right(!seen[hit.ID], "%s came back twice", hit.ID)
		seen[hit.ID] = true
		card := j.stand(question, n)
		must.Right(card.site == site, "%s is of %s, and the question was about %s", hit.ID, card.site, site)
		must.Right(card.like <= last+rounding, "%s is closer than the one before it, %.6f after %.6f", hit.ID, card.like, last)
		last = card.like
	}
	must.Right(len(got) <= data.Nearest, "%d cards came back, and %d were asked for", len(got), data.Nearest)
	// Fewer isn't wrong. The search was set too low to be of use.
	must.True(!full || len(got) == data.Nearest, "%d cards came back, and there should be %d", len(got), data.Nearest)
	for _, hit := range got {
		like := j.stand(question, numberOf(hit.ID)).like
		must.Right(math.Abs(hit.Score-like) <= rounding, "%s is said to be %.6f alike, and it's %.6f", hit.ID, hit.Score, like)
	}
}

// inBoardOrder lists the cards of a board the way the board shows them.
func inBoardOrder(s data.Size, board int) []string {
	cards := make([]data.Card, data.CardsPerBoard)
	for i := range cards {
		cards[i] = s.Card(board*data.CardsPerBoard + i)
	}
	slices.SortStableFunc(cards, func(a, b data.Card) int { return strings.Compare(a.Lane, b.Lane) }) // they're made in order of position
	out := make([]string, len(cards))
	for i, c := range cards {
		out[i] = c.ID
	}
	return out
}

// tally counts how many of the right things came back, over all the answers
// of a row. Each question counts the same, however often it was asked.
type tally struct {
	mu    sync.Mutex
	of    map[int64]*counts // by question
	least float64           // the share that the worst answer had
	whole int
	all   int
	sizes int
}

// counts are whole numbers, so that 380 of 400 is exactly 95%.
type counts struct{ right, wanted int64 }

func newTally() *tally { return &tally{of: map[int64]*counts{}, least: 1} }

// add counts one answer. An answer that has more than most things, or one of
// them twice, is wrong whatever else is in it.
func (t *tally) add(question int64, got, want []string, most int) {
	must.Right(len(got) <= most, "%d things came back and %d is the most", len(got), most)
	must.Right(len(slices.Compact(slices.Sorted(slices.Values(got)))) == len(got), "something came back twice: %v", got)
	t.mu.Lock()
	defer t.mu.Unlock()
	q, ok := t.of[question]
	if !ok {
		q = &counts{}
		t.of[question] = q
	}
	q.right += int64(rightOnes(got, want))
	q.wanted += int64(len(want))
	t.least = min(t.least, share(got, want))
	t.all++
	t.sizes += len(got)
	if len(got) == most {
		t.whole++
	}
}

// found is the share of the right things that came back, and full the share
// of the answers that had as many things as were asked for.
func (t *tally) found() (found, full float64) {
	t.mu.Lock()
	defer t.mu.Unlock()
	must.True(t.all > 0, "nothing was asked")
	sum := new(big.Rat) // no rounding before the end
	for _, q := range t.of {
		sum.Add(sum, big.NewRat(q.right, q.wanted))
	}
	found, _ = sum.Quo(sum, big.NewRat(int64(len(t.of)), 1)).Float64()
	return found, float64(t.whole) / float64(t.all)
}

// worst is the share of the right things that the worst answer had. An average
// can hide a question that never gets an answer.
func (t *tally) worst() float64 {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.least
}

// size is how many things an answer had on average.
func (t *tally) size() float64 {
	t.mu.Lock()
	defer t.mu.Unlock()
	return float64(t.sizes) / float64(max(t.all, 1))
}
