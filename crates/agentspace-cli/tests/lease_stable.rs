//! A project's stable alias, as `create`, `renew` and `release` keep it (E1.0-T00-S02, #0284;
//! docs/state.md, "A project's stable alias"; lease-api.md, Output and The credential; D118; the
//! architect's ruling P11 for v1.0-T00b, which takes pins S-DRIVER, S-RELEASE, S-WARN and
//! S-RENEW-SSH as proposed).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every expectation is taken
//! from the spec, never from the program's code (D31). Each test runs through
//! `agentspace_cli::execute_in` in a throwaway home with `AGENTSPACE_SSH_DIR` and
//! `AGENTSPACE_STATE_DIR` pointed into it (P10). **A test that expects a stable alias names its
//! stand-in driver `ec2`; one whose driver is `fake` expects none** (pin S-DRIVER). Each asserts one
//! outcome, and names the plant of the story's brief it is meant to fail on, or says it guards a
//! rule no plant breaks.

mod common;
#[path = "common/fake_driver.rs"]
mod fake_driver;
#[path = "common/lab.rs"]
mod lab;

use fake_driver::{Call, Handle};
use lab::{ID1, ID2, Lab, NOW, Rec};
use std::fs;
use std::sync::Arc;

/// A lab whose one driver is a fake named `ec2`, the EC2 driver's name, which writes each `ready`
/// lease's alias file and deletes it on release. Each of its projects has a host in the registry, and
/// the AWS CLI is a stand-in that works, since a `ready` `create` names its host (#0585).
fn ec2_lab() -> (Lab, Handle) {
    let mut lab = Lab::new();
    let h = lab.fake("ec2");
    h.write_alias_files();
    lab.know_hosts(&[
        ("swim", "linux/arm64"),
        ("swim", "linux/amd64"),
        ("swimcoach", "linux/arm64"),
    ]);
    (lab, h)
}

/// A `ready` lease of `swim` placed by the EC2 driver, expiring at `expires_at`.
fn ec2_ready(id: &str, expires_at: i64) -> Rec {
    Rec::ready(id, "swim")
        .driver(Some("ec2"))
        .expiring(expires_at)
}

/// The stable alias docs/state.md gives for a lease's alias file: the owner mark (pin S-MARK),
/// `Host <connection name> <stable name>`, and every byte after the lease file's second line, worked out here from
/// the spec.
fn copy_of(lease: &[u8], project: &str, platform: &str) -> Vec<u8> {
    let text = std::str::from_utf8(lease).unwrap();
    let tail = text.splitn(3, '\n').nth(2).unwrap();
    let hostname = match platform {
        "linux/arm64" => "architect",
        "linux/amd64" => "architect-amd64",
        "windows/amd64" => "gpu-desktop",
        _ => panic!("Unexpected test platform"),
    };
    let name = if platform == "linux/arm64" {
        format!("agentspace-project.{project}")
    } else {
        format!(
            "agentspace-project.{project}.{}",
            platform.replace('/', "-")
        )
    };
    format!(
        "# agentspace project alias {project} {platform}; written by agentspace; it follows the \
         project's ready lease that expires last, and MUST NOT be edited\nHost {project}-{hostname}.{project}.project.agentspace {name}\n{tail}"
    )
    .into_bytes()
}

/// S-WARN's line for `swim` on `linux/arm64`, with its line feed.
fn warning(sub: &str, why: &str) -> String {
    format!(
        "agentspace lease {sub}: warning: The stable host alias agentspace-project.swim could not \
         be updated: {why}. The next create, renew or release of this host's leases updates it.\n"
    )
}

/// The lease's alias, from its document.
fn alias_in(doc: &serde_json::Value) -> String {
    doc["ssh"]["host_alias"].as_str().unwrap().to_string()
}

// ---- create ---------------------------------------------------------------------------------------

fn create_arm(lab: &Lab) -> serde_json::Value {
    lab.run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "swim",
        "--platform",
        "linux/arm64",
        "--size",
        "m",
    ])
    .lease_doc()
}

/// Plant pl01-create: a `create` that places a `ready` lease writes the project's stable alias, a
/// copy of the lease's alias file.
#[test]
fn create_of_a_ready_lease_writes_the_stable_alias() {
    let (lab, _h) = ec2_lab();
    let doc = create_arm(&lab);
    let lease = fs::read(lab.alias_dir().join(alias_in(&doc))).unwrap();
    assert_eq!(
        fs::read(lab.stable_file("swim", "linux/arm64")).ok(),
        Some(copy_of(&lease, "swim", "linux/arm64"))
    );
}

/// D259 H4, H6. Seed two named hosts before the original one gets a lease. Each write
/// for the original MUST leave the other hosts' stable and lease files intact.
#[test]
fn named_host_siblings_survive_create_renew_and_release() {
    let (mut lab, _h) = ec2_lab();
    lab.quiet_ssh();
    let mut records = Vec::new();
    let mut siblings = Vec::new();
    for (id, hostname) in [(ID1, "compile"), (ID2, "preview")] {
        let lease = ec2_ready(id, NOW + 1800);
        let mut record = lease.record();
        record["host"] = hostname.into();
        records.push(record);
        let bytes = lab.seed_alias(&lease);
        siblings.push((lab.alias_dir().join(lease.alias()), bytes));
    }
    lab.seed_value(&serde_json::json!({"version": 0, "leases": records}));
    for (id, hostname) in [(ID1, "compile"), (ID2, "preview")] {
        lab.run(&["lease", "renew", id, "--ttl", "12h"]).lease_doc();
        let stable = lab
            .alias_dir()
            .join(format!("agentspace-project.swim.linux-arm64.{hostname}"));
        let bytes = fs::read(&stable).unwrap();
        assert!(
            std::str::from_utf8(&bytes)
                .unwrap()
                .lines()
                .nth(1)
                .unwrap()
                .starts_with(&format!("Host swim-{hostname}.swim.project.agentspace "))
        );
        siblings.push((stable, bytes));
    }
    let original = lab.stable_file("swim", "linux/arm64");
    let check = |operation: &str| {
        for (path, bytes) in &siblings {
            assert!(
                fs::read(path).is_ok_and(|actual| actual == *bytes),
                "Sibling changed on {operation}"
            );
        }
    };
    let doc = create_arm(&lab);
    let id = doc["id"].as_str().unwrap();
    let own = fs::read(lab.alias_dir().join(alias_in(&doc))).unwrap();
    let expected = copy_of(&own, "swim", "linux/arm64");
    check("create");
    assert!(fs::read(&original).unwrap() == expected);
    lab.run(&["lease", "renew", id, "--ttl", "4h"]).lease_doc();
    check("renew");
    assert!(fs::read(&original).unwrap() == expected);
    lab.run(&["lease", "release", id]).lease_doc();
    check("release");
    assert!(!original.exists());
}

/// Pin S-DRIVER, which no plant of the 15 breaks: a lease of a driver named `fake` makes no write,
/// so `agentspace.d` holds its alias file alone.
#[test]
fn create_by_a_driver_named_fake_writes_no_stable_alias() {
    let (lab, h) = Lab::with_fake();
    h.write_alias_files();
    let doc = lab
        .run(&[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "swim",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ])
        .lease_doc();
    assert_eq!(lab.alias_names(), [alias_in(&doc)]);
}

/// No plant of the 15: a `create` that answers `pending` makes no write, even with another `ready`
/// lease of the project there to point at.
#[test]
fn a_create_that_answers_pending_writes_no_stable_alias() {
    let (lab, h) = ec2_lab();
    let a = ec2_ready(ID1, NOW + 1800);
    lab.seed(std::slice::from_ref(&a));
    lab.seed_alias(&a);
    h.script_place(Ok(agentspace_driver_api::Placed::Pending));
    lab.run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "swim",
        "--platform",
        "linux/arm64",
        "--size",
        "m",
    ])
    .lease_doc();
    assert!(!lab.stable_file("swim", "linux/arm64").exists());
}

/// Plant pl07-arm64-name: the box's project, `swimcoach`, on `linux/arm64`, has the stable alias
/// `agentspace-project.swimcoach`.
#[test]
fn create_for_the_box_writes_agentspace_project_swimcoach() {
    let (lab, _h) = ec2_lab();
    lab.run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "swimcoach",
        "--platform",
        "linux/arm64",
        "--size",
        "m",
    ])
    .lease_doc();
    assert!(
        lab.alias_dir()
            .join("agentspace-project.swimcoach")
            .is_file()
    );
}

/// Plant pl06-platform: two platforms of one project have two stable aliases, and
/// `agentspace.d` holds exactly them and the two leases' alias files.
#[test]
fn two_platforms_of_one_project_have_two_stable_files() {
    let (lab, _h) = ec2_lab();
    let arm = lab
        .run(&[
            "lease",
            "create",
            "--host",
            "architect",
            "--project",
            "swim",
            "--platform",
            "linux/arm64",
            "--size",
            "m",
        ])
        .lease_doc();
    let amd = lab
        .run(&[
            "lease",
            "create",
            "--host",
            "architect-amd64",
            "--project",
            "swim",
            "--size",
            "m",
            "--platform",
            "linux/amd64",
        ])
        .lease_doc();
    let mut want = vec![
        "agentspace-project.swim".to_string(),
        "agentspace-project.swim.linux-amd64".to_string(),
        alias_in(&arm),
        alias_in(&amd),
    ];
    want.sort();
    assert_eq!(lab.alias_names(), want);
}

// ---- renew ----------------------------------------------------------------------------------------

/// Plant pl03-renew: a `renew` to a later `expires_at` than the project's other `ready` lease points
/// the stable alias at the renewed lease.
#[test]
fn renew_to_a_later_expiry_points_the_stable_alias_at_the_renewed_lease() {
    let (mut lab, _h) = ec2_lab();
    lab.quiet_ssh();
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    lab.seed(&[a.clone(), b.clone()]);
    lab.seed_alias(&a);
    let b_file = lab.seed_alias(&b);
    fs::write(
        lab.stable_file("swim", "linux/arm64"),
        copy_of(&lab.seed_alias(&a), "swim", "linux/arm64"),
    )
    .unwrap();
    lab.run(&["lease", "renew", ID2, "--ttl", "8h"]).lease_doc();
    assert_eq!(
        fs::read(lab.stable_file("swim", "linux/arm64")).unwrap(),
        copy_of(&b_file, "swim", "linux/arm64")
    );
}

/// Pin S-RENEW-SSH, which no plant of the 15 breaks: `renew` keeps the stable alias in the folder
/// `AGENTSPACE_SSH_DIR` names, and makes nothing in the home's own `.ssh`.
#[test]
fn renew_keeps_the_stable_alias_in_the_folder_agentspace_ssh_dir_names() {
    let (mut lab, _h) = ec2_lab();
    lab.quiet_ssh();
    let a = ec2_ready(ID1, NOW + 1800);
    lab.seed(std::slice::from_ref(&a));
    lab.seed_alias(&a);
    lab.run(&["lease", "renew", ID1]).lease_doc();
    assert_eq!(
        (
            lab.stable_file("swim", "linux/arm64").is_file(),
            lab.home.join(".ssh").exists()
        ),
        (true, false)
    );
}

// ---- release --------------------------------------------------------------------------------------

/// Plant pl04-repoint: a `release` of the lease the stable alias points at, with another `ready`
/// lease of the project on the platform, points it at the other.
#[test]
fn release_of_the_pointed_at_lease_points_the_stable_alias_at_the_other() {
    let (lab, _h) = ec2_lab();
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    lab.seed(&[a.clone(), b.clone()]);
    let a_file = lab.seed_alias(&a);
    let b_file = lab.seed_alias(&b);
    fs::write(
        lab.stable_file("swim", "linux/arm64"),
        copy_of(&a_file, "swim", "linux/arm64"),
    )
    .unwrap();
    lab.run(&["lease", "release", ID1]).lease_doc();
    assert_eq!(
        fs::read(lab.stable_file("swim", "linux/arm64")).unwrap(),
        copy_of(&b_file, "swim", "linux/arm64")
    );
}

/// Plant pl17-release-order: pin S-RELEASE's order. When `release` asks the driver to release the
/// lease the stable alias points at, the stable alias already points at the project's other `ready`
/// lease, since the driver then deletes the released lease's alias file.
#[test]
fn release_has_repointed_the_stable_alias_when_the_driver_releases() {
    let (lab, h) = ec2_lab();
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    lab.seed(&[a.clone(), b.clone()]);
    let a_file = lab.seed_alias(&a);
    let b_file = lab.seed_alias(&b);
    let stable = lab.stable_file("swim", "linux/arm64");
    fs::write(&stable, copy_of(&a_file, "swim", "linux/arm64")).unwrap();
    let probe: fake_driver::Probe = Arc::new(move |call: &Call| match call {
        Call::Release { .. } => {
            String::from_utf8_lossy(&fs::read(&stable).unwrap_or_default()).into_owned()
        }
        _ => String::new(),
    });
    h.set_probe(probe);
    lab.run(&["lease", "release", ID1]).lease_doc();
    let at_release: Vec<String> = h
        .calls()
        .iter()
        .zip(h.probes())
        .filter(|(call, _)| matches!(call, Call::Release { .. }))
        .map(|(_, seen)| seen)
        .collect();
    assert_eq!(
        at_release,
        [String::from_utf8(copy_of(&b_file, "swim", "linux/arm64")).unwrap()]
    );
}

/// Plant pl05-remove: a `release` of the project's last `ready` lease on the platform removes the
/// stable alias.
#[test]
fn release_of_the_last_ready_lease_removes_the_stable_alias() {
    let (lab, _h) = ec2_lab();
    let a = ec2_ready(ID1, NOW + 1800);
    lab.seed(std::slice::from_ref(&a));
    let a_file = lab.seed_alias(&a);
    fs::write(
        lab.stable_file("swim", "linux/arm64"),
        copy_of(&a_file, "swim", "linux/arm64"),
    )
    .unwrap();
    lab.run(&["lease", "release", ID1]).lease_doc();
    assert!(!lab.stable_file("swim", "linux/arm64").exists());
}

/// Plant pl10-expired: a lease stored `ready` past its `expires_at` is `expired` and never chosen,
/// so the release of the last live one removes the stable alias.
#[test]
fn release_beside_an_expired_lease_removes_the_stable_alias() {
    let (lab, _h) = ec2_lab();
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW - 10);
    lab.seed(&[a.clone(), b.clone()]);
    let a_file = lab.seed_alias(&a);
    lab.seed_alias(&b);
    fs::write(
        lab.stable_file("swim", "linux/arm64"),
        copy_of(&a_file, "swim", "linux/arm64"),
    )
    .unwrap();
    lab.run(&["lease", "release", ID1]).lease_doc();
    assert!(!lab.stable_file("swim", "linux/arm64").exists());
}

// ---- A failed write fails no command (pin S-WARN) -------------------------------------------------

/// What a run printed and recorded: its exit code, its stdout, the lease state file's bytes and its
/// stderr.
type RunResult = (u8, Vec<u8>, Option<Vec<u8>>, String);

/// [`RunResult`] of one run.
fn result_of(lab: &Lab, line: &[&str]) -> RunResult {
    let ran = lab.run(line);
    (
        ran.code,
        ran.stdout.clone(),
        lab.state_bytes(),
        ran.stderr_text(),
    )
}

/// The `create` both labs run, and the second lab, whose stable alias's place is a folder.
fn create_twins() -> (RunResult, RunResult) {
    let line = [
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "swim",
        "--platform",
        "linux/arm64",
        "--size",
        "m",
    ];
    let (clear, _h1) = ec2_lab();
    let (blocked, _h2) = ec2_lab();
    fs::create_dir_all(blocked.stable_file("swim", "linux/arm64")).unwrap();
    (result_of(&clear, &line), result_of(&blocked, &line))
}

/// The `renew` both labs run, and the second lab, whose stable alias's place holds a person's file.
fn renew_twins() -> (RunResult, RunResult) {
    let line = ["lease", "renew", ID1];
    let a = ec2_ready(ID1, NOW + 1800);
    let (mut clear, _h1) = ec2_lab();
    let (mut blocked, _h2) = ec2_lab();
    clear.quiet_ssh();
    blocked.quiet_ssh();
    for lab in [&clear, &blocked] {
        lab.seed(std::slice::from_ref(&a));
        lab.seed_alias(&a);
    }
    fs::write(blocked.stable_file("swim", "linux/arm64"), b"Host mine\n").unwrap();
    (result_of(&clear, &line), result_of(&blocked, &line))
}

/// The `release` both labs run, and the second lab, where the lease the stable alias would point at
/// next has no alias file to copy.
fn release_twins() -> (RunResult, RunResult) {
    let line = ["lease", "release", ID1];
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    let (clear, _h1) = ec2_lab();
    let (blocked, _h2) = ec2_lab();
    for lab in [&clear, &blocked] {
        lab.seed(&[a.clone(), b.clone()]);
        lab.seed_alias(&a);
    }
    clear.seed_alias(&b);
    (result_of(&clear, &line), result_of(&blocked, &line))
}

/// Plant pl11-fails-command: a `create` whose stable alias cannot be written has the exit code,
/// the stdout and the record it has without the failure.
#[test]
fn a_failed_stable_write_leaves_creates_result_as_it_is_without_it() {
    let (clear, blocked) = create_twins();
    assert_eq!(
        (blocked.0, blocked.1, blocked.2),
        (clear.0, clear.1, clear.2)
    );
}

/// Plant pl11-fails-command: the same for a `renew`.
#[test]
fn a_failed_stable_write_leaves_renews_result_as_it_is_without_it() {
    let (clear, blocked) = renew_twins();
    assert_eq!(
        (blocked.0, blocked.1, blocked.2),
        (clear.0, clear.1, clear.2)
    );
}

/// Plant pl11-fails-command: the same for a `release`.
#[test]
fn a_failed_stable_write_leaves_releases_result_as_it_is_without_it() {
    let (clear, blocked) = release_twins();
    assert_eq!(
        (blocked.0, blocked.1, blocked.2),
        (clear.0, clear.1, clear.2)
    );
}

/// Plant pl12-no-warning: a `create` whose stable alias cannot be written prints S-WARN's one line
/// on stderr, exactly.
#[test]
fn a_failed_stable_write_of_create_prints_s_warns_line() {
    let (_clear, blocked) = create_twins();
    assert_eq!(
        blocked.3,
        warning(
            "create",
            "something at its place is not a file, so a person has to move it"
        )
    );
}

/// Plant pl12-no-warning: the same for a `renew`.
#[test]
fn a_failed_stable_write_of_renew_prints_s_warns_line() {
    let (_clear, blocked) = renew_twins();
    assert_eq!(
        blocked.3,
        warning(
            "renew",
            "a file at its place is not agentspace's, so a person has to move it"
        )
    );
}

/// Plant pl12-no-warning: the same for a `release`.
#[test]
fn a_failed_stable_write_of_release_prints_s_warns_line() {
    let (_clear, blocked) = release_twins();
    assert_eq!(
        blocked.3,
        warning(
            "release",
            "the host alias file of the lease it would point at could not be copied"
        )
    );
}

/// No plant of the 15: a run whose stable alias was written prints nothing on stderr.
#[test]
fn a_stable_write_that_succeeds_prints_nothing_on_stderr() {
    let (clear, _blocked) = create_twins();
    assert_eq!(clear.3, "");
}

// ---- The name a session connects to (D194; #0519) -------------------------------------------------

/// Writes the lab's `projects.json` with these bytes.
fn put_list(lab: &Lab, bytes: &str) {
    let dir = lab.home.join(".agentspace");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("projects.json"), bytes).unwrap();
}

/// A list whose `swim` is on `linux/amd64` first and `linux/arm64` second.
const SWIM_ARM_SECOND: &str = r#"{"version":0,"projects":[{"name":"swim","approved":"2026-11-20","platforms":[{"platform":"linux/amd64","approved":"2026-11-20"},{"platform":"linux/arm64","approved":"2026-11-26"}]}]}"#;

/// [`copy_of`] for `swim` on `linux/arm64` with `host-<number>.swim.project.agentspace` named before
/// the old name, which D194's Y1 gives.
fn numbered_copy_of(lease: &[u8], number: &str) -> Vec<u8> {
    let old = String::from_utf8(copy_of(lease, "swim", "linux/arm64")).unwrap();
    old.replacen(
        "\nHost swim-architect.swim.project.agentspace agentspace-project.swim\n",
        &format!("\nHost swim-architect.swim.project.agentspace host-{number}.swim.project.agentspace agentspace-project.swim\n"),
        1,
    )
    .into_bytes()
}

/// D194 N1 and Y1: a `create` of a listed project writes both names, the new one first, its number
/// the platform's place in the entry; with no `platforms`, `linux/arm64` is 001.
#[test]
fn create_of_a_listed_project_writes_the_new_name_and_the_old() {
    for (list, number) in [
        (
            r#"{"version":0,"projects":[{"name":"swim","approved":"2026-11-20"}]}"#,
            "001",
        ),
        (SWIM_ARM_SECOND, "002"),
    ] {
        let (lab, _h) = ec2_lab();
        put_list(&lab, list);
        let doc = lab
            .run(&[
                "lease",
                "create",
                "--host",
                "architect",
                "--project",
                "swim",
                "--platform",
                "linux/arm64",
                "--size",
                "m",
            ])
            .lease_doc();
        let lease = fs::read(lab.alias_dir().join(alias_in(&doc))).unwrap();
        assert_eq!(
            fs::read(lab.stable_file("swim", "linux/arm64")).unwrap(),
            numbered_copy_of(&lease, number),
            "{number}"
        );
    }
}

/// D194 N1 and Y1: a `renew` rewrites a stable alias of the old form with both names.
#[test]
fn renew_of_a_listed_project_writes_the_new_name_over_the_old_form() {
    let (mut lab, _h) = ec2_lab();
    lab.quiet_ssh();
    put_list(&lab, SWIM_ARM_SECOND);
    let a = ec2_ready(ID1, NOW + 1800);
    lab.seed(std::slice::from_ref(&a));
    let a_file = lab.seed_alias(&a);
    let stable = lab.stable_file("swim", "linux/arm64");
    fs::write(&stable, copy_of(&a_file, "swim", "linux/arm64")).unwrap();
    lab.run(&["lease", "renew", ID1]).lease_doc();
    assert_eq!(fs::read(&stable).unwrap(), numbered_copy_of(&a_file, "002"));
}

/// D194 N1 and Y1: a `release` that points the stable alias at another lease writes both names.
#[test]
fn release_of_a_listed_project_points_both_names_at_the_other_lease() {
    let (lab, _h) = ec2_lab();
    put_list(&lab, SWIM_ARM_SECOND);
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    lab.seed(&[a.clone(), b.clone()]);
    let a_file = lab.seed_alias(&a);
    let b_file = lab.seed_alias(&b);
    let stable = lab.stable_file("swim", "linux/arm64");
    fs::write(&stable, numbered_copy_of(&a_file, "002")).unwrap();
    lab.run(&["lease", "release", ID1]).lease_doc();
    assert_eq!(fs::read(&stable).unwrap(), numbered_copy_of(&b_file, "002"));
}

/// D194 Y3: a project list that is not JSON fails no `renew`, prints nothing on stderr, and keeps
/// the number the stable alias carries.
#[test]
fn a_list_that_is_not_json_fails_no_renew_and_keeps_the_number() {
    let (mut lab, _h) = ec2_lab();
    lab.quiet_ssh();
    put_list(&lab, "{not json");
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    lab.seed(&[a.clone(), b.clone()]);
    let a_file = lab.seed_alias(&a);
    let b_file = lab.seed_alias(&b);
    let stable = lab.stable_file("swim", "linux/arm64");
    fs::write(&stable, numbered_copy_of(&a_file, "002")).unwrap();
    let ran = lab.run(&["lease", "renew", ID2, "--ttl", "8h"]);
    assert_eq!((ran.code, ran.stderr_text().as_str()), (0, ""));
    assert_eq!(fs::read(&stable).unwrap(), numbered_copy_of(&b_file, "002"));
}

/// D194 Y3: the same for a `release`.
#[test]
fn a_list_that_is_not_json_fails_no_release_and_keeps_the_number() {
    let (lab, _h) = ec2_lab();
    put_list(&lab, "{not json");
    let a = ec2_ready(ID1, NOW + 1800);
    let b = ec2_ready(ID2, NOW + 600);
    lab.seed(&[a.clone(), b.clone()]);
    let a_file = lab.seed_alias(&a);
    let b_file = lab.seed_alias(&b);
    let stable = lab.stable_file("swim", "linux/arm64");
    fs::write(&stable, numbered_copy_of(&a_file, "002")).unwrap();
    let ran = lab.run(&["lease", "release", ID1]);
    assert_eq!((ran.code, ran.stderr_text().as_str()), (0, ""));
    assert_eq!(fs::read(&stable).unwrap(), numbered_copy_of(&b_file, "002"));
}

/// D194 Y3: the same for a `create`.
#[test]
fn a_list_that_is_not_json_fails_no_create_and_keeps_the_number() {
    let (lab, _h) = ec2_lab();
    put_list(&lab, "{not json");
    let a = ec2_ready(ID1, NOW + 60);
    lab.seed(std::slice::from_ref(&a));
    let a_file = lab.seed_alias(&a);
    let stable = lab.stable_file("swim", "linux/arm64");
    fs::write(&stable, numbered_copy_of(&a_file, "002")).unwrap();
    let ran = lab.run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "swim",
        "--platform",
        "linux/arm64",
        "--size",
        "m",
    ]);
    assert_eq!((ran.code, ran.stderr_text().as_str()), (0, ""));
    let lease = fs::read(lab.alias_dir().join(alias_in(&ran.lease_doc()))).unwrap();
    assert_eq!(fs::read(&stable).unwrap(), numbered_copy_of(&lease, "002"));
}

/// D194 Y4: for a listed project too, S-WARN's line names the old name, which is the file a person
/// has to move.
#[test]
fn the_warning_of_a_listed_project_names_the_old_name() {
    let (lab, _h) = ec2_lab();
    put_list(&lab, SWIM_ARM_SECOND);
    fs::create_dir_all(lab.stable_file("swim", "linux/arm64")).unwrap();
    let ran = lab.run(&[
        "lease",
        "create",
        "--host",
        "architect",
        "--project",
        "swim",
        "--platform",
        "linux/arm64",
        "--size",
        "m",
    ]);
    assert_eq!(
        ran.stderr_text(),
        warning(
            "create",
            "something at its place is not a file, so a person has to move it"
        )
    );
}
