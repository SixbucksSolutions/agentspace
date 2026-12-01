//! A record's `instance_type` (docs/state.md, "The host registry", the member table and the
//! bullets under it; "A missing file"; "The instance type", "Its form, and programs built before
//! v0.09"; E0.09-T02-S01, card #0200): reading it, writing it back byte for byte, the values that
//! make a file not valid, and that a missing file has no default.

mod common;

use agentspace_hosts::{Host, HostState, Hosts, HostsError, lock, read, write};
use common::*;

const SAMPLE_WITH_TYPES: &str =
    include_str!("../../../schemas/state/samples/hosts.state.instance-type.json");
const SAMPLE_TYPE_ON_ONE: &str =
    include_str!("../../../schemas/state/samples/hosts.state.instance-type-on-one.json");
const SAMPLE_FULL: &str = include_str!("../../../schemas/state/samples/hosts.state.full.json");
const SAMPLE_LEGACY: &str =
    include_str!("../../../schemas/state/samples/hosts.state.legacy-box.json");

const INVALID_TYPE_SAMPLES: &[(&str, &str)] = &[
    (
        "instance-type-bad-form",
        include_str!(
            "../../../schemas/state/samples/invalid/hosts.state.instance-type-bad-form.json"
        ),
    ),
    (
        "instance-type-not-string",
        include_str!(
            "../../../schemas/state/samples/invalid/hosts.state.instance-type-not-string.json"
        ),
    ),
    (
        "instance-type-too-long",
        include_str!(
            "../../../schemas/state/samples/invalid/hosts.state.instance-type-too-long.json"
        ),
    ),
    (
        "null-instance-type",
        include_str!("../../../schemas/state/samples/invalid/hosts.state.null-instance-type.json"),
    ),
];

fn read_text(text: &str) -> Result<Hosts, HostsError> {
    let t = TempHome::new();
    t.put_hosts(text);
    read(t.path())
}

/// The file is read as not valid, as every other invalid record is (read_registry.rs's way), and
/// nothing in agentspace repairs, rewrites or removes it.
fn assert_refused(label: &str, bytes: impl AsRef<[u8]>) {
    let t = TempHome::new();
    t.put_hosts(bytes.as_ref());
    let before = t.hosts_bytes();
    match read(t.path()) {
        Ok(h) => panic!(
            "{label}: a file that is not valid was read as {} records",
            h.hosts.len()
        ),
        Err(e) => {
            assert!(
                is_not_valid(&e),
                "{label}: expected a not-valid error, got {e:?}"
            );
            assert_message(&e, t.path());
        }
    }
    assert_eq!(
        t.hosts_bytes(),
        before,
        "{label}: nothing in agentspace repairs, rewrites or removes a file that is not valid"
    );
}

/// A document of the box's record and one more, whose `instance_type` member is `member`: the
/// JSON text of its value, such as `"m9g.xlarge"` with its quotes, or `4`.
fn doc_with_type(member: &str) -> String {
    doc_with(&format!(
        "{{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_type\":{member}}}"
    ))
}

fn write_new(t: &TempHome, h: &Hosts) -> Result<(), HostsError> {
    let guard = lock(t.path())?;
    write(t.path(), h, &guard)
}

fn typed(mut h: Host, ty: &str) -> Host {
    h.instance_type = Some(ty.to_string());
    h
}

// --- Reading: a record with the member, and one without it ------------------------------------

#[test]
fn a_record_with_an_instance_type_reads_it_as_the_string_stored() {
    let h = read_text(&doc_with_type("\"m9g.2xlarge\"")).unwrap();
    assert_eq!(h.hosts.len(), 2);
    assert_eq!(h.hosts[1].instance_type.as_deref(), Some("m9g.2xlarge"));
    // The box's record in the same file has no member and reads without one (pin P12's "no type").
    assert_eq!(h.hosts[0].instance_type, None);
}

#[test]
fn a_record_without_an_instance_type_reads_none() {
    let h = read_text(&doc_with(
        "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\"}",
    ))
    .unwrap();
    assert_eq!(h.hosts[1].instance_type, None);
}

#[test]
fn the_member_is_read_in_a_record_of_each_state() {
    for (text, state) in [
        ("creating", HostState::Creating),
        ("ready", HostState::Ready),
        ("failed", HostState::Failed),
    ] {
        let doc = doc_with(&format!(
            "{{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"{text}\",\"instance_type\":\"c7g.large\"}}"
        ));
        let h = read_text(&doc).unwrap();
        assert_eq!(h.hosts[1].state, state, "{text}");
        assert_eq!(
            h.hosts[1].instance_type.as_deref(),
            Some("c7g.large"),
            "{text}"
        );
    }
}

#[test]
fn the_box_may_carry_an_instance_type() {
    let doc = "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_type\":\"m9g.xlarge\"}]}";
    let h = read_text(doc).unwrap();
    assert_eq!(h.hosts[0].instance_type.as_deref(), Some("m9g.xlarge"));
}

#[test]
fn a_reader_does_not_depend_on_member_order_for_the_type() {
    let doc = "{\"hosts\":[{\"instance_type\":\"m9g.large\",\"last_attempt_at\":\"2026-11-24T19:05:42Z\",\"instance_id\":\"i-1234567890abcdef0\",\"state\":\"ready\",\"stack\":\"agentspace-host-swimcoach\",\"project\":\"swimcoach\"}],\"version\":0}";
    let h = read_text(doc).unwrap();
    assert_eq!(
        h.hosts[0],
        Host {
            instance_id: Some("i-1234567890abcdef0".to_string()),
            instance_type: Some("m9g.large".to_string()),
            last_attempt_at: Some("2026-11-24T19:05:42Z".to_string()),
            ..swimcoach_host()
        }
    );
}

#[test]
fn the_samples_with_a_type_are_read_with_it() {
    let h = read_text(SAMPLE_WITH_TYPES).unwrap();
    let types: Vec<Option<&str>> = h.hosts.iter().map(|r| r.instance_type.as_deref()).collect();
    assert_eq!(
        types,
        [
            Some("m9g.xlarge"),
            Some("m9g.2xlarge"),
            Some("m7i-flex.large")
        ]
    );
    let h = read_text(SAMPLE_TYPE_ON_ONE).unwrap();
    assert_eq!(h.hosts[0].instance_type, None);
    assert_eq!(h.hosts[1].instance_type.as_deref(), Some("m9g.large"));
}

#[test]
fn a_type_of_each_allowed_shape_is_read() {
    // `^[a-z0-9][a-z0-9-]*\.[a-z0-9][a-z0-9-]*$`, at most 64 characters (state.md, the member table).
    let longest = format!("{}.{}", "a".repeat(32), "b".repeat(31)); // 64 characters
    assert_eq!(longest.len(), 64);
    for ty in [
        "m9g.xlarge",
        "m9g.2xlarge",
        "c7g.metal",
        "a1.xlarge",
        "m7i-flex.large",
        "mac2-m2.metal",
        "0.0",
        "a.b",
        "a-.b-",
        longest.as_str(),
    ] {
        let h = read_text(&doc_with_type(&format!("\"{ty}\"")))
            .unwrap_or_else(|e| panic!("{ty:?} was refused: {e:?}"));
        assert_eq!(h.hosts[1].instance_type.as_deref(), Some(ty), "{ty}");
    }
}

#[test]
fn a_type_the_driver_does_not_know_is_still_valid_in_the_file() {
    // The map is the driver's; the registry owns only the member's form (state.md, "Who reads it").
    let h = read_text(&doc_with_type("\"zz9.plural-z-alpha\"")).unwrap();
    assert_eq!(
        h.hosts[1].instance_type.as_deref(),
        Some("zz9.plural-z-alpha")
    );
}

// --- A missing file has no default (D128) ------------------------------------------------------
//
// D128 ends D45's seed and the type a missing file implied (pins P2c and P31 of v0.09): a missing
// file reads as no records for every reader, `read_for_placing` is gone, and a first change starts
// from the empty document.

#[test]
fn a_reader_that_finds_no_file_reads_no_records_and_no_type_and_creates_no_file() {
    // R3: no record of the box, or of swimcoach, is made up, so no type is implied for one.
    let t = TempHome::new();
    let h = read(t.path()).unwrap();
    assert_eq!(h, empty());
    assert_eq!(h.hosts.len(), 0);
    assert!(
        TempHome::names_in(t.path()).is_empty(),
        "Reading never creates the file, its lock or its folder"
    );
    // Reading again changes nothing either, in a home whose folder exists.
    std::fs::create_dir_all(t.state()).unwrap();
    assert_eq!(read(t.path()).unwrap(), empty());
    assert!(
        TempHome::names_in(&t.state()).is_empty(),
        "A read of a missing file leaves nothing in the folder"
    );
}

#[test]
fn a_missing_file_is_read_while_the_lock_is_held_too() {
    let t = TempHome::new();
    let _held = lock(t.path()).unwrap();
    assert_eq!(read(t.path()).unwrap(), empty());
}

#[test]
fn a_file_that_exists_keeps_a_record_with_no_type_without_one() {
    // state.md: "A file that exists keeps its records as they are": a record written before
    // v0.09 has no instance_type, and none is made up for it.
    for (label, text) in [("legacy", SAMPLE_LEGACY), ("full", SAMPLE_FULL)] {
        let t = TempHome::new();
        t.put_hosts(text);
        assert_eq!(
            read(t.path()).unwrap().hosts[0].instance_type,
            None,
            "{label}"
        );
    }
}

#[test]
fn a_file_that_is_not_valid_is_an_error_never_no_records() {
    for text in ["not json".to_string(), doc_with_type("4")] {
        let t = TempHome::new();
        t.put_hosts(&text);
        let e = read(t.path()).expect_err("A file that is not valid is an error");
        assert!(is_not_valid(&e), "{e:?}");
    }
    let t = TempHome::new();
    std::fs::create_dir_all(t.hosts_json()).unwrap();
    assert!(
        read(t.path()).is_err(),
        "A folder at the registry is not a missing file"
    );
}

#[test]
fn the_read_a_change_starts_from_gives_no_records_for_a_missing_file() {
    // R3: `read` and the default of the type are one thing now; there is no other reader.
    let t = TempHome::new();
    let start = read(t.path()).unwrap();
    assert_eq!(start, Hosts::default());
    assert_eq!(start, empty());
}

// --- Writing: no default, and the member's place in the bytes ---------------------------------

#[test]
fn a_write_that_finds_no_file_writes_the_new_record_alone_with_no_type() {
    // A first change is another project's first lease (the driver's), made as every writer makes
    // one: lock, read, change, write. It starts from no records (D128), so the new record is all
    // the file holds, and no type is written.
    let t = TempHome::new();
    let guard = lock(t.path()).unwrap();
    let mut h = read(t.path()).unwrap();
    h.hosts.push(host("agentspace", HostState::Creating));
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    let text = String::from_utf8(t.hosts_bytes()).unwrap();
    assert_eq!(
        text,
        "{\"version\":0,\"hosts\":[{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"creating\"}]}\n"
    );
    assert!(!text.contains("instance_type"));
    assert!(!text.contains("agentbox"));
}

#[test]
fn writing_swimcoachs_record_alone_is_the_documents_bytes_with_no_type() {
    let t = TempHome::new();
    write_new(&t, &swimcoach_only()).unwrap();
    assert_eq!(
        t.hosts_bytes(),
        b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n"
    );
}

#[test]
fn a_file_with_a_legacy_box_record_without_a_type_is_written_back_without_one() {
    // An existing file's untyped box is not given a type by a read and a write.
    let t = TempHome::new();
    t.put_hosts(SAMPLE_LEGACY);
    let guard = lock(t.path()).unwrap();
    let mut h = read(t.path()).unwrap();
    h.hosts.push(host("agentspace", HostState::Creating));
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    let text = String::from_utf8(t.hosts_bytes()).unwrap();
    assert!(!text.contains("instance_type"), "{text}");
    assert!(text.contains("\"stack\":\"agentbox\""), "{text}");
}

#[test]
fn the_member_is_written_after_instance_id_and_before_last_attempt_at() {
    // Pin P4: the order of the member table, which fixes a record's bytes.
    let t = TempHome::new();
    let mut r = full_host(
        "agentspace",
        HostState::Ready,
        "i-1234567890abcdef0",
        "2026-11-24T19:05:42Z",
    );
    r.instance_type = Some("m9g.2xlarge".to_string());
    write_new(&t, &with_swimcoach(vec![r])).unwrap();
    assert_eq!(
        String::from_utf8(t.hosts_bytes()).unwrap(),
        "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"},{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-1234567890abcdef0\",\"instance_type\":\"m9g.2xlarge\",\"last_attempt_at\":\"2026-11-24T19:05:42Z\"}]}\n"
    );
}

#[test]
fn the_member_alone_is_written_alone_and_an_absent_one_adds_no_bytes() {
    let t = TempHome::new();
    let with_type = typed(host("agentspace", HostState::Ready), "c7g.large");
    let without = host("example-two", HostState::Creating);
    write_new(&t, &with_swimcoach(vec![with_type, without])).unwrap();
    let text = String::from_utf8(t.hosts_bytes()).unwrap();
    assert!(text.contains(
        "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_type\":\"c7g.large\"}"
    ));
    // A record without it is written as it was before v0.09.
    assert!(text.contains(
        "{\"project\":\"example-two\",\"stack\":\"agentspace-host-example-two\",\"state\":\"creating\"}"
    ));
    assert_eq!(text.matches("instance_type").count(), 1);
    assert!(!text.contains("null"));
}

#[test]
fn a_type_written_reads_back_the_same_and_swimcoachs_record_may_hold_one() {
    let t = TempHome::new();
    let mut b = swimcoach_host();
    b.instance_type = Some("m9g.xlarge".to_string());
    let h = hosts(vec![
        b,
        typed(
            full_host("a", HostState::Failed, "i-1234abcd", "2026-01-01T00:00:00Z"),
            "t4g.nano",
        ),
        host("b", HostState::Creating),
    ]);
    write_new(&t, &h).unwrap();
    assert_eq!(read(t.path()).unwrap(), h);
}

// --- A round trip, byte for byte --------------------------------------------------------------

const ROUND_TRIP_FILE: &str = "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_id\":\"i-0123456789abcdef0\",\"instance_type\":\"m9g.xlarge\",\"last_attempt_at\":\"2026-11-24T18:30:00Z\"},{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"creating\"},{\"project\":\"example-two\",\"stack\":\"agentspace-host-example-two\",\"state\":\"failed\",\"instance_type\":\"m7i-flex.large\",\"last_attempt_at\":\"2026-11-24T19:10:00Z\"}]}\n";

#[test]
fn a_file_with_types_is_written_back_byte_for_byte_unchanged() {
    let t = TempHome::new();
    t.put_hosts(ROUND_TRIP_FILE);
    let guard = lock(t.path()).unwrap();
    let h = read(t.path()).unwrap();
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    assert_eq!(t.hosts_bytes(), ROUND_TRIP_FILE.as_bytes());
}

#[test]
fn the_sample_in_the_writers_own_form_is_written_back_byte_for_byte() {
    let t = TempHome::new();
    let bytes = format!("{}\n", SAMPLE_TYPE_ON_ONE.trim_end());
    t.put_hosts(&bytes);
    let guard = lock(t.path()).unwrap();
    let h = read(t.path()).unwrap();
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    assert_eq!(t.hosts_bytes(), bytes.as_bytes());
}

#[test]
fn an_unrelated_change_keeps_every_type_exactly_and_every_other_byte_as_the_rules_say() {
    // An existing writer's change (the driver's `last_attempt_at` at a run's start, and
    // `provision`'s `instance_id`): read, change, write. state.md: "Every writer but deploy keeps a
    // record's instance_type exactly as it read it" (pin P12).
    let t = TempHome::new();
    t.put_hosts(ROUND_TRIP_FILE);
    let guard = lock(t.path()).unwrap();
    let mut h = read(t.path()).unwrap();
    h.hosts[0].last_attempt_at = Some("2026-11-24T20:00:00Z".to_string());
    h.hosts[1].state = HostState::Ready;
    h.hosts[1].instance_id = Some("i-0fedcba9876543210".to_string());
    h.hosts[1].last_attempt_at = Some("2026-11-24T20:00:01Z".to_string());
    h.hosts[2].instance_id = Some("i-0123456789abcdef1".to_string());
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    let expected = "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_id\":\"i-0123456789abcdef0\",\"instance_type\":\"m9g.xlarge\",\"last_attempt_at\":\"2026-11-24T20:00:00Z\"},{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-0fedcba9876543210\",\"last_attempt_at\":\"2026-11-24T20:00:01Z\"},{\"project\":\"example-two\",\"stack\":\"agentspace-host-example-two\",\"state\":\"failed\",\"instance_id\":\"i-0123456789abcdef1\",\"instance_type\":\"m7i-flex.large\",\"last_attempt_at\":\"2026-11-24T19:10:00Z\"}]}\n";
    assert_eq!(String::from_utf8(t.hosts_bytes()).unwrap(), expected);
}

#[test]
fn a_loosely_written_file_with_types_is_written_back_compact_in_the_tables_order() {
    // A byte order mark, whitespace, CRLF and members in another order are read (D20), and the
    // write puts the member where the table says: one LF, no BOM, no whitespace.
    let t = TempHome::new();
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(
        b"{ \"hosts\" : [ {\"instance_type\" : \"m9g.large\", \"last_attempt_at\":\"2026-11-24T19:05:42Z\",\r\n \"state\":\"ready\",\"stack\":\"agentspace-host-agentspace\",\"project\":\"agentspace\",\"instance_id\":\"i-1234abcd\"},\r\n {\"state\":\"ready\",\"stack\":\"agentspace-host-swimcoach\",\"project\":\"swimcoach\"} ],\r\n \"version\": 0 }\r\n\r\n",
    );
    t.put_hosts(bytes);
    let guard = lock(t.path()).unwrap();
    let h = read(t.path()).unwrap();
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    // Records are kept in the order found (a reader keeps the order it finds).
    assert_eq!(
        String::from_utf8(t.hosts_bytes()).unwrap(),
        "{\"version\":0,\"hosts\":[{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-1234abcd\",\"instance_type\":\"m9g.large\",\"last_attempt_at\":\"2026-11-24T19:05:42Z\"},{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n"
    );
}

#[test]
fn an_older_file_without_types_is_written_back_as_it_was_before_v0_09() {
    let t = TempHome::new();
    let bytes = format!("{}\n", SAMPLE_FULL.replace(['\r', '\n', ' '], ""));
    t.put_hosts(SAMPLE_FULL);
    let guard = lock(t.path()).unwrap();
    let h = read(t.path()).unwrap();
    write(t.path(), &h, &guard).unwrap();
    drop(guard);
    assert_eq!(
        String::from_utf8(t.hosts_bytes()).unwrap(),
        // The sample's strings hold no spaces, so stripping its whitespace gives the compact form.
        bytes
    );
}

// --- A value that makes the file not valid ----------------------------------------------------

#[test]
fn a_type_that_is_not_a_string_makes_the_file_not_valid() {
    for value in [
        "4",
        "4.5",
        "0",
        "true",
        "false",
        "null",
        "[]",
        "[\"m9g.xlarge\"]",
        "{}",
        "{\"m9g\":\"xlarge\"}",
    ] {
        assert_refused(&format!("instance_type {value}"), doc_with_type(value));
    }
}

#[test]
fn null_is_never_accepted_for_the_type_on_any_record() {
    assert_refused(
        "null on the box",
        "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_type\":null}]}",
    );
}

#[test]
fn a_type_that_breaks_the_pattern_makes_the_file_not_valid() {
    for ty in [
        "M9G.xlarge",
        "m9g.XLARGE",
        "M9G.XLARGE",
        "m9gxlarge",
        "xlarge",
        ".xlarge",
        "m9g.",
        ".",
        "",
        "-m9g.xlarge",
        "m9g.-xlarge",
        "m9g..xlarge",
        "m9g.x.large",
        "m9g.xlarge ",
        " m9g.xlarge",
        "m9g .xlarge",
        "m9g_x.large",
        "m9g.xlarge\\n",
        "m9g.xlarge\\r",
        "m9g\\n.xlarge",
        "m9g.xlarge\\u0000",
        "m\u{e9}g.xlarge",
    ] {
        assert_refused(
            &format!("instance_type {ty:?}"),
            doc_with_type(&format!("\"{ty}\"")),
        );
    }
}

#[test]
fn a_type_that_ends_in_a_line_feed_is_not_valid() {
    // The pattern ends in $(?!\n): a bare $ would let a trailing line feed through.
    let doc = doc_with_type("\"m9g.xlarge\\n\"");
    assert!(
        doc.contains("\\n\""),
        "The test's own document must hold the escape"
    );
    assert_refused("instance_type with a trailing line feed", doc);
}

#[test]
fn a_type_over_sixty_four_characters_makes_the_file_not_valid() {
    let over = format!("{}.{}", "a".repeat(32), "b".repeat(32)); // 65 characters
    assert_eq!(over.len(), 65);
    assert_refused("65 characters", doc_with_type(&format!("\"{over}\"")));
    let way_over = format!("m9g.{}", "a".repeat(200));
    assert_refused("204 characters", doc_with_type(&format!("\"{way_over}\"")));
}

#[test]
fn a_type_named_twice_makes_the_file_not_valid() {
    assert_refused(
        "instance_type twice",
        doc_with(
            "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_type\":\"m9g.xlarge\",\"instance_type\":\"m9g.xlarge\"}",
        ),
    );
}

#[test]
fn an_invalid_record_in_the_box_makes_the_file_not_valid_too() {
    assert_refused(
        "bad type on the box",
        "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\",\"instance_type\":\"M9G.XLARGE\"}]}",
    );
}

#[test]
fn every_invalid_type_sample_is_refused() {
    for (label, text) in INVALID_TYPE_SAMPLES {
        assert_refused(label, text);
    }
}

#[test]
fn a_file_that_is_not_valid_by_its_type_is_never_read_as_no_records_or_a_default() {
    // The file holds a host that a rebuild from no records would lose.
    let t = TempHome::new();
    t.put_hosts(doc_with_type("4"));
    let e = read(t.path()).expect_err("A bad type must not be read as no records");
    assert!(is_not_valid(&e), "{e:?}");
}

// --- The writer refuses a type that would not be valid ----------------------------------------

#[test]
fn a_change_that_would_leave_a_bad_type_is_not_written() {
    let t = TempHome::new();
    write_new(
        &t,
        &with_swimcoach(vec![host("agentspace", HostState::Ready)]),
    )
    .unwrap();
    let before = t.hosts_bytes();
    let over = format!("{}.{}", "a".repeat(32), "b".repeat(32));
    for ty in [
        "M9G.xlarge",
        "m9gxlarge",
        ".xlarge",
        "",
        "m9g.xlarge\n",
        "m9g.x.large",
        over.as_str(),
    ] {
        let h = with_swimcoach(vec![typed(host("agentspace", HostState::Ready), ty)]);
        let e = write_new(&t, &h).expect_err("A type that is not valid must not be written");
        assert!(is_write_refusal(&e), "{ty:?}: {e:?}");
        assert_message(&e, t.path());
        assert_eq!(t.hosts_bytes(), before, "{ty:?}: the old file must stay");
    }
    assert_eq!(
        TempHome::names_in(&t.state()),
        ["hosts.json", "hosts.lock"],
        "No temporary file is left"
    );
}

#[test]
fn a_refused_first_write_with_a_bad_type_creates_no_registry() {
    let t = TempHome::new();
    let h = with_swimcoach(vec![typed(
        host("agentspace", HostState::Ready),
        "NOT.valid",
    )]);
    let e = write_new(&t, &h).expect_err("A type that is not valid must not be written");
    assert!(is_write_refusal(&e), "{e:?}");
    assert!(!t.hosts_json().exists());
}
