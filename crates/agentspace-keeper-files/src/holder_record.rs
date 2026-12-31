//! The holder record, `<state folder>\board-holder.<host name>.json` for each host (state.md, The
//! holder record; Another host's holder).
//!
//! RFC 2119 keywords in this module's comments, and the capitals are load-bearing.

use crate::NotValid;
use crate::json::{Schema, file_bytes, is_time, is_valid, object, read_value, why_not_valid};
use agentspace_hosts::{HostKey, LINUX_ARM64, default_host, is_host_name_form};
use agentspace_keeper_api::HolderRecord;
use serde_json::Value;

/// The highest PID a record names (state.md, The holder record).
const MAX_PID: u64 = 2_147_483_647;

/// The record's bytes for the original `linux/arm64` host, with neither `platform` nor
/// `host` and byte for byte what v0.11 wrote (state.md, The holder record).
pub fn serialize_holder_record(record: &HolderRecord) -> Result<Vec<u8>, NotValid> {
    serialize_on(record, LINUX_ARM64, None)
}

/// The record's bytes for the holder on `host`, as a writer MUST write them: strict to the schema
/// (`lease_id` a normalized version 4 UUID, `alias` `agentspace-<project>-<8 hex digits>`),
/// compact, in the order `pid`, `process_started_at`, `lease_id`, `alias`, optional `port`, optional `platform`
/// and optional `host`, then one LF. A writer omits `platform` on `linux/arm64` and `host` for
/// the original host of each platform (D91, D259 H5). Invalid records produce no bytes.
pub fn serialize_holder_record_keyed(
    record: &HolderRecord,
    host: &HostKey,
) -> Result<Vec<u8>, NotValid> {
    serialize_on(record, &host.platform, host.record_host())
}

fn serialize_on(
    record: &HolderRecord,
    platform: &str,
    hostname: Option<&str>,
) -> Result<Vec<u8>, NotValid> {
    let mut doc = object([
        ("pid", Value::from(record.pid)),
        (
            "process_started_at",
            Value::from(record.process_started_at.as_str()),
        ),
        ("lease_id", Value::from(record.lease_id.as_str())),
        ("alias", Value::from(record.alias.as_str())),
    ]);
    if let Value::Object(members) = &mut doc {
        if let Some(port) = record.port {
            members.insert("port".to_string(), Value::from(port));
        }
        if platform != LINUX_ARM64 {
            members.insert("platform".to_string(), Value::from(platform));
        }
        if let Some(name) = hostname {
            members.insert("host".to_string(), Value::from(name));
        }
    }
    if !is_valid(Schema::Holder, &doc) {
        return Err(why_not_valid(Schema::Holder, &doc, "The holder record"));
    }
    file_bytes(&doc)
}

/// Whether `s` is an 8-4-4-4-12 hex UUID in any case: the form a reader accepts for `lease_id`
/// (state.md, The holder record; gap FB-23).
fn is_uuid(s: &str) -> bool {
    let groups: Vec<&str> = s.split('-').collect();
    groups.len() == 5
        && groups
            .iter()
            .zip([8usize, 4, 4, 4, 12])
            .all(|(g, n)| g.len() == n && g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Whether `s` matches `^[A-Za-z0-9][A-Za-z0-9._-]{0,127}\z`: the form a reader accepts for
/// `alias` (state.md, The holder record; architect, 2026-11-19, gap FB-23). Hand-written, so that
/// no `$` can let a trailing LF through.
pub(crate) fn is_alias(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=128).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b[1..]
            .iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

/// Reads a holder record's bytes, read whole. **A record that cannot be parsed, or whose members
/// do not have these forms, is not valid**, and so is `None` (state.md, The holder record;
/// keeper.md, Trusting the record, item 1; D134, R1). A file that is missing, or that could not be
/// read, is the caller's to tell apart: it never reaches this function. The keeper removes a
/// record that is not valid (D134, R2):
/// - the text is not UTF-8 JSON of one object, or an object names a member twice;
/// - a member is missing, or is not of its type: `pid` an integer from 1 to 2147483647,
///   `process_started_at` a string `YYYY-MM-DDTHH:MM:SS.fffZ`, `lease_id` and `alias` strings;
/// - `lease_id` is not an 8-4-4-4-12 hex UUID (any case, any version, as the prototype accepts);
/// - `alias` does not match `^[A-Za-z0-9][A-Za-z0-9._-]{0,127}\z` (gap FB-23): an alias with a
///   trailing LF, a space, a slash or a leading dot is not valid.
///
/// A reader is more tolerant than the writer, so a record the strict schema refuses may be read.
/// It does not require the final LF and accepts whitespace JSON allows; it tolerates a leading
/// UTF-8 byte order mark and a member the schema does not name, which it ignores; and it keeps
/// `lease_id` as stored, for the keeper to compare without regard to ASCII case (state.md, The
/// holder record; architect, 2026-11-19, for E0.06-T01-S07).
///
/// This reads only the original `linux/arm64` host's record (`board-holder.<project>.json`).
/// A record written before v0.12, with neither `platform` nor `host`, still belongs to it.
pub fn parse_holder_record(bytes: &[u8]) -> Option<HolderRecord> {
    parse_on(bytes, LINUX_ARM64, default_host(LINUX_ARM64))
}

/// Reads as [`parse_holder_record`] does, for the host named by the file. The project comes
/// from the filename. Both the platform and the hostname in the record MUST match exactly.
/// Only an absent member takes its default, `linux/arm64` for `platform` and the platform's
/// original hostname for `host` (D91, D259 H5). Explicit defaults also match.
pub fn parse_holder_record_keyed(bytes: &[u8], host: &HostKey) -> Option<HolderRecord> {
    parse_on(bytes, &host.platform, &host.host)
}

fn parse_on(bytes: &[u8], platform: &str, hostname: &str) -> Option<HolderRecord> {
    let doc = read_value(bytes)?;
    let o = doc.as_object()?;
    let pid = o
        .get("pid")?
        .as_u64()
        .filter(|p| (1..=MAX_PID).contains(p))?;
    let started = o
        .get("process_started_at")?
        .as_str()
        .filter(|s| is_time(s, 3))?;
    let lease_id = o.get("lease_id")?.as_str().filter(|s| is_uuid(s))?;
    let alias = o.get("alias")?.as_str().filter(|s| is_alias(s))?;
    let port = match o.get("port") {
        None => None,
        Some(v) => Some(u16::try_from(v.as_u64()?).ok().filter(|&p| p > 0)?),
    };
    let recorded = match o.get("platform") {
        None => LINUX_ARM64,
        Some(v) => v.as_str()?,
    };
    let recorded_host = match o.get("host") {
        None => default_host(recorded),
        Some(v) => v.as_str().filter(|s| is_host_name_form(s))?,
    };
    if recorded != platform || recorded_host != hostname {
        return None;
    }
    Some(HolderRecord {
        port,
        pid: u32::try_from(pid).ok()?,
        process_started_at: started.to_string(),
        lease_id: lease_id.to_string(),
        alias: alias.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> HolderRecord {
        HolderRecord {
            port: None,
            pid: 4242,
            process_started_at: "2026-11-19T04:05:06.123Z".to_string(),
            lease_id: "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d".to_string(),
            alias: "agentspace-demo-0a1b2c3d".to_string(),
        }
    }

    #[test]
    fn the_bytes_are_compact_in_member_order_and_end_in_one_lf() {
        let bytes = serialize_holder_record(&record()).unwrap();
        assert_eq!(
            String::from_utf8(bytes).unwrap(),
            "{\"pid\":4242,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\
             \"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\
             \"alias\":\"agentspace-demo-0a1b2c3d\"}\n"
        );
    }

    #[test]
    fn port_is_optional_but_never_zero_or_ambiguous() {
        let mut r = record();
        r.port = Some(40123);
        let bytes = serialize_holder_record(&r).unwrap();
        assert!(parse_holder_record(&bytes) == Some(r.clone()));
        let text = String::from_utf8(bytes).unwrap();
        for bad in [
            "0",
            "65536",
            "-1",
            "2.5",
            "null",
            r#""40123""#,
            r#"1,"port":2"#,
        ] {
            assert!(parse_holder_record(text.replace("40123", bad).as_bytes()).is_none());
        }
        r.port = Some(0);
        assert!(serialize_holder_record(&r).is_err());
    }

    fn windows() -> HostKey {
        HostKey::new("demo", "windows/amd64")
    }

    /// state.md, The holder record: a writer writes `platform` last, and only for a host that is
    /// not `linux/arm64` (pin P16).
    #[test]
    fn platform_is_written_last_and_only_off_linux_arm64() {
        let arm = serialize_holder_record_keyed(&record(), &HostKey::linux_arm64("demo")).unwrap();
        assert_eq!(arm, serialize_holder_record(&record()).unwrap());
        assert!(!String::from_utf8(arm).unwrap().contains("platform"));
        let win = serialize_holder_record_keyed(&record(), &windows()).unwrap();
        assert_eq!(
            String::from_utf8(win).unwrap(),
            "{\"pid\":4242,\"process_started_at\":\"2026-11-19T04:05:06.123Z\",\
             \"lease_id\":\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\",\
             \"alias\":\"agentspace-demo-0a1b2c3d\",\"platform\":\"windows/amd64\"}\n"
        );
        // A platform out of the schema's form is refused.
        for bad in ["linux/aarch64", "Windows/amd64", "linux/amd64/v3", ""] {
            assert!(
                serialize_holder_record_keyed(&record(), &HostKey::new("demo", bad)).is_err(),
                "{bad:?}"
            );
        }
    }

    /// state.md, The holder record: a record is read only as the record of a host of its own
    /// platform, `linux/arm64` when the member is absent; an explicit `linux/arm64` is the same as
    /// none (pins P5 and P16).
    #[test]
    fn a_record_is_read_only_for_a_host_of_its_own_platform() {
        let old = serialize_holder_record(&record()).unwrap();
        let arm = HostKey::linux_arm64("demo");
        assert_eq!(parse_holder_record_keyed(&old, &arm), Some(record()));
        assert_eq!(parse_holder_record(&old), Some(record()));
        assert_eq!(parse_holder_record_keyed(&old, &windows()), None);

        let win = serialize_holder_record_keyed(&record(), &windows()).unwrap();
        assert_eq!(parse_holder_record_keyed(&win, &windows()), Some(record()));
        assert_eq!(parse_holder_record_keyed(&win, &arm), None);
        assert_eq!(parse_holder_record(&win), None);
        assert_eq!(
            parse_holder_record_keyed(&win, &HostKey::new("demo", "linux/amd64")),
            None
        );

        let explicit = doc_with_platform("\"linux/arm64\"");
        assert_eq!(parse_holder_record(explicit.as_bytes()), Some(read_good()));
        assert_eq!(
            parse_holder_record_keyed(explicit.as_bytes(), &windows()),
            None
        );
        for bad in [
            "null",
            "7",
            "\"Windows/amd64\"",
            "\"windows/amd64\\n\"",
            "[]",
        ] {
            let text = doc_with_platform(bad);
            assert_eq!(
                parse_holder_record_keyed(text.as_bytes(), &windows()),
                None,
                "{bad}"
            );
            assert_eq!(parse_holder_record(text.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn only_the_named_host_accepts_its_record() {
        for platform in [LINUX_ARM64, "linux/amd64", "windows/amd64"] {
            let original = HostKey::new("demo", platform);
            let first = HostKey::named("demo", platform, "build-one");
            let second = HostKey::named("demo", platform, "build-two");
            for owner in [&original, &first, &second] {
                let bytes = serialize_holder_record_keyed(&record(), owner).unwrap();
                for reader in [&original, &first, &second] {
                    let parsed = parse_holder_record_keyed(&bytes, reader);
                    assert!(parsed == (owner == reader).then(record));
                }
                let legacy = owner == &original && platform == LINUX_ARM64;
                assert_eq!(parse_holder_record(&bytes).is_some(), legacy);
            }
        }
    }

    #[test]
    fn explicit_defaults_read_like_older_records() {
        for (platform, name) in [
            (LINUX_ARM64, "architect"),
            ("linux/amd64", "architect-amd64"),
            ("windows/amd64", "gpu-desktop"),
        ] {
            let key = HostKey::named("demo", platform, name);
            let bytes = serialize_holder_record_keyed(&record(), &key).unwrap();
            let mut doc = read_value(&bytes).unwrap();
            assert!(doc.get("host").is_none());
            doc["host"] = Value::from(name);
            let explicit = file_bytes(&doc).unwrap();
            assert!(parse_holder_record_keyed(&explicit, &key) == Some(record()));
            assert_eq!(
                parse_holder_record(&explicit).is_some(),
                platform == LINUX_ARM64
            );
            let other = HostKey::named("demo", platform, "builder");
            assert!(parse_holder_record_keyed(&explicit, &other).is_none());
        }
    }

    #[test]
    fn a_bad_hostname_does_not_name_a_holder() {
        let bytes = serialize_holder_record(&record()).unwrap();
        let mut doc = read_value(&bytes).unwrap();
        for bad in ["", "ab", "Builder", "a--b", "builder\n", &"b".repeat(31)] {
            let key = HostKey::named("demo", LINUX_ARM64, bad);
            assert!(serialize_holder_record_keyed(&record(), &key).is_err());
            doc["host"] = Value::from(bad);
            let malformed = file_bytes(&doc).unwrap();
            assert!(parse_holder_record_keyed(&malformed, &key).is_none());
            assert!(parse_holder_record(&malformed).is_none());
        }
        for bad in [
            Value::Null,
            Value::from(42),
            Value::from(false),
            Value::Array(vec![]),
        ] {
            doc["host"] = bad;
            assert!(parse_holder_record(&file_bytes(&doc).unwrap()).is_none());
        }
    }

    fn doc_with_platform(platform: &str) -> String {
        let m = good();
        format!(
            "{{\"pid\":{},\"process_started_at\":{},\"lease_id\":{},\"alias\":{},\"platform\":{platform}}}\n",
            m[0], m[1], m[2], m[3]
        )
    }

    fn read_good() -> HolderRecord {
        read_with(0, "7").unwrap()
    }

    #[test]
    fn a_record_round_trips() {
        let bytes = serialize_holder_record(&record()).unwrap();
        assert_eq!(parse_holder_record(&bytes), Some(record()));
    }

    #[test]
    fn a_writer_refuses_what_the_strict_schema_refuses() {
        let mut r = record();
        r.pid = 0;
        assert!(serialize_holder_record(&r).is_err());
        let mut r = record();
        r.pid = 2_147_483_648;
        assert!(serialize_holder_record(&r).is_err());
        let mut r = record();
        r.process_started_at = "2026-11-19T04:05:06Z".to_string();
        assert!(serialize_holder_record(&r).is_err());
        let mut r = record();
        r.lease_id = "0A1B2C3D-4E5F-4A6B-8C7D-9E0F1A2B3C4D".to_string();
        assert!(serialize_holder_record(&r).is_err());
        let mut r = record();
        r.alias = "plain-alias".to_string();
        assert!(serialize_holder_record(&r).is_err());
        let mut r = record();
        r.alias = "agentspace-demo-0a1b2c3d\n".to_string();
        assert!(serialize_holder_record(&r).is_err());
        let mut r = record();
        r.pid = 2_147_483_647;
        assert!(serialize_holder_record(&r).is_ok());
    }

    fn doc(pid: &str, started: &str, lease: &str, alias: &str) -> String {
        format!(
            "{{\"pid\":{pid},\"process_started_at\":{started},\"lease_id\":{lease},\"alias\":{alias}}}\n"
        )
    }

    fn good() -> [&'static str; 4] {
        [
            "7",
            "\"2026-11-19T04:05:06.123Z\"",
            "\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\"",
            "\"agentspace-demo-0a1b2c3d\"",
        ]
    }

    fn read_with(i: usize, v: &str) -> Option<HolderRecord> {
        let mut m = good();
        m[i] = v;
        parse_holder_record(doc(m[0], m[1], m[2], m[3]).as_bytes())
    }

    #[test]
    fn a_good_document_is_read() {
        assert!(read_with(0, "7").is_some());
    }

    #[test]
    fn a_record_whose_members_are_not_of_their_forms_is_no_record() {
        for pid in [
            "0",
            "-1",
            "2147483648",
            "1.5",
            "\"7\"",
            "null",
            "true",
            "7.0",
        ] {
            assert!(read_with(0, pid).is_none(), "pid {pid}");
        }
        for t in [
            "\"2026-11-19T04:05:06Z\"",
            "\"2026-11-19T04:05:06.123456Z\"",
            "\"2026-11-19 04:05:06.123Z\"",
            "\"2026-11-19T04:05:06.123+00:00\"",
            "\"2026-13-19T04:05:06.123Z\"",
            "7",
            "null",
        ] {
            assert!(read_with(1, t).is_none(), "time {t}");
        }
        for l in [
            "\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4\"",
            "\"0a1b2c3d4e5f4a6b8c7d9e0f1a2b3c4d\"",
            "\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4g\"",
            "\"0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d\\n\"",
            "7",
            "null",
        ] {
            assert!(read_with(2, l).is_none(), "lease {l}");
        }
    }

    #[test]
    fn a_reader_accepts_any_uuid_in_any_case() {
        let r = read_with(2, "\"0A1B2C3D-4E5F-1A6B-0C7D-9E0F1A2B3C4D\"").unwrap();
        assert_eq!(r.lease_id, "0A1B2C3D-4E5F-1A6B-0C7D-9E0F1A2B3C4D");
    }

    #[test]
    fn a_reader_accepts_the_alias_form_of_gap_fb_23() {
        for a in ["a", "A9", "plain.alias_x-y", "agentspace-Demo-0A1B2C3D"] {
            let r = read_with(3, &format!("\"{a}\"")).unwrap();
            assert_eq!(r.alias, a);
        }
        let longest = format!("a{}", "b".repeat(127));
        assert!(read_with(3, &format!("\"{longest}\"")).is_some());
    }

    #[test]
    fn an_alias_that_does_not_match_the_reader_rule_is_no_record() {
        let too_long = format!("a{}", "b".repeat(128));
        let cases = [
            "\"\"".to_string(),
            "\".hidden\"".to_string(),
            "\"-dash\"".to_string(),
            "\"_under\"".to_string(),
            "\"has space\"".to_string(),
            "\"a/b\"".to_string(),
            "\"a\\\\b\"".to_string(),
            "\"ünï\"".to_string(),
            "\"alias\\n\"".to_string(),
            "\"alias\\r\\n\"".to_string(),
            format!("\"{too_long}\""),
            "7".to_string(),
            "null".to_string(),
        ];
        for a in cases {
            assert!(read_with(3, &a).is_none(), "alias {a}");
        }
    }

    #[test]
    fn a_record_that_cannot_be_read_or_parsed_is_no_record() {
        assert!(parse_holder_record(b"").is_none());
        assert!(parse_holder_record(b"not json").is_none());
        assert!(parse_holder_record(b"[]").is_none());
        assert!(parse_holder_record(b"null").is_none());
        assert!(parse_holder_record(b"\xFF\xFE{}").is_none());
        let full = doc(good()[0], good()[1], good()[2], good()[3]);
        assert!(parse_holder_record(&full.as_bytes()[..full.len() - 4]).is_none());
        // A member missing.
        for drop in ["pid", "process_started_at", "lease_id", "alias"] {
            let mut v: Value = serde_json::from_str(&full).unwrap();
            v.as_object_mut().unwrap().remove(drop);
            assert!(
                parse_holder_record(v.to_string().as_bytes()).is_none(),
                "{drop}"
            );
        }
        // A member named twice.
        let twice = full.replace("\"pid\":7", "\"pid\":7,\"pid\":8");
        assert!(parse_holder_record(twice.as_bytes()).is_none());
    }
}
