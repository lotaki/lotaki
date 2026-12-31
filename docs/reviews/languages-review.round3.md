# Review of the languages and the plugin interface, round 3

30 December 2026. Level: Deep. Read: the frozen copy `lang-docs-r3`, compared with `lang-docs-r2`. Nothing in the copies or the repositories was changed.

**Result: not closed, and three problems have now come up in all three rounds.** By the rule, work on those stops here and goes to the owner:

| Problem | Round 1 | Round 2 | Round 3 |
|---|---|---|---|
| A delete with nothing in its list takes the whole table | `not id in $keep` with `[]` | `[null]` in backticks | `{}`, and a list inside a parameter (finding 3) |
| JSON of the wrong type opens a row | The text `"false"` as a condition | `!=` and `not ==` | `in`, arithmetic and functions (finding 4) |
| A hidden value can be learned through a write | `set` of another column, `changed`, walk costs | Branches and versions, `upsert` | The error `Taken` names the row (finding 5) |

Each time the exact hole was closed and the next one beside it was open. All three need a rule for the whole class. Each finding suggests one.

There are 10 findings and a list of loose ends. Findings 1 to 5 are serious. "Run" means a program gave the result, "read" means it follows from the text. The engine doesn't exist, so access decisions were run on my evaluator, written from the page.

Tests are in `languages-review-tests/round3/`, with the docs folder as argument: `access_eval.py` (all 128 cases), `access_probes.py` (the lines below), `access_readings.py` (every reading by the grammar), `dql_new_cases.py <docs> <round 1's tests>`, `mutations.sh`. `dtl_json_types.jsonl` and `list_probes.jsonl` go into `go-dtlrun` from round 1.

## Serious

### 1. What step 3 exempts can be used to get around it (claim 7)

Step 3 leaves out `require set` lines and parts with `old.`, "since they're about the change itself and are asked anyway". They aren't asked when somebody changes what the condition *looks at*.

```
require set status "paid" when checked == true
```

| One person, no right to give | Answer |
|---|---|
| `status = "paid"` while `checked` is false | no |
| `checked = true` | **yes** |
| then `status = "paid"` | **yes** |

The line runs only if the row afterwards has the value it names, and after the second step it isn't paid yet. The same goes for `require price <= old.cap or price == old.price`: a price of 5,000 is refused with a cap of 100, raising the cap is allowed, and then the price is too.

Written as an ordinary condition (`allow update when status != "paid" or checked == true`), the change of `checked` is refused without the right to give. permissions.md says "Changing one takes the right to give what it opens" for every column a rule depends on.

Step 6 doesn't settle it. It asks the rules "for this row before and after", and neither of these rules says anything about a row without a change.

*Run:* `access_probes.py`, parts 1 and 2.

**Way out:** exempt only the column the line itself limits (`status`), and for `old.` only a column that the same part compares with its own `old.`. Every other column in the condition counts as in step 3, with the right to give `update`.

### 2. Changing a column that a `show` line or a wall looks at asks for nothing (claims 7 and 8)

Step 3 asks for the permission of "each action those rules are about". A `show` line has no action.

```
allow read, update when member
show price as hidden unless status == "public"
```

Ann sets `status` to `"public"`, and everybody sees the price. No right to give was asked for. That's how a column is hidden in practice, so it's the common case.

`limit one side of competitor_group` has no condition at all. Moving a customer to another group, or to none, opens the wall for people who were closed out. Step 4 only covers links that carry *permissions*, and a wall isn't one.

*Run* for `show` (part 3), *read* for the wall.

**Way out:** for `show`, say what's needed, such as the permission in its condition or `may give` for the table's `read`. Name the column of a `limit one side of` as one that opens something.

### 3. A delete with nothing in its list still takes the whole table (claim 1, third round)

```
given keep = json {}
delete asset | where `not (id in $keep)`

given p = json {"keep": []}
delete asset | where `not (id in $p.keep)`
```

The first parameter is an empty *object*, not a list, and dtl.md allows an object on the right of `in`. Several languages send `{}` for an empty collection. In the second, the parameter isn't empty, only the list inside it. `$p.keep` with the key missing does it too. In all of them `in` is no, `not` makes it yes, and every row goes.

*Run:* the Go library gives `true` for each of the four inputs. *Read:* the two rules in "Empty values in a write" speak of an empty list or a `null` "in a parameter".

**Way out for the class:** judge the value and not the parameter. In a write, `in` whose right side is empty, `null`, or has a `null` in it when the query runs is `empty_parameter`, wherever it came from, unless it's written out in the text. An object on the right isn't allowed in a write.

### 4. JSON of the wrong type still opens a row (claim 1, third round)

The new paragraph covers *comparing* a value with one of another type. These aren't that:

| Line | JSON | Answer |
|---|---|---|
| `require not "blocked" in data.flags` | `flags` is the text `"blocked"` and not a list | **yes** |
| `require data.used - data.limit <= 0` | `"9"` and `"5"`, as texts | **yes**, both count as 0 |
| `require data.risk * 2 < 5` | `"9"` | **yes** |
| `require as_int(data.risk) < 5` | `[9]` | **yes** |
| `require not some(data.flags, x => x == "blocked")` | the text `"blocked"` | **yes** |

In the first line both sides of `in` are texts, so there's no "value of another type", and DTL's `in` is no for anything that isn't a list or an object. For the others dtl.md says that JSON follows the crate's rules, where a wrong value counts as 0 or as an empty list.

*Run:* the Go library, and the first line in the evaluator (part 8).

**Way out for the class:** in an access rule, a value from JSON has to have the type that the place needs, by the same table the schema check uses for columns. An operator, an index or an argument that gets another type is an error, so unknown. Then the two paragraphs on conditions and comparisons are only examples of it.

### 5. `Taken` says which row has a hidden value (claim 8, third round)

dx.md line 349: the error `Taken` holds "`column`, and `id` of the other row if you may see it". Take a unique column that's hidden from Ann, on rows she can see. She inserts a row with a guessed number and gets the ID of the person who has it, in one step and without changing anything. That's what the new rule for `upsert` was made to prevent: "You'd see which row changed, and so which one has the value."

design.md line 184 already has the answer, and dx.md contradicts it: the error of such a rule "never names the column". That a clash shows that a value is *taken* is listed as accepted, and I don't count it.

A second contradiction sits in the same place. design.md line 181 says that setting a column you can't read "is refused unless a rule allows it". In dql.md it's always allowed, two cases expect `changed: 1`, and access.md has no word for allowing it. That matters, because every way of guessing in rounds 1 to 3 begins with setting a hidden column.

*Read.*

**Way out for the class:** follow design.md. Setting a column that's hidden from you is `not_allowed`, in every kind of write, unless an `allow update of <that column>` names it. `Taken` leaves out column and ID if the column can be hidden from you.

## Medium

### 6. A rank with the name of a kind opens the table to that kind (claim 2)

```
share owner > guest with person
allow read when guest
```

`guest` is a taken word, so the rule means every guest of the tenant and not whoever has that rank on the row. Somebody with a share on one unrelated row can read all of them. Called `viewer`, the same lines are closed. `member`, `agent` and `support` are just as likely as names of ranks. A clash between a rank and a *column* is refused, one between a rank and a taken word isn't.

*Run:* part 6.

**Way out:** refuse a rank, role, fact, level or label with a taken name. Warn when a bare taken word is also a column of the table.

### 7. Splitting at `and` changes the answer (claim 6)

The split happens "at every `and` that isn't inside brackets or behind an `or`". In `a and b or c` the `and` stands *before* the `or`, so it's split into `a` and `b or c`. The rule means `(a and b) or c`.

- Of the 27 combinations, 9 differ. None opens something that was closed, and 6 close something that was open: with `require old.status == "draft" and site == old.site or can("asset.admin")`, the administrator is shut out.
- For `require set ... approved by 2 when a and b`, two lines would ask for the approval when *either* is yes, and not only when both are. It isn't said that such a `when` isn't split.

*Run:* part 5. The cases don't notice either one.

**Way out:** split only when the whole condition is a chain of `and`, and never behind `when`.

### 8. Beside `old.`, everything that isn't a column is asked for the new row only (claim 6)

A bare *column* needs its `old.`. A rank, `can(...)` and `has` don't, and can't have one.

`require price == old.price or has folder where open == true`, with the row in a closed folder: changing the price is refused. Changing price and folder in one update is allowed, and the old folder is never asked. Without `old.` such a condition is asked for both rows and closes. If moving rows is allowed anyway, two updates do the same. If the rule is meant to hold a row in its folder, it doesn't.

*Run:* part 4.

**Way out:** in a part with `old.`, ask `can`, ranks and `has` for both rows: yes if both say yes, no if both say no, otherwise unknown.

### 9. Step 3 doesn't say which actions a `require` is about, and contradicts permissions.md (claims 2 and 7)

- `require user.site == site` belongs to all four actions. Does changing `site` take the right to give `read`, or `read` and `update`, or also `insert` and `delete`? I had to guess. The one case that touches it ends in "no" either way.
- permissions.md line 198: "A `require` that a customer added never makes a write harder, since your app doesn't know about it." Step 3 speaks of every condition "in a rule of this table". If a customer adds `require status != "secret"`, every change of `status` suddenly takes a right to give, and your app gets errors it doesn't know.

*Read.*

**Way out:** name the actions, and leave out the lines customers added.

### 10. A condition can belong to both groups of an invitation (claim 1)

Facts from the login are "decided when she sends it", and rows are "asked again". With `fact shift string` from the page's own example, `require user.shift == row.shift` is both. Keeping the answer ignores that the row changed, and asking again finds no fact. *Read.*

**Way out:** keep the *values* of the facts and the purpose in the invitation, and only for `login. ... within` the answer. Then every condition can be asked again.

## Loose ends

- **A column called `approved`** can't have a line of its own. `approved level secret` or `approved opens freely` begins with a word that carries on the rule above, so the two become one and the schema is refused. *Run:* part 7. A line that begins with a name and then `level`, `label` or `opens` could be the exception.
- **The checker accepts what the page refuses:** `may give cleared to secret, clerk` and `may give take on_call, clerk`. "A bare name has to come first in the list" also refuses `may give clerk, lead` if you take it literally.
- **No case covers** lowering a level, step 6, or an `and` in front of an `or`. I broke each of them in the evaluator, and all 128 cases still passed.

## The claims

| | Verdict |
|---|---|
| 1. All findings closed | **No.** Of round 2's 17, these are closed only in part: 1, 2, 3, 5, 6 and 14. Of the eight left over from round 1, these: 5, 8, 11, 13 and 15 |
| 2. Nothing new, no contradictions | **No:** 5, 6 and 9 |
| 3. One reading for every accepted line | **Held.** `where` with one test, nested `has`, rules over several lines and lists after `may give` have one reading each. Apart from `approved` nothing was joined that shouldn't be |
| 4. The 128 access cases | **Held.** All of them follow from access.md. For a `require` in step 3 I had to pick the actions, and no case depends on it |
| 5. The DQL cases | **Held.** All 18 new or changed ones follow, and text and document match. The total of 1,018 is right |
| 6. Splitting, and rows that are pulled in | **No:** 7 and 8. Held for bare columns |
| 7. Step 3 | **No:** 1, 2 and 9. Held for conditions in `allow` and in an ordinary `require` |
| 8. Hidden values | **No:** 2 and 5. Held for branches, versions, `changed`, `upsert`, sorts, `asOf` and row policies |

Closed since round 2: 4, 7 to 13, and 15 to 17. In 16 and 17 only the loose ends above are left.

## What wasn't done

- Windows, quotas, walls and chains of several identities have no cases and weren't modelled.
- The Rust sketch from round 2 wasn't built again. The private fields and the new answer of `check` were only read, and both close what it showed.
- `briefs/1.1.md` and `briefs/1.2.md` weren't looked at, as you asked.
