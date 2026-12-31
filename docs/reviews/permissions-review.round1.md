# Review of permissions, the access log, login and graph plugins: round 1

30 December 2026. Level: Deep. Frozen copy `lotaki-docs-round2`, checksum `95056951763a927ccc24f1cd30a7aa0a3f3d4ccf`, checked before and after. Merging tables, the 13 open agent problems and Studio's code were left out.

**Result: 30 findings. 20 are serious (P1 to P12, P15 to P20, P26, P27), 9 medium and 1 minor (P30).** Claims 1 to 12 don't hold as written. Claim 13 holds for what the rows say, and leaves things out.

Serious means somebody gets or keeps access they shouldn't, can hide what they did, or everybody can be locked out. "Before" is the piece it has to be settled for. *Ran* means a model or test shows it, *read* means the texts do.

## Access that opens

**P1. Four ordinary edits give access, and the giving rules don't cover them.** Serious. Before 0.6. *Ran: `giving.py`.*
"Who may give access" covers giving a role, adding a permission and including a role. These do the same and follow the plain `update` rule:
- *Adding someone to a team.* Teams are looked up "in other tables, such as team membership" (design.md, access rules). In the model, Ann may edit the team's row and nothing more. She adds herself and gets the team's `delete`.
- *Changing a link that `also from` or a scope follows.* Ann may edit a private document and has no right to share. She moves it into a folder Bob can read, and Bob reads it. The other way round, she moves it to a place where she holds `manager` and may now delete it. The rule for links only asks whether she can read the target.
- *Changing a fact*, such as `member.site`, `user.role` (dx.md line 179) or an `owner` column a rule uses.
- *Removing or loosening a `require` that the customer added.* Only adding one is described.

An agent with `direct` writes can do all of these, so "An agent can't give access" is false too.
*Fix:* The core knows which tables, links and columns decide access. Writing one counts as giving whatever it opens, for people, agents, hooks, imports, undo and merges alike. A schema may loosen that for one link by name, and the schema tool lists it.

**P2. "The answer is no" opens the door when the rule says `not`.** Serious. Before 0.7. *Ran: `closed.py`, and a test against Warden.*
The page tells you to keep somebody out with a `require` they fail, so people will write `require not blocked`. "If a chain is longer, the answer is no" makes `blocked` false, and `not blocked` true.
- 32 links: closed. 33 links: open.
- A suspension with an end time counts as over when the clock is in doubt, so `require not suspended` opens.
- `.only(["asset.read"])` reads as taking away Ann's other permissions, `contractor` among them. With `require not can("contractor")` Ann is refused, and her cut-down key is let in. That breaks "It can never be more than Ann has".
- An erased value: design.md says checks skip it. Nothing says what an access rule does with it.
- A rule that ends in an error or hits DTL's limits isn't described anywhere.

This isn't theoretical. Warden 1.8.5 does it: with `not (blocked or parent->banned)`, a ban 9 folders up is refused, and one 10 folders up is allowed with no error.
*Fix:* A chain that's too long, a doubtful clock, an erased or missing value and an error are all "unknown". `not unknown` stays unknown, and unknown never opens. A task's limit is checked on the operation itself, after the rules have run as Ann, and never by removing permissions from what `can` sees.

**P3. Two people can keep access alive after it was taken away.** Serious. Before 0.5. *Ran: `giving.py`, last case.*
Ann gives Bob her role, and Bob gives it back. The administrator removes everything they gave Ann. Ann still has all of it, through Bob. The list of access "given by somebody who couldn't give it now" is empty, because each still backs up the other.
*Fix:* Store which entry each gift rests on. Taking one away shows everything that rested only on it, and removes that too unless you choose to keep it. Entries that no longer lead back to an administrator go on the list.

**P4. A global role still works after the operator is told it's gone.** Serious. Before 0.5. *Ran: `races.py`.*
`home` flushes first and then "tells every lane" (storage-core-plan.md). Order: a write is prepared, the role is removed in `home`, the operator gets "done", the write commits, the lane hears about it. The write goes through. Shared deletes and erased keys wait for every lane, and roles aren't mentioned. In a tenant that saves with `soon`, a power cut can also bring back a role whose removal was confirmed.
*Fix:* Taking away access in `home` is answered only once every lane has confirmed. A lane that has stopped confirms before it opens. Permission changes are always `disk`.

**P5. "Never for the same person" can't be checked across `home` and a tenant.** Serious. Before 0.5. *Ran: `races.py`.*
"Writes to a shared table can't depend on a tenant's rows" (storage-core-plan.md). If the tenant gives "enters payments" first and an operator then gives "approves payments" globally, nothing may look, and the person has both. The other order is caught. The page also doesn't say what happens with emergency access, a team that gets a second role, or signing in as a customer.
*Fix:* Check it when the access is used as well: someone who has both gets neither, and administrators get an alarm.

**P6. Restoring brings access back, and can leave a tenant without an administrator.** Serious. Before 0.5, built in 5.11. *Ran: `restore.py`.*
- On Tuesday Ben replaces Ann as administrator. Restore Monday: Ben isn't in the backup, and Ann is on the list of what was taken away. Nobody is left.
- The list covers "access that was taken away". Making a folder private, leaving a team, changing a site, a new `require` and an earlier end time took access away as well, and come back.
- The list of erased keys has a number, so a restore notices when it's old. This list has none, so one that couldn't be sent is applied as if it were complete.
- A tenant restored into another installation at once gets that installation's global roles "in all tenants", and a share with the service `billing` now means their `billing`.

*Fix:* Keep today's complete permission state next to the backups, numbered like the erased keys, with the tables, links and facts from P1 in it. A restored tenant stays closed to everybody but a named administrator until someone has looked at the difference. Global roles don't apply to a tenant that was brought in until an operator confirms.

**P7. A doubtful clock locks everybody out, including whoever has to fix it.** Serious. Before 0.7. *Read.*
"If the clock is in doubt, access that has an end counts as over." Every login has an end (plugins.md: "until when"), and so do tasks and emergency access. After a jump the clock stays in doubt "until someone confirms the time", and that someone needs a login. Emergency access ends at that same moment. Without a time server the clock is also unconfirmed for the first hour after every start (storage-core-plan.md), and no page says whether that counts as in doubt. If it does, nobody gets in for an hour after each restart.
*Fix:* In doubt, count time from the last confirmed moment with a clock that only runs forward, and refuse only what could have ended by then. Confirming the clock works from the machine itself, without a login.

**P8. An end time isn't checked when a write commits, and conditions on the clock aren't covered.** Serious. Before 1.11. *Ran: `races.py`, last line.*
- The check at commit is a conflict check: has anything you read changed? When access ends at 18:00, nothing changes. A write prepared at 17:59:59 commits after it. `now()` is also fixed for the whole transaction, up to 30 seconds.
- "Only during office hours" isn't an end time. Live queries on the clock refresh "on an interval you choose", so a list stays open after 17:00.
- `allow read when now() > release_at` opens early when the clock jumps ahead.

*Fix:* Every answer carries the moment it stops being true. The commit thread compares that with the commit's own time, and live queries wake up at it. A condition on the clock is unknown while the clock is in doubt.

**P9. A key or name that's used again inherits the old access.** Serious. Before 0.5. *Read.*
cases.md allows "Deleted, made again with the same ID", and row keys can be text. Remove `ann`, later add another `ann`, and she has the first one's roles, teams and shares. The same goes for a row, a team, or the site a role is limited to. Permissions go by name: drop the table `asset`, make a new one with that name, and every customer's `asset.read` applies to it. merging.md already has "which life of the row" for this reason.
*Fix:* An entry names the key and its life, and goes when the row goes. Permissions have a number that's never used again, like columns.

**P10. A limit on one column is passed by deleting and adding.** Serious. Before 0.7. *Read.*
`require update of price when can("asset.price")` says nothing about inserts. Someone with `insert` and `delete` removes the asset and makes it again with another price, or just adds one with any price.
*Fix:* A rule for a column applies to every way of setting it, inserts and upserts included, whenever the value isn't the default.

## Giving and losing control

**P11. The giving rule leaves out conditions, limits and tasks.** Serious. Before 0.7. *Ran for the first point: `giving.py`.*
- "In a scope you have it for, for no longer than you have it" doesn't mention conditions. Ann may edit only during office hours. She gives the same role without the condition, to Bob or to herself.
- Is "what you have" before or after the limits? Ann has the role for the whole tenant, and `require user.site == site` keeps her in Lagos. She can give it to someone in Abuja, who reads what she can't.
- A key with `.only([... "roles.give"]).until(six)` can give a role that lasts for a year. The limit is on Ann, and nothing says it counts for what the key gives.

*Fix:* A gift carries along the giver's conditions, and is never wider or longer than everyone in the chain may do, the task included. Say plainly that personal limits aren't carried over, or carry them.

**P12. The last administrator can still go, and nobody says who the first one is.** Serious. Before 0.7. *Read.*
- Only removal is refused. The last one's role can end on Friday, sit in a team that's emptied, belong to a person who's erased, or be shut out by a `require` the customer added.
- Emergency access doesn't help with that last one, since "nothing gets past" a `require`, "whatever role". It also only works if it was prepared.
- You can only give what you have, so somebody has to come first. No page says who that is when a tenant is made, or when a customer signs up through `lotaki-auth`.

*Fix:* Every change that would leave no administrator who can really act is refused, including a role with an end and a new `require`. Limits don't apply to a small fixed set of rescue actions. Making a tenant names its first administrator.

**P13. A pinned or long read goes on with old permissions.** Medium. Before 0.7. *Read.*
"Counts from the next read" (permissions.md). But facts are "read in the same transaction as everything else" (design.md), a transaction takes up to 30 seconds, and a pinned list lasts 5 minutes. cases.md adds a third answer for a login: "within seconds" (5.4) and "its next request" (5.27).
*Fix:* Permissions are read as they are now, for each page and each piece of a stream, whatever moment the rows come from. Give one answer for logins.

**P14. A stricter rule doesn't count everywhere at once.** Medium. Before 2.22. *Read.*
A schema change goes "lane by lane", and "both work until you finish the change". Nobody says which version's `require` applies in between. An app on the old version could keep reading what the new rule hides.
*Fix:* Between two versions, both sets of rules have to say yes. `status` shows when the last lane has the new one.

## What leaks

**P15. Some questions and explanations tell too much.** Serious. Before 0.7, built in 3.18. *Read.*
- dx.md's `why` answers "No. Engineer allows it, but the asset is at another site." For an ordinary person that says the hidden asset exists and where. permissions.md promises "nothing about hidden rows", design.md "not found".
- Others get "the names of the permissions". The same page says customers can't "see that you have permissions they don't have".
- `who_can`, `what_can` and `try` are for "Administrators". An administrator of one site, or one who may not read salaries, gets row keys and names outside their own access.
- Refusing two roles that don't go together tells the giver about a role the person holds somewhere else.

*Fix:* Each answer is cut down to what the asker may read, with a count for the rest. For a row you can't read, `can` and `why` answer the same as for one that isn't there. Change the example in dx.md.

**P16. The access log shows what the tables hide.** Serious. Before 0.5. *Read.*
`edits` holds "every change with old and new values", for a year. "What an entry says" promises row keys "and never the values that were shown", and doesn't except `edits`. Anybody with the right to read the log, "with DQL like any table", therefore sees old and new salaries that a rule hides from them. `refused` and long lists hold row keys and the question, so they show hidden rows and what somebody looked for. Changed password hashes and sign-in secrets of the login plugin stay in there for a year too.
*Fix:* Reading an entry follows the rules of the table and column it's about, and a right of its own opens the rest. Columns can be marked "never log the value", and `lotaki-auth` does that. Correct the sentence.

## The access log

**P17. You can read without being named.** Serious. Before 0.5. *Ran: `log.py`.*
- Ask for 1,001 rows. The entry has a count and a hash, and no rows. "Who looked at this patient last month?" is the first case in cases.md, and it then has no answer. The question can't be run again either, because the change log is gone after a week and history is off.
- Ask for `max(diagnosis)` grouped by patient. You see every value, and it's logged as "a total over a question".
- Two reads of a row within a minute become one entry. Nothing says that needs the same columns and the same task, so a salary can disappear behind a name.

*Fix:* Name every row for tables with `wait`, packed. Below that, name rows in blocks, and answer "maybe" where needed. A total over fewer than, say, 10 rows per group counts as reading them. Only identical reads are combined.

**P18. Many kinds of read aren't mentioned, and nobody is told to add them.** Serious. Before 1.28. *Read, and the pieces checked with a script.*

| Read | What the page says |
|---|---|
| A saved answer, a reused result, one live copy for 10,000 people | Nothing. One entry, or one for each person? |
| Hooks with full reads, workers and the change feed, which carries old and new values | Nothing |
| Preview, the difference shown for an approval, an undo plan, clashes in a merge | Nothing |
| Hints that list "the values in use" | Nothing |
| `why`, `who_can`, `what_can`, `try` | Nothing |
| Rows a graph walk passed through | Nothing |
| Exporting a tenant | Nothing |
| Which branch it was read in | Nothing |
| What was sent to a model provider | Only in agents.md, for runs |
| Rows read by a block that was run again or given up | Nothing |
| A backup opened somewhere else | Not on the list of what isn't seen |

Piece 3.6 is "extended in each later phase". Piece 3.19 isn't, and no piece in phases 6 to 11 has the log in it apart from erasing (7.8).
*Fix:* Put the table on the page with an answer for each. The gate of 1.28 makes the entry, so whatever returns rows has one. Extend 3.19 in every phase, with a test that fails when a new kind of read has no entry.

**P19. One tenant can fill the log for everybody, and a full log contradicts three promises.** Serious. Before 0.5. *Ran the sum: `log.py`.*
The limit is "a tenth of the disk", with no share for each tenant. On a 100 GB disk, 5,000 entries of 200 bytes a second fill it in under three hours. Entries stay for a year and nobody can delete them. Then every tenant's `wait` tables are closed and everybody else reads unseen, which is a good moment to look at something.
- "It's always logged, whatever else is turned off", against "the others go on", with only a count.
- "`edits` always go with the change itself, so one can't exist without the other". When it's full, does the write stop, or the entry?

*Fix:* A share for each tenant, and room held back for the parts that are never off. Say that `edits` stops the write or that it doesn't. Refusals of one person are combined.

**P20. There are four ways to hide something.** Serious. Before 0.5. *Ran the second: `log.py`. The others read.*
- *Shorten `access.keep` to a day.* It's a setting, and the installation's minimum only speaks about parts. The entry that says so is gone a day later as well.
- *Cut off the end.* "A changed or missing block shows when you run `lotaki log verify`" isn't true for the newest ones. With the last three blocks gone, it passes.
- *Restore.* Nothing says the access log is kept. Monday's backup has Monday's log.
- *Erase the person who looked.* Their entries stay "without a name", and that's the only thing you wanted to know.

*Fix:* The minimum covers `keep`, `sure` and the size, and shortening only counts for new entries. Save the length and newest hash outside the chain at every flush, and say that only a copy elsewhere proves the end. A restore keeps the newer log beside the old one. Erasing somebody who used the system can be held while a named person has it under investigation, and the receipt says so.

**P21. The chain of hashes doesn't survive everyday work.** Medium. Before 0.5. *Ran the first: `log.py`.*
- When the first blocks have expired, verifying from the start fails.
- One chain for each lane mixes tenants, so a tenant can't check it without the others' blocks, and moving or deleting a tenant breaks it. One for each tenant isn't mentioned.
- Moving a tenant brings its "commit records, timelines and waiting imports" (5.9), and not its access log.
- "It only goes when its time is up", against deleting a tenant with a receipt.

*Fix:* One chain for each tenant, and one for the installation, each with a signed starting point that moves up as blocks expire. The log moves with the tenant. Deleting a tenant destroys a key that its log is sealed with, and the receipt says when.

**P22. Personal data in a log that can't be changed.** Medium. Before 0.5. *Read.*
- Mark a column as personal later, and a year of its old values is in `edits` unsealed. agents.md deletes old runs in that case. This page says nothing.
- "The shape of the question" leaves values out, and a long list holds "the question". A search for "Ann Smith" in an ordinary notes column would be in it.
- The reason for emergency access is free text, and `refused` can hold an ID that somebody typed, such as an email address.

*Fix:* Seal the contents of every block with keys that can be destroyed, and chain the sealed bytes, so removing something never breaks the chain. Never store typed values, only that there was one.

**P23. "One kind and not two" doesn't fit with agents.** Medium. Before 0.5. *Read.*
agents.md says nobody can switch off "the record of every step, and of what was read". It's needed to notice changed rows and to decide who may open a run. Here `reads` can be turned off, long lists aren't named, and reads within a minute are combined. That record also goes after 30 days, and an erasure removes parts of it. This one stays a year and can't be edited.
*Fix:* Keep two. The run's own list is exact, always on and goes with the run. The access log is for people who look into things later.

**P24. "Who could see this row on 3 March?" can't be answered.** Medium. Before 0.5. *Read.*
Roles and shares keep a year of history. The answer also needs the row, its links, team membership, facts and the rules of that day. Those have history off by default, and the change log is a week long.
*Fix:* Keep the same history for everything in P1 that decides access, and for the rules. Where something is missing, the answer says so.

## Rules and examples

**P25. The example doesn't do what it says.** Medium. Before 0.7. *Read.*
- Someone with an `editor` share can't edit. Changing a row needs the read rule, which only lists `can(read) or viewer`, and nothing says that an editor is also a viewer. `owner` isn't used anywhere.
- `require user.site == site` shuts out your support team, services, agents with an identity of their own and emergency access, since none has a site. A global role gives nothing on this table.
- "Everything that belongs to one row such as a site" doesn't say through which link. An asset with `site` and `previous_site` may belong to both.

*Fix:* Say whether shares include each other. Give services and support staff facts, or let a `require` name whom it's for. The schema names the link a scope follows.

## Login and graph plugins

**P26. `lotaki-auth` can't be built with these plug points, or it can do more than the table says.** Serious. Before 0.6. *Read.*
- Everything the interface gives a plugin "is limited to one tenant". Accounts, passkeys and sessions exist before a tenant is chosen, and one person can be in several companies. There's no plug point for tables of the whole installation. It's also open whose key seals such an account, and what erasing somebody in one tenant does to the others.
- Invitations: Ann invites Bob as an engineer, and Bob accepts next week. Whose right to give counts, and what if Ann has left? If it's the plugin's, the plugin holds the right to give every role, and a mistake in it gives more than Ann has. The page says that can't happen.
- "It can't reach a tenant the login wasn't given." With organisations, it's the plugin that says which tenants those are.
- Signing in as a customer: the core only hears "this is Ann". Nothing makes the plugin admit it's someone else, whose access counts isn't said, and the supporter could give roles or approve an agent's request as Ann.
- An attempt limit for each account lets anybody lock out an administrator by typing wrong passwords.

*Fix:* Add tables for the installation, with their own keys. An invitation is a gift made by Ann that waits, and is checked again when it's accepted. Memberships are entries of the core. Signing in as somebody is a call of its own that names both, needs a right the customer can refuse, and can't give access or approve. Limits count per source too, and a device that's already known isn't locked out.

**P27. A graph plugin can show what's hidden, and can take part in a rule.** Serious. Before 0.6. *Read.*
- *Worked-out links.* A is part of B, B is part of C, and Ann can't see B. A link from A to C tells her B is there. Only "a node or link the person can't see" is checked, and nobody says when a link that isn't stored can be seen.
- *Index kinds.* A packed graph with shortcuts finds the cheapest route through hidden nodes. The core checks the rows that come back, and the cost has already given it away.
- *Rules.* Only walks are kept away from permissions. A plugin's function, or the order and equality of its column kind, can be used in a `require`, and there it decides. If the plugin is missing, the column "can still be read, as the built-in type".

*Fix:* A worked-out link is visible only if everything it follows from is. An index that can't leave out hidden nodes on the way isn't used for people who don't see everything. Access rules use only the core's functions and types, or the schema has to accept a plugin by name, and a missing one makes the rule unknown.

## Building it

**P28. A gate with "a yes or no" is too small, and it comes too late.** Medium. Before 1.28. *Read, order checked with a script.*
The planner needs a filter it can push into an index, a mask for columns, several identities, the reason, the moment the answer ends (P8), what it depended on, and a way to hold an answer until the log is flushed (`wait`). The planner (2.18) and streaming (2.11) are finished before 3.4 finds this out. Pieces 1.15, 1.18, 1.20 and 1.21 read rows and don't wait for 1.28. If they're finished first, CI refuses them.
*Fix:* Settle the gate's full interface in 0.6, with a simple version behind it. Put it before 1.15, and list the few places that may read without it, such as rebuilding an index.

**P29. Pieces and cases that don't add up.** Medium. Before phase 3 is briefed. *Checked with a script.*
- 3.16 needs the log ("always logged"), and 3.19 needs roles and shares ("the permission that allowed it", "a right of its own"). Neither waits for the other. 3.6 doesn't wait for 3.18 or 3.19, which are both ways to see hidden rows.
- "An agent tries to give access" names 11.8. Agents get tools in 6.9, so preview 0.3 ships them untested for this.
- No case for a global role taken away while a write is under way in another lane, for a second administrator lost in a restore, or for the log when a tenant moves.
- Goals for 100,000 shares, folders 10 deep, one row by ID and logging turned off are in permissions.md and not in benchmarks.md. There's none for `wait`, which flushes on every read, or for `edits`, which stores each change twice.

*Fix:* 3.19 after 3.17, the always-on part inside 3.16, and 3.6 after both. Move the agent case to 6.8. Add the rows and the goals.

**P30. Things Warden has that aren't mentioned.** Minor. Before 0.6. *Read in Warden 1.8.5.*
Obligations such as "ask for a second factor", a start time next to the end time, nested namespaces inside a tenant, new kinds of resource and relation made while running, a limit on members for each role, and permissions as files with check, compare, apply and export. plugins.md lets the login plugin say "how surely" somebody signed in, and no rule here can ask for it.
*Fix:* One row each in fabriq-match.md. A start time and "signed in with a second factor" belong in 1.0.

## The claims

| Claim | | Because of |
|---|---|---|
| 1. One clear answer, and nothing opens by accident | Broken | P2, P8, P10, P25 |
| 2. No access that wasn't given | Broken | P1, P3, P5, P9, P11 |
| 3. Taking away counts at once | Broken | P4, P8, P13 |
| 4. Restore, move, branch, undo, import, schema | Broken for restore, reuse and schema | P6, P9, P12, P14 |
| 5. Questions and errors tell nothing | Broken | P15, P16 |
| 6. The log misses nothing | Broken | P17, P18 |
| 7. `wait`, full, hashes, minimums | Broken | P7, P19, P20 |
| 8. Fits with erasing | Broken in part | P20, P22 |
| 9. Can be stored and built, nothing decided earlier | Broken | P4, P5, P21, P24, P28 |
| 10. Login plugin | Broken | P26 |
| 11. Graph plugins | Broken | P27 |
| 12. Documents, pieces and cases agree | Broken | P13, P16, P23, P29 |
| 13. fabriq and Warden | The rows are true, with gaps | P30 |

**What held**
- *Ran:* the giving rule by itself. Without conditions, teams and moved rows, two people working together never got a wider scope, more time or more permissions, in 25,000 states each of two set-ups. That search isn't complete.
- *Ran:* a changed block, or one missing from the middle, is found.
- *Ran:* with the fixes for P1 and P11, 40,000 states of a mixed set-up gained nothing. With the fix for P4, no order of events let the write through.
- *Read:* mixing `allow` and `require` gives one answer. An update is checked on the old and the new row. A branch can only narrow. A personal column can't be in a row key. Destroying a key doesn't touch the chain. Installing a graph plugin changes nothing by itself, and permission walks skip its rules.
- *Read in the code:* fabriq's row policies let time series, locations, documents and files through unchecked (`core/policy/guard.go` 194 to 199), and analytics too, which the row doesn't say. Warden logs its checks. fabriq's adapter reads through `Explain`, which "writes no check log", so reads through fabriq aren't in Warden's log either. The row could say that.
- *Script:* every piece named in the four case tables exists.

## What was run and what was only read

Run, on made-up data: five small Python models and one search of the giving rule, a script over the pieces and cases, and one Go test against the expression evaluator of the released Warden 1.8.5, in a scratch folder. It calls the evaluator directly with its default depth, and not a whole engine. They're in `lotaki-permissions-review.round1-models/`. The models are mine and follow the text, so they show that the text allows something and not what code would do. Everything marked *read* comes from comparing documents. Nothing was run in fabriq, and no document or repository was changed.

**Outside this review:** the Warden test found a real fault in a released library. In `dsl/eval.go`, `walk` returns "false, no error" when it runs out of depth, and `NotExpr` turns that into "allowed". It affects anyone whose Warden permission uses `not` over a chain of 10 or more.
