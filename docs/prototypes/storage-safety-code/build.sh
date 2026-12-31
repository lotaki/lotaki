#!/bin/bash
cd "$(dirname "$0")"; nice cargo build --release -j5 2>&1 | grep -E "^error" -A9; ./lin.sh bash -c 'CARGO_TARGET_DIR=/t cargo build --release -j5 2>&1 | grep -E "^error" ; cp /t/release/ss /usr/local/bin/ss.new; mv /usr/local/bin/ss.new /usr/local/bin/ss'
