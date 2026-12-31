#!/bin/sh
# Collects test coverage. Most of this tool only does something when fabriq's
# containers run, so the tests and small try-outs are counted together.
#
#   ./cover.sh tests                check the code and run the tests
#   ./cover.sh run pg '^get/'       try out the rows of a form that match
#   ./cover.sh total                add everything up, and fail below 100%
#   ./cover.sh all                  all of it, from the start (about 25 minutes)
#
# The containers of a form stay until the next form or until you run clean.
set -eu
cd "$(dirname "$0")"
# Nothing may be downloaded. GOPROXY=off alone doesn't stop the modules in
# GOPRIVATE, which Go gets with git.
export GOWORK=off GOPROXY=off GONOPROXY=none GOVCS='*:off' GOTOOLCHAIN=local
covers=${COVERS:-$PWD/results/covers}
runs=$covers/../cover-runs # apart from the results that count
mkdir -p "$covers"

try() {
	[ -x "$covers/../bench-cover" ] || go build -cover -coverpkg=./... -o "$covers/../bench-cover" .
	GOCOVERDIR=$covers LOTAKI_BENCH_BUILD="-cover -coverpkg=./..." "$covers/../bench-cover" "$@"
}
row() {
	try run -try -keep -out "$runs" -size small -form "$1" -only "$2" -memory 6144 -rounds 1 -length 300ms -warm-up 300ms
}
# A row without a result doesn't stop a run, so look at what the runs wrote. Two
# rows can't have one, see the README, a small try-out may be too slow, and fabriq
# may lose a change.
rows() {
	sed -n '/^{"run":[^{]*"row":{/p' "$runs"/*.jsonl | grep '"failure":' |
		grep -v -e '"failure":"too slow"' -e '"failure":"lost"' -e '"id":"access/many-shares-warden/' -e '"id":"recall/toolkit/[0-9]*",[^}]*"form":"pg"' || return 0
	echo "these rows have no result, and should"
	return 1
}

case "$1" in
tests)
	go vet ./...
	GOOS=linux go vet ./...
	go test -p 1 -count=1 -timeout 30m -cover -coverpkg=./... ./... -args -test.gocoverdir="$covers"
	;;
run) row "$2" "$3" ;;
total)
	go tool covdata textfmt -i="$covers" -o "$covers.txt"
	go tool cover -func="$covers.txt" | tail -1
	# The last line rounds, so 99.96% would pass. No statement may be left.
	if go tool cover -func="$covers.txt" | grep -v '100.0%$'; then
		echo "these aren't covered"
		exit 1
	fi
	# A package without tests isn't in there at all.
	for p in $(go list ./...); do
		grep -q "^$p/[^/]*\.go:" "$covers.txt" || { echo "$p isn't covered"; exit 1; }
	done
	;;
all)
	rm -rf "$covers/../bench-cover" "$covers" "$runs"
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
	try run -try -where host -out "$runs" -size small -form pg -only '^get/plain/1$' -memory 6144 -rounds 1 -length 300ms -warm-up 300ms
	"$0" total
	rows
	;;
*) sed -n '2,11p' "$0" ;;
esac
