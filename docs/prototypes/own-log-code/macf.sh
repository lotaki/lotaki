#!/bin/bash
# macf.sh <letters> [threads] : S1 to S3, kills, the full disk and two lanes on macOS, as a sample, for the final configuration
cd "$(dirname "$0")"; export PLUS=$1 WORK=$PWD/tmp SS=$PWD/target/release/ss-mac J=${2:-2}; cp target/release/ss $SS; O=results/final; mkdir -p tmp $O; H=1:3/small; A=DDDDDDfDDDDDDhDDrDDDcDDfDDDDhDDDDDD; C=DDSDfDDrDDhDDSfrtDmDDgDD; B=DDSDSDDDDSDDDDDDSSSDDDSDDgDDDDDSSDDDDD; R=$PWD/rec/librec.dylib
o() { local n=$1; shift; [ -s $O/mac-$n.txt ] && grep -aq ^done $O/mac-$n.txt && return; { echo "$*"; "$@"; echo done; } > $O/mac-$n.txt 2>&1; }
cuts() { ./rec.sh m$1 $1 - $H $2 crash; SAMPLE=$3 ./fast.sh $SS cuts $1 - $WORK/rec-m$1/log $H 1 $J any 1; }
o s1 ./fast.sh $SS damage L - $H $A crash $J 41; o s2-hand cuts L $C 2; o s2-threads cuts l $B 4
o kill-hand $SS kill L - DDSSSDSS 60; o kill-threads $SS kill l - DDSSSDSS 60; o kill-soon-threads $SS kill l - S 60; o kill-ctl-5 $SS kill L 5 S 30
REACT="again reopen" KEEP=keep ./s3.sh macF L - DDSfDrDtDm; mv results/macF-s3-L.txt $O/mac-s3-hand.txt
for k in 2 3 4; do o full-$k $SS full L - $H $C $k $J $R; done; o two ./two.sh 3
for x in f f2 f2_inline f2_readers f2_short refuse; do SEED=81 o model-$x ./t.sh $x; done; for x in "f2 G" "f2_readers G" "refuse U"; do o "model-ctl-${x// /-}" ./t.sh $x; done
rm -rf $WORK/[0-9]* $WORK/rec-*; echo mac done
