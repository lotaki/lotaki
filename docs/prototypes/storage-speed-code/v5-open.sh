#!/bin/bash
# usage: v5-open.sh cards tag rounds
cd "$(dirname "$0")"; for r in $(seq $3); do V=0; [ $r = 1 ] && V=1; for s in ${SLICES:-fjall redb-cold redb-warm}; do ./lock.sh ./v5-slice.sh $1 $2 $V $s; done; done
rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/v5/clone"
