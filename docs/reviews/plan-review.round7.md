# Lotaki plan: adversarial review, extra round on the unreviewed rules (file `round7`)

Level: deep. Copy: `review/r7`, taken 29 December 2026. References look like `core:84` (file and line). `core` is `storage-core-plan.md`.

## Verdict

**Yes, two serious findings are left: F106 and F107.** Both are lines in the new table "When one write causes another". **Each needs a rule written down, and neither needs a different design.** The exact wording is below.

- F95 to F105: 6 closed (F95, F97, F98, F99, F101, F102) and 5 partly closed (F96, F100, F103, F104, F105).
- New: 2 serious, 11 moderate, and small ones in F119.
- The storage rules held up best. The layer rule is right in all 1,000 random runs, now with links as well.
- One statement about DTL is wrong (F108), and one about DQL is only half true (F109). I ran both against the Go code.

## Serious

### F106. Replacing a source lets someone delete rows they may not delete
- **Breaks:** rows removed when an import replaces a source count as "full access, since the schema declares them" (`design:190`). A cascade is declared in the schema. A replacement isn't: the caller chooses the source and the contents (`plugins:41`, `cases:66`).
- **Steps (model), with the example rules** (`dx:111-114`), where only an admin may delete and an engineer sees one site:
  1. An engineer at site A imports into `asset`, replacing the source "erp", with an empty file.
  2. The removals run with full access.
  3. Every "erp" row is gone, at every site, hidden ones included.
- **Needs:** a rule written down. Replace the table row with these two:

> | Cascades | Full access, since the schema declares them. Checks and hooks still run on every row |
> | Rows an import adds, changes or removes | The person who starts it. Each removed row needs their read and delete rules. If a row of that source is hidden from them, or they may not delete it, nothing is removed, and they're told that the source holds rows they can't replace. A source can be declared in the schema together with who may replace it, and then that person replaces all of it |

### F107. An approval isn't tied to what the person saw
- **Breaks:** "The agent works in a branch and a person sees the difference and approves it" (`ai:44`). Nothing says the branch stops changing. `track_reads` (`design:93`) only watches the parent.
- **Steps (model):** a person opens the difference, which shows one price change. The agent then writes a second change in the branch. The person approves, and both are merged. The rule "both must be allowed" (`design:189`) doesn't help, because both are.
- **Also open:** an agent acts for a person and has the branch tools (`ai:83`), so it could approve its own proposal in that person's name. And "someone with enough access agrees" (`design:188`) doesn't say what that second person was shown.
- **Needs:** a rule written down, under the table:

> An approval names the exact position of the branch the person was shown. If the branch has changed since, or the parent changed a row in it, the approval no longer counts and the new difference is shown. Every change must have been shown to, and be allowed for, at least one of the people who approved it, and the log records who approved what. An agent can't approve anything, not even for the person it acts for.

## Moderate

### F108. `!` doesn't bind the way the document says
`languages:129` says `!a == b` "compares the opposite of `a`". In Go it doesn't. `parseNot` takes `!` and `not` alike, at the loose level (`parser/parser.go`).

| Expression, with `role = "admin"` | Go today | As the document says |
|---|---|---|
| `!role == "guest"` | true | false |
| `!role != "guest"` | false | true |

A builder following the document would change what existing rules mean, and the second line would let everyone in. `!` only binds tightly when it follows another operator, as in `a == !b`. **Wording:** "`not` and `!` are the same at the start of a condition, and both cover the whole comparison: `!a == b` means `a` isn't `b`. After another operator, `!` applies only to the value next to it."

The rest of the order is right: pipe, `??`, `or`, `and`, `not`, comparisons, plus and minus, times. Equality, exact large numbers, errors when ordering different types, whole-number division and division by zero are right as well.

### F109. DQL doesn't treat empty values in one way today
`languages:126` says that in DQL "an empty value matches nothing except `is_null`". Rows used: 1 has site A, 2 has site B, 3 has none.

| Condition | Go, in memory | The SQL Go writes |
|---|---|---|
| `site != "A"` | 2 | 2 |
| `not (site == "A")` | **2 and 3** | 2 |
| `not_in []` | 1 and 2 | **1, 2 and 3** |

So "both stay as they are today" (`cases:99`) can't be done, since there are two todays. With `delete asset | where not site == "A"`, one of them deletes the rows without a site. **Wording:** "Lotaki follows what Go's DQL does when it writes SQL: a comparison with an empty value is neither true nor false, `not` leaves it that way, and only rows that are true match. `not_in` with an empty list matches every row. Go's in-memory steps differ under `not`, with an empty list and with an empty value in the list, and the test files mark those cases." Say too which rule the Rust and TypeScript builders follow. Piece 2.33 compares them with DQL.

### F110. A check can give away a hidden column
Checks aren't in the list of things that treat a column as hidden (`design:173-174`). Take the check `budget >= salary`, with `salary` hidden and `budget` open to the caller. Saving different budgets finds the exact salary in 20 tries (model). Bounds, unique rules over several columns and update rules can do the same. **Wording:** "A check, bound, unique rule or access rule that reads a column someone may not see is listed by the schema tool, and has to be marked as allowed to give it away. Its error never names the column."

### F111. Deleting a private row brings it back in older branches
In a branch, a row that still exists in the parent also has to be visible there now (`design:91`). A deleted row no longer exists there. Model: open on Sunday, branch made, private on Monday and hidden in the branch, deleted on Tuesday, **visible in the branch again**. History has a rule for deleted rows (`design:87`) and branches don't. Hiding every deleted row would break ordinary branches. **Wording:** "If the parent has deleted the row, today's rules are applied to the last version it had there. That version is kept while a branch still holds an older one." The second sentence matters for storage: `core:198` wouldn't keep that version today.

### F112. Nothing is said about linking to a row you can't read
Ann adds a note that points at an ID she can't read. If it exists the save works, and if not it's refused, so she learns which hidden IDs exist (model). Her note then also stops the owner from deleting their row. This isn't in the accepted limits (`cases:389`). **Wording:** "Setting a link needs the read rule on the row it points to. Otherwise the answer is the same as for a row that doesn't exist."

### F113. Nobody says where the facts about a person come from
Rules use `user.role` and `user.site`, and `.as_person(&ann)` hands over a value from your program (`dx:33`). "Losing access in between stops it" (`design:178`) then can't be true: at the commit, Lotaki checks the same old value again (model). Live queries have the same problem. **Wording:** "`as_person` takes an ID. Facts that decide access are columns of a table named in the schema, read in the same transaction as everything else. Facts a login or program supplies itself are marked so in the schema, carry an end time, and are only as fresh as that."

### F114. The table leaves out writes, and who may change the rules
- **Changing the rules themselves.** A branch can have its own tables and rules (`design:91`). Does merging it change the parent's rules, and who may do that?
- **Actions "declared otherwise" and reactors** (`design:191`). Someone who may declare one could give it more access than they have.
- **Not in the table:** erasing a person, rows that expire, filling in new columns, workers, saved queries that write, triggers, and edits made offline that arrive later.
- **Wording, as extra rows:**

> | Changing a table, rule, action or reactor, a merge that does so included | Only someone with the right to change the schema. Nobody can give an action or reactor access they don't have themselves |
> | Erasing a person | A right of its own. It reaches every row, hidden ones included, and the receipt counts them |
> | Expiry, filling in columns, upgrades | Lotaki itself, and the log says so |
> | Workers and schedules | Their own identity |
> | Saved queries that write, triggers | The caller's |
> | Edits made offline | The person's access when the edit arrives |

### F115. The root key: a missing key, a new root key, another installation
- **Missing isn't erased.** An unreadable value could be missing its key for other reasons, such as a wrong root key or a damaged file. If it's shown as "erased", the next edit replaces the sealed bytes with the marker (`design:125`) and the value is gone for good (model). **Wording:** "A value counts as erased only if its key's ID is on the erased list. Any other key that can't be opened is an error, and an edit keeps the sealed bytes. A wrong root key stops the database from opening."
- **Changing the root key** isn't mentioned. **Wording:** "It can be changed while running: every key file is sealed again, and the old root key is needed until the last key backup made with it has expired."
- **Another installation** (`cases:277`) has a different root key. **Wording:** "Restoring a tenant elsewhere brings only that tenant's keys, opened with the old root key and sealed with the new one, and the erased list for that tenant."
- Moving a tenant between lanes needs nothing, since the key store is shared.

### F116. A trusted service gets everything in one step
One mark lets a login "name a person or ask for full access" (`design:192`). A web backend only needs the first. If it's taken over, it has full access to every tenant. **Wording:** "These are two separate rights, each given for named tenants. Naming a person never gives more than that person has."

### F117. Something can clash with a cascade
Your new exception says the parent is closed to new links, "so nothing can clash with it" (`core:126`). Only the parent is closed. While the rows are being staged, someone can move a comment to another card, edit it, or reply to it (model). Each is a clash that somebody has to settle (`core:118`), and nobody is there. Without a limit, 500 such deletes behind one slow import also mean that a read looks in 502 places. **Wording:** "Each row is closed to edits and new links as the cascade reaches it. Before it appears, the cascade is worked out again for rows that changed: one that no longer belongs is dropped, and a new one is added. At most 16 cascades wait in a tenant, and more wait their turn."

### F118. A wrong clock at start-up still sticks
Time that passed while the program was closed "isn't a jump" (`core:87`). A machine that starts with its clock a year ahead, with no time server, is then believed. Model: commits are stamped a year ahead and stay there after the clock is put right. Only log and history wait, so expired rows are removed too. **Wording:** "After a long gap with nothing to check the time against, nothing is deleted by age until the clock has run for an hour or someone confirms it. If the clock turns out to be behind the last stamp by more than a few minutes, you get an alarm, and an operator can set the time back, which starts a new timeline."

## Small ones

### F119.
1. In the example, the update rule has no site (`dx:113`). An engineer can add a row at site A and move it to site B, where the insert rule says no (model). `design:171` promises the opposite. Add `and user.site == site`, or say that it's meant.
2. "You're told how many hidden rows were touched" (`design:190`) and the count in a merge are new hints. With a preview they cost nothing to ask for. Add them to the accepted limits.
3. An erasure "counts as a change to every row it touches", yet "their other edits can still be saved" (`design:131`). `core:54` refuses a save when the row changed. Say: "a loaded value whose key has since been erased counts as untouched when the row is saved."
4. The API has no call for an agent or a service, only the sentence that an agent is "named together with the person" (`design:154`).
5. `languages:110` gives a reason that isn't true for DQL: `site == null` matches nothing there. The real danger is `site != $site` with an empty value, which matches every row that has a site (run, in memory).
6. In Go's DTL, whole numbers wrap around: the largest number plus 1 gives the smallest (run). `core:145` makes that an error. List it as a difference. Add that division cuts towards zero (`-7 / 2` is -3 and `-7 % 2` is -1), and where `++`, `.`, `?.` and calls come in the order.
7. Two rows in `cases.md` name the wrong piece. `!=` on an empty column (`cases:100`) is 2.18 and 2.15, not 2.19. Asking what empty means (`cases:101`) is 2.5 or 2.23, not 2.6.
8. 3.8 is level C and keeps hidden words apart, but neither 3.8 nor 3.9 needs 3.4. Let 3.9 need it, and check the hiding there.
9. Code written for preview 0.1 uses `.full_access()` everywhere, so rules added later have no effect on it. List the places that still use it.
10. A computed column, and a table a worker fills from a hidden column, needs the wrapper or a rule of its own. The engine can't see what a worker copies, so say that.
11. When an undo includes something hidden, say whether all of it waits or only that part.

## F95 to F105

| Finding | State | What's left |
|---|---|---|
| F95 Pulling a hidden row over | Closed | F112 and F119.1 are separate gaps |
| F96 Whose rights apply | Partly closed | F106, F107, F113, F114, F116 |
| F97 Values made from a hidden column | Closed for the values listed | F110 is a new route |
| F98 Layers per key | Closed | |
| F99 Old forms refused | Closed | |
| F100 Clock | Partly closed | F118 |
| F101 Stored answers that were used | Closed | |
| F102 Types for hidden and erased | Closed | F119.10 |
| F103 Root key | Partly closed | F115 |
| F104 Reading the past | Partly closed | History is fine, branches aren't: F111 |
| F105 Nine small ones | Partly closed | 1, 2, 4, 5, 6 and 9 are answered. 3 has no call yet, 7 is F117, 8 contradicts another rule (F119.3) |

## Your eleven claims

| Claim | Result |
|---|---|
| 1. Rows you can't read are out of reach | Holds by ID, `upsert`, `overwrite`, `add` and delete. Not for links (F112) or for replacing a source (F106) |
| 2. Each kind of access is closed until it has a rule | Holds. The example isn't right yet (F119.1) |
| 3. The table is complete and gives nobody too much | Disproved: F106, F107, F114, F116 |
| 4. Hidden values can't be worked out | Disproved: F110 |
| 5. Wrapper types, and policies added later | Holds. A plugin's policy on an ordinary column is refused, so the app adds the wrapper first |
| 6. Today's rules hide the past | Holds for history, not in branches for deleted rows (F111) |
| 7. The root key | Protects both. Erasure and moves fit. A missing key and another installation don't yet (F115) |
| 8. The storage rules | Layers, timelines and stored answers hold. Start-up clock (F118) and cascades (F117) don't |
| 9. All nine small ones | Six answered, three not fully |
| 10. DTL and DQL | Mostly right. Wrong on `!` (F108), half true on empty values in DQL (F109) |
| 11. New rows and pieces | 189 pieces, no unknown needs. Two rows name the wrong piece (F119.7), and one need is missing (F119.8) |

## What I ran and what I only read

- **Ran against copies of the Go code:** about 80 DTL expressions, 12 DQL conditions in memory, and the SQL that `sqlgen` writes for three of them. I ran the SQL conditions in SQLite, not Postgres.
- **Ran:** the layer model with links added, 1,000 runs for each version: 1,000 right per key, 280 per row, 60 without removing anything (`exp/r7/layers_links.py`). Also the piece and row script.
- **Small models** (`exp/r7/models.py`): F106, F107, F110 to F113, F115 (missing key), F117, F118, F119.1. They follow the text and show what it allows, not what code does.
- **Only read:** F114, F116, the rest of F115, and the other small ones.
- No original file was changed, and both Go repositories are untouched.

## Order to fix

1. F106, F107, F114 and F116 together, since they're all rows of one table, before 0.6.
2. F110, F111, F112 and F113 with them. F111 also needs a line on the branch page (0.5) before 0.8.
3. F115, F117 and F118 on their storage pages (0.5).
4. F108 and F109 in piece 0.7.
