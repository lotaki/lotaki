# Lotaki plugin design

Status: draft 9, 30 December 2026. Planning only, nothing here is built.

Lotaki has a small core that never changes shape, and everything else plugs into it. Full-text search, vector search and graph walks are plugins that ship in the box. A knowledge graph like kgkit is a plugin you add. They all use the same interface, so if the built-in ones can't be written with it, the interface isn't good enough yet.

## Using one

```rust
let db = App::open("./data")
    .plugin(Search::default())
    .plugin(KnowledgeGraph::new(ontology).embedder(my_embedder))
    .await?;

let acme = db.tenant("acme").as_person(ann.id);
acme.ask_text("source kg.related_to($id, depth: 2) | limit 10", params!{ id: "S-101" }).await?;
```

A plugin's functions work in DQL, DTL, the query builders and later SQL. It can add its own typed Rust API next to them.

## What stays closed

Plugins can't replace or reach into these, because they're the parts that keep your data safe:

- the commit thread and the order of writes
- the log format and the row format
- tenant isolation
- conflict checks
- backup and restore
- permission checks and the access log

A plugin never sees a raw storage key, and everything the interface gives it is limited to one tenant. There are two exceptions. One is a list of alarms and a stop signal, which hold a tenant's number and a time and no data. The other is tables for the whole installation, which only a plugin you've allowed that by name can have. For a native plugin that prevents mistakes and not attacks: it runs inside the database, so installing one means trusting it like your own code. WASM plugins, later on, are properly fenced in.

## What you can plug into

| Point | What it does | Example |
|---|---|---|
| Tables and migrations | Own tables under the plugin's name, with numbered migrations | `kg.node`, `kg.edge` |
| Tables for the installation | Own tables that belong to no tenant, with keys of their own. You allow this plugin by plugin | Accounts of people who work in several companies |
| Functions | A function that returns one value | `kg.node_id(kind, code)` |
| Sources and steps | Rows you can start a query from, or a new step in one | `kg.related_to("S-101")` |
| Before-commit hooks | Check, reject or add writes in the same transaction. A hook can ask to read past the access rules | Refuse an edge type the ontology doesn't allow |
| Imports | Load a large source in stages, with your hooks running, then show it all at once | Replace everything from one source |
| Row policies | Hide rows or columns on every read. A policy knows who's asking and can look at other tables | Hide an edge when you can't see both of its ends |
| Index kinds | A new kind of index, with its own search | trigram, geometry |
| Workers | Read the change log in the background with a saved position, as a named identity with its own access | Create embeddings for new nodes |
| Schedules | Run a worker at set times, or once at a chosen moment | PageRank every night |
| Services | Offer something typed to other plugins, or ask for it | An embedder, a text generator |
| Schema block | A block of its own in the schema language, checked with the rest | `agent triage:` |
| Secrets | Keys for outside services, sealed with the root key and never handed to the plugin's own tables | The key of a mail service |
| Acting for someone | A right the core gives for one run. A plugin can't give it to itself | An agent working for Ann |
| Agent parts | A harness, tool, context, guard, sandbox or approver for [agents](agents.md) | A plan-then-act loop |
| Actions | A named operation that becomes an API call, an agent tool and a `lotaki` command | `kg.import` |
| Signing in | A way to prove who somebody is. The server makes the session, and the core decides what that person may do | Passkeys, a company login |
| Temporary limits | Take a part of someone's access away for a while, with a reason. It can never give any | No exports for Ann until a second factor |
| Routes | Web addresses of its own, under the plugin's name | `/auth/callback` |
| Walk rules | Which relationships a walk follows, in which order and at what cost | Follow only links that are valid today |
| Worked-out relationships | Links that aren't stored but follow from a rule | "Part of" through every level |
| Column kinds | A kind of value with its own checks, order, functions and way of merging, stored as one of the built-in types | A temperature with its unit |
| Studio half | Pages, and panels on other pages, in Studio. An npm package next to the crate. Always optional | A list of sessions, a graph explorer |

The server's network protocols aren't on this list for version 1. Neither are storage engines, which stay an internal choice.

## Example: a login plugin

`servekit-auth` gives a server the basics: keys, sessions, tokens and OIDC. `lotaki-auth` is a plugin on top of it, for products that need more: accounts with passkeys, passwords or a link by email, a second factor, signing in through another service, organisations with invitations, a list of devices you're signed in on, and signing in as a customer to help them. Company logins through SAML and people taken over from a company's directory come in 1.2.

It uses only what's in the table above: tables for the installation, sealed personal columns, sign-in, routes, secrets, actions and workers.

| The plugin decides | The core decides |
|---|---|
| Who this is, how surely, and until when | What they may read and change |
| Which facts come with the login, such as a department | Which of those facts a rule may trust. The schema names them, and they end when the login does |
| What the sign-in pages look like | How many attempts are allowed, and for whom the server may name a person |
| Who has an account | Which companies that person belongs to, and with which roles |
| That an invitation was sent and accepted | What the invitation gives |

So a mistake in a login plugin can let the wrong person in as Ann. It can't give anybody more than Ann has, reach a tenant the login wasn't given, or turn off the access log. Installing one still means trusting it, because it runs inside the server. A plugin can't hand out full access. If you replace a login plugin, people keep their roles, since those belong to the person's row and not to the plugin.

Four things need more care than the rest:

- **Accounts** belong to the installation, since one person can work for several companies. If one company erases Ann, her membership and everything that company held about her go. Her account stays until she deletes it, or until no company is left that she belongs to.
- **An invitation is a gift that waits.** It's Ann who gives Bob the role, so she needs the right to. That's checked again when Bob accepts. If Ann has left by then, an administrator has to confirm it. The plugin itself has no right to give roles.
- **Signing in as a customer** is a call of its own that names both people. The plugin can't just say "this is Ann". It needs a right that the customer can refuse, and it can't give access, approve anything or change how Ann signs in.
- **Limits on attempts** count by where they come from as well as by account, and a device that signed in before isn't locked out by somebody else's wrong passwords.

In a program that embeds Lotaki there's no server, and you call the same plugin from Rust.

Its Studio half adds pages for people, sessions, invitations and connections. Leave it out and everything works from the API and the command line. The sign-in page itself comes from the server and never from a Studio plugin, because a page that other plugins can read shouldn't ask for a password.

## Example: noticing unusual behaviour

Ann opens thirty customers a day. Tonight her login opens four thousand, from a country she's never been in. `lotaki-watch` is a plugin that notices, and can act on it. It's never installed by itself, since a wrong guess gets in somebody's way.

**How it works.** A worker follows the access log and keeps a small picture for each person and role: which tables, how many rows, at what times, from which networks and devices. New behaviour is compared with that and with what others in the same role do. Counting is the default. You can plug in a model of your own for the score, through a service.

Only what somebody asked for counts, and it counts for the human who asked. Rows that arrive in a live list, what a colleague does while standing in, support signed in as a customer, a program that names a person, and failed logins don't change anybody's picture. Otherwise Bob could get Ann held back by changing 500 rows she has open.

**What it does then** goes up in steps, and you choose how far for each table and role:

| Step | What happens |
|---|---|
| 1. Tell | An alert in Studio with the reason in plain words. By email or webhook only a link goes out, with no name in it |
| 2. Ask | The next request needs a second factor that was already set up. If it's Ann, she's through in ten seconds |
| 3. Hold back | No exports, no long lists, a lower quota. Ordinary work goes on |
| 4. Stop | A limit on the login, key or agent that covers everything but signing in again |

**So that it doesn't lock out a doctor:**

- It starts by only watching. For the first 30 days it shows what it would have done, and you turn on each step yourself, role by role.
- It can only make a [temporary limit](permissions.md#unusual-behaviour), which ends by itself and can't be repeated for ever. It never takes a role away and never gives anything.
- You mark tables and roles it may never hold back, and there it only tells. Emergency access and the rescue actions always work.
- A person who's held back sees that they are, and what to do: confirm with the second factor, or ask somebody named there.
- If one cause wants to limit more than a few people, it makes no new limits for that cause, keeps the ones for the strongest cases, and tells a person at once. The core has a limit of its own on top, for a plugin that has gone wrong.
- "That was fine" on an alert counts for the next time. It can't come from the person it's about, and it's logged.

**What it can't do.** The access log is up to a second behind and a judgement takes time, so somebody fast gets a first handful. Quotas in the core are what stops the four-thousandth customer. It sees only what's logged, so with `reads` off or a full log it says that it's half blind. Somebody patient who takes a little every day can stay under it. A login that several people share, a role with one person in it and somebody in their first weeks have no useful picture, and it says so for each. And the tables you mark as never held back are often the ones a thief wants, so give those a quota.

**About privacy.** The picture of each person is personal data. It's sealed with that person's key, goes when they're erased, and is kept for 90 days unless you change that. It holds counts and no values. Watching employees is regulated in many countries, so the docs say plainly that you have to check what applies to you before turning it on.

It uses only what's in the table above: a worker that follows the access log, own tables, a schedule, a service, temporary limits and an optional Studio half with the alerts, the reasons and a button to lift a limit. Following the access log is a right you give when you install it. The worker's own reading makes one entry a day, or it would read its own entries for ever. Someone else could write a better one with the same points.

## Example: changing how the graph behaves

Some plugins have to go deeper than adding a table. These points are for them:

- **A walk rule** is asked at every step: follow this link, skip it, or stop, and at what cost. With that you can write the cheapest route, links that only count between two dates, or a walk that prefers trusted sources.
- **Worked-out relationships** let a walk use links nobody stored, such as "the same as" or "part of" through every level.
- **An index kind of its own** can lay out a graph differently, for example packed for very large ones that rarely change.

They change what a walk finds, so they're held to more:

- The core checks access before the plugin is asked. A rule never sees a node or link the person can't see, so it can't mention one either.
- A worked-out link is visible only if everything it follows from is. If A is part of C because of B, and Ann can't see B, she doesn't get the link.
- An index that can't leave out hidden nodes on the way isn't used for people who don't see everything. Its shortcuts and costs would give them away. Those people get the plain walk.
- A rule only applies where the schema names it, for one table of links or one walk. Installing a plugin changes nothing by itself, and `explain` shows which rules were used.
- It never applies to the walks that permissions use, such as access passed down from a folder. Access rules use only the core's own functions and types. If you want a plugin's function or column kind in one, the schema has to accept that plugin by name, and if it's missing the rule is unknown and opens nothing.
- What it reads counts for conflicts and live queries, and it works on the same moment as the rest of the query, in branches and in the past too.
- It has to give the same answer for the same input. The test kit runs every walk twice, and compares an index kind with a walk that doesn't use it.
- Budgets still end a walk that gets too long, and the result says so.
- Two plugins that both want to set the order of the same walk don't get mixed. The schema has to choose one.

A plugin can also offer a faster way to run a part of a query, through an index kind that says what it would cost. The planner may pick it, and the result has to be the same.

## The rules that keep plugins from breaking each other

A 2025 study of more than 400 Postgres extensions found that 16.8% of them were incompatible with at least one other ([Kim et al., VLDB](https://www.vldb.org/pvldb/vol18/p1962-kim.pdf)). These rules exist because of that.

Each plugin has a unique name and everything it creates sits under it. Only the plugin can write to its own tables, unless it marks one as open. That's how a knowledge graph can promise that no edge skips its checks.

Hooks run in a fixed order: by declared dependency, then by name. A hook has to say up front which tables it cares about, and which tables and columns it writes. The core refuses any other write. If it also says what it reads, it's held to that too, and [agents.md](agents.md) says why you'd want to. It sees the transaction as it stands, including what earlier hooks added, and a chain of hooks setting each other off is cut at a fixed depth with an error.

Hooks run on the caller's thread before the transaction reaches the commit thread, and so does the work of an index kind. A slow or crashing one hurts its own caller and nobody else. Whatever a hook reads counts in the conflict check. The transaction may be retried, so a hook can run more than once and must not send emails or call other systems. That's what workers are for.

Some checks need to see more than the caller may, such as "only one outgoing edge of this type". Checked through the caller's eyes, a hidden edge would be missed and the rule broken. So a hook can ask for a full read. It still counts for conflicts, and an error from such a hook can say which rule failed but not what was hidden.

Row policies are applied by the core wherever rows are read: every query language, plugin sources, search hits, live queries, branches, and each step of a graph walk. A plugin can't forget to apply another plugin's policy. When several apply, a row has to pass all of them. A plugin's policy works like a `require` in [permissions.md](permissions.md): it can take access away and never give it. A few small leaks remain and are documented: a clash on a unique value or a refused delete shows that a hidden row exists, and hidden rows still influence search ranking within the same tenant.

Plugins depend on each other by name and version, and the database refuses to open if the set doesn't fit. Loops aren't allowed.

## Index kinds

An index kind chooses when it's updated:

- In the transaction, for small and fast updates. It gets a private area in the store, written in the same batch as the rows. Each entry is stamped with its LSN by the core, so branches and history work without the plugin doing anything. Counts are changed with `add`, which combines. An index on a column that itself uses `add` makes that column's changes clash, because the final number isn't known until the commit.
- From the log, for slow ones. It keeps its own files and saves the log position it has reached. It also has to search a short list of recent changes directly, so results are never behind.

It has to provide six things: work out its entries for a changed row, search, search recent changes, say what a search depended on, rebuild from the rows, and check itself against the rows. The fourth is what makes conflicts and live queries right. If it can't be precise it answers "the whole table". The core handles the rest, which is tenancy, positions, restarts, row policies, and checking hits against the current row.

Filters are passed into the search. This matters for vectors: if you ask for the 10 nearest pumps and the filter only runs afterwards, you may get two. The index asks the core "is this row allowed?" as it goes and keeps looking until it has enough or runs out of budget.

Every search and graph walk carries a budget for rows, bytes and time. If it runs out, the result says it's incomplete.

## Workers

A worker receives changes in order for each tenant, one runner at a time. If it writes back to Lotaki, its saved position is stored in the same transaction as its writes, so a crash can't apply them twice. Calls to outside systems can still repeat, and each change carries a stable ID you can use to spot that.

A change that keeps failing is handled the way the worker chose: stop at it, which keeps everything after it in order, or put it in a failure table and move on. Stopping is the default. If the log was trimmed past a worker's position, it's told so. A worker that only keeps something up to date starts again from the rows. One that calls outside systems says so when it's declared, and then it stops and asks you, because starting over could send every email again.

## Two ways to run a plugin

| | Native | WASM |
|---|---|---|
| Written in | Rust | Anything that builds a WASM component |
| Added | When you build your program or server | At run time, on a running server |
| Trust | Full, same as your own code | Sandboxed, with permissions you grant |
| Can use | Everything above | Functions, sources, hooks, workers, services, actions |
| When | Before 1.0 | After 1.0 |

Native plugins are ordinary crates. There's no loading of `.so` files, since Rust has no stable binary interface and a mismatch would crash the database. If you run Lotaki as a server and want a native plugin, you build your own server binary with a few lines of Rust, and `lotaki build --with <crate>` will generate that for you. If you want the crate's Studio half too, this builds Studio again and needs Node on the machine that builds. Running the server never does.

WASM comes second because each call copies data across a boundary, and that cost has to be measured before anyone promises it for hooks. The native interface is designed with it in mind: no borrowed pointers into the engine, no generic types across the boundary, and calls that pass batches of rows.

## Versions and missing plugins

A plugin declares its own version, the plugin interface version it needs, and its data version. Migrations only go forward. Opening data written by a newer plugin fails with a clear message.

If you open a database without a plugin that was used before, you can still read its tables. You can't write to them, because its checks wouldn't run, and queries using its index kinds return an error naming the missing plugin. If the plugin had row policies the tables can't be read either, since that would quietly show hidden rows. A walk that names a rule from it is an error, and never quietly runs without the rule. A column of its kind can still be read, as the built-in type it's stored in. An administrator can override both on purpose.

Removing a plugin is a separate command that shows what it will delete.

The plugin interface stays marked unstable until a real knowledge graph has been built on it. After that it follows semantic versioning, and a test kit lets plugin authors check their work: index kinds have to match a full rebuild, hooks have to survive being run twice, and workers have to survive being killed.

## Does kgkit fit?

kgkit is a Go library on fabriq. It stays as it is. What follows is a paper check that a Rust knowledge graph plugin with the same abilities could be built on Lotaki without changing the core. I've called it `kg` here.

| kgkit has | In Lotaki | Fits? |
|---|---|---|
| Around a dozen of its own tables, with migrations | Tables and migrations | Yes |
| Node IDs worked out from tenant, kind and code | A function that's given the tenant's lasting name, plus ordinary upserts. A branch uses its parent's name, so IDs match | Yes |
| Ontology checks on every write | Before-commit hook on owned tables, with full reads | Yes |
| Snapshot hook and per-tenant epoch, to keep multi-step reads and writes consistent | Not needed, since a Lotaki transaction reads one snapshot and is conflict checked | Yes, and simpler |
| Assertions that can never be changed | Hook that refuses updates. Erasing a person still wins | Yes |
| Neighbourhood, ancestor and descendant walks filtered by type, status and scope, with budgets | Built-in `graph` index over any table with a source and target column | Yes, after a core change |
| JSON attributes, text arrays, indexes on parts of them | JSON and array columns, expression indexes, and indexes with one entry per array item | Yes, after a core change |
| Fuzzy matching on labels and codes | Part-word matching in the search plugin | Yes, from phase 3 |
| Vector search filtered by kind, dataset and scope | Filters passed into the index | Yes |
| Access policy and field redaction, for people and for background work | Row policies that can look at both ends of an edge, and workers with their own identity | Yes |
| Embedding, linking and promotion in the background, with checkpoints and a failure table | Workers | Yes, and simpler |
| Embedder, reranker and language model supplied by the app | Services | Yes |
| Swappable resolver, scorer and explainer | The plugin's own Rust options | Yes |
| Replacing a whole source of up to 50,000 staged items at once, with checks and removals | An import that replaces a source: runs hooks, removes what's gone, refuses if someone changed it meanwhile | Yes, from phase 2 (piece 2.29) |
| Watching a region of the graph | A live query over the walk, run again when something in it changes | Yes, once re-running is proven on busy graphs |
| Radius and containment search | The built-in location index | Yes, from phase 9 |
| PageRank, communities, link prediction | Workers on a schedule that read a snapshot and write scores | Yes |
| Facts with "valid" and "recorded" times | Ordinary columns and filters | Yes |

Three things changed in the core plan because of this check: JSON and array columns, expression indexes, and a graph index that works over any edge table where the first draft only followed foreign keys.

A review checked this table against kgkit's real code and found gaps in the interface: hooks that could only see what the caller sees, policies that couldn't look at another table, no schedules, and workers with no identity. They're fixed above, and piece 0.6 tries the whole table again on paper before the file format is settled.

Live queries can follow a graph walk, where kgkit's own `Watch` matches on kinds, edge types, root IDs, scopes and a few other fields. That still has to be proven on a busy graph.

kgkit's licence is proprietary, and Lotaki is likely to be open source. The `kg` plugin can live in its own private repository, which also proves that plugins work from outside.
