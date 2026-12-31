#!/bin/bash
# lbuild.sh : builds the Linux programs into linux-bin
cd "$(dirname "$0")"; rm -f linux-bin/built; docker run --rm -e TESTS=1 --name lotaki-proto-own-log-build --cpus 4 --memory 3g --tmpfs /t:exec,size=1500m -v $PWD:/p:ro -v $PWD/linux-bin:/out rust:1.95-slim-bookworm bash -c 'cd /p; cp linux-cargo/config.toml /usr/local/cargo/config.toml; CARGO_TARGET_DIR=/t cargo build --offline --release -j4 2>&1 | grep -E "^error" -A9; cp /t/release/speed /out/speed.new && mv /out/speed.new /out/speed; cp /t/release/ss /out/ss; if [ -n "$TESTS" ]; then CARGO_TARGET_DIR=/t cargo test --offline --release -j4 --no-run 2>&1 | grep -E "^error" -A9; cp $(ls -t /t/release/deps/model-* | grep -v "\.d" | head -1) /out/model; cp $(ls -t /t/release/deps/ownlog-* | grep -v "\.d\|\.r" | head -1) /out/unit; fi; cc -O2 -shared -fPIC -o /out/librec.so rec/rec.c -ldl -lpthread; echo ok > /out/built'

cp linux-bin/librec.so rec/librec.so
