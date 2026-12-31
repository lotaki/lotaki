#!/bin/bash
# Growth again with 250,000 moves, three rounds, engines and snapshot settings alternating, each run under the lock.
cd "$(dirname "$0")"; while pgrep -f "bash ./rest3.sh" >/dev/null; do sleep 3; done
for r in 1 2 3; do for h in 0 1; do for e in fjall redb2; do ./lock.sh ./churn.sh $e $h 250000; mv results/churn-$e-$h.jsonl results/churn250-$e-$h-r$r.jsonl; done; done; done
