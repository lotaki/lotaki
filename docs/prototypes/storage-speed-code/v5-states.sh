#!/bin/bash
# usage: v5-states.sh cards tag       Makes the databases V5 opens: killed with SIGKILL during writes, and closed cleanly.
cd "$(dirname "$0")"; N=$1; T=$2; F=lsn+mix; S=target/release/speed; mkdir -p data/v5
if [ $T = 1m ]; then BF=data/r1-fjall-$F; BR=data/r1-redb1-$F; else BF=data/v5/$T-fjall-base; BR=data/v5/$T-redb-base; $S build --engine fjall --dir $BF --cards $N --fmt $F --cache 1024; $S build --engine redb2 --dir $BR --cards $N --fmt $F --cache 1024; fi
for j in ${JOURNALS:-10 64 256 500}; do cp -c -R $BF data/v5/$T-fjall-j$j; $S crash --engine fjall --dir data/v5/$T-fjall-j$j --fmt $F --cards $N --journal-mb $j; done
cp -c -R $BR data/v5/$T-redb2-killed; $S crash --engine redb2 --dir data/v5/$T-redb2-killed --fmt $F --cards $N --moves 200000
cp -c -R data/v5/$T-redb2-killed data/v5/$T-redb2-clean; $S open --engine redb2 --dir data/v5/$T-redb2-clean --fmt $F --cards $N --verify 1 --label "states: reopen after the kill"
cp -c -R data/v5/$T-fjall-j64 data/v5/$T-fjall-clean; $S open --engine fjall --dir data/v5/$T-fjall-clean --fmt $F --cards $N --verify 1 --label "states: reopen after the kill"
