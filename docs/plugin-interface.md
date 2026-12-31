# The plugin interface, tried on paper

Status: draft 5, 30 December 2026. This is piece 0.6. Nothing here is built. Reviewed four times. The fourth round found nothing new on this page. Draft 5 aligns `ReadPass` with the blocking core in phase 1 and distinct quota fingerprints in `used`.

[plugins.md](plugins.md) says what a plugin can do. This page says what the interface looks like to someone writing one, and what happened when we tried seven plugins against it. Fourteen things didn't fit, and a review found four more. Each has an answer below, and six of them touch the file format, which is why this comes first.

The code is a sketch. Names can change in piece 3.2. What each part gives and takes can't change any more without going back to piece 0.8.

## The gate

Every read and write in Lotaki goes through one place. Plugins, the planner, live queries, exports and the server all use it, and there's no other way to get a row.

```rust
/// Made by the core from a login or by your own code. A plugin can't make one.
pub struct Asking {
    chain: Vec<Identity>,        // login, person, whom they stand in for, every agent. Each has
                                 // at least one kind: member, guest, support, service, agent,
                                 // nobody. And the human behind it, if there is one
    sent_to: Vec<Provider>,      // model providers. Each has a list of columns and only narrows
    only: Option<Permissions>,   // the limit of a task or a cut-down key
    facts: Facts,                // facts from the login, each with an end
    purpose: Option<Purpose>,
    signed_in: SignedIn,         // how, how surely, when, from which network and device
    limits: TemporaryLimits,
}

pub enum Answer { Yes, No, Unknown }

impl Gate {
    fn read(&self, who: &Asking, what: ReadRequest) -> Result<ReadPass, Refused>;
    fn write(&self, who: &Asking, what: &Change) -> Result<WritePass, Refused>;
}

pub struct ReadPass {
    filter: Plan,                 // the part of the rules an index can use
    rest: RowRules,               // the part that's checked row by row
    mask: ColumnMask,             // hidden, shown in part, or open, per column and row
    holds_until: Option<Time>,    // the first moment anything in here can change by the clock
    depends_on: ReadSet,          // what the rules looked at
    reason: Reason,               // which role, share or limit said yes
    ticket: LogTicket,            // the entry for the access log
}

impl ReadPass {
    /// `filter()`, `holds_until()`, `depends_on()` and `reason()` read what's in a pass.
    /// Nothing outside the core can change it.
    ///
    /// For each row `None` if it's closed, otherwise the columns that are hidden or shown in
    /// part. It hands out no values, takes no quota and writes no log entry. It's for a sort,
    /// a limit, a total or a search that has to know before it can choose. What's chosen then
    /// goes through `release`, and that uses the same answer and doesn't ask twice.
    fn check(&mut self, found: &[Stored]) -> Result<Vec<Option<HiddenColumns>>, Refused>;
    /// The only way to turn stored rows into rows you can use. It checks, masks, counts
    /// quotas, writes the log entry, and with `wait` returns only once that's on disk.
    /// Blocking in the core (1.28); the async API (2.31) and server (5.7) await the flush
    /// or quota batch without holding a Tokio worker thread.
    fn release(&mut self, found: Vec<Stored>) -> Result<Vec<Row>, Refused>;
    /// For everything that isn't a row: a total, an empty answer, a key that found nothing.
    /// If a pass is dropped before anything was released, because of an error or a request
    /// that was given up, `Drop` writes a "given up" log entry (flushing when `wait` is on;
    /// no rows leave either way). Dropping one after `check` and handing on an answer is a
    /// bug, and the test kit looks for it.
    fn finish(self, what: Outcome) -> Result<(), Refused>;
}
```

- **Every identity in the chain has to say yes.** A model provider isn't one of them. It has no roles, only a list of columns, and what's missing there is masked for the whole chain. That's `may see` in [agents.md](agents.md).
- **Rows can be checked before they're counted as seen.** `source t | sort price | limit 10` checks 4,000 rows and releases ten. The log and the quota know about the ten, and about the question itself. A sort inside the engine reads values it doesn't hand out, and only core code and index kinds may do that. **Every step treats a value that `check` calls hidden as hidden,** filters, joins, sorts, searches and totals alike, also if it was a row policy of a plugin that hid it. Otherwise the order of the rows would give the values away. The test kit has a row policy that hides a column in some rows, and runs every step against it. A step from a plugin gets released rows and never stored ones. A total is finished with the keys it counted, as [permissions.md](permissions.md) says.
- **`holds_until` goes along with a write.** The commit thread compares it with the time of the commit, so access that ends while a write is waiting stops it.
- **A quota makes a read into a small write.** `release` and `finish` check the period's keyed row fingerprints in `used` so opening the same patient twice doesn't count twice, and record any new fingerprints or a portion of filter-only questions through the commit thread before anything is handed out. The one that every question costs is taken when the pass is made, also for a table that's only asked about through a link. That's the cost of a quota, and only tables with one pay it.
- **A write pass also says what the change opens.** For every link, team and column that a rule depends on, the schema already knows which permissions travel along it. Moving a file into a folder opens `viewer`, so the gate asks whether you may give `viewer` on that file. That's a handful of checks for a changed row, and none for a table where nothing decides access. For a fact about a person, such as their site, or a team with many single shares, there's no telling what it opens. Those take a right to give of their own, for administrators too.
- **These may read without a pass:** rebuilding an index, folding an import, clean-up, copying a lane, the check of the store, and undo while it works out its plan. `prove` reads its own plugin's tables for the installation, and nothing else. The list is in the code, CI compares it, and none of them can hand a row to anybody.

## A plugin

```rust
pub trait Plugin: Send + Sync + 'static {
    fn about(&self) -> About;                 // name, version, data version, interface version, needs
    fn install(&self, at: &mut Install) -> Result<()>;
}

impl Plugin for Audit {
    fn about(&self) -> About { About::new("audit", "1.0").data(1) }

    fn install(&self, at: &mut Install) -> Result<()> {
        at.table::<Entry>().on_undo(Keep).on_merge(MakeAgain);
        at.hook(Changes::any_table(), WriteEntries).reads_full().writes::<Entry>();
        at.action("audit.export", export).needs("audit.export");
        Ok(())
    }
}
```

`install` only says what the plugin has. The core compares that with what's stored and with the other plugins, and refuses to open if something doesn't fit. Nothing runs before that. A plugin gets a number the first time it's installed, which is never used again, and everything it owns carries it.

## The points

| Point | What you write | What the core gives you |
|---|---|---|
| Table | A type with `#[derive(Table)]`, and what undo and merges do with its rows | Migrations, access rules, branches, history, erasure |
| Hook | `before_commit(changes, tx)`, for many changes at once | Old and new rows, who and why, a transaction that sees what's already in it, full reads if declared |
| Index kind | Six functions, below | A private area that already understands branches and older moments, `allowed(rows)`, a budget |
| Column kind | Check, show, order as bytes, functions, merge | Storage as a built-in type, with the kind's name and version next to the column |
| Function | A pure function over values, for many rows at once | Types, limits |
| Source or step | Rows in, rows out | A pass for whoever is asking, a budget, a way to say what it depended on |
| Walk rule | `step(path, link, node)` returns follow at a cost, skip or stop | Only links and nodes this person may see, with hidden columns masked, so a cost gives none of them away, a small state for each path, the order of the walk |
| Worked-out relationship | `links(from)` returns each link with the rows it follows from | The rest of the walk |
| Worker | `handle(changes)`, for one tenant, in order | A saved position, an identity of its own, retries |
| Schedule, alarm | A time, and what to run | Once per tenant or once for the installation |
| Service | A typed trait another plugin can ask for | The right version, or a clear error |
| Action | A function with typed input | An API call, an agent tool and a command, each through the gate |
| Signing in | `prove(request, own)` returns which account, how surely, until when | `own` reads and writes this plugin's tables for the installation, such as password hashes, and no others. Limits on attempts, sessions, ending them |
| Route | A handler under the plugin's name | The request, and an identity: nobody, or whoever is signed in |
| Row policy | `policy(who, row, tx)` returns yes, no or unknown, which columns to hide, and until when that holds | It counts as one more `require`, so it can only narrow, and unknown closes. Reads of linked rows with full access, which count for the conflict check. The time of the transaction, and no other clock. If it uses up the time a query has, the whole query fails, since an answer with fewer rows would look right |
| Import | `read(source)` returns rows, each with the ID it has there | A layer of its own, checks before the reveal, replacing what the same source brought last time, carrying on after a stop |
| Temporary limit | `limit(whom, what, until, reason)` | Everything else, below |
| Acting for someone | A request for a right, for one run | The right, cut down to what everyone in the chain has |
| Secret | A name | The value, only inside a call to an outside service |
| Schema block | A parser for your own block | Its place in the schema, checked with the rest |
| Table for the installation | A table outside every tenant, if you allowed this plugin to have one | Keys of its own, workers and schedules of its own |

**An index kind** says how to turn a row into entries, how to search, how to search recent changes, what a search depended on, how to rebuild, and how to check itself. Two more things turned out to be needed. A search returns its rows in order with "nothing better than this is left", so "the ten nearest" knows when to stop. And it says what a search would cost, so the planner can choose.

## Seven plugins, step by step

### Audit

It writes a line for every change, in the same transaction.

1. A hook sees each changed row and adds an entry. Fits.
2. **Problem 1.** A branch has its own entries. When it's merged, the hook runs again on the parent, and the branch's entries come along too. Every change is written down twice.
   **Answer:** the log marks a row that a hook added, with the hook's number. A merge or a replay leaves those out and lets the hook make them again. A table can say `on_merge(Carry)` if its rows should come along as they are. *Touches the format: a field in the log record.*
3. **Problem 2.** Ann's phone number changes. The entry holds the old one, copied into the plugin's own column, which isn't sealed. Ann is erased, and her number is still there.
   **Answer:** a hook gets a personal value as a sealed one that it can store and can't open by accident. A column declared `carried` keeps the sealed bytes and which keys they need. It reads as "erased" once one of them is gone. If a hook opens a personal value and writes it somewhere else, the schema tool lists that, as it does for hidden columns. *Touches the format: a value with a list of keys. Agent runs need the same thing.*
4. Undo must not remove what the plugin wrote about the run. `on_undo(Keep)` covers it.
5. An import of 50,000 rows calls the hook with 1,000 changes at a time. Fits, because hooks take many at once.

### Geometry

It adds places and areas, and an index for "near here" and "inside this".

1. A column kind stored as bytes, with checks and functions. Fits.
2. **Problem 3.** The usual index for shapes is a tree whose top page changes with every insert. Written in the transaction, two people adding two trees on two continents would clash.
   **Answer:** an index that's updated in the transaction may only have entries that belong to one row, such as the grid cells a shape touches. Anything with shared pages is fed from the log. The test kit runs a thousand inserts at once and fails a kind that clashes.
3. **Problem 4.** "The ten nearest pumps Ann may see" can't be answered by asking for ten and filtering. **Answer:** the search hands out rows in order with the lower limit from above, and goes on until ten were allowed or the budget ends.
4. `inside(area)` in an access rule: only if the schema accepts the plugin for rules by name. If it's missing, the rule is unknown.
5. **Problem 5.** Version 2 of the plugin sorts differently, and the index on disk is in the old order.
   **Answer:** a column kind and an index kind have a data version, saved with every index they made. A change makes a new index beside the old one, and queries switch when it's ready. *Touches the format: the version in the index's record.*

### Knowledge graph

The long table in [plugins.md](plugins.md) was checked again with everything that's changed since.

1. IDs worked out from tenant, kind and code; ontology checks in a hook; watching a region. All fit as before. Importing a whole source is the import point. "Hide an edge when you can't see both ends" is a row policy that looks at two linked rows. The review found that both points were in [plugins.md](plugins.md) and missing here.
2. "Same as" links between two records of one pump are a worked-out relationship. **Problem 6.** There can be five reasons for one link, and Ann may see two of them. Is it visible?
   **Answer:** yes, if at least one reason is visible as a whole. A plugin hands over each reason by itself, up to eight. If there are more and none of those is visible, the core walks the stored links to find out.
3. Joining two nodes with 100,000 links is a change in stages, like a cascade. Fits.
4. Facts with "valid from" and "valid until" are a walk rule over two columns. Fits, and `now()` is the time of the transaction.

### Agents

The list at the end of [agents.md](agents.md) names what the runtime needs from the core. Each line has a place above.

1. A step and its changes in a branch are one transaction, because a branch is in the lane of its parent. Fits.
2. Contents that need the run's key and the keys of 90 people: the `carried` value from problem 2.
3. What a run may send to a provider: the provider's list of columns is in `sent_to`, and the gate masks the rest.
4. **Problem 7.** A step in a branch is itself recorded by the plugin, in tables that must not be in the branch, or they'd vanish with it. **Answer:** a transaction may write to a branch and to its plugin's own tables in the parent at once, if those tables are declared `outside branches`. That works because it's one lane and one batch. *Touches the format: a transaction can carry more than one tenant number of the same lane.*
5. A harness in a program of its own signs in with a key that's cut down to one run. Fits.

### Signing in

1. **Problem 8.** Accounts exist before anyone has chosen a tenant. We'd planned to put tables for the installation into `home`. But `home` flushes every write and tells every lane about each one, and a login updates "last seen" all day long.
   **Answer:** they go into a hidden tenant of their own, in an ordinary lane, with its own keys, backups and limits. `home` keeps only what lanes rely on. *Touches the format: a reserved tenant number.*
2. **Problem 9.** Accounts and tenants can then be in two lanes, so one transaction can't cover both. Bob accepts an invitation: his account is made in one place and his membership in the other.
   **Answer:** the invitation is the anchor. It has an ID, the membership is made with that ID as its write key, and a job finishes whatever a crash left half done. Bob sees "joining" for a moment.
3. **Problem 10.** Workers run per tenant, and sending "confirm your email" belongs to none. **Answer:** workers, schedules and alarms can be declared for the installation. They see only tables of the installation.
4. **Problem 11.** Checking a password properly takes 64 MB and a tenth of a second on purpose. A thousand attempts at once would take 64 GB.
   **Answer:** `prove` runs outside any transaction, on threads of its own, with a limit on memory. Attempts wait in a line in which known devices come first.
5. An unknown address and a wrong password give the same answer, after the same time. The test kit measures that.
6. A session is made by the core. The plugin says who, how surely and until when, and never sees the token again.
7. An invitation gives a role through the gate, as Ann. When Bob accepts, the gate asks again whether she may. She isn't there to ask, so the core makes the `Asking` from the invitation: Ann, with what she holds at that moment and without her login. The invitation keeps the values of the facts that came with her login, and the purpose. For `login.` followed by `within` it keeps the answer: `login.second_factor within 15 minutes` was yes, and stays yes for this invitation. With those, every condition is asked again in full at the moment Bob accepts, against the rows, roles and columns as they are then. An invitation ends after 7 days unless you say otherwise, and Ann, or anyone who may take that role away, can withdraw it before.

### Unusual behaviour

1. **Problem 12.** The worker has to follow the access log, and workers only follow the change log. **Answer:** a worker names what it follows: changes, the access log, or both. Following the access log needs the right to read it, and that's asked for when you install the plugin.
2. The picture of each person is sealed with their key. An installed plugin can ask for "a value sealed for this person" without marking a column of that person's table. Fits, through `carried`.
3. **Problem 13.** The page promised that the plugin stops by itself when it wants to hold back too many people. A plugin that has gone wrong is the one that won't do that.
   **Answer:** the core counts. Each plugin may have limits on at most 1 in 20 people of a tenant at once, or 3 if that's more. After that the call is refused and administrators get an alarm. You can change the number.
4. A limit on somebody who's signed in to several tenants: the plugin runs per tenant and limits what the person does there. Ending the login itself is a separate call, which only a plugin for the installation can make.
5. **Problem 14.** Somebody could get another person held back on purpose, by trying Ann's name from strange places. **Answer:** only what was done with a login that worked counts towards a picture. Failed attempts don't.

### Two graph rules

1. **Cheapest route.** `step` gives each link a cost, and the walk is declared "cheapest first", so the core keeps the order. A path has room for 64 bytes of the rule's own, for example the cost so far by kind. Fits.
2. **Links that count between two dates.** Skip everything else. Fits. With an index over the two columns the planner can leave those links out before the rule is asked.
3. Both have to give the same answer twice, so a rule gets the transaction's time and a fixed seed, and no clock of its own.
4. Undirected walks, several starting points and "stop at the first pump" are settings of `walk`, and need no plugin.

## What changes in the core plan

| | What | Settled in |
|---|---|---|
| 1 | A log record names the hook that added a row | 0.5, 1.11 |
| 2 | A value can be sealed with a list of keys, in any column declared `carried` | 0.5, 7.7 |
| 3 | An index has a kind, a version of that kind, and can stand beside its successor | 0.5, 1.14 |
| 4 | One transaction can write to a branch and to tables outside branches, in the same lane | 0.5, 1.11 |
| 5 | A hidden tenant for the installation, with a reserved number, in an ordinary lane | 0.5, 1.10 |
| 6 | Every table, index, hook and record carries the number of the plugin that owns it, and permissions and column kinds have numbers of their own | 0.5, 1.10 |

The gate comes before anything reads rows (piece 1.28). Hooks take many changes at once from the start (1.19). Everything else on this page can be added in its phase without changing what's stored.

## What we didn't try

- WASM plugins. The signatures pass batches and no borrowed pointers, which they'll need, and nothing more was checked.
- A plugin that offers a storage engine or a network protocol. Those stay closed.
- How long any of this takes. Hooks, the gate and walk rules each have a goal in [benchmarks.md](benchmarks.md) or get one in the brief of their piece.
