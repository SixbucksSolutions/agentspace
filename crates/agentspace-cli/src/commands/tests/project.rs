//! `project create` (lease-api.md, `agentspace project create`; docs/state.md, The project list;
//! D191 P1 to P7; #0510), in throwaway homes, with a stand-in for the GitHub token's step.
//!
//! RFC 2119 keywords; the capitals are load-bearing. **No test here reads the real project list or
//! holds a real token**, and a failure MUST NOT print a token or an environment.

use std::fs;

use agentspace_hosts::{HostsError, hosts_lock_path, projects_path, try_lock};
use agentspace_state::{GithubToken, OutputKind, StateFailure, validate_output};

use super::*;
use crate::commands::TokenStep;
use crate::commands::project::{create_locking, operator_beside};
use crate::{LeaseError, ParsedCommand};

/// The token's step of every world that no `project create` runs in: a tripwire.
pub(crate) struct NoTokenStep;

impl TokenStep for NoTokenStep {
    fn stored(&self, _: &Path, _: &str) -> Result<Option<GithubToken>, StateFailure> {
        panic!("A command took the GitHub token's step")
    }
    fn at_console(&self) -> bool {
        panic!("A command asked whether there is a console")
    }
    fn run_operator(&self, _: &Path, _: &str) {
        panic!("A command ran the operator")
    }
}

/// A made-up token, in the form of a real one.
const TOKEN: &str = "github_pat_11S06TESTMARKERxxxxxxxxxxxxxxxxxxxx";

/// What the stand-in's token store holds.
#[derive(Clone, Copy, PartialEq)]
enum Store {
    Nothing,
    Token,
    Unusable,
}

/// What the stand-in's operator does to the store.
type Operator<'a> = Box<dyn Fn(&Cell<Store>) + 'a>;

/// The stand-in for the token's step: a store, whether there is a console, and what the operator
/// does when it is run, each run recorded with what it was given.
struct Step<'a> {
    store: Cell<Store>,
    console: bool,
    operator: Operator<'a>,
    runs: RefCell<Vec<(PathBuf, String)>>,
}

impl<'a> Step<'a> {
    fn new(store: Store, console: bool) -> Step<'a> {
        Step {
            store: Cell::new(store),
            console,
            operator: Box::new(|_| {}),
            runs: RefCell::new(Vec::new()),
        }
    }

    fn doing(mut self, operator: impl Fn(&Cell<Store>) + 'a) -> Step<'a> {
        self.operator = Box::new(operator);
        self
    }
}

impl TokenStep for Step<'_> {
    fn stored(&self, _: &Path, _: &str) -> Result<Option<GithubToken>, StateFailure> {
        match self.store.get() {
            Store::Nothing => Ok(None),
            Store::Token => Ok(Some(GithubToken::new(TOKEN.to_owned(), NOW))),
            Store::Unusable => Err(StateFailure::NotDecrypted),
        }
    }
    fn at_console(&self) -> bool {
        self.console
    }
    fn run_operator(&self, own_exe: &Path, project: &str) {
        self.runs
            .borrow_mut()
            .push((own_exe.to_path_buf(), project.to_owned()));
        (self.operator)(&self.store);
    }
}

type Runner<'a> = &'a dyn Fn(ParsedCommand, &World<'_>) -> Result<Value, LeaseError>;

/// Runs `project create` and `args` in the world of `env`, whose driver fails the test when it is
/// asked anything.
fn run_through(env: &Env, args: &[&str], step: &dyn TokenStep, runner: Runner<'_>) -> Outcome {
    let log: Log = Rc::default();
    let mut fake = Fake::new("ec2", &log);
    let asked = log.clone();
    fake.on_sign_in = Box::new(move || {
        asked.borrow_mut().push("check_sign_in".to_owned());
        SignIn::Expired
    });
    let drivers: Vec<Box<dyn Driver>> = vec![Box::new(fake)];
    let vars = env.vars.clone();
    let world = World {
        var: &move |name| vars.get(name).cloned(),
        cwd: Some(env.dir.path()),
        own_exe: &env.own_exe,
        now: &|| NOW,
        sleep: &|_| panic!("It MUST NOT sleep"),
        reach_bound: std::time::Duration::ZERO,
        new_id: &|| panic!("It MUST NOT draw an ID"),
        drivers: &drivers,
        token: step,
        talk: &env.talk,
    };
    let args: Vec<OsString> = ["project", "create"]
        .iter()
        .chain(args)
        .map(OsString::from)
        .collect();
    let out = crate::run::execute_with(&args, &world, runner);
    assert!(log.borrow().is_empty(), "A driver was asked: {log:?}");
    // The token shows in nothing it prints, whatever the run was.
    for stream in [&out.stdout, &out.stderr] {
        assert!(!holds(stream, TOKEN), "The token was printed");
    }
    out
}

fn holds(bytes: &[u8], text: &str) -> bool {
    bytes.windows(text.len()).any(|w| w == text.as_bytes())
}

fn run_with(env: &Env, args: &[&str], step: &dyn TokenStep) -> Outcome {
    run_through(env, args, step, &crate::commands::run)
}

/// A run with no token stored and no console, which MUST NOT run the operator.
fn run(env: &Env, args: &[&str]) -> Outcome {
    let step = Step::new(Store::Nothing, false);
    let out = run_with(env, args, &step);
    assert!(step.runs.borrow().is_empty(), "The operator was run");
    out
}

fn put_list(env: &Env, bytes: impl AsRef<[u8]>) {
    let path = projects_path(env.dir.path());
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn list_bytes(env: &Env) -> Vec<u8> {
    fs::read(projects_path(env.dir.path())).unwrap()
}

fn list_text(env: &Env) -> String {
    String::from_utf8(list_bytes(env)).unwrap()
}

/// The list's entries, `entries` separated by commas, as the program writes it.
fn list_of(entries: &str) -> String {
    format!("{{\"version\":0,\"projects\":[{entries}]}}\n")
}

const OLD: &str = r#"{"name":"old","approved":"2026-11-20","repository":"Example/old"}"#;

fn missing_line(project: &str, why: &str) -> String {
    format!(
        "agentspace project create: The GitHub token of {project} {why}. A lease works without it; \
         gh and git over https on the project's hosts wait for it. To store it, a person runs this \
         at a console: agentspace-operator github-token -Project {project}\n"
    )
}

/// The stdout of a run that succeeded, checked against its schema.
#[track_caller]
fn printed(out: &Outcome) -> String {
    let stderr = String::from_utf8(out.stderr.clone()).unwrap();
    assert_eq!(out.exit_code, 0, "{stderr}");
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    let doc: Value = serde_json::from_str(&text).unwrap();
    assert!(validate_output(OutputKind::ProjectCreate, &doc), "{text}");
    text
}

/// Asserts that a run failed with this one error document and nothing on stdout.
#[track_caller]
fn refused(out: &Outcome, code: &str, field: Option<&str>, message: &str) {
    assert!(out.stdout.is_empty());
    let doc: Value = serde_json::from_slice(&out.stderr).unwrap();
    assert_eq!(doc["message"], message);
    assert_eq!(doc["code"], code);
    assert_eq!(doc.get("field").and_then(Value::as_str), field);
    assert!(validate_output(OutputKind::Error, &doc), "{doc}");
    let exit = if code == "internal" { 1 } else { 2 };
    assert_eq!(out.exit_code, exit);
}

#[test]
fn a_first_project_starts_the_list_dated_today_and_no_lease_file_is_touched() {
    let env = Env::new();
    let out = run(&env, &[" Demo ", "--repository", "Example/Demo"]);
    assert_eq!(
        printed(&out),
        "{\"name\":\"demo\",\"created\":true,\"platforms\":[\"linux/arm64\"],\"repository\":\"Example/Demo\",\"github_token\":\"missing\"}\n"
    );
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        missing_line("demo", "is not stored")
    );
    // NOW is 2027-01-15T08:00:00Z.
    assert_eq!(
        list_text(&env),
        list_of(
            r#"{"name":"demo","approved":"2027-01-15","repository":"Example/Demo","disks_end":true}"#
        )
    );
    let mut files: Vec<String> = fs::read_dir(env.state_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, ["hosts.lock", "projects.json"]);
}

#[test]
fn a_second_project_leaves_every_other_entry_as_it_was_member_for_member() {
    let env = Env::new();
    put_list(
        &env,
        "\u{feff} {\"projects\" : [\r\n  {\"repository\":\"Example/a\", \"platforms\":[{\"approved\":\"2026-11-26\",\"platform\":\"linux/amd64\"},\t{\"platform\":\"linux/arm64\",\"approved\":\"2026-11-20\"}],\"approved\":\"2026-11-20\",\"name\":\"a\"},\n{\"name\":\"b\",\"approved\":\"2026-11-21\"} ], \"version\":0 }\r\n",
    );
    let out = run(&env, &["demo"]);
    assert!(printed(&out).contains(r#""created":true,"#));
    assert_eq!(
        list_text(&env),
        "{\"projects\":[{\"repository\":\"Example/a\",\"platforms\":[{\"approved\":\"2026-11-26\",\"platform\":\"linux/amd64\"},{\"platform\":\"linux/arm64\",\"approved\":\"2026-11-20\"}],\"approved\":\"2026-11-20\",\"name\":\"a\"},{\"name\":\"b\",\"approved\":\"2026-11-21\"},{\"name\":\"demo\",\"approved\":\"2027-01-15\",\"repository\":\"Example/demo\",\"disks_end\":true}],\"version\":0}\n"
    );
}

#[test]
fn each_platform_is_written_as_given_once_each_and_linux_arm64_alone_is_left_out() {
    let dated = |platforms: &[&str]| {
        let all: Vec<String> = platforms
            .iter()
            .map(|p| format!(r#"{{"platform":"{p}","approved":"2027-01-15"}}"#))
            .collect();
        format!(r#""platforms":[{}],"#, all.join(","))
    };
    let cases: [(&[&str], &[&str]); 9] = [
        (&[], &["linux/arm64"]),
        (&["linux/arm64"], &["linux/arm64"]),
        (&[" Linux/AARCH64/v8 ", "linux/arm64"], &["linux/arm64"]),
        (&["linux/amd64"], &["linux/amd64"]),
        (&["linux/x86_64"], &["linux/amd64"]),
        (&["windows/x86-64"], &["windows/amd64"]),
        (&["windows/amd64"], &["windows/amd64"]),
        (
            &["linux/amd64", "linux/arm64", "LINUX/amd64"],
            &["linux/amd64", "linux/arm64"],
        ),
        (
            &["windows/amd64", "linux/aarch64", "linux/amd64"],
            &["windows/amd64", "linux/arm64", "linux/amd64"],
        ),
    ];
    for (given, want) in cases {
        let env = Env::new();
        put_list(&env, list_of(OLD));
        let mut args = vec!["demo"];
        for platform in given {
            args.extend(["--platform", platform]);
        }
        let doc: Value = serde_json::from_str(&printed(&run(&env, &args))).unwrap();
        assert_eq!(doc["platforms"], serde_json::json!(want), "{given:?}");
        let member = if want == ["linux/arm64"] {
            String::new()
        } else {
            dated(want)
        };
        let entry = format!(
            r#"{OLD},{{"name":"demo","approved":"2027-01-15",{member}"repository":"Example/demo","disks_end":true}}"#
        );
        assert_eq!(list_text(&env), list_of(&entry), "{given:?}");
    }
}

#[test]
fn a_value_that_is_refused_names_the_first_bad_one_and_makes_nothing() {
    let project = "Project '-x' is not a project name. Use 1 to 32 letters, digits and '-', \
                   starting and ending with a letter or digit.";
    let form = "Platform 'linux' is not an os/arch pair. Give one as in 'linux/arm64'.";
    let unsupported = |p: &str| {
        format!(
            "Platform '{p}' is not one agentspace has. Use linux/arm64, linux/amd64 or \
             windows/amd64."
        )
    };
    let repository = "Repository ' demo' is not a GitHub repository. Give it as <owner>/<name>, as \
                      in 'example/demo'.";
    let cases: [(&[&str], &str, String); 8] = [
        (
            &["--repository", " demo", "--platform", "linux", "-x"],
            "",
            String::new(),
        ),
        (
            &["--repository", " demo", "--platform", "linux", "x_y"],
            "project",
            project.replace("-x", "x_y"),
        ),
        (
            &["--repository", " demo", "--platform", "linux", "demo"],
            "platform",
            form.to_owned(),
        ),
        (
            &[
                "demo",
                "--platform",
                "linux/arm64",
                "--platform",
                "linux/amd64/v3",
                "--platform",
                "linux",
            ],
            "platform",
            unsupported("linux/amd64/v3"),
        ),
        (
            &["demo", "--platform", "linux", "--platform", "windows/arm64"],
            "platform",
            form.to_owned(),
        ),
        (
            &["demo", "--platform", " Darwin/arm64"],
            "platform",
            unsupported(" Darwin/arm64"),
        ),
        (
            &["demo", "--repository", " demo"],
            "repository",
            repository.to_owned(),
        ),
        (
            &["", "--platform", "linux"],
            "project",
            project.replace("-x", ""),
        ),
    ];
    for (args, field, message) in cases {
        let env = Env::new();
        let out = run(&env, args);
        if field.is_empty() {
            // `-x` is an unknown option, a usage error, which comes before every value's.
            refused(
                &out,
                "usage",
                None,
                "Unknown option '-x' for agentspace project create. Run 'agentspace project create \
                 --help'.",
            );
        } else {
            refused(&out, "invalid_value", Some(field), &message);
        }
        assert!(!env.state_dir().exists(), "{args:?}");
    }
}

/// An entry with three platforms, and one a person wrote with none and no repository.
const LISTED: &str = "\u{feff}{ \"version\": 0, \"projects\": [\n  {\"name\":\"demo\",\"approved\":\"2026-11-20\",\"platforms\":[{\"platform\":\"windows/amd64\",\"approved\":\"2026-11-21\"},{\"platform\":\"linux/amd64\",\"approved\":\"2026-11-22\"}],\"repository\":\"Example/Demo\"},\n  {\"name\":\"bare\",\"approved\":\"2026-11-20\"} ] }\r\n";

#[test]
fn a_repeat_that_agrees_changes_not_a_byte_and_prints_the_entry() {
    for args in [
        &["demo"][..],
        &["DEMO", "--repository", " example/DEMO "],
        &[
            "demo",
            "--platform",
            "linux/x86_64",
            "--platform",
            "windows/amd64",
        ],
        &[
            "demo",
            "--platform",
            "windows/amd64",
            "--platform",
            "linux/amd64",
            "--repository",
            "Example/Demo",
        ],
    ] {
        let env = Env::new();
        put_list(&env, LISTED);
        let out = run(&env, args);
        assert_eq!(
            printed(&out),
            "{\"name\":\"demo\",\"created\":false,\"platforms\":[\"windows/amd64\",\"linux/amd64\"],\"repository\":\"Example/Demo\",\"github_token\":\"missing\"}\n",
            "{args:?}"
        );
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            missing_line("demo", "is not stored")
        );
        assert_eq!(list_text(&env), LISTED, "{args:?}");
    }
}

#[test]
fn a_repeat_that_differs_is_refused_platform_first_and_changes_nothing() {
    let platform = "Project 'demo' is already listed, for windows/amd64, linux/amd64, and \
                    --platform differs. Nothing was changed; agentspace's keeper changes an entry.";
    let bare = "Project 'bare' is already listed, for linux/arm64, and --platform differs. Nothing \
                was changed; agentspace's keeper changes an entry.";
    let repository = "Project 'demo' is already listed, with repository 'Example/Demo', not ' \
                      Example/other'. Nothing was changed; agentspace's keeper changes an entry.";
    let no_repository = "Project 'bare' is already listed, with no repository. Nothing was changed; \
                         agentspace's keeper changes an entry.";
    let cases: [(&[&str], &str, &str); 7] = [
        (&["demo", "--platform", "linux/amd64"], "platform", platform),
        (&["demo", "--platform", "linux/arm64"], "platform", platform),
        (
            &[
                "demo",
                "--platform",
                "linux/arm64",
                "--platform",
                "linux/amd64",
                "--repository",
                "Example/other",
            ],
            "platform",
            platform,
        ),
        (
            &[
                "demo",
                "--platform",
                "linux/arm64",
                "--platform",
                "linux/amd64",
                "--platform",
                "windows/amd64",
            ],
            "platform",
            platform,
        ),
        (&["bare", "--platform", "linux/amd64"], "platform", bare),
        (
            &["demo", "--repository", " Example/other"],
            "repository",
            repository,
        ),
        (
            &["bare", "--repository", "Example/bare"],
            "repository",
            no_repository,
        ),
    ];
    for (args, field, message) in cases {
        let env = Env::new();
        put_list(&env, LISTED);
        refused(&run(&env, args), "invalid_value", Some(field), message);
        assert_eq!(list_text(&env), LISTED, "{args:?}");
    }
}

#[test]
fn an_entry_with_no_repository_has_no_token_and_asks_nobody_even_at_a_console() {
    let env = Env::new();
    put_list(&env, LISTED);
    let step = Step::new(Store::Token, true);
    let out = run_with(&env, &["bare", "--platform", "linux/arm64"], &step);
    assert_eq!(
        printed(&out),
        "{\"name\":\"bare\",\"created\":false,\"platforms\":[\"linux/arm64\"],\"github_token\":\"missing\"}\n"
    );
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "agentspace project create: Project bare has no repository on the project list, so no \
         GitHub token can be stored for it. Agentspace's keeper adds one.\n"
    );
    assert!(step.runs.borrow().is_empty());
    assert_eq!(list_text(&env), LISTED);
}

#[test]
fn the_default_repository_takes_the_lists_one_owner_as_its_first_entry_spells_it() {
    const NONE: &str = "Option --repository is needed, as <owner>/<name>: no listed project has a \
                        repository to take the owner from. Nothing was changed. Run 'agentspace \
                        project create --help'.";
    const TWO: &str = "Option --repository is needed, as <owner>/<name>: the listed projects' \
                       repositories have more than one owner. Nothing was changed. Run 'agentspace \
                       project create --help'.";
    let bare = r#"{"name":"bare","approved":"2026-11-20"}"#;
    let same = r#"{"name":"same","approved":"2026-11-20","repository":"EXAMPLE/same"}"#;
    let other = r#"{"name":"other","approved":"2026-11-20","repository":"Example-2/other"}"#;
    let cases: [(Option<String>, Result<&str, &str>); 7] = [
        (
            Some(list_of(&format!("{bare},{OLD},{same}"))),
            Ok("Example/demo"),
        ),
        (Some(list_of(&format!("{same},{OLD}"))), Ok("EXAMPLE/demo")),
        (None, Err(NONE)),
        (Some(list_of("")), Err(NONE)),
        (Some(list_of(bare)), Err(NONE)),
        (Some(list_of(&format!("{OLD},{other}"))), Err(TWO)),
        (Some(list_of(&format!("{other},{bare},{same}"))), Err(TWO)),
    ];
    for (list, want) in cases {
        let env = Env::new();
        if let Some(list) = &list {
            put_list(&env, list);
        }
        let out = run(&env, &["demo"]);
        match want {
            Ok(repository) => {
                let doc: Value = serde_json::from_str(&printed(&out)).unwrap();
                assert_eq!(doc["repository"], repository, "{list:?}");
                assert!(list_text(&env).contains(&format!(r#""repository":"{repository}""#)));
            }
            Err(message) => {
                refused(&out, "usage", Some("repository"), message);
                match &list {
                    Some(list) => assert_eq!(&list_text(&env), list),
                    None => assert!(!projects_path(env.dir.path()).exists()),
                }
                // Given one, the project is added whatever the others have.
                let out = run(&env, &["demo", "--repository", "Mine/x"]);
                assert!(printed(&out).contains(r#""created":true,"#));
            }
        }
    }
}

#[test]
fn a_list_that_cannot_be_read_is_internal_and_left_byte_for_byte() {
    let cases: [(&[u8], &str); 8] = [
        (b"", "it is not JSON"),
        (b"{\"version\":0,", "it is not JSON"),
        (b"\xff\xfe{", "its bytes are not UTF-8"),
        (b"{\"version\":1,\"projects\":[]}", "it does not match its schema"),
        (b"{\"version\":0,\"projects\":[{\"name\":\"a\",\"approved\":\"2026-11-20\",\"note\":1}]}", "it does not match its schema"),
        (b"{\"version\":0,\"version\":0,\"projects\":[]}", "an object names one member twice"),
        (b"{\"version\":0,\"projects\":[{\"name\":\"a\",\"approved\":\"2026-02-30\"}]}", "a date names no real day"),
        (b"{\"version\":0,\"projects\":[{\"name\":\"demo\",\"approved\":\"2026-11-20\"},{\"name\":\"demo\",\"approved\":\"2026-11-20\"}]}", "two entries share a name"),
    ];
    let message = |why: &str| {
        format!(
            "agentspace project create failed: The project list could not be read: {why}. Nothing \
             was changed."
        )
    };
    for (bytes, why) in cases {
        let env = Env::new();
        put_list(&env, bytes);
        let out = run(&env, &["demo", "--repository", "Example/demo"]);
        refused(&out, "internal", None, &message(why));
        assert_eq!(list_bytes(&env), bytes, "{why}");
    }
    let env = Env::new();
    fs::create_dir_all(projects_path(env.dir.path())).unwrap();
    let out = run(&env, &["demo", "--repository", "Example/demo"]);
    refused(
        &out,
        "internal",
        None,
        &message("something that is not a file is where the file belongs"),
    );
    assert!(projects_path(env.dir.path()).is_dir());
}

#[test]
fn a_lock_that_is_held_is_waited_for_and_at_the_end_of_the_wait_is_busy() {
    let env = Env::new();
    put_list(&env, LISTED);
    let held = try_lock(env.dir.path()).unwrap().unwrap();
    // A wait of nothing, in place of 30 seconds: a new project and a repeat alike take the lock.
    for args in [&["new"][..], &["demo"]] {
        let out = run_through(
            &env,
            args,
            &Step::new(Store::Nothing, false),
            &|cmd, world| {
                create_locking(&cmd, world, &|home| try_lock(home)?.ok_or(HostsError::Busy))
            },
        );
        refused(
            &out,
            "internal",
            None,
            "agentspace project create failed: The project list is busy: another agentspace command \
             held it for 30 seconds. Nothing was changed; try again.",
        );
        assert_eq!(list_text(&env), LISTED);
    }
    // The command's own lock waits, and goes on once the holder lets go.
    let began = std::time::Instant::now();
    let let_go = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        drop(held);
    });
    printed(&run(&env, &["new"]));
    assert!(began.elapsed() >= std::time::Duration::from_millis(250));
    let_go.join().unwrap();
}

#[test]
fn a_lock_that_cannot_be_opened_is_internal_and_changes_nothing() {
    let env = Env::new();
    put_list(&env, LISTED);
    fs::create_dir(hosts_lock_path(env.dir.path())).unwrap();
    refused(
        &run(&env, &["new"]),
        "internal",
        None,
        "agentspace project create failed: The project list could not be locked: the lock file \
         could not be opened. Nothing was changed.",
    );
    assert_eq!(list_text(&env), LISTED);
}

#[cfg(unix)]
#[test]
fn a_list_that_cannot_be_written_is_internal_and_left_as_it_was() {
    use std::os::unix::fs::PermissionsExt;
    let env = Env::new();
    put_list(&env, LISTED);
    drop(try_lock(env.dir.path()).unwrap());
    let mode = |mode| {
        fs::set_permissions(env.state_dir(), fs::Permissions::from_mode(mode)).unwrap();
    };
    mode(0o555);
    let out = run(&env, &["new"]);
    mode(0o755);
    refused(
        &out,
        "internal",
        None,
        "agentspace project create failed: The project list could not be written: the \
         temporary file could not be made: error 13. Nothing was changed.",
    );
    assert_eq!(list_text(&env), LISTED);
}

#[test]
fn no_home_folder_is_internal_and_comes_after_the_values() {
    let env = Env::without_home();
    refused(
        &run(&env, &["demo"]),
        "internal",
        None,
        "agentspace project create failed: The home folder is not set (USERPROFILE is unset or \
         empty), so agentspace cannot find its files. Nothing was changed.",
    );
    let out = run(&env, &["demo", "--platform", "darwin/arm64"]);
    assert_eq!(out.exit_code, 2);
}

#[test]
fn at_a_console_the_operator_runs_once_with_the_project_listed_and_the_lock_free() {
    for args in [&["new"][..], &["demo"]] {
        let mut env = Env::new();
        env.own_exe = env.dir.path().join("bin").join("agentspace.exe");
        put_list(&env, LISTED);
        let seen = Cell::new(false);
        let step = Step::new(Store::Nothing, true).doing(|store| {
            // It waits as a command does: on Unix a fork of another test's thread MAY keep the lock's
            // descriptor for a moment. Held by the command itself, it is never let go.
            let lock = agentspace_hosts::lock(env.dir.path());
            assert!(lock.is_ok(), "The lock is held during the token's step");
            assert!(list_text(&env).contains(&format!("\"name\":\"{}\"", args[0])));
            seen.set(true);
            store.set(Store::Token);
        });
        let out = run_with(&env, args, &step);
        assert!(printed(&out).ends_with(",\"github_token\":\"stored\"}\n"));
        assert!(out.stderr.is_empty());
        assert!(seen.get());
        assert_eq!(
            *step.runs.borrow(),
            [(env.own_exe.clone(), args[0].to_owned())]
        );
    }
}

#[test]
fn an_operator_that_stores_nothing_fails_nothing_and_the_token_is_missing() {
    for (store, why) in [
        (Store::Nothing, "is not stored"),
        (Store::Unusable, "cannot be used"),
    ] {
        for console in [true, false] {
            let env = Env::new();
            put_list(&env, list_of(OLD));
            let step = Step::new(store, console);
            let out = run_with(&env, &["demo"], &step);
            assert!(printed(&out).ends_with(",\"github_token\":\"missing\"}\n"));
            assert_eq!(
                String::from_utf8(out.stderr).unwrap(),
                missing_line("demo", why)
            );
            assert_eq!(step.runs.borrow().len(), usize::from(console));
            assert!(list_text(&env).contains(r#""name":"demo""#));
        }
    }
}

#[test]
fn a_token_that_is_stored_is_left_alone_and_shows_nowhere() {
    let env = Env::new();
    put_list(&env, LISTED);
    let step = Step::new(Store::Token, true);
    // `run_with` checks that neither stream holds the token.
    let out = run_with(&env, &["demo"], &step);
    assert!(printed(&out).ends_with(",\"github_token\":\"stored\"}\n"));
    assert!(out.stderr.is_empty());
    assert!(step.runs.borrow().is_empty());
    for entry in fs::read_dir(env.state_dir()).unwrap() {
        let path = entry.unwrap().path();
        assert!(!holds(&fs::read(&path).unwrap(), TOKEN), "A file holds it");
    }
}

/// The real store, which is Windows' alone, holding a made-up token in a throwaway home.
#[cfg(windows)]
#[test]
fn a_token_in_the_real_store_is_found_and_shows_nowhere() {
    use crate::commands::Installed;
    let env = Env::new();
    put_list(&env, LISTED);
    agentspace_state::store_github_token(env.dir.path(), "demo", TOKEN, NOW).unwrap();
    let file = agentspace_state::github_token_path(env.dir.path(), "demo").unwrap();
    let before = fs::read(&file).unwrap();
    let out = run_with(&env, &["demo"], &Installed);
    assert!(printed(&out).ends_with(",\"github_token\":\"stored\"}\n"));
    assert!(out.stderr.is_empty());
    assert_eq!(fs::read(&file).unwrap(), before);
    for entry in fs::read_dir(env.state_dir()).unwrap() {
        let path = entry.unwrap().path();
        if path.is_file() {
            assert!(!holds(&fs::read(&path).unwrap(), TOKEN), "A file holds it");
        }
    }
}

/// A program file that is not a full path names no operator, since a `PATH` could answer for it.
#[test]
fn an_operator_is_named_only_beside_a_full_path() {
    let dir = tempfile::TempDir::new().unwrap();
    assert_eq!(
        operator_beside(&dir.path().join("agentspace")),
        Some(dir.path().join("agentspace-operator.exe"))
    );
    for own_exe in ["agentspace", "bin/agentspace", ""] {
        assert_eq!(operator_beside(Path::new(own_exe)), None, "{own_exe:?}");
    }
}

/// The operator reads this process's stdin, for a person types the token into it, and what it prints to
/// stdout goes to this process's stderr, since stdout holds the one document. The streams are a
/// process's, so the test runs itself again as a child, with three pipes, to look at them.
#[cfg(unix)]
#[test]
fn the_installed_operator_reads_our_stdin_and_its_stdout_goes_to_our_stderr() {
    use crate::commands::Installed;
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    use std::process::{Command, Stdio};
    const CHILD: &str = "S06_TEST_OPERATOR_BESIDE";
    if let Some(own_exe) = std::env::var_os(CHILD) {
        Installed.run_operator(Path::new(&own_exe), "demo");
        return;
    }
    let dir = tempfile::TempDir::new().unwrap();
    let operator = dir.path().join("agentspace-operator.exe");
    fs::write(
        &operator,
        "#!/bin/sh\nread line\necho \"operator stdout, read $line\"\necho 'operator stderr' >&2\n",
    )
    .unwrap();
    fs::set_permissions(&operator, fs::Permissions::from_mode(0o755)).unwrap();
    let name = concat!(
        module_path!(),
        "::the_installed_operator_reads_our_stdin_and_its_stdout_goes_to_our_stderr"
    );
    let mut seen = (String::new(), String::new());
    // A script another thread's fork still holds open for writing cannot start, for a moment.
    for _ in 0..100 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name.split_once("::").unwrap().1, "--nocapture"])
            .env(CHILD, dir.path().join("agentspace"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // An operator that never started leaves the pipe unread, and the next try writes again.
        let _ = child.stdin.take().unwrap().write_all(b"a typed line\n");
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        seen = (
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        );
        if seen.1.contains("operator stderr") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let (stdout, stderr) = seen;
    assert!(stdout.contains("1 passed"), "{stdout}");
    assert!(!stdout.contains("operator std"), "{stdout}");
    assert!(
        stderr.contains("operator stdout, read a typed line\n"),
        "{stderr}"
    );
}

/// The program's own operator run, against a stand-in script beside a made-up program file.
#[cfg(unix)]
#[test]
fn the_installed_operator_is_the_one_beside_the_program_and_is_given_no_token() {
    use crate::commands::Installed;
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::TempDir::new().unwrap();
    let own_exe = dir.path().join("agentspace");
    // None is there: nothing is started, and nothing fails.
    Installed.run_operator(&own_exe, "demo");
    let operator = dir.path().join("agentspace-operator.exe");
    let seen = dir.path().join("seen");
    fs::write(
        &operator,
        format!(
            "#!/bin/sh\nprintf '%s|' \"$#\" \"$@\" \"$AGENTSPACE_NESTED\" > '{}'\nexit 3\n",
            seen.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&operator, fs::Permissions::from_mode(0o755)).unwrap();
    // A script another thread's fork still holds open for writing cannot start, for a moment.
    for _ in 0..100 {
        Installed.run_operator(&own_exe, "demo");
        if seen.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(
        fs::read_to_string(&seen).unwrap(),
        "3|github-token|-Project|demo|1|"
    );
}
