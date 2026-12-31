# Lotaki plan: adversarial review, final round (file `round6`)

Level: deep. Copy: `review/r6`, taken 29 December 2026. References look like `core:84` (file and line). `core` is `storage-core-plan.md` and `plan` is `project-plan.md`.

## Verdict

**Yes, something serious is left: F95, F96 and F97.** All three are about the access rules, which were first written out properly in this draft. **Each needs a rule written down. None needs a different design.** They don't change the storage engine, the row and log format or anything built in phase 1. They do have to be settled before the plugin interface is tried on paper (0.6) and before 3.4.

- F85 to F94: 6 closed (F87, F88, F90, F91, F92, F94) and 4 partly closed (F85, F86, F89, F93).
- New: 3 serious, 7 moderate, and small ones in F105.
- The piece list is still sound: 189 pieces (119 A, 32 B, 38 C), no unknown needs, and every new row in `cases.md` names a real piece (script).
- `plan:74` asks for "no serious finding open" at gate 0. Once these three rules are written, nobody independent will have checked them. That is for the owner to accept or not.

## Serious

### F95. Someone can still pull a hidden row over to their own site
- **Breaks:** `cases:249` says this is refused. The rule is that "an update has to be allowed on the row as it was and on the row as it will be" (`design:164`). That only asks the *update* rule, and nothing says a write also needs the *read* rule.
- **Steps (model), with the example from the documents** (`dx:109-110`): reading needs `user.site == site`, updating needs the role engineer or admin. An engineer at site A calls `tx.asset.update(id, { site: "A" })` on a site B row, the kind of call shown in `dx:101`. The update rule passes on the old row and on the new one. The row is now at site A, and they can read all of it.
- **Also open:** the example has no rule for inserting or deleting. "A table without a rule is closed" (`design:165`) doesn't say what happens when a table has some rules and not others.
- **Rule to write:** changing or deleting a row needs the read rule on the old row as well, by ID, `upsert`, `overwrite`, `add` and delete included. If it fails, the answer is "not found". Each of read, insert, update and delete is closed until it has a rule of its own. Say too whether you may move a row to where you can no longer see it.

### F96. Nobody says whose rights apply when one write causes another
The rules now cover a person's own write. These writes are done for or because of someone else, and no document says who they count as:

| Write | What goes wrong as written |
|---|---|
| Rows added by a hook (`plugins:40`) | An audit plugin adds a row to its own table inside Ann's transaction. That table has no rule for people, so it's closed to her, and **every write she makes is refused** (model) |
| Undo (`design:99-107`) | Undoing a delete puts a row back. If the person doing it can't see the salary column, it's either lost without a word or the undo is refused (model) |
| Merge and approval (`design:93`) | It "runs every check, unique rule and hook again" and doesn't mention access rules. If it runs as the approver, an agent gets a person's rights. If the approver can't see some of the changes, they approve them blind |
| Cascade (`core:126`) | Ann deletes a card with comments she can't see. Are they deleted? |
| An import that replaces a source (`cases:66`) | Rows that are gone are removed, hidden ones included or not? |
| Actions and reactors (`plugins:47`) | As the caller, or as whoever wrote them? |
| A remote program | "Change one line and the rest of your code stays put" (`dx:38`), but "on a server both come from the login" (`design:150`). So what does `.as_person(&bob)` or `.full_access()` do when Ann is logged in? |

- **Rule to write:** one table in `design.md` with a line for each. My suggestion:
  - A hook writes to its plugin's own tables as the plugin, and to all others as the caller.
  - A merge or an undo needs the rights of the person who starts it, on every row and column. Whatever they can't see is counted and listed as "changes you can't see", and stops it until someone with enough access agrees. An agent's changes must also have been allowed to the agent.
  - Cascades and source replacements declared in the schema run with full access, and say how many hidden rows they touched.
  - Actions run as the caller unless they're declared otherwise.
  - Over the network, only a login marked as a trusted service may name a person or ask for full access. Anyone else gets an error.

### F97. A hidden column can be read through what's made from it
- **Breaks:** "nobody can work the value out by asking about it" (`design:166`). The list there is filters, sorts, joins, totals and error messages. It leaves out text search, embeddings, computed columns, expression indexes, stored model answers, recall and files.
- **Steps (model), with the table from** `dx:49-60`: `text` is built from `name` and `notes`, and the embedding from `text`. Hide `notes`. Searching for "sick" still returns Ann, and highlights can show the sentence. `near` finds it by meaning.
- **Rule to write:** anything worked out from a hidden column is hidden too, the same way seals already spread (`design:113`). A search only counts matches in columns the caller can see, so the index has to keep each column's words apart. An embedding or answer made from several columns is hidden if any of them is. Tell 3.8 and 6.2 before they start.

## Moderate

### F98. Taking a row out of a layer has to be done per key
`core:121` takes "that row out of the layer", with its unique values. A unique value can belong to a different row than the one being written. I modelled your rules with unique values and index entries, which your model left out:

| Rule | Right, of 1,000 runs | First error found |
|---|---|---|
| Per key: every entry the write touches, whichever row it belonged to | **1,000** | |
| Per row, as written | 287 | A unique value: 681 at an older moment, 32 now |
| Not keeping both old values | 19 | Rows and unique values |
| Not removing anything | 52 | Rows, index entries and unique values |

Index entries are fine either way, because their key holds the row's key. **Example:** an import changes card K from code X to Y. Before folding, someone gives X to card M. Once the layer is folded, a read from just before that finds K under X. **Fix:** say "every key it writes or removes" in place of "that row", and add unique values to the test in 2.28.

### F99. Old forms are refused for no reason
Your new rule refuses a save when the position a row was loaded at is no longer valid (`core:54`). A position is valid only while its timeline is on the list, and the list is kept "for as long as the log does" (`core:62`), which is 7 days, or less when the log is trimmed for size. Every restart begins a new timeline. So a row loaded 8 days ago on a phone is refused after one ordinary restart, though nobody changed it (model). **Fix:** keep the list of timelines for good. It's a few bytes for each start. The rule should also name power cuts with `soon`, which can reuse numbers as well.

### F100. The clock alarm goes off every morning, and a wrong time still sticks
- "Forward by more than a few minutes" (`core:87`) is also what a laptop that slept, or a program that was closed overnight, looks like. If the clock is compared with the last commit, a desktop app gets five alarms in a working week, and nothing expires until someone answers.
- The other half of F93 is still there. Commits made during the wrong moment are stamped a year ahead, and since the clock never runs backwards, every later commit keeps that time (model).
- **Fix:** time that passed while the program was closed or asleep isn't a jump. Check it against a time server or the backup storage where there is one, and otherwise wait only with deleting the log and history. While a jump is unconfirmed, stamp commits just after the last good time.

### F101. A decision based on a stored model answer never clashes
Filling in an embedding or a model answer doesn't change the version or cause a conflict (`core:132`). That's right for people editing the row. But a transaction that *used* the answer, such as "topic is billing, so send it there", commits even when the answer has changed since (model). Counters have a rule for this (`core:185`) and these columns don't. **Fix:** the same rule. If the code used the value, a change to it counts, and it goes into the range hash.

### F102. The types can't hold "hidden", or "erased" in Rust
A hidden column "arrives marked as hidden" (`design:166`), and erased values fit "in the generated types" (`design:125`). In Rust the table is a struct you write yourself, with `notes: String` (`dx:54`). It has no room for either. A plugin's policy can hide any column later, so this can hit every field. **Fix:** decide it in 0.2, before the API examples are tried. For example, a column that a rule may hide, or that is personal, must be declared with a wrapper, and a rule that hides an ordinary one is refused when the schema is checked.

### F103. Nothing says what protects the keys themselves
`keys/` sits next to `lanes/` (`core:70-75`), so whoever takes the disk has both. `cases:360` promises that row contents can be encrypted against that. The same goes for the key backup if it lies next to the ordinary one. **Fix:** the key files and their backup are sealed with one root key that you supply from outside, such as a file elsewhere or a key service. Say plainly that losing it means losing the sealed data, and keep the key backup somewhere other than the ordinary backup.

### F104. Reading the past has no access rule
For branches, a row made private later disappears (`design:91`). For history and `as of` (`design:87`), nothing is said. If only the old version is checked, making a row private doesn't hide what it held yesterday. **Fix:** use the branch rule: today's rules on the old version, and on the current row if there still is one. Rows deleted since then need an answer too.

## Small ones

### F105.
1. `core:79` still says the log mentions "a key's number". Keys now have random IDs (`design:129`).
2. `crates.md:64` gives `lotaki-core` the `home` store and doesn't mention `keys`.
3. The log knows a person, a service and an agent acting for a person (`design:39`). The API has only `.as_person` and `.full_access`.
4. `.as_person` is part of the typed API that preview 0.1 ships in phase 2 (2.30, 2.35), and rules arrive in 3.4. Say what it does until then. Otherwise every table closes at the next upgrade.
5. "Records from a restore belong to another timeline" (`core:90`) isn't always true. Restore everything to Monday, then one tenant to Tuesday from the same backup, and its records name this `home`. Mark records as brought in when they arrive.
6. A row that expires while others link to it: does removing it follow the link rule? Live lists and kept totals need to notice as well, though nothing is written at that moment (`cases:78`).
7. A cascade in stages has nobody to settle a clash. Close the parent to new links first, as for shared rows (`core:86`). Four waiting layers also hold up a fifth (`core:124`), so one slow import could block a delete.
8. A person loads a form, someone on it is erased, and the form is saved with the old name in it. The save is refused for a column they didn't touch. Say that the erasure counts as a change they're told about.
9. If a hidden column changes, the version goes up and a form is refused, with nothing that can be shown. Say so in words: "a column you can't see was changed".

## F85 to F94

| Finding | State | What's left |
|---|---|---|
| F85 Saving over hidden columns | Partly closed | The save is fixed. Leaks through derived values (F97), types (F102) |
| F86 Who, which row, no rule | Partly closed | Read rule on writes (F95), writes made for others (F96) |
| F87 Keys missing after a restore | Closed | F103 is a separate gap |
| F88 Counters in a slow transaction | Closed | F101 is the same gap for stored answers |
| F89 Deleting over a layer | Partly closed | Per key and not per row (F98) |
| F90 Opening check | Closed | F105.5 |
| F91 Numbers used twice | Closed | F105.1 |
| F92 What an erased value looks like | Closed | F102 for Rust, F105.8 |
| F93 Clock | Partly closed | F100. Expired rows are closed |
| F94 Small ones | Closed | All seven |

## Do the access rules hold everywhere?

| Path | Holds? |
|---|---|
| A person reading rows, live updates included | Yes |
| A person writing rows | No: F95 |
| Hidden columns | Saving, filters, sorts and totals yes. Search and derived values no: F97 |
| Hooks | Their reads yes. Their writes no: F96 |
| Plugins' own tables | Yes, closed to people by default |
| Workers | Yes, they have an identity of their own |
| Agents | Yes. `status == "draft"` checked on the old and new row stops an agent from publishing its own draft, and run limits are counted at the commit |
| Imports | Rules are checked again before the reveal. Replacing a source isn't settled: F96 |
| Merges and undo | No: F96 |
| Branches | Yes |
| History and `as of` | Not said: F104 |

`db.tenant()` without a person appears only in `core:37`, where the text explains it, since rules come in phase 3.

## What I ran and what I only read

- **Ran:** the piece and row script (`exp/pieces/check6.py`), and the layer model with unique values and index entries, four versions of 1,000 random runs (`exp/r6/layers_idx.py`).
- **Small models** (`exp/r6/access.py`): F95, F96 (hook and undo), F97, F99, F100, F101. They follow the text step by step. They show what it allows and not what code does.
- **Only read:** the rest of F96, F102 to F105, and whether F87, F88, F90, F91, F92 and F94 are closed.
- **Not tested:** links in the layer model, anything on Linux, real power cuts. No original file was changed.

## Order to fix

1. F95, F96, F97 and F104 together, as one page of access rules, before 0.6.
2. F102 before 0.2 and 0.10, since it changes what the API looks like.
3. F98, F101 and F103 on the storage pages (0.5), before 0.8.
4. F99, F100 and F105, a sentence each.
