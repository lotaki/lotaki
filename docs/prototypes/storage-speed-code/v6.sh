#!/bin/bash
# V6: 6 million cards (3.0 to 3.8 GB of files) in 1 GB of memory: 64 writers, 3 readers, compaction, and a snapshot held for the middle third of every second run.
cd "$(dirname "$0")"; A="--cards 6000000 --fmt lsn+mix"
docker run --rm --name lotaki-proto-storage-speed-copy --memory 1g --cpus 2 -v lotaki-proto-storage-speed-vol:/data lotaki-proto-storage-speed:1 sh -c 'mkdir -p /data/probe-dir; for e in fjall redb2; do [ -d /data/base-$e ] && mv /data/base-$e /data/work-$e; done; du -sm /data/*'
for r in ${RUNS:-1 2 3 4 5}; do ./lock.sh ./linux.sh 1g stress disk --dir /data/probe-dir --secs 45 > results/v6-diskalone-r$r.jsonl 2>&1; for snap in 0 1; do for e in fjall redb2; do
  ./lock.sh ./linux.sh 1g stress stress --engine $e --dir /data/work-$e $A --cache 128 --secs 90 --snapshot $snap --label "run $r snapshot $snap" > results/v6-$e-s$snap-r$r.jsonl 2>&1
done; done; done
for e in fjall redb2; do ./linux.sh 1g check verify --engine $e --dir /data/work-$e $A --cache 128 > results/v6-$e-check.jsonl 2>&1; done
# control: redb's default cache of 1 GB cannot fit in 1 GB
./lock.sh ./linux.sh 1g stress stress --engine redb2 --dir /data/work-redb2 $A --cache 1024 --secs 90 --label "control: 1 GB cache" > results/v6-control.jsonl 2>&1
