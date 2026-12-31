#!/bin/bash
# usage: lane.sh out writers rounds ms [extra args]   One session under the lock, alternating the engines round by round.
cd "$(dirname "$0")"; O=$1; W=$2; R=$3; M=$4; shift 4; D=data/lane; F=lsn+mix
[ -d $D/redb2 ] || { mkdir -p $D; for e in fjall-plain fjall-safe fjall-x20; do cp -c -R data/r1-fjall-$F $D/$e; done; for e in redb1 redb2; do cp -c -R data/r1-redb1-$F $D/$e; done; }
C=(fjall-plain=fjall,$D/fjall-plain,$F fjall-safe=fjall,$D/fjall-safe,$F,fi redb1=redb1,$D/redb1,$F redb2=redb2,$D/redb2,$F); [ -n "$X20" ] && C+=(fjall-x20=fjall,$D/fjall-x20,$F,fix)
./lock.sh target/release/speed lane --cache 512 --writers $W --rounds $R --ms $M "$@" "${C[@]}" > results/$O.jsonl
