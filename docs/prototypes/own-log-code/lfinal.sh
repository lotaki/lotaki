#!/bin/bash
# lfinal.sh start | run <tag> <letters> <threads> <parts..> | fetch | stop : the container for final.sh. Everything it writes stays in memory, results are copied out
cd "$(dirname "$0")"; C=lotaki-proto-own-log-tests
case $1 in
start) docker run -d --rm --name $C --cpus ${CPUS:-5} --memory 3g --tmpfs /w:exec,size=1500m --tmpfs /small:size=6m -v $PWD:/p:ro rust:1.95-slim-bookworm sleep infinity;;
run) T=$2 L=$3 J=$4; shift 4; for p in "$@"; do docker exec -e PLUS=$L -e WORK=/w -e LIB=/p/rec/librec.so -e PATH=/p/linux-bin:/usr/local/bin:/usr/bin:/bin -w /p $C ./final.sh $T $J $p; docker exec $C tar -C /w/results -cf - . | tar -C results/final -xf -; done;;
stop) docker rm -f $C;;
esac
