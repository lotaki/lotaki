#!/bin/sh
# Everything that has to hold before a change is merged. CI runs this and nothing else.
#
# Read the last line. It says whether everything holds, and it names everything that wasn't checked.
#
# To have your change checked too, name the commit before it. If it's one commit, that's:
#   RULES_BASE=HEAD~1 ./check.sh
# Then `rules change` looks at every commit since that one. On a branch of your own, the name of the
# branch it goes into does the same. On `main` itself, `main` is today's commit, so there's nothing
# to compare.
# Add RULES_LEVEL=A, B or C to check the level as well.
#
# With RULES_ALLOW_OUTSIDE=1 a branch passes that changes only the other projects in this folder, those
# with an `outside` line in `rules.conf`. Then only `rules change` runs, since nothing else changed.
#
# `rules` is built from ../xraph-lang. If it's somewhere else, say where:
#   LOTAKI_RULES=<folder> ./check.sh
set -eu

# The checks are made for this version of Rust, and another one could change what they say without
# anybody deciding it. So a new version is a change to this line.
rust=1.101.0

CDPATH='' cd -- "$(dirname -- "$0")"

work=$(mktemp -d)
finish() {
    code=$?
    rm -rf "$work"
    if [ "$code" -ne 0 ]; then
        printf '\nstopped, because something above does not hold\n'
    fi
}
trap finish EXIT

missing=''
step() { printf '\n== %s\n' "$1"; }
stop() {
    echo "$1"
    exit 1
}

# With one of these, `cargo` could be any program, and it could say anything.
for name in rust-toolchain rust-toolchain.toml .cargo; do
    if [ -e "$name" ] || [ -L "$name" ]; then
        stop "$name can put another program in the place of cargo, so take it away first"
    fi
done
if [ -n "${CI:-}" ] && [ -z "${RULES_BASE:-}" ]; then
    stop 'RULES_BASE is not set, and in CI every change has to be checked'
fi

# Git sets these when it runs a hook, and they would lead to another repository or index.
# shellcheck disable=SC2046
unset $(git rev-parse --local-env-vars)

# Your own settings can make a check weaker, or make cargo print something that `rules` can't
# read. Only those that say where things are, or how much runs at once, stay.
for name in $(env | sed -n -e 's/^\(CARGO[A-Za-z0-9_]*\)=.*/\1/p' \
    -e 's/^\(RUST[A-Za-z0-9_]*\)=.*/\1/p' -e 's/^\(CLIPPY[A-Za-z0-9_]*\)=.*/\1/p'); do
    case $name in
    CARGO_HOME | CARGO_TARGET_DIR | CARGO_BUILD_JOBS | RUSTUP_*) ;;
    *) unset "$name" ;;
    esac
done
export CARGO_TERM_COLOR=never

found=$(rustc --version) || stop "rustc does not say its version, and these checks need Rust $rust"
if [ "$(printf '%s' "$found" | cut -d ' ' -f 2)" != "$rust" ]; then
    stop "this is $found, and these checks need Rust $rust, the version at the top of check.sh"
fi

# Without one of these two a check would be missing, so nothing runs at all.
from=${LOTAKI_RULES:-../xraph-lang}
if [ ! -f "$from/Cargo.toml" ]; then
    stop "rules: there is no Cargo.toml in $from, so name the folder of xraph-lang in LOTAKI_RULES"
fi
if ! cargo llvm-cov --version >/dev/null 2>&1; then
    stop 'coverage: not measured, because cargo-llvm-cov is not installed'
fi

if [ -n "${RULES_BASE:-}" ]; then
    step 'base'
    named=$(git rev-parse --verify --end-of-options "$RULES_BASE^{commit}")
    # A branch that's behind would seem to have lost what main got since.
    base=$(git merge-base "$named" HEAD) || stop "$RULES_BASE and this branch have no commit in common"
    echo "base: $base, where this branch left $RULES_BASE"
    if [ "$base" = "$(git rev-parse HEAD)" ]; then
        echo 'there is no commit since then, so only what is not committed gets compared'
        missing=', no commit was compared'
    fi
fi

# It looks at the folder it runs in. It's built in here, so nothing changes in the other repository.
rules() {
    cargo run --quiet --locked --offline --manifest-path "$from/Cargo.toml" \
        --target-dir "${CARGO_TARGET_DIR:-target}/rules" -p rules -- "$@"
}

# The folders of other projects, and those with a crate that isn't ours.
outside=$(sed 's/#.*//' rules.conf | awk '$1 == "outside" { print $2 }')
vendored=$(sed 's/#.*//' rules.conf | awk '$1 == "path_dependency" { print $3 }')

# Whether something changed since the base, and all of it is in an `outside` folder. If git fails, or puts
# a name in quotes, the answer is no, and then everything is checked.
is_only_outside() {
    git diff --name-only --no-renames "$base" >"$work/changed.txt" || return 1
    git ls-files --others --exclude-per-directory=.gitignore >>"$work/changed.txt" || return 1
    [ -s "$work/changed.txt" ] || return 1
    while IFS= read -r path; do
        found=''
        for folder in $outside; do
            case $path in "$folder"/*) found=yes ;; esac
        done
        [ -n "$found" ] || return 1
    done <"$work/changed.txt"
}
if [ "${RULES_ALLOW_OUTSIDE:-}" = 1 ] && [ -n "${RULES_BASE:-}" ] && is_only_outside; then
    step 'rules'
    rules change --base "$base" --allow-outside
    missing="$missing, the engine was not checked, because nothing in it changed"
    printf '\neverything holds, except:%s\n' "${missing#,}"
    exit 0
fi

step 'format'
# With `--all` it would look at crates that somebody else wrote as well.
cargo fmt --check

step 'lints'
# Every crate takes the list in the `Cargo.toml` at the top. The two lines have to be the last ones,
# because there they can't be inside a longer text.
lints='[lints]
workspace = true'
cargo metadata --no-deps --format-version 1 --locked >"$work/crates.json"
awk -F '"manifest_path":"' '{ for (i = 2; i <= NF; i++) { sub(/".*/, "", $i); print $i } }' \
    "$work/crates.json" >"$work/crates.txt"
[ -s "$work/crates.txt" ] || stop 'lints: cargo names no crate'
# A Mac also gets here by a path in other letters, so take the one that cargo writes. If it writes none,
# no crate is in the right place, and it stops below.
top=$(sed -n 's/.*"workspace_root":"\([^"]*\)".*/\1/p' "$work/crates.json")
without=''
while IFS= read -r file; do
    # What follows looks for hidden code only under `crates`, and leaves out the `tests` folders in it.
    # So a crate can't be anywhere else, nor inside another one.
    case ${file#"$top"/crates/} in
    Cargo.toml | /* | */*/*) stop "lints: $file is not in a folder of its own right under crates" ;;
    esac
    if [ "$(grep -v '^[[:space:]]*$' "$file" | tail -n 2)" != "$lints" ]; then
        without=yes
        echo "lints: $file has to end with the lines \`[lints]\` and \`workspace = true\`"
    fi
done <"$work/crates.txt"
[ -z "$without" ] || exit 1
echo 'lints: every crate takes the list of the workspace'

# `cargo-llvm-cov` leaves these out of its number without a word, so there can't be any. `rules tests`
# refuses the `cfg` lines that would do the same.
: >"$work/hidden.txt"
find crates \( -iname examples -o -iname benches -o -iname rustc \) >>"$work/hidden.txt"
find crates -ipath '*/src/*' -iname '*[_-]tests.rs' >>"$work/hidden.txt"
if [ -s "$work/hidden.txt" ]; then
    cat "$work/hidden.txt"
    stop 'lints: the coverage would miss these files, so give them another name'
fi

# A branch in a macro of our own isn't counted either, and code for the release build isn't there while
# the coverage is measured. This looks for the words, so a comment counts too. Files for tests may have
# both.
find crates -iname '*.rs' ! -name tests.rs ! -path 'crates/*/tests/*' \
    -exec grep -H -n -w -e macro_rules -e debug_assertions {} \; >"$work/words.txt"
if [ -s "$work/words.txt" ]; then
    cat "$work/words.txt"
    stop 'lints: neither word may be here, because the coverage misses what they hide'
fi

# Rust code that cargo doesn't know passes every step unseen, so each file has to be where cargo looks.
# Not looked at: other projects, crates from a folder, which `rules` checks, and what was tried before.
git -c core.quotePath=false ls-files --cached --others --exclude-per-directory=.gitignore >"$work/all.txt"
grep -iE '(^|/)cargo\.toml$|\.rs$' "$work/all.txt" >"$work/rust.txt" || true
lost=''
while IFS= read -r file; do
    # Git still names a file that's deleted and not committed.
    [ -e "$file" ] || continue
    for folder in target docs/prototypes $outside $vendored; do
        case $file in "$folder"/*) continue 2 ;; esac
    done
    inner=''
    case $file in crates/*/*) inner=${file#crates/*/} ;; esac
    case $inner in
    Cargo.toml | build.rs | tests/*.rs | src/lib.rs | src/main.rs | src/bin/*.rs) ;;
    src/*.rs)
        name=${file%.rs}
        name=${name%/mod}
        name=${name##*/}
        before='^[[:space:]]*(pub(\([^)]*\))?[[:space:]]+)?mod[[:space:]]+(r#)?'
        if ! grep -rqE "$before$name;" "${file%"/$inner"}/src"; then
            lost=yes
            echo "lints: nothing checks $file, because no line \`mod $name;\` in its crate names it"
        fi
        ;;
    *)
        if [ "$file" != Cargo.toml ]; then
            lost=yes
            echo "lints: cargo misses $file. A crate belongs in crates/<name>, its code in src or tests"
        fi
        ;;
    esac
done <"$work/rust.txt"
[ -z "$lost" ] || exit 1

# A file that git ignores is here, but in nobody else's copy.
git -c core.quotePath=false ls-files --others --ignored --exclude-standard -- crates >"$work/ignored.txt"
if grep -iE '\.rs$' "$work/ignored.txt"; then
    stop 'lints: .gitignore leaves these files out, so give them or their folder another name'
fi

step 'clippy'
# Tests may use the methods and macros that `clippy.toml` forbids. Cargo has warnings of its own, such as
# one about a crate that nobody uses, and `-D warnings` doesn't reach those.
CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --locked -- -D warnings \
    -A clippy::disallowed_macros -A clippy::disallowed_methods
# The library code of the engine stops with an error and never ends somebody's program. With `-F` no
# `#[allow]` can change that. The two with `-D` are about errors that get thrown away, and they can be
# allowed with a reason. `lotaki-test` holds checks for tests, and those need `assert!`.
cargo clippy --workspace --exclude lotaki-test --lib --locked -- \
    -F unsafe_code \
    -F clippy::unwrap_used \
    -F clippy::expect_used \
    -F clippy::panic \
    -F clippy::unreachable \
    -F clippy::todo \
    -F clippy::unimplemented \
    -F clippy::indexing_slicing \
    -F clippy::string_slice \
    -F clippy::arithmetic_side_effects \
    -F clippy::exit \
    -F clippy::disallowed_types \
    -F clippy::disallowed_methods \
    -F clippy::disallowed_macros \
    -D clippy::let_underscore_must_use \
    -D clippy::unused_result_ok

# Runs all tests and keeps what's printed in this file, for `rules tests`.
run_tests() {
    ran=$1
    shift
    code=0
    cargo test --workspace --locked "$@" >"$ran" 2>&1 || code=$?
    cat "$ran"
    [ "$code" -eq 0 ] || exit "$code"
}
step 'tests'
run_tests "$work/ran.txt"
step 'tests in a release build'
run_tests "$work/ran-release.txt" --release

step 'every crate alone'
for folder in crates/*/; do
    name=${folder#crates/}
    cargo check -p "${name%/}" --locked
done

step 'rules'
rules layers
rules dependencies
# One run at a time. With both in one file, a test that's missing from the second run would pass.
rules tests --ran "$work/ran.txt"
rules tests --ran "$work/ran-release.txt"

if [ -n "${RULES_BASE:-}" ]; then
    set -- --base "$base"
    if [ -n "${RULES_LEVEL:-}" ]; then
        set -- "$@" --level "$RULES_LEVEL"
    else
        missing="$missing, the level was not checked"
    fi
    rules change "$@"
else
    echo 'change: not checked, because RULES_BASE is not set'
    missing="$missing, changes were not checked, the level was not checked"
fi
rules cases --pieces docs/building.md --table docs/cases.md docs/fabriq-match.md \
    --finished finished --covers crates

step 'coverage'
# Never download a missing part of the compiler. Stop instead.
export CARGO_LLVM_COV_SETUP=no
set -- --workspace --locked --show-missing-lines \
    --fail-under-lines 100 --fail-under-functions 100 --fail-under-regions 100

# Only some compilers can count branches, so ask this one.
echo 'fn main() {}' >"$work/probe.rs"
if rustc -C instrument-coverage -Z coverage-options=branch --emit=metadata \
    -o "$work/probe.rmeta" "$work/probe.rs" >/dev/null 2>&1; then
    cargo llvm-cov --branch "$@"
    # There is no option for a minimum on branches, so read the totals.
    cargo llvm-cov report --json --summary-only >"$work/coverage.json"
    branches=$(tr -d ' \n' <"$work/coverage.json" |
        sed -n 's/.*"totals":{.*"branches":{"count":\([0-9]*\),"covered":\([0-9]*\).*/\1 \2/p')
    [ -n "$branches" ] || stop 'coverage: the number of branches is missing from the report'
    echo "coverage: ${branches#* } of ${branches% *} branches"
    [ "${branches#* }" = "${branches% *}" ]
else
    cargo llvm-cov "$@"
    echo 'coverage: branches not measured, because this compiler can not count them'
    missing="$missing, branches were not measured"
fi

printf '\neverything holds, except:%s\n' "${missing#,}"
