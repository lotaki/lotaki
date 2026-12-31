#!/bin/bash
# v5-open.sh <size suffix> <cards> <rounds> [file] : opens a fresh copy of each killed state in turn, checks included
cd "$(dirname "$0")"; S=$1; N=$2; A=(${ONLY:-L Lfull R R16 fjall redb2}); for r in $(seq $3); do for i in ${!A[@]}; do x=${A[$(((i + r) % ${#A[@]}))]}; rm -rf runs/o-${4:-v5$S}; cp -c -R runs/x-$x$S runs/o-${4:-v5$S}
case $x in L) a="--engine L --fmt own";; Lfull) a="--engine L --fmt own --full 1";; R) a="--engine R --fmt own";; R16) a="--engine R --fmt own --every 16";; fjall) a="--engine fjall --fmt lsn+mix --journal-max 128";; redb2) a="--engine redb2 --fmt lsn+mix --integrity 1";; esac
./lock.sh ./sp open --dir runs/o-${4:-v5$S} --label $x --cards $N $a >> results/${4:-v5$S}.jsonl 2>> results/v5.err; done; done; rm -rf runs/o-${4:-v5$S}
