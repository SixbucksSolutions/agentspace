//! The two tags that name a host in the EC2 console, against stand-ins for the AWS CLI in throwaway
//! folders (docs/operator.md, "The host's name in the EC2 console"; D210; E1.15-T02-S14, #0585).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **No test here can reach AWS:** every call's variables name a stand-in in the test's own folder, or a
//! file that is not there, in `AGENTSPACE_AWS_CMD`. The stand-in is the lease CLI's own. Every
//! instance here is made up.

#[path = "../../agentspace-cli/tests/common/aws_stand_in.rs"]
mod aws_stand_in;

use agentspace_driver_ec2::console_name::{
    BOUND, Named, NotNamed, create_warning, form, last_part, name_within, tag_args, tagging,
};
use agentspace_hosts::HostKey;
use aws_stand_in::{AWS_VAR, AwsStandIn, EXPIRED};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

const LINUX_ARM: &str = "linux/arm64";
const LINUX_AMD: &str = "linux/amd64";
const WINDOWS: &str = "windows/amd64";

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
    let host = Named {
        home,
        state_dir: None,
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
            form("swim", platform, "host-001").as_deref(),
            Some(format!("agentspace - project: swim - {system} - host-001").as_str())
        );
    }
}

/// No host has a platform of another system, and none is given a name.
#[test]
fn a_platform_of_neither_system_has_no_name() {
    for platform in ["darwin/arm64", "linux", ""] {
        assert_eq!(form("swim", platform, "host-001"), None, "{platform}");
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

/// The last part is the number of the project's stable alias on the platform: its place in the list.
#[test]
fn the_last_part_is_the_platforms_place_in_the_projects_entry() {
    let home = Home::new();
    home.list(&[WINDOWS, LINUX_ARM]);
    let part = |platform: &str| {
        let key = HostKey::new("swim", platform);
        last_part(&Named {
            home: Some(home.path()),
            state_dir: None,
            key: &key,
        })
    };
    assert_eq!(part(WINDOWS).as_deref(), Some("host-001"));
    assert_eq!(part(LINUX_ARM).as_deref(), Some("host-002"));
    assert_eq!(part(LINUX_AMD), None);
}

// ---- The call ------------------------------------------------------------------------------------

/// One call, whole, on a host of each system.
#[test]
fn a_host_is_named_by_one_call() {
    for (platform, name) in [
        (WINDOWS, "agentspace - project: swim - Win/amd64 - host-001"),
        (
            LINUX_ARM,
            "agentspace - project: swim - Linux/arm64 - host-001",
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

/// D210 Y2: a project with a host on two platforms has 001 and 002, each on its own instance.
#[test]
fn two_platforms_of_one_project_are_001_and_002_on_their_own_instances() {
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
            "agentspace - project: swim - Linux/arm64 - host-001",
        ),
        (
            WINDOWS,
            2,
            "agentspace - project: swim - Win/amd64 - host-002",
        ),
    ] {
        let aws = AwsStandIn::works(&home.path().join(format!("aws-{n}")));
        assert_eq!(home.name(platform, &aws, BOUND), Ok(()));
        assert_eq!(aws.args(), call("us-east-2", &instance(n), Some(name)));
    }
}

/// The number is the platform's place in the list, not the host's place among the hosts there are: with
/// no host on the second platform, the third's is still 003.
#[test]
fn a_third_platform_is_003_though_the_second_has_no_host() {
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
            Some("agentspace - project: swim - Win/amd64 - host-003")
        )
    );
}

/// D210 Y2: with no number to be had, the host keeps the `Name` it has, and gets the other tag.
#[test]
fn a_host_with_no_number_gets_the_other_tag_alone() {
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
        assert_eq!(aws.args(), call("us-east-2", &instance(7), None), "{what}");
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
            Some("agentspace - project: swim - Linux/arm64 - host-001")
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

/// Naming a host writes nothing in the home, and needs no lock of the registry's.
#[test]
fn naming_a_host_writes_no_file() {
    let home = Home::new();
    home.list(&[LINUX_ARM]);
    home.hosts(&[(LINUX_ARM, Some(&instance(7)), None)]);
    let key = HostKey::new("swim", LINUX_ARM);
    let made = tagging(&Named {
        home: Some(home.path()),
        state_dir: None,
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
