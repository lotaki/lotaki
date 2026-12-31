// Package data makes the test data. Every value is worked out from the seed
// and the number of the row, so nothing has to be kept in memory, any row can
// be asked for on its own, and another program can make the same rows. The
// README has the formulas.
package data

import (
	"fmt"
	"math"
	"strings"
)

// Seed is the fixed seed. Changing it makes different data.
const Seed uint64 = 20261229

// Size says how much data to make.
type Size struct {
	Name       string `json:"name"`
	Workspaces int    `json:"workspaces"`
	BigBoards  int    `json:"big_boards"` // boards in workspace 0
	Boards     int    `json:"boards"`     // boards in all workspaces
	BigMembers int    `json:"big_members"`
	Members    int    `json:"members"` // in each other workspace
	Comments   int    `json:"comments"`
	Words      int    `json:"words"` // how many different words there are
	Sites      int    `json:"sites"`
	Shares     int    `json:"shares"` // cards shared with one person
	Files      int    `json:"files_per_folder"`
	Sensors    int    `json:"sensors"`
	Every      int    `json:"seconds_between_readings"`
	Facts      int    `json:"facts"`
	Watchers   int    `json:"live_clients"`
	Idle       int    `json:"idle_tenants"`
	Typists    int    `json:"typists"`
	NewTenants int    `json:"new_tenants"` // added in each round
	Questions  int    `json:"questions"`
}

// CardsPerBoard is how many cards a board holds.
const CardsPerBoard = 200

// Small is for trying the tool out. Its numbers aren't results.
var Small = Size{
	Name: "small", Workspaces: 10, BigBoards: 16, Boards: 25, BigMembers: 100, Members: 20,
	Comments: 2_000, Words: 500, Sites: 4, Shares: 1_500, Files: 4, Sensors: 4, Every: 600,
	Facts: 200_000, Watchers: 200, Idle: 40, Typists: 10, NewTenants: 2, Questions: 8,
}

// Middle is a tenth of the plan, for a rehearsal before the long run.
var Middle = Size{
	Name: "middle", Workspaces: 100, BigBoards: 200, Boards: 500, BigMembers: 200, Members: 20,
	Comments: 50_000, Words: 2_000, Sites: 20, Shares: 20_000, Files: 98, Sensors: 10, Every: 60,
	Facts: 10_000_000, Watchers: 1_000, Idle: 1_000, Typists: 50, NewTenants: 4, Questions: 20,
}

// Full has the sizes of the plan: 1,000 workspaces and a million cards.
var Full = Size{
	Name: "full", Workspaces: 1_000, BigBoards: 1_000, Boards: 5_000, BigMembers: 500, Members: 20,
	Comments: 500_000, Words: 5_000, Sites: 50, Shares: 100_000, Files: 978, Sensors: 100, Every: 60,
	Facts: 100_000_000, Watchers: 10_000, Idle: 10_000, Typists: 50, NewTenants: 16, Questions: 40,
}

// ByName finds a size.
func ByName(name string) (Size, bool) {
	s, ok := map[string]Size{"small": Small, "middle": Middle, "full": Full}[name]
	return s, ok
}

// Mix is the last step of SplitMix64.
func Mix(z uint64) uint64 {
	z = (z ^ z>>30) * 0xbf58476d1ce4e5b9
	z = (z ^ z>>27) * 0x94d049bb133111eb
	return z ^ z>>31
}

// The streams keep the values of different things apart.
const (
	streamCard uint64 = iota + 1
	streamWord
	streamCentre
	streamVector
	streamComment
	streamReading
	streamFact
	streamQuestion
	streamAbout
)

const golden = 0x9e3779b97f4a7c15

// draw is the k-th random number of row i in a stream.
func draw(stream, i, k uint64) uint64 {
	return Mix(Mix(Mix(Seed+stream*golden)+i*golden) + k*golden)
}

// unit is draw as a number from 0 up to, but not including, 1.
func unit(stream, i, k uint64) float64 {
	return float64(draw(stream, i, k)>>11) / (1 << 53)
}

// Lanes and Kinds are the columns of a board and the kinds of card.
var (
	Lanes = []string{"todo", "doing", "review", "done"}
	Kinds = []string{"bug", "task", "idea", "chore", "epic", "spike", "audit", "visit"}
)

// FirstDue is the earliest due date, in seconds since 1970: 1 January 2026.
const FirstDue = 1767225600

// Tenant is the name of a workspace.
func Tenant(w int) string { return fmt.Sprintf("w%04d", w) }

// MemberID, BoardID and CardID name rows. Boards and cards are numbered
// through all workspaces, members within one.
func MemberID(w, m int) string { return fmt.Sprintf("m%04d%05d", w, m) }

// BoardID names a board.
func BoardID(b int) string { return fmt.Sprintf("b%06d", b) }

// CardID names a card.
func CardID(c int) string { return fmt.Sprintf("c%08d", c) }

// SiteName names a site.
func SiteName(s int) string { return fmt.Sprintf("site%02d", s) }

// Cards is how many cards there are.
func (s Size) Cards() int { return s.Boards * CardsPerBoard }

// BigCards is how many cards workspace 0 has.
func (s Size) BigCards() int { return s.BigBoards * CardsPerBoard }

// MembersIn is how many members a workspace has.
func (s Size) MembersIn(w int) int {
	if w == 0 {
		return s.BigMembers
	}
	return s.Members
}

// BoardsIn lists the boards of a workspace. Workspace 0 has the first ones
// and the others take turns.
func (s Size) BoardsIn(w int) []int {
	var out []int
	if w == 0 {
		for b := range s.BigBoards {
			out = append(out, b)
		}
		return out
	}
	for b := s.BigBoards + w - 1; b < s.Boards; b += s.Workspaces - 1 {
		out = append(out, b)
	}
	return out
}

// WorkspaceOf is the workspace of a board.
func (s Size) WorkspaceOf(b int) int {
	if b < s.BigBoards {
		return 0
	}
	return 1 + (b-s.BigBoards)%(s.Workspaces-1)
}

// Card is one card of the task board.
type Card struct {
	Number    int
	Workspace int
	ID        string
	Board     string
	Lane      string
	Position  int64
	Title     string
	Body      string
	Assignee  string
	Site      string
	Kind      string
	Due       int64
	BlockedBy string  // the card that has to be done first, or ""
	X, Y      float64 // metres, in a square of 20 km
}

// Card makes card number c.
func (s Size) Card(c int) Card {
	b, in := c/CardsPerBoard, c%CardsPerBoard
	w, i := s.WorkspaceOf(b), uint64(c)
	card := Card{
		Number: c, Workspace: w, ID: CardID(c), Board: BoardID(b),
		Lane:     Lanes[draw(streamCard, i, 0)%uint64(len(Lanes))],
		Position: int64(in+1) * 1024,
		Title:    s.text(i, 100, 4),
		Body:     s.text(i, 200, 30),
		Assignee: MemberID(w, int(draw(streamCard, i, 1)%uint64(s.MembersIn(w)))),
		Site:     SiteName(int(draw(streamCard, i, 2) % uint64(s.Sites))),
		Kind:     Kinds[draw(streamCard, i, 3)%uint64(len(Kinds))],
		Due:      FirstDue + int64(draw(streamCard, i, 4)%(365*86400)),
		X:        unit(streamCard, i, 5) * 20_000,
		Y:        unit(streamCard, i, 6) * 20_000,
	}
	if w == 0 && c > 0 {
		card.BlockedBy = CardID((c - 1) / Fan)
	}
	return card
}

// Fan is how many cards wait for each card in workspace 0. So 2 steps from a
// card reach 30 others and 3 steps reach 155.
const Fan = 5

// Waiting lists the cards that wait for card c within some steps.
func Waiting(c, steps int) []string {
	var out []string
	level := []int{c}
	for range steps {
		var next []int
		for _, p := range level {
			for k := 1; k <= Fan; k++ {
				next = append(next, p*Fan+k)
				out = append(out, CardID(p*Fan+k))
			}
		}
		level = next
	}
	return out
}

const (
	consonants = "bdfgklmnprtvwz"
	vowels     = "aou"
)

// Word spells word number n. All words are different.
func Word(n int) string {
	var out strings.Builder
	for range 3 {
		out.WriteByte(consonants[n%len(consonants)])
		n /= len(consonants)
		out.WriteByte(vowels[n%len(vowels)])
		n /= len(vowels)
	}
	return out.String()
}

// text makes n words, where low numbered words are more common.
func (s Size) text(i, from uint64, n int) string {
	words := make([]string, n)
	for k := range words {
		u := unit(streamWord, i, from+uint64(k))
		words[k] = Word(int(u * u * float64(s.Words)))
	}
	return strings.Join(words, " ")
}

// Dims is the length of a vector. fabriq has no other.
const Dims = 768

// centres is how many groups the vectors fall into.
const centres = 200

// Centre makes the middle of a group.
func Centre(g int) []float32 {
	v := make([]float32, Dims)
	for k := range v {
		v[k] = float32(normal(streamCentre, uint64(g), uint64(k)))
	}
	return v
}

// normal is a number from the normal distribution, by Box and Muller.
func normal(stream, i, k uint64) float64 {
	u := 1 - unit(stream, i, 2*k)
	return math.Sqrt(-2*math.Log(u)) * math.Cos(2*math.Pi*unit(stream, i, 2*k+1))
}

// Vectors makes vectors. It keeps the middles, which are used all the time.
type Vectors struct{ centre [centres][]float32 }

// NewVectors gets the middles ready.
func NewVectors() *Vectors {
	var v Vectors
	for g := range v.centre {
		v.centre[g] = Centre(g)
	}
	return &v
}

// Of makes the vector of a card: near the middle of its group, length 1.
func (v *Vectors) Of(card int) []float32 { return v.near(streamVector, uint64(card), 0.9) }

// Question makes the vector of a question, which is near a group too.
func (v *Vectors) Question(q int) []float32 { return v.near(streamQuestion, uint64(q), 0.9) }

// About makes the vector of a question about a card. It's closer to that card
// than to any other, but it isn't the card's own.
func (v *Vectors) About(card int) []float32 {
	out := v.Of(card)
	for k := range out {
		out[k] += float32(0.5 / math.Sqrt(Dims) * normal(streamAbout, uint64(card), uint64(k)))
	}
	return unitLength(out)
}

func (v *Vectors) near(stream, i uint64, noise float64) []float32 {
	middle := v.centre[draw(stream, i, 1<<20)%centres]
	out := make([]float32, Dims)
	for k := range out {
		out[k] = middle[k] + float32(noise*normal(stream, i, uint64(k)))
	}
	return unitLength(out)
}

// unitLength scales a vector in place, so that its length is 1.
func unitLength(v []float32) []float32 {
	var sum float64
	for _, f := range v {
		sum += float64(f) * float64(f)
	}
	scale := float32(1 / math.Sqrt(sum))
	for k := range v {
		v[k] *= scale
	}
	return v
}

// Dot is how alike two vectors of length 1 are.
func Dot(a, b []float32) float64 {
	var sum float32
	for k := range a {
		sum += a[k] * b[k]
	}
	return float64(sum)
}

// Levels is how deep the folders go. Every folder but the deepest has two
// folders in it, so there are 1,023.
const Levels = 10

// Folders is how many folders there are.
const Folders = 1<<Levels - 1

// FolderID names folder f. Its two folders are 2f+1 and 2f+2.
func FolderID(f int) string { return fmt.Sprintf("d%04d", f) }

// FileID names a file in folder f.
func FileID(f, n int) string { return fmt.Sprintf("f%04d%04d", f, n) }

// FileName is what a file is called. Sorted by name, files of different
// folders are mixed.
func FileName(f, n int) string {
	return fmt.Sprintf("%016x.txt", Mix(uint64(f)<<32|uint64(n)))
}

// Under lists folder f and every folder below it.
func Under(f int) []int {
	out := []int{f}
	for i := 0; i < len(out); i++ {
		if left := 2*out[i] + 1; left < Folders {
			out = append(out, left, left+1)
		}
	}
	return out
}

// Shared says whether card c of workspace 0 is one of those shared with the
// person who has many shares. Every second card is, until there are enough.
func (s Size) Shared(c int) bool { return c%2 == 0 && c/2 < s.Shares && c < s.BigCards() }

// FewShares is how many cards are shared with an ordinary person.
const FewShares = 200

// SharedFew lists the cards shared with the ordinary person.
func (s Size) SharedFew() map[int]bool {
	out := map[int]bool{}
	for k := uint64(0); len(out) < FewShares; k++ {
		out[int(draw(streamQuestion, 1<<30, k)%uint64(s.BigCards()))] = true
	}
	return out
}

// Days is how many days of readings there are.
const Days = 30

// SensorID names a sensor.
func SensorID(n int) string { return fmt.Sprintf("s%04d", n) }

// ReadingsPerSensor is how many readings a sensor has.
func (s Size) ReadingsPerSensor() int { return Days * 86400 / s.Every }

// Reading makes reading r of a sensor: the time in seconds and the value.
func (s Size) Reading(sensor, r int) (at int64, value float64) {
	wave := 5 * math.Sin(2*math.Pi*float64(r*s.Every%86400)/86400)
	noise := unit(streamReading, uint64(sensor)<<32|uint64(r), 0)
	return FirstDue + int64(r*s.Every), math.Round((20+wave+noise)*1000) / 1000
}

// Groups and Teams are the columns that totals are grouped and filtered by.
const (
	Groups = 50
	Teams  = 100
)

// Fact makes row i of the table for totals. Someone who can see half the rows
// sees teams below 50.
func Fact(i int) (group, team, amount int) {
	d := draw(streamFact, uint64(i), 0)
	return int(d % Groups), int(d >> 16 % Teams), int(d >> 40 % 10_000)
}

// CommentOn makes comment i: its card and author, and what it says.
func (s Size) CommentOn(i int) (card, author int, body string) {
	card = int(draw(streamComment, uint64(i), 0) % uint64(s.Cards()))
	members := s.MembersIn(s.WorkspaceOf(card / CardsPerBoard))
	return card, int(draw(streamComment, uint64(i), 1) % uint64(members)), s.text(uint64(i), 300, 12)
}

// Pick is the k-th random number below n for question q.
func Pick(q, k, n int) int { return int(draw(streamQuestion, uint64(q), uint64(k)) % uint64(n)) }
