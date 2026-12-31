#!/bin/bash
# Memory while one snapshot is held: 750,000 moves in groups of 256, with and without the snapshot, engines alternating. Cache 64 MB. No memory limit, no trimming needed.
cd "$(dirname "$0")"; F=lsn+mix; D=/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/hold
for r in 1 2 3 4 5; do for h in 0 1; do rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/hold"; cp -c -R data/r1-fjall-$F $D
  ./lock.sh target3/release/speed churn --engine fjall --dir $D --fmt $F --cache 64 --group 1000 --nosync 1 --moves 1000000 --step 200000 --hold $h --label "hold=$h" > results/hold-fjall-$h-r$r.jsonl 2>&1; done; done
for h in 0 1; do rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/hold"; cp -c -R data/r1-redb1-$F $D
  ./lock.sh target3/release/speed churn --engine redb2 --dir $D --fmt $F --cache 64 --group 1000 --moves 200000 --step 50000 --hold $h --label "hold=$h" > results/hold-redb2-$h.jsonl 2>&1; done
rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/hold"
