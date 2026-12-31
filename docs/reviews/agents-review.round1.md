# Lotaki agent runtime: adversarial review, round 1

Level: Deep. Read: the frozen copy of 29 December 2026, 23:12, which was identical to the live documents. References look like `agents:64` (file and line). `core` is `storage-core-plan.md` and `plan` is `project-plan.md`.

## Verdict

**Not ready.** The basic shape holds: runs as rows, saving before acting, a harness that only decides. No finding needs a different storage engine. But 16 findings are serious, and most of them are rules that are missing or that contradict each other. They have to be settled before piece 0.6, because several change what the core and the row format must offer (G15).

- 16 serious, 13 moderate, 3 small.
- Of the 18 claims, none holds completely. The parts that held are listed at the end.

## Serious

### G1. A trainee's agent gets a manager's access when another agent calls it
- **Claims 5, 6.** `agents:133` cuts a customer-made agent down to its owner. `agents:134`, for an agent called by another, doesn't mention the owner. `design:197` says the owner's limit applies "whoever starts it".
- **Steps (model M4):** a manager starts schema agent A, and A calls agent B, which a trainee made. By row 2 B gets A's access, B's own rules and the manager's: `{ticket, salary}`. With the owner counted it gets `{ticket}`. That's the attack `agents:138` describes, one call further on. A scheduled schema agent that calls B gives the same result.
- An outside agent (`as_agent`) that starts an inside one has the same gap: row 1 would treat it as "a person asked it".
- **Fix, replace row 2 and add a sentence:** "An agent asked another, from inside or outside | Every read and write must be allowed for each of them separately: the person, every agent in the chain, and the owner of each customer-made agent in it." And: "Each one's rules are checked on their own and all have to say yes."

### G2. Someone else can steer a run or an agent that has your access
- **Claim 5.** Nothing says who may write into a run, change a customer-made agent, or take one over.
- **Steps:** (a) Ann starts a run. Bob writes to the same session (`agents:173` says both messages arrive). Bob now gives orders to an agent with Ann's access and sees what it answers. (b) A colleague edits the instructions of an agent a manager owns, and it runs on a schedule with the manager's access. (c) A trainee leaves and a manager takes the agent over (`agents:41`). The trainee's instructions now run with the manager's access.
- **Fix:** "Only the person who started a run can write to it, unless the session is shared. In a shared session every read and write must be allowed for everyone who has written to it. Only the owner can change an agent a customer made. Taking one over shows its instructions, skills, tools and rules, and the new owner has to accept them before it starts."

### G3. A hidden column reaches the fallback provider through the agent's own words
- **Claim 7.** `agents:142` rebuilds the prompt under the new provider's rules. That hides the column in the rows, and not in what the first model wrote about it.
- **Steps (model M5):** `model small, then large`, where `small` is local and may see `salary`. It writes "Bo earns 91400, above the band". The local model goes down, and the rebuilt prompt holds `salary: hidden` followed by that sentence.
- The same happens through tool arguments, summaries, a stored memory, and a text handed to an agent on another provider. The parts that call a model themselves (shortening, judge, guard) aren't mentioned.
- **Fix:** "Everything a run produces carries the list of columns it was made from: answers, plans, tool arguments, summaries, memories and messages to other agents. A provider that may not see one of those columns doesn't get that piece either. If too much is left out to go on, the run stops and says why. This covers every model call, including those made by shortening, a guard or a judge. For that provider the column also counts as hidden in filters, sorts, totals and error messages."

### G4. Marking outside text is a default you can swap out, and isn't on the closed list
- **Claims 8, 13.** `agents:103` lists "marking of outside text" as something the replaceable Guard comes with. The closed list (`agents:121-125`) has neither the mark, nor what a provider may see, nor the changed-row check.
- **Steps:** replace the guard with one that only redacts. By the text, the marking is gone and the approval rule never fires.
- **Fix:** take "and marking of outside text" out of line 103. Add to the closed list: "the mark on outside text and what follows from it", "what each provider may be sent" and "the check for rows that changed, which only the schema can turn off for a tool".

### G5. The mark gets lost, and the exceptions reopen the hole
- **Claim 8.** Lines 148 and 150 speak of "text it stores". Ways out:
  1. **Values that aren't text.** After reading an email, an agent with an exception for `ticket.topic` sets it to `refund`. A second agent has `start on update ticket where topic == "refund"`. It starts clean, though a stranger chose the value. A number, a yes/no and a created or deleted row work the same way.
  2. **Your own code.** A worker, action or Rust function reads marked text and writes it elsewhere. The value passes through ordinary memory. `design:177` already says the engine can't see that.
  3. **Merging.** In `branch` mode "merging is up to you or your code" (`agents:87`), so code can merge a marked run with no person. So can an agent that picks the best of several branches (`agents:171`).
  4. **Tool descriptions.** An MCP server's names and descriptions enter the prompt before any result exists. Only results are marked.
  5. **"Sends something out" isn't defined.** A web search or fetch sends its arguments to a stranger's server.
  6. **People with less access.** A trainee's text isn't from an "outsider", but to an agent with its own wide identity it's just as dangerous.
  7. **Existing data.** Marking a column later doesn't mark the copies made before.
- **Fix:** "Once a run is marked, every value and row it writes is marked, whatever its type, exceptions included. A run started by a marked change, or by an agent that is marked, starts marked. Merging a marked branch counts as a direct write and needs a person. Every outside tool counts as sending, also one that only reads, unless the schema says otherwise. Descriptions from an outside server are marked too, and a change in them waits until someone with the right to change the schema accepts it. For an agent with an identity of its own, text from anyone with less access than it has counts as outside text. Workers, actions and Rust functions that read marked values produce marked ones, unless the schema names them as cleaning it. Marking a column later marks its rows from then on, and copies made earlier are not found."

### G6. "A person approves" has no rule for who, or how we know
- **Claim 9.** The closed list says no agent, tool or harness can approve. It doesn't say what counts as a person.
- **Steps:** (a) A harness program connects with a backend's login, which may name people (`design:202`). It sends Ann's approval itself. (b) The approver is a hook for a chat tool (`agents:105`). An agent that can post in that chat writes "approve", or the hook simply reports a yes. (c) For `send_reply` there's no row to check, so `design:192` ("the person must be allowed to approve them") doesn't say who may agree. The trainee could approve sending what the manager's run found.
- **Fix:** "An approval comes from a login where that person signed in themselves. A login that can only name people can't approve, unless the schema gives it that separate right, and one that runs a harness never has it. A chat hook only delivers the question. The answer is given through a link where the person signs in. An approval covers one exact call with its arguments, once. For an outside tool, the schema names who may approve it, and they must be allowed to see everything in the call. If a row the call was built from has changed since, it's shown again."

### G7. People can see contents they shouldn't
- **Claim 12.** The rule is "only if you may read every row the run used" (`agents:185`).
- **Steps (model M8):** (a) The run read `salary` from a row. A colleague may read the row and not that column. Every row passes, so they see the salary. (b) HR asks an agent "Write a warning letter to Bob about his drinking". It reads no rows, so the condition is met by everyone. Results from outside tools aren't rows either. (c) A run that was handed another run's answer didn't read the rows itself.
- Nothing says who can see that a run exists.
- **Fix:** "Contents are shown to the person who started the run. Anyone else needs a rule that allows it, and must also be allowed to read every row and column that the run used, or that came to it from another run. What a person typed and what outside tools answered are shown only under such a rule. Seeing a run at all follows an ordinary access rule, which is closed until you write it."

### G8. An erasure misses runs
- **Claim 11.** Runs are found through "the list of what was read", which holds row keys and versions (`ai:63`).
- **Steps (model M8):** (a) A run reads `cust-17`, which belongs to Ann. The row is deleted the next day. Ann is erased on day ten. Nothing says any more that `cust-17` was hers, so the run keeps her data and the receipt says it's gone. A row that moved to another owner does the same. (b) Run 3 got Ann's data from run 1: a session, another agent's answer, or a memory. It never read the row, so it isn't on the list. (c) A column marked personal after the run.
- `design:113` already has a stronger rule: what's worked out from several people's data needs all of their keys. A run key alone replaces "unreadable at once" with "if we find it".
- **Fix:** "When a run opens a sealed value, the ID of that person's key is noted with the run, and passed on with everything it hands to another run, session or memory. The run's key is sealed so that all of those people's keys are needed to open it. Erasing any one of them makes the contents unreadable, with no search. Marking a column as personal deletes the contents of older runs that read its table."

### G9. The default setting can't do what "When the world moved on" promises
- **Claims 3, 4.** New agents start as `propose` (`agents:90`), which works in a branch. A branch reads its parent as it was at the start (`design:83,89`).
- **Steps (model M6):** the run reads a price of 10 on Friday. On Monday it's 99. The run is told the row changed. It reads again, in its branch, and gets 10. Its write is refused again, for good. If the check looks only inside the branch, it never notices, and the merge stops because approval branches track reads (`design:93`). After a long wait nearly every proposal ends there, with no way on.
- **Fix:** "A run that works in a branch checks its reads against the parent. When something it read has changed, it gets a new branch from now, with its own changes replayed on it. Changes that clash are listed for the agent, and an earlier approval no longer counts." `design.md` needs that operation too, since branches can't be brought up to date today.

### G10. The rule for changed rows isn't defined where it matters
- **Claim 4.** Model M6:
  - **Its own writes.** The agent reads version 1 and writes `topic`, which makes version 2. Writing `draft` is refused, because the row changed after it was last read. That's the example at the top of the page.
  - **Counters.** `add` doesn't raise the version (`core:56`). Stock goes from 40 to 0 and isn't listed. Stored answers and embeddings are the same.
  - **New rows.** The agent saw a free slot in step 1 and books it in step 3. The booking someone added in between isn't a changed row, so both go through. Inside one transaction Lotaki catches this. Across steps it doesn't.
  - **Busy rows.** If someone else edits another column of the row every 8 seconds and the model takes 10, the write never goes through. The agent spends all 20 steps.
  - **Writes to rows it never read.** Not mentioned.
- **Fix:** "The check covers the columns the agent read and the ones it writes, with the value of any counter or stored answer it used. Its own changes count as read. For a list or a search, the check is the same count and hash the core uses, so a new row is noticed. A write to a row it never read is refused until it reads it. After three refusals on one row the agent can send the change as a condition ('set to closed if still open'), which is checked and saved in one transaction."

### G11. A lease number can be given out twice
- **Claim 2.** With `lotaki agents --connect` or a harness program, the process that holds a lease isn't the database.
- **Steps (model M1):** the default is `soon`. P1 gets lease 5. The power fails before the flush, so the database is back at 4, and P1 is still running on another machine. P2 gets lease 5. Both pass the check and both save. A restore to a moment before lease 5 does the same, even with `disk`.
- **Fix:** "A lease is a number and a random ID made when it's given out, saved with `disk` whatever the default is. Both are checked, along with the timeline, so a lease from before a power cut or a restore is never good again."

### G12. The note before an outside call can be lost
- **Claim 1.** `agents:58` saves the decision before acting, and doesn't say how safely.
- **Steps (model M2):** the database uses `soon`. "About to send" is saved, the email goes out, and the power fails within 50 ms. After the restart there's no note. The email is sent again and nobody is told, although the table says "Not sent again".
- **Fix, after the table:** "The note before a model call or an outside tool is always flushed to disk before the call is made, whatever the database's setting is."

### G13. "Happens once" is false for tools that make their own transactions
- **Claim 1.** `agents:70` covers "a change to your data in Lotaki", and tools can be Rust functions, MCP servers and actions (`agents:100`).
- **Steps (model M3):** a Rust tool commits twice. Killed after its first commit and resumed, it gives 2 and 1. Killed after the second, 2 and 2. With one transaction handed in, all five kill points give 1 and 1. The same hole: an outside service or MCP server that writes back into Lotaki, and a Rust tool that calls out *and* writes. A transaction can also run up to 10 times (`core:181`), so an outside call inside one can repeat with no crash at all. Large writes in stages aren't one transaction.
- **Fix:** "A tool is either inside or outside, and says which. An inside tool is handed the step's transaction and can't open another or call out. A write too big for one transaction is loaded in stages, and the note is saved with the moment it appears. Everything else is an outside tool, also one that ends up writing to Lotaki." Reword line 70: "A change made by an inside tool."

### G14. After a restore, calls already made are repeated, and the promised list can't be complete
- **Claims 1, 3, 10.** `agents:167` pauses "agents that start by themselves" and gives you a list of outside calls that may already have been made. `cases:350` says you see "which outside calls were already made".
- **Steps:** restore to 10:00. An email went out at 10:05. The restored rows end at 10:00, so nothing in them knows about it. The backed-up log may still have it. After a lost machine, or in a copied folder, it doesn't. Runs that a *person* started aren't paused at all, so they carry on from 10:00 and send it again.
- **Keys make it worse:** if the key is made from the run and step number, the model may choose a different email the second time. The other side sees a known key, returns its first answer, and the run believes the new one was sent. The text doesn't say how keys are made.
- **Fix:** "After a restore, or when a copied database opens, no run continues and no agent starts until you say so. Lotaki lists the outside calls it can still find in the backed-up log after that moment, and says from which time on it can't know. The key for a call is random and saved with the decision, so a new decision never reuses an old key."

### G15. The four additions aren't enough, and no piece builds them
- **Claims 14, 16.** What's missing from `agents:238-241`, checked against `plugins.md`:
  1. **Access for several identities at once.** Item 1 gives the right to act for "a person who asked". A customer's agent on a schedule acts for its owner, who didn't ask (`agents:136`), and G1 needs a whole chain.
  2. **Work across tenants.** Everything a plugin gets is limited to one tenant (`plugins:31`). Provider rate limits, "stop everything" and finding which of 100,000 waiting runs is due all cross tenants.
  3. **Waking up at a moment.** Schedules run a worker "at set times" (`plugins:45`). A run that waits until Tuesday at 14:05 needs a single alarm.
  4. **A smaller share** of query time than people (`agents:204`). Shares exist per tenant only (`scale:92`).
  5. **A home for secrets.** `keys/` is for personal data. Nothing says where tool keys live, or whether they're in backups.
  6. **Reading for a named provider**, and carrying the list of columns (G3).
  7. **Its own tables left out of undo** (G19).
  8. **Its own block in the schema language**, checked with the rest.
- **Nothing builds even the four.** 0.6 "tries them on paper". No piece in phases 1 to 7 names them, and a mark on each value is part of the row encoding (1.8). Left until phase 11, they're core changes made while phases 8 to 10 work on the same crates, and `building:87` forbids two agents in one crate.
- **Fix:** extend the list with the eight above. Add to `building.md`: the mark in 1.8 and 3.4, several identities and secrets in 6.8, a step saved with a branch in 7.2, run keys in 7.7, the alarm and work across tenants in 4.8, shares in 5.8.

### G16. The limit of eight doesn't stop loops or runaway cost
- **Claims 9, 10.** Model M7:
  - **Width.** If each run changes `f` rows that each start the next agent, one change gives 3,280 runs for `f=3` and 97,656 for `f=5`, all within a depth of eight. At the example's 0.50 USD each that's 1,640 and 48,828 USD. A run started by a change has its own budget. Only an agent that starts another *shares* one (`agents:156`).
  - **Merges.** The merge belongs to the person who starts it (`design:191`). So an agent's own proposal, once merged, no longer counts as its own change. It sets the agent off again and the count starts over. With the default setting and merging by code, two agents go on for ever.
  - **Through the outside.** An agent answers an email, an automatic reply comes back as a new ticket, and the agent answers it. The chain is never longer than one.
- **Fix:** "The chain, its count and its budget go with a change through a merge, an approval, an undo, a worker and a reactor. All runs in a chain share the first one's budget. Each agent has a limit on runs per hour, also for one row or sender, with a default. A tenant has a default budget from the start. When one is reached the agent pauses and you get an alarm."

## Moderate

### G17. A template that leaves things out can be escaped
- **Claim 6.** `agents:39` lists who may make one, tools, models and highest limits. It doesn't list tables, `changes direct`, `ask`, harness and context, how it starts, the changed-row check, "unless you say so" for setting itself off, which agents it may call, or how many agents and runs. A customer who sets `changes direct` and leaves out `ask` is inside the template as described. "Only someone who can change the schema can add an exception" isn't enough either, because a tenant can add tables and fields of its own (`design:158`).
- **Fix:** "A template names every setting an agent can have. What it doesn't open is fixed at the template's value, and a setting added in a later version of Lotaki starts closed. It also limits how many agents and runs a person and a tenant can have. Exceptions for outside text, direct changes and turning off a check are only ever set in the schema you wrote, never in a tenant's own part of it."

### G18. One bad run can take the database down again and again
- **Claims 1, 10.** Native tools and harnesses run in the database's process. If a run makes it abort or run out of memory, the restart picks up the same run. Nothing limits that. Cortex does: `WithReclaimLimit`, default 3, "a run that takes its worker down every time it runs stops there" (`engine/options.go`).
- **Fix:** "A run that was picked up after a crash three times without finishing a step is paused and listed, before it's tried again. `lotaki open --no-agents` opens a database without starting any."

### G19. Undoing a run deletes the proof of what it did
- **Claims 9, 10.** Undo works from the log by run, and "a row the run created is deleted" (`design:103`). The run's steps, its "email sent" note, its approvals and its spending are rows written under that run (model M9). Undo would remove them and give the budget back.
- Undo also reaches only as far as the log, 7 days (`design:107`), while a run can wait for weeks. `agents:51` and `cases:358` don't say so.
- **Fix:** "Undo never touches a run's own records, approvals or spending. It reaches back as far as the log is kept, so for a run that waits longer the plan says which steps are out of reach. If that matters, use `branch` or `propose`."

### G20. "Nothing is lost" when an agent pauses isn't true
- **Claim 10.** `agents:165` says its place in the log is kept. The log itself is kept for 7 days, or less if it grows too big (`core:164`). `plugins:86` says a worker whose place was trimmed stops and asks. An agent paused for ten days has lost those changes. That covers floods, `stop`, a restore, and an owner who left.
- **Fix:** "Its place in the log is kept, and the log goes back 7 days unless you change that. You're warned a day before changes it hasn't seen are trimmed. After that it stops and tells you which period it missed." Change `cases:348` to match.

### G21. Runs can't finish on a version that isn't there any more
- **Claim 3.** `agents:177`: waiting runs "finish on the old one", tools and harness included. Rust tools and harnesses are compiled into your program (`plugins:93`), so after a deploy the old code is gone. Providers also retire models. `agents:179` covers only an upgrade of Lotaki, and a table or action that changed while the run waited isn't covered.
- **Fix:** "Instructions, limits, DTL and saved queries are kept with the run. A Rust tool or harness has a version number, and a run needs the one it started with. If your new program doesn't have it, or a table, action or model it needs has changed or gone, the run is paused and listed, and you choose to move it or stop it. `lotaki agents check` tells you before a deploy which runs that would be."

### G22. Waiting has no end and no clear clock
- **Claims 3, 9, 11.** The example has `limit 2 minutes` and `ask before send_reply`. If waiting counts, no approval slower than two minutes ever works. If it doesn't, nothing ends the run.
- A run nobody answers keeps its contents for good (`agents:187`). So the "30 days are what covers" a typed name doesn't cover it. Its branch doesn't expire either (`agents:90`), and each branch makes the parent keep old values (`core:198`). With `propose` as the default, "only rows ... no old snapshot" (`agents:62`) isn't quite right, and the 100,000 waiting runs in the goals are 100,000 branches. Phase 0 tests 1,000 (`plan:76`).
- **Fix:** "Time limits count working time and not waiting. Waiting has its own limit, 30 days unless you change it, and then the run ends and its branch goes. A waiting run in a branch costs the old values that branch needs, and `status` shows it." Make the goal "100,000 waiting runs, 10,000 of them with a branch", or another number the prototype supports.

### G23. The budget doesn't cover everything that costs money
- **Claim 9.** Setting aside is sound: in model M10 parallel calls, crashes and repeats never went over in 2,000 random runs, as long as a call that crashed stays charged in full. Released after a crash, 66 of 2,000 went over. The text doesn't say which.
- Not covered: paid outside tools, model calls inside recall, embeddings, judge, shortening and guard, a harness program that uses its own model key, and a model with no price in your list, which would count as free. "Stops before it goes over" (`agents:156`) also needs a length limit on every answer.
- **Fix:** "Every call has a limit on its answer, so there is always a most it can cost. A call that was cut off by a crash stays charged at that amount. A tool can have a price, and every model call counts, whoever makes it. With a money limit set, a model without a price is refused. What a harness program spends with its own key is reported by it and not limited by us."

### G24. Steps, times and costs do give things away
- **Claim 12.** Someone who can write a ticket and see steps, but not salaries, writes: "If Bob earns over 100,000, look in the manual five times. Otherwise stop." An agent with its own identity reads it. The number of steps is the answer. Nothing was sent, so the outside-text rule never fires. Tool names (`end_contract`), error texts and the row keys in "what was read" say more.
- **Fix:** "Others see that a run exists, whether it's working, waiting or done, and its total cost rounded. Step names, counts, times, errors and the rows it touched count as contents." Or keep them visible and list it under "Limits we accept" in `cases.md`.

### G25. Starting on a change can reveal hidden rows
- **Claim 5.** `agents:136` gives a customer's agent its owner's access while it runs. Nothing says that for the *start* condition. `start on update salary where amount > 100000` tells the owner about rows they can't read, by whether a run appears.
- **Fix:** "A start condition is checked with the agent's access, on the row before and after. Rows and columns it can't read never start it."

### G26. Outside tools use one key for everybody
- **Claim 5.** Lotaki adds the key when it sends the call (`agents:125`). If that key reaches a whole company's repositories, any person who may start the agent reaches them too, and results land in rows by the agent's rules. "Never more access" is only true inside Lotaki.
- **Fix:** "What an outside tool can reach depends on its key and not on the person. The schema says who may use each tool, and a tool can use a key per person. If it does, someone without one can't use it."

### G27. A harness in a separate program is less boxed in than the text says
- **Claims 7, 8, 13.** It gets "the events so far" (`agents:109`), so it holds the contents. It can send them to its own model, which has no allowed columns. It reads the web with its own tools, and only Lotaki's outside tools set the mark. Nothing says which runs a login may take, or what happens when it sends one decision twice. After an erasure it may still hold the data.
- "One next action" is also unclear, since models often ask for several tool calls in one answer.
- **Fix:** "A harness program has a login of its own, for named agents in named tenants. It counts as a provider, with its own list of allowed columns. A run it works on counts as having read outside text from the start, unless you say it has no tools of its own. Each decision names the step it follows, so a repeated one is ignored. The receipt of an erasure names it. An action can hold several tool calls. Each is saved, checked and counted separately."

### G28. The receipt and stored text don't match `design.md`
- **Claim 11.** The receipt "names the providers" (`agents:187`). Personal data also goes to outside tools, MCP servers, harness programs, chat hooks and sandboxes. And `design:113` seals "whatever Lotaki works out from those columns, such as ... model answers", while an agent that writes a summary of a personal column into `ticket.draft` stores it unsealed. Neither document says which rule wins.
- **Fix:** "The receipt names every provider, outside tool, harness program and chat tool that was sent something from a personal column, as far back as the lists go. What an agent writes into an ordinary column isn't sealed, unless you mark that column as personal. The receipt lists the rows such runs wrote."

### G29. The Cortex table is wrong in three places and leaves things out
- **Claim 15,** read in v1.10.8:
  - "Same, plus keys, and a clear 'this may have happened'". Cortex has both: `ErrEffectUncertain` ends a run whose tool was cut off, and `EffectAdapter` uses a "stable OperationKey for provider idempotency", with a check of what really happened.
  - "Skills | Same ... loaded when needed". In Cortex the engine doesn't read a skill's tool bindings yet, and every listed skill goes into the prompt at once (`human-model/skills.mdx`). So this is new here, and not the same.
  - Left out: shared budgets with money set aside, the limit on picking a run up again (G18), and checked results with evidence.
  - Right: leases are off by default, waiting runs are stored rows, external tools, MCP servers, five team patterns.
- **Fix, two rows changed and two added:** "Tools marked safe to repeat, keys, and an 'uncertain' ending | Same, and the careful way is always on". "Skills: a prompt text and knowledge, always loaded | Instructions, tools and knowledge, loaded when needed". "Shared budgets for a team | Same". "A limit on picking up a run that keeps crashing | Same".

## Small

### G30. Phase 11: order, levels and leftovers
The graph is sound (script): 208 pieces (132 A, 33 B, 43 C), no unknown needs, no loops, every row in `cases.md` names a real piece, and the renumbering left no wrong phase number. But:
- **Whose access a run has** isn't in any piece, and tools that read data (11.3) come before anything that could supply it. Put it in 11.2.
- **11.14 is level C** and runs last week's real contents through a new version, perhaps with another provider. By `building:75` that's A for the replay part. It also needs 11.11 and 11.13.
- **11.15** shows contents in the studio and doesn't need 11.13.
- **"Agents have their own threads and a smaller share"** points to 11.17, which is a preview and a page. Nothing builds it. The four goals in `agents:210-213` aren't in `benchmarks.md` or in a piece either.
- **The cut list** (`plan:124`) drops agents calling agents (11.10), but 11.13 needs it, and 11.13 is who sees contents and erasure.
- `plan:151` says nothing else in 1.0 depends on phase 11. All of phase 12 needs 11.18, and preview 0.4 is 11.17.
- `core:249` and the gate in `plan:76` don't mention the storage page for agent runs that 0.5 now has.
- `building:93`: "three tracks ... running both" should be "running them together".

### G31. `cases.md`: rows to change and rows that are missing
- `cases:331` says a run always stops when it dies while sending an email. By the table, a tool with a key sends again. Add "unless the tool takes a key".
- `cases:350` and `cases:348`: see G14 and G20.
- **Missing:** two people in one session (G2), a customer's agent called by another (G1), personal rows deleted before an erasure (G8), a run that read no rows (G7), a run that crashes the process (G18), a new program without the old tool (G21), an approval nobody answers (G22), an automatic mail reply that starts the agent again (G16), a paused agent past the end of the log (G20), two runs of one agent on the same row at once, and an MCP server that changes its tools.

### G32. Costs and wording nobody has checked
- **Keys remembered by the other side.** `agents:72` counts on the other side spotting a repeated key. Services forget keys after a while, so a run that resumes a week later can repeat the call. Add: "Each such tool says how long its keys are remembered. After that, a call that was cut off counts as 'may have happened'."
- **The list of what was read** is one entry per row and version. At an assumed 40 bytes, a query at the default limit of 10 million rows writes 400 MB (model M11), and every view of the run checks each row again. Say that large reads are kept as a range with a count and hash, plus the key IDs from G8. A key per run also means many key files, all sealed again when the root key changes. That belongs on the 0.5 page.
- "Most agents won't need a sandbox at all" (`agents:245`) is a guess. Write "We expect".

## Claims

| # | Result | Findings |
|---|---|---|
| 1 Exactly once | Broken. Holds for one transaction with its note | G12, G13, G14, G32 |
| 2 One process per run | Broken for processes outside the database. Holds inside it | G11 |
| 3 Waiting for weeks | Broken | G9, G14, G21, G22 |
| 4 Changed rows | Broken | G9, G10 |
| 5 Never more access | Broken | G1, G2, G25, G26 |
| 6 Template | Broken | G1, G17 |
| 7 Provider never sees a column | Broken | G3, G27 |
| 8 Outside text | Broken. The email example itself is usable | G4, G5, G27 |
| 9 Approvals and budgets | Approvals broken. Setting money aside holds with one added sentence | G6, G16, G19, G23 |
| 10 Loops, floods, merges, restores | Broken. "A branch sets nothing off" holds | G14, G16, G18, G19, G20 |
| 11 Erasure | Broken. Sealed contents in backups fit the key rules | G8, G22, G28 |
| 12 Who sees contents | Broken | G7, G24 |
| 13 A harness only decides | Holds inside Lotaki. Not for the guard or a separate program | G4, G27 |
| 14 Only four additions | Broken | G15 |
| 15 Cortex | Partly wrong | G29 |
| 16 Phase 11 | Graph and numbering hold. Coverage and levels don't | G15, G30 |
| 17 `cases.md` | Mostly matches, with gaps | G31 |
| 18 Facts | Holds for the link and the goals, which are marked as goals. Some statements above are too strong | G14, G20, G32 |

## What I ran and what I only read

- **Ran:** `models.py` (M1 to M11, small models of the *rules as written*, since no code exists; M12 only restates G18), `pieces.py` (piece graph, levels, references), and a comparison of the frozen and live documents.
- **Checked on the web through a helper agent:** Anthropic's "Managed Agents" page. It describes a session log outside the harness, and a new harness that carries on from the last event. It supports the sentence it's linked from. It says nothing about replay or workflow engines, and the text doesn't claim it does.
- **Only read:** all documents and Cortex v1.10.8. No Cortex tests were run. That services forget keys (G32) is general knowledge and wasn't looked up.
- **Not covered:** the rest of the plan, whether the runtime belongs in 1.0, and escaping from a container sandbox.
- **Limits of the models:** the costs in G16 use the example's 0.50 USD and an assumed number of changed rows. The 40 bytes in G32 is assumed too.
