# Review of the Lotaki language and interface specs, round 1

30 December 2026. Level Deep. I assumed the pages were wrong and tried to prove it. I worked on the frozen copy in `phase0-docs/`, on copies of the Go code, and with test data only.

There are 18 findings: 1 critical, 7 high, 7 medium, 3 low. None is about taste.

## Verdicts

| Claim | Verdict |
|---|---|
| 1. `dql.md` describes Go apart from its listed changes | **Doesn't hold.** The documents and steps held everywhere I ran them. The text form didn't (finding 6) |
| 2. `dtl.md` does the same for DTL | **Held.** 6,448 cases and about 115 probes of my own. One detail isn't in the text (finding 18) |
| 3. The cases are what Go gives, and passing them is enough | First half **held**. Second half **doesn't**: see "What the cases don't cover" |
| 4. One reading for every input, old queries keep their meaning | **Doesn't hold** (findings 2, 6, 7) |
| 5. Same answer in a database and in memory | **Doesn't hold** for texts, large sums and large whole numbers (finding 14). The table of empty values held |
| 6. `access.md` says what `permissions.md` means | **Doesn't hold** (findings 1, 2, 3, 4, 7, 12, 13, 15). The yes, no and unknown tables themselves are sound |
| 7. Nothing gets around access rules or limits | **Doesn't hold** (findings 5, 10, 11) |
| 8. The plugin interface is enough for seven plugins | **Doesn't hold** (findings 8, 9) |
| 9. The API in `dx.md` can be built | **Held** for the signatures I sketched, on one condition (finding 16) |
| 10. The pages agree, all examples parse | Examples **held**. The pages contradict each other in places (findings 4, 7, 10, 17) |

## Findings

"Run" means a program showed it. "Read" means the text shows it.

### 1. Critical. `allow read of <column>` opens the whole row (claim 6). Run

- **What goes wrong:** the grammar allows `allow action {, action} [of columns] when`. Step 3 of the decision says "Join all lines for this action with `or`. For `update`, each changed column needs a yes from a line that covers it." Columns only count for `update`. So `allow read of name when guest` gives a guest the whole row. `allow read, update of tags when viewer` does it too, and `allow insert of ...`, `allow delete of ...` have no meaning at all. None is in the list of refused lines. `design.md` says rules "can speak about a single column", so people will write this.
- **Test:** `access_lines.py`. The project's own grammar checker accepts all four lines, and step 3 opens the row.
- **Way out:** allow `of` only with `update` (and `insert`, if you say what it means). Refuse it elsewhere, and add it to the table of refused lines. Or say that `read of` opens the row with every other column hidden.

### 2. High. `??` beside `not`, `and`, `or` or a comparison has two readings, and one opens (claims 4, 6). Run

- **What goes wrong:** in `access.md`, `not` is outside an `expression`, so `not data.blocked ?? true` is `not (data.blocked ?? true)`. In DTL `??` is looser than `not`, so it's `(not data.blocked) ?? true`. With an empty value the first says no and the second says yes. `languages.md` states DTL's order for the same words. An `expression` "is DTL", which itself has `not`, `and`, `or` and comparisons, so the grammar allows both.
- **Test:** `access_model.py` lists every reading with its answer. `site != user.site ?? "HQ"` and `data.a ?? can_read and x` also differ. Go's DTL gives `true` for `not blocked ?? true` with an empty `blocked`.
- **Why it wasn't seen:** `check_access_grammar.py` stops an expression at those words, which the page doesn't say.
- **Limit:** with ordinary typed columns the check on saving refuses many of these. JSON values are only checked while running.
- **Way out:** say that inside a rule an `expression` stops before `and`, `or`, `not` and comparisons, and refuse a bare `??` beside them: brackets needed.

### 3. High. What an unknown condition does in `show ... when` and `require set ... when` isn't said (claim 6). Run on a model

- **What goes wrong:** "Only yes opens" covers `allow` and `require`. These two conditions work the other way round: a yes closes.
  - `show salary as hidden when user.department != "HR"`: for somebody without that fact the condition is unknown. "Hide on yes" shows the salary.
  - `require set status "paid" approved by 2 ... when sum(amount, same supplier, 7 days) > 10000`: a `window` with a row that can't be read is unknown. "The line counts on yes" pays without approval.
- Several `show` lines for one column: which one wins isn't said.
- **Test:** `access_decision.py`, parts 2 and 3.
- **Way out:** one sentence: unknown always takes the stricter side, so it hides, and the requirement counts. With several `show` lines the strictest wins.

### 4. High. An identity without a kind skips every `require` with an `except` (claims 6, 10). Run on a model

- **What goes wrong:** step 4 leaves out "those that except every kind this identity is". `access.md` says everyone is at least one of five kinds. `plugin-interface.md` gives a route "an identity: nobody", which is none of them. "Every kind" of no kinds is always true, so `require login.second_factor within 15 minutes except services` is dropped for nobody. With `allow read when status == "published"` the table opens to the public.
- **Test:** `access_decision.py`, part 1.
- A model provider in the chain has no kind in `access.md` either.
- **Way out:** say "leave out a line only if the identity has at least one kind and all are excepted". Give nobody and a model provider a kind or a rule.

### 5. High. `delete asset | where not id in $keep` with an empty list deletes the table (claim 7). Run

- **What goes wrong:** `dql.md` refuses `not_in` with an empty list parameter, because it would delete everything. `not id in $keep` means the same and isn't covered. By the spec's own table `a in ()` is false, so `not` makes it true for every row. `` where `not (id in $keep)` `` is the same.
- **Test:** `not_in_empty.txt`: Go gives all three rows. The spec's reader accepts the delete.
- **Way out:** in `update` and `delete`, an empty list parameter is `empty_parameter` in `in` and in backticks too.

### 6. High. Old texts change their meaning without an error (claims 1, 4). Run

- **What goes wrong:** `dql.md` says "When both accept a text they give the same document, apart from the first two rows here." `languages.md` says ignored text "becomes an error". Go ignores the ends of many steps, and the new grammar gives some of those a meaning.

| Text Go accepts today | Go | The spec |
|---|---|---|
| `aggregate count(*) as c by site` | One total | One row for each site |
| `select except tags, meta` | Columns `except` and `meta` | Every column but those two |
| ``select id, twice = `id * 2` `` | An empty column `twice` | The calculation |
| `dedupe by site orderBy id desc` | First to arrive | Highest ID |
| `dropNulls price, any` | Column `price`, any | Columns `price` and `any` |
| ``sort expr `0 - id` `` | By a column `expr` | By the expression |
| `callApp report each`, `flatten ... index i keepEmpty` | The end is ignored | It counts |
| `sort price desc -- dearest first \| limit 1` on one line | Sorts and gives 1 row | The comment swallows `limit 1`, so every row |
| `a in (json {"x":1})` | Two texts | One object |

- **Test:** `ref_vs_go.py old_docs.txt` for the documents, `old_texts.txt` for Go's rows. `fuzz_text.py 1 60000` and `fuzz_text2.py` with seeds 2 and 3 and 200000: of 29,070 changed texts that both accept, 1,453 give another document.
- The page says of comments that "no text that works changes". The eighth row shows one that does.
- **Way out:** correct both sentences, add these rows to the table, and let the program that compares saved queries (2.16) read the text with both parsers and list every difference.

### 7. High. A comma in a role has two meanings, and one gives the access itself (claims 4, 6, 10). Run

- **What goes wrong:** the comma joins things you may give and also parts of the role. `may give viewer, engineer, manager, asset.read, asset.update` is the administrator in `dx.md`. It reads as "may give all five" or as "may give three, and holds `asset.read` and `asset.update`". There are three readings. `dx.md` means the first. `role lead` in `access.md` depends on the same rule.
- **Test:** `access_lines.py`, second part.
- **Way out:** say that everything after `may give` up to the line end or `}` is given, and put line ends into the grammar. Or write `may give (a, b)`.

### 8. High. The gate can't check rows before a sort, a limit or a total (claim 8). Run and read

- **What goes wrong:** `rest`, the rules checked row by row, is private. The only call that applies it is `release`, which also takes the quota and writes the log. `source t | sort price | limit 10` has to check before the limit. So with 4,000 matching rows all of them are released to give ten: the log says all 4,000 were seen, and a quota of 200 is gone. A total has the same problem, and `finish(Total)` checks no rows. Only index kinds get `allowed(rows)`.
- **Second hole:** `prove(request)` for signing in gets a request and nothing else. It has to read the account's password hash, every read needs an `Asking`, and "a plugin can't make one". The list of reads without a pass doesn't have it. When Bob accepts an invitation the gate should ask "as Ann", who isn't there, and nothing says who makes that `Asking`.
- **Also:** a pass dropped by `?` or by a cancelled request counts as a bug, and both are ordinary in Rust.
- **Test:** `rust/gate.rs`. `--cfg sort` gives E0616, `--cfg prove` gives E0451.
- **Way out:** add `check(&self, &[Stored])` that says yes or no and hands out nothing, and keep `release` for what leaves. Give `prove` a handle limited to the plugin's own tables. Say what dropping a pass after an error does.

### 9. Medium. The interface has no row policies and no imports (claim 8). Read

- `plugins.md` lists both as points to plug into. `kg` needs both: "Row policies that can look at both ends of an edge", field redaction, and replacing a source of 50,000 items. The table "The points" in `plugin-interface.md` has neither, and the `kg` section says "All fit as before".
- **Steps:** try to write "hide an edge when you can't see both ends" with the 19 points on that page. None can add a `require` or a mask.
- **Way out:** add both, with what a policy gets, what it may read, and that unknown closes.

### 10. Medium. `asOf` leaves out two protections (claims 7, 10). Read

- `dql.md` lists the exceptions to "what a query at that moment would have given", and on access it only says that you can't see a row in the past that you may not see now.
- `design.md`: "Today's access rules apply to the old version and to the row as it is now", and for a row deleted since, "only someone with full access can read its past". `dx.md` says the same about deleted rows.
- **Who it hits:** a note that was private in March and is public now shows its March text. A deleted row comes back for everybody. `asof.json` has no case for either.
- **Way out:** copy both rules into `asOf`, with cases.

### 11. Medium. Hidden values can leak through writes and walks (claim 7). Read

- ``update t | where id == 1 | set note = `salary` `` with a hidden `salary`: the expression "gives a hidden value", and what writing one does isn't said. A builder who stores the value makes it readable.
- `changed` leaves out rows that already have the value. Whoever may set `salary` and not read it runs `set salary = 5000` in a block that fails on purpose. `changed` is 0 when the guess was right, and nothing is left behind except the log.
- A walk rule may work out `cost` from columns this person can't see. The interface limits which links and nodes it gets and says nothing about columns.
- **Way out:** writing a value worked out from a hidden one is an error, before the row is looked at. Count a row as changed when a set column is hidden. Give walk rules masked rows.

### 12. Medium. `has ... where`: which row a name belongs to, and whose eyes look (claim 6). Read

- "`row.<column>` or just the column" is *this* row. In the page's own example `kind` belongs to the linked consent. If both tables have `site`, `where site == site` compares a column with itself and is always yes. The words `purpose`, `member` and `owner` can be column names as well.
- It isn't said whether linked rows are read with the asker's access. If they are, `require not has block where person == user.id` opens for somebody who can't see the block.
- **Way out:** inside `where` a bare name is the linked row and `row.` is this one, and a name that fits both is refused. Rules read links with full access.

### 13. Medium. A JSON value in a rule opens on the text "false" (claim 6). Run

- `dtl.md` refuses a condition that isn't a bool, because a text "would let a guest in". For JSON columns "these checks happen while running, with the crate's rules", and there `"false"` and `"no"` count as true. So `allow read when data.public` opens for `{"public": "false"}`.
- **Test:** `json_rule.jsonl` through `dtlfixrun`: `"false"`, `"no"` and a missing key under `not` all give "open".
- **Way out:** in an access rule a JSON value that isn't a bool is an error, so unknown.

### 14. Medium. The SQL side needs more than the page tells its builder (claims 5, 3). Run on Postgres 17

- The main rule lets an engine send work to a database "as long as nobody can tell from the rows". The page's only instruction for that is about ignoring case (open point 17).

| | The spec | Postgres, `en_US.utf8` |
|---|---|---|
| `sort name` | `Zed a_c ab abd Öl` | `ab abd a_c Öl Zed` |
| `max(name)` | `Öl` | `Zed` |
| Sum of large whole numbers | `overflow` | A larger number |
| 9007199254740993 equals 9007199254740992.0 | No | Yes |

- **Test:** `pg_order.sql`.
- **Way out:** list what may be sent: text order and comparison only with `COLLATE "C"`, sums with a check on the range, whole numbers against floats never.

### 15. Medium. Things the schema has to say have no words (claim 6). Read

- `permissions.md` needs a clearance for `level` and `label`. Nothing says how a person gets one or what `level secret` is compared with, so the line can't be built. Also without words: a level on a column, `keep_level`, the emergency role, "never to be lent", "an owner can hand it on", which facts can be missing (`dtl.md`), and accepting a plugin's functions for rules.
- **Way out:** add the words, or list each as "not in the first version".

### 16. Low. "Changing a variable from outside doesn't compile" depends on one choice (claim 9). Run

- With `AsyncFn` as the bound it's refused. With `AsyncFnMut` it compiles and the change is lost: my sketch prints `added 0`. Neither page names the bound, and the 41 mistakes tried in the prototype don't include this one.
- **Test:** `rust/run.sh`. **Way out:** write down `AsyncFn` and add the mistake to the tests.

### 17. Low. Pages that disagree (claims 9, 10)

- `dx.md`: "checking after a change took under a second". `typed.md`: adding a column takes 2.2 s, and the slowest single run after changing a query was 1.0 s. *(read)*
- `typed.md` compiled a `dx.md` with checksum `e726a233...`. The page is now `4dfdb63c...`, so what it says about today's examples hasn't been shown. *(run)*
- `dx.md` says only backticks can't stand in `dql! { ... }`. Texts in single quotes, `"50\% off"` and comments with an apostrophe can't either. *(run, `rust/dqltok.sh`)*
- `cases.md`: a pinned read is valid for 5 minutes. `dx.md`: up to an hour. *(read)*
- `languages.md` still says "Every query that works today keeps working" one paragraph above the exceptions. *(read)*

### 18. Low. NaN is missing from the text. Run and read

- `dql.md` never mentions NaN: how it sorts, groups, compares or counts in `min`. In DTL a NaN as an index reads entry 0 in Go, and `dtl.md` doesn't say so.

## What the cases don't cover (claim 3)

A Rust version could pass all 7,686 cases and still differ in these:

- **Access:** no case for `has`, `within`, `is empty`, windows, kinds, `except`, `show`, `can`, `old.`, `require set` or `limit`. The 236 are about DTL's three answers and joining `allow` with `require`.
- **Hidden values in DQL:** none, for any step.
- **Warnings:** none, though the text promises several.
- **Text order:** no case would notice an engine that sorts by language. The one named "texts by their bytes" uses `""`, `Abc`, `abd`, which come out the same both ways (`collation_cases.py`).
- **12 of 54 error kinds:** `ambiguous_column`, `bad_document`, `cancelled`, `keys_needed`, `needs_index`, `not_allowed`, `not_settable`, `not_supported`, `open_text`, `overflow`, `source_too_long`, `too_many_rows`.
- **Order of columns:** promised in the text, and "isn't checked" by the cases.
- **`asOf`** with rows that were changed, made private or deleted.

## What was run and held

- DTL: all 6,448 cases with a Go answer, against 1.6.0 and the corrected branch: no mismatch.
- DQL: 373 cases with a document, in memory and through SQL: no mismatch. For errors I only checked that there was one.
- 812 pairs of steps and 6,000 triples picked at random, in Go in memory and through SQL. Every disagreement I looked at is of a kind section 5 already lists.
- 39 DQL blocks on all pages parse. Of 30 examples with a result table, Go gives 25. The other five use their own tables, a new step, or a listed change.
- 54 access lines on three pages are accepted by the project's checker. 16 DTL pieces parse (two more are `...`).
- The Rust sketch compiles: `write` with a rerun, `write_as`, `load(..).at_version(..).await`, `limit` closing a query, spawning. Refused as promised: `filter` after `limit`, `ne` and `not` on a column that can be empty, a table left out of `app!`, a tenant name from a URL.

## What I didn't do

- No random comparison of my own for DTL functions beyond the cases and probes.
- The new steps (`walk`, `match`, `near`, `with`, writing) can't be run anywhere. I only read them.
- I didn't repeat the build times or the 41 mistakes of the prototype.
- Of the seven plugins I wrote parts of signing in and the read path. `kg` and unusual behaviour I only checked against the list of points.

## Running the tests

They're in `languages-review-tests/tests/`. The Python programs expect Go programs in `languages-review-tests/bin/`: build `go-h` as `bin/h`, and `go-dtlrun` as `bin/dtlrun` (1.6.0) and `bin/dtlfixrun` (the corrected branch), after pointing the `replace` lines in `go.mod` at your copies. `access_lines.py` runs from the folder that holds `spec/`. `examples_*.py` and `collation_cases.py` take that folder as an argument. `pg_order.sql` was run in `pgvector/pgvector:pg17` without a network.
