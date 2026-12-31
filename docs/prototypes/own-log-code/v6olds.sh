#!/bin/bash
# v6olds.sh build | run <from> <to> | verify | clean : V6 again with an old moment held, in turns, on fresh data.
# L16: 16 MB memtables, replaced values read ahead by a few threads. LY16: the same, read one by one in the writer. L64: 64 MB memtables. fjall
cd "$(dirname "$0")"; N=6000000; C=lotaki-proto-own-log-stress; A=("L16 L own --memtable 16" "LY16 L own --memtable 16 --rules Y" "L64 L own" "fjall fjall lsn+mix")
dr() { local m=$1 n=$2; shift 2; docker run --rm --name lotaki-proto-own-log-$n --memory $m --memory-swap $m --cpus 3 -v $PWD/linux-bin:/b:ro -v lotaki-proto-own-log-vol:/data rust:1.95-slim-bookworm sh -c '/b/speed "$@"; E=$?; echo "{\"cmd\":\"exit\",\"code\":$E,\"events\":\"$(tr "\n" " " < /sys/fs/cgroup/memory.events)\"}"' sh "$@"; }
gone() { for i in $(seq 40); do [ -z "$(docker ps -aq --filter name=^/$C\$)" ] && return; sleep 0.5; done; docker rm -f $C; sleep 1; }
case $1 in
build) for x in "${A[@]}"; do set -- $x; dr 3g build build --engine $2 --dir /data/$1 --fmt $3 --cards $N; done; echo built;;
run) mkdir -p results/v6olds; for r in $(seq $2 $3); do for i in 0 1 2 3; do x=(${A[$(((i + r) % 4))]}); gone; ./lock.sh bash -c "$(declare -f dr); cd $PWD; dr 1g stress stress --engine ${x[1]} --dir /data/${x[0]} --fmt ${x[2]} --cards $N --cache 128 --journal-max 128 --secs 75 --snapshot 1 --label ${x[0]} ${x[*]:3}" > results/v6olds/${x[0]}-r$r.jsonl 2>&1; done; done; gone; echo ran;;
verify) for x in "${A[@]}"; do set -- $x; dr 3g verify verify --engine $2 --dir /data/$1 --fmt $3 --cards $N; done; echo verified;;
clean) docker volume rm lotaki-proto-own-log-vol;;
esac
