#!/bin/bash
# How often the container VM's disk stalls with no engine running at all.
cd "$(dirname "$0")"; for r in 5 6 7 8; do ./lock.sh ./linux.sh 1g stress disk --dir /data/probe-dir --secs 100 > results/v6-diskalone-r$r.jsonl 2>&1; done
