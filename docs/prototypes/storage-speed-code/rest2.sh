#!/bin/bash
cd "$(dirname "$0")"; while pgrep -f "bash ./rest.sh" >/dev/null; do sleep 3; done
R=/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data
# V1 writes on fjall again, with `soon` handing each batch to the operating system
for f in none lsn+mix lsn+crc; do rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/w1-fjall-$f"; target/release/speed build --engine fjall --dir data/w1-fjall-$f --fmt $f --cache 512 > /dev/null; done
for f in none2 ctrl20; do rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/w1-fjall-$f"; cp -c -R data/w1-fjall-none data/w1-fjall-$f; done
FORMATS="none none2 ctrl20 lsn+crc lsn+mix" FLAGS=",n" ./v1.sh write fjall 1024 v1write-fjall-buffer --secs 70
./lane.sh lane-w64-b 64 7 2400; ./lane.sh lane-w64-c 64 7 2400
X20=1 ./lane.sh lane-w1-c 1 6 2400
./churn.sh fjall 0 1000000; ./churn.sh fjall 1 1000000; ./churn.sh redb2 0 1000000; ./churn.sh redb2 1 1000000
