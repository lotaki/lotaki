#!/bin/bash
# usage: linux.sh memory name command...   Runs `speed command...` in a container limited to `memory`, without swap, and prints how it ended.
M=$1; N=$2; shift 2
exec docker run --rm --name lotaki-proto-storage-speed-$N --memory $M --memory-swap $M --cpus 4 -v lotaki-proto-storage-speed-vol:/data $EX lotaki-proto-storage-speed:1 sh -c 'speed "$@"; E=$?; echo "{\"cmd\":\"exit\",\"code\":$E,\"events\":\"$(tr "\n" " " < /sys/fs/cgroup/memory.events)\",\"limit\":\"$(cat /sys/fs/cgroup/memory.max)\"}"' sh "$@"
