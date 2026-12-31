#!/bin/bash
# builds for macOS, and in the container for Linux with the crates copied to vendor/
cd "$(dirname "$0")"; nice cargo build --offline --release -j5 2>&1 | grep -E "^error" -A9
./lin.sh bash -c 'cp /p/linux-cargo/config.toml /usr/local/cargo/config.toml; CARGO_TARGET_DIR=/t nice cargo build --offline --release -j5 2>&1 | grep -E "^error" -A9; cp /t/release/ss /usr/local/bin/ss.new && mv /usr/local/bin/ss.new /usr/local/bin/ss; ls -la /usr/local/bin/ss'
