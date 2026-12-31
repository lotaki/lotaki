#!/bin/bash
# mac.sh : every macOS test. fjall is slower here, so it checks one state in SAMPLE; redb checks all.
cd "$(dirname "$0")"; export WORK=$PWD/tmp FJALL_ROTATE_AT=2500 SHORT=1 SS=$PWD/target/release/ss
./s1.sh mac 7 4
SAMPLE=5 ALL=3 ./s2all.sh mac 4 3
[ -s results/mac-s3-redb.txt ] || J=4 ./s3.sh redb i DDSDDDSSDDID > results/mac-s3-redb.txt 2>&1
[ -s results/mac-s3-fjall.txt ] || SAMPLE=40 KEEP=keep REACT="naive rebuild poisoned newfiles copy" J=4 ./s3.sh fjall dstm DDSDfDDgDSSDFDD > results/mac-s3-fjall.txt 2>&1
./extra.sh mac; echo ok > results/mac.done
