//! A stack is changed in a session of the role `agentspace-stacks`, and nothing of the session is seen
//! (docs/operator.md, The stacks profile; D215 S1, S2; D216 P1 to P3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Every value here is made up, and a test MUST NOT print one.** The stand-in `aws` records each
//!   variable as a word (`first`, `inherited`, `unset`, ...), never its value, and a text that a failing
//!   test would show goes through [`shown`].
//! - The tests that need the program's own streams, or variables it inherits, run this test binary again
//!   as a child ([`child_calls`], which does nothing unless `AGENTSPACE_TEST_CHILD` is set).

mod common;

use agentspace_operator_api::{Aws, AwsError, Call, Context, Output};
use common::Rig;
use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Two sessions, each a key ID, a secret and a token.
const FIRST: [&str; 3] = [
    "MADEUPFIRSTKEYID",
    "madeup/first+secret=value",
    "madeup//first+session+token==",
];
const SECOND: [&str; 3] = [
    "MADEUPSECONDKEYID",
    "madeup/second+secret=value",
    "madeup//second+session+token==",
];
/// What a child is given before it starts, for each of [`NAMES`].
const INHERITED: &str = "planted-before";

/// The variables a stand-in records: the session's three, the three taken away, and the one that stays.
const NAMES: [&str; 7] = [
    "AWS_ACCESS_KEY_ID",
    "AWS_SECRET_ACCESS_KEY",
    "AWS_SESSION_TOKEN",
    "AWS_SECURITY_TOKEN",
    "AWS_CREDENTIAL_EXPIRATION",
    "AWS_ACCOUNT_ID",
    "AWS_PROFILE",
];

const ROLE: &str = "arn:aws:iam::123456789012:role/agentspace-stacks";
const GET: &str = "configure get role_arn --profile agentspace-stacks";
const NOT_TAKEN: &str = "The role agentspace-stacks could not be taken: ";

/// Two of the AWS CLI's texts for a lost sign-in.
const LOST: &str = "Your session has expired. Please reauthenticate using 'aws login'.";
const NONE: &str =
    "Unable to locate credentials. You can configure credentials by running \"aws login\".";

fn assume(region: &str) -> String {
    format!(
        "sts assume-role --region {region} --output json --role-arn {ROLE} \
         --role-session-name agentspace --duration-seconds 3600"
    )
}

/// What `sts assume-role` answers with `values`.
fn answer(values: [&str; 3]) -> String {
    let [id, secret, token] = values;
    format!(
        "{{\n  \"Credentials\": {{\n    \"AccessKeyId\": \"{id}\",\n    \"SecretAccessKey\": \
         \"{secret}\",\n    \"SessionToken\": \"{token}\",\n    \"Expiration\": \
         \"2026-01-01T00:00:00+00:00\"\n  }}\n}}\n"
    )
}

// ---------------------------------------------------------------- The stand-in

/// One start of the stand-in: its arguments in one line, each of [`NAMES`] as a word, and `eof` or
/// `data` for its stdin.
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    args: String,
    env: Vec<String>,
    stdin: String,
}

/// A stand-in `aws` that answers by its first two arguments, from the files beside it, and records each
/// start in `calls.txt`. A shell script on Unix, a `.cmd` file of built-ins alone on Windows.
struct StandIn(PathBuf);

/// The stand-in's own files that hold a session, its text and its answer: what the search passes over.
const HOLDS_SESSIONS: [&str; 2] = [PROGRAM, "sts-assume-role.out"];
const PROGRAM: &str = if cfg!(windows) { "aws.cmd" } else { "aws" };

impl StandIn {
    /// Answers the two calls that ask for a session well, with [`FIRST`], and every other with nothing
    /// and exit 0.
    fn new(dir: &Path) -> StandIn {
        std::fs::create_dir_all(dir).unwrap();
        let script = if cfg!(windows) {
            let mut text = "@echo off\r\n\
                 setlocal EnableDelayedExpansion\r\n\
                 set \"D=%~dp0\"\r\n\
                 set \"K=%~1-%~2\"\r\n\
                 >>\"%D%calls.txt\" echo call %*\r\n"
                .to_string();
            for (at, name) in NAMES.iter().enumerate() {
                text += &format!("set \"W=unset\"\r\nif defined {name} set \"W=other\"\r\n");
                for (word, value) in words(at) {
                    text += &format!("if \"!{name}!\"==\"{value}\" set \"W={word}\"\r\n");
                }
                text += &format!(">>\"%D%calls.txt\" echo {name}=!W!\r\n");
            }
            text + "set \"IN=\"\r\n\
                 set /p \"IN=\"\r\n\
                 set \"W=eof\"\r\n\
                 if defined IN set \"W=data\"\r\n\
                 >>\"%D%calls.txt\" echo stdin=!W!\r\n\
                 set \"C=0\"\r\n\
                 if exist \"%D%%K%.out\" type \"%D%%K%.out\"\r\n\
                 if exist \"%D%%K%.err\" type \"%D%%K%.err\" 1>&2\r\n\
                 if exist \"%D%%K%.code\" set /p C=<\"%D%%K%.code\"\r\n\
                 exit /b %C%\r\n"
        } else {
            let mut text = "#!/bin/sh\n\
                 d=${0%/*}\n\
                 k=$1-$2\n\
                 log() { printf '%s\\n' \"$1\" >> \"$d/calls.txt\"; }\n\
                 log \"call $*\"\n"
                .to_string();
            for (at, name) in NAMES.iter().enumerate() {
                text += &format!("w=other\ncase \"${{{name}-}}\" in\n");
                for (word, value) in words(at) {
                    text += &format!("'{value}') w={word} ;;\n");
                }
                text += &format!("esac\n[ -n \"${{{name}+x}}\" ] || w=unset\nlog \"{name}=$w\"\n");
            }
            text + "if read -r x; then log stdin=data; else log stdin=eof; fi\n\
                 [ ! -f \"$d/$k.out\" ] || cat \"$d/$k.out\"\n\
                 [ ! -f \"$d/$k.err\" ] || cat \"$d/$k.err\" >&2\n\
                 c=0\n\
                 [ ! -f \"$d/$k.code\" ] || read -r c < \"$d/$k.code\"\n\
                 exit \"$c\"\n"
        };
        let path = dir.join(PROGRAM);
        std::fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let standin = StandIn(dir.to_path_buf());
        standin.says("configure-get", &format!("{ROLE}\n"), "", 0);
        standin.says("sts-assume-role", &answer(FIRST), "", 0);
        standin
    }

    fn path(&self) -> PathBuf {
        self.0.join(PROGRAM)
    }

    /// From now on `call`, a service and an operation joined with `-`, answers this.
    fn says(&self, call: &str, out: &str, err: &str, code: i32) {
        let end = if cfg!(windows) { "\r\n" } else { "\n" };
        for (kind, text) in [
            ("out", out),
            ("err", err),
            ("code", &format!("{code}{end}")),
        ] {
            std::fs::write(self.0.join(format!("{call}.{kind}")), text).unwrap();
        }
    }

    /// Every start since the last time this was asked.
    fn seen(&self) -> Vec<Seen> {
        let log = self.0.join("calls.txt");
        let text = common::read(&log);
        let _ = std::fs::remove_file(&log);
        let mut seen: Vec<Seen> = Vec::new();
        for line in text.lines() {
            if let Some(args) = line.strip_prefix("call ") {
                // `Command` puts some arguments of a `.cmd` file in quotes, and `%*` keeps them.
                let args = if cfg!(windows) {
                    args.replace('"', "")
                } else {
                    args.to_string()
                };
                seen.push(Seen {
                    args: args.trim().to_string(),
                    env: Vec::new(),
                    stdin: String::new(),
                });
                continue;
            }
            let last = seen.last_mut().expect("A start begins with its arguments");
            let (name, word) = line.split_once('=').expect("A name and a word");
            if name == "stdin" {
                last.stdin = word.to_string();
            } else {
                last.env.push(word.to_string());
            }
        }
        seen
    }
}

/// The words for the values that the variable at `at` in [`NAMES`] can hold here.
fn words(at: usize) -> Vec<(&'static str, &'static str)> {
    let mut words = vec![("inherited", INHERITED)];
    if at < 3 {
        words.extend([("first", FIRST[at]), ("second", SECOND[at])]);
    }
    words
}

fn args_of(seen: &[Seen]) -> Vec<&str> {
    seen.iter().map(|one| one.args.as_str()).collect()
}

// ---------------------------------------------------------------- The search for a session

/// Whether `bytes` hold a piece of a session, 10 characters of any of its values or more, as they are
/// or in UTF-16.
fn holds_a_session(bytes: &[u8]) -> bool {
    let narrow: Vec<u8> = bytes.iter().copied().filter(|&b| b != 0).collect();
    FIRST.iter().chain(&SECOND).any(|value| {
        value
            .as_bytes()
            .windows(10)
            .any(|piece| narrow.windows(10).any(|here| here == piece))
    })
}

/// Every place that holds a piece of a session: a stream, or a file under `dir` or its name, but for
/// [`HOLDS_SESSIONS`] in `standin`.
fn places(streams: &[(&str, &[u8])], dir: &Path, standin: &Path) -> Vec<String> {
    let mut found: Vec<String> = streams
        .iter()
        .filter(|(_, bytes)| holds_a_session(bytes))
        .map(|(name, _)| name.to_string())
        .collect();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if holds_a_session(name.as_bytes()) {
                found.push("A file's name".to_string());
            }
            if path.is_dir() {
                folders.push(path);
            } else if !(path.parent() == Some(standin) && HOLDS_SESSIONS.contains(&name.as_str()))
                && holds_a_session(&std::fs::read(&path).unwrap())
            {
                found.push(name);
            }
        }
    }
    found
}

/// `text` for a failing test's message, or a word in its place when it holds a piece of a session.
fn shown(text: &str) -> &str {
    if holds_a_session(text.as_bytes()) {
        "(withheld: it holds a session)"
    } else {
        text
    }
}

/// The search above is a check, so it is shown to find a session in each place it looks, whole or in
/// part, and to find none where there is none.
#[test]
fn the_search_finds_a_session_in_each_place() {
    let rig = Rig::new();
    let dir = rig.dir.path();
    let standin = StandIn::new(&dir.join("aws"));
    let clean: [(&str, &[u8]); 2] = [("stdout", b"running 1 test"), ("stderr", b"")];
    assert_eq!(places(&clean, dir, &standin.0), Vec::<String>::new());
    for value in FIRST.iter().chain(&SECOND) {
        let part = &value[3..14];
        let wide: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for planted in [value.as_bytes(), part.as_bytes(), &wide] {
            let text = [b"before ".as_slice(), planted, b" after"].concat();
            for name in ["stdout", "stderr"] {
                assert_eq!(places(&[(name, &text)], dir, &standin.0), [name]);
            }
            // In the home, and beside the stand-in's own files.
            for folder in [rig.ctx.home.join("a").join("b"), standin.0.clone()] {
                std::fs::create_dir_all(&folder).unwrap();
                let file = folder.join("left.txt");
                std::fs::write(&file, &text).unwrap();
                assert_eq!(places(&clean, dir, &standin.0), ["left.txt"]);
                std::fs::remove_file(&file).unwrap();
            }
        }
        assert_eq!(shown(value), "(withheld: it holds a session)");
    }
    // The names passed over are passed over in the stand-in's folder alone.
    let elsewhere = rig.ctx.home.join(HOLDS_SESSIONS[1]);
    std::fs::write(&elsewhere, answer(FIRST)).unwrap();
    assert_eq!(places(&clean, dir, &standin.0), [HOLDS_SESSIONS[1]]);
    std::fs::remove_file(&elsewhere).unwrap();
    std::fs::write(rig.ctx.home.join(FIRST[0]), "").unwrap();
    assert_eq!(places(&clean, dir, &standin.0), ["A file's name"]);
    assert_eq!(shown("Plain words."), "Plain words.");
}

// ---------------------------------------------------------------- In this process

/// Writes `home`'s settings file: a profile to sign in with, and the stacks profile when `with`.
fn settings(home: &Path, with: bool) {
    let mut text = "[profile signin]\nregion = us-east-2\n".to_string();
    if with {
        text +=
            &format!("\n[profile agentspace-stacks]\nrole_arn = {ROLE}\nsource_profile = signin\n");
    }
    std::fs::create_dir_all(home.join(".aws")).unwrap();
    std::fs::write(home.join(".aws").join("config"), text).unwrap();
}

/// A rig whose home holds the settings, and its stand-in.
fn rig(with: bool) -> (Rig, StandIn) {
    let rig = Rig::new();
    settings(&rig.ctx.home, with);
    let standin = StandIn::new(&rig.dir.path().join("aws"));
    rig.env.set("AGENTSPACE_AWS_CMD", standin.path());
    for home in ["HOME", "USERPROFILE"] {
        rig.env.set(home, rig.ctx.home.as_os_str());
    }
    (rig, standin)
}

fn call<'a>(service: &'a str, operation: &'a str, args: &'a [&'a str], output: Output) -> Call<'a> {
    Call {
        region: agentspace_operator_api::DEFAULT_REGION,
        service,
        operation,
        args,
        output,
    }
}

const DEPLOY: Call = Call {
    region: agentspace_operator_api::DEFAULT_REGION,
    service: "cloudformation",
    operation: "deploy",
    args: &["--stack-name", "agentspace-host-made-up"],
    output: Output::PassThrough,
};
const DEPLOYED: &str =
    "cloudformation deploy --region us-east-2 --stack-name agentspace-host-made-up";
const DELETE: Call = Call {
    operation: "delete-stack",
    output: Output::Checked,
    ..DEPLOY
};
const DELETED: &str = "cloudformation delete-stack --region us-east-2 --output json --stack-name agentspace-host-made-up";
const CONTINUE: Call = Call {
    operation: "continue-update-rollback",
    ..DELETE
};
const CONTINUED: &str = "cloudformation continue-update-rollback --region us-east-2 --output json --stack-name agentspace-host-made-up";

/// Every other call agentspace makes of a stack, one of each other service, and what each sends.
fn other_calls() -> Vec<(Call<'static>, &'static str)> {
    vec![
        (
            call(
                "cloudformation",
                "describe-stacks",
                &["--stack-name", "x"],
                Output::Json,
            ),
            "cloudformation describe-stacks --region us-east-2 --output json --stack-name x",
        ),
        (
            call(
                "cloudformation",
                "describe-stack-events",
                &["--stack-name", "x"],
                Output::Json,
            ),
            "cloudformation describe-stack-events --region us-east-2 --output json --stack-name x",
        ),
        (
            call(
                "cloudformation",
                "wait",
                &["stack-delete-complete", "--stack-name", "x"],
                Output::Checked,
            ),
            "cloudformation wait --region us-east-2 --output json stack-delete-complete --stack-name x",
        ),
        (
            call(
                "ec2",
                "stop-instances",
                &["--instance-ids", "x"],
                Output::Checked,
            ),
            "ec2 stop-instances --region us-east-2 --output json --instance-ids x",
        ),
        (
            call(
                "ec2",
                "wait",
                &["instance-stopped", "--instance-ids", "x"],
                Output::Ignore,
            ),
            "ec2 wait --region us-east-2 instance-stopped --instance-ids x",
        ),
        (
            call(
                "ssm",
                "send-command",
                &["--instance-ids", "x"],
                Output::Json,
            ),
            "ssm send-command --region us-east-2 --output json --instance-ids x",
        ),
    ]
}

/// Whether a start ran in neither session.
fn plain(one: &Seen) -> bool {
    !one.env
        .iter()
        .any(|word| word == "first" || word == "second")
}

/// A continued rollback too (D252 A7). (plants rs1-no-session, rs2-delete-plain, rs3-reads-too)
#[test]
fn a_deploy_and_a_delete_run_in_a_session_and_no_other_call_does() {
    let (rig, standin) = rig(true);
    let runner = rig.runner();
    for (call, sent) in [(DEPLOY, DEPLOYED), (DELETE, DELETED), (CONTINUE, CONTINUED)] {
        // The Run Command profile's word stays its own: no `--profile` was passed.
        assert_eq!(runner.call_routed(&call), (Ok(Value::Null), false));
        let seen = standin.seen();
        assert_eq!(args_of(&seen), [GET, &assume("us-east-2"), sent]);
        assert!(plain(&seen[0]) && plain(&seen[1]));
        assert_eq!(
            seen[2].env[..6],
            ["first", "first", "first", "unset", "unset", "unset"]
        );
    }
    // A watched deploy is no other call than a deploy (D252 A6).
    assert_eq!(runner.call_watched(&DEPLOY, &mut || ()), Ok(Value::Null));
    let seen = standin.seen();
    assert_eq!(args_of(&seen), [GET, &assume("us-east-2"), DEPLOYED]);
    assert_eq!(seen[2].env[..3], ["first", "first", "first"]);
    for (call, sent) in other_calls() {
        assert_eq!(
            runner.call_routed(&call),
            (Ok(Value::Null), false),
            "{sent}"
        );
        let seen = standin.seen();
        assert_eq!(args_of(&seen), [sent]);
        assert!(plain(&seen[0]), "{sent}");
    }
}

#[test]
fn with_no_such_profile_every_call_is_as_it_was() {
    let (rig, standin) = rig(false);
    let runner = rig.runner();
    for (call, sent) in [(DEPLOY, DEPLOYED), (DELETE, DELETED), (CONTINUE, CONTINUED)]
        .into_iter()
        .chain(other_calls())
    {
        assert_eq!(
            runner.call_routed(&call),
            (Ok(Value::Null), false),
            "{sent}"
        );
        let seen = standin.seen();
        assert_eq!(args_of(&seen), [sent]);
        assert!(plain(&seen[0]), "{sent}");
    }
}

/// The settings file is looked at right before each call, so a profile made or removed while a program
/// runs counts from the next one.
#[test]
fn the_profile_is_looked_for_at_each_call() {
    let (rig, standin) = rig(false);
    let runner = rig.runner();
    for with in [false, true, false] {
        settings(&rig.ctx.home, with);
        for call in [DEPLOY, DELETE] {
            assert_eq!(runner.call(&call), Ok(Value::Null));
            assert_eq!(standin.seen().len(), if with { 3 } else { 1 });
        }
    }
}

#[test]
fn the_session_is_asked_in_the_region_of_the_call() {
    let (rig, standin) = rig(true);
    let delete = Call {
        region: "eu-west-3",
        ..DELETE
    };
    rig.runner().call(&delete).unwrap();
    assert_eq!(
        args_of(&standin.seen()),
        [
            GET,
            &assume("eu-west-3"),
            &DELETED.replace("us-east-2", "eu-west-3")
        ]
    );
}

/// (plant rs9-session-kept)
#[test]
fn each_call_takes_a_session_of_its_own() {
    let (rig, standin) = rig(true);
    let runner = rig.runner();
    for (call, values, word) in [
        (DEPLOY, FIRST, "first"),
        (DEPLOY, SECOND, "second"),
        (DELETE, FIRST, "first"),
        (DELETE, SECOND, "second"),
    ] {
        standin.says("sts-assume-role", &answer(values), "", 0);
        assert_eq!(runner.call(&call), Ok(Value::Null));
        let seen = standin.seen();
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[2].env[..3], [word; 3], "{}", call.operation);
    }
}

// ---------------------------------------------------------------- In a child

const CHILD: &str = "AGENTSPACE_TEST_CHILD";
const DIR: &str = "AGENTSPACE_TEST_DIR";

/// The child's side: a deploy, then a delete, with the environment and the streams it was started with,
/// and what each gave in `answers.txt`.
#[test]
fn child_calls() {
    if std::env::var(CHILD).as_deref() != Ok("child_calls") {
        return;
    }
    let dir = PathBuf::from(std::env::var(DIR).unwrap());
    let runner = common::make_runner_real_env(Context {
        home: dir.join("home"),
        local_app_data: None,
        system_root: dir.join("root"),
        nested: false,
    });
    let answers = [DEPLOY, DELETE].map(|call| format!("{:?}\n", runner.call(&call)));
    std::fs::write(dir.join("answers.txt"), answers.concat()).unwrap();
}

/// What a deploy and then a delete gave in a child: the answers, and its stderr.
struct Ran {
    answers: Vec<String>,
    stderr: String,
}

/// Runs [`child_calls`] with [`INHERITED`] in each of [`NAMES`], in lower case on Windows, which takes a
/// name in any case for the same one, and data on its stdin that nobody should read. **It fails when any
/// place holds a piece of a session.**
fn run(rig: &Rig, standin: &StandIn, program: &Path) -> Ran {
    let dir = rig.dir.path();
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(["--exact", "child_calls", "--nocapture", "--test-threads=1"])
        .env(CHILD, "child_calls")
        .env(DIR, dir)
        .env("AGENTSPACE_AWS_CMD", program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for home in ["USERPROFILE", "HOME"] {
        cmd.env(home, &rig.ctx.home);
    }
    for (name, folder) in [("LOCALAPPDATA", "local"), ("APPDATA", "roaming")] {
        cmd.env(name, rig.ctx.home.join(folder));
    }
    // Nothing of the machine's own AWS settings reaches the child.
    for (name, _) in std::env::vars_os() {
        let upper = name.to_string_lossy().to_uppercase();
        if upper.starts_with("AWS_") && !NAMES.contains(&upper.as_str()) {
            cmd.env_remove(name);
        }
    }
    for name in NAMES {
        if cfg!(windows) {
            cmd.env(name.to_lowercase(), INHERITED);
        } else {
            cmd.env(name, INHERITED);
        }
    }
    let mut child = cmd.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    // A program that inherited this pipe would read the line. The pipe is then closed, so that such a
    // program fails the test and does not wait for ever.
    let _ = stdin.write_all(b"LEAKED-STDIN-DATA\n");
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    let found = places(
        &[("stdout", &out.stdout), ("stderr", &out.stderr)],
        dir,
        &standin.0,
    );
    assert_eq!(found, Vec::<String>::new(), "A session was left there");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(out.status.success(), "The child failed: {}", shown(&stderr));
    let answers = common::read(&dir.join("answers.txt"));
    std::fs::remove_file(dir.join("answers.txt")).unwrap();
    Ran {
        answers: answers.lines().map(str::to_string).collect(),
        stderr,
    }
}

fn answered(answers: [Result<Value, AwsError>; 2]) -> Vec<String> {
    answers.iter().map(|one| format!("{one:?}")).collect()
}

fn failed(text: &str) -> Result<Value, AwsError> {
    Err(AwsError::Failed(text.to_string()))
}

/// (plants rs6-old-token-kept, rs13-expiry-kept)
#[test]
fn the_session_reaches_the_one_process_alone_in_place_of_what_was_inherited() {
    let (rig, standin) = rig(true);
    standin.says("cloudformation-deploy", "Deployed.\n", "A note.\n", 0);
    let ran = run(&rig, &standin, &standin.path());
    assert_eq!(ran.answers, answered([Ok(Value::Null), Ok(Value::Null)]));
    assert_eq!(ran.stderr, "A note.\n");
    let seen = standin.seen();
    let assume = assume("us-east-2");
    assert_eq!(
        args_of(&seen),
        [GET, &assume, DEPLOYED, GET, &assume, DELETED]
    );
    for (at, one) in seen.iter().enumerate() {
        let env = if at % 3 == 2 {
            [
                "first",
                "first",
                "first",
                "unset",
                "unset",
                "unset",
                "inherited",
            ]
        } else {
            ["inherited"; 7]
        };
        assert_eq!(one.env, env, "{}", one.args);
        assert_eq!(one.stdin, "eof", "{}", one.args);
    }
    // The control: with no profile, both calls get what was inherited.
    settings(&rig.ctx.home, false);
    run(&rig, &standin, &standin.path());
    let seen = standin.seen();
    assert_eq!(args_of(&seen), [DEPLOYED, DELETED]);
    assert!(seen.iter().all(|one| one.env == ["inherited"; 7]));
}

/// Each way the role cannot be taken: its reason in the error of both calls, one line on stderr for the
/// deploy and none for the delete, and no call after it, as the plain sign-in or otherwise.
/// (plants rs4-plain-retry, rs7-answer-shown, rs8-silent-role, rs11-form-unchecked, rs12-half-made-plain,
/// rs14-get-as-sign-in)
#[test]
fn a_role_that_cannot_be_taken_fails_the_call_and_says_why() {
    const GETS: &str = "configure-get";
    const ASKS: &str = "sts-assume-role";
    const NO_ROLE: &str = "The profile agentspace-stacks has no role_arn.";
    const NO_ARN: &str = "The role_arn of the profile agentspace-stacks is not the ARN of a role.";
    const NO_FORM: &str = "The answer of sts assume-role is not of its form.";
    const DENIED: &str =
        "An error occurred (AccessDenied) when calling the AssumeRole operation: Made up.";
    const INVALID: &str = "An error occurred (InvalidClientTokenId) when calling the AssumeRole \
                           operation: The security token included in the request is invalid";
    let whole = answer(FIRST);
    let [id, secret, token] = FIRST;
    let without = |member: &str| whole.replace(member, "Other");
    let emptied = |value: &str| whole.replace(value, "");
    let printed = format!("{id} {secret} {token}\n");
    // Which call answers what, on stdout and stderr, with which exit code, and the reason.
    let cases: Vec<(&str, String, String, i32, &str)> = vec![
        (GETS, String::new(), String::new(), 1, NO_ROLE),
        (GETS, String::new(), String::new(), 0, NO_ROLE),
        (GETS, " \n".into(), String::new(), 0, NO_ROLE),
        // Sign-in words are no lost sign-in from a call that asks AWS nothing.
        (GETS, String::new(), format!("\n{LOST}\n"), 255, LOST),
        (GETS, String::new(), format!("{NONE}\n"), 253, NONE),
        (GETS, format!("{LOST}\n"), String::new(), 1, NO_ROLE),
        (GETS, format!("{ROLE}\n"), format!("{DENIED}\n"), 1, DENIED),
        (GETS, "a-made-up-word\n".into(), String::new(), 0, NO_ARN),
        (GETS, format!("{ROLE}\n{ROLE}\n"), String::new(), 0, NO_ARN),
        (ASKS, whole.clone(), format!("\n{DENIED}\n"), 254, DENIED),
        (ASKS, String::new(), format!("{INVALID}\n"), 254, INVALID),
        (
            ASKS,
            whole.clone(),
            String::new(),
            3,
            "The AWS CLI failed with exit code 3.",
        ),
        (
            ASKS,
            printed.clone(),
            " \n".into(),
            4,
            "The AWS CLI failed with exit code 4.",
        ),
        // The stdout is not read for the sign-in test either.
        (
            ASKS,
            format!("{LOST}\n"),
            String::new(),
            255,
            "The AWS CLI failed with exit code 255.",
        ),
        (ASKS, String::new(), String::new(), 0, NO_FORM),
        (ASKS, printed.clone(), String::new(), 0, NO_FORM),
        (ASKS, format!("{whole}{printed}"), String::new(), 0, NO_FORM),
        (ASKS, without("AccessKeyId"), String::new(), 0, NO_FORM),
        (ASKS, without("SecretAccessKey"), String::new(), 0, NO_FORM),
        (ASKS, without("SessionToken"), String::new(), 0, NO_FORM),
        (ASKS, emptied(id), String::new(), 0, NO_FORM),
        (ASKS, emptied(secret), String::new(), 0, NO_FORM),
        (ASKS, emptied(token), String::new(), 0, NO_FORM),
    ];
    let assume = assume("us-east-2");
    let (rig, standin) = rig(true);
    for (at, (call, out, err, code, reason)) in cases.into_iter().enumerate() {
        standin.says(GETS, &format!("{ROLE}\n"), "", 0);
        standin.says(ASKS, &whole, "", 0);
        standin.says(call, &out, &err, code);
        let ran = run(&rig, &standin, &standin.path());
        let text = format!("{NOT_TAKEN}{reason}");
        assert_eq!(
            ran.answers,
            answered([failed(&text), failed(&text)]),
            "Case {at}"
        );
        assert_eq!(ran.stderr, format!("agentspace: {text}\n"), "Case {at}");
        let asked: &[&str] = if call == GETS {
            &[GET, GET]
        } else {
            &[GET, &assume, GET, &assume]
        };
        assert_eq!(args_of(&standin.seen()), asked, "Case {at}");
    }
}

/// `sts assume-role` runs as the plain sign-in, so a sign-in it finds lost is that: no text of the role's, no
/// line on stderr, no second try and no call after it. What it wrote to stdout is still seen nowhere.
/// (plants rs4-plain-retry, rs5-lost-sign-in-missed)
#[test]
fn a_sign_in_lost_at_the_assume_role_is_the_lost_sign_in() {
    let assume = assume("us-east-2");
    let (rig, standin) = rig(true);
    for words in [
        LOST,
        NONE,
        "An error occurred (ExpiredToken) when calling the AssumeRole operation: The security token \
         included in the request is expired",
    ] {
        for out in [String::new(), answer(FIRST)] {
            standin.says("sts-assume-role", &out, &format!("\n{words}\n"), 255);
            let ran = run(&rig, &standin, &standin.path());
            assert_eq!(
                ran.answers,
                answered([Err(AwsError::SignIn), Err(AwsError::SignIn)]),
                "{words}"
            );
            assert_eq!(ran.stderr, "", "{words}");
            assert_eq!(
                args_of(&standin.seen()),
                [GET, &assume, GET, &assume],
                "{words}"
            );
        }
    }
}

/// The AWS CLI's words of several lines stay whole in the error, and are one line on stderr.
#[test]
fn a_reason_of_several_lines_is_one_line_on_stderr() {
    let (rig, standin) = rig(true);
    standin.says("sts-assume-role", "", "\nOne.\n\n  Two.\n", 1);
    let ran = run(&rig, &standin, &standin.path());
    let text = format!("{NOT_TAKEN}One.\n\n  Two.");
    assert_eq!(ran.answers, answered([failed(&text), failed(&text)]));
    assert_eq!(ran.stderr, format!("agentspace: {NOT_TAKEN}One. Two.\n"));
}

/// A call that ran in the session and failed gives the AWS CLI's own text, and is never the lost
/// sign-in, which it did not use. (plant rs10-inside-as-sign-in)
#[test]
fn a_failure_inside_the_session_is_never_the_lost_sign_in() {
    let (rig, standin) = rig(true);
    let own = [
        "The security token included in the request is expired",
        NONE,
    ];
    for (deploy, delete) in [(own[0], own[1]), (own[1], own[0])] {
        standin.says("cloudformation-deploy", "", &format!("{deploy}\n"), 255);
        standin.says(
            "cloudformation-delete-stack",
            "",
            &format!("{delete}\n"),
            254,
        );
        settings(&rig.ctx.home, true);
        let ran = run(&rig, &standin, &standin.path());
        assert_eq!(ran.answers, answered([failed(deploy), failed(delete)]));
        // The deploy's own words, passed through, and no line of the runner's.
        assert_eq!(ran.stderr, format!("{deploy}\n"));
        // One try each.
        assert_eq!(standin.seen().len(), 6);
        // The control: the same words are the lost sign-in with no profile.
        settings(&rig.ctx.home, false);
        let ran = run(&rig, &standin, &standin.path());
        assert_eq!(
            ran.answers,
            answered([Err(AwsError::SignIn), Err(AwsError::SignIn)])
        );
        assert_eq!(standin.seen().len(), 2);
    }
}

/// A program that cannot be started is that, and no role that could not be taken: its callers print the
/// message, so the runner writes nothing.
#[test]
fn a_program_that_cannot_be_started_is_still_that() {
    let (rig, standin) = rig(true);
    let program = rig.dir.path().join("aws.exe");
    // No PE image on Windows; on Unix, a script whose interpreter is not there.
    std::fs::write(&program, "#!/no/such/interpreter\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let ran = run(&rig, &standin, &program);
    let message = common::cannot_run_message("AGENTSPACE_AWS_CMD", &program.display().to_string());
    let cannot = || Err(AwsError::CannotRun(message.clone()));
    assert_eq!(ran.answers, answered([cannot(), cannot()]));
    assert_eq!(ran.stderr, "");
    assert!(standin.seen().is_empty());
}
