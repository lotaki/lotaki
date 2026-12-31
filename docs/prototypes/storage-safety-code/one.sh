#!/bin/bash
# one.sh <engine> <opts> <hist> <script> <reaction> <n> <drop 0|1> : one run whose nth flush fails; keeps $WORK/one/{root,log}
rm -rf $WORK/one; mkdir -p $WORK/one/root; if [ "$(uname)" = Darwin ]; then V=DYLD_INSERT_LIBRARIES=$PWD/rec/librec.dylib; else V=LD_PRELOAD=$PWD/rec/librec.so; fi
env $V REC_DIR=$WORK/one/root REC_LOG=$WORK/one/log REC_NOSYNC=1 REC_FAIL_SYNC=$6 REC_FAIL_DROP=$7 ${SS:-ss} flushfail child $1 $2 $WORK/one/root $3 $4 $5
