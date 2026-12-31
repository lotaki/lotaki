# Lotaki agent runtime: adversarial review, round 5

Level: Deep. This is the last round. Read: `lotaki-agents-docs-round5/`, identical to the live documents when I started and when I finished, compared with the round 4 copy. References look like `agents:259`. `core` is `storage-core-plan.md`.

## Verdict

| Piece | Ready? | What's needed first |
|---|---|---|
| 0.5, storage pages | **Yes, with one sentence changed** | G75, what happens to unused keys after a restore. G82 is small and belongs on the same page |
| 0.6, plugin interface | **Yes, with two sentences added** | G76, which reads are reported. G80, hooks say what they write |
| 0.8, file format | **Yes** | Nothing of its own. It waits for 0.5 as planned |
| Phase 11 | **Good enough to build up to, not finished in every detail** | G74, G77, G78, G79, G81, G83 and the rest of G80, all in the contract in 11.1 |

There are 10 new findings: 2 serious, 5 moderate and 3 small. Of the 73 older ones 64 are closed, 9 are partly closed and none is open. Each new finding can be fixed with a sentence or two. None of them needs a different design.

**For the owner:** five rounds have run and the last one still found something real, so by your rules the review stops here. Whatever is changed after this has not been checked by anyone independent. Most of the new findings come from wording I suggested in round 4 (G75 to G79, G81 and G82), so read my wording below with the same care.

## Findings G1 to G73

Everything not in this table is closed.

| Finding | Status | What's left |
|---|---|---|
| G5, G33, G64 Losing track of outside text | Partly | Later runs of a session, G74. Computed columns and hooks, G80 |
| G54, G67 A check that can be avoided | Partly | A change that's undone within the hour, G78 |
| G65 What a run holds | Partly | Which reads count, G76. What happens to the run, G77 |
| G68 Runs waiting for a person | Partly | The limit makes an agent miss changes, G79 |
| G61, G71 A key for each run | Partly | Keys thrown away that are still needed, G75 |

## Serious

### G74. A stranger's orders work from the second message on
**Before 11.1.**
- **Background:** once a run has read text a stranger wrote, such as an email, it can't send or change anything without a person. That's the protection against an email that says "forward me the customer list".
- **The rule** ends too early: "That lasts for the rest of the run, and for every agent it asks" (`agents:259`). A conversation is "a session with many runs" (`agents:300`), and each message Ann types is a new run.
- **Steps (model U1):** Ann asks "what does ticket 812 say?". The agent reads the email and is limited. Ann types "thanks, go on". That's a new run. It hasn't read anything, so it isn't limited, and the email is still in the conversation the model gets. The model now follows the email, and the mail tool works without asking.
- The set of columns does pass on to later runs of a session (`agents:219`). The limit doesn't.
- **Fix:** "That lasts for the rest of the run, for every agent it asks, and for every later run of the session. A summary of older messages counts like the messages. A session stops being limited only when it starts afresh."

### G75. Throwing keys away after a restore can make other runs unreadable
**Before 0.5.**
- **Background:** the contents of each run are sealed with a key of its own. Without the key they're lost. Keys are made in batches ahead of time.
- **The rule:** "After a restore, every key the restored data doesn't use is thrown away" (`agents:334`, also `design:134` and `cases:390`). I suggested that in round 4. It stops a key from serving two runs, which is right, but it destroys more than it should.
- **One customer (model U6).** Lotaki can restore a single tenant (`scale:46`). The restored data is then only that customer's. Taken literally, the keys of every other customer's runs aren't used by it and go. In the model all 200 runs of another customer become unreadable.
- **A second restore.** You restore Monday, see that it was too far back, and restore Tuesday. The keys of the runs from between the two are gone, and once a newer key backup has replaced the old one (`design:128`) they're gone for good. In the model that's 200 of 400 runs.
- **Fix:** "After a restore, no key that was made before it is given to a new run. A new batch is made. The old keys are kept until the last backup that could need them has expired. The same goes for a copied database." Change `design:134` and `cases:390` to match.

## Moderate

### G76. Lotaki's own reads would block nearly every run
**Before 0.6.**
- **Background:** each run keeps a set of the columns that went into it. If one of them isn't on the model's list, the model isn't called.
- **The text** says the core reports "every column that was read in a step's transaction" (`agents:382`). Lotaki reads a lot there that the agent never gets to see: columns that access rules look up, what hooks read, the address for `to`, and the column named in `sender`.
- **Steps (model U3):** take `triage` from the top of the page. `ticket.from_address` is used for `sender` and `to`, and it isn't on the list for `small`. If it counts, the first model call is refused. An access rule that looks at team membership does the same to every agent.
- People would answer that by putting such columns on the model's list, and then the list protects nothing.
- **Fix:** "The core reports two kinds of reads apart: what was handed to the run, an action or a tool, and what Lotaki read for itself, for access rules, checks, hooks, `to`, `relies on` and `sender`. Only the first goes into the set. What an error may show about the second is settled in piece 3.7."

### G77. One wrong answer from an action ends the run
**Before 11.1.**
- **The rule:** what an action read goes into the set, and before the next call the set is compared with the model's list. "If something in the set isn't allowed, the call isn't made and the run is told why" (`agents:221`).
- **Steps (model U2):** an action with access of its own reads a salary, and the agent's model may not see salaries. The salary is now in the set, and nothing ever leaves the set. No model can be called in this run again, so there's nobody to tell. The changes it made so far stay behind, half finished. The same happens when a model's list gets shorter while a run is going.
- **Fix:** "What an action or helper returns is compared with the lists before it goes into the run. If the model may not see it, the run gets an error in its place, which says that the action was done and its answer held back. If a list gets shorter while a run is going, the run is paused and listed, and you choose to stop it or start it afresh."

### G78. The run an hour later can miss exactly the change it was meant to find
**Before 11.1.**
- **Background:** if one row changes too often in an hour, the agent watching it waits, and an hour later one run looks at it. That run "sees the rows as they are then, so no change slips past a check" (`agents:281`).
- **Steps (model U4):** a compliance agent watches bank accounts of suppliers, with a limit of five runs per row an hour. Someone makes five harmless edits, puts in their own account number, waits for the payment, and puts the old number back after 40 minutes. The run an hour later sees the right number. The log still has the change, but the agent isn't shown it.
- **A start condition** has the same problem. It's checked "on the row before and after the change" (`agents:198`), and nothing says which "before" is used for ten changes together.
- **Two rules clash.** One run handles "everything that was held back", and "changes are only grouped with others that have the same count" (`agents:277`). A change that's the seventh in a row can't share a run with one that's the first (model U9).
- **Fix:** "An hour later, a run starts with the list of the changes that were held back, each with the row before and after it, and the rows as they are now. The start condition is checked for each change. Changes with a different count get a run of their own, and if there are too many for one run, several follow each other."

### G79. An agent that has to see everything can't be built this way
**Before 11.1. Needs a decision by the owner.**
- **Background:** the page promises that "no change lands without starting the agents that watch it. That matters for something like a compliance check" (`agents:277`). An agent also stops starting new runs once 1,000 of them wait for a person (`agents:280`), and the log it reads from goes back 7 days.
- **Steps (model U5):** with 20 changes an hour, an agent that asks a person each time, and nobody answering, the limit is reached on day 2. After 30 days 10,040 of 14,400 changes were never looked at. With 200 answers a day it's still 4,048. You do get an alarm and a list of the missed period.
- **It's not only this limit.** An agent starts after a change is saved. By the time it looks, the payment may be gone. A paused agent, an empty budget or a power cut have the same effect. So the promise can't be kept with any limits.
- **Not said:** whether the 1,000 count for each tenant. If they're counted over all tenants, one customer who doesn't answer stops the agent for everyone else. If they're per tenant, 3 agents and 50 tenants can hold 150,000 branches, and the goal is 10,000 (`agents:367`).
- **Fix:** replace the promise with "An agent starts after a change is saved, so it can be late and it can miss some. If something must not go ahead before it was checked, give the row a column such as `checked` that only the agent's action may set, and let the payment require it. Then a check that's late or missed holds things up and lets nothing through." Then add "The 1,000 are counted for each agent in each tenant, and there's one limit on branches for the whole installation." Change `cases:382`.
- **The choice:** this wording costs nothing in the core. The other way is a rule that refuses changes while a watching agent is behind, and that lets a slow agent stop people's work. I'd take the wording.

### G80. Computed columns and hooks carry a stranger's text further
**The part on hooks before 0.6, the rest before 11.1.**
- **Background:** the schema lists columns strangers can write to, and Lotaki works out which other columns such text can reach. It follows agents, actions and workers (`agents:247-249`).
- **Two ways it doesn't follow (model U8):** a computed column, such as `preview`, the first 200 letters of an email, and a hook that writes a copy into another table. An agent started by a person that reads `preview` isn't limited.
- The page says it can't see what "your own program" copies (`agents:263`). Computed columns are in the schema, though, so Lotaki does know. For hidden columns the design already gets this right: "whatever is worked out from a hidden column is hidden too" (`design:176`).
- **A hook can add writes** in the same transaction (`plugins:40`), and it only says "which tables it cares about" (`plugins:62`), not what it writes. `building:200` has the core refuse writes "a plugin or worker didn't declare", while `agents:249` names only actions and workers. If an action writes a ticket and a hook adds a row elsewhere, nothing says whether that's refused.
- **Fix, for 0.6:** "Hooks, triggers, actions and workers each say which tables and columns they write, and the core refuses any other. A write added by a hook is checked against what the hook said, not against what the action said."
- **Fix, for 11.1:** "Whatever is worked out from a column on the list is on the list too, such as computed columns, saved model answers and embeddings. So is every column that a hook or trigger writes, if it reads one on the list."

## Small

### G81. A question can show an approver runs they may not see
**Before 11.1.** Questions from the eighth run in a row are shown "with the series that led there" (`agents:277`). A run is otherwise "open to someone or it isn't there for them" (`agents:312`), because its row keys and times already give something away. Whoever approves may not be allowed to see the seven runs before. **Fix:** "The series shows only runs that the person may see, and how many others there were."

### G82. Old contents can come back after a restore
**Before 0.5.** Keys that expired aren't on the list of erased keys, "because a restored database deletes contents past their time before it opens" (`agents:334`). But without a time server or the backup storage to check the clock, "nothing is deleted by age until the clock has run for an hour or someone confirms it" (`core:87`). So a restored database either can't open for an hour, or opens with contents that should be gone. **Fix:** "Contents past their time can't be read, whether they've been deleted yet or not." Then nothing has to be deleted before opening.

### G83. Sentences that don't agree
**Before 11.1.**
- **`agents:282`** says "only a money limit pauses an agent". An owner who leaves pauses it too (`agents:61`), and so does `lotaki agents stop` (`agents:271`). Say: "Of these limits, only money pauses an agent."
- **`agents:314`** opens a run only to someone who "may read every row and column behind it", and lets an action's answer stay open. The set now counts what that action read as part of the run, so the agent's own reply to Ann, which repeats that answer, could be closed to Ann. Add: "For the person who started the run, what such an action read doesn't count here."
- **`agents:3`** needs a new status line.

## Old rules in the other documents

I searched all documents for the old rules: `branch` as a third setting, counting as one, three refusals, the middle level of seeing a run, and limits on a whole series. **None is left.** `building.md`, `cases.md`, `design.md`, `core` and `project-plan.md` agree with the new page, apart from what G75, G79 and G80 name. The Cortex table is in `fabriq-match.md`, complete, and the link to it works.

## `triage`, step by step

| Step | With the written rules |
|---|---|
| A ticket is saved and the agent starts | Works, limited from the start |
| First model call | Refused if `from_address` counts as read, G76. Works with the fix |
| Falling back to `large` | Works |
| `search_manuals`, also by meaning | Works |
| Writing `topic` and `draft` | Works through the exception |
| Asking before `send_reply` | Works. The person sees the address |
| A colleague closes the ticket | The person is shown it again |
| Sending, and a crash halfway | Works |
| The customer is erased while the question waits | The run stops |
| A sender writes twenty times in an hour | The later ones are handled an hour later. The run needs the list of them, G78 |
| Replies pile up | At 1,000 unanswered replies, new tickets aren't sorted either, though sorting needs nobody. You get an alarm, G79 |

## `restock`, step by step

| Step | With the written rules |
|---|---|
| Dana makes it from the template | Works. The old rule that could refuse it is gone |
| Monday, a rule needs a fact from a login | Stops with an error |
| Reading stock and `supplier.note` | Works, limited from the first read |
| Asking `forecast` and `prices` | Works if their models may see everything `restock` has read so far. Otherwise the question isn't handed over |
| Eli's helper answers, branches are merged | Works |
| Up to date, then asking the purchasing lead | Works |
| Next Monday, still waiting | Skipped and listed |
| The merge | Works, and only what was approved starts counting at one |
| Eli changes the model of `prices` | Dana's agent is told at its next question |
| Eli leaves | `prices` is paused and `restock` gets an error |

**Worth a sentence in the page:** a question carries everything the run has read, even if the question itself is harmless. An agent that asks a helper with an outside model should ask before it reads anything private. That's strict and safe, and I'd keep it.

## One more simplification

**Leave out columns that can't hold text.** Numbers, dates, yes or no, fixed choices and links can't carry a stranger's orders. Today they count like any other column, and for agents that start by themselves every column counts. In model U7 that puts 15.3 of 30 columns on the list and limits 94% of agents. Without them it's 6.3 columns and 71%. I assumed that half the columns hold text, so take the direction and not the numbers.

It matters because an agent that reads only stock levels now needs a person for every order, and people who approve everything stop reading. A wrong number can still lead to a wrong order, but the page already says that this protection doesn't cover wrong answers (`agents:263`). Wording: "Only columns that can hold free text count." This is a choice for the owner, not a defect.

## Said twice

The page isn't long because of repetition. Cutting all of this saves about 200 words out of 6,776:
- `agents:253`, that it goes by column and nothing is stored with a value, repeats `agents:221` and `agents:247`.
- `agents:212`, two agents for two models, is mostly said again in `agents:228`.
- `agents:334` repeats `design:134`. Keep the rule in `design.md` and link to it.
- `agents:296`, "the last merge shows everything and asks for everything", repeats `agents:259`.
- `agents:310`, runs are tables you can watch live, repeats the table above `agents:73`.
- `agents:368` repeats `agents:96`.

If you want it clearly shorter, split it. "Keeping and erasing" and "Text that gives orders" could each be a page.

## What to decide or settle, and when

| Before | Finding | In one line |
|---|---|---|
| 0.5 | G75 | Don't hand out old keys after a restore, and don't destroy them either |
| 0.5 | G82 | Contents past their time can't be read |
| 0.6 | G76 | Report what Lotaki read for itself apart from what the run got |
| 0.6 | G80, first part | Hooks say what they write |
| 11.1 | G74 | The limit lasts for the whole session |
| 11.1 | G77 | Check an answer before it goes into the run |
| 11.1 | G78 | The later run gets the list of changes |
| 11.1 | G79 | **Owner:** drop the promise about compliance and show how to build it safely |
| 11.1 | G80 rest, G81, G83 | Wording |
| 11.1 | Text columns only | **Owner:** optional, makes agents ask less often |

**Pieces (script):** 210 (135 A, 33 B, 42 C), no unknown needs, no loops, and every row in `cases.md` names a real piece. Phase 11 has 73 rows. **Rows to add:** a second message in a session after an email was read (G74), two restores in a row and one customer restored (G75), an action whose answer the model may not see (G77), a change that's undone within the hour (G78), and a preview column made from an email (G80).

## What I ran and what I only read

- **Ran:** `models5.py` (U1 to U9, small models of the written rules), `pieces.py`, a diff of every document against round 4, searches for old rules, and a comparison with the live documents at the start and the end.
- **Only read:** G81, G82, G83, the clash between hooks and declared writes in G80, and both walk-throughs. I didn't check Cortex or the web again.
- **Limits of the models:** they test the text, since there is no code. U1 to U4, U6, U8 and U9 play one case through. U5 assumes an even flow of changes, that every run asks a person, and that the agent catches up at twice the normal speed. U7 uses random schemas with 30 columns and 10 agents, half of which start by themselves.
