//! The two tags that name a host in the EC2 console, against stand-ins for the AWS CLI in throwaway
//! folders (docs/operator.md, "The host's name in the EC2 console"; D210, D259 H8; E1.15-T02-S14, #0585, and,
//! for a lease's label, E1.15-T02-S15, #0586).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **No test here can reach AWS:** every call's variables name a stand-in in the test's own folder, or a
//! file that is not there, in `AGENTSPACE_AWS_CMD`. The stand-in is the lease CLI's own. Every
//! instance here is made up.

#[path = "../../agentspace-cli/tests/common/aws_stand_in.rs"]
mod aws_stand_in;

use agentspace_driver_ec2::console_name::{
    BOUND, Named, NotNamed, create_warning, form, name_within, parts, tag_args, tagging,
};
use agentspace_hosts::HostKey;
use agentspace_state::{Reason, Record, Ssh, StateFile, format_time, serialize};
use aws_stand_in::{AWS_VAR, AwsStandIn, EXPIRED};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LINUX_ARM: &str = "linux/arm64";
const LINUX_AMD: &str = "linux/amd64";
const WINDOWS: &str = "windows/amd64";

/// The reading's time of every naming here: 2026-12-26T15:00:00Z.
const NOW: i64 = 1_798_297_200;

/// The made-up instance numbered `n`.
fn instance(n: usize) -> String {
    format!("i-{n:017x}")
}

/// A throwaway home.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn put(&self, name: &str, text: &str) {
        let dir = self.path().join(".agentspace");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), text).unwrap();
    }

    /// Lists `swim` with these platforms, in this order.
    fn list(&self, platforms: &[&str]) {
        let platforms: Vec<_> = platforms
            .iter()
            .map(|p| serde_json::json!({"platform": p, "approved": "2026-11-20"}))
            .collect();
        self.put(
            "projects.json",
            &serde_json::json!({"version": 0, "projects": [
                {"name": "swim", "approved": "2026-11-20", "platforms": platforms}
            ]})
            .to_string(),
        );
    }

    /// Records a host of `swim` for each of these, with its instance and its region, when given.
    fn hosts(&self, hosts: &[(&str, Option<&str>, Option<&str>)]) {
        let records: Vec<_> = hosts
            .iter()
            .map(|(platform, instance, region)| {
                let mut o = serde_json::Map::new();
                o.insert("project".into(), "swim".into());
                let mut stack = "agentspace-host-swim".to_owned();
                if *platform != LINUX_ARM {
                    o.insert("platform".into(), (*platform).into());
                    stack = format!("agentspace-{}-host-swim", platform.replace('/', "-"));
                }
                if let Some(region) = region {
                    o.insert("region".into(), (*region).into());
                }
                o.insert("stack".into(), stack.into());
                o.insert("state".into(), "ready".into());
                if let Some(instance) = instance {
                    o.insert("instance_id".into(), (*instance).into());
                }
                serde_json::Value::Object(o)
            })
            .collect();
        self.put(
            "hosts.json",
            &serde_json::json!({"version": 0, "hosts": records}).to_string(),
        );
    }

    /// The state folder, which need not be there.
    fn state(&self) -> PathBuf {
        self.path().join(".agentspace")
    }

    /// Records these leases, in this order.
    fn leases(&self, leases: &[Record]) {
        let file = StateFile {
            leases: leases.to_vec(),
        };
        let text = String::from_utf8(serialize(&file).unwrap()).unwrap();
        self.put("leases.json", &text);
    }

    /// The last part of the name of `swim`'s host on `platform`.
    fn part(&self, platform: &str) -> Option<String> {
        self.part_in(platform, Some(&self.state()))
    }

    fn part_in(&self, platform: &str, state_dir: Option<&Path>) -> Option<String> {
        self.parts_in(platform, state_dir).map(|(_, last)| last)
    }

    /// Whom `swim`'s host on `platform` is for.
    fn whom(&self, platform: &str) -> Option<String> {
        self.parts_in(platform, Some(&self.state()))
            .map(|(whom, _)| whom)
    }

    fn parts_in(&self, platform: &str, state_dir: Option<&Path>) -> Option<(String, String)> {
        parts(&Named {
            home: Some(self.path()),
            state_dir,
            now: NOW,
            key: &HostKey::new("swim", platform),
        })
    }

    /// What naming the host of `swim` on `platform` ends as, with `aws` as the AWS CLI.
    fn name(&self, platform: &str, aws: &AwsStandIn, bound: Duration) -> Result<(), NotNamed> {
        name_with(Some(self.path()), platform, aws.value(), bound)
    }
}

fn name_with(
    home: Option<&Path>,
    platform: &str,
    aws: OsString,
    bound: Duration,
) -> Result<(), NotNamed> {
    let key = HostKey::new("swim", platform);
    let state = home.map(|home| home.join(".agentspace"));
    let host = Named {
        home,
        state_dir: state.as_deref(),
        now: NOW,
        key: &key,
    };
    name_within(
        &host,
        &move |name: &str| (name == AWS_VAR).then(|| aws.clone()),
        bound,
    )
}

/// The whole command line of the call for `instance` in `region`, with this `Name`.
fn call(region: &str, instance: &str, name: Option<&str>) -> Vec<String> {
    let mut want: Vec<String> = [
        "ec2",
        "create-tags",
        "--region",
        region,
        "--output",
        "json",
        "--resources",
        instance,
        "--tags",
    ]
    .map(str::to_owned)
    .to_vec();
    want.extend(name.map(|name| format!("Key=Name,Value={name}")));
    want.push("Key=agentspace,Value=true".to_owned());
    want
}

// ---- What the tags hold --------------------------------------------------------------------------

/// D210 Y1: the project first, then the system and the architecture, then what the host is for.
#[test]
fn the_name_has_the_project_first_then_the_system_and_the_architecture() {
    for (platform, system) in [
        (WINDOWS, "Win/amd64"),
        (LINUX_AMD, "Linux/amd64"),
        (LINUX_ARM, "Linux/arm64"),
    ] {
        assert_eq!(
            form("swim", platform, "builder").as_deref(),
            Some(format!("agentspace - project: swim - {system} - builder").as_str())
        );
    }
}

/// No host has a platform of another system, and none is given a name.
#[test]
fn a_platform_of_neither_system_has_no_name() {
    for platform in ["darwin/arm64", "linux", ""] {
        assert_eq!(form("swim", platform, "builder"), None, "{platform}");
    }
}

/// Each tag is one argument, so a name's spaces need no quoting of its own.
#[test]
fn the_arguments_are_the_instance_and_one_for_each_tag() {
    assert_eq!(
        tag_args(&instance(1), Some("a name - with spaces")),
        [
            "--resources",
            &instance(1),
            "--tags",
            "Key=Name,Value=a name - with spaces",
            "Key=agentspace,Value=true",
        ]
    );
    assert_eq!(
        tag_args(&instance(1), None),
        [
            "--resources",
            &instance(1),
            "--tags",
            "Key=agentspace,Value=true"
        ]
    );
}

/// H5 and H8. The platform of an original host determines its hostname even when unlisted.
#[test]
fn the_last_part_is_the_original_hosts_name_even_when_unlisted() {
    let home = Home::new();
    home.list(&[WINDOWS, LINUX_ARM]);
    assert_eq!(home.part(WINDOWS).as_deref(), Some("gpu-desktop"));
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect"));
    assert_eq!(home.part(LINUX_AMD).as_deref(), Some("architect-amd64"));
}

// ---- What a lease's label says (D210 Y9) ---------------------------------------------------------

/// The lease numbered `n` of `swim`, stored as `state`, with `label`, made `age` seconds before [`NOW`]
/// and, once it was `ready`, good for an hour after it.
fn lease(n: u8, platform: &str, state: &str, label: Option<&str>, age: i64) -> Record {
    let id = format!("{n:08x}-0000-4000-8000-000000000000");
    let was_ready = matches!(state, "ready" | "released");
    Record {
        sized_for: None,
        plan: None,
        plan_source: None,
        resident: false,
        gpu: None,
        class: None,
        memory_gib: None,
        disks: Vec::new(),
        fast_scratch: false,
        for_project: None,
        label: label.map(str::to_owned),
        touched_at: None,
        disks_end: false,
        retain: Vec::new(),
        silent: false,
        continues: None,
        project: "swim".to_owned(),
        state: state.to_owned(),
        platform: platform.to_owned(),
        host: None,
        profile: "agent-linux".to_owned(),
        size: "m".to_owned(),
        ttl_seconds: 3600,
        created_at: format_time(NOW - age),
        expires_at: was_ready.then(|| format_time(NOW + 3600)),
        released_at: (state == "released").then(|| format_time(NOW - 1)),
        ssh: (state == "ready").then(|| Ssh {
            host_alias: format!("agentspace-swim-{}", &id[..8]),
            user: "agent".to_owned(),
        }),
        reasons: (state == "unsatisfiable").then(|| {
            vec![Reason {
                code: "no_capacity".to_owned(),
                message: "No capacity.".to_owned(),
            }]
        }),
        driver: Some("ec2".to_owned()),
        id,
    }
}

/// A lease with a ticket, one with a keyword and one with neither each give the whole call, on a host
/// of each system: the label is a part of one argument.
#[test]
fn a_ready_leases_label_follows_the_hostname_in_the_call() {
    for (platform, system) in [
        (LINUX_ARM, "Linux/arm64 - architect"),
        (WINDOWS, "Win/amd64 - gpu-desktop"),
    ] {
        for (label, last) in [
            (Some("#0553"), " - #0553"),
            (Some("security_test"), " - security_test"),
            (None, ""),
        ] {
            let home = Home::new();
            home.list(&[platform]);
            home.hosts(&[(platform, Some(&instance(7)), None)]);
            home.leases(&[lease(1, platform, "ready", label, 60)]);
            let aws = AwsStandIn::works(&home.path().join("aws"));
            assert_eq!(home.name(platform, &aws, BOUND), Ok(()));
            assert_eq!(aws.starts(), 1);
            let name = format!("agentspace - project: swim - {system}{last}");
            assert_eq!(aws.args(), call("us-east-2", &instance(7), Some(&name)));
        }
    }
}

/// The newest `ready` lease that has a label names the host, wherever it stands in the file, and a newer
/// one without a label takes nothing from it.
#[test]
fn the_newest_ready_lease_with_a_label_names_the_host() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let old = lease(1, LINUX_ARM, "ready", Some("old"), 300);
    let newer = lease(2, LINUX_ARM, "ready", Some("newer"), 200);
    let none = lease(3, LINUX_ARM, "ready", None, 100);
    for order in [
        [&old, &newer, &none],
        [&newer, &old, &none],
        [&none, &newer, &old],
        [&none, &old, &newer],
    ] {
        home.leases(&order.map(Clone::clone));
        assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect - newer"));
    }
}

/// Of two leases of one second, the later in the file is the newest.
#[test]
fn of_two_leases_of_one_second_the_later_in_the_file_names_the_host() {
    let home = Home::new();
    let a = lease(1, LINUX_ARM, "ready", Some("a"), 60);
    let b = lease(2, LINUX_ARM, "ready", Some("b"), 60);
    home.leases(&[a.clone(), b.clone()]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect - b"));
    home.leases(&[b, a]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect - a"));
}

/// Though it is the newer, and though the `ready` one has no label.
#[test]
fn a_pending_leases_label_is_not_used_beside_a_ready_lease() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let pending = lease(2, LINUX_ARM, "pending", Some("pending"), 60);
    for (label, want) in [(Some("ready"), "architect - ready"), (None, "architect")] {
        let ready = lease(1, LINUX_ARM, "ready", label, 300);
        home.leases(&[ready, pending.clone()]);
        assert_eq!(home.part(LINUX_ARM).as_deref(), Some(want));
    }
}

/// A new host's deploy names it while its lease is `pending` (D248): with no live `ready` lease on the
/// host, the newest `pending` one that says it is used, for `for` and for the label each on its own.
#[test]
fn with_no_live_ready_lease_the_newest_pending_ones_name_the_host() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let old = Record {
        label: Some("old".to_owned()),
        ..made_for(1, LINUX_ARM, "pending", Some("agentspace"), 300)
    };
    let newer = lease(2, LINUX_ARM, "pending", Some("#0660-win-11"), 200);
    let none = lease(3, LINUX_ARM, "pending", None, 100);
    // A `ready` lease that has expired, or that is on another host, is none.
    let mut expired = lease(4, LINUX_ARM, "ready", Some("expired"), 50);
    expired.expires_at = Some(format_time(NOW));
    let elsewhere = lease(5, WINDOWS, "ready", Some("elsewhere"), 50);
    let released = lease(6, LINUX_ARM, "released", Some("released"), 50);
    let want = Some((
        "agentspace".to_owned(),
        "architect - #0660-win-11".to_owned(),
    ));
    let mut all = [old, newer, none, expired, elsewhere, released];
    for _ in 0..2 {
        home.leases(&all);
        assert_eq!(home.parts_in(LINUX_ARM, Some(&home.state())), want);
        all.reverse();
    }
}

/// Another host's `pending` lease names it alone.
#[test]
fn a_pending_lease_on_another_host_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM, WINDOWS]);
    home.leases(&[lease(1, WINDOWS, "pending", Some("#0660-win-11"), 60)]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect"));
    assert_eq!(
        home.part(WINDOWS).as_deref(),
        Some("gpu-desktop - #0660-win-11")
    );
}

/// A stored `ready` lease is expired from its `expires_at`, to the second.
#[test]
fn an_expired_leases_label_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    for (expires, last) in [
        (-60, "architect"),
        (0, "architect"),
        (1, "architect - #0553"),
    ] {
        let mut l = lease(1, LINUX_ARM, "ready", Some("#0553"), 300);
        l.expires_at = Some(format_time(NOW + expires));
        home.leases(&[l]);
        assert_eq!(home.part(LINUX_ARM).as_deref(), Some(last), "{expires}");
    }
}

#[test]
fn a_released_leases_label_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let released = lease(2, LINUX_ARM, "released", Some("released"), 60);
    home.leases(std::slice::from_ref(&released));
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect"));
    home.leases(&[lease(1, LINUX_ARM, "ready", Some("ready"), 300), released]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect - ready"));
}

#[test]
fn an_unsatisfiable_leases_label_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    home.leases(&[lease(1, LINUX_ARM, "unsatisfiable", Some("#0553"), 60)]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect"));
}

/// Each platform's host is named by its own leases, though the other's lease is the newer.
#[test]
fn another_platforms_label_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM, WINDOWS, LINUX_AMD]);
    home.leases(&[
        lease(1, LINUX_ARM, "ready", Some("arm"), 300),
        lease(2, WINDOWS, "ready", Some("win"), 60),
    ]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect - arm"));
    assert_eq!(home.part(WINDOWS).as_deref(), Some("gpu-desktop - win"));
    assert_eq!(home.part(LINUX_AMD).as_deref(), Some("architect-amd64"));
}

#[test]
fn another_projects_label_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let mut other = lease(1, LINUX_ARM, "ready", Some("other"), 60);
    other.project = "demo".to_owned();
    home.leases(&[other]);
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect"));
}

/// A lease of another driver is on another host. One with no driver, as a v0 record, is on this one.
#[test]
fn another_drivers_label_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    for (driver, last) in [(Some("other"), "architect"), (None, "architect - #0553")] {
        let mut l = lease(1, LINUX_ARM, "ready", Some("#0553"), 60);
        l.driver = driver.map(str::to_owned);
        home.leases(&[l]);
        assert_eq!(home.part(LINUX_ARM).as_deref(), Some(last), "{driver:?}");
    }
}

/// The label still follows the hostname when the project list is missing, unreadable or incomplete.
#[test]
fn a_label_follows_the_hostname_without_a_project_entry() {
    for list in [
        None,
        Some("{not json"),
        Some(r#"{"version":0,"projects":[]}"#),
    ] {
        let home = Home::new();
        if let Some(list) = list {
            home.put("projects.json", list);
        }
        home.leases(&[lease(1, LINUX_ARM, "ready", Some("#0553"), 60)]);
        assert_eq!(
            home.part(LINUX_ARM).as_deref(),
            Some("architect - #0553"),
            "{list:?}"
        );
    }
}

/// Unreadable leases may hold a label or a project. Only the other tag is safe to set.
#[test]
fn leases_that_cannot_be_read_leave_the_name_and_set_the_other_tag_alone() {
    let good = lease(1, LINUX_ARM, "ready", Some("#0553"), 60);
    let bytes = serialize(&StateFile { leases: vec![good] }).unwrap();
    let good = String::from_utf8(bytes).unwrap();
    let spoil: [(&str, Put<'_>); 4] = [
        ("Not JSON", &|h| h.put("leases.json", "{not json")),
        ("Cut short", &|h| {
            h.put("leases.json", &good[..good.len() / 2]);
        }),
        ("A label out of its form", &|h| {
            h.put("leases.json", &good.replace("#0553", "#553"));
        }),
        ("A folder", &|h| {
            fs::create_dir(h.state().join("leases.json")).unwrap();
        }),
    ];
    for (what, spoil) in spoil {
        let home = Home::new();
        home.list(&[LINUX_ARM]);
        home.hosts(&[(LINUX_ARM, Some(&instance(7)), None)]);
        spoil(&home);
        let aws = AwsStandIn::works(&home.path().join("aws"));
        assert_eq!(home.name(LINUX_ARM, &aws, BOUND), Ok(()), "{what}");
        assert_eq!(aws.starts(), 1, "{what}");
        assert_eq!(aws.args(), call("us-east-2", &instance(7), None), "{what}");
    }
    // A state folder that cannot be used, and one that is a file.
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    assert_eq!(home.part_in(LINUX_ARM, None), None);
    let file = home.state().join("projects.json");
    assert_eq!(home.part_in(LINUX_ARM, Some(&file)), None);
}

/// Without leases the hostname stands alone.
#[test]
fn a_missing_lease_state_file_or_folder_is_no_lease() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let nowhere = home.path().join("no-such").join("folder");
    for state in [home.state(), nowhere] {
        assert_eq!(
            home.part_in(LINUX_ARM, Some(&state)).as_deref(),
            Some("architect")
        );
        assert!(!state.join("leases.lock").exists());
    }
    assert!(!home.path().join("no-such").exists());
}

/// The leases are read while another command holds `leases.lock`, with no wait for it.
#[test]
fn a_held_lease_state_lock_is_not_waited_for() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    home.leases(&[lease(1, LINUX_ARM, "ready", Some("#0553"), 60)]);
    let _held = agentspace_state::lock(&home.state()).unwrap();
    let began = Instant::now();
    assert_eq!(home.part(LINUX_ARM).as_deref(), Some("architect - #0553"));
    // A lock that is waited for is waited for 30 seconds.
    assert!(began.elapsed() < Duration::from_secs(15));
}

// ---- Whom a lease says the host is for (D248) ----------------------------------------------------

/// [`lease`], with `for` in the label's place.
fn made_for(n: u8, platform: &str, state: &str, whom: Option<&str>, age: i64) -> Record {
    Record {
        for_project: whom.map(str::to_owned),
        ..lease(n, platform, state, None, age)
    }
}

/// `for` stands in the project's place in the whole call, on a host of each system, and the instance and
/// the region are its own project's as before.
#[test]
fn a_ready_leases_for_is_in_the_call_and_the_hosts_own_project_without_one() {
    for (platform, system) in [
        (LINUX_ARM, "Linux/arm64 - architect"),
        (WINDOWS, "Win/amd64 - gpu-desktop"),
    ] {
        for (whom, label, name) in [
            (
                Some("agentspace"),
                Some("#0660-win-11"),
                "agentspace - SYSTEM - #0660-win-11",
            ),
            (Some("agentspace"), None, "agentspace - SYSTEM"),
            (None, Some("#0660-win-11"), "swim - SYSTEM - #0660-win-11"),
            (None, None, "swim - SYSTEM"),
        ] {
            let home = Home::new();
            home.list(&[platform]);
            home.hosts(&[(platform, Some(&instance(7)), None)]);
            let mut l = made_for(1, platform, "ready", whom, 60);
            l.label = label.map(str::to_owned);
            home.leases(&[l]);
            let aws = AwsStandIn::works(&home.path().join("aws"));
            assert_eq!(home.name(platform, &aws, BOUND), Ok(()));
            assert_eq!(aws.starts(), 1);
            let name = format!("agentspace - project: {}", name.replace("SYSTEM", system));
            assert_eq!(aws.args(), call("us-east-2", &instance(7), Some(&name)));
        }
    }
}

/// The newest `ready` lease that has one says it, wherever it stands in the file, and a newer one without
/// it takes nothing from it.
#[test]
fn the_newest_ready_lease_with_a_for_says_whom_the_host_is_for() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let old = made_for(1, LINUX_ARM, "ready", Some("old"), 300);
    let newer = made_for(2, LINUX_ARM, "ready", Some("newer"), 200);
    let none = made_for(3, LINUX_ARM, "ready", None, 100);
    for order in [
        [&old, &newer, &none],
        [&newer, &old, &none],
        [&none, &newer, &old],
        [&none, &old, &newer],
    ] {
        home.leases(&order.map(Clone::clone));
        assert_eq!(home.whom(LINUX_ARM).as_deref(), Some("newer"));
    }
}

#[test]
fn of_two_leases_of_one_second_the_later_in_the_file_says_whom_the_host_is_for() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let a = made_for(1, LINUX_ARM, "ready", Some("a"), 60);
    let b = made_for(2, LINUX_ARM, "ready", Some("b"), 60);
    home.leases(&[a.clone(), b.clone()]);
    assert_eq!(home.whom(LINUX_ARM).as_deref(), Some("b"));
    home.leases(&[b, a]);
    assert_eq!(home.whom(LINUX_ARM).as_deref(), Some("a"));
}

/// Each of the two is picked on its own: a newer lease that says one takes nothing from an older one's
/// other, whichever of them is the newer.
#[test]
fn a_for_and_a_label_of_two_leases_are_each_picked_on_its_own() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    for (whom_age, label_age) in [(300, 60), (60, 300)] {
        home.leases(&[
            made_for(1, LINUX_ARM, "ready", Some("agentspace"), whom_age),
            lease(2, LINUX_ARM, "ready", Some("#0660-win-11"), label_age),
        ]);
        assert_eq!(
            home.parts_in(LINUX_ARM, Some(&home.state())),
            Some((
                "agentspace".to_owned(),
                "architect - #0660-win-11".to_owned()
            )),
            "{whom_age} {label_age}"
        );
    }
}

/// A `pending` lease's is not used beside a `ready` one, though it is the newer.
#[test]
fn a_pending_leases_for_is_not_used_beside_a_ready_lease() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let pending = made_for(2, LINUX_ARM, "pending", Some("pending"), 60);
    for (whom, want) in [(Some("ready"), "ready"), (None, "swim")] {
        let ready = made_for(1, LINUX_ARM, "ready", whom, 300);
        home.leases(&[ready, pending.clone()]);
        assert_eq!(home.whom(LINUX_ARM).as_deref(), Some(want));
    }
}

/// D248 V5: a host in use by a lease that says neither is not named by one that waits and says both.
#[test]
fn a_ready_lease_that_says_neither_keeps_a_waiting_one_from_naming_the_host() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let ready = lease(1, LINUX_ARM, "ready", None, 300);
    let waiting = Record {
        label: Some("#0660-win-11".to_owned()),
        ..made_for(2, LINUX_ARM, "pending", Some("agentspace"), 60)
    };
    let named = |leases: &[Record]| {
        home.leases(leases);
        home.parts_in(LINUX_ARM, Some(&home.state()))
    };
    let own = Some(("swim".to_owned(), "architect".to_owned()));
    assert_eq!(named(&[ready, waiting.clone()]), own);
    // Without the lease that is `ready`, both are taken.
    let said = Some((
        "agentspace".to_owned(),
        "architect - #0660-win-11".to_owned(),
    ));
    assert_eq!(named(&[waiting]), said);
}

/// A stored `ready` lease is expired from its `expires_at`, to the second.
#[test]
fn an_expired_leases_for_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    for (expires, want) in [(-60, "swim"), (0, "swim"), (1, "agentspace")] {
        let mut l = made_for(1, LINUX_ARM, "ready", Some("agentspace"), 300);
        l.expires_at = Some(format_time(NOW + expires));
        home.leases(&[l]);
        assert_eq!(home.whom(LINUX_ARM).as_deref(), Some(want), "{expires}");
    }
}

#[test]
fn a_released_or_unsatisfiable_leases_for_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    for state in ["released", "unsatisfiable"] {
        let ended = made_for(2, LINUX_ARM, state, Some("ended"), 60);
        home.leases(std::slice::from_ref(&ended));
        assert_eq!(home.whom(LINUX_ARM).as_deref(), Some("swim"), "{state}");
        let ready = made_for(1, LINUX_ARM, "ready", Some("ready"), 300);
        home.leases(&[ready, ended]);
        assert_eq!(home.whom(LINUX_ARM).as_deref(), Some("ready"), "{state}");
    }
}

/// Another platform's, another project's and another driver's lease is on another host. One with no
/// driver, as a v0 record, is on this one.
#[test]
fn a_for_of_a_lease_on_another_host_is_not_used() {
    let home = Home::new();
    home.list(&[LINUX_ARM, WINDOWS]);
    let on = |change: &dyn Fn(&mut Record)| {
        let mut l = made_for(1, LINUX_ARM, "ready", Some("agentspace"), 60);
        change(&mut l);
        home.leases(&[l]);
        home.whom(LINUX_ARM)
    };
    let own = Some("swim".to_owned());
    assert_eq!(on(&|l| l.platform = WINDOWS.to_owned()), own);
    assert_eq!(home.whom(WINDOWS).as_deref(), Some("agentspace"));
    assert_eq!(on(&|l| l.project = "demo".to_owned()), own);
    // One that is another host's, for this one's project, says nothing here either.
    assert_eq!(on(&|l| l.driver = Some("other".to_owned())), own);
    assert_eq!(on(&|l| l.driver = None).as_deref(), Some("agentspace"));
}

/// Even with no project list a lease can supply the project without a label.
#[test]
fn a_for_without_a_label_keeps_the_hostname_even_without_a_project_list() {
    let home = Home::new();
    home.hosts(&[(LINUX_ARM, Some(&instance(7)), None)]);
    let mut l = made_for(1, LINUX_ARM, "ready", Some("agentspace"), 60);
    home.leases(std::slice::from_ref(&l));
    let aws = AwsStandIn::works(&home.path().join("aws"));
    assert_eq!(home.name(LINUX_ARM, &aws, BOUND), Ok(()));
    assert_eq!(aws.starts(), 1);
    let expected = "agentspace - project: agentspace - Linux/arm64 - architect";
    assert!(aws.args() == call("us-east-2", &instance(7), Some(expected)));
    // A label follows the hostname.
    l.label = Some("#0660-win-11".to_owned());
    home.leases(&[l]);
    assert_eq!(
        home.parts_in(LINUX_ARM, Some(&home.state())),
        Some((
            "agentspace".to_owned(),
            "architect - #0660-win-11".to_owned()
        ))
    );
}

/// Leases with a `for` out of its form cannot be read, and leave the `Name` as it is.
#[test]
fn a_for_out_of_its_form_leaves_the_name() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    let leases = vec![made_for(1, LINUX_ARM, "ready", Some("agentspace"), 60)];
    let bytes = serialize(&StateFile { leases }).unwrap();
    let text = String::from_utf8(bytes).unwrap();
    home.put("leases.json", &text);
    assert_eq!(home.whom(LINUX_ARM).as_deref(), Some("agentspace"));
    home.put(
        "leases.json",
        &text.replace("\"for\":\"agentspace\"", "\"for\":\"Agentspace\""),
    );
    assert_eq!(home.whom(LINUX_ARM), None);
}

// ---- The call ------------------------------------------------------------------------------------

/// One call, whole, on a host of each system.
#[test]
fn a_host_is_named_by_one_call() {
    for (platform, name) in [
        (
            WINDOWS,
            "agentspace - project: swim - Win/amd64 - gpu-desktop",
        ),
        (
            LINUX_ARM,
            "agentspace - project: swim - Linux/arm64 - architect",
        ),
    ] {
        let home = Home::new();
        home.list(&[platform]);
        home.hosts(&[(platform, Some(&instance(7)), None)]);
        let aws = AwsStandIn::works(&home.path().join("aws"));
        assert_eq!(home.name(platform, &aws, BOUND), Ok(()));
        assert_eq!(aws.starts(), 1);
        assert_eq!(aws.args(), call("us-east-2", &instance(7), Some(name)));
    }
}

/// Each platform's original hostname goes to its own instance.
#[test]
fn two_platforms_of_one_project_name_their_own_instances() {
    let home = Home::new();
    home.list(&[LINUX_ARM, WINDOWS]);
    // The registry has them in the other order, which says nothing.
    home.hosts(&[
        (WINDOWS, Some(&instance(2)), None),
        (LINUX_ARM, Some(&instance(1)), None),
    ]);
    for (platform, n, name) in [
        (
            LINUX_ARM,
            1,
            "agentspace - project: swim - Linux/arm64 - architect",
        ),
        (
            WINDOWS,
            2,
            "agentspace - project: swim - Win/amd64 - gpu-desktop",
        ),
    ] {
        let aws = AwsStandIn::works(&home.path().join(format!("aws-{n}")));
        assert_eq!(home.name(platform, &aws, BOUND), Ok(()));
        assert_eq!(aws.args(), call("us-east-2", &instance(n), Some(name)));
    }
}

/// A gap in the listed platforms has no effect on the hostname.
#[test]
fn a_missing_host_on_a_listed_platform_changes_no_name() {
    let home = Home::new();
    home.list(&[LINUX_ARM, LINUX_AMD, WINDOWS]);
    home.hosts(&[
        (LINUX_ARM, Some(&instance(1)), None),
        (WINDOWS, Some(&instance(3)), None),
    ]);
    let aws = AwsStandIn::works(&home.path().join("aws"));
    assert_eq!(home.name(WINDOWS, &aws, BOUND), Ok(()));
    assert_eq!(
        aws.args(),
        call(
            "us-east-2",
            &instance(3),
            Some("agentspace - project: swim - Win/amd64 - gpu-desktop")
        )
    );
}

/// H8. Without a readable project entry, both tags are still set.
#[test]
fn a_host_with_no_project_entry_gets_both_tags() {
    let lists: [(&str, Option<&str>); 4] = [
        ("No list", None),
        ("A list that is not JSON", Some("{not json")),
        (
            "Another project",
            Some(r#"{"version":0,"projects":[{"name":"other","approved":"2026-11-20"}]}"#),
        ),
        (
            "Another platform",
            Some(
                r#"{"version":0,"projects":[{"name":"swim","approved":"2026-11-20","platforms":[{"platform":"linux/amd64","approved":"2026-11-20"}]}]}"#,
            ),
        ),
    ];
    for (what, list) in lists {
        let home = Home::new();
        if let Some(list) = list {
            home.put("projects.json", list);
        }
        home.hosts(&[(LINUX_ARM, Some(&instance(7)), None)]);
        let aws = AwsStandIn::works(&home.path().join("aws"));
        assert_eq!(home.name(LINUX_ARM, &aws, BOUND), Ok(()), "{what}");
        assert_eq!(aws.starts(), 1, "{what}");
        let name = "agentspace - project: swim - Linux/arm64 - architect";
        assert!(
            aws.args() == call("us-east-2", &instance(7), Some(name)),
            "{what}"
        );
    }
}

/// A host outside the default region is named in its own, its record's.
#[test]
fn the_call_is_made_in_the_hosts_own_region() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    home.hosts(&[(LINUX_ARM, Some(&instance(7)), Some("us-east-1"))]);
    let aws = AwsStandIn::works(&home.path().join("aws"));
    assert_eq!(home.name(LINUX_ARM, &aws, BOUND), Ok(()));
    assert_eq!(
        aws.args(),
        call(
            "us-east-1",
            &instance(7),
            Some("agentspace - project: swim - Linux/arm64 - architect")
        )
    );
}

/// What a case puts into its home.
type Put<'a> = &'a dyn Fn(&Home);

/// A host whose instance is not in the registry is not named, and no call is made.
#[test]
fn a_host_whose_instance_is_not_known_is_not_named_and_makes_no_call() {
    let registries: [(&str, Put<'_>); 4] = [
        ("No registry", &|_| {}),
        ("A registry that is not JSON", &|h| {
            h.put("hosts.json", "{not json");
        }),
        ("A host of another platform", &|h| {
            h.hosts(&[(WINDOWS, Some(&instance(7)), None)]);
        }),
        ("A record with no instance", &|h| {
            h.hosts(&[(LINUX_ARM, None, None)]);
        }),
    ];
    for (what, put) in registries {
        let home = Home::new();
        home.list(&[LINUX_ARM]);
        put(&home);
        let aws = AwsStandIn::works(&home.path().join("aws"));
        assert_eq!(
            home.name(LINUX_ARM, &aws, BOUND),
            Err(NotNamed::NotKnown),
            "{what}"
        );
        assert_eq!(aws.starts(), 0, "{what}");
    }
    let dir = tempfile::tempdir().unwrap();
    let aws = AwsStandIn::works(&dir.path().join("aws"));
    assert_eq!(
        name_with(None, LINUX_ARM, aws.value(), BOUND),
        Err(NotNamed::NotKnown)
    );
    assert_eq!(aws.starts(), 0, "No home");
}

/// Naming a host writes nothing in the home, and takes no lock of the registry's or of the leases'.
#[test]
fn naming_a_host_writes_no_file() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    home.hosts(&[(LINUX_ARM, Some(&instance(7)), None)]);
    let key = HostKey::new("swim", LINUX_ARM);
    let made = tagging(&Named {
        home: Some(home.path()),
        state_dir: Some(&home.state()),
        now: NOW,
        key: &key,
    })
    .unwrap();
    assert_eq!(made.region, "us-east-2");
    let mut names: Vec<_> = fs::read_dir(home.path().join(".agentspace"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["hosts.json", "projects.json"]);
}

// ---- A call that fails ---------------------------------------------------------------------------

/// A home whose host can be named.
fn ready() -> Home {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    home.hosts(&[(LINUX_ARM, Some(&instance(7)), None)]);
    home
}

#[test]
fn a_call_that_fails_is_a_sign_in_that_has_expired_or_a_refusal() {
    for (code, say, want) in [
        (255, EXPIRED, NotNamed::SignInExpired),
        (
            254,
            "An error occurred (UnauthorizedOperation) when calling the CreateTags operation: You \
             are not authorized to perform this operation.\n",
            NotNamed::Refused,
        ),
        (1, "", NotNamed::Refused),
    ] {
        let home = ready();
        let aws = AwsStandIn::failing(&home.path().join("aws"), code, say);
        assert_eq!(home.name(LINUX_ARM, &aws, BOUND), Err(want), "{code}");
        assert_eq!(aws.starts(), 1, "One call, and no second try");
    }
}

#[test]
fn an_aws_cli_that_is_not_there_is_one_that_could_not_be_started() {
    let home = ready();
    let nothing = home.path().join("no-such-aws").into_os_string();
    assert_eq!(
        name_with(Some(home.path()), LINUX_ARM, nothing, BOUND),
        Err(NotNamed::NotStarted)
    );
}

/// The program's bound is 10 seconds, half the sign-in check's (D210 Y5).
#[test]
fn the_bound_is_10_seconds() {
    assert_eq!(BOUND, Duration::from_secs(10));
}

/// The bound of the test below, and well under the time the stand-in takes to end by itself.
#[cfg(unix)]
const SHORT_AND_SOON: (Duration, Duration) = (Duration::from_secs(2), Duration::from_secs(8));
#[cfg(windows)]
const SHORT_AND_SOON: (Duration, Duration) = (Duration::from_secs(5), Duration::from_secs(10));

/// A call that hangs is ended at the bound, and what it had said by then is not its reason.
#[test]
fn a_call_that_hangs_is_ended_at_the_bound() {
    let (short, soon) = SHORT_AND_SOON;
    let home = ready();
    let aws = AwsStandIn::hanging(&home.path().join("aws"), EXPIRED);
    let began = Instant::now();
    let answer = home.name(LINUX_ARM, &aws, short);
    let took = began.elapsed();
    assert_eq!(answer, Err(NotNamed::NoAnswer));
    assert!(took >= short, "It had its whole bound");
    assert!(took < soon, "It took {took:?}");
    #[cfg(target_os = "linux")]
    {
        let pid = aws.pid().expect("The stand-in recorded its process");
        assert!(
            !Path::new(&format!("/proc/{pid}")).exists(),
            "The call was ended"
        );
    }
}

// ---- What is said of it --------------------------------------------------------------------------

/// The operator's reasons, exactly.
#[test]
fn the_operators_reasons_are_agentspaces_own_words() {
    for (why, text) in [
        (NotNamed::NotKnown, "the instance is not known"),
        (NotNamed::NotStarted, "the AWS CLI could not be started"),
        (NotNamed::NoAnswer, "there was no answer within 10 seconds"),
        (NotNamed::SignInExpired, "the AWS sign-in has expired"),
        (NotNamed::Refused, "AWS refused the call"),
    ] {
        assert_eq!(why.text(), text);
    }
}

/// The lease CLI's line, exactly, for each reason: it says the lease is ready, and names no backend.
#[test]
fn the_lease_clis_warning_says_the_lease_is_ready_and_names_no_backend() {
    for (why, text) in [
        (NotNamed::NotKnown, "the host is not known"),
        (
            NotNamed::NotStarted,
            "the program that sets it could not be started",
        ),
        (NotNamed::NoAnswer, "there was no answer within 10 seconds"),
        (NotNamed::SignInExpired, "the sign-in has expired"),
        (NotNamed::Refused, "the call that sets it was refused"),
    ] {
        let line = create_warning(why);
        assert_eq!(
            line,
            format!(
                "agentspace lease create: warning: The lease is ready, but its host's name in the \
                 console could not be set: {text}. The next lease made ready on that host sets it."
            )
        );
        for backend in ["AWS", "EC2", "Amazon"] {
            assert!(!line.contains(backend), "{line}");
        }
    }
}

include!("common/named_host_console.rs");
