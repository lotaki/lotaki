#!/bin/bash
# usage: churn.sh engine hold moves    1 million cards, groups of 256 with a flush each; the file size every quarter; then the log is trimmed and the store compacted.
cd "$(dirname "$0")"; E=$1; H=$2; M=$3; B=$E; [ $E = redb2 ] && B=redb1; D=/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/churn-$E-$H
rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/churn-$E-$H"; cp -c -R data/r1-$B-lsn+mix $D
target/release/speed churn --engine $E --dir $D --fmt lsn+mix --cache 512 --group 256 --moves $M --step $((M/4)) --hold $H --label "hold=$H" > results/churn-$E-$H.jsonl 2>&1
rm -rf "/private/tmp/claude-501/s/611062688535/scratchpad/proto/storage-speed/data/churn-$E-$H"
