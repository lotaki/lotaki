#!/bin/sh
# Collects test coverage. Most of this tool only does something when fabriq's
# containers run, so the tests and small try-outs are counted together.
#
#   ./cover.sh tests                run the tests
#   ./cover.sh run pg '^get/'       try out the rows of a form that match
#   ./cover.sh total                add everything up
#   ./cover.sh all                  all of it, from the start (about 20 minutes)
#
# The containers of a form stay until the next form or until you run clean.
set -eu
cd "$(dirname "$0")"
export GOWORK=off
covers=${COVERS:-$PWD/results/covers}
mkdir -p "$covers"

try() {
	[ -x "$covers/../bench-cover" ] || go build -cover -coverpkg=./... -o "$covers/../bench-cover" .
	GOCOVERDIR=$covers LOTAKI_BENCH_BUILD="-cover -coverpkg=./..." "$covers/../bench-cover" "$@"
}
row() {
	try run -try -keep -size small -form "$1" -only "$2" -memory 6144 -rounds 1 -length 300ms -warm-up 300ms
}

case "$1" in
tests) go test -p 1 -count=1 -cover -coverpkg=./... ./... -args -test.gocoverdir="$covers" ;;
run) row "$2" "$3" ;;
total)
	go tool covdata textfmt -i="$covers" -o "$covers.txt"
	go tool cover -func="$covers.txt" | grep -v '100.0%' || true
	go tool cover -func="$covers.txt" | tail -1
	;;
all)
	rm -rf "$covers/../bench-cover" "$covers"
	mkdir -p "$covers"
	"$0" tests
	try clean
	for rows in '^(get|list|text|vector|graph|recall|board)/.*1$' '^(access|sensors|hours|near)/.*1$' '^(write|move|live)' \
		'^(seen|behind)$' '^correct/(two|search|live)' '^correct/(tenants|access|kill)' '^(idle|tenant)/' '^(start|restart)$'; do
		row pg "$rows"
	done
	try clean
	for rows in '^(get|list|text|graph|recall|board)/.*1$' '^(typing|seen|write/1|move/1|live/.*)$' \
		'^correct/(tenants|access)' '^(idle|tenant)/' '^(start|restart)$'; do
		row full "$rows"
	done
	try clean
	row totals .
	try clean
	try run -try -where host -size small -form pg -only '^get/plain/1$' -memory 6144 -rounds 1 -length 300ms -warm-up 300ms
	"$0" total
	;;
*) sed -n '2,11p' "$0" ;;
esac
