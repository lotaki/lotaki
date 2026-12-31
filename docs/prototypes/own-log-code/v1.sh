#!/bin/bash
# v1.sh <write|read> <rounds of 100 s> : with and without checksum and LSN on each value, in each engine
cd "$(dirname "$0")"; mkdir -p results; C=""; for e in L R; do C="$C $e=$e,runs/v1-$e,own,n $e-bare=$e,runs/v1-$e-bare,none,n"; done; for e in fjall redb2; do C="$C $e=$e,runs/v1-$e,lsn+mix,nf $e-bare=$e,runs/v1-$e-bare,none,nf"; done
for r in $(seq $2); do for x in L R fjall redb2; do for b in "" -bare; do rm -rf runs/v1-$x$b; cp -c -R data/$x$b runs/v1-$x$b; done; done; ./lock.sh ./sp v1$1 --secs 80 --groups 10 $C >> results/v1-$1.jsonl 2>> results/v1.err; done; rm -rf runs/v1-*
