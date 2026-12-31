#!/bin/bash
# v4.sh <rounds> : loads boards of 200 rows, first from a fresh copy that isn't in the system's cache (cold, 600 boards), then again (warm, 3000 boards), each variant in turn
cd "$(dirname "$0")"; A=(L R fjall redb2); for r in $(seq $1); do for i in 0 1 2 3; do x=${A[$(((i + r) % 4))]}; f=lsn+mix; case $x in L|R) f=own;; esac; rm -rf runs/b; cp -c -R data/$x runs/b
./lock.sh ./sp boards --engine $x --dir runs/b --fmt $f --loads 600 --seed $((r * 131)) --cache 64 | sed 's/"cmd"/"kind":"cold","cmd"/' >> results/v4.jsonl 2>> results/v4.err; ./lock.sh ./sp boards --engine $x --dir runs/b --fmt $f --loads 3000 --seed $((r * 131)) | sed 's/"cmd"/"kind":"warm","cmd"/' >> results/v4.jsonl 2>> results/v4.err; done; done; rm -rf runs/b
