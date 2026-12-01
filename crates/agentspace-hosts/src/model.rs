//! The host registry's records, their names and their bytes (docs/state.md, The host registry).

use crate::error::Invalid;
use crate::json;
use crate::key::{HostKey, LINUX_ARM64, STACK_PREFIX};
use agentspace_state::{parse_time, validate_schema};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// The project of the one record that MAY have the stack `agentbox`: the box's, which only a registry
/// written before v1.0-T04 holds (D43, D55, D128; docs/state.md, rule 3).
pub(crate) const BOX_PROJECT: &str = "swimcoach";
/// The box's CloudFormation stack (D44): the stack of a record written before v1.0-T04, which is read
/// as the box until Terry's `scripts\retire-v10-box-record.ps1` removes it (D128). No writer adds a
/// record with it.
pub const BOX_STACK: &str = "agentbox";

/// The schema's name in agentspace-state.
const SCHEMA: &str = "hosts.state";

/// A host record's `state` (docs/state.md, Its states).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostState {
    /// A run is under way, or one died with the record still `creating`.
    Creating,
    /// The host is made and set up, and takes leases.
    Ready,
    /// A run's step failed on a host that was never `ready`.
    Failed,
}

impl HostState {
    /// The state as the file spells it.
    pub fn as_str(self) -> &'static str {
        match self {
            HostState::Creating => "creating",
            HostState::Ready => "ready",
            HostState::Failed => "failed",
        }
    }

    fn from_text(s: &str) -> Option<HostState> {
        match s {
            "creating" => Some(HostState::Creating),
            "ready" => Some(HostState::Ready),
            "failed" => Some(HostState::Failed),
            _ => None,
        }
    }
}

/// One record of the host registry. The strings are kept as stored: `last_attempt_at` stays the
/// string `YYYY-MM-DDTHH:MM:SSZ` it is stored as (docs/state.md).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    /// The project the host serves, in the lease contract's normalized form.
    pub project: String,
    /// From v0.12, the record's `platform` member exactly as read (D91, D101; docs/state.md, "A
    /// record's `platform`"): `None` when the member is absent, which means `linux/arm64`, and the
    /// string as stored when it is present, so a record a person wrote with
    /// `"platform":"linux/arm64"` keeps it through every rewrite. Every writer keeps it exactly as
    /// it read it, and only the writer that adds a record sets it: [`Host::new`] gives `None` for a
    /// `linux/arm64` host and the platform for any other. [`Host::platform`] reads it.
    pub platform: Option<String>,
    /// The host's CloudFormation stack: `agentspace-host-<project>`, from v0.12
    /// `agentspace-<os>-<arch>-host-<project>` for a host of another platform (D44, D91), or
    /// `agentbox` for the box's record, which only a registry written before v1.0-T04 holds (D128).
    pub stack: String,
    pub state: HostState,
    /// The host's EC2 instance ID, cached from its stack's `InstanceId` output.
    pub instance_id: Option<String>,
    /// The instance type of the host's stack, its `InstanceType` parameter as `describe-stacks`
    /// read it back after the last `deploy` that recorded it (D67, D71): `None` when the member is
    /// absent, and the string as stored when it is present. A record with none meets no size.
    pub instance_type: Option<String>,
    /// The start time of the host's last provisioning run, UTC.
    pub last_attempt_at: Option<String>,
    /// The time the host's last provisioning run that succeeded ended, UTC, kept as the string it
    /// is stored as (docs/state.md, The last success; D77, D81). Written after `last_attempt_at`.
    pub last_success_at: Option<String>,
}

impl Host {
    /// The record a writer adds for the host `key` (docs/state.md, "Who writes it"): its project, its
    /// `platform` only when it is not `linux/arm64` (pin P16), its stack by D91's name, its state,
    /// and no other member. A record added this way has no `instance_type` and no
    /// `last_success_at`.
    pub fn new(key: &HostKey, state: HostState) -> Host {
        Host {
            project: key.project.clone(),
            platform: (!key.is_linux_arm64()).then(|| key.platform.clone()),
            stack: key.stack_name(),
            state,
            instance_id: None,
            instance_type: None,
            last_attempt_at: None,
            last_success_at: None,
        }
    }

    /// The record's platform: its `platform` member, or `linux/arm64` when the member is absent
    /// (D101). A stored platform is never normalized.
    pub fn platform(&self) -> &str {
        self.platform.as_deref().unwrap_or(LINUX_ARM64)
    }

    /// The record's key: its project and its platform, a record without `platform` being
    /// `linux/arm64`'s.
    pub fn key(&self) -> HostKey {
        HostKey::new(self.project.clone(), self.platform())
    }

    /// Whether the record is the host `key`'s: its project and its platform each equal the key's,
    /// exactly, a record without `platform` counting as `linux/arm64`.
    pub fn is_for(&self, key: &HostKey) -> bool {
        self.project == key.project && self.platform() == key.platform
    }
}

/// The host registry: one record per host, in the order they were added. Its `version` is always 0.
/// A missing file reads as one with no records, `Hosts::default()` (D128, which ends D45's seed).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hosts {
    pub hosts: Vec<Host>,
}

/// Where a lease's connection goes (docs/state.md, Which host a connection reaches).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// The box: the `ready` record whose stack is `agentbox`, which only a registry written before
    /// v1.0-T04 holds (D128).
    Box,
    /// The `ready` host of this project, whose record is an ordinary one.
    Host(&'a str),
}

/// The stack a writer gives `project`'s `linux/arm64` host when it adds its record (D44, D128):
/// `agentspace-host-<project>` for every project, swimcoach's included. It is
/// [`HostKey::stack_name`] of [`HostKey::linux_arm64`]; an existing record's stack is its own.
pub fn stack_name(project: &str) -> String {
    HostKey::linux_arm64(project).stack_name()
}

/// A `linux/arm64` host's operator alias, `agentspace-host.<project>` (D47, D55). It is
/// [`HostKey::operator_alias`] of [`HostKey::linux_arm64`].
pub fn host_alias(project: &str) -> String {
    HostKey::linux_arm64(project).operator_alias()
}

/// Whether the record is the box's: the record whose stack is `agentbox` (D55), which only a registry
/// written before v1.0-T04 holds (D128).
pub fn is_box(host: &Host) -> bool {
    host.stack == BOX_STACK
}

/// The record of `project`'s `linux/arm64` host, whatever its state: [`host_for_keyed`] of
/// [`HostKey::linux_arm64`]. A record of the project on another platform is never it.
pub fn host_for<'a>(hosts: &'a Hosts, project: &str) -> Option<&'a Host> {
    host_for_keyed(hosts, &HostKey::linux_arm64(project))
}

/// The record of the host `key`, whatever its state: the record whose project and platform equal
/// the key's, compared as the strings they are stored as, a record without `platform` counting as
/// `linux/arm64` (D91).
pub fn host_for_keyed<'a>(hosts: &'a Hosts, key: &HostKey) -> Option<&'a Host> {
    hosts.hosts.iter().find(|h| h.is_for(key))
}

/// Where a connection for `project`'s `linux/arm64` lease goes: [`target_for_keyed`] of
/// [`HostKey::linux_arm64`].
pub fn target_for<'a>(hosts: &'a Hosts, project: &str) -> Option<Target<'a>> {
    target_for_keyed(hosts, &HostKey::linux_arm64(project))
}

/// Where a connection for a `ready` lease of the host `key` goes (docs/state.md, "Which host a
/// connection reaches"; D91, D128): `Some(Target::Host(project))` when the key's record is `ready`
/// and ordinary, `Some(Target::Box)` when it is `ready` and the box's record (a registry written
/// before v1.0-T04), and `None` otherwise, on every platform: a project with no record, or with a
/// record that is not `ready`, reaches no host, and its lease is refused with no tunnel.
pub fn target_for_keyed<'a>(hosts: &'a Hosts, key: &HostKey) -> Option<Target<'a>> {
    match host_for_keyed(hosts, key) {
        Some(host) if host.state == HostState::Ready && is_box(host) => Some(Target::Box),
        Some(host) if host.state == HostState::Ready => Some(Target::Host(&host.project)),
        _ => None,
    }
}

/// Whether `s` is in the lease contract's normalized project form,
/// `^[a-z0-9]([a-z0-9-]{0,30}[a-z0-9])?$`.
pub fn is_normalized_project(s: &str) -> bool {
    let b = s.as_bytes();
    let plain = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    match b {
        [] => false,
        [only] => plain(*only),
        [first, middle @ .., last] => {
            middle.len() <= 30
                && plain(*first)
                && plain(*last)
                && middle.iter().all(|&c| plain(c) || c == b'-')
        }
    }
}

fn text(o: &Map<String, Value>, key: &str) -> Result<Option<String>, Invalid> {
    match o.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Invalid::Schema),
    }
}

fn record_from(v: &Value) -> Result<Host, Invalid> {
    let o = v.as_object().ok_or(Invalid::Schema)?;
    Ok(Host {
        project: text(o, "project")?.ok_or(Invalid::Schema)?,
        platform: text(o, "platform")?,
        stack: text(o, "stack")?.ok_or(Invalid::Schema)?,
        state: text(o, "state")?
            .as_deref()
            .and_then(HostState::from_text)
            .ok_or(Invalid::Schema)?,
        instance_id: text(o, "instance_id")?,
        instance_type: text(o, "instance_type")?,
        last_attempt_at: text(o, "last_attempt_at")?,
        last_success_at: text(o, "last_success_at")?,
    })
}

/// The rules the schema cannot check (docs/state.md, "What makes a file not valid, beyond its
/// schema"), and the times that name no real instant:
/// 1. Two records share a project and a platform, a record without `platform` counting as
///    `linux/arm64`, so an explicit `linux/arm64` and an absent one share it (pin P16).
/// 2. A record's stack is not D91's name for its own project and platform: on `linux/arm64`,
///    `agentspace-host-<p>` with `<p>` other than its project (`agentbox` is rule 3's), and on any
///    other platform, anything but `agentspace-<os>-<arch>-host-<project>` of its own.
/// 3. A record whose stack is `agentbox` whose project is not `swimcoach` or whose platform is not
///    `linux/arm64` (D128): such a record is valid only as swimcoach's `linux/arm64` record, and
///    rule 1 allows at most one. A registry with none is valid.
fn check_rules(hosts: &[Host]) -> Result<(), Invalid> {
    let mut seen = HashSet::new();
    if !hosts
        .iter()
        .all(|h| seen.insert((h.project.as_str(), h.platform())))
    {
        return Err(Invalid::RepeatedProject);
    }
    for h in hosts {
        let stack_is_its_own = if h.platform() == LINUX_ARM64 {
            h.stack
                .strip_prefix(STACK_PREFIX)
                .is_none_or(|p| p == h.project)
        } else {
            h.stack == h.key().stack_name()
        };
        if !stack_is_its_own {
            return Err(Invalid::StackOfAnotherProject);
        }
    }
    if hosts
        .iter()
        .any(|h| h.stack == BOX_STACK && (h.project != BOX_PROJECT || h.platform() != LINUX_ARM64))
    {
        return Err(Invalid::BoxRecord);
    }
    if hosts.iter().any(|h| {
        [&h.last_attempt_at, &h.last_success_at]
            .into_iter()
            .any(|t| t.as_deref().is_some_and(|t| parse_time(t).is_none()))
    }) {
        return Err(Invalid::TimeNamesNoInstant);
    }
    Ok(())
}

/// Reads the registry's bytes (docs/state.md, The host registry): a leading byte order mark and any
/// JSON whitespace are accepted; bytes that are not UTF-8, a document that fails its schema (a
/// `version` other than 0 and a `null` member among them), an object naming a member twice, two
/// records of one project and platform, a stack that is not D91's name for its record's project and
/// platform, a record with the stack `agentbox` that is not swimcoach's `linux/arm64` record, and a
/// time that names no real instant each make it not valid. A record's `platform` is read as stored and never normalized.
pub fn parse(bytes: &[u8]) -> Result<Hosts, Invalid> {
    let doc = json::parse(bytes)?;
    if validate_schema(SCHEMA, &doc) != Some(true) {
        return Err(Invalid::Schema);
    }
    let items = doc
        .get("hosts")
        .and_then(Value::as_array)
        .ok_or(Invalid::Schema)?;
    let hosts = items
        .iter()
        .map(record_from)
        .collect::<Result<Vec<_>, _>>()?;
    check_rules(&hosts)?;
    Ok(Hosts { hosts })
}

/// Writes the registry's bytes: UTF-8 without a byte order mark, compact JSON with each record's
/// members in the order of state.md's table, then one line feed. The result is read back with
/// `parse`, so a change that would not be valid is refused and nothing is produced.
pub fn serialize(hosts: &Hosts) -> Result<Vec<u8>, Invalid> {
    let mut out = String::from("{\"version\":0,\"hosts\":[");
    for (i, h) in hosts.hosts.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str("{\"project\":");
        out.push_str(&json::quote(&h.project));
        // The member as read: written exactly when the record holds it (pin P16).
        if let Some(platform) = &h.platform {
            out.push_str(",\"platform\":");
            out.push_str(&json::quote(platform));
        }
        out.push_str(",\"stack\":");
        out.push_str(&json::quote(&h.stack));
        out.push_str(",\"state\":");
        out.push_str(&json::quote(h.state.as_str()));
        if let Some(id) = &h.instance_id {
            out.push_str(",\"instance_id\":");
            out.push_str(&json::quote(id));
        }
        if let Some(ty) = &h.instance_type {
            out.push_str(",\"instance_type\":");
            out.push_str(&json::quote(ty));
        }
        if let Some(t) = &h.last_attempt_at {
            out.push_str(",\"last_attempt_at\":");
            out.push_str(&json::quote(t));
        }
        if let Some(t) = &h.last_success_at {
            out.push_str(",\"last_success_at\":");
            out.push_str(&json::quote(t));
        }
        out.push('}');
    }
    out.push_str("]}\n");
    parse(out.as_bytes())?;
    Ok(out.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(project: &str, stack: &str, state: HostState) -> Host {
        Host {
            last_success_at: None,
            platform: None,
            project: project.to_string(),
            stack: stack.to_string(),
            state,
            instance_id: None,
            instance_type: None,
            last_attempt_at: None,
        }
    }

    /// The box's record alone, as a registry written before v1.0-T04 holds it (D128).
    fn legacy() -> Hosts {
        Hosts {
            hosts: vec![host(BOX_PROJECT, BOX_STACK, HostState::Ready)],
        }
    }

    fn two() -> Hosts {
        let mut hosts = legacy();
        hosts.hosts.push(Host {
            instance_id: Some("i-1234567890abcdef0".to_string()),
            last_attempt_at: Some("2026-11-20T19:05:42Z".to_string()),
            ..host("agentspace", "agentspace-host-agentspace", HostState::Ready)
        });
        hosts
    }

    #[test]
    fn the_names_are_the_pinned_forms() {
        assert_eq!(BOX_PROJECT, "swimcoach");
        assert_eq!(BOX_STACK, "agentbox");
        assert_eq!(stack_name("agentspace"), "agentspace-host-agentspace");
        assert_eq!(host_alias("agentspace"), "agentspace-host.agentspace");
        assert_eq!(stack_name("swimcoach"), "agentspace-host-swimcoach");
        assert_eq!(host_alias("swimcoach"), "agentspace-host.swimcoach");
        assert!(is_box(&legacy().hosts[0]));
        assert!(!is_box(&two().hosts[1]));
    }

    #[test]
    fn a_registry_with_no_records_serializes_and_reads_back() {
        let bytes = serialize(&Hosts::default()).unwrap();
        assert_eq!(bytes, b"{\"version\":0,\"hosts\":[]}\n");
        assert_eq!(parse(&bytes).unwrap(), Hosts::default());
    }

    #[test]
    fn the_legacy_box_record_serializes_to_its_bytes_and_reads_back() {
        let bytes = serialize(&legacy()).unwrap();
        assert_eq!(
            bytes,
            b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentbox\",\"state\":\"ready\"}]}\n"
        );
        assert_eq!(parse(&bytes).unwrap(), legacy());
    }

    #[test]
    fn a_full_registry_round_trips_with_members_in_the_tables_order() {
        let bytes = serialize(&two()).unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        assert!(text.contains(
            "{\"project\":\"agentspace\",\"stack\":\"agentspace-host-agentspace\",\"state\":\"ready\",\"instance_id\":\"i-1234567890abcdef0\",\"last_attempt_at\":\"2026-11-20T19:05:42Z\"}"
        ));
        assert!(text.ends_with("]}\n") && !text.ends_with("\n\n"));
        assert_eq!(parse(&bytes).unwrap(), two());
    }

    #[test]
    fn version_written_as_a_float_is_accepted_and_member_order_does_not_matter() {
        let text = br#"{"hosts":[{"state":"ready","stack":"agentbox","project":"swimcoach"}],"version":0.0}"#;
        assert_eq!(parse(text).unwrap(), legacy());
    }

    fn refused(text: &str) -> Invalid {
        parse(text.as_bytes()).unwrap_err()
    }

    const BOX: &str = r#"{"project":"swimcoach","stack":"agentbox","state":"ready"}"#;

    fn doc(records: &[&str]) -> String {
        format!("{{\"version\":0,\"hosts\":[{}]}}", records.join(","))
    }

    #[test]
    fn each_rule_beyond_the_schema_is_refused() {
        // Rule 1: two records share a project.
        let a = r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"ready"}"#;
        assert_eq!(refused(&doc(&[BOX, a, a])), Invalid::RepeatedProject);
        // Rule 2: a stack of another project.
        let b = r#"{"project":"agentspace","stack":"agentspace-host-swimcoach","state":"ready"}"#;
        assert_eq!(refused(&doc(&[BOX, b])), Invalid::StackOfAnotherProject);
        // Rule 3 (D128): a registry with no box record is valid, and a box of another project is not.
        assert_eq!(parse(doc(&[a]).as_bytes()).unwrap().hosts.len(), 1);
        assert_eq!(parse(doc(&[]).as_bytes()).unwrap(), Hosts::default());
        let box2 = r#"{"project":"other","stack":"agentbox","state":"ready"}"#;
        assert_eq!(refused(&doc(&[BOX, box2])), Invalid::BoxRecord);
        assert_eq!(refused(&doc(&[box2])), Invalid::BoxRecord);
        assert_eq!(refused(&doc(&[a, box2])), Invalid::BoxRecord);
        // Two box records are two records of one key.
        assert_eq!(refused(&doc(&[BOX, BOX])), Invalid::RepeatedProject);
        // A time that matches its pattern and names no instant. A leap second, `:60`, does not
        // match the pattern, so the schema refuses it.
        for t in ["2026-02-30T00:00:00Z", "2026-04-31T00:00:00Z"] {
            let r = format!(
                r#"{{"project":"agentspace","stack":"agentspace-host-agentspace","state":"creating","last_attempt_at":"{t}"}}"#
            );
            assert_eq!(
                refused(&doc(&[BOX, &r])),
                Invalid::TimeNamesNoInstant,
                "{t}"
            );
        }
    }

    #[test]
    fn the_schema_refuses_what_it_refuses() {
        for text in [
            r#"{"version":1,"hosts":[]}"#,
            r#"[{"project":"swimcoach"}]"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentbox","state":"ready","instance_id":null}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentbox","state":"ready","region":"x"}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentbox","state":"ready","instance_id":"i-0123"}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentbox","state":"stopped"}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentbox","state":"ready","last_attempt_at":"2026-11-20T11:30:00-08:00"}]}"#,
            r#"{"version":0,"hosts":[{"project":"Swimcoach","stack":"agentbox","state":"ready"}]}"#,
        ] {
            assert_eq!(refused(text), Invalid::Schema, "{text}");
        }
    }

    fn typed(instance_type: &str) -> String {
        format!(
            r#"{{"version":0,"hosts":[{{"project":"swimcoach","stack":"agentbox","state":"ready","instance_type":{instance_type}}}]}}"#
        )
    }

    #[test]
    fn the_instance_type_is_read_as_stored_and_absent_is_none() {
        let hosts = parse(typed(r#""m9g.2xlarge""#).as_bytes()).unwrap();
        assert_eq!(hosts.hosts[0].instance_type.as_deref(), Some("m9g.2xlarge"));
        assert_eq!(
            parse(doc(&[BOX]).as_bytes()).unwrap().hosts[0].instance_type,
            None
        );
        // The forms of EC2's types that the pattern allows.
        for ok in [
            "m9g.xlarge",
            "m7i-flex.large",
            "a.b",
            "0.0",
            "m7i.metal-24xl",
        ] {
            let hosts = parse(typed(&format!("\"{ok}\"")).as_bytes()).unwrap();
            assert_eq!(hosts.hosts[0].instance_type.as_deref(), Some(ok));
        }
    }

    #[test]
    fn an_instance_type_that_is_not_a_string_of_its_form_makes_the_file_not_valid() {
        let sixty_five = format!("\"m9g.{}\"", "a".repeat(61));
        let sixty_four = format!("\"m9g.{}\"", "a".repeat(60));
        assert!(parse(typed(&sixty_four).as_bytes()).is_ok());
        for bad in [
            "null",
            "4",
            "true",
            "[]",
            r#"{}"#,
            r#""M9G.XLARGE""#,
            r#""m9g""#,
            r#""m9g.""#,
            r#""-m9g.xlarge""#,
            r#""m9g.xlarge.x""#,
            r#""m9g.xlarge ""#,
            r#""m9g.xlarge\n""#,
            r#""""#,
            sixty_five.as_str(),
        ] {
            assert_eq!(refused(&typed(bad)), Invalid::Schema, "{bad}");
        }
    }

    #[test]
    fn the_instance_type_is_written_after_the_id_and_before_the_time_and_only_when_present() {
        let mut hosts = two();
        hosts.hosts[1].instance_type = Some("m9g.2xlarge".to_string());
        let text = String::from_utf8(serialize(&hosts).unwrap()).unwrap();
        assert!(text.contains(
            "\"instance_id\":\"i-1234567890abcdef0\",\"instance_type\":\"m9g.2xlarge\",\"last_attempt_at\":\"2026-11-20T19:05:42Z\"}"
        ));
        // Only that record has the member, and a record without one is written as before v0.09.
        assert_eq!(text.matches("instance_type").count(), 1);
        assert!(text.starts_with(
            "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentbox\",\"state\":\"ready\"},"
        ));
        assert_eq!(parse(text.as_bytes()).unwrap(), hosts);
    }

    #[test]
    fn the_last_success_is_read_as_stored_written_last_and_only_when_present() {
        let mut hosts = two();
        hosts.hosts[1].last_success_at = Some("2026-11-20T19:07:00Z".to_string());
        let text = String::from_utf8(serialize(&hosts).unwrap()).unwrap();
        assert!(text.contains(
            "\"last_attempt_at\":\"2026-11-20T19:05:42Z\",\"last_success_at\":\"2026-11-20T19:07:00Z\"}"
        ));
        assert_eq!(text.matches("last_success_at").count(), 1);
        assert_eq!(parse(text.as_bytes()).unwrap(), hosts);
        // A success older than the attempt is a valid record, and is kept as stored.
        hosts.hosts[1].last_success_at = Some("2026-11-20T18:00:00Z".to_string());
        assert_eq!(
            parse(&serialize(&hosts).unwrap()).unwrap().hosts[1].last_success_at,
            hosts.hosts[1].last_success_at
        );
        assert_eq!(parse(&serialize(&two()).unwrap()).unwrap(), two());
        assert_eq!(
            parse(&serialize(&two()).unwrap()).unwrap().hosts[1].last_success_at,
            None
        );
    }

    #[test]
    fn a_last_success_that_is_not_a_time_makes_the_file_not_valid() {
        let rec = |v: &str| {
            format!(
                r#"{{"project":"agentspace","stack":"agentspace-host-agentspace","state":"ready","last_success_at":{v}}}"#
            )
        };
        for bad in [
            "null",
            "4",
            r#""2026-11-20T19:07:00+00:00""#,
            r#""2026-11-20T19:07:00Z\n""#,
            r#""2026-11-20T23:59:60Z""#,
            r#""""#,
        ] {
            assert_eq!(refused(&doc(&[BOX, &rec(bad)])), Invalid::Schema, "{bad}");
        }
        assert_eq!(
            refused(&doc(&[BOX, &rec(r#""2026-02-30T00:00:00Z""#)])),
            Invalid::TimeNamesNoInstant
        );
        let ok = parse(doc(&[BOX, &rec(r#""2026-11-20T19:07:00Z""#)]).as_bytes()).unwrap();
        assert_eq!(
            ok.hosts[1].last_success_at.as_deref(),
            Some("2026-11-20T19:07:00Z")
        );
        // A change to one that names no instant is not serialized.
        let mut hosts = two();
        hosts.hosts[1].last_success_at = Some("2026-04-31T00:00:00Z".to_string());
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::TimeNamesNoInstant);
    }

    #[test]
    fn a_change_to_an_instance_type_not_of_its_form_is_not_serialized() {
        let mut hosts = two();
        hosts.hosts[1].instance_type = Some("M9G.XLARGE".to_string());
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::Schema);
        hosts.hosts[1].instance_type = Some("m9g.xlarge\n".to_string());
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::Schema);
    }

    /// state.md, The host registry: "each pattern in the schema ends that way", `$(?!\n)`. The
    /// validator's `$` is the end of the text, so a bare `$` refuses a trailing line feed here too
    /// and no document can tell the two apart; the rule is for every other engine, such as one
    /// whose `$` matches before a final line feed, and only the schema's text shows it is kept.
    #[test]
    fn every_pattern_in_the_schema_ends_in_a_dollar_that_refuses_a_line_feed() {
        fn patterns<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
            match v {
                Value::Object(o) => {
                    for (k, v) in o {
                        match (k.as_str(), v) {
                            ("pattern", Value::String(p)) => out.push(p),
                            _ => patterns(v, out),
                        }
                    }
                }
                Value::Array(a) => a.iter().for_each(|v| patterns(v, out)),
                _ => {}
            }
        }
        let schema: Value = serde_json::from_str(include_str!(
            "../../../schemas/state/hosts.state.schema.json"
        ))
        .unwrap();
        let mut found = Vec::new();
        patterns(&schema, &mut found);
        // project, platform and its `not`, the stack's three (the member's, and the `then` and
        // `else` of a record's platform) and the `then`'s `not`, instance_id, instance_type and the
        // time (v0.12-T01, D91).
        assert_eq!(found.len(), 10, "{found:?}");
        for p in found {
            assert!(p.ends_with("$(?!\\n)"), "{p}");
        }
    }

    #[test]
    fn a_leap_second_is_refused_by_the_schema() {
        let r = r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"creating","last_attempt_at":"2026-11-20T23:59:60Z"}"#;
        assert_eq!(refused(&doc(&[BOX, r])), Invalid::Schema);
    }

    #[test]
    fn an_object_naming_a_member_twice_is_refused() {
        let text = r#"{"version":0,"hosts":[{"project":"swimcoach","project":"swimcoach","stack":"agentbox","state":"ready"}]}"#;
        assert_eq!(refused(text), Invalid::RepeatedMember);
    }

    #[test]
    fn a_change_that_would_not_be_valid_is_not_serialized() {
        let mut hosts = two();
        hosts.hosts[1].last_attempt_at = Some("2026-02-30T00:00:00Z".to_string());
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::TimeNamesNoInstant);
        let mut hosts = two();
        hosts.hosts.push(hosts.hosts[1].clone());
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::RepeatedProject);
        let mut hosts = two();
        hosts.hosts[1].project = "Bad Name".to_string();
        assert!(serialize(&hosts).is_err());
        let mut hosts = two();
        hosts.hosts[1].stack = BOX_STACK.to_string();
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::BoxRecord);
        // Removing the box's record leaves a valid registry (D128).
        let mut hosts = two();
        hosts.hosts.remove(0);
        assert!(serialize(&hosts).is_ok());
    }

    #[test]
    fn target_for_sends_a_project_without_a_ready_host_nowhere() {
        let mut hosts = two();
        hosts.hosts.push(host(
            "creating-one",
            "agentspace-host-creating-one",
            HostState::Creating,
        ));
        hosts.hosts.push(host(
            "failed-one",
            "agentspace-host-failed-one",
            HostState::Failed,
        ));
        assert_eq!(
            target_for(&hosts, "agentspace"),
            Some(Target::Host("agentspace"))
        );
        // The legacy box record, ready, is still the box (D128, A').
        assert_eq!(target_for(&hosts, "swimcoach"), Some(Target::Box));
        assert_eq!(target_for(&hosts, "creating-one"), None);
        assert_eq!(target_for(&hosts, "failed-one"), None);
        assert_eq!(target_for(&hosts, "no-record"), None);
        // A legacy box record that is not ready reaches nothing.
        let mut stopped = hosts.clone();
        stopped.hosts[0].state = HostState::Failed;
        assert_eq!(target_for(&stopped, "swimcoach"), None);
        // swimcoach's ordinary record is a host like any other.
        let mut ordinary = hosts.clone();
        ordinary.hosts[0].stack = "agentspace-host-swimcoach".to_string();
        assert_eq!(
            target_for(&ordinary, "swimcoach"),
            Some(Target::Host("swimcoach"))
        );
        assert_eq!(
            host_for(&hosts, "failed-one").unwrap().state,
            HostState::Failed
        );
        assert!(host_for(&hosts, "no-record").is_none());
    }

    // The platform member and the rules keyed by it (docs/state.md, "A host's platform and names";
    // D91, D101, pin P16).

    const ARM: &str =
        r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"ready"}"#;
    const WIN: &str = r#"{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"creating"}"#;

    #[test]
    fn a_record_of_another_platform_is_read_and_written_back_byte_for_byte() {
        let text = format!("{}\n", doc(&[BOX, ARM, WIN]));
        let hosts = parse(text.as_bytes()).unwrap();
        assert_eq!(hosts.hosts[1].platform, None);
        assert_eq!(hosts.hosts[1].platform(), "linux/arm64");
        assert_eq!(hosts.hosts[2].platform.as_deref(), Some("windows/amd64"));
        assert_eq!(
            hosts.hosts[2].key(),
            HostKey::new("agentspace", "windows/amd64")
        );
        assert_eq!(serialize(&hosts).unwrap(), text.as_bytes());
    }

    #[test]
    fn a_written_linux_arm64_is_kept_exactly_as_read() {
        let written = r#"{"project":"agentspace","platform":"linux/arm64","stack":"agentspace-host-agentspace","state":"ready"}"#;
        let text = format!("{}\n", doc(&[BOX, written]));
        let hosts = parse(text.as_bytes()).unwrap();
        assert_eq!(hosts.hosts[1].platform.as_deref(), Some("linux/arm64"));
        assert_eq!(serialize(&hosts).unwrap(), text.as_bytes());
        // It is the same host as a record without the member.
        assert!(hosts.hosts[1].is_for(&HostKey::linux_arm64("agentspace")));
        assert_eq!(host_for(&hosts, "agentspace"), Some(&hosts.hosts[1]));
    }

    #[test]
    fn rule_one_is_keyed_by_project_and_platform() {
        // Two platforms of one project are two hosts.
        assert!(parse(doc(&[BOX, ARM, WIN]).as_bytes()).is_ok());
        assert_eq!(refused(&doc(&[BOX, WIN, WIN])), Invalid::RepeatedProject);
        let written = r#"{"project":"agentspace","platform":"linux/arm64","stack":"agentspace-host-agentspace","state":"ready"}"#;
        assert_eq!(
            refused(&doc(&[BOX, ARM, written])),
            Invalid::RepeatedProject
        );
        // A second windows record of one project with another stack is still the same key.
        let win2 = r#"{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"failed"}"#;
        assert_eq!(refused(&doc(&[BOX, WIN, win2])), Invalid::RepeatedProject);
    }

    #[test]
    fn rule_two_refuses_a_stack_not_of_its_own_platform_or_project() {
        // The schema checks the form only; the name's platform and project are the rule's.
        for bad in [
            r#"{"project":"agentspace","platform":"linux/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"ready"}"#,
            r#"{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-swimcoach","state":"ready"}"#,
            r#"{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspac","state":"ready"}"#,
            r#"{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-x86-host-agentspace","state":"ready"}"#,
        ] {
            assert_eq!(
                refused(&doc(&[BOX, bad])),
                Invalid::StackOfAnotherProject,
                "{bad}"
            );
        }
        // A platform agentspace does not support is valid when its stack is its own.
        let other = r#"{"project":"example-one","platform":"example/one","stack":"agentspace-example-one-host-example-one","state":"failed"}"#;
        assert!(parse(doc(&[BOX, other]).as_bytes()).is_ok());
    }

    #[test]
    fn rule_three_wants_the_box_on_linux_arm64() {
        let written = r#"{"project":"swimcoach","platform":"linux/arm64","stack":"agentbox","state":"ready"}"#;
        assert!(parse(doc(&[written]).as_bytes()).is_ok());
        // Swimcoach on another platform is a record like any other project's.
        let win = r#"{"project":"swimcoach","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-swimcoach","state":"ready"}"#;
        assert!(parse(doc(&[BOX, win]).as_bytes()).is_ok());
        assert!(parse(doc(&[win]).as_bytes()).is_ok());
        // swimcoach's ordinary linux/arm64 record, and the box's, are one key.
        let ordinary =
            r#"{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}"#;
        assert!(parse(doc(&[ordinary, win]).as_bytes()).is_ok());
        assert_eq!(refused(&doc(&[BOX, ordinary])), Invalid::RepeatedProject);
        // agentbox on swimcoach's other platform, or another project's linux/arm64, is not valid.
        let other = r#"{"project":"agentspace","stack":"agentbox","state":"ready"}"#;
        assert_eq!(refused(&doc(&[other])), Invalid::BoxRecord);
        assert!(parse(
            r#"{"version":0,"hosts":[{"project":"swimcoach","platform":"windows/amd64","stack":"agentbox","state":"ready"}]}"#
                .as_bytes()
        )
        .is_err());
    }

    #[test]
    fn the_keyed_lookups_never_cross_platforms() {
        let hosts = parse(doc(&[BOX, WIN]).as_bytes()).unwrap();
        // agentspace has no linux/arm64 record: its linux/arm64 lease reaches nothing (D128).
        assert!(host_for(&hosts, "agentspace").is_none());
        assert_eq!(target_for(&hosts, "agentspace"), None);
        let win = HostKey::new("agentspace", "windows/amd64");
        assert_eq!(host_for_keyed(&hosts, &win), Some(&hosts.hosts[1]));
        // A creating windows host is no target, and nothing falls back to the box.
        assert_eq!(target_for_keyed(&hosts, &win), None);
        let mut ready = hosts.clone();
        ready.hosts[1].state = HostState::Ready;
        assert_eq!(
            target_for_keyed(&ready, &win),
            Some(Target::Host("agentspace"))
        );
        assert_eq!(target_for(&ready, "agentspace"), None);
        let amd = HostKey::new("agentspace", "linux/amd64");
        assert_eq!(target_for_keyed(&ready, &amd), None);
        assert_eq!(
            target_for_keyed(&ready, &HostKey::linux_arm64("nothing")),
            None
        );
    }

    #[test]
    fn a_record_added_for_a_key_carries_platform_only_off_linux_arm64() {
        let arm = Host::new(&HostKey::linux_arm64("agentspace"), HostState::Creating);
        assert_eq!(arm.platform, None);
        assert_eq!(arm.stack, "agentspace-host-agentspace");
        let win = Host::new(
            &HostKey::new("agentspace", "windows/amd64"),
            HostState::Creating,
        );
        assert_eq!(win.platform.as_deref(), Some("windows/amd64"));
        assert_eq!(win.stack, "agentspace-windows-amd64-host-agentspace");
        let mut hosts = legacy();
        hosts.hosts.push(arm);
        hosts.hosts.push(win);
        assert_eq!(
            String::from_utf8(serialize(&hosts).unwrap()).unwrap(),
            format!(
                "{}\n",
                doc(&[
                    BOX,
                    r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"creating"}"#,
                    WIN
                ])
            )
        );
        // swimcoach's record a writer adds is an ordinary one (D128).
        let swim = Host::new(&HostKey::linux_arm64("swimcoach"), HostState::Ready);
        assert_eq!(swim.stack, "agentspace-host-swimcoach");
        assert!(!is_box(&swim));
    }

    #[test]
    fn a_platform_not_of_its_form_is_refused_by_the_schema() {
        for p in [
            "null",
            r#""linux""#,
            r#""Linux/amd64""#,
            r#""linux/amd64/v3""#,
            r#""linux/aarch64""#,
            r#""linux/amd64\n""#,
            r#""""#,
        ] {
            let r = format!(
                r#"{{"project":"agentspace","platform":{p},"stack":"agentspace-linux-amd64-host-agentspace","state":"ready"}}"#
            );
            assert_eq!(refused(&doc(&[BOX, &r])), Invalid::Schema, "{p}");
        }
    }

    // Every sample of schemas/state/samples is embedded at compile time, so the test binary runs
    // on a machine that has no repository (a cross-built one under another system). The lists are
    // explicit, and `the_embedded_samples_cover_every_hosts_state_file` fails when a new file is
    // not in them.
    macro_rules! sample {
        ($name:literal) => {
            (
                $name,
                include_str!(concat!("../../../schemas/state/samples/", $name)),
            )
        };
    }

    const VALID_SAMPLES: [(&str, &str); 8] = [
        sample!("hosts.state.creating-and-failed.json"),
        sample!("hosts.state.full.json"),
        sample!("hosts.state.instance-type-on-one.json"),
        sample!("hosts.state.instance-type.json"),
        sample!("hosts.state.last-success.json"),
        sample!("hosts.state.legacy-box.json"),
        sample!("hosts.state.platform-linux-arm64-written.json"),
        sample!("hosts.state.platforms.json"),
    ];

    const INVALID_SAMPLES: [(&str, &str); 26] = [
        sample!("invalid/hosts.state.bad-instance-id.json"),
        sample!("invalid/hosts.state.bare-array.json"),
        sample!("invalid/hosts.state.extra-member.json"),
        sample!("invalid/hosts.state.extra-top-level-member.json"),
        sample!("invalid/hosts.state.instance-type-bad-form.json"),
        sample!("invalid/hosts.state.instance-type-not-string.json"),
        sample!("invalid/hosts.state.instance-type-too-long.json"),
        sample!("invalid/hosts.state.last-success-with-offset.json"),
        sample!("invalid/hosts.state.missing-stack.json"),
        sample!("invalid/hosts.state.missing-state.json"),
        sample!("invalid/hosts.state.null-instance-id.json"),
        sample!("invalid/hosts.state.null-instance-type.json"),
        sample!("invalid/hosts.state.null-last-success.json"),
        sample!("invalid/hosts.state.platform-aarch64.json"),
        sample!("invalid/hosts.state.platform-absent-with-other-stack.json"),
        sample!("invalid/hosts.state.platform-amd64-with-arm64-stack.json"),
        sample!("invalid/hosts.state.platform-arm64-with-other-stack.json"),
        sample!("invalid/hosts.state.platform-null.json"),
        sample!("invalid/hosts.state.platform-uppercase.json"),
        sample!("invalid/hosts.state.platform-windows-agentbox.json"),
        sample!("invalid/hosts.state.platform-with-variant.json"),
        sample!("invalid/hosts.state.stack-of-other-name.json"),
        sample!("invalid/hosts.state.time-with-offset.json"),
        sample!("invalid/hosts.state.unknown-state.json"),
        sample!("invalid/hosts.state.uppercase-project.json"),
        sample!("invalid/hosts.state.wrong-version.json"),
    ];

    /// The schemas' own samples (schemas/state/samples) read as the crate reads them: every valid
    /// one parses and serializes back to a document that parses to the same records, and every
    /// invalid one is refused.
    #[test]
    fn the_schemas_samples_are_read_as_the_schemas_say() {
        for (name, text) in VALID_SAMPLES {
            let hosts = parse(text.as_bytes()).unwrap_or_else(|e| panic!("Sample {name}: {e:?}"));
            assert_eq!(parse(&serialize(&hosts).unwrap()).unwrap(), hosts, "{name}");
        }
        for (name, text) in INVALID_SAMPLES {
            assert!(parse(text.as_bytes()).is_err(), "Sample {name} was read");
        }
    }

    /// The embedded list MUST name every `hosts.state.*` file in the samples folder, so a new
    /// sample cannot be missed. It runs only where the folder is present: a test binary run on
    /// another machine skips it, and the list above is still embedded.
    #[test]
    fn the_embedded_samples_cover_every_hosts_state_file() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/state/samples");
        if !dir.is_dir() {
            return;
        }
        let mut on_disk = Vec::new();
        for (sub, prefix) in [("", ""), ("invalid", "invalid/")] {
            for entry in std::fs::read_dir(dir.join(sub)).unwrap() {
                let entry = entry.unwrap();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("hosts.state.") && entry.path().is_file() {
                    on_disk.push(format!("{prefix}{name}"));
                }
            }
        }
        on_disk.sort();
        let mut embedded: Vec<String> = VALID_SAMPLES
            .iter()
            .chain(INVALID_SAMPLES.iter())
            .map(|(name, _)| (*name).to_string())
            .collect();
        embedded.sort();
        assert_eq!(on_disk, embedded);
    }

    #[test]
    fn the_normalized_form_is_the_contracts() {
        for ok in ["a", "0", "ab", "a-b", "swimcoach", &"a".repeat(32)] {
            assert!(is_normalized_project(ok), "{ok}");
        }
        for bad in [
            "",
            "-",
            "a-",
            "-a",
            "A",
            "a_b",
            "a b",
            "a\n",
            "..",
            "a/b",
            &"a".repeat(33),
        ] {
            assert!(!is_normalized_project(bad), "{bad:?}");
        }
    }
}
