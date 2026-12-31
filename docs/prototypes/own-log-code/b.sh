#!/bin/bash
# b.sh <engine> <folder> <format> [cards] [more] : builds a task board
nice ./sp build --engine $1 --dir data/$2 --fmt $3 --cards ${4:-1000000} ${@:5}
