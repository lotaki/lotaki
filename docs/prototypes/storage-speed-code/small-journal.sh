#!/bin/bash
# fjall's journal limit, before (512 MB, its default) and after (128 MB). Nothing else differs. Memory in the container, speed, and opening after a kill.
cd "$(dirname "$0")"; F=lsn+mix; S=target/release/speed; C=/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/v5
docker run --rm --name lotaki-proto-storage-speed-copy --memory 1g --cpus 2 -v lotaki-proto-storage-speed-vol:/data lotaki-proto-storage-speed:1 sh -c 'rm -rf /data/work-redb2 /data/work-fjall-j128; cp -r /data/work-fjall /data/work-fjall-j128; sync'
# opening after a kill
mkdir -p data/v5; for j in 512 128; do cp -c -R data/r1-fjall-$F data/v5/kill-j$j; $S crash --engine fjall --dir data/v5/kill-j$j --fmt $F --cards 1000000 --moves 450000 --journal-max $j; done > results/sj-crash.jsonl
cat > sj-open.sh <<'X'
#!/bin/bash
cd "$(dirname "$0")"; for r in 1 2 3 4 5 6; do for j in 512 128; do rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/v5/clone"; cp -c -R data/v5/kill-j$j data/v5/clone
target/release/speed open --engine fjall --dir data/v5/clone --fmt lsn+mix --cards 1000000 --check 1 --journal-max $j --label "journal limit $j" --verify $([ $r = 1 ] && echo 1 || echo 0); done; done
X
chmod +x sj-open.sh; ./lock.sh ./sj-open.sh > results/sj-open.jsonl 2>&1
# speed
mkdir -p data/lane; for x in a b; do cp -c -R data/r1-fjall-$F data/lane/sj-$x; done
for s in 1 2 3; do for w in 64 1; do ./lock.sh $S lane --cache 512 --writers $w --rounds 8 --ms 2600 limit512=fjall,data/lane/sj-a,$F,fi limit128=fjall,data/lane/sj-b,$F,fij > results/sj-lane-w$w-$s.jsonl 2>&1; done; done
# memory
for r in 1 2 3 4 5; do for j in 512 128; do D=/data/work-fjall; [ $j = 128 ] && D=/data/work-fjall-j128
  ./lock.sh ./linux.sh 1g stress stress --engine fjall --dir $D --cards 6000000 --fmt $F --cache 128 --journal-max $j --secs 80 --snapshot 1 --label "limit $j run $r" > results/sj-mem-$j-r$r.jsonl 2>&1
done; done
