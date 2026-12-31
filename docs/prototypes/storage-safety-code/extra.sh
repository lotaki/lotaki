#!/bin/bash
# extra.sh <tag> : process killed at random, damage while the database is open, a run with fjall's real 64 MB journals
cd "$(dirname "$0")"; T=$1; export SS=${SS:-ss}
out() { local n=$1; shift; [ -s results/$T-$n.done ] && return; { "$@"; } > results/$T-$n.txt 2>&1; echo ok > results/$T-$n.done; }
k() { for e in "fjall dstm" "redb i"; do for m in D S SD; do ./fast.sh $SS kill $e $m 60; done; done; }
l() { for e in "fjall dstm" "redb i"; do ./fast.sh $SS live $e 1:3/small DDDDDDDDDDDDDDDDfDDDDDDDDcDDFDDDDDDDD ${LSTEP:-1}; done; }
out kill k; [ $T = mac ] || out live l
