#!/bin/bash
# runs a command with flushes turned into no-ops under $WORK (used for damage tests, where flushing doesn't matter)
D=$(cd "$(dirname "$0")" && pwd); export WORK=${WORK:-$D/tmp}; mkdir -p "$WORK"
export REC_DIR=$WORK REC_LOG=/dev/null REC_NOSYNC=1
if [ "$(uname)" = Darwin ]; then export DYLD_INSERT_LIBRARIES=$D/rec/librec.dylib; else export LD_PRELOAD=${LIB:-$D/rec/librec.so}; fi
exec "$@"
