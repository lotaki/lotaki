#!/bin/bash
# dctl.sh : trees that became durable at different LSNs, with and without rule D
cd "$(dirname "$0")"; export SS=${SS:-ss2}; for w in - D; do ./rec.sh cLd$w L $w 1:3/big DDDDDDfDDhDDSiDDhDSDiDD close; ./fast.sh $SS cuts L $w $WORK/rec-cLd$w/log 1:3/big 2 1 any 1; done; echo done
