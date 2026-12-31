#!/bin/bash
# killall.sh : stops every test process inside my own container
for i in 1 2 3; do for p in /proc/[0-9]*; do n=${p#/proc/}; [ $n = 1 ] || [ $n = $$ ] && continue; c=$(tr "\0" " " < $p/cmdline 2>/dev/null); case "$c" in *s1.sh*|*s2.sh*|*s3.sh*|*"ss "*) kill -9 $n 2>/dev/null;; esac; done; sleep 0.3; done; for p in /proc/[0-9]*; do tr "\0" " " < $p/cmdline 2>/dev/null; echo; done | grep -c "ss "
