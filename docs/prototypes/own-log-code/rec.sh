#!/bin/bash
# rec.sh <name> <engine> <opts> <hist> <script> <close|crash> : records one run, checks the recording is complete, keeps it as $WORK/rec-<name>
D=$(cd "$(dirname "$0")" && pwd); SS=${SS:-ss}; N=$WORK/rec-$1; rm -rf $N; mkdir -p $N/root
if [ "$(uname)" = Darwin ]; then V=DYLD_INSERT_LIBRARIES=$D/rec/librec.dylib; else V=LD_PRELOAD=$D/rec/librec.so; fi
env REC_DIR=$N/root REC_LOG=$N/log $V $SS run $2 "$3" $N/root $4 $5 $6
$SS replay $N/log $N/root
