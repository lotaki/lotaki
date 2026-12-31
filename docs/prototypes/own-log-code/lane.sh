#!/bin/bash
# lane.sh <file> <writers> <ms per turn> <rounds per run> <runs> [more] : the four variants take turns, with the disk's own flush in every round. Fresh copies for every run
cd "$(dirname "$0")"; F=$1; W=$2; MS=$3; N=$4; for r in $(seq $5); do for x in L R fjall redb2; do rm -rf runs/ln-$x; cp -c -R data/$x runs/ln-$x; done
echo "{\"cmd\":\"run\",\"run\":\"$F-$r-$(date +%H%M%S)\"}" >> results/$F.jsonl; ./lock.sh ./sp lane --writers $W --ms $MS --rounds $N "${@:6}" L=L,runs/ln-L,own,i R=R,runs/ln-R,own,i fjall=fjall,runs/ln-fjall,lsn+mix,fipj redb2=redb2,runs/ln-redb2,lsn+mix, >> results/$F.jsonl 2>> results/$F.err; done; rm -rf runs/ln-*
