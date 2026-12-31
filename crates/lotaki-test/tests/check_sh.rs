//! `check.sh`: what it calls, when it stops, and what its last line says.
//!
//! Each test copies the script into a small repository and puts a false `cargo` and `rustc` before
//! the real ones. They write down how they were called, so nothing is built here, and `rules` is
//! always the false one. What the real tools say is checked by hand, see brief 1.1.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The compiler that the checks are made for.
const RUST: &str = "1.101.0";

/// What a run without a base leaves out, if the compiler can't count branches.
const NOTHING: &str =
    "changes were not checked, the level was not checked, branches were not measured";

/// What a run leaves out if today's commit is where the change begins.
const NO_COMMIT: &str =
    "no commit was compared, the level was not checked, branches were not measured";

/// The clippy run for library code, as the brief has it.
const STRICT: &str = "clippy --workspace --exclude lotaki-test --lib --locked -- \
    -F unsafe_code -F clippy::unwrap_used -F clippy::expect_used -F clippy::panic \
    -F clippy::unreachable -F clippy::todo -F clippy::unimplemented -F clippy::indexing_slicing \
    -F clippy::string_slice -F clippy::arithmetic_side_effects -F clippy::exit \
    -F clippy::disallowed_types -F clippy::disallowed_methods -F clippy::disallowed_macros \
    -D clippy::let_underscore_must_use -D clippy::unused_result_ok";

/// The folders of other projects, as `rules.conf` names them.
const CONF: &str = "outside bench\noutside design\noutside site\noutside studio\n";

/// Everything that's called if there's a base and the compiler can count branches, in this order.
/// The question whether `cargo-llvm-cov` is there isn't in it.
const STEPS: [&str; 17] = [
    "fmt",
    "metadata",
    "clippy",
    "clippy --lib",
    "test",
    "test --release",
    "check lotaki-core",
    "check lotaki-store",
    "check lotaki-test",
    "rules layers",
    "rules dependencies",
    "rules tests",
    "rules tests again",
    "rules change",
    "rules cases",
    "llvm-cov",
    "llvm-cov report",
];

/// The false `cargo`. It writes down the call with a name for it, and then does what the test has
/// asked for in `../does/<name>`. If there's a `../settings.txt`, the settings it got go there.
const CARGO: &str = r#"beside=${0%/bin/*}
words=
for word in "$@"; do words="$words[$word]"; done
call=$1
case $1 in
run)
    while [ $# -gt 0 ] && [ "$1" != -- ]; do shift; done
    [ $# -eq 0 ] || shift
    call="rules $1"
    if [ "$1" = tests ] && grep -q '^rules tests' "$beside/calls.txt"; then call="$call again"; fi
    ;;
clippy) case $words in *'[--lib]'*) call="$1 --lib" ;; esac ;;
test) case $words in *'[--release]'*) call="$1 --release" ;; esac ;;
check) call="check $3" ;;
llvm-cov) case $2 in --version | report) call="$1 $2" ;; esac ;;
esac
printf '%s\t%s\n' "$call" "$words" >>"$beside/calls.txt"
pwd -P >>"$beside/folders.txt"
if [ -f "$beside/settings.txt" ]; then
    env | sed -n -e "s/^CARGO/$call: &/p" -e "s/^RUST/$call: &/p" -e "s/^CLIPPY/$call: &/p" |
        LC_ALL=C sort >>"$beside/settings.txt"
fi
if [ -f "$beside/does/$call" ]; then . "$beside/does/$call"; fi
"#;

/// The false `mktemp`. The real one doesn't let the test choose the place on every system.
const MKTEMP: &str = r#"exec /usr/bin/mktemp "$@" "${0%/bin/*}/tmp/work.XXXXXX""#;

/// A false `rustc` that says it's this version. For anything else it's called for, this happens.
fn rustc(version: &str, then: &str) -> String {
    format!("if [ \"$1\" = --version ]; then echo \"rustc {version} (a b)\"; exit; fi\n{then}")
}

/// What `cargo llvm-cov report --json` prints, shortened, with these numbers for branches.
fn report(count: u32, covered: u32) -> String {
    format!(
        "cat <<END\n{{\"data\":[{{\"files\":[],\"totals\":{{\n  \"branches\": {{\"count\": {count}, \"covered\": {covered}, \"notcovered\": 0, \"percent\": 9}},\n  \"lines\": {{\"count\": 7, \"covered\": 7}}}}}}]}}\nEND"
    )
}

/// A temporary folder with a folder `repo` in it, where the script runs. Paths are relative to
/// `repo`, so `../bin/x` is next to it. It's removed at the end. It's inside cargo's own folder for
/// builds, so even a run that gets killed leaves nothing anywhere else.
struct Repo {
    root: PathBuf,
}

impl Drop for Repo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Repo {
    /// A repository with one commit, the three crates and the script, and a folder `xraph-lang`
    /// beside it. Everything holds in it, and the compiler can't count branches.
    fn new() -> Repo {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        // The spaces are there on purpose.
        let name = format!("check sh {} {number}", std::process::id());
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        // A run that was killed can have left one with the same name.
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("repo")).unwrap();
        fs::create_dir_all(root.join("tmp")).unwrap();
        let root = root.canonicalize().unwrap();
        let repo = Repo { root };
        repo.git(&["init", "-q", "--template=", "-b", "main"]);
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../check.sh");
        fs::copy(script, repo.at("check.sh")).unwrap();
        repo.write("rules.conf", CONF);
        repo.program("cargo", CARGO);
        repo.program("rustc", &rustc(RUST, "exit 1"));
        repo.program("mktemp", MKTEMP);
        repo.write("../xraph-lang/Cargo.toml", "[workspace]\n");
        for name in ["lotaki-store", "lotaki-core", "lotaki-test"] {
            repo.member(name);
        }
        repo.cargo_knows(&["lotaki-store", "lotaki-core", "lotaki-test"]);
        repo.commit("the first one");
        repo
    }

    /// The same, and nothing at all is left out: the compiler can count branches, and all of them
    /// are covered.
    fn with_branches() -> Repo {
        let repo = Repo::new();
        repo.program("rustc", &rustc(RUST, "exit 0"));
        repo.does("llvm-cov report", &report(3, 3));
        repo
    }

    fn dir(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn at(&self, path: &str) -> PathBuf {
        match path.strip_prefix("../") {
            Some(beside) => self.root.join(beside),
            None => self.dir().join(path),
        }
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.at(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
    }

    /// Removes a file, a link or a whole folder.
    fn remove(&self, path: &str) {
        let path = self.at(path);
        if fs::symlink_metadata(&path).unwrap().is_dir() {
            fs::remove_dir_all(&path).unwrap();
        } else {
            fs::remove_file(&path).unwrap();
        }
    }

    /// Adds a crate that takes the list of lints.
    fn member(&self, name: &str) {
        self.write(
            &format!("crates/{name}/Cargo.toml"),
            &format!("[package]\nname = \"{name}\"\n\n[lints]\nworkspace = true\n"),
        );
        self.write(&format!("crates/{name}/src/lib.rs"), "//! Nothing yet.\n");
    }

    /// Adds the `mod` line for a file to the first file of its crate. Without one, cargo doesn't
    /// know the file, and the script stops for that reason alone.
    fn declare(&self, path: &str) {
        let (place, inside) = path.split_once("/src/").unwrap();
        let name = inside.strip_suffix("/mod.rs").unwrap_or(inside);
        let name = Path::new(name).file_stem().unwrap().to_str().unwrap();
        let first = format!("{place}/src/lib.rs");
        let text = fs::read_to_string(self.at(&first)).unwrap();
        self.write(&first, &format!("{text}mod {name};\n"));
    }

    /// From now on `cargo metadata` names these crates.
    fn cargo_knows(&self, names: &[&str]) {
        self.cargo_knows_in("repo", names);
    }

    /// The same for a workspace in a folder next to `repo`, or in `repo` under another name.
    fn cargo_knows_in(&self, folder: &str, names: &[&str]) {
        let top = self.root.join(folder);
        let manifest = |name: &&str| top.join(format!("crates/{name}/Cargo.toml"));
        let manifests: Vec<PathBuf> = names.iter().map(manifest).collect();
        self.cargo_answers(&top, &manifests);
    }

    /// From now on `cargo metadata` gives this answer. It has the form and the order of the real
    /// one, and all paths are whole.
    fn cargo_answers(&self, top: &Path, manifests: &[PathBuf]) {
        let top = top.display();
        let crates: Vec<String> = manifests
            .iter()
            .map(|manifest| {
                let folder = manifest.parent().unwrap().display();
                format!(
                    "{{\"name\":\"a\",\"id\":\"path+file://{folder}#0.0.0\",\"targets\":[{{\"kind\":[\"lib\"],\"src_path\":\"{folder}/src/lib.rs\"}}],\"features\":{{}},\"manifest_path\":\"{folder}/Cargo.toml\",\"metadata\":null}}"
                )
            })
            .collect();
        let text = format!(
            "{{\"packages\":[{}],\"workspace_members\":[],\"resolve\":null,\"target_directory\":\"{top}/target\",\"build_directory\":\"{top}/target\",\"version\":1,\"workspace_root\":\"{top}\",\"metadata\":null}}",
            crates.join(",")
        );
        self.does("metadata", &format!("cat <<'END'\n{text}\nEND"));
    }

    /// From now on this happens when cargo gets this call. The names are those in `STEPS`.
    fn does(&self, call: &str, what: &str) {
        self.write(&format!("../does/{call}"), &format!("{what}\n"));
    }

    /// Puts a program into `../bin`, as a script for the shell.
    fn program(&self, name: &str, script: &str) {
        let path = format!("../bin/{name}");
        self.write(&path, &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(self.at(&path), fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// A program that knows nothing of the settings around this test. Only `../bin` comes before
    /// the folders where programs are.
    fn command(&self, program: &Path) -> Command {
        let mut path = self.at("../bin").into_os_string();
        path.push(":");
        path.push(std::env::var_os("PATH").unwrap());
        let mut command = Command::new(program);
        command
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.root)
            .env("LC_ALL", "C")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "Test")
            .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
            .env("GIT_COMMITTER_NAME", "Test")
            .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
            .stdin(Stdio::null());
        command
    }

    fn git(&self, words: &[&str]) -> String {
        let mut command = self.command(Path::new("git"));
        let output = command.args(words).current_dir(self.dir()).output();
        let output = output.unwrap();
        let problem = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "git {words:?} failed: {problem}");
        String::from_utf8(output.stdout).unwrap().trim().to_string()
    }

    /// Commits everything in the folder and gives the commit.
    fn commit(&self, message: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", message]);
        self.git(&["rev-parse", "HEAD"])
    }

    /// Runs the script with these variables.
    fn check(&self, env: &[(&str, &str)]) -> Checked {
        self.check_in("repo", env)
    }

    /// The same for a folder next to `repo` that has the script too, or for another name of `repo`.
    fn check_in(&self, folder: &str, env: &[(&str, &str)]) -> Checked {
        let top = self.root.join(folder);
        self.write("../calls.txt", "");
        self.write("../folders.txt", "");
        let output = self
            .command(&top.join("check.sh"))
            .envs(env.iter().copied())
            // It has to find its own folder.
            .current_dir(&self.root)
            .output()
            .unwrap();
        let text =
            String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap();
        let calls = fs::read_to_string(self.at("../calls.txt")).unwrap();
        let checked = Checked {
            code: output.status.code().expect("the script ends by itself"),
            text,
            calls: calls.lines().map(Call::new).collect(),
        };
        println!("{env:?} gave {}:\n{}\n{calls}", checked.code, checked.text);
        let left: Vec<_> = fs::read_dir(self.at("../tmp")).unwrap().collect();
        assert!(left.is_empty(), "it left something behind: {left:?}");
        let folders = fs::read_to_string(self.at("../folders.txt")).unwrap();
        // One folder can have several names, so this doesn't compare them.
        let place = |folder: &Path| fs::metadata(folder).map(|it| (it.dev(), it.ino())).unwrap();
        for folder in folders.lines() {
            let same = place(Path::new(folder)) == place(&top);
            assert!(same, "cargo has to run at the top, and not in {folder}");
        }
        checked
    }
}

/// One call of cargo.
struct Call {
    /// As in `STEPS`.
    name: String,
    words: Vec<String>,
}

impl Call {
    fn new(line: &str) -> Call {
        let (name, words) = line.split_once('\t').expect("no word has a line break");
        let words = words.trim_start_matches('[').trim_end_matches(']');
        Call {
            name: name.to_string(),
            words: words.split("][").map(String::from).collect(),
        }
    }

    fn text(&self) -> String {
        self.words.join(" ")
    }

    /// The words before `--`, which are for cargo itself, and those after it.
    fn halves(&self) -> (&[String], &[String]) {
        let end = self.words.iter().position(|word| word == "--");
        let end = end.unwrap_or(self.words.len());
        (
            &self.words[..end],
            self.words.get(end + 1..).unwrap_or_default(),
        )
    }

    /// What cargo itself got for this option, written as `--a b` or `--a=b`.
    #[track_caller]
    fn option(&self, name: &str) -> &str {
        let words = self.halves().0;
        let with_sign = format!("{name}=");
        let apart = words.iter().position(|word| word == name);
        let value = match apart {
            Some(at) => words.get(at + 1).map(String::as_str),
            None => words.iter().find_map(|word| word.strip_prefix(&with_sign)),
        };
        value.unwrap_or_else(|| panic!("`{}` has no {name}", self.text()))
    }
}

/// What one run of the script gave.
struct Checked {
    code: i32,
    text: String,
    calls: Vec<Call>,
}

impl Checked {
    /// The last line of the script itself. The false programs print nothing after it.
    fn last(&self) -> &str {
        self.text.trim_end().lines().last().unwrap_or("")
    }

    /// The names of all calls. Asking whether `cargo-llvm-cov` is there doesn't count, since that
    /// checks nothing.
    fn steps(&self) -> Vec<&str> {
        let names = self.calls.iter().map(|call| call.name.as_str());
        names.filter(|name| *name != "llvm-cov --version").collect()
    }

    #[track_caller]
    fn call(&self, name: &str) -> &Call {
        let found: Vec<&Call> = self.calls.iter().filter(|call| call.name == name).collect();
        assert_eq!(found.len(), 1, "`{name}` should run once");
        found[0]
    }

    /// The words that `rules` got after its command.
    #[track_caller]
    fn rules(&self, command: &str) -> &[String] {
        &self.call(&format!("rules {command}")).halves().1[1..]
    }

    /// Everything held, and only these weren't checked.
    #[track_caller]
    fn holds_except(&self, missing: &str) {
        assert_eq!(self.code, 0, "everything holds here");
        assert_eq!(self.last(), format!("everything holds, except: {missing}"));
    }

    /// It ended with an error, and says so.
    #[track_caller]
    fn stopped(&self) {
        assert_ne!(self.code, 0, "it should have stopped with an error");
        assert!(
            !self.text.contains("everything holds"),
            "it says that everything holds"
        );
        assert!(
            self.text.contains("stopped, because"),
            "it doesn't say that it stopped"
        );
    }

    /// It stopped, and each of `named` is in what it says.
    #[track_caller]
    fn stopped_and_names(&self, named: &[&str]) {
        self.stopped();
        for name in named {
            assert!(self.text.contains(name), "it doesn't name {name}");
        }
    }

    /// It stopped before it called cargo.
    #[track_caller]
    fn stopped_at_once(&self, named: &[&str]) {
        self.stopped_and_names(named);
        assert!(self.calls.is_empty(), "it called cargo");
    }

    /// It stopped before the first check with cargo. It may have asked for `cargo-llvm-cov`.
    #[track_caller]
    fn stopped_before_the_first_step(&self, named: &[&str]) {
        self.stopped_and_names(named);
        assert_eq!(self.steps(), [""; 0], "it went on");
    }

    /// It stopped before the first run of clippy.
    #[track_caller]
    fn stopped_before_clippy(&self, named: &[&str]) {
        self.stopped_and_names(named);
        let early = |step: &&str| ["fmt", "metadata"].contains(step);
        assert!(self.steps().iter().all(early), "it went on");
    }

    /// It stopped in the step called `lints`, after it had asked cargo for the crates.
    #[track_caller]
    fn stopped_in_the_lints(&self, named: &[&str]) {
        self.stopped_and_names(named);
        assert_eq!(self.steps(), ["fmt", "metadata"], "not in this step");
        let step = self.text.lines().rfind(|line| line.starts_with("== "));
        assert_eq!(step, Some("== lints"), "it stopped in another step");
    }
}

// Steps.

#[test]
fn every_step_runs_in_order() {
    let repo = Repo::with_branches();
    let checked = repo.check(&[("RULES_BASE", "main")]);
    assert_eq!(checked.code, 0, "everything holds here");
    // The crates may come in any order.
    let mut steps = checked.steps();
    if let Some(crates) = steps.get_mut(6..9) {
        crates.sort_unstable();
    }
    assert_eq!(steps, STEPS);
    // With `--all` it would also look at crates from elsewhere.
    assert_eq!(checked.call("fmt").text(), "fmt --check");
    // The lock file decides which crates there are, and none of these may change it.
    for call in &checked.calls {
        let free = ["fmt", "llvm-cov --version", "llvm-cov report"].contains(&call.name.as_str());
        let locked = call.halves().0.iter().any(|word| word == "--locked");
        assert!(free || locked, "`{}` may change it", call.text());
    }
}

/// Every step that fails stops the script, and nothing is called after it.
#[test]
fn a_step_that_fails_stops_everything() {
    let repo = Repo::with_branches();
    let env = [("RULES_BASE", "main"), ("RULES_LEVEL", "A")];
    assert_eq!(repo.check(&env).code, 0, "everything holds here");
    for (place, (step, code)) in STEPS.iter().zip([1, 101, 2].iter().cycle()).enumerate() {
        println!("{step} ends with {code}");
        let path = format!("../does/{step}");
        let before = fs::read_to_string(repo.at(&path)).unwrap_or_default();
        repo.does(step, &format!("echo \"what's wrong\" >&2\nexit {code}"));
        let checked = repo.check(&env);
        repo.write(&path, &before);
        checked.stopped_and_names(&["what's wrong"]);
        let steps = checked.steps();
        assert_eq!(steps.last(), Some(step), "it went on");
        // The crates may come in any order, so only the others have a fixed place.
        if !step.starts_with("check ") {
            assert_eq!(steps.len(), place + 1, "something is missing before it");
        }
    }
}

// The two runs of clippy.

/// Tests need `assert!` and start programs, so this run lets them.
#[test]
fn the_first_clippy_run_is_for_everything_and_a_warning_is_an_error() {
    let checked = Repo::new().check(&[]);
    let (cargo, clippy) = checked.call("clippy").halves();
    let mut cargo = cargo.to_vec();
    cargo.sort_unstable();
    assert_eq!(
        cargo,
        ["--all-targets", "--locked", "--workspace", "clippy"]
    );
    let macros = "-A clippy::disallowed_macros";
    let methods = "-A clippy::disallowed_methods";
    let either = [
        format!("-D warnings {macros} {methods}"),
        format!("-D warnings {methods} {macros}"),
    ];
    let clippy = clippy.join(" ");
    assert!(either.contains(&clippy), "clippy gets `{clippy}`");
}

/// Cargo has warnings of its own, such as the one about a dependency that nobody uses. `-D warnings`
/// is for the compiler and doesn't reach them, so there's a setting for cargo too.
#[test]
fn a_warning_of_cargo_itself_is_an_error_too() {
    let repo = Repo::new();
    for env in [&[][..], &[("CARGO_BUILD_WARNINGS", "allow")]] {
        repo.write("../settings.txt", "");
        repo.check(env).holds_except(NOTHING);
        let settings = fs::read_to_string(repo.at("../settings.txt")).unwrap();
        let found = |setting: &str| settings.lines().any(|line| line.ends_with(setting));
        assert!(
            found("clippy: CARGO_BUILD_WARNINGS=deny"),
            "cargo's own warnings are no errors"
        );
        assert!(
            !found("CARGO_BUILD_WARNINGS=allow"),
            "the value from outside gets through"
        );
    }
}

/// `lotaki-test` isn't in it, because its checks need `assert!`.
#[test]
fn the_strict_clippy_run_is_the_one_of_the_brief() {
    let checked = Repo::new().check(&[]);
    assert_eq!(checked.call("clippy --lib").text(), STRICT);
    let runs = checked.steps();
    let runs = runs.iter().filter(|step| step.starts_with("clippy"));
    assert_eq!(runs.count(), 2, "there's one more run of clippy");
}

// The two runs of the tests.

#[test]
fn the_tests_run_once_as_usual_and_once_for_a_release() {
    let checked = Repo::new().check(&[]);
    for (name, expected) in [
        ("test", &["--locked", "--workspace", "test"][..]),
        (
            "test --release",
            &["--locked", "--release", "--workspace", "test"],
        ),
    ] {
        let mut words = checked.call(name).words.clone();
        words.sort_unstable();
        assert_eq!(words, expected);
    }
}

/// With both in one file, a test that's missing from the second run would pass. `rules` needs
/// everything that one run printed, and so do you.
#[test]
fn each_run_of_the_tests_is_handed_on_by_itself() {
    let repo = Repo::new();
    for (call, kind) in [("test", "usual"), ("test --release", "release")] {
        repo.does(
            call,
            &format!("echo 'the {kind} run'; echo 'an error in the {kind} run' >&2"),
        );
    }
    repo.does("rules tests", "cat \"$3\" >\"$beside/first.txt\"");
    repo.does("rules tests again", "cat \"$3\" >\"$beside/second.txt\"");
    let checked = repo.check(&[]);
    checked.holds_except(NOTHING);
    for call in ["tests", "tests again"] {
        let words = checked.rules(call);
        assert_eq!((words.len(), words[0].as_str()), (2, "--ran"));
    }
    let mut handed_on = ["../first.txt", "../second.txt"].map(|file| {
        let text = fs::read_to_string(repo.at(file)).unwrap();
        let mut lines: Vec<String> = text.lines().map(String::from).collect();
        lines.sort_unstable();
        lines
    });
    handed_on.sort_unstable();
    let expected = ["release", "usual"].map(|kind| {
        [
            format!("an error in the {kind} run"),
            format!("the {kind} run"),
        ]
    });
    assert_eq!(handed_on, expected);
    for line in expected.as_flattened() {
        let shown = checked.text.lines().any(|shown| shown == line);
        assert!(shown, "`{line}` isn't shown");
    }
}

// Every crate alone.

/// Together with the others, a crate could use something that only another one asks for.
#[test]
fn every_crate_is_built_alone() {
    let repo = Repo::new();
    repo.member("lotaki-new");
    repo.cargo_knows(&["lotaki-store", "lotaki-core", "lotaki-test", "lotaki-new"]);
    repo.write("crates/notes.txt", "This is no crate.\n");
    let checked = repo.check(&[]);
    checked.holds_except(NOTHING);
    let checks = checked.calls.iter().filter(|call| call.words[0] == "check");
    let mut built: Vec<String> = checks.map(Call::text).collect();
    built.sort_unstable();
    let expected = ["lotaki-core", "lotaki-new", "lotaki-store", "lotaki-test"]
        .map(|name| format!("check -p {name} --locked"));
    assert_eq!(built, expected);
}

// Where `rules` comes from.

/// Every call of `rules` builds it from `source`, and what's built goes into `target`. Both are
/// whole paths.
#[track_caller]
fn builds_rules(repo: &Repo, checked: &Checked, source: &Path, target: &Path) {
    let calls = checked.calls.iter();
    let calls: Vec<&Call> = calls.filter(|call| call.words[0] == "run").collect();
    assert_eq!(calls.len(), 6, "`rules` should run 6 times");
    for call in calls {
        let manifest = repo.dir().join(call.option("--manifest-path"));
        assert_eq!(
            manifest.canonicalize().unwrap(),
            source.join("Cargo.toml"),
            "it builds another `rules`"
        );
        let into = repo.dir().join(call.option("--target-dir"));
        assert!(
            into.starts_with(target),
            "{} isn't in {}",
            into.display(),
            target.display()
        );
        assert_eq!(call.option("-p"), "rules");
    }
}

/// Nothing changes in the other repository, so what's built doesn't go there.
#[test]
fn rules_is_built_from_the_folder_beside_or_from_the_one_you_name() {
    let repo = Repo::new();
    repo.write("../another one/Cargo.toml", "[workspace]\n");
    let beside = repo.at("../xraph-lang");
    let another = repo.at("../another one");
    let target = repo.at("target");
    let base = ("RULES_BASE", "main");
    let named = ("LOTAKI_RULES", another.to_str().unwrap());
    builds_rules(&repo, &repo.check(&[base]), &beside, &target);
    let empty = ("LOTAKI_RULES", "");
    builds_rules(&repo, &repo.check(&[base, empty]), &beside, &target);
    builds_rules(&repo, &repo.check(&[base, named]), &another, &target);
    repo.remove("../xraph-lang");
    builds_rules(&repo, &repo.check(&[base, named]), &another, &target);
}

#[test]
fn what_is_built_goes_where_you_want_your_builds() {
    let repo = Repo::new();
    let beside = repo.at("../xraph-lang");
    let elsewhere = repo.at("../my builds");
    for (set, target) in [
        (elsewhere.to_str().unwrap(), &elsewhere),
        ("out", &repo.at("out")),
    ] {
        let checked = repo.check(&[("RULES_BASE", "main"), ("CARGO_TARGET_DIR", set)]);
        builds_rules(&repo, &checked, &beside, target);
    }
}

#[test]
fn without_rules_it_stops_before_the_first_call() {
    let repo = Repo::new();
    // The folder is there, and `rules` isn't.
    repo.write("../another one/README.md", "");
    let another = repo.at("../another one");
    let nowhere = repo.at("../nowhere");
    for folder in [another.to_str().unwrap(), nowhere.to_str().unwrap()] {
        let checked = repo.check(&[("LOTAKI_RULES", folder)]);
        checked.stopped_at_once(&["LOTAKI_RULES", folder]);
    }
    let beside = ["LOTAKI_RULES", "xraph-lang"];
    repo.remove("../xraph-lang/Cargo.toml");
    repo.check(&[]).stopped_at_once(&beside);
    repo.remove("../xraph-lang");
    repo.check(&[]).stopped_at_once(&beside);
    repo.check(&[("LOTAKI_RULES", "")]).stopped_at_once(&beside);
}

// What `rules` gets.

#[test]
fn the_cases_are_checked_with_the_words_of_the_brief() {
    let checked = Repo::new().check(&[]);
    let words = "--pieces docs/building.md --table docs/cases.md docs/fabriq-match.md \
        --finished finished --covers crates";
    assert_eq!(checked.rules("cases").join(" "), words);
}

/// These two take nothing but the repository.
#[test]
fn layers_and_dependencies_get_no_more_words() {
    let checked = Repo::new().check(&[]);
    for command in ["layers", "dependencies"] {
        assert_eq!(checked.rules(command), [""; 0], "{command}");
    }
}

// Lints.

/// Cargo gives a crate without these lines no warning, and none of the lints either.
#[test]
fn a_crate_without_the_list_of_lints_is_named() {
    let repo = Repo::new();
    let path = "crates/lotaki-core/Cargo.toml";
    for text in [
        "",
        "[package]\nname = \"lotaki-core\"\n",
        "[lints]\nworkspace = false\n",
        "[lints.rust]\nmissing_docs = \"allow\"\n",
        "# [lints]\n# workspace = true\n",
        "#[lints]\nworkspace = true\n",
        "[package]\nedition.workspace = true\n",
        "a = \"\"\"\n[lints]\nworkspace = true\n\"\"\"\n",
    ] {
        println!("{text}");
        repo.write(path, text);
        repo.check(&[]).stopped_before_clippy(&[path]);
    }
    repo.write(path, "[package]\n\n[lints]\nworkspace = true\n\n \n");
    repo.check(&[]).holds_except(NOTHING);
}

/// All of them are looked at, and only those that are wrong are named.
#[test]
fn every_crate_that_lacks_the_lints_is_named_and_no_other() {
    let repo = Repo::new();
    let wrong = ["lotaki-store", "lotaki-test"].map(|name| format!("crates/{name}/Cargo.toml"));
    for path in &wrong {
        repo.write(path, "[package]\n");
    }
    let checked = repo.check(&[]);
    checked.stopped_before_clippy(&wrong.each_ref().map(String::as_str));
    assert!(!checked.text.contains("crates/lotaki-core/Cargo.toml"));
}

/// Then it looked at nothing, and that isn't the same as finding nothing.
#[test]
fn if_cargo_names_no_crate_it_stops() {
    let repo = Repo::new();
    repo.cargo_knows(&[]);
    repo.check(&[]).stopped_in_the_lints(&[]);
    repo.does("metadata", "");
    repo.check(&[]).stopped_in_the_lints(&[]);
}

// Where the workspace and its crates are.

/// You can call the script through a link, and on a Mac with other letters. Cargo has a name of its
/// own for the folder then, and the crates are still found and checked.
#[test]
fn another_name_for_the_top_folder_changes_nothing() {
    let repo = Repo::new();
    symlink("repo", repo.at("../link")).unwrap();
    // The disk of a Mac doesn't tell letters apart, so there this name is there already. On any
    // other disk it's a link too.
    if !repo.at("../REPO").exists() {
        symlink("repo", repo.at("../REPO")).unwrap();
    }
    let names = ["lotaki-store", "lotaki-core", "lotaki-test"];
    // First the name that the script is called with, then the one that cargo has.
    for (called, answered) in [("link", "repo"), ("REPO", "repo"), ("repo", "REPO")] {
        println!("called as {called}, and cargo says {answered}");
        repo.cargo_knows_in(answered, &names);
        repo.check_in(called, &[]).holds_except(NOTHING);
        let hidden = "crates/lotaki-core/build.rs";
        repo.write(hidden, "// macro_rules\n");
        repo.check_in(called, &[]).stopped_in_the_lints(&[hidden]);
        repo.remove(hidden);
    }
}

/// Without it nobody knows where the crates should be.
#[test]
fn if_cargo_does_not_say_where_the_top_folder_is_it_stops() {
    let repo = Repo::new();
    let answer = fs::read_to_string(repo.at("../does/metadata")).unwrap();
    let top = format!("\"workspace_root\":\"{}\",", repo.dir().display());
    assert_eq!(answer.matches(&top).count(), 1);
    repo.does("metadata", &answer.replace(&top, ""));
    repo.check(&[]).stopped_in_the_lints(&[]);
}

/// The script looks for hidden code only in `crates`, and it builds each folder there as a crate.
/// These all have the list of lints, so that isn't what's wrong with them.
#[test]
fn a_crate_that_has_no_folder_of_its_own_under_crates_is_named() {
    let repo = Repo::new();
    for (path, named) in [
        ("Cargo.toml", "repo/Cargo.toml"),
        ("tools/x/Cargo.toml", "repo/tools/x/Cargo.toml"),
        ("crates/Cargo.toml", "repo/crates/Cargo.toml"),
        (
            "crates/lotaki-core/tests/helper/Cargo.toml",
            "crates/lotaki-core/tests/helper/Cargo.toml",
        ),
        // Outside the repository, also where only the end or the beginning of the path is right.
        ("../elsewhere/x/Cargo.toml", "elsewhere/x/Cargo.toml"),
        (
            "../elsewhere/crates/x/Cargo.toml",
            "elsewhere/crates/x/Cargo.toml",
        ),
        (
            "../repo 2/crates/x/Cargo.toml",
            "repo 2/crates/x/Cargo.toml",
        ),
    ] {
        println!("{path}");
        repo.write(
            path,
            "[package]\nname = \"x\"\n\n[lints]\nworkspace = true\n",
        );
        let right = ["lotaki-store", "lotaki-core"];
        let right = right.map(|name| repo.at(&format!("crates/{name}/Cargo.toml")));
        let [first, last] = right;
        // It isn't the first one and not the last.
        repo.cargo_answers(&repo.dir(), &[first, repo.at(path), last]);
        let checked = repo.check(&[]);
        checked.stopped_in_the_lints(&[named]);
        let other = checked.text.contains("crates/lotaki-core/Cargo.toml");
        assert!(!other, "it names a crate that's in the right place");
        repo.remove(path);
    }
    repo.cargo_knows(&["lotaki-store", "lotaki-core"]);
    repo.check(&[]).holds_except(NOTHING);
}

/// The repository can lie in a folder that's called like one of those the script looks for. Only the
/// folders inside a crate count.
#[test]
fn the_name_of_the_top_folder_does_not_matter() {
    let repo = Repo::new();
    let names = ["lotaki-store", "lotaki-core", "lotaki-test"];
    let rules = repo.at("../xraph-lang");
    let env = [("LOTAKI_RULES", rules.to_str().unwrap())];
    for folder in ["tests", "src"] {
        println!("{folder}");
        let place = format!("../{folder}/lotaki");
        repo.git(&["worktree", "add", "-q", "--detach", &place]);
        let folder = place.strip_prefix("../").unwrap();
        repo.cargo_knows_in(folder, &names);
        // Fine in this place, whatever is above it.
        repo.write(&format!("{place}/crates/lotaki-test/tests/a_tests.rs"), "");
        repo.check_in(folder, &env).holds_except(NOTHING);
        for path in [
            "crates/lotaki-core/src/main.rs",
            "crates/lotaki-core/build.rs",
        ] {
            let whole = format!("{place}/{path}");
            repo.write(&whole, "#[cfg(debug_assertions)]\n");
            repo.check_in(folder, &env).stopped_in_the_lints(&[path]);
            repo.remove(&whole);
        }
    }
}

// What would hide from the number of the coverage.

/// Puts the first text into each of the files, one at a time, and the other ones only into the first
/// file. The script stops each time and names the second path, which is the file or a folder above
/// it.
#[track_caller]
fn stops_at_each(files: &[(&str, &str)], texts: &[&str]) {
    let repo = Repo::new();
    let others = texts[1..].iter().map(|text| (&files[0], text));
    for ((path, named), text) in files.iter().map(|file| (file, &texts[0])).chain(others) {
        println!("{path}: {text}");
        if path.contains("/src/") && !path.ends_with("/lib.rs") {
            repo.declare(path);
        }
        let before = fs::read_to_string(repo.at(path)).ok();
        repo.write(path, text);
        repo.check(&[]).stopped_in_the_lints(&[named]);
        match before {
            Some(before) => repo.write(path, &before),
            None => repo.remove(named),
        }
    }
    // So it was only because of them.
    repo.check(&[]).holds_except(NOTHING);
}

/// `cargo llvm-cov` leaves them out without a word.
#[test]
fn a_file_that_the_coverage_would_miss_stops_it() {
    let files = [
        "crates/lotaki-store/src/write_tests.rs",
        "crates/lotaki-core/src/deep/er/write-tests.rs",
        // A Mac opens it for `mod write_tests;`, and then the name in the coverage is that one.
        "crates/lotaki-test/src/write_Tests.RS",
        "crates/lotaki-test/src/write-TESTS.rs",
        // It's fine in the `tests` folder of a crate, and not in one inside `src`.
        "crates/lotaki-store/src/tests/more_tests.rs",
    ];
    stops_at_each(&files.map(|path| (path, path)), &[""]);
}

/// A Mac finds `Src` when cargo asks for `src`. The crate has no other one here, because such a disk
/// can't hold both. The first file isn't named, so it's not only the folder that the script minds.
#[test]
fn the_folder_for_code_counts_in_any_letters() {
    let repo = Repo::new();
    repo.remove("crates/lotaki-core/src");
    repo.write("crates/lotaki-core/Src/lib.rs", "mod write_tests;\n");
    let path = "crates/lotaki-core/Src/write_tests.rs";
    repo.write(path, "");
    let checked = repo.check(&[]);
    checked.stopped_in_the_lints(&[path]);
    assert!(!checked.text.contains("Src/lib.rs"));
}

#[test]
fn a_folder_that_the_coverage_would_miss_stops_it() {
    let files = [
        "crates/lotaki-store/src/examples/b.rs",
        "crates/lotaki-core/src/deep/Examples/b.rs",
        "crates/lotaki-test/src/benches/b.rs",
        "crates/lotaki-store/src/deep/BENCHES/b.rs",
        // Here it takes a folder inside for a version, and the file for one of Rust's own.
        "crates/lotaki-store/src/rustc/b.rs",
        "crates/lotaki-core/src/deep/Rustc/b.rs",
    ];
    stops_at_each(&files.map(|path| (path, &path[..path.len() - 5])), &[""]);
}

/// Files where neither of the two words may stand, each with a reason to forget it. No two of them
/// differ only in their letters, because the disk of a Mac takes such names for one.
const SEARCHED: [&str; 9] = [
    "crates/lotaki-store/src/lib.rs",
    "crates/lotaki-core/src/deep/er/b.rs",
    "crates/lotaki-test/src/main.rs",
    // Not in `src`.
    "crates/lotaki-store/build.rs",
    // A Mac opens these for `mod a;` too.
    "crates/lotaki-store/src/a.RS",
    // These only look like files for tests.
    "crates/lotaki-store/src/test.rs",
    "crates/lotaki-store/src/mytests/b.rs",
    "crates/lotaki-core/src/Tests.rs",
    "crates/lotaki-core/src/c/TESTS/b.rs",
];

/// Code for the release build isn't there while the coverage is measured.
#[test]
fn a_word_about_debug_builds_stops_it() {
    let texts = [
        "#[cfg(not(debug_assertions))]\nfn a() {}\n",
        "fn a() -> bool {\n    cfg!(debug_assertions)\n}\n",
        "// Not in a comment either: debug_assertions\n",
    ];
    stops_at_each(&SEARCHED.map(|path| (path, path)), &texts);
}

/// A branch inside a macro isn't counted, so half of it could go without a test at 100%.
#[test]
fn a_macro_of_our_own_stops_it() {
    let texts = [
        "mod b {\n    macro_rules! twice {\n        ($a:expr) => {\n            $a + $a\n        };\n    }\n}\n",
        // Rust takes a space or a line break before the sign too.
        "macro_rules ! a {\n    () => {};\n}\n",
        "macro_rules\n! a {\n    () => {};\n}\n",
        "// Not in a comment either: macro_rules\n",
    ];
    stops_at_each(&SEARCHED.map(|path| (path, path)), &texts);
}

/// A macro, and code that's only there in one kind of build.
const BOTH_WORDS: &str =
    "macro_rules! a {\n    () => {};\n}\n#[cfg(debug_assertions)]\nfn b() {}\n";

/// A crate can be called `tests` itself. That makes its code no test.
#[test]
fn a_crate_called_tests_is_searched_like_any_other() {
    let repo = Repo::new();
    repo.member("tests");
    repo.cargo_knows(&["lotaki-store", "lotaki-core", "lotaki-test", "tests"]);
    repo.write("crates/tests/tests/x.rs", BOTH_WORDS);
    repo.write("crates/tests/src/tests.rs", BOTH_WORDS);
    repo.write("crates/tests/src/a/tests/b.rs", BOTH_WORDS);
    let first = "mod tests;\nmod b;\n";
    repo.write("crates/tests/src/lib.rs", first);
    repo.check(&[]).holds_except(NOTHING);
    for path in ["crates/tests/src/lib.rs", "crates/tests/build.rs"] {
        for text in ["// macro_rules\n", "// debug_assertions\n"] {
            repo.write(path, text);
            repo.check(&[]).stopped_in_the_lints(&[path]);
            repo.write(path, first);
        }
    }
}

/// None of these hides anything.
#[test]
fn names_and_words_that_only_look_like_them_are_fine() {
    let repo = Repo::new();
    for (path, text) in [
        // Not in `crates`.
        ("docs/prototypes/examples/b_tests.rs", BOTH_WORDS),
        ("bench/src/lib.rs", BOTH_WORDS),
        // Files for tests aren't measured, so both words may be there.
        ("crates/lotaki-test/tests/write_tests.rs", BOTH_WORDS),
        ("crates/lotaki-test/tests/common/mod.rs", BOTH_WORDS),
        ("crates/lotaki-store/src/tests.rs", BOTH_WORDS),
        ("crates/lotaki-store/src/b/tests.rs", BOTH_WORDS),
        ("crates/lotaki-store/src/c/tests/mod.rs", BOTH_WORDS),
        ("crates/lotaki-store/src/c/tests/deep/d.rs", BOTH_WORDS),
        // No Rust.
        ("crates/lotaki-store/README.md", BOTH_WORDS),
        // Other names.
        ("crates/lotaki-store/src/latests.rs", ""),
        ("crates/lotaki-store/src/write_test.rs", ""),
        ("crates/lotaki-store/src/write_tests_a.rs", ""),
        ("crates/lotaki-store/src/examples.rs", ""),
        ("crates/lotaki-store/src/my_examples/b.rs", ""),
        // Other words.
        (
            "crates/lotaki-store/src/a.rs",
            "mod macro_rules_here;\nmod no_macro_rules;\nmod debug_assertions_here;\nmod no_debug_assertions;\n",
        ),
    ] {
        repo.write(path, text);
        if path.contains("lotaki-store/src/") {
            repo.declare(path);
        }
    }
    repo.check(&[]).holds_except(NOTHING);
}

// Code that cargo doesn't know. It isn't built, so no lint and no coverage sees it.

/// A crate from a folder of ours, as a line of `rules.conf`.
const VENDORED: &str = "path_dependency a-tree vendor/a-tree MIT\n";

/// These have a check of their own, or they're no part of the engine.
#[test]
fn code_may_lie_where_cargo_or_somebody_else_looks_after_it() {
    let repo = Repo::new();
    repo.write("rules.conf", &format!("{CONF}{VENDORED}"));
    for path in ["studio/a", "vendor/a-tree", "docs/prototypes/a", "target/a"] {
        repo.write(&format!("{path}/Cargo.toml"), "");
        repo.write(&format!("{path}/src/deep/a.rs"), "");
    }
    for path in ["Cargo.toml", "crates/lotaki-core/build.rs"] {
        repo.write(path, "");
    }
    repo.write("crates/lotaki-core/tests/deep/a.rs", "");
    // `target` is left out even if today's builds go elsewhere.
    let env = [("CARGO_TARGET_DIR", "../my builds")];
    repo.check(&env).holds_except(NOTHING);
    // Without its line in `rules.conf` a folder is like any other.
    repo.write("rules.conf", CONF);
    let checked = repo.check(&env);
    checked.stopped_in_the_lints(&["vendor/a-tree/Cargo.toml"]);
}

#[test]
fn a_manifest_in_another_place_is_named() {
    let repo = Repo::new();
    for path in [
        "tools/x/Cargo.toml",
        "crates/lotaki-core/tests/helper/Cargo.toml",
    ] {
        repo.write(path, "");
        repo.check(&[]).stopped_in_the_lints(&[path]);
        repo.remove(path);
    }
    repo.check(&[]).holds_except(NOTHING);
}

/// It doesn't matter whether it's committed.
#[test]
fn rust_code_in_another_place_is_named() {
    let repo = Repo::new();
    for path in [
        "tools/a.rs",
        "crates/lotaki-core/more/a.rs",
        // At the top there's no crate, so these aren't part of one.
        "src/lib.rs",
        "tests/a.rs",
        "build.rs",
    ] {
        repo.write(path, "");
        repo.check(&[]).stopped_in_the_lints(&[path]);
        repo.commit("with this file");
        repo.check(&[]).stopped_in_the_lints(&[path]);
        repo.remove(path);
        repo.commit("without it");
    }
    repo.check(&[]).holds_except(NOTHING);
}

/// Git still has the file until the next commit. There's nothing left to check in it.
#[test]
fn a_file_that_was_just_deleted_stops_nothing() {
    let repo = Repo::new();
    let first = "crates/lotaki-core/src/lib.rs";
    let path = "crates/lotaki-core/src/old.rs";
    let before = fs::read_to_string(repo.at(first)).unwrap();
    repo.write(path, "");
    repo.declare(path);
    repo.commit("with this file");
    repo.check(&[]).holds_except(NOTHING);
    repo.remove(path);
    repo.write(first, &before);
    assert_eq!(repo.git(&["ls-files", path]), path);
    repo.check(&[]).holds_except(NOTHING);
}

/// Somebody forgot the line, or took it out for a moment.
#[test]
fn a_file_without_a_mod_line_is_named() {
    let repo = Repo::new();
    let place = "crates/lotaki-core/src";
    let first = format!("{place}/lib.rs");
    // The line of another crate is about another file.
    repo.write("crates/lotaki-store/src/lib.rs", "mod a;\nmod deep;\n");
    repo.write("crates/lotaki-store/src/a.rs", "");
    for (file, line) in [("a.rs", "mod a;"), ("deep/mod.rs", "mod deep;")] {
        let path = format!("{place}/{file}");
        repo.write(&path, "");
        for text in ["//! Nothing yet.\n", &format!("// {line}\n")] {
            repo.write(&first, text);
            repo.check(&[]).stopped_in_the_lints(&[&path]);
        }
        repo.write(&first, &format!("{line}\n"));
        repo.check(&[]).holds_except(NOTHING);
        repo.remove(&path);
    }
    // These begin a program, and the others have their line somewhere in the same crate.
    for (file, text) in [
        ("lib.rs", "pub mod a;\npub(crate) mod b;\n"),
        ("main.rs", ""),
        ("bin/c.rs", ""),
        ("a.rs", "mod d;\n"),
        ("b.rs", ""),
        ("a/d.rs", ""),
    ] {
        repo.write(&format!("{place}/{file}"), text);
    }
    repo.check(&[]).holds_except(NOTHING);
}

/// It works here, and it's missing for everybody else, because git leaves it out.
#[test]
fn an_ignored_file_with_code_is_named() {
    let repo = Repo::new();
    repo.write(".gitignore", "logs/\n");
    // No code, and no part of the engine.
    repo.write("crates/lotaki-core/logs/a.txt", "");
    repo.write("logs/a.rs", "");
    repo.check(&[]).holds_except(NOTHING);
    let path = "crates/lotaki-core/src/logs/mod.rs";
    repo.write(path, "");
    repo.declare(path);
    repo.check(&[]).stopped_in_the_lints(&[path]);
}

// What stops it before anything else.

#[test]
fn another_compiler_stops_it_before_the_first_call() {
    let repo = Repo::new();
    for other in [
        "1.0.0",
        "1.100.0",
        "1.102.0",
        "1.101.1",
        "1.101.0-nightly",
        "1.101.00",
        "11.101.0",
        "",
    ] {
        repo.program("rustc", &rustc(other, "exit 1"));
        let found = format!("rustc {other}");
        repo.check(&[]).stopped_at_once(&[RUST, &found]);
    }
    repo.program("rustc", "exit 1");
    repo.check(&[]).stopped_at_once(&[RUST]);
}

/// Then `cargo` could be any program, and it could say anything.
#[test]
fn a_file_that_can_replace_the_compiler_stops_it_before_the_first_call() {
    let repo = Repo::new();
    for path in [
        "rust-toolchain",
        "rust-toolchain.toml",
        ".cargo/config.toml",
    ] {
        println!("{path}");
        let first = path.split('/').next().unwrap();
        repo.write(path, "");
        repo.check(&[]).stopped_at_once(&[first]);
        let in_ci = [("CI", "true"), ("RULES_BASE", "main")];
        repo.check(&in_ci).stopped_at_once(&[first]);
        repo.remove(first);
        // A link counts too, also one that leads nowhere yet.
        symlink("../nowhere", repo.at(first)).unwrap();
        repo.check(&[]).stopped_at_once(&[first]);
        repo.remove(first);
    }
    repo.check(&[]).holds_except(NOTHING);
}

#[test]
fn in_ci_it_needs_to_know_where_the_change_begins() {
    let repo = Repo::new();
    for env in [&[("CI", "true")][..], &[("CI", "1"), ("RULES_BASE", "")]] {
        repo.check(env).stopped_at_once(&["RULES_BASE"]);
    }
    repo.check(&[("CI", "true"), ("RULES_BASE", "main")])
        .holds_except(NO_COMMIT);
    repo.check(&[("CI", "")]).holds_except(NOTHING);
}

/// A run without the tool would say nothing about the coverage, so there is none. You learn that
/// before you've waited for everything else.
#[test]
fn without_the_tool_for_coverage_it_stops_before_the_first_step() {
    let repo = Repo::new();
    repo.does("llvm-cov --version", "exit 101");
    for env in [&[][..], &[("RULES_BASE", "main")]] {
        let checked = repo.check(env);
        checked.stopped_before_the_first_step(&["cargo-llvm-cov"]);
    }
}

// Where the change begins.

#[test]
fn a_base_that_does_not_exist_stops_it() {
    let repo = Repo::new();
    for base in [
        "nowhere",
        "1234567890123456789012345678901234567890",
        "--all",
    ] {
        let checked = repo.check(&[("RULES_BASE", base)]);
        checked.stopped_before_the_first_step(&[]);
    }
}

/// Without a commit in common there's nothing to compare with.
#[test]
fn a_branch_with_another_history_stops_it() {
    let repo = Repo::new();
    repo.git(&["checkout", "-q", "--orphan", "other"]);
    repo.commit("the first one here");
    let checked = repo.check(&[("RULES_BASE", "main")]);
    checked.stopped_before_the_first_step(&["main"]);
}

/// The other branch got a commit in the meantime. This one doesn't have it, and it hasn't lost it
/// either.
#[test]
fn a_branch_that_is_behind_is_compared_with_the_commit_where_it_left() {
    let repo = Repo::new();
    let left = repo.commit("the last one in common");
    repo.git(&["checkout", "-q", "-b", "mine"]);
    repo.commit("mine");
    repo.git(&["checkout", "-q", "main"]);
    let theirs = repo.commit("theirs");
    repo.git(&["checkout", "-q", "mine"]);
    for base in ["main", &theirs, &left] {
        let checked = repo.check(&[("RULES_BASE", base)]);
        assert_eq!(checked.rules("change"), ["--base", &left]);
        checked.holds_except("the level was not checked, branches were not measured");
        let line = |line: &str| line.starts_with("base: ") && line.contains(&left);
        assert!(
            checked.text.lines().any(line),
            "it should say which commit it took"
        );
    }
}

/// Pieces are built in one, next to the folder that stays on `main`.
#[test]
fn a_linked_worktree_is_checked_like_any_other_folder() {
    let repo = Repo::new();
    let left = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["worktree", "add", "-q", "-b", "mine", "../tree"]);
    repo.cargo_knows_in("tree", &["lotaki-store", "lotaki-core", "lotaki-test"]);
    repo.commit("only on main");
    let checked = repo.check_in("tree", &[("RULES_BASE", "main")]);
    checked.holds_except(NO_COMMIT);
    assert_eq!(checked.rules("change"), ["--base", &left]);
}

/// Then the last line says so. Otherwise a check of `main` against itself would look like one of the
/// change. What isn't committed is no commit.
#[test]
fn without_a_commit_since_the_base_the_last_line_says_so() {
    let repo = Repo::new();
    let first = repo.git(&["rev-parse", "HEAD"]);
    repo.git(&["checkout", "-q", "-b", "mine"]);
    repo.git(&["checkout", "-q", "main"]);
    repo.write("crates/lotaki-core/src/lib.rs", "//! Not committed.\n");
    for base in ["main", "HEAD", &first] {
        repo.check(&[("RULES_BASE", base)]).holds_except(NO_COMMIT);
    }
    repo.commit("one more");
    let checked = repo.check(&[("RULES_BASE", &first)]);
    checked.holds_except("the level was not checked, branches were not measured");
    // Now `main` is ahead of this one.
    repo.git(&["checkout", "-q", "mine"]);
    let checked = repo.check(&[("RULES_BASE", "main")]);
    checked.holds_except(NO_COMMIT);
    assert_eq!(checked.rules("change"), ["--base", &first]);
}

/// Git sets these for a hook, and they would lead to another repository.
#[test]
fn it_looks_at_its_own_repository_even_in_a_hook() {
    let repo = Repo::new();
    let base = repo.git(&["rev-parse", "HEAD"]);
    repo.commit("one more");
    let other = Repo::new();
    other.commit("of another repository");
    let folder = other.at(".git");
    let folder = folder.to_str().unwrap();
    let checked = repo.check(&[("RULES_BASE", &base), ("GIT_DIR", folder)]);
    assert_eq!(checked.code, 0, "everything holds here");
    assert_eq!(checked.rules("change"), ["--base", &base]);
}

// Branches of the projects that only live in the same tree.

/// A branch with these files, each in a commit of its own, and the commit where it left `main`.
fn a_branch_that_changes(files: &[&str]) -> (Repo, String) {
    let repo = Repo::with_branches();
    let left = repo.commit("the last one in common");
    repo.git(&["checkout", "-q", "-b", "mine"]);
    for file in files {
        repo.write(file, "one more\n");
        repo.commit(file);
    }
    (repo, left)
}

/// CI always sets `RULES_ALLOW_OUTSIDE`. `rules` looks at the change, and there's nothing else to
/// check.
#[test]
fn a_change_that_is_only_outside_the_engine_needs_no_cargo() {
    let (repo, left) = a_branch_that_changes(&["studio/a.ts", "site/b/c.md"]);
    let checked = repo.check(&[("RULES_BASE", "main"), ("RULES_ALLOW_OUTSIDE", "1")]);
    assert_eq!(checked.code, 0, "everything holds here");
    let mut words = checked.rules("change").to_vec();
    words.sort_unstable();
    assert_eq!(words, ["--allow-outside", "--base", &left]);
    assert_eq!(checked.steps(), ["rules change"]);
    assert!(checked.last().starts_with("everything holds"));
    assert!(!checked.last().contains("no commit was compared"));
}

/// The short run has nothing to compare either if none of it is committed.
#[test]
fn without_a_commit_the_short_run_says_so_too() {
    let (repo, _) = a_branch_that_changes(&["studio/a.ts"]);
    let head = repo.git(&["rev-parse", "HEAD"]);
    repo.write("studio/a.ts", "not committed\n");
    repo.write("site/new.md", "not committed\n");
    let checked = repo.check(&[("RULES_BASE", &head), ("RULES_ALLOW_OUTSIDE", "1")]);
    assert_eq!(checked.code, 0, "everything holds here");
    assert_eq!(checked.steps(), ["rules change"]);
    assert!(checked.last().starts_with("everything holds, except: "));
    assert!(checked.last().contains("no commit was compared"));
}

/// `rules` refuses such a mix in one commit, and only if it doesn't get the option. The engine is
/// checked in full.
#[test]
fn a_change_of_the_engine_is_never_left_out() {
    let mixed = ["studio/a.ts", "crates/lotaki-store/src/main.rs"];
    let (repo, left) = a_branch_that_changes(&mixed);
    let env = [("RULES_BASE", "main"), ("RULES_ALLOW_OUTSIDE", "1")];
    let checked = repo.check(&env);
    assert_eq!(checked.code, 0, "everything holds here");
    assert_eq!(checked.steps().len(), STEPS.len());
    assert_eq!(checked.rules("change"), ["--base", &left]);
    repo.does("rules change", "exit 1");
    repo.check(&env).stopped();
}

/// Nobody can leave the engine out by accident, also not with a value that means no.
#[test]
fn a_change_outside_is_checked_like_any_other_unless_the_setting_is_1() {
    let (repo, left) = a_branch_that_changes(&["studio/a.ts"]);
    let base = ("RULES_BASE", "main");
    for value in [None, Some("0"), Some("yes"), Some(""), Some("10")] {
        let set = value.map(|value| ("RULES_ALLOW_OUTSIDE", value));
        let env: Vec<_> = [base].into_iter().chain(set).collect();
        let checked = repo.check(&env);
        checked.holds_except("the level was not checked");
        assert_eq!(checked.rules("change"), ["--base", &left]);
        assert_eq!(checked.steps().len(), STEPS.len());
    }
}

// The level and the last line.

#[test]
fn the_level_is_handed_on() {
    let repo = Repo::new();
    let head = repo.git(&["rev-parse", "HEAD"]);
    let checked = repo.check(&[("RULES_BASE", "main"), ("RULES_LEVEL", "B")]);
    assert_eq!(checked.rules("change"), ["--base", &head, "--level", "B"]);
    checked.holds_except("no commit was compared, branches were not measured");
    // Without a base nothing looks at the level.
    let checked = repo.check(&[("RULES_LEVEL", "B")]);
    checked.holds_except(NOTHING);
    assert!(!checked.steps().contains(&"rules change"));
}

#[test]
fn the_last_line_names_everything_that_was_not_checked() {
    let level = ("RULES_LEVEL", "C");
    let no_commit = ("RULES_BASE", "main");
    let repo = Repo::new();
    let first = repo.commit("the one before the change");
    repo.git(&["checkout", "-q", "-b", "mine"]);
    repo.commit("the change");
    let base = ("RULES_BASE", first.as_str());
    repo.check(&[]).holds_except(NOTHING);
    repo.check(&[base])
        .holds_except("the level was not checked, branches were not measured");
    repo.check(&[base, level])
        .holds_except("branches were not measured");
    let repo = Repo::with_branches();
    repo.check(&[])
        .holds_except("changes were not checked, the level was not checked");
    repo.check(&[no_commit])
        .holds_except("no commit was compared, the level was not checked");
    repo.check(&[no_commit, level])
        .holds_except("no commit was compared");
    // Now nothing is left out, so it can't say that something is.
    let first = repo.git(&["rev-parse", "HEAD"]);
    repo.commit("the change");
    let checked = repo.check(&[("RULES_BASE", &first), level]);
    assert_eq!(checked.code, 0, "everything holds here");
    assert!(checked.last().starts_with("everything holds"));
    for word in [" not ", "no commit"] {
        assert!(!checked.last().contains(word));
    }
}

// Your own settings.

/// Colours would stand between the words that `rules` looks for, and your own settings can make
/// cargo or a test print more, less or in another order, or a check pass that shouldn't.
#[test]
fn your_own_settings_change_nothing() {
    let repo = Repo::with_branches();
    repo.write("../settings.txt", "");
    let checked = repo.check(&[
        ("RULES_BASE", "main"),
        ("CARGO_TERM_COLOR", "always"),
        ("CARGO_TERM_VERBOSE", "true"),
        ("CARGO_TERM_QUIET", "true"),
        ("CARGO_ENCODED_RUSTFLAGS", "--cfg=x"),
        ("CARGO_BUILD_TARGET", "x"),
        ("CARGO_BUILD_WARNINGS", "allow"),
        ("CARGO_PROFILE_RELEASE_DEBUG_ASSERTIONS", "true"),
        ("CARGO_LLVM_COV_SETUP", "yes"),
        ("RUST_TEST_THREADS", "1"),
        ("RUST_TEST_NOCAPTURE", "1"),
        ("RUST_TEST_SOMETHING_NEW", "one\ntwo"),
        ("RUST_BACKTRACE", "1"),
        ("RUSTFLAGS", "--cap-lints allow"),
        ("RUSTDOCFLAGS", "--cfg x"),
        ("RUSTC", "/not/there"),
        ("RUSTC_WRAPPER", "/not/there"),
        ("RUSTC_BOOTSTRAP", "1"),
        ("CLIPPY_CONF_DIR", "/not/there"),
        // These only say where things are, and how much runs at once.
        ("CARGO_HOME", "/a/home"),
        ("CARGO_TARGET_DIR", "/a/target"),
        ("CARGO_BUILD_JOBS", "3"),
        ("RUSTUP_HOME", "/a/rustup"),
        ("RUSTUP_TOOLCHAIN", "one"),
    ]);
    assert_eq!(checked.code, 0, "everything holds here");
    let settings = fs::read_to_string(repo.at("../settings.txt")).unwrap();
    // The script sets these two itself. Which call has to get them is checked elsewhere.
    let its_own = ["CARGO_LLVM_COV_SETUP=no", "CARGO_BUILD_WARNINGS=deny"];
    for step in STEPS {
        let start = format!("{step}: ");
        let got = settings
            .lines()
            .filter_map(|line| line.strip_prefix(&start));
        let kept: Vec<&str> = got.filter(|setting| !its_own.contains(setting)).collect();
        let expected = [
            "CARGO_BUILD_JOBS=3",
            "CARGO_HOME=/a/home",
            "CARGO_TARGET_DIR=/a/target",
            "CARGO_TERM_COLOR=never",
            "RUSTUP_HOME=/a/rustup",
            "RUSTUP_TOOLCHAIN=one",
        ];
        assert_eq!(kept, expected, "{step}");
    }
}

// Coverage.

/// The options for the whole workspace, for each number, and for the lines that no test reaches.
#[track_caller]
fn measures_everything(checked: &Checked) {
    let words = format!(" {} ", checked.call("llvm-cov").text());
    for option in [
        "--workspace",
        "--locked",
        "--show-missing-lines",
        "--fail-under-lines 100",
        "--fail-under-functions 100",
        "--fail-under-regions 100",
    ] {
        assert!(words.contains(&format!(" {option} ")), "without {option}");
    }
    assert!(!words.contains(" --ignore"), "a file is left out");
}

#[test]
fn every_line_function_and_region_has_to_be_covered() {
    let checked = Repo::new().check(&[]);
    measures_everything(&checked);
    // This compiler can't count branches, and the option would be an error.
    let words = &checked.call("llvm-cov").words;
    assert!(!words.contains(&"--branch".to_string()));
    checked.holds_except(NOTHING);
}

/// There's no option for a minimum on branches, so the script reads the numbers.
#[test]
fn every_branch_has_to_be_covered_if_the_compiler_can_count_them() {
    let repo = Repo::with_branches();
    for (count, covered) in [(120, 120), (0, 0)] {
        repo.does("llvm-cov report", &report(count, covered));
        let checked = repo.check(&[]);
        checked.holds_except("changes were not checked, the level was not checked");
        measures_everything(&checked);
        let words = &checked.call("llvm-cov").words;
        assert!(words.contains(&"--branch".to_string()));
    }
    for (count, covered) in [(120, 119), (12, 1), (1, 0)] {
        repo.does("llvm-cov report", &report(count, covered));
        repo.check(&[]).stopped();
    }
    for nothing in [
        "",
        "echo '{}'",
        "echo '{\"data\":[{\"totals\":{\"lines\":{}}}]}'",
    ] {
        println!("the report: {nothing}");
        repo.does("llvm-cov report", nothing);
        repo.check(&[]).stopped();
    }
}

/// The tool would download a missing part of the compiler. It has to stop instead.
#[test]
fn the_tool_for_coverage_downloads_nothing() {
    let repo = Repo::new();
    repo.does("llvm-cov", "echo \"setup: $CARGO_LLVM_COV_SETUP\"");
    for env in [&[][..], &[("CARGO_LLVM_COV_SETUP", "yes")]] {
        let checked = repo.check(env);
        checked.holds_except(NOTHING);
        assert!(checked.text.contains("setup: no\n"), "it may download");
    }
}
