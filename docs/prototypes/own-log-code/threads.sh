#!/bin/bash
# threads.sh : killed processes and failed flushes for the variants with background threads, final code. The names say "threads" because l and L are the same file name on macOS
cd /p; cp linux-cargo/config.toml /usr/local/cargo/config.toml; CARGO_TARGET_DIR=/t cargo build --offline --release -j2 --bin ss 2>&1 | grep -E "^error" -A9; cp /t/release/ss /usr/local/bin/ss; mkdir -p /w/results; export WORK=/w LIB=/p/rec/librec.so SS=ss J=2
for e in l r; do for k in DDSSSDSS S; do ss kill $e - $k 300; done; done > /out/kill-threads.txt 2>&1
for e in l r; do ./s3.sh linuxA $e - DDSDSDDDDSDDDDDDSSSDDDSDDgDDDDDSSDDDDD; cp /w/results/linuxA-s3-$e.txt /out/s3-threads-$(echo $e | tr lr 12).txt; done; echo done > /out/done
