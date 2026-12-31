#!/bin/bash
# q.sh <rounds> : opening variant R after a kill when its checkpoints were made without quick repair (rule Q left out)
cd "$(dirname "$0")"; rm -rf runs/x-Q; cp -c -R data/R runs/x-Q; ./sp crash --engine R --dir runs/x-Q --fmt own --cards 1000000 --every 16 --journal-mb 15 --at-least 100000 --rules Q
for r in $(seq $1); do for x in R16 Q; do rm -rf runs/o-q; cp -c -R runs/x-$x runs/o-q; ./lock.sh ./sp open --dir runs/o-q --label $x --cards 1000000 --engine R --fmt own --every 16 >> results/q.jsonl 2>> results/q.err; done; done; rm -rf runs/o-q runs/x-Q
