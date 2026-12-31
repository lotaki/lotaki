#!/bin/bash
# s3.sh <tag> <engine> <rules> <script> [name] : every flush of the run fails once, for each way of reacting
cd "$(dirname "$0")"; O=results; [ -w $O ] || O=$WORK/results; mkdir -p $O; { for r in ${REACT:-again crash reopen}; do for k in ${KEEP:-keep drop}; do ./fast.sh ${SS:-ss} flushfail $2 "$3" 1:3/small $4 $r $k ${J:-5} $PWD/rec/librec.$([ $(uname) = Darwin ] && echo dylib || echo so); done; done; echo done; } > $O/$1-s3-$2${5}.txt 2>&1
