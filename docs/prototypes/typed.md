# Typed queries in Rust: results

Prototype for piece 0.2, run on 29 and 30 December 2026. **Nobody has reviewed this work yet.**

Everything under "Verdicts", "Build times", "Error messages", "Examples from dx.md", "Hidden and erased" and "`dql!`" was run on this machine. The section "Only read, or not tested" lists what wasn't.

Setup: rustc and cargo 1.99.1 stable, macOS on ARM, 18 cores, builds limited to 5 jobs. No database behind it: queries build a plan and reads return made-up rows. The machine was busy the whole time with other people's work, so the load average is beside every timing.

## Verdicts

| Mark | Verdict | What was measured |
|---|---|---|
| T1 | Pass. After changing one query the median is 0.3 to 0.4 s in closures and 0.6 to 0.7 s in `dql!` text, and the slowest single run was 1.0 s. Adding a column to a table takes 2.2 s. From nothing it's 1.8 s and 2.6 s, and the slowest run in any comparison took 15.2 s, under a load of up to 97 | Limits: 3 s and 20 s |
| T2 | Pass. Closures and plain names take the same time | Median ratio 1.02 from nothing, 0.92 and 1.05 after a change (CPU 0.99, 1.01 and 1.06). All within the spread. Limit: 2 |
| T3 | Pass for the 19 mistakes made inside a query, in both styles. Fail for 6 of the 22 others, all of them in write blocks | 41 mistakes, 60 programs. Every one of the 60 corrected versions compiles |
| T4 | Pass. All 6 Rust blocks and all 6 inline snippets compile word for word | They need definitions the page leaves out, listed below |
| T5 | Pass, with a wrapper type `Guarded<T>` | Ordinary fields stay `p.name`. Forgetting the wrapper is a compile error |
| T6 | Pass, 15 of 15 at the right line and column | On stable Rust the underline under a quoted string covers all of it, so the exact place is in the message |

## Recommendation

**Use closures, and offer only closures for the steps of a query. Keep generating the constants (`Asset::STATUS`) but drop the second set of method names (`only`, `sort_by`, `with_link` and so on).**

- Checking takes the same time in both styles, within the noise, so build time while you work gives no reason to pick one.
- Both give a good first error for the same 19 of 19 mistakes.
- Every example in dx.md already uses closures and compiles as written.
- Two styles need two names for each step, because one method can't take both. That's twice the API to document, for no measured gain.
- A condition built elsewhere from the constants still fits: `.filter(|_| running)`. That's tested. Generating the constants as well costs nothing I could measure.

Against closures: a full build uses a little more CPU than with plain names, in every round. That's 0.3 s of 5.9 in debug and 0.9 s of 15.5 in release. The time on the clock shows no difference.

Which one reads better is my opinion and not a measurement. If people prefer plain names, nothing here stands in the way.

Keep `dql!` for queries that are really text. It takes about 1.5 times as long to check as the builder from nothing, and 1.6 to 1.7 times after a change, still far under the limits.

## What was built

- `crates/plan`: the plan, its printed form (DQL), the DQL parser and checker, the schema file.
- `crates/macros`: `#[derive(Table)]`, `#[derive(Choice)]`, `dql!`.
- `crates/lotaki`: the API. `crates_before` is the same library before the error messages were shortened, kept for the before-and-after timing.
- `app`: the schema from dx.md with more columns, and 13 tests.
- `gen`: the generator for the 50-table program and the timing script. `mistakes`, `doc_examples`, `dql_errors`, `experiments`, `ra`: one script each.

Closure style, plain style and text, side by side:

```rust
acme.from::<Asset>().filter(|a| a.status.eq(Active)).with(|a| a.site()).sort(|a| a.name.asc())
acme.from::<Asset>().only(Asset::STATUS.eq(Active)).with_link(Asset::SITE).sort_by(Asset::NAME.asc())
acme.ask(dql!("source asset | where status == \"active\" | with site | sort name"))
```

dx.md leaves these forms open, and this is what I chose:

| Need | Form |
|---|---|
| Sort | `.sort(\|a\| a.name.asc())`. A second `.sort` breaks ties |
| Related rows | `.with(\|a\| a.site())` or `.with(\|a\| a.site)`. Rows arrive as tuples: `for (asset, site) in rows`. Up to four |
| The other direction | `.with_many(Note::ASSET)`, giving `(asset, Vec<note>)` |
| Closest in meaning | `.near(\|a\| a.embedding, "pumps that leak")`, or an array of the right length |
| Score | `.sort(\|_\| score().desc())` |
| Choosing columns | `.pick(\|a\| (a.name, a.status))`, giving tuples |
| Grouping and totals | `.group(\|a\| a.status).totals(\|a\| (count(), a.price.sum()))` |
| Hidden and erased | `#[personal]` or `#[can_hide]` on a field of type `Guarded<T>` |
| Counters | `Counter`, with `.add(1)` and `.read()`. Only `.read()` is recorded as a read |
| The table of people | `#[table(people)]` |

The three styles build the same plan: all 300 queries of the big program print byte for byte the same plans in each (`gen/closures.plans`, `names.plans`, `dql_text.plans`). `python3 mutants.py` breaks the library in 8 ways, and the tests notice all 8 (`mutants.txt`).

One `.filter` can't take both a closure and a plain condition: the compiler then can't work out the closure's parameter (E0282, `experiments/one_filter_for_both.rs`). So offering both styles means two method names for each step.

## Build times

The program has 50 tables of 12 columns and 300 queries in 30 files, with links between the tables that form a circle. Dependencies, Lotaki included, were built beforehand, and the script fails if anything but the user's crate compiles. Variants alternate within a round and the order flips every other round. "CPU" adds up all threads and moves less with the load than the time does.

### T1 and T2: `cargo check` of the user's crate from nothing

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 1.84 (1.04 to 2.00) | 1.63 (1.01 to 1.86) | 29 (26 to 43) | 7 |
| names | 1.65 (1.46 to 4.89) | 1.54 (1.30 to 1.88) | 31 (25 to 43) | 7 |
| dql_text | 2.59 (2.00 to 4.13) | 2.40 (1.79 to 2.75) | 33 (27 to 41) | 7 |
| closures_twin | 1.74 (1.46 to 1.94) | 1.55 (1.10 to 1.80) | 34 (27 to 46) | 7 |
| closures600 | 2.82 (1.84 to 4.11) | 2.68 (1.68 to 2.99) | 34 (28 to 46) | 7 |

Two of these are controls. `closures_twin` is the same program again, so its distance from `closures` is noise. `closures600` has twice the queries, and has to come out slower.

### T1 and T2: `cargo check` after changing one query

A number in one query changes:

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 0.41 (0.34 to 0.75) | 0.32 (0.31 to 0.33) | 41 (39 to 44) | 7 |
| names | 0.40 (0.33 to 0.62) | 0.32 (0.31 to 0.33) | 41 (39 to 44) | 7 |
| dql_text | 0.67 (0.54 to 1.00) | 0.55 (0.51 to 0.57) | 41 (39 to 44) | 7 |
| closures_twin | 0.38 (0.32 to 0.69) | 0.32 (0.31 to 0.34) | 41 (39 to 44) | 7 |
| closures600 | 0.45 (0.38 to 0.52) | 0.39 (0.36 to 0.42) | 41 (39 to 42) | 7 |

A filter is added to one query, or removed:

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 0.34 (0.32 to 0.85) | 0.30 (0.29 to 0.35) | 103 (97 to 105) | 7 |
| names | 0.32 (0.30 to 0.56) | 0.29 (0.28 to 0.32) | 103 (97 to 105) | 7 |
| dql_text | 0.57 (0.52 to 0.94) | 0.51 (0.49 to 0.54) | 103 (97 to 105) | 7 |

A column is added to one table, or removed:

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 2.24 (2.04 to 2.45) | 1.18 (1.04 to 1.22) | 38 (35 to 40) | 5 |
| names | 2.20 (1.87 to 2.44) | 1.12 (0.95 to 1.20) | 38 (35 to 40) | 5 |

### What the derive costs, and how it grows

`structs` has the same structs without the derive and without queries. `derive` has the derive and no queries.

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| structs10 | 0.23 (0.19 to 0.27) | 0.11 (0.11 to 0.11) | 39 (35 to 40) | 5 |
| derive10 | 0.36 (0.32 to 0.39) | 0.19 (0.19 to 0.20) | 39 (35 to 40) | 5 |
| structs50 | 0.36 (0.35 to 0.54) | 0.19 (0.19 to 0.19) | 39 (35 to 40) | 5 |
| derive50 | 1.20 (1.08 to 2.36) | 0.64 (0.62 to 0.69) | 39 (34 to 40) | 5 |
| structs200 | 1.10 (0.93 to 1.19) | 0.52 (0.49 to 0.54) | 41 (34 to 42) | 5 |
| derive200 | 4.17 (3.82 to 4.82) | 2.20 (2.18 to 2.44) | 41 (33 to 42) | 5 |

The derive adds a median of 0.09, 0.45 and 1.69 s of CPU for 10, 50 and 200 tables, so about 9 ms for each table of 12 columns, growing in a straight line. In the 50-table program that's a bit over a quarter of the whole check (0.45 of 1.6 s of CPU, from two different tables here, so roughly). Hardly any of it is the macro itself, as the next table shows. The rest is rustc working through the code the macro writes. Whether less generated code would help is not measured, except that leaving out one style's half made no difference (below).

Time inside macros, reported by rustc itself with `-Ztime-passes`:

| Variant | In macros, s: median (min to max) | Whole compile, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| structs50 | 0.01 (0.01 to 0.04) | 0.13 (0.12 to 0.20) | 66 (56 to 67) | 5 |
| derive50 | 0.05 (0.05 to 0.09) | 0.58 (0.49 to 0.98) | 63 (56 to 67) | 5 |
| derive200 | 0.20 (0.19 to 0.23) | 2.27 (2.08 to 5.90) | 63 (56 to 67) | 5 |
| closures | 0.07 (0.06 to 0.07) | 1.78 (1.68 to 2.80) | 63 (56 to 71) | 5 |
| dql_text | 0.13 (0.12 to 0.19) | 2.83 (2.45 to 3.76) | 62 (54 to 72) | 5 |

### Does the timing notice a difference?

Here the derive sleeps 20 ms for each of the 50 tables, so 1.0 s has to show up. Round by round the difference was +1.32 s (+1.09 to +2.05).

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 1.75 (1.65 to 1.80) | 1.68 (1.60 to 1.72) | 51 (47 to 54) | 5 |
| closures+20ms | 2.97 (2.84 to 3.83) | 1.70 (1.65 to 1.86) | 49 (46 to 53) | 5 |

### Before and after

Each of these compares two versions that build the same plans.

**Shorter error messages.** I rewrote the traits behind the comparisons so that errors take 7 lines and not 14. Paired difference in CPU, after minus before: closures +0.04 s (-0.08 to +0.58), plain names +0.04 s (-0.16 to +0.23).

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 3.26 (1.74 to 15.16) | 1.87 (1.65 to 2.57) | 67 (44 to 97) | 7 |
| closures, before | 2.74 (1.72 to 7.01) | 1.75 (1.64 to 2.40) | 72 (42 to 97) | 7 |
| names | 1.97 (1.79 to 3.37) | 1.73 (1.60 to 2.12) | 72 (40 to 91) | 7 |
| names, before | 2.34 (1.72 to 3.88) | 1.75 (1.54 to 1.90) | 75 (40 to 91) | 7 |

**Generating both styles.** The derive writes the closure struct and the constants. This leaves out the half a program doesn't use.

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 1.64 (1.63 to 8.59) | 1.61 (1.58 to 1.93) | 61 (25 to 64) | 5 |
| closures, no names | 1.63 (1.61 to 7.74) | 1.58 (1.56 to 1.76) | 61 (45 to 64) | 5 |
| names | 1.67 (1.59 to 9.21) | 1.62 (1.54 to 1.79) | 64 (63 to 64) | 5 |
| names, no closures | 1.61 (1.50 to 7.09) | 1.53 (1.46 to 1.75) | 64 (64 to 71) | 5 |

**Reading the schema file once per compile, not once per `dql!`.**

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| dql_text | 2.94 (2.20 to 3.40) | 2.56 (2.16 to 2.62) | 43 (40 to 46) | 5 |
| dql_text, no cache | 2.63 (2.50 to 2.84) | 2.56 (2.40 to 2.63) | 43 (40 to 45) | 5 |

**Compiling the macros with optimizations.** This moves time into the first build of the dependencies, which I didn't measure.

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 3.23 (3.14 to 5.67) | 1.67 (1.61 to 1.72) | 22 (20 to 73) | 5 |
| closures, fast macros | 3.24 (3.21 to 3.59) | 1.62 (1.52 to 1.77) | 21 (19 to 75) | 5 |
| dql_text | 4.51 (4.18 to 5.55) | 2.37 (2.09 to 2.58) | 21 (20 to 75) | 5 |
| dql_text, fast macros | 4.39 (2.50 to 4.47) | 2.40 (2.22 to 2.43) | 21 (18 to 72) | 5 |
| derive200 | 4.09 (3.67 to 4.56) | 1.97 (1.95 to 2.10) | 21 (19 to 72) | 5 |
| derive200, fast macros | 3.92 (2.87 to 4.40) | 1.85 (1.79 to 2.05) | 21 (20 to 74) | 5 |

**50 write blocks added to the closure program.** This is what they cost, not a comparison of two designs.

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 3.01 (2.81 to 3.32) | 1.58 (1.33 to 1.71) | 20 (19 to 21) | 5 |
| closures_writes | 3.52 (3.25 to 3.98) | 1.75 (1.53 to 2.12) | 20 (18 to 21) | 5 |

What this says:

- The shorter messages, generating both styles, the schema cache and optimized macros all make **no difference** larger than the spread. The first two stay for other reasons: better errors, and the constants. The schema cache should go, since it's extra code for nothing at 300 `dql!` calls. Optimizing the macros isn't worth it for the closure and `dql!` programs. With 200 tables it saved 0.05 to 0.24 s of CPU in every round, and the clock didn't show it clearly.
- 50 write blocks cost a little in every round: 0.08 to 0.45 s of CPU, median 0.36.
- Times on the clock went up and down by a factor of two between tables, with the load and for reasons I can't see. Compare rows within a table, never between tables.

### Full builds

Debug, from nothing:

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 6.27 (4.88 to 8.83) | 5.92 (5.79 to 6.84) | 43 (17 to 71) | 5 |
| names | 5.74 (5.20 to 7.48) | 5.72 (5.53 to 6.27) | 51 (17 to 69) | 5 |
| dql_text | 8.36 (8.10 to 10.71) | 7.98 (7.79 to 9.01) | 53 (17 to 69) | 5 |

Debug, after changing one query:

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 1.22 (1.06 to 1.38) | 1.38 (1.24 to 1.41) | 65 (59 to 68) | 5 |
| names | 1.31 (1.09 to 1.41) | 1.35 (1.25 to 1.37) | 65 (59 to 66) | 5 |
| dql_text | 2.23 (1.91 to 2.32) | 1.97 (1.92 to 1.98) | 62 (57 to 66) | 5 |

Release, from nothing:

| Variant | Time, s: median (min to max) | CPU, s: median (min to max) | Load: median (min to max) | Rounds |
|---|---|---|---|---|
| closures | 15.01 (9.11 to 22.88) | 15.51 (14.54 to 16.77) | 43 (42 to 57) | 5 |
| names | 14.53 (9.90 to 15.24) | 14.18 (13.85 to 15.18) | 46 (44 to 53) | 5 |
| dql_text | 15.15 (12.34 to 16.58) | 20.97 (19.79 to 21.31) | 50 (43 to 52) | 5 |

### Completion in the editor

rust-analyzer 0.3.3170, the copy that ships with the VS Code extension (the rustup component isn't installed). `python3 ra/run.py`, output in `ra/output.txt`, load 50. This ran once, so there's no spread between runs. It was ready 28.5 s after starting on the whole generated workspace, building dependencies included.

| Typed | First answer | What it offers |
|---|---|---|
| `.filter(\|a\| a.` | 321 ms (the first request to the file) | All columns, after one stray `to_owned()` |
| `.with(\|a\| a.` | 14 ms | Columns, then links |
| `.filter(\|a\| a.status.` | 13 ms | `eq`, `ne`, `lt` and so on, at the top |
| `.only(Table004::` | 16 ms | All constants, each with its value: `ID = Column { name: "id", _p: PhantomData }` |
| `.only(Table004::STATUS.` | 8 ms | `eq`, `ne`, `lt` and so on, at the top |

Asking again took 2 to 8 ms (median of six), but the text hadn't changed, so those are probably answers it had kept. Both styles complete. This isn't a speed comparison: the closure file was the first one opened.

### Earlier runs

`gen/log1.txt` and `gen/log2_done.txt` are earlier runs with older versions of the library. Their medians for `closures` and `names` were 1.81 and 2.04 s, then 1.84 and 1.82 s, for a check from nothing. They agree with the tables above on every verdict.

## Error messages (T3)

`python3 mistakes/run.py` writes 60 wrong programs and 60 corrected ones and judges the first error. Lines are counted up to the first empty line. Full outputs are in `mistakes/output/`, the first attempt's in `mistakes/output_before/`, and the whole table in `mistakes/summary.txt`.

| | First attempt | Now, 1.99.1 | Now, 1.100.0 |
|---|---|---|---|
| Closures | 9 of 19 | 19 of 19 | 19 of 19 |
| Plain names | 7 of 19 | 19 of 19 | 19 of 19 |
| Same in both styles | 9 of 22 | 16 of 22 | 16 of 22 |

The first attempt was judged by a slightly stricter script, so part of that jump is the script.

An intermediate version is worth knowing about. It passed 19 of 19 on 1.99.1 with several errors at exactly 14 lines, and only 12 and 10 of 19 on 1.100.0, because the newer compiler quotes one or two lines more. The version here doesn't depend on that: most of those errors are now 7 lines. The trick is to name the wrong type in what the method returns and not in a bound on the method, so that rustc has no library line to quote. Lotaki needs these outputs as tests, run against new compilers.

Typical errors now:

```
error[E0277]: a column holding `lotaki::Id<app::Site>` can't be compared with `lotaki::Id<app::Asset>`
 --> mistakes/examples/m05_unrelated_ids_closures.rs:7:55
  |
7 |     let rows = acme.from::<Asset>().filter(|a| a.site.eq(id)).all().await?;
  |                                                       ^^ expected `lotaki::Id<app::Site>`, found `lotaki::Id<app::Asset>`
  |
  = help: the trait `ComparesWith<app::Asset, lotaki::Id<app::Site>>` is not implemented for `lotaki::Id<app::Asset>`

error[E0609]: no field `statsu` on type `app::AssetColumns`
 --> mistakes/examples/m01_wrong_column_closures.rs:7:50
  |
7 |     let rows = acme.from::<Asset>().filter(|a| a.statsu.eq(Active)).all().await?;
  |                                                  ^^^^^^ unknown field
  |
help: a field with a similar name exists
  |
7 -     let rows = acme.from::<Asset>().filter(|a| a.statsu.eq(Active)).all().await?;
7 +     let rows = acme.from::<Asset>().filter(|a| a.status.eq(Active)).all().await?;
  |

error[E0277]: say who's asking before you read or write
  --> mistakes/examples/m16_nobody_asking_closures.rs:7:34
   |
 7 |     let rows = db.tenant("acme").from::<Asset>().filter(|a| a.status.eq(Active)).all().await?;
   |                                  ^^^^ nobody is asking yet
   |
   = help: the trait `SaysWho` is not implemented for `NobodyYet`
   = note: add `.as_person(id)` after `.tenant(...)`, or `.full_access()` for code that acts for nobody
note: required by a bound in `lotaki::Tenant::<W>::from`
  --> crates/lotaki/src/access.rs:38:55
   |
38 |     pub fn from<T: Table>(&self) -> Query<T> where W: SaysWho { start() }
   |                                                       ^^^^^^^ required by this bound in `Tenant::<W>::from`

error[E0599]: no method named `len` found for enum `lotaki::Guarded<V>` in the current scope
    --> mistakes/examples/m20_hidden_used_directly_both.rs:7:23
     |
   7 |     let n = ann.email.len();
     |                       ^^^ method not found in `lotaki::Guarded<String>`
     |
note: the method `len` exists on the type `String`
    --> /Users/xraph/.rustup/toolchains/stable-aarch64-apple-darwin/lib/rustlib/src/rust/library/alloc/src/string.rs:1876:5
     |
1876 |     pub const fn len(&self) -> usize {
     |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

The six that fail:

| Mistake | What happens | Why |
|---|---|---|
| Forgetting `.await` on `tx.save(&asset);` | Only a warning: "this hasn't happened yet: add `.await?`" | Rust can't make this an error. In the prototype the block fails when it runs, and nothing is committed |
| Keeping a borrow of a row after the block ends | 16 lines, one too many. Clear | rustc's own message |
| Moving a value into the block (`tx.insert(note)`) | 18 lines. Clear about what moved, and says nothing about `.clone()` | rustc's own message |
| A block ending in `Ok(())` followed by `?`, in a function with its own error type | "type annotations needed", 16 lines, with a useless suggestion | See below |
| An error type without `From<lotaki::Error>` | 16 lines. The message is right: "add `impl From<lotaki::Error> for Mine`" | rustc quotes the user's type and the library |
| `async \|tx\|` without `move` in a spawned task | "implementation of `AsyncFnMut` is not general enough", never mentions `move` | rustc's own message, and I found no way to improve it |

The fourth is the worst, because the code looks right. It compiles if the block is the last expression (`}).await` without `?`), or if it ends in `Ok::<_, AppError>(())`. `experiments/block_error.rs` also tries a block that always returns Lotaki's own error and carries the caller's inside. That removes the problem, but then `lotaki::Error` can't implement `std::error::Error`. I kept the first design.

The judging is mechanical. For "names the column or type" it looks for the type's name in the message or labels. For a wrong value it's the type that gets named, and the underline sits on the method after the column (`.gt`).

## Examples from dx.md (T4)

`python3 doc_examples/run.py` cuts the examples out of dx.md (sha256 starts with `e726a2333a3fbdbc`) and compiles each one unchanged, around it only what the page leaves out. Controls: the wrong ID and a missing person don't compile, as the page promises, and the schema example without the missing definitions fails.

That was the page on the day of the test. It has changed since, and its newer examples haven't been compiled. From piece 2.35 on, every example in dx.md is compiled in CI.

No example of that version needs a change. What the page has to add around them:

- `use lotaki::*;` and `use Status::*;`
- `#[derive(Choice)] enum Status { Active, Retired }`
- `Site` and `Note` as tables, with a `Note::new(asset, body)`
- a `Person` table marked `#[table(people)]`, for `.as_person(ann.id)`

## Hidden and erased (T5)

```rust
#[personal]  email: Guarded<String>,
#[can_hide]  salary: Guarded<f64>,

match &p.email { Guarded::Shown(e) => .., Guarded::Hidden => .., Guarded::Erased => .. }
let name: &str = &p.name;   // ordinary fields haven't changed
```

There's also `.shown()`, which gives an `Option`. Saving a row leaves out hidden and erased values, and a test checks it. Using a guarded field as an ordinary one fails with "no method named `len` found for enum `Guarded`" and the like, in 10 to 13 lines. Filters and sorts on such a column read as usual.

The cost: adding a rule that hides a column changes the field's type, so code that reads it stops compiling until it handles the two other cases. That's what you'd want, but dx.md should say it.

## `dql!` (T6)

`python3 dql_errors/run.py` puts a mistake at 15 known places: after escaped quotes, after `é`, in raw strings over several lines, after a backslash at the end of a line, and in bare words. All 15 report the right line and column. Moving the reported place by one column on purpose leaves 4 of 15.

```
error: [LK118] asset has no column "statsu"
         source asset | where statsu == "active"
                              ^^^^^^
       Did you mean "status"?
       at src/lib.rs:4:40
 --> src/lib.rs:4:18
```

What stable Rust allows:

- A macro can't underline part of a string (`Literal::subspan` is unstable). The message shows the text with its own marker and gives the exact `file:line:column`. The compiler's own underline, which is what an editor shows, covers the whole string.
- Written as bare words, `dql! { source asset | where statsu == "active" }`, the underline is exact. Both forms work, and both build the same plan.
- A macro can't tell cargo which files it read (`tracked_path` is unstable). The macro puts an `include_bytes!` of the schema file in its output, which does the same. Checked: with the file unchanged nothing compiles again, renaming a column compiles again and gives the error, and putting it back gives none. Without the `include_bytes!` the rename goes unnoticed.

Limits: the schema file doesn't know Rust types, so an ID of the wrong table passed as a parameter compiles. Expressions in backticks (DTL) aren't supported. A crate whose schema file is out of date can't compile its `dql!` calls, so whatever writes the file can't live in a crate that uses `dql!`.

## Where dx.md is wrong or has to change

Wrong or misleading:

1. "clone anything you hand over" is true, but the compiler's message for it is 18 lines and never says "clone". An example would help.
2. "Your own error types work with `?` inside the block": true, but in a function with its own error type, a block that ends in `Ok(())` and is followed by `?` doesn't compile. Show the form that does.
3. "Forget the tenant: Doesn't compile" is true, and so is forgetting the person. Forgetting `.await` on a write does compile, with a warning. Say so, and say what happens when it runs.
4. "`Id<Asset>` and `Id<Site>` are different types, so passing the wrong ID won't compile" holds for the builder and not for `dql!` parameters.
5. "If the closures cause that, plain column names are the fallback": the closures cause neither slow builds nor worse errors, so the fallback isn't needed for that.

Missing:

6. `#[derive(Choice)]` on `Status`, and the marker for the table of people.
7. How related rows are read, and everything in the table of forms above: sort, near, pick, group, totals, score, the other direction.
8. Reads return `Row<Asset>`, which remembers the version. It reads like an `Asset`, but moving a field out needs `.clone()` or `.into_inner()`, and `save` only takes a loaded row.
9. The wrapper for hidden and erased, and how counters are read and added to.
10. Blocks are always written `async move`. Without `move` it often works, until the call is spawned.
11. A decimal column needs `10.0`. `10` doesn't compile.
12. How `dql!` is run (`acme.ask(...)`), how parameters are passed (`$site` takes a variable of that name, or `most = 4`), what its rows look like, and where the schema file comes from.
13. How exactly `dql!` can point at a mistake: the message always can, the editor's underline only with bare words.

Links between tables usually go in a circle somewhere. My first derive overflowed the compiler on that, and only the 50-table program showed it. The real one needs that test from the first day.

## Only read, or not tested

Only read: `docs/languages.md` and the access rules in `docs/design.md`. I took the DQL steps and what "hidden" and "erased" mean from there, and didn't check those pages any further. That rustc quotes more lines from 1.100.0 is something I saw in the output. I didn't look up the change.

Not tested:

- anything with a real database behind it: storage, real conflicts, live updates, the network
- keys made of several columns (in design.md), bulk update, delete and upsert, filters after totals, DTL, branches beyond the one call in dx.md, and the walk, window and as-of steps
- more than four `with` steps, tables spread over several crates, column names that are Rust keywords
- Linux, Windows, other processors, and compilers other than 1.99.1 and 1.100.0. Timings are from 1.99.1 only
- what people think of it. Which style reads better is my opinion

## Repeating it

From `/private/tmp/claude-501/s/611062688535/scratchpad/proto/typed`:

```bash
cargo test -p app                       # 13 tests
python3 mutants.py                      # breaks the library 8 ways
python3 mistakes/run.py                 # T3 (RUSTUP_TOOLCHAIN=1.100.0 for the other compiler)
python3 doc_examples/run.py             # T4
python3 dql_errors/run.py               # T6 and the rebuild after a schema change
cd gen && python3 gen.py                # writes the programs to gen/work and gen/work_before
python3 measure.py clean_check,edit_literal,edit_step,short_errors,edit_table,derive,expansion,slow_derive,schema_cache,derive_halves,macro_opt,writes,debug_clean,debug_edit,release_clean 7
python3 tables.py --write               # fills the tables here from gen/runs.jsonl and RESULTS.in.md
cd .. && python3 ra/run.py              # completion, with the copy of rust-analyzer in VS Code
rustc --edition 2024 --crate-type lib --cfg closure experiments/one_filter_for_both.rs   # fails: E0282
rustc --edition 2024 --crate-type lib --cfg generic_question_mark experiments/block_error.rs   # fails: E0283
```

`measure.py` and `ra/run.py` take the shared lock themselves. Build folders were deleted afterwards, so the first run builds the dependencies from the local cargo cache.
