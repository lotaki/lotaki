# Tables that merge: review, round 2

Level Deep. Read from `lotaki-docs-round2/` (hash `95056951…4ccf`, matches). No documents were changed and nothing was committed. Scripts: `lotaki-merging-review.round2-models/` (`round2.py`, `more.py`, next to an unchanged copy of the author's model). Run them in that folder with `python3 -I round2.py`.

**Something real is left.** The rewrite is much better, and 13 of the 22 findings from round 1 are closed. There are 17 new ones, 5 of them serious. Most of those come from two of the fixes: numbering each device's edits, and the line for a busy row.

## Serious

**M23. Edits made in a branch are lost or block the device (before 0.5).**
- merging.md:34 counts by device number and place in the row of numbers. merging.md:80 lets edits in a branch keep that identity.
- Steps: a device makes edit 1 in the parent, 2 and 3 in a branch, 4 in the parent. The parent sees 1 and then 4, so it asks for 2 and 3, which it must not have yet. If it lets the gap pass, merging the branch finds 2 and 3 "already counted" and drops them.
- Run on the author's model: `missing` in the first case, and a counter of 2 instead of 4 in the second.
- cases.md:203 says the opposite for documents: each copy counts its edits separately.
- **Fix:** the identity is device, the branch it was made in, and number. The server keeps a count for each device and branch, and a merge brings the branch's counts along.

**M24. A number can be used twice, or be missing for good (before 0.5).**
- Restored phone backup or copied browser profile: the device gives number 2 to a new edit. The server says "already counted" and the edit is lost without a word. Write keys refuse this ("the same key with a different request is refused", storage-core-plan.md, "Write keys"). Device numbers have no such rule.
- Power cut after an answer given with `soon`: the server has lost edit 2 and the device has dropped it. The device sends 3, and the server asks for 2 for ever. A restore does the same.
- Nothing says who hands out device numbers. A phone whose first start is offline can't ask for one. Nothing ties a number to a login either, so somebody could use up another device's next number, and on a shared tablet Ann's waiting edits could go out as Bob's.
- **Fix:** a device makes a random ID for each person using it, and the server ties it to that login. The same number with other contents is refused, not counting the time, which may be corrected. After that, after a restore, or when it can't supply a missing edit, the device takes a new ID and sends its waiting edits under it.

**M25. What happens to the number of a refused edit isn't said, nor what one number covers (before 0.5).**
- Stock is 0, "take 5" is refused, and the answer gets lost. Somebody adds 5 and the device sends again. If the refusal used the number up, the device hears "already counted" and thinks it worked. If it didn't, the edit now goes through after having been refused, and a device that did hear the refusal is stuck behind it.
- cases.md:226 has a page and an invoice in one transaction. If the number covers only the merging edit, the invoice needs a write key. After 24 hours the whole transaction is "too old to tell", or the invoice is written twice.
- **Fix:** the number belongs to the transaction and covers everything in it. It's used up by an answer of either kind, and the answer is saved with it, so a resend gets the same one.

**M26. "Just after the edit it replaced" clashes with "ahead of the server's clock isn't accepted" (before 0.5).**
- An operator can set the server's clock back (storage-core-plan.md:87). A title saved before that is then 3 hours ahead. Whoever changes it gets a time just after it, which is ahead of the clock and refused, however often the device corrects. In the model it's accepted after 180 attempts, one a minute. cases.md:216 promises "Yours wins".
- Moving "the times of all its waiting edits" (merging.md:46) goes wrong if that means the final times. A phone 3 hours slow that replaced a title gets "just after" first and 3 hours on top. Of 20,000 cases, 7,544 ended ahead of the server and the other 12,456 beat an edit that was really made later. With its own time moved first, it was 0.
- **Fix:** an edit carries its own time and which edit it replaced. Only its own time is moved and compared with the clock, and the server works out "just after". When an operator sets the clock back, later times already saved count as made at that moment.

**M27. The line for a busy row can stop for good, or be held up by one caller (before 1.16).**
- Two transactions that each change rows A and B, in another order, wait for each other. With four random ones, 4,036 of 5,000 runs got stuck. With one order for everyone, none did.
- Each edit is prepared against the one before it, on that caller's thread. One caller with a slow plugin index therefore holds up everyone behind it: 49 quick edits wait 5.1 seconds instead of 0.1. storage-core-plan.md:170 promises that such an index "hurts its own caller".
- If the one in front is refused at commit, everything behind it was prepared on a result that never existed. That isn't mentioned.
- The line has no length and no turns, so a script with 10,000 edits holds up the other people on that row, and fills threads that other tenants use too.
- Unclear: an ordinary change that used the merging value (or a delete) still has only 10 attempts against a line that never stops. The same goes for edits that must also change something shared between rows. cases.md:239 says everyone's edit is accepted.
- **Fix:** take places in all lines at once, in key order. Give each a short time at the front, after which it goes to the back. Those behind a refused one are prepared again without using up an attempt. Limit the length and take turns by person. An ordinary change that has lost a few times joins the line.

## Medium

**M28. The clock nobody can set starts again when the phone does (before 10.17).** merging.md:46 depends on it. On this Mac one such clock has counted 297 hours since the last start and another 210, because it stops during sleep. After a restart offline there's nothing to measure from, and if the owner changed the phone's clock in between, one shift for all edits is wrong. **Fix:** use a clock that counts sleep. After a restart, use the phone's ordinary clock, kept between the last known moment and the arrival, and move each stretch between restarts by its own amount.

**M29. After an undo, the order of arrival matters (before 10.13).** The title is P from 9:00, and an agent changes it at 10:00. Ann changed it at 9:30, offline. If hers arrives after the undo, she wins. If it arrives before, it loses to the agent, and the undo gives back P. merging.md:82 says hers stays "also if it arrives later", and here it's lost by arriving earlier. In random histories 2,813 of 20,000 ended differently. **Fix:** undo gives back the newest of the edits that are left. Those that lost to the agent are in the log, as far back as undo reaches. The rules are checked on the result again, since a losing edit was never checked against them.

**M30. "Later edits to the same item" hands back too much and too little (before 10.17).** Too much: offline you set a title that's too long, notice it, and correct it. Your correction is handed back too, although it needs nothing from the first one. The same goes for "add 3" after a refused "take 5". Too little: you add block B after your own block A, and A is refused. B is another item, but its place is gone, and the author's model stops with an error. **Fix:** hand back what needs the refused edit: changes to an item, key or row it made. Setting a whole value and adding to a counter stand by themselves. An item whose neighbour is gone goes after the nearest one before it.

**M31. Forgetting removed items in a list breaks its order (before 0.5).** Other items hang on the removed ones, and on the old places of moved ones. When the author's model forgets them, 1,663 of 2,000 random lists lose items. Hanging those on the next one up changes the order in 1,215. merging.md:97 only talks about a set. **Fix:** a removed item or old place keeps a small marker while something hangs on it, or a clean-up writes down the order as it is and later edits refer to that. Add a case for a list and one for text.

**M32. An item that's deleted while somebody changes it: whole or in part? (before 0.5).** A to-do has a text and a tick. Ann deletes it while Bob ticks it. In the author's model the item stays with its text. Under "the fields of an item merge like the keys of a map" (merging.md:54) and "deleting removes what you had seen" (55), only the tick is left, with no text. The model gives both answers, one for lists and one for maps. **Fix:** an item in a list, or a key that holds a structure, stays whole. In a free map, only the changed keys stay. Say so in both pages.

**M33. An old value comes back after a deletion (before 0.5).** Carl sets a key on Monday, offline. Bob sets it on Tuesday, and Ann sees Bob's and deletes it on Wednesday. Carl's arrives on Thursday, Ann hadn't seen it, so the key is back with Monday's value. The same happens if Carl's arrived earlier and lost, when "seen" means what was on the screen. **Fix:** deleting a key also takes away older values of that same key. "Seen" means everything the device had received, losing edits included.

**M34. Setting a whole list doubles what somebody else changed (before 10.1).** dx.md:155 says this means "remove what I saw, add what I give". A form or program that sends the whole list replaces A and B by new copies. Bob's change to the old B keeps it alive, so B is in the list twice. This is what an app that knows nothing about items will do. **Fix:** compare by item identity, or by a key you name in the structure, and send only the differences. Without either, refuse to set the whole list if somebody changed it.

**M35. An agent can still write over somebody in a text (before 11.16).** Removing is refused only if "that item" changed, and letters never change (merging.md:57 and 76). Ann corrects "teh cat" to "the cat" while the agent replaces the sentence. Nothing refuses it, and the result is `A cat sat.e`. **Fix:** for text, a removal by an agent is refused if anything was added or removed in that paragraph since it read it.

**M36. Two rows made offline that merge (before 0.5).** Each device gave its row a life of its own. After the merge only one is left, and the other device's later edits are handed back as "for an earlier life" (merging.md:65). Ordinary columns with two different values aren't mentioned, and neither is a row made offline that arrives after the first was deleted. **Fix:** the server remembers both lives as one row. The option is allowed only if the ordinary columns are equal or have a default, and otherwise the second is refused. After a delete it's a new row.

**M37. A counter can block deleting (before 10.17).** Deleting is refused if anything changed, "merging columns included" (merging.md:65). The page in dx.md has a `likes` counter, so a popular page can't be deleted without forcing it, and forcing also skips the check for real edits. storage-core-plan.md:56 leaves counters out for exactly that reason. **Fix:** additions to a counter don't count, and the refusal says what did change.

## Small

**M38. "The newest wins as a whole" with three edits (before 0.5).** Ann sets `addr.city`, Bob sets `addr` to "unknown", Ann sets `addr.zip`, and nobody saw Bob's. The model keeps only the zip: the city loses to a value that itself lost. **Fix:** first decide between the plain value and the inside, by the newest on each side, and then keep that side whole. Or say that this is the result.

**M39. Sentences that still disagree or are missing (before 10.1, except c).**
- a. merging.md:21 says reading a row "always gives every saved edit" of a text. merging.md:64 says the last valid version is what you read while it's flagged.
- b. merging.md:90 lets "setting a value" through after a long absence. If that includes a key of a map, a deleted key comes back once its memory is gone. It should mean columns only. Also, edits whose answer got lost are "handed back" there, although they may have counted. The answer should be "too old to tell".
- c. A device number is part of every item's identity, stays after an erasure and is sent to other devices (merging.md:91). It tells them which items came from one person. Send a different ID outside, or drop the link from device to person at the erasure. Before 0.5.
- d. Moving an item to another list, such as a card to another column, isn't a move under these rules. Two people doing it get it twice. Say so, or advise one list with a column for the state.

## Round 1, one by one

| | Now |
|---|---|
| M5, M6, M7, M8, M10, M15, M16, M18, M19, M20, M21, M22 | Closed. Small remains: M7 in M35, M15 in M39a, M16 in M39c |
| M11 | Closed. Lists are M31, keys M39b |
| M1 | The idea is right. M23, M24 and M25 are left |
| M2, M3 | The rules are right. M26 and M28 are left |
| M4 | Item identity, moves and fields are settled. M32, M33, M38 are left |
| M9 | Lives are settled. M36 and M37 are left |
| M12 | `save` is settled. M34 is left |
| M13 | Text and order are settled. M30 is left |
| M14 | The line replaces the ten attempts. M27 is left |
| M17 | Works if the edit arrives after the undo. M29 is left |

## Claims

| Claim | |
|---|---|
| 1 Result per kind | Holds for values, counters and sets. Lists and maps: M32, M33, M38 |
| 2 Newest | Fails in M26 and M28 |
| 3 Refusals | Partly: M25, M30 |
| 4 Deleted rows, keys, links | Partly: M33, M36, M37. Links and unique values hold |
| 5 Mixed columns and `save` | Holds within 24 hours. M25 after that, M34 for whole lists |
| 6 Access per column | Holds |
| 7 Agents | Holds, except in text (M35) |
| 8 Branches, undo, history, erasure | History and erasure hold. M23 and M29 |
| 9 Clean-up | Holds for sets. Lists: M31 |
| 10 Storage | Holds as a sketch. It should also name where device counts and answers are kept |
| 11 Pieces and cases | Holds. 227 pieces, no loops or unknown needs, every case names a real piece |
| 12 fabriq-match | Holds |
| 13 Edits in order per device | Fails: M23, M24, M25, M30. Browser tabs hold, if they share one queue as in cases.md:154 |
| 14 "Just after" can't hurt others | Holds for a step at a time. Fails when the server's clock was set back: M26 |
| 15 Lists and maps as expected | Fails: M31 to M34, M38 |
| 16 The line | Fails: M27 |

## The author's model

It reran with the same result: 4,000 histories, no differences. It proves less than it seems:
- No two edits in its histories ever had the same time, so the rule for ties was never used (counted in all 4,000).
- Each device gets a wrong clock (`skew`) that's never used. The second test, about clocks 3 hours wrong, checks only that a maximum plus one is larger.
- Deletes "see" losing values too, which hides one half of M33.
- It keeps the highest number per device, which is what M23 breaks.

## Ran, and only read

- **Ran:** the author's model, my attacks on it (M23, M24, M29 to M34, M38), small models of my own (M25, M26, M27, M35), this Mac's clocks (M28), and the check of pieces and cases.
- **Only read:** the login and tablet part of M24, the invoice in M25, the last two points of M27, M36, M37, M39, and everything marked closed.
- **Limits:** the numbers come from random cases with my assumptions. They show that it happens, not how often. The deadlock in M27 assumes places are taken in the order the rows were edited, since the text gives no order.
