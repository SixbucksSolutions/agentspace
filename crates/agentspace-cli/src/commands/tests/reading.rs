//! The line `create` says of how it read the request, its question, and what a line that leaves its size or
//! its platform out gets (lease-api.md, Output; D249 W3, W5 to W9; E1.20-T01-S08, #0685).
//!
//! RFC 2119 keywords; the capitals are load-bearing. Every line and every message is written out here, never
//! taken from the code. No test reads a real terminal: the world's [`TalkStandIn`] takes what is said, and
//! gives the answer.

use super::*;

const WIN: [&str; 2] = ["--platform", "windows/amd64"];
const ARM: [&str; 2] = ["--platform", "linux/arm64"];

/// What `create` says of a line that names nothing.
const DEFAULT: &str = "That request is parsed as CPU: 2, mem: 4 GiB, OS: linux, arch: arm64, GPU: none. Host architect of demo is new, and is made for this lease.";
/// The question after the line, and the space the answer is typed behind.
const ASKS: &str = " Continue? Y/n ";
/// The end of every refusal's message.
const TELLS: &str = "name what it needs, or add --yes to take it as parsed. Run 'agentspace lease \
                     create --help'.";

/// 4 agents at once, which ask for an `m` with 16 GiB.
const PLAN: &str = r#"{"turns":[{"name":"T01","stories":[{"name":"S01","subagents":[
  {"name":"a","model":"Opus","effort":"high"},{"name":"b","model":"Opus","effort":"high"},
  {"name":"c","model":"Opus","effort":"high"}]}]}]}"#;

fn fake(log: &Log) -> Vec<Box<dyn Driver>> {
    vec![Box::new(Fake::new("fake", log))]
}

/// Contract v3's schema of an error document, which every error here MUST pass (B13).
fn error_schema() -> jsonschema::Validator {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/error.output.schema.json");
    let text = std::fs::read_to_string(path).unwrap();
    jsonschema::draft202012::new(&serde_json::from_str(&text).unwrap()).unwrap()
}

/// Exactly `lease create --project demo` and `rest`, with nothing named for it.
fn bare<'a>(rest: &[&'a str]) -> Vec<&'a str> {
    [
        &[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "demo",
        ][..],
        rest,
    ]
    .concat()
}

/// A world whose working folder holds [`PLAN`] as `plan.json`.
fn with_plan() -> Env {
    let env = Env::new();
    std::fs::write(env.dir.path().join("plan.json"), PLAN).unwrap();
    env
}

/// Fails unless `out` is the usage error with `message` and `field` alone, and nothing was asked of a
/// driver, recorded or made.
fn assert_not_made(env: &Env, log: &Log, out: &Outcome, message: &str, field: &str) {
    assert_eq!(out.exit_code, 2, "{message}");
    assert_eq!(
        err(out),
        serde_json::json!({"code": "usage", "message": message, "field": field})
    );
    assert!(error_schema().is_valid(&err(out)), "{message}");
    assert_eq!(log_of(log), Vec::<String>::new());
    assert!(!env.state_dir().exists(), "A state folder was made");
}

/// B5, B6: the line of a request that names its platform and its size, byte for byte, with the vCPUs and the
/// memory of the smallest machine that meets it, or of what it asks for where none does.
#[test]
fn the_line_says_the_machine_the_platform_and_the_gpu() {
    for (rest, line) in [
        (
            vec!["--platform", "windows/amd64", "--size", "l"],
            "CPU: 8, mem: 32 GiB, OS: windows, arch: amd64, GPU: none",
        ),
        (
            vec!["--platform", "linux/amd64", "--size", "2xl"],
            "CPU: 32, mem: 64 GiB, OS: linux, arch: amd64, GPU: none",
        ),
        (
            vec!["--platform", "Windows/x86_64", "--size", "XL", "--gpu=L4"],
            "CPU: 16, mem: 64 GiB, OS: windows, arch: amd64, GPU: l4",
        ),
        // The machine's own memory, which is more than the size asks for.
        (
            [&WIN[..], &["--size", "xl", "--gpu", "l40s"]].concat(),
            "CPU: 16, mem: 128 GiB, OS: windows, arch: amd64, GPU: l40s",
        ),
        (
            [&WIN[..], &["--size", "xl", "--memory", "100"]].concat(),
            "CPU: 16, mem: 128 GiB, OS: windows, arch: amd64, GPU: none",
        ),
        (
            [&WIN[..], &["--size", "l", "--class", "r"]].concat(),
            "CPU: 8, mem: 64 GiB, OS: windows, arch: amd64, GPU: none",
        ),
        // A plan's size and its memory.
        (
            [&ARM[..], &["--plan", "plan.json"]].concat(),
            "CPU: 4, mem: 16 GiB, OS: linux, arch: arm64, GPU: none",
        ),
        // No machine meets these.
        (
            [&ARM[..], &["--size", "m", "--memory", "100"]].concat(),
            "CPU: 4, mem: 100 GiB, OS: linux, arch: arm64, GPU: none",
        ),
        (
            [&WIN[..], &["--size", "m"]].concat(),
            "CPU: 4, mem: 8 GiB, OS: windows, arch: amd64, GPU: none",
        ),
        (
            vec!["--platform", "linux/arm/v7", "--size", "s"],
            "CPU: 2, mem: 4 GiB, OS: linux, arch: arm/v7, GPU: none",
        ),
        (
            [&ARM[..], &["--size", "xxl", "--memory", "9"]].concat(),
            "CPU: unknown, mem: unknown, OS: linux, arch: arm64, GPU: none",
        ),
    ] {
        let env = with_plan();
        let out = env.run(&bare(&rest), &fake(&Log::default()), &[ID_A]);
        assert_eq!(out.exit_code, 0, "{rest:?}");
        let hint = if line.ends_with("GPU: none") {
            ""
        } else {
            " This GPU machine has its own NVMe disk at no extra cost. Add --ephemeral-local-nvme to use it."
        };
        assert_eq!(
            env.talk.take(),
            format!(
                "That request is parsed as {line}. Host architect of demo is new, and is made for this lease.{hint}\n"
            ),
            "{rest:?}"
        );
        // It is not among what the run prints at its end, so stderr has it once.
        assert_eq!(out.stderr, b"", "{rest:?}");
    }
}

/// B7: the line is out before the project check, the sign-in check, the state folder, the lock and the
/// driver, so before anything waits; and it is said once.
#[test]
fn the_line_is_said_before_anything_is_checked_or_made() {
    let env = Env::new();
    let log = Log::default();
    let mut driver = Fake::new("fake", &log);
    let heard = log.clone();
    driver.on_project = Box::new(move |_, _, _| {
        heard.borrow_mut().push("check_project".to_owned());
        ProjectCheck::Known
    });
    let heard = log.clone();
    driver.on_sign_in = Box::new(move || {
        heard.borrow_mut().push("check_sign_in".to_owned());
        SignIn::Works
    });
    let (heard, state) = (log.clone(), env.state_dir());
    *env.talk.on_say.borrow_mut() = Some(Box::new(move || {
        assert!(!state.exists(), "The state folder was made before the line");
        heard.borrow_mut().push("said".to_owned());
    }));
    let line = bare(&[&ARM[..], &["--size", "m"]].concat());
    doc(&env.run(&line, &[Box::new(driver)], &[ID_A]));
    let steps = log_of(&log);
    assert_eq!(steps[..2], ["said", "check_project"], "{steps:?}");
    assert_eq!(steps[2], "check_sign_in", "{steps:?}");
    assert!(steps[3].starts_with("place "), "{steps:?}");
    assert_eq!(steps.iter().filter(|s| *s == "said").count(), 1);
}

/// B7: a line with a usage error or a value that is not valid has no reading, whatever else it leaves out: its
/// error comes alone, and nobody is asked.
#[test]
fn a_line_that_cannot_be_read_says_only_its_error() {
    for (rest, code, field) in [
        (vec!["--size"], "usage", "size"),
        (vec!["--resident=1"], "usage", "resident"),
        (vec!["--platform", "linux"], "invalid_value", "platform"),
        (vec!["--size", "a b"], "invalid_value", "size"),
        (vec!["--memory", "0"], "invalid_value", "memory"),
        (vec!["--yes", "--ttl", "48h"], "out_of_range", "ttl"),
        // The last of the checks of a request's values.
        (
            vec!["--plan", "plan.json", "--turn", "T09"],
            "invalid_value",
            "turn",
        ),
    ] {
        let env = with_plan();
        env.talk.console.set(true);
        let out = env.run(&bare(&rest), &fake(&Log::default()), &[ID_A]);
        assert_eq!(out.exit_code, 2, "{rest:?}");
        assert_eq!(err(&out)["code"], code, "{rest:?}");
        assert_eq!(err(&out)["field"], field, "{rest:?}");
        assert_eq!(env.talk.take(), "", "{rest:?}");
    }
}

/// B8, B11: what a line leaves out, with nobody to ask: no lease, nothing said beside the error, whose
/// message has the line and names what is missing.
#[test]
fn a_line_that_leaves_its_size_or_platform_out_makes_no_lease_where_nobody_can_answer() {
    const WINDOWS_L: &str = "That request is parsed as CPU: 8, mem: 32 GiB, OS: windows, arch: amd64, GPU: none. Host architect of demo is new, and is made for this lease.";
    for (rest, line, missing, field) in [
        (vec![], DEFAULT, "no --platform and no --size", "platform"),
        (vec!["--size", "xs"], DEFAULT, "no --platform", "platform"),
        (ARM.to_vec(), DEFAULT, "no --size", "size"),
        (WIN.to_vec(), WINDOWS_L, "no --size", "size"),
        // A resident lease with no size left it out (D139 E2). One on Windows has a test of its own.
        (
            [&ARM[..], &["--resident"]].concat(),
            DEFAULT,
            "no --size",
            "size",
        ),
        // A plan is a size asked for, and no platform.
        (
            vec!["--plan", "plan.json"],
            "That request is parsed as CPU: 4, mem: 16 GiB, OS: linux, arch: arm64, GPU: none. Host architect of demo is new, and is made for this lease.",
            "no --platform",
            "platform",
        ),
        // A GPU, a class or a memory names no size.
        (
            [&WIN[..], &["--gpu", "l4"]].concat(),
            "That request is parsed as CPU: 16, mem: 64 GiB, OS: windows, arch: amd64, GPU: l4. Host architect of demo is new, and is made for this lease. This GPU machine has its own NVMe disk at no extra cost. Add --ephemeral-local-nvme to use it.",
            "no --size",
            "size",
        ),
        (
            [&WIN[..], &["--class", "c"]].concat(),
            "That request is parsed as CPU: 32, mem: 64 GiB, OS: windows, arch: amd64, GPU: none. Host architect of demo is new, and is made for this lease.",
            "no --size",
            "size",
        ),
        (
            [&ARM[..], &["--memory", "16", "--wait"]].concat(),
            "That request is parsed as CPU: 2, mem: 16 GiB, OS: linux, arch: arm64, GPU: none. Host architect of demo is new, and is made for this lease.",
            "no --size",
            "size",
        ),
    ] {
        // At no console, and at one with `--quiet`, which is no yes (B12) and asks nothing.
        for quiet in [false, true] {
            let env = with_plan();
            env.talk.console.set(quiet);
            let log = Log::default();
            let quietly: &[&str] = if quiet { &["--quiet"] } else { &[] };
            let out = env.run(&bare(&[&rest[..], quietly].concat()), &fake(&log), &[ID_A]);
            let message = format!("No lease was made. {line} It names {missing}: {TELLS}");
            assert_not_made(&env, &log, &out, &message, field);
            assert_eq!(env.talk.take(), "", "{rest:?}");
        }
    }
}

/// B11, byte for byte, as lease-api.md gives it.
#[test]
fn the_refusal_is_the_one_written_out() {
    let env = Env::new();
    let out = env.run(&bare(&[]), &[], &[]);
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "{\"code\":\"usage\",\"message\":\"No lease was made. That request is parsed as CPU: 2, mem: 4 GiB, \
         OS: linux, arch: arm64, GPU: none. Host architect of demo is new, and is made for this lease. It names no --platform and no --size: name what it needs, or \
         add --yes to take it as parsed. Run 'agentspace lease create --help'.\",\"field\":\"platform\"}\n"
    );
}

/// A resident lease on `windows/amd64` takes no `--size`, so its refusal does not say to name one.
#[test]
fn a_resident_lease_on_windows_is_told_that_only_a_yes_makes_it() {
    let env = Env::new();
    let line = bare(&[&WIN[..], &["--resident"]].concat());
    let error = err(&env.run(&line, &[], &[]));
    assert_eq!(
        error["message"],
        "No lease was made. That request is parsed as CPU: 16, mem: 64 GiB, OS: windows, arch: amd64, GPU: none. Host architect of demo is new, and is made for this lease. \
         It names no --size, which a resident lease on windows/amd64 does not take: add --yes to take it as \
         parsed. Run 'agentspace lease create --help'."
    );
    assert_eq!(error["field"], "size");
}

/// B7: with no home folder at all, the line is out before the failure that names it.
#[test]
fn a_create_with_no_home_says_its_line_first() {
    let mut env = Env::new();
    env.vars.remove("USERPROFILE");
    let line = bare(&[&ARM[..], &["--size", "m"]].concat());
    let out = env.run(&line, &fake(&Log::default()), &[ID_A]);
    assert_eq!((out.exit_code, &err(&out)["code"]), (1, &"internal".into()));
    assert!(
        env.talk
            .take()
            .starts_with("That request is parsed as CPU: 4, ")
    );
}

/// B9: each spelling of the yes takes the request as it is read, and says the line with no question, at a
/// console and at none.
#[test]
fn each_yes_takes_the_request_as_it_is_read_and_asks_nothing() {
    for yes in [
        &["-y"][..],
        &["-Y"],
        &["--yes"],
        &["--YES"],
        &["-f"],
        &["-F"],
        &["--force"],
        &["--Force"],
        &["-y", "-f"],
        &["--force", "--yes"],
    ] {
        for console in [false, true] {
            let env = Env::new();
            env.talk.console.set(console);
            let log = Log::default();
            let out = env.run(&bare(yes), &fake(&log), &[ID_A]);
            let d = doc(&out);
            assert_eq!(
                (&d["size"], &d["platform"]),
                (&"xs".into(), &"linux/arm64".into())
            );
            assert_eq!(env.talk.take(), format!("{DEFAULT}\n"), "{yes:?}");
            assert_eq!(out.stderr, b"", "{yes:?}");
            assert!(log_of(&log)[0].contains(" linux/arm64 agent-linux xs "));
        }
    }
}

/// B9: a yes changes nothing of a line that names its size and its platform.
#[test]
fn a_yes_beside_a_named_size_and_platform_changes_nothing() {
    let run = |yes: &[&str]| {
        let env = Env::new();
        let named = [&WIN[..], &["--size", "2xl"], yes].concat();
        let out = env.run(&bare(&named), &fake(&Log::default()), &[ID_A]);
        (out, env.talk.take())
    };
    let without = run(&[]);
    assert_eq!(without.0.exit_code, 0);
    assert_eq!(run(&["--yes"]), without);
    assert_eq!(run(&["-f"]), without);
}

/// B9, B12: each switch takes no value and is given once, its short form counting as its long one, and no
/// other command has it. Its errors name no `field`, since the error schema has no value for it.
#[test]
fn the_switches_take_no_value_and_are_given_once_where_supported() {
    let schema = error_schema();
    let refused = |line: &[&str], message: &str| {
        let env = Env::new();
        let out = env.run(line, &[], &[]);
        assert_eq!(out.exit_code, 2, "{line:?}");
        let e = err(&out);
        assert_eq!(e["code"], "usage", "{line:?}");
        assert_eq!(e["message"], message, "{line:?}");
        assert!(e.get("field").is_none(), "{line:?}: {e}");
        assert!(schema.is_valid(&e), "{line:?}: {e}");
    };
    for (long, short) in [("yes", "-y"), ("force", "-f"), ("quiet", "-q")] {
        let long_flag = format!("--{long}");
        let twice = format!("Option {long_flag} is given twice. Give it once.");
        for pair in [
            [long_flag.as_str(), long_flag.as_str()],
            [short, long_flag.as_str()],
            [long_flag.as_str(), short],
            [short, short],
        ] {
            refused(&bare(&pair), &twice);
        }
        refused(
            &bare(&[&format!("{long_flag}=1")]),
            &format!("Option {long_flag} takes no value. Run 'agentspace lease create --help'."),
        );
        refused(
            &bare(&[&format!("{short}=1")]),
            &format!(
                "Unknown option '{short}=1' for agentspace lease create. Run 'agentspace lease create \
                 --help'."
            ),
        );
        for option in [long_flag.as_str(), short] {
            for sub in ["get", "renew", "release", "touch"] {
                if sub == "release" && option == "--yes" {
                    // D261 G5 adds the long form on release, even on the laptop.
                    let out = Env::new().run(&["lease", sub, ID_A, option], &[], &[]);
                    assert_eq!(out.exit_code, 3);
                    assert_eq!(err(&out)["code"], "not_found");
                    continue;
                }
                refused(
                    &["lease", sub, ID_A, option],
                    &format!(
                        "Unknown option '{option}' for agentspace lease {sub}. Run 'agentspace lease \
                         {sub} --help'."
                    ),
                );
            }
        }
    }
}

/// B10: at a console the line ends with the question, one answer is read, and nothing, `y` and `yes` are a yes.
#[test]
fn at_a_console_a_yes_makes_the_lease() {
    for answer in [
        "\n", "", "\r\n", "y\n", " Y \r\n", "yes\n", "YES", "\tYes\n",
    ] {
        let env = Env::new();
        env.talk.answering(Some(answer));
        let log = Log::default();
        let d = doc(&env.run(&bare(&ARM), &fake(&log), &[ID_A]));
        assert_eq!(d["size"], "xs", "{answer:?}");
        assert_eq!(env.talk.take(), format!("{DEFAULT}{ASKS}"), "{answer:?}");
        assert!(env.talk.answer.borrow().is_none(), "No answer was read");
        assert_eq!(log_of(&log).len(), 1);
    }
}

/// B10, B11: any other answer, the end of the input, a read that failed and a question that could not be
/// written are a no: no lease is made, and the error says so.
#[test]
fn at_a_console_anything_but_a_yes_makes_no_lease() {
    let message =
        format!("No lease was made, as you answered. {DEFAULT} It names no --size: {TELLS}");
    for answer in [
        Some("n\n"),
        Some("no"),
        Some("yep\n"),
        Some("y y"),
        Some("да\n"),
        None,
    ] {
        let env = Env::new();
        env.talk.answering(answer);
        let log = Log::default();
        let out = env.run(&bare(&ARM), &fake(&log), &[ID_A]);
        assert_not_made(&env, &log, &out, &message, "size");
        // An answer ended the question's line itself.
        let end = if answer.is_none() { "\n" } else { "" };
        assert_eq!(
            env.talk.take(),
            format!("{DEFAULT}{ASKS}{end}"),
            "{answer:?}"
        );
    }
    let env = Env::new();
    env.talk.console.set(true);
    env.talk.broken.set(true);
    let log = Log::default();
    let out = env.run(&bare(&ARM), &fake(&log), &[ID_A]);
    assert_not_made(&env, &log, &out, &message, "size");
}

/// B12: `--quiet` leaves the line out and nothing else: the lease, its warnings and its errors are the same.
#[test]
fn quiet_leaves_the_line_out_and_nothing_else() {
    for quiet in ["-q", "-Q", "--quiet", "--QUIET"] {
        for rest in [vec!["--yes"], [&ARM[..], &["--size", "xs"]].concat()] {
            let run = |more: &[&str]| {
                let env = Env::new();
                let line = bare(&[&rest[..], more].concat());
                let out = env.run(&line, &fake(&Log::default()), &[ID_A]);
                (out, env.talk.take())
            };
            let (said, line) = run(&[]);
            let (quietly, nothing) = run(&[quiet]);
            assert_eq!(said.exit_code, 0);
            assert_eq!(said, quietly);
            assert_eq!((line, nothing), (format!("{DEFAULT}\n"), String::new()));
        }
    }
    // An error is never silent.
    let env = Env::new();
    let line = bare(&["--yes", "--quiet"]);
    let failed = env.run(&line, &[], &[ID_A]);
    assert_eq!(failed.exit_code, 1);
    assert_eq!(err(&failed)["code"], "internal");
    assert_eq!(env.talk.take(), "");
}

/// B13, B14: once the line is said, a failure's error document is all the run prints at its end, so it is
/// stderr's last line, and stdout has nothing; of a lease that is made, stdout has the document alone.
#[test]
fn a_later_failure_prints_its_error_document_after_the_line() {
    let env = Env::new();
    let log = Log::default();
    let mut driver = Fake::new("fake", &log);
    driver.on_sign_in = Box::new(|| SignIn::Expired);
    let line = create(&[]);
    let out = env.run(&line, &[Box::new(driver)], &[ID_A]);
    assert_eq!(
        (out.exit_code, &err(&out)["code"]),
        (1, &"sign_in_expired".into())
    );
    let said = env.talk.take();
    assert_eq!(
        said,
        "That request is parsed as CPU: 4, mem: 8 GiB, OS: linux, arch: arm64, GPU: none. Host architect of demo is new, and is made for this lease.\n"
    );
    assert_eq!(out.stderr.iter().filter(|b| **b == b'\n').count(), 1);

    let out = env.run(&line, &fake(&log), &[ID_A]);
    let text = String::from_utf8(out.stdout.clone()).unwrap();
    assert!(
        text.starts_with("{\"id\":") && text.ends_with("}\n"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 1);
    assert_eq!(doc(&out)["state"], "ready");
}

/// A line that cannot be written is lost, and the lease is made all the same: only a question needs to be seen.
#[test]
fn a_line_that_cannot_be_written_fails_no_create() {
    let env = Env::new();
    env.talk.broken.set(true);
    doc(&env.run(&create(&[]), &fake(&Log::default()), &[ID_A]));
}
