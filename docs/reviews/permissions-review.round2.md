# Review of permissions, the access log, login and graph plugins: round 2

30 December 2026. Level: Deep. Frozen copy `lotaki-docs-round3`, checksum `a085ab650907f26a9206ef33670c3779299169f5`, checked before and after. Merging tables, the 13 open agent problems and Studio's code were left out.

**Result: something real is left. 22 of the 30 old findings are closed and 8 are partly closed. There are 21 new findings, P31 to P51: 16 serious, 4 medium and 1 minor.** Four of the serious ones come from fixes to round 1 (P33, P34, P44, P47).

"Serious", "before", *ran* and *read* mean the same as in round 1.

## Taking back and giving

**P31. The trick from P3 still works through a role's contents.** Serious. Before 0.5. *Ran: `giving2.py`, 1.*
"Each entry remembers which other entry it rests on" covers giving a role to somebody. Adding a permission to a role isn't such an entry. Ann is a manager and also holds the custom role `helper`, both from the administrator. She may add what she has to `helper`, so she adds `asset.delete` and `roles.give`. The administrator takes `manager` away. Nothing is listed, and Ann keeps both, as does everybody else with `helper`.
The same gap exists for the ordinary edits: a document Ann moved into Bob's folder, or a team she put somebody in, rests on nothing. And if Ann's own right came from a team, that's a row in a table and not an entry.
*Fix:* Each permission in a role, each included role, and each ordinary edit that opened something remembers what its author's right rested on. All of them are on the list when that right goes, whether it came from a role or a team.

**P32. "You can only give what you have" clashes with three other rules.** Serious. Before 0.7. *Ran: `giving2.py`, 2 and 3.*
- *Two roles that don't go together.* Whoever has both can use neither. So an administrator with both can give neither, and one with only one of them can't give the other. In a search from one first administrator, no order of steps ever staffs both duties.
- *Asking for access.* "Nobody has it all the time" means that nobody has it to give, so nobody can say yes.
- *Administrators who shouldn't see everything.* To give a doctor `patient.read`, an administrator has to have it.
- An operator who gives a tenant's administrator the second role of such a pair switches off the first. If that's the administrator role, the tenant has none. `home` can't look at the tenant's rows, so nothing refuses it.

*Fix:* Split "may use" from "may give". A right to give names what and where, is itself given that way, and can't be used for yourself. The administrator role can't be half of such a pair.

## After a restore

**P33. A restore can't repair a mistake or a takeover any more.** Serious. Before 0.5, built in 5.11. *Ran: `restore2.py`.*
- "Whatever took access away since the backup is applied again", for everything that decides access. A column a rule asks about, such as `status == "published"`, is part of that. On Tuesday a script sets 1,000 articles to draft. You restore Monday to repair it, and all 1,000 are draft again. scale.md says restoring is what protects you from a mistake.
- "Administrators are the ones you have today." Mallory steals a login on Tuesday, makes herself administrator and removes the rest. After restoring Monday she's the only administrator, and every removal she made is applied again. The page only gives a choice for what *gave* access.

*Fix:* Restore the rows as they were, and never write today's values into them. Until someone has chosen, a row is open only to people whom both Monday's and today's state let in. An operator on the machine can choose the permissions and administrators of a named moment instead, and that's logged.

**P34. After a disaster every customer is closed until their own administrator turns up.** Serious. Before 5.11. *Ran the sum: `restore2.py`.*
"Until an administrator has gone through the list, the tenant is closed to everybody else." That also holds if a disk died, nothing differs and the list is empty. With 5,000 tenants whose administrators turn up after 20 hours on average, 1,520 are still closed after a day. Services are shut out as well, and the page doesn't say what `full_access` may do. An operator can shut a customer out by restoring them.
*Fix:* What was taken away is already in force, and what was given is only listed, so there's nothing left to close for. Close a tenant only if the copy is missing or old, and let an operator open it with a reason that the customer sees.

## The new ways to decide

**P35. Standing in turns one person into two.** Serious. Before 0.7, built in 4.15. *Ran: `memory.py`, 1 to 3.*
Walls, quotas, approvals and roles that don't go together all count people. When Ann stands in for Bob, the page only says that it "never gives more than the person has" and that both names are logged.
- Ann has opened bank A. Standing in for Bob, she opens bank B.
- She has 200 looks a day, and 200 more for each person she stands in for.
- She approves a payment as herself and again as Bob. agents.md says an approval needs a login "where that person signed in themselves", but that's about agents, and this page doesn't take it over.
- She enters a payment as herself and approves it as Bob.

Signing in as a customer has the first two as well.
*Fix:* Anything that remembers or counts people looks at every human in the chain, and the strictest answer wins. Two approvals with one human behind them are one.

**P36. Quotas and walls can be passed by the way you ask.** Serious. Before 0.7, built in 3.22. *Ran: `memory.py`, 1 and 2.*
- "For a list, it counts the rows you're sent." A count sends none. A five-digit number is found with 17 counts, and the quota is untouched. Searching for "is there a patient with…" works the same way.
- A list of all files, before you've opened anything: each row is checked against what you had open, which was nothing, so both banks come back in one answer. The same goes for joins and totals over both.
- It isn't said whether 200 means 200 different patients or 200 looks, or what applies to a service, which isn't a person.

*Fix:* Count every row a question could tell you something about, totals and empty answers included, and refuse filters on single rows once the quota is used up. A question that touches two sides of a wall is refused, or has to name a side first. A quota says what it counts, and for which kinds of caller.

**P37. What walls and quotas remember can be wiped, or used against someone.** Medium. Before 0.5. *Ran in part: `memory.py`, 1 and 2.*
- *Wiped:* a deleted account that's made again "starts with nothing". That's right for roles. It also clears her walls, her quota, a block and a temporary limit.
- *Used against someone:* Bob changes 200 rows in Ann's live list, and her quota is gone without a click. He gets her to open a competitor's file, and she's shut out of her own customer's for good. Nobody is named who can undo that.
- *Not said:* whether a look in a branch counts in the parent, which day "per day" means, what a quota does while the clock is in doubt ("a condition on the time is unknown" would close it for everybody), whether a restore keeps walls opened since, and what's left when a person is erased.

*Fix:* Limits follow the human, also into a new account, for as long as they last. Rows that arrive by themselves count once a day for each row. A wall has an owner who can reset it, and that's logged. Answer the five open points on the page. The clock rule for ends works for quotas too.

**P38. Approval sits on the action, and one person can get around it.** Serious. Before 0.7, built in 4.15. *Ran in part: `memory.py`, 3.*
- `approve by 2` belongs to `action pay`. Whoever may update the `payment` table can set it to paid without the action. An import, a merge, an undo or a hook can too. So this one doesn't end "as an `allow` or a `require`".
- Approvals can be "changed while running by whoever has the right". One administrator raises the 10,000 to a million, pays, and puts it back.
- Three payments of 9,999 need nobody.
- Unlike agents.md, the page doesn't say that a yes counts once or when it runs out. January's yes could pay in June, or twice.

*Fix:* Write it as a `require` on the change of the row, so every route meets it. Loosening an approval needs that same approval. A yes counts for one use and has an end. Let the limit look at a sum over time, and say that splitting is otherwise possible.

**P39. A limit "for members" lets in whoever is none of the four kinds.** Serious. Before 0.7. *Ran: `memory.py`, 5.*
The kinds are members, support staff, services and agents. An outside person with a share, or somebody with a share link, is none of them. In the page's own example `require user.site == site for members` then says nothing about them, and they get further than a member from Lagos. It's also open what counts for somebody who is both a member and support staff, or for an agent with an identity of its own that a member started.
*Fix:* A limit counts for everybody except the kinds it names, as in `except support`. Everybody has at least one kind, guests included, and with two the limit counts if either is limited.

**P40. A key can be "weakened" into more access.** Serious. Before 0.7, built in 5.6. *Ran: `memory.py`, 4.*
A key without a purpose gets nothing from `require purpose == "treatment" or …`, because the purpose is unknown. If its holder can add a purpose like any other restriction, "without asking the server", the same key opens the table. The same is true of any fact a rule asks for. Purposes also have no order, so changing one into another isn't weaker.
*Fix:* A weaker key can only add checks that come after the normal answer: fewer permissions, fewer rows, an earlier end. Purpose and other facts are set by the server when the first key is made, and can never be added or changed.

**P41. "Totals only" gives away more than the page admits.** Serious. Before 0.7, built in 3.21. *Ran: `totals.py`, 1 to 4.*
The page only warns about one person joining. These need no change at all:
- A department of 11 and its 10 men, both allowed totals. The one woman's salary is the difference.
- Ten *rows* aren't ten people. Twelve payslips of one person pass.
- `max` or `min` is always somebody's real value, in a group of any size.
- Someone who may add rows but not read them pads a group of one with ten rows they know, perhaps in a branch where nobody notices.

*Fix:* Count people and not rows, and name the column that says who it is. Refuse `min`, `max` and totals that one person makes up most of. When a group is hidden, hide enough of the totals next to it as well. Don't count rows the asker added. Put the rest on the page as known limits.

**P42. `keep_level` ends with the task.** Medium. Before 0.7, built in 11.10. *Read.*
"A task that has read something secret can only write to places that are at least as secret." The next run of the same session still has the older messages, and so does a program that starts a second task. For outside text, agents.md already carries this over to later runs of the session, to helpers and to summaries.
*Fix:* Use those same rules for levels, and say that for an outside program it only holds if every task of that login carries the level on.

## The access log

**P43. You can still learn things about a patient without being named.** Serious. Before 0.5. *Ran: `totals.py`, 5.*
- Ask for "patient 7, and diagnosis isn't HIV". The answer is empty, so you know. The entry has no rows, because it lists "the rows that were returned", and no typed values.
- Ask how many of 20 have it, and then how many without patient 7. Both groups are over 10, so both are "a total over a question".

It works in tables with `wait` too.
*Fix:* In tables with `wait`, log the rows a question picks by key or by a unique value, whether they come back or not, and all rows behind a total. Elsewhere keep the stretches of keys for totals and empty answers too, so the log can say "may have".

**P44. Marking a column as personal wipes its log.** Serious. Before 0.5. *Read.*
"If you mark a column as personal later, its older values in the log were sealed by column, and Lotaki destroys that column's key." So whoever may change the schema marks `price` as personal, and a year of old and new prices is gone for every row, for good. "No rule and no role allows changing or deleting an entry" isn't true then. My own fix in round 1 pointed this way.
*Fix:* Seal those values again with each person's key, in new blocks that refer to the old ones, and only then destroy the column's key. Until that's done they stay closed. A hold stops it, and it's listed in the part that's always on.

**P45. One person can fill their own tenant's log.** Serious. Before 0.5. *Ran the sum: `logfull.py`.*
A share for each tenant protects the others and not the tenant itself. With 50 tenants on a 100 GB disk a share is 200 MB. An entry with 1,000 rows takes 2 to 8 KB, so one login at 20 lists a second fills it in 20 to 75 minutes. After that:
- Tables with `wait`, such as patient records, are closed to the whole tenant. The page doesn't except emergency access.
- Everywhere else that person reads and changes things with only a count, and `lotaki-watch` sees nothing.
- Entries can't be dropped early, so only more disk helps.

*Fix:* Share it out by person within a tenant too, and slow down or refuse whoever fills it, and not the others. The count says who and which table. Emergency access uses the room that's held back.

## Limits, the clock and `lotaki-watch`

**P46. Temporary limits don't stop the one login that matters most, and can go on for ever.** Serious. Before 0.7, built in 3.23. *Read.*
- Lifting a limit is a rescue action for administrators. A stolen administrator login lifts its own.
- "24 hours at most" says nothing about renewing. A new one every day, or one on the person, then the login, then the key, keeps somebody out for good. "It can't be used for that" isn't on the page.
- Nobody says who may make one, apart from a plugin.
- Someone without a second factor can't get past step 2. If they can add one at that moment, the thief adds their own.

*Fix:* Your own limit can only be lifted with a second factor that was there before the limit, or by somebody else. If you're the only administrator, it works from the machine. Making one is a right of its own. All limits on one person add up to a maximum per month, whatever they're on, and going past it needs a person.

**P47. A customer's administrator can confirm the clock for everybody.** Serious. Before 0.5. *Read.*
"Rescue actions" include "confirming the clock", and "they need the administrator role". Two sections later it's done "on the machine itself", without a login. There's one clock for all lanes (storage-core-plan.md), and confirming a wrong time starts everything that deletes by age, for every tenant.
*Fix:* Take it off that list. Only the machine can do it.

**P48. `lotaki-watch` can be aimed at a colleague, and switched off.** Serious. Before 5.29, on paper in 0.6. *Ran: `watch.py`.*
- *Aimed:* a live list logs every batch of changes as a read. Bob changes 500 rows that Ann has open, and Ann is held back. So does giving her a lot of new work. Actions by somebody standing in for her, by support signed in as her, or by a program that may name her count for her picture too, or the page doesn't say.
- *Switched off:* "If it wants to limit more than a few people at once, it stops acting." Do the above to four colleagues, and then take the 4,000 customers yourself.
- *Trained:* "'That was fine' counts for the next time", and nobody says who may click it.

The page's list of what it misses leaves out a full log, a login shared by several people, roles with one member, new staff, and that the tables you mark as never held back are often the ones a thief wants.
*Fix:* Count only what somebody asked for, and by the human who asked. The brake stops new limits from that one cause, keeps the ones for the strongest cases and tells a person at once. "That was fine" can't come from the person it's about, and is logged. Add the missing points to the page.

**P49. It can't be built from the plug points listed.** Medium. Before 0.6. *Read.*
- A worker reads "the change log". The access log is stored apart from it, and no plug point follows it.
- "From a country she's never been in" and "from where": no entry holds a network, place or device.
- Step 4 ends a login or stops an agent. That isn't a temporary limit, though the page says it can only make those.
- Reading the log is logged. The worker's own batch is a new entry, which is a new batch.
- An alert by email or webhook holds a name and a reason, and isn't erased with the person.

*Fix:* Add "follow the access log" as a plug point, with a right of its own and one entry a day for it. Put the network and device in the entry as personal values. Make step 4 a limit on the login that covers everything but signing in again. Send a link in alerts and no details.

## Building it

**P50. "Writing one takes the right to give what it opens" stops ordinary work.** Medium. Before 0.6. *Ran: `ordinary.py`.*
- In the page's own example, adding an asset at a site opens it to everybody who may view that site, and to its managers. An engineer who may insert assets has no right to give, so they can't add one. The page doesn't say whether an insert counts.
- A customer adds `require status != "archived"`. From then on nobody without the right to give can un-archive anything, in an app that worked yesterday. The customer can't add `freely`, since that's in the schema.
- The cost isn't among the goals. Adding someone to a team with 100,000 shares, or moving a folder with a million files that have rules of their own, means comparing every one: about 0.2 and 2 seconds at 2 microseconds each. The 2 microseconds are a guess of mine and have to be measured.

People will write `freely` everywhere, and P1 is open again.
*Fix:* An insert takes only the insert right, on the row as it will be. A customer's own `require` never makes a write harder, and the page says that it can therefore be lifted by changing the column. Compare by the permissions a team or folder carries and not row by row, refuse what can't be compared, and set a goal.

**P51. Loose ends in the pieces and pages.** Minor, except the first two. Before 0.5. *The first, third and fourth checked with a script.*
- 0.5 doesn't list walls, quotas, temporary limits, a year of history for everything that decides access, or approvals that wait. 0.8 fixes the format after it.
- "The old and the new rules both have to say yes" until you finish a change. A new `allow` then does nothing for the new version of the app, though cases.md says both versions work. Only new limits should count early.
- 3.20 compares with the slow version and runs before 4.15 and 5.6. Unlike 3.6 and 3.19 it isn't extended later, so approvals, standing in, weaker keys and a surer login are never compared.
- 1.17 and 1.19 write rows and read them in full, and don't wait for the gate in 1.28.
- cases.md still says that a report over a million rows gets "a count and a hash". permissions.md now says stretches of keys.
- design.md still says that the facts deciding access are "read in the same transaction as everything else". permissions.md says "as they are now".
- fabriq-match.md puts walls, quotas and approvals under 3.21. They're 3.22 and 4.15.

*Fix:* As each line says.

## The old findings

| Finding | Now |
|---|---|
| P1 Ordinary edits | Partly. The hole is closed, and the rule can't be used as written (P50) |
| P2 `not` | Closed |
| P3 Giving in a circle | Partly. Closed for roles given to people, open through a role's contents (P31) |
| P4 Global role after "done" | Closed |
| P5 Two roles that don't go together | Closed. P32 and P35 are new problems with it |
| P6 Restore | Partly (P33, P34) |
| P7 Clock in doubt | Closed. P47 is a contradiction in the new text |
| P8 Ends at the commit | Closed |
| P9 Reused keys | Closed. P37 is a side effect |
| P10 Column limit | Closed |
| P11 Conditions and tasks | Closed |
| P12 Last administrator | Closed. One case from `home` is in P32 |
| P13 Pinned reads | Closed. One old sentence is left (P51) |
| P14 Rules lane by lane | Closed. P51 has a side effect |
| P15 Questions that leak | Closed |
| P16 Log shows hidden values | Closed |
| P17 Reading unnamed | Partly (P43) |
| P18 Kinds of read | Closed |
| P19 Full log | Partly (P45) |
| P20 Ways to hide | Partly. All four are closed, and P44 is a fifth |
| P21 Chain of hashes | Closed |
| P22 Personal data in the log | Partly. The fix for later marking is P44 |
| P23 Two records | Closed |
| P24 "Who could see this on 3 March?" | Closed |
| P25 The example | Partly. Shares are right, and `for members` isn't (P39) |
| P26 Login plugin | Closed |
| P27 Graph plugins | Closed |
| P28 The gate | Closed. Two pieces are left (P51) |
| P29 Pieces and cases | Closed |
| P30 Warden features | Closed |

## The claims

| Claim | | Because of |
|---|---|---|
| 1. One clear answer | Broken | P39, P40 |
| 2. No access that wasn't given | Broken | P31, P40 |
| 3. Taking away counts at once | Held, apart from what stays through P31 | |
| 4. Restore, move, branch, undo, import, schema | Broken for restore | P33, P34, P51 |
| 5. Questions and errors tell nothing | Held | |
| 6. The log misses nothing | Broken | P43, P45 |
| 7. `wait`, full, hashes, minimums | Broken | P44, P45 |
| 8. Fits with erasing | Broken in part | P37, P44, P49 |
| 9. Can be stored and built | Broken | P51 |
| 10. Login plugin | Held | |
| 11. Graph plugins | Held | |
| 12. Documents agree | Broken in small things | P47, P51 |
| 13. fabriq and Warden | Held, apart from one piece number | P51 |
| 14. New ways end in one check | Broken | P35, P36, P38, P40 |
| 15. Walls and quotas | Broken, except requests at the same moment and a crash | P35, P36, P37 |
| 16. Several people | Broken | P35, P38 |
| 17. Masks and totals | Masks held, totals broken | P41 |
| 18. Temporary limits | Only taking away and logging held | P46 |
| 19. `lotaki-watch` | Broken | P48, P49 |
| 20. Ordinary edits | Broken | P50 |
| 21. Closed after a restore | Broken | P34 |

**What held,** all by reading:
- `not unknown` stays unknown, and `.only` is compared after the rules have run as Ann.
- A role taken away in `home` waits for every lane. The end of access is compared with the time of the commit.
- `require set` covers inserts and upserts. Giving carries conditions and the limits of a key along.
- Two requests at the same moment can't both pass a wall or a quota, since the entry goes through the commit thread. A crash loses looks and gives none.
- A masked value can't be saved over the real one, or searched. `last(4)` of a value with four characters or fewer shows all of it, so refuse that.
- Worked-out links and shortcut indexes no longer show hidden nodes. Invitations and signing in as a customer give nothing extra.

## What was run and what was only read

Run, on made-up data: seven small Python models in `lotaki-permissions-review.round2-models/`, and a script over the pieces and cases, which found no loops and no case with a missing piece. The models are mine and follow the text. They show what the text allows, and not what code would do. Several, such as `memory.py`, are worked examples and not searches. `watch.py` uses a simple rule of my own for "unusual", so its numbers are only an example. The waiting time in `restore2.py` is an assumption. Nothing was run in fabriq or Warden this time, and no document or repository was changed. My suggested fixes haven't been tested.
