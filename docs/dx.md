# Using Lotaki

Status: draft 13, 30 December 2026. Planning only. None of this API exists, it's the target the engine has to be built to reach. Two fresh agents each tried to write twelve tasks from this page alone. From draft 9, four couldn't be written at all. From draft 10 all twelve could, ten of them with guesses. This draft answers the second one's findings, and nobody has tried it since.

Lotaki's API is its own. fabriq is the baseline we measure against, and nothing here has to look like it.

## A first program

```toml
[dependencies]
lotaki = "0.1"
tokio = { version = "1", features = ["full"] }
```

```rust
use lotaki::prelude::*;

#[derive(Table, Clone)]
struct Project {
    #[key]
    id: Id<Project>,
    #[unique]
    name: String,
}

#[derive(Table, Clone)]
struct Task {
    #[key]
    id: Id<Task>,
    title: String,
    project: Link<Project>,
    status: Status,
    due: Option<Date>,
    price: Decimal<2>,
}

#[derive(Choice, Clone, Copy, PartialEq)]
enum Status { Open, Done }

lotaki::app! { App { tables: [Project, Task] } }

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = App::open("./data").await?;
    let acme = db.tenants().create_if_missing("acme").await?.full_access();

    if acme.from::<Project>().count().await? == 0 {
        let (website, fix_page) = (Id::new(), Id::new());     // before the block, not in it
        acme.write(async move |tx| {
            tx.insert(Project { id: website, name: "Website".into() }).await?;
            tx.insert(Task {
                id: fix_page,
                title: "Fix the leaking pump page".into(),
                project: website.into(),
                status: Status::Open,
                due: None,
                price: dec!(19.99),
            }).await
        }).await?;
    }

    for task in acme.from::<Task>().filter(|t| t.title.contains("pump")).all().await? {
        println!("{} {}", task.title, task.price);
    }
    Ok(())
}
```

- **`app!`** lists your tables, so the database, tests and the migration tool all know them. Leave one out and using it doesn't compile.
- **`open`** makes the folder if it isn't there. A change to your structs that can't lose anything, such as a new optional column, is applied when you open. Any other one stops with `Error::NeedsMigration`, which holds the plan. You run it with `lotaki migrate`, or with `App::open("./data").migrate(plan)` in a program that lives on a customer's laptop.
- **A tenant has to exist** before you use it, so a typo in a name can't quietly start an empty one. You get `Error::NoTenant` the first time you use it. `create_if_missing` only takes a name written in your code, as here, so a name from a URL doesn't compile there. For those you have `create`, which fails if the tenant exists. Once your app has access rules, `create` also wants [the first administrator](#the-first-day).
- **`Id::new()`** makes an ID in your program. You can use it before the row is saved, and `.into()` turns it into a link. Make IDs before the block. Then a second try writes the same rows, and not two of everything.

### Which version has what

| | From preview |
|---|---|
| Tables, queries, `contains`, paging, writing, DQL, tests, `.full_access()` | 0.1 |
| Embedded Rust and shell with text search (`matching`), access rules, roles, live queries, jobs, reactors, approvals and write previews | 0.1.5 |
| The TypeScript and Python clients, functions, procedures and tables in TypeScript and Python, the first agent tools, all on your own computer | 0.2-local |
| Server for other computers, the Go client, backups, the browser page | 0.2 |
| Meaning (`near`), walks, recall, branches, undo, history, erasing a person | 0.3 |
| Time series, locations, files, shared documents, tables that merge, agents inside Lotaki | 0.4 |

The rest of this page shows 1.0. A version that doesn't have something yet doesn't compile it, so you never turn on a setting that quietly does nothing.

## Queries

You write a query once. It has types, it works the same embedded or over the network, and you decide at the end whether you want it once, page by page, or live.

```rust
let pumps = acme.from::<Asset>()
    .filter(|a| a.status.eq(Active).and(a.site.eq(site)))
    .matching("leaking pump")
    .with(|a| a.site)
    .limit(20);

pumps.all().await?;       // a list
pumps.live().await?;      // the list, then every change to it
pumps.explain().await?;   // how it will run and what it costs

acme.get(asset_id).await?;                  // one row by its ID, or None
acme.load(asset_id).await?;                 // the row, or Error::NotFound
acme.from::<Project>().find(|p| p.name, "Website").await?;   // by a unique column, or None
```

The other steps. The names can still change:

| You want | You write |
|---|---|
| Sort | `.sort(\|a\| (a.due.asc(), a.name.desc()))`. Rows without a value come last in both directions, unless you add `.empty_first()` |
| Related rows | `.with(\|a\| a.site)`, then `for (asset, site) in rows`. `site` is an `Option`: it's `None` if there's no site or you may not see it. The asset stays in the list either way |
| One, or how many | `.first()`, and `.count()`. They come before `limit`, and `count` always counts everything |
| The other direction | `.with_many(Note::ASSET)`, giving each asset with its notes |
| Closest in meaning | `.near("pumps that leak")` |
| Best match first | Nothing. That's the order after `matching` and `near`, unless you sort. A row matches with any of the words, and more of them put it higher |
| Only some columns | `.pick(\|a\| (a.name, a.status))` |
| Totals | `.group(\|a\| a.status).totals(\|a\| (count(), a.price.sum()))` |

There's no separate object for search, for vectors, for graph walks or for live data. They're all steps in the same query, so you can combine them and there's one thing to learn.

**The order you write the steps in doesn't matter,** which is why there's one `sort` with everything in it, and `limit` or `page` comes last. After it, only the calls that run the query are left, so `.limit(20).filter(…)` doesn't compile. It could mean "filter first" or "filter those twenty". If you do want the second, DQL has it, because its steps run in the order you write them.

| In a condition | |
|---|---|
| Compare | `eq`, `lt`, `at_most`, `gt`, `at_least`, `between(a, b)`, `one_of([a, b])` |
| Not equal | `ne`, or for a column that can be empty `ne_or_empty` and `ne_and_set` |
| Empty | `is_empty()`, `is_set()` |
| Text | `contains`, `starts_with`. Capitals count, unless you write `t.title.any_case().contains("pump")` |
| Join them | `a.and(b)`, `a.or(b)`, `a.not()` |

**A column that can be empty has no plain `ne`.** Does "due isn't Friday" include tasks with no due date? DQL says no and an access rule says yes, so in Rust you say it. The other comparisons never fit an empty value: overdue is `t.due.lt(today)`, and tasks without a date aren't in it. A condition on such a column has no `not()` either, since that would bring the question back. Rust's own `==` doesn't work in a condition.

**Changing many rows** is a step on the same query, inside a write block: `tx.from::<Task>().filter(|t| t.project.eq(website)).set(|t| t.status, Done).run()`, or `.delete()`. Without a filter it doesn't compile, unless you write `.every_row()`. It gives back how many it changed.

### Page by page

```rust
let page = tasks.page(20).after(cursor).await?;   // cursor is None for the first one
page.rows;
page.next;                                        // Some(cursor), or None at the end
```

A cursor turns into short text for a URL and back. It holds where the last row stood in your sort order, and its ID, so fifty tasks due on the same day are no trouble. Rows added at the top don't push others onto the next page twice. It also knows which query it's from. If the filter or the sort has changed since, you get `Error::OtherQuery`, and you start at the first page. A row whose sort value changes in between can show up twice or not at all. If that matters, `.page(20).same_moment()` reads every page as the first one was, for up to 5 minutes, or for as long as you keep history on a table that has it. After that it's `NotKept`, and you start again. There's no `skip`: on page 500 it would read 10,000 rows to throw them away.

### Live

```rust
let mut changes = tasks.live().await?;
while let Some(change) = changes.next().await {
    match change? {
        Live::Start(rows)             => {}   // the whole list. Throw away what you had
        Live::Added { row, at }       => {}
        Live::Changed { row, at }     => {}   // `at` is its place now
        Live::Removed { id }          => {}
        Live::Caught { up_to }        => {}   // a connection was lost and is back
    }
}
```

**`Start` can come again at any time,** and it always replaces the list. That happens when somebody's access changed, so rows they may no longer see are gone, or when the server can't work out the single changes. The loop only ends with an error if the person may not ask at all any more, because they left the tenant or their login ended. If you read slowly, several changes to a row arrive as one, and nothing piles up in memory.

To send it through a web server of your own, every `Live` turns into JSON, and `changes.position()` is text for the browser to keep. When it comes back, `tasks.live_from(position)` goes on from there, or begins with a `Start` if the position is too old or the query is a complicated one. A position from another query or another person is `Error::OtherQuery`. With Lotaki's own server and TypeScript client you write none of this.

## Getting started with people and a server

```rust
let acme = db.tenant("acme").as_person(ann.id);
```

You always say which tenant and who's asking, so access rules work the same inside your program as they do on a server. A script or background job that acts for nobody uses `.full_access()`, and the log says so. Agents and services have `.as_agent("planner", ann.id)` and `.as_service("billing")`.

Access rules arrive in preview 0.2-local. In 0.1 only `.full_access()` exists, so no table closes by surprise when you upgrade. Rules have no effect on code that still uses it, so `lotaki dev` lists every place that does.

On a server, change one line and the rest of your code stays put, as long as the login has the right to name a person. Any other login can only act as itself:

```rust
let db = App::connect("lotaki://db.example.com").key(key).await?;
```

For local work there's one command. `lotaki dev` starts the database, applies schema changes as you save, regenerates your types and, from preview 0.2 on, opens a browser page where you can look at the data and try queries. One program at a time can have a folder open. While `lotaki dev` has it, `App::open` on the same folder gives `Error::InUse`, and you connect to `lotaki://localhost` with the key it prints.

### The first day

Once you have access rules, every tenant has at least one administrator, from the moment it's made. That person's row is made with it:

```rust
let mia = Person { id: Id::new(), name: "Mia".into(), email: "mia@acme.example".into() };
let mia_id = mia.id;
db.tenants().create("acme").admin(mia).await?;

let as_mia = db.tenant("acme").as_person(mia_id);
as_mia.write(async move |tx| tx.insert(Person { id: ann_id, name: "Ann".into(), email: "ann@acme.example".into() }).await).await?;
as_mia.roles().give("engineer", ann_id).everywhere().await?;
```

Your rule file says what an administrator can do, in a role with that name. Leave out `.admin(…)` and it doesn't compile. Adding `access` to an app that has tenants already is a migration that asks who the administrator of each one is.

## Your schema, once

```rust
#[derive(Table, Clone)]
#[table(search(name, notes), meaning(from(name, notes), size = 768))]
struct Asset {
    #[key]
    id: Id<Asset>,
    name: String,
    notes: String,
    site: Link<Site>,
    status: Status,
    price: Decimal<2>,
}
```

| For | Type | Written |
|---|---|---|
| Money and other exact numbers | `Decimal<2>`, with the number of places | `dec!(19.99)`. A float or another number of places doesn't compile. From text it's `"19.99".parse()?`, which refuses a third place. `a + b` and `price * 3` stay exact. Anything that can't, such as a tax rate, says how it's rounded: `price.times(rate).round_half_up()` |
| Measurements | `f64` | `10.0`, because `10` doesn't compile |
| A day | `Date` | `date!(2027-01-08)` |
| A moment | `Time` | `Time::now() - days(1)`, or `friday.end_of_day(tz!("Africa/Lagos"))`. A zone that doesn't exist doesn't compile, and `Zone::parse(text)?` is for one a person typed |
| One of a few words | An enum with `#[derive(Choice)]` | `Active` |
| Another row | `Link<Site>` | `site.id.into()` |

`#[unique]` on a column, or `#[table(unique(project, title))]` on several. That's always within one tenant, so two customers can each have a project called "Website", and neither learns about the other. The table that holds your people is marked `#[table(people)]`, so `as_person` knows what kind of ID to expect.

Search and meaning belong to the table and not to a field, so you never have to fill them in. `meaning` keeps an embedding up to date in the background using whichever embedder you've configured, and you never write that pipeline yourself. If a table needs two of either, give them names: `search(name = title)`, and then `.matching_in("name", "pump")`.

`#[table(history = "90 days")]` keeps old versions, for reading a row or a whole query as it was. **Turn it on before you need it,** because what wasn't kept can't be brought back.

A personal column, or one that a rule can hide, has a type that says so, and a column that's nobody's can be sealed on disk and in logs and backups with `#[sealed]`:

```rust
#[personal]  email: Guarded<String>,
#[can_hide]  salary: Guarded<Decimal<2>>,
#[sealed]    margin: Decimal<2>,             // sealed with the tenant's key; plain type if no rule hides it

match &ann.email {
    Guarded::Shown(email) => send(email),
    Guarded::Hidden | Guarded::Erased => {}
}
```

Ordinary columns, and `#[sealed]` ones that no rule hides, read as before, because erasing one person never touches them; add `#[can_hide]` and `Guarded<T>` when a rule can hide one too. A rule that hides a column without the mark is refused when you compile. Once you add the mark and the type, code that reads it won't compile until it handles all three cases.

If your app isn't in Rust, you write the tables in TypeScript, in Python or in a schema file ([an app without Rust](#an-app-without-rust)). Each project uses one of the four for its tables, never two, and the other languages get generated types from it. Access rules are always in a file, [as shown below](#access-rules).

`Id<Asset>` and `Id<Site>` are different types, so passing the wrong ID won't compile, except as a parameter of `dql!`, which doesn't know Rust's types. `Link<Site>` gives you the relationship in both directions.

`lotaki migrate` compares the schema with the database and shows you the plan before it changes anything. A change that would lose data needs you to say so.

## Writing

```rust
let note = Note::new(id, "Seal failed again");          // its ID is made here
acme.write(async move |tx| {
    let mut asset = tx.load(id).await?;
    asset.status = Retired;
    tx.save(&asset).await?;
    tx.insert(note.clone()).await
}).await?;
```

Everything in the block happens or none of it does. What happens if somebody else changes that asset at the same moment depends on where you loaded it:

| You loaded the row | Then |
|---|---|
| Inside the block | The block runs again with the new row, up to 10 times. After that it's `Error::Busy` |
| Before the block, as for a form | It isn't run again, since that can't help. You get `Error::Changed` |

**That goes for everything the block read,** not only for what it saves. "No more than 10 open tasks" is safe to write as a count and an insert, because a task that somebody else adds in between makes the block run again:

```rust
acme.write(async move |tx| {
    if tx.from::<Task>().filter(|t| t.status.eq(Open)).count().await? >= 10 { return Ok(false); }
    tx.insert(task.clone()).await?;
    Ok(true)                                             // what `write` gives back
}).await?;
```

Because it can run more than once, don't send an email from inside it, clone anything you hand over, and make IDs before it. To get something out, return it. Changing a variable from outside doesn't compile, because `write` takes an `AsyncFn` and not an `AsyncFnMut`.

| Call | What it does |
|---|---|
| `tx.get(id)`, `tx.load(id)`, `tx.from::<Task>()` | Read, including what this block has written |
| `tx.insert(row)`, `tx.insert_all(rows)` | New rows. A key or unique value that's taken is `Error::Taken` |
| `tx.save(&row)` | Saves what you changed in a row you loaded |
| `tx.add(id, \|t\| t.views, 1)` | Counts, and never clashes with anybody. For a number many people change at once, always use this and not `views += 1`. A row that isn't there is `NotFound` |
| `tx.overwrite(id, \|t\| t.status, Retired)` | Sets a column whatever is there now |
| `tx.overwrite_row(asset)` | Replaces a whole row, whatever is there now, or makes it |
| `tx.delete(&row)` | Deletes a row you loaded. If somebody changed it since, it's `Changed` |
| `tx.delete_anyway(id)` | Deletes it whatever is in it now. If it's gone already, it's `NotFound` |

A row that others link to can't be deleted. It's `Refused`, and names the tables, unless you put `#[link(delete_with)]` on the link.

**What you load is a `Row<Asset>`.** It reads like an `Asset` and remembers its version, its tenant and its branch. `save` only takes a row that was loaded, and refuses one from another tenant or branch. You can save the same one again: after a save it knows what's stored, so a `likes += 1` counts once however often you save. To take a field out, clone it or call `into_inner()`.

**Always use `tx` inside the block.** `acme.get(…)` in there wouldn't be part of it, so it's `Error::InsideWrite`. Lotaki can't notice that in a task you start from inside.

**If you catch an error,** nothing of that one call was done and the block goes on. So "skip the names that exist" is an `insert`, a look for `Taken`, and the next one. Two things are only checked at the end, so that you can swap two unique names or add two rows that point at each other: links, and unique values you changed with `save`. Those errors come out of `write`, and nothing was saved.

### When you don't know if it was saved

`Unavailable` can mean that the connection broke after the write arrived. The error says so with `may_be_saved`. If you want to try again yourself, give the write a key. Trying again with the same key gives you the first answer and never does it twice, for 24 hours:

```rust
let key = WriteKey::new();                               // keep it with the order you're placing
acme.write_once(key, async move |tx| { /* … */ Ok(()) }).await?;
```

One key belongs to one piece of work. Lotaki can't see whether a block does something else the second time.

### A form in a web app

The form goes out in one request and comes back ten minutes later in another. By then the `Row` is gone, and loading it again would compare today's version with itself and lose a colleague's edit. So send the version along:

```rust
#[derive(Deserialize, Clone)]
struct EditTask { id: Id<Task>, version: Version, title: String }

async fn show(acme: Tenant<App>, id: Id<Task>) -> Result<Html, Error> {
    let task = acme.load(id).await?;
    Ok(edit_page(&task.title, task.version(), None))     // the version goes in a hidden field
}

async fn submit(acme: Tenant<App>, form: EditTask) -> Result<Html, Error> {
    let sent = form.clone();                             // the block takes this one
    let saved = acme.write(async move |tx| {
        let mut task = tx.load(sent.id).at_version(sent.version).await?;
        task.title = sent.title.clone();
        tx.save(&task).await
    }).await;

    match saved {
        Ok(()) => Ok(done_page()),
        Err(Error::Changed(change)) => {
            let now = change.row::<Task>()?;             // the task as it is now
            Ok(edit_page(&form.title, now.version(), Some(change.columns())))
        }
        Err(other) => Err(other),
    }
}
```

`columns()` lists each column somebody else changed, with its name, the value you were shown and the value now, who did it and when, as far as you may know. The value you were shown comes from the log, so it's there for a week.

Lotaki can't see it if you leave the version out, and that's the most common way to lose an edit. The clients for browsers take care of it, because they still have the row you were shown.

### Errors

| Error | When | What it holds |
|---|---|---|
| `Taken` | A key or unique value exists | `column`, and `id` of the other row if you may see it. If that column can be hidden from you, neither |
| `Changed` | Somebody changed or deleted a row you loaded earlier | The row now, and the columns |
| `Busy` | The block ran 10 times and always clashed | The row it clashed on |
| `NotFound` | The row isn't there, or you may not see it. The two look the same | |
| `NotAllowed` | A rule said no to something you may see | The permission you'd need, and what's missing. Moving a task to another project can need more than editing it, because that can open it to other people |
| `Refused` | A check, a bound or a link said no | Which one |
| `Undecided` | An undo or a merge has something left for you to decide | The list |
| `NotKept` | You asked for a moment that wasn't kept | The oldest one there is |
| `OtherQuery` | A cursor or a position belongs to another query or person | |
| `NoTenant` | There's no tenant with that name | The name |
| `InsideWrite` | You used the handle and not `tx` in a write block | |
| `NeedsMigration` | The structs and the database differ | The plan |
| `NoFunction` | No running program offers that function, or none in a version that takes what you sent | Its name |
| `NotDeclared` | An action or a function wrote something it didn't say it would | The table and column |
| `InUse` | Another program has the folder open | Its process number |
| `Unavailable` | No connection, or the server is stopping | `may_be_saved` |

Every one has a code and a sentence you can show.

`write` gives back Lotaki's error. If you want your own error type inside the block, use `write_as`. Your type has to be one that a Lotaki error can turn into:

```rust
acme.write_as(async move |tx| {
    tx.save(&asset).await?;
    check(&asset)?;               // your AppError
    Ok::<_, AppError>(())
}).await?;
```

Always write `async move`. Without `move` it often works until you start the write in a separate task, and then the compiler's message doesn't say why.

**A forgotten `.await` is a warning and not an error,** because Rust has no more than that to offer. Inside the block it's caught anyway: the block fails when it runs, and nothing is saved. On `acme.write(…)` itself, or on `give(…)`, nothing runs at all, so turn that warning into an error with `#![deny(unused_must_use)]`. `lotaki new` puts it in for you.

You always read your own writes. The client sends along the last position it was given, search included, so there's no token to manage and nothing to wait for by hand.

### Names for your own functions

| Type | Is |
|---|---|
| `Db<App>` | What `open` and `connect` give you. Clone it freely |
| `Tenant<App>` | A handle such as `acme` or a branch, with who's asking. Clone it freely, also into other tasks |
| `Tx` | Inside a write block, as `tx: &Tx<App>` |
| `Row<Task>`, `OldRow<Task>` | A row as it is now, and one from the past, which can't be saved |
| `Id<Task>`, `Version`, `Cursor`, `Position`, `ChangeId`, `WriteKey` | Small values that turn into text and back, for forms and URLs |

## Yesterday, undo and branches

```rust
let yesterday = Time::now() - days(1);
let old = acme.at(yesterday).load(task_id).await?;    // an OldRow, needs history on that table
tx.put_back(&old).await?;                              // in a write block: makes the row what it was

let edits = acme.history(task_id).limit(10).await?;    // who changed what, newest first
let mut plan = acme.undo(edits[0].change).only(task_id).plan().await?;   // nothing has happened yet
println!("{plan}");                                    // what goes back, and what can't
for open in plan.undecided() { open.leave(); }         // or open.put_back()
plan.apply().await?;
```

- **A change is everything one write block did.** If a hundred tasks were saved together, undoing it puts all of them back. `.only(task_id)` is for one row.
- **If somebody has changed the same column since,** you decide: leave it, or put it back anyway. While something is undecided, `apply` is `Error::Undecided` and does nothing. So it never says "done" about half an undo.
- **What works without the setting:** `history()` and undo use the log, which holds a week for every table. `at()` needs `history` on the table. A moment that wasn't kept is `Error::NotKept` and never an empty answer. Loading one row by key with `at()` seeks straight to that moment; scanning a long range with `at()` on a table whose rows changed hundreds of times costs more than reading today's rows, seeks past long chains of versions on one key, and counts stepped-over versions in the query budget.
- **A row that's been deleted since** is `NotFound` in `at()`, unless you have full access.
- An agent's whole run can go back in one step too, with `acme.undo_run(run)`.

```rust
let trial = acme.create_branch("try-new-prices").keep_for(days(30)).await?;   // a handle like `acme`
trial.write(async move |tx| { /* … */ Ok(()) }).await?;

// tomorrow, in another program
let trial = acme.branch("try-new-prices").await?;
for change in trial.changes().await? { println!("{change}"); }

let mut merge = trial.merge().plan().await?;
for clash in merge.clashes() {
    println!("{clash}");                               // the row before, in the branch and in the parent
    clash.take(Side::Branch);                          // or Side::Parent, or clash.set(row)
}
merge.apply().await?;
```

A clash is a row that both sides changed. If they changed different columns, `clash.take_each()` keeps both edits, and columns that [merge by themselves](#tables-that-merge) never clash. While one is undecided, `apply` is `Error::Undecided`. If the parent changes a row that's in the branch between `plan` and `apply`, you get `Error::Changed` and look again. Other changes in the parent don't matter.

A branch nobody uses goes after 7 days, unless you say how long it should stay. `acme.branches()` lists them, and `acme.remove_branch("try-new-prices")` drops one. A name that isn't there is `NotFound`.

## Tables that merge

Mark a column with `#[merge]` and people can edit it at the same time, or offline, without anyone being refused:

```rust
#[derive(Table, Clone)]
struct Page {
    #[key]
    id: Id<Page>,
    #[merge]
    title: String,          // the newest edit wins
    #[merge(count)]
    likes: i64,             // everything added counts
    #[merge]
    tags: Set<String>,
    #[merge]
    blocks: List<Block>,
    #[merge]
    body: RichText,         // letter by letter
    owner: Link<Person>,    // an ordinary column, with the usual check
}
```

`#[table(merge)]` does it for every column that can, apart from numbers. For those you say whether they count or take the newest, because "newest wins" on a stock level loses a sale without telling you.

**In a form,** there's nothing to merge with, since you only get the finished text back. `at_version` therefore also refuses when somebody changed a `#[merge]` column in the meantime. Additions to a counter don't count for that.

Lists, letters and counting only work this way on a column with the mark. `likes += 1` is safe on a `#[merge(count)]` column, because `save` sends the difference. On any other number, use `tx.add`.

(Joining a branch is called merging too. It's a different thing: that happens once, when you ask for it.)

You write as you always do. A page you loaded remembers which items it holds, so `tx.save(&page)` sends exactly what you changed. A list of plain values, such as `["a", "a"]`, can't tell its items apart, and there you use `insert`, `move_to` and `remove`. Setting a whole list compares it with what you loaded and sends the differences, so its items need an identity or a key you name in the structure. Without either, it's refused if somebody else changed the list. [merging.md](merging.md) has the rules for deleting, late edits and access.

## In a web app

```ts
const pumps = db.asset
  .filter({ status: "active", site })
  .matching("leaking pump")
  .with("site")
  .limit(20);

const rows = await pumps.all();                       // on a server
const { rows: live, status } = useLive(pumps);        // in React
const retire = useWrite((tx, asset: Row<"asset">) =>
  tx.asset.save(asset, { status: "retired" }));
```

`save` takes the row that was shown and checks its version, so it's refused if somebody was faster. With only an ID you write `tx.asset.overwrite(id, { … })`, and the name says what it does. It's the same with `delete(asset)` and `deleteAnyway(id)`.

The change shows on screen straight away, is undone if the server refuses it, and survives a dropped connection. You don't write any of that.

If you'd rather lock it down, production can accept only the queries that were in your code when you built it.

## Access rules

Letting browsers send queries is safe because access rules belong to the database and apply to every read. They're in a file next to your code, also in a Rust project, because they're the part you'll want to read as a whole. You name the file in `app!`, and it's checked against your structs when you compile:

```rust
lotaki::app! { App { tables: [Site, Person, Asset], access: "access.lotaki" } }
```

```
// access.lotaki
table asset {
  belongs to site                 // a role given for a site covers its assets

  allow read    when can(read)
  allow insert  when can(insert)
  allow update  when can(update)
  allow delete  when can(delete)

  require user.site == site       // no role or share gets past this
}

role viewer   { asset.read }
role engineer includes viewer { asset.insert, asset.update }
role manager  includes engineer {
  asset.delete
  may give engineer, viewer
}

role administrator {
  person.*
  may give viewer, engineer, manager, asset.read, asset.update
}
```

Each line asks for its own permission. `allow read, insert when can(read)` would be legal, and would let every viewer add assets, so `lotaki dev` warns about a line where the two don't match.

`administrator` is the role a tenant's first person gets. What it may give is also what your customers can build roles of their own from. Here they can make a role that updates assets, and none that deletes them.

`can(update)` asks whether one of your roles has `asset.update` for this row. `user.site` is a column of the person. **Don't keep roles in a column of your own,** such as `user.role`, or the roles you give in the next section change nothing. `lotaki dev` warns about a permission no rule asks for.

Changing or deleting a row also needs the read rule, so an engineer can't touch a row at another site. Anything without a rule is closed to people. A list from such a table is empty, a single row is `NotFound` and an insert is `NotAllowed`, so a rule you forgot never leaks anything. `lotaki dev` lists what's closed, because an empty list doesn't tell you why. All the words are in [spec/access.md](spec/access.md).

## Roles and sharing

Your customers can make roles of their own. Giving access takes a right to give, and nobody can use that for themselves, so this is Mia, who's an administrator:

```rust
let as_mia = db.tenant("acme").as_person(mia.id);
let as_ann = db.tenant("acme").as_person(ann.id);

as_mia.roles().create("Night shift", [Asset::CAN.read, Asset::CAN.update]).await?;
as_mia.roles().give("Night shift", ann.id)
    .within(site.id)
    .until(friday.end_of_day(tz!("Africa/Lagos")))
    .await?;

as_mia.share(&asset, Asset::RANK.viewer).to(team.id).await?;

if as_ann.can(Asset::CAN.update, &asset).await? { /* show the button */ }
println!("{}", as_mia.why(bob.id, Asset::CAN.update, &asset).await?);
```

- **Permissions are constants,** so a typo doesn't compile. Names your customers made up are text, and an unknown one is an error and never a quiet "no". Columns are constants as well (`Asset::STATUS`), and `CAN` and `RANK` keep the two apart, so a column called `read` is no problem.
- **You always say where.** That's `.within(site.id)`, or `.everywhere()` for the whole tenant. Leave it out and it doesn't compile, because "everywhere" is a lot to give by accident.
- **`within`** follows `belongs to`. If one of the role's tables doesn't belong to a site, it's refused and names that table, because there the role would do nothing. `.partly()` gives the rest anyway.
- **`until`** takes a moment and no day, so nobody has to wonder whether Friday counts.
- **`why`** answers in a sentence: "No. Bob can read this asset, and changing it needs `asset.update`." Anyone can ask it about themselves. Asking about somebody else takes an administrator, and only for what they may see. For an asset you can't read, it says the same as for one that doesn't exist.

A `require` that asks for a purpose, a level or a second factor works the same way in every client, and the error says what's missing. You can also list everybody who may see a row, or try a change to a role and see who'd gain or lose before you save it. [permissions.md](permissions.md) has the rest, including the log of who saw and changed what.

## An app without Rust

```bash
npm install @lotaki/client @lotaki/server && npx lotaki dev      # TypeScript
pip install lotaki && lotaki dev                                 # Python
```

The package holds the finished program, so you need neither Rust nor Docker. Version 1.0 runs on Linux and macOS (64-bit ARM and x86), and on Windows inside WSL2. Each npm install or Python wheel downloads only the binary for your machine, kept under PyPI's 100 MB wheel limit. On native Windows outside WSL2, or on another system with no prebuilt binary, installing or running `lotaki dev` stops with a clear message naming WSL2 and the systems that work, and never starts compiling from source. You write tables and functions in files of your own, and `dev` picks up each change.

```ts
// lotaki/tables.ts
import { table, id, text, choice } from "@lotaki/server";

export const person = table({ id: id(), name: text() }, { people: true });
export const task = table({ id: id(), title: text(), status: choice("open", "done") });

// lotaki/tasks.ts
import { action, type Id } from "@lotaki/server";

export const finish = action({
  writes: { task: ["status"] },
  run: async (tx, { id }: { id: Id<"task"> }) => {
    const t = await tx.task.load(id);
    if (t.status === "done") return false;
    await tx.task.save(t, { status: "done" });
    return true;
  },
});
```

```python
from typing import Literal
from lotaki import Id, Table, action, key

class Person(Table, people=True):
    id: Id["Person"] = key()
    name: str

class Task(Table):
    id: Id["Task"] = key()
    title: str
    status: Literal["open", "done"]

@action(writes={Task: ["status"]})
async def finish(tx, id: Id[Task]) -> bool:
    t = await tx.task.load(id)
    if t.status == "done":
        return False
    await tx.task.save(t, status="done")
    return True
```

A table without rules is closed, here as everywhere, so there's one more file:

```
// lotaki/access.lotaki
table task {
  allow read    when can(read)
  allow insert  when can(insert)
  allow update  when can(update)
  allow delete  when can(delete)
}

table person {
  allow read    when can(read)
  allow insert  when can(insert)
  allow update  when can(update)
  allow delete  when can(delete)
}

role administrator { task.*, person.* }
```

`dev` finds the files in the `lotaki` folder by itself, or in `lotaki_app` for Python, where a folder called `lotaki` would hide the package. The first time, it makes a tenant called `dev` with you as its administrator. That needs a row in the table marked for people, so it asks you for the columns it can't fill, here only your name. Then you write a program of your own that adds a task and finishes it. `dev` prints the key for it:

```ts
// main.ts
import { connect, newId } from "@lotaki/client";
import { finish } from "./lotaki/tasks";

const db = await connect("lotaki://localhost", { key: process.env.LOTAKI_KEY, tenant: "dev" });
const id = newId("task");                             // before the block, not in it
await db.write((tx) => tx.task.insert({ id, title: "Fix the leaking pump page", status: "open" }));
await db.call(finish, { id });                        // true
```

```python
# main.py
import asyncio, os
from lotaki import Id, connect
from lotaki_app import Task, finish                   # the folder `dev` watches

async def main():
    db = await connect("lotaki://localhost", key=os.environ["LOTAKI_KEY"], tenant="dev")
    id = Id.new(Task)                                 # before the block, not in it
    await db.write(lambda tx: tx.task.insert(id=id, title="Fix the leaking pump page", status="open"))
    print(await db.call(finish, id=id))               # True

asyncio.run(main())
```

A web page doesn't use that key. It gets a login for the person in front of it, and `dev` lets in the address your app runs on. Before you add a login plugin such as `lotaki-auth`, `lotaki dev` serves a local sign-in route on this computer only (through `servekit-auth`) that sets an `HttpOnly` session cookie for the `dev` administrator, or for another person row in your `people` table that you pick while testing locally. The Next.js starter kit shows all of it.

An **`action`** is one transaction, like a `write` block in Rust, and follows the same rules: it runs again if something it read has changed, and `preview` can run it safely and throw the transaction away. **So don't send an email, call a model or use another service from inside an `action`.** When you need to call a model, an email service or a payment API and save the result, write a **`procedure`** (`procedure({ writes: ..., run: async (ctx, args) => ... })` in TypeScript, `@procedure(...)` in Python): it gets a handle `ctx` with the caller's access for that one call, runs outside calls once without retrying as a whole on a database conflict, opens transactions through `ctx.write(...)` or `ctx.call(...)`, and is refused by `preview` so a dry run never sends real mail or charges a card. Both have the access of whoever calls them, and a write to a table or column they didn't name is `NotDeclared`. A web page, a job or an agent calls either by name, with types.

**It runs in your own program,** next to Lotaki and not inside it. You can use the packages you already have, and each step is a trip to the server. Piece 5.30 measures what that costs before anything is promised. If no program with that function is running, the caller gets `NoFunction` at once.

**A function is an action whose code runs somewhere else,** always with its caller's access and never with access of its own. Its name, what it takes and which columns it writes are part of your schema, so changing them is a migration, and `dev` does that for you as you save. The program sees what its caller may see. So on a real server its login needs the right to offer functions, and an operator gives that only to a program they'd trust to name people. On your own computer that's you, and `lotaki dev` gives it to the functions in your folder.

The finished program has the plugins that come with Lotaki. Any other one takes Rust until 2.0.

Functions in Go aren't in 1.0. A Go program does the same with a `write` block.

## From Python and Go

Both get a client of their own in 1.0, next to Rust and TypeScript. `lotaki dev` makes the types for TypeScript, Python and Go from your schema. In Rust they are your own structs. Either way a wrong column name shows up in your editor or your build.

```python
pumps = (db.asset
    .filter(status="active", site=site)
    .matching("leaking pump")
    .with_("site")
    .limit(20))

rows = await pumps.all()
async for change in pumps.live():
    ...
```

```go
pumps := db.Asset.
    Filter(asset.Status.Eq(asset.Active), asset.Site.Eq(site)).
    Matching("leaking pump").
    With(asset.SiteLink).
    Limit(20)

rows, err := pumps.All(ctx)
for change, err := range pumps.Live(ctx) {
    ...
}
```

These are sketches like everything on this page, and the names can still change. Each client follows the habits of its language. Go takes a context, and cancelling it stops the query on the server. Python has two client objects with the same names, one for `async` code and one with plain calls.

| | Rust | TypeScript | Python | Go |
|---|---|---|---|---|
| Embedded in your program | yes | no | no | no |
| Types and query builder that know your schema | yes | yes | yes | yes |
| DQL as text, `near`, `walk` and recall | yes | yes | yes | yes |
| Asking what you may do, giving roles and sharing | yes | yes | yes | yes |
| Live queries, writes that are safe to send again, reading your own writes | yes | yes | yes | yes |
| Hidden and erased values, exact decimals | yes | yes | yes | yes |
| Branches, files, shared documents, tables that merge, starting and following an agent's run | yes | yes | yes | yes |
| Offering functions that others can call by name | in its own program or server, as actions | yes | yes | no |
| Calling one | yes | yes | yes | yes |
| Offline cache, queue of waiting changes, React | no | yes | no | no |

A Go program could link fabriq in and can't do that with Lotaki, which is written in Rust. It connects to a server.

All four run the same set of tests against a real server, so none of them can quietly behave differently. A feature isn't finished until it has a case in that set and every client that should have it passes.

## Four ways to ask, one engine

| | When it fits |
|---|---|
| Query builder (Rust, TypeScript, Python, Go) | Application code. Everything is type checked |
| DQL | Reports, saved queries, tools, agents |
| SQL (after 1.0) | Existing tools and people who already know it |
| Plain JSON over HTTP | Any other language |

They become the same internal plan. Tenants, access rules, limits and live updates therefore work the same in all of them, and a test runs the same questions through each and compares the answers.

A DQL query is a JSON or YAML document, or text. The text form you have today covers about half the steps, and Lotaki completes it and adds a few of its own ([languages.md](languages.md) has the details):

```
source asset
| where status == "active" and site == $site
| match name, notes for "leaking pump"
| with site
| sort score desc
| limit 20
```

Conditions can be written plainly, as above. Anything more goes in backticks and is DTL, such as ``where `price * 2 > 10` ``. You can use DTL for computed columns, checks and access rules too, and save your own functions in the database.

DQL only reads at the moment, so Lotaki has to add writing to it:

```
update asset
| where site == "s-1" and last_seen < $cutoff
| set status = "retired"
```

In Rust, `dql!("source asset | limit 20")` is checked when you compile, against a schema file saved in your repository. You run it with `acme.ask(dql!(...))`, and `$site` takes the variable of that name. A query you only have as text goes through `acme.ask_text(text, params! { site })`. You don't need a database running to build. The message always names the exact place of a mistake. Your editor underlines exactly that place only if you write the query without quotes, as `dql! { source asset | limit 20 }`. Rust reads the words before we do, so some things can't stand there: backticks, texts in single quotes, `\%` and other escapes that Rust doesn't know, and a comment with an apostrophe in it. A query with one of those needs the quotes, and the error says so where we can still give it. `lotaki dev` and `lotaki schema` read your `#[derive(Table)]` and `app!` definitions directly to write the schema file without compiling `dql!` calls against the old file first, so renaming a column in a single-crate app updates the schema file in one step and immediately points at any `dql!` query that still names the old column.

## When something goes wrong

An error should tell you what to do next.

```
error[LK118]: asset has no column "statsu"
  | where statsu == "active"
          ^^^^^^
Did you mean "status"?
```

Every error has a code, a place, a reason and a suggestion. The same content comes back as JSON, so an agent can fix its own query. From phase 3, once access rules exist, it can also list the values in use, as long as the caller may see them. Slow queries work the same way: `explain` says which index would have helped, in words.

## Testing

```rust
#[tokio::test]
async fn a_stale_form_is_refused() {
    let db = App::test().await.unwrap();          // in memory, your tables, one per test
    let acme = db.tenants().create("acme").await.unwrap().full_access();
    // …
    db.clock().forward(days(1));                  // "until Friday" without waiting for it
}
```

A test database is private to its test, with no containers and no cleanup. It has your tables and rules, and its clock moves only when you say so.

## Compared with fabriq

These come from reading fabriq's code, so they're what we have to beat.

| Doing this | In fabriq | In Lotaki |
|---|---|---|
| Name a column | A string, or a typed field if you generate code for it | A typed field, checked when you compile, nothing to generate |
| Forget the tenant | An error when it runs | Doesn't compile |
| Load related rows | A second call, then look each one up | `.with(...)` in the query |
| Make a list live | A different query type with its own setup | `.live()` on the same query, whatever it does |
| Filter a vector search | Exact matches only | Any filter |
| See your own write | Wait for a projection. Writes return a bookmark, but nothing reads it yet | Automatic |
| Go from embedded to remote | Raw queries stop working | One line and a login |
| Start it on your laptop | One command and a Postgres, or up to five services for everything | One command |

## How we'll know it's better

"Better" needs numbers or it's only an opinion.

1. A new user goes from nothing installed to a first live query in under five minutes.
2. Ten everyday tasks get written in fabriq and in Lotaki. Lotaki has to need fewer lines and fewer concepts in all ten. Paging, live lists, related rows, search with filters, a multi-row write, access rules, tests and a schema change are among them.
3. Three developers who haven't seen Lotaki do those tasks with only the docs. Every place they get stuck becomes a bug.
4. An AI agent does the same tasks, and we count how often its first attempt works.
5. Error messages have their own tests, so one can't get worse unnoticed.

The examples on this page get tried on paper by someone else before phase 1, and again as real code at the end of each phase. Changing an API is cheap now. The first try, on draft 9, found seven places where code looked right and did the wrong thing, or might. The second, on draft 10, found 23 more. Each of the 30 now fails to compile, is an error, gives a warning, or is spelled out on this page, and becomes a test in piece 2.30. A third try would find more, so there's one before preview 0.1, with real code.

## What could go wrong

A builder with this much typing can give long compile times and unreadable compiler errors, so a throwaway prototype tested both ([prototypes/typed.md](prototypes/typed.md), not reviewed independently yet). With 50 tables and 300 queries, checking after a change to a query took 1.0 s at most, after a new column 2.2 s, and closures were no slower than plain column names. The first error was clear for all 19 mistakes inside a query. Of 22 other mistakes, 6 gave a long, unclear or missing error, all in write blocks, and this page now warns about the ones you can avoid. Closures are therefore the only style for query steps, apart from `with_many`, which names a column of another table. A condition built elsewhere from `Asset::STATUS` still fits in one.

The new shapes in this draft (`limit` closing a query, no plain `ne` on optional columns, decimals with a fixed number of places, `app!`, `write` and `write_as`) were compiled as bare types without anything behind them. The right ones compile, and `Ok(())` at the end of a block no longer needs a type. The wrong ones fail, but two of the messages are poor: a filter after a limit is called "not an iterator", and a `ne` on an optional column speaks of trait bounds. The second one can say it in our own words, which we've tried. The first can't, as far as we know, so the documentation of `limit` says it.

The shapes that are new in draft 11 were compiled the same way: saving one row three times counts one like once, `acme` inside a block is an error, and ten wrong uses fail to compile or give a warning. Among them are `count` after `limit`, `not()` on an optional column, a role without a place, a tenant name from a variable and saving a row from yesterday.

Newer Rust versions quote more of your code in errors, which made an earlier version of the prototype fail. The messages need tests of their own against each new version.

Any query can be live unless it's random or calls an outside service. Simple ones are updated straight from each change, while complicated ones run again when something they read changes. On a very busy table that second kind costs more, so it's limited in how often it runs and `explain` tells you which kind you have.

Four ways to query is a lot to keep equal. They share one plan and one test suite, and if one has to be dropped or delayed it's SQL.
