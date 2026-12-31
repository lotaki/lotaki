// Package stack puts fabriq together the way its docs say, for a task board:
// the containers, the tables, the data, the settings and the worker.
package stack

import (
	"time"

	"github.com/xraph/fabriq/core/registry"
	"github.com/xraph/fabriq/domain"
	"github.com/xraph/grove"

	"lotaki.dev/bench/fabriq/internal/must"
)

// Member is a person in a workspace.
type Member struct {
	grove.BaseModel `grove:"table:bench_members"`

	ID       string `grove:"id,pk" json:"id"`
	TenantID string `grove:"tenant_id,notnull" json:"tenant_id"`
	Version  int64  `grove:"version,notnull" json:"version"`
	Email    string `grove:"email,notnull" json:"email"`
	Name     string `grove:"name,notnull" json:"name"`
}

// Board is one task board.
type Board struct {
	grove.BaseModel `grove:"table:bench_boards"`

	ID       string `grove:"id,pk" json:"id"`
	TenantID string `grove:"tenant_id,notnull" json:"tenant_id"`
	Version  int64  `grove:"version,notnull" json:"version"`
	Name     string `grove:"name,notnull" json:"name"`
}

// Card is one card on a board.
type Card struct {
	grove.BaseModel `grove:"table:bench_cards"`

	ID        string `grove:"id,pk" json:"id"`
	TenantID  string `grove:"tenant_id,notnull" json:"tenant_id"`
	Version   int64  `grove:"version,notnull" json:"version"`
	Board     string `grove:"board,notnull" json:"board"`
	Lane      string `grove:"lane,notnull" json:"lane"`
	Position  int64  `grove:"position,notnull" json:"position"`
	Title     string `grove:"title,notnull" json:"title"`
	Body      string `grove:"body,notnull" json:"body"`
	Assignee  string `grove:"assignee,notnull" json:"assignee"`
	Site      string `grove:"site,notnull" json:"site"`
	Kind      string `grove:"kind,notnull" json:"kind"`
	Due       int64  `grove:"due,notnull" json:"due"`
	BlockedBy string `grove:"blocked_by" json:"blocked_by"`
}

// Comment is a remark on a card.
type Comment struct {
	grove.BaseModel `grove:"table:bench_comments"`

	ID       string `grove:"id,pk" json:"id"`
	TenantID string `grove:"tenant_id,notnull" json:"tenant_id"`
	Version  int64  `grove:"version,notnull" json:"version"`
	Card     string `grove:"card,notnull" json:"card"`
	Author   string `grove:"author,notnull" json:"author"`
	Body     string `grove:"body,notnull" json:"body"`
	At       int64  `grove:"at,notnull" json:"at"`
}

// Registry describes the task board to fabriq. With cached true, cards are
// kept in fabriq's row cache, which an application has to ask for.
func Registry(cached bool) *registry.Registry {
	watch := []registry.Scope{registry.ByID, registry.ByTenant}
	card := registry.EntitySpec{
		Name: "card", Model: (*Card)(nil), GraphNode: "Card",
		// The graph only needs to know how cards hang together. Without this
		// list fabriq copies every column into it.
		GraphProps: []string{"id", "kind", "site"},
		Edges: []registry.EdgeSpec{
			{Field: "board", Rel: "ON_BOARD", Target: "board"},
			{Field: "assignee", Rel: "ASSIGNED_TO", Target: "member"},
			{Field: "blocked_by", Rel: "BLOCKED_BY", Target: "card"},
		},
		Search:    registry.SearchSpec{Index: "bench_cards", Fields: []string{"title", "body", "kind", "site"}},
		Subscribe: append([]registry.Scope{registry.ByField("board", "board")}, watch...),
		Live:      &registry.LiveSpec{Filterable: []string{"board", "assignee", "site", "kind"}, Sortable: []string{"position", "due"}, MaxWindow: 500},
	}
	if cached {
		card.Cache = &registry.CacheSpec{TTL: 10 * time.Minute}
	}
	reg := registry.New()
	for _, spec := range []registry.EntitySpec{
		card,
		{Name: "member", Model: (*Member)(nil), GraphNode: "Member", GraphProps: []string{"id"}, Subscribe: watch},
		{Name: "board", Model: (*Board)(nil), GraphNode: "Board", GraphProps: []string{"id"}, Subscribe: watch},
		{Name: "comment", Model: (*Comment)(nil), Subscribe: watch},
		{
			Name: "page", Kind: registry.KindDocument, Model: (*domain.Page)(nil), Subscribe: watch,
			CRDT: &registry.CRDTSpec{Engine: "grove-crdt", SnapshotEvery: 200, QuietWindow: 30 * time.Second},
		},
	} {
		must.Do(reg.Register(spec))
	}
	must.Do(reg.Validate())
	return reg
}

// tables makes the tables of the task board. A member's email is unique in a
// workspace, and cards have five indexes besides the key, which is what the
// row "update a row with 5 indexes" asks for.
func tables() []string {
	out := []string{
		`CREATE TABLE bench_members (id TEXT PRIMARY KEY, tenant_id TEXT NOT NULL, version BIGINT NOT NULL,
			email TEXT NOT NULL, name TEXT NOT NULL)`,
		`CREATE TABLE bench_boards (id TEXT PRIMARY KEY, tenant_id TEXT NOT NULL, version BIGINT NOT NULL,
			name TEXT NOT NULL)`,
		`CREATE TABLE bench_cards (id TEXT PRIMARY KEY, tenant_id TEXT NOT NULL, version BIGINT NOT NULL,
			board TEXT NOT NULL, lane TEXT NOT NULL, position BIGINT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL,
			assignee TEXT NOT NULL, site TEXT NOT NULL, kind TEXT NOT NULL, due BIGINT NOT NULL, blocked_by TEXT)`,
		`CREATE TABLE bench_comments (id TEXT PRIMARY KEY, tenant_id TEXT NOT NULL, version BIGINT NOT NULL,
			card TEXT NOT NULL, author TEXT NOT NULL, body TEXT NOT NULL, at BIGINT NOT NULL)`,
	}
	out = append(out, `CREATE TABLE bench_facts (id BIGINT NOT NULL, tenant_id TEXT NOT NULL DEFAULT 'w0000',
		grp INT NOT NULL, team INT NOT NULL, amount BIGINT NOT NULL)`)
	for _, t := range []string{"bench_members", "bench_boards", "bench_cards", "bench_comments", "bench_facts"} {
		out = append(out, ownRowsOnly(t)...)
	}
	return out
}

// ownRowsOnly keeps workspaces apart, in the form fabriq's docs give.
func ownRowsOnly(table string) []string {
	return []string{
		`ALTER TABLE ` + table + ` ENABLE ROW LEVEL SECURITY`,
		`ALTER TABLE ` + table + ` FORCE ROW LEVEL SECURITY`,
		`CREATE POLICY tenant_isolation ON ` + table + `
			USING (tenant_id = current_setting('app.tenant_id', true))
			WITH CHECK (tenant_id = current_setting('app.tenant_id', true))`,
	}
}

// indexes are made after the rows are in, because that's quicker.
var indexes = []string{
	`CREATE UNIQUE INDEX bench_members_email ON bench_members (tenant_id, email)`,
	`CREATE INDEX bench_boards_tenant ON bench_boards (tenant_id)`,
	`CREATE INDEX bench_cards_place ON bench_cards (tenant_id, board, lane, position)`,
	`CREATE INDEX bench_cards_assignee ON bench_cards (tenant_id, assignee)`,
	`CREATE INDEX bench_cards_site ON bench_cards (tenant_id, site, kind, due DESC, id)`,
	`CREATE INDEX bench_cards_kind ON bench_cards (tenant_id, kind, due DESC, id)`,
	`CREATE INDEX bench_cards_blocked ON bench_cards (tenant_id, blocked_by)`,
	`CREATE INDEX bench_comments_card ON bench_comments (tenant_id, card, at)`,
	`CREATE INDEX fabriq_embeddings_hnsw_idx ON fabriq_embeddings USING hnsw (embedding vector_cosine_ops)`,
}
