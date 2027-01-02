<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="site/public/brand/lotaki-wordmark-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="site/public/brand/lotaki-wordmark-light.svg" />
    <img src="site/public/brand/lotaki-wordmark-light.svg" width="240" alt="Lotaki" />
  </picture>
</p>

<p align="center">
  <strong>The database for AI apps.</strong><br />
  Store, search, branch, and undo in one Rust engine.
</p>

<p align="center">
  <a href="https://github.com/lotaki/lotaki/actions/workflows/ci.yml">
    <img src="https://img.shields.io/github/actions/workflow/status/lotaki/lotaki/ci.yml?branch=main&style=flat-square&logo=githubactions&logoColor=f2efe7&label=CI&labelColor=141414" alt="CI status" />
  </a>
  <a href="https://github.com/lotaki/lotaki/actions/workflows/ci.yml">
    <img src="https://img.shields.io/badge/Coverage-100%25-2a93a3?style=flat-square&logo=pytest&logoColor=f2efe7&labelColor=141414" alt="100% test coverage" />
  </a>
  <a href="Cargo.toml">
    <img src="https://img.shields.io/badge/Clippy-pedantic%20%C2%B7%200%20warnings-f3b65f?style=flat-square&logo=rust&logoColor=f2efe7&labelColor=141414" alt="Clippy pedantic zero warnings" />
  </a>
  <a href="Makefile">
    <img src="https://img.shields.io/badge/unsafe-forbid-17607a?style=flat-square&labelColor=141414" alt="Unsafe code forbidden in core" />
  </a>
  <br />
  <a href="Cargo.toml">
    <img src="https://img.shields.io/badge/Rust-1.101%2B%20%7C%20Edition%202024-e2543f?style=flat-square&logo=rust&logoColor=f2efe7&labelColor=141414" alt="Rust 1.101+ Edition 2024" />
  </a>
  <a href="https://github.com/lotaki/lotaki/actions/workflows/ci.yml">
    <img src="https://img.shields.io/badge/Security-cargo--audit-2a93a3?style=flat-square&labelColor=141414" alt="Security audit via cargo-audit" />
  </a>
  <a href="LICENSE">
    <img src="https://img.shields.io/badge/License-Apache%202.0-f3b65f?style=flat-square&logo=apache&logoColor=f2efe7&labelColor=141414" alt="Apache 2.0 License" />
  </a>
  <a href="#architecture">
    <img src="https://img.shields.io/badge/Runtime-Embedded%20%7C%20Server-e2543f?style=flat-square&labelColor=141414" alt="Runtime: Embedded or Server" />
  </a>
</p>

---

Traditional databases assume human traffic: a person clicks a button, a web handler runs two known queries, and somebody notices when a screen looks wrong. Autonomous agents break those assumptions. They chain ad-hoc text searches, vector lookups, and graph walks at machine speed, and one bad prompt can leave a thousand broken rows overnight.

Bolting search, vector stores, queues, and policy checks onto a primary database leaves you fighting sync lag and glue code, and still leaves agents writing straight to live tables. Lotaki is one Rust database you can embed directly in your process or run as a single server binary, with native multi-tenancy built in so quiet customer workspaces cost almost no memory.

One write-ahead log owns your rows, secondary indexes, graph links, live streams, and copy-free branches, with commit-path permissions checked on every write. Full-text and vector indexes update behind the write and merge recent committed log records at read time. Every tenant query reads from one snapshot (search on actively edited shared documents can trail by up to a second). Give each agent run its own branch and row or spend limits. Inspect what it changed, then merge it or selectively undo the run without wiping out newer human edits.

## First look

Open a folder in Rust, scope a tenant and a person, and write transactionally with optimistic row-version checks built in:

```rust
let db = lotaki::open("./data").await?;
let acme = db.tenant("acme").as_person(jo.id);

acme.write(async move |tx| {
    let mut invoice = tx.get(id).await?;
    invoice.status = Status::Refunded;
    tx.save(&invoice).await?;
    tx.insert(Note::new(id, "Second payment refunded")).await
}).await?;
```

Append `.live()` to turn any query into an access-checked diff stream pushed straight from the write-ahead log:

```rust
let mut stream = acme.from::<Ticket>()
    .filter(|t| t.status.eq(Status::Open))
    .limit(20)
    .live()
    .await?;

while let Some(diff) = stream.next().await {
    apply(diff?);
}
```

Combine filters, full-text search, vector recall, and relationship joins in one DQL pipeline (or run typed builders from Rust, TypeScript, Python, and Go, plus server `action`s and `procedure`s):

```dql
source ticket
| where `status == "open"`
| match text for "refund"
| near embedding for $query
| with customer
| sort score() desc
| limit 8
```

Declare encryption boundaries, collaborative columns, and access rules right next to your schema:

```rust
#[derive(Table, Clone)]
struct Customer {
    #[key]
    id: Id<Customer>,
    #[personal]
    email: Guarded<String>, // sealed with this person's key for GDPR erasure
    #[sealed]
    margin: Decimal<2>,     // sealed with this tenant's key
    #[merge]
    notes: RichText,        // CRDT column inside an ordinary table
}
```

```lotaki
table payment {
  limit 200 different patient per person per day
  require set status "paid"
    approved by 2 with "payment.approve"
    when amount > 10000
}
```

Run tests with an isolated in-memory database per test and zero containers to start:

```rust
#[tokio::test]
async fn refunds_once() {
    let db = lotaki::test().await;
    let acme = db.tenant("acme").full_access();
}
```

## Architecture

Every capability in Lotaki sits over the same write-ahead log, storage pages, and commit thread. There are no outbox relays and no side doors.

| Layer | What it handles |
| --- | --- |
| Storage core & WAL | Single-flush ACID transactions, xxh3 checksums, optimistic row versions, point-in-time reads (`asOf`), and streamed backups |
| Native multi-tenancy | 8-byte tenant key prefixes, independent commit lanes, weighted fair shares, near-zero idle memory, single-tenant restores, and atomic live tenant moves |
| Query, search & recall | Typed SDKs (Rust, TypeScript, Python, Go, React), DQL pipelines, DTL expressions, always-current full-text search, vector recall with token budgets, and graph walks |
| Auth, access & privacy | Built-in passkeys, 2FA, and multi-org sessions; RBAC, ReBAC, ABAC, MAC clearance, quotas, column masking, four-eyes approvals, `why()` / `try()` diagnostics, and cryptographic GDPR erasure |
| Realtime, CRDTs & agents | `.live()` diff streams, six CRDT column types (`Value`, `Counter`, `Set`, `List`, `Map`, `RichText`), copy-free tenant branches, selective agent undo, and a durable agent runtime |

## Why one engine beats bolted-on stacks

| Concern | Bolted-on stack | Lotaki |
| --- | --- | --- |
| Fresh writes in search & vectors | Async lag across outbox relays and workers | Recent committed log records merge at read time on the same snapshot |
| Multi-tenant isolation | Missed `WHERE tenant_id` leaks or thousands of idle Postgres DBs | 8-byte tenant key prefixes, typed tenant handles, fair-share lanes, zero idle tax |
| Realtime updates | Separate Redis/Pusher fan-out and manual cache invalidation | `.live()` streams typed diffs straight from the WAL with per-frame access checks |
| AI agent safety & rollback | Restoring a backup wipes out hours of human edits | Copy-free approval branches, per-run row/USD caps, and selective undo that keeps human work intact |
| Permissions & compliance | Duplicated checks in API routes, search filters, and LLM tools | Schema rules compile into every query plan, search, count, and live stream |
| GDPR erasure | Stale copies linger in backups, logs, and secondary indexes | Per-person keys (`#[personal]`) render every copy unreadable with a verifiable receipt |
| Deployment footprint | Six services, six backup jobs, six failure modes | Embed as a Rust crate or run one binary with Lotaki Studio bundled inside |

Where existing tools still win: Postgres runs multi-core writes inside one tenant today, while Lotaki uses one commit lane per tenant until v2.0. ClickHouse beats a general store on multi-billion-row analytics. SQL and the Postgres wire protocol arrive in v1.2. Start with Lotaki for new multi-tenant or agentic workloads where embedded speed, zero-lag search, branches, and selective undo matter most.

## Built for production workloads

- **One flush, one moment.** A write updates the row, its synchronous indexes, and the write-ahead log in a single atomic batch. Cut power mid-write and you get all three or none. Ask the engine and your rows, search hits, totals, and live subscribers all agree on the same log position (LSN). Search on actively edited shared documents can trail by up to a second.
- **Multi-tenancy without compromise.** Two customers can share identical `#[unique]` slugs or add runtime custom tables without colliding. Shared catalog tables live once in `home` (tenant 1) while quiet customer workspaces release their memory and search writers. When one customer outgrows its lane, Lotaki moves its rows, branches, history, and write keys with one atomic record flip.
- **Give AI agents access without giving up control.** Every agent run executes inside a named identity (`.as_agent("planner", ann.id)`) with row limits, monthly USD and token caps, and private branches for human approval. If an agent makes a bad batch of edits at 3 AM, undoing the run restores untouched rows and surfaces the newest human edits on anything a person changed since.
- **Permissions you can actually inspect.** Mix roles, folder/team inheritance, row attributes, clearance levels, distinct-row scraping quotas, and four-eyes spend approvals in one `.lotaki` file. Call `why()` to get a plain-English reason for any denial, or `try()` to preview who gains and loses access before saving a policy change.
- **Collaborative columns next to strict ledgers.** Put `#[merge]` counters, sets, ordered lists, maps, and `RichText` documents in the same row as strict financial `Decimal<2>` columns. Offline edits carry idempotent transaction IDs, clamped clocks, and server-side access checks on arrival.
- **One binary, Studio included.** Lotaki Studio is a plugin-based admin interface exported as static files and served directly from the Lotaki server binary. You get schema inspection, tenant views, live query testing, access diagnostics, and erasure receipts with zero extra containers.

## Roadmap

Lotaki grows from a single embedded folder to multi-machine clusters without forcing you to rewrite application queries.

| Release | Highlights |
| --- | --- |
| **v1.0 Core Platform** | Single-flush ACID & WAL, native multi-tenancy & lanes, typed SDKs (Rust, TypeScript, Python, Go, React), DQL & DTL, full-text + vector + graph search, `.live()` queries, CRDT columns, built-in auth & full permissions (`why()`/`try()`), cryptographic erasure with receipts, tenant branches & selective undo, server `action`s/`procedure`s, durable agent runtime, and Lotaki Studio |
| **v1.1 High Availability** | Multi-machine replication, automatic failover, configurable read freshness (`latest`, `mine`, `within`), and distributed live queries |
| **v1.2 SQL & Enterprise** | SQL frontend and Postgres wire protocol, enterprise SAML & SCIM directory sync, analytics exports, layered agent summaries, dynamic Studio plugins, and native Windows |
| **v2.0 Global Scale** | Multi-machine live tenant placement, splitting a single huge tenant across lanes and nodes, offline client sync, and WASM plugins |

## Repository layout

| Path | What lives here |
| --- | --- |
| `crates/` | Rust workspace (`lotaki-store`, `lotaki-core`, `lotaki-schema`, `lotaki-test`) |
| `site/` | Marketing website and interactive product sandboxes (Next.js) |
| `studio/` | Lotaki Studio admin interface (Next.js static export) |
| `bench/` | Go benchmark suite (`bench/fabriq`) measuring everyday workloads head-to-head |
| `check.sh` | Workspace verification script (tests, 100% coverage, clippy, and repo rules) |
| `rules.conf` | Crate layer boundaries, protected files, and test gates verified by `../xraph-lang` |

The standalone DQL and DTL language crates, along with the `rules` checker binary, live in the sibling `../xraph-lang` repository so other projects can embed the languages without pulling in the database.

The Rust engine in `crates/` is being built piece by piece toward v1.0 (see `finished` and `docs/building.md`); the code examples above show the v1.0 API target, and `crates/` today holds `lotaki-store`, `lotaki-core`, `lotaki-schema`, and `lotaki-test`.

## Local development

You'll need Rust (edition 2024, MSRV 1.101) for the engine workspace, Node.js with `pnpm` for `site/` and `studio/`, and Go for `bench/fabriq`.

Run workspace tests:

```bash
cargo test --workspace
```

Run full workspace verification (tests, 100% coverage, clippy, and rules):

```bash
./check.sh
```

Start the website locally:

```bash
cd site
pnpm install
pnpm dev
```

Start Lotaki Studio locally:

```bash
cd studio
pnpm install
pnpm dev
```

## License

Lotaki is open source under the [Apache License, Version 2.0](LICENSE).

The core engine and server library stay Apache 2.0 so you can embed them in commercial software, self-host them, or build plugins on your own terms. Optional enterprise plugins, commercial Studio editions, and hosted cloud offerings can be licensed separately.
