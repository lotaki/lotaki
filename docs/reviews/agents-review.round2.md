# Lotaki agent runtime: adversarial review, round 2

Level: Deep. Read: `lotaki-agents-docs-round2/`, identical to the live documents when I started, compared with the round 1 copy. References look like `agents:64`. `core` is `storage-core-plan.md` and `plan` is `project-plan.md`.

## Verdict

**Not ready yet, but much closer.** 23 of the 32 findings are closed and 9 are partly closed. None is fully open. The rewrite stops the leaks and double runs from round 1. What's left comes mostly from the new rules working together: they block useful agents, and they let one customer or stranger stop everybody else's.

- New: 6 serious, 8 moderate, 3 small.
- The triage example at the top can't send its reply with the written rules.
- All of it can be fixed with wording. One change touches the core: how the outside mark is worked out (G33), which belongs to pieces 1.8 and 3.4.

## Round 1 findings

| Finding | Status | What's left |
|---|---|---|
| G1, G3, G4 | Closed | G3's rule causes a new problem, G37 |
| G2 Steering someone's run | Partly | Shared sessions, G42 |
| G5 Losing the mark | Partly | It can't be worked out as written, and never comes off, G33 |
| G6 Who approves | Partly | Embedded use has no login, G46 |
| G7 Who sees contents | Partly | The starter keeps seeing them after losing access, G45 |
| G8 Erasure misses runs | Partly | Fixed for runs that opened a personal value. The rest lost their key, G38 |
| G9 Branches and new data | Partly | Branches of branches, G43 |
| G10 Changed rows | Partly | Which reads a write depends on, G34 |
| G11, G12, G13 | Closed | Recall doesn't fit the two kinds of tool, G40 |
| G14 After a restore | Partly | A copied database can't be recognised, G39 |
| G15 What the core needs | Partly | Every need has a piece. The other documents don't agree yet, G47 |
| G16 | Closed | Sharing the budget opens a new hole, G35 |
| G17 to G32 | Closed | Details in G36, G44 and G49 |

## Serious

### G33. The outside mark can't be worked out as written, and never comes off
- **"Someone with less access than it has"** (`agents:204`) has no answer. First, a stored row holds its LSN and not who wrote it (`core:97`). The writer is in the log's commit records, and the log is kept for 7 days (`design:43`). Second, access is a set of rules and not a number. Ann sees site A, the agent sees site B: neither has less.
- **"Workers, actions and Rust functions that read marked values produce marked ones"** (`agents:208`) doesn't say how far that goes. A worker reads in one transaction and writes in the next, so the link is lost. Your ordinary server code and agents that connect from outside aren't on the list at all.
- **Nothing takes a mark off** except code the schema names as cleaning. Not a person typing a new value, and not a person approving. In model R1 a table that starts 5% marked is 54% marked after 1,000 runs and 97% after 4,000. From then on every direct write needs a person, and people click yes without reading.
- **Fix:** "Whether a column counts as outside text is decided in the schema. For an agent with an identity of its own, every column that people can write to counts as outside text, unless the schema lists it as trusted. The mark follows the transaction: one that read a marked value marks everything it writes. A worker, an outside agent and a server request keep the mark until they finish the item they're working on, if they use Lotaki's own handle for it. Code that copies a value through its own memory and saves it later isn't caught, and the schema can mark the column it writes to. A value a signed-in person types is unmarked. So is one that a person approves as 'checked', which is a separate button from approving the write."

### G34. Which reads does a write or an approval depend on?
- `agents:96` refuses a write "if something it depends on has changed", and never says what that is. `agents:189` says we can't tell which part of a prompt a model used. Read together, a write depends on everything the run has read.
- **Steps (model R4):** the agent has a list in its prompt that other people add to every 5 seconds on average, and a model call takes 15. Within 20 steps only 64% of runs ever get their write in, after 13 paid tries on average. The way out after three refusals is "on one row", so it doesn't help with a list. If a write depends only on its own row, it goes in the first time, but then the free slot in `cases:345` isn't noticed.
- Approvals have the same question (`agents:197`). Any edit to any column that was in the prompt makes the call come back, so someone who edits such a row on purpose can hold up an approval for as long as they like.
- **Fix:** "A write depends on three things: the columns it writes, what the agent read of that same row, and any list or row the call names in `relies on`. A tool can require it, so `book_slot` always names the list of slots. Everything else that changed is listed for the agent before its next step and refuses nothing. The three refusals and the condition apply to lists too. An approval lapses only when the call's arguments, the row it changes or something it relies on has changed. Other changes are shown next to the question when the person opens it."

### G35. Sharing one budget lets a small agent starve or avoid a big one
- "All runs in a chain share the budget of the first one, and a chain stops at eight" (`agents:226`).
- **Steps (model R5):** a compliance agent in the schema starts on every change to `payment` and needs 0.20 USD. A customer's agent with 0.01 left changes a payment. The compliance run belongs to that chain and can't pay for its first call. Or the customer builds a chain of eight, and the ninth, compliance, never starts. The agent that should be checking can be switched off by the one it checks. Without bad intent: triage spends its 0.50, and whatever its change sets off has nothing left.
- **Not defined:** a run started by 500 grouped changes from 40 chains (`agents:229`), or a worker that handles many changes in one go. Whose budget and count do they get?
- **Fix:** "Every run has its own budget. A chain has a limit on top, which the schema sets, and a tenant has one above that. An agent the schema marks `always` is paid from its own budget, isn't counted in the chain and starts even after eight. What it changes can't start another agent. A run or a worker with changes from several chains takes the highest count among them, and counts its cost against its own budget and the tenant's."

### G36. One sender, row or customer can pause an agent for everyone
- "When one is reached, the agent pauses" (`agents:228`) covers the hourly limit, the limit for one row or sender, and the tenant's budget.
- **Steps (model R6):** 1,000 emails arrive and one sender writes every tenth. With a limit of 5 per sender, the agent stops after 50 emails, and 855 from other people wait for an operator. Anyone who can send an email can do it. After 7 days those changes are gone from the log.
- **More of the same:** (a) An agent in the schema serves every tenant, and nothing says it pauses only in the tenant that reached the limit. (b) A customer's own agents can use up the tenant's budget, and the agents you wrote stop with them. (c) "How many runs may wait" (`agents:229`) seems to include runs that wait up to 30 days for an approval. Unanswered replies then pile up until triage stops sorting. (d) Lotaki can't know which column holds the sender, so that default does nothing until someone names it.
- **Fix:** "The limit for one row or sender holds back only that row or sender, and the rest go on. What was held back is listed. The other limits pause the agent in that tenant only. Agents made by customers have a budget of their own inside the tenant's, so they can't use up what the agents in your schema need. Runs waiting for a person don't count as waiting to start. The schema names the column that holds the sender, and the schema tool warns when an agent that starts on outside text has none."

### G37. The columns a run carries lead to a dead end
- An answer carries every column that was in its prompt (`agents:189`), and outside tools have a list of allowed columns (`agents:187`).
- **Steps:** triage reads `customer`, and `customer.phone` isn't on `send_reply`'s list. The draft was written from a prompt with the phone number in it, so the draft carries `phone`, whether it's mentioned or not. `send_reply` may never have it. A person's approval doesn't help, since nothing says they can allow it. `agents:189` has a rule for falling back to another provider, and none for a tool.
- **Over time (model R2):** memories carry the columns of the run that wrote them, and the next run adds its own. With 3 of 30 columns closed to the outside provider, it can no longer see 86% of memories after 100 runs, and none after 200.
- **People aren't mentioned.** By `design:176`, whatever is worked out from a hidden column is hidden too, stored model answers included. Now that `ticket.draft` carries `customer.credit`, is it hidden from staff who can't see credit? If yes, they can't read the draft. If no, an agent with its own identity copies hidden values into open columns. `design:178` said the engine can't see that. Now it can.
- **Fix:** "An agent's `read` can name columns, and leaving the names out means the ones its providers may all see. The list belongs to each model call and not to the whole run, so a call whose prompt left a column out doesn't carry it. If a tool or provider can't take something, the runtime builds the prompt again without those columns and asks once more. If that isn't enough, a person who can see the exact call may allow it, when the schema lets them. A memory written that way carries less as well. For people, what an agent writes into an ordinary column follows that column's own rule. The schema tool lists every agent that can write to a column more people can read than its sources, and you have to accept each one."

### G38. Contents without a personal value no longer have a key, so they stay in backups
- Draft 1 gave each run a key of its own. Now contents are sealed only "when a run opens a personal value" (`agents:259`).
- **Steps (model R9):** HR types "Write Bob a warning about his drinking". No row is read, so nothing is sealed. After 30 days the contents are deleted from the database. Every backup from before that still has them, readable. `agents:263` says the name "goes when the contents do". The same goes for "the contents of older runs that read its table are deleted" when a column is marked later. The log copy lasts up to 7 days more.
- Two texts also disagree about time: contents are kept 30 days "after the run ends" (`agents:257`), and a typed name until 30 days "after the last run of that session" (`agents:263`). In a chat used every week, that's never.
- **Fix:** "Every run's contents are sealed with a key of its own from the start, and with the keys of the people noted later. That key is destroyed when the contents are deleted, so they're unreadable in backups too, once the last key backup has expired. The 30 days count for each run. A session that's still in use drops its older messages, or replaces them with a summary that has a run and a key of its own." Add the number of keys to the page in piece 0.5.

## Moderate

### G39. Lotaki can't tell that a database was copied
- `agents:233` and `cases:370` say no run continues "when a copied database opens". `core:62` writes a new timeline *every* time a lane is opened, so a copied folder looks exactly like a restart. Both copies carry on and send the same emails.
- **Fix:** "Lotaki remembers the machine and folder it last ran in. If either is different, it treats the database as copied. A copy with the same machine ID and path, such as a cloned virtual machine, isn't noticed, and the docs say so. `lotaki open --no-agents` is the safe way to open one." Moving a container to another machine would then ask once, so allow a setting that names the installation.

### G40. Recall is neither an inside nor an outside tool
- An inside tool "can't open another one or call out" (`agents:74`). Recall and search by meaning first send the question to a model provider to get a vector. So they're outside tools, and after outside text each search needs a person's approval (`agents:206`). A sandbox, a judge and another agent aren't placed either.
- **Fix:** "Model calls that Lotaki makes itself, such as the vector for a search, are steps of their own. They come before the inside tool's transaction and follow the provider's list, and they don't count as outside tools. Calling another agent is an inside tool, because it only saves a new run. A sandbox without a network doesn't count as sending. With one, it's an outside tool."

### G41. Keys pile up, and one erasure takes everybody's contents with it
- Contents need the keys of everyone noted by then, and the list passes to sessions and memories (`agents:259`). Model R3: with 200 people noted and one in a thousand erased each month, 18% of such contents are unreadable after a month. With 2,000 people it's 86%.
- "A run that's still going is stopped first". So one erasure stops a weekly report over all customers, and closes a shared session or an agent's memory about everyone else. Large reads are saved as a range (`agents:257`), and the list of people can't be, or G8 opens again.
- **Fix:** "Each step is sealed for the people it holds, and not for everyone the run has met. A tool that reads personal columns can return them without the values ('17 customers, names left out'), and that's the default for more than 100 people. After an erasure, a run or session drops the steps it can't read and goes on, told that something is missing. It stops only when it was asked about that person. A memory table can name the rows a fact is about, and then it needs only those people's keys." State the rest as an accepted limit in `cases.md`.

### G42. A shared session can be blocked by one message
- "Everyone who has written to it is counted, so the run can do only what all of them may do" (`agents:183`).
- **Steps (model R7):** Bob may read everything in the session and write nothing. He types "hi", and the session can't write any more. If Bob leaves the company, he counts as someone with no access, and the session can't do anything. Nobody can take him out. The check on joining also happens only once.
- **Fix:** "The person who starts a session invites the others by name, and can remove them. Someone can join as a reader, whose messages are shown to people and not to the agent. Everyone whose messages are in the prompt is counted. When someone is removed or loses access, their messages leave the prompt and they no longer count. What the session shows each member is checked against their own access every time."

### G43. Bringing a branch up to date leaves the branches under it behind
- `agents:104` and `design:93` make "a new branch from now". An agent can start several others "each in its own branch" (`agents:237`), and those belong to the *old* branch.
- **Steps (model R8):** a run starts three helpers in branches of its branch. The parent changes and the run gets a new branch. The best helper is merged, into the old one. The run never sees it.
- The check runs before each step, so with a busy table 1,000 changes are replayed at every one of 20 steps. And a branch the schema opened with its own tables or rules isn't mentioned.
- **Fix:** "A branch with branches of its own is only brought up to date once they've been merged or dropped. Until then the run is told what changed. It happens when the agent wants to write to something that changed, before a merge and before a person is asked, and not at every step. The branch's own tables and rules are replayed first."

### G44. A range with a count and a hash can't do what the page asks of it
- Large reads are saved that way (`agents:257`). Then "lists what has changed since" (`agents:94`) can only say *that* the list changed. "Allowed to read every row and column the run used" (`agents:253`) can't be checked once the range has changed. And re-reading every range before every step doesn't fit the goal of 5 ms: 20 ranges of 100,000 rows are 2 million rows per step.
- **Fix:** "For a large read, Lotaki says that the list has changed and not which rows. Changes are noticed from the log, the way live queries do it, and the range is read again only when the log no longer reaches back. To see the contents of such a run, the range must give you the same count and hash with your access. If it has changed since, only the person who started the run and people with full access can see them."

### G45. The starter keeps seeing contents after losing access
- "Contents are shown to the person who started the run. Anyone else needs a rule ... Those checks use today's rules" (`agents:253`). So the starter isn't checked. Ann moves from HR to sales and can still open last month's runs with everyone's salary. Live queries drop such rows at once (`design:77`).
- It's also unclear whether Ann can see her own run while the access rule is "closed until you write one" (`agents:251`).
- **Fix:** "The person who started a run always sees that it exists, and what they typed. The rest is shown to them, and to anyone else a rule allows, only while they may read every row and column behind it, by today's rules."

### G46. In an embedded program nobody can approve
- An approval needs "a login where that person signed in themselves" (`agents:195`). Embedded in a Rust program, which is how the example on the same page works, there is no login. The program says who's asking with `as_person`.
- The schema must also name who may approve an outside tool. If nobody is named, the run waits for 30 days and ends, without a warning when the schema is written.
- An approver isn't the starter, so they need a rule to see contents. For a run started by a change there's no starter at all.
- **Fix:** "A program that embeds Lotaki is trusted to say who approved, if the schema turns that on. It passes the approval as its own call, which tools and harnesses don't have. An `ask` without anyone who may answer is an error when the schema is checked. Someone who's asked sees the exact call and what it relies on, even if they may not see the rest of the run. If they aren't allowed to read something in the call, it goes to someone who is."

## Small

### G47. The other documents don't agree yet
- `plugins:31` still says everything the interface gives a plugin "is limited to one tenant". `agents:325` and 4.8 now give it work that spans tenants. Add: "The one exception is a list of alarms and a stop signal, which hold a tenant's number and a time, and no data."
- The table in `plugins.md` has no row for a plugin's own schema block, secrets, or rights for one run. `design.md`'s access rules don't mention the mark, and `design:196` lets an action be "declared otherwise", with more access than the caller. `agents:173` says every read and write must be allowed for everyone in the chain. Say which wins. I suggest: "An action declared with its own access keeps it, and an agent may only call it if the schema lists it for that agent."
- `core:79` describes `keys/` as personal keys only. Tool secrets now live there too, and in a key backup that is kept only for a short time.
- `benchmarks.md` gained four goals, two of them **Must**. The bar still says "all eight" and "16 of the 22". It's ten, and 26.
- `plan:87` says "no change to your data is lost or made twice". It should say "no change made by an inside tool".

### G48. The chain has two meanings
- In `agents:169-173` a chain is agents that *ask* each other, and everyone in it limits access. In `agents:224-226` it's agents set off by *changes*. A customer's agent changes a row and that starts a schema agent. "In every row, the owner of each customer-made agent in the chain is counted" (`agents:173`) could mean the schema agent is cut down to that customer, against row 3 of the table. Call the second one a "cascade of runs", or say: "For access, only agents that asked each other count."

### G49. Loose ends
- **Three pick-ups.** If one run brings the database down three times, every other run in the middle of a slow step has also been picked up three times and is paused with it (model R10). Fix: "After the second crash, runs are picked up one at a time, so only the one that causes it is paused."
- **Waiting for a time.** A run that should wake in 45 days ends after 30. Fix: "A wait longer than the limit is refused when it's asked for."
- **Leases and restarts.** The timeline is checked with the lease (`agents:68`), and every opening of the database makes a new one. So after an ordinary restart, a separate agent process can't save the answer of a call it just finished, and an email that did go out becomes "may have happened". The random ID is enough, except after a restore. Fix: "A process may take its own lease back after a restart, if the database still holds that ID and wasn't restored."
- **Local models** need a price of 0 in the list, or they're refused under a money limit. The example uses one.

## The triage example, step by step

| Step | With the written rules | |
|---|---|---|
| A ticket is saved and the agent starts | Works. The body is marked, so the run starts marked | |
| Its identity | "Named in the schema", but the example has no line for it | Stuck |
| Building the prompt | `read customer` means the whole row, and no provider list is shown | Unclear, G37 |
| `small` is down and it falls back to `large` | Works, pieces are left out | |
| `search_manuals` | Fine if it searches by words. By meaning, it calls a provider and needs a person | Stuck, G40 |
| Writing `ticket.topic` and `ticket.draft` | Works through the exception, and its own first write doesn't block the second | |
| Someone edits the customer meanwhile | It isn't clear whether the write is refused | G34 |
| Asking before `send_reply` | Nobody is named who may approve | Stuck, G46 |
| The approver opens the question | They need a rule to see it, because a change started the run and no person did | Unclear, G46 |
| Sending | The draft carries every customer column. If one isn't on the tool's list, it's refused for good | Stuck, G37 |
| The process dies while sending | Works, by the table | |
| Nobody answers | It ends after 30 days. Until then it may count as waiting and pause the agent | G36 |

**Fix for the example,** so it can be followed as written:

```
agent triage:
    as       service triage
    read     ticket(subject, body, status), customer(name, plan), manual
    tools    search_manuals, send_reply
    ask      support_lead before send_reply
    sender   ticket.from_address
```

Then show once, elsewhere on the page, how a provider and a tool get their list of columns.

## Core pieces and case rows

- **Pieces (script):** 209 (134 A, 33 B, 42 C), no unknown needs, no loops. Phase 12 points to 11.19, and every row in `cases.md` names a real piece. All eleven needs in `agents:321-333` have a piece, and each comes before phase 11.
- **3.4** now carries access rules, several identities and both marks. It will have to be split, as `building:31` asks. Put the marks in a piece of their own, after 3.4 and before 3.7, because text search, embeddings, kept totals and imports all have to carry them. None of those pieces mentions it.
- **`cases.md`:** the 20 new rows match `agents.md`, and so do the five changed ones, with these exceptions. `cases:352` pauses the agent for one sender (G36). `cases:354` shares the first one's budget (G35). `cases:370` promises to notice a copy (G39). `cases:336` says a changed row is always refused, and `cases:344` says another column doesn't matter: add "in a column it read or writes" to 336.
- **Missing rows:** a compliance agent set off by a chain with no budget left (G35), a tool that can't take a carried column (G37), a session member who leaves (G42), helpers' branches when their parent is brought up to date (G43), a starter who loses access (G45), one customer's agents using up the budget (G36), and a report over many people when one is erased (G41).

## What I ran and what I only read

- **Ran:** `models2.py` (R1 to R10, small models of the written rules), `pieces.py` on the new copy, a diff of every document against round 1.
- **Only read:** the documents. I didn't check Cortex or the web again, since the changed Cortex rows match what I found in round 1.
- **Limits of the models:** the numbers show which way things go and not how fast. R1 and R2 use 1,000 rows and 50 memories picked at random. R3 assumes one erasure in 1,000 people a month. R4 assumes changes arrive at random. R5, R7, R9 and R10 only play the rule through once.
