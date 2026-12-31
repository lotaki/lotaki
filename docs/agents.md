# Agents that run inside Lotaki

Status: draft 8, 30 December 2026. Planning only, nothing here is built. An independent reviewer went through drafts 1 to 6 and found problems each time. Draft 7 answered the last 13, listed in [reviews/agents-last-check.md](reviews/agents-last-check.md), and draft 8 distinguishes transactional `action`s from outside-calling `procedure`s in your own program. Nobody but the author has checked these last answers.

[ai.md](ai.md) covers agents that connect to Lotaki from outside. This page covers agents Lotaki runs itself. You create one next to your tables, Lotaki starts it when something happens, keeps its place through crashes, and holds it to its limits. Every part that involves taste is yours to replace: the loop, the model, the tools, what goes into the prompt.

It's a plugin called `lotaki-agents`. Leave it out and your database has no agent code in it at all.

## Making one

```
agent triage:
    about    "Sorts new tickets and drafts a reply"
    as       service triage
    model    small, then large
    harness  tools
    read     ticket(subject, body, status), customer(name, plan), manual
    write    ticket.topic, ticket.draft
    tools    search_manuals, send_reply
    start    on insert ticket where status == "new"
    sender   ticket.from_address
    changes  direct
    ask      support_lead before send_reply
    after outside text   write ticket.topic, ticket.draft
    limit    20 steps, 50_000 tokens, 2 minutes, 0.50 USD
```

Models and outside tools each have a list of what they may be sent:

```
models small, large, vectors:
    may see    ticket(subject, body, status, topic, draft), customer(name, plan), manual

tool send_reply:
    to         ticket.from_address
    relies on  ticket.status
    may see    ticket(subject, body, status, topic, draft), customer(name, plan), manual
```

`to` is filled in by Lotaki when the call is sent. The model never sees the address and can't change it, and the person who approves does see it. The tool's list has the ticket's body and the manual on it because the draft was written from them.

The same thing in Rust, and one started by hand:

```rust
let triage = Agent::new("triage")
    .model(Model::first("small").or("large"))
    .harness(ToolLoop::default())
    .tool(search_manuals)
    .limit(Limit::steps(20).tokens(50_000));

let run = acme.as_person(ann.id).agent("triage").start("Sort ticket 812").await?;
let answer = run.finished().await?;
```

### Agents your customers make

You can also create agents while the database is running, through the API or the studio, without a deploy. Those belong to one tenant and are built from a template you put in the schema.

A template names every setting an agent can have: tables, tools, models, harness, how it starts, where changes go, who is asked, which agents it may call, and the limits. What it doesn't open is fixed at the template's value, and a setting added in a later version of Lotaki starts closed. It also limits how many agents and runs a person and a tenant can have. Exceptions for outside text, `direct` changes and switching off a check can only be set in the schema you wrote, never in the part of it a tenant added.

An agent a customer made never reaches further than its owner, and only the owner can change it. If the owner loses access the agent does too, and if they leave, it pauses. Someone who takes it over is shown its instructions, skills, tools and rules, and has to accept them before it starts again.

## Why run them next to the data

| | An agent outside | An agent inside |
|---|---|---|
| Changing a row and noting it was done | Two systems, so a crash between them repeats or loses a step | One transaction |
| Starting when data changes | A queue you run | The change log |
| Knowing what it read | Whatever it happened to log | Every row and version |
| Trying something first | You build it | A branch |
| Taking it back | You write a script | Undo the run |
| Watching it work | A separate tool | A live query over its run |

It isn't the right place for everything. Long number crunching, browsers and heavy code belong on another machine, and an agent in Lotaki can call them as tools.

## What a run is

A run is rows: the run, its steps and what happened in each one. The runtime saves what the model decided before it acts on it, and saves the result after.

That's how it recovers. When a process dies, another one reads the rows and carries on from the last thing that was saved. It never replays your code to work out where it was, so your code doesn't have to give the same result every time. Anthropic describes the same split between a saved session and a loop you can throw away ([Managed Agents](https://www.anthropic.com/engineering/managed-agents)).

A run that's waiting for a person, a time or another agent holds no memory, no thread and no transaction. If it works in a branch, it does cost the old values that branch needs, and `status` shows how much.

Only one process works on a run at a time. It holds a lease, which is a number and a random ID made when it's given out. A lease is always flushed to disk, and both parts are checked in the same transaction as each step. A process that froze while another took over can't save anything. After an ordinary restart of the database, a process may take its own lease back if the database still holds that ID, so the result of a call it just made isn't lost. After a restore no old lease is good.

A run that's been picked up three times after a crash without finishing a step is paused and listed. After the second crash, runs are picked up one at a time, so only the one that causes it is paused. Otherwise one bad run could take the database down again on every start. `lotaki open --no-agents` opens a database without starting any.

### What can happen twice

A tool is either inside or outside, and says which. An inside tool is handed the step's transaction. It can't open another one or call out. Everything else is an outside tool, including one that ends up writing to Lotaki, such as a service that calls your API.

Three things need placing. Calling another agent is an inside tool, because it only saves a new run. A sandbox without a network isn't counted as sending anything, and with one it's an outside tool. Model calls Lotaki makes itself, such as turning a question into a vector for a search, are steps of their own that happen before the inside tool's transaction. They don't count as outside tools, so recall works without asking a person. An `action` or a `procedure` that runs in your own program is both. What an `action` does in Lotaki goes through one transaction Lotaki hands it for that call (and a `procedure` opens its own transactions through a handle scoped to that call), with the run's own access, everyone in the chain included, and in the run's branch. So under `propose` its changes wait for approval like any other, and each transaction carries a write key of the step, so it happens once. Because the code runs in your own process, Lotaki can't see what else it does: what it may be sent, the rows it reads for the call, its answer, approvals and crashes all follow the rules for an outside tool. `preview` runs an `action` and discards its transaction (needing approval after outside text, since your process still runs), and refuses a `procedure` outright so a preview never triggers outside calls.

| Step | After a crash |
|---|---|
| A change made by an inside tool | Happens once. The change and the note that it's done are one transaction, also when it goes to a branch. If it's too big for one, it's loaded in stages and the note is saved at the moment it appears |
| A model call | May be made again, and you may pay twice. Both count towards the budget. A person watching sees the half answer replaced |
| An outside tool that accepts a key | Sent again with the same key, so the other side can spot it |
| An outside tool you've marked safe to repeat | Sent again |
| Any other outside tool | Not sent again. The run stops and says "this may have happened", and a person or your own check decides |

The note before a model call or an outside tool is always flushed to disk before the call is made, whatever setting the database uses. A key is random and saved with the decision, so a new decision never reuses an old key. Each tool says how long the other side remembers its keys. After that time, a call that was cut off counts as "this may have happened".

No database can promise that an email is sent exactly once. We say which kind each tool is, and the careful one is the default.

### Waiting, and how long

Time limits count working time and not waiting. Waiting has its own limit, 30 days unless you change it. When it runs out, the run ends, and its branch goes with it. An approval nobody answers ends the same way. A wait for a time beyond the limit is refused when it's asked for.

## When the world moved on

An agent that waited until Monday remembers Friday's data. Before each step Lotaki lists what has changed since the run read it. It notices from the log, the way live queries do. For a long list it says that the list changed and not which rows.

Most changes refuse nothing. A write is only refused if something it depends on has changed, and it depends on three things:

- the columns it writes
- what the agent read of that same row, with the value of any counter or stored answer. Someone editing another column doesn't get in the way, and neither does an addition to a merging column the agent only adds to
- any list or row the call names in `relies on`. A tool can require that. `book_slot` always names the list of slots, so a booking somebody added in between is noticed, by the same count and hash the core uses

The agent's own changes count as read. A write to a row it never read is refused until it reads it. An agent can also send a change as a condition, such as "close it if it's still open" or "book it if it's still free". That's checked and saved in one transaction.

Columns that merge are easier in one way only: adding to a counter, a set, a list or a text is never refused for this. Setting a value, and removing, moving or replacing something, is refused if that value or item has changed since the agent read it. [merging.md](merging.md) says why.

The same things decide whether an approval still counts and whether a branch can be merged.

A run in a branch checks them against the parent. The branch is brought up to date before a person is asked, and when the agent wants to write to something that has changed there: a new branch from now, with its own tables and rules first and then the run's changes replayed on it. The new one takes the place of the old one in the limit on branches and never needs another. Changes that clash are listed for the agent. It isn't done again for the merge, so an approval survives until something in the difference, or something it relies on, has changed in the parent. If other agents are working in branches of that branch, bringing it up to date waits until those have been merged or dropped, and the run is told what changed.

Only the schema can turn this check off, and only for one tool at a time.

## Where its changes go

| Setting | What happens |
|---|---|
| `direct` | Each step's changes are saved as it goes |
| `propose` | Everything goes to a private branch. A person sees the difference and approves exactly that |

New agents start as `propose`. You can let your own code do the merging, with the same checks. A branch used by a run that's still going doesn't expire.

## The parts you can change

Each one is an interface with a default. They live in a small crate, `lotaki-agent-kit`, and that's all you need to write your own.

| Part | Decides | Comes with |
|---|---|---|
| Harness | What to do next, given everything that has happened | A tool loop, plan then act, and fixed steps written in DTL |
| Model | Where the call goes | OpenAI-style, Anthropic and local ones, with a fallback order |
| Tools | What it can do | Your actions, saved queries, DTL functions, recall, Rust functions, MCP servers, other agents |
| Context | What goes into the prompt | Instructions, memory, recall and recent steps, packed into a budget |
| Shortening | What to drop when it gets long | A summary, with the full steps still in the database |
| Guard | Checks text and tool calls on the way in and out | Redaction |
| Sandbox | Where generated code runs | None until you add one. A local container ships as an option |
| Approver | How a person is asked | The studio, the API, and a hook that delivers the question to your chat tool |
| Stopping | When it's done | Answer given, limit reached, or your own rule |
| Judge | Whether a result is good | Question sets and a scoring model |

Harnesses date quickly, because each one makes up for what the models of its day couldn't do. That's the best reason to keep it replaceable. A harness gets the events so far and returns the next action, which can hold several tool calls. Each call is saved, checked and counted separately. The harness can't do anything itself, so a bad one wastes money up to its limit and no further.

### Bringing a whole harness of your own

Your harness doesn't have to be Rust or run inside Lotaki. A separate program can connect, take a run, and send back each decision. That lets you keep a framework you already like, and it's also how you'd run agents on other machines so they can't take memory or processor time from the database.

Such a program sees what's in the run, so it's trusted less than a harness inside:

- It has a login of its own, for named agents in named tenants.
- It counts as a model, with its own list of what it may see.
- A run it works on counts as having read outside text from the start, unless the schema says the program has no tools of its own.
- Each decision names the step it follows, so one that arrives twice is ignored.
- What it does with its own tools, and what it spends with its own model key, is marked as reported by it and not checked or limited by us.

## What stays closed

No part above can switch these off:

- access rules, hidden columns and tenant isolation
- what each provider and outside tool may be sent
- which columns and results count as outside text, and what follows from it
- the check for rows that changed
- limits and budgets
- the record of every step, and of what was read
- approvals
- secrets. Lotaki adds a key when it sends the call. The model, the harness, the saved steps and the sandbox never see it

Native plugins are trusted code, here as everywhere in Lotaki, so this protects you from their mistakes and not from an attack by one.

## Whose access it has

| How it started | Whose access |
|---|---|
| A person asked it | That person's, cut down by the agent's own rules |
| Another agent asked it, from inside or outside | Everyone in the chain: the person, and each agent's own rules |
| A schedule or a change in the data, for an agent in the schema | An identity of its own, named in the schema |
| The same, for an agent a customer made | Its owner's, as it is at that moment, cut down by the agent's rules |

A chain is agents that asked each other. An agent set off by another one's change starts a chain of its own. In every row, the owner of each customer-made agent in the chain is counted as well. Every read and write has to be allowed for each of them separately, and a column that's hidden from one is hidden from the run. The owner matters when a manager runs an agent that a trainee made. Without that limit, the trainee could write instructions that copy whatever the manager can see into a place the trainee can read.

An action can be declared with access of its own. It keeps that, and an agent may only call it if the schema lists it for that agent.

The person whose change set off an agent isn't who it acts for. They didn't ask for it, and they'd be lending their access without knowing.

A start condition is checked with the agent's access too, on the row before and after the change. Rows and columns it can't read never start it. Otherwise a run appearing would tell you something about a hidden row.

What an outside tool can reach depends on the key it uses and not on the person. What a function in your own program does inside Lotaki is the exception: there it has the run's access. The schema says who may use each tool. A tool can also use a key per person, and then someone without one can't use it.

Some access rules need a fact that comes with a login, such as a role from your company's sign-in service. A run that a person started may use those facts until they run out. After that, and in every run that started by itself, a rule that needs one stops the run with an error. It's never treated as an empty list. The run can go on when the person signs in again, and the schema tool lists the rules this applies to.

### Two people and one agent

Only the person who started a session talks to the agent. Others can be invited to read along, as far as their own access goes, and to suggest a message. When the owner of the session sends a suggestion, it's theirs. Anyone who wants to give orders with their own access starts a session of their own.

### What a model may see

An agent reads only what every model it uses may see. That includes the fallback, the models for vectors, guards and judges, and a harness program. The schema check refuses an agent that breaks this, and Lotaki hides such columns when a row is read, also in filters, sorts, totals and error messages. If you leave the column names out of `read`, the agent gets the ones all its models may see.

So if you want a local model for salaries and an outside one for the rest, that's two agents. The outside one can only get at the first one's work through a table, and only if you accept that.

Text gets into a run in other ways too, so every run keeps a set of the columns that went into it:

- what it read
- what an action read for it, even with access of its own. If you declare what such an action returns as safe, only that counts
- what was in the run that asked it, and in the ones it asked
- what the earlier runs of its session had

What Lotaki reads for itself doesn't go into the set, because the run never gets to see it. That's what access rules, checks, hooks, `to`, `relies on`, `sender` and start conditions look at. The core reports those reads apart from the others.

The error of a hook is different, because it can quote what the hook read. It counts as holding all of that, and as outside text if the hook doesn't say what it reads. It's compared with the lists like the answer of an action. For this the core reports the reads of each hook by itself.

The set belongs to the run, and nothing is stored with a value. What an action, a tool or another agent returns is compared with the lists of the run's models before it goes in. If one of them may not see it, the run gets a note in its place: the call was made, whether it worked, and that its answer is held back. Whether it worked can give a hidden value away too, one try at a time. The schema tool lists every action where that's possible, as [design.md](design.md) says. That goes for an error message too. The answer of a tool with a `to` counts as holding that column, since it may repeat the address.

A question isn't handed to another agent if something in the set isn't on the lists of that agent's models. If a model's list gets shorter while a run is going and the set no longer fits, the run is paused and listed, and you choose to stop it or start it afresh. The set is compared once more before every call to a model, in case one of these checks was missed. If it doesn't fit, the run is paused in the same way. A session whose model may see less than before starts afresh, without the older messages, whether you changed the model or its list. Before you start a run afresh, you're shown the changes and outside calls it has already made, because it could make them again.

The schema tool warns you when an agent can ask another whose models may see less, directly or through others. If someone changes the model of an agent that others ask, the change goes through, and the one that asks is told at its next question.

Three things leave an agent, and each has a rule:

- **To an outside tool.** If something in the run's set isn't on the tool's list, the call needs a person. They see the exact call and the columns it could hold.
- **To a table.** What an agent writes into an ordinary column follows that column's own rule, so it can end up where more people can read it. The schema tool shows which columns it could have come from, and you have to accept each one.
- **To a person.** The person who asked sees the answer. The agent never had more access than they have, except through an action you declared that way.

## Approvals

An agent, a tool or a harness can't approve anything. Neither can a program that only says it's a person:

- An approval comes from a login where that person signed in themselves. A login that can name people can't approve, unless the schema gives it that separate right, and one that runs a harness never gets it.
- A program that embeds Lotaki has no logins. It's trusted to say who approved, if the schema turns that on. The approval is a call of its own, which tools and harnesses don't have.
- A chat hook only delivers the question. The answer is given through a link where the person signs in.
- It covers one exact call with its arguments, once, on the page the person was shown. If the arguments, the row the call changes or something it relies on has changed since, they're shown it again. Other changes are shown next to the question.
- A tool's list is checked before anyone is asked, so what they approve is what gets sent.
- The schema names who may answer. An `ask` with nobody named is an error when the schema is checked. If the group is empty when the question comes, the run says so at once and an operator is told.
- Whoever is asked sees the exact call and what it relies on, even if the rest of the run is closed to them. If they aren't allowed to read something in the call, it goes to someone who is.

## Text that gives orders

The dangerous mix is private data, text written by a stranger, and a way to send things out, all in one run. A model can't be trusted to notice.

**What counts as outside text.** The schema lists the columns outsiders can write to, such as the body of an incoming email. Every column counts except numbers, dates, times, locations, UUIDs, vectors, a yes or no, choices from a list in your schema, and arrays of those, because they can't carry orders. Text, lists of text, JSON, bytes, documents, files, and row keys or links made of text all count. A type added later counts until this page says otherwise. The one exception is below, for columns a customer added.

Lotaki adds every text column that can be written by an agent whose run can become limited, whatever the reason: what it reads, its tools, its harness program, an action it calls or an agent it asks. It repeats that until nothing is added. An agent that connects from outside counts as one of those. A column a customer added always counts, whatever it holds, because its name is text they typed. It goes by what your templates allow and not by what customers have made so far, so one customer's new agent never changes this for anybody else's.

Whatever Lotaki works out from a column on the list is on the list too, if it's text. A computed column with the first 200 letters of an email is an example, and so is a saved model answer about it.

Hooks, triggers, actions, workers, reactors and saved queries that write each say which tables and columns they write, and the core refuses any other. A write that a hook adds is checked against what the hook said, and not against the action that set it off. They can also say which columns they read, and then the core refuses any other read. If one reads a column on the list, calls a service outside, or doesn't say what it reads, Lotaki assumes it may have copied outside text, and every text column it writes is on the list. When you change what one says, the check runs again.

For each column on the list, you see what put it there: an agent, a template, a computed column, a hook, an action, a worker or a reactor. You can list a column as trusted. If something new can bring outside text into it later, you're asked again. When the list grows, runs that have read such a column are limited from their next step.

It goes by column and not by value, so nothing has to be stored with each value, and nothing gets lost when someone saves a form.

**Agents that start by themselves** are stricter, because nobody is watching. For those, every text column counts as outside text, unless the schema lists it as trusted for that agent.

**Other sources.** Results from outside tools count, and so do the names and descriptions of tools on an outside server. If those descriptions change, the tool waits until someone who can change the schema accepts them. A name or description that a customer typed, such as an added column or what their agent is about, counts from the moment it's shown to the model. An answer from another agent counts if that agent had read outside text, or if it isn't in your schema and somebody other than the person asking made it.

**What follows.** Once a run has read any of this, every outside tool and every direct write needs a person's approval, and so does merging its branch into the tenant's data. That lasts for the rest of the run, for every agent it asks, and for every later run of the same session, because the older messages are still in front of the model. A summary of them counts like the messages. A session is only free of it once it starts afresh, without either. An outside tool that only reads counts too, since a web search sends its question to a stranger, unless the schema says that tool is fine.

**Exceptions.** Most useful agents read outside text, so you can name single tools and columns it may still use. In the example at the top, `after outside text` lets the agent fill in a topic and a draft by itself, while sending the reply still waits for a person.

Two limits are worth knowing. If your own code copies outside text into another column with an ordinary write, Lotaki can't see that, whether your code is linked in or connected. So list that column too. And none of this stops an agent from doing something wrong because a document or a number lied to it.

## Money and limits

Every model call has a limit on its answer, so there's always a most it can cost. The runtime sets that much aside before the call and settles up afterwards. A call that a crash cut off stays charged in full. Every model call counts, whoever makes it: recall, embeddings for the run, shortening, a guard, a judge. An outside tool can have a price too. With a money limit set, a model without a price is refused. A local one can have a price of zero.

Money is worked out from a price list you supply, so it's only as right as that list. The provider's bill is the real one. Calls wait their turn under each provider's rate limit.

Lower limits, a removed tool and lost access apply from the next step, to runs that are already going. `lotaki agents stop` pauses one agent, one tenant or everything, and takes effect before the next step. It can't recall a call that has already been sent.

## Agents set off by changes

One change can start an agent whose changes start others. If each run changes three rows, eight rounds of that make over 3,000 runs. Several limits work together:

- **Eight in a row.** Every change set off by another one remembers how many came before it. The eighth run in a row, and any later one, can't change or send anything by itself. It proposes. The changes a person approves start counting at one again, and nothing else in that run does. Questions from such runs are shown as one, with the series that led there, and you can refuse them all at once. Runs in that series that you may not see are left out, and it says that some are missing. A loop therefore always ends up in front of a person. The count goes through workers, reactors, undos and merges made by code. Changes are only grouped with others that have the same count.
- **Itself.** An agent's own changes don't set it off again, unless the schema says so.
- **Per hour.** An agent has a limit on runs per hour. Past it, it waits for the next hour and you get an alarm. You say how changes are grouped and how many runs may wait to start, so 50,000 imported rows don't become 50,000 runs. A run that starts for several changes gets a list of them, each with the row before and after it as far as the agent may read it, and the rows as they are now. The start condition is checked for each change.
- **Waiting for a person.** Those runs have a limit of their own, 1,000 for each agent in each tenant unless you change it. Past it, the agent starts nothing new for that tenant and keeps its place in the log, and you get an alarm. The branches of all agents have one limit for the whole installation, and each tenant has a share of it, so one tenant can't use up the rest. A run that needs a branch and can't have one doesn't start yet. A helper that can't have one is refused at once, and the agent that asked gets an error, so no run waits for a branch while it holds one. When a tenant's share is full, you get an alarm.
- **Per sender or row.** Each has a lower limit per hour. Reaching it makes only that sender or row wait. An hour later, one run starts for the changes that were held back, with the list of them. So a change that was made and taken back within the hour is still seen. Changes with a different count get a run of their own. You say how many changes one run gets. If there are more, the next one starts when that one is done. These runs count towards the agent's limit per hour and also towards the limit of that sender or row, and a change that a run didn't get to goes back on the list. That slows down an automatic mail reply that keeps answering the agent. A sender's address can be made up, so it helps against mistakes and not against an attack. The schema tool warns you if an agent that starts on outside text names no sender.
- **Money.** Every run has a budget, and a tenant has one above that. Agents your customers made share a smaller one inside the tenant's, so they can't use up what the agents in your schema need. The schema can also reserve a part for one agent. Of these limits, only money pauses an agent, and only in that tenant.

**If something must not go ahead before it's checked,** don't rely on an agent being quick. An agent starts after a change is saved, so it can be late, and it misses changes if it's paused or held back for longer than the log is kept. Take an agent that checks a supplier's bank account. Keep its checks in a table of their own, `account_check`, that only the agent's action may write. Give the payment table a hook that refuses unless the account in the payment equals the checked one. The account in the payment row is the one that gets paid.

A check that's late or missed, or one made before the account was changed again, then holds the payment up and lets nothing through. It's a hook because hooks run again when a branch is merged, and actions don't. Checks on a row skip an erased value, so the hook has to refuse an erased or hidden account itself.

An account number is text, so an agent that starts by itself is limited once it has read one. List the account column as trusted for this agent, or each check waits for a person. If the agent also reads messages from the supplier, don't put the check under `after outside text`: a stranger's email could then approve a new account.

A schedule skips its turn while its last run isn't finished, unless you say otherwise, and the list shows it.

A paused agent keeps its place in the log, and the log goes back 7 days unless you change that. You're warned a day before changes it hasn't seen are trimmed. After that it stops and tells you which period it missed.

A change made in a branch doesn't set off anything. It does when it's merged, once.

**After a restore,** or when a copied database opens, no run continues and no agent starts until you say so. That includes runs a person started. Lotaki can't look inside a folder and tell that it's a copy, so it remembers the machine and the folder it last ran in. If either is different, it treats the database as copied. If you move a container around, give the installation a name in the settings and it goes by that. A copy with the same machine ID, folder or name isn't noticed, so open such a copy with `--no-agents`.

Lotaki lists the outside calls it can still find in the backed-up log after that moment, and says from which time on it can't know.

## Several agents together

An agent can ask another one like a tool, hand its task over, or start several at once, each in its own branch, and pick the best. The ones it asks share its budget. A helper's branch goes into the branch of the run that asked without a person's approval, because nothing leaves that private branch. The last merge into the tenant's data shows everything and asks for everything. If the run that asked works directly, the merge is one of its own direct changes, with the same rules. If a helper is paused, the agent that asked gets an error as its answer.

They share information through ordinary tables. We didn't add a message system, since a table with a live query already does that and you can see what was said.

A conversation is a session with many runs. You can send a message to an agent that's working and it's read before the next step.

## Changing an agent that's in use

A run keeps the version it started with. Instructions, limits, DTL and saved queries are stored with it. A new version applies to new runs, and waiting ones move if you ask. Security changes are the exception and always apply at once.

Rust tools and harnesses are part of your program, so an old one can be gone after a deploy. Each has a version number, and a run needs the one it started with. If your new program doesn't have it, or a table, action or model it needs has changed or gone, the run is paused and listed, and you choose to move it or stop it. `lotaki agents check` tells you before a deploy which runs that would be. The same happens when a new version of Lotaki can't read an old run's steps.

## Seeing what happened

Runs are tables, so you can use DQL on them, watch them live, and chart cost per customer without another product. The studio shows the steps, what was read, what was changed and what it cost.

A run is either open to someone or it isn't there for them. Even its existence, its row keys or its times can answer a question, so there's nothing in between.

The person who started a run always sees that it exists and what they typed. For a run that started by itself, the owner of a customer-made agent counts as that person. The rest is open to them only while they may read every row and column behind it, by today's rules, including what came from another run. So moving to another department closes last month's runs. What an action with access of its own returned to them stays open. What that action read to get there doesn't count against them, and the list they're shown leaves it out. The full list is always kept. It's what counts for everybody else who opens the run, for erasing and for receipts.

Anyone else needs the same, and also a rule that allows it. It's closed until you write one. Charts of what every customer costs are for people with full access.

If a run read a long list, its contents are open only to the person who started it, while they may still read that table, and to people with full access.

### Keeping and erasing

Every run's contents are sealed with a key of its own from the start. They're kept for 30 days after the run ends, unless you change that, and then the key is destroyed. That makes them unreadable in backups too, once the last key backup has expired. The list of what was read is kept at least as long.

A run also keeps a list of the people whose personal values it has read. Every step after that is sealed with the keys of all of them, because an answer can repeat anything that came before it. The list goes along with whatever the run hands to another run, a session or a memory. Erasing one of those people makes those steps unreadable at once, with nothing to search for.

There's one record beside the contents: which tool was called, for which row, when, and how it ended, without any values. It's sealed with the run's key only, so an erasure doesn't close it while the run is going, and a run never forgets an email it has already sent. The same people can see it as the contents, and it goes when they go. When a run has ended, an erasure also removes the calls about that person's rows.

After an erasure a run goes on with what it can still read, and is told that something is missing. It stops if the row that started it belonged to that person, or if a call that's waiting for an answer holds their data. An outside tool that sends something names the row it's about. If it can't, the run stops as well and a person decides, because it can't know who has had their message.

The more people a run has read about, the likelier it is that one of them is erased. Above 100 people, counted over the whole run, values are left out ("17 customers, names left out") unless the schema says otherwise. A memory can name the rows a fact is about, and then it needs only those people's keys. If you mark a column as personal later, the contents of older runs that read its table are deleted.

The 30 days count for each run. Once they're over, nobody can read its contents, even if they haven't been deleted yet. That goes by the clock as it is, confirmed or not, or by the last saved time if that's later. After a restore, the date of the newest backup and of the list of erased keys count as saved times too, so a clock that's years behind doesn't open old runs again. Refusing to read can be put right afterwards, and deleting can't. That's why the keys of runs are only destroyed by a clock that a time server, the backup storage or a person has confirmed. A session that's still in use drops its older messages, or replaces them with a summary that belongs to a newer run.

Keys for runs are made ahead of time, many at once, and a whole batch is backed up before any key in it is used. After a restore, or when a copied database opens, a new batch is made, and no key from before that is given to a new run. A copied database backs up nothing and hands out no keys until you've given it a backup place of its own, or it would write over the original's. So no key serves two runs. The old keys aren't thrown away. Another tenant's runs may need them, or a second restore to a later moment. A key that no run in the database uses is kept until the last backup that could need it has expired, or until the time you keep runs has passed since the restore, whichever comes first. By then every run it could belong to is past its time. If you delete a session yourself, its keys go on the list of erased keys and a restore can't bring it back. Keys that simply expired don't, because contents past their time can't be read in a restored database either.

The receipt names every provider, outside tool, harness program and chat tool that was sent something from a personal column, as far back as the lists go. Those copies are outside our reach. It also lists the rows such runs wrote, because what an agent writes into an ordinary column isn't sealed unless you mark that column as personal.

A name that somebody typed into a chat, with no row behind it, can't be found that way. It goes when that run's contents do. A summary could carry it further, so deleting the session is the sure way.

### Undoing a run

A run and the ones it started can be undone together. Undo never touches a run's own records, approvals or spending, so you can still see what it did. It reaches as far back as the log is kept. For a run that went on longer, the plan says which steps are out of reach. If that matters to you, use `propose`.

## Testing one

```rust
let model = ScriptedModel::new()
    .then_call("search_manuals", json!({ "q": "pump S-101" }))
    .then_say("Replace the seal.");

let run = test_db.agent("triage").with_model(model).start("Sort ticket 812").await?;
assert_eq!(run.steps().len(), 2);
```

No network and no key, and it gives the same answer every time. You can also take last week's real runs and try a new version on them. You need the right to see their contents, and the new version gets the same limits on what its provider may see. Each goes in a branch that's thrown away afterwards, and outside tools are replaced by what they answered the first time. If the new version asks for something the old one never did, the test says so and doesn't make up a reply. The result is a table with quality, cost and steps, old against new.

## Not slowing the database down

Agents have their own threads and memory limit, and never run on a commit thread. Their queries get a smaller share than people's. If that isn't enough, run them in a separate process with `lotaki agents --connect`, with nothing changed in the agent.

These are goals. Each one is measured before we claim it, as [building.md](building.md) requires for anything about speed. Piece 11.17 does that, and [benchmarks.md](benchmarks.md) lists them:

| What | Goal |
|---|---|
| Time a step adds, besides the model, the tools and the flushes | under 5 ms at the 99th percentile |
| 100 busy agents, effect on a person's writes at the 99th percentile | under 10% |
| 100,000 waiting runs, 10,000 of them with a branch | no memory beyond the cache, and opening the database takes no longer. The number of branches depends on the prototype in piece 0.3 |
| Killing the process at every point in a run | no change by an inside tool lost or made twice |

The comparison is the same agent written as an ordinary program outside, on Lotaki and on Postgres, and with Cortex. If running inside isn't clearly better, we'll say so. [fabriq-match.md](fabriq-match.md) compares the features with Cortex.

## What we need from the core

The plugin interface doesn't have these yet. Piece 0.6 tries them on paper, before the file format is settled, and each has a piece that builds it. Leaving them until phase 11 would mean changing the core while other phases build on it.

| Needed | Built in |
|---|---|
| How many changes came before this one, in the log | 1.11 |
| Working out from the schema which columns can hold outside text, and what can be copied where | 3.5 |
| Rights to act for someone, given by the core for one run, and checking several identities at once | 3.4, 6.8 |
| Refusing a write to a column that a hook, action, worker or reactor didn't declare, and a read if it says what it reads | 3.3, 4.8, 4.9, 4.10 |
| Reporting every column that was read in a step's transaction, also by an action with access of its own, and apart from that what Lotaki read for itself | 6.8 |
| One alarm at a chosen moment, and work that spans tenants, such as "stop everything" | 4.8 |
| A share for agents below people's | 5.8 |
| Reading for a named provider | 6.5 |
| A place for the secrets tools need, sealed with the root key and in the key backup | 6.8 |
| Saving a step together with the changes it makes in a branch, which is in the same lane | 7.2 |
| Bringing a branch up to date | 7.4 |
| Leaving a plugin's own records out of undo | 7.6 |
| Contents sealed with a key for each run and the keys of several people. Piece 0.5 tests the number of keys | 7.7 |
| Noticing that a database was restored or copied | 1.23 |
| A block of its own in the schema language, checked with the rest | 3.2 |

## Later

Tools as WASM modules that you can add to a running server come in 2.0, together with WASM plugins. So does moving a run between machines. Until then, an agent that needs to do a bit of its own work can write DQL and DTL, which already run inside the limits and access rules. We expect that most agents won't need a sandbox.
