#!/bin/bash
# s2all.sh <tag> [threads] [random per point] : every power-cut test, results in results/<tag>-s2-*.txt. Kinds of flush: 1 fsync, 2 fdatasync, 3 F_FULLFSYNC, 4 F_BARRIERFSYNC
cd "$(dirname "$0")"; T=$1; J=${2:-5}; R=${3:-10}; export SS=${SS:-ss}
A=DDSDSDfDDDSDgDDfDcDDSSSDFDDSDDfDD; B=DDSDSDDDDSDDDDDDSSSDDDSDDDDDDDSSDDDDDIDD; H=1:3/big
rec() { ./rec.sh "$@"; }                                                        # name engine opts hist script end
cut() { ./fast.sh $SS cuts $2 $3 $WORK/rec-$1/log $H $4 $J $5 1 $6 $7; }                  # name engine opts random directories [flushes to ignore]
out() { local n=$1; shift; [ -s results/$T-s2-$n.done ] && return; { "$@"; } > results/$T-s2-$n.txt 2>&1; echo ok > results/$T-s2-$n.done; }
f1() { rec f fjall dstm $H $A close; cut f fjall d,dj,dstm $R any; }
f2() { rec g fjall dstmc $H $A crash; cut g fjall dstmc $R any; rm -rf $WORK/sv; mkdir -p $WORK/sv; SAVE_EVERY=1500 SAVE_DIR=$WORK/sv cut g fjall dstmc 2 any > /dev/null; ./double.sh fjall dstmc $WORK/sv; }
f3() { echo "## fjall creates the database itself, no copy"; rec h fjall stm $H $A close; for m in any ordered journaled; do cut h fjall stm 2 $m; done; echo "## and without LANE"; rec k fjall r $H DDSD close; for m in any ordered journaled; do cut k fjall r 2 $m; done; }
r1() { export SAMPLE=1; rec r redb i $H $B close; cut r redb -,i $R any; rm -rf $WORK/sv; mkdir -p $WORK/sv; SAVE_EVERY=300 SAVE_DIR=$WORK/sv cut r redb i 2 any > /dev/null; ./double.sh redb i $WORK/sv; }
r2() { rec s redb i1 $H $B crash; cut s redb 1,i1 $R any; }
r3() { echo "## redb creates the file in place"; rec t redb ir $H DDSD close; for m in any ordered journaled; do cut t redb ir 2 $m; done; }
c1() { echo "## CONTROL: disk saves don't flush"; rec u fjall dstmn $H $A close; cut u fjall dstm 1 any; rec v redb in $H $B close; cut v redb i 1 any
       echo "## CONTROL: every flush of a sound recording ignored"; cut f fjall dstm 1 any ${ALL:-12}; cut r redb i 1 any ${ALL:-12}; }
out fjall f1; out fjall-copy-double f2; out fjall-creation f3; out redb r1; out redb-onephase r2; out redb-creation r3; out controls c1
echo done > results/$T-s2.done
