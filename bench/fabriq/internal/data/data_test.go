package data

import (
	"bytes"
	"cmp"
	"encoding/binary"
	"encoding/csv"
	"encoding/json"
	"iter"
	"math"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// tiny is just large enough for every question to have an answer.
var tiny = func() Size {
	s := Small
	s.Name, s.Workspaces, s.BigBoards, s.Boards, s.Comments = "tiny", 4, 2, 6, 50
	s.Shares, s.Files, s.Sensors, s.Every, s.Facts, s.Questions, s.Sites = 150, 2, 2, 86400, 1000, 4, 2
	return s
}()

// The formulas are in the README and another program has to give the same
// values, so changing one of these is changing the data. These values come
// from a second version of the formulas, written in Python.
func TestTheDataNeverChanges(t *testing.T) {
	if got := Mix(1); got != 0x5692161d100b05e5 {
		t.Errorf("Mix(1) is %#x", got)
	}
	c := Small.Card(7)
	got := strings.Join([]string{c.ID, c.Board, c.Lane, c.Assignee, c.Site, c.Kind, c.BlockedBy, c.Title}, " ")
	if want := "c00000007 b000000 review m000000024 site02 chore c00000001 dogaba falaba wokaba mafaba"; got != want {
		t.Errorf("card 7 is\n%s, want\n%s", got, want)
	}
	if g, team, amount := Fact(12345); [3]int{g, team, amount} != [3]int{19, 85, 9510} {
		t.Errorf("fact 12345 is %d %d %d", g, team, amount)
	}
}

// pinned has the SHA-256 of every file of the small size. The other sizes come
// from the same code. If one of these changes, everything measured before has
// to be measured again.
var pinned = map[string]string{
	"boards.csv":           "60b81965f11c60f7f13361497bd62786cba5e7090c92c948ec487725ce18c941",
	"cards.csv":            "91bbeaa3688ceb15179ccca401889e3909a046f2f50514766afe9d484e990563",
	"comments.csv":         "4f8b01fcd56a5ceb7b2965785738c387dc5881c056743239a7c7b3b112c5e62e",
	"facts.csv":            "d02ee2ef7fab543a5a52f041f13bbe89406cd6185feaf30d83bc10e883545ed2",
	"files.csv":            "bc80468063a5a6bca6949f24d5585e480281ff5d4308bfb1299dce1f8e314485",
	"folders.csv":          "0699fb67bd271c389bf516336d563d30b03730316b99fdb514f28988713bcc23",
	"members.csv":          "75aa42f98e24c03aee47f2e1339be870e6a27fe71b6e3939f77c36a5426a8f7e",
	"points.csv":           "399122e85c3957c73051a9560bb456a4e05294366a1589774f565761831e70bd",
	"question_vectors.f32": "0ff43cab9e58a3887bae3f912792879decab1128d3b98d8ae98e584b4a9bc033",
	"questions.json":       "c4c32038f0f7e4099875693da8e76ce13cef4b7dffbcd01ffac23aa031ddf1ee",
	"readings.csv":         "789bdce4799b89aac68530548e03e312b7e22fcaeceb629583299dee8018d56c",
	"recall_vectors.f32":   "53483b69de275ed164f2ee7139e246f43d5c0334851a058f08c5e33c6e45bdc7",
	"shares.csv":           "c08da8e072b48b8fc2068a22e7759cc5bd208c97c1c22eec2f50d36a0d14d3d8",
	"vectors.f32":          "1e7f69782398f5a47fd384ac6e180e761778b18a1d0857f2a496b11c77a61ab9",
}

func TestEveryFileIsPinned(t *testing.T) {
	m := Write(t.TempDir(), Small, true)
	for name, f := range m.Files {
		if pinned[name] != f.SHA256 {
			t.Errorf("%s has changed: %s", name, f.SHA256)
		}
	}
	if len(m.Files) != len(pinned) {
		t.Errorf("%d files and %d pinned ones", len(m.Files), len(pinned))
	}
}

func TestSizes(t *testing.T) {
	for name, want := range map[string]Size{"small": Small, "middle": Middle, "full": Full} {
		if s, ok := ByName(name); !ok || s != want {
			t.Errorf("%s gave %+v", name, s)
		}
	}
	if _, ok := ByName("huge"); ok {
		t.Error("there is no size huge")
	}
	if Full.Workspaces != 1_000 || Full.Cards() != 1_000_000 || Full.Facts != 100_000_000 || Folders*Full.Files < 1_000_000 {
		t.Errorf("the full size isn't the plan's: %+v", Full)
	}
	for _, s := range []Size{tiny, Small, Middle, Full} {
		n := 0
		for w := range s.Workspaces {
			boards := s.BoardsIn(w)
			n += len(boards)
			if len(boards) == 0 {
				t.Errorf("%s: workspace %d has no board", s.Name, w)
			}
			for _, b := range boards {
				if s.WorkspaceOf(b) != w {
					t.Errorf("%s: board %d is in %d and %d", s.Name, b, w, s.WorkspaceOf(b))
				}
			}
		}
		if n != s.Boards {
			t.Errorf("%s: %d boards are in a workspace, of %d", s.Name, n, s.Boards)
		}
		if s.Words > len(consonants)*len(consonants)*len(consonants)*len(vowels)*len(vowels)*len(vowels) {
			t.Errorf("%s: there aren't that many words", s.Name)
		}
	}
}

func TestWordsAreDifferent(t *testing.T) {
	seen := map[string]bool{}
	for n := range Full.Words {
		seen[Word(n)] = true
	}
	if len(seen) != Full.Words {
		t.Errorf("%d different words of %d", len(seen), Full.Words)
	}
}

func TestVectors(t *testing.T) {
	v := NewVectors()
	a, b := v.Of(3), v.Of(3)
	if !slices.Equal(a, b) || slices.Equal(a, v.Of(4)) || slices.Equal(a, v.Question(3)) {
		t.Error("a vector has to depend on its number and kind only")
	}
	if like := Dot(a, a); math.Abs(like-1) > 1e-5 || len(a) != Dims {
		t.Errorf("length %v with %d numbers", like, len(a))
	}
	about := v.About(3)
	if like := Dot(a, about); like < 0.85 || like > 0.95 || math.Abs(Dot(about, about)-1) > 1e-5 {
		t.Errorf("the question about a card is %v like the card", like)
	}
	raw := Raw(a)
	if len(raw) != 4*Dims || math.Float32frombits(binary.LittleEndian.Uint32(raw[4:])) != a[1] {
		t.Error("Raw isn't 32-bit floats, lowest byte first")
	}
}

func TestTreeAndFolders(t *testing.T) {
	if got := Waiting(0, 2); len(got) != 30 || got[0] != CardID(1) || got[29] != CardID(30) {
		t.Errorf("two steps from card 0: %v", got)
	}
	for _, id := range Waiting(1, 1) {
		var c Card
		for i := range tiny.BigCards() {
			if CardID(i) == id {
				c = tiny.Card(i)
			}
		}
		if c.BlockedBy != CardID(1) {
			t.Errorf("%s waits for %q", id, c.BlockedBy)
		}
	}
	if n := len(Under(0)); n != Folders {
		t.Errorf("%d folders under the top one", n)
	}
	if got := Under(Folders - 1); len(got) != 1 {
		t.Errorf("the deepest folder has %v in it", got)
	}
}

// The answers are checked against the rows as text, which is what the other
// program loads.
func TestAnswers(t *testing.T) {
	cards := map[string][]string{}
	for r := range tiny.CardRows().Rows {
		if r[1] == Tenant(0) {
			cards[r[0]] = r
		}
	}
	few, many := map[string]bool{}, map[string]bool{}
	for r := range tiny.ShareRows().Rows {
		map[string]map[string]bool{"few": few, "many": many}[r[1]][r[0]] = true
	}
	if len(few) != FewShares || len(many) != tiny.Shares {
		t.Fatalf("%d and %d shares", len(few), len(many))
	}
	first := func(sees func(id string, r []string) bool) []string {
		ids := []string{}
		for id, r := range cards {
			if sees(id, r) {
				ids = append(ids, id)
			}
		}
		slices.SortFunc(ids, func(a, b string) int { return cmp.Or(cmp.Compare(cards[b][11], cards[a][11]), cmp.Compare(a, b)) })
		return ids[:min(Page, len(ids))]
	}
	v := NewVectors()
	q := tiny.Ask(v)
	for i, l := range q.Lists {
		if want := first(func(_ string, r []string) bool { return r[9] == l.Site && r[10] == l.Kind }); !slices.Equal(l.Want, want) {
			t.Errorf("list %d: %v, want %v", i, l.Want, want)
		}
		own := q.Own[i]
		if want := first(func(id string, r []string) bool { return r[10] == own.Kind && (r[9] == OwnSite || few[id]) }); !slices.Equal(own.Want, want) {
			t.Errorf("own %d: %v, want %v", i, own.Want, want)
		}
		all := q.Many[i]
		if want := first(func(id string, r []string) bool { return r[10] == all.Kind && many[id] }); !slices.Equal(all.Want, want) {
			t.Errorf("many %d: %v, want %v", i, all.Want, want)
		}
		whole := q.All[i]
		if want := first(func(_ string, r []string) bool { return r[10] == whole.Kind }); !slices.Equal(whole.Want, want) {
			t.Errorf("all %d: %v, want %v", i, whole.Want, want)
		}
		text, total := q.Texts[i], 0
		for _, r := range cards {
			if r[10] == text.Kind && slices.Contains(strings.Fields(r[6]+" "+r[7]), text.Word) {
				total++
			}
		}
		if text.Total != total {
			t.Errorf("text %d: %d, want %d", i, text.Total, total)
		}
		if len(q.Walks[i].Two) != 30 || len(q.Walks[i].Three) != 155 || cards[q.Walks[i].Three[154]] == nil {
			t.Errorf("walk %d leaves the data: %+v", i, q.Walks[i])
		}
		// The closest cards again, by comparing with all of them, and then the
		// ones that wait for the card.
		about := q.Recalls[i]
		asked, like, want := v.About(about.Number), map[string]float64{}, []string{}
		for n := range tiny.BigCards() {
			like[CardID(n)] = Dot(asked, v.Of(n))
			want = append(want, CardID(n))
		}
		slices.SortFunc(want, func(a, b string) int { return cmp.Compare(like[b], like[a]) })
		want = want[:Nearest]
		for id, r := range cards {
			if r[12] == about.Card && !slices.Contains(want, id) {
				want = append(want, id)
			}
		}
		if cards[about.Card][6] != about.Text || want[0] != about.Card ||
			!slices.Equal(about.Want[:Nearest], want[:Nearest]) || !slices.Equal(slices.Sorted(slices.Values(about.Want)), slices.Sorted(slices.Values(want))) {
			t.Errorf("recall %d: %+v, want %v", i, about, want)
		}
		if len(q.Folders[i].Want) == 0 || len(q.Vectors[i].Want) != Nearest || cards[q.Vectors[i].Want[0]][9] != q.Vectors[i].Site {
			t.Errorf("folder or vector %d: %+v %+v", i, q.Folders[i], q.Vectors[i])
		}
	}
	at := Place{X: 5000, Y: 5000, Kind: "bug"}.answer([]Card{
		{ID: "edge", Kind: "bug", X: 6000, Y: 5000}, {ID: "near", Kind: "bug", X: 5001, Y: 5000},
		{ID: "out", Kind: "bug", X: 6000.1, Y: 5000}, {ID: "task", Kind: "task", X: 5000, Y: 5000},
	})
	if !slices.Equal(at.Want, []string{"near", "edge"}) {
		t.Errorf("near things: %v", at.Want)
	}
}

func TestEveryTableStopsWhenTold(t *testing.T) {
	for _, table := range tiny.Tables() {
		n := 0
		for row := range table.Rows {
			if len(row) != len(table.Columns) {
				t.Errorf("%s: %d values for %d columns", table.Name, len(row), len(table.Columns))
			}
			if n++; n == 3 {
				break
			}
		}
		if n != 3 {
			t.Errorf("%s has only %d rows", table.Name, n)
		}
	}
	// Both kinds of share can be the last one that's wanted.
	for want := range 200 {
		next, stop := iter.Pull(tiny.ShareRows().Rows)
		for range want {
			next()
		}
		stop()
	}
	for range count(5) {
		break
	}
}

func TestPartsOfTheFacts(t *testing.T) {
	var whole, parts [][]string
	for r := range tiny.FactRows(0, 1).Rows {
		whole = append(whole, r)
	}
	for p := range 4 {
		for r := range tiny.FactRows(p, 4).Rows {
			parts = append(parts, r)
		}
	}
	if len(whole) != tiny.Facts || !slices.EqualFunc(whole, parts, slices.Equal) {
		t.Errorf("%d rows whole and %d in parts", len(whole), len(parts))
	}
}

func TestWrite(t *testing.T) {
	dir := filepath.Join(t.TempDir(), "new")
	m := Write(dir, tiny, true)
	again := Write(t.TempDir(), tiny, false)
	if _, there := again.Files["facts.csv"]; there || len(again.Files) != len(m.Files)-1 {
		t.Errorf("the table for totals was written: %v", again.Files)
	}
	for name, f := range again.Files {
		if m.Files[name] != f {
			t.Errorf("%s isn't the same twice", name)
		}
	}
	for _, table := range tiny.Tables() {
		text, err := os.ReadFile(filepath.Join(dir, table.Name+".csv"))
		if err != nil {
			t.Fatal(err)
		}
		rows, err := csv.NewReader(bytes.NewReader(text)).ReadAll()
		if err != nil || !slices.Equal(rows[0], table.Columns) || len(rows) != m.Files[table.Name+".csv"].Rows+1 {
			t.Errorf("%s: %v, %d lines", table.Name, err, len(rows))
		}
		if m.Files[table.Name+".csv"].Bytes != int64(len(text)) {
			t.Errorf("%s: the manifest has the wrong size", table.Name)
		}
	}
	if raw, _ := os.ReadFile(filepath.Join(dir, "vectors.f32")); len(raw) != tiny.BigCards()*4*Dims {
		t.Errorf("vectors.f32 has %d bytes", len(raw))
	}
	var q Questions
	text, _ := os.ReadFile(filepath.Join(dir, "questions.json"))
	if err := json.Unmarshal(text, &q); err != nil || len(q.Lists) != tiny.Questions {
		t.Errorf("questions.json: %v", err)
	}
	var back Manifest
	text, _ = os.ReadFile(filepath.Join(dir, "manifest.json"))
	if err := json.Unmarshal(text, &back); err != nil || back.Seed != Seed || back.Size != tiny || len(back.Files) != len(m.Files) {
		t.Errorf("manifest.json: %v %+v", err, back)
	}
}
