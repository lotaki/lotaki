#!/bin/bash
# ctl.sh <tag> [threads] : the controls for the damage tests, files of another history, damage while open, killed processes. Results in results/<tag>-ctl-*.txt
cd "$(dirname "$0")"; T=$1; J=${2:-5}; O=results; [ -w $O ] || O=$WORK/results; mkdir -p $O; A=DDDDDDfDDDDDDhDDrDDDcDDfDDDDhDDDDDD; H=1:3/small; S=${SS:-ss}
out() { local n=$1; [ -n "$ONLY" ] && [[ ! $n =~ $ONLY ]] && return; shift; [ -s $O/$T-ctl-$n.txt ] && grep -aq ^done $O/$T-ctl-$n.txt && return; { echo "$*"; "$@"; echo done; } > $O/$T-ctl-$n.txt 2>&1; }
dam() { ./fast.sh $S damage "$@"; }
out L-version dam L -,C $H $A crash $J 1 /v; out L-pointer dam L -,C $H $A crash $J 1 current
for e in L R; do out $e-flushed-note dam $e -,F $H $A crash $J 1 2.log; MAKE=B out $e-blocks dam $e - $H $A crash $J 1 2.log; out $e-swap ./fast.sh $S swap $e -,H; done
out L-values dam L -,V $H $A crash $J 5 tables/row; out R-blocksums dam R -,S,SV,V $H $A crash $J 31 tables/db
out L-live ./fast.sh $S live L -,V $H $A 3; out R-live ./fast.sh $S live R -,S,V $H $A 97
for e in L R l r; do out $e-kill $S kill $e - DDSSSDSS 300; out $e-kill-soon $S kill $e - S 300; done
