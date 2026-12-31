#!/bin/bash
# usage: v1.sh read|write engine cache-mb out [extra args]
cd "$(dirname "$0")"; W=$1; E=$2; C=$3; O=$4; shift 4; V=()
for f in ${FORMATS:-none none2 ctrl20 lsn crc xxh lsn+crc lsn+xxh lsn+xxh32}; do d=$f; V+=("$f=$E,data/${W:0:1}1-$E-$d,$f"$FLAGS); done
[ $W = write ] && [ -n "$SKIPCTRL" ] && V=("${V[@]:0:2}" "${V[@]:3}")
./lock.sh target/release/speed v1$W --cards 1000000 --cache $C "$@" "${V[@]}" > results/$O.jsonl
