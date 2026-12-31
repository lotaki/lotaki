#!/bin/bash
# big.sh <tag> : fjall with its own 64 MB journal threshold. Eight 8 MB batches fill a journal, then small ones, flushes and a deleted journal.
cd "$(dirname "$0")"; export SS=${SS:-ss} FJALL_ROTATE_AT=64000000; S=BBBBBBBBDDfDDgDDFDDD
{ ./rec.sh big fjall dstmc 1:3/small $S close; $SS log $WORK/rec-big/log | grep "jnl" | grep "create\|delete\|rename"; $SS cuts fjall dstmc $WORK/rec-big/log 1:3/small 1 2 any 0
  ./fast.sh $SS damage fjall -,j,dstm 1:3/small BBBBBBBBDfDDDP crash 2 700001 0.jnl; } > results/$1-big.txt 2>&1; rm -rf $WORK/rec-big; echo ok > results/$1-big.done
