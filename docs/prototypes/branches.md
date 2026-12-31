# Cheap branches: results

Prototype for piece 0.3 of Lotaki, run on 29 and 30 December 2026. **Nobody has reviewed this work yet.**

Rust 1.99.1, fjall 3.1.13 behind a small trait (`src/store.rs`), Apple M5 Max with 18 cores and 128 GB, macOS. The machine was busy with other people's work the whole time, so compare the ratios, not the microseconds. All writes are **unflushed**: handed to the operating system, never forced to disk. That's the plan's `soon`.

Two versions of the design are compared throughout:

- **Plain**: what the plan says, plus only the rules it needs to give right answers (listed near the end).
- **Improved**: the same rules and the same answers, with the seven changes in "What to change in the design".

## Verdicts

| Mark | Verdict | In short |
|---|---|---|
| B1 | **Fails** for writes that have to save an old value. Point reads pass. Writes that save nothing pass in the median; their 99th percentile is too noisy to call | With 1,000 branches: point reads 1.04, writes that save nothing 1.02 to 1.05, writes that save a value 1.46 to 1.58, a mixed load 1.16 to 1.21. 10,000 branches cost the same as 100 |
| B2 | **Passes with one old version per row, fails with many.** The plain design fails both | One level deep: 0.97 to 1.96 for a row, 1.00 to 1.83 for a 200-row range. When 100 branches each hold their own old version of the same rows: 2.2 to 2.8 for a row and about 7 for a range |
| B3 | **Passes** | 1.5 µs with 1,000, 100,000 or 1,000,000 rows |
| B4 | **Passes** | 1,000 edits keep 1 old value |
| B5 | **Passes** | No mismatch in over 400,000 row operations on each version in memory and over 100,000 on fjall. 22 deliberate mistakes in the rules were all caught |
| B6 | **Passes, with two conditions** | Clean-up must not run on the commit thread, and the space comes back only when the store compacts. While it runs, the parent's writes and reads are about 40% slower in the median |

The marks themselves:

- B1 is measured without the flush, so a small fixed cost looks large. How the ratio looks with flushed writes is **not measured**.
- B2 doesn't say how many old versions a row has. That turned out to decide the result.

## B1: what branches cost the parent

Parent with 100,000 rows. "Same" branches all start at about the same moment, "spread" ones start while the parent keeps changing. "0 again" is a second copy without branches and shows how much is noise. Each write is one transaction that changes one row. An "edit" changes a column with no index, a "move" changes the indexed column.

**Writes when no old value is needed (edit)**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| 0 | 5.12 (4.54 to 6.38) | 36.67 (26.62 to 97.17) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 0 again | 5.29 (4.75 to 6.12) | 35.96 (27.88 to 44.62) | 1.01 (0.98 to 1.05) | 0.83 to 1.08 | 1.10 (0.88 to 1.16) |
| 100 same | 5.54 (5.00 to 6.67) | 38.04 (28.21 to 60.12) | 1.05 (0.98 to 1.13) | 0.80 to 1.47 | 1.06 (0.82 to 1.28) |
| 100 spread | 5.50 (5.08 to 6.42) | 42.88 (32.21 to 65.96) | 1.04 (0.98 to 1.21) | 0.82 to 1.53 | 1.07 (0.91 to 1.48) |
| 1000 same | 5.79 (5.17 to 6.83) | 42.50 (30.33 to 64.21) | 1.05 (0.97 to 1.11) | 0.78 to 1.65 | 1.09 (0.88 to 1.29) |
| 1000 spread | 5.75 (5.12 to 6.38) | 38.92 (30.83 to 71.12) | 1.05 (0.99 to 1.12) | 0.82 to 1.48 | 1.21 (0.96 to 1.58) |
| 10000 same | 5.62 (5.21 to 6.17) | 36.75 (29.96 to 91.38) | 1.06 (0.96 to 1.14) | 0.74 to 1.46 | 1.00 (0.87 to 1.19) |
| 10000 spread | 5.62 (5.29 to 6.71) | 41.62 (32.21 to 61.04) | 1.07 (0.98 to 1.16) | 0.81 to 1.50 | 1.15 (0.99 to 1.42) |

25 rounds, load average 67 (48 to 84). Brackets hold the middle half of the rounds.

**The worst case: every write has to save an old value (edit)**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| 0 | 6.88 (6.38 to 7.71) | 20.00 (14.75 to 43.83) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 0 again | 7.00 (6.54 to 7.79) | 23.08 (15.92 to 58.92) | 1.01 (0.97 to 1.05) | 0.95 to 1.12 | 0.90 (0.80 to 1.11) |
| 100 same | 11.21 (10.00 to 12.54) | 46.79 (30.25 to 102.92) | 1.54 (1.47 to 1.75) | 1.14 to 1.90 | 1.76 (1.52 to 3.06) |
| 100 spread | 11.00 (10.00 to 12.79) | 51.75 (27.75 to 84.46) | 1.59 (1.38 to 1.71) | 1.23 to 1.92 | 1.77 (1.31 to 3.53) |
| 1000 same | 11.38 (10.33 to 12.67) | 49.50 (33.75 to 101.54) | 1.55 (1.42 to 1.65) | 1.24 to 2.01 | 1.95 (1.58 to 2.49) |
| 1000 spread | 11.21 (10.25 to 13.21) | 47.25 (28.50 to 96.83) | 1.58 (1.44 to 1.76) | 1.20 to 1.93 | 1.96 (1.47 to 3.14) |
| 10000 same | 10.79 (10.33 to 12.54) | 49.33 (29.17 to 93.54) | 1.56 (1.45 to 1.77) | 1.24 to 1.89 | 1.99 (1.38 to 3.31) |
| 10000 spread | 11.04 (10.50 to 12.96) | 42.29 (27.46 to 84.38) | 1.56 (1.45 to 1.71) | 1.26 to 1.96 | 1.61 (1.20 to 3.51) |

25 rounds, load average 67 (48 to 84). Brackets hold the middle half of the rounds.

**The worst case with an indexed column (move)**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| 0 | 14.29 (12.75 to 17.04) | 41.83 (26.71 to 92.25) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 0 again | 14.42 (12.83 to 16.67) | 42.25 (29.12 to 87.46) | 1.00 (0.97 to 1.03) | 0.90 to 1.10 | 0.96 (0.81 to 1.39) |
| 100 same | 21.12 (19.00 to 25.00) | 94.88 (51.79 to 165.29) | 1.49 (1.44 to 1.54) | 1.31 to 1.71 | 1.48 (1.31 to 2.08) |
| 100 spread | 20.54 (18.83 to 26.58) | 69.33 (43.79 to 160.71) | 1.50 (1.44 to 1.56) | 1.22 to 1.69 | 1.57 (1.18 to 2.06) |
| 1000 same | 21.79 (18.75 to 25.00) | 81.58 (51.83 to 163.04) | 1.46 (1.41 to 1.56) | 1.36 to 1.74 | 1.39 (1.11 to 2.18) |
| 1000 spread | 21.29 (19.25 to 25.92) | 63.92 (44.00 to 132.12) | 1.50 (1.41 to 1.61) | 1.32 to 1.69 | 1.62 (1.13 to 2.15) |
| 10000 same | 20.62 (19.29 to 26.25) | 91.75 (47.29 to 137.42) | 1.52 (1.44 to 1.55) | 1.34 to 1.73 | 1.36 (1.17 to 2.56) |
| 10000 spread | 21.67 (19.33 to 27.00) | 70.04 (48.96 to 135.92) | 1.47 (1.43 to 1.58) | 1.32 to 1.76 | 1.79 (1.21 to 2.58) |

25 rounds, load average 67 (48 to 84). Brackets hold the middle half of the rounds.

**Mixed: 80% of writes go to 1,000 busy rows, the rest anywhere, and a branch starts every 500 writes**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| 0 | 5.04 (4.42 to 6.12) | 15.92 (12.79 to 24.46) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 0 again | 4.96 (4.46 to 6.08) | 17.08 (12.58 to 31.21) | 1.01 (0.97 to 1.03) | 0.91 to 1.14 | 1.06 (0.85 to 1.20) |
| 100 same | 6.17 (5.50 to 6.75) | 23.88 (16.79 to 38.04) | 1.20 (1.08 to 1.30) | 0.97 to 1.58 | 1.51 (1.10 to 2.16) |
| 100 spread | 6.00 (5.58 to 7.12) | 26.79 (17.83 to 57.46) | 1.23 (1.14 to 1.29) | 0.99 to 1.62 | 1.62 (1.27 to 2.22) |
| 1000 same | 6.25 (5.42 to 6.79) | 30.46 (19.12 to 45.29) | 1.16 (1.10 to 1.34) | 0.96 to 1.67 | 1.45 (1.00 to 2.19) |
| 1000 spread | 6.12 (5.54 to 7.33) | 26.00 (19.75 to 42.96) | 1.21 (1.15 to 1.25) | 1.03 to 1.66 | 1.38 (1.24 to 2.17) |
| 10000 same | 6.25 (5.67 to 7.00) | 27.75 (16.96 to 70.54) | 1.24 (1.10 to 1.34) | 1.05 to 1.55 | 1.61 (1.05 to 2.95) |
| 10000 spread | 6.25 (5.75 to 7.75) | 21.17 (16.29 to 68.54) | 1.20 (1.14 to 1.28) | 1.05 to 1.75 | 1.53 (1.10 to 2.25) |

25 rounds, load average 67 (48 to 84). Brackets hold the middle half of the rounds.

**Point reads**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| 0 | 2.29 (2.25 to 2.46) | 4.88 (4.50 to 5.58) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 0 again | 2.29 (2.25 to 2.42) | 5.08 (4.42 to 5.79) | 1.00 (0.98 to 1.04) | 0.93 to 1.13 | 0.99 (0.96 to 1.04) |
| 100 same | 2.38 (2.29 to 2.54) | 5.25 (4.67 to 6.33) | 1.04 (1.02 to 1.06) | 0.93 to 1.15 | 1.04 (1.02 to 1.09) |
| 100 spread | 2.42 (2.21 to 2.50) | 5.00 (4.71 to 5.58) | 1.04 (1.00 to 1.07) | 0.88 to 1.11 | 1.05 (0.99 to 1.08) |
| 1000 same | 2.38 (2.33 to 2.46) | 5.12 (4.75 to 5.71) | 1.04 (1.00 to 1.06) | 0.93 to 1.13 | 1.05 (0.97 to 1.07) |
| 1000 spread | 2.38 (2.29 to 2.46) | 5.17 (4.58 to 5.54) | 1.04 (1.00 to 1.06) | 0.93 to 1.11 | 1.03 (1.01 to 1.08) |
| 10000 same | 2.38 (2.33 to 2.46) | 5.08 (4.54 to 5.71) | 1.04 (1.00 to 1.06) | 0.95 to 1.13 | 1.04 (0.97 to 1.09) |
| 10000 spread | 2.42 (2.33 to 2.50) | 5.08 (4.62 to 6.08) | 1.04 (1.03 to 1.07) | 0.98 to 1.11 | 1.06 (1.00 to 1.09) |

25 rounds, load average 67 (48 to 84). Brackets hold the middle half of the rounds.

**200-row index ranges, rows included**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| 0 | 456.00 (413.54 to 561.21) | 741.42 (621.42 to 1877.00) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 0 again | 476.12 (409.08 to 574.83) | 749.71 (664.50 to 931.79) | 1.02 (0.99 to 1.04) | 0.94 to 1.13 | 1.00 (0.91 to 1.03) |
| 100 same | 480.33 (425.21 to 586.62) | 801.58 (609.92 to 2884.29) | 1.04 (1.01 to 1.06) | 0.96 to 1.10 | 1.04 (0.94 to 1.24) |
| 100 spread | 472.54 (420.54 to 571.92) | 734.54 (648.00 to 1831.96) | 1.03 (1.00 to 1.05) | 0.87 to 1.13 | 1.01 (0.93 to 1.15) |
| 1000 same | 484.50 (420.75 to 567.62) | 738.08 (634.75 to 1542.67) | 1.02 (1.00 to 1.04) | 0.87 to 1.17 | 1.01 (0.68 to 1.06) |
| 1000 spread | 476.79 (426.17 to 561.88) | 729.62 (594.96 to 1518.96) | 1.02 (1.01 to 1.04) | 0.99 to 1.15 | 0.95 (0.76 to 1.01) |
| 10000 same | 482.79 (431.21 to 573.42) | 735.88 (601.08 to 1439.25) | 1.03 (1.02 to 1.05) | 1.00 to 1.18 | 0.97 (0.67 to 1.02) |
| 10000 spread | 488.75 (430.17 to 564.92) | 781.29 (634.12 to 1111.71) | 1.03 (1.01 to 1.06) | 0.95 to 1.11 | 1.00 (0.95 to 1.08) |

25 rounds, load average 67 (48 to 84). Brackets hold the middle half of the rounds.

**Why it fails.** Each old value a write saves takes two more keys, one in `past` and one in `past_order`. An edit saves the row, and a move saves the row and its index entry. An edit goes from about 7 to about 11 µs. That happens once per row for each new branch, not on every write: the second edit of the same row saves nothing.

**What I tried.** The only part that could be dropped is the line in `past_order`. Leaving it out altogether isn't correct, because nothing could be freed later, but it shows the most that any cheaper line could win: 11% on edits and 7% on moves (`results/b1-choices.txt`). That isn't enough to reach the mark. So this cost belongs to the design, and I found no change that removes it.

**Memory and disk**, 100,000 rows. A branch itself is one small record. For "spread", the figure per branch also includes the write made before each one and its saved old value. Memory is how much the process grew, so differences of a few MB mean nothing.

| Branches | 100,000 rows, MB | Added by branches, MB | Bytes a branch | Old values | past + past_order on disk, MB | All tables, MB | Opening our part, ms |
|---|---|---|---|---|---|---|---|
| 0 same | 34 | 0.0 | 0 | 0 | 0.0 | 27.4 | 0.08 |
| 0 spread | 68 | 0.0 | 0 | 0 | 0.0 | 27.4 | 0.07 |
| 100 same | 34 | 0.0 | 492 | 0 | 0.0 | 27.4 | 0.13 |
| 100 spread | 68 | 0.7 | 6554 | 198 | 0.0 | 27.4 | 0.11 |
| 1000 same | 68 | 0.2 | 229 | 0 | 0.0 | 27.4 | 0.41 |
| 1000 spread | 68 | 4.6 | 4588 | 1998 | 0.3 | 27.7 | 0.39 |
| 10000 same | 68 | 3.4 | 339 | 0 | 0.0 | 27.5 | 5.23 |
| 10000 spread | 68 | 33.0 | 3303 | 19998 | 3.1 | 30.7 | 5.36 |
| 0 same, every row then rewritten | 69 | 0.0 | 0 | 0 | 0.0 | 27.2 | 0.04 |
| 0 spread, every row then rewritten | 69 | 0.0 | 0 | 0 | 0.0 | 27.2 | 0.03 |
| 1 same, every row then rewritten | 69 | 0.0 | 0 | 200000 | 27.4 | 54.7 | 0.05 |
| 1 spread, every row then rewritten | 68 | 0.0 | 0 | 200000 | 27.4 | 54.7 | 0.04 |
| 1000 same, every row then rewritten | 69 | 0.2 | 246 | 200000 | 27.4 | 54.7 | 0.50 |
| 1000 spread, every row then rewritten | 68 | 4.3 | 4342 | 201998 | 27.7 | 55.0 | 0.50 |
| 10000 same, every row then rewritten | 69 | 2.9 | 290 | 200000 | 27.4 | 54.9 | 5.47 |
| 10000 spread, every row then rewritten | 34 | 32.0 | 3201 | 219998 | 30.7 | 58.2 | 5.31 |

When one branch is alive and the parent rewrites every row, the tables double, from 27 to 55 MB. A thousand branches add almost nothing to that.

## B2: reading inside a branch

**A fresh chain, nothing changed: row**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 1.50 (1.46 to 1.54) | 2.67 (2.50 to 2.75) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 1 levels, plain | 1.50 (1.50 to 1.54) | 2.58 (2.50 to 2.92) | 1.00 (0.97 to 1.03) | 0.94 to 1.15 | 0.97 (0.90 to 1.09) |
| 1 levels, improved | 1.46 (1.42 to 1.50) | 2.58 (2.42 to 2.79) | 0.97 (0.95 to 1.00) | 0.90 to 1.06 | 0.97 (0.94 to 1.03) |
| 2 levels, plain | 2.00 (1.92 to 2.04) | 3.29 (3.08 to 4.04) | 1.30 (1.29 to 1.36) | 1.24 to 1.47 | 1.29 (1.17 to 1.47) |
| 2 levels, improved | 1.46 (1.42 to 1.54) | 2.71 (2.50 to 2.79) | 1.00 (0.95 to 1.03) | 0.87 to 1.06 | 1.03 (0.92 to 1.07) |
| 4 levels, plain | 2.79 (2.67 to 2.83) | 4.54 (4.17 to 5.25) | 1.86 (1.81 to 1.89) | 1.62 to 2.03 | 1.70 (1.58 to 1.96) |
| 4 levels, improved | 1.50 (1.46 to 1.54) | 2.67 (2.54 to 2.92) | 1.00 (0.97 to 1.03) | 0.92 to 1.09 | 1.02 (0.95 to 1.10) |
| 8 levels, plain | 4.50 (4.38 to 4.50) | 7.29 (6.12 to 8.12) | 2.95 (2.86 to 3.09) | 2.72 to 3.18 | 3.02 (2.24 to 3.33) |
| 8 levels, improved | 1.54 (1.50 to 1.62) | 2.79 (2.62 to 3.00) | 1.03 (1.00 to 1.08) | 0.92 to 1.12 | 1.09 (0.97 to 1.14) |
| 16 levels, plain | 7.79 (7.67 to 7.79) | 11.79 (11.29 to 13.08) | 5.16 (5.06 to 5.26) | 4.80 to 5.55 | 4.63 (4.42 to 5.23) |
| 16 levels, improved | 1.62 (1.58 to 1.67) | 2.92 (2.83 to 3.00) | 1.08 (1.03 to 1.11) | 1.00 to 1.18 | 1.09 (1.03 to 1.19) |

15 rounds, load average 49 (48 to 51). Brackets hold the middle half of the rounds.

**Few changes, 100 rows at each level: row, then a 200-row range**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 1.62 (1.62 to 1.71) | 3.00 (2.88 to 3.29) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 1 levels, plain | 1.67 (1.62 to 1.71) | 3.04 (2.75 to 3.58) | 1.00 (0.98 to 1.03) | 0.95 to 1.08 | 1.01 (0.94 to 1.09) |
| 1 levels, improved | 1.62 (1.62 to 1.71) | 3.00 (2.88 to 3.21) | 1.00 (0.98 to 1.03) | 0.95 to 1.05 | 1.01 (0.88 to 1.07) |
| 2 levels, plain | 2.12 (2.08 to 2.21) | 3.83 (3.62 to 4.29) | 1.29 (1.25 to 1.33) | 1.23 to 1.38 | 1.23 (1.12 to 1.37) |
| 2 levels, improved | 1.79 (1.75 to 1.83) | 3.08 (3.00 to 3.71) | 1.08 (1.05 to 1.13) | 1.00 to 1.15 | 1.07 (0.97 to 1.11) |
| 4 levels, plain | 3.12 (3.04 to 3.17) | 6.12 (4.96 to 7.04) | 1.90 (1.85 to 1.93) | 1.78 to 2.03 | 1.90 (1.63 to 2.25) |
| 4 levels, improved | 2.00 (1.92 to 2.04) | 3.54 (3.25 to 3.75) | 1.21 (1.20 to 1.26) | 1.12 to 1.28 | 1.16 (1.07 to 1.24) |
| 8 levels, plain | 4.96 (4.88 to 5.04) | 8.38 (7.79 to 9.25) | 3.00 (2.93 to 3.10) | 2.87 to 3.13 | 2.80 (2.49 to 3.00) |
| 8 levels, improved | 2.42 (2.38 to 2.50) | 4.29 (4.08 to 4.92) | 1.46 (1.42 to 1.53) | 1.34 to 1.57 | 1.42 (1.32 to 1.55) |
| 16 levels, plain | 8.75 (8.71 to 8.88) | 15.04 (13.54 to 22.67) | 5.33 (5.17 to 5.41) | 5.10 to 5.76 | 4.66 (4.46 to 8.12) |
| 16 levels, improved | 3.17 (3.12 to 3.25) | 6.04 (5.75 to 6.96) | 1.93 (1.88 to 1.97) | 1.82 to 2.08 | 2.05 (1.84 to 2.19) |

15 rounds, load average 43 (42 to 45). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 302.58 (296.08 to 310.12) | 442.04 (415.08 to 631.75) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 1 levels, plain | 324.04 (320.04 to 332.46) | 502.17 (450.46 to 705.58) | 1.08 (1.05 to 1.08) | 1.05 to 1.12 | 1.09 (1.03 to 1.31) |
| 1 levels, improved | 323.92 (316.04 to 333.96) | 558.33 (447.00 to 674.54) | 1.07 (1.06 to 1.09) | 0.99 to 1.14 | 1.15 (0.96 to 1.44) |
| 2 levels, plain | 433.50 (425.00 to 442.50) | 606.12 (561.67 to 774.71) | 1.42 (1.41 to 1.46) | 1.37 to 1.47 | 1.40 (1.21 to 1.60) |
| 2 levels, improved | 347.83 (343.33 to 355.58) | 570.42 (485.25 to 627.54) | 1.15 (1.13 to 1.16) | 1.10 to 1.20 | 1.24 (1.09 to 1.46) |
| 4 levels, plain | 620.38 (617.12 to 629.38) | 848.96 (783.96 to 1075.29) | 2.07 (2.04 to 2.09) | 1.99 to 2.19 | 1.89 (1.63 to 2.23) |
| 4 levels, improved | 394.83 (387.29 to 405.25) | 575.00 (494.79 to 756.33) | 1.30 (1.28 to 1.32) | 1.23 to 1.37 | 1.29 (1.03 to 1.64) |
| 8 levels, plain | 1008.88 (986.17 to 1023.79) | 1524.62 (1238.38 to 1675.79) | 3.31 (3.26 to 3.37) | 3.16 to 3.52 | 2.95 (2.77 to 3.55) |
| 8 levels, improved | 479.42 (474.54 to 491.25) | 753.75 (641.83 to 1118.71) | 1.59 (1.56 to 1.61) | 1.52 to 1.70 | 1.70 (1.40 to 2.04) |
| 16 levels, plain | 1738.83 (1715.92 to 1770.17) | 2429.42 (2053.33 to 3036.21) | 5.78 (5.68 to 5.84) | 5.48 to 6.04 | 5.55 (4.78 to 6.47) |
| 16 levels, improved | 648.17 (638.25 to 662.00) | 931.17 (830.96 to 1281.50) | 2.15 (2.10 to 2.20) | 2.06 to 2.22 | 2.15 (1.84 to 2.75) |

15 rounds, load average 43 (42 to 45). Brackets hold the middle half of the rounds.

**Many changes, 20,000 rows at each level: 200-row range, then the index alone**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 350.33 (343.42 to 370.83) | 574.71 (431.00 to 698.96) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 1 levels, plain | 397.62 (386.67 to 413.58) | 569.42 (493.00 to 783.67) | 1.13 (1.11 to 1.13) | 1.10 to 1.16 | 1.15 (0.99 to 1.18) |
| 1 levels, improved | 387.83 (379.04 to 402.67) | 629.08 (474.92 to 769.42) | 1.09 (1.08 to 1.13) | 1.06 to 1.17 | 1.09 (1.06 to 1.18) |
| 2 levels, plain | 492.17 (481.46 to 524.00) | 819.25 (604.75 to 1279.42) | 1.41 (1.38 to 1.42) | 1.36 to 1.47 | 1.48 (1.36 to 1.65) |
| 2 levels, improved | 434.83 (424.88 to 454.21) | 641.67 (535.54 to 920.67) | 1.24 (1.23 to 1.26) | 1.21 to 1.28 | 1.24 (1.19 to 1.36) |
| 4 levels, plain | 639.42 (628.67 to 681.04) | 1114.33 (822.67 to 1678.54) | 1.83 (1.80 to 1.85) | 1.79 to 1.91 | 1.96 (1.80 to 2.16) |
| 4 levels, improved | 532.50 (516.38 to 552.62) | 840.71 (760.58 to 1179.96) | 1.50 (1.49 to 1.52) | 1.48 to 1.56 | 1.71 (1.36 to 1.75) |
| 8 levels, plain | 623.54 (614.38 to 636.08) | 922.00 (738.04 to 1336.54) | 1.77 (1.74 to 1.80) | 1.67 to 1.86 | 1.78 (1.67 to 1.96) |
| 8 levels, improved | 518.46 (499.12 to 527.46) | 1004.79 (631.38 to 1274.50) | 1.45 (1.42 to 1.49) | 1.41 to 1.52 | 1.55 (1.47 to 2.22) |
| 16 levels, plain | 625.88 (615.88 to 638.83) | 917.12 (754.75 to 1463.25) | 1.77 (1.74 to 1.80) | 1.68 to 1.84 | 1.94 (1.67 to 2.13) |
| 16 levels, improved | 510.96 (503.88 to 536.88) | 833.42 (602.50 to 1102.46) | 1.45 (1.44 to 1.47) | 1.43 to 1.53 | 1.48 (1.36 to 1.67) |

15 rounds, load average 27 (27 to 28). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 29.83 (29.42 to 29.96) | 50.38 (42.46 to 63.79) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| 1 levels, plain | 46.25 (46.04 to 46.75) | 74.25 (64.33 to 84.04) | 1.55 (1.55 to 1.57) | 1.53 to 1.67 | 1.52 (1.16 to 1.77) |
| 1 levels, improved | 45.67 (44.92 to 46.50) | 75.58 (65.62 to 120.00) | 1.54 (1.52 to 1.56) | 1.51 to 1.64 | 1.47 (1.31 to 1.98) |
| 2 levels, plain | 65.12 (63.92 to 65.58) | 95.54 (90.38 to 144.33) | 2.19 (2.17 to 2.21) | 2.12 to 2.30 | 2.12 (1.79 to 2.85) |
| 2 levels, improved | 63.79 (62.79 to 64.71) | 107.62 (89.79 to 147.12) | 2.15 (2.13 to 2.17) | 2.11 to 2.31 | 2.09 (1.78 to 2.58) |
| 4 levels, plain | 101.12 (100.21 to 102.62) | 146.67 (140.75 to 223.92) | 3.41 (3.38 to 3.45) | 3.33 to 3.63 | 2.89 (2.26 to 4.08) |
| 4 levels, improved | 99.00 (98.29 to 99.83) | 165.83 (133.46 to 250.42) | 3.33 (3.29 to 3.36) | 3.26 to 3.64 | 3.30 (2.54 to 4.08) |
| 8 levels, plain | 124.67 (123.54 to 126.04) | 186.50 (165.50 to 399.12) | 4.19 (4.14 to 4.25) | 4.08 to 4.52 | 4.33 (3.34 to 5.49) |
| 8 levels, improved | 122.08 (120.33 to 122.88) | 202.33 (170.88 to 247.42) | 4.11 (4.08 to 4.12) | 4.02 to 4.37 | 4.13 (3.39 to 4.98) |
| 16 levels, plain | 130.33 (129.04 to 132.25) | 196.75 (177.33 to 265.08) | 4.39 (4.34 to 4.46) | 4.30 to 4.73 | 4.37 (3.51 to 4.92) |
| 16 levels, improved | 124.62 (123.25 to 126.62) | 210.96 (185.83 to 321.38) | 4.22 (4.18 to 4.24) | 4.07 to 4.46 | 4.15 (3.61 to 5.13) |

15 rounds, load average 27 (27 to 28). Brackets hold the middle half of the rounds.

Reading only the index, without the rows, goes over twice the parent's time from two levels on when each level has many changes. Every level has to be merged, and most of what's read is hidden.

**The parent edited 90% of its rows after the branch started: row, then a 200-row range**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 1.75 (1.58 to 1.83) | 3.71 (3.58 to 4.08) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| branch, plain | 3.71 (3.54 to 3.88) | 7.42 (7.00 to 8.12) | 2.18 (2.05 to 2.24) | 1.98 to 2.29 | 1.99 (1.83 to 2.11) |
| branch, with PREV | 2.71 (2.58 to 2.79) | 4.92 (4.67 to 5.29) | 1.56 (1.51 to 1.60) | 1.43 to 1.66 | 1.29 (1.23 to 1.36) |
| branch, with PREV and the index hint | 2.54 (2.42 to 2.71) | 4.79 (4.33 to 5.42) | 1.49 (1.47 to 1.52) | 1.30 to 1.61 | 1.27 (1.21 to 1.39) |
| branch, improved (filed by moment too) | 3.29 (3.12 to 3.38) | 6.50 (6.12 to 8.46) | 1.90 (1.84 to 1.97) | 1.68 to 2.05 | 1.79 (1.74 to 2.08) |
| parent of the improved one | 1.46 (1.38 to 1.54) | 3.04 (2.75 to 3.29) | 0.86 (0.83 to 0.87) | 0.77 to 0.92 | 0.83 (0.77 to 0.83) |

15 rounds, load average 45 (45 to 48). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 277.17 (268.88 to 286.96) | 404.08 (380.21 to 430.38) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| branch, plain | 678.25 (664.88 to 708.08) | 942.00 (885.17 to 985.08) | 2.45 (2.40 to 2.49) | 2.28 to 2.66 | 2.32 (2.19 to 2.48) |
| branch, with PREV | 490.42 (470.17 to 506.96) | 695.54 (684.12 to 722.17) | 1.74 (1.71 to 1.78) | 1.69 to 1.84 | 1.72 (1.61 to 1.78) |
| branch, with PREV and the index hint | 477.17 (457.75 to 498.88) | 693.33 (655.88 to 727.75) | 1.71 (1.67 to 1.74) | 1.61 to 1.79 | 1.67 (1.63 to 1.73) |
| branch, improved (filed by moment too) | 506.79 (486.54 to 542.29) | 720.12 (687.04 to 766.75) | 1.83 (1.79 to 1.85) | 1.78 to 1.92 | 1.80 (1.69 to 1.89) |
| parent of the improved one | 269.62 (263.83 to 280.12) | 387.67 (374.54 to 402.17) | 0.97 (0.95 to 0.99) | 0.91 to 1.00 | 0.94 (0.92 to 1.04) |

15 rounds, load average 45 (45 to 48). Brackets hold the middle half of the rounds.

The improved version looks slower here than "with PREV and the index hint". I think that's the order of measuring, not the design: the first variant to read a copy of the database finds cold caches. In `results/b2-filing.txt`, two variants that need the same number of reads from the same files get 1.84 (the one that goes first) and 1.54 (the one after it), and filing by moment or by LSN makes no difference beyond the spread between two copies. Read this case as "between 1.5 and 1.9".

**The parent moved 90% of its rows to another place in the index: 200-row range**

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 354.71 (327.67 to 366.71) | 520.17 (484.50 to 600.75) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| branch, plain | 828.50 (777.79 to 886.67) | 1108.21 (1081.17 to 1152.96) | 2.39 (2.26 to 2.44) | 2.24 to 2.55 | 2.14 (1.86 to 2.31) |
| branch, with PREV | 638.33 (604.79 to 667.88) | 890.42 (835.54 to 1022.71) | 1.82 (1.74 to 1.88) | 1.71 to 1.92 | 1.73 (1.50 to 1.74) |
| branch, with PREV and the index hint | 359.88 (347.79 to 377.29) | 506.67 (481.92 to 593.17) | 1.04 (1.00 to 1.06) | 0.96 to 1.14 | 1.01 (0.85 to 1.03) |
| branch, improved (filed by moment too) | 399.67 (375.00 to 414.00) | 548.96 (517.12 to 729.21) | 1.14 (1.09 to 1.16) | 0.99 to 1.45 | 1.09 (1.01 to 1.13) |
| parent of the improved one | 352.96 (334.71 to 372.21) | 492.42 (484.33 to 613.79) | 1.00 (0.98 to 1.03) | 0.88 to 1.08 | 0.97 (0.87 to 1.05) |

15 rounds, load average 37 (36 to 38). Brackets hold the middle half of the rounds.

**The bad case: many old versions of the same rows.** 100 branches, and between each two the parent moves every row in the range. Each row then has about 100 old versions in `past`.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 1.50 (1.46 to 1.58) | 5.96 (5.21 to 8.08) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| oldest branch, plain | 9.71 (9.17 to 10.25) | 44.38 (38.79 to 50.21) | 6.47 (6.17 to 6.53) | 5.94 to 8.61 | 7.68 (6.42 to 10.46) |
| oldest branch, PREV, hint, jump after 8 | 13.17 (12.62 to 13.79) | 54.75 (51.17 to 66.67) | 8.67 (8.42 to 9.17) | 8.02 to 10.86 | 10.51 (7.64 to 11.58) |
| oldest branch, PREV, hint, jump after 64 | 13.08 (12.79 to 14.12) | 59.50 (53.12 to 76.75) | 8.77 (8.40 to 9.11) | 7.92 to 10.39 | 9.79 (8.23 to 14.74) |
| middle branch, plain | 9.75 (9.17 to 10.00) | 43.88 (38.62 to 50.96) | 6.41 (6.18 to 6.63) | 6.06 to 8.39 | 7.65 (5.89 to 10.88) |
| middle branch, PREV, hint, jump after 8 | 13.54 (13.21 to 13.96) | 64.96 (55.67 to 73.04) | 8.85 (8.65 to 9.17) | 8.25 to 10.72 | 10.39 (8.40 to 13.50) |
| middle branch, PREV, hint, jump after 64 | 13.25 (13.04 to 14.04) | 61.71 (54.08 to 64.62) | 8.72 (8.56 to 9.14) | 7.65 to 10.58 | 9.87 (8.70 to 12.01) |
| newest branch, plain | 9.83 (9.29 to 10.29) | 46.17 (40.04 to 54.50) | 6.50 (6.37 to 6.69) | 6.11 to 8.08 | 8.57 (7.10 to 10.46) |
| newest branch, PREV, hint, jump after 8 | 3.25 (3.00 to 3.33) | 15.12 (10.12 to 16.58) | 2.06 (2.03 to 2.19) | 2.00 to 2.31 | 1.98 (1.37 to 2.94) |
| newest branch, PREV, hint, jump after 64 | 3.25 (3.12 to 3.38) | 14.62 (10.92 to 18.29) | 2.13 (2.08 to 2.21) | 2.00 to 2.26 | 2.10 (1.53 to 3.36) |
| oldest branch, improved (by moment, jump after 64) | 4.29 (4.17 to 4.50) | 22.00 (19.58 to 149.83) | 2.80 (2.76 to 2.94) | 2.67 to 59.53 | 4.04 (2.76 to 10.19) |
| middle branch, improved (by moment, jump after 64) | 4.04 (3.92 to 4.38) | 20.67 (17.67 to 142.62) | 2.66 (2.59 to 2.97) | 2.55 to 58.61 | 3.76 (3.11 to 10.27) |
| newest branch, improved (by moment, jump after 64) | 3.38 (3.17 to 3.50) | 16.17 (13.50 to 18.12) | 2.17 (2.15 to 2.25) | 2.06 to 3.64 | 2.71 (2.11 to 4.73) |

15 rounds, load average 22 (21 to 23). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 484.04 (475.42 to 501.42) | 667.83 (575.33 to 713.08) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| oldest branch, plain | 5023.21 (4842.04 to 5263.33) | 5656.50 (5206.08 to 6017.58) | 10.48 (9.91 to 10.79) | 9.61 to 15.87 | 9.07 (7.83 to 10.85) |
| oldest branch, PREV, hint, jump after 8 | 3153.83 (3075.17 to 3291.12) | 3650.04 (3549.79 to 3897.50) | 6.54 (6.26 to 6.69) | 6.14 to 20.16 | 5.67 (5.02 to 6.95) |
| oldest branch, PREV, hint, jump after 64 | 3379.46 (3324.58 to 3583.88) | 3837.17 (3671.79 to 4143.33) | 6.99 (6.88 to 7.16) | 6.50 to 24.14 | 5.98 (5.10 to 7.00) |
| middle branch, plain | 5030.29 (4845.12 to 5191.33) | 5550.67 (5371.04 to 5670.29) | 10.11 (9.93 to 10.92) | 9.55 to 12.14 | 8.40 (7.61 to 10.21) |
| middle branch, PREV, hint, jump after 8 | 4777.33 (4663.67 to 5068.75) | 5485.25 (5374.71 to 5740.75) | 9.81 (9.50 to 10.14) | 9.10 to 17.81 | 8.84 (7.22 to 9.96) |
| middle branch, PREV, hint, jump after 64 | 3522.17 (3382.25 to 3568.08) | 3810.21 (3731.12 to 4058.38) | 7.09 (6.90 to 7.30) | 6.71 to 19.71 | 6.05 (5.32 to 6.76) |
| newest branch, plain | 4980.79 (4881.33 to 5434.58) | 5712.08 (5286.62 to 6170.54) | 10.22 (9.97 to 11.13) | 9.74 to 24.39 | 9.04 (7.50 to 10.19) |
| newest branch, PREV, hint, jump after 8 | 2936.33 (2904.79 to 3080.83) | 3384.83 (3358.38 to 3585.08) | 6.16 (5.99 to 6.35) | 5.73 to 7.07 | 5.53 (4.62 to 6.19) |
| newest branch, PREV, hint, jump after 64 | 3359.04 (3240.04 to 3531.04) | 3769.12 (3610.29 to 3969.08) | 6.82 (6.70 to 7.15) | 6.10 to 8.59 | 5.77 (5.06 to 7.05) |
| oldest branch, improved (by moment, jump after 64) | 3506.00 (3425.25 to 3656.29) | 3911.12 (3700.00 to 9524.54) | 7.27 (6.87 to 7.52) | 6.72 to 63.97 | 6.56 (5.67 to 11.91) |
| middle branch, improved (by moment, jump after 64) | 3506.08 (3332.12 to 3631.71) | 3818.79 (3755.75 to 6804.33) | 6.99 (6.83 to 7.31) | 6.64 to 60.54 | 6.42 (5.50 to 8.51) |
| newest branch, improved (by moment, jump after 64) | 3354.33 (3287.04 to 3488.29) | 3675.29 (3632.46 to 4452.00) | 6.83 (6.79 to 7.28) | 6.42 to 18.04 | 6.06 (5.04 to 7.07) |

15 rounds, load average 22 (21 to 23). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent | 197.67 (176.58 to 201.25) | 232.33 (212.21 to 275.38) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| oldest branch, plain | 2811.88 (2787.88 to 2883.33) | 3136.33 (3014.04 to 3483.38) | 14.35 (14.09 to 15.25) | 13.86 to 17.05 | 14.04 (11.25 to 14.80) |
| oldest branch, PREV, hint, jump after 8 | 2581.71 (2509.71 to 2680.88) | 2937.71 (2799.29 to 3057.88) | 13.38 (12.66 to 14.51) | 12.34 to 15.18 | 12.55 (10.68 to 13.54) |
| oldest branch, PREV, hint, jump after 64 | 2812.21 (2766.00 to 2886.38) | 3155.54 (3082.83 to 3366.08) | 14.52 (14.01 to 15.50) | 13.56 to 17.13 | 13.69 (11.81 to 14.53) |
| middle branch, plain | 2832.46 (2715.25 to 2896.92) | 3109.33 (3043.46 to 3327.71) | 14.48 (14.07 to 15.38) | 13.57 to 16.37 | 14.54 (11.52 to 14.75) |
| middle branch, PREV, hint, jump after 8 | 4235.33 (4063.67 to 4296.12) | 4663.08 (4458.29 to 4740.38) | 21.68 (20.93 to 23.22) | 20.11 to 23.98 | 20.10 (17.13 to 21.62) |
| middle branch, PREV, hint, jump after 64 | 2793.54 (2724.12 to 2931.46) | 3122.08 (3071.79 to 3343.71) | 14.15 (13.90 to 15.38) | 13.64 to 16.13 | 13.90 (11.24 to 14.39) |
| newest branch, plain | 2783.17 (2642.96 to 2819.25) | 3117.29 (3010.83 to 3235.71) | 14.09 (13.63 to 15.66) | 12.45 to 16.55 | 13.88 (11.03 to 14.34) |
| newest branch, PREV, hint, jump after 8 | 2561.96 (2429.25 to 2617.67) | 2927.54 (2868.50 to 3028.92) | 13.01 (12.83 to 13.65) | 11.98 to 14.76 | 12.68 (11.09 to 13.30) |
| newest branch, PREV, hint, jump after 64 | 2876.17 (2804.88 to 2935.83) | 3216.50 (3133.88 to 3437.88) | 14.66 (14.05 to 16.10) | 13.24 to 17.06 | 13.96 (12.01 to 14.89) |
| oldest branch, improved (by moment, jump after 64) | 2784.50 (2769.33 to 2895.79) | 3086.08 (2932.29 to 3413.50) | 14.35 (13.95 to 15.87) | 13.63 to 20.41 | 13.39 (11.68 to 14.41) |
| middle branch, improved (by moment, jump after 64) | 2764.12 (2728.33 to 2895.25) | 3136.62 (2977.58 to 3302.79) | 14.60 (13.85 to 15.37) | 13.19 to 16.56 | 13.27 (11.77 to 14.64) |
| newest branch, improved (by moment, jump after 64) | 2919.96 (2805.17 to 3041.00) | 3270.04 (3163.08 to 3556.50) | 15.06 (14.30 to 15.89) | 14.01 to 17.40 | 14.19 (12.02 to 15.66) |

15 rounds, load average 22 (21 to 23). Brackets hold the middle half of the rounds.

With 1,000 old versions of each row (`results/b2-versions1000.txt`) the plain design takes 79 times as long as the parent for a range, and the improved one 18 to 24 times. A row takes 12 times as long in the plain design and 3.5 to 4.7 in the improved one.

**Why it fails.** `past` is sorted by key and then by LSN, so a range has to get past every old version of every key. Jumping over them with a search costs about as much as stepping over 70 to 100 entries in fjall, so jumping only helps with more versions than that. That figure is worked out from the totals, not timed by itself. I found no order for `past` that serves both one key and a range at one moment. The design already has a way out, turning a branch into a full copy. I'd use it for a branch that's read a lot while its parent changes a lot, but when to do that is **not measured**.

## B3: starting a branch

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| parent with 1000 rows | 1.50 (1.46 to 1.79) | 5.92 (5.42 to 7.00) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| parent with 1000 rows again | 1.50 (1.42 to 1.54) | 4.79 (4.62 to 6.38) | 1.00 (0.95 to 1.03) | 0.79 to 1.11 | 0.88 (0.73 to 0.97) |
| parent with 100000 rows | 1.50 (1.42 to 1.83) | 5.88 (4.75 to 22.25) | 1.00 (1.00 to 1.06) | 0.84 to 1.16 | 1.09 (0.90 to 1.15) |
| parent with 1000000 rows | 1.50 (1.42 to 1.58) | 4.92 (4.33 to 7.08) | 0.95 (0.94 to 1.03) | 0.81 to 1.24 | 0.90 (0.66 to 1.06) |
| parent with 1000000 rows, fully compacted | 1.54 (1.42 to 1.67) | 6.62 (4.46 to 12.88) | 1.00 (0.97 to 1.03) | 0.83 to 1.05 | 1.08 (0.76 to 1.22) |

9 rounds, load average 38 (38 to 38). Brackets hold the middle half of the rounds.

The first run of this showed twice the time for a million rows. A fully compacted copy and a second copy with 1,000 rows show no difference, so I count that as noise. I didn't find the cause.

## B4: a thousand edits, one old branch

```
B4 plan      1,000 edits: 1 old rows, 0 old index entries, 0 old unique values, 1 lines
B4 plan      1,000 moves between boards: 1 old rows, 1 old index entries, 0 old unique values, 2 lines
B4 plan      1,000 times deleted and put back: 2 old rows, 1 old index entries, 1 old unique values, 3 lines
B4 plan      1,000 edits, 10 branches spread through them: 10 old rows, 0 old index entries, 0 old unique values, 10 lines
B4 improved  1,000 edits: 1 old rows, 0 old index entries, 0 old unique values, 1 lines
B4 improved  1,000 moves between boards: 1 old rows, 1 old index entries, 0 old unique values, 2 lines
B4 improved  1,000 times deleted and put back: 2 old rows, 1 old index entries, 1 old unique values, 3 lines
B4 improved  1,000 edits, 10 branches spread through them: 10 old rows, 0 old index entries, 0 old unique values, 10 lines
```

Two old rows after deleting and putting back is the rule for deleted rows: the version the branch sees, and the last one before the delete, which access rules need.

## B5: the model test

`src/check.rs` keeps every version of every row in a plain map, with no keys, index or `past`, and compares after random steps: single rows, whole and partial index ranges, rows behind index entries, unique lookups, reads at older moments, the last version of deleted rows, and the exact contents of `past` and `past_order`. The steps are inserts, edits, moves, deletes, unique changes and clashes, new branches at every level up to 16, writes in branches, deleted branches, history turned on and off, clean-up in small pieces, and closing and opening.

In memory, 600 seeds of 400 steps:

```
mem   plan                   seeds 600 failed 0 in 38s
      Count { steps: 240000, row_ops: 412478, txns: 151371, dup: 28876, branches: 22434, deleted: 9707, deepest: 16, reads: 1967235, ranges: 3278725, entries: 22661508, uniques: 1967235, lasts: 48963, shape: 9924, gc: 20755, reopen: 4807, past_reads: 477670 }
mem   improved               seeds 600 failed 0 in 21s
      Count { steps: 240000, row_ops: 412819, txns: 151480, dup: 28845, branches: 22457, deleted: 9680, deepest: 16, reads: 1967883, ranges: 3279805, entries: 22644687, uniques: 1967883, lasts: 49120, shape: 9932, gc: 18849, reopen: 4801, past_reads: 477679 }
mem   improved, eager jumps  seeds 600 failed 0 in 20s
      Count { steps: 240000, row_ops: 412819, txns: 151480, dup: 28845, branches: 22457, deleted: 9680, deepest: 16, reads: 1967883, ranges: 3279805, entries: 22644687, uniques: 1967883, lasts: 49120, shape: 9932, gc: 18849, reopen: 4801, past_reads: 477679 }
mem   improved, no note      seeds 600 failed 0 in 20s
      Count { steps: 240000, row_ops: 412819, txns: 151480, dup: 28845, branches: 22457, deleted: 9680, deepest: 16, reads: 1967883, ranges: 3279805, entries: 22644687, uniques: 1967883, lasts: 49120, shape: 9932, gc: 18849, reopen: 4801, past_reads: 477679 }
mem   slots, by replaced LSN seeds 600 failed 0 in 21s
      Count { steps: 240000, row_ops: 412819, txns: 151480, dup: 28845, branches: 22457, deleted: 9680, deepest: 16, reads: 1967883, ranges: 3279805, entries: 22644687, uniques: 1967883, lasts: 49120, shape: 9932, gc: 18849, reopen: 4801, past_reads: 477679 }
```

On fjall with 32 KB write buffers, so that flushes and compactions happen during the test, 160 seeds of 400 steps:

```
fjall plan                   seeds 160 failed 0 in 81s
      Count { steps: 64000, row_ops: 109637, txns: 40225, dup: 7745, branches: 6068, deleted: 2640, deepest: 16, reads: 527232, ranges: 878720, entries: 6048746, uniques: 527232, lasts: 12782, shape: 2666, gc: 5597, reopen: 1288, past_reads: 128143 }
fjall improved               seeds 160 failed 0 in 84s
      Count { steps: 64000, row_ops: 109682, txns: 40207, dup: 7738, branches: 6058, deleted: 2607, deepest: 16, reads: 527391, ranges: 878985, entries: 6046136, uniques: 527391, lasts: 12935, shape: 2644, gc: 4999, reopen: 1304, past_reads: 128109 }
fjall improved, eager jumps  seeds 160 failed 0 in 91s
      Count { steps: 64000, row_ops: 109682, txns: 40207, dup: 7738, branches: 6058, deleted: 2607, deepest: 16, reads: 527391, ranges: 878985, entries: 6046136, uniques: 527391, lasts: 12935, shape: 2644, gc: 4999, reopen: 1304, past_reads: 128109 }
fjall improved, no note      seeds 160 failed 0 in 88s
      Count { steps: 64000, row_ops: 109682, txns: 40207, dup: 7738, branches: 6058, deleted: 2607, deepest: 16, reads: 527391, ranges: 878985, entries: 6046136, uniques: 527391, lasts: 12935, shape: 2644, gc: 4999, reopen: 1304, past_reads: 128109 }
fjall slots, by replaced LSN seeds 160 failed 0 in 95s
      Count { steps: 64000, row_ops: 109682, txns: 40207, dup: 7738, branches: 6058, deleted: 2607, deepest: 16, reads: 527391, ranges: 878985, entries: 6046136, uniques: 527391, lasts: 12935, shape: 2644, gc: 4999, reopen: 1304, past_reads: 128109 }
```

With clean-up running on a thread of its own all the time, 300 seeds in memory:

```
mem   plan                   seeds 300 failed 0 in 11s
      Count { steps: 120000, row_ops: 206388, txns: 75724, dup: 14603, branches: 11204, deleted: 4832, deepest: 16, reads: 985554, ranges: 1642590, entries: 11348422, uniques: 985554, lasts: 24575, shape: 5330, gc: 355, reopen: 0, past_reads: 239356 }
mem   improved               seeds 300 failed 0 in 10s
      Count { steps: 120000, row_ops: 206510, txns: 75712, dup: 14642, branches: 11216, deleted: 4811, deepest: 16, reads: 986601, ranges: 1644335, entries: 11338816, uniques: 986601, lasts: 24671, shape: 5272, gc: 1433, reopen: 0, past_reads: 239506 }
mem   improved, eager jumps  seeds 300 failed 0 in 10s
      Count { steps: 120000, row_ops: 206441, txns: 75712, dup: 14623, branches: 11206, deleted: 4842, deepest: 16, reads: 985608, ranges: 1642680, entries: 11340470, uniques: 985608, lasts: 24601, shape: 5190, gc: 2356, reopen: 0, past_reads: 239153 }
mem   improved, no note      seeds 300 failed 0 in 10s
      Count { steps: 120000, row_ops: 206422, txns: 75767, dup: 14568, branches: 11177, deleted: 4806, deepest: 16, reads: 984963, ranges: 1641605, entries: 11335358, uniques: 984963, lasts: 24622, shape: 5196, gc: 2067, reopen: 0, past_reads: 239054 }
mem   slots, by replaced LSN seeds 300 failed 0 in 11s
      Count { steps: 120000, row_ops: 206718, txns: 75757, dup: 14638, branches: 11203, deleted: 4791, deepest: 16, reads: 986430, ranges: 1644050, entries: 11343776, uniques: 986430, lasts: 24673, shape: 5221, gc: 2125, reopen: 0, past_reads: 239370 }
```

Readers comparing whole branches while other threads write, start branches and clean up, 24 runs of 1.2 seconds each:

```
race mem   plan                     runs 24 whole-branch comparisons 13020 failed 0 
race fjall plan                     runs 24 whole-branch comparisons 1208 failed 0 
race mem   improved                 runs 24 whole-branch comparisons 19900 failed 0 
race fjall improved                 runs 24 whole-branch comparisons 1466 failed 0 
race mem   broken: RaiseLate        runs 24 whole-branch comparisons 7537 failed 17 seed 1: a new branch changed under a reader
race fjall broken: RaiseLate        runs 24 whole-branch comparisons 796 failed 1 seed 7: a new branch changed under a reader
race mem   broken: SkipPastAlways   runs 24 whole-branch comparisons 0 failed 24 seed 1: branch 5 changed under a reader
race fjall broken: SkipPastAlways   runs 24 whole-branch comparisons 0 failed 24 seed 1: branch 5 changed under a reader
```

**Breaking rules on purpose.** Every mistake was caught on the plain and the improved version, where it applies to both. These ran in memory, 100 seeds each. RaiseLate ran on fjall too, but only 1 of 24 runs caught it there. The first line that differed is in `results/mutants.txt`.

| Mistake | What goes wrong |
|---|---|
| IgnoreIndexLsn, UniqueLsnIgnored | Index entries or unique values added after the branch started show up inside it |
| IndexNotInPast, UniqueNotInPast | Old index entries or unique values aren't kept |
| DropOneTooEarly, StartOffByOne | The boundary of "lies between" is off by one |
| NoTombInIndex, TombNotKept | "Absent here" is missing for index entries, or isn't kept when it's replaced |
| ParentAtNow, NoMinOfStarts | The parent is read as it is now, or a grandparent at the wrong moment |
| GcIgnoresOlder | Clean-up frees a value that an older branch still needs |
| NoLastValue, LastValueLostInGc, NoInheritedMark | The last version of a deleted row is lost |
| HistoryIsAPoint | History counts as one moment instead of everything since |
| OrderOnlyRows | `past_order` lists rows only, so index entries are never freed |
| KeysNotPrefixFree | One key is the start of another and they get mixed up |
| SkipPastAlways, PrevUnchecked, HintUnchecked, ByMomentWithHistory | The improvements used without their checks |
| RaiseLate | "Nothing was kept since" is raised after the write is visible. Only the test with threads sees this |

## B6: deleting a branch

**Finding what to free.** Every kept value has a line in `past_order`. Deleting a branch reads only the lines from the moment before it to the moment after it, never the whole of `past`. 50,000 rows, 200 branches, 5 rounds:

| Order of deleting | Way of finding | Old values kept | Freed | Lines read | Searches | Time, ms (spread) |
|---|---|---|---|---|---|---|
| 200 at one moment: one from the middle | plan: by replaced LSN | 50000 | 0 | 0 | 1 | 0.1 (0.1 to 0.1) |
| 200 at one moment: one from the middle | improved: by moment, then written LSN | 50000 | 0 | 0 | 1 | 0.1 (0.0 to 0.1) |
| 200 at one moment: all, newest first | plan: by replaced LSN | 50000 | 50000 | 10000000 | 39200 | 1539.3 (1280.1 to 1684.9) |
| 200 at one moment: all, newest first | improved: by moment, then written LSN | 50000 | 50000 | 50000 | 990 | 310.7 (272.1 to 416.5) |
| 200 at one moment: all, oldest first | plan: by replaced LSN | 50000 | 50000 | 50000 | 395 | 610.7 (548.2 to 1103.9) |
| 200 at one moment: all, oldest first | improved: by moment, then written LSN | 50000 | 50000 | 50000 | 592 | 661.0 (457.2 to 914.9) |
| 200 spread: one from the middle | plan: by replaced LSN | 198011 | 14 | 990 | 4 | 2.8 (2.5 to 7.2) |
| 200 spread: one from the middle | improved: by moment, then written LSN | 198011 | 14 | 14 | 3 | 2.2 (2.0 to 2.8) |
| 200 spread: all, newest first | plan: by replaced LSN | 198011 | 198011 | 7578478 | 29704 | 7316.1 (6501.7 to 30428.2) |
| 200 spread: all, newest first | improved: by moment, then written LSN | 198011 | 198011 | 198011 | 41620 | 5159.7 (4810.4 to 5506.8) |
| 200 spread: all, oldest first | plan: by replaced LSN | 198011 | 198011 | 198011 | 800 | 2973.4 (2915.7 to 3246.9) |
| 200 spread: all, oldest first | improved: by moment, then written LSN | 198011 | 198011 | 198011 | 1800 | 3071.0 (2857.0 to 3348.0) |
load average 25

The plan's order, by the LSN a value was replaced at, reads the lines that older branches still need again on every delete: 10 million lines to free 50,000 values. Sorting by the newest moment that needs the value, and then by the LSN that wrote it, reads each line once.

**Does the space come back?**

| Set-up | Step | past + past_order, MB | Everything, MB |
|---|---|---|---|
| branch with 50,000 rows of its own, parent rewrote every row | before deleting | 32.9 | 81.6 |
| branch with 50,000 rows of its own, parent rewrote every row | 350000 entries freed in 4470 ms, tables settled | 39.7 | 89.9 |
| branch with 50,000 rows of its own, parent rewrote every row | full compaction straight away | 0.0 | 27.6 |
| branch with 50,000 rows of its own, parent rewrote every row | full compaction after 10,001 more snapshots were closed | 0.0 | 27.6 |
| branch with 50,000 rows of its own, parent rewrote every row | left in past | 0 entries | |
| control: the same parent, no branch | before deleting | 0.0 | 32.5 |
| control: the same parent, no branch | full compaction straight away | 0.0 | 27.4 |
| control: the same parent, no branch | full compaction after 10,001 more snapshots were closed | 0.0 | 27.4 |
| control: the same parent, no branch | left in past | 0 entries | |

Freeing first makes the tables **larger**, because a delete is a new entry in this kind of store. Clearing 350,000 entries, the branch's own rows included, took about 4.5 seconds here. After a compaction, everything is gone. I forced that compaction. How long fjall takes to get there by itself is **not measured**.

**What the parent feels** while a branch with 30,000 entries to free is cleaned up:

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| no clean-up | 3.67 (3.50 to 3.71) | 12.71 (12.04 to 13.46) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| beside the commit thread, 256 at a time | 5.21 (4.92 to 5.42) | 25.88 (23.21 to 111.12) | 1.42 (1.39 to 1.55) | 1.25 to 1.58 | 1.92 (1.41 to 2.87) |
| beside the commit thread, 2,000 at a time | 5.12 (4.83 to 5.42) | 17.88 (13.29 to 21.67) | 1.46 (1.30 to 1.50) | 1.28 to 1.65 | 1.36 (1.05 to 1.36) |
| on the commit thread, 256 at a time | 6.46 (5.83 to 7.71) | 179.17 (130.88 to 192.79) | 1.85 (1.57 to 2.19) | 1.25 to 28.76 | 13.65 (9.57 to 16.01) |
| on the commit thread, 2,000 at a time | 5.46 (4.42 to 5.88) | 450.83 (39.79 to 496.21) | 1.49 (1.23 to 1.71) | 1.14 to 30.50 | 33.50 (3.13 to 36.97) |

7 rounds, load average 54 (54 to 55). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| no clean-up | 2.71 (2.67 to 2.83) | 5.33 (5.00 to 6.08) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| beside the commit thread, 256 at a time | 3.54 (3.42 to 3.79) | 7.79 (7.00 to 11.46) | 1.37 (1.28 to 1.40) | 1.12 to 1.44 | 1.46 (1.20 to 1.57) |
| beside the commit thread, 2,000 at a time | 3.54 (3.38 to 3.75) | 7.12 (7.04 to 11.12) | 1.34 (1.25 to 1.38) | 1.12 to 1.44 | 1.41 (1.17 to 1.49) |
| on the commit thread, 256 at a time | 4.21 (3.67 to 4.50) | 16.33 (15.38 to 23.00) | 1.58 (1.29 to 1.83) | 1.07 to 1.98 | 3.11 (2.59 to 4.56) |
| on the commit thread, 2,000 at a time | 3.62 (3.21 to 4.04) | 14.71 (11.92 to 15.92) | 1.41 (1.20 to 1.49) | 1.03 to 2.28 | 2.62 (2.23 to 3.07) |
| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|

7 rounds, load average 54 (54 to 55). Brackets hold the middle half of the rounds.

| Variant | Longest write, ms | Clean-up of one branch, ms (middle half) |
|---|---|---|
| no clean-up | 4.36 | 0 (0 to 0) |
| beside the commit thread, 256 at a time | 4.00 | 236 (220 to 360) |
| beside the commit thread, 2,000 at a time | 7.66 | 206 (180 to 246) |
| on the commit thread, 256 at a time | 196.63 | 193 (166 to 211) |
| on the commit thread, 2,000 at a time | 194.30 | 180 (152 to 203) |

On the commit thread, one write waited almost 200 ms. Beside it, in pieces of 256, the longest write was no longer than without any clean-up. Writes and reads still slow down by about 40% in the median while it runs. Slowing the clean-up down on purpose would spread that out. That's **not measured**.

## Finding a live moment between two LSNs

The question is only asked on a write, and then the later LSN is the newest one there is. So "is there a live moment between w and now" is the same as "is the newest live moment at or after w", and one number answers it. Clean-up does need to find the moments before and after another one, so the moments also sit in a sorted map with a count for each, since several branches can start at the same one. It's a persistent B-tree, so clean-up can work with a copy of its own. Whether copying an ordinary B-tree would do as well is **not measured**.

1,000 questions at a time, so read the microseconds as nanoseconds each:

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| plain list, look at each | 1753.04 (1440.67 to 1760.04) | 1760.29 (1525.33 to 1770.54) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| sorted list, binary search | 11.12 (6.67 to 11.12) | 21.54 (12.33 to 28.42) | 0.01 (0.01 to 0.01) | 0.00 to 0.01 | 0.01 (0.01 to 0.02) |
| B-tree, search | 21.17 (19.12 to 21.62) | 43.21 (40.54 to 63.79) | 0.01 (0.01 to 0.01) | 0.01 to 0.01 | 0.03 (0.03 to 0.04) |
| B-tree (persistent), search | 88.75 (86.54 to 89.75) | 140.88 (116.96 to 168.96) | 0.05 (0.05 to 0.05) | 0.05 to 0.06 | 0.09 (0.08 to 0.10) |
| persistent B-tree, newest only | 2.79 (1.67 to 2.79) | 3.21 (2.96 to 10.42) | 0.00 (0.00 to 0.00) | 0.00 to 0.00 | 0.00 (0.00 to 0.01) |

9 rounds, load average 36 (36 to 36). Brackets hold the middle half of the rounds.

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| plain list | 1.25 (1.21 to 1.25) | 2.38 (2.38 to 2.42) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| B-tree | 0.08 (0.08 to 0.08) | 0.25 (0.21 to 0.33) | 0.07 (0.07 to 0.07) | 0.06 to 0.07 | 0.11 (0.09 to 0.13) |
| persistent B-tree | 0.12 (0.12 to 0.12) | 0.38 (0.33 to 0.46) | 0.10 (0.10 to 0.10) | 0.07 to 0.11 | 0.15 (0.14 to 0.19) |

9 rounds, load average 36 (34 to 36). Brackets hold the middle half of the rounds.

What that means for whole writes, with 10,000 branches:

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| the improved version | 9.67 (5.25 to 10.50) | 44.54 (34.96 to 51.29) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| the same again | 9.08 (5.38 to 10.67) | 46.08 (35.83 to 57.88) | 0.98 (0.95 to 1.01) | 0.91 to 1.13 | 1.08 (0.91 to 1.18) |
| moments searched | 8.83 (5.62 to 10.46) | 45.54 (37.54 to 52.67) | 1.02 (0.97 to 1.05) | 0.88 to 1.08 | 1.02 (0.88 to 1.22) |
| moments in a plain list | 13.00 (10.00 to 14.33) | 53.08 (43.00 to 69.17) | 1.48 (1.36 to 1.82) | 1.17 to 2.18 | 1.30 (1.12 to 1.49) |
| past_order as in the plan | 8.96 (5.67 to 10.54) | 47.08 (31.08 to 52.46) | 0.99 (0.97 to 1.03) | 0.91 to 1.20 | 1.01 (0.90 to 1.15) |
| no past_order (not correct, a bound) | 8.25 (5.25 to 10.25) | 45.00 (35.96 to 51.25) | 1.01 (0.90 to 1.06) | 0.77 to 1.11 | 0.98 (0.83 to 1.26) |

25 rounds, load average 53 (51 to 89). Brackets hold the middle half of the rounds.

A plain list makes such writes about 1.5 times as slow with 10,000 branches, and 8% slower with 1,000. Between "newest" and "searched" there's **no difference** in whole writes. I'd take "newest" because it's simpler, not because it's faster.

## What to change in the design

Each was measured against the version without it, on the same work, taking turns. All of them pass the model test.

| Change | Without | With | What it costs |
|---|---|---|---|
| 1. Compare with the newest live moment instead of going through a list | Writes that save nothing: 1.48 to 1.59 with 10,000 branches, 1.08 with 1,000 | 1.00 | Nothing found |
| 2. Remember the last LSN of each tenant and of its last kept value, and leave out levels and `past` lookups that can't matter | 16 fresh levels: row 5.16, range 5.16 | 1.08, 1.03 | One number to keep up, and it has to be raised before the write is visible |
| 3. When a write saves an old value, note its place in the new value | Edited parent: row 2.18, range 2.45 | 1.56, 1.74 | 8 bytes in such values. No difference in write time |
| 4. When an index entry comes from `past`, look for its row there first | Moved parent: range 1.82 | 1.04 | Nothing found. For edited rows there's no gain |
| 5. Step over 64 old versions, then jump | 1,000 versions, index alone: 128 to 130 | 30 to 39 | With 100 versions: no gain, no loss. Jumping after 8 instead does better with 1,000 versions (15 to 26) and worse with 100 (up to 22 instead of 14) |
| 6. File an old value under the newest moment that needs it, plus one, instead of the LSN it was replaced at | 100 versions, changes 2 to 5 only: row 8.8 for the oldest branch, 8.7 for the middle one, 2.1 for the newest | 2.8, 2.7, 2.2 | Can't be used while history is on. No difference for ranges, or with one old version |
| 7a. Sort `past_order` by the newest moment that needs the value | Deleting 200 branches, newest first: 10,000,000 lines read, 1,539 ms | 50,000 lines, 311 ms | Edits that keep a value take about 5% longer. For moves it's within the noise. Deleting oldest first is no faster |
| 7b. Clean up beside the commit thread, from a snapshot | Longest write 194 to 197 ms | 4 to 8 ms | Clean-up of one branch takes 206 to 236 ms instead of 180 to 193, and the spreads overlap |

Together they cost the writes nothing I could measure against the plain design (1,000 branches):

| Variant | Median, µs | 99th, µs | Median against the first line | Every round | 99th against the first line |
|---|---|---|---|---|---|
| the plan as worded | 13.33 (11.62 to 14.50) | 50.46 (38.75 to 83.92) | 1.00 (1.00 to 1.00) | 1.00 to 1.00 | 1.00 (1.00 to 1.00) |
| the same again | 13.62 (11.88 to 14.21) | 46.46 (38.67 to 58.12) | 1.00 (0.98 to 1.04) | 0.93 to 1.10 | 0.90 (0.69 to 1.19) |
| plan, newest moment only | 13.12 (11.71 to 13.88) | 51.17 (41.12 to 82.62) | 0.99 (0.96 to 1.01) | 0.89 to 1.06 | 0.91 (0.75 to 1.15) |
| plan, newest moment only, number of the old value noted | 13.62 (11.96 to 14.50) | 45.83 (37.46 to 60.75) | 1.01 (0.96 to 1.05) | 0.91 to 1.17 | 0.91 (0.72 to 1.12) |
| improved | 14.12 (12.58 to 14.67) | 55.00 (40.21 to 75.42) | 1.04 (1.00 to 1.11) | 0.93 to 1.18 | 1.04 (0.76 to 1.14) |
| improved, number not noted | 13.88 (12.54 to 14.62) | 58.92 (39.29 to 71.71) | 1.05 (0.99 to 1.07) | 0.90 to 1.22 | 0.94 (0.79 to 1.30) |

25 rounds, load average 42 (40 to 49). Brackets hold the middle half of the rounds.

Disk use is the same too: 27.4 MB against 27.7 MB for `past` and `past_order` after a full rewrite, see `results/mem-plain.txt`.

Storing `past` for point reads (a hash index, blocks held in memory, 1 KB blocks) didn't help: `results/before-by-moment/b2-tuned.txt`.

If only two are taken, take 2 and 3. Without them B2 fails even with one old version.

## Where the plan is wrong, unclear or silent

Line numbers are in `storage-core-plan.md`.

**Wrong**

1. **History isn't a moment on the list** (line 199). Someone can read any moment since its reach, so every value replaced after it has to be kept. Treated as one moment, history reads give wrong rows.
2. **`past_order` can't list only the table and row key** (line 104). An index entry lives longer than the version of the row it came with, so it needs a line of its own, with the area. Otherwise old index entries and unique values are never freed.
3. **`past_order` doesn't answer "what changed since this branch started?"** by itself (line 199). Rows added since then replaced nothing, so they have no line.
4. **Its order makes deleting branches slow** when many are alive (change 7).

**Unclear, and I chose**

5. **"Lies between"** has to mean: a value written at w and replaced at r is kept if a live moment m has w ≤ m < r.
6. **Whether starting a branch uses up an LSN.** Both ways work and both are tested. Without one, several branches can start at the same moment, so moments need a count.
7. **A branch of a branch** reads its grandparent at the earlier of the two starting moments, not at its own. The same goes for a read at an older moment inside a branch.
8. **The last value of a deleted row.** Keep at most one, and only while an older one is kept. Clean-up needs the rule as well: freeing one value can make another the "last" one, or end the need for it. Putting the row back ends it too. My first version leaked values in three ways here.

**Missing**

9. Keys need an encoding in which no key is the start of another, row keys included. Otherwise two rows mix in `past`.
10. "Absent here" values have to go to `past` themselves when something replaces them and a branch of that branch still needs them.
11. When a branch that has branches of its own first writes a row it had only inherited, `past` needs a marker saying "inherited until now". Without it the last version of a deleted row can't be found.
12. The current value and `past` have to be read from one snapshot of the store.
13. Only one clean-up may run in a tenant at a time, and it has to start again safely after a restart. Where it runs isn't said either, and it shouldn't be the commit thread.
14. A parent that was deleted but still has branches keeps its newest values, although no branch can see them. They're freed only with the parent.

**About fjall 3.1.13, only read in its source**

- Old versions of a key are dropped in a compaction only up to a watermark. It moves after 10,000 closed snapshots, or when a write buffer is swapped while no snapshot is open. In a quiet database, space can come back late.
- A plain `batch.commit()` leaves data in an 8 KB buffer inside the program, so a crash of the program would lose it. `soon` needs `PersistMode::Buffer`, which is what I used.
- Dropping a whole key range at once exists in its `lsm-tree` crate, but fjall doesn't offer it. It might make deleting a branch's own rows cheaper, which is **not measured**.

## Not tested

- redb, Linux, and data larger than memory.
- Flushed writes, power cuts and several transactions in one flush.
- Staged imports and layers, links, plugin data, time series blocks.
- Access rules themselves. Only finding the last version of a deleted row is tested.
- Merging, bringing a branch up to date, turning one into a full copy, starting a branch at an older moment.
- Reading many branches from many threads at once, for speed. The test with threads checks answers only.
- Reads inside a parent that was deleted but still has branches.
- How long fjall needs to give space back without a forced compaction.
- Rows of other sizes. All of them have about 200 bytes of data, one ordinary index and one unique index.

## How to repeat it

```
cargo build --release
./check.sh                  # every correctness run, about 15 minutes, no lock needed
./run.sh                    # every benchmark; takes the shared lock for at most about 100 seconds at a time
./run.sh b1 b1f b1c         # only some: b1, b1f (choices), b1c (cost), b2, filing, b3 (with B4 and moments), b6, mem, memplain
./fill.py                   # puts the tables from results/ into this file
./target/release/branches b2 --case versions      # one case: fresh few many edited moved versions versions1000 filing tuned
./target/release/branches mutants --seeds 100 --steps 400
```

I started the groups one after another, not with a single `./run.sh`. Between them I added benchmark variants and one switch, `note_prev`, which is on in both versions unless a table says otherwise. The correctness runs above used the final engine code.

Full tables, with every round's range for the 99th percentile too, are in `results/`. `results/b1-first-attempt.txt` and `results/before-by-moment/` are earlier runs. In the first one, the "nothing to keep" moves did keep values, and in the second, every variant read the same rows, so later variants found them warm. I replaced both and only the tuning experiment is quoted from them.
