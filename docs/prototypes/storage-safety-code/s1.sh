#!/bin/bash
# s1.sh <tag> [step] [threads] : every damage test, results in results/<tag>-s1-*.txt (tag linux or mac). Run it through lin.sh on Linux.
cd "$(dirname "$0")"; T=$1; P=${2:-1}; J=${3:-5}; SS=${SS:-ss}
one() { [ -s results/$T-s1-$1.done ] && return; ./fast.sh $SS damage $2 $3 $4 $5 $6 $J $P > results/$T-s1-$1.txt 2>&1; echo ok > results/$T-s1-$1.done; }
A=DDDDDDDDDDDDDDDDfDDDDDDDDcDDfDDDDDDDD       # flushed tables, a compaction, several journals
one redb-crash      redb  -,i      1:3/small DDDDDDDDDDDDDDDDDDDDDDDD   crash
one redb-idle       redb  -,i      1:3/small DDDDDDDDDDDDDDDDDDDDDDDDI  clean
one fjall-crash     fjall -,j,dstm      1:3/small $A                          crash
one fjall-idle      fjall j,dstm        1:3/small ${A}I                       clean
one fjall-idle-pad  fjall j,dstm        1:3/small ${A}P                       crash
one fjall-tables    fjall j,dstm        1:3/small DDDDDDDDDDFDDDDDDFcDDDDDDfDDDDDDF  clean
one fjall-soon      fjall j,dstm        1:3/small DDDDDDDSSSSSSSSDSSSSSSSSDSSI crash
MAKE=1 one redb-onephase redb -,i          1:3/small DDDDDDDDDDDDDDDDDDDDDDDD   crash
one redb-soon       redb  i             1:3/small DDDDDDDSSSSSSSSDSSSSSSSSDSSI crash
echo done > results/$T-s1.done
