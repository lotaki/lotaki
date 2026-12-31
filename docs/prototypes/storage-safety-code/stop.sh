#!/bin/bash
# stops this folder's own test programs in the container and clears their scratch data
docker exec lotaki-proto-storage-safety-1 bash -c 'for p in /proc/[0-9]*; do c=$(tr "\0" " " < $p/cmdline 2>/dev/null); case "$c" in */s[0-9]*.sh*|"ss "*|*"/ss serve"*) kill ${p#/proc/};; esac; done; sleep 1; rm -rf /w/[0-9]*'
