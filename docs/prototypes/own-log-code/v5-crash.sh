#!/bin/bash
# v5-crash.sh <size suffix> <cards> : kills each variant in the middle of 64 writers, close to its limit for the log, and keeps the files as runs/x-*
cd "$(dirname "$0")"; S=$1; N=$2; c() { rm -rf runs/x-$1$S; cp -c -R data/$2$S runs/x-$1$S; nice ./sp crash --engine $3 --dir runs/x-$1$S --fmt $4 --cards $N "${@:5}"; }
for x in ${ONLY:-L Lfull R R16 fjall redb2}; do case $x in L) c L L L own --journal-mb 60 --at-least 100000;; Lfull) c Lfull L L own --full 1 --journal-mb 60 --at-least 100000;; R) c R R R own --journal-mb 60 --at-least 100000;; R16) c R16 R R own --every 16 --journal-mb 15 --at-least 100000;; fjall) c fjall fjall fjall lsn+mix --journal-max 128 --journal-mb 120 --at-least 100000;; redb2) c redb2 redb2 redb2 lsn+mix --moves 30000;; esac; done
