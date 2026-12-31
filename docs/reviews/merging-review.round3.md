# Tables that merge: review, round 3

Level Deep. Read from `lotaki-docs-round3/` (hash `a085ab65…69f5`, matches). No documents were changed and nothing was committed. Scripts: `lotaki-merging-review.round3-models/`. Run `python3 -I round3.py` and `python3 -I round3b.py` in that folder, next to the unchanged copy of the author's second model.

**Something real is left.** 14 of the 17 findings from round 2 are closed. There are 9 new ones, 4 of them serious. Two of the serious ones are what's left of M24 and M27. One comes from the fix for M38, which I proposed and which wasn't complete.

## For the owner

An edit made offline that's counted twice or lost was a finding in all three rounds: M1 (write keys of 24 hours), M24 (numbers used again) and now M40 (a new device ID). The cause was different each time and the result for the user is the same. By the rule about three rounds, I'd count it as one problem that survived. M40 has a fix that passed my test.

M27 is still there in part, for the second round (M43). No other problem has been there three times. The rules for a plain value against things inside a key had a fault in each round (M4, M38, M42), but a different one each time.

## Serious

**M40. With a new device ID, an edit can still count twice or be lost without a word (before 0.5). What's left of M24.**
merging.md:45 to 48. Three ways, all run:
- a. **Lost.** A phone is restored from its backup. The number it uses next was already used for "+1". The new edit is also "+1". Nothing in it is different, so the server gives the old answer. The counter is 3 and should be 4. If the time counts as a difference, the opposite goes wrong: a device that corrected its times and sends again looks like a copy.
- b. **Twice.** A browser profile with two waiting edits is copied, and the server is restored. Both copies ask, hear that neither edit counted, take new IDs and send both. The counter is 5 and should be 3.
- c. **Twice.** A phone sends an edit under its new ID and stops before it has saved that. It starts again, asks about the old number, hears "no", takes another ID and sends it again. The counter is 3 and should be 2.
- Also, later edits name the items and values of earlier ones by the old ID. Nothing says what happens to those names under a new one.
- **Fix:** every transaction gets a random identity of its own when it's made, and keeps it for good, also under a new device ID. Counting once, "which edit it replaced" and the identity of items go by that. Device, branch and number are only for the order and for noticing gaps. With this, a, b and c came out right.

**M41. A failure that would pass is saved as a final no (before 0.5).**
- merging.md:45: any answer uses the number up, and a resend hears the same. merging.md:86 and cases.md:241: after three slow tries at a busy row, the caller gets an error.
- Steps: a phone comes back with a day of edits. An index is slow for a minute, and the first edit gets that error. It's now refused for good and handed back, with everything that needs it. A full line, a full disk or a stopped lane does the same.
- The answer "your time is ahead" (merging.md:55) would use the number up too, though the device should send that edit again.
- **Fix:** only an answer about the edit itself (accepted, or refused by a rule, access or a conflict) uses the number up and is saved. "Not now", "your time is ahead" and "one is missing" don't, and the device sends again.

**M42. Something you replaced on purpose comes back (before 0.5). New, from the fix for M38.**
- `addr` holds the city Oslo. Bob sees that and replaces it with "unknown". An hour later Ann, who sees "unknown", sets `addr.zip`. The result is the zip **and** Oslo.
- The other way round: `addr` is "unknown", Bob replaces it with a city, Ann deletes the city, and "unknown" is back.
- Cause: "That side then stays as a whole, with everything in it" (merging.md:65) doesn't leave out what somebody saw and replaced.
- Run on the author's model with one person who's always online and nobody else: something they had replaced came back in 1,782 of 3,000 histories.
- After `merge.keep` the old city is forgotten and doesn't come back, so the result also depends on when the clean-up ran.
- **Fix:** setting a plain value also removes everything its author had seen inside, and setting something inside removes the plain value they had seen. Only what nobody saw is decided by the newest side. With that it was 0 of 3,000, and the order of arrival still didn't matter in 600 random histories.

**M43. Taking turns brings back the line that stops (before 1.16). What's left of M27.**
- merging.md:85 takes places in all lines at once, in one order. That works: 0 of 5,000 runs got stuck. merging.md:88 then lets people take turns inside a line, which changes the order in each line by itself.
- Ann is next in A and Bob is next in B, and both need A and B. With turns, 2,338 of 5,000 runs got stuck.
- **Fix:** turns are decided before a transaction gets its places, and never after. For example, one person can hold only a few places at a time and their other edits wait outside. Inside a line, the order never changes, apart from a slow one that gives up all its places at once.

## Medium

**M44. A new ID hides how old the device's copy is (before 0.5).** merging.md:109 treats a device that was away for longer than `merge.keep` in a special way. The server can only know that from the ID. A phone restored from a two-month-old backup, or any device after "take a new ID", looks new. Its edit from day 15 then arrives on day 60, the memory of a deletion on day 20 is gone, and the deleted key is back (run). **Fix:** every batch says up to which position the device had the data when it made the edits, with the sealed token that exists already. The server goes by that and not by the ID.

**M45. Edits waiting for a branch that's gone, and a device used in two tenants (before 10.13).** A phone edits in a branch offline. Meanwhile the branch is merged, dropped, expired or replaced by a newer one when it's brought up to date (agents.md:126). Nothing says what happens to the edits. Letting them into the parent would go around the approval. Separately, merging.md:46 counts for each branch and doesn't mention tenants. One person can work in several, and with one count for both, each tenant sees gaps, as in M23. **Fix:** edits go into the newer branch if it was replaced, and are handed back otherwise. Devices count for each tenant and branch.

**M46. "Neighbouring ones share a marker" can change the order (before 0.5).** merging.md:110. If any two removed neighbours share one, the order changed in 47 of 2,817 random lists. If they share only when nothing but the second one hangs on the first, it was 0 of 2,082. **Fix:** write that condition down. It still covers the usual case, a stretch of deleted letters.

## Small

**M47. What the server must keep about an edit that's gone (before 0.5).**
- a. "If the replaced edit was refused, the one before that counts" (merging.md:52) and "after the nearest one before it" (73) need to know what a refused edit replaced and where it hung. The saved answer isn't said to hold that, and a refused edit isn't in the log either.
- b. A replaced edit that isn't the current one any more may be forgotten, since storage keeps the time and author of each current value (117). A running engine that only knows the current ones, and those a deletion saw, gave another result in 18 of 1,500 histories.
- **Fix:** an edit also carries the counted time of the one it replaced, which the server checks against its clock. The saved answer to a refused edit holds what it replaced and where it hung.

**M48. Three sentences (before 10.1).**
- a. merging.md:66 lets a key you name stand for an item's identity. Two people can each add an item with the same key. Say that they become one item, as with a map.
- b. The server ties a device's ID to a login (47). Erasing a person has to cut that tie, or the IDs lead back to them. Only the author's link is mentioned (111).
- c. Because a deleted item can come back whole (63), its contents are kept for `merge.keep`, also in tables without history. Whoever deletes something should be able to read that here.

## Round 2, one by one

| | Now |
|---|---|
| M23, M25, M26, M28, M29, M30, M31, M32, M33, M34, M35, M36, M37, M39 | Closed. Small leftovers: M23 in M45 (tenants), M30 in M47a, M31 in M46 |
| M24 | **Still there** in part: M40 |
| M27 | **Still there** in part: M43. Several rows, slow callers, refusals at the front and ordinary changes are settled |
| M38 | The case I gave works now. The rule brings back replaced values: M42 |

M25 is closed as I reported it. The saved answer is right, and M41 is about which answers count as one.

## Claims

| Claim | |
|---|---|
| 1 Result per kind | Holds, except for maps with plain values (M42) |
| 2 Newest | Holds, apart from M47 |
| 3 Refusals | Fails in M41 |
| 4 Deleted rows, keys, links | Holds, apart from M42 and M44 |
| 5, 6, 7 Mixed columns, access, agents | Hold |
| 8 Branches, undo, history, erasure | Holds for undo and history. M45, M48b |
| 9 Clean-up | Holds for values, counters and sets. M44, M46 |
| 10 Storage | Holds as a sketch. M47 adds what has to be kept |
| 11, 12 Pieces, cases, fabriq-match | Hold. 232 pieces, no loops or unknown needs, 53 merge rows that all name a real piece |
| 13 Edits in order per device | Fails: M40, M41 |
| 14 "Just after" can't hurt others | Holds |
| 15 Lists and maps as expected | Lists hold, maps fail in M42 |
| 16 The line | Fails: M43 |
| 17 A running result matches | Fails in M42 (before and after a clean-up), M46 and M47b. Otherwise it matched in my test |
| 18 A new device ID | Fails: M40, M44 |
| 19 "Just after" when the edit is gone | Undone: holds. In a branch: holds. Refused and forgotten: only with M47 |

## The author's second model

It gave the same result here: 300 histories, no differences. Beyond the weakness you name yourself, it misses M42 because it only checks that the order doesn't matter, and the wrong result is the same in every order. A check for "what somebody saw and replaced doesn't come back" finds it at once, and piece 10.16 should have it.

## Ran, and only read

- **Ran:** your model, my attacks on it (M42, M44, M47b), small models of my own (M40, M43, M46), the fixes for M40, M42, M43 and M46, and the check of pieces and cases.
- **Only read:** M41, M45, M47a, M48, and everything marked closed, except that M31's order, M33 and the undo in M29 are also covered by your model.
- **Limits:** M43 assumes that turns are taken in each line separately, which is how I read line 88. My running engine for claim 17 forgets times and not whole edits, so it doesn't test a full clean-up. I didn't check whether every browser has a clock that counts sleep (merging.md:54), so 10.17 should.
