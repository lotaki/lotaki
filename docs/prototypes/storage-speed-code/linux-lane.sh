#!/bin/bash
# V2 to V4 inside a Linux container (4 GB, 4 CPUs), on the container VM's own disk. fjall is run with fsync and with fdatasync, because redb uses fdatasync.
cd "$(dirname "$0")"; F=lsn+mix; I="docker run --rm --name lotaki-proto-storage-speed-lane --memory 4g --memory-swap 4g --cpus 4 -v lotaki-proto-storage-speed-vol:/data"
$I lotaki-proto-storage-speed:1 sh -c "mkdir -p /data/lane; cd /data/lane; speed build --engine fjall --dir f1 --fmt $F; speed build --engine redb1 --dir r1 --fmt $F; cp -r f1 f2; cp -r r1 r2; sync" > results/linux-lane-build.jsonl
for w in 1 64 1 64 8 256; do for d in "" "-e FJALL_DATASYNC=1"; do n=$([ -n "$d" ] && echo data || echo full); o=results/linux-lane-w$w-$n.jsonl; [ -s $o ] && o=results/linux-lane-w$w-$n-b.jsonl
  ./lock.sh $I $d lotaki-proto-storage-speed:1 speed lane --cache 512 --writers $w --rounds 5 --ms 2000 --readers $([ $w = 64 ] && echo 2 || echo 0) fjall-plain=fjall,/data/lane/f1,$F fjall-safe=fjall,/data/lane/f2,$F,fi redb1=redb1,/data/lane/r1,$F redb2=redb2,/data/lane/r2,$F > $o 2>&1; done; done
