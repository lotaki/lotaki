#!/bin/bash
# written.sh : bytes that reach the disk for each move of a card, groups of 64 and single moves, a flush for each group
cd "$(dirname "$0")"; ./v6.sh written 0 200000 90 --group 64 --step 100000 --land 1; ./v6.sh written1 0 8000 90 --group 1 --step 4000; ONLY=L ./v6.sh writtenfull 0 200000 90 --group 64 --step 100000 --full 1 --land 1; ONLY=R ./v6.sh writtenR16 0 200000 90 --group 64 --step 100000 --every 16 --land 1; echo done
