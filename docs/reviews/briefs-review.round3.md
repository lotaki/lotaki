# The first two briefs: review rounds 3 and 4

30 December 2026. The report as the reviewer gave it.

**Rounds 3 and 4, level Deep. Neither brief is clean yet, but both are close.** Brief 1.2 holds up well: I wrote all 22 checks, and they pass on two versions of `Memory`. They also pass on a model of the version with files, except where finding 6 applies. Two of its sentences would still lead to wrong code. In brief 1.1 the coverage rule, the lint list and the rule about thrown away errors all have gaps I could get through.

I used `briefs-r3` for 1.2, `briefs-r5` for 1.1 and its new rules, and `storage-r4` for the newest records. For 1.2 this is round 3, and for 1.1 rounds 3 and 4. The owner's limit is five.

**I didn't write `briefs-review.round3.md`.** My setup forbids me to write report files, so the whole report is here for you to save.

"Ran" means I ran it, "read" means I only compared texts.

| Claim | Result |
|---|---|
| Round 3, 1: all 13 closed | 12 closed. 7 is open in one sentence (finding 10). Nothing from round 1 came back |
| 2: `Reader` and `Tables` are enough | For the r3 records yes. For the marks in `storage-r4` no (finding 2) |
| 3: all 22 checks can be written and pass on both | Yes, apart from findings 1, 6 and 9. Each of 22 broken stores was noticed by its own check |
| 4: two people give the same answers | Held |
| 5: a new agent starts right | It sees that it can't start. Two sentences still disagree (finding 10) |
| Round 4, 1: `-F` rules | No `#[allow]` or `#[expect]` gets past them. Other forms do (finding 4) |
| 2, 3, 5, 6, 7 | No contradiction found. 6 only read. 11 files is still right |
| 4: six layers | One crate doesn't fit (finding 11) |
| 8: good code passes the lints | A small clean crate passes both runs. See finding 8 |
| 9: nothing hides from coverage | Disproved (finding 3) |
| 10: thrown away `Result` | Disproved (finding 5) |
| 11: the documents say the same | Disproved in two places (findings 10 and 12) |

## Findings that lead to wrong code

**1. High. The checks' own records can begin with 27, which the store takes for a skip. (ran)**
- 1.2.md:22 "The first byte of `records` is never 27". 1.2.md:197 asks for a form "with its length in front". With the plain way to write a length, low byte first, a transaction with 27 bytes begins with 27.
- With that form everything passes on `Memory`. On files `promise_7` and `promise_10` fail with `BadRecords`, and so did 506 of 6,000 random runs. With one fixed byte in front, none did.
- So the person who builds 1.2 sees nothing, and 1.3 fails for no visible reason.
- *Write in :197:* "It begins with a byte that's always 1, then the length."

**2. High. The marks in `storage-r4` don't fit the traits, and a restored lane can refuse to open. (ran on a model of the rules)**
- `format.md` there: while a tenant has a mark in `unique`, `index`, `link` or `plugin`, lines for those trees are left alone, "together with those about them for `past` and `past_order`".
- **The Reader may not look.** 1.2.md:113 says to leave a table alone if it doesn't need the transaction, "reading included". `past` can be behind while `index` is ahead, and the mark stands in `index`.
- **Looking doesn't always help.** If `index` is already past record 29, its mark is gone while `past` still needs the old sealed line. That key may be destroyed, and "a missing key is damage". In my model 1 of 36 mixtures of points doesn't open, and 5 of 36 if the Reader keeps to :113.
- **The caller can't take a mark away.** It must happen in the same transaction as record 29, but `changes` can't name that key (promise 7, `Reserved`). A new function in 7.8 or 7.9 can't do it either, since `write` only takes `Transaction`. 1.2.md:207 only allows adding a function.
- *Write:* in `format.md`, "Record 29 is written only once every tree is durable past the last line that was left alone". In 1.2:207, "a later piece can add a function, or a kind of `Change`". When marks come, `Tables` needs a way to ask for one that works for every table.
- The other new records fit. Sorted tenants in record 1 fit `Reader::first`. Flushing record 22 at once fits promise 16, since `flushed` only *may* be behind.

**3. High. Code can leave the coverage number unseen in four ways, with both clippy runs passing. (ran, with the lint list and flags of `briefs-r5`)**

| Hidden code | Clippy 1 and 2 | Coverage |
|---|---|---|
| `#[cfg(not(debug_assertions))]` | pass, even with an `unwrap` inside | 100% |
| a module in `src/examples/` | pass | 100% |
| a module in `src/benches/` | pass | 100% |
| an exported macro nobody uses | pass | 100% |

- Caught as claimed: an uncalled function, a generic one, a trait's default body, `cfg!(debug_assertions)`, `#[coverage(off)]` and `cfg(not(coverage))`.
- The first is serious, since it's the code that ships. The tool leaves folders called `examples` and `benches` out by default.
- *Write:* "`check.sh` refuses `debug_assertions` in `crates/*/src`, and folders called `examples` or `benches` there. An exported macro has to be used in a test, and the breaker looks for that." A second coverage run with `--release` catches the first one, and `--no-default-ignore-filename-regex` catches the folders. I tried both, but the second also counts the test files.

**4. Medium. Four things that end a program still pass the strict run. (ran)**
- `std::assert_matches!` and `std::debug_assert_matches!` are stable in 1.99.1 and aren't made from `assert!`. `std::panic::resume_unwind` passes. So does `std::process::exit`, if it's taken as a function pointer or stands in a function called `main`.
- `std::process::Command` passes too, so "no network code" can be walked around with `curl`.
- *Write:* add both macros to `disallowed-macros`, and `resume_unwind`, `std::process::exit` and `std::process::Command::new` to `disallowed-methods`. I didn't try the changed lists.

**5. Medium. A thrown away `Result` passes in most forms. (ran)**
- Refused: `let _ = f();` and `f().ok();`. Not refused: `_ = f();`, `drop(f());`, `let _gone = f();`, `if f().is_ok() {}`, `if let Ok(()) = f() {}`, `f().unwrap_or(());` and `f().unwrap_or_default();`.
- For a store this is the mistake that loses data. A lint can't find all of them.
- *Write:* "Two lints catch the usual forms. The breaker looks for the others", and list them. Item 8 under "Done when" should name the form it tries.

**6. Medium. A skip at the end of a log file breaks promises 20 and 21. (ran)**
- Record 27 takes an LSN itself, and `lane.a` keeps "the last LSN before the file". Transactions 1, 2, skip, 9. The skip is the last thing in its file, because the file was full or the program ended there.
- After `trim(9)`, `log(2)` says `Trimmed`, although nothing after 2 is missing. My `promise_21` fails on files that small, and passes on larger ones.
- The new rule 27 in `storage-r4` has the same trap. If a table's point is 2 and the oldest file says 3, a healthy lane refuses. (read)
- *Write in promise 20:* "The version with files may also say it if only a skip lies between." In `format.md`: "A tree's point counts record 27 as well."

**7. Medium. One wrong call can still leave a lane that never opens. (ran)**
- 1.2.md:23 says the check before writing prevents that. It only compares length and tenants. I wrote a transaction with the right length and tenants and a cut-off change. `write` said `Ok`, and the next opening said `Damaged`.
- *Write:* "`first` takes every record apart and gives `None` if one doesn't fit." And add: "That the records do the same as `changes` isn't checked here. The caller's tests do that."

**8. Medium. Two lints can force a branch no test can reach. (ran)**
- `slicing` is forbidden, and `cast_possible_truncation` (part of `pedantic`) refuses `len as u32`. The form both ask for, `get(..).ok_or(..)?` and `u32::try_from(..)?`, passes clippy but leaves 2 of 8 regions that can never run.
- The same function with `split_at_checked(..).map_or(..)` and an `#[allow]` with a reason for the cast passes everything.
- *Write in 1.1:* "If a lint asks for an error that can't happen, use a form without a branch, such as `min`, `saturating_add` or `split_at_checked`. A cast that's proven to fit gets an `#[allow]` with the proof as its reason. Never replace the error by a made-up value."

| Other lints | Effect |
|---|---|
| `missing_errors_doc`, `missing_panics_doc` | Only force text: 14 `# Errors` sections in the listing of 1.2, and probably `# Panics` for all 22 checks. I'd turn both off |
| `missing_docs` | Good, but the listing of 1.2 has over 80 places without a comment. Say in 1.2 that the builder adds them |
| The rest of your list | Nothing that works against 100% in what I tried or read |

**9. Medium. Checks for promises 13, 19 and 22 can hang and never fail. (ran)**
- A broken store that holds its lock during a scan makes a check wait forever. Mine only noticed because it runs the call on another thread and gives up after 5 seconds.
- *Write:* "A check that could wait for a lock does so on a thread of its own, and counts as failed after a few seconds."

## Findings that are only wording, but can stop or mislead an agent

**10. Approvals and starting. (read)**
- building.md "What CI enforces" says an approval "stands in the message […], so you see it before you agree to the commit". Step 7 above it, and 1.1, say the line is written only after you've agreed. `AGENTS.md` tells an agent to stop when two texts disagree. *Write in the first place:* "It's added once you've agreed."
- "**Which pieces may start today: none.** This sentence changes when 1.1 does" is a circle. *Write:* "You change this sentence once the storage review is clean."
- 1.2 doesn't say who writes the checks in `lotaki-test/src`, or that these files need approvals, as 1.1 does. *Write:* "The test writer writes them. You approve `crates/lotaki-test/src/lib.rs` and each new file there."

**11. `lotaki-macros` is in the wrong layer. (read)** crates.md lists it under products, layer 6. `plugin-interface.md`:97 lets a plugin declare a table with `#[derive(Table)]`, and crates.md says a plugin author needs only `lotaki-plugin`, layer 3. So 3 or 5 would have to use 6. *Move it to layer 3.*

**12. The coverage rule has an exception the owner didn't make. (read)**
- building.md: "Only a mock-up on made-up data is left out". The owner's sentence was "All code must have 100% code coverage", and their global rules exempt mock-ups from the adversarial review only. `AGENTS.md` has no such exception. *Take it out, or ask.*
- Only Lotaki's `check.sh` looks for `[lints]` in each crate. Brief 0.11 doesn't ask that of `xraph-lang`, so a crate there can go without. *Add it to 0.11.*

## What held, and what I ran

- **Two versions of `Memory`,** built in opposite ways from the text: the same answers in 3,000 random runs of 60 calls, 87,190 of them refusals.
- **The model with files** (bytes in memory, not real files) keeps its log as bytes, with skips, groups of several transactions, files that go as a whole, tables at different points and power cuts. In 6,000 runs it always recovered what `Memory` had. As a counter-test I let `trim` drop what a table still needed, against rule 7 of the plan, and 440 runs went wrong.
- **Records shaped like 1, 3 (partial), 5 (twice for one key), 22, 26 and 27:** 343 mixtures of points for `row`, `index` and `past`, all right.
- **After an erasure:** I had found that a Reader meets sealed lines whose tree it can't see. `storage-r4` answers that, since the tree now stands in the open.
- **Brief 1.1, third version,** in a throwaway repository with your order of commits: on a fresh clone `rules change` names exactly your 11 files. With 11 `Approve:` lines everything holds at 100%.
- **`AGENTS.md`:** `check.py`, `recovery_model.py 200` and the long `rules cases` command work on `briefs-r3`.

## Not done

- I built no `check.sh` or `check_sh.rs` for the fourth and fifth versions. I tried their lints, `clippy.toml` and coverage flags on small crates. I didn't repeat the eleven items under "Done when", or the check for a crate without `[lints]`.
- No `cargo mutants` on the checks, and no coverage of them. The crash cases, `lsm-tree` and the new `recovery_model.py` weren't looked at.
- My copy of `xraph-lang` is from round 1, so the newest `rules` wasn't used.

Code is in the scratch folder `refuter-briefs-3x`: `m/` has the 22 checks, both versions, the model and the broken stores (`./target/debug/m checks`, `same`, `recover 6000`, `real`, `lying`), `cov/run.sh`, `cov/un.sh` and `lint/run.sh` the trials for 1.1, `w/` the repository. I changed nothing in the frozen copies or real folders, though I did list the real `lotaki` folder to see which `AGENTS.md` files exist. I downloaded nothing and committed only in throwaway repositories.
