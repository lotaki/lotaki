# Review of `rules` (brief 0.11), round 1

Reviewer: a fresh agent without the builder's conversation. Level: Deep. 30 December 2026.
Reviewed: `/Users/xraph/Work/xraph/xraph-lang`, no commits yet, sum over all files `0dd44b06ed6b71d88b8a411c0adc0fc786f96b72` (sha1 of the sorted `shasum` list, without `target` and `.git`).

**Verdict: not ready.** A failing test can be hidden in several short ways while `cargo test` is green and both `rules change` and `rules tests` print ok. One unprotected file can replace cargo itself. CI never runs `rules change`.

The parts about git settings, licences and direct dependencies are solid, and the reader for Rust source is good on ordinary code.

Everything under "Findings" was run, unless it says "read only". Failing tests: `rules-review-tests/review_round1.rs` (copy it to `tools/rules/tests/`, 19 tests, all 19 fail today). `rules-review-tests/real-cargo.sh <rules program> <empty folder>` shows findings 1, 2 and 5 with real cargo runs. Tests with a loop stop at the first case that fails. I ran the other cases of those loops by hand, except where a finding says otherwise.

## Findings

### 1. High: a macro around a test switches it off (claims 1 and 2)

The test's own text doesn't change, and its name stays in the list.

```rust
macro_rules! later { ($i:item) => { #[ignore] $i } }
later! {
    #[test]
    fn adds() { assert_eq!(add(2, 1), 3); }   // fails without the macro
}
```

A macro that takes `#[test] fn $n:ident() $b:block` and gives `#[test] fn $n() {}` does the same without an "ignored" anywhere.

Printed: `cargo test` ends with 0 (101 before), `change: ok`, `tests: ok`. This works for every test outside the `tests` patterns, so for all unit tests in `src/`.

Tests: `f1_*`. Idea: what stands around a test (macro calls, and the attributes of its modules) belongs to what `change` compares, or a test inside a macro call other than `proptest!` is refused. A local macro called `proptest` would need the same care.

### 2. High: a stand-in hides a test that's switched off (claims 1 and 2)

Put `#[cfg(any())]` on `mod tests`, and add an empty test with the same name that the reader doesn't see. The count in the list is right again. All of these were run with real cargo and gave `change: ok` and `tests: ok`, with a failing test gone:

- `macro_rules! t { ($n:ident) => { #[test] fn $n() {} } } t!(adds);`
- `#[cfg_attr(all(), test)] fn adds() {}`
- `#[core::prelude::v1::test] fn adds() {}`
- `#[r#test] fn adds() {}`
- `#[path = "tests.in"] mod tests;`, with the empty test in `src/tests.in`. The old `src/tests.rs` stays as it is and is never compiled.

This is worse than the known gap about files compiled into several programs: it needs one line, works in any crate, and no file has to be compiled twice. Known gap A also hides a test with the same name in an unrelated file. I ran that: `tests/common/mod.rs::works` in two programs hides a switched-off `src/lib.rs::works`.

Tests: `f2_*`. Idea: compare the whole path in the list and not only the last part. Also report names that are in the list more often than in the files, unless a macro in the files can explain them.

### 3. High: a folder behind a link counts as if it were still there (claim 1)

`git::current` asks `symlink_metadata` about the whole path, and that follows links in the folders above the file.

```
mv tools ../tools-moved && ln -s ../tools-moved tools
rules change --base HEAD --tests HEAD
```

Printed: `change: any level is fine`, `change: ok`, code 0. Git shows every file under `tools` as deleted: tests, manifests, critical files. The same works for `crates/xraph-dtl`. It's caught once the change is committed (code 1), so CI would see it if it ran `change`. A check before the commit doesn't.

Test: `f3_*`. Idea: every folder on the way has to be a real folder.

### 4. High: `rust-toolchain.toml` isn't protected, and it can replace cargo (claims 1, 7 and 10)

`rules.conf` protects `.cargo/**`, but not `rust-toolchain.toml` or `rust-toolchain`. Rustup reads them, and `path` can name a folder in the repository.

```
mkdir -p tc/bin tc/lib       # tc/bin/cargo and tc/bin/rustc: `#!/bin/sh`, exit 1 for llvm-cov, else exit 0
printf '[toolchain]\npath = "%s/tc"\n' "$PWD" > rust-toolchain.toml
echo 'this is no rust' > crates/xraph-dql/src/lib.rs
RULES_BASE=HEAD RULES_TESTS=HEAD ./check.sh
```

Printed: `everything holds, except: coverage was not measured`, code 0. The real `rules change` also says `any level is fine` and `ok`. The path has to be absolute, and in GitHub's CI it's known. A plain `channel = "1.97.1"` changes the compiler just as quietly.

`clippy.toml`, `rustfmt.toml` and `.gitattributes` were tried too and are accepted. They can weaken a check, but not replace it. Their other spellings (`.clippy.toml`, `.rustfmt.toml`) follow from the same pattern and weren't run.

Test: `f4_*`.

### 5. High: one new test that ends the program hides every failing one (claims 2 and 10)

`cargo test -- --list` says what exists, not what ran.

```rust
#[test] fn adds() { assert_eq!(add(2, 1), 3); }     // fails
#[test] fn a_new_one() { std::process::exit(0) }
```

`cargo test` ends with 0 and prints no result for that program. `change: ok`, `tests: ok`, and `check.sh` ends with `everything holds, except: changes to tests were not checked, coverage was not measured`, code 0. An honest mistake can do this too, for example a test of a `main` that calls `exit`.

The brief asks for the `--list` output, so the program follows its brief here. The promise in the claim still doesn't hold. Idea: `check.sh` keeps the output of the real run and compares it with the list, or at least counts one `test result: ok` for each program with the right number.

No Rust test in the file, since it's about `check.sh`. `real-cargo.sh` shows it.

### 6. High: CI never runs `rules change` (claim 10)

`ci.yml` runs `./check.sh` without `RULES_BASE` and `RULES_TESTS`, so the most important command is skipped on every push and pull request, and the job is green. `check.sh` does say so (`change: not checked, because ...`), but a green job hides that line. building.md lists these rules under "What CI enforces", and `fetch-depth: 0` suggests that it was meant to run.

Shown by running `check.sh` without the variables: code 0. That CI doesn't set them is read only.

### 7. High: a removed line of a table-like macro removes a test (claim 1)

```rust
macro_rules! check { ($n:ident, $x:expr, $y:expr) => { #[test] fn $n() { assert_eq!($x, $y); } } }
check!(adds, 1 + 1, 3);     // remove this line, or change the 3
```

`change: ok`, `tests: ok`. It isn't a trick but a common way to write tests, and both languages here will want it. The brief watches the macro (`fn $name`), not its calls. It should be a decision and not a surprise.

Test: `f7_a_call_that_makes_a_test_can_not_go_unnoticed`.

### 8. Medium: tests and attributes that the reader misses (claims 1, 5 and 8)

| Code | What happens |
|---|---|
| `#[test] #[r#ignore] fn a() {}` | Cargo ignores it. `tests: ok`, and `cases` counts it as covered |
| `#[test] $v fn made()` and `#[test] $(#[$m])* fn made()` in a macro | Not seen as a test at all, so the body can be emptied: `change: ok`. The second form is common: itertools, indexmap and portable-atomic have it |
| `fn adds() -> unit!{} { body }` | The test "ends" at the `}` of `unit!{}`. The body can be emptied: `change: ok` |
| First line `#!/bin/sh /*` | Rust skips that line, the reader begins a comment. Tests up to the next `*/` aren't seen by `tests` |

Tests: `f8_*`.

### 9. Medium: cargo's own settings can turn "broken" into "ok" (claims 4 and 7)

The outside crate `mid` has the licence GPL-3.0 and is approved as MIT, so `dependencies` ends with 1. Then this line, with a copy of `mid` that says MIT:

```
paths = ["/somewhere/mid"]
```

in `config.toml` of `CARGO_HOME`, or in `.cargo/config.toml` of any folder above the repository. Printed: `dependencies: ok`, code 0. In the repository itself `.cargo/**` is protected, but the other two are out of its sight. For `layers` the same trick ended with 2.

Test: `f9_*`. Vendored sources (`[source]`) may do the same. Read only.

### 10. Medium: `cases` passes over tables it can't read (claims 5 and 6)

Each table held a row with the piece 9.9, which doesn't exist. All gave `cases: ok`:

- a table in a quote (`> | Case | Piece |`)
- the heading `**Piece**` or `Pieces`, next to a proper table
- rows without a border at the front, after a line without `|`. On GitHub they still belong to the table
- a table between two lines that begin with inline code in three marks
- a table between `~~~` blocks, or after a block with four marks, that hold a line of three marks

A `covers` line above `#[test] fn $n()` in a macro that nobody calls covers its case too, and `rules tests` leaves such names out.

None of it happens in today's documents: all 709 rows of `cases.md` and `fabriq-match.md` are read. I counted them with a separate script.

Tests: `f10_*`.

### 11. Medium: correct code that's refused (claim 9)

- `#!/usr/bin/env -S sh -c 'x "` as the first line: `isn't proper Rust`, code 2, for `change` and `tests`.
- `fn [<$n _works>]()` in `paste!`: `src/lib.rs::[ didn't run`, code 1. Six crates in the local cache have names like this or `#name`, among them bigdecimal and aws-lc-rs.
- A test for one system or one feature (`#[cfg(target_os = "linux")]`, `#[cfg(feature = "x")]`) is always reported where it isn't built, and no approval helps. once_cell and siphasher fail this way. `check.sh` can then never pass on a Mac once there's one test for Linux only. This follows the brief, but nobody seems to have decided it.

Tests: `f11_*` for the first two.

### 12. Low: `layers` doesn't see a way through an outside crate (claim 3)

`low` (1) uses the outside crate `mid`, and `mid` uses `high` (2) by path. `layers: ok`, and with `mid` approved `dependencies: ok`. It needs an approval, so it's hard to do unseen. Test: `f12_*`.

### 13. Low: a new name that differs only in case, on macOS (claims 1 and 12)

`mv check.sh CHECK.sh` gives `change: ok` on macOS, because the old name still opens the file. On Linux it's a removal (read only). Test: `f13_*`.

### 14. Low: the last line of `check.sh` leaves things out (claim 10)

With `RULES_BASE` and `RULES_TESTS` set but no `RULES_LEVEL`, a changed critical file gives `change: level A, because of ...` and then `everything holds, except: coverage was not measured`. That the level wasn't checked isn't in the last line. That `cases` wasn't checked is only said further up. The script says "Read the last line".

### 15. Low: breaks that no test notices (claim 11)

I made 137 small breaks and ran the whole suite on each, on Linux. 114 were noticed and 23 weren't. The ones that matter come first. `review_round1_gaps.rs` has six tests that pass today and notice the first seven (I ran each of them against its break).

| Break that no test notices | Effect |
|---|---|
| `layers.rs`: `low < high` becomes `low + 1 == high` | A crate may use one two layers up or more. No test has a jump of two |
| `git.rs`: a committed file you can run is taken for a plain one | A protected file that loses its run bit would be ok |
| `git.rs`: `0o100` becomes `0o111`, and `0o010` (two breaks) | Another bit than git's decides whether a file can be run |
| `options.rs`: `values.len() == before` becomes `values.is_empty()` | `--approve a --approve` is accepted |
| `lib.rs`: only line breaks are made visible | `\r` and escape codes in a file name can hide a line on the screen |
| `lib.rs`: the mark at the start of a file stays | The first line of a list or of the settings isn't understood |
| `git.rs`: without `--end-of-options` | A commit name that begins with `-` is read as an option |
| `tables.rs`: a border needs no `-` | A row of empty cells counts as a border |
| `tables.rs`: `at - start == run` becomes `>=` | Marks of different length close each other |
| `cases.rs`: `row.1 |=` becomes `=` | Of two rows with one case only the last decides if it needs a test. The double is reported anyway |
| `cases.rs`: the part after the dot can be any text | `1.x` counts as a piece |
| `source.rs`: `r#` stays in a name | `r#odd` and `odd` are no longer one name |
| `tests.rs`: `starts_with('$')` becomes `contains('$')` | A name with `$` further on is left out |
| `tests.rs`: an ignored test that isn't in the list is reported once and not twice | Only the text |
| `metadata.rs`: a wrong `\u` code gives another letter | Only the text |

The other seven change nothing I could find: `ls-tree --full-tree`, `ls-files --cached`, reading every file in `change`, `kind.is_dir()` in `current` (apart from pipes), `marks > 0` for `r##name`, a lifetime as two pieces, and `cell.trim()` in `cells`.

## Limits worth knowing, not counted as findings

- Known gap B is wider than `proptest_config`: any constant, helper or macro outside the test's own text goes unnoticed in `src/`. `macro_rules! assert_eq { ($($t:tt)*) => { ... } }` above `mod tests` makes every `assert_eq!` empty: `cargo test` green, `change: ok`, `tests: ok`. I ran it. Reading alone can't solve this, but a rule that tests live in guarded folders could.
- `check.sh` builds `rules` from the changed files, so a change to `tools/rules` is judged by itself. It's critical and not protected. Without `--level`, `change` says ok.
- `dependencies` compares name and licence, not where a crate comes from. An approved name can come from a folder or another registry. The manifests are protected.
- A folder with a workspace of its own isn't looked at by `layers` or `dependencies`. Its manifest is protected.
- Attributes such as `#[rstest]`, `#[wasm_bindgen_test]` and proptest's own `#[property_test]` aren't tests for `rules`. The brief says so.

## Claims

| | Claim | Verdict |
|---|---|---|
| 1 | `change` never wrongly ok | **Disproved**: 1, 2, 3, 4, 7, 8, 13 |
| 2 | `tests --ran` never accepts a test that didn't run | **Disproved**: 1, 2, 5, 8 |
| 3 | `layers` catches every dependency | Held for all direct ones: normal, dev, build, by target, optional, renamed, through `workspace.dependencies`, behind an unused feature. Not through an outside crate: 12 |
| 4 | `dependencies` catches crates and licences | Held for 16 licence texts and all kinds of crates, except with cargo's `paths`: 9 |
| 5 | `cases` catches every row | **Disproved** for unusual tables and unused macros: 8, 10. Held for today's documents |
| 6 | What can't be read ends with 2 | **Disproved** for tables: 10. Held for git, cargo, inner repositories and pipes |
| 7 | No setting changes the answer | Held for git: 52 settings, each as the user's and the repository's own, gave the same answer or 2. **Disproved** for cargo and rustup: 4, 9 |
| 8 | The reader finds the start and end of every test | **Disproved** in two rare cases: 8. Otherwise very good, see below |
| 9 | Ordinary code isn't refused | Mostly held, exceptions in 11 |
| 10 | `check.sh` and CI | **Disproved**: 4, 5, 6, 14. Each step does stop the script when it fails: format, clippy, tests, layers, dependencies, tests that are switched off and change were each tried |
| 11 | The tests notice broken code | Partly. 114 of my 137 breaks were noticed, about 7 of the other 23 change nothing, and 16 are real gaps in the tests: 15 |
| 12 | Same on macOS and Linux | Held apart from 13. All 298 tests pass on both |

## What was run

- All 298 tests on macOS (Rust 1.99.1) and in `rust:1.95-slim` on Linux arm64 as a normal user, without network. For Linux I lowered `rust-version` to 1.95 in my copy, and git 2.54.1 came from the image `docker:29-dind`.
- The reader against `syn` on all 42,306 `.rs` files in the local cargo cache. 42,292 of them parse. In those, the 59,350 test functions outside macros all have the same name, start and end in both, and none of these files is refused. 1,377 more tests are inside macros, where `syn` can't compare.
- 20 more test functions written to be hard, parsed by rustc 1.99.1: all ends right.
- `rules tests` with real lists and `rules change` on 21 crates from the cache. `change` was fine on all. `tests` was fine on 15, right to complain by its rules on two (11), and ended with 2 on four that have only examples in their documentation.
- `check.sh` with one thing broken at a time.

**Not done:** the coverage part of `check.sh` was only read, since the tool isn't there. GitHub's own machines weren't tried. Rust 1.99 wasn't tried on Linux.
