# Lotaki: where an agent starts

Lotaki is a database in Rust that you run as a server or build into your own program. It's being planned and built by one person with AI agents. This page works for any agent, whichever company made it.

## Read first

1. [docs/project-plan.md](docs/project-plan.md): what Lotaki is, the phases, every decision so far, and what no independent reviewer has checked yet.
2. [docs/building.md](docs/building.md): the pieces, what each one needs first, who does what, and the rules a machine checks.
3. The brief of your piece in [docs/briefs](docs/briefs). No brief means the piece hasn't started. Don't begin without one. A brief alone isn't enough either: the top of `building.md` says which pieces may start today.

The project plan lists the other documents. If two of them disagree, stop and say so. Don't pick one.

## How a piece is made

The brief comes first, then tests by somebody who doesn't write the code, then the code, then damage on purpose, then a fresh reviewer who tries to break it. If you write the code, you don't change the tests, the CI rules, the build files or the dependencies, unless your brief says that they are the piece. Use another model for the reviewer if you can.

## Rules that always hold

- **Commit locally, one piece at a time,** here and in `../xraph-lang`, under the owner's own git name. Work on a branch of your own, in a linked worktree (`git worktree add`), and never on `main`. The folder itself stays on `main`, because others commit there. The one exception is the commit that adds `docs` and this page, which [brief 1.1](docs/briefs/1.1.md) describes. Only add the files of your piece by name. `studio`, `site`, `design` and `bench` belong to separate work and are listed as `outside` in `rules.conf`, so `RULES_BASE=main ./check.sh` refuses any engine commit that touches them (those lines are left out until `rules` knows `outside`). In a fresh clone the base is `origin/main`.
- **Ask the owner first** before you push, publish, install or download anything, add a dependency, or change a promise in the documents.
- **All code has 100% test coverage,** in every language and folder. In Rust that's lines, functions and regions. Don't leave files out, don't hide a line from the measuring, and don't write tests that check nothing. If a line can't be tested, say which one and why, and leave it in the count. Work below 100% isn't done.
- **The linter finds nothing.** A warning is an error. An exception needs a reason in the code, at the smallest place it fits. [building.md](docs/building.md#coverage-and-lints) has both rules in full.
- **Speed is measured, never guessed.** Every change to the core that's meant to be faster or smaller has numbers from before and after.
- **Every change gets a review** by an agent that hasn't seen your work, on a copy. Each finding gets a fix and a test, and goes back to the same reviewer. Stop after three rounds on the same problem, or five in all, and bring the owner what's left. Never call something reviewed when it wasn't.
- **No AI tool or its maker is named** as an author or a co-author, in commits, branches, pull requests or release notes.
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

The first one shows broken links, unknown pieces and uneven tables. "2.0" in `scale.md` is a version and no piece. The second one shows pieces that wait for each other or for one that doesn't exist.

This one checks that every case names a real piece. Run it in this folder:

```bash
cargo run --offline -q --manifest-path ../xraph-lang/Cargo.toml -p rules -- cases --pieces docs/building.md --table docs/cases.md docs/fabriq-match.md docs/languages.md --finished /dev/null --covers docs/spec/cases
```

From piece 1.1 on, `check.sh` runs it for `cases.md` and `fabriq-match.md`, with the real list of finished pieces and the engine's own tests. The tests for `languages.md` are in `xraph-lang`, so for that table you still need the command above.

## Writing

Plain words, short sentences, "you" for the reader, no em dashes. A document says what holds now and not how it came about. What isn't measured is called a goal or an assumption.
