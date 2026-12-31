#!/bin/bash
cd "$(dirname "$0")"
RUNS="3 4" ./v6.sh > results/v6.log 2>&1
docker run --rm --name lotaki-proto-storage-speed-clean -v lotaki-proto-storage-speed-vol:/data lotaki-proto-storage-speed:1 sh -c 'rm -rf /data/work-fjall /data/work-redb2'
./linux-lane.sh > results/linux-lane.log 2>&1
