#!/bin/bash
# b10.sh : the task board with 10 million cards for each variant, then a killed state of each
cd "$(dirname "$0")"; ./b.sh L L-10m own 10000000; ./b.sh fjall fjall-10m lsn+mix 10000000; ./b.sh R R-10m own 10000000; ./b.sh redb2 redb2-10m lsn+mix 10000000; du -sh data; ONLY="L Lfull R16 fjall redb2" ./v5-crash.sh -10m 10000000; du -sh runs; df -g . | tail -1; echo built
