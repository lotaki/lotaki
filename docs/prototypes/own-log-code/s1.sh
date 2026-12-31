#!/bin/bash
# s1.sh <tag> [step] [threads] [only] : every damage test. Results in results/<tag>-s1-*.txt
cd "$(dirname "$0")"; T=$1; P=${2:-1}; J=${3:-5}; O=results; [ -w $O ] || O=$WORK/results; mkdir -p $O
one() { [ -n "$ONLY" ] && [[ ! $1 =~ $ONLY ]] && return; [ -s $O/$T-s1-$1.txt ] && grep -q ^done $O/$T-s1-$1.txt && return; { echo "damage $*"; ./fast.sh ${SS:-ss} damage $2 $3 $4 $5 $6 $J ${8:-$P} $7; echo done; } > $O/$T-s1-$1.txt 2>&1; }
A=DDDDDDfDDDDDDhDDrDDDcDDfDDDDhDDDDDD; M=DDDSSDgDfDDSSDgDDhDDrtDDDDmDSSSDDr
for e in ${ENGS:-L R}; do one $e-crash $e - 1:3/small $A crash; one $e-idle $e - 1:3/small ${A}m clean "" $((P * 5)); one $e-big $e - 1:3/big $A crash "" $((P * 11)); one $e-mixed $e - 1:5/small $M crash "" $((P * 5)); one $e-tablesonly $e - 1:3/small ${A}frt clean "" $((P * 5)); done
