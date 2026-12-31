#!/bin/bash
# final.sh <tag> <threads> <part> : every safety test on the final configuration. PLUS says which: X is F, XM is F2. Runs in the container (see lfinal.sh). Parts: s1 s2 s3 ctl full kill two model
cd "$(dirname "$0")"; T=$1; J=$2; P0=$3; export SS=ss ENGS=L; O=$WORK/results; mkdir -p $O; H=1:3/small; A=DDDDDDfDDDDDDhDDrDDDcDDfDDDDhDDDDDD; C=DDSDfDDrDDhDDSDcDDSfrtDmDDgDDiD; B=DDSDSDDDDSDDDDDDSSSDDDSDDgDDDDDSSDDDDD; R=$PWD/rec/librec.so
out() { local n=$1; shift; [ -s $O/$T-$n.txt ] && grep -aq ^done $O/$T-$n.txt && return; { echo "$*"; "$@"; echo done; } > $O/$T-$n.txt 2>&1; }
case $3 in
s1) ./s1.sh $T ${STEP:-1} $J;;
s2) ONLY='^(L|l-auto|L-double|L-ctl-N|L-ctl-W|L-ctl-T|l-ctl-P)$' ./s2.sh $T $J 6; d() { ./rec.sh cLD$1 L $1 1:3/big DDSDhDDSiDDhDSDiDD close; ./fast.sh $SS cuts L $1 $WORK/rec-cLD$1/log 1:3/big 2 $J any 1; }; out s2-L-ctl-D-with d -; out s2-L-ctl-D d D;;
s3) export J; ./s3.sh $T L - $C; mv $O/$T-s3-L.txt $O/$T-s3-hand.txt; ./s3.sh $T l - $B; mv $O/$T-s3-l.txt $O/$T-s3-threads.txt; REACT=again ./s3.sh $T L E $C -ctl-E; REACT=reopen ./s3.sh $T L R $C -ctl-R; REACT="crash reopen" ./s3.sh $T L O $C -ctl-O;;
ctl) ONLY='^L-(version|pointer|flushed-note|blocks|values)$' ./ctl.sh $T $J; out ctl-L-tails ./fast.sh $SS damage L -,I $H $A crash $J 1 /tables/; out ctl-L-swap ./fast.sh $SS swap L -,A,H; CACHE=0 out ctl-L-live ./fast.sh $SS live L -,V $H $A 3;;
kill) for e in L l; do n=hand; [ $e = l ] && n=threads; out kill-$n $SS kill $e - DDSSSDSS 300; out kill-soon-$n $SS kill $e - S 300; done; out kill-ctl-5 $SS kill L 5 S 50;;
full) for k in 2 3 4 5; do out full-hand-$k $SS full L - $H $C $k $J $R; out full-threads-$k $SS full l - $H $B $k $J $R; done; for r in 3 4; do out full-ctl-$r $SS full L $r $H $C 3 $J $R; done
  for e in L l; do n=hand; [ $e = l ] && n=threads; for s in 1 2 3; do out full-real-$n-$s $SS real $e - /small ${ROUNDS:-300} $s; rm -rf /small/*; done; done;;
two) export WORK; mkdir -p $WORK; out two ./two.sh 10;;
model) for x in refuse l_inline l_threads l_full l_readers f f2 f2_inline f2_readers f2_short; do for s in 61 71; do SEED=$s out model-$x-$s /p/linux-bin/model --exact $x --test-threads 1 --nocapture; done; done; for x in "f2 G" "f G" "f2_readers G" "l_readers K" "refuse U"; do set -- $x; RULES=$2 out model-$1-ctl-$2 /p/linux-bin/model --exact $1 --test-threads 1 --nocapture; done; out model-gate /p/linux-bin/unit --test-threads 1 --nocapture;;
esac; rm -rf $WORK/[0-9]* $WORK/rec-* $WORK/sv*; echo $P0 finished
