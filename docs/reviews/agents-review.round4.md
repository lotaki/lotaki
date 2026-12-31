# Lotaki agent runtime: adversarial review, round 4

Level: Deep. Read: `lotaki-agents-docs-round4/`, identical to the live documents, compared with the round 3 copy. References look like `agents:239`. `core` is `storage-core-plan.md` and `plan` is `project-plan.md`.

## Verdict

- **Ready for piece 0.6: yes, once two sentences are in.** Both are about what the plugin interface has to report or refuse: which columns an action or worker may write (G64), and which columns an action read for a run (G65). They're marked **0.6** below.
- **Ready for piece 0.5: yes, once G69 and G71 are answered.** They're about how the record of calls is sealed, and what happens to keys made ahead of time.
- **Ready for the file format, 0.8: yes.** I found nothing new that touches it. The count in the log is there and no value carries a mark any more.
- **Phase 11 in every detail: not yet.** There are 10 new findings: 2 serious, 6 moderate and 2 small. Apart from the parts named above, the contract in 11.1 can settle all of them.

The simpler rules are better. Of the 63 older findings 53 are closed, 10 are partly closed and none is open. Two simplifications each reopened something, and the call record added for G53 reopened a third.

## Findings G1 to G63

Everything not in this table is closed.

| Finding | Status | What's left |
|---|---|---|
| G3 A hidden column reaches another model through the agent's own words | Partly, **reopened by simplification 2** | Long sessions, helpers and actions, G65 |
| G5, G33 Losing the mark on outside text | Partly, **reopened by simplification 1** | Ways in that the list doesn't follow, G64 |
| G24 Steps and row keys give things away | Partly, **reopened by the fix for G53** | The call record holds exactly those, G69 |
| G50 What ends an approval | Partly | `design:207` still says any change in the row, G72 |
| G53 A run that forgets after an erasure | Partly | Tools that name no row, G69 |
| G54 A check that can be avoided | Partly | The limit per row, G67 |
| G58 Agents that start by themselves | Partly | A column only agents write, G64 |
| G59 Facts from a login | Partly | The rule is now too strict, G70. That was my wording |
| G61 A key for each run | Partly | Restores, and the size of the test, G71 |

## Serious

### G64. The list of outside-text columns misses some ways in
`agents:239` adds the columns written by an agent "which may read one of those or use an outside tool". A run can be limited for other reasons too, and the list doesn't follow those.
- **Helpers.** Agent A reads nothing from outside. It asks B, which reads emails. B's answer limits A's run (`agents:245`), and A writes the answer into `ticket.summary` through an exception or an approval. A may not read outside text and has no outside tool, so `summary` isn't on the list. Agent C reads it and starts clean.
- **A harness program** counts as having read outside text (`agents:165`), and what its agent writes isn't on the list either.
- **Actions.** They say what they write, and not what they read and hand back. An action that returns the text of an email limits nothing.
- **Agents that start by themselves (T2).** For those, "every column that people can write to counts" (`agents:243`). One of them reads a trainee's note and writes `digest`, which only agents write. A second one reads `digest`. It's not a column people write, and it's not on the list, so the trainee's orders arrive unmarked.
- **Model T1:** in 488 of 1,000 random schemas at least one column could receive outside text and wasn't on the list. With the wording below it was none, and the list grew from 13.2 to 15.6 of 30 columns. How often depends on my made-up shares of helpers, actions and programs. With none of the three, the written rule missed nothing.

**When things change later:**
- `trusted` is decided once. If a template, an action or a worker later gets to write outside text into a trusted column, nobody is asked again.
- A worker in Rust "says which columns it writes". Nothing refuses a write to another column, so an old statement stays in place after the code has changed.
- Customers can add columns while the database runs (piece 2.24). Those can receive outside text and are in no template and no schema of yours.

**Fix, for 11.1:** "Lotaki adds every column that can be written by an agent whose run can become limited, whatever the reason: what it reads, its tools, its harness program, an action it calls, or an agent it asks. For agents that start by themselves, every column counts unless the schema lists it as trusted for that agent. A column a customer added always counts. If something new can bring outside text into a column you listed as trusted, the schema check asks you again. When the list grows, runs that have read such a column are limited from their next step."

**Fix, for 0.6:** "Actions and workers say which tables and columns they write, and the core refuses any other. When you change what one says, the schema check runs again."

### G65. What a run knows isn't compared with who it's sent to
Draft 3 kept a list of columns with each answer. That's gone, and `agents:211` now checks what the agent *itself reads*, once, when the schema is checked. Text also gets into a run in other ways (model T3):
- **A later model.** Ann's agent has a local model and reads salaries. Its session is a week old. You then give the agent an outside model and take `salary` out of `read`. The schema check passes. Ann's next run belongs to the same session, so last week's answers about salaries go to the outside model. The same goes for a waiting run you move to a new version, and for old runs used to test a new one (`agents:336`).
- **A helper and a tool.** All models are local and may see salaries. The helper reads one and answers. The agent that asked never reads salaries itself, so "if the agent reads something that isn't on the tool's list" (`agents:219`) doesn't apply. It can mail the answer without a person seeing it. The rule that they count as one is only given for models.
- **An action with access of its own** (`agents:195`) reads a salary and returns "she's paid 20% more than he is". The run didn't read that column, so no list is checked.
- **Fix, for 11.1:** "A run keeps a set of the columns that went into it: what it read, what its inside tools read for it, what the agents it asked had in theirs, and what the earlier runs of the session had. Before every call to a model or an outside tool, Lotaki compares that set with the list. If a model may not see something, the call isn't made and the run is told why. A question to a helper, or its answer, isn't handed over. A session starts afresh, without the older messages. If a tool may not have something, a person is asked."
- **Fix, for 0.6:** "The core reports to the runtime every column that was read in a step's transaction, also when an action used access of its own. If you declare what such an action returns as safe, only that counts." The core already notes which columns a transaction used (`core`, hot fields), so this asks it to pass that on.
- The person who asked may see what such an action returned to them. Say so, or `agents:301` closes Ann's own run to her.
- With this, the rule in `agents:213` can go. See G66.

## Moderate

### G66. "Count as one" ties together agents that never talk
- "Agents that ask each other count as one" (`agents:213`). Payroll asks `calendar`, and support asks `calendar`. Payroll reads salaries and uses a local model. Support uses an outside one. Text never goes from payroll to support, and yet all three count as one and the schema check refuses them.
- **Model T4:** with two agents asking one helper, where each pair fits, 94% of random sets are refused as one group. With five or more it's all of them. Counted per agent that asks, it's none.
- **It changes behind your back.** Dana's agent asks Eli's. A month later Eli picks another model. Is Eli's change refused because of an agent Eli can't see, or does Dana's break? Nothing says.
- **When:** 11.1.
- **Fix:** drop the rule and use the set from G65, which follows what really happened. Keep a warning: "For each agent, the schema tool looks at the agents it can ask, directly or through others, and warns when one of their models may not see what another reads." If Eli's change breaks something, Dana's agent says so on its next question and Eli isn't stopped. Change `cases:338`.

### G67. The limit per row lets a change past a check
- Reaching the limit for a row "holds back only that sender or row, and what was held back is listed" (`agents:268`). Nothing says it starts later. Two lines above: "no change lands without starting the agents that watch it. That matters for something like a compliance check."
- **Steps (model T6):** the limit is five per row an hour. Someone makes five harmless changes to a payment and then the bad one. The sixth is on a list and compliance never looks at it.
- **When:** 11.1.
- **Fix:** "Reaching it makes that sender or row wait. An hour later one run starts for everything that was held back, and it sees the rows as they are then." Nothing is lost, and an automatic mail reply still can't start more than a few runs an hour. Change `cases:354` to "waits" and point `cases:377` to this as well.

### G68. Runs that wait for a person have no limit
- "Runs waiting for a person don't count" (`agents:267`), and `propose` is what every new agent starts with. At 200 runs an hour, and nobody answering for 30 days, 144,000 runs each hold a branch (model T5). The goal is 10,000 branches (`agents:348`).
- **The eighth in a row** makes it worse. If each run changes three rows, one change leads to 2,187 runs that reach eight, and each asks a person. "A loop therefore always ends up in front of a person" is true, but as thousands of questions that don't look like one loop.
- **When:** 11.1. The number of branches comes from piece 0.3.
- **Fix:** "Runs that wait for a person have a limit of their own, 1,000 for each agent unless you change it. Past it, the agent starts nothing new and keeps its place in the log, and you get an alarm. Questions from runs that are eighth in a row are shown as one, with the series that led there, and you can refuse them all at once."

### G69. The call record gives away what the contents hide
- "Which tool was called, for which row, when, and how it ended is kept apart from the contents" (`agents:311`). Ten lines earlier, "the step names, counts, times, errors and row keys" count as contents, because "those can answer a question too" (`agents:301`).
- **Steps:** Eli may see that a run exists, with its state and cost. If the call record isn't contents, Eli reads `send_dismissal, employee 4471, Tuesday 9:00, delivered`. No value is in it, and it says everything.
- **Not said:** whether it's sealed with the run's key, so whether old backups keep it readable, how long it's kept, and whether it survives the erasure of that person. After an erasure, `send_debt_reminder, customer 4` still says that customer 4 had a debt.
- **Tools without a row (model T7).** A tool that sends free text to an address has no row to name. After an erasure the run knows it made seven calls and not to whom, so it sends 5, 6 and 7 again. That's what the record was for.
- **When:** before 0.5, since it decides what's sealed with which key.
- **Fix:** "The call record is sealed with the run's key only, so an erasure doesn't close it while the run is going. It follows the same rules as contents for who may see it, and it goes when they do. When a run has ended, an erasure also removes the calls about that person's rows. An outside tool that sends something names the row it's about. If it can't, the run stops after an erasure and a person decides, because it can't know who has had their message."

### G70. Agents can't work for people whose role comes from a login
- "An agent can't use facts about a person that came with a login" (`agents:203`). I suggested that sentence in round 3 with a scheduled agent in mind. As written it also covers Ann, who is signed in and has just typed a question.
- **Steps:** a company signs in through its own identity service, and the role arrives with the login. Every access rule that looks at the role now stops every run Ann starts with an error. An embedded program that passes such facts along (`design:179`) has the same problem. For them there are no agents at all.
- **When:** 11.1.
- **Fix:** "A run that a person started may use the facts from their login until those run out. After that, and in every run that started by itself, a rule that needs one stops the run with an error, and it's never treated as an empty list. The run can go on when the person signs in again."

### G71. Keys made ahead of time are handed out twice after a restore
- `design:134` says every key "has a random ID that's never used again, even after a restore". Keys for runs are now made in batches and wait in the key files until a run needs one (`agents:389`).
- **Steps (model T8):** the backup is from Monday, when keys 300 to 1,000 were unused. By Tuesday, 300 to 700 are in use, and 350 has been destroyed because someone deleted a session. You restore Monday. Key 300 is unused again and goes to a new run. So does 350, which is on the list of erased keys, and the contents of that run can't be opened.
- **The list of erased keys.** The receipt of an erasure waits for that list (`design:134`). If every key that expires goes on it, 100,000 a day do. If none does, a restore brings back a session someone asked you to delete.
- **The test.** 100,000 runs a day for 30 days is 3 million keys, each stored twice. Changing the root key goes through every key file (`design:130`). `building:111` describes 0.5 as writing pages and doesn't mention a test, and neither does `core:250`.
- **When:** before 0.5.
- **Fix:** "Whole batches are backed up before any key in them is used. After a restore, every key that the restored data doesn't use is thrown away and a new batch is made. Keys of runs that simply expired aren't put on the list, because a restored database deletes contents older than 30 days before it opens. Keys of sessions someone deleted are." Add the test to 0.5 in `building.md`: 3 million keys, opening the database, starting 100 runs at once, and changing the root key.

## Small

### G72. Text that doesn't agree
- **`design:207`** ends an approval when "the parent changed a row in it". `agents:117` says another column of the same row doesn't matter, and `design:93` now agrees with that. Add to 207: "For branches of agents that Lotaki runs, only the three things in `agents.md` count."
- **`agents:221`** says "the agent never had more access than they have". With an action that has access of its own it did. Add "except through an action you declared that way".
- **`agents:283`** puts a helper's branch into "the branch of the run that asked". A `direct` agent has none. Add: "If that run works directly, the merge is one of its own direct changes, and the same rules apply."
- **`agents:3`** needs a new status line after this round.
- **Everything else agrees:** the new pieces 1.8, 1.11, 3.5, 3.8, 11.5 and 11.9, `ai:53`, `design:178`, `design:184`, `core:155`, and the decision about 1.0 in `plan:57` and `plan:151`.

### G73. Loose ends
- **What an approval resets.** "What a person approves starts counting at one again" (`agents:265`). Say that this is for the changes shown in that approval and not for the rest of the run. An approval of a single email resets nothing.
- **"The eighth run"** should be "the eighth and any later one". Two reactors between two runs can take the count from seven to nine.
- **A helper that's paused,** because its owner left, isn't mentioned. Say: "The agent that asked gets an error as its answer."
- **A broad template spoils the list.** A template that opens twenty tables and a web search puts all of their columns on the list, for everyone. That's right, and people will answer it by listing columns as trusted. Say: "For each column, the result names the agent or template that put it there."

## Triage, step by step

Every step can now be followed with the written rules.

| Step | With the written rules |
|---|---|
| A ticket is saved and the agent starts | Works, limited from the start |
| Building the prompt, falling back to `large` | Works, one list for all three models |
| `search_manuals`, also by meaning | Works, `vectors` is on the list |
| Writing `topic` and `draft` | Works through the exception |
| Someone edits the customer | Listed, nothing refused |
| Asking before `send_reply` | Works. The person sees the address |
| A colleague closes the ticket | The person is shown it again |
| Sending, and a crash halfway | Works |
| The customer is erased while the question waits | The run stops |
| Nobody answers | Ends after 30 days |
| A sender writes twenty times in an hour | The first few are handled and the rest are on a list. Nothing says they're sorted later (G67) |

## `restock`, step by step

| Step | With the written rules | |
|---|---|---|
| Dana makes it from the template | It counts as one with `forecast`, `prices` and everybody else who asks `forecast` | May be refused, G66 |
| Monday, a rule needs a fact from a login | Stops with an error | |
| Reading `supplier.note` | Counts as outside text | |
| Asking both helpers | Works | |
| Eli's helper answers | Counts as outside text | |
| Merging the helpers' branches | Works without a person | |
| Up to date, then asking the purchasing lead | Works | |
| Dana looks at how it's going | Works, as the owner | |
| Something else changes in the tenant | The approval holds | |
| Next Monday, still waiting | Skipped and listed | |
| The merge | Works, and starts counting at one | |
| Eli changes the model of `prices` | Not said what happens | G66 |
| Eli leaves | `prices` is paused, and not said what `restock` gets | G73 |

## Rules that can still go

1. **"Count as one"** (`agents:213`), replaced by the set of columns in G65. One rule then covers fallbacks, helpers, actions, sessions and new versions.
2. **"Every column that people can write to"** for agents that start by themselves. "Every column, unless it's trusted for that agent" is shorter and closes T2. It's part of G64.
3. **Waiting for three refusals** before the agent may send a condition (`agents:120`). A condition is checked and saved in one transaction, so it's safe the first time. "An agent can also send a change as a condition" is enough.
4. **`branch` as a setting of its own** (`agents:133`). It's `propose` with "your code may merge it" switched on. Two settings and one switch, with the same checks.
5. **The middle level of seeing a run** (`agents:299`): that it exists, its state and a rounded cost. Drop it and a run is either open to someone or it isn't there for them. That's stricter, it needs no rounding, and `cases:395` gets simpler. Charts of cost per customer are for people with full access. You lose a status board for colleagues.

**Not rules, but length:** the Cortex table (about 230 words) and the list for the core (about 290) can move to `fabriq-match.md` or a page of notes, and to `building.md`. Someone who wants to know how agents work needs neither.

## What has to be settled when

| Before | What |
|---|---|
| 0.5 | G69: how the call record is sealed. G71: unused keys, the list of erased keys, and the test |
| 0.6 | G64: the core refuses writes an action or worker didn't declare. G65: the core reports what an action read |
| 0.8 | Nothing new |
| 11.1 | The rest of G64 and G65, and G66, G67, G68, G70, G72, G73 |

## Core pieces and case rows

- **Pieces (script):** 210 (135 A, 33 B, 42 C), no unknown needs and no loops. Every row in `cases.md` names a real piece. Phase 11 has 67 rows.
- **6.8** builds "rights given for one run" and "list of what it saw". Reporting what an action read belongs there. Refusing undeclared writes belongs in 3.3 and 4.8 to 4.10.
- **Rows to change:** `cases:338` (G66), `cases:354` and `cases:377` (G67), `cases:357` (G70), `cases:384` (G69, tools that name no row).
- **Rows to add:** an agent that stores what a helper read in an email (G64), a trusted column that a new template can write to (G64), a session that goes on after the agent got another model (G65), an action that returns something the agent can't read (G65), nobody answers any proposal for a month (G68), and a restore while keys made ahead were in use (G71).

## What I ran and what I only read

- **Ran:** `models4.py` (T1 to T8, small models of the written rules), `pieces.py` on the new copy, a diff of every document against round 3, and a comparison with the live documents.
- **Only read:** the documents. G70, G72, G73, who may see the call record (G69) and Eli's later change (G66) come from reading. I didn't check Cortex or the web again.
- **Limits of the models:** T1 uses 30 columns, 10 agents and shares I chose: 40% ask another agent, 20% use such an action, 10% have a harness program. T4 uses random lists, so its percentages say "easily" and not "how often". T2, T3, T6, T7 and T8 play one case through. T5 is plain arithmetic.
