#!/bin/bash
# Is fjall's memory its own, or glibc's allocator keeping freed memory? Same runs with the default and with MALLOC_ARENA_MAX=2; the two stores change places every round.
cd "$(dirname "$0")"; for r in ${RUNS:-1 2 3 4 5}; do for v in default arena2; do D=/data/work-fjall; [ $(( (r + $([ $v = arena2 ] && echo 1 || echo 0)) % 2 )) = 0 ] && D=/data/work-fjall-j128
  EX=""; [ $v = arena2 ] && EX="-e MALLOC_ARENA_MAX=2"; export EX
  ./lock.sh ./linux.sh 1g stress stress --engine fjall --dir $D --cards 6000000 --fmt lsn+mix --cache 128 --secs 80 --snapshot 1 --label "$v run $r" > results/arena-$v-r$r.jsonl 2>&1
done; done
