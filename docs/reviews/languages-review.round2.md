# Review of the languages and the plugin interface, round 2

30 December 2026. Level: Deep. Read: the frozen copy `lang-docs-r2`, compared with the round 1 copy. Nothing in either copy, in the repositories or in Docker was changed.

**Result: not closed yet.** Of the 18 findings from round 1, 10 are closed and 8 are closed only in part (list at the end). There are 17 findings below. Five are serious: 1 to 5. Most need one or two sentences and a case.

"Run" means a program gave the result. "Read" means it follows from the text and nothing was executed. There is no Lotaki code, so whatever concerns the engine is read, or shown on a small model.

Tests are in `languages-review-tests/round2/`. Start them with the docs folder as the argument:

- `access_eval.py`: an evaluator written from access.md, compared with all 95 cases
- `access_probes.py`, `access_readings.py`: the lines used below, and every reading of a line by the grammar
- `dql_new_cases.py <docs> <folder of round 1's tests>`: text against document, and the answers worked out again
- `dtl_probes.jsonl`: expressions for `go-dtlrun` from round 1
- `rust/gate2.rs`: a small gate with a plugin. `rustc --edition 2024 -A dead_code gate2.rs`

## Serious

### 1. A list that holds only `null` still deletes the whole table (claim 1, finding 5)

```
given keep = json [null]
delete asset | where `not (id in $keep)`
```

The new rule refuses an empty list. This one isn't empty. In backticks DTL's rules count: `id in [null]` is no, `not` makes it yes, for every row. A list with one `null` is what a program sends after a lookup that found nothing. Without backticks the same filter matches no row, so the two ways of writing it give everything and nothing.

*Run:* the Go library answers `true` for `not ("a1" in [null])`, and dtl.md says the same about `in`. *Read:* dql.md, "Empty values in a write".

**Way out:** in a write, a `null` anywhere in a list parameter is `empty_parameter` in backticks too. Add the case with `[null]`, and one with `["a1", null]`.

### 2. A label can be taken off without the right to give it (claim 6)

access.md line 122 speaks only of changing the *level*. For `label from kind`, somebody cleared for `medical` who may update the row sets `kind` to another known label. The old and the new row are both allowed for them if they have both labels, or if the other label is one that many people have. The row is now open to people without `medical`, and nothing was asked.

The general rule doesn't catch it. "What a change opens" has five steps: step 2 is only for new rows, step 3 only covers links, teams and facts, and step 4 needs an `opens` line. An ordinary column that a rule asks about falls through all of them. That includes `status == "published"`, which permissions.md names as an example that does take the right.

Two more gaps in the same place:

- **Labels are never declared.** `levels` has a line, labels have none. Yet line 122 says that a name that "isn't declared" is unknown. So nobody can say which names count, and `cleared for medcial` is accepted without a word. The table of refused lines only covers `levels`.
- **An empty list of labels** isn't covered. If `label from tags` reads a list, is `[]` "no label", and so open, or "empty", and so unknown?

*Read.* A search for a declaration of labels in access.md and permissions.md found none.

**Way out:** say "level or label" in both sentences, and that taking a label off takes `may give cleared for` it. Add a step for ordinary columns to "What a change opens". Add `labels medical, legal` to the grammar, and refuse unknown names. Say what `[]` means.

### 3. JSON of the wrong type still opens a row through `!=` and `not` (claim 5, finding 13)

With `data.open` as the text `"false"`:

| Line | Answer |
|---|---|
| `require data.open` | unknown |
| `require data.open != false` | **yes** |
| `require not data.open == false` | **yes** |

It's the same for `data.blocked != true` with the text `"true"`, or with 1, and for `not (data.blocked in [true])`. The fix only covers a value that *is* the condition. As soon as it's compared, dtl.md's rule counts: `==` never fails, and two different types are never equal. A key that's missing counts as `null` there and opens too. The page can defend that one, since an empty column does the same. It can't defend the wrong type.

*Run:* in the evaluator, and the comparisons in the Go library.

**Way out:** in an access rule, comparing a JSON value with a value of another type is unknown, for `==`, `!=` and `in`. `null` stays as it is. Add cases for each of the lines above.

### 4. A row policy that hides a column can't tell `check` (claim 7, finding 8)

`policy` answers yes or no **and which columns to hide**. `check` hands back `Vec<bool>`, so the second half is lost. A sort, a filter or a total that runs between `check` and `release` works on the true value, and the hiding only comes at the end.

The model has three rows with prices 90, 10 and 50, and a policy that hides 90 and 50 from Ann. For `sort price desc` it gives:

```
1 hidden, 3 hidden, 2 open (10)
```

dql.md wants hidden values with the empties, so 2, 1, 3. The order that came out tells Ann that both hidden prices are above 10, and which is larger. With a `limit`, or a row of her own that she changes, she can close in on each one. A `sum` would contain them.

Declared `show` lines don't have this problem, because `mask` knows them for each row beforehand.

*Run:* `rust/gate2.rs`, part 1. It's a model of the interface as written.

**Way out:** `check` returns, for each row, no or the columns that are hidden in it. State that sorts, filters, joins, search and totals use that answer. Add a test to the kit with a row policy that hides a column.

### 5. A hidden value can be tested through a branch, and found through `upsert` (claim 8, finding 11)

**Branch.** dql.md fixed the count: if a column in `set` is hidden, the row counts in `changed` anyway. The sentence before it still stands: a row that already has the values "isn't written again". So the difference has only moved to everything that shows a write. Ann may set a salary and not see it:

1. `create_branch("t")`, then `update person | where id == "bob" | set salary = 5000` in it. It says `changed: 1` either way.
2. `trial.changes()` lists Bob's row if the salary was something else, and doesn't if it was 5000.
3. Drop the branch and try the next number. Nothing in the parent changed.

`row.version()` before and after says the same, and so would history, a live query and the time of the last change.

**Upsert.** Take a column with a unique value that's hidden from Ann, on rows she can see. `upsert person on ssn` with `{ssn: X, note: "a"}` changes the row that has X, and she then reads whose note changed. That goes further than the known leak in cases.md, which only tells that a value is taken. The rule about counting a hidden column is also written for `update` only.

*Read:* dql.md lines 1480 and 1482, dx.md lines 319 and 413 to 418.

**Way out:** if a column in `set` is hidden in a row, the row is always written, with a new version, for `upsert` too. A column that's hidden from you can't be used in `on`: `not_allowed`.

## Medium

### 6. The case for `old` contradicts the page, and the obvious fix opens rows (claim 3)

Line 116: for an update, "steps 2 to 6 run on the row as it was and on the row as it will be". On the row as it was, `old.price` and `price` are the same number, so `(old.price ?? 0) < (price ?? 0)` is no. By the page, no row can ever pass. The case says yes, yes, no.

*Run:* 94 of 95 cases follow from the page, this one doesn't. If lines with `old.` are left out on the old row, all 95 agree.

But leaving them out isn't safe. With `allow update when site == user.site and old.price <= price`, the site of the old row would never be checked, and Ann could pull in a row from site B by setting its site to A.

**Way out:** say what happens on the old row. For example: a line with `old.` runs once, with the new row for bare names, and the schema tool refuses a bare column there that isn't also checked with `old.`.

### 7. "Up to the end of the line" gives two readings (claim 2)

`has ... where` "takes everything up to the end of the line". A rule may run over several lines, as the page's own example does. Only lines in a *role* have a defined end.

```
require not has block where person == user.id
        and guest
```

| Reading | Bob, a member |
|---|---|
| The line in the file ends `where` | closed |
| The whole rule is the line | **open** |

*Run:* the grammar allows both readings, and the evaluator gives these two answers. The project's checker joins such lines first, so it only sees the second.

**Way out:** `where` takes everything up to the end of the *rule*, a closing bracket or `except`. Say when a rule in a table ends. Or ask for brackets after `where` as soon as an `and` or `or` follows.

### 8. Somebody with a share link who isn't signed in has two kinds (claim 5)

Line 128 says "Whoever hasn't signed in is nobody, and is never one of the others as well", and three sentences later "somebody holding a share link, is a guest". permissions.md line 49 has the same pair. Most people who open a share link aren't signed in.

It decides access: `allow read when guest` opens or doesn't, and `require login.second_factor ... except nobody` counts for them or doesn't. *Read.*

**Way out:** decide it. We'd say that a link makes them a guest, and that nobody means no login and no link. Add a case.

### 9. Which words end an expression isn't written down (claims 2 and 3)

An expression stops before "the other words of this grammar", and inside `where` a bare name that's "a word on this page" is refused. The grammar has 93 words in quotes. Among them are `person`, `support` and `service`. So by the letter:

- the page's cases `has block where person == user.id` and `allow read when ... support or service` would be refused,
- so would columns named `level`, `team`, `link`, `year`, `limit`, `count` or `first`.

Outside `where`, a clash isn't mentioned at all. A rank `owner` and a column `owner`, or the kind `support` and a column `support`, are both plausible, and the page doesn't say which one counts. *Run:* `access_probes.py`, part 3.

**Way out:** a list of the reserved words, short and complete. Everything else is an ordinary name. A bare name that's both a column and a rank or a kind is refused everywhere, with `row.` as the way out.

### 10. An emergency role gets around its own rule through `includes` (claim 6)

"A role with an `emergency` line isn't given to anybody." `role chief includes on_call { }` has no such line. Whoever is chief then has what `on_call` has, `cleared to secret` included, either all the time or not at all, and the page doesn't say which. It isn't among the refused lines.

Also open: the permission is called `<role>.take`, but the grammar only knows `table.name`, so a table called `on_call` has the same one. And whoever may give `on_call.take` passes on its clearance without a right to give that. *Read.*

**Way out:** refuse `includes` and `may give` with an emergency role. Give the permission a form of its own. Say that giving it takes the right to give what the role holds.

### 11. A step can swap the mask of a pass (claim 7)

I missed this in round 1. `filter`, `mask` and `holds_until` are `pub`, and a step holds the pass as `&mut`, because `release` needs that. So this compiles in a plugin:

```rust
std::mem::swap(&mut asker.mask, &mut own.mask);
asker.holds_until = None;
```

*Run:* `rust/gate2.rs`, part 2. The asker's hidden prices come out open. plugins.md says that a native plugin is trusted like your own code, so this is about mistakes and about WASM later. But the page promises that nothing gets past the gate.

**Way out:** private fields, and functions that only read them.

### 12. One of the new DQL cases is wrong (claim 4)

`order.json`, "a large whole number isn't the nearest float": ``where `n == f` `` expects rows 2 and 5. In row 4 both are empty. dql.md line 1520 says that `null == null` is true in backticks, and the case "expression where null equals null" in `where.json` relies on it. So the answer is 2, 4 and 5.

*Run:* my engine and the Go library.

**Way out:** correct the case, or give row 4 a value.

### 13. A row policy that runs out of time makes answers wrong without a word (claim 7)

It gets "its share of the time a query has, and unknown when that's used up". Unknown closes the row. So on a busy machine `count(*)` is smaller, an `update` changes fewer rows, and nothing says so. Everywhere else in the specification the same query gives the same answer, and a limit is an error.

A policy also can't say until when its answer holds. `holds_until` therefore doesn't know about a policy that goes by time, and neither a live query nor a waiting write notices when it ends. *Read.*

**Way out:** using up the time is an error for the whole query. A policy gets the time of the transaction and no other clock, and returns an "until" as `prove` does.

### 14. An invitation doesn't fit a rule with a time in it (claim 7)

When Bob accepts, the gate asks as Ann, without her login. The second factor "is checked when she sends it, and is written into the invitation with its time". With `require login.second_factor within 15 minutes` and Bob accepting two days later, one builder compares with that time and always refuses. Another takes the check from sending as done. The page allows both.

Other things from her login are gone too: a fact declared with `fact`, such as `user.shift`, the purpose, the network. They're unknown, so such an invitation can never be accepted. *Read.*

**Way out:** say that conditions about the login, the purpose and facts from it are decided when she sends, and are kept as answers. Roles, columns and the row are asked again when Bob accepts.

### 15. `asOf`: a rule that can't be written, and nothing about hidden columns (claims 9 and 10)

- dql.md, design.md, dx.md and cases.md all say that a deleted row can be read "if the table has a rule for it". access.md has no word for such a rule.
- Both versions of the row have to be allowed. Nothing says which one decides about a hidden *column*. With `show price as hidden when site == "B"`, a row that has since moved to B shows its old price under `asOf`, if the old version decides.

*Read.* Apart from that the four pages agree, and all five new cases follow.

**Way out:** add the word, or drop the half sentence from four pages. A column is hidden if either version hides it.

## Small

### 16. A comma after `cleared for`

`role a { cleared for medical, legal }` holds two labels. `role a { may give cleared for medical, legal }` gives the label `medical` and **the role** `legal`. It's the same with `membership of night, day` and `fact site, shift`. The grammar has one reading, and it isn't what somebody would expect. If a role with that name exists, nothing warns. *Run:* `access_readings.py`.

**Way out:** repeat the word, and refuse a bare name after `cleared for`, `membership of` or `fact` in one list. Write `may give cleared for medical; may give legal`.

### 17. Loose ends

- plugin-interface.md line 159 still says "the provider is in the chain of the gate". Line 60 says that it isn't.
- The list of what may read without a pass leaves out `prove`, which reads and writes its own tables.
- Three rules in the access cases come from permissions.md and aren't in access.md: your own approval doesn't count, a value as short as its part shows nothing, and the kinds of error (`brackets_needed`, `missing`, `unknown_name` and others), which no page lists.
- `never together "payment.enter", "payment.approve"` names permissions. Step 2 only says what happens with two *roles*. It's open what a single role with both of them does.
- A `has` inside the `where` of another one: nothing says which row `it.` and `row.` are.
- "`??` right beside" a comparison: the project's checker refuses it anywhere in the same stretch, also in `data.n ?? 0 + price > 5`. The page should say it that way.

## The claims

| | Verdict |
|---|---|
| 1. All 18 closed, nothing new | **No.** See below |
| 2. One reading for every line | **No:** 7 and 9. Held for roles: `;`, line ends, empty lines and commas have one reading each |
| 3. All 95 cases follow from access.md | **94 of 95.** The one for `old` doesn't, and a few need permissions.md |
| 4. DQL cases follow, text and document match | **One case is wrong:** 12. All 51 pairs of text and document match, and 46 of the 47 answers I worked out again are right. The other 11 were only read |
| 5. Nothing opens on unknown | **No** for JSON: 3. Held for missing facts, unknown behind `when` and `unless`, `except`, erased values and linked rows the asker can't see |
| 6. Levels, labels and clearance | **No:** 2 and 10. Held for levels: raising needs clearance to the new level, lowering needs the right to give, and nobody can use that right for themselves |
| 7. The gate | **No:** 4, 11, 13 and 14. A sort with a limit and a total do work now for declared rules, and `check` alone gives no values |
| 8. Hidden values | **No:** 5. Held for `set` from a hidden column, `returning`, a walk's cost, errors and warnings |
| 9. `asOf` agrees | **Yes** between the pages, with the gap in 15 |
| 10. No contradictions | **No:** 8, 15 and 17. The numbers of cases (1001, 6,743 and 95) are right |

**The findings from round 1.** Closed: 1, 3, 4, 6, 7, 9, 12, 14, 16 and 17. Closed in part: 2 (17 here), 5 (1), 8 (4, 13, 14), 10 (15), 11 (5), 13 (3), 15 (2, 10), and 18, where the NaN rules are clear and no new case covers them.

## What wasn't done

- 11 of the 58 new DQL cases were compared with the text by reading, because they need a parser error, an index, a limit or a cancelled query.
- Windows, quotas, walls, temporary limits and chains of several identities have no cases and weren't modelled. The page says so itself.
- The table of what may be sent to a database was read and not run again on Postgres.
- Whether a native plugin could use `unsafe` or global state wasn't looked at, since plugins.md calls it trusted.
