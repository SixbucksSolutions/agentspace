//! `status -All`'s read of a region's hosts at once (region_status.rs; D191 I1 to I3): which calls
//! it makes and when, whose values each host gets, and which hosts each failure costs.
//!
//! Host `n` here is project `project<n>`'s, its instance ID and volume ID the digit `n` repeated,
//! and its type and size its own, so a report that took another host's value shows it. Every
//! project has a live lease, so each report ends in `Leases    1 live` and none has a `Guard` line.

use super::*;
use agentspace_operator_api::DEFAULT_REGION;
use std::cell::RefCell;

fn id(n: u8) -> String {
    format!("i-{}", n.to_string().repeat(17))
}
fn volume_id(n: u8) -> String {
    format!("vol-{}", n.to_string().repeat(17))
}
fn size(n: u8) -> i64 {
    10 + i64::from(n)
}

/// Host `n`'s record: `ready` on `linux/arm64`, with its instance ID, in the default region.
fn host(n: u8) -> Record {
    record(&format!("project{n}"), HostState::Ready, Some(&id(n)))
}
fn host_in(n: u8, region: &str) -> Record {
    Record {
        region: Some(region.to_string()),
        ..host(n)
    }
}
/// A `ready` record that holds no instance ID, whose stack gives it.
fn without_id(host: Record) -> Record {
    Record {
        instance_id: None,
        ..host
    }
}

/// Host `n`'s element of each answer.
fn element(n: u8, state: &str) -> Value {
    let mut element = of_host(&id(n), instance(state));
    element["InstanceType"] = json!(format!("m9g.{n}xlarge"));
    element["BlockDeviceMappings"][1]["Ebs"]["VolumeId"] = json!(volume_id(n));
    element
}
fn element_without(n: u8, state: &str, member: &str) -> Value {
    let mut element = element(n, state);
    element.as_object_mut().unwrap().remove(member);
    element
}
fn volume_element(n: u8) -> Value {
    json!({"VolumeId": volume_id(n), "Size": size(n)})
}
fn agent(n: u8) -> Value {
    json!({"InstanceId": id(n), "PingStatus": "Online"})
}

type Answer = Result<Value, AwsError>;

fn instances(elements: Vec<Value>) -> Answer {
    let each: Vec<Value> = elements
        .into_iter()
        .map(|e| json!({"Instances": [e]}))
        .collect();
    ok(json!({"Reservations": each}))
}
fn volumes(elements: Vec<Value>) -> Answer {
    ok(json!({"Volumes": elements}))
}
fn agents(elements: Vec<Value>) -> Answer {
    ok(json!({"InstanceInformationList": elements}))
}
fn stack_of(n: u8) -> Answer {
    ok(json!({"Stacks": [{"Outputs": [{"OutputKey": "InstanceId", "OutputValue": id(n)}]}]}))
}
fn failed_call(text: &str) -> Answer {
    Err(AwsError::Failed(text.to_string()))
}

/// The calls, each after its region.
fn describe_instances(region: &str, of: &[u8]) -> String {
    let ids: Vec<String> = of.iter().map(|&n| id(n)).collect();
    format!(
        "{region} ec2 describe-instances --filters Name=instance-id,Values={}",
        ids.join(",")
    )
}
fn describe_volumes(region: &str, of: &[u8]) -> String {
    let ids: Vec<String> = of.iter().map(|&n| volume_id(n)).collect();
    format!(
        "{region} ec2 describe-volumes --filters Name=volume-id,Values={}",
        ids.join(",")
    )
}
fn describe_agents(region: &str, of: &[u8]) -> String {
    let ids: Vec<String> = of.iter().map(|&n| id(n)).collect();
    format!(
        "{region} ssm describe-instance-information --filters Key=InstanceIds,Values={}",
        ids.join(",")
    )
}
fn describe_stack(region: &str, n: u8) -> String {
    format!(
        "{region} cloudformation describe-stacks --stack-name {}",
        host(n).stack
    )
}

/// A host's lines up to its first call, with one ready lease.
fn opening(record: &Record) -> Vec<String> {
    let key = record.key();
    let mut lines = vec![format!(
        "Host      {} ({}), {}",
        key.host_name(),
        record.stack,
        record.state.as_str()
    )];
    if !key.is_linux_arm64() {
        lines.push(format!("Platform  {}", key.platform));
    }
    lines.push(format!("Hostname  {}", key.host));
    lines.push("Last used now".to_string());
    lines
}
/// Host `n`'s whole report.
fn reported(record: &Record, n: u8, state: &str, ssm: &str) -> Vec<String> {
    let mut lines = opening(record);
    lines.extend([
        format!("Instance  {}", id(n)),
        format!("State     {state}"),
        format!("Type      m9g.{n}xlarge"),
        format!("Disk      {} GiB gp3 ({})", size(n), volume_id(n)),
        format!("SSM       {ssm}"),
        "Leases    1 live".to_string(),
    ]);
    lines
}
/// Its report when its root volume is gone.
fn reported_with_no_disk(record: &Record, n: u8, state: &str) -> Vec<String> {
    let mut lines = reported(record, n, state, "-");
    let disk = lines
        .iter()
        .position(|l| l.starts_with("Disk      "))
        .unwrap();
    lines[disk] = if state == "stopped" {
        saved_line()
    } else {
        "Disk      -".to_string()
    };
    lines
}
/// Its report when its part failed.
fn failed(record: &Record, message: &str) -> Vec<String> {
    let mut lines = opening(record);
    lines.push(message.to_string());
    lines
}
fn not_found(n: u8) -> String {
    format!("agentspace: Instance {} was not found.", id(n))
}
fn unexpected_instance(member: &str) -> String {
    format!(
        "agentspace: Unexpected answer from ec2 describe-instances: no Reservations[0].Instances[0].{member}."
    )
}
const NO_SIZE: &str =
    "agentspace: Unexpected answer from ec2 describe-volumes: no Volumes[0].Size.";
const NO_PING_STATUS: &str = "agentspace: Unexpected answer from ssm describe-instance-information: no InstanceInformationList[0].PingStatus.";

/// An AWS that notes how many lines had been printed when each call was made.
struct Watched<'a> {
    aws: FakeAws,
    say: &'a FakeSay,
    printed: RefCell<Vec<usize>>,
}

impl Aws for Watched<'_> {
    fn call(&self, call: &Call) -> Result<Value, AwsError> {
        self.printed.borrow_mut().push(self.say.lines().len());
        self.aws.call(call)
    }
}

/// What one `status -All` did.
struct Ran {
    /// The message it failed with, if it did.
    failure: Option<String>,
    lines: Vec<String>,
    /// Each call after its region.
    calls: Vec<String>,
    /// How many lines had been printed at each call.
    printed: Vec<usize>,
    home: TempHome,
}

impl Ran {
    /// That it reported these parts in this order, and failed as `failed` of its hosts do.
    fn assert_report(&self, parts: Vec<Vec<String>>, failed: usize, what: &str) {
        assert_eq!(self.lines, parts.concat(), "{what}");
        let hosts = parts.len();
        let closing =
            (failed > 0).then(|| format!("agentspace: {failed} of {hosts} hosts failed."));
        assert_eq!(self.failure, closing, "{what}");
    }
}

/// `status -All` of these hosts against these answers. Every answer MUST be asked for.
fn status_all(hosts: &[Record], answers: Vec<Answer>) -> Ran {
    let home = home_with_registry(
        "status-all-region",
        &Hosts {
            hosts: hosts.to_vec(),
        },
    );
    let expires = Some(now_unix() + 3600);
    let leases = (1..).zip(hosts).map(|(n, host)| {
        let mut live = lease(n, &host.project, "ready", expires, None);
        live["platform"] = json!(host.key().platform);
        live
    });
    write_leases(&home, leases.collect());

    let scripted = answers.len();
    let (ctx, ca_env) = (home.ctx(), CaEnv::default());
    let (say, remote) = (FakeSay::new(true), FakeRemote::new(0));
    let (clock, reach) = (FakeClock::new(), FakeReach::default());
    let aws = Watched {
        aws: FakeAws::new(answers),
        say: &say,
        printed: RefCell::default(),
    };
    let result = done(dispatch(
        &all_request(Command::Status),
        &Parts {
            ctx: &ctx,
            ca_env: &ca_env,
            say: &say,
            report: &say,
            aws: &aws,
            remote: &remote,
            clock: &clock,
            reach: &reach,
        },
    ));
    let calls: Vec<String> = aws
        .aws
        .regions()
        .iter()
        .zip(aws.aws.calls())
        .map(|(region, call)| format!("{region} {call}"))
        .collect();
    assert_eq!(calls.len(), scripted, "{calls:?}");
    assert!(aws.aws.outputs().iter().all(|o| *o == Output::Json));
    assert!(reach.calls().is_empty(), "status -All signs nothing");
    Ran {
        failure: result.err().map(|failure| failure.message),
        lines: say.lines(),
        calls,
        printed: aws.printed.take(),
        home,
    }
}

// ---- The calls ----

#[test]
fn eight_hosts_of_one_region_are_read_in_three_calls() {
    let states = [
        "stopped", "running", "pending", "running", "stopping", "stopped", "running", "stopped",
    ];
    let mut hosts: Vec<Record> = (1..=8).map(host).collect();
    // The region a record names is the region of one that names none.
    hosts[2] = host_in(3, DEFAULT_REGION);
    // A host whose first run has not ended, but whose instance is known.
    hosts[4].state = HostState::Creating;
    let numbered = || (1u8..).zip(states);
    let ran = status_all(
        &hosts,
        vec![
            instances(numbered().map(|(n, state)| element(n, state)).collect()),
            volumes((1..=8).map(volume_element).collect()),
            agents(vec![agent(2), agent(7)]),
        ],
    );
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &[1, 2, 3, 4, 5, 6, 7, 8]),
            describe_volumes(DEFAULT_REGION, &[1, 2, 3, 4, 5, 6, 7, 8]),
            describe_agents(DEFAULT_REGION, &[2, 4, 7]),
        ]
    );
    let parts = numbered()
        .zip(&hosts)
        .map(|((n, state), host)| {
            // Host 4 is running, and Session Manager does not know it yet: not a failure.
            let ssm = match (state, n) {
                ("running", 4) => "not yet",
                ("running", _) => "online",
                _ => "-",
            };
            reported(host, n, state, ssm)
        })
        .collect();
    ran.assert_report(parts, 0, "eight hosts");
}

#[test]
fn a_region_with_no_running_host_is_read_in_two_calls() {
    let hosts: Vec<Record> = (1..=8).map(host).collect();
    let ran = status_all(
        &hosts,
        vec![
            instances((1..=8).map(|n| element(n, "stopped")).collect()),
            volumes((1..=8).map(volume_element).collect()),
        ],
    );
    let all = [1, 2, 3, 4, 5, 6, 7, 8];
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &all),
            describe_volumes(DEFAULT_REGION, &all),
        ]
    );
    let parts = (1u8..)
        .zip(&hosts)
        .map(|(n, host)| reported(host, n, "stopped", "-"))
        .collect();
    ran.assert_report(parts, 0, "none running");
}

#[test]
fn a_stopped_host_without_its_boot_disk_is_reported_but_omitted_from_the_volume_call() {
    let hosts = [host(1), host(2), host(3)];
    let mut away = element(2, "stopped");
    away["BlockDeviceMappings"].as_array_mut().unwrap().pop();
    let ran = status_all(
        &hosts,
        vec![
            instances(vec![element(1, "running"), away, element(3, "stopped")]),
            volumes(vec![volume_element(1), volume_element(3)]),
            agents(vec![agent(1)]),
            ok(json!({"Snapshots":[boot_snapshot("project2", &id(2))]})),
        ],
    );
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &[1, 2, 3]),
            describe_volumes(DEFAULT_REGION, &[1, 3]),
            describe_agents(DEFAULT_REGION, &[1]),
            format!("{DEFAULT_REGION} {BOOT_READ}"),
        ]
    );
    ran.assert_report(
        vec![
            reported(&hosts[0], 1, "running", "online"),
            reported_with_no_disk(&hosts[1], 2, "stopped"),
            reported(&hosts[2], 3, "stopped", "-"),
        ],
        0,
        "one boot disk put away",
    );
}

#[test]
fn stopped_hosts_share_one_snapshot_read_and_only_the_one_without_a_save_fails() {
    let hosts = [host(1), host(2), host(3)];
    let machines = (1..=3)
        .map(|n| {
            let mut machine = element(n, "stopped");
            machine["BlockDeviceMappings"] = json!([]);
            machine
        })
        .collect();
    let ran = status_all(
        &hosts,
        vec![
            instances(machines),
            ok(
                json!({"Snapshots":[boot_snapshot("project3",&id(3)),boot_snapshot("project1",&id(1))]}),
            ),
        ],
    );
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &[1, 2, 3]),
            format!("{DEFAULT_REGION} {BOOT_READ}")
        ]
    );
    ran.assert_report(
        vec![
            reported_with_no_disk(&hosts[0], 1, "stopped"),
            failed(
                &hosts[1],
                &unexpected_instance("BlockDeviceMappings[].Ebs.VolumeId"),
            ),
            reported_with_no_disk(&hosts[2], 3, "stopped"),
        ],
        1,
        "one missing boot save",
    );
}

#[test]
fn a_region_whose_hosts_are_all_going_away_with_no_volume_is_read_in_one_call() {
    let hosts = [host(1), host(2)];
    let gone = |n, state| element_without(n, state, "BlockDeviceMappings");
    let ran = status_all(
        &hosts,
        vec![instances(vec![
            gone(1, "terminated"),
            gone(2, "shutting-down"),
        ])],
    );
    assert_eq!(ran.calls, [describe_instances(DEFAULT_REGION, &[1, 2])]);
    ran.assert_report(
        vec![
            reported_with_no_disk(&hosts[0], 1, "terminated"),
            reported_with_no_disk(&hosts[1], 2, "shutting-down"),
        ],
        0,
        "going away",
    );
}

/// `creating` with no instance recorded: a host that needs no AWS.
fn skipped(n: u8) -> Record {
    Record {
        state: HostState::Creating,
        ..without_id(host(n))
    }
}
fn reported_skipped(record: &Record) -> Vec<String> {
    let mut lines = opening(record);
    lines.extend(["Instance  none recorded", "Leases    1 live"].map(str::to_string));
    lines
}

#[test]
fn hosts_with_no_instance_recorded_make_no_call_and_start_no_regions_read() {
    let hosts = [skipped(1), skipped(2)];
    let ran = status_all(&hosts, vec![]);
    assert!(ran.calls.is_empty());
    ran.assert_report(hosts.iter().map(reported_skipped).collect(), 0, "all");

    // The region is read at its first host that needs it, the second here, and names no other.
    let hosts = [skipped(1), host(2), skipped(3)];
    let ran = status_all(
        &hosts,
        vec![
            instances(vec![element(2, "stopped")]),
            volumes(vec![volume_element(2)]),
        ],
    );
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &[2]),
            describe_volumes(DEFAULT_REGION, &[2]),
        ]
    );
    let through_the_second_host_line = reported_skipped(&hosts[0]).len() + opening(&hosts[1]).len();
    assert_eq!(ran.printed, [through_the_second_host_line; 2]);
    ran.assert_report(
        vec![
            reported_skipped(&hosts[0]),
            reported(&hosts[1], 2, "stopped", "-"),
            reported_skipped(&hosts[2]),
        ],
        0,
        "one between",
    );
}

/// Four hosts of two regions, interleaved in the registry, the third on `linux/amd64`.
fn interleaved() -> [Record; 4] {
    let amd = Record {
        region: Some(OTHER_REGION.to_string()),
        ..record_on("project2", "linux/amd64", HostState::Ready, Some(&id(2)))
    };
    [host(1), amd, host(3), host_in(4, OTHER_REGION)]
}

/// The answers of one region whose hosts are all running.
fn running(of: &[u8]) -> Vec<Answer> {
    vec![
        instances(of.iter().map(|&n| element(n, "running")).collect()),
        volumes(of.iter().map(|&n| volume_element(n)).collect()),
        agents(of.iter().map(|&n| agent(n)).collect()),
    ]
}

#[test]
fn each_region_is_read_once_when_the_report_reaches_it_and_the_report_keeps_the_registrys_order() {
    let hosts = interleaved();
    let ran = status_all(&hosts, [running(&[1, 3]), running(&[2, 4])].concat());
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &[1, 3]),
            describe_volumes(DEFAULT_REGION, &[1, 3]),
            describe_agents(DEFAULT_REGION, &[1, 3]),
            describe_instances(OTHER_REGION, &[2, 4]),
            describe_volumes(OTHER_REGION, &[2, 4]),
            describe_agents(OTHER_REGION, &[2, 4]),
        ]
    );
    let parts: Vec<Vec<String>> = (1u8..)
        .zip(&hosts)
        .map(|(n, host)| reported(host, n, "running", "online"))
        .collect();
    // Each region's calls come after its first host's opening and before its instance lines.
    let first = opening(&hosts[0]).len();
    let second = parts[0].len() + opening(&hosts[1]).len();
    assert_eq!(ran.lines[second - 3], "Platform  linux/amd64");
    assert_eq!(ran.printed, [first, first, first, second, second, second]);
    ran.assert_report(parts, 0, "two regions");
}

// ---- Matching by ID ----

#[test]
fn each_host_gets_the_values_of_its_own_id_whatever_the_answers_order_and_strangers() {
    let hosts = [host(1), host(2), host(3)];
    let other = |n: u8, member: &str| {
        let mut second = element(n, "stopped");
        second[member] = json!("another");
        second
    };
    let ran = status_all(
        &hosts,
        vec![
            // Two reservations, the first holding several instances.
            ok(json!({"Reservations": [
                {"Instances": [
                    element_without(1, "stopped", "InstanceId"),
                    element(9, "stopped"),
                    element(3, "running"),
                ]},
                {"Instances": [element(1, "running"), other(3, "InstanceType"), element(2, "stopped")]},
                {"Instances": [other(1, "InstanceType")]},
            ]})),
            volumes(vec![
                json!({"Size": 99}),
                volume_element(9),
                volume_element(2),
                volume_element(3),
                json!({"VolumeId": volume_id(2), "Size": 99}),
                volume_element(1),
            ]),
            agents(vec![
                json!({"PingStatus": "Online"}),
                agent(9),
                json!({"InstanceId": id(3), "PingStatus": "ConnectionLost"}),
                agent(1),
                agent(3),
            ]),
        ],
    );
    ran.assert_report(
        vec![
            reported(&hosts[0], 1, "running", "online"),
            reported(&hosts[1], 2, "stopped", "-"),
            reported(&hosts[2], 3, "running", "not yet"),
        ],
        0,
        "matched by ID",
    );
}

// ---- What fails one host alone ----

/// Hosts 1, 2 and 3 of one region, 1 and 3 running and sound, whatever host 2's elements are. Its
/// part alone fails, with `message`. `asked` says which later calls name it.
fn assert_host_two_alone_fails(
    instance: Option<Value>,
    volume: Option<Value>,
    agent_of_two: Option<Value>,
    asked: (bool, bool),
    message: &str,
) {
    let hosts = [host(1), host(2), host(3)];
    let with = |mut sound: Vec<Value>, of_two: Option<Value>| {
        sound.extend(of_two);
        sound
    };
    let named = |two: bool| if two { vec![1, 2, 3] } else { vec![1, 3] };
    let ran = status_all(
        &hosts,
        vec![
            instances(with(
                vec![element(1, "running"), element(3, "running")],
                instance,
            )),
            volumes(with(vec![volume_element(1), volume_element(3)], volume)),
            agents(with(vec![agent(1), agent(3)], agent_of_two)),
        ],
    );
    assert_eq!(
        ran.calls,
        [
            describe_instances(DEFAULT_REGION, &[1, 2, 3]),
            describe_volumes(DEFAULT_REGION, &named(asked.0)),
            describe_agents(DEFAULT_REGION, &named(asked.1)),
        ],
        "{message}"
    );
    ran.assert_report(
        vec![
            reported(&hosts[0], 1, "running", "online"),
            failed(&hosts[1], message),
            reported(&hosts[2], 3, "running", "online"),
        ],
        1,
        message,
    );
}

#[test]
fn an_instance_ec2_does_not_know_fails_its_host_alone() {
    assert_host_two_alone_fails(None, None, None, (false, false), &not_found(2));
}

#[test]
fn a_bad_member_of_an_instance_fails_its_host_alone_the_first_one_named() {
    let changed = |member: &str, value: Value| {
        let mut element = element(2, "running");
        element[member] = value;
        element
    };
    let without = |member| element_without(2, "running", member);
    let no_volume_id = json!([{"DeviceName": "/dev/sda1", "Ebs": {}}]);
    let cases = [
        (without("State"), "State.Name"),
        (changed("State", json!({"Name": 16})), "State.Name"),
        (without("InstanceType"), "InstanceType"),
        (changed("InstanceType", json!(1)), "InstanceType"),
        (without("RootDeviceName"), "RootDeviceName"),
        (
            without("BlockDeviceMappings"),
            "BlockDeviceMappings[].Ebs.VolumeId",
        ),
        (
            changed("BlockDeviceMappings", no_volume_id),
            "BlockDeviceMappings[].Ebs.VolumeId",
        ),
        // Nothing but its ID: the first of today's order is the one named.
        (json!({"InstanceId": id(2)}), "State.Name"),
    ];
    for (element, member) in cases {
        assert_host_two_alone_fails(
            Some(element),
            None,
            None,
            (false, false),
            &unexpected_instance(member),
        );
    }
}

#[test]
fn a_volume_that_is_absent_or_has_no_whole_size_fails_its_host_alone() {
    let volume = |size: Value| Some(json!({"VolumeId": volume_id(2), "Size": size}));
    for bad in [
        None,
        Some(json!({"VolumeId": volume_id(2)})),
        volume(json!(8.5)),
        volume(json!("8")),
        volume(json!(null)),
    ] {
        assert_host_two_alone_fails(
            Some(element(2, "running")),
            bad,
            None,
            (true, false),
            NO_SIZE,
        );
    }
}

#[test]
fn an_agent_with_no_ping_status_fails_its_host_alone() {
    for bad in [
        json!({"InstanceId": id(2)}),
        json!({"InstanceId": id(2), "PingStatus": 1}),
    ] {
        assert_host_two_alone_fails(
            Some(element(2, "running")),
            Some(volume_element(2)),
            Some(bad),
            (true, true),
            NO_PING_STATUS,
        );
    }
}

#[test]
fn a_running_unexplained_host_with_no_launch_time_is_asked_about_and_then_fails_alone() {
    // Only a host that gets a `Guard` line needs one: these two have no lease.
    let home = home_with_registry(
        "status-all-region-launch",
        &Hosts {
            hosts: vec![host(1), host(2)],
        },
    );
    write_leases(&home, vec![]);
    let rig = Rig::new(
        &home,
        false,
        false,
        vec![
            instances(vec![
                element_without(1, "running", "LaunchTime"),
                element_without(2, "stopped", "LaunchTime"),
            ]),
            volumes(vec![volume_element(1), volume_element(2)]),
            agents(vec![agent(1)]),
        ],
    );
    let failure = rig.run(&all_request(Command::Status)).unwrap_err();
    assert_eq!(failure.message, "agentspace: 1 of 2 hosts failed.");
    let mut first = failed(&host(1), &unexpected_instance("LaunchTime"));
    let mut second = reported(&host(2), 2, "stopped", "-");
    first[2] = "Last used never".to_string();
    second[2] = "Last used never".to_string();
    *second.last_mut().unwrap() = "Leases    0 live".to_string();
    assert_eq!(rig.say.lines(), [first, second].concat());
}

// ---- What fails several hosts of a region ----

/// Region us-east-2: host 1 running, 2 stopped, 3 going away with no volume. The other: 4 running.
fn mixed() -> [Record; 4] {
    [host(1), host(2), host(3), host_in(4, OTHER_REGION)]
}
fn mixed_instances() -> Answer {
    instances(vec![
        element(1, "running"),
        element(2, "stopped"),
        element_without(3, "terminated", "BlockDeviceMappings"),
    ])
}
fn mixed_volumes() -> Answer {
    volumes(vec![volume_element(1), volume_element(2)])
}

/// `status -All` of [`mixed`], whose first region gets `answers`: the hosts named in `costs` fail,
/// with each one's message, the others and the second region are reported, and the calls are the
/// first `answers.len()` of the region's three and then the second region's.
fn assert_costs(answers: Vec<Answer>, costs: &[(u8, String)], what: &str) {
    let hosts = mixed();
    let mut calls = vec![
        describe_instances(DEFAULT_REGION, &[1, 2, 3]),
        describe_volumes(DEFAULT_REGION, &[1, 2]),
        describe_agents(DEFAULT_REGION, &[1]),
    ];
    calls.truncate(answers.len());
    calls.extend([
        describe_instances(OTHER_REGION, &[4]),
        describe_volumes(OTHER_REGION, &[4]),
        describe_agents(OTHER_REGION, &[4]),
    ]);
    let ran = status_all(&hosts, [answers, running(&[4])].concat());
    assert_eq!(ran.calls, calls, "{what}");
    let sound = [
        reported(&hosts[0], 1, "running", "online"),
        reported(&hosts[1], 2, "stopped", "-"),
        reported_with_no_disk(&hosts[2], 3, "terminated"),
        reported(&hosts[3], 4, "running", "online"),
    ];
    let parts = (1u8..)
        .zip(sound)
        .map(
            |(n, sound)| match costs.iter().find(|(costed, _)| *costed == n) {
                Some((_, message)) => failed(&hosts[usize::from(n) - 1], message),
                None => sound,
            },
        )
        .collect();
    ran.assert_report(parts, costs.len(), what);
}

#[test]
fn a_failed_call_costs_the_hosts_of_its_region_that_needed_it_and_the_next_region_is_read() {
    let message = "agentspace: An error occurred: boom".to_string();
    let boom = || failed_call("An error occurred: boom");
    let each =
        |of: &[u8]| -> Vec<(u8, String)> { of.iter().map(|&n| (n, message.clone())).collect() };
    assert_costs(vec![boom()], &each(&[1, 2, 3]), "describe-instances");
    assert_costs(
        vec![mixed_instances(), boom()],
        &each(&[1, 2]),
        "describe-volumes",
    );
    assert_costs(
        vec![mixed_instances(), mixed_volumes(), boom()],
        &each(&[1]),
        "describe-instance-information",
    );
}

#[test]
fn an_answer_with_no_list_costs_the_hosts_that_needed_it() {
    for list in [json!({}), json!({"Reservations": null})] {
        assert_costs(
            vec![ok(list)],
            &[1, 2, 3].map(|n| (n, unexpected_instance("State.Name"))),
            "no Reservations",
        );
    }
    assert_costs(
        vec![ok(json!({"Reservations": []}))],
        &[1, 2, 3].map(|n| (n, not_found(n))),
        "no reservation",
    );
    assert_costs(
        vec![mixed_instances(), ok(json!({}))],
        &[1, 2].map(|n| (n, NO_SIZE.to_string())),
        "no Volumes",
    );
    for list in [json!({}), json!({"InstanceInformationList": "none"})] {
        assert_costs(
            vec![mixed_instances(), mixed_volumes(), ok(list)],
            &[(1, NO_PING_STATUS.to_string())],
            "no InstanceInformationList",
        );
    }
}

// ---- A ready record with no instance ID ----

fn recorded_ids(home: &TempHome) -> Vec<Option<String>> {
    let hosts = agentspace_hosts::read(&home.ctx().home).unwrap().hosts;
    hosts.into_iter().map(|host| host.instance_id).collect()
}

#[test]
fn a_ready_record_with_no_id_gets_it_from_its_stack_before_the_regions_calls() {
    let hosts = [host(1), without_id(host(2)), without_id(host(3)), host(4)];
    let all = [1, 2, 3, 4];
    let ran = status_all(
        &hosts,
        [vec![stack_of(2), stack_of(3)], running(&all)].concat(),
    );
    assert_eq!(
        ran.calls,
        [
            describe_stack(DEFAULT_REGION, 2),
            describe_stack(DEFAULT_REGION, 3),
            describe_instances(DEFAULT_REGION, &all),
            describe_volumes(DEFAULT_REGION, &all),
            describe_agents(DEFAULT_REGION, &all),
        ]
    );
    assert_eq!(ran.printed, [opening(&hosts[0]).len(); 5]);
    let parts = (1u8..)
        .zip(&hosts)
        .map(|(n, host)| reported(host, n, "running", "online"))
        .collect();
    ran.assert_report(parts, 0, "IDs from the stacks");
    assert_eq!(recorded_ids(&ran.home), all.map(|n| Some(id(n))));
}

#[test]
fn a_failed_stack_read_costs_its_host_alone_at_its_own_place() {
    let no_output = format!(
        "agentspace: Stack '{}' has no InstanceId output.",
        host(2).stack
    );
    for (answer, message) in [
        (failed_call("boom"), "agentspace: boom".to_string()),
        (ok(json!({"Stacks": [{"Outputs": []}]})), no_output),
    ] {
        let hosts = [host(1), without_id(host(2)), host(3)];
        let ran = status_all(&hosts, [vec![answer], running(&[1, 3])].concat());
        assert_eq!(
            ran.calls[1..],
            [
                describe_instances(DEFAULT_REGION, &[1, 3]),
                describe_volumes(DEFAULT_REGION, &[1, 3]),
                describe_agents(DEFAULT_REGION, &[1, 3]),
            ]
        );
        ran.assert_report(
            vec![
                reported(&hosts[0], 1, "running", "online"),
                failed(&hosts[1], &message),
                reported(&hosts[2], 3, "running", "online"),
            ],
            1,
            &message,
        );
        assert_eq!(recorded_ids(&ran.home), [Some(id(1)), None, Some(id(3))]);
    }

    // The region's only host: with no ID to ask about, no call follows.
    let only = [without_id(host(2))];
    let ran = status_all(&only, vec![failed_call("boom")]);
    ran.assert_report(vec![failed(&only[0], "agentspace: boom")], 1, "only host");
}

// ---- An expired sign-in (#0034) ----

#[test]
fn an_expired_sign_in_at_any_call_of_any_region_ends_the_command_at_once() {
    // Each region is read in four calls: a stack's, then its three.
    let hosts = {
        let [one, amd, three, four] = interleaved();
        [one, amd, without_id(three), without_id(four)]
    };
    let answers = [
        vec![stack_of(3)],
        running(&[1, 3]),
        vec![stack_of(4)],
        running(&[2, 4]),
    ]
    .concat();
    let calls = [
        describe_stack(DEFAULT_REGION, 3),
        describe_instances(DEFAULT_REGION, &[1, 3]),
        describe_volumes(DEFAULT_REGION, &[1, 3]),
        describe_agents(DEFAULT_REGION, &[1, 3]),
        describe_stack(OTHER_REGION, 4),
        describe_instances(OTHER_REGION, &[2, 4]),
        describe_volumes(OTHER_REGION, &[2, 4]),
        describe_agents(OTHER_REGION, &[2, 4]),
    ];
    for at in 0..calls.len() {
        let mut answers = answers[..at].to_vec();
        answers.push(Err(AwsError::SignIn));
        let ran = status_all(&hosts, answers);
        assert_eq!(ran.calls, calls[..=at], "call {at}");
        assert_eq!(ran.failure.as_deref(), Some(SIGN_IN_MESSAGE), "call {at}");
        // The second region is reached at the second host, so the third, read with the first, is
        // not printed.
        let lines = if at < 4 {
            opening(&hosts[0])
        } else {
            [
                reported(&hosts[0], 1, "running", "online"),
                opening(&hosts[1]),
            ]
            .concat()
        };
        assert_eq!(ran.lines, lines, "call {at}");
    }
}

#[test]
fn an_expired_sign_in_ends_the_command_at_a_host_that_did_not_need_the_call() {
    // The first host's own stack read failed, so it is in no later call; the second is going away
    // with no volume, and the third is stopped. Each call's sign-in failure ends the command all the
    // same, before anything more is printed of the first host.
    let hosts = [without_id(host(1)), host(2), host(3), host(4)];
    let answers = [
        failed_call("boom"),
        instances(vec![
            element_without(2, "terminated", "BlockDeviceMappings"),
            element(3, "stopped"),
            element(4, "running"),
        ]),
        volumes(vec![volume_element(3), volume_element(4)]),
    ];
    let calls = [
        describe_stack(DEFAULT_REGION, 1),
        describe_instances(DEFAULT_REGION, &[2, 3, 4]),
        describe_volumes(DEFAULT_REGION, &[3, 4]),
        describe_agents(DEFAULT_REGION, &[4]),
    ];
    for at in 1..calls.len() {
        let mut answers = answers[..at].to_vec();
        answers.push(Err(AwsError::SignIn));
        let ran = status_all(&hosts, answers);
        assert_eq!(ran.calls, calls[..=at], "call {at}");
        assert_eq!(ran.failure.as_deref(), Some(SIGN_IN_MESSAGE), "call {at}");
        assert_eq!(ran.lines, opening(&hosts[0]), "call {at}");
    }
}
