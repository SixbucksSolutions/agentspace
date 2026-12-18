//! A host record's `region` (D183 R1, D184 L4; E1.11-T01-S01, card #0493): read, written, and the
//! values the schema refuses.
//!
//! RFC 2119 keywords, and the capitals are load-bearing. Absent means us-east-2, a reader takes an
//! explicit us-east-2 as absent, and a writer omits it for us-east-2 and writes any other region
//! right after `platform` (or after `project` when there is none).

mod common;

use agentspace_hosts::{Host, HostState, Hosts, HostsError, lock, read, write};
use common::*;

const DEFAULT: &str = agentspace_operator_api::DEFAULT_REGION;
const OTHER: &str = "eu-west-3";
const AMD64_STACK: &str = "agentspace-linux-amd64-host-agentspace";

fn write_new(t: &TempHome, h: &Hosts) -> Result<(), HostsError> {
    let guard = lock(t.path())?;
    write(t.path(), h, &guard)
}

/// The document of swimcoach's ordinary record and `record`, as a writer writes it.
fn doc(record: &str) -> String {
    format!("{}\n", doc_with(record))
}

/// Reads `text` from a throwaway home, writes what was read back, and returns both.
fn round_trip(text: &str) -> (Hosts, String) {
    let t = TempHome::new();
    t.put_hosts(text);
    let h = read(t.path()).expect("The file is valid and must be read");
    write_new(&t, &h).expect("What was read must be written back");
    (h, String::from_utf8(t.hosts_bytes()).unwrap())
}

fn assert_read_refused(label: &str, text: &str) {
    let t = TempHome::new();
    t.put_hosts(text);
    let before = t.hosts_bytes();
    match read(t.path()) {
        Ok(h) => panic!(
            "{label}: a region that is not a region name was read as {} records",
            h.hosts.len()
        ),
        Err(e) => {
            assert!(is_not_valid(&e), "{label}: expected not valid, got {e:?}");
            assert_message(&e, t.path());
        }
    }
    assert_eq!(
        t.hosts_bytes(),
        before,
        "{label}: a refused read must leave the file alone"
    );
}

fn host_in(region: Option<&str>) -> Host {
    Host {
        region: region.map(str::to_string),
        ..host("agentspace", HostState::Ready)
    }
}

fn amd64_host_in(region: Option<&str>) -> Host {
    Host {
        platform: Some("linux/amd64".to_string()),
        stack: AMD64_STACK.to_string(),
        region: region.map(str::to_string),
        ..host("agentspace", HostState::Ready)
    }
}

fn written(hosts: Vec<Host>) -> String {
    let t = TempHome::new();
    write_new(&t, &with_swimcoach(hosts)).expect("The change is valid and must be written");
    String::from_utf8(t.hosts_bytes()).unwrap()
}

// --- What a record's region reads as -----------------------------------------------------------

#[test]
fn the_default_region_is_us_east_2() {
    assert_eq!(DEFAULT, "us-east-2");
}

#[test]
fn a_record_with_no_region_reads_none_and_means_the_default() {
    let t = TempHome::new();
    t.put_hosts(doc(
        "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}",
    ));
    let h = read(t.path()).unwrap();
    for r in &h.hosts {
        assert_eq!(r.region, None, "{}", r.project);
        assert_eq!(r.region(), DEFAULT, "{}", r.project);
    }
}

#[test]
fn an_explicit_us_east_2_reads_as_none_and_means_the_default() {
    let t = TempHome::new();
    t.put_hosts(doc("{\"project\":\"agentspace\",\"region\":\"us-east-2\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}"));
    let h = read(t.path()).unwrap();
    assert_eq!(h.hosts[1].region, None);
    assert_eq!(h.hosts[1].region(), DEFAULT);
}

#[test]
fn another_region_reads_as_some_and_means_itself() {
    let t = TempHome::new();
    t.put_hosts(doc("{\"project\":\"agentspace\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}"));
    let h = read(t.path()).unwrap();
    assert_eq!(h.hosts[0].region, None, "swimcoach has none");
    assert_eq!(h.hosts[1].region.as_deref(), Some(OTHER));
    assert_eq!(h.hosts[1].region(), OTHER);
}

#[test]
fn a_host_new_has_no_region() {
    let key = agentspace_hosts::HostKey::new("agentspace", "linux/amd64");
    let h = Host::new(&key, HostState::Creating);
    assert_eq!(h.region, None);
    assert_eq!(h.region(), DEFAULT);
}

#[test]
fn a_region_is_read_beside_every_other_member() {
    let text = doc(
        "{\"project\":\"agentspace\",\"platform\":\"linux/amd64\",\"region\":\"ap-south-2\",\"stack\":\"agentspace-linux-amd64-host-agentspace\",\"state\":\"creating\",\"instance_id\":\"i-0123456789abcdef0\",\"instance_type\":\"m8a.large\",\"last_attempt_at\":\"2026-12-18T10:00:00Z\"}",
    );
    let t = TempHome::new();
    t.put_hosts(&text);
    let h = read(t.path()).unwrap();
    let r = &h.hosts[1];
    assert_eq!(r.region(), "ap-south-2");
    assert_eq!(r.platform(), "linux/amd64");
    assert_eq!(r.state, HostState::Creating);
    assert_eq!(r.instance_id.as_deref(), Some("i-0123456789abcdef0"));
    assert_eq!(r.instance_type.as_deref(), Some("m8a.large"));
}

// --- A round trip, byte for byte -----------------------------------------------------------------

#[test]
fn a_file_with_no_region_is_written_back_byte_for_byte() {
    let text = doc(
        "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}",
    );
    let (_, back) = round_trip(&text);
    assert_eq!(back, text);
    assert!(!back.contains("region"), "{back}");
}

#[test]
fn a_file_with_an_explicit_us_east_2_is_written_back_without_the_member() {
    let text = doc(
        "{\"project\":\"agentspace\",\"region\":\"us-east-2\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}",
    );
    let (h, back) = round_trip(&text);
    assert_eq!(h.hosts[1].region, None);
    assert!(!back.contains("region"), "{back}");
    assert_eq!(
        back,
        doc(
            "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}"
        )
    );
}

#[test]
fn a_region_after_a_platform_is_written_back_byte_for_byte() {
    let text = doc(
        "{\"project\":\"agentspace\",\"platform\":\"linux/amd64\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-linux-amd64-host-agentspace\",\"state\":\"ready\"}",
    );
    let (h, back) = round_trip(&text);
    assert_eq!(h.hosts[1].region.as_deref(), Some(OTHER));
    assert_eq!(back, text);
}

#[test]
fn a_region_with_no_platform_is_written_back_byte_for_byte_right_after_project() {
    let text = doc(
        "{\"project\":\"agentspace\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}",
    );
    let (h, back) = round_trip(&text);
    assert_eq!(h.hosts[1].region.as_deref(), Some(OTHER));
    assert_eq!(back, text);
}

#[test]
fn a_region_is_written_before_the_stack_and_every_member_after_it() {
    let text = doc(
        "{\"project\":\"agentspace\",\"platform\":\"linux/amd64\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-linux-amd64-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-0123456789abcdef0\",\"instance_type\":\"m8a.large\",\"last_attempt_at\":\"2026-12-18T10:00:00Z\",\"last_success_at\":\"2026-12-18T10:05:00Z\"}",
    );
    let (_, back) = round_trip(&text);
    assert_eq!(back, text);
}

// --- What a writer writes -----------------------------------------------------------------------

#[test]
fn a_record_with_no_region_is_written_without_the_member() {
    assert!(!written(vec![host_in(None)]).contains("region"));
    assert!(!written(vec![amd64_host_in(None)]).contains("region"));
}

#[test]
fn a_record_given_an_explicit_us_east_2_is_written_byte_for_byte_as_one_with_none() {
    // The writer's own omission: the record is built in code with Some("us-east-2"), never read,
    // so no reader has turned it into None first (D183 R1).
    for (label, explicit, none) in [
        (
            "linux/arm64 with no platform",
            host_in(Some(DEFAULT)),
            host_in(None),
        ),
        (
            "linux/amd64",
            amd64_host_in(Some(DEFAULT)),
            amd64_host_in(None),
        ),
    ] {
        assert_eq!(explicit.region.as_deref(), Some("us-east-2"), "{label}");
        let with = written(vec![explicit]);
        let without = written(vec![none]);
        assert_eq!(with, without, "{label}");
        assert!(!with.contains("region"), "{label}: {with}");
    }
}

#[test]
fn a_region_is_written_right_after_its_platform() {
    assert_eq!(
        written(vec![amd64_host_in(Some(OTHER))]),
        "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"},{\"project\":\"agentspace\",\"platform\":\"linux/amd64\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-linux-amd64-host-agentspace\",\"state\":\"ready\"}]}\n"
    );
}

#[test]
fn a_region_is_written_right_after_its_project_when_there_is_no_platform() {
    assert_eq!(
        written(vec![host_in(Some(OTHER))]),
        "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"},{\"project\":\"agentspace\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}]}\n"
    );
}

#[test]
fn two_hosts_in_two_regions_are_each_written_with_their_own() {
    let text = written(vec![
        host_in(Some("eu-west-3")),
        amd64_host_in(Some("ap-south-2")),
    ]);
    let h = {
        let t = TempHome::new();
        t.put_hosts(&text);
        read(t.path()).unwrap()
    };
    let regions: Vec<&str> = h.hosts.iter().map(Host::region).collect();
    assert_eq!(regions, [DEFAULT, "eu-west-3", "ap-south-2"]);
}

// --- A region that is not a region name ---------------------------------------------------------

#[test]
fn a_region_that_is_not_a_region_name_is_refused_by_the_read_and_nothing_is_written() {
    // The control: the same record with a real region name is read, so each refusal below is the
    // region's and not the record's.
    let t = TempHome::new();
    t.put_hosts(doc(
        "{\"project\":\"agentspace\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"creating\"}",
    ));
    read(t.path()).expect("A record naming a real region must be read");
    for (label, region) in [
        ("uppercase-with-underscore", "EU_WEST"),
        ("empty", ""),
        ("trailing-space", "us-east-2 "),
        ("leading-space", " eu-west-3"),
        ("trailing-line-feed", "eu-west-3\\n"),
        ("uppercase", "EU-WEST-3"),
        ("no-number", "eu-west"),
        ("a-path", "eu-west-3/../x"),
        ("a-flag", "--profile"),
    ] {
        let text = doc(&format!(
            "{{\"project\":\"agentspace\",\"region\":\"{region}\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}}"
        ));
        assert_read_refused(label, &text);
    }
}

#[test]
fn a_region_that_is_not_a_string_is_refused_by_the_read() {
    let t = TempHome::new();
    t.put_hosts(doc(
        "{\"project\":\"agentspace\",\"region\":\"eu-west-3\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"creating\"}",
    ));
    read(t.path()).expect("A record naming a real region must be read");
    for (label, value) in [
        ("null", "null"),
        ("number", "3"),
        ("list", "[\"eu-west-3\"]"),
    ] {
        let text = doc(&format!(
            "{{\"project\":\"agentspace\",\"region\":{value},\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}}"
        ));
        assert_read_refused(label, &text);
    }
}

#[test]
fn a_change_with_a_bad_region_is_refused_before_anything_is_written() {
    // The control: a real region name is written.
    let t = TempHome::new();
    write_new(&t, &with_swimcoach(vec![host_in(Some(OTHER))]))
        .expect("A record naming a real region must be written");
    for region in ["EU_WEST", "", "us-east-2 ", "eu-west-3\n"] {
        let t = TempHome::new();
        t.put_hosts(doc("{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}"));
        let before = t.hosts_bytes();
        let h = with_swimcoach(vec![host_in(Some(region))]);
        match write_new(&t, &h) {
            Ok(()) => panic!("{region:?}: a bad region was written"),
            Err(e) => assert!(is_write_refusal(&e), "{region:?}: unexpected error {e:?}"),
        }
        assert_eq!(
            t.hosts_bytes(),
            before,
            "{region:?}: the old file must stay"
        );
    }
}
