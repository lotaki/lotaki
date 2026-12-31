# Review of `rules`, round 2 (Deep)

Checked on a copy whose checksum is the same as the real folder's, before and after: `5bf0ed5167727e0c8b2ff5be63df13bc7ea66031`.

**Not finished: there are real findings.** The new design holds up well. All of round 1's ways around it are closed. What's left sits mostly in how `check.sh` reads commits, not in the program.

Failing tests: `rules-review-tests/review_round2.rs` (6 tests, all fail). `rN_` is finding N. Copy the file to `tools/rules/tests/`.

## Findings

### 1. A newer `tests:` commit takes over what a builder changed (high)

Breaks claim 13, and the promise "the tests that run are the test writer's own commit". Test: `r1_...`.

1. `tests: something new` adds `tests/new.rs`.
2. The builder weakens it in an ordinary commit. `check.sh` stops: `tests/new.rs was changed since the tests commit`. Good.
3. The test writer adds `tests/more.rs` in another `tests:` commit. `check.sh` gives 0, `change: ok`, and the weak file is now the agreed one.

Nobody has to cheat for this. Several `tests:` commits are normal, because each fix gets a test. A builder's own commit `tests: fix a warning` does the same in one step: I turned `assert_eq!(two(), 2)` into `let _ = two();`, and the whole real `check.sh` passed. The only trace is another commit id in the output. New files need no approval, so nothing else shows it.

Way out: look at every commit since the base. One whose subject doesn't begin with `tests:` may not touch a file under `tests`. Also print every `tests:` commit with its subject, not only the newest. A builder who writes `tests:` on purpose can only be seen, not stopped, so that belongs in the list of limits.

### 2. One approval covers every later change to that file, and that opens the hole you know about (high)

Tests: `r2_an_approval_...` and `r2_the_tests_of_a_library_...`.

An approval counts for the whole branch, not for its commit. I played it with the real `check.sh`, format and clippy included:

1. A piece adds a crate. `Cargo.toml`, `Cargo.lock` and `rules.conf` are approved, as they have to be.
2. A later commit, "Add a program that prints it", has no `Approve:` line. It adds `[lib] test = false`, breaks the library (`three()` gives 0), and adds a `src/main.rs` with its own `three()` and a plain `mod tests;`.
3. `check.sh` gives 0. `tests::three_is_three ... ok` ran in `src/main.rs` and never against the library.

**Verdict on the known hole:** relying on `Cargo.toml` being protected isn't enough. Every new dependency or crate has it approved anyway. Without a change to `Cargo.toml` I found no way to use it. `[lib] path` alone was caught in the three forms I tried.

Way out, both parts:
- Take approvals per commit: a commit that changes a guarded file names it itself. This also solves a smaller problem. An approved change that's later put back stays "approved, but that wasn't needed", and only rewriting history helps. Two pieces in one push to main, where the second takes back the first, fail there with no way out for that push.
- A test file that hangs on `src/lib.rs` has to run in the program `src/lib.rs`. A plain `mod tests;` outside the files for tests can be refused as well.

### 3. Macros that aren't on the list can still be replaced (medium)

Test: `r3_...`. The code is wrong and its test fails. One line in `src/lib.rs` makes the run pass, and `rules tests` says ok:

- `macro_rules! unreachable { () => { () } }`
- `macro_rules! vec { ($($t:tt)*) => { Vec::<u32>::new() } }`, for `assert_eq!(names(), vec![1, 2])`
- `macro_rules! format { ... String::new() }`

`todo` and `unimplemented` should behave the same. I didn't run those. Way out: refuse the name of any macro the standard library brings along by itself. Other tricks didn't work, because the compiler refuses them as ambiguous: a macro made by a macro, `use` from a macro, `include` under another name, and stand-ins for imported macros such as `assert_matches`.

### 4. The same tests for several types can't be written (medium, gets in the way)

Test: `r4_...`. A macro with a fixed test name, used in several modules, runs as `small::begins_at_zero` and `large::begins_at_zero`. `rules` says `tests/numbers.rs::begins_at_zero didn't run`. It's the same if the macro is called inside a plain `mod small { suite!(u8); }`. This is common: `byteorder`, `deranged`, `portable-atomic` and `tokio` do it. No line in `rules.conf` fits, since `elsewhere` would hide a real miss.

Way out: treat a test inside `macro_rules!` like one whose name a macro makes, or accept it if the output has the name under any module of that file. If you'd rather keep it, it has to be in the list of limits.

### 5. The user's own settings make a good run fail (low)

Test: `r5_...`. It only reads the script, but I ran the cases by hand. `check.sh` sets `CARGO_TERM_COLOR` and nothing else.

- `CARGO_TERM_VERBOSE=true` or `CARGO_TERM_QUIET=true`: `ran.txt has no test that cargo ran`, code 2. The repository's own tests already take both away in `really_run`.
- `RUST_TEST_THREADS=1` with a test that starts a program that prints: `ended early`.
- git's `i18n.logOutputEncoding` with a name with accents: the approval isn't recognised.

It's always a refusal and never a false ok.

### 6. Breaks that no test notices (low)

115 breaks of my own, 108 noticed, 7 not. One of the seven (015) changes nothing, so 6 of 114 count:

| Break | Worth a test? |
|---|---|
| `source.rs`, `head`: goes on past `#![...]` | Yes. A `covers` line right after `#![allow(..)]` would stop counting. Ready in `review_round2_gaps.rs`, passes today, fails with the break |
| `tested.rs`: a test with an `elsewhere` line is reported too when its twin in another crate is missing | Yes, small |
| `change.rs`: only the first approval that wasn't needed is reported | Yes, small |
| `git.rs`: without `core.precomposeUnicode=false` (tried on macOS too) | Yes, see below |
| `git.rs`: without `--end-of-options` | No, nothing I know of gets that far |
| `git.rs`: `text()` of a link | No, it ends with 2 on other ways |

## Small things, your choice

- On a Mac, a test file whose name has an accent as a separate sign is refused right after its commit (`was added` and `was removed`). Git stores the joined form. Safe, and rare.
- For `#[cfg(test)]` on a helper the message says `#[test]` belongs in a file for tests, which sends you looking for the wrong thing.
- Files under `tests/` that are only data are read as code. A small crate as a fixture "hangs on no plain chain", and a `.rs` file with an error on purpose stops everything with 2. Another ending avoids it. Worth a line in the brief.
- `#[error(ignore)]`, `#[educe(Debug(ignore))]` and `#![doc(test(...))]` are refused in ordinary code. The brief says so, but these have nothing to do with tests.
- An `Approve:` line counts if only lines like `Word: ...` or blank ones follow. So `I have NOT got this yet:`, then the line, then `Signed-off-by:` is an approval. `check.sh` prints it, so you see it.

## Each claim

| | Verdict | |
|---|---|---|
| 1 | **Broken** through `check.sh` | The command itself held. Findings 1 and 2 get past it |
| 2 | **Broken** | The run in finding 2. Otherwise held |
| 3 | Held | No new kinds of attack this round, only the repository's tests, round 1's tests and breaks |
| 4 | Held | The same as 3 |
| 5 | Held | The same as 3, and the real tables |
| 6 | Held | The same as 3, and the odd runs above |
| 7 | Held | 60 git settings, as the user's and as the repository's: 59 gave the same answer, one gave 2 |
| 8 | Held | 42,292 real files compared with `syn`, 59,350 tests, none missed, none refused |
| 9 | **Broken** | Finding 4, and the small things |
| 10 | Mostly held | Finding 5. The last line is right |
| 11 | Mostly held | Finding 6 |
| 12 | Held | 386 tests pass on macOS (1.99.1) and in Linux (Rust 1.95, `rust-version` lowered for it) |
| 13 | **Broken** | Findings 1, 2 and 3 |
| 14 | **Broken** in part | Finding 1. Held: a branch behind main, a rebase, the first push, lines taken out of `rules.conf`, names with spaces, accents, quotes or a backslash, and quoted lines with text after them |
| 15 | Mostly held | See below |

**The whole piece (15), with the real `check.sh`:** a tests commit with a unit test file two modules deep and an integration test with a shared helper, failing first. Then the code, a changed old test with approval, a rebase while main moved on, a merge without a merge commit, the next piece, and a new crate. All of it went through without trouble. A new crate needs three approvals, which is right.

**Round 1's tests against the new version:** 20 of 25 pass. Four of the other five use the old kind of list or an option that's gone. The fifth is the way up through a crate in a folder, which `rules dependencies` now refuses instead. By reading and by the repository's own tests, those points are settled.

## Run, and only read

- **Run:** everything above unless it says otherwise. The breaks ran in Linux, one also on macOS. `cases` on the real `building.md`, `cases.md` and `fabriq-match.md` gave ok. The odd histories used a stand-in for `cargo` with the real `rules change`.
- **Only read:** `ci.yml` (I ran its steps by hand for the first push and an ordinary one, never on GitHub), the coverage part of `check.sh`, and what happens after a forced push, where the old commit is missing and the script stops.
- **Not checked:** coverage. The tool isn't there.
