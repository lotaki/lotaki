# Review of permissions, the access log, login and graph plugins: round 3

30 December 2026. Level: Deep. Frozen copy `lotaki-docs-round4`, checksum `e2eec7b2cce616a357b5876c455ffa7feef776c3`, checked before and after. Merging tables, the agent findings, Studio's code and what earlier rounds closed were left out.

**Result: something real is left. Of P31 to P51, 12 are closed and 9 partly. There are 15 new findings, P52 to P66: 8 serious, 6 medium and 1 minor.**

**Old problems do survive this round, so the owner's rule applies.** Two are clear:
- **Ordinary edits that give access** (P1, then P50, now P52). An exception added for P50 opens the first example of P1 again: adding yourself to a team.
- **Learning something without being named in the log** (P17, then P43, now P57). The routes from before are closed, and a very similar one is open.

Two more survive in a smaller form: one person can still fill the log for their colleagues, now in weeks and not in hours (P19, P45, P59), and there's still a way to wipe entries, now with an erasure as a second step (P20, P44, P60).

P52 needs one sentence. P57 needs a decision by the owner, because naming everybody who *could* have worked something out isn't possible. My proposal is under P57.

"Serious", "before", *ran* and *read* mean the same as in round 1.

## Giving

**P52. Adding a row takes only the insert right, and a team's members are rows.** Serious. Before 0.6. *Ran: `insert.py`.*
"Adding a row doesn't: that takes the insert right on the row as it will be, and nothing else." Team membership is a table (design.md line 186). Whoever may insert into it adds themselves to `payroll` and reads the salaries. The sentence before it, and cases.md, say the opposite, so an engine built from this page could do either. A consent row works the same way: adding one opens a patient's data. Deleting isn't mentioned at all, and removing the row behind `require not blocked` opens something too.
*Fix:* The exception covers only who may see the new row itself. If adding or deleting a row changes who may reach *other* rows, it takes the right to give that, like any change.

**P53. "You can't use it for yourself" only covers the direct way.** Serious. Before 0.7. *Ran: `giving3.py`, a search of up to three steps.*
An administrator who may give `patient.read` and doesn't have it can:
- give it to a service whose key they hold, or to a second account of their own
- add it to a custom role they already have
- join a team and give it to the team

Each takes one or two steps and nobody else. With the rule applied to all of these, one way is left: naming a second administrator, who gives it back. No rule can stop two people who agree, and the page doesn't say so.
It also leaves out a tenant with one administrator and thirty staff. The exception is only for "a tenant with one person in it", so that administrator has to make somebody else an administrator first.
*Fix:* Whatever would open something for the human who does it is refused, by any route: role contents, teams, facts, and services or keys they hold. For what remains, tell the other administrators whenever somebody gets a permission from an administrator they named in the last 30 days, and say on the page that two people can do this. Let the schema allow it for a single administrator, logged.

**P54. "Only an administrator can do it" gives more than that administrator may give.** Serious. Before 0.6. *Ran: `team.py`.*
A team with a thousand single shares can't be compared by its permissions. "If something can't be compared that way, only an administrator can do it." So an administrator who may only give `engineer` can't give `payroll`, and can add Bob to the payroll team. plugin-interface.md does the same for facts such as somebody's site. An administrator of one site gets past their site this way. Ordinary team leads can't add anybody to such a team.
*Fix:* Let a team or a fact have a right to give of its own, as in `may give membership of payroll`, which the schema or a full administrator hands out. Without it the answer is no, for administrators too. That's also constant time.

## Ways to decide

**P55. Approve a payment of 100, and then change the amount.** Serious. Before 0.7, built in 4.15. *Ran: `pay.py`.*
`require set status "paid" approved by 2 … when amount > 10000` is checked when the status is set. Ann sets a payment of 100 to paid, which needs nobody. Then she changes the amount to 500,000. The status isn't set in that write, so nothing is asked. Changing the supplier afterwards gets around the sum over seven days.
*Fix:* The rule is about the row as it will be. If it's paid and any column in the rule changes, the approval is needed. The same goes for every `require set` with a `when`.

**P56. A quota misses questions asked through another table, and closes on ordinary ones.** Serious. Before 0.7, built in 3.22. *Ran: `ask.py`, first two lines.*
- "Appointments whose patient has HIV" returns appointments. No patient row is returned, stands behind a total, is picked by its key, or makes an empty answer. The quota on patients isn't touched.
- A page that shows "4,000 patients" above the first 20 has 4,000 rows behind a total. The table is closed for the rest of the day after opening it once.
- plugin-interface.md counts quotas in `release`, which only sees rows that come back. Totals, keys that found nothing and empty answers never get there.

*Fix:* Say what a quota is for: taking rows away in bulk. Count rows returned, rows picked by key, and one for each question that filters on the table, also through a link. A plain count without a filter on hidden or marked columns costs one. Put on the page that a patient asker can still work things out below it. The gate counts per question and not only in `release`.

## The access log

**P57. The log still misses who learned something.** Serious. Before 0.5. *Ran: `ask.py`, lines 2 to 4.*
- "Everybody in ward 0 whose diagnosis isn't HIV" returns 19 of 20 patients. All 19 are named. Patient 7 is the one you learned about, and isn't.
- "Appointments whose patient has HIV" names an appointment and no patient.
- For an empty answer the entry holds "the stretches that were looked at". With an index over ward and diagnosis nothing is looked at, so the entry is empty. With a scan it's the whole table. What the log says depends on the planner, which claim 5 rules out for quotas.

This holds with `wait` too. It's the third round in which a slightly different question gets past the list, and I don't think a longer list ends it.
*Fix, for the owner to decide:* Keep the list for "who saw this row". For tables with `wait`, also store the question itself with what was typed, sealed, together with the moment it ran. Somebody with the right to investigate can then run it again and see what it gave away. That needs history for those tables as long as the log is kept, and erasing a person has to cover the typed values. If that costs too much, the page should say that the log shows who got a row, and not everybody who could have worked something out.

**P58. A live list still uses up somebody else's allowance.** Medium. Before 0.5. *Ran in part: `ask.py`, last line.*
"Rows that arrive in a live list by themselves count once a day each." Bob adds or moves 50 *different* patients into the list Ann has open, and her last 50 looks are gone. The table is closed for her until tomorrow. My own fix in round 2 had this hole. Her part of the log goes the same way, since each batch is an entry in her name, and then she's refused in tables with `wait`.
*Fix:* Rows that arrive by themselves never use up a quota or somebody's part of the log. Once a list has brought more than a set number, it waits for a click, and that click counts.

**P59. "A tenth of what's left" doesn't keep the log free for others.** Medium. Before 0.5. *Ran: `fill.py`.*
One login takes its tenth every day. Of a share of 200 MB, 8 MB is left after 30 days and 0.36 MB after 60. Everybody else's tenth is then 180 entries a day, and doctors are refused in tables with `wait`. Entries stay for a year, so it doesn't recover. It takes weeks and there's a warning.
*Fix:* Work from a steady amount: the share divided by the days it's kept, and each person at most a part of that day's amount. What nobody uses is carried over.

**P60. Prices can still be wiped, in two steps.** Medium. Before 0.5. *Ran: `wipe.py`.*
Marking a column as personal also says whose it is. Mark `price` as belonging to whoever is in `created_by`, or to a person made for the purpose. The entries are sealed again with that person's key, and nothing is lost yet. Then that person is erased, on their own request. "So nobody can wipe a year of prices by calling them personal" isn't true.
*Fix:* For entries from before the marking, an erasure lists the columns and how many entries go, and somebody other than whoever marked the column has to agree. Until then they stay closed.

## Limits

**P61. A stolen administrator login frees itself through a second account.** Serious. Before 0.7, built in 3.23. *Ran: `stolen.py`, a search.*
A temporary limit "never touches the rescue actions", and naming an administrator is one. The thief names an ordinary account they also hold, or have just invited, as administrator. That account lifts the limit "for others". Two steps, and no second factor.
*Fix:* While somebody is limited, their rescue actions need the second factor that was there before the limit, like lifting their own. An administrator named by somebody who is limited can't lift that limit. If there's no such factor, it works from the machine.

## After a restore

**P62. With an ordinary change of administrator, the new rule leaves nobody or the wrong one.** Serious. Before 0.5, built in 5.11. *Ran: `restore3.py`, first two lines.*
On Tuesday Ben replaced Ann. Monday is restored. "Both days have to say yes", so neither is an administrator and nobody can go through the list. That's the first example of P6 again. cases.md makes an exception: "Tuesday's administrator goes through the list." After a takeover that's Mallory, and since "the tenant opens at once", she can decide that today counts before the operator acts.
*Fix:* The restore asks the operator, before anything opens, whose administrators count: today's, Monday's or named people. Today's is the default. Only they can decide the list. Put that on the page, and make cases.md say the same.

**P63. Two ways in which a restore opens more than it says.** Medium. Before 0.5, built in 5.11. *Ran the first: `restore3.py`. The second read.*
- "A row that's gone today goes by Monday's row." A note was public on Monday, made private on Tuesday and deleted on Wednesday. After restoring Monday it's public.
- The tail. When a disk dies, the last seconds of the log hadn't reached the backup. Nobody can tell what's missing from something that never arrived. An operator was told "done" about a dismissal, and the person is back without a word. If a missing tail does count as "a part of the log is missing", every tenant is closed after every such failure, which is P34 again.

*Fix:* For a deleted row, its last version counts as today's, as design.md already does for branches. Every restore says up to which moment it knows about permissions. Removing access is reported with whether the backup has it yet, and a setting can make "done" wait for that.

## Versions, people and pages

**P64. A new limit can close a table for the old version.** Medium. Before 2.22. *Ran: `rollout.py`.*
"A new limit counts from the first step", and "both versions work in between". If the new limit reads a column that the same change adds, it's unknown until that column is filled in. The old version then reads nothing, and every row it adds without that column is closed as well.
The page also doesn't say when an *old* limit goes. If it's kept until you finish, no combination opens more than one of the two versions. If it goes with the first step, a person can get in whom neither version lets in.
*Fix:* A limit on a new column starts counting once it's filled in, and until then `status` says so. Old limits go when you finish, like an old `allow`.

**P65. "The same human in a new account" can't always be known.** Medium. Before 0.5. *Read.*
- "A new account that replaces a deleted one" keeps walls and quotas. "Somebody makes a new `ann`, she starts with nothing." If it's another Ann, she gets the first one's walls. If it's the same Ann with another email address, she gets none.
- Two accounts at the same time are two humans to the core. That gets around walls, quotas, approvals and roles that don't go together.
- cases.md promises the first without any condition.

*Fix:* Say what identifies a human: the account of the installation, and on replacement whatever the login plugin proves, such as the same passkey or company login. An administrator can say that two accounts are one person. Put on the page that the core counts accounts it knows to be the same, and no more.

**P66. Loose ends.** Minor. Before 0.6. *Read.*
- design.md line 209 still says people "can only give what they have themselves and may pass on".
- `Asking` in plugin-interface.md has no kind (member, guest, support, service, agent), nobody who stands in, and no network or device. P35, P39 and P49 are answered with those.
- benchmarks.md doesn't have the new goal of 1 ms for moving a folder or changing a team.

*Fix:* As each line says.

## P31 to P51

| Finding | Now |
|---|---|
| P31 Role contents | Closed |
| P32 Using and giving | Closed. P53 and P54 are new problems with the split |
| P33 Restore repairs nothing | Partly. Mistakes can be repaired, and a takeover depends on who's first (P62) |
| P34 Every tenant closed | Closed. P63 has an open question about the last seconds |
| P35 Standing in | Closed |
| P36 Quotas and walls by asking | Partly. Walls closed, quotas not (P56) |
| P37 Wiped or aimed | Partly (P58, P65) |
| P38 Approval on the action | Partly (P55) |
| P39 `for members` | Closed |
| P40 Weaker keys | Closed |
| P41 Totals only | Closed. What's left is on the page as a known limit |
| P42 `keep_level` | Closed |
| P43 Learning unnamed | Partly (P57) |
| P44 Marking as personal | Partly (P60) |
| P45 One person fills the log | Partly (P59) |
| P46 Temporary limits | Partly. Renewing is closed, a stolen administrator login isn't (P61) |
| P47 The clock | Closed |
| P48 Aiming `lotaki-watch` | Closed |
| P49 Plug points | Closed, apart from fields in P66 |
| P50 Ordinary work | Partly. Work goes on again, and P52 and P54 come from the fix |
| P51 Loose ends | Closed. P64 is about the new rule for versions |

## The claims

| Claim | Result | Because of |
|---|---|---|
| 1. All closed, nothing new opened | Broken | see above |
| 2. Using and giving | Broken for one person alone. One administrator can work only by naming a second | P53, P54 |
| 3. After a restore | Held for rows that exist on both days, and for repairing a mistake. Broken for administrators, deleted rows and the tail | P62, P63 |
| 4. Counting humans | Held for standing in, branches, keys and support. Broken for accounts | P65 |
| 5. What a quota counts | Broken | P56 |
| 6. Aiming at a colleague | Held for walls, which can be reset, and temporary limits. Broken for quotas | P58 |
| 7. The access log | Broken | P57, P59, P60 |
| 8. Moving and teams in constant time | The time held. "Without opening anything" didn't | P52, P54 |
| 9. Two versions of an app | "Never opens more" held if old limits stay until the end, which the page doesn't say. "Both work" broken | P64 |
| 10. Documents agree | Broken in small things, and in P52 and P62 | P52, P62, P66 |

**What held**
- *Ran:* with old limits kept until the end, none of the 16 combinations of two versions opens what neither does.
- *Read:* taking back covers role contents and ordinary edits. A right to give, with its conditions, can't be widened by passing it on.
- *Read:* one human behind two names counts once for approvals, walls, quotas and roles that don't go together. Nobody can add a purpose or a fact to a key.
- *Read:* a limit counts for guests and share links. Loosening an approval needs the same approval.
- *Read:* moving a folder can be checked by the folder alone, as long as what's in it gets access only through the folder. Whoever may share the folder could open its contents anyway.
- *Read:* the plugin's picture can no longer be changed by somebody else, and its limits can't go on for ever.

## What was run and what was only read

Run, on made-up data: ten small Python models in `lotaki-permissions-review.round3-models/`. `giving3.py` and `stolen.py` are small searches, and `rollout.py` goes through all 16 combinations. The others are worked examples that follow the text. They show what the text allows, and not what code would do. Reading "adding a row" to include team members is the literal reading, and cases.md contradicts it, as P52 says. Nothing was run in fabriq or Warden, no document or repository was changed, and my suggested fixes haven't been tested.
