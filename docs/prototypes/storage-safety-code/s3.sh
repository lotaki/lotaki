#!/bin/bash
# s3.sh <engine> <opts> <script> : every flush of the run fails once, for each way of reacting
for r in ${REACT:-again crash naive copy rebuild newfiles poisoned}; do [ $1 = redb ] && [ $r = copy ] && continue; for k in ${KEEP:-keep drop}; do ./fast.sh ${SS:-ss} flushfail $1 $2 1:3/small $3 $r $k ${J:-5} $PWD/rec/librec.$([ $(uname) = Darwin ] && echo dylib || echo so); done; done
