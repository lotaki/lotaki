# Lotaki: where an agent starts

Lotaki is a database in Rust that you run as a server or build into your own program.

## Read first

1. [docs/project-plan.md](docs/project-plan.md): what Lotaki is, the phases, every decision so far, and what no independent reviewer has checked yet.
2. [docs/building.md](docs/building.md): the pieces, what each one needs first, who does what, and the rules a machine checks.
3. The brief of your piece in [docs/briefs](docs/briefs). No brief means the piece hasn't started. Don't begin without one. A brief alone isn't enough either: the top of `building.md` says which pieces may start today.

The project plan lists the other documents. If two of them disagree, stop and say so. Don't pick one.

## How a piece is made

The brief comes first, then tests by somebody who doesn't write the code, then the code, then damage on purpose, then a fresh reviewer who tries to break it. How hard depends on what a mistake would cost: setup, scripts and documents get one short round, unless the table of pieces gives them level A or B. If you write the code, you don't change the tests, the CI rules, the build files or the dependencies, unless your brief says that they are the piece. Use another model for the reviewer if you can.

## Rules that always hold

- **Commit locally, one piece at a time,** here and in `../xraph-lang`, under the owner's own git name. Work in this folder, on `main`, so that everybody can see and review what you're building. The owner decided that on 30 December 2026 for this repository, and `../xraph-lang` says in its own `AGENTS.md` how commits go there. Others work here at the same time, so never switch the branch, and don't use `git stash`, `git reset`, `git checkout` or `git restore` on files that aren't yours, nor `git add -A` or `git commit -a`. A piece is clean once it passes `./check.sh` at 100% coverage with zero warnings, `cargo-mutants` (all non-equivalent mutants killed), and an independent review with zero open serious or medium code findings. Approve and commit or fast-forward a clean piece onto `main` locally, writing any needed `Approve:` lines for `crates/lotaki-test/src/**`, `finished`, internal workspace `Cargo.toml`/`Cargo.lock` path links, verified fixes to existing tests (never builder rewrites to make code pass), and line-cap fixes in `docs/briefs/**` that change no promise. Only add the files of your piece by name. `studio`, `site`, `design` and `bench` belong to separate work and are listed as `outside` in `rules.conf`, so `RULES_BASE=<the commit before your piece> ./check.sh` lets commits pass that touch nothing else, and refuses one that mixes them with the engine. Run that one in a fresh clone, with `LOTAKI_RULES` naming the folder of `xraph-lang`, because other people's guarded files that aren't committed yet would stop it here. If your work is in one of those four folders, commit it by itself. Pages in `docs`, this file and everything else that `rules.conf` calls `protected` are guarded. A commit that changes one needs the owner's agreement first (except the auto-approved paths listed above) and then a line `Approve: <path>` for each file in the last paragraph of its message. A commit that stays inside the four folders needs no such line. Anywhere else, one that isn't needed counts as a mistake too. A commit that touches a test file needs a subject that begins with `tests:`. If it changes or removes a test that was already committed, it needs the owner's approval for that file too (or auto-approval for clean verified pieces as above). A commit without what it needs stops everybody's check, and history isn't rewritten here, so run the check before you commit and look at the message twice. If it happens anyway, tell the owner. Never move `RULES_BASE` past your piece's first commit to get around it.
- **Ask the owner first** before you push, publish, install or download anything, add an external dependency, change `rules.conf` or `check.sh`, or change a promise in the documents. Stop and ask the owner too when serious or medium review findings remain after three rounds on the same problem or five rounds in all.
- **All code has 100% test coverage,** in every language and folder. In Rust that's lines, functions and regions. In TypeScript and JavaScript (`studio`, `site`, `design`) and in Go (`bench`), that's lines, functions and branches, with a non-zero exit code on any failed test, build error, missing package or coverage number below 100%. Don't leave files out, don't hide lines with regexes (such as `ITS_OWN`) or artificial V8 byte fills (`ran.fill`), and don't write tests that check nothing. If a line can't be tested, say which one and why, and leave it in the count. Work below 100% isn't done.
- **The linter finds nothing.** A warning is an error, across Rust (`clippy`), TypeScript and JavaScript (`eslint` and `tsc --noEmit` after clearing stale `.next/types`), and Go (`go vet`). An exception needs a reason in the code, at the smallest place it fits. [building.md](docs/building.md#coverage-and-lints) has both rules in full.
- **Every claim comes from a real run, never a guess.** Run the command, read the file and measure the output before you report a number, a test result, a coverage figure, a line count or a review finding. Never make up results, fill in an answer you didn't measure, or trust an old summary over the folder on disk. If you couldn't run a check, say which one and why. Every core change that's meant to be faster or smaller has numbers from before and after, and anything not yet measured is called a goal or an assumption.
- **Watch the sessions you start, and archive them when they're done.** Assign work from the table of pieces in [building.md](docs/building.md#the-pieces), one crate per builder at a time. Clean verified pieces auto-approve and auto-land locally onto `main`, so keep starting ready pieces without stopping at a waiting-piece cap. Check what a session actually wrote and ran on disk before you accept its work, then archive finished sessions so only live work stays open.
- **Every change gets a review** by an agent that hasn't seen your work, on a copy. [How hard it looks](docs/building.md#how-hard-the-review-is) goes by what a mistake would cost. Every piece has a level, A, B or C, in the tables of [building.md](docs/building.md#the-pieces). Level C gets one short round for honest mistakes, and so do setup, scripts and documents that have no level A or B there. Level B gets a full round, and a second one that checks only the fixes. Level A goes round until nothing real is left, and so does any part of a B or C piece that changes the log, keys, stored rows, commits or the gate for reads and writes, or decides who may see or do something. Each finding gets a fix and a test, and goes back to the same reviewer. Damage tests after a fix cover only the changed lines. Stop after three rounds on the same problem, or five in all, and bring the owner what's left. Never call something reviewed when it wasn't.
- **No AI tool or its maker is named** as an author or a co-author, in commits, branches, pull requests, release notes, tracked editor folders (no `.claude/`), HTML `<meta>` tags or source comments, and no machine-specific `/Users/...` or `/private/tmp/...` paths belong in tracked files.
- `fabriq`, `grove`, `warden`, `dql`, `dtl`, `forge` and the other existing products are only for reading.

## Folders

| Folder | What's in it |
|---|---|
| `docs` | The plan. [docs/spec](docs/spec) has the exact rules for the languages and the test cases, [docs/prototypes](docs/prototypes) what was tried and measured, [docs/reviews](docs/reviews) the reviewers' reports |
| `crates` | The engine, from piece 1.1 on |
| `bench` | Programs that measure fabriq, for comparison |
| `studio`, `site`, `design` | The admin app, the website and their design. Someone else works on these at the same time, so leave them alone unless that's your task. `studio` and `site` have an `AGENTS.md` of their own. Read it as well if you work there |
| `../xraph-lang` | DQL, DTL and the `rules` program that checks that repository, and this one from piece 1.1 on. It has an `AGENTS.md` of its own |

## Check the documents after a change

Run these in `docs`:

```bash
python3 -I tools/check.py
```

```bash
python3 -I tools/pieces.py .
```

```bash
python3 -I spec/check_access_grammar.py
```

```bash
python3 -I spec/format_reference.py check
```

```bash
python3 -I spec/recovery_model.py 60
```

```bash
python3 -I spec/restore_model.py
```

```bash
python3 -I spec/scrub_model.py 350
```

```bash
python3 -I spec/key_model.py 2500
```

```bash
python3 -I spec/turn_model.py 120
```

```bash
python3 -I spec/neighbours_model.py 10000
```

```bash
(cd spec/tools/dql/py && python3 ebnf.py && python3 fuzz.py)
```

The first one shows broken links (including `#` heading anchors and any link leaving `docs/`), unknown pieces and uneven tables. "2.0" in `scale.md` is a version and no piece. The second one shows pieces that wait for each other or for one that doesn't exist.

This one checks that every case names a real piece. Run it in this folder:

```bash
cargo run --offline -q --manifest-path ../xraph-lang/Cargo.toml -p rules -- cases --pieces docs/building.md --table docs/cases.md docs/fabriq-match.md docs/languages.md --finished /dev/null --covers docs/spec/cases
```

From piece 1.1 on, `check.sh` runs it for `cases.md` and `fabriq-match.md`, with the real list of finished pieces and the engine's own tests. The tests for `languages.md` are in `xraph-lang`, so for that table you still need the command above.

## Writing

Plain words, short sentences, "you" for the reader, no em dashes anywhere (including `studio/AGENTS.md`, `site/AGENTS.md`, UI copy and website pages). Links inside `docs/` stay inside `docs/` and point to Markdown headings, never raw HTML `<a id>` tags, so the site renders them cleanly. A document says what holds now and not how it came about. What isn't measured is called a goal or an assumption.
