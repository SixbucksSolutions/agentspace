//! The guard calls AWS in each host's own region (D183 R2, D184 L4; E1.11-T01-S01, card #0493): one
//! `describe-instances` for each region the registry holds a host in, in the order each region first
//! appears there and naming that region's hosts alone, and every stop and every horizon send in the
//! region of the host it is for.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. A record with no `region` member, and one
//! naming `us-east-2`, are in `us-east-2`.
//!
//! Every run goes through a stand-in `Aws` that records each call with its region, a stand-in `Say`
//! and a throwaway home. No test calls real AWS, and none sets a process variable. The hosts are
//! Linux hosts, whose platform rows the guard has on every system, so these cases run on Linux and
//! on Windows alike.

use std::cell::RefCell;
use std::path::PathBuf;

use agentspace_guard::{Input, Report, run};
use agentspace_operator_api::{Aws, AwsError, Call, CallerLine, Context, Failure, Mode, Say};
use serde_json::{Value, json};

const DEFAULT: &str = "us-east-2";
const EU: &str = "eu-west-3";
const AP: &str = "ap-south-2";

const BOX_ID: &str = "i-0123456789abcdef0";
const ARM_ID: &str = "i-0123456789abcdef1";
const AMD_ID: &str = "i-0123456789abcdef2";
const ORCHARD_ID: &str = "i-0123456789abcdef3";

/// 2026-11-22T20:00:00Z, and a launch two days before it: long past the guard's grace.
const NOW: i64 = 1_795_377_600;
const LONG_AGO: &str = "2026-11-20T00:00:00+00:00";

// ---------------------------------------------------------------------------------------------
// The stand-ins.
// ---------------------------------------------------------------------------------------------

/// One call as the guard made it, with the region it was made in.
#[derive(Debug, Clone)]
struct Rec {
    region: String,
    service: String,
    operation: String,
    args: Vec<String>,
}

impl Rec {
    fn key(&self) -> String {
        format!("{} {}", self.service, self.operation)
    }

    /// The instance ID of a stop or a send: the argument after `--instance-ids`.
    fn instance(&self) -> Option<&str> {
        let at = self.args.iter().position(|a| a == "--instance-ids")?;
        self.args.get(at + 1).map(String::as_str)
    }

    /// The IDs of a describe: the filter's `Values`.
    fn described(&self) -> Vec<String> {
        let filter = self.args.get(1).map(String::as_str).unwrap_or_default();
        let mut ids: Vec<String> = filter
            .strip_prefix("Name=instance-id,Values=")
            .unwrap_or_default()
            .split(',')
            .map(str::to_string)
            .collect();
        ids.sort();
        ids
    }
}

/// Answers a `describe-instances` with each ID of its filter running since long ago, a stack read
/// with `NEW_ID`, and every other call with `null`; and records each call with its region. A
/// `describe-instances` in the region `fail_describe_in` names fails instead, as the CLI's own
/// error.
struct FakeAws {
    calls: RefCell<Vec<Rec>>,
    fail_describe_in: RefCell<Option<&'static str>>,
}

const NEW_ID: &str = "i-0123456789abcdef9";

impl Aws for FakeAws {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        let rec = Rec {
            region: call.region.to_string(),
            service: call.service.to_string(),
            operation: call.operation.to_string(),
            args: call.args.iter().map(|a| a.to_string()).collect(),
        };
        if rec.key() == "ec2 describe-instances"
            && *self.fail_describe_in.borrow() == Some(rec.region.as_str())
        {
            self.calls.borrow_mut().push(rec);
            return Err(AwsError::Failed("An error occurred (Unavailable)".into()));
        }
        let answer = match rec.key().as_str() {
            "ec2 describe-instances" => {
                let instances: Vec<Value> = rec
                    .described()
                    .iter()
                    .map(|id| {
                        json!({"InstanceId": id, "State": {"Name": "running"}, "LaunchTime": LONG_AGO})
                    })
                    .collect();
                json!({"Reservations": [{"Instances": instances}]})
            }
            "cloudformation describe-stacks" => json!({"Stacks": [{"Outputs": [
                {"OutputKey": "InstanceId", "OutputValue": NEW_ID}
            ]}]}),
            "ssm send-command" => {
                json!({"Command": {"CommandId": "00000000-0000-0000-0000-000000000000"}})
            }
            "ssm get-command-invocation" => json!({"Status": "Success"}),
            _ => json!({}),
        };
        self.calls.borrow_mut().push(rec);
        Ok(answer)
    }
}

struct FakeSay;

impl Say for FakeSay {
    fn mode(&self) -> Mode {
        Mode::Person
    }
    fn progress(&self, _person: &str, _caller: Option<CallerLine>) {}
    fn warning(&self, _person: &str) {}
    fn detail(&self, _text: &str) {}
}

/// A throwaway home holding the registry and the lease state file.
struct World {
    home: tempfile::TempDir,
    aws: FakeAws,
}

impl World {
    fn new(hosts: &[String], leases: &[String]) -> World {
        let home = tempfile::tempdir().unwrap();
        let state = home.path().join(".agentspace");
        std::fs::create_dir_all(&state).unwrap();
        std::fs::write(
            state.join("hosts.json"),
            format!("{{\"version\":0,\"hosts\":[{}]}}\n", hosts.join(",")),
        )
        .unwrap();
        std::fs::write(
            state.join("leases.json"),
            format!("{{\"version\":0,\"leases\":[{}]}}\n", leases.join(",")),
        )
        .unwrap();
        World {
            home,
            aws: FakeAws {
                calls: RefCell::default(),
                fail_describe_in: RefCell::default(),
            },
        }
    }

    fn run(&self) -> Result<Report, Failure> {
        let ctx = Context {
            home: self.home.path().to_path_buf(),
            local_app_data: None,
            system_root: PathBuf::from("system"),
            nested: false,
        };
        let state_dir = self.home.path().join(".agentspace");
        run(
            &Input {
                ctx: &ctx,
                state_dir: &state_dir,
                now: NOW,
            },
            &FakeSay,
            &self.aws,
        )
    }

    fn run_ok(&self) -> Report {
        match self.run() {
            Ok(report) => report,
            Err(failure) => panic!(
                "The run failed: {}",
                failure
                    .message
                    .replace(&self.home.path().display().to_string(), "<home>")
            ),
        }
    }

    fn calls(&self) -> Vec<Rec> {
        self.aws.calls.borrow().clone()
    }

    fn calls_of(&self, key: &str) -> Vec<Rec> {
        self.calls()
            .into_iter()
            .filter(|c| c.key() == key)
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Records.
// ---------------------------------------------------------------------------------------------

/// A `ready` host record as state.md writes it: `platform` after `project` when it is not
/// `linux/arm64`, then `region` when given.
fn host(project: &str, platform: &str, region: Option<&str>, id: Option<&str>) -> String {
    let mut r = format!("{{\"project\":\"{project}\"");
    let stack = if platform == "linux/arm64" {
        format!("agentspace-host-{project}")
    } else {
        r.push_str(&format!(",\"platform\":\"{platform}\""));
        format!("agentspace-{}-host-{project}", platform.replace('/', "-"))
    };
    if let Some(region) = region {
        r.push_str(&format!(",\"region\":\"{region}\""));
    }
    r.push_str(&format!(",\"stack\":\"{stack}\",\"state\":\"ready\""));
    if let Some(id) = id {
        r.push_str(&format!(",\"instance_id\":\"{id}\""));
    }
    r.push('}');
    r
}

/// A live `ready` lease of `project` on `linux/arm64`, until 11pm that day.
fn live_lease(project: &str, n: u32) -> String {
    format!(
        "{{\"id\":\"00000000-0000-4000-8000-{n:012x}\",\"project\":\"{project}\",\"state\":\"ready\",\"platform\":\"linux/arm64\",\"profile\":\"agent-linux\",\"size\":\"m\",\"ttl_seconds\":28800,\"created_at\":\"2026-11-20T00:00:00Z\",\"expires_at\":\"2026-11-22T23:00:00Z\",\"ssh\":{{\"host_alias\":\"agentspace-{project}-00000000\",\"user\":\"ubuntu\"}}}}"
    )
}

/// Four hosts in the registry's order, in three regions: swimcoach's with no region, agentspace's
/// `linux/arm64` host in `eu-west-3`, its `linux/amd64` host naming `us-east-2` and orchard's in
/// `ap-south-2`.
fn four_hosts() -> Vec<String> {
    vec![
        host("swimcoach", "linux/arm64", None, Some(BOX_ID)),
        host("agentspace", "linux/arm64", Some(EU), Some(ARM_ID)),
        host("agentspace", "linux/amd64", Some(DEFAULT), Some(AMD_ID)),
        host("orchard", "linux/arm64", Some(AP), Some(ORCHARD_ID)),
    ]
}

fn region_of(id: &str) -> &'static str {
    match id {
        ARM_ID => EU,
        ORCHARD_ID => AP,
        _ => DEFAULT,
    }
}

// ---------------------------------------------------------------------------------------------
// The calls.
// ---------------------------------------------------------------------------------------------

#[test]
fn one_describe_a_region_in_the_order_each_first_appears_naming_that_regions_hosts_alone() {
    let w = World::new(&four_hosts(), &[]);
    w.run_ok();
    let describes: Vec<(String, Vec<String>)> = w
        .calls_of("ec2 describe-instances")
        .iter()
        .map(|c| (c.region.clone(), c.described()))
        .collect();
    assert_eq!(
        describes,
        [
            (
                DEFAULT.to_string(),
                vec![BOX_ID.to_string(), AMD_ID.to_string()]
            ),
            (EU.to_string(), vec![ARM_ID.to_string()]),
            (AP.to_string(), vec![ORCHARD_ID.to_string()]),
        ],
        "One describe a region, us-east-2 first for swimcoach's host with no region"
    );
}

#[test]
fn every_stop_is_in_the_region_of_the_host_it_stops() {
    let w = World::new(&four_hosts(), &[]);
    let report = w.run_ok();
    assert_eq!(report.hosts, 4);
    assert_eq!(report.running, 4);
    assert_eq!(report.stopped, 4, "No lease explains any of them");
    let stops = w.calls_of("ec2 stop-instances");
    let mut ids: Vec<&str> = stops.iter().filter_map(Rec::instance).collect();
    ids.sort_unstable();
    assert_eq!(ids, [BOX_ID, ARM_ID, AMD_ID, ORCHARD_ID]);
    for stop in &stops {
        let id = stop.instance().unwrap();
        assert_eq!(
            stop.region,
            region_of(id),
            "The stop of the host in {} names that region",
            region_of(id)
        );
    }
}

#[test]
fn a_horizon_is_sent_in_the_region_of_the_host_a_lease_explains() {
    // Agentspace's `linux/arm64` host, in eu-west-3, is explained by a live lease: it is sent its
    // horizon there and is not stopped; the others are stopped, each in its own region.
    let w = World::new(&four_hosts(), &[live_lease("agentspace", 1)]);
    let report = w.run_ok();
    assert_eq!((report.running, report.stopped), (4, 3));
    let sends = w.calls_of("ssm send-command");
    assert_eq!(sends.len(), 1, "One host is explained, so one send");
    assert_eq!(sends[0].instance(), Some(ARM_ID));
    assert_eq!(sends[0].region, EU, "The horizon goes to the host's region");
    for stop in w.calls_of("ec2 stop-instances") {
        assert_ne!(stop.instance(), Some(ARM_ID), "The explained host is kept");
        assert_eq!(stop.region, region_of(stop.instance().unwrap()));
    }
}

#[test]
fn no_call_names_a_region_that_no_host_is_in() {
    let w = World::new(&four_hosts(), &[live_lease("agentspace", 1)]);
    w.run_ok();
    let calls = w.calls();
    assert!(!calls.is_empty());
    for c in &calls {
        assert!(
            [DEFAULT, EU, AP].contains(&c.region.as_str()),
            "A {} call names a region no host is in",
            c.key()
        );
    }
}

#[test]
fn a_registry_with_no_region_in_it_makes_one_describe_in_us_east_2_and_every_call_there() {
    let w = World::new(
        &[
            host("swimcoach", "linux/arm64", None, Some(BOX_ID)),
            host("agentspace", "linux/amd64", Some(DEFAULT), Some(AMD_ID)),
        ],
        &[],
    );
    w.run_ok();
    let calls = w.calls();
    assert_eq!(w.calls_of("ec2 describe-instances").len(), 1);
    assert!(calls.len() >= 3, "A describe and two stops");
    for c in &calls {
        assert_eq!(c.region, DEFAULT, "A {} call", c.key());
    }
}

#[test]
fn a_registry_whose_only_host_is_elsewhere_never_calls_us_east_2() {
    let w = World::new(
        &[host("swimcoach", "linux/arm64", Some(EU), Some(BOX_ID))],
        &[],
    );
    w.run_ok();
    let calls = w.calls();
    assert_eq!(w.calls_of("ec2 describe-instances").len(), 1);
    assert!(calls.len() >= 2, "A describe and a stop");
    for c in &calls {
        assert_eq!(c.region, EU, "A {} call", c.key());
    }
}

#[test]
fn an_instance_id_read_from_a_stack_is_read_in_the_hosts_region() {
    let w = World::new(&[host("swimcoach", "linux/arm64", Some(EU), None)], &[]);
    w.run_ok();
    let stacks = w.calls_of("cloudformation describe-stacks");
    assert_eq!(stacks.len(), 1, "One stack is read");
    assert_eq!(stacks[0].region, EU);
    let describes = w.calls_of("ec2 describe-instances");
    assert_eq!(describes.len(), 1);
    assert_eq!(describes[0].region, EU);
    assert_eq!(describes[0].described(), [NEW_ID]);
}

#[test]
fn a_failed_describe_in_the_second_region_ends_the_run_with_no_stop_and_no_send_in_either() {
    // First us-east-2: swimcoach's host, which no lease explains and so would be stopped, and
    // agentspace's, which a live lease explains and so would be sent its horizon. Then eu-west-3,
    // whose describe fails. The run ends at the describe step, as it does for one region, so
    // nothing is done in us-east-2 either, though its describe answered.
    let w = World::new(
        &[
            host("swimcoach", "linux/arm64", None, Some(BOX_ID)),
            host("agentspace", "linux/arm64", Some(DEFAULT), Some(ARM_ID)),
            host("orchard", "linux/arm64", Some(EU), Some(ORCHARD_ID)),
        ],
        &[live_lease("agentspace", 1)],
    );
    *w.aws.fail_describe_in.borrow_mut() = Some(EU);
    assert!(w.run().is_err(), "A failed describe MUST end the run");
    let describes: Vec<String> = w
        .calls_of("ec2 describe-instances")
        .iter()
        .map(|c| c.region.clone())
        .collect();
    assert_eq!(
        describes,
        [DEFAULT, EU],
        "The describe in us-east-2 answers, then the one in eu-west-3 fails"
    );
    assert_eq!(
        w.calls_of("ec2 stop-instances").len(),
        0,
        "No stop in either region"
    );
    assert_eq!(
        w.calls_of("ssm send-command").len(),
        0,
        "No send in either region"
    );
    assert_eq!(w.calls().len(), 2, "The two describes and nothing else");
}
