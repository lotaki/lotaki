#!/bin/bash
# mac.sh : the smaller run of S1 to S3 on macOS, one thread
cd "$(dirname "$0")"; export WORK=$PWD/tmp SS=$PWD/target/release/ss-mac J=1; cp target/release/ss $SS; mkdir -p tmp; H=1:3/small; A=DDDDDDfDDDDDDhDDrDDDcDDfDDDDhDDDDDD; C=DDSDfDDrDDhDDSfrtDmDDgDD
o() { local n=$1; shift; [ -s results/macA-$n.txt ] && grep -aq ^done results/macA-$n.txt && return; { echo "$*"; "$@"; echo done; } > results/macA-$n.txt 2>&1; }
cuts() { ./rec.sh m$1 $1 - $H $C crash; SAMPLE=$2 ./fast.sh $SS cuts $1 - $WORK/rec-m$1/log $H 1 1 any 1; }
o s1-L ./fast.sh $SS damage L - $H $A crash 1 41; o s1-R ./fast.sh $SS damage R - $H $A crash 1 211
o s2-L cuts L 2; o s2-R cuts R 2
for e in L R; do o kill-$e $SS kill $e - DDSSSDSS 60; o kill-soon-$e $SS kill $e - S 60; done
for e in L R; do REACT="again reopen" KEEP=keep ./s3.sh macA $e - DDSfDrDtDm; done
echo mac done
