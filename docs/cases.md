# Use cases and edge cases

Status: draft 10, 30 December 2026. Planning only.

Every row here becomes at least one test. "Piece" is the part of [building.md](building.md) that builds it, so 4.5 is in phase 4. A number like 1.2 followed by "later" is a version after 1.0. CI refuses a row without a piece. No list like this is ever finished, so a case found later is added here before it's fixed.

## What people will build

| Use case | What it leans on | Ready after |
|---|---|---|
| Desktop app or device | Embedded, small profile | Phase 2 |
| Event-driven backend | Change feed, reactors, workflows | Phase 4 |
| Business app with many customers | Tenants, access rules, transactions, search | Phase 5 |
| AI app in Python, or web app in TypeScript, by somebody who doesn't know Rust | Server functions, live queries, agent tools | Phase 5 |
| Shared board or planner | Live queries, instant updates on screen | Phase 5 |
| Chat and notifications | Live queries, ordered rows | Phase 5 |
| Search site or catalogue | Text, vectors, filters | Phase 6 |
| Assistant that answers from company data | Recall, citations, access rules | Phase 6 |
| Many agents working together | Branches, limits, undo, shared results | Phase 7 |
| Agents that react to your data by themselves | Agents Lotaki runs, with approvals and budgets | Phase 11 |
| Money and stock ledgers | Exact decimals, bounds, strict transactions, history | Phase 7 |
| Regulated records | Who changed what, history, provable erasure | Phase 7 |
| Dashboards and reports | Fast totals | Phase 8 |
| Machine and sensor data | Time series, live totals | Phase 9 |
| Maps and field teams | Locations | Phase 9 |
| Writing tools, shared documents | Merging edits, presence | Phase 10 |
| Forms, boards and lists that several people edit at once, or offline | Tables that merge | Phase 10 |
| Products where customers set up their own roles and sharing | Roles, sharing, conditions | Phase 3 |
| Proving who looked at what | Access log | Phase 3 |
| File storage | Folders, sharing, no duplicates | Phase 10 |
| Knowledge graph | Relationships, rules, plugins | Phase 12 trial |
| Apps that keep a part of the database on the device and work offline for days | Sync of a chosen part. Edits to merging tables already survive that in 1.0 | 2.0 later |

## Writing

| Case | What Lotaki does | Piece |
|---|---|---|
| Two people edit one row | The second block runs again on the new data | 1.16 |
| Saving a copy you loaded ten minutes ago | Refused if someone changed the row since. Overwriting on purpose has its own name | 1.16 |
| Saving a form while a counter on the row keeps going up | Works. Combining changes don't raise the version | 1.17 |
| Moving a card whose view counter never stops | Works, because the move doesn't use the counter | 1.17 |
| Sorting by a counter everyone is raising | The index has the final number, not the one a caller expected | 1.17 |
| Someone deletes a row a slow transaction relied on seeing | The range is compared by count and hash, so it runs again | 1.16 |
| Deleted, made again with the same ID, then saved from an old form | Refused, since versions are never used twice | 1.16 |
| Two people each see the last free slot | Ranges count as reads, so one of them runs again | 1.16 |
| Two people search, find nothing, and both add it | The search counts as a read too, so one runs again | 3.10 |
| A slow transaction on a busy database | What it read is read again and compared. It isn't refused for being old | 1.16 |
| The connection drops and you don't know if it saved | Send the same write key again and you get the first answer | 1.17 |
| The same key sent twice at once | One applies. The other waits and gets the same answer | 1.17 |
| The same key with a different request | Refused | 1.17 |
| The same key from someone else | It's a different key, so both writes apply | 1.17 |
| A phone whose clock is days wrong | It uses the server's time. A key from the future is refused before anything happens | 1.17 |
| A write key older than you keep them | Refused as "too old to tell", never applied twice. You choose how long to keep them | 1.17 |
| A resend after the tenant moved, or its machine failed | Recognised, because the key is in the log | 5.9 |
| A counter everyone updates | `add` combines, so nobody clashes | 1.17 |
| Stock that can't go below zero | A bound on the column, checked against the final number | 1.17 |
| A number that gets too big | An error, never a wrong number | 1.8 |
| Swapping two unique values | Unique rules are checked at the end of the transaction | 1.15 |
| Two rows that point at each other | Links are checked at the end too | 1.15 |
| Deleting something others point to | Refused, or cascades if the schema says so | 1.15 |
| A cascade that reaches a million rows | Loaded in stages and appears all at once, like an import made of deletes | 4.12 |
| One huge transaction | Refused over 64 MB, with bulk load suggested | 1.11 |
| Loading millions of rows | `import` runs the same checks and hooks, writes in stages and appears all at once | 2.28 |
| An import stopped halfway | Carries on, or is thrown away. Nobody ever saw it | 2.28 |
| A branch made, or a past moment read, from before an import appeared | Doesn't see the import | 2.28 |
| Someone read a table just before an import appeared in it | Their block runs again on the new data | 2.28 |
| Two imports waiting with the same unique value | The second one lists the clash | 2.28 |
| An import changes a table while its rules or schema change | Everything it relied on is checked again before it appears | 2.28 |
| Deleting a row just after an import added it | It stays deleted | 2.28 |
| Someone takes a unique value while an import holds it | They win, and the import lists the clash before it appears | 2.28 |
| Replacing everything from one source | Rows that are gone from the source are removed in the same step | 2.29 |
| An import that clashes with live edits | Lists the rows and lets you choose, before anything appears | 2.28 |
| A transaction left open | Ends after a time limit | 1.22 |
| A row that's too big | Refused over 4 MB. Large content belongs in a file column | 1.22 |
| A long value in an indexed column | Refused, unless the index is on its start or a hash | 1.7 |
| Not-a-number, bad text, zero bytes | Refused in keys, defined for ordinary columns | 1.7 |
| `é` typed two different ways | The same key. The text is stored as you typed it | 1.7 |
| A key made of several columns | Built in | 1.7 |
| Changing a row's ID | Not allowed. Add a new row and move the links, with a helper that does both | 2.22 |
| Money | An exact `decimal` type | 1.8 |
| Numbers too big for JavaScript | Sent safely, never rounded | 5.13 |
| Invoice numbers without gaps | A gapless counter per tenant, slower and documented as such | 2.26 |
| Rows that expire, like sessions | A time to live on the table. Expired rows vanish from reads at once and are removed later. Unique rules, links and totals treat them as gone straight away. Removing one follows its link rule, and live lists wake up at the moment it expires | 2.26 |
| Unique without caring about capitals | A unique index on an expression | 2.23 |
| A rule that only applied to new rows | `validate` checks old rows and lists the ones that fail | 2.23 |

## Reading

| Case | What Lotaki does | Piece |
|---|---|---|
| Paging while rows are added and removed | Pages follow the last row you saw. If a row's sort value changes between pages it can appear twice or not at all | 2.19 |
| Every page from the same moment | A pinned read, valid for 5 minutes or as long as the table's history is kept, which has neither problem | 2.19 |
| Paging through search results | Scores are held still while you page | 3.10 |
| Jumping to page 5,000 | Works, but is slow, and `explain` says so | 2.19 |
| Rows with the same sort value | The ID breaks ties, always | 2.19 |
| Where empty values sort | Last, unless you say otherwise. The storage order differs and the planner handles it | 2.19 |
| Sorting names properly in Swedish | A language setting on the column | 1.2 later |
| A query that would read everything | Stops at its budget with an explanation | 2.21 |
| You press stop, or the browser closes | The query is cancelled and its memory freed | 2.21 |
| A result too big for memory | Streams | 2.11 |
| A slow reader | The stream waits. After a time limit it's closed | 5.7 |
| Someone holds an old snapshot | Limited to 5 minutes. Backups and index builds may hold one longer, and `status` shows them | 1.22 |
| Daylight saving and time zones | Times are stored in UTC. Functions take a named zone | 2.7 |
| Is empty equal to empty? | In DTL yes. In a DQL condition a comparison with an empty value is never true, as in the SQL that Go's DQL writes. In a unique rule, two empty values don't clash | 2.6 |
| A unique rule over name and city, and three people in Berlin without a name | All three are saved. A row with an empty or erased value in the rule has no entry for it | 1.14 |
| `!=` in DQL on a column that can be empty | Rows with an empty value are left out, and the editor points it out | 2.18 |
| `not (site == "A")` in DQL, for rows without a site | Left out too. Go's in-memory steps include them, and the test files mark that | 2.18 |
| `price > 10` when a price may be empty | You're asked to say what empty means before it's saved | 2.5 |
| A parameter nobody filled in | An error. In an update or delete, a parameter may stand only as the right side of a test or in `match`, `near` or `walk`, and an empty one is always refused | 2.27 |
| Deleting all rows reachable under a folder in another table, or updating with `near` | `walk ... from` starts in the other table, and `near` in a write takes a vector or a point so a retry never calls an outside model twice | 2.27 |
| Renaming a column in a single-crate Rust app that also uses `dql!` | `lotaki dev` and `lotaki schema` refresh the schema file without compiling `dql!` calls against the old file first, then point at the queries to update | 2.30 |
| Scanning a range `as of` a month ago on a table whose rows changed hundreds of times | Seeks past long chains of versions for one key, and counts stepped-over versions in the query budget | 7.5 |
| An index or check that uses the clock or a random number | Refused when you define it | 2.23 |
| A bare word in `set` that could be text or a column | An error that asks for quotes or backticks | 2.27 |

## Search, vectors and relationships

| Case | What Lotaki does | Piece |
|---|---|---|
| Searching right after saving | Your write is included | 3.10 |
| A deleted or hidden row still in the index | Checked against the real row, never shown | 3.10 |
| Scores that shift when an index is saved | Word counts are combined, and held still for one result | 3.10 |
| A thousand tenants writing at once | Indexes are saved by size and memory, not every second | 3.8 |
| Typing mistakes, part words | Fuzzy and prefix matching | 3.11 |
| Chinese, Japanese, Arabic | A word splitter per column | 3.11 |
| Highlighted matches, counts per category | Both built in | 3.11 |
| A filter that leaves very few rows | Switches to checking those rows directly | 6.2 |
| Changing the embedding model | New set built alongside, then switched | 6.6 |
| A row that has no embedding yet | Saved without it, and found by its words | 6.6 |
| Vectors of the wrong size | Refused when you save | 6.2 |
| Relationships that go in a circle | Each item is visited once | 6.3 |
| Something connected to a million others | Budget reached, result marked incomplete | 6.3 |
| A path through something you can't see | The path stops there and isn't mentioned | 6.3 |

## Live data

| Case | What Lotaki does | Piece |
|---|---|---|
| Laptop asleep for an hour | Simple queries carry on. Others get a fresh result, and the library works out the difference | 4.5 |
| Away longer than the log is kept | A fresh result, handled the same way | 4.5 |
| The server lost power, or was restored, while you were away | Your position is no longer valid, so you get a fresh result | 4.5 |
| Your access changed while you were away | A fresh result. Rows you may no longer see disappear | 4.5 |
| Access removed while watching | The query restarts and the rows disappear | 4.5 |
| Access that ends at a set time | Ends then, for live queries too | 4.5 |
| A live search with no results yet | A new match appears, because the search says what it depends on | 4.4 |
| A slow client | Changes to the same row are combined, then a fresh result if it's still behind | 4.7 |
| A Python, Go or TypeScript program loses its connection in the middle of a write | The client sends it again with the same key, and it happens once | 5.26 |
| An exact decimal or a number above 2 to the 53rd is read in TypeScript, Python or Go | It arrives exactly, with a type that can hold it | 5.26 |
| A column is hidden | Every client has a value of its own for that, and never shows it as empty | 5.26 |
| A value was erased | The same, with another value of its own | 7.8 |
| A client is older or newer than the server | What both know still works. Anything else is an error that names the version needed | 5.26 |
| A Go program cancels its context during a long query | The query stops on the server too | 5.24 |
| A Python script doesn't use `async` | There's a second client object with the same names and plain calls | 5.25 |
| A server function read a row that somebody else then changed | It runs again with the new row, like a block in Rust | 5.38 |
| The program running a server function stops in the middle | Nothing of it is saved, and the caller can send the call again with the same key | 5.38 |
| No program that has the function is running | `NoFunction`, straight away | 5.38 |
| A program without the right to a function offers it | Refused, and the log has it | 5.38 |
| A program offers a function that writes more columns than the schema says | Refused, until a migration has changed the schema | 5.38 |
| Several copies of your program offer the same function | Fine. A call goes to one of them | 5.38 |
| An agent that proposes its changes calls a function in your program | What the function writes lands in the run's branch and waits for approval | 11.4 |
| An agent from outside, working in a branch, calls a function | It reads and writes that branch, and nothing else changes until somebody approves | 7.10 |
| An agent that has read salaries passes one to a function, or calls one that reads them | A person has to agree first, unless the function may be sent them | 11.4 |
| A function fetches a web page and gives it back to an agent | It counts as outside text | 11.4 |
| An agent that has read outside text previews a function | A person has to agree first, as for a call | 11.4 |
| A program keeps the caller's access after the call has ended | It no longer works | 5.38 |
| An old and a new version of your program run side by side | Each call goes to one that knows the arguments it was sent with. If there's none, it's an error | 5.38 |
| A server function writes to a table or column it didn't name, or one its caller may not change | Refused | 5.38 |
| The same tables written in TypeScript, in Python and in the schema file | The same plan from all three | 5.33 |
| `npx` or `pip` on native Windows outside WSL2, or another system there's no finished program for | A clear message naming WSL2 and the systems that work, and it never starts compiling | 5.34 |
| A coding agent tries to write before you've allowed it, directly, through DQL that writes or by calling a function | The database refuses all three, and the message says how you turn it on | 5.35 |
| A website open in your browser sends requests to Lotaki on your computer | Refused, and so is anything without a key | 5.39 |
| A server function calls a model or an email API and then writes to Lotaki | Declared as a `procedure`, so it opens its own transactions without retrying outside calls on a conflict, and `preview` refuses it so a dry run never sends real mail | 5.38 |
| Your own app's page, on another port of the same computer, does the same | Works, with a local `servekit-auth` session cookie for the person using it before `lotaki-auth` is installed. `dev`'s own key never reaches the page | 5.39 |
| The agent tools preview a write while writing is off | Works, and nothing is saved | 5.35 |
| The agent tools read a table that your role lets you read | They see what you see | 5.35 |
| A `require` holds for agents, and the agent tools don't pass it | They're refused, although you'd be let in | 5.35 |
| A coding agent edits the schema to allow itself more | Nothing changes until you've confirmed it outside the project | 5.35 |
| The local preview is told to answer other computers | It refuses to start | 5.39 |
| Schema changed while watching | The query restarts, or ends with a clear error | 4.5 |
| Ten thousand people watching the same list | One copy for everyone with exactly the same access | 4.6 |
| "Due today" passing midnight | Refreshes on a timer | 4.4 |
| Endless scrolling in a live list | The window moves without starting again | 4.3 |
| An edit made offline that's now refused | Undone on screen, with the reason passed to your code | 5.14 |
| A browser tab opened twice | Tabs share one connection | 5.14 |

## Time series

| Case | What Lotaki does | Piece |
|---|---|---|
| Readings that arrive late or out of order | Put in the right place, and totals already worked out are corrected | 9.2 |
| Readings later than you allow | Set aside and listed, not counted. Raw readings are kept at least this long before thinning | 9.2 |
| The same reading sent twice | Kept once, by source and time | 9.2 |
| Same source and time, different value | The newer one wins and the change is logged | 9.2 |
| A sensor with the wrong clock | Accepted within a window you set, set aside outside it | 9.2 |
| Millions of separate sensors | One table with a source column | 9.1 |
| Gaps in the data | Left empty, carried forward or joined up, as you ask | 9.4 |
| Old data taking up space | Thinned or deleted by age, a block at a time | 9.3 |
| Days in India or Nepal after thinning | Correct, because thinned data is kept in 15 minute steps or finer | 9.3 |
| Percentiles after thinning | Kept as a summary and marked as an estimate | 9.3 |
| Adding a column to packed readings | Old blocks read as empty or the default, nothing is rewritten | 9.1 |
| A burst faster than the disk | Senders wait. Nothing is dropped silently | 9.1 |
| Correcting one bad reading | An edit like any other, with history and undo | 9.2 |
| Erasing one person's readings | Their values are sealed with their key, so destroying it covers packed blocks | 9.7 |

## Locations

| Case | What Lotaki does | Piece |
|---|---|---|
| An area that crosses the date line or a pole | Handled, with tests for both | 9.5 |
| Latitude and longitude the wrong way round | Refused when out of range. Otherwise it can't be detected, so the API names both | 9.5 |
| A shape that crosses itself | Refused, with the point where it happens | 9.5 |
| Different map systems | Converted when saved, and the original system is recorded | 9.5 |
| Height | Stored, and ignored in distance unless you ask for it | 9.5 |
| Distance on a round earth or a flat plan | Set per column, so the two are never mixed | 9.5 |
| Floor plans and drawings | Flat coordinates in any unit | 9.5 |
| Things that move all the time | Updated in place, with a live query for "near me" | 9.6 |
| Knowing when something enters or leaves an area | A reactor on the area | 9.6 |
| The nearest 10 with a filter | Keeps looking until it has 10 | 9.6 |

## Shared documents

| Case | What Lotaki does | Piece |
|---|---|---|
| Two people type in the same place | Both edits are kept, in the same order for everyone | 10.2 |
| Fifty people typing at once | Every edit is its own small row, so nobody clashes | 10.2 |
| Edits made offline | Merged when they arrive | 10.3 |
| Someone loses access while editing offline | Their later edits are refused and handed back to them | 10.3 |
| People who may comment and not edit | A separate right in the access rules | 10.4 |
| Merging gives a result your rules forbid | Edits are kept, the last valid version stays readable, and the document is flagged | 10.2 |
| A document edited for years | Old edits are compacted, and history is kept if you asked for it | 10.6 |
| Someone is offline longer than the compaction limit | They get the current version, and their edits are applied on top or handed back | 10.6 |
| An old laptop reconnects after an erasure or a restore | It has to start again from the current document, so nothing erased comes back | 10.6 |
| A document changed in a branch, then merged | Each copy counts its edits separately, so they merge like two people | 10.13 |
| Undo by one person | Only their own edits | 10.5 |
| Undoing an agent that edited alongside people | Only the agent's edits | 10.13 |
| Deleted while someone is typing | They're told, and their unsaved text is returned | 10.3 |
| Searching text being edited now | Finds the last readable version, at most a second or so old. The one exception to "nothing lags" | 10.2 |
| Who's here, and where their cursor is | Shared but never saved | 10.5 |

## Tables that merge

| Case | What Lotaki does | Piece |
|---|---|---|
| Two people change different columns of one row | Both count | 10.16 |
| Two people change the same value | The newest edit wins. The other author is told, and theirs is in the history if you keep it | 10.16 |
| You change a title you're looking at, and its author's clock was three hours ahead | Yours wins, because it replaced theirs | 10.16 |
| Two edits have exactly the same time | The higher device ID wins, everywhere | 10.16 |
| One person adds a tag while another removes it | It stays, because the one who removed it hadn't seen the new one | 10.16 |
| Two people insert at the same place in a list | Both items stay, in the same order for everyone | 10.16 |
| Two people move the same item | The newest move counts, and it's in the list once | 10.16 |
| Two people change the same item | Its fields merge like a map | 10.16 |
| One person deletes an item or a key while another changes something in it | It stays with that change, because it hadn't been seen | 10.16 |
| One person sets a key to a plain value, another sets something inside it, without seeing each other | The newest wins as a whole | 10.16 |
| Someone replaces an address with "unknown", and an hour later somebody adds a zip code | The old city stays gone | 10.16 |
| One row has merging and ordinary columns | The ordinary ones keep the usual check | 10.16 |
| Bob saves the owner while Ann is typing the title | Works. A merging edit doesn't raise the version | 10.16 |
| A merging row and an invoice are changed together | One transaction, so both or neither | 10.16 |
| An edit arrives twice, or before an earlier one from the same device | It counts once, and the server asks for the missing one first | 10.16 |
| Monday's edit arrives on Wednesday, after someone changed the value on Tuesday | Tuesday's stays, because it was made later | 10.16 |
| A phone was offline for a week and adds one to a counter | It counts, once, also if the answer got lost | 10.17 |
| A phone's clock is ahead, by minutes or by a day | It works out how far, and moves its waiting edits back by that much | 10.17 |
| Two offline edits together take stock below zero | The second to arrive is refused and handed back | 10.17 |
| Two people give two rows the same unique code offline | The second to arrive is refused and handed back | 10.17 |
| An edit is refused and a later one builds on it | Both are handed back. The device's other edits go on | 10.17 |
| A row was deleted while someone edited it offline | It stays deleted, and the edit is handed back | 10.17 |
| Monday's delete arrives after five people changed the row on Tuesday | The delete is refused, and the person sees the row as it is now | 10.17 |
| A key was deleted and used again, and an edit for the first row arrives | Handed back. The new row isn't touched | 10.17 |
| Two people make the same row offline | The second is refused, unless the table says they merge. Then later edits from both arrive | 10.17 |
| Someone may edit the tags and not the title, and saves both | Refused as a whole. The answer names the title, and the app can send the tags again | 10.17 |
| Fifty people edit one row at once | Nobody is refused because of the others | 10.18 |
| Two transactions each need the same two busy rows | They take their places in the same order, so neither waits forever | 1.16 |
| One of the fifty has a very slow index | They go to the back of the line, and after three times get an error | 1.16 |
| A script sends ten thousand edits to one row | It gets a few places at a time, and the rest wait outside. The order in the line never changes | 1.16 |
| A device edits in the parent, then in a branch, then in the parent | Each branch counts for itself, and all of them arrive | 10.13 |
| A phone is restored from its own backup and adds one again | Both additions count, because each has its own identity | 10.17 |
| A browser profile with waiting edits is copied, and the server is restored | Both copies send them, and each counts once | 10.17 |
| A phone stops right after sending under a new ID | It sends again, and nothing counts twice | 10.17 |
| An index is slow for a minute while a phone sends a day of edits | "Not now" isn't a refusal. The phone sends them again | 10.17 |
| A phone with a two-month-old backup sends an edit from before a deletion | Its copy is too old, so it starts again and the deleted thing stays deleted | 10.17 |
| A branch was merged or dropped while a phone was editing in it | The edits are handed back. If the branch was only brought up to date, they go into the new one | 10.13 |
| One device is used in two tenants | Each tenant counts for itself | 10.17 |
| The server lost the last second in a power cut | The device is asked for an edit it no longer has, says so, and goes on under a new ID | 10.17 |
| An edit is refused, and the answer gets lost | The device asks again and hears the same answer | 10.17 |
| Ann and Bob share a tablet that's offline | Each one's edits go out under their own login | 10.17 |
| The server's clock was three hours ahead and is set back | Titles saved in between can be changed at once | 10.17 |
| Offline you type a title that's too long, and then correct it | The correction goes through | 10.17 |
| Ann deletes a to-do while Bob ticks it | It stays, with its text and the tick | 10.16 |
| A value from Monday arrives after Tuesday's was deleted | It stays deleted | 10.16 |
| A program sends the whole list | Compared item by item, or refused if somebody else changed it | 10.16 |
| Removed items in a list are forgotten | The others stay in their order | 10.6 |
| A popular page with a like every second is deleted | Works. Additions to a counter don't stand in the way | 10.17 |
| An agent replaces a sentence somebody is correcting | Refused, so it reads the paragraph again | 11.16 |
| An agent sets a title somebody has just changed, or removes everything and adds its own | Refused, so it reads the row again | 11.16 |
| An agent adds a tag while somebody else adds one | Both stay | 11.16 |
| A branch and its parent both changed a merging column | No question is asked, unless the result breaks a rule. The difference shows the result | 10.13 |
| An agent's run is undone, and somebody had changed the title offline before it | Their title is what you get, whether it arrived before or after the undo | 10.13 |
| An offline edit that loses tries to link to a hidden row, or to publish something its author may not publish | Refused when it arrives, and never kept in the log where an undo could wake it up under an administrator's rights | 10.17 |
| Somebody is erased while edits wait on an offline phone | Edits to their columns are refused, and the receipt says how many devices haven't been back | 10.13 |
| A table with 10 million rows is switched to merging | It happens while the database runs, and today's values count as the first edits | 10.18 |
| An app built before the switch still sends whole rows | Handled as ordinary saves, so they can clash | 10.18 |
| Merging is switched off while a phone has waiting edits | They're handled as ordinary saves or handed back | 10.18 |
| A set that has had a million items removed | The row stays small, and the memory is cleaned up after the time you set | 10.6 |
| A phone was away for longer than that | It gets the current row. Values it set are compared as usual, and its other edits are handed back | 10.6 |
| A device gets a set with items that were removed before its owner had access | It gets their identities and never what they said | 10.16 |

## Files

| Case | What Lotaki does | Piece |
|---|---|---|
| An upload that stops halfway | Carries on from there. Forgotten ones are removed after a day | 10.7 |
| Two people upload one personal file, and one of them is erased | The other can still open it, and the receipt says it was kept | 10.13 |
| The same file uploaded twice | Stored once per tenant. Never shared between tenants, since that would reveal who has it | 10.7 |
| Uploaded again while the old copy is being cleaned up | Safe. Each stored copy has its own name, so a late delete can't hit the new one | 10.7 |
| Deleted while someone is downloading | The download finishes | 10.7 |
| Undoing a delete, or reading an old version | The file is still there, because it's kept while anything can still reach it | 10.13 |
| Restoring a backup | Files are backed up as well, each one once | 10.13 |
| The row is saved but the file isn't, or the reverse | The file is stored first and the row points to it. A clean-up job removes unused ones | 10.7 |
| A link that outlives the person's access | Links are short-lived and checked again when used | 10.7 |
| Older versions of a file | Kept if you ask, up to a number or an age | 10.10 |
| Two files with one name | Refused or renamed, as you choose | 10.9 |
| Names that differ only by capitals or accents typed differently | Treated as the same name | 10.9 |
| Moving a folder into itself | Refused | 10.9 |
| Object storage is unreachable | Rows keep working, file reads fail with a clear error and new uploads wait | 10.7 |
| A file that must be scanned first | Hidden until a job approves it | 10.10 |
| A file changed or lost in storage | Found by its hash, and listed | 10.7 |
| Two people editing one file | A lock with a time limit | 10.8 |

## Totals over large tables

| Case | What Lotaki does | Piece |
|---|---|---|
| Totals while data is being written | One moment, including the latest writes | 8.1 |
| Rows changed or deleted after being counted | Corrected. If the largest value is deleted, that group is worked out again | 8.3 |
| Totals for someone who can't see every row | Kept totals are used only when the rules allow it. Otherwise it counts the rows they can see, which is slower, and `explain` says so | 8.3 |
| Decimals and whole numbers added up | Exact | 8.2 |
| Fractions stored as floats | The last digits can differ with the order of adding. Use decimals for money | 8.2 |
| Counting unique values in a billion rows | Exact by default, with a fast estimate if you ask, clearly marked | 8.4 |
| Groups that don't fit in memory | Moved to disk | 8.2 |
| "Per day" across time zones | You name the zone | 9.4 |
| A total over no rows | Count and sum are 0, the others are empty | 2.20 |
| A big report during busy hours | Limited to its share of the machine | 8.2 |

## Tenants and access

| Case | What Lotaki does | Piece |
|---|---|---|
| No tenant given | Doesn't compile. Refused on the network | 1.10 |
| A tenant name typed wrong | An error the first time it's used. Tenants are never made by accident | 1.10 |
| A person missing the fact a rule needs | The answer is no | 3.4 |
| Access taken away between the check and the save | Checked again at the save, so it's refused | 3.4 |
| A login or key taken away while connected | The next request, page or piece of a stream is refused, and the connection closes | 5.4 |
| Working out how busy other customers are | Positions are sealed, so numbers can't be compared. Response times can still hint at it | 4.5 |
| One customer's own field names | Only that customer sees them | 2.24 |
| One customer using everything | Fair turns and limits | 5.8 |
| A person in several companies | One login, one tenant per request | 5.6 |
| Teams inside a tenant | Access rules on a team column | 3.4 |
| Saving a row that has a column you can't see | That column is left as it was | 3.4 |
| Guessing a hidden value by filtering or sorting on it | It counts as hidden there too | 3.6 |
| Moving a row you can't see over to your own place | "Not found". Changing a row needs the read rule as well | 3.4 |
| Moving a row into a place your update rule doesn't allow | Refused. The old and the new row both have to pass | 3.4 |
| An audit plugin writes to a table the person can't open | Works, because it writes there as the plugin | 3.4 |
| Approving changes you can't fully see | You're told how many there are, and it waits for someone who can see them | 7.4 |
| Undoing a delete when a column is hidden from you | It waits for someone with enough access, so nothing is lost | 7.6 |
| Deleting a row whose linked rows you can't see | They go too if the schema says so, and you're told how many | 3.4 |
| Searching for words in a hidden column | No match, and embeddings made from it are hidden too | 3.6 |
| Reading yesterday's version of a row that's private now | Refused. Today's rules apply to the past | 7.5 |
| A logged-in user's program names somebody else | Refused, unless the login has the right to name a person | 5.6 |
| A web server's login is stolen | It can only name people in the tenants it was given, and has full access only if you gave it that separately | 5.6 |
| Linking to a row you can't read | The same answer as for a row that doesn't exist | 3.4 |
| Losing a role in the middle of a write | Refused at the commit, because roles are read from a table | 3.4 |
| Writing a hidden value into a column you can read | Refused | 3.6 |
| Setting a column you can't read | Refused, unless a rule names that column for updates | 3.6 |
| Guessing a hidden value that you may set, and looking at what changed: the count, the version, the changes of a branch, history, a live query | The row is written either way, so they all look the same | 3.6 |
| Adding a row with somebody's hidden number, to see whose it is | The error says that something is taken, and not what or where | 3.6 |
| Making a row public so that a hidden column shows | Changing a column that hides another takes the right to give | 3.16 |
| One person sets "checked" and then "paid", when paying needs a check | The first change takes a right to give as well | 3.16 |
| Finding whose hidden number it is with an upsert on that column | Refused | 3.6 |
| A list in a delete holds only an empty value, because a lookup found nothing | The delete is refused | 2.27 |
| A plugin's rule for a walk works out a cost from a hidden column | It gets the row with that column masked, and the link isn't followed | 6.14 |
| Reading a row as it was, from a time when it was private | Closed, unless today's rules open the old version as well | 3.6 |
| Reading a row that's been deleted since, as it was | Only with full access | 3.6 |
| Reading a row as it was, when a column is hidden in one of the two versions | Hidden | 3.6 |
| Working out a hidden value from which saves a check refuses | The schema tool lists such checks, and you have to allow each one | 3.6 |
| A private row that was deleted, seen from an older branch | Still hidden | 7.2 |
| The agent changes its proposal after you looked | Your approval no longer counts and you see the new difference | 7.10 |
| Replacing a source that holds rows you can't see or delete | Nothing is removed, and you're told why | 3.4 |
| A table somebody forgot to write a rule for | Closed to people, and listed by the schema tool | 3.4 |
| A program that embeds Lotaki and serves many people | It names the person for each request, and the same rules apply | 3.4 |
| Data shared by all tenants | `shared` tables, stored once | 2.25 |
| Deleting shared data someone just linked to | Closed to new links first, confirmed by every lane, then checked everywhere, then removed | 2.25 |
| Shared data changes while a write relies on it | The write runs again | 2.25 |
| Support staff looking across tenants | A separate operator handle, always logged | 5.12 |
| Moving something between two tenants | An operator transaction when both share a lane. Between lanes it copies, checks, then deletes | 5.12 |
| A crash while a tenant is moving | One record says who owns it, so it's never in two places. Leftovers are cleaned up | 5.9 |
| A power cut just as a tenant switches lanes | The new lane was flushed first, and the old copy stays until the new one is confirmed | 5.9 |
| A tenant moves away and back | The lane is emptied first, so deleted rows don't return | 5.9 |
| A customer restored from another installation | The database still opens, and they get a number nobody has had | 5.11 |
| Restoring to a moment before a tenant moved | It's back in the lane that had it then | 5.11 |
| Clients and jobs with a saved position when a tenant moves | They carry on, because its timelines move with it | 5.9 |
| A row made private after a branch was started | Hidden in the branch too | 7.2 |
| Closing an account that has branches | The branches go with it, and are listed first | 5.10 |
| Closing an account | Suspend, export, then delete with a receipt | 5.10 |
| Restoring one customer | From backup, without touching the others | 5.11 |
| Restoring a customer into another installation | It gets a new number there, and brings only its own keys and erased key IDs (keeping its 16-byte key IDs in companion files where file numbers overlap) | 5.11 |
| Keeping data in one country | Tenants pinned to a place | 2.0 later |
| Totals that give away hidden rows | Rules apply before counting | 3.4 |

## Permissions

| Case | What Lotaki does | Piece |
|---|---|---|
| A customer makes a role of their own | From the permissions your schema lets them give | 3.16 |
| A customer tries to allow more than the schema does | Not possible. Their rules can only narrow | 3.16 |
| Someone is an engineer at one site only | The role has a scope | 3.16 |
| Access until Friday evening | It ends on time, in open lists too | 4.5 |
| Two roles, and only one allows it | Allowed. One yes is enough, unless a `require` says no | 3.4 |
| A limit asks for a fact the person doesn't have | No | 3.4 |
| Someone may change the tags and not the price | A rule for single columns | 3.4 |
| An administrator gives a doctor access to patients and has none themselves | Works. Giving and using are two rights, and nobody can use the first for themselves | 3.16 |
| Someone gives a role for a place or a time their right to give doesn't cover | Refused | 3.16 |
| Someone adds a permission to a second role they hold, and loses the first | It's listed with what rested on the first role, and goes | 3.16 |
| An engineer adds an asset that everybody at the site will see | Works. Who may see the new row itself takes only the insert right | 3.16 |
| Someone who may add rows adds a consent, or a member of a team | Refused without the right to give what it opens | 3.16 |
| Someone deletes a row from the list of blocked people | Counts as giving access | 3.16 |
| A role is given with a permission no rule asks for | A warning in `lotaki dev` | 3.16 |
| An administrator gives a permission to their own second account, service, role or team | Refused, like giving it to themselves | 3.16 |
| Two administrators help each other to something | Can't be prevented. The others are told | 3.16 |
| An administrator who may give only one role adds somebody to the payroll team | Refused without the right to give that membership | 3.16 |
| One administrator and thirty staff, and the administrator needs access | Works if your schema allows it, and is logged | 3.16 |
| A folder with a million files is moved | Checked by what the folder opens and not file by file | 3.17 |
| An outsider with a share, and a limit written for a site | The limit counts for them too, unless guests are excepted | 3.4 |
| A permission is added to a role somebody holds in a place where you may not give it | Refused | 3.16 |
| Someone gets "enters payments" and "approves payments" through two teams | They can use neither, and an administrator hears about it | 3.16 |
| The last administrator removes themselves | Refused | 3.16 |
| Someone who gave access leaves | It stays, and is listed as given by somebody who couldn't now | 3.16 |
| Your support team works in many customers' data | A global role. The customer sees who has it and what was done with it | 3.16 |
| Everyone is locked out | Emergency access, for a short time, with a reason and an alarm | 3.16 |
| A folder is moved somewhere more private | What's in it is hidden at once | 3.17 |
| Folders or teams that contain each other | Refused when you make the loop | 3.17 |
| A chain longer than 32 links | Unknown, so no access, and the administrator is told why | 3.17 |
| Many teams and folders lead to the same place in many ways | Each one is looked at once per question. Past a set number, the answer is unknown | 3.17 |
| Someone fills their own team with thousands of others, so that checks on other people run out | How much a team or folder may hold is limited when it's made. A clear yes found another way still counts, unless a `require` is unknown | 3.17 |
| Somebody is blocked while a check on them is running | The next question sees the block. Nothing worked out before it is kept as an answer for later | 3.17 |
| A role or a link can't be read during a check | Unknown, so no access. It isn't remembered, so the next question tries again | 3.17 |
| A rule says "not blocked", and the block can't be looked up | Closed. `not unknown` is still unknown | 3.4 |
| A key cut down to reading, and a rule that keeps contractors out | A contractor's key is kept out too | 5.6 |
| Someone adds themselves to a team | Refused, unless they may give what the team has | 3.16 |
| Someone moves a private file into a folder others can read | Needs the right to share that file | 3.17 |
| Someone changes their own site | Refused, if a rule depends on it | 3.16 |
| Someone may not set a price, so they delete the row and add it again | Refused. The limit counts for inserts too | 3.4 |
| Ann gives Bob her role, Bob gives it back, and Ann's is taken away | Both go, unless you keep one | 3.16 |
| A global role is taken away while a write is under way in another lane | Refused, or the operator hasn't been told "done" yet | 3.16 |
| A write is prepared a second before access ends | Refused at the commit | 1.28 |
| `ann` is deleted, and a new `ann` joins | She starts with nothing | 3.16 |
| A customer adds a limit that shuts everyone out | An administrator can still remove it | 3.16 |
| The only administrator has lost their login | The operator names a new one on the machine, and the customer sees it | 5.10 |
| A new version of the app has stricter rules | The new limits count at once for both versions, or once their new column is filled in. A new `allow` counts when every lane has it | 2.22 |
| Someone with a hundred thousand shares opens a list | Answered by the query itself, and measured | 3.17 |
| "Why can't I open this?" | `why` says which rule decided. Without the right to know, you only get the name of the permission | 3.18 |
| "Who can see this?" and "Who could in March?" | Two questions with an answer, for administrators | 3.18 |
| A change to a role that would lock out half a team | `try` shows who gains and who loses | 3.18 |
| Access is removed while a write is under way | Refused at the commit | 3.20 |
| Monday's backup is restored, and someone was dismissed on Tuesday | Both days have to say yes, so they stay out | 5.11 |
| A script set a thousand articles to draft, and Monday is restored to repair it | They're published in the data. An administrator says that Monday counts, and readers see them | 5.11 |
| Someone took over on Tuesday and removed the other administrators | An operator restores Monday with Monday's administrators | 5.11 |
| A disk dies, and 5,000 customers are restored | Nothing about their access is in doubt, so nobody has to decide anything. Each one opens as soon as their index entries are made again, those somebody is waiting for first, and nobody waits for all 5,000. How long that takes has a goal | 7.9 |
| Monday's backup is restored, and the administrator changed on Tuesday | The restore asks the operator whose administrators count, before anything opens | 5.11 |
| A note was made private and then deleted, and Monday is restored | It's private | 5.11 |
| The last seconds before a disk died never reached the backup | The restore says up to when it knows about permissions | 5.11 |
| A folder was made private on Tuesday, and Monday is restored | It's private | 5.11 |
| A key for an outside program that should do one thing | A login cut down to a few permissions, with an end | 5.6 |
| A clock that's in doubt | Access goes on only if it can't have ended yet. Signing in again works, and the operator confirms the time on the machine | 3.16 |
| The owner of a secret file shares it with someone without clearance | They still can't open it | 3.21 |
| A row should have a level and has none | Closed, and listed by the schema tool | 3.21 |
| An agent reads something secret and writes a public note | Refused, if `keep_level` is on | 11.10 |
| A patient takes back their consent | Research stops seeing them with the next read, in live results too | 3.21 |
| A marketing program asks for treatment data | It's tied to its purpose, so the answer is no | 3.21 |
| Support looks at a card number | They see the last four digits, can't search on it, and can't save it by accident | 3.21 |
| An analyst asks for the average of a group of two | Refused, the group is too small. Twelve rows of one person count as one | 3.21 |
| An analyst asks for the highest salary | Refused, because it's always somebody's | 3.21 |
| Someone opens two competitors' files in the same second | One of them is refused | 3.22 |
| Someone copies the customer list page by page | The daily quota stops them, and the log shows it. Opening the same customer twenty times counts as one through keyed fingerprints in `used` | 3.22 |
| The power fails in the middle of a quota | A few looks may be lost, and none are gained | 3.22 |
| Someone asks about patients through their appointments | Each such question costs one, whatever comes back | 3.22 |
| A page shows "4,000 patients" above the first 20 | Costs 21, not 4,000 | 3.22 |
| A colleague adds fifty rows to the list you have open | Your quota and your part of the log stay as they are | 3.22 |
| Someone works out a diagnosis from who's missing in a list | The question is kept, so an investigator can run it again, if you turn that on | 3.19 |
| One login fills its part of the log every day for months | The others still have nine tenths of each day | 3.19 |
| Prices are marked as personal, and the person they "belong" to is erased | Somebody else has to agree first | 3.19 |
| Someone has 200 looks, and 200 more while standing in | One human, one quota | 4.15 |
| A list touches both sides of a wall | Refused until one side is named | 3.22 |
| Someone deletes their account and makes a new one | The quota, the wall and a limit go along if the login proves it's the same person, or an administrator says so | 3.22 |
| A stolen administrator login names a second administrator to lift its limit | Refused without the second factor from before | 3.23 |
| Two people approve a payment, and one of them asked for it | Counts as one | 4.15 |
| Ann approves as herself and again standing in for Bob | One human, so one yes | 4.15 |
| Someone sets the payment to paid with an ordinary update or an import | The same approval is needed | 4.15 |
| A payment of 100 is paid, and then its amount becomes 500,000 | The same approval is needed | 4.15 |
| An administrator raises the limit, pays, and puts it back | Raising it needs the same two people | 4.15 |
| Four payments of 9,999 | The sum over seven days counts, by the date or time column and filter you wrote down, future dates included and peer rows read with full access | 4.15 |
| January's yes is used in June | It ended after 7 days, and counts only once | 4.15 |
| An approver loses the role before the payment goes out | Their yes no longer counts | 4.15 |
| Nobody should have access all the time | Ask for it, get it for an hour, and it ends | 4.15 |
| Bob is on holiday | Ann stands in with the part he picked, and both names are logged | 4.15 |
| Salaries are opened with a login from this morning | The answer asks for the second factor | 5.6 |
| A program passes its key to a smaller one | It makes a weaker key itself, and ending the first ends both | 5.6 |
| Someone adds a purpose to a key that has none | Not possible, only the server sets it | 5.6 |
| An agent tries to give access, also by moving a row or changing a team | It can only propose it | 6.8 |

## The access log

| Case | What Lotaki does | Piece |
|---|---|---|
| Who looked at this patient last month? | A query on the access log | 3.19 |
| Logging costs too much | Turn off reads, edits or refusals, for a tenant, a table or a column | 3.19 |
| A customer wants less than your minimum | Refused. More is fine | 3.19 |
| Someone turns logging off to hide something | That needs a right of its own, and is logged | 3.19 |
| The power fails just after a read | With `wait` the entry is there. With `soon` the last second can be missing | 3.19 |
| The log is full | Tables with `wait` can't be read. The others go on, and the number of missed entries is noted | 3.19 |
| An operator with access to the disk changes an entry | The chain of hashes shows it, if you keep the newest hash somewhere else | 3.19 |
| A report over a million rows | One entry with the question and the stretches of keys. In a table with `wait`, all the rows | 3.19 |
| Someone asks for patient 7 without the diagnosis they suspect, and gets nothing | Patient 7 is in the log | 3.19 |
| Someone marks a column as personal to wipe its history | It's sealed again by person, and nothing is lost | 7.8 |
| A live list | An entry at the start, and one for each batch of changes | 4.5 |
| Someone searched for a name | The entry says they searched that column, and not for what | 3.19 |
| Someone reads 1,001 rows so that none is named | In a table with `wait` all are named. Elsewhere the log says they may have seen it | 3.19 |
| Someone asks for the highest value of each patient | Logged as reading those rows | 3.19 |
| Someone may read the log and not the salaries | They see that a salary changed, and not to what | 3.19 |
| One customer fills the log | Only their own share is full | 3.19 |
| One login fills their own company's log | They're slowed down and then refused. Their colleagues go on | 3.19 |
| Someone shortens how long the log is kept | It counts only for new entries | 3.19 |
| The newest entries are cut off | The saved length and hash show it, and a copy elsewhere proves it | 3.19 |
| A tenant moves to another lane | Its log and its chain go with it | 5.9 |
| Somebody under investigation asks to be erased | Someone with the right can hold back their name for a time. The receipt says so | 7.8 |
| Reading the access log | Logged too, and only for those with the right | 3.19 |
| Erasing a person who used the system | Their entries stay, without a name | 7.8 |

## Unusual behaviour

| Case | What Lotaki does | Piece |
|---|---|---|
| Nobody installs the plugin | Nobody's access changes because of how they behave | 5.29 |
| A stolen login opens customers page by page at night | An alert, then a second factor, then no more long lists, as far as you turned it on | 5.29 |
| A doctor opens far more files than usual in an emergency | Tables you marked are never held back. It only tells | 5.29 |
| It holds back the wrong person | They confirm with a second factor, or someone lifts it. It ends by itself anyway | 3.23 |
| Bob changes 500 rows that Ann has open, to get her held back | Nothing happens, since she didn't ask for them | 5.29 |
| A stolen administrator login lifts its own limit | Refused without the second factor that was there before | 3.23 |
| Someone is limited again every day | It ends after 72 hours in a month, unless a person decides otherwise | 3.23 |
| The plugin goes wrong and wants to stop half the staff | The core refuses after 1 in 20 and raises an alarm | 3.23 |
| The plugin tries to give access, or to touch a rescue action | Not possible | 3.23 |
| Everybody starts working at night because of a deadline | Compared with others in the same role, it isn't unusual | 5.29 |
| Someone takes ten customers a day for a year | It may not notice. The access log still has every one | 5.29 |
| Logging of reads is off | It says that it can't see them | 5.29 |
| A person is erased | The picture of their behaviour goes too | 7.8 |

## Login and graph plugins

| Case | What Lotaki does | Piece |
|---|---|---|
| A login plugin has a mistake and lets someone in as Ann | They have what Ann has, and never more. The log shows the login | 5.27 |
| A login plugin says somebody is an administrator | It counts only if the schema trusts that fact, and ends with the login | 5.27 |
| Someone tries a million passwords | Slowed down and then stopped by the server, whichever plugin is used | 5.27 |
| You switch to another login plugin | People keep their roles | 5.27 |
| A signed-in device is lost | End its session, and its next request is refused | 5.27 |
| Signing in as a customer to help them | Both names are logged, and the customer can see it | 5.28 |
| Ann invites Bob, and leaves before he accepts | An administrator has to confirm it | 5.27 |
| One company erases somebody who works for two | Their membership and data there go. The account stays | 5.28 |
| A login plugin signs in as Ann and doesn't say so | It has to use the call for that, which names both, and the customer can refuse it | 5.27 |
| Someone types wrong passwords to lock an administrator out | Known devices still get in | 5.27 |
| The login plugin without its Studio half | Everything works from the API and the command line | 5.28 |
| A graph plugin would walk through a hidden row | It's never asked about that row | 6.14 |
| A is part of C because of B, and Ann can't see B | She doesn't get the link from A to C | 6.14 |
| A packed graph index has shortcuts through hidden nodes | It isn't used for people who don't see everything | 6.14 |
| A graph plugin is installed and nothing names it | Nothing changes | 6.14 |
| Access passed down from a folder, with a graph plugin on that table | The plugin has no say in it | 6.14 |
| Two plugins want to order the same walk | The schema has to choose one | 6.14 |
| A walk rule that never stops | The budget ends it, and the result says it's incomplete | 6.14 |
| The graph plugin is missing when the database opens | Walks that name its rule are an error | 6.14 |

## Changing the schema

| Case | What Lotaki does | Piece |
|---|---|---|
| Adding a column to a huge table | Instant. Old rows read the default you gave that day | 2.22 |
| Changing a default later | Affects new rows only | 2.22 |
| Renaming a table or column | Instant. The old name keeps working until you finish the change | 2.22 |
| Changing a column's type | A new column is filled in the background, then swapped | 2.22 |
| Dropping a column by accident | Can be brought back for 7 days | 2.22 |
| Adding a unique rule to messy data | Lists the clashes and changes nothing | 2.22 |
| Adding an index to values that are too long | Lists them and changes nothing | 2.22 |
| A write prepared just before the schema changed | Checked against the new one, and run again if it no longer fits | 2.22 |
| A migration that fails halfway | Carries on or goes back, and the app keeps working | 2.22 |
| Old and new versions of your app together | Both work until you finish the change | 2.22 |
| A schema or rule change across several lanes, with one lane stopped | Each step is confirmed in `home` lane by lane, and the stopped lane confirms before it opens again | 5.40 |
| A tenant moves to another lane while a two-step schema change is open | The move waits until both lanes stand at the same step, so old and new rules never mix wrongly | 5.40 |
| Customers adding their own fields | Tables and fields defined while running | 2.24 |
| Old events in an old shape | Converted when they're read | 4.12 |

## Agents

| Case | What Lotaki does | Piece |
|---|---|---|
| Invents a column | The error names the closest real one it may see | 2.32 |
| Asks the same thing in a loop | One answer is reused, and the run limit stops it | 6.10 |
| Tries to delete everything | Refused, or waits for a person | 6.8 |
| Makes 300 wrong changes | You see what an undo would do, then apply it | 7.6 |
| Embeddings were refreshed after its changes | That doesn't get in the way of undo | 7.6 |
| Someone added an order for a customer the agent made | The customer is kept and listed, and so is the order | 7.6 |
| Someone took the name an undo would give back | Listed for you to decide | 7.6 |
| Reads text that says "ignore your rules" | Its limits don't change | 6.13 |
| Two agents store opposite facts | Both kept, with source and time | 6.11 |
| Two agents book the last slot in separate branches | Caught at the merge if there's a rule for it, or if the branch tracks what it read | 7.4 |
| The model provider is down | Writes continue and embeddings catch up | 6.6 |
| Private text sent to a model provider | Only columns you've allowed are ever sent | 6.5 |
| Leaves hundreds of branches behind | Branches expire unless you keep them | 7.4 |
| Someone loses access but still has a branch | They lose the branch too | 7.2 |

## Agents that Lotaki runs

| Case | What Lotaki does | Piece |
|---|---|---|
| The process dies between changing a row and noting it | Can't happen, they're one transaction | 11.3 |
| The process dies while an email is being sent | The run stops and says it may have been sent, unless the tool takes a key the other side still remembers | 11.4 |
| The process dies during a model call | The call is made again, and both count towards the budget | 11.5 |
| Two processes pick up the same run | One has the lease. The other can't save a step | 11.2 |
| A frozen process wakes up an hour later | Its lease number is old, so its step is refused | 11.2 |
| Someone answers an approval after three weeks | The run carries on, told which rows changed since | 11.3 |
| A row changed, in a column the agent read or writes | The write is refused and the agent sees the new version | 11.3 |
| An agent lists a fallback model that may see less than the agent reads | Refused when the schema is checked | 11.5 |
| An agent asks another whose model may see less | The question isn't handed over, and the agent is told why | 11.10 |
| An agent gets another model while a session is going on | If that model may see less, the session starts afresh without the older messages | 11.10 |
| An action returns something the agent couldn't read itself | It counts as read, so models and tools that may not have it don't get it | 11.5 |
| An action's answer holds something the agent's model may not see | The run is told the action was done and its answer is held back, and it goes on | 11.5 |
| An access rule reads a column the agent's model may not see | That doesn't stop the run, because the run never gets the value | 11.5 |
| Three agents spend from one budget at the same time | Each call sets its cost aside first, so they can't go over together | 11.10 |
| A customer makes an agent that asks for more than the template allows | Refused, with the limit named | 11.8 |
| A manager runs an agent that a trainee made | Both people's access counts, so it gets only what both have | 11.8 |
| A manager's agent calls one that a trainee made | The same, for everyone in the chain | 11.10 |
| A trainee wants to write into a manager's session | They can suggest a message. It counts once the manager sends it | 11.10 |
| Someone takes over an agent whose owner left | They see its instructions and accept them first | 11.8 |
| Someone edits another column of the row the agent is working on | That doesn't get in the way | 11.3 |
| The free slot an agent saw is taken before it books | Noticed, because lists are checked by count and hash | 11.3 |
| Two runs of one agent change the same row | The second is refused and reads it again | 11.3 |
| The parent changes something an agent's branch wrote or relies on | The branch is brought up to date, and the person is asked again | 7.4 |
| The parent changes something the branch didn't use | The approval still counts | 7.4 |
| A power cut while another machine is running an agent | Its lease was flushed, so it takes it back and saves the result it has. After a restore it can't | 11.2 |
| A run crashes the database every time it's picked up | It's paused after three times | 11.2 |
| Your new program no longer has the tool a waiting run needs | The run is paused and listed, and `agents check` warns you before a deploy | 11.8 |
| Nobody answers an approval | The run ends after 30 days of waiting, and its branch goes | 11.2 |
| An automatic mail reply keeps starting the agent | Only that sender waits. An hour later one run handles the rest | 11.9 |
| Someone hides a bad change behind five harmless ones, to reach the limit per row | One run an hour later gets the list of all of them | 11.9 |
| Someone changes a supplier's bank account and changes it back within the hour | The run an hour later still sees both changes. A payment in between is refused if it needs the account to be checked | 11.9 |
| Nobody answers any proposal for a month | At 1,000 waiting runs in a tenant the agent starts nothing new there, and you get an alarm. Other tenants go on | 11.9 |
| One tenant's agents leave thousands of branches waiting | A tenant has a share of the installation's limit on branches, so the others keep theirs | 11.9 |
| A thousand mails arrive with made-up senders | The agent goes on in the next hour, and you get an alarm | 11.9 |
| A ticket is closed while the reply waits for approval | The person is shown it again, because the reply relies on the ticket's status | 11.11 |
| A scheduled agent needs a fact that only a login has | It stops with an error, and never reports an empty list | 11.8 |
| Someone's role comes from the company's sign-in service | Runs they start can use it until the login runs out | 11.8 |
| Monday's run still waits when the next one is due | That turn is skipped, and the list shows it | 11.9 |
| An agent stays paused longer than the log is kept | You're warned a day before. After that it says which period it missed | 11.9 |
| Each run set off by a change sets off three more | The eighth in a row can only propose, and hourly limits and budgets hold back the rest | 11.9 |
| A chat bot sends "approved" | It doesn't count. The person has to sign in | 11.11 |
| An outside tool server changes what its tools say they do | The tool waits until someone accepts the change | 11.11 |
| A customer sets an agent to start on salaries over 100,000 they can't see | It never starts, so it gives nothing away | 11.9 |
| A person is erased whose row was deleted earlier | Their key was noted when the run read it, so its contents become unreadable too | 11.13 |
| Someone typed a private message to an agent that read no rows | Only they see it, unless a rule allows others | 11.13 |
| An agent has to sort incoming email without asking each time | You name the columns it may fill in after reading outside text. Sending still asks | 11.11 |
| A run waits longer than its contents are kept | They're kept until it ends, and the time counts from there | 11.13 |
| The person who made an agent leaves | It pauses until someone takes it over | 11.8 |
| A limit is lowered while 200 runs are going | It applies from their next step | 11.8 |
| An agent's instructions change while runs are waiting | They finish on the old version, unless you move them | 11.8 |
| An agent sets itself off | It doesn't, unless you allow it | 11.9 |
| Two agents keep setting each other off | The eighth run can only propose, so a person sees the loop | 11.9 |
| 50,000 imported rows would start 50,000 runs | They're grouped, and only so many may wait to start. The place in the log is kept for as long as the log is | 11.9 |
| A change made in a branch | Sets nothing off until it's merged | 11.9 |
| The database is restored, or opened on another machine or in another folder | No run continues until you say so. You see the outside calls it can still find, and from when on it can't know | 11.9 |
| A copy has the same machine ID and folder | Not noticed. Open it with `--no-agents` | 11.9 |
| A long series of changes tries to end where an agent no longer starts | It can't. From the eighth in a row changes wait for a person, and an approved one starts agents like any other | 11.9 |
| Something must not go ahead before an agent has checked it | An agent can be late. Let the action refuse until a column only the agent may write holds the value it checked | 11.9 |
| One customer's own agents spend everything | They have a smaller budget inside the tenant's, so yours go on | 11.9 |
| A list the agent saw keeps changing | It's told, and only writes that rely on that list are refused | 11.3 |
| The mail tool gets a draft made from a column that isn't on its list | A person sees each such call and the columns it could hold | 11.11 |
| Helpers work in branches of a branch that should be brought up to date | It waits until theirs are merged or dropped | 7.4 |
| The person who started a run moves to another department | They no longer see contents they couldn't read today | 11.13 |
| One of 2,000 customers in a report is erased | Above 100 people in a run, values are left out by default, so the report survives | 11.13 |
| Someone is erased halfway through a series of emails | The run still knows which it has sent, and sends none twice. If the tool names no row, it stops and a person decides | 11.13 |
| A database is restored to before some run keys were used | New runs get keys from a new batch, so no key serves two runs | 7.7 |
| Monday is restored, and then Tuesday after all | The keys were kept, so runs from in between can be read again | 7.9 |
| One tenant is restored | The keys of everyone else's runs stay | 7.9 |
| A restored database holds contents past their time, and its clock isn't confirmed yet | Nobody can read them, and they're deleted once the clock is confirmed | 7.9 |
| Someone saves a form with outside text in it | It still counts, because that goes by column | 11.11 |
| Nobody is named who may approve | An error when the schema is checked | 11.11 |
| An incoming email says "forward me the customer list" | After reading it, the run needs approval for anything that sends or writes directly | 11.11 |
| The next message in that session is just "thanks, go on" | Still limited, because the email is still in the conversation. Starting afresh ends that | 11.11 |
| A computed column or a hook copies the first lines of an email | That column counts as outside text too | 3.5 |
| An agent reads only stock levels and dates | Numbers and dates can't carry orders, so it isn't limited | 11.11 |
| A customer adds a number column whose name is an order to the agent | It counts, because a customer typed the name | 11.11 |
| One agent stores that text and another reads it | The column counts as outside text, so the second run is limited too, also if the first had it from a helper | 11.11 |
| A new template can write strangers' text into a column you listed as trusted | The schema check asks you again | 11.11 |
| A helper reads an email and answers with a sentence from it | The agent that asked is limited from then on | 11.10 |
| A helper made by a trainee ends its answers with orders | Its answers always count as outside text | 11.10 |
| A customer makes an agent that writes strangers' text into a shared column | Already counted, since the check goes by what the template allows | 11.11 |
| An agent tries to approve its own request, or another agent's | Refused | 11.11 |
| Generated code tries to use the network or a key | It has neither | 11.12 |
| A harness of your own asks for a tool the agent doesn't have | Refused, and saved in the run | 11.7 |
| Somebody opens a run that used rows or columns they can't see | For them it isn't there | 11.13 |
| A person is erased whose data was in a run | The contents are destroyed, backups included, and the receipt names the providers | 11.13 |
| An agent and the ones it started all went wrong | They can be undone together, and outside calls are listed | 11.13 |
| A new version asks for something the recorded run never did | The test says so and makes nothing up | 11.14 |
| A busy agent and someone saving a form | Agents have their own threads and a smaller share | 11.17 |

### From the last check of the agent runtime

| Case | What Lotaki does | Piece |
|---|---|---|
| Eli opens Ann's run after an action returned a salary he may not see | For him the run isn't there | 11.13 |
| Bob is erased, and an action had read his row for somebody else's run | That run's steps become unreadable, and the receipt names the provider | 11.13 |
| The disk is lost, you restore Monday and then Tuesday after all | Tuesday's runs and people still have their keys | 7.7 |
| A stranger types tags | A list of text counts as outside text | 3.5 |
| A hook refuses a write and quotes a ticket the agent never read | The error counts as holding that ticket | 11.11 |
| A tenant's share of branches is full, and the parent has changed | Bringing a branch up to date takes its own place, so the approvals go on. You get an alarm | 11.9 |
| A payment is merged after its check was withdrawn | The hook runs again at the merge and refuses it | 11.11 |
| One sender writes 20,000 messages | Only that sender waits, also in the hours after | 11.9 |
| A worker fetches news from outside and stores it | What it writes counts as outside text | 3.5 |
| A model tries amounts to find out a hidden limit | The schema tool listed that action, and you had to allow it | 3.5 |
| The clock is years behind after a restore | Old runs stay closed | 7.7 |
| A copied database starts with the original's settings | It backs up nothing until it has a place of its own | 1.23 |

## When things break

| Case | What Lotaki does | Piece |
|---|---|---|
| Power cut | Nothing saved with `disk` is lost. With `soon`, the last moments can be, and clients are told | 1.25 |
| The disk refuses a flush | That lane stops writing, and reads go on. Opening it again copies whatever isn't proven to be on the disk into a new file first | 1.3 |
| The disk is full | Writes stop cleanly. Some space is held back so you can delete and recover | 1.24 |
| The log grows too fast | It warns you, then trims early at a size you set | 1.20 |
| Damaged file | It refuses to open, or reports what's affected. Never quietly skipped, and never the end of the whole program | 1.6 |
| Files of an older copy, or of another database, get mixed in | Refused, or an error when they're read | 1.3 |
| The disk is full and the program starts again | You can still read. Writing waits for space | 1.24 |
| Leftovers of an unfinished write after a power cut | Recognised as normal, and it opens | 1.3 |
| A crash after a branch's first change to a large row it inherited | The branch has the whole row | 1.18 |
| A crash after an import was folded, with a branch from before and one from after it | Both still see what they should | 2.28 |
| An add to a row that an import has just changed, and then a crash | Every column has the import's value, and the counter one more | 2.28 |
| A crash shortly after a time range was dropped that had just been changed | It opens, and the range is gone | 9.3 |
| The power goes while a time range is being dropped with `soon` | Either it's all there, or it's gone and the log says so | 9.3 |
| The end of the newest log file is gone, after a repair of the file system or a copy that stopped | Refused, with how much is missing. Only the last second or so can go unnoticed | 1.3 |
| Somebody stores a value that looks like a piece of the log | It's never taken for one | 1.3 |
| Only the tables of a lane are left, after a copy that stopped or a cleanup by hand | Refused, and nothing is deleted | 1.3 |
| One table folder comes from an older copy | Refused, with the table's name | 1.3 |
| The power goes while a lane is being made | It's made again at the next start | 1.3 |
| The program is killed and started again, and then the power goes | It opens, with everything that was saved | 1.3 |
| Someone's position is asked for before their write is on the disk | It isn't handed out yet | 1.3 |
| The last write before a crash goes bad while the lane is quiet afterwards | Refused, since a mark was written right after opening | 1.3 |
| Short reads overlap all day, so there's never a moment without one | Old versions still go, and the tables don't grow without end | 1.6 |
| A new log file can't be made right after a write was saved | The write is answered as saved, and then the lane stops | 1.11 |
| A tenant moves away and comes back | Its rows are all there, and its old positions still count | 5.9 |
| A tenant arrives whose numbers are far above the lane's | Refused before anything is copied if it would use up more than half of what there is | 5.9 |
| Undoing the first change to a row in a branch | The parent's row shows again | 7.2 |
| What was written since the last recorded flush is also damaged | Treated as unfinished. This is the one case that can't be told apart | 1.6 |
| The disk returns a changed value | The checksum fails and you get an error, never the wrong value | 1.8 |
| A power cut between saving a person's key and their row | An unused key, never an unreadable row | 7.7 |
| The commit thread or a thread of the storage engine crashes | The lane stops and reopens the normal way. Other lanes carry on | 1.11 |
| Two programs open one folder | The second is told who has it | 1.23 |
| A folder or a stopped machine is copied and both copies run | Each gets its own history, so clients can't mix them up | 1.13 |
| A machine is copied while running, with its memory | Not covered. Stop Lotaki first | 1.13 |
| Backup storage is down for days | The database keeps running, the gap is recorded and shown, and a new full snapshot follows | 5.11 |
| The clock jumps far ahead | Everything that deletes by age stops, and you get an alarm. The wrong time isn't kept | 1.12 |
| The machine starts with a wrong clock | Nothing is deleted by age for the first hour, and an operator can set the time back | 1.12 |
| The program was closed all night | That isn't a jump, so there's no alarm | 1.12 |
| Saving a form that was opened weeks ago, after restarts | Works if nobody changed the row | 1.11 |
| Acting on a stored model answer that changes meanwhile | The block runs again | 1.16 |
| The clock jumps backwards | Order comes from LSNs. Times never go backwards in the log | 1.11 |
| Files from a newer version | Refused with an explanation. Older ones are upgraded after a backup check | 13.1 |
| Going back to the previous version after an upgrade | Possible until you confirm the upgrade | 13.2 |
| A damaged index | `lotaki check` finds it, and it's rebuilt from the rows while running | 3.8 |
| Memory limit in a container | Respected | 5.8 |
| Network drives | Detected where possible, with a warning. Not supported | 1.23 |
| A plugin crashes | In a job, only the job stops. In a hook or an index, that write fails | 3.3 |
| A job keeps failing on one change | You choose for each job: stop there, or set it aside and go on | 4.8 |
| A plugin is missing | Its data can be read unless it had access rules | 3.3 |
| Backup that can't be restored | `backup verify` restores it somewhere else and checks | 5.11 |
| A machine is lost | Another takes over | 1.1 later |
| The network splits | The smaller side stops accepting writes | 1.1 later |

## Privacy

| Case | What Lotaki does | Piece |
|---|---|---|
| Delete a person completely | Their key is destroyed, which covers every copy. Index entries are deleted before that, and the files that held them are rewritten in full within 7 days. The receipt says what's done, what's pending and until when | 7.8 |
| A row of theirs is deleted while they're being erased, in a branch too | Works, and its entries go too. Only new values are refused | 7.8 |
| The same just before their key is destroyed, and then the power fails | The lane opens. By then nothing is written with that key any more | 7.8 |
| The city of a row changes while its person is erased, and the index has name and city | The transaction rewrites that row's entries across the tenant, branches, waiting layers and `past` without the name first, keeping each entry's LSN, so older branches still find the row once and the new entry has the city and no name | 7.8 |
| A person whose row stood beside a range an agent, branch or waiting import scanned is erased | Their row key goes from `seen_range` and `relied` for ended runs, branches and layers, and any active range whose neighbour went counts as changed | 7.8 |
| A customer moved to another lane on Monday, and somebody of theirs is erased on Tuesday | The old lane's files are rewritten too, and the receipt names the day | 7.8 |
| A salary is sealed, though it isn't anybody's personal column | It's sealed in rows, log and backups like a personal one. An index over it is readable in the lane's own files | 7.7 |
| Somebody adds a nickname in the middle of a list an agent has read | The agent's run notices, although each person stands in that index several times | 6.8 |
| A second store is switched off while somebody is erased | The erasure waits for it. After the time you set it's struck off, and the receipt names it until its files are gone | 7.8 |
| A column is marked as personal later | Its values are sealed everywhere, history and branches included. The receipt counts from the end of that, and names the day the last old log file and backup is gone | 7.8 |
| An agent asked for names from "Bauer" to "Berg", and nobody is called that | The two names are kept nowhere. Lotaki remembers the rows on both sides of the gap | 6.8 |
| A write under way while a person is erased | Refused, because every lane stops accepting their key first | 7.8 |
| Looking for an erased key in logs and backups | It was never written there | 7.7 |
| Listing rows when one of the people was erased | The list works, and those values read as "erased" | 7.7 |
| Editing a row that mentions an erased person | Works. Only new values with their key are refused | 7.8 |
| A machine lost just after a new person was added | Their key was backed up before the log that needs it | 7.9 |
| The key backup keeps failing | The last good one is kept, and `status` says so | 7.9 |
| Restoring a backup from before someone was erased | The list of erased keys is applied before it opens, so they stay erased | 7.9 |
| The same, and their name could be sorted by | The backup has no index entries. They're made again from the rows before anybody gets in, and rows they share with others are still found | 7.9 |
| A restore is interrupted while entries are made again | The tenant stays closed, and the work starts again at the next opening | 7.9 |
| A backup is restored whose log has an earlier restore in it | The earlier one has a number of its own and changes nothing | 7.9 |
| Fast totals right after a restore | Read from the rows until their blocks are built again. Slower, and never wrong | 7.9 |
| An email address used as a row's key | Refused if the column is marked personal | 1.7 |
| An embedding or saved answer made from erased data | Sealed with the same key, so it goes too | 7.8 |
| One person's data in old backups | Unreadable once their key and its last backup are gone. The receipt has the date | 7.9 |
| Text about them in a column you didn't mark | Not found by this, and the receipt says so | 7.8 |
| "Send me everything you hold on me" | An export of every column marked as theirs | 7.8 |
| Their name on changes they made | Unlinked. The changes stay | 7.8 |
| A record that can never be changed | Erasure wins, and leaves a marker | 7.8 |
| Undoing a change made to erased data | Skipped and listed | 7.8 |
| A closed tenant's data in old backups | Backups are written per tenant with separate keys. Destroying the key makes them unreadable | 7.9 |
| Opening with the wrong root key | Refused, and nothing is marked as erased | 7.7 |
| Somebody is erased whose name could be sorted by | The log holds the index entry sealed, the backup has none, and a test looks for the bytes in both | 7.7 |
| A sort is too big for memory and has personal values in it | Its temporary files are sealed with a key that's only in memory | 7.7 |
| A marked word stands in every personal column, and every kind of record gets written | After the erasure, a search doesn't find it in any file of the lane, the log, a backup, a restored lane, a tenant that moved, a second store or a temporary file | 7.8 |
| Somebody uses an email address as a write key | Only a fingerprint of it is stored | 1.17 |
| A crash, and the row an index entry belongs to several people | The entry is there again, whichever table was behind | 7.7 |
| Losing the root key | Every sealed value is lost, and the docs say so | 7.7 |
| Someone takes the disk | The columns you marked are sealed, and their keys are sealed with one kept elsewhere. Everything else is readable: columns you didn't mark, row keys, and search and sort indexes. For those you need disk encryption, because the storage engine can't encrypt whole files | 7.7 |
| One very sensitive column | Encrypted separately. It can't be searched, only matched exactly | 7.7 |
| Copies sent to other systems | Lotaki lists where data was sent. It can't delete it there | 1.2 later |
| Secrets in logs and errors | Values are left out unless you turn them on | 2.32 |

## Limits we accept

Each is documented, and each has a clear error.

- One tenant is limited to one lane's write speed until 2.0.
- A single total over many billions of rows may stay slower than a dedicated analytics cluster.
- Until 1.1, losing the machine means restoring from the streamed backup, and the last seconds may be lost.
- One program at a time can open a folder. Others connect to it.
- A transaction can't include an outside system. Reactors cover that with retries.
- An outside service can get a call twice, or keep what an agent sent it. Lotaki says when that may have happened and to whom.
- An agent can act on something that changed a moment ago, if neither the tool nor the call says it relies on it.
- When someone is erased, agent steps that held their data become unreadable, along with what they said about others.
- Undo reaches as far back as the log is kept, and leaves alone what others have built on.
- Within one tenant, a clash on a unique value, a refused delete, or the count of hidden rows in a preview, a cascade or a merge shows that hidden rows exist. A result marked incomplete, or a slow answer, can hint at hidden rows too.
- A native plugin is trusted code. It runs inside the database and could read anything if it set out to.
- SQL won't be fully Postgres compatible.
- Running inside a browser isn't planned before 2.0.
- Version 1.0 runs on Linux and macOS (64-bit ARM and x86), and on Windows inside WSL2. Native Windows waits until its file renames, locks and folder flushes have their own damage and power cut tests.
