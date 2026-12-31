#!/bin/bash
# usage: v5-slice.sh cards tag verify slice   Runs under the lock. Every open gets a fresh clone; a clone is a new file to macOS, so nothing of it is in memory (cold). Warm reads the files once first.
cd "$(dirname "$0")"; N=$1; T=$2; V=$3; F=lsn+mix; C=/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/v5/clone; B=${BIG:-500}
one() { local L="$1" ST=$2 E=$3 W=$4; shift 4; rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/v5/clone"; cp -c -R data/v5/$T-$ST "$C"; [ $W = warm ] && find "$C" -type f -exec cat {} + > /dev/null
  target/release/speed open --engine $E --dir "$C" --fmt $F --cards $N --label "$L $W" --verify $V "$@"; }
case $4 in
fjall) for j in ${JOURNALS:-10 256 500}; do one "$T killed journal~$j check" fjall-j$j fjall cold --check 1; done
  one "$T killed journal~$B nocheck" fjall-j$B fjall cold --check 0; one "$T killed journal~$B check" fjall-j$B fjall warm --check 1; one "$T clean check" fjall-clean fjall cold --check 1;;
redb-cold) one "$T killed integrity=1" redb2-killed redb2 cold --integrity 1; one "$T killed integrity=0" redb2-killed redb2 cold --integrity 0; one "$T clean integrity=1" redb2-clean redb2 cold --integrity 1; one "$T clean integrity=0" redb2-clean redb2 cold --integrity 0;;
redb-warm) one "$T killed integrity=1" redb2-killed redb2 warm --integrity 1; one "$T killed integrity=0" redb2-killed redb2 warm --integrity 0; one "$T clean integrity=1" redb2-clean redb2 warm --integrity 1; one "$T killed integrity=1 cache=${BC:-1024}MB" redb2-killed redb2 cold --integrity 1 --cache ${BC:-1024};;
fjall-big) one "$T killed journal~$B check" fjall-j$B fjall cold --check 1; one "$T killed journal~$B nocheck" fjall-j$B fjall cold --check 0; one "$T clean check" fjall-clean fjall cold --check 1;;
big1) one "$T killed integrity=1" redb2-killed redb2 cold --integrity 1;;
big2) one "$T clean integrity=1" redb2-clean redb2 cold --integrity 1;;
big3) one "$T killed integrity=1" redb2-killed redb2 warm --integrity 1; one "$T clean integrity=0" redb2-clean redb2 cold --integrity 0;;
big4) one "$T killed integrity=0" redb2-killed redb2 cold --integrity 0;;
esac
