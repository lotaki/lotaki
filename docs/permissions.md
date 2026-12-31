# Permissions, and a record of who saw what

Status: draft 6, 30 December 2026. Planning only. Reviewed three times. The answers to the last 15 findings, together with the rules for `past` range scans, time windows and distinct quotas, are in here, and nobody but the author has checked them yet.

Who may see or change something is decided inside the database, on every read and write. You don't add a permission service next to it, and no way of asking goes around it. This page covers roles, sharing, conditions and the access log. The rules for hidden columns, links and writes made for someone else are in [design.md](design.md), and they apply here too.

## The basic ways to give access

You can use one, or mix them in one table.

| Way | Often called | Example |
|---|---|---|
| Roles | RBAC | Engineers may edit assets |
| Relationships | ReBAC | Whoever may view a folder may view the files in it |
| Conditions | ABAC | Only at your own site, only during office hours, only orders under 5,000 |
| A task | | This agent may read these two tables until six o'clock |

All of them end up in the same check, and that check becomes part of the query plan. [More of them](#more-ways-to-decide) follow below. A list never holds rows you'd have to filter out afterwards.

## Writing the rules

The exact words, and the order in which a decision is made, are in [spec/access.md](spec/access.md).

```
table asset {
  belongs to site                       // the link a role's scope follows
  share owner > editor > viewer with person, team
  viewer also from site                 // whoever may view the site may view its assets

  allow read            when can(read) or viewer
  allow update          when can(update) or editor
  allow update of tags  when viewer
  allow delete          when can(delete) or owner

  require user.site == site             except support
  require set price     when can("asset.price")
}

role engineer {
  asset.read, asset.update, work_order.*
}
role manager includes engineer {
  asset.delete, asset.price
  may give engineer
}
```

- **`allow`** opens something. One that says yes is enough. Without any, the table is closed to people.
- **`require`** is a limit that nothing gets past, whatever role or share you have. All of them have to say yes. To keep somebody out, you write a `require` that they fail. It counts for everybody except the kinds it names. There are six: members of the tenant, guests (somebody with a share or a share link and nothing else), your support staff, services, agents, and nobody, which is anyone without a login or a share link. Everyone is at least one of them, and somebody who is two is limited if either one is. In the example your support staff has no site and needs none.
- **`update of`** speaks about single columns. An `allow update of tags` lets you change the tags and nothing else.
- **`require set`** limits a column however it gets its value, and as long as it has it: by an update, an upsert, an import, or an insert with anything but the default. Otherwise somebody could delete the asset and add it again with another price. If the line has a `when`, a change to any column in that condition is checked as well.
- **`can(read)`** asks whether one of your roles has `asset.read` for this row.
- **`owner > editor > viewer`** says that an owner is also an editor, and an editor also a viewer.

Every table has `read`, `insert`, `update` and `delete` permissions without you declaring them. You can add names of your own, such as `invoice.approve`, and use them in rules, actions and your own code. Each permission has a number that's never used again. If you drop the table `asset` and make a new one with that name, the old roles say nothing about it.

A transaction is accepted or refused as a whole. The answer names the table and column, as far as the person may know about them, so an app can send the rest again.

### Yes, no and unknown

A rule can end in a third way: Lotaki can't tell. That happens when the person lacks a fact, a value was erased, a chain of links is too long, the clock is in doubt, a plugin the rule needs is missing, or the rule runs into an error or a limit.

**Unknown never opens anything, and `not unknown` is still unknown.** Without that second half, `require not blocked` would let somebody in as soon as the block sits one folder too far away. `yes or unknown` is yes, and `no and unknown` is no. If you want to ask whether a value is there at all, `is empty` gives a clear answer for a column that's really empty. `why` tells an administrator what couldn't be found out.

## Roles

A role is a set of permissions, and it can include other roles. There are three places it can come from:

| Role | Who makes it | Where it counts |
|---|---|---|
| In the schema | You, as the developer | In every tenant |
| Global | Your operators, while running | In all tenants, a list of them or a group of them |
| Custom | A customer's own administrators, while running | In their tenant only |

You give a role to a person, a team, a service or an agent, for a **scope**: the whole tenant, everything that belongs to one row such as a site or a project, or a single row. It can have a start, an end and a condition. So "Ann is an engineer at the Lagos site until Friday" is one entry.

Customers can build any role they like out of the permissions that their administrators may give. You name those in the role `administrator`, as `may give asset.read, asset.update`. They can add a `require` of their own, which only ever narrows. Removing or loosening one opens something, so it counts as giving access. They can't widen what your schema allows, or see that you have permissions they don't have.

A global role is how your support team works across customers. The customer sees who has one, and sees in their own log what was done with it. Your schema can let customers turn such access off, or ask them first.

An entry names a person, a team or a row, and which life of it. If Ann's account is deleted and somebody makes a new `ann`, she starts with nothing. The same goes for a site or a team that's made again under the same key.

## Relationships

Sharing one row with a person or a team is an entry too, with the same end time and condition. `also from` passes access along a link, for folders in folders, or for a project and its tasks. Teams can hold teams.

Moving a folder changes who may see what's in it at that moment, because nothing is copied down. A chain may be 32 links long, and a loop is refused when it's made. If a chain is longer, the answer is unknown, and the administrator is told why.

Finding everything Ann may see among ten million rows is the hard part. There are two ways: start from the row and look up, or keep a list of who can see what and update it with every change. The second reads faster and makes moving a big folder slow. Piece 3.17 measures both before anything is chosen.

## Limiting one task

```rust
let job = acme.as_person(ann.id)
    .only([Asset::CAN.read, Report::CAN.insert])
    .until(six_o_clock);
```

This is Ann's access cut down to two permissions, with an end. It can never be more than Ann has at that moment. The rules run as Ann first, and then the operation is compared with the list. Taking permissions away from her before the rules run would go wrong with `require not can("contractor")`: she'd be refused, and her own key let in. A key for an outside program, a run of an agent and a share link are all this same thing. A task can be given an ID, and then everything done with it can be found, limited or stopped at once.

**A program that offers functions** ([dx.md](dx.md#an-app-without-rust)) runs them with the access of whoever calls, for that one call. Its login therefore needs a right to offer them, for named functions and tenants. An operator gives it, on the machine Lotaki runs on. It counts as giving access and is always logged, because a program with it sees what its callers see. The right to change the schema doesn't include it, or a developer who may not read patient notes could see each one that a doctor's call reaches. The right lets it answer calls and nothing more: what a function may write is in the schema, and a program that offers one that names more is refused.

## More ways to decide

Some rules don't fit in roles, relationships and conditions. These come with Lotaki too. Each one ends as an `allow` or a `require`, so there's still one check and one answer.

| Way | Often called | What it's for |
|---|---|---|
| Owner | DAC | Whoever made a row owns it and may share it. The schema says if an owner can hand it on |
| A list on the row | ACL | The shares above, seen from the row |
| Levels and labels | MAC | A row or column is "secret" or belongs to "legal", and you need that clearance. A customer or an owner can't share their way past it |
| Purpose and consent | PBAC | Health data may be read for treatment and not for marketing, and only while the patient agrees |
| Walls | Chinese wall | Once you've opened one bank's file, its competitor's files are closed to you |
| Quotas | Usage control | At most 200 customers a day for each person, so nobody walks off with the whole list |
| Several people | Four eyes, quorum | Setting a payment above 10,000 to paid needs two others to agree |
| Asking for access | Just in time | Nobody has it all the time. You ask, somebody agrees, and it ends by itself |
| Standing in | Delegation | Ann covers for Bob for two weeks, with the part of his access he picks |
| A surer login | Step-up | You signed in this morning. To see salaries, confirm with your second factor now |
| Keys that can be cut down | Capabilities | Whoever holds a key can make a weaker one from it and pass that on, without asking the server |
| A part of the value | Masking | Support sees `•••• 4321` and never the whole number |
| Totals only | Aggregate access | An analyst sees the average salary of a department and no single one |

```
table patient_note {
  level secret
  label medical

  require purpose == "treatment" or (has patient.consent where it.kind == purpose)
  require login.second_factor within 15 minutes
  limit   200 different patient per person per day
}

table customer {
  show card_number as last(4) unless can("customer.card")
}

table payment {
  require set status "paid" approved by 2 with "payment.approve"
          when amount > 10000 or sum(amount, same supplier, by paid_at, 7 days where status == "paid") > 10000
}
```

What you need to know about each:

- **Levels and labels** are always limits. A row without one that should have one is closed. Lowering a level is a permission of its own. If you turn on `keep_level`, a task that has read something secret can only write to places that are at least as secret. That carries over to later runs of the same session, to helpers and to summaries, by the same rules as outside text in [agents.md](agents.md). For a program of your own it holds only if every task of that login carries the level on. It's meant for agents and programs, since a person can always retype what they saw.
- **Purpose** is stated when a task starts and set by the server with the first key. It can never be added or changed after that. It's logged. Lotaki can't check that somebody tells the truth about it. It can make sure that a program made for marketing never gets more than marketing may see. Consent is a row, so taking it back counts from the next read.
- **Walls and quotas** remember what you did. They don't use the access log for that, since it can be off or a second behind. They keep an entry of their own, saved before the answer goes out. Two requests at the same moment can't both slip through, because the entry goes through the commit thread. A quota is taken in small portions, so a crash can cost you a few looks and never gives you extra ones.
  - *What a quota is for:* nobody should be able to carry the table off. It doesn't stop somebody who works something out with careful questions, and that's not its job.
  - *What a quota counts:* different rows of the named table in that period, in the tenant's time zone (followed along the link to that table when the rule sits on a child table such as `patient_note`). That's every row you got, every row you picked by its key or a unique value whether it came back or not, and one for each question that filters on the table, also through a link from another table, whatever comes back. "4,000 patients" above a list costs one. Keyed fingerprints of the rows counted in the current period sit in `used` so opening the same patient twenty times still counts as one, and only new ones or filter-only question portions are written before rows leave; erasing a counted row removes its fingerprint from `used`. When a quota is used up, the table is closed to you until the next period.
  - *Live lists:* rows that arrive by themselves never use up your quota or your part of the log. Otherwise a colleague could empty it by adding rows. After 50 of them the list says "more" and waits for a click, and the rows you then get count.
  - *What a wall counts:* a question that touches two sides is refused until you name one. A wall has an owner who can reset it for somebody, with a reason. It remembers for a year unless you change that.
  - *Who it counts for:* the human, also in a branch and after a restore. Lotaki knows a human by their account. A new account goes on where a deleted one stopped if the login plugin proves it's the same person, for example with the same passkey or company login, or if an administrator says so. Two accounts nobody has connected are two people to Lotaki, for quotas, walls, approvals and roles that don't go together. Another Ann with the same name starts with nothing. For erasing, all that stays is a fingerprint without a name, until the limit has ended. A service has a quota only if the schema gives it one. If the clock is in doubt, the last day goes on.
- **Several people** means different humans, and none of them the one who asked, however they got the permission. They agree to exactly what they were shown, as [design.md](design.md) says about approvals. A yes counts for one use and ends after 7 days unless you change that. If somebody's permission is taken away before it's used, their yes no longer counts. It's about the row as it will be: a payment above 10,000 that's paid needs the approval, and so does any later change to its amount, supplier or another column the rule looks at. An import, a merge, a hook and an ordinary update meet it like an action does. Loosening it needs the same approval as the payment. Splitting an amount gets around a plain limit, which is what the sum over seven days is for: it names the date or time column (`by paid_at`), filters which rows count (`where status == "paid"`), sums peer rows with full access, and counts future dates too so post-dating a row never gets past it.
- **Asking for access** sends the question to whoever may give it. What you get is an ordinary role or share with an end.
- **Standing in** never gives more than the person has at that moment, and never turns one human into two. Whatever remembers or counts people looks at every human in the chain, and the strictest answer wins: walls, quotas, approvals, roles that don't go together. The same goes for support signed in as a customer. Both names are in the log. A permission can be marked as never to be lent.
- **A surer login:** the answer says what's missing, so your app can ask for the second factor and try again. A live query stops when the time is over.
- **Keys that can be cut down** are only ever weakened: fewer permissions, fewer rows, an earlier end. Those are checked after the ordinary answer, so none of them can turn a no into a yes. Whoever holds a key can't add a fact or a purpose. Ending the first key ends every key made from it.
- **A part of the value** comes back as a type of its own, so nobody saves `•••• 4321` over the real number. Filters, sorts, search and totals treat the column as hidden. If the value is as short as the part, nothing is shown.
- **Totals only** works on totals the schema defines, over groups of at least 10 different people. You name the column that says who it is, because twelve payslips can belong to one person. `min` and `max` are refused, since they're always somebody's real value, and so is a total where one person makes up more than half. When a group is hidden, enough of its neighbours are hidden with it. Rows you added yourself don't count. Free questions aren't allowed.
  - *What still gives something away:* two totals that differ by one person, such as everybody in a department and all the men in it, and the same total before and after somebody joins. The schema tool warns about the first when it can see it. Adding noise comes later, if you need it.

**Dynamic** also means that none of this needs a deploy. Levels, purposes, walls, limits and approvals can be changed while running by whoever has the right, inside what your schema allows. Loosening one of them opens something, so it counts as giving access.

### Unusual behaviour

Changing somebody's access because they behave unusually isn't part of the core. It's a plugin, `lotaki-watch`, and [plugins.md](plugins.md) describes it. The core has the part it stands on: a **temporary limit**.

- It's a `require` on one person, login, key or task. It can only take away, and it has a reason and an end, 24 hours at most unless you change that.
- Making one is a permission of its own. All of them on one human add up, whatever they're on, to at most 72 hours in a month. Going past that takes a person with the right, each time.
- The schema names what it may touch, such as exports, long lists or salaries. It can also cover everything a login does apart from signing in again. It never stops the rescue actions or emergency access, though they can ask for your second factor, and it never touches a table you've marked as `never limit`.
- Every limit is in the part of the log that's always on. Whoever has the right can lift it for others. Your own you can lift only with a second factor that was there before the limit, so a stolen login can't free itself or add a factor of its own.
- While you're limited, your rescue actions and everything you'd give to somebody take that same second factor. An administrator you named, or invited, since an hour before the limit began can't lift it. If you're the only administrator and have no second factor, it works from the machine.
- The core counts for each plugin that makes them, and refuses more than 1 in 20 people of a tenant at once, or 3 if that's more.

## Who may give access

Permissions are data like any other, so the same kind of rules protect them.

- **Using and giving are two things.** `may give engineer` lets somebody give that role and doesn't let them do what an engineer does. A right to give says what and where, can have conditions and an end, and can itself be given if it says so. An administrator can therefore give a doctor access to patients without having it, and somebody can agree to access that nobody has all the time.
- **You can't use it for yourself, by any route.** What counts is whether it would open something for the human who does it. So it's refused to give it to yourself, to add it to a role you have, to join a team and give it to the team, and to give it to a second account, a service or a key you hold. An administrator who needs access gets it from another one. The first administrator gets the roles your schema names together with the tenant. For a tenant with a single administrator, however many people it has, your schema can allow it, and it's logged.
  - *What no rule can stop:* two people who agree. Ann can name Bob administrator, and Bob can give her what she wanted. The other administrators are told whenever somebody gets a permission from an administrator they named in the last 30 days. If there are no others, the people you named for emergencies are told.
- **You can't give more than your right to give covers:** no other place, no earlier start and no later end. Its conditions go along. If you may give a role during office hours only, that's a limit on you. If your right covers the role during office hours only, that's how others get it. What a cut-down key gives is limited like the key itself.
- **Limits don't go along,** because they're about a person. If a `require` keeps Ann in Lagos, she can give a role to somebody in Abuja, and they meet the `require` with their own site.
- Adding a permission to a role gives it to everyone with that role, so it needs the right to give it for every place the role is used. Including a role in another one counts the same way.
- An agent can't give access. It can propose it, and a person decides.
- Two roles can be marked as never for the same person, such as entering a payment and approving it. That's checked when a role is given, and again when it's used, because one can come from `home` and the other from the tenant. Whoever has both can use neither, and an administrator gets an alarm. The administrator role can't be one of the two. Somebody who tries to give the second one hears only that an administrator has to look at it.

### Ordinary edits that open something

Some ordinary-looking edits give access too: adding somebody to a team, moving a row to another folder, changing a fact about a person such as their site, changing a column that a rule asks about, such as `status == "published"`, and adding or deleting a row that a rule looks up, such as a patient's consent or an entry in a list of blocked people.

The core knows every table, link and column that a rule depends on. **Changing one takes the right to give what it opens.** Moving an asset into a folder takes that right for the asset. It's the same whether the row is changed, added or deleted. There's one exception: who may see a new row itself. An engineer who adds an asset needs only the insert right, although everybody at the site will see it. As soon as a new row changes who may reach *other* rows, as a member of a team or a consent does, the exception doesn't count. Nobody can change a fact about themselves that a rule depends on. It counts for people, agents, hooks, imports, undo and merges alike.

That's too strict for some columns, and you know which. So the schema can name another permission for one of them, as in `status opens with asset.publish`, or say `freely`. The schema tool lists each one with what it opens.

What a team or a folder opens is compared by the permissions it carries, and not file by file, so moving a folder with a million files costs the same as moving an empty one.

A team with a thousand single shares, or a fact such as somebody's site, can't be compared that way. Those have **a right to give of their own**: `may give membership of payroll`, or `may give fact site`. Your schema hands it out, or an administrator whose right to give covers everything. Without it the answer is no, also for an administrator who may only give some roles. A team lead can have it for their own team.

A `require` that a customer added never makes a write harder, since your app doesn't know about it. The page for administrators says that whoever may change the column can lift such a limit.

### Taking it back

Everything that gives access remembers what its author's right rested on, whether that came from a role, a team or a share. That covers a role given to somebody, each permission in a role, each role included in another one, a share, and each ordinary edit that opened something. If you take away Ann's role, you see everything that rested only on it, and that goes too, unless you keep it. An ordinary edit can't always be turned back, so it's listed and you decide. Keeping something makes you the giver, so you need the right yourself. That also ends the tricks where Ann gives Bob her role and gets it back from him, or puts it into another role she has. When somebody leaves, you get the same list and the same choice.

### There's always an administrator

- Making a tenant names its first administrator, and makes that person's row in the same step. They get the role called `administrator`, which your rule file has to have.
- A tenant always has at least one administrator whose role has no end and doesn't depend on a team or a condition. Any change that would leave none is refused: taking a role away, erasing the person, a new end.
- A few **rescue actions** get past every `require`, also one a customer added by mistake: naming an administrator, removing a customer's own `require`, and lifting a temporary limit. They need the administrator role and are always logged. Confirming the clock isn't one of them, because one clock serves every tenant. That's done on the machine.
- If the only administrator has lost their login, an operator can name a new one from the machine Lotaki runs on. The customer sees that in their log.

**Emergency access** is a role you prepare in advance and can take for a short time by giving a reason. Taking it alerts the people you named, and it's always logged, whatever else is turned off. You choose which limits it gets past, and it never gets past the two roles that don't go together.

## When it takes effect

Taking access away counts from the next request, the next page of a list and the next piece of a stream. Permissions are always read as they are now, also when the rows come from a pinned list or an older moment. The same goes for ending a login. A write that's already under way is checked again when it commits. A live query is checked again and the rows disappear.

**Global roles** live in `home`, and tenants in lanes of their own. So taking one away is answered with "done" only once every lane has confirmed it. A lane that has stopped confirms before it opens again. Changes to permissions are always flushed to disk first, whatever a tenant has set for its other writes, so a power cut can't bring a role back.

**Ends and times.** Every answer carries the moment it stops being true: an end, five o'clock for "only during office hours", 15 minutes after the second factor. The commit thread compares that with the time of the commit, and a live query wakes up at that moment. A write prepared a second before the end and saved a second after it is refused.

**If the clock is in doubt,** a condition on the time is unknown. Access with an end goes on only if it can't have ended yet, whether you believe the clock or count on from the last good moment. Everybody can sign in again, because a new login is timed by a clock that only runs forward. You confirm the time on the machine itself, with `lotaki clock confirm`, and don't need a login for it. The first hour after a start isn't doubt. Only deleting by age waits for that hour.

Answers to permission questions are kept in memory, together with everything they depended on. When any of that changes, the answer is dropped. There's no waiting time after which it's "probably" right.

**While a schema change is under way,** a new limit counts from the first step, for the old and the new version of your app. If it reads a column that's new as well, it starts once that column is filled in, or the old version could read nothing. `lotaki status` says that it isn't counting yet. A new `allow` counts once every lane has it. An old `allow` and an old limit both go when you finish the change. So no mixture of the two opens more than one of them would. `lotaki status` shows when the last lane has the new ones.

Reading an older moment or a branch uses today's permissions, as [design.md](design.md) says. A branch can narrow them and never widen them.

### After a restore

An employee who left on Tuesday must not be back when you restore Monday. So a copy of all roles, shares, teams and rules is kept next to the backups, and the log that's sent there says what else has changed that decides access, such as a folder that moved or a site that changed.

- **Rows come back as they were on Monday.** Nothing from today is written into them, so a restore still repairs a mistake.
- **Until somebody has decided, both days have to say yes.** Whoever was dismissed on Tuesday stays out, and whoever joined on Tuesday isn't in yet. A folder that was made private on Tuesday is private. If a script set a thousand articles to draft by mistake, they're published again in the data and still closed to readers, until somebody with the right says that Monday counts for them, one by one or all at once. A row that was deleted since goes by its last version and Monday's, so a note that was made private and then deleted stays private.
- **Who the administrators are** is the first thing a restore asks the operator, before anything opens: those of today, which is the usual answer, those of Monday, or people named by hand. Both days don't have to agree on this one, or a tenant where Ben followed Ann on Tuesday would have nobody. If somebody took over on Tuesday, you choose Monday's. For many tenants at once, one answer counts for all, with exceptions. The customer sees the choice in their log.
- Then the tenant opens. The list of differences waits for these administrators, and nobody else can decide it. Nothing on it is urgent, because nobody has more access than on either day.
- **The last seconds.** When a disk dies, a little of the log may not have reached the backup, and nobody can tell what's missing. Every restore therefore says up to which moment it knows about permissions. That alone doesn't close a tenant. When you take access away, the answer says if the backup has it yet, and a setting makes "done" wait for that.
- The copy has a number, like the list of erased keys. If it's missing or old, or there's a gap in the middle of the log, the restore says so, and only then the tenant is closed until an administrator has gone through the list. An operator can open it earlier with a reason, which the customer sees too.
- A tenant that comes from another installation starts without that installation's global roles, and services here don't get access because one there had the same name. An operator confirms both.

## Asking about it

| Question | Who may ask |
|---|---|
| `can`: may I do this to this row? A list can carry the answer for each row, so your app knows which buttons to show | Anyone, about themselves |
| `why`: which role, share or limit decided it, and what's missing | Administrators. Others hear which permission of their own was missing, for rows they can read |
| `who_can`: everyone who may do this to this row, and how they got it | Administrators |
| `what_can`: everything this person may reach | Administrators |
| `try`: who gains and who loses if I save this change to a role or rule? | Administrators |
| Who could see this row on 3 March? | Administrators |

- Every answer is cut down to what the person asking may read. The rest is a number: "and 14 more you can't see". An administrator of one site doesn't learn names from another this way.
- For a row you can't read, `can` and `why` say the same as for one that doesn't exist.
- Customers don't hear about permissions you haven't offered them.
- The question about 3 March needs more than old roles. It also needs the row, its links, the teams and the rules of that day. So everything that decides access keeps its history, for a year unless you change that. Because it asks about one row and looks up its links, roles and teams by key at that moment, each lookup seeks straight to that key and moment in `past` and doesn't scan across a year of other rows' versions. If something's missing, the answer says so.

## The access log

Lotaki can record everything that's read, changed and refused. You decide how much:

| Part | What it holds | Off? |
|---|---|---|
| Changes to permissions, temporary limits, emergency access, rescue actions, signing in as somebody else, operators reading across tenants, changes to these settings | Who, what, when and why | Never |
| `edits` | Every change with old and new values, who made it and which permission allowed it | Can be turned off |
| `reads` | Who saw which rows and columns, and when | Can be turned off |
| `refused` | What somebody tried and wasn't allowed to do | Can be turned off |

`reads`, `edits` and `refused` are on in a new database, because you asked for full tracking. You set them for the whole installation, for a tenant, for a table or for a column, so you can log every look at a salary and none at a list of countries. Turning a part off needs a right of its own and is logged.

The installation can set a minimum that a customer may raise and not lower. It covers which parts are on, how sure they are, how long they're kept and how much room they get. A shorter time counts only for new entries, so nobody can make yesterday's go away.

Turning `edits` off doesn't stop the change log in [design.md](design.md). Live queries, recovery and undo stand on it, so it always runs and is kept for a week. `edits` is what keeps the record for years.

**How sure it has to be** is a second setting:

| Setting | What it means |
|---|---|
| `soon` | The answer goes out at once and the entry follows within a second. A power cut can lose that second. This is the default for reads |
| `wait` | The answer goes out only after the entry is on disk. If it can't be written, nothing is shown |

`edits` go with the change itself, in the same batch. The only change without an entry is one made while the log was full, and then the number of missing ones is noted.

### What an entry says

Everyone in the chain (the login, the person, each agent), the tenant, the branch, the task, the moment it was read at, the shape of the question, the columns, the rows, and the permission that allowed it.

- **Which rows.** Up to 1,000 are named one by one, and in tables with `wait` always all of them. For a longer list elsewhere, the entry holds the stretches of keys the rows came from. "Who looked at this patient?" then answers with the ones who certainly did, and the ones who may have.
- **Totals.** A total over fewer than 10 rows in a group counts as reading those rows. Otherwise `max(diagnosis)` for each patient would show everything and name nobody. Larger ones hold the stretches of keys, and in tables with `wait` every row behind the total.
- **Empty answers.** "Patient 7, and the diagnosis isn't HIV" tells you something by coming back empty. So rows you picked by key or by a unique value are named whether they come back or not. For any other empty answer the entry says which question found nothing.
- **Where from.** The network and the device, as personal values of whoever asked.
- **Repeats.** The same person reading the same columns of the same rows in the same task within a minute is one entry with a count. With `wait`, each one is separate.
- **Values.** `reads` and `refused` hold row keys and no values. What somebody typed isn't stored there either, only that they searched that column. `edits` does hold values, old and new. A column can be marked `never log the value`, and `lotaki-auth` does that for everything secret.

### Who got a row, and who could have worked something out

These are two questions, and a list of rows answers only the first. "Everybody in ward 0 whose diagnosis isn't HIV" returns 19 of 20 patients and names all 19. The one you learned something about is the one that's missing. "Appointments whose patient has HIV" names an appointment. Making the list longer doesn't end this, there's always another way to ask.

So there's a fourth part, `questions`, for tables with `wait`. It keeps the question itself with what was typed, and the moment it ran at. Somebody with the right to investigate can run it again as it was, and see what it gave away.

- It needs the history of those tables for as long as the log is kept. Running a question again months later scans `past` at that older moment, which is slower on a table whose rows change hundreds of times and counts stepped-over versions against the investigator's query budget. If a part of it is gone, the answer says so.
- What was typed is sealed with a key for each month, and with the keys of the people it matched, up to 100. Erasing one of them closes it. Typed values that matched nobody go after 90 days.
- It can be turned off like the others. Then "who looked at this patient?" means who got a row about them, and the page that shows the log says that.

This part is our proposal and waits for your decision, because it costs space. The format has room for it either way. Piece 3.19 measures it.

### What counts as a read

The gate that checks access also makes the entry, so nothing can return rows without one. A test in every phase fails when a new kind of read has no line here.

| Kind | What's logged |
|---|---|
| Lists, single rows, search, vectors, recall, files, history | The rows that were returned |
| A walk | The rows that were returned. In tables with `wait`, also the ones it passed through |
| A saved answer, a reused result, one live copy for many people | An entry for each person who gets it |
| A live query | An entry at the start and one for each batch of changes |
| A preview, a difference, an undo plan, clashes in a merge | Like a read by the person it's shown to |
| A hint that lists values in use | Like a read of that column |
| `why`, `who_can`, `what_can`, `try` | The question and who asked it |
| Code of yours that read rows and then gave up or ran again | Like any read, because your code saw them |
| Workers and the change feed | Their own identity, with where each batch began and ended. In tables with `wait`, the rows |
| A hook with full reads | The hook and the tables, since nobody is shown the rows |
| What was sent to a model provider | The provider, the columns and the rows |
| Exporting a tenant, a backup, full access | One entry, named as what it is |

**What it can't see:** what happens on a phone after data was sent to its offline copy, a file link that's used without going through Lotaki, a backup that somebody opens elsewhere, and a program that opens the files directly. For the first two, handing it out is logged.

An agent's run has a record of its own of what it read, described in [agents.md](agents.md). That one is exact, always on, and goes when the run goes, because Lotaki needs it to notice changed rows. The access log is for people who look into something later. They're two things, and turning off `reads` doesn't touch the first.

### Reading it

It needs a right of its own, and is logged as well. A tenant's administrators see their own tenant, including what your support team did there. You query it with DQL like any table.

The rules of the tables count here too. If you may not see salaries, you see that an entry is about one and not what it was. Another right opens the rest, for the few people who investigate.

### Nobody can edit it

No rule and no role allows changing or deleting an entry, and it goes when its time is up, a year unless you change that.

- Every tenant has a chain of its own, and the installation has one. Each block holds a hash of the one before. When old blocks expire, a signed starting point moves up, so `lotaki log verify` still works.
- The length and the newest hash are also saved apart from the chain, so the end can't quietly go missing. Somebody who owns the machine could rewrite both. Only a copy in a place they don't control proves otherwise, and you can send the newest hash, or the log itself, to one.
- The log moves with its tenant. A restore keeps the newer log next to the old one, if it still exists. Deleting a tenant destroys the key its log is sealed with, and the receipt says when.

### When it's full

Each tenant has a share, so one can't fill it for the others. Inside a tenant, the share is divided by the days it's kept, and that's the amount for one day. What isn't used is carried over to the days after. Nobody can take more than a tenth of a day's amount from it, or an even part if the tenant has fewer than ten people. So however long one login keeps at it, tomorrow has its amount too, and nine tenths of it are for the others. The share has to be big enough for a busy day, so piece 3.19 sets the default from what it measures, and `lotaki status` shows how close the busiest person comes. Past that they're slowed down, and then refused in tables with `wait`. Some room is held back for the part that's never off, and for emergency access. The log warns you well before the limit. After that, reading and changing tables with `wait` is refused. The others go on, and an entry says how many weren't logged, by whom and in which table. It never drops old entries early. If one person is refused a thousand times in a minute, that's one entry with a count.

### Erasing a person

- **Somebody the data is about:** their values in `edits` are sealed with their key, so they go with it. If you mark a column as personal later, its older values in the log were sealed by column. Lotaki seals them again with each person's key, in new blocks that name the old ones, and destroys the column's key only when that's done. Until then those values are closed to everyone. A hold stops it, and it's noted in the part that's always on. Marking alone therefore wipes nothing. Erasing somebody afterwards would, if you had said that the prices belong to them. So for entries from before the marking, the erasure first lists the columns and how many entries would go, and somebody other than whoever marked the column has to agree. Until then those entries stay closed.
- **Somebody who used the system:** they're unlinked, and the entries stay without a name. That would also be a way to hide. So a person with the right can put a hold on it while something is being looked into, for a time and with a reason. The receipt of the erasure says that a hold exists and until when.
- The chain runs over the sealed contents, so destroying a key never breaks it.

## What it costs

These are goals until they've been measured on both engines, against the same queries with `full_access`.

| Test | Goal |
|---|---|
| Read one row by ID, roles only | At most 10% slower |
| Filtered list of 50 with a role, a share and a condition | At most 20% slower |
| A person with 100,000 shares | The same list, at most twice as slow |
| Folders 10 deep, a million files | First 50 in under 10 ms |
| A quota or a wall you've already passed | At most 5% slower |
| Everything logged, reads on `soon` | At most 10% fewer reads a second |
| Everything logged, reads on `wait` | At most 5 ms more for one read, and many readers share a flush |
| `edits` on | At most 20% fewer writes a second |
| Logging turned off | No difference that can be measured |
| Moving a folder, or adding someone to a team, of any size | Under 1 ms for the question whether you may |
| The same permissions as fabriq with Warden | 3 times faster |

If logging reads can't stay near its goal, you'll see the numbers and decide whether it stays on from the start.

## How we know it's right

A wrong answer here is a leak, so the test doesn't trust the fast path. A slow and simple version checks each row on its own, from the written rules. Random roles, teams, folders, limits, end times and questions run through both, and any difference fails the build. The same runs change permissions in the middle of queries, writes and live results. They also block somebody halfway through a check, let single reads of roles and links fail, and build teams and folders that reach the same place in thousands of ways. On top of that, piece 3.6 tries every way to reach a hidden row. Another model searches the rules for giving access, with two people working together, for any order of steps that gains them something they had no right to give each other. Every later piece that adds a way to decide adds it to the comparison too.

The core isn't a plugin. You can leave any of these ways unused, and then they cost nothing, but the place where every read and write is checked is part of the core. Piece 0.6 settles what that place takes and gives back: a filter the planner can use, a mask for columns, several identities, the reason, how long the answer holds, what it depended on, and a way to wait for the log. Piece 1.28 builds it before anything else reads rows, so no later feature can go around it. The few places that may read without it, such as rebuilding an index, are on a list.

## Permissions as a file

`lotaki access export` writes the roles and rules of a tenant to a file you can keep with your code. `check`, `diff` and `apply` do what they say, and `apply` follows the same rules about who may give what.

## Later

- Taking over people and teams from a company's own directory, and answering permission questions for other programs through a standard interface, as plugins in 1.2. The same goes for rules written in another policy language, such as Cedar or Rego.
- Spaces inside a tenant, each with administrators of its own, and a limit on how many people may hold a role.
- A converter for Warden's files, when a product that uses Warden moves to Lotaki.
