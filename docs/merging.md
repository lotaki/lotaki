# Tables that merge

Status: draft 5, 30 December 2026. Planning only. Three rounds of independent review each found an edit made offline that could count twice or get lost, for a different reason each time. The answer below, an identity for each transaction, held in 4,000 random runs of our own model with crashes, copied profiles and restores. Draft 5 also checks losing edits against their author's own access and link rules at arrival, so an undo can never wake up a change its author wasn't allowed to make. The reviewer hasn't seen this text.

In an ordinary table, a save is refused if somebody changed the row since you loaded it. That's right for an invoice. It gets in the way of a page that five people edit, or a phone that was offline all morning. So you can mark a column as merging, or a whole table, and then two edits to it don't clash. These are often called CRDT tables.

## What you get

| Kind of column | When two people edit it |
|---|---|
| Value | The newest edit wins, for that column alone |
| Counter | Everything added and taken off counts |
| Set | Both changes count. Removing an item takes away what you had seen, so an item somebody else added in the meantime stays |
| List | Both keep what they inserted, moved or changed, in the same order for everyone |
| Map | Each key merges by itself, however deep |
| Text | Character by character, with formatting. This is the same thing as a shared document |

It's still a table:

- **Mixing.** Merging and ordinary columns can sit in one row, and the ordinary ones keep the usual check. You change both in one transaction, together with rows of other tables.
- **Reading.** The result is an ordinary value, saved in the same transaction as the edit. Queries, checks, indexes, links, totals, live queries and access rules use it at once. Reading a row with text in it gives every saved edit, unless the text is flagged as breaking a rule (see below). Only the search index can be up to a second behind on text.
- **The row's version** doesn't go up when only merging columns change. So Ann typing a title doesn't make Bob's save of another column fail. If your transaction used a merging value to decide something, a change to it still counts, as it does for counters.
- **Keys.** A row key can't merge. A link or a column in a unique rule can, as a value.
- **Your customers' own columns** can merge too.

Only the server merges. A device shows its own edits straight away and takes over the server's result when it arrives, so two devices can't end up with different answers.

## What an edit carries

The result depends only on which edits were accepted, and not on the order they arrived in. For that, each edit says seven things:

| | Why |
|---|---|
| The identity of its transaction, a random one made with it and never changed | An edit sent twice counts once, whatever happened to the device in between |
| Which device it came from, in which tenant and branch, and its number there | Edits of one device are applied in the order they were made, and if one is missing the server asks for it |
| How new the device's copy was, as a sealed position | A copy that's too old is noticed, also when the device looks new |
| When it was made, by the device's own clock | To find the newest |
| Which edits it replaced or removed, and the counted time of the one it replaced | So you never lose to something you were looking at, and removing takes away only what you saw |
| Which life of the row it's for | A row that was deleted and made again under the same key is another row |
| Which setting of the column it was made under | Merging can be switched on and off |

Your code doesn't deal with any of this, and neither does code on a server, where an edit gets it from its place in the log.

### Numbers

- **An identity covers a whole transaction,** ordinary rows included. If you change a page and an invoice together, both belong to the same one, and neither can be applied twice. It takes the place of a write key, so the 24-hour limit for write keys doesn't apply to edits made offline. Items, keys and rows the transaction makes are named after it.
- **It stays the same for good,** also when the device gets a new ID. So a phone that was restored from a backup, a browser profile that was copied, and a program that stopped after sending can all send again, and nothing counts twice. Two edits that both say "+1" are still two edits.
- **An answer about the edit itself uses it up:** accepted, or refused by a rule, by access or by a clash. That answer is saved for as long as `merge.keep`, so if it gets lost and the device asks again, it hears the same thing. After that it hears "too old to tell". A saved refusal also holds what the edit replaced and where it hung, because later edits may point to it.
- **"Not now" isn't an answer.** A line that's full, an index that's slow, a full disk, a stopped lane, "your time is ahead" and "one is missing" use nothing up. The device keeps the edit and sends it again.
- **Each tenant and branch counts for itself.** If a device makes edit 1 in the parent, two in a branch and another in the parent, the last one is number 2 of the parent. A merge brings the branch's edits along.
- **A device makes its own ID,** a random one for each person who uses it, so it works before the first contact. The server ties it to that person's login the first time it sees it, and nobody else can use it. On a shared tablet, Ann's waiting edits never go out as Bob's. Erasing a person cuts that tie.
- **A number that's already used by another transaction** means that the phone was restored, or its profile copied. The device takes a new ID, numbers its waiting edits again and sends them. It does the same after the server was restored, and when it's asked for an edit it no longer has because a power cut took it from the server. If a later edit needed that one, it's handed back.
- **A branch that's gone.** If it was replaced by a newer one when it was brought up to date, the edits go there. If it was merged, dropped or has expired, they're handed back. Putting them in the parent would go around whoever approves the merge.

## Which edit is newest

- An edit counts as made at its own time, or just after the edit it replaced, whichever is later. If you change the title you're looking at, yours wins, even if somebody's clock was wrong. The device sends its own time, which edit it replaced and that edit's counted time, and the server works out the rest. It checks the counted time against its own clock. If the replaced edit was refused, the one before that counts.
- If two have the same time, the one with the higher device ID wins.
- A device measures the time since it last heard from the server with a clock nobody can set, one that also counts while it sleeps. That clock starts again with the phone. For edits from before a restart, the phone's ordinary clock is used, kept between the last moment that's certain and the arrival. Each stretch between two restarts is moved by its own amount. A phone that's three hours ahead therefore doesn't win for three hours.
- An own time that's ahead of the server's clock isn't accepted. The server says so, and the device corrects its waiting edits again. The server never changes a time by itself.
- If an operator sets the server's clock back, times saved after that moment count as made at it, in the order they had. Otherwise nobody could change those values for hours.

An edit that loses isn't thrown away. It goes into the row's history when that's on, and its author is told that a newer one won and gets their own value back. They see the winning one only if they may read it.

## Lists and maps

- An item keeps its identity when it's moved or changed. If two people move it, the newest move wins, so it's never in the list twice.
- **An item is a whole.** If Ann deletes a to-do while Bob ticks it, it stays with its text and Bob's tick. The same goes for a key that holds a structure from your schema. In a free map, where any key can turn up, each one is by itself, and only the one Bob changed stays.
- **Deleting removes what you had seen.** If somebody changed it and you hadn't seen that, it stays. But a change that would have lost to something you did see doesn't bring it back. If Carl set a key on Monday, offline, and you deleted Tuesday's value, it's gone, also when Monday's arrives on Thursday. This holds for items in a set as well.
- **Replacing removes what you had seen, too.** Setting a key to a plain value removes everything you saw inside it, and setting something inside removes the plain value you saw. It doesn't come back when somebody deletes yours. If two people do both at once, without seeing each other's, the newest edit decides which of the two it is, and that side stays with everything in it.
- **Setting a whole list** is compared with what you loaded, item by item, and only the differences are sent. For that, items need their identity, or a key that you name in the structure. With a named key, two people who add the same one get one item, as in a map. A program that sends a whole list without either is refused if somebody else changed it in the meantime.
- **Moving a card to another column** isn't a move if each column is a list of its own. Two people doing it would get it twice. Use one list, with the column as a field of the card.
- What you delete is kept for `merge.keep`, contents included, because somebody's late change can bring the item back. That goes for tables without history as well.
- Letters in a text are never changed, only added and removed, so removing one always counts.

## When an edit can't be accepted

- **Your rules still hold.** Checks, bounds, unique rules and links are checked on the result. An edit that breaks one is refused and handed back to its author, with the reason.
- **Later edits that need it.** If a device's edit is refused, the later ones that need it are handed back too: changes to an item, a key or a row it made. Setting a whole value and adding to a counter stand by themselves, so a correction you made yourself goes through. An item that was placed after a refused one goes after the nearest one before it.
- **The order can matter here.** With stock at zero, "add 5" and then "take 5" works, and the other way round the second is refused. "The same result in any order" holds for edits that no rule refuses.
- **Text** that breaks a rule is kept, because you can't refuse single letters. The last valid version is what everybody reads, and what checks and rules use. The editor shows the newest one, and the row is flagged until an edit makes it valid or somebody who may edit it goes back to the valid version. If the same transaction changes anything else, the text is refused like the rest.
- **A form that comes back** gives the version it was shown. It's refused if anything in the row changed since, merging columns included and additions to a counter left out, because finished text can't be merged. The version is the newest position in the row and its entries.
- **Deleting a row** is refused if the row changed since you saw it, merging columns included, unless you ask for it anyway. Additions to a counter don't count for this, or nobody could ever delete a popular page. The refusal says what changed. An edit that arrives for a deleted row is handed back. So is an edit for an earlier life of a key that's in use again.
- **A deleted row that's brought back** is the same life, and its memory for merging is kept for as long as it can be brought back.
- **Making a row that exists already** is refused. A table can say that two rows made offline with the same key merge. Then the server remembers both lives as one row, so later edits from both devices arrive. It only works if the ordinary columns are equal, or one of the two has the default. Otherwise the second is refused. If the first has been deleted by then, the second is a new row.
- **Access** is what the person has when the edit arrives, for each column, whether the edit wins or loses. Every arriving edit has to pass its author's column update rules, read rules on any row it links to, level and label clearances, and `what a change opens` rules for the value the edit itself proposes; otherwise a losing edit could sit in the log until an administrator's undo woke it up under the administrator's rights. The transaction is accepted or refused as a whole. The answer names the column, and the app can send the rest again. For a row you can't read any more, you hear "not found", deleted or not.

## Many people on one row

Merging edits to one row wait in a line of their own. Each is prepared on its caller's thread against the result of the one before, so a page with fifty people on it refuses nobody because of the others and doesn't hold up the commit thread. That's built in piece 1.16, because it changes how conflicts work.

- **Several busy rows.** A transaction takes its place in all the lines it needs at once, always in the same order. If a hook makes it need another one, it gives its places up and starts again with all of them. So two transactions can't wait for each other.
- **A short time at the front.** Whoever takes longer gives up all places and goes to the back. After three times the caller gets an error that says which index or hook was slow, so it stays their problem.
- **Refused at the front.** The ones behind it are prepared again, and that doesn't count as an attempt.
- **Turns** are decided before the line and never in it. One person can hold only a few places at a time, and their other edits wait outside, so a script with ten thousand edits doesn't hold up everybody else. Once a transaction has its places, their order never changes, apart from a slow one that gives up all of them at once. Changing it in one line alone would let two transactions wait for each other. The line has a maximum length. Each tenant can only use its share of the threads.
- **Ordinary changes** to the same row, or to a total that every edit has to update, join the line once they've lost a few times.

Piece 1.16 measures the times and lengths before they're fixed.

## Agents

An agent may add freely: to a counter, a set, a list or a text. Setting a value or a key, and removing, moving or replacing something, is refused if that value or item has changed since the agent read it. In a text, removing is refused if anything was added or removed in that paragraph, since single letters never change. Without that, an agent could remove everything it saw and add its own version, and call it adding. A counter can still be brought to zero by adding a negative number, so if that matters, give it a bound or name it in `relies on`.

## Branches and undo

- Edits in a branch keep their identity when they're merged or replayed, and that includes the branch they were made in. So nothing counts twice and nothing goes missing.
- Two edits to the same column need no question. If the result breaks one of your rules, the row is listed like any other clash. The difference shows which value will win.
- Undo takes the edit out and gives back the newest of those that are left, with its own time. That can be one that lost to the agent: if Ann changed the title half an hour before the run, offline, hers is what you get, whether it arrived before or after the undo. The log has those edits for as far back as undo goes. Because every losing edit already passed its own author's access and link checks when it arrived, undo can never put in a link or open something its author couldn't; row-wide checks, bounds and unique rules, together with the undoer's own access, are checked on the result again, because a losing edit wasn't tested against today's other columns.

## What's remembered, and for how long

To merge a late edit, Lotaki has to remember removed items, and who wrote what and when. `merge.keep` says how long, 30 days unless you change it.

- The time counts from when an edit arrived, by the server's clock.
- The memory is kept at least as long as the log, and for as long as a branch, a snapshot or a kept past still needs it.
- A device whose copy is older than that gets the current row and starts again. The server goes by the position the edits came with, so a phone with an old backup and a new ID is noticed as well. Its waiting edits are handed back, except for setting a column to a value, which is compared as usual. Edits that may have counted already are answered with "too old to tell".
- A removed item in a list or text leaves a small marker for as long as another item hangs on its place, or the order would change. If nothing but the second of two neighbours hangs on the first, they share a marker, so a long stretch of deleted letters takes one. The same goes for the old place of an item that was moved.
- A device gets the identities of removed items, and never what they said or who removed them. Authors are a link to the actor record, so erasing a person unlinks them here too. What other devices get is a stand-in for the device's ID, another one for every row, so nobody can follow one person through the database by it. Within one row you can still see which items came from the same device.
- Personal columns have their edits sealed as well. After an erasure, only rows with something sealed by that key start again on a device. The receipt says how many devices haven't been back since.
- After a restore, every device starts again.

## Storage

The result sits in part 0 of the row. The time and author of each value sit in a row part of their own, so a query that doesn't need them never reads them. Every item that was added or removed is a small entry of its own, like the edits of a document, so a set with a million removed items doesn't make the row big. The number each device has reached, and the saved answers by identity, sit with the write keys. The log has a record for a merging edit, also when it loses, and one for a clean-up. Piece 0.5 writes the page for it, with a late edit, a clean-up and a branch in it.

## Switching it on and off

You can switch a column to merging while the database is running. Nothing is rewritten: the value that's there counts as the first edit, made at the moment of the switch. Each switch gets a number. An edit from before it, or from an app that doesn't know about it, is handled as an ordinary save or handed back.

Switching off is a schema change in two steps, like any other. The memory goes once no branch and no edit that could still be accepted needs it.

## What it costs

A table without merging columns should cost nothing extra. That's a goal, and piece 10.18 measures it, along with what a merging column costs.

## Later

Two databases that both accept writes and merge them later come in 2.0. grove, the Go library fabriq gets its merging from, can do that today.
