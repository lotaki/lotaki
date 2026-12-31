<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="site/public/brand/lotaki-wordmark-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="site/public/brand/lotaki-wordmark-light.svg" />
    <img src="site/public/brand/lotaki-wordmark-light.svg" width="240" alt="Lotaki" />
  </picture>
</p>

<p align="center">
  <strong>Your data, and how it got there.</strong><br />
  A database written in Rust for people and AI agents.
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
  <a href="#roadmap">
    <img src="https://img.shields.io/badge/Status-Storage%20Core%20in%20Progress-e2543f?style=flat-square&labelColor=141414" alt="Status: Storage Core in Progress" />
  </a>
</p>

---

Lotaki is a database written in Rust that you can embed inside a Rust process or run as a server. One engine holds your rows, history, full-text search, vectors, relationships, live updates, time series, locations, shared documents and files. Nothing sits in a second store waiting to catch up.

> **Current status: in active development.**
> The design, file format specs, executable models, storage prototypes and Fabriq benchmark harness are complete, and the storage core crates (`lotaki-store` and `lotaki-test`) are being built now. There is no installable release yet, and the on-disk format stays changeable until version 1.0.

## Inspired by Fabriq

Lotaki grew directly out of our work on **Fabriq**, an earlier multi-engine data layer that joined separate databases together for rows, search, vectors, graph queries, caches and event relays. Fabriq proved how much simpler application code gets when multi-tenant isolation, recall, audit trails and agent actions live behind one interface.

It also showed where stitching engines together hits a wall. When rows live in one store, search in another and vectors in a third, you spend your time maintaining outbox relays, reconciling stale reads, explaining why an erasure receipt cannot confirm old backups or secondary indexes, and working around missing interactive transactions.

Lotaki starts fresh in Rust so none of those limits come along by default. One storage core owns the rows, the indexes and the log, and the comparison suite in `bench/fabriq` measures Lotaki directly against Fabriq on the same everyday tasks.

## How Lotaki is designed

The three layered sheets in the Lotaki mark stand for the log at the center of the engine. Every design choice flows from that single model:

- **One flush, one moment.** A write updates the row, its indexes and the log in a single batch. Lose power and you keep all three, or none. Ask one engine, and rows, search, totals and live updates all answer from the same log position (LSN).
- **Branches borrow, undo layers on top.** A tenant branch is one record naming its parent and starting LSN, so only the rows you change take up space. When an AI agent makes a mistake overnight, undoing the run lays a new record on top, puts back everything nobody touched and lists every row a person edited since.
- **Schema rules everywhere.** `allow` rules live in the schema and govern every read, full-text search, live subscription and agent tool. Rows remember the version you loaded so a stale form cannot quietly overwrite someone else's edit.
- **Real cryptographic erasure.** Mark personal columns with `#[personal]` and they are sealed with that person's own key. Destroy the key and every copy becomes unreadable across history, branches and old backups, with a verifiable receipt.
- **One binary, Studio included.** Lotaki Studio is a plugin-based Next.js admin app exported as static files and served directly from the Lotaki binary. Running a server still takes one process and no Node.

## What version 1.0 holds

| Area | What you get |
| --- | --- |
| Storage core | ACID transactions, per-tenant isolation, optimistic conflict detection, full write-ahead log, point-in-time reads (`as of`), checksums on stored values |
| Queries and languages | Typed Rust query builder, DQL (pipeline query language), DTL (expressions and access conditions), schema migrations with dry-run plans, interactive shell |
| Access and privacy | Schema-level `allow` rules, roles, sharing, access log, per-person cryptographic erasure with receipts (`#[personal]`, `#[sealed]`, `#[can_hide]`) |
| Search, vectors and graph | Full-text search that sees the row you just saved, vector recall with token budgets and citations, graph traversal across links |
| Live data and jobs | Any query live over WebSockets, durable change feed, reactors, transactional server `action`s and side-effecting `procedure`s |
| Branches and undo | Lightweight database branches per tenant, interactive conflict merges, full-run undo that leaves newer human edits untouched |
| Extra data types in 1.0 | Pre-computed fast totals, time series, geospatial queries, CRDT merging tables and shared documents, managed file uploads |
| Clients and Studio | Embedded Rust crate, standalone server (`servekit`), TypeScript, Python and Go clients, React bindings, starter kits, and Lotaki Studio served from the binary |
| Built-in agent runtime | Agents you define next to your data with durable step state, crash recovery, USD and token budgets, and pre-execution approvals |

Multi-machine replication and automatic failover come in 1.1. SQL and the Postgres wire protocol come in 1.2, and spreading a single huge tenant across machines waits for 2.0.

## Target API

None of this runs as an installable package yet. It is the contract the engine is being built against.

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

In DQL:

```dql
source ticket
| where status == "open"
| search "refund"
| with customer
| sort score() desc
| limit 8
```

For tests, you get an in-memory database per test with no containers to start and nothing to clean up:

```rust
#[tokio::test]
async fn refunds_once() {
    let db = lotaki::test().await;
    let acme = db.tenant("acme").full_access();
}
```

## Roadmap

Lotaki is built from the storage engine up, shipping installable previews along the way instead of waiting until everything is finished. The file format can still change between previews, so only keep data in them that you could afford to lose.

### Foundation (Complete)
- [x] Architecture, storage format specs and executable recovery/erasure models
- [x] Prototypes for storage safety, cheap tenant branches, typed Rust queries and per-person keys
- [x] Fabriq comparison benchmark harness (`bench/fabriq`) and initial Studio UI prototype (`studio/`)

### Storage Core (In Progress)
- [ ] Single-flush ACID transactions, write-ahead log and crash/power-cut recovery (`lotaki-store`)
- [ ] Per-tenant isolation, secondary indexes, optimistic conflict checks and point-in-time reads (`as of`)

### Query Engine & Languages (Preview `0.1`)
- [ ] Full Rust DQL and DTL engines (in `../xraph-lang`), typed Rust query builder, schema migrations with dry-run plans and interactive shell
- [ ] First embeddable Rust preview

### Plugins, Search, Access Control & Live Data (Preview `0.1.5`)
- [ ] Public plugin host with always-current full-text search built on it
- [ ] Schema-level `allow` rules, roles, sharing, conditions and access log
- [ ] Live queries, durable change feed, reactors, jobs, approvals and write previews

### Server, Multi-Language Clients & Studio (Previews `0.2-local` & `0.2`)
- [ ] Local TypeScript and Python development mode with live data, server `action`s/`procedure`s and coding-agent tools (no Rust and no Docker)
- [ ] Standalone server (`servekit`), TypeScript, Python and Go clients, React bindings, starter kits, lanes, streamed backups and Lotaki Studio served from the binary

### AI Recall, Branches, Undo & Cryptographic Erasure (Preview `0.3`)
- [ ] Vector search, embeddings, graph traversal, token-budgeted recall with citations and external agent limits
- [ ] Lightweight tenant branches, interactive conflict merges, full-run undo and per-person cryptographic erasure (`#[personal]`, `#[sealed]`) with verifiable receipts

### Analytics, Time Series, Geo, Collaboration & Built-in Agents (Preview `0.4`)
- [ ] Pre-computed fast totals over large tables
- [ ] Time-series bucketing and geospatial distance/area search
- [ ] CRDT merging tables, collaborative shared documents, presence and managed file uploads
- [ ] Built-in agent runtime with durable step state, crash recovery, USD/token budgets and pre-execution approvals

### Version 1.0
- [ ] Real-world production trial, full benchmark comparison against Fabriq, and frozen on-disk format and plugin interface

### Beyond 1.0
- **1.1**: Multi-machine replication, automatic failover and distributed live queries
- **1.2**: SQL and the Postgres wire protocol, exports, layered agent summaries, SAML/directory logins, dynamic Studio plugins and native Windows
- **2.0**: Multi-machine tenant placement, splitting a single huge tenant across machines, offline sync and WASM plugins

## Repository layout

| Path | What lives here |
| --- | --- |
| `crates/` | The Rust workspace (`lotaki-store`, `lotaki-core`, `lotaki-test`, and more as features land) |
| `site/` | The Lotaki website and interactive demos (Next.js + Fumadocs) |
| `studio/` | Lotaki Studio, a plugin-based Next.js admin app (currently running on example data) |
| `bench/` | Go comparison benchmarks (`bench/fabriq`) used to set and verify speed bars |
| `check.sh` | Workspace verification script (tests, coverage, clippy and repo rules) |
| `rules.conf` | Layer boundaries, protected files and test rules checked by `../xraph-lang` |

The DQL and DTL language crates, along with the `rules` checker binary, live in the sibling `../xraph-lang` repository so other projects can use the languages without pulling in the database.

## Running checks locally

You'll need Rust (edition 2024, MSRV 1.101) for the workspace crates, Node.js with `pnpm` for `site/` and `studio/`, and Go for `bench/fabriq`.

Engine checks:

```bash
cargo test --workspace
```

Website (`site/`):

```bash
cd site
pnpm install
pnpm dev
```

Studio (`studio/`):

```bash
cd studio
pnpm install
pnpm dev
```

## License

Lotaki is licensed under the [Apache License, Version 2.0](LICENSE).

The core engine and server library stay Apache 2.0 so you can embed them in commercial software, self-host them or build plugins without friction. Optional enterprise plugins, company Studio editions and any future hosted service can be offered separately under their own terms.
