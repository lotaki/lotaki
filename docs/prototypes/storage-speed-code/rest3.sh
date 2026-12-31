#!/bin/bash
cd "$(dirname "$0")"; while pgrep -f "bash ./rest2.sh" >/dev/null; do sleep 3; done
./lock.sh ./boards.sh > results/boards-cold.jsonl 2> results/boards-cold.err
./disk-alone.sh
