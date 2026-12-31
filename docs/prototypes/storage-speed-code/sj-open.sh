#!/bin/bash
cd "$(dirname "$0")"; for r in 1 2 3 4 5 6; do for j in 512 128; do rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/v5/clone"; cp -c -R data/v5/kill-j$j data/v5/clone
target/release/speed open --engine fjall --dir data/v5/clone --fmt lsn+mix --cards 1000000 --check 1 --journal-max $j --label "journal limit $j" --verify $([ $r = 1 ] && echo 1 || echo 0); done; done
