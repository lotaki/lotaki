# Extra round on the briefs 0.11, 1.1 and 1.2

**None of the three briefs is clean, so piece 1.1 shouldn't start.** I found 10 real problems: 3 serious, 4 medium, 3 low. By your rule they go to the owner. All fixes below are proposals nobody has reviewed. I tried only the ones for 3 and 5.

| Brief | Verdict | Serious | Medium | Low |
|---|---|---|---|---|
| 0.11 | Not clean | 0 | 1 (no. 7) | 1 (no. 8) |
| 1.1 | Not clean | 3 (no. 1 to 3) | 3 (no. 4 to 6) | 0 |
| 1.2 | Not clean | 0 | 0 | 2 (no. 9, 10) |

Everything ran on Rust 1.101.0 with `cargo-llvm-cov` 0.9.4. I built 1.1 from the new text, with your frozen `check.sh` and the unfinished `rules`.

## Serious: holes in the checks
Each of these ended a whole `check.sh` with "everything holds".

**1. A branch inside a macro of our own isn't in the coverage number (remainder of B, 1.1).**
```rust
macro_rules! pick { ($x:expr) => { if $x > 1 { println!("never"); 7 } else { 5 } }; }
pub fn added(x: u8) -> u8 { pick!(x) }
```
- Tested only with 1, this gives 100% of lines, functions and regions. A similar function without the macro gets 57% of regions and is refused.
- `need!(x)` with a `return Err(...)` that no test reaches also gives 100%.
- `cargo mutants` doesn't help: it found 2 changes, both caught, and none inside the macro.
- This is ordinary code for reading records, so it can happen without bad intent.
- **Fix:** refuse `macro_rules!` in `src` of `lotaki-store` and `lotaki-core`, or refuse branches in a macro's body.

**2. `#[automatically_derived]` on a hand-written trait `impl` hides it from coverage (remainder of B, 1.1).**
- An untested `impl Drop` with a `println!` under it gives 100%. An untested `impl Display` does too, and without the attribute it's refused.
- The compiler refuses the attribute on functions and on an `impl` without a trait, so only trait code is affected. Clippy still looks inside.
- **Fix:** refuse that word in `crates/*/src`.

**3. `core::panic!` inside a macro passes the strict run (remainder of C, 1.1).**
- `core::panic` and `std::panic` are two macros, and the brief lists only the second. The frozen `clippy.toml` of `xraph-lang` already has both.
- Together with no. 1, a function that ends the program passed the whole check.
- **Fix, tried in the strict run:** add `core::panic` to the brief's list. It's refused then.

## Medium: these stop a piece or mix up people's work

**4. "A copy of the one in `xraph-lang`" brings along a strict run that blocks 1.2 (1.1, not covered by B to D).**
- That script already has a second clippy run over **all** crates: `--workspace --lib --bins ... -F clippy::disallowed_macros`. The brief says "a second clippy run for the library code" and doesn't say that it takes the place of this one.
- If it's kept, 1.1 passes because `lotaki-test/src` is empty. In 1.2 the checks there need `assert!`, and it's refused: I ran that clippy line on one such function and got "use of a disallowed macro `std::assert`". The builder of 1.2 may not change `check.sh`.
- **Fix:** say that it replaces that run.

**5. A branch in the live folder catches everybody's commits (new text, 1.1).**
- The brief says "This piece starts a branch there". A folder has only one branch checked out, so while it's `piece-1.1`, other people's commits land on it and not on `main`.
- **Run in a copy:** a commit on `studio` went onto `piece-1.1`. With `outside`, every check after that is red by the brief's own rule.
- The rebase before merging fails there too: "cannot rebase: You have unstaged changes". The real `studio` has uncommitted changes right now.
- **Fix, tried:** build the piece in a linked `git worktree`. The whole `check.sh` passed in one, with `LOTAKI_RULES` set. I used a detached one, because the branch was checked out elsewhere.

**6. The fixed base is wrong after the rebase, and `main` isn't there in a fresh clone (new text, 1.1).**
- 1.1 says of the `docs` commit "that commit is its `RULES_BASE`". `building.md` wants the branch rebased onto `main` before it goes in.
- **Run:** somebody commits in `studio` on `main`, then the piece is rebased. With the old base, `change` goes through their commit as well and refuses it: "studio/.gitignore changed without an approval". With `main` as the base it's fine. With `outside`, any commit of theirs would be refused.
- `AGENTS.md` says `RULES_BASE=main` in a fresh clone. If the piece's branch is checked out where you clone from, there's no local `main`: "fatal: Needed a single revision".
- **Fix:** always `main`, and `origin/main` in a clone.

**7. Committed files in an `outside` folder are still checked (new text, 0.11).**
- The table leaves out only "uncommitted files inside it" for `tests` and `cases`. Once the owners of `bench` commit a Rust benchmark with a test, the engine's check turns red.
- **Run with today's `rules`:** "bench/rig/src/lib.rs:2: `#[test]` belongs in a file for tests". The new text would still refuse it. Nothing breaks today, since no `.rs` file is committed there.
- **Fix:** leave these folders out of `tests` and `cases` whole.

## Low

**8. "What begins with `target_`" lets `target_feature` through (new text, 0.11 rule 5, repeated in 1.1).** That's a compiler setting and not a system.
- **Run:** code under `#[cfg(target_feature = "i8mm")]` isn't measured on this Mac, and the number is 100%. With `-C target-cpu=native` on the same Mac it's built, and the test fails.
- Today's `rules` refuses it, because it allows only four names. **Fix:** list the names in the brief.

**9. `Expect::Absent` on a value of kind `Absent` can be read two ways (new text, 1.2).** Promise 5 says "requires nothing there". "Whatever its kind" now stands only behind `At`, while the old text covered both. A builder could accept it, and a test writer could expect `Replaced`. **Fix:** "a value of kind `Absent` is there too".

**10. Nobody is named who keeps `Any` away from `Row` and `Unique` (new text, 1.2).** The comment says what it's used for, but not that the store accepts it on every table and that the caller is responsible. In my model `Any` on `Row` overwrites whatever is there. A later piece could lose an update that way, and no check would notice.

## Only wording
- 0.11, known limits: "Code can ask `cfg!(debug_assertions)`". Rule 5 refuses that now.
- 0.11 allows `all` and `cfg_attr`. Today's `rules` refuses `#[cfg(all(unix, target_pointer_width = "64"))]` and `#[cfg_attr(unix, inline)]`. One of the two has to change, or ordinary code is refused.

## Claims
1. **Disproved** (1, 2, 8). Held: `write_tests.rs`, `src/examples`, `not(clippy)`, `panic = "abort"`, `not(debug_assertions)`, `not(coverage)`.
2. **Disproved by `core::panic!` only.** Every other method and macro of your lists was refused inside a macro. Test code may use them: the first run refused only the style of one `if` in my test file.
3. **Held for 1.1 itself, apart from the choice in no. 4.** A clean clone passes at 100%, without approvals exactly the 11 files are named, and all eleven items fail and name the right thing.
4. **Partly held.**
   - **Run with today's `rules`:** a path dependency into `bench` is refused, and so is a crate there that becomes a member.
   - **Run:** a `[lib] path` into `studio` is stopped only by the approval of `Cargo.toml`.
   - **Only read:** renames, `bench` inside a crate (the text says top-level), and one protected line for each folder. I found no hole in those.
5. **Held, run.** `rules` stops with code 2 at an `outside` line, and without the four lines the check passes in a fresh clone.
6. **Partly held.** The `docs` commit works beside other people's changes and adds only `docs` and `AGENTS.md`. The rest fails as in 5 and 6.
7. **Held except for 9 and 10.** The listing compiles. All 486 pairs of changes to one key gave the same result in three stores. 3,000 random runs were the same in two stores, and 800 recoveries had no error. `Any` on a delete of something that isn't there is fine and changes nothing. All 22 checks fit, and each broken store is noticed by its own check. Files of 1 byte still fail my check for promise 21, because that check doesn't yet allow what promise 20 now does for skips.
8. **Disproved** by 4 and 6. Otherwise I found no contradiction, but I only read `building.md` (up to "Working in parallel"), `crates.md` and `AGENTS.md`.

## What I didn't do
- `outside` itself couldn't be run, because `rules` doesn't have it yet.
- I didn't write `check_sh.rs`, and didn't run the listing of 1.2 under the lints again.
- `cargo mutants` ran only on the macro example this time, not on the whole workspace.
- My checks have no broken store of their own for `Any`.
- No nightly Rust, no downloads.

## What I touched
Only `/private/tmp/claude-501/s/611062688535/scratchpad/refuter-briefs-4x`, with commits and worktrees in throwaway repositories there. From the two real folders I read and copied files and changed nothing. Nothing of mine is still running. The scripts are `items.sh`, `lint/run.sh`, `cov/run.sh`, `cov/run2.sh` and the crate `m` (`pairs`, `checks`, `same`, `recover`).
