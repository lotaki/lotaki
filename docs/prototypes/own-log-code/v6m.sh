#!/bin/bash
# v6f.sh build | run <folder in results> <from> <to> <secs> <hold from> <hold to> [more] | verify | clean : V6 of the final code. 6 million cards in 1 GB of memory, 64 writers, 3 readers, 3 cores.
# F: whole rows in the log, 16 MB memtables, replaced values in `past`. F2: the same, but old versions stay inside the engine. ONLY="F F2" picks some. <hold from> - : nobody holds a moment
cd "$(dirname "$0")"; N=6000000; C=lotaki-proto-own-log-stress; A=(${ONLY:-F F2 fjall})
args() { case $1 in F) echo "--engine L --fmt own --memtable 16 --full 1";; F2) echo "--engine L --fmt own --memtable 16 --full 1 --inside 1";; fjall) echo "--engine fjall --fmt lsn+mix --journal-max 128";; esac; }
dr() { local m=$1 n=$2; shift 2; docker run --rm -e MALLOC_ARENA_MAX=${ARENAS:-0} --name lotaki-proto-own-log-$n --memory $m --memory-swap $m --cpus 3 -v $PWD/linux-bin:/b:ro -v lotaki-proto-own-log-vol:/data rust:1.95-slim-bookworm sh -c '/b/speed "$@"; E=$?; echo "{\"cmd\":\"exit\",\"code\":$E,\"events\":\"$(tr "\n" " " < /sys/fs/cgroup/memory.events)\"}"' sh "$@"; }
gone() { for i in $(seq 40); do [ -z "$(docker ps -aq --filter name=^/$C\$)" ] && return; sleep 0.5; done; docker rm -f $C; sleep 1; }
case $1 in
build) for x in ${A[@]}; do dr 3g build build --dir /data/$x --cards $N $(args $x); done; echo built;;
run) O=results/$2; mkdir -p $O; H="--snapshot 1 --from $6 --to $7"; T=held; [ $6 = - ] && H="--snapshot 0" T=free; export LOCK_S=$(($5 + 43)); for r in $(seq $3 $4); do for i in ${!A[@]}; do x=${A[$(((i + r) % ${#A[@]}))]}; gone; ./lock.sh bash -c "$(declare -f dr); cd $PWD; dr 1g stress stress --dir /data/$x --cards $N --cache 128 --secs $5 $H --label $x $(args $x) ${*:8}" > $O/$x-$T-r$r.jsonl 2>&1; done; done; gone; echo ran;;
verify) for x in ${A[@]}; do dr 3g verify verify --dir /data/$x --cards $N $(args $x); done; echo verified;;
clean) docker volume rm lotaki-proto-own-log-vol;;
esac
