#!/bin/bash
# again.sh : the safety tests once more after the rule about the log's readers (A), and the controls that were missing (A, D, damage while open without a cache)
cd "$(dirname "$0")"; export SS=ss2; O=$WORK/results; H=1:3/small; J=${1:-3}; T=linuxA
out() { local n=$1; shift; [ -s $O/$T-$n.txt ] && grep -aq ^done $O/$T-$n.txt && return; { echo "$*"; "$@"; echo done; } > $O/$T-$n.txt 2>&1; }
for e in R L; do out ctl-$e-swap ./fast.sh $SS swap $e -,A,H; done
CACHE=0 out ctl-R-live ./fast.sh $SS live R -,S,SV $H DDDDDDfDDDDDDhDDrDDDcDDfDDDDhDDDDDD 43
d() { ./rec.sh cLD L D 1:3/big DDSDhDDSiDDhDSDiDD close; ./fast.sh $SS cuts L D $WORK/rec-cLD/log 1:3/big 2 $J any 1; }; dok() { ./rec.sh cLd L - 1:3/big DDSDhDDSiDDhDSDiDD close; ./fast.sh $SS cuts L - $WORK/rec-cLd/log 1:3/big 2 $J any 1; }
out s2-L-ctl-D d; out s2-L-ctl-D-with dok
./s2.sh $T $J 4; ./s1.sh $T 5 $J; echo again done
