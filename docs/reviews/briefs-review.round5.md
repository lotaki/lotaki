# Review of `briefs-r6`: round 5 for brief 1.1, round 4 for brief 1.2

**Result: three real findings.** Two are ways for library code to get past the checks of brief 1.1, one is in the rule about marks in `format.md`. I found nothing new in brief 1.2. This was the last round for 1.1 and it still found something real, so by the owner's rule what's left goes to the owner. My fixes for A and C were tried on their own as described below, and the one for B not at all. Nobody has reviewed any of them.

Everything here ran on Rust 1.101.0 (4fe83d837), `cargo-llvm-cov` 0.9.4.

## Findings, most serious first

### A. A second restore opens a tenant with its entries missing (wrong code, in 7.9)
`format.md`, line 212: the lines are left alone "up to record 29". Line 214: "If it is [in the log], every tree already holds all the entries". Both are wrong if the log being repeated already holds the record 29 of an **earlier** finished restore of the same tenant.

- **How it happens:** a tenant is restored and carries on. Later it's restored again, from a base older than that first restore. The marks are set, the log is repeated, and the old record 29 takes them away.
- **Run:** `python3 -I /private/tmp/claude-501/s/611062688535/scratchpad/refuter-briefs-3x/mark/twice.py`, which uses your own `opening()`:
  - log `old, clear, first, second, done`: the tenant is **open and all three trees are empty**
  - the same with an ordinary change behind it: open, only that change is there
  - with another sealed line behind it: the lane refuses to open, because a key is gone
- **What follows:** in the first two cases nothing reports it. Index reads miss rows, and with `unique` empty I'd expect duplicates to be accepted (I didn't model that part).
- **`restore_model.py` can't notice**, because its log always starts with two old lines and no earlier chain.
- **Fix I tried:** a record 29 only counts if its LSN is above the end of the log that this restore repeated. With that the model holds from such a start (4,074 openings), and `no flush` and `own mark` are still noticed. The mark has to carry that LSN, so "carries LSN 0 and is empty" changes. The model needs this start as well.
- **Only read:** I found nothing in the documents that rules out an earlier record 29 in a repeated log.

### B. Code still hides from coverage or from clippy (wrong code can pass, claim 3)
Each of these ran through a whole `check.sh` in a clone and ended in "everything holds":

1. **A file called `write_tests.rs` in `src`.** `cargo-llvm-cov` also leaves out files named `tests.rs`, `*_tests.rs` and `*-tests.rs`. `rules.conf` only guards `tests.rs`. An uncalled function in `crates/lotaki-store/src/write_tests.rs` gives 100%.
2. **`#[cfg(not(clippy))]`.** `clippy` is a name the compiler knows, so `unexpected_cfgs` is silent. With a harmless twin under `#[cfg(clippy)]`, the real function had an `unwrap` and passed everything.
3. **`#[cfg(panic = "abort")]`.** An uncalled function under it is never built by any step.

**Fix:** refuse files matching `*_tests.rs` and `*-tests.rs` in `crates/*/src`. For `cfg`, allow a short list in place of banning single words: `test` above `mod tests;`, and target systems, which `building.md` already has a rule for. That also covers the next name somebody finds.

### C. The strict clippy run doesn't see `unwrap`, `expect` or `panic!` inside a macro of the crate (wrong code can pass, claim 3)
```rust
macro_rules! first { ($x:expr) => { $x.unwrap() }; }
```
Used in `lotaki-store`, this passed the whole `check.sh`. In the strict run alone, `expect`, `panic!`, `unreachable!`, `todo!` and a whole function made by a macro pass too. Small macros for keys and records are ordinary code, so this can happen without bad intent. Refused inside a macro: indexing, `+`, `exit`, `Command::new`, `TcpStream`, `assert!`, `unsafe`.

`std::alloc::handle_alloc_error` also passes, macro or not. It ends the program.

**Fix, tried:** the `disallowed-*` lists do see through macros. Add:
- **methods:** `std::option::Option::unwrap`, `std::option::Option::expect`, `std::result::Result::unwrap`, `::expect`, `::unwrap_err`, `::expect_err`, `std::panic::panic_any`, `std::alloc::handle_alloc_error`
- **macros:** `std::panic`, `std::unreachable`, `std::todo`, `std::unimplemented`

With these, `unwrap` on both types, `expect`, `panic!`, `unreachable!`, `todo!` and `handle_alloc_error` were refused, and a small piece of good code still passed the strict run. I didn't try `unwrap_err`, `expect_err`, `panic_any` or `unimplemented!` inside a macro with the longer lists. The first run already has `-A` for both lists, so tests shouldn't be affected. I didn't run a whole `check.sh` with the longer lists.

### D. Wording only
- `0.11.md`, line 71, still says "complete for Rust 1.99".
- The listing of `Lsn` in 1.1 lacks `#[must_use]` on `next`, and `tests/lsn.rs` needs a `//!` line. Clippy names both, so an agent isn't stopped.

## Claims
1. **All 12 closed: not quite.** 2 is open again through A, 3 through B, 4 through C. For 1, 5, 6, 7, 8, 9, 10, 11 and 12 I read the new text and found no contradiction.
2. **The rule about marks: right for a first restore, wrong for a second (A).** You were right that my earlier "past the last line that was left alone" isn't enough: the model notices it. It also notices flushing one entry too few, and leaving `past` out of the flush. It doesn't notice leaving out record 22, because its entries are sets. I see no harm from that, but the model doesn't prove that step.
3. **Disproved** by B and C. The additions from last round do work: `assert_matches!`, `resume_unwind`, `exit` as a pointer or in `main`, and `Command::new` are all refused, also through `core::`.
4. **1.1 can be built from the brief.** I did it, with the two small additions under D. For 1.2 I only read the new text this round.

## "Done when" for 1.1, run with the real tools
I wrote `check.sh` from the brief, on top of the copy of `xraph-lang` I took this round.
- **Clean clone with `RULES_BASE`:** everything holds at 100%.
- **Without the `Approve:` lines:** exactly the 11 files are named.
- **All eleven items fail and name the right thing**, with every part of 7, 8 and 9 by itself. A missing `cargo-llvm-cov` can only be simulated by changing `CARGO_HOME` as well as `PATH`, since cargo also looks in its own `bin`. My first try passed for that reason.
- **`cargo mutants --test-workspace=true`:** 6 changes, 4 caught, 2 that don't compile, none missed.

**Not done:** `check_sh.rs` for Lotaki. I didn't write it.

## Runs repeated because of the change of Rust
- **Same result as before:** the ways around the strict flags with last round's lists, hiding from coverage, branches forced by lints, and the 1.2 model's `checks`, `real` and `lying`.
- **Partly repeated:** thrown away `Result`. I saw `let _ =` and `.ok()` refused and `_ =` pass, and didn't read the remaining forms again.
- **Not finished on 1.101.0:** `recover 6000` hit its time limit. Its first line (0 wrong with a fixed first byte) came out the same. The other two forms stand on 1.99.1 only.
- **Not repeated:** `same`.

## One thing to check in `xraph-lang`
In my copy, 13 of the 15 tests in `tools/rules/tests/check_sh.rs` fail. The ones I looked at stop at the new lints step with "cargo names no crate", probably because the false `cargo` doesn't answer `cargo metadata`. The real `check.sh` was changed at 20:31, after my copy, so this may only be work in progress. The other tests of `rules` pass on 1.101.0 (123).

## What I touched
Only my own folder, `/private/tmp/claude-501/s/611062688535/scratchpad/refuter-briefs-3x`, with commits in throwaway repositories there. The scripts are `w6/items.sh`, `w6/items4.sh`, `lint/run6.sh`, `lint/run7.sh`, `lint2/run8.sh`, `lint2/run10.sh` and `mark/twice.py`. I read and copied from `/Users/xraph/Work/xraph/xraph-lang` and changed nothing there. No downloads, nobody else's processes stopped, and nothing of mine is still running.
