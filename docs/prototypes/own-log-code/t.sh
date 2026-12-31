#!/bin/bash
# t.sh <test> [rules] : one model test, short output
cd "$(dirname "$0")"; mkdir -p tmp; WORK=$PWD/tmp RULES=$2 nice cargo test --offline --release -j3 --test model -- --exact $1 --test-threads 1 --nocapture 2>&1 | grep -E "^error|^  *-->|all reads right|full reads|panicked|transfers|test result|old moment|assert|held:|newest|wrong|refused" | cut -c1-230
