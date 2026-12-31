#!/bin/bash
cd "$(dirname "$0")"; until grep -q '"cmd":"exit"' results/sj-mem-128-r2.jsonl 2>/dev/null; do sleep 1; done; pkill -f "bash ./small-journal.sh"; sleep 3; ./arena.sh
