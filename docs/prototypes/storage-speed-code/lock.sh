#!/bin/bash
# Takes the shared lock, runs one command (at most 118 s) and gives the lock back.
L=/private/tmp/claude-501/s/611062688535/scratchpad/proto/measure.lock
until mkdir "$L" 2>/dev/null; do sleep 2; done
trap 'rmdir "$L"' EXIT
perl -e 'alarm 118; exec @ARGV' "$@"
