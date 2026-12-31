#!/bin/bash
# Three at a time: the eight V1 formats for each engine, 1 million cards each.
cd "$(dirname "$0")"
for e in fjall redb1; do for f in none none2 lsn crc xxh lsn+crc lsn+xxh lsn+xxh32; do echo "$e $f"; done; done | xargs -P 3 -L 1 sh -c 'target/release/speed build --engine $0 --dir data/v1-$0-$1 --fmt $1 --cards 1000000 --cache 512'
