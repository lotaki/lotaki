# Lotaki project plan

Status: draft 16, 30 December 2026. Building has begun with piece 1.1, as you decided on 30 December, with the rest of phase 0 finished beside it. Until its first pieces are in, only the website, throwaway prototypes and the structure of the Studio app exist. An independent reviewer has attacked it six times. The last round, which you approved as an extra one, still found two serious gaps in the access rules. Draft 12 added the reviewer's own wording for them, and draft 15 settles the 17 findings of a second full-plan review; nobody independent has checked those last answers yet.

Lotaki is a database written in Rust for people and AI agents. You can embed it in a Rust backend or run it as a server. One engine holds your rows, history, search, vectors, relationships and live updates, so there's nothing to keep in step.

It has to be better than fabriq. fabriq joins several databases together and its design carries the limits of all of them. Lotaki starts fresh, so none of those limits come along by default.

## Where to read what

| Document | What it covers |
|---|---|
| This one | Phases, gates, risks, decisions |
| [dx.md](dx.md) | What it's like to use |
| [design.md](design.md) | How the engine works |
| [permissions.md](permissions.md) | Roles, sharing, conditions, and the log of who saw what |
| [merging.md](merging.md) | Tables that several people edit at once |
| [languages.md](languages.md) | DQL, DTL and SQL |
| [crates.md](crates.md) | How the code is split, including the server library |
| [plugins.md](plugins.md) | Extending it, with kgkit as the test |
| [scale.md](scale.md) | Growth, durability, tuning |
| [ai.md](ai.md) | Agents that connect, recall, memory, safety |
| [agents.md](agents.md) | Agents that Lotaki runs itself |
| [cases.md](cases.md) | Every use case and edge case we know of, and which piece builds it |
| [fabriq-match.md](fabriq-match.md) | Every fabriq feature and where it goes |
| [benchmarks.md](benchmarks.md) | How Lotaki gets compared with fabriq |
| [storage-core-plan.md](storage-core-plan.md) | Phase 1 in detail |
| [storage-pages.md](storage-pages.md) | Key, value, log record, branch, undo and erasure for everything that's stored |
| [plugin-interface.md](plugin-interface.md) | What a plugin author writes, tried on seven plugins |
| [spec/access.md](spec/access.md) | The exact words for permissions |
| [spec/dql.md](spec/dql.md) and [spec/dtl.md](spec/dtl.md) | The two languages, exactly, with 1,045 and 6,743 test cases, and 175 more for the access words |
| [building.md](building.md) | Every phase split into pieces, and how agents build them while you review |

## What success looks like

1. Nobody loses a write that was saved to disk. This outranks everything below it.
2. A new user goes from nothing to a live query in five minutes.
3. Somebody who only knows TypeScript or Python builds and runs an app without touching Rust.
4. Lotaki meets the bar in [benchmarks.md](benchmarks.md) against fabriq, and needs less code and fewer concepts in all ten everyday tasks.
5. An agent can work in it safely, and its mistakes can be undone.
6. Someone outside the core team writes a useful plugin without changing the engine.

## Phases to 1.0

Size is relative effort, and it's a guess until phase 1 is done.

| Phase | What you have at the end | Size |
|---|---|---|
| 0. Agree the design | Reviewed documents, prototypes for the risky ideas, the storage engine chosen | M |
| 1. Storage core | Safe rows, log, tenants, indexes, conflicts, reading at older moments | XL |
| 2. Languages and queries | DQL and DTL fully in Rust, typed builder, schema, migrations, shell | XXL |
| 3. Plugins, search, permissions | Plugin host with search built on it, roles, sharing, conditions and the access log | XL |
| 4. Live data and jobs | Any query live, change feed, reactors | L |
| 5. Server and clients | `servekit`, server, clients for TypeScript, Python and Go, server functions in TypeScript and Python, React, starter kits, studio, backups, lanes | XXL |
| 6. Vectors, graph and AI | Recall, embeddings, agent tools and limits | L |
| 7. Branches and history | Branches, undo, time travel, erasure, sealing columns | L |
| 8. Fast totals | Reports over very large tables, kept up to date | L |
| 9. Time series and locations | Sensor data, grouping by time, distance and area searches | L |
| 10. Shared documents, merging tables and files | Edits that merge, in documents and in any table, presence, folders, uploads | XL |
| 11. Agents inside Lotaki | Agents you create next to your data, with parts you can swap | L |
| 12. Prove it | Task board in daily use, `kg` trial, full comparison with fabriq | M |
| 13. Version 1.0 | Frozen file format and plugin interface | M |

You decided on 29 December 2026 that time series, locations, shared documents, files, large totals and the agent runtime all belong in 1.0. That's phases 8 to 11, and it makes the wait for 1.0 much longer. Fast totals come first of the three because time series is built on the same column storage.

You're building it with AI agents. Phases 0 to 7 run in order, except that the DQL and DTL crates can be built beside phase 1, since they need nothing from it. After that there are three tracks: phases 8 and 9, phase 10, and phase 11, whose last pieces wait for the other two. How much runs at once depends on how much you can review properly.

### Previews on the way

A long wait is risky if nobody uses anything until the end. Each of these is a real, installable version for trying things out. The file format can still change between them, so only keep data in it that you could lose.

| Preview | After phase | What you can do with it |
|---|---|---|
| 0.1 | 2 | Embed it in a Rust program |
| 0.1.5 | 4 | Embed it in Rust or use the shell with text search, access rules, roles, live queries, jobs, reactors, approvals and write previews |
| 0.2-local | Partway through 5 | Build an app in TypeScript or Python on your own computer, with live data, your own actions and procedures, and let a coding agent work with it. No Rust and no Docker |
| 0.2 | 5 | Run it as a server with a web app and live data |
| 0.3 | 7 | Use it with AI agents, branches and undo |
| 0.4 | 11 | Everything planned for 1.0 |

### What ends each phase

| Phase | You move on when |
|---|---|
| 0 | An independent review has no serious finding open, and the unchecked answers on storage, format and the first two briefs have had one focused verification pass. The storage engine is chosen after the candidates have had the same tests: every byte of the log and data files damaged, healthy databases that must still open, failed flushes and power cuts. The storage pages cover `home`, keys, imports, branches, sealed values and agent runs. 1,000 branches don't slow the parent noticeably. Each of the five extra kinds of data has a page on how it's stored. Someone else has tried the API examples. The five medium findings of round 2 of the `bench/fabriq` review are closed before 0.9 freezes benchmark goals |
| 1 | Nothing saved to disk is lost in kill, power cut and damaged file tests, apart from the one stated case, and a second store built from the log matches the first |
| 2 | The Rust DQL and DTL do everything listed in [languages.md](languages.md), which is all the Go versions do, and pass the same test files, and random queries match SQLite once its different handling of nulls is allowed for |
| 3 | Search uses only the public plugin interface, always finds the latest write, and no test can read a hidden row |
| 4 | Clients that drop at random, lose access or outlive a power cut end with the same result as a fresh query |
| 5 | A restored backup passes every check, and an outside security review finds no way across tenants |
| 6 | Recall scores at least as well as fabriq on the same questions, with no leaks |
| 7 | An undo restores everything nobody has built on and lists the rest, and after an erasure the receipt is true |
| 8 | Totals of whole numbers and decimals match a full scan exactly while data is being written |
| 9 | Late and repeated readings end up right, and distance searches match a slow exact version, date line and poles included |
| 10 | People editing at random, online and off, always end with the same document, and no file is lost or left behind |
| 11 | With the process killed at every point of a run, no change made by an inside tool is lost or made twice, and no agent gets past a limit, an approval or an access rule |
| 12 | A month of daily use with no data problem, `kg` needs no private access, and the benchmark bar is met |
| 13 | Files from the last preview upgrade cleanly, and going back works |

Phases 8 to 10 also have to pass phase 7's tests again on their own data, so branches, undo and erasure cover everything.

Each phase also ends with a page a new user can follow, a small comparison with fabriq, and a separate reviewer trying to break it.

### Studio

You decided on 30 December 2026 that Studio is an app of its own, written in Next.js. It isn't part of the website and its docs. It's built from plugins, so a variant for larger companies can come later from the same core with more plugins added, and without a second copy of the code to look after.

You asked for its design to be planned and its structure to be built straight away, so both come ahead of phase 5 and run on example data. It can't show real data until phase 5 has a server for it to talk to. What goes into a company variant isn't decided.

Studio is exported as static files and served from Lotaki's own binary, through `lotaki-studio`, so running Lotaki still takes one process and no Node. A plugin's optional Studio half is an npm package next to its crate that goes in when Studio is built. Building a server with a plugin's Studio half needs Node on the machine that builds, and never on the machine that runs it. [Studio's own plan](../studio/ARCHITECTURE.md) covers the browser side, and [plugins.md](plugins.md) covers the engine's.

## After 1.0

| Version | What it adds |
|---|---|
| 1.1 | Copies on other machines, automatic failover, live queries spread over them |
| 1.2 | SQL and the Postgres protocol, exports, layered summaries, adding Studio pages without building it again, company logins through SAML and company directories, sorting rules per language, running natively on Windows |
| 2.0 | Many machines, moving tenants between them, splitting one huge tenant, offline sync, WASM plugins |

[fabriq-match.md](fabriq-match.md) says exactly what's missing between 1.0 and 1.2. Version 1.0 runs on one machine (streamed backups and a second store on another disk protect data, while losing the machine takes a restore), so regulated workloads that also need zero-downtime failover across machines target 1.1. No version up to 1.2 should force you to rewrite your data. In 2.0, a tenant that gets split is rewritten as it's split, and nobody else is.

## Not yet reviewed

The sixth round was the last one you approved. These parts were written after it, so only their author has read them:

| Part | Where |
|---|---|
| Replacing a source with an import, and what an approval covers | [design.md](design.md), when one write causes another |
| The added rows for schema changes, erasure, workers, offline edits and logins that name people | [design.md](design.md), when one write causes another |
| Links to rows you can't read, checks that read hidden columns, where facts about a person come from | [design.md](design.md), access rules |
| Deleted private rows seen from a branch | [design.md](design.md), branches and history |
| Wrong, changed and moved root keys | [design.md](design.md), erasing a person |
| A wrong clock at start-up, and edits during a cascade | [storage-core-plan.md](storage-core-plan.md) |
| The corrected DQL rule for empty values and DTL rule for `!` | [languages.md](languages.md) |
| Studio as an app of its own, and its place in the plan | Studio, in this plan |
| Tables that merge. Reviewed three times, with 22, 17 and 9 findings. The answers to the last nine | [merging.md](merging.md) |
| Permissions and the access log. Reviewed three times, with 30, 21 and 15 findings. The answers to the last 15 | [permissions.md](permissions.md) |
| More ways to decide, temporary limits, and the plugin for unusual behaviour | [permissions.md](permissions.md) and [plugins.md](plugins.md) |
| Server functions, tables in TypeScript and Python, the local preview and the starter kits. Reviewed three times, with 13, 10 and 9 findings. Who may offer a function, and what an agent can do by calling one, came up every time. The answers to the last nine are unchecked, and get attacked with the contract in 5.30 | [dx.md](dx.md#an-app-without-rust), [building.md](building.md) |
| Login plugins, and plugins that change the graph | [plugins.md](plugins.md), the two examples |
| The answers to the 13 problems from the last check of the agent runtime | [agents.md](agents.md) |
| The two languages, the access words and the plugin interface. Reviewed four times, with 18, 17, 10 and 9 findings. The answers to the last nine | [spec/access.md](spec/access.md), [spec/dql.md](spec/dql.md), [spec/dtl.md](spec/dtl.md) |
| Storage, its pages and the file format. Reviewed four times, with 14, 14, 10 and 8 findings. Values of an erased person that stay readable somewhere came up every time, so you decided on 30 December to turn the rule around: one list says what may be readable, and everything else is sealed or left out. The fifth and last round found six more, one of them a lane that won't open after a delete at the wrong moment. All were answered, and a sixth round found ten more. Two are answered and unchecked. **Eight are open:** erasing people and tenants, moving a tenant during an erasure, and restoring one twice. Piece 0.12 works them out | [storage-core-plan.md](storage-core-plan.md), [storage-pages.md](storage-pages.md), [format.md](format.md) |
| Empty parameters in DQL writes, DTL totals over no rows (`D8`), Studio's static export and screens in each phase, measuring the four storage speed marks from 0.4 on calm Linux in 1.6, range scans in `past` for `as of`, schema changes across lanes in 5.40, and supported systems and package limits in 5.34 | [languages.md](languages.md), [crates.md](crates.md), [plugins.md](plugins.md), [design.md](design.md), [permissions.md](permissions.md), [scale.md](scale.md), [dx.md](dx.md), [building.md](building.md), [cases.md](cases.md) |
| Round 2 plan review (all 17 findings): concurrent writes and carried LSNs during erasure (`erasing` in `home`), tenant numbers and companion files in `LTKKEYS1` plus `meta` key IDs, checking losing `#[merge]` edits against their author's access at arrival, synchronous `ReadPass` in 1.28 with async wrappers in 2.31, `Expect::Any` for derived trees in 1.2 plus caller-thread pre-reads and `F2`+`past` measurements in 1.18, `by` and `where` in access `window`s, keyed row fingerprints and `via` in `used` quotas, `once` keys in record 9 and domain-tagged HMAC fingerprints, DQL write `walk ... from` and vector-only `near`, neighbour erasure in `seen_range` and `relied`, direct schema extraction for `dql!`, `action` vs `procedure` in TS and Python, local `servekit-auth` dev sign-in for `0.2-local`, `#[sealed]` syntax, `outside` folders in `rules.conf`, closing the five medium `bench/fabriq` round 2 findings before 0.9, preview `0.1.5`, the 3-piece review queue cap, and 1.0 single-machine positioning | [storage-pages.md](storage-pages.md), [format.md](format.md), [storage-core-plan.md](storage-core-plan.md), [plugin-interface.md](plugin-interface.md), [merging.md](merging.md), [permissions.md](permissions.md), [spec/access.md](spec/access.md), [spec/dql.md](spec/dql.md), [spec/dtl.md](spec/dtl.md), [briefs/0.11.md](briefs/0.11.md), [briefs/1.1.md](briefs/1.1.md), [briefs/1.2.md](briefs/1.2.md), [briefs/5.30-open.md](briefs/5.30-open.md), [dx.md](dx.md), [ai.md](ai.md), [agents.md](agents.md), [benchmarks.md](benchmarks.md), [scale.md](scale.md), [building.md](building.md), [cases.md](cases.md) |

Apart from the last line, none of them changes the storage engine. The access rules have to be settled before piece 0.6, which tries the plugin interface on paper.

## What gets cut first

If it runs long, drop things in this order: studio pages beyond the basics, approximate vector search (exact stays), reactors' multi-step workflows, the sandbox for agents, then re-running complicated live queries (simple ones stay). Safety, tenant isolation, access rules and the plugin interface don't get cut. The five kinds of data you put in 1.0 aren't on the list either, so moving one out is your decision.

## Risks

| Risk | What we do about it |
|---|---|
| One person has to review everything that matters | More than half the pieces are critical. Your time goes there, contracts come first, at most three finished pieces wait in your queue at once, and pure wiring behind an approved Level-A contract stays Level C when later phases split |
| It's enormous, and more so with everything in 1.0 | Gates, the cut list, three crates at the start, preview 0.1.5 after phase 4, and previews people can really use |
| We own the log, and rest on a few undocumented things in `lsm-tree` | The rules for recovery each have a test that fails without them. The version is pinned with one small change of ours, for a failed flush, and a new one goes through the same tests first. The four speed marks from 0.4 that the busy laptop couldn't settle run on calm Linux in 1.6 before higher layers build on it. If the crate is given up, its licence lets us carry it on |
| A late phase shows the file format is wrong | Storage pages for all five in phase 0, and the format stays changeable until phase 13 |
| Branches, always-current search and "any query live" are all unproven | Each has a prototype before anything is built on it, and a simpler fallback |
| The plugin interface is wrong | Search and vectors use it, `kg` tests it, and it stays unstable until 1.0 |
| DQL and DTL drift from the Go versions | Shared test files that both run |
| The typed API makes Rust builds slow | Tested: no slower than plain column names. New Rust versions can still make error messages longer, so their text gets tests |
| New databases have bugs that take years to find | Heavy testing, honest docs, and no important data before 1.0 |
| Agent tools and habits change every few months | The loop, model, prompt and tools can be replaced. Only saving, limits, access and approvals are fixed |
| Developers in TypeScript and Python have easier choices, such as Convex and Supabase | Server functions in both languages, one command to install, a local preview before the rest of phase 5, and tools that coding agents can use. Python comes first where Convex is weakest, since its own functions are only in JavaScript and TypeScript |
| Functions that run in your own program are slow, because every step crosses the network | Piece 5.30 measures it before either language is built. If it misses its goal, running them inside the server is the next thing to try and measure |
| Others got here first | SurrealDB is well ahead. If preview 0.2 or phase 12 shows no clear win, stop there |

## Decisions

| Decision | Recommendation | Needed |
|---|---|---|
| The rules written after the last review | Decided: accepted for now, and attacked again in piece 0.6, where plugins are tried against them | Done |
| Permission to write code | Decided on 30 December 2026: finish all of the planning first, and then start. Later that day you moved the start forward: phase 1 begins as soon as the storage review is clean. After six rounds, what was still open was nearly all about erasing people. So late that evening you decided that piece 1.1 starts now, and that the design for erasing gets a piece of its own, 0.12, which has to be clean before 1.12. The CI rules program, the measuring programs and the review of server functions finish beside it. You also allowed local commits for each piece, here and in `xraph-lang`, under your name. Nothing gets published or pushed without a separate yes | Done |
| What Studio is | Decided on 30 December 2026: its own Next.js app, apart from the website, built from plugins so company variants can come later. Taken as recommended from Studio's plan: exported as static files and served by the binary, with a plugin's Studio half as an npm package added when Studio is built | Done, unless you object to the static export |
| How speed is decided | Decided: core engine choices are proven by before and after benchmarks, never guessed. See [building.md](building.md) | Done |
| Changes to DQL | Decided: complete the text form, add steps for related rows, search, vectors, relationships and history, and add writing. See [languages.md](languages.md) | Done |
| Queries that Go answers wrongly, or in two ways, such as `limit 2 \| limit 3`. They get the answer their order says, so not every old query means exactly the same | Taken as recommended. It changes a promise you agreed to on 29 December. See [languages.md](languages.md) | Done, unless you object |
| Taking a free task or reopening a finished document, when that gives you something yourself | Refused, unless the schema says `opens freely` or `opens with` for that column. Taken as recommended | Done, unless you object |
| A parameter in a write that turned out empty | Refused, and a parameter may only stand as the right side of a test there. Stricter than Go's DQL, which can't write. Taken as recommended | Done, unless you object |
| Rules for DTL: empty values, missing facts and parameters, operator order, totals over no rows (`0.0` by default in `xraph-dtl` as in Go, `null` in Lotaki), exact decimals, clock and random functions, reading data with `query` | Decided: as written in [languages.md](languages.md) | Done |
| What a branch may cost the parent. A write that has to keep an old value takes about 1.5 times as long before the flush, against a goal of 1.1 | Taken as recommended: accepted for that kind of write, 1.1 for all others, and measured again with the flush | Done, unless you object |
| Whether the agent runtime is in 1.0 | Decided on 29 December 2026: yes, as phase 11 | Done |
| Tables whose rows merge (CRDT) | You asked for them on 30 December 2026. Any table or single column can merge, as part of phase 10 | Done |
| Permissions built in | You asked for them on 30 December 2026: roles, relationships, conditions and other models that fit, for one tenant or all of them, with roles customers make themselves, and a full log of access and edits that can be turned off | Done |
| Whether the log also keeps the questions people asked, with what they typed, in tables with `wait`. Without it, the log shows who got a row and not who could have worked something out | Yes. It needs those tables' history for as long as the log is kept, and can be turned off | Before piece 3.19. The format has room for it either way |
| Whether everything read is logged from the start | On, as you asked, until piece 3.19 has measured what it costs. Then you decide with the numbers | After piece 3.19 |
| Changing access because of unusual behaviour | You asked on 30 December 2026 for a plugin and not a part of the core. It's in 1.0, installed only if you want it, and it only watches for the first 30 days | Done |
| Login and graph plugins | You asked for them on 30 December 2026. The plug points and both examples are in 1.0. Company logins through SAML come in 1.2 | Done |
| Which clients there are | You asked for TypeScript, Python and Go on 30 December 2026. All three are in phase 5 next to Rust, which moves Python and Go from 1.2 into 1.0 | Done |
| How Lotaki reaches TypeScript and Python developers | Decided on 30 December 2026: server functions in both (split into transactional `action` and outside-calling `procedure`, taken as recommended), installing without Rust or Docker with tables written in either language, a local preview partway through phase 5 with a local `servekit-auth` session cookie before `lotaki-auth` exists, basic agent tools in it, and starter kits. They're pieces 5.30 to 5.39 | Done, unless you object to `procedure` |
| Preview 0.1.5 after phase 4, and capping the owner's review queue at three finished pieces | Taken as recommended so embedded Rust users don't wait 56 pieces between 0.1 and 0.2-local, and builder throughput stays matched to solo review | Done, unless you object |
| Which systems 1.0 runs on, and how binaries ship on npm and PyPI | Taken as recommended: Linux and macOS on 64-bit ARM and x86, and Windows inside WSL2, with native Windows after 1.0. One optional npm package or Python wheel per system, kept under PyPI's 100 MB wheel limit | Done, unless you object |
| Whether there's also a hosted Lotaki, run for people who don't want a server | Open. It's a large part of why people pick Convex, and it's a business and not only software | Before 1.0 |
| Where SQL goes | Taken as recommended: after 1.0 | Done, unless you object |
| What's in 1.0 | Decided: time series, locations, shared documents, files and large totals are all included | Done |
| Who works on it | Decided: you, with AI agents. Dates come after pieces 1.1 to 1.12 have been measured | Done |
| Plugins can't change the parts that keep data safe, such as the commit thread, file format, tenant isolation, permission checks and backups. Plugins are written in Rust first, and WASM comes in 2.0. This isn't about the licence | Taken as recommended | Done, unless you object |
| One repository for Lotaki, separate ones for `servekit` and the languages | Taken as recommended. They start on your machine only | Done, unless you object |
| Name for the server library | `servekit` is a working name. It was free on crates.io on 29 December 2026 | Before phase 5 |
| Licence | Apache 2.0 for Lotaki and `servekit`, private for `kg` | Before publishing |
| When to go public | After phase 4 works | After phase 2 |
