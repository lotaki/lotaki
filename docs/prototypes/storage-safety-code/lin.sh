#!/bin/bash
# lin.sh <command...> : runs a command in my Linux container
exec docker exec -e SHORT=${SHORT:-1} -e WORK=/w -e FJALL_ROTATE_AT=${FJALL_ROTATE_AT:-2500} -e LIB=/p/rec/librec.so lotaki-proto-storage-safety-1 "$@"
