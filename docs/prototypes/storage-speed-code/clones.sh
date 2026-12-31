#!/bin/bash
# writes change the files, so they run on clones of the V1 data
cd "$(dirname "$0")"
for e in fjall redb1; do for f in none none2 ctrl20 lsn crc xxh lsn+crc lsn+xxh lsn+mix; do
  [ -d data/v1-$e-$f ] && mv data/v1-$e-$f data/r1-$e-$f
  rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/w1-$e-$f"
  cp -c -R data/r1-$e-$f data/w1-$e-$f
done; done
