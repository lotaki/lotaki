#!/bin/bash
# s2.sh <tag> [threads] [random per point] : every power-cut test. Results in results/<tag>-s2-*.txt
cd "$(dirname "$0")"; T=$1; J=${2:-5}; R=${3:-6}; export SS=${SS:-ss}; O=results; [ -w $O ] || O=$WORK/results; mkdir -p $O; H=1:3/big
A=DDSDSDfDDDSDgDDhDcDDSSSDrDDmDSiDDSfDrtDDgDSmDSSrDhtD                      # everything by hand
B=DDSDSDDDDSDDDDDDSSSDDDSDDgDDDDDSSDDDDDSDDDDSSSDDDDDDgDDDSDDDDDDSDDDDDDSSD   # small limits: checkpoints, new segments and deletions happen by themselves
rec() { ./rec.sh "$@"; }                                                          # name engine rules hist script end
cut() { ./fast.sh $SS cuts $2 $3 $WORK/rec-$1/log $H $4 $J $5 ${7:-1} $6; }              # name engine rules random folders [flushes to ignore] [carry on]
out() { local n=$1; [ -n "$ONLY" ] && [[ ! $n =~ $ONLY ]] && return; shift; [ -s $O/$T-s2-$n.txt ] && grep -q ^done $O/$T-s2-$n.txt && return; { echo "$*"; "$@"; echo done; } > $O/$T-s2-$n.txt 2>&1; }
hand() { rec $1 $1 - $H $A close; for m in any ordered journaled; do cut $1 $1 - $R $m; done; }
auto() { rec $1auto $1 - $H $B crash; cut $1auto $1 - $R any; }
double() { rec $1d $1 - $H $A crash; rm -rf $WORK/sv$1; mkdir -p $WORK/sv$1; SAVE_EVERY=${EV:-300} SAVE_DIR=$WORK/sv$1 cut $1d $1 - 2 any > /dev/null; ./double.sh $1 - $WORK/sv$1; }
ctl() { local e=$1 w=$2 o=$3 s=$4 d=$5; echo "## CONTROL $d"; rec c$e$w $e $w $H $s close; cut c$e$w $e $o 2 any; }
out L hand L; out R hand R; out l-auto auto l; out r-auto auto r; out L-double double L; out R-double double R
for e in L R; do out $e-ctl-N ctl $e N - $A "disk saves don't flush the log"; out $e-ctl-W ctl $e W - DDSSSfDDSShDDSSiDSSf "the log isn't flushed before the tables"; out $e-ctl-T ctl $e T - DDDrDDDrtDDDrDtDD "segments deleted before the tables are durable"; done
out l-ctl-P ctl l P - $B "segments deleted once a memtable is sealed, not once its table is on the disk"
