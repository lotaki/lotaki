package data

import (
	"cmp"
	"math"
	"runtime"
	"slices"
	"strings"
	"sync"
)

// Page is how many rows a list shows.
const Page = 50

// Hits is how many rows a text search shows, and Nearest a vector search.
const (
	Hits    = 20
	Nearest = 10
)

// Radius is how far the search for near things looks, in metres.
const Radius = 1000

// OwnSite is the site of the person who has a role, some shares and a
// condition. They see the cards of that site and the ones shared with them.
var OwnSite = SiteName(1)

// Questions holds what is asked, together with the right answers. They are
// worked out here from the formulas, never from what fabriq says.
type Questions struct {
	Lists   []List   `json:"lists"`
	Texts   []Text   `json:"texts"`
	Vectors []Near   `json:"vectors"`
	Walks   []Walk   `json:"walks"`
	Points  []Place  `json:"points"`
	Own     []List   `json:"own"`
	All     []List   `json:"all"`
	Many    []List   `json:"many"`
	Folders []Folder `json:"folders"`
	Recalls []Recall `json:"recalls"`
}

// List asks for the first 50 cards of a site and a kind, latest due first.
// Own, All and Many leave the site out: there, access decides. All is for
// someone who may see every card.
type List struct {
	Site string   `json:"site,omitempty"`
	Kind string   `json:"kind"`
	Want []string `json:"want"`
}

// Text asks for cards of a kind with a word in them.
type Text struct {
	Word  string `json:"word"`
	Kind  string `json:"kind"`
	Total int    `json:"total"`
}

// Near asks for the 10 cards of a site that are closest to a vector.
type Near struct {
	Site string   `json:"site"`
	Want []string `json:"want"`
}

// Walk asks which cards wait for a card, within 2 and within 3 steps.
type Walk struct {
	Card  string   `json:"card"`
	Two   []string `json:"two"`
	Three []string `json:"three"`
}

// Place asks for the 50 closest cards of a kind within a kilometre.
type Place struct {
	X    float64  `json:"x"`
	Y    float64  `json:"y"`
	Kind string   `json:"kind"`
	Want []string `json:"want"`
}

// Folder asks for the first 50 files, by name, in or under a folder.
type Folder struct {
	Folder string   `json:"folder"`
	Want   []string `json:"want"`
}

// Recall asks for what is known about a card. The question is its title and a
// vector near the card's own. What should come back are the 10 cards closest to
// that vector, which includes the card, and the cards that wait for it.
type Recall struct {
	Number int      `json:"number"`
	Card   string   `json:"card"`
	Text   string   `json:"text"`
	Want   []string `json:"want"`
}

// Has says whether the card has the word in its title or body.
func (c Card) Has(word string) bool {
	return slices.Contains(strings.Fields(c.Title+" "+c.Body), word)
}

// Ask makes the questions and answers them.
func (s Size) Ask(v *Vectors) Questions {
	var q Questions
	cards := make([]Card, s.BigCards())
	for i := range cards {
		cards[i] = s.Card(i)
	}
	few := s.SharedFew()
	own := func(c Card) bool { return c.Site == OwnSite || few[c.Number] }
	many := func(c Card) bool { return s.Shared(c.Number) }
	for i := range s.Questions {
		site, kind := SiteName(Pick(i, 1, s.Sites)), Kinds[Pick(i, 2, len(Kinds))]
		q.Lists = append(q.Lists, List{site, kind, latest(cards, kind, func(c Card) bool { return c.Site == site })})
		q.Own = append(q.Own, List{"", kind, latest(cards, kind, own)})
		q.All = append(q.All, List{"", kind, latest(cards, kind, func(Card) bool { return true })})
		q.Many = append(q.Many, List{"", kind, latest(cards, kind, many)})

		word := Word(s.Words/10 + Pick(i, 3, s.Words/2))
		total := 0
		for _, c := range cards {
			if c.Kind == kind && c.Has(word) {
				total++
			}
		}
		q.Texts = append(q.Texts, Text{word, kind, total})

		// Only cards whose whole tree exists: 3 steps down is 125 times the
		// number and a bit more.
		start := Pick(i, 4, len(cards)/(Fan*Fan*Fan)-1)
		q.Walks = append(q.Walks, Walk{CardID(start), Waiting(start, 2), Waiting(start, 3)})

		at := Place{X: float64(1000 + Pick(i, 5, 18_000)), Y: float64(1000 + Pick(i, 6, 18_000)), Kind: kind}
		q.Points = append(q.Points, at.answer(cards))

		folder := Pick(i, 7, 1<<(Levels/2)-1) // one of the upper five levels
		q.Folders = append(q.Folders, Folder{FolderID(folder), s.firstFiles(folder)})

		// A card that has all of its waiting cards, so that every question
		// has something to find in the graph.
		about := cards[Pick(i, 8, (len(cards)-1)/Fan)]
		q.Recalls = append(q.Recalls, Recall{Number: about.Number, Card: about.ID, Text: about.Title})
	}
	narrow, wide := make([]asked, s.Questions), make([]asked, s.Questions)
	for i := range narrow {
		narrow[i] = asked{v.Question(i), SiteName(Pick(i, 1, s.Sites))}
		wide[i] = asked{v.About(q.Recalls[i].Number), ""}
	}
	for i, want := range nearest(cards, v, slices.Concat(narrow, wide)) {
		if i < len(narrow) {
			q.Vectors = append(q.Vectors, Near{narrow[i].site, want})
			continue
		}
		r := &q.Recalls[i-len(narrow)]
		r.Want = want
		for _, id := range Waiting(r.Number, 1) {
			if !slices.Contains(want, id) {
				r.Want = append(r.Want, id)
			}
		}
	}
	return q
}

func latest(cards []Card, kind string, sees func(Card) bool) []string {
	var in []Card
	for _, c := range cards {
		if c.Kind == kind && sees(c) {
			in = append(in, c)
		}
	}
	slices.SortFunc(in, func(a, b Card) int {
		return cmp.Or(cmp.Compare(b.Due, a.Due), cmp.Compare(a.ID, b.ID))
	})
	return ids(in, Page)
}

func ids(cards []Card, most int) []string {
	out := []string{}
	for _, c := range cards[:min(most, len(cards))] {
		out = append(out, c.ID)
	}
	return out
}

func (p Place) answer(cards []Card) Place {
	var in []Card
	far := func(c Card) float64 { return math.Hypot(c.X-p.X, c.Y-p.Y) }
	for _, c := range cards {
		if c.Kind == p.Kind && far(c) <= Radius {
			in = append(in, c)
		}
	}
	slices.SortFunc(in, func(a, b Card) int { return cmp.Compare(far(a), far(b)) })
	p.Want = ids(in, Page)
	return p
}

func (s Size) firstFiles(folder int) []string {
	type file struct{ id, name string }
	var in []file
	for _, f := range Under(folder) {
		for n := range s.Files {
			in = append(in, file{FileID(f, n), FileName(f, n)})
		}
	}
	slices.SortFunc(in, func(a, b file) int { return cmp.Compare(a.name, b.name) })
	out := []string{}
	for _, f := range in[:min(Page, len(in))] {
		out = append(out, f.id)
	}
	return out
}

// asked is a vector to look near, in one site or in all of them.
type asked struct {
	vector []float32
	site   string
}

// nearest compares every question with every card of its site, and gives the
// closest cards to each, the closest first.
func nearest(cards []Card, v *Vectors, questions []asked) [][]string {
	type hit struct {
		id   string
		like float64
	}
	found := make([][]hit, len(questions))
	var mu sync.Mutex
	var wg sync.WaitGroup
	workers := runtime.GOMAXPROCS(0)
	for w := range workers {
		wg.Go(func() {
			for n := w; n < len(cards); n += workers {
				vector := v.Of(cards[n].Number)
				for i, q := range questions {
					if q.site == "" || cards[n].Site == q.site {
						h := hit{cards[n].ID, Dot(q.vector, vector)}
						mu.Lock()
						found[i] = append(found[i], h)
						mu.Unlock()
					}
				}
			}
		})
	}
	wg.Wait()
	out := make([][]string, len(questions))
	for i := range out {
		slices.SortFunc(found[i], func(a, b hit) int { return cmp.Compare(b.like, a.like) })
		for _, h := range found[i][:Nearest] {
			out[i] = append(out[i], h.id)
		}
	}
	return out
}
