#!/bin/bash
# poll.sh <file> <word> : waits up to 110 s for a word in a file
for i in $(seq 1 82); do grep -q -- "$2" "$1" 2>/dev/null && break; sleep 2; done
