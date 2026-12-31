# Review of the languages and the plugin interface, round 4

30 December 2026. Level: Deep. Read: the frozen copy `lang-docs-r4`, compared with `lang-docs-r3`. Nothing in the copies or the repositories was changed.

**Result: not closed. All three recurring problems are still open, each in a smaller form.**

| Problem | Smallest example that still works |
|---|---|
| A delete with nothing in its list takes the whole table | `$ids = ""` with `not (id in split($ids, ","))`. That's an example the page itself gives as safe (finding 1) |
| JSON of the wrong type opens a row | `require not "blocked" in data.flags` on a row without `flags`. access.md closes it, dtl.md opens it, and access.md says dtl.md counts (finding 2) |
| A hidden value can be learned through a write | A card number shown as `last(4)` isn't "hidden", so it can be set, and `changed` says whether the guess was right (finding 3) |

There are 9 findings and some loose ends. 1 to 4 are serious. "Run" means a program gave the result, "read" means it follows from the text. The engine doesn't exist, so access decisions were run on my evaluator, written from access.md.

Tests are in `languages-review-tests/round4/`. Each takes the docs folder: `access_eval.py` (146 cases), `access_probes.py` (findings 3 to 6 and 8), `access_probes_r3.py` (round 3's examples again), `mutations.py`, `access_readings.py`, `dql_new_cases.py <docs> <older docs>` (findings 1 and 9). `dtl_r4.jsonl` goes into `go-dtlrun` from round 1.

## Serious

### 1. A delete with nothing in its list still takes the whole table (fourth round)

```
given ids = ""
delete asset | where `not (id in split($ids, ","))`
```

`split("", ",")` is `[""]`, in the Go library and in the function table of dtl.md. That list isn't empty, has no `null` and no empty list inside, so dql.md line 1506 lets it through and all 5 rows go. The page names `split($ids, ",")` as one of the parts it protects.

The same gap in two other shapes:

- **`$keep = [""]`** as an ordinary list. JavaScript's `"".split(",")` sends exactly that.
- **A function in place of `in`.** Only "the right side of `in`" is worked out for each row. `` not contains($p[site], id) `` and `` not some($p[site], x => x == id) `` with a site that's missing in `$p` match every row of that site. So does `` not contains($ids, id) `` with `$ids = ""`.

*Run:* the Go library gives `true` for each. `dql_new_cases.py` counts 5 of 5 rows for the first two.

**Way out for the class:** stop listing what counts as nothing, and look at the result. In a write, a negated test that uses a parameter (`not_in`, or `not` in front of `in`, `contains`, `includes`, `some`, `has_key`) has to keep at least one row back, among the rows the rest of the condition finds. If it keeps none back, that's `empty_parameter`. This covers `""`, `[""]`, `{}`, `null`, a missing key and a list of IDs that don't exist. The rule you have now can stay as the quick check before it.

### 2. JSON of the wrong type: the answer is only in the page that loses (fourth round)

access.md has the right rule now. dtl.md wasn't changed, still says the opposite, and access.md line 200 says about the two: "If the two pages ever differ, that one counts." It means dtl.md.

| Line | JSON | access.md | dtl.md |
|---|---|---|---|
| `require not "blocked" in data.flags` | No `flags`, or `null` | Unknown: an empty value beside `in` | **Opens.** Section 5, about access rules: "`x in null` are no" |
| The same | The text `"blocked"` | Unknown | **Opens.** Line 591: JSON follows "the crate's rules", except for "a value that has to be yes or no" |
| `require data.used - data.limit <= 0` | `"9"` and `"5"` | Unknown | **Opens,** by the same line |

The table that access.md points to for the types isn't there either:

- dtl.md "Types inside Lotaki" is a short list that says nothing about function arguments. The function table gives only what a function returns.
- Section 7 says "A function that takes a text turns whatever it gets into text first". So `require lower(data.status) != "blocked"` opens for `["blocked"]`, unless a builder decides by themselves that `lower` needs a text.
- `in` also takes an object. `{"list": ["blocked"]}` is a no and opens the row under both pages. dql.md already refuses an object there in a write.

No case has a missing key beside `in`, and none has a function that turns its argument into text.

*Run:* the Go library, and the first line and the object in `access_probes.py` part 6. *Read:* the contradiction.

**Way out for the class:** put the rule into dtl.md, in line 591 and in the sentence about `x in null`, and give the function table a column with the type of each argument. In a rule, `in` on JSON takes only a list. Then access.md needs only its examples.

### 3. A hidden value can still be learned through a write (fourth round)

**A value that's shown in part.** The new rule speaks of "a column that's hidden from you". `show card_number as last(4)` shows a part, and nothing says whether that counts. permissions.md line 156 lists where it's treated as hidden: "Filters, sorts, search and totals". Writes aren't in the list. So:

- Support may set the column with a plain `allow update`. A row that already has the value "isn't written again and doesn't count in `changed`", so `changed: 0` means the guess was right.
- `` set note = `card_number` `` is only refused for "something hidden". By the letter it copies the whole number into a column support can read.

**A hidden column you may set.** Step 3 asks for a right to give when the value *changes*:

```
allow update of price when member
allow delete when price < 5
show price as hidden unless can("asset.price")
```

| Bob sets `price` to | Real price 10 |
|---|---|
| 7, 9 or 11 | Refused |
| 10 | Allowed |

He can go through the numbers and changes nothing on the way. design.md says the schema tool lists rules that read a hidden column. This isn't the rule's own answer though, it's the engine comparing the old value with the new one.

*Run:* `access_probes.py` parts 2 and 3. *Read:* `changed` and `note`.

**Way out for the class:** one sentence in access.md: a column you don't see whole in this row is hidden for every read and write, and only its display differs. One more: if such a column is set, it counts as changed, whatever it had.

### 4. The exemption for "its own `old.`" still lets one person do both steps

```
require status == old.status or (checked == true and checked == old.checked)
```

This is how you'd write "it has to be checked already, and not in the same change". Because `checked` stands beside its own `old.`, step 3 doesn't count it.

| Bob, with no right to give | Answer |
|---|---|
| `status = "paid"`, or both at once | no |
| `checked = true` | **yes** |
| then `status = "paid"` | **yes** |

`require price == old.price or (price <= cap and cap == old.cap)` does the same: a price of 5,000 is refused, raising the cap isn't, and then the price goes through. The new row in cases.md promises the opposite: "The first change takes a right to give as well".

The examples from round 3 are closed.

*Run:* `access_probes.py` part 1.

**Way out:** leave a column out only if it's the *only* one in that part that stands beside its own `old.`. With two, both count.

## Medium

### 5. Taking a task and reopening a document can't be allowed at all

Step 6 refuses a change that gives the person who makes it something new. `opens freely` and `opens with` replace steps 3 and 4 and not this one.

- **Take a free task:** `allow update when owner_id == user.id`, `allow update of owner_id when member`, `owner_id opens freely`. Bob can't put himself on a free task, because he could then edit it.
- **Reopen a finished document:** `allow update when status == "draft"`, `allow update of status when member`, `status opens with "asset.pay"`. Whoever holds that permission and every right to give is still refused. The only people who could reopen it are those who couldn't edit it afterwards.

`card.assignee` on the task board is the first case as soon as a rule uses it. The plan has no rules for the board yet, so nothing there breaks today. The examples in permissions.md hold.

The sentence isn't new, but the case "getting something yourself" now fixes it.

*Run:* `access_probes.py` part 4.

**Way out, and the owner's decision:** if the schema names a permission with `opens with`, or says `freely`, step 6 doesn't count what this row's own conditions on that column open. It stays for roles, teams, shares and facts. The schema tool lists those columns already.

### 6. The new exception for lines breaks conditions on columns called `level` and `label`

```
require site == "A"
  and level < 5
```

"A word followed by `level`, `label` or `opens` is a column and begins a rule." So the second line begins a rule for a column called `and`, and the schema is refused. On one line it's accepted. The page itself says a column can be called `level`. `or label == "x"` and `when level > 2` go the same way. Nothing opens, it's always an error.

*Run:* the project's own checker and the evaluator.

**Way out:** the exception counts only if the whole line fits one of the three rules: `level` and a name, `label` and names, or `opens freely` or `opens with`.

### 7. May you set a column with a level when you add a row?

access.md: `<column> level secret` hides it from everybody without the clearance, "and they can't set it either". dql.md: "An `insert` may give a value for any column". And for an update, does an `allow update of salary` get past the missing clearance, as dql.md says for every hidden column? No case has it. *Read.*

**Way out:** say in dql.md that a level on a column is the exception to both sentences.

### 8. Two new cases don't test what their name says

- **"a require for every action"** sets `status` to `"locked"`, and the `require` itself forbids that value. The answer is no with every right to give. Setting another value, with only `asset.read`, would test it.
- **"the condition of a show"** is refused by step 6 as well, since Bob would then see the price. It needs somebody who sees the price already.

So these mistakes in my evaluator pass all 146 cases: a `require` asks only for `read`, or never for `delete`, or for `delete` in a table without one. A `show` asks for nothing. A part with `old.` asks for nothing. `can()` beside `old.` is asked for the new row only. Any `allow update` may set a hidden column. The column that a `require set` limits counts after all. Step 6 forgets what becomes visible, or what may be updated. The line exception is missing.

*Run:* `mutations.py`, 18 of 29 mistakes noticed.

### 9. "Each part of a condition that doesn't depend on a column"

`$p` in `$p.keep` is such a part too. With `{"keep": ["a1"], "other": []}` it has an empty list inside, so by the text it's `empty_parameter`. The case "another key is empty and isn't used" expects `changed: 1`. For `$keep[site]` the same question decides whether an empty list for a site nobody asked about stops the write. *Run.*

**Way out:** "the largest part", and for `$keep[site]` only the result for each row.

## Loose ends

- access.md line 202 still says that `where` "takes everything up to the end of the line". It takes one test now.
- "A fact with a taken name" is refused, and columns of the table of people are facts. A column called `login` or `support` there would refuse the schema, although `user.login` has one reading. Limit it to names declared with `fact`.
- The checker refuses `may give cleared for medical, "asset.pay"`. The page allows it, because a name in quotes isn't a bare one.
- Facts from a login come with an end. The invitation keeps their values for 7 days and doesn't say whether that end still counts.

## The claims

| | Verdict |
|---|---|
| 1. The ten findings are closed | **No.** Closed: 2, 6, 7, 8, 9, 10. Only the examples closed: 1, 3, 4, 5. The loose ends of round 3 are closed, with the side effect in finding 6 |
| 2. Nothing new, no contradictions, ordinary schemas work | **No:** 2, 5, 6 and 7. The examples in permissions.md and access.md hold |
| 3. The cases follow from the pages | **Held** for all 146 access cases and all 17 new or changed DQL cases, with finding 9 as a doubt about one. Text and document match. 146 and 1,031 are right. Finding 8 is about what they miss |
| 4. One reading for every accepted line | **Held.** Finding 6 refuses too much and never reads a line in two ways |

## What wasn't done

- Windows, quotas, walls and chains of several identities have no cases and weren't modelled. For the wall in step 3's table I only read the text.
- The invitation and the changes to `Taken` were only read.
- The task board has no access rules in the plan, so I wrote ordinary ones myself.
