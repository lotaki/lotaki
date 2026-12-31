#!/bin/bash
# v6.sh <file> <hold 0|1> <moves> <secs> [more] : one reader stays at an old moment while cards move, each variant in turn, on fresh copies
cd "$(dirname "$0")"; for x in ${ONLY:-L R fjall redb2}; do f=lsn+mix; case $x in L|R) f=own;; esac; rm -rf runs/h-$1; cp -c -R data/$x runs/h-$1; ./lock.sh ./sp held --engine $x --label $x --dir runs/h-$1 --fmt $f --hold $2 --moves $3 --secs $4 --journal-max 128 "${@:5}" >> results/$1.jsonl 2>> results/$1.err; done; rm -rf runs/h-$1
