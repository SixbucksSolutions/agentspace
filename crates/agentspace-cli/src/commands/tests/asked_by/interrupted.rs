//! The parent holds a handle to its own test process. Its temporary folder
//! contains all of the child's files, including those left by an abrupt exit.

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use std::{fs, thread};

use super::*;

const STEP: &str = "AGENTSPACE_TEST_RESIZE_STEP";

fn child(root: &Path, test: &str, step: &str) -> Command {
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.env_clear()
        .current_dir(root)
        .args([
            "--exact",
            &format!("commands::tests::asked_by::interrupted::{test}"),
        ])
        .env(STEP, step)
        .env("AWS_CONFIG_FILE", root.join("config"))
        .env("AWS_SHARED_CREDENTIALS_FILE", root.join("credentials"))
        .stdin(Stdio::null())
        .stdout(Stdio::null());
    for key in [
        "HOME",
        "USERPROFILE",
        "LOCALAPPDATA",
        "APPDATA",
        "TEMP",
        "TMP",
        "TMPDIR",
    ] {
        cmd.env(key, root);
    }
    for key in ["SystemRoot", "COMSPEC", "PATH"] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    cmd
}

#[test]
fn killed_before_commit() {
    killed_resize("killed_before_commit", "before", ID_A);
}

#[test]
fn killed_after_commit() {
    killed_resize("killed_after_commit", "after", ID_B);
}

fn killed_resize(test: &str, step: &str, expected: &str) {
    if let Ok(step) = std::env::var(STEP) {
        let env = home(vec![ready()]);
        let dir = env.dir.path().to_owned();
        let pause = Box::new(move || {
            fs::write(dir.join("paused"), b"").unwrap();
            thread::sleep(Duration::from_secs(60));
        });
        let mut fake = tracing(&Log::default());
        fake.placed = Placed::Pending;
        match step.as_str() {
            "before" => fake.on_place = pause,
            "after" => fake.on_check = pause,
            _ => panic!("Unrecognized test step"),
        }
        let _ = run(&env, &["lease", "resize", ID_A, "--size", "l"], fake);
        panic!("The parent did not interrupt the resize");
    }

    let root = tempfile::tempdir().unwrap();
    let mut process = child(root.path(), test, step).spawn().unwrap();
    let start = Instant::now();
    let paused = loop {
        if let Some(dir) = fs::read_dir(root.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .find(|p| p.join("paused").is_file())
        {
            break Some(dir);
        }
        assert!(
            process.try_wait().unwrap().is_none(),
            "Child exited before {step}"
        );
        if start.elapsed() > Duration::from_secs(30) {
            break None;
        }
        thread::sleep(Duration::from_millis(10));
    };
    process.kill().unwrap();
    assert!(!process.wait().unwrap().success());
    let dir = paused
        .expect("Child did not reach the interruption point")
        .join(".agentspace");
    assert!(wait::lock_is_free(&dir));
    let file = agentspace_state::read(&dir).unwrap();
    let live: Vec<_> = file
        .leases
        .iter()
        .filter(|r| agentspace_state::is_live(r, NOW))
        .collect();
    assert_eq!(live.len(), 1, "Interrupted {step} the commit");
    assert!(live[0].id == expected);
}

#[test]
fn plan_at_the_stdin_limit() {
    plan_on_stdin("plan_at_the_stdin_limit", "fits", 0);
}

#[test]
fn plan_beyond_the_stdin_limit() {
    plan_on_stdin("plan_beyond_the_stdin_limit", "too-large", 1);
}

fn plan_on_stdin(test: &str, step: &str, extra: usize) {
    use std::io::Write;
    if let Ok(step) = std::env::var(STEP) {
        let env = home(vec![]);
        fs::write(env.dir.path().join("-"), b"not a plan").unwrap();
        let mut fake = tracing(&Log::default());
        fake.placed = Placed::Pending;
        let out = run(
            &env,
            &[
                "--asked-by",
                "demo",
                "lease",
                "create",
                "--host",
                "work",
                "--platform",
                "linux/arm64",
                "--plan",
                "-",
            ],
            fake,
        );
        if step == "fits" {
            assert!(success(&out)["sized_for"].is_object());
        } else {
            failure(&out, 2, "invalid_value", Some("plan"));
            assert!(env.records().is_empty());
        }
        println!("Plan case passed");
        return;
    }

    let mut plan = br#"{"turns":[{"name":"T01","stories":[{"name":"S01","subagents":[{"name":"writer","model":"Opus","effort":"high"}]}]}]}"#.to_vec();

    let root = tempfile::tempdir().unwrap();
    plan.resize(agentspace_plan::MAX_FILE_BYTES + extra, b' ');
    let mut process = child(root.path(), test, step)
        .stdout(Stdio::piped())
        .arg("--nocapture")
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    process.stdin.take().unwrap().write_all(&plan).unwrap();
    let out = process.wait_with_output().unwrap();
    assert!(out.status.success(), "Plan {step}");
    assert!(String::from_utf8_lossy(&out.stdout).contains("Plan case passed"));
}
