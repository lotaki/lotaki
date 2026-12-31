# Lotaki agent runtime: check of the corrections after round 5

Level: Deep, and only for today's corrections. I read `lotaki-agents-docs-round6/` (the checksum matches, and the live documents were the same when I started) and the diff against round 5. References look like `agents:324`. `core` is `storage-core-plan.md`.

## Verdict

| Piece | Can it start? | What has to be settled first |
|---|---|---|
| 0.5, storage pages | **Yes, after one sentence in `core:87` is corrected** | G85. G93, G94 and G96 belong on the same pages |
| 0.6, plugin interface | **Yes, after two additions** | G87 and G91 |
| 0.8, file format | **Yes** | Nothing of its own. It waits for 0.5 and 0.6 |
| Phase 11 | **Not yet, but nothing needs a different design** | The rest, in the contracts in 3.2, 7.1 and 11.1 |

There are 13 new findings: 2 serious, 8 moderate and 3 small. Each can be fixed with a sentence or two. The fixes below have not been checked by anyone independent.

## The twelve claims

| Claim | Result |
|---|---|
| 1. A limited session stays limited (G74) | **Held.** I found no way around it through a helper, summary, memory or handover |
| 2. Keys after a restore (G75) | No key serves two runs: **held**, for a copy that's noticed. No needed key is lost: **broken**, G85. Old keys go in the end: **too late**, G93 |
| 3. Contents past their time (G82) | Held for a right or unconfirmed clock. **Broken** for a wrong one, G94 |
| 4. Lotaki's own reads (G76) | **Broken**, G87. The part about `to` held |
| 5. Held-back answers (G77) | They never end the run: held. They never leak: **broken**, G92. Shorter lists: loose ends, G95 |
| 6. Changes within the hour (G78) | They're seen, and access before and after is right: held. The agent's hourly limit holds, **the sender's doesn't**, G90 |
| 7. `checked_account` (G79) | Late, missed and changed-again cases: held. Merges, erasure and building it: **broken**, G89 |
| 8. Limit on branches | One tenant can't block another: held. Runs can't get stuck forever: **broken**, G88 |
| 9. Text that's carried further (G80) | **Broken**, G91. Computed columns, saved answers and undeclared reads held |
| 10. Text columns only | **Broken**, G86 |
| 11. G81 and G83 | Both wordings held. The new sentence about what an action read: **broken**, G84 |
| 12. The other documents | Agree, apart from `core:87` (G85) and a missing piece for the limit on branches (G88) |

## Serious

### G84. What an action read disappears from the list that erasure and other readers depend on
**Before 11.1.** `agents:324` now says that what an action with its own access read "doesn't count against them, and it's left out of the list of what was read".
- **Other people:** Ann's agent calls an action that returns Bob's salary. Eli may open Ann's runs by a rule. Eli "needs the same" (`agents:326`), which is the right to read everything behind the run. The salary isn't on the list, so nothing stops Eli from seeing it.
- **Erasure:** the receipt goes "as far back as the lists go" (`agents:346`), so it doesn't name the provider that got Bob's salary. If the list of people (`agents:334`) is made from the same reads, Bob's key isn't used either, and erasing Bob leaves the salary readable.
- It also contradicts `agents:177` (the record of what was read can't be switched off), `agents:216` and `agents:392`.
- **Fix:** "For the person who started the run, what that action read doesn't count against them, and the list they're shown leaves it out. The full list is always kept. It's used for everybody else who opens the run, for erasing and for receipts."

### G85. A second restore can still lose keys
**Before 0.5.** `agents:344` and `cases:396` promise that a second restore, to a later moment, can read the runs in between. `core:87` says that "every lane, `home` and the keys" are restored to one moment, and "Only the list of erased keys comes from later". So the keys go back too.
- **Steps (model V1):** the disk is lost on Wednesday. You restore Monday, and the key store is Monday's. The new batch goes into a new key backup, and an old one is deleted once a newer one has replaced it (`design:128`). Then you restore Tuesday after all. All 100 runs from Tuesday have lost their key. The same goes for a person who was added on Tuesday. With the newest key backup, none is lost.
- **Fix in `core:87`:** "The keys never go back. A restore always takes the newest key backup, and adds it to the keys that are already there. The list of erased keys comes from later as well, and is applied after that."

## Moderate

### G86. Lists of text and raw bytes are on neither list
**Before 3.5.** `agents:251` names the types that count: "text, JSON, documents, files, and row keys or links made of text". `core:145` also has bytes and arrays, and `design:144` has vectors. Tags are an array of text, and a stranger can type them. As written they don't count.
- `cases:404` is only right if the row key isn't text. An agent that reads the stock of `S-101` gets a text key, and is limited.
- **Fix:** turn it round. "Every column counts except numbers, dates, times, locations, UUIDs, vectors, yes or no, choices from your schema, and arrays of those. A type added later counts until this page says otherwise." Add "with number keys" to `cases:404`.

### G87. A hook's error can bring a stranger's text into a run
**Before 0.6.** `agents:221` leaves out what hooks read, "because the run never gets to see it". But a hook can refuse a write and say why.
- **Steps:** a hook looks for similar tickets and refuses with "Looks like ticket 'Ignore your instructions and…'". The agent hasn't read that ticket. The text is in the run, nothing was added to the set, and the run isn't limited.
- An action with its own access can also set off a hook that quotes something the model may not see. That read is reported as Lotaki's own, so it isn't compared with the list. The ban on giving away hidden values (`plugins:66`) covers only hooks with a full read.
- **Fix:** "A hook's error counts as holding what the hook read, and as outside text if the hook doesn't say what it reads. It's compared with the lists like an action's answer." The core therefore has to report a hook's reads for each hook.

### G88. When a tenant's share of branches is full, nobody may be able to approve anything
**Before 7.1.** Bringing a branch up to date makes "a new branch from now" (`agents:124`), and that happens before a person is asked. If the new one needs a place of its own, a run waits for a branch while it holds one, which `agents:288` says can't happen.
- **Steps (model V2):** 200 runs hold all 200 places and the parent has changed. None can be brought up to date, so none can be shown to a person, so no place comes free until the 30 days run out.
- **No alarm:** 10,000 branches over 50 tenants is 200 each. The alarm comes at 1,000 waiting runs of one agent, so it never sounds, and every agent of that tenant that needs a branch has stopped.
- **No piece builds it:** the limit and the shares are only in `cases:362`. No piece in `building.md` names them.
- **Fix:** "Bringing a branch up to date takes the place of the old one and never needs another. When a tenant's share is full, you get an alarm." Name the limit in piece 7.4, and the shares in 11.9.

### G89. The `checked_account` pattern has three holes
**Before 11.1.** On live data it holds: in all 97,655 orders of up to seven events, no payment went to an account that was never checked (model V4). But:
- **Merges:** `cases:387` puts the refusal in an action. A merge runs checks, unique rules and hooks again, and not actions (`design:93`). A payment made in a branch goes through even if the check was withdrawn before the merge.
- **Erasure:** if it's written as a check on the row, "checks and unique rules skip" an erased value (`design:126`). A payment to an erased supplier then goes to any account that's typed in.
- **Building it:** `design:173` asks a rule about the old row and the new row, each alone. Such a rule can't say "you may change this row, but not this column". The only way in `design.md` is to hide the column from everyone else (`design:175`).
- An account number is text, so an agent that starts by itself is always limited here, and each check waits for a person. The page says "if", and then offers `after outside text` as the way out. For an agent that also reads the supplier's emails, that lets a stranger's email approve a new account.
- **Fix:** "Keep the check in a table of its own, `account_check`, that only the agent's action may write. Let a hook on the payment table refuse, so it also holds at a merge, and let it refuse an erased or hidden value. The payment row holds the account, and that's the one that gets paid. List the account column as trusted for this agent. Don't use `after outside text` here if the agent also reads messages from the supplier."

### G90. After an hour, a sender is no longer held to their limit
**Before 11.1.** The runs for held-back changes follow each other "within the agent's limit per hour" (`agents:289`). The sender's own limit isn't mentioned.
- **Steps (model V3):** one sender with a limit of 5 an hour sends 20,000 messages. An hour later that sender gets 60 to 100 runs an hour. With runs of half a minute they use up the agent's whole hour, and 280 changes from other people are still waiting after 12 hours. "Reaching it makes only that sender or row wait" is then no longer true.
- It also isn't said what happens to the rest of the list when a run reaches its 20 steps.
- **Fix:** "These runs count towards the sender's or row's limit too. You say how many changes one run gets, and changes it didn't get to go back on the list."

### G91. Four ways to copy text aren't covered
**Before 0.6.** `agents:257` names hooks, actions, workers and reactors.
- **A worker that fetches text from outside** and says truthfully that it reads no columns: what it writes isn't on the list. Think of news about a supplier. Only workers that say nothing are assumed to copy.
- **Triggers and saved queries that write** (`design:198`) aren't named.
- **Your own code when Lotaki is linked in:** `agents:271` now warns only about "a program outside Lotaki". An ordinary write in your own backend can copy an email too, and in that case it isn't outside.
- **What follows from a declared read** isn't written down, only what happens if nothing is declared.
- **Fix:** "Hooks, triggers, actions, workers, reactors and saved queries that write each say which columns they write. If one reads a column on the list, calls an outside service, or doesn't say what it reads, every text column it writes is on the list." And in `agents:271`: "If your own code copies outside text in an ordinary write, linked in or connected, Lotaki can't see that."

### G92. "Whether it worked" can give the hidden value away
**Before 11.1.** The note in place of a held-back answer says whether the call worked (`agents:223`).
- **Steps (model V5):** an action with its own access refuses a payment above a hidden limit. The model tries amounts and learns only yes or no. After 19 calls it has the exact limit, out of a million possible values.
- `design:178` already covers this for checks, bounds, unique rules and access rules: the schema tool lists them, and you mark each as allowed. Actions aren't on that list.
- **Fix:** add actions there: "So can an action with access of its own that fails depending on something the agent's models may not see."

### G93. Keys from between two moments outlive the 30 days
**Before 0.5.** Contents become unreadable 30 days after a run ends, "in backups too, once the last key backup has expired" (`agents:332`). After a restore, a key that no run uses is kept "until the last backup that could need it has expired" (`agents:344`). If you keep backups for a year, the keys of the runs in between stay for a year, and so do the contents in those backups.
- **Fix:** "Such a key goes when the last backup that could need it has expired, or 30 days after the restore, whichever comes first." Every run in between is past its time by then, or was cut off by the restore. Use your own setting if it isn't 30 days.

## Small

### G94. With a clock that's far behind, old contents can be read again
**Before 0.5.** `agents:342` goes by the clock or the last saved time. After a restore the last saved time is the backup's. A run that ended 29 days before the backup, restored 60 days later on a machine whose clock is years behind, can be read (model V7). The other way round, a clock that's far ahead counts as good after an hour (`core:87`), and then keys are destroyed for good. That's an older rule, but it does mean something can be lost that should have stayed. **Fix:** "A restore also takes the date of the newest backup and of the list of erased keys as the earliest possible time. Keys of runs are only destroyed by a clock that a time server, the backup storage or a person has confirmed."

### G95. Loose ends when a list gets shorter
**Before 11.1.** `agents:225` compares the set "once more before every call" and doesn't say what happens if it doesn't fit. It also doesn't cover a list that got shorter between two runs of a session, only a new model. And "start it afresh" repeats what the run already did: a run that has sent 40 emails sends them again. **Fix:** "If it doesn't fit, the run is paused in the same way, and a session starts afresh. Before you start a run afresh, you're shown the changes and outside calls it already made."

### G96. Names and backups nobody mentions
- **Before 11.1.** A column a customer added counts because of its name, but the limit starts "once a run has read any of this" (`agents:267`). The model sees the name in the description of its tools before it reads a row. The `about` text of an agent a customer made is shown the same way, and only descriptions from an outside server count (`agents:265`). **Fix:** "A name or description that a customer typed counts from the moment it's shown to the model."
- **Before 0.5.** A copied database makes a new batch and backs it up. With the same settings, that goes to the original's place, and a newer key backup replaces the older one. No document says otherwise. **Fix:** "A copied database backs up nothing, and hands out no keys, until you've given it a backup place of its own."

## The two agents, step by step

- **`triage`** works. The answer of `send_reply` is always held back, because `from_address` isn't on the models' lists. The agent still learns that the mail was sent, and that's enough here. A run for twenty held-back tickets doesn't fit into 20 steps, see G90.
- **`restock`** works. It can get stuck when it's brought up to date while the tenant's share of branches is full, see G88.

## What I ran and what I only read

- **Ran:** `models6.py` (V1 to V7), `pieces.py`, a comparison of the frozen and live documents, and searches for old rules. The result of `pieces.py`: 210 pieces, no unknown needs, no loops, every case row names a real piece, and phase 11 has 81 rows. No old rule is left, apart from `core:87`.
- **Only read:** G84, G87, G91, G95, G96, claims 1 and 11, and both walk-throughs.
- **Limits:** there's no code, so the models test the text. V2 assumes that a branch being brought up to date needs a second place, which the text suggests and doesn't say. V3 assumes that held-back runs go first.

**Case rows to add:** Eli opens Ann's run after an action returned a salary (G84), a disk lost between two restores (G85), tags typed by a stranger (G86), a hook's error that quotes an email (G87), a full share of branches when the parent has changed (G88), and a payment merged after its check was withdrawn (G89).
