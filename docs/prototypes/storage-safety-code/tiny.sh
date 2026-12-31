#!/bin/bash
# tiny.sh <tag> [threads] : the smallest databases, every byte of the journal, small and padded idle batch
cd "$(dirname "$0")"; for x in "DP clean" "DDP clean" "DDDP clean" "DDDP crash" "DDDI clean" "DI clean"; do set -- $1 ${2:-2} $x; ./fast.sh ${SS:-ss} damage fjall j,dstm 1:3/small $3 $4 $2 1 .jnl | grep "SILENT\|==\|^# fjall\|lost"; done > results/$1-s1-fjall-tiny.txt 2>&1
