# Tables that merge: adversarial review, round 1

Level: Deep. Reviewed: `lotaki-merging-docs-round1` (hash `9d8e9927…d098`, checked before and after) and `lotaki-merging-round1.diff`. Clients, Studio and the 13 open agent problems were left out. References are file and line in the frozen copy, `core` is `storage-core-plan.md`. "fabriq's engine" is the `crdt` package of grove, which fabriq uses for merging.

**Result:** 22 findings. 11 are serious, 9 medium, 2 small. No claim held completely. Most serious ones have to be settled before piece 0.5, because they decide what is stored for each edit. The common cause: the section says what the result is, and not what an edit carries (its identity, its time, what it saw, which life of the row it belongs to).

| | Finding | Serious? | Settle before |
|---|---|---|---|
| M1 | Offline work older than 24 hours is refused, or counted twice | Serious | 0.5 |
| M2 | You change the title you're looking at, and the old one wins | Serious | 0.5 |
| M3 | "Counts as made when it arrived" makes the order of arrival matter | Serious | 0.5 |
| M4 | Lists and maps have no rule for editing, moving twice, or deleting | Serious | 0.5 |
| M5 | Nothing says whether a merging edit raises the row's version | Serious | 0.5 |
| M6 | One row part can't hold it, and the log has no record for it | Serious | 0.5 |
| M7 | The agent rule contradicts `agents.md` and is easy to avoid | Serious | 7.4 |
| M8 | An edit that loses disappears, and its author isn't told | Serious | 0.5 |
| M9 | Deleting: late deletes, keys used again, restored rows | Serious | 0.5 |
| M10 | A right for each column doesn't exist | Serious | 3.4 |
| M11 | Clean-up can bring things back | Serious | 0.5 |
| M12 | `tx.save` can't work out the edits from two copies | Medium | 10.1 |
| M13 | Edits that build on a refused edit | Medium | 10.1 |
| M14 | A busy row still refuses people | Medium | 1.16 |
| M15 | Two answers to what a text column reads as | Medium | 0.5 |
| M16 | What was removed, and who did it, reaches people it shouldn't | Medium | 0.5 |
| M17 | Undo beats an edit made after the run | Medium | 10.1 |
| M18 | "No question is asked" at a merge isn't true | Medium | 7.4 |
| M19 | Switching merging on and off | Medium | 10.1 |
| M20 | Order of pieces, and cases without a real test | Medium | 10.1 |
| M21 | `fabriq-match.md`: what's lost isn't mentioned | Small | 12.3 |
| M22 | "Every device starts again" after one erasure | Small | 10.1 |

## Serious

### M1. Offline work older than 24 hours is refused, or counted twice
- `cases:219` lets Monday's edit arrive on Wednesday, and `cases:29` says edits to merging tables "already survive" days offline in 1.0. `core:196` refuses a write whose key is older than 24 hours as "too old to tell", and 24 hours is the default (`scale.md`, `write_key.keep`). So Monday's +1 or new tag never gets in.
- `design:183` says that after the limit edits are "applied on top or handed back". Applied on top without a known key means a +1 whose answer was lost counts twice.
- **Model C2** (away 1 to 240 hours, 30% of answers lost): refusing old keys loses 64% of the edits, applying on top doubles 27%.
- fabriq's engine accepts edits of any age (`grove/crdt/validation.go`, "Older changes are always accepted"), so this would be a step back.
- **Fix:** "Each merging edit has an identity of its own (device and a counter), kept as long as the memory for merging. For a table with merging columns, write keys live at least that long. An edit older than that is handed back and never applied by itself, except setting a value (M11)."

### M2. You change the title you're looking at, and the old one wins
"Newest" compares two clocks (`design:176`) and ignores that the second person saw the first edit.
- **Steps, one server only:** the server clock is 3 hours ahead and someone saves a title. An operator sets the clock back, as `core:87` allows. The next 179 edits, one a minute, all lose, although each author saw the title they replaced (V3b).
- **With devices:** if clocks are within 2 seconds, 0.3% of such changes lose. Within 30 seconds it's 15%, and within 2 minutes 29% (V3, second edit about 20 seconds after the first).
- fabriq's engine has a clock meant for this: after seeing an edit, the next one is always later (`grove/crdt/clock.go`, `Update`).
- **Fix:** "An edit counts as made at its own time, or just after the edit it replaced, whichever is later." The edit has to carry the time of the value it saw.

### M3. "Counts as made when it arrived" makes the order of arrival matter
`cases:218` promises the same result for any order. Setting the time at arrival breaks that.
- **Steps:** a device is 3 minutes ahead and makes e1, then e2. e1's connection drops. e2 arrives and gets that moment, then e1 is sent again and gets a later one. e1 wins, the author's older edit (V2). In random histories with clocks up to 4 minutes ahead, 1,510 of 20,000 end differently depending on arrival. With exact clocks and a rule for ties it's 0.
- **Ties:** no document says who wins at the same time. Without a rule, 40 of 20,000 histories differ, and edits set to the same arrival time tie often.
- **A fast clock can still win for hours.** A phone 3 hours ahead edits offline at 9:00, stamped 12:00. A colleague edits at 11:00. The phone syncs at 14:00, when 12:00 is in the past, so nothing corrects it and the 9:00 edit wins (V4).
- **Two rules:** `design:176` counts an edit that's ahead as made on arrival, without a limit. `cases:220` and `core:197` refuse it above 5 minutes. A phone that's a day ahead when it goes offline then has all its work refused when it reconnects.
- **Fix:** "The device measures time since its last contact with a clock that can't be set. When it reconnects, it moves the times of all waiting edits by the same amount, so their order stays. Times never go past arrival, and one device's edits keep their order. Ties go to the higher edit identity. An edit's identity never contains its corrected time." The time must also stay out of the request hash, or `core` refuses the resend as "a different request".

### M4. Lists and maps have no rule for editing, moving twice, or deleting
The table in `design:157` covers inserting and moving in a list, and "each key" of a map. These cases are open, and they're the common ones for `blocks: List<Block>` in `dx.md`:

| Case | What fabriq's engine does (run) |
|---|---|
| Two people move the same item | It's in the list twice: `a b c` becomes `c a c b` |
| One deletes an item, another moves it | The delete is lost, even if it's newer |
| Two people edit the same block | There's no way to edit an item, only delete and insert, so both versions stay |
| One deletes `addr`, another sets `addr.city` | `{}` or `{city}`, depending on which arrives first |
| One sets `a` to 5, another sets `a.b` | The same stored state gave `{"a":5}` 45 times and `{"a":{"b":1}}` 355 times out of 400 reads |

- The rule for sets in `design:161` can be read in two ways as well. Ann adds x, Bob adds x too, and Carl, who saw only Ann's, removes it. "Had seen that it was there" says x goes, `cases:214` says it stays.
- **Fix:** write a rule for each. A proposal: "An item keeps its identity when it's moved or edited. Of two moves the newest wins, so it's never in the list twice. Its fields merge like a map. Deleting an item or a key removes what the person had seen, and an edit inside it that they hadn't seen brings it back. If one person sets a key to a plain value and another sets something inside it, the newest wins as a whole. A set remembers each adding separately."

### M5. Nothing says whether a merging edit raises the row's version
The result sits in part 0 (`core:273`). Part 0 is "what people write", and changing it changes the version (`core:132`). Only `add`, `max` and similar are excepted (`core:56`).
- **If it raises the version:** Bob opens the page to change `owner`. Ann types a new title. Bob's save is refused, so one merging column makes every ordinary column in the row worse, and `dx:132` isn't true.
- **If it doesn't:** code that reads the title and decides something on it has to notice the change in another way.
- **Fix:** "A merging edit doesn't raise the version. A transaction that used the value of a merging column to decide something is still checked against it, like a counter."

### M6. One row part can't hold it, and the log has no record for it
`core:273` puts who wrote what, and what was removed, "in a row part of its own".
- **Size:** `core:247` refuses a row over 4 MB. The least that names one removed item is about 20 bytes, so 200,000 removed items reach that. `cases:228` has a million: 20 MB, rewritten and logged with every added tag (Z1).
- **Old versions:** with a branch or history, that whole part goes to `past` again and again.
- **Row parts** other than 0 are described as "what Lotaki works out" (`core:132`). This one can't be worked out again.
- **The log:** `core:149-163` has no kind of record for a merging edit. A losing edit, a remembered removal and a clean-up change no column, so nothing is logged. The second store built from the log then merges the next late edit differently, and that's the test the whole list stands on.
- **Types:** `core:145` has no set, map, list of structures or formatted text.
- **Fix:** "Only the time and author of each value sit in the row part. Each added or removed item is a small entry of its own, like the edits of a document. The log has a record for a merging edit (identity, time, what it saw), also when it loses, and one for a clean-up." Add the types to piece 1.8 or say they come in phase 10.

### M7. The agent rule contradicts `agents.md` and is easy to avoid
- **Adding:** `design:179` lets an agent's additions merge. `agents.md:114-120` refuses a write if the columns it writes, or what it read of that row, have changed. An agent that read the tags and adds one is refused when anyone else adds a tag. That page wasn't changed.
- **Branches:** `design:180` and `cases:226` ask nothing. For an agent's branch the same three things decide whether it can be merged (`agents.md:122`), so a changed title in the parent stops it and asks the person again.
- **Avoiding it (AG):** an agent that isn't allowed to set can remove what it saw and add its own. Tags: remove `a` and `b`, add `z`. Counter: add -7 to a value it read as 7. Text: delete everything and insert. List: delete and insert. None of these is a "set", so nothing is refused.
- **Fix:** in both documents: "For an agent, only adding is free: adding to a counter, a set, a list or a text. Setting a value or a key, and removing, moving or replacing something, is refused if that value or item has changed since the agent read it. A tool can still name the whole column in `relies on`." A counter that must not be reset this way needs a bound or `relies on`.

### M8. An edit that loses disappears, and its author isn't told
- `design:155` says "Lotaki keeps both". For a value it keeps one. `cases:213` says the other is "in the history if you keep it".
- **History can't hold a late one.** History is the values that were replaced (`core`, old values). Monday's title arriving on Wednesday was never the row's value, so nothing was replaced and it's nowhere.
- The person gets "saved", and their text is gone. fabriq keeps every edit in its raw log if you archive it, so "Same as other history" (`fabriq-match`, Document history) is less for these tables.
- **Fix:** "An edit that loses is saved in the row's history when history is on. Its author is told that a newer one won, and gets their own value back. They see the winning one only if they may read it."

### M9. Deleting: late deletes, keys used again, restored rows
- **A late delete.** Monday's delete arrives on Wednesday. Five people edited the row on Tuesday and were told it was saved. "Deleting wins" (`design:177`), so all five edits go, and only edits that arrive later are handed back. In fabriq's engine a delete wins only if it's newer than every edit.
- **A key used again.** Rows have keys like (room, day). An offline edit for "Dentist" arrives after that row was deleted and the key given to "Job interview". Ordinary saves are safe, because versions are never used twice (`cases:41`). A merging edit has no version check, so the new row becomes "Dentist, bring X-rays" (D2).
- **Restored by undo.** Nothing says the memory for merging comes back with the row. Without it, an offline removal finds nothing to remove, and text edits point at letters nobody knows.
- **Made twice.** Two people create the row (Ann, Monday) offline. Nothing says whether they merge or the second is refused.
- **Fix:** "A delete is refused if the row changed since the person saw it, merging columns included, unless they ask for it. Every edit names the life of the row it was made for, and an edit for an earlier life is handed back. A deleted row keeps its memory for as long as it can be brought back. Creating a row that exists is refused, unless the table says that both merge."

### M10. A right for each column doesn't exist
`cases:224` ("may edit the tags and not the title") and `design:178` rely on it. The rules in `design.md` are for reading, inserting, updating and deleting a row, and a rule can hide a column (`design:211`). None says "may change this column". The last check of the agent design noted the same gap (G89).
- **One transaction or each column?** Ann saves tags and title, and may only change the tags now. "Checked for each column" keeps the tags. "One transaction, so both or neither" (`cases:217`) refuses both.
- **Fix:** add `allow update of tags when ...` to the rules, in 0.7 and 3.4. And: "A transaction is accepted or refused as a whole. The answer names the column, and the client may send the rest again as a new one."

### M11. Clean-up can bring things back
`design:183` keeps the memory "for as long as you say", and doesn't say counted from when or what else has to wait.
- **Counted from the edit.** A removal made on Monday that arrives on Thursday is forgotten early. In G1, 425 of 20,000 cases have a device that was away for less than the limit and still points at something forgotten. Counted from arrival it's 0.
- **Branches.** The parent deletes key `k` at 5. A branch had set it at 3. If the memory is cleaned before the branch is merged, `k` comes back. With the memory it stays gone (M2 in the script). Agents' branches wait 30 days for an approval.
- **Undo** reaches back as far as the log. If the memory is shorter, it can't tell the run's items from yours.
- **"Applied on top or handed back"** has no rule for which. A list edit after a forgotten item has no place.
- **Fix:** "Time counts from arrival, by the server's clock. The memory is kept at least as long as the log, and as long as a branch, a snapshot or a kept past needs it. An edit from a device that was away longer is handed back, except setting a value, which is compared as usual." The time of a deleted map key has to stay as long as an older edit is still accepted.

## Medium

### M12. `tx.save` can't work out the edits from two copies
`dx:153` compares the page with what you loaded. That's enough for a value, and not for the rest:
- **Set:** a removal has to name what you had seen, and that sits in a part "a query that doesn't need it never reads" (`core:273`).
- **List:** in `[a, a]` with one removed, which one? A move looks like a delete and an insert, and a changed block looks like that too.
- **Counter:** `dx` sends the difference. `core:56` says a `put` that sets a counter is compared, so it can be refused. One of them has to go.
- **Whole values** aren't covered: `tx.overwrite`, `set tags = [...]` in DQL, `import`, and an action.
- **`#[table(merge)]`** turns a plain `i64` such as stock into "newest wins". Two people each take one, and one is lost without an error.
- **Fix:** "A loaded row carries hidden identities for its items, so `save` sends exact edits. A list whose items have no identity needs `insert`, `move` and `remove`. Writing a whole value means: remove what I saw, add what I give. `#[table(merge)]` leaves numbers out until you say `count` or newest."

### M13. Edits that build on a refused edit
- A device inserts block X, then Y after X, then changes X. X is refused, because the list may hold 10. Nothing says what happens to Y or to the change.
- **Order:** start at 0 with a bound of 0. One person does +5 and then -5. If -5 arrives first it's refused, and the result is 5 where it should be 0. In random sets of edits, 7,207 of 20,000 give more than one result (C1). `cases:218` promises the same result for any order.
- **Text in a mixed transaction:** a text that breaks a check is kept and flagged, anything else is refused (`design:175`). For one transaction with text, an ordinary column and an invoice, nothing says which applies, or who clears the flag.
- **Fix:** "One device's edits are applied in the order they were made. If one is refused, later ones that touch the same item are handed back with it. The same result for any order holds for edits that no rule refuses. In a transaction with other changes, text that breaks a rule is refused like the rest."

### M14. A busy row still refuses people
Callers prepare index entries, checks and hooks on their own threads (`core`, the commit thread). Only plain `add` on an ordinary index is finished by the commit thread. "Anything more ... turns `add` into an ordinary change that can clash", and after 10 attempts it's a conflict. A merging column has all of that: checks, access rules, search, computed columns.
- **Model H1** (one winner per round on one row): 20 people at once leave 10 refused, 50 leave 40. `dx:132` says "without anyone being refused".
- **Fix:** decide in 1.16, not in phase 10: "Merging edits for one row wait in a line of their own and are prepared one after the other on a caller's thread, against the result of the one before. They don't count towards the 10 attempts." Measure it in 10.18.

### M15. Two answers to what a text column reads as
`design:169` says the result is saved in the same transaction, and only search lags. `core:273` says text works like a shared document, whose readable version is folded afterwards and can be a second old (`design:64`, `cases`, shared documents). Checks, `where`, computed columns, embeddings and `tx.get` aren't search. A query that reads title and body then sees two moments, against rule 2.
- **Fix:** "Reading a row folds the text up to that moment. Only the search index uses the last readable version." And say which version checks and access rules look at while a row is flagged.

### M16. What was removed, and who did it, reaches people it shouldn't
- To merge offline, a device needs the memory: removed items and who wrote what. A tag "layoffs" removed before Eve got access is then on Eve's device. History is off, so nobody meant to show it.
- "Who wrote what" is a person in every row they touched. `core:153` uses an actor record, so an erasure can unlink them. For merging columns nothing says so.
- "Deleted" and "not found" are different answers. For a deleted row that you couldn't read, the first gives away that it existed.
- **Fix:** "A device gets identities of removed items and never their contents or authors. Authors are kept as a link to the actor record. A handed back edit says 'not found' if the person couldn't read the last version."

### M17. Undo beats an edit made after the run
An agent sets the title at 2. Ann changes it offline at 3. The run is undone at 4. Ann's edit arrives at 5. If undo is a new edit, it's newer than Ann's, and the title goes back to what it was before the run (U1).
- **Fix:** "Undo takes the run's edit out and gives the value back with its old time." Then Ann's wins.

### M18. "No question is asked" at a merge isn't true
A branch takes 4 from stock, the parent takes 3, and there were 5. Each is fine and the result is -2. `design:93` runs every rule again, so the merge has to stop. `design:180` and `cases:226` say there's no question, and an edit in a branch has no device to be handed back to. A unique code, a list limit and a deleted link give the same.
- When a branch is brought up to date, its edits are replayed. If they get new identities, a branch in a branch counts +4 twice.
- **Fix:** "No question for two edits to the same column. If the result breaks a rule, the row is listed like any other clash. Edits keep their identity when they're replayed."

### M19. Switching merging on and off
- **On:** the current value "counts as the first edit", but not made when. A device that was offline sends an ordinary save for a column that now merges. An app built before the switch does the same for weeks, and old and new apps are meant to work together (`cases`, changing the schema).
- **Off:** it "drops the rest". Waiting offline edits, open branches and undo still need it.
- **Off and on again, or from newest to `count`:** old edits meet a new memory.
- **Fix:** "The first edit has the time of the switch and nothing is rewritten. Each switch gets a number, and edits carry it. Edits from an earlier one are handled as ordinary saves or handed back. Switching off is a schema change in two steps, and the memory goes once no branch and no accepted edit can need it."

### M20. Order of pieces, and cases without a real test
Script: 217 pieces, no unknown needs, no loops, every row names a real piece.
- **10.16 tests what 10.17 builds.** "Newest" and edits that arrive late are cases of 10.16, but which one is newest is built in 10.17. Move time, identity and ties to 10.16.
- **10.6** builds clean-up and devices that were away too long. It doesn't need 10.17, which hands edits back. **10.12** builds the clients for that and doesn't need 10.6.
- **`cases:225`**, the agent that sets a title, names 10.16. For agents Lotaki runs, that check is 11.3, which doesn't need 10.16 and may be built before it. **11.16** adds documents and files as tools and leaves out merging tables. Name them in 11.16 and let the row point there as well.
- **The shared text cases** in 10.16 are in grove (`crdt/testdata/text_golden.json`) and not in fabriq. There are four. One expects `aYXb`, because the later edit goes first, and all hold grove's own stored state. 10.2 uses "an existing library", which has its own order. Use them for the readable text where nobody typed at the same place, or accept building the text engine.
- **An existing library also has its own idea of newest.** From memory and not checked: Yrs, Loro and Automerge decide by counters and not by time, so keys of a map would follow another rule than values.
- **No row for:** undo, erasure, restore, a delete that arrives late, a key used again, moving or editing the same item, deleting a key with something inside, switching back, a branch older than the memory, a device away for longer than the memory (only documents have one), and an ordinary save while someone edits a merging column.

## Small

### M21. `fabriq-match.md`: what's lost isn't mentioned
The three new rows are true of fabriq: ordinary commands are refused (`core/command/validate.go:38`), 30 seconds is the documentation's example, and a flagged document is skipped until somebody steps in. I found no code that clears the flag. Missing:
- **One event per quiet period.** fabriq turns a burst of edits into exactly one event. In Lotaki each edit is a change, so a reactor or agent on "page changed" starts for each one. That's a loss next to a "Better". Offer "after it's been quiet for 30 seconds" as a start condition.
- **Every raw edit can be kept and read back** (`ReadHistory`). See M8.
- **A document exists from its first edit,** so two made offline with one ID merge. See M9.
- **grove itself** already merges single columns next to ordinary ones (`crdt:lww` tags), and syncs two databases. The row "Better" compares with fabriq only, and the second is 2.0. Say both.
- The row "Merging edits: values, counters, sets, lists..." still names 10.2. It's 10.16 now.

### M22. "Every device starts again" after one erasure
`design:183` restarts every device after an erasure. In a tenant with 10,000 customers, erasing one hands back or replays everybody's waiting edits. The receipt also can't know about edits that wait on an offline device, and those may hold the erased person's data.
- **Fix:** "Only rows with something sealed by that key start again. The receipt says how many devices haven't been back since."

## What held

- **Claim 1, in part.** With an identity for each edit, exact removals and a rule for ties, values, counters and sets gave one result in 3,000 random histories each, with edits late, twice and shuffled. Lists did too, without deletes. As written, the claim fails (M3, M4).
- **Claim 3, in part.** Clients don't end in different states because of a refusal, as long as only the server merges and refused edits never reach others. The silent loss is real (M8, M9).
- **Claim 8, in part.** Reading the past by LSN is right for late edits: Monday's edit shows from Wednesday. A waiting edit to an erased person's own column is refused, because lanes refuse the key first, and the rest of the row stays editable.
- **Claim 2, in part.** Nobody can move an edit into the future past its arrival. Backdating only makes it lose.
- **Claim 5, in part.** One transaction over merging, ordinary and other rows fits the commit thread.
- **Claim 12, in part.** What the new rows say about fabriq is true.
- Claims 4, 6, 7, 9, 10 and 11 fail as written.

## What I ran and what I only read

- **Ran:** `models.py` (V, C, G, H, M, U, Z above), `pieces.py`, and three Go programs on grove v1.10.3, the version fabriq uses. All are in `lotaki-merging-review.round1-models/`. Each took a few seconds.
- **Only read:** M5, M7 (the contradiction), M8, M10, M12, M15, M16, M18 to M22, and all of fabriq. No fabriq tests were run.
- **Limits:** there's no Lotaki code, so the models test the text. The shares in M1 and M2 depend on the assumed times away and clock errors, and show that it happens, not how often. H1 assumes callers prepare the merge, which the text doesn't say. S1, B1, A1 and D1 in the script only write a reading out, they don't test one.

## Outside this review: three defects in grove

Found while comparing. Nothing was changed.
1. **A delete that arrives before its insert moves later items.** Insert a, b, c, then delete b: `a c`. With the delete of b arriving before b: `c a`. The placeholder has no parent, and the real one is never taken over (`apply.go` `listOpState`, `list.go` `MergeList`). It caused 657 of 3,000 random list histories to differ, and none without deletes.
2. **A map with a value at `a` and one at `a.b` reads differently from one read to the next** (`document.go` `Resolve`, order of a Go map).
3. **Deleting a map key gives another result if an older edit inside it arrives later** (`apply.go` `applyDocumentChange` leaves nothing behind).
