package data

import (
	"bufio"
	"crypto/sha256"
	"encoding/binary"
	"encoding/csv"
	"encoding/hex"
	"encoding/json"
	"io"
	"iter"
	"math"
	"os"
	"path/filepath"
	"strconv"

	"lotaki.dev/bench/fabriq/internal/must"
)

// Table is one kind of row, as text.
type Table struct {
	Name    string
	Columns []string
	Rows    iter.Seq[[]string]
}

func count(n int) iter.Seq[int] {
	return func(yield func(int) bool) {
		for i := range n {
			if !yield(i) {
				return
			}
		}
	}
}

// rows makes a row for each number.
func rows(from iter.Seq[int], row func(int) []string) iter.Seq[[]string] {
	return func(yield func([]string) bool) {
		for i := range from {
			if !yield(row(i)) {
				return
			}
		}
	}
}

func digits[N int | int64](n N) string { return strconv.FormatInt(int64(n), 10) }

func decimal(f float64) string { return strconv.FormatFloat(f, 'f', -1, 64) }

// MemberRows is the table of members. On this table and the next three the
// first three columns are the ones fabriq wants on every table.
func (s Size) MemberRows() Table {
	return Table{"members", []string{"id", "tenant_id", "version", "email", "name"}, func(yield func([]string) bool) {
		for w := range s.Workspaces {
			for m := range s.MembersIn(w) {
				id := MemberID(w, m)
				if !yield([]string{id, Tenant(w), "1", id + "@example.test", Word(m) + " " + Word(w)}) {
					return
				}
			}
		}
	}}
}

// BoardRows is the table of boards.
func (s Size) BoardRows() Table {
	return Table{"boards", []string{"id", "tenant_id", "version", "name"}, rows(count(s.Boards), func(b int) []string {
		return []string{BoardID(b), Tenant(s.WorkspaceOf(b)), "1", "Board " + Word(b)}
	})}
}

// CardRows is the table of cards.
func (s Size) CardRows() Table {
	columns := []string{
		"id", "tenant_id", "version", "board", "lane", "position", "title", "body",
		"assignee", "site", "kind", "due", "blocked_by",
	}
	return Table{"cards", columns, rows(count(s.Cards()), func(i int) []string {
		c := s.Card(i)
		return []string{
			c.ID, Tenant(c.Workspace), "1", c.Board, c.Lane, digits(c.Position), c.Title, c.Body,
			c.Assignee, c.Site, c.Kind, digits(c.Due), c.BlockedBy,
		}
	})}
}

// CommentRows is the table of comments.
func (s Size) CommentRows() Table {
	columns := []string{"id", "tenant_id", "version", "card", "author", "body", "at"}
	return Table{"comments", columns, rows(count(s.Comments), func(i int) []string {
		card, author, body := s.CommentOn(i)
		w := s.WorkspaceOf(card / CardsPerBoard)
		return []string{"n" + digits(i), Tenant(w), "1", CardID(card), MemberID(w, author), body, digits(FirstDue + i)}
	})}
}

// Points is where the cards of workspace 0 are, in metres.
func (s Size) Points() Table {
	return Table{"points", []string{"card", "x", "y", "kind"}, rows(count(s.BigCards()), func(i int) []string {
		c := s.Card(i)
		return []string{c.ID, decimal(c.X), decimal(c.Y), c.Kind}
	})}
}

// ShareRows says which cards are shared with whom. "few" is the ordinary person
// and "many" is the one with many shares.
func (s Size) ShareRows() Table {
	return Table{"shares", []string{"card", "person"}, func(yield func([]string) bool) {
		few := s.SharedFew()
		for c := range s.BigCards() {
			if few[c] && !yield([]string{CardID(c), "few"}) {
				return
			}
			if s.Shared(c) && !yield([]string{CardID(c), "many"}) {
				return
			}
		}
	}}
}

// FolderRows is the table of folders.
func (s Size) FolderRows() Table {
	return Table{"folders", []string{"id", "parent", "name"}, rows(count(Folders), func(f int) []string {
		parent := ""
		if f > 0 {
			parent = FolderID((f - 1) / 2)
		}
		return []string{FolderID(f), parent, FolderID(f)}
	})}
}

// FileRows is the table of files.
func (s Size) FileRows() Table {
	return Table{"files", []string{"id", "folder", "name"}, rows(count(Folders*s.Files), func(i int) []string {
		f, n := i/s.Files, i%s.Files
		return []string{FileID(f, n), FolderID(f), FileName(f, n)}
	})}
}

// Readings is the table of sensor readings.
func (s Size) Readings() Table {
	each := s.ReadingsPerSensor()
	return Table{"readings", []string{"sensor", "at", "value"}, rows(count(s.Sensors*each), func(i int) []string {
		at, value := s.Reading(i%s.Sensors, i/s.Sensors)
		return []string{SensorID(i % s.Sensors), digits(at), decimal(value)}
	})}
}

// FactRows is one of several equal parts of the table for totals.
func (s Size) FactRows(part, parts int) Table {
	each := s.Facts / parts
	return Table{"facts", []string{"id", "grp", "team", "amount"}, rows(count(each), func(i int) []string {
		i += part * each
		g, t, a := Fact(i)
		return []string{digits(i), digits(g), digits(t), digits(a)}
	})}
}

// Tables lists all tables, with the one for totals last.
func (s Size) Tables() []Table {
	return []Table{
		s.MemberRows(), s.BoardRows(), s.CardRows(), s.CommentRows(), s.Points(), s.ShareRows(),
		s.FolderRows(), s.FileRows(), s.Readings(), s.FactRows(0, 1),
	}
}

// WriteCSV writes a table, with its header when head is true.
func WriteCSV(w io.Writer, t Table, head bool) (n int) {
	out := csv.NewWriter(w)
	if head {
		must.Do(out.Write(t.Columns))
	}
	for row := range t.Rows {
		must.Do(out.Write(row))
		n++
	}
	out.Flush()
	must.Do(out.Error())
	return n
}

// Manifest says what is in a folder of data.
type Manifest struct {
	Seed  uint64          `json:"seed"`
	Size  Size            `json:"size"`
	Dims  int             `json:"vector_length"`
	Files map[string]File `json:"files"`
}

// File is one file of a Manifest.
type File struct {
	Rows   int    `json:"rows"`
	Bytes  int64  `json:"bytes"`
	SHA256 string `json:"sha256"`
}

// Write writes everything into dir. The table for totals is large, so it is
// only written when facts is true.
func Write(dir string, s Size, facts bool) Manifest {
	must.Do(os.MkdirAll(dir, 0o755))
	m := Manifest{Seed: Seed, Size: s, Dims: Dims, Files: map[string]File{}}
	put := func(name string, body func(io.Writer) int) {
		f := must.Get(os.Create(filepath.Join(dir, name)))
		hash := sha256.New()
		out := bufio.NewWriterSize(io.MultiWriter(f, hash), 1<<20)
		n := body(out)
		must.Do(out.Flush())
		size := must.Get(f.Seek(0, io.SeekCurrent))
		must.Do(f.Close())
		m.Files[name] = File{Rows: n, Bytes: size, SHA256: hex.EncodeToString(hash.Sum(nil))}
	}
	tables := s.Tables()
	if !facts {
		tables = tables[:len(tables)-1]
	}
	for _, t := range tables {
		put(t.Name+".csv", func(w io.Writer) int { return WriteCSV(w, t, true) })
	}
	v := NewVectors()
	put("vectors.f32", func(w io.Writer) int {
		for c := range s.BigCards() {
			must.Get(w.Write(Raw(v.Of(c))))
		}
		return s.BigCards()
	})
	q := s.Ask(v)
	put("questions.json", func(w io.Writer) int { return writeJSON(w, q, len(q.Lists)) })
	put("question_vectors.f32", func(w io.Writer) int {
		for i := range q.Vectors {
			must.Get(w.Write(Raw(v.Question(i))))
		}
		return len(q.Vectors)
	})
	put("recall_vectors.f32", func(w io.Writer) int {
		for _, r := range q.Recalls {
			must.Get(w.Write(Raw(v.About(r.Number))))
		}
		return len(q.Recalls)
	})
	f := must.Get(os.Create(filepath.Join(dir, "manifest.json")))
	writeJSON(f, m, 0)
	must.Do(f.Close())
	return m
}

func writeJSON(w io.Writer, v any, n int) int {
	enc := json.NewEncoder(w)
	enc.SetIndent("", " ")
	must.Do(enc.Encode(v))
	return n
}

// Raw is a vector as 32-bit floats, lowest byte first.
func Raw(v []float32) []byte {
	out := make([]byte, 0, 4*len(v))
	for _, f := range v {
		out = binary.LittleEndian.AppendUint32(out, math.Float32bits(f))
	}
	return out
}
