#!/bin/bash
# s2.sh <engine> <opts> <hist> <script> <random per point> <dirmode> <tag> : record, prove the recording complete, cut
./rec.sh $7 $1 "$2" $3 $4 close; ss cuts $1 "$2" $WORK/rec-$7/log $3 $5 5 $6 1
