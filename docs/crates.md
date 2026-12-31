# Crates

Status: draft 8, 30 December 2026. Planning only. Names are working names.

If the same code would be useful twice, it's a crate. fabriq's Forge extension holds a lot of things that aren't really about fabriq: health checks, login, admin pages, background workers, agent tools. In Lotaki each of those stands alone.

## Six layers

A crate can use its own layer and the ones below it, and never the ones above. That goes for its tests too. CI checks this.

```
 6  Products      lotaki   lotaki-server   lotaki-cli   lotaki-studio
 5  Features      search   vector   graph   embed   recall   mcp   ...
 4  Test kit      test
 3  Engine        core   access   schema   query   live   plugin
 2  Store         store
 1  General       xraph-dtl   xraph-dql   xraph-dql-run   servekit
```

Layer 1 knows nothing about Lotaki. Any project can use it. The store has a layer of its own, because it doesn't know what a row is and must not find out from the engine. The test kit lies below the features, so their tests can use it. It opens databases through the engine, and tests that need a product live with that product.

## The languages

DQL and DTL written fully in Rust, in their own repository. [languages.md](languages.md) lists what each one covers.

| Crate | What it does |
|---|---|
| `xraph-dtl` | The expression language: reading, checking, running, and all its functions |
| `xraph-dql` | The query language: documents, text, the step catalogue and the checked plan |
| `xraph-dql-run` | Runs a plan over any data source, with every step and sheets |
| `xraph-dql-sql` | Turns a plan into SQL for Postgres or SQLite |
| `xraph-lang-server` | Editor support for both, for desktop editors and the browser |

## The server library

`servekit` is the Rust answer to Forge, for any server and not only this one. It keeps what makes Forge pleasant: every part has the same shape, sensible defaults, and a working service in a few lines. It leaves behind what Rust doesn't need, which is runtime dependency injection and working out handlers by reflection.

```rust
Server::new("orders")
    .with(Health::default())
    .with(Telemetry::default())
    .with(Http::on(8080).routes(orders::routes()))
    .run().await
```

| Crate | What it does |
|---|---|
| `servekit` | Starts parts in order, stops them in reverse, handles several ports and protocols |
| `servekit-config` | Typed settings from files, environment and code, with docs generated from the types |
| `servekit-health` | Live and ready checks, including "still recovering" |
| `servekit-telemetry` | Metrics, traces, logs |
| `servekit-tls` | Certificates that reload without a restart |
| `servekit-auth` | Keys, sessions, tokens, OIDC, shared by every protocol |
| `servekit-http` | Typed routes, streaming, OpenAPI |
| `servekit-grpc` | gRPC on the same lifecycle |
| `servekit-jobs` | Supervised background work with restarts and schedules |
| `servekit-cli` | Commands, prompts, output as text or JSON |

It builds on tokio, axum, tonic, rustls and tracing. Shutdown copies Forge's order: say "not ready", finish what's running, stop each part in reverse with a time limit, then flush logs. Octopus already has certificate reloading in Rust that looks cheap to lift out. Your Raft code in Forge isn't a candidate, as its own README says it hasn't run a production cluster.

## Engine

| Crate | What it does |
|---|---|
| `lotaki-store` | The log, the tables beside it in `lsm-tree`, an in-memory version, and key encoding |
| `lotaki-core` | Transactions, log, tenants, old versions, conflict checks, and the `home` and `keys` stores |
| `lotaki-access` | Rules, roles, shares, permission questions and the access log. Part of every build |
| `lotaki-schema` | Tables, types, migrations and the difference between two schemas |
| `lotaki-query` | Takes a plan from `xraph-dql`, picks indexes, applies rules and limits, and runs the steps from `xraph-dql-run` |
| `lotaki-live` | Live queries |
| `lotaki-plugin` | The plugin interface. A plugin author needs only this one |
| `lotaki-macros` | `#[derive(Table)]` and `dql!`. `lotaki-plugin` hands them on, since a plugin can declare tables too |
| `lotaki-test` | Throwaway databases, the plugin test kit, and the checks the engine's own crates have to pass. In a layer of its own above the engine |

## Features

Each is a plugin, and you can leave out any of them.

| Crate | What it does | When |
|---|---|---|
| `lotaki-search` | Full text, part-word and fuzzy matching | Phase 3 |
| `lotaki-auth` | Accounts, passkeys, second factor, organisations and invitations, on top of `servekit-auth` | Phase 5 |
| `lotaki-watch` | Notices unusual behaviour in the access log and can ask for a second factor or hold somebody back for a while | Phase 5 |
| `lotaki-reactors` | Triggers, multi-step workflows, retries, failed-job list | Phase 4 |
| `lotaki-vector` | Nearest neighbour search | Phase 6 |
| `lotaki-graph` | Relationship walks | Phase 6 |
| `lotaki-models` | Model providers: OpenAI-style, Anthropic and local, shared by everything that calls one | Phase 6 |
| `lotaki-embed` | Keeps embeddings up to date | Phase 6 |
| `lotaki-recall` | Finds the right context for an AI within a token budget | Phase 6 |
| `lotaki-mcp` | Agent tools | The first ones in phase 5, the rest in phase 6 |
| `lotaki-digest` | Layered summaries of what a tenant knows | 1.2 |
| `lotaki-columns` | Column blocks, fast totals over large tables | Phase 8 |
| `lotaki-time`, `lotaki-geo` | Time series (on top of `lotaki-columns`), locations | Phase 9 |
| `lotaki-docs`, `lotaki-files` | Shared documents, tables that merge, files and folders | Phase 10 |
| `lotaki-agent-kit` | The interfaces for your own harness, tool, context, guard or sandbox | Phase 11 |
| `lotaki-agents` | Runs agents next to the data. See [agents.md](agents.md) | Phase 11 |
| `lotaki-sql`, `lotaki-pg` | SQL, Postgres protocol | 1.2 |
| `lotaki-export` | Sends changes to other systems | 1.2 |
| `lotaki-kg` | The knowledge graph, in its own private repository | Trial in phase 12 |

## Products and clients

| Crate or package | What it does |
|---|---|
| `lotaki` | The one crate most people add. Embedded or remote, same types |
| `lotaki-proto` | Messages shared by client and server |
| `lotaki-client` | The remote half |
| `lotaki-server` | The server, as a library and a binary |
| `lotaki-admin` | Admin API: tenants, keys, schema, jobs, backups |
| `lotaki-studio` | The finished files of Studio, handed out by the server. The app itself is the npm package `@lotaki/studio` |
| `@lotaki/studio` | Studio, a Next.js app built from plugins, and the interface for writing one |
| `lotaki-cli` | `lotaki dev`, `shell`, `migrate`, `backup`, `doctor`, `bench` |
| `lotaki` on npm | `npx lotaki dev`. Pulls one optional package for your system and processor (Linux or macOS on 64-bit ARM or x86, WSL2 included), with the finished program inside |
| `@lotaki/client`, `@lotaki/server`, `@lotaki/react` | TypeScript: the client, tables and server functions, hooks |
| `lotaki` for Python | Types from your schema, query builder, live queries, tables and server functions, and one wheel per supported system with the finished program for `lotaki dev`, kept under PyPI's 100 MB limit. Connects to a server |
| `lotaki-go` | The same for Go |
| `lotaki-client-tests` | The cases all four clients run against a real server |

## Where fabriq's Forge extension goes

| In fabriq | In Lotaki |
|---|---|
| Lifecycle, dependency wiring | `servekit` |
| Probes, metrics | `servekit-health`, `servekit-telemetry` |
| Keys, login | `servekit-auth`. There's no default password, and it won't start open to the network without a login |
| Worker supervision, leader election | `servekit-jobs`. One database owns its jobs, so there's no election until there are replicas |
| Relay, projection consumers, reconciler, blue-green rebuild | Not needed. An index check and rebuild command remains |
| Admin API, migration routes | `lotaki-admin`, with jobs saved so a restart doesn't lose them |
| Live gateway and its shards | `lotaki-live`, on by default |
| Agent tools over MCP | `lotaki-mcp`, following the full protocol |
| Content guard for agents | A guard service in the plugin interface |
| Embedding and summary workers | `lotaki-embed`, `lotaki-digest` |
| Remote server and client | `lotaki-server`, `lotaki-client` |
| Admin console | `lotaki-studio`, with the app in `studio/` |

## Keeping it under control

Forty crates on day one would be a burden, so phase 1 starts with three: `lotaki-store`, `lotaki-core` and `lotaki-test`. A crate is added when its phase starts.

- An embedded build with no features has no network code, and CI fails if that changes.
- Every feature crate has to build and pass its tests alone.
- Lotaki crates share one version number until 1.0. `servekit` and the languages have their own from the start.
- A part that isn't connected to anything doesn't ship. Every crate has a test that starts it through the real server.
