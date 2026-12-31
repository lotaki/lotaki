#!/bin/bash
# olds.sh : model tests of the final code, two fresh seeds each, with the controls K and G in the reader test
cd "$(dirname "$0")"; export WORK=$PWD/tmp; t() { nice cargo test --offline --release -j3 --test model -- --exact $1 --test-threads 1 --nocapture 2>&1 | grep -E "all reads right|full reads|panicked|test result|old moment" | cut -c1-220; }
for s in 21 22; do for x in l_inline l_threads l_full r r_full; do echo "# $x seed $s"; SEED=$s t $x; done; done; for x in l_readers r_readers; do echo "# $x"; t $x; for r in K G; do echo "# $x without $r"; RULES=$r t $x; done; done; echo done
