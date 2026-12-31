#!/bin/bash
# V4 with nothing in memory: every round opens fresh clones of the databases the lane runs left behind and loads 2,000 different boards, engines alternating.
cd "$(dirname "$0")"; C=/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/boards
for r in 1 2 3 4 5; do for e in fjall redb2; do s=$e; [ $e = fjall ] && s=fjall-safe
  rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/boards"; cp -c -R data/lane/$s $C
  target/release/speed boards --engine $e --dir $C --fmt lsn+mix --loads 2000 --seed $r --cache 512
  target/release/speed boards --engine $e --dir $C --fmt lsn+mix --loads 2000 --seed $r --cache 512 | sed 's/"boards"/"boards-again"/'
done; done; rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/boards"
