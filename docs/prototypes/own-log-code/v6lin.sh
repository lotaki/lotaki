#!/bin/bash
# v6lin.sh build | run <rounds> | clean : 6 million cards (3 GB and more) in 1 GB of memory: 64 writers, 3 readers, and one reader that stays at an old moment for the middle third of every second run
cd "$(dirname "$0")"; N=6000000; f() { case $1 in L|R) echo own;; *) echo lsn+mix;; esac; }
dr() { local m=$1 n=$2; shift 2; docker run --rm --name lotaki-proto-own-log-$n --memory $m --memory-swap $m --cpus ${CPUS:-3} -v $PWD/linux-bin:/b:ro -v lotaki-proto-own-log-vol:/data rust:1.95-slim-bookworm sh -c '/b/speed "$@"; E=$?; echo "{\"cmd\":\"exit\",\"code\":$E,\"events\":\"$(tr "\n" " " < /sys/fs/cgroup/memory.events)\"}"' sh "$@"; }
case $1 in
build) for e in ${ONLY:-L R fjall redb2}; do dr 3g build build --engine $e --dir /data/$e --fmt $(f $e) --cards $N; done;;
run) for r in $(seq $2); do for s in 1 0; do [ $s = 0 ] && [ $r -gt 2 ] && continue; for e in ${ONLY:-L R fjall redb2}; do mkdir -p results/v6; ./lock.sh bash -c "$(declare -f dr); cd $PWD; dr 1g stress stress --engine $e --dir /data/$e --fmt $(f $e) --cards $N --cache 128 --journal-max 128 --secs ${SECS:-75} --snapshot $s --label s$s $MORE" > results/v6/$e-s$s-r$r$TAG.jsonl 2>&1; tail -2 results/v6/$e-s$s-r$r$TAG.jsonl | cut -c1-400; done; done; done;;
clean) docker volume rm lotaki-proto-own-log-vol;;
esac
