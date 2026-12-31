#!/bin/bash
# two.sh [times] : two lanes in one process, one of them in trouble. The last one is the control: a panic nobody catches
cd "$(dirname "$0")"; D=${WORK:-$PWD/tmp}/two; S=${SS:-ss}; if [ "$(uname)" = Darwin ]; then V=DYLD_INSERT_LIBRARIES=$PWD/rec/librec.dylib; else V=LD_PRELOAD=$PWD/rec/librec.so; fi
for i in $(seq ${1:-1}); do for w in nothing flush flushes full panic damage open swap reopen control; do r=-; [ $w = panic ] && r=J; rm -rf $D; mkdir -p $D; N=; [ $w = open ] && N=REC_NOSYNC=1; if [ $w = control ]; then r=JL; w=panic; echo "  control, the panic isn't caught:"; fi; perl -e 'alarm 60; exec @ARGV' env REC_DIR=$D REC_LOG=/dev/null $N $V $S two $r $w $D 2>/dev/null || echo "  $w $r ended with $? (142 is the time limit)"; done; done; rm -rf $D; echo done
