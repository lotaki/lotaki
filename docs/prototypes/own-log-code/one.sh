#!/bin/bash
# one.sh <name> <folder in the volume> <secs> <snapshot> [more] : one V6 run of L
cd "$(dirname "$0")"; n=$1 d=$2 s=$3 h=$4; shift 4; ./lock.sh docker run --rm --name lotaki-proto-own-log-stress --memory 1g --memory-swap 1g --cpus 4 -v $PWD/linux-bin:/b:ro -v lotaki-proto-own-log-vol:/data rust:1.95-slim-bookworm /b/speed stress --engine L --dir /data/$d --fmt own --cards 6000000 --cache 128 --secs $s --snapshot $h "$@" > results/v6olds/$n.jsonl 2>&1
