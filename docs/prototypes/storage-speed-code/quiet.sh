#!/bin/bash
# The open marks again while the machine was quieter: V2, V3, then V6 on freshly built stores.
cd "$(dirname "$0")"
docker run --rm --name lotaki-proto-storage-speed-build --memory 4g --memory-swap 4g --cpus 4 -v lotaki-proto-storage-speed-vol:/data lotaki-proto-storage-speed:1 sh -c 'rm -rf /data/lane /data/work-fjall /data/work-redb2; speed build --engine fjall --dir /data/work-fjall --fmt lsn+mix --cards 6000000 --cache 512; speed build --engine redb2 --dir /data/work-redb2 --fmt lsn+mix --cards 6000000 --cache 512' > results/linux-build-2.jsonl 2>&1
while pgrep -f "bash ./churn-rounds.sh" >/dev/null; do sleep 3; done
X20=1 ./lane.sh lane-w1-d 1 6 2400
./lane.sh lane-w64-d 64 6 2400
./lane.sh lane-w64-read-b 64 5 2600 --readers 3
RUNS="5 6 7" ./v6.sh > results/v6-quiet.log 2>&1
