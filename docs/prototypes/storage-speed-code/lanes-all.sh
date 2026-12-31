#!/bin/bash
cd "$(dirname "$0")"
X20=1 ./lane.sh lane-w1-a 1 6 2400
./lane.sh lane-w8 8 7 2400
./lane.sh lane-w64 64 7 2400
./lane.sh lane-w256 256 7 2400
X20=1 ./lane.sh lane-w1-b 1 6 2400
./lane.sh lane-w64-read 64 5 3000 --readers 3
./lane.sh lane-w0-read 1 5 3000 --readers 1 --pace 400
./lane.sh lane-paced 1 5 4500 --pace 100
