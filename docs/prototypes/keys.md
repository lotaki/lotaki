# Prototype: key files

30 December 2026. A throwaway program for piece 0.5, written in Rust with `ring`. It isn't part of the engine. The marks below were written before the first run, and nobody but the author has checked the results yet.

## Marks
3 million keys, one for each run and person.

- K1. Opening: the first key can be used within 1 second, and the keys take under 100 MB of memory while nothing is used. Checking all of them afterwards may take longer.
- K2. 100 runs start at once with keys made ahead of time: 99th percentile under 10 ms, without a flush of their own in `keys`.
- K3. Destroying one key is answered after both copies are gone, in under 10 times the disk's own flush time. 100,000 keys that expired together are gone in under 10 seconds.
- K4. Changing the root key while keys are read and destroyed: under 60 seconds, and no reader waits more than 10 ms because of it.
- K5. A stop after any single step loses no key that wasn't destroyed, and a key whose destruction was answered can never be read again from either copy.
- K6. One damaged copy, any byte: the right key from the other copy. Both damaged: an error. Never a wrong key, and never "erased".

## Results

3 million keys on a busy laptop (load 34 to 200). The full output is in `keys-results/`, together with the program.

| | 250 keys a file | 1,000 | 4,000 |
|---|---|---|---|
| Files, both copies together | 338 MB | 337 MB | 336 MB |
| K1 opening, first key | 13 ms, 0.1 ms | 2 to 4 ms, 0.2 ms | 1 ms, 0.5 ms |
| Checking both copies of everything | 0.47 s | 0.11 to 0.17 s | 0.14 s |
| K2, 99th percentile | 2 ms | 1 to 6 ms | 5 ms |
| K3, destroying one | 19 ms | 17 to 20 ms | 14 ms |
| K3, 100,000 that expired together | 0.09 s | 0.02 to 0.03 s | 0.01 s |
| K4 with 16 threads | 126 s, **missed** | 33 s | 8 s |
| K4, 99th percentile of readers with 16 threads | 47 ms, **missed** | 47 ms, **missed** | 49 ms, **missed** |
| K4 with 4 threads | not run | 39 s, readers 1.2 ms, worst read 19 ms | not run |

- **K5 and K6 held:** 3,792 cases without a mistake. That's 120 stops and 3,672 damaged bytes. Two versions broken on purpose were caught, 8 and 1,224 times.
- **K4 isn't met to the letter.** "No reader waits more than 10 ms" was missed by the worst single read, 19 ms. Without a change under way the worst one took 51 ms, so on this machine the mark can't be told apart from noise. It has to be run again on a quiet one.
- **Chosen:** 1,000 keys a file, and four threads for changing the root key.

## What it doesn't show

- The memory in K1 was measured in the process that had just made the keys, so it says little.
- Stops were simulated between steps. Nobody pulled a plug, and Linux wasn't tried. Piece 1.12 does both.
- It ran on one laptop disk that was doing other things.
