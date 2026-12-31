#!/bin/bash
# Takes the shared lock, runs one command (at most 118 s, or LOCK_S) and gives the lock back.
L="$(cd "$(dirname "$0")/.." && pwd)/measure.lock"
until mkdir "$L" 2>/dev/null; do sleep 2; done
trap 'rmdir "$L"' EXIT
perl -e 'alarm($ENV{LOCK_S} || 118); exec @ARGV' "$@"
