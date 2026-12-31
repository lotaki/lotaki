#!/bin/bash
# lin.sh <command...> : runs a command in my Linux container
exec docker exec ${ENVS} -e WORK=/w -e LIB=/p/rec/librec.so -w /p lotaki-proto-own-log-1 "$@"
