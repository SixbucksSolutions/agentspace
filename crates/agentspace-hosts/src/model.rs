//! The host registry's records, their names and their bytes (docs/state.md, The host registry).

use crate::error::Invalid;
use crate::json;
use crate::key::{HostKey, LINUX_ARM64, default_host};
use agentspace_state::{parse_time, validate_schema};
pub use agentspace_values::is_normalized_project;
use serde_json::{Map, Value};
use std::collections::HashSet;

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
    /// A hostname other than the default for this platform (D259 H5).
    pub host: Option<String>,
    /// From v0.12, the record's `platform` member exactly as read (D91, D101; docs/state.md, "A
    /// record's `platform`"): `None` when the member is absent, which means `linux/arm64`, and the
    /// string as stored when it is present, so a record a person wrote with
    /// `"platform":"linux/arm64"` keeps it through every rewrite. Every writer keeps it exactly as
    /// it read it, and only the writer that adds a record sets it: [`Host::new`] gives `None` for a
    /// `linux/arm64` host and the platform for any other. [`Host::platform`] reads it.
    pub platform: Option<String>,
    /// From v1.11 (D183 R1, D184 L4): the region the host was made in, which it keeps for life.
    /// `None` when the record has no `region` member or names `us-east-2`, which a reader takes as
    /// equal to absent; a writer writes it after `platform`, and omits it for `None`, so a record
    /// naming `us-east-2` is written back without it. [`Host::region`] reads it.
    pub region: Option<String>,
    /// The host's CloudFormation stack, given by [`HostKey::stack_name`] (D259 H7).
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
    /// From v1.06 (D162 Q2): the end of the host's last full provisioning run that succeeded and
    /// recorded its fingerprint, UTC, the same string that run gave `last_success_at`. Kept as the
    /// string it is stored as, written after `last_success_at`, and present exactly when
    /// `fingerprint` is in every record a writer makes. Every writer keeps it exactly as it read
    /// it, but for the run's end, step 4.2 of a run, a run that only changes the host's size, which puts
    /// it back (D244 B4), and a person's `deploy` (docs/state.md, "Who writes it").
    pub full_run_at: Option<String>,
    /// From v1.06 (D162 Q2, Q3): what that full run sent the host, its five parts, written after
    /// `full_run_at`. Every writer keeps it exactly as it read it, as `full_run_at`.
    pub fingerprint: Option<Fingerprint>,
}

/// A host's fingerprint (D162 Q3; docs/state.md, The host registry): what a full provisioning run
/// sends a host, in five strings, each of its schema's form. A quick start is made only while all
/// five equal what a full run would send now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    /// The SHA-256, 64 lowercase hex digits, of the platform's host files, sorted by name.
    pub system: String,
    /// The CA's fingerprint, `SHA256:` and 43 base64 characters, as `sync`'s CA check gives it.
    pub ca: String,
    /// The SHA-256 of the laptop's `CLAUDE.md`, or `absent` when it has none.
    pub claude_md: String,
    /// The localswim checkout's commit, one space and `go version`'s output, or `absent` when
    /// `sync` skips the localswim CLI.
    pub localswim: String,
    /// The SHA-256 of the running operator's own executable.
    pub operator: String,
}

/// The word a fingerprint's part holds for something the laptop does not have.
pub const ABSENT: &str = "absent";

/// Whether `s` is `n` lowercase hex digits and nothing else.
fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl Fingerprint {
    /// The fingerprint's parts by name, in the order of the schema and of the record's bytes.
    pub fn parts(&self) -> [(&'static str, &str); 5] {
        [
            ("system", &self.system),
            ("ca", &self.ca),
            ("claude_md", &self.claude_md),
            ("localswim", &self.localswim),
            ("operator", &self.operator),
        ]
    }

    /// The name of the first part, in [`Fingerprint::parts`]' order, that is not of its schema's
    /// form, or `None` when every part is (schemas/state/hosts.state.schema.json, `fingerprint`):
    /// `system` and `operator` 64 lowercase hex digits; `ca` `SHA256:` and 43 base64 characters
    /// with no padding; `claude_md` 64 lowercase hex digits or `absent`; `localswim` `absent`, or
    /// 40 lowercase hex digits, one space, then `go` and at least one more character, with no
    /// carriage return or line feed anywhere.
    pub fn bad_part(&self) -> Option<&'static str> {
        let ca_ok = self.ca.strip_prefix("SHA256:").is_some_and(|b64| {
            b64.len() == 43
                && b64
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        });
        let b = self.localswim.as_bytes();
        let localswim_ok = self.localswim == ABSENT
            || (b.len() > 43
                && b[..40]
                    .iter()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
                && b[40..].starts_with(b" go")
                && !b.iter().any(|c| *c == b'\r' || *c == b'\n'));
        let checks = [
            ("system", is_hex(&self.system, 64)),
            ("ca", ca_ok),
            (
                "claude_md",
                self.claude_md == ABSENT || is_hex(&self.claude_md, 64),
            ),
            ("localswim", localswim_ok),
            ("operator", is_hex(&self.operator, 64)),
        ];
        checks.iter().find(|(_, ok)| !ok).map(|(name, _)| *name)
    }
}

impl Host {
    /// The record a writer adds for the host `key` (docs/state.md, "Who writes it"): its project, its
    /// `platform` only when it is not `linux/arm64` (pin P16), its hostname unless the default, its stack and state,
    /// and no other member. A record added this way has no `instance_type` and no
    /// `last_success_at`.
    pub fn new(key: &HostKey, state: HostState) -> Host {
        Host {
            project: key.project.clone(),
            platform: (!key.is_linux_arm64()).then(|| key.platform.clone()),
            host: key.record_host().map(str::to_owned),
            region: None,
            stack: key.stack_name(),
            state,
            instance_id: None,
            instance_type: None,
            last_attempt_at: None,
            last_success_at: None,
            full_run_at: None,
            fingerprint: None,
        }
    }

    /// The record's platform: its `platform` member, or `linux/arm64` when the member is absent
    /// (D101). A stored platform is never normalized.
    pub fn platform(&self) -> &str {
        self.platform.as_deref().unwrap_or(LINUX_ARM64)
    }

    /// The record's region (D183 R1, D184 L4): its `region` member, or
    /// [`DEFAULT_REGION`](agentspace_operator_api::DEFAULT_REGION) when it has none. Every AWS call
    /// about the host names it (D183 R2).
    pub fn region(&self) -> &str {
        self.region
            .as_deref()
            .unwrap_or(agentspace_operator_api::DEFAULT_REGION)
    }

    /// The hostname, including when omitted on a default host.
    pub fn hostname(&self) -> &str {
        self.host
            .as_deref()
            .unwrap_or_else(|| default_host(self.platform()))
    }

    /// The record's full key (D259 H1, H5).
    pub fn key(&self) -> HostKey {
        HostKey::from_parts(&self.project, self.platform(), self.host.as_deref())
    }

    /// Whether the project, platform and hostname identify this host.
    pub fn is_for(&self, key: &HostKey) -> bool {
        key.matches(&self.project, self.platform(), self.host.as_deref())
    }
}

/// The host registry: one record per host, in the order they were added. Its `version` is always 0.
/// A missing file reads as one with no records, `Hosts::default()` (D128, which ends D45's seed).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hosts {
    pub hosts: Vec<Host>,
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

/// The record of `project`'s `linux/arm64` host, whatever its state: [`host_for_keyed`] of
/// [`HostKey::linux_arm64`]. A record of the project on another platform is never it.
pub fn host_for<'a>(hosts: &'a Hosts, project: &str) -> Option<&'a Host> {
    host_for_keyed(hosts, &HostKey::linux_arm64(project))
}

/// The record of the host `key`, whatever its state. For an older record,
/// the platform and hostname defaults of D91 and D259 H5 apply.
pub fn host_for_keyed<'a>(hosts: &'a Hosts, key: &HostKey) -> Option<&'a Host> {
    hosts.hosts.iter().find(|h| h.is_for(key))
}

/// The host a connection for `project`'s `linux/arm64` lease goes to: [`target_for_keyed`] of
/// [`HostKey::linux_arm64`].
pub fn target_for<'a>(hosts: &'a Hosts, project: &str) -> Option<&'a Host> {
    target_for_keyed(hosts, &HostKey::linux_arm64(project))
}

/// The host a connection for a `ready` lease of the host `key` goes to (docs/state.md, "Which host
/// a connection reaches"; D91, D128, D144 C2): `Some` of the key's record when it is `ready`, and
/// `None` otherwise, on every platform: a project with no record, or with a record that is not
/// `ready`, reaches no host, and its lease is refused with no tunnel.
pub fn target_for_keyed<'a>(hosts: &'a Hosts, key: &HostKey) -> Option<&'a Host> {
    host_for_keyed(hosts, key).filter(|host| host.state == HostState::Ready)
}

fn text(o: &Map<String, Value>, key: &str) -> Result<Option<String>, Invalid> {
    match o.get(key) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(Invalid::Schema),
    }
}

/// A record's `fingerprint`, which the schema has already checked: an object of exactly five
/// strings.
fn fingerprint_from(o: &Map<String, Value>) -> Result<Option<Fingerprint>, Invalid> {
    let Some(v) = o.get("fingerprint") else {
        return Ok(None);
    };
    let f = v.as_object().ok_or(Invalid::Schema)?;
    let part = |name: &str| text(f, name)?.ok_or(Invalid::Schema);
    Ok(Some(Fingerprint {
        system: part("system")?,
        ca: part("ca")?,
        claude_md: part("claude_md")?,
        localswim: part("localswim")?,
        operator: part("operator")?,
    }))
}

fn record_from(v: &Value) -> Result<Host, Invalid> {
    let o = v.as_object().ok_or(Invalid::Schema)?;
    let platform = text(o, "platform")?;
    let default = default_host(platform.as_deref().unwrap_or(LINUX_ARM64));
    Ok(Host {
        project: text(o, "project")?.ok_or(Invalid::Schema)?,
        platform,
        host: text(o, "host")?.filter(|name| name != default),
        // An explicit us-east-2 reads as absent (D183 R1).
        region: text(o, "region")?.filter(|r| r != agentspace_operator_api::DEFAULT_REGION),
        stack: text(o, "stack")?.ok_or(Invalid::Schema)?,
        state: text(o, "state")?
            .as_deref()
            .and_then(HostState::from_text)
            .ok_or(Invalid::Schema)?,
        instance_id: text(o, "instance_id")?,
        instance_type: text(o, "instance_type")?,
        last_attempt_at: text(o, "last_attempt_at")?,
        last_success_at: text(o, "last_success_at")?,
        full_run_at: text(o, "full_run_at")?,
        fingerprint: fingerprint_from(o)?,
    })
}

/// The rules the schema cannot check (docs/state.md, "What makes a file not valid, beyond its
/// schema"), and the times that name no real instant:
/// 1. A project uses a hostname once across all platforms (D259 H1).
/// 2. Each stack belongs to one host and equals its key's [`HostKey::stack_name`].
fn check_rules(hosts: &[Host]) -> Result<(), Invalid> {
    let mut seen = HashSet::new();
    if !hosts
        .iter()
        .all(|h| seen.insert((h.project.as_str(), h.hostname())))
    {
        return Err(Invalid::RepeatedProject);
    }
    let mut stacks = HashSet::new();
    if hosts
        .iter()
        .any(|h| h.stack != h.key().stack_name() || !stacks.insert(h.stack.as_str()))
    {
        return Err(Invalid::StackOfAnotherProject);
    }
    if hosts.iter().any(|h| {
        [&h.last_attempt_at, &h.last_success_at, &h.full_run_at]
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
/// records sharing a project and hostname, a reused or mismatched stack and a time that names
/// no real instant each make it invalid. A record's `platform` is read as stored.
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
        if let Some(name) = h
            .host
            .as_deref()
            .filter(|name| *name != default_host(h.platform()))
        {
            out.push_str(",\"host\":");
            out.push_str(&json::quote(name));
        }
        // The member as read: written exactly when the record holds it (pin P16).
        if let Some(platform) = &h.platform {
            out.push_str(",\"platform\":");
            out.push_str(&json::quote(platform));
        }
        // Written after platform, and only for a region other than us-east-2 (D183 R1): a record
        // given an explicit us-east-2 is written without it, as a reader takes it.
        if let Some(region) = h
            .region
            .as_deref()
            .filter(|r| *r != agentspace_operator_api::DEFAULT_REGION)
        {
            out.push_str(",\"region\":");
            out.push_str(&json::quote(region));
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
        // From v1.06 (D162 Q2): each member as read, written exactly when the record holds it.
        if let Some(t) = &h.full_run_at {
            out.push_str(",\"full_run_at\":");
            out.push_str(&json::quote(t));
        }
        if let Some(f) = &h.fingerprint {
            out.push_str(",\"fingerprint\":{");
            for (i, (name, value)) in f.parts().iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&json::quote(name));
                out.push(':');
                out.push_str(&json::quote(value));
            }
            out.push('}');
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
            full_run_at: None,
            fingerprint: None,
            platform: None,
            host: None,
            region: None,
            project: project.to_string(),
            stack: stack.to_string(),
            state,
            instance_id: None,
            instance_type: None,
            last_attempt_at: None,
        }
    }

    /// swimcoach's record alone.
    fn one() -> Hosts {
        Hosts {
            hosts: vec![host(
                "swimcoach",
                "agentspace-host-swimcoach",
                HostState::Ready,
            )],
        }
    }

    fn two() -> Hosts {
        let mut hosts = one();
        hosts.hosts.push(Host {
            instance_id: Some("i-1234567890abcdef0".to_string()),
            last_attempt_at: Some("2026-11-20T19:05:42Z".to_string()),
            ..host("agentspace", "agentspace-host-agentspace", HostState::Ready)
        });
        hosts
    }

    #[test]
    fn the_names_are_the_pinned_forms() {
        assert_eq!(stack_name("agentspace"), "agentspace-host-agentspace");
        assert_eq!(host_alias("agentspace"), "agentspace-host.agentspace");
        assert_eq!(stack_name("swimcoach"), "agentspace-host-swimcoach");
        assert_eq!(host_alias("swimcoach"), "agentspace-host.swimcoach");
    }

    #[test]
    fn a_registry_with_no_records_serializes_and_reads_back() {
        let bytes = serialize(&Hosts::default()).unwrap();
        assert_eq!(bytes, b"{\"version\":0,\"hosts\":[]}\n");
        assert_eq!(parse(&bytes).unwrap(), Hosts::default());
    }

    #[test]
    fn one_record_serializes_to_its_bytes_and_reads_back() {
        let bytes = serialize(&one()).unwrap();
        assert_eq!(
            bytes,
            b"{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"}]}\n"
        );
        assert_eq!(parse(&bytes).unwrap(), one());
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
        let text = br#"{"hosts":[{"state":"ready","stack":"agentspace-host-swimcoach","project":"swimcoach"}],"version":0.0}"#;
        assert_eq!(parse(text).unwrap(), one());
    }

    fn refused(text: &str) -> Invalid {
        parse(text.as_bytes()).unwrap_err()
    }

    const SWIM: &str =
        r#"{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}"#;

    fn doc(records: &[&str]) -> String {
        format!("{{\"version\":0,\"hosts\":[{}]}}", records.join(","))
    }

    #[test]
    fn each_rule_beyond_the_schema_is_refused() {
        // Rule 1: two records share a project.
        let a = r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"ready"}"#;
        assert_eq!(refused(&doc(&[SWIM, a, a])), Invalid::RepeatedProject);
        // Rule 2: a stack of another project.
        let b = r#"{"project":"agentspace","stack":"agentspace-host-swimcoach","state":"ready"}"#;
        assert_eq!(refused(&doc(&[SWIM, b])), Invalid::StackOfAnotherProject);
        // A registry of one record, or of none, is valid (D128).
        assert_eq!(parse(doc(&[a]).as_bytes()).unwrap().hosts.len(), 1);
        assert_eq!(parse(doc(&[]).as_bytes()).unwrap(), Hosts::default());
        // Two equal records are two records of one key.
        assert_eq!(refused(&doc(&[SWIM, SWIM])), Invalid::RepeatedProject);
        // A time that matches its pattern and names no instant. A leap second, `:60`, does not
        // match the pattern, so the schema refuses it.
        for t in ["2026-02-30T00:00:00Z", "2026-04-31T00:00:00Z"] {
            let r = format!(
                r#"{{"project":"agentspace","stack":"agentspace-host-agentspace","state":"creating","last_attempt_at":"{t}"}}"#
            );
            assert_eq!(
                refused(&doc(&[SWIM, &r])),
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
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":null}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","region":"x"}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_id":"i-0123"}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"stopped"}]}"#,
            r#"{"version":0,"hosts":[{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","last_attempt_at":"2026-11-20T11:30:00-08:00"}]}"#,
            r#"{"version":0,"hosts":[{"project":"Swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}"#,
        ] {
            assert_eq!(refused(text), Invalid::Schema, "{text}");
        }
    }

    fn typed(instance_type: &str) -> String {
        format!(
            r#"{{"version":0,"hosts":[{{"project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready","instance_type":{instance_type}}}]}}"#
        )
    }

    #[test]
    fn the_instance_type_is_read_as_stored_and_absent_is_none() {
        let hosts = parse(typed(r#""m9g.2xlarge""#).as_bytes()).unwrap();
        assert_eq!(hosts.hosts[0].instance_type.as_deref(), Some("m9g.2xlarge"));
        assert_eq!(
            parse(doc(&[SWIM]).as_bytes()).unwrap().hosts[0].instance_type,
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
            r"{}",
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
            "{\"version\":0,\"hosts\":[{\"project\":\"swimcoach\",\"stack\":\"agentspace-host-swimcoach\",\"state\":\"ready\"},"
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
            assert_eq!(refused(&doc(&[SWIM, &rec(bad)])), Invalid::Schema, "{bad}");
        }
        assert_eq!(
            refused(&doc(&[SWIM, &rec(r#""2026-02-30T00:00:00Z""#)])),
            Invalid::TimeNamesNoInstant
        );
        let ok = parse(doc(&[SWIM, &rec(r#""2026-11-20T19:07:00Z""#)]).as_bytes()).unwrap();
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
        // time (v0.12-T01, D91), from v1.06 the fingerprint's five (D162), and from v1.11 the
        // region's (D183 R1), and from v1.23 the hostname's (D259 H3).
        assert_eq!(found.len(), 17, "{found:?}");
        for p in found {
            assert!(p.ends_with("$(?!\\n)"), "{p}");
        }
    }

    #[test]
    fn a_leap_second_is_refused_by_the_schema() {
        let r = r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"creating","last_attempt_at":"2026-11-20T23:59:60Z"}"#;
        assert_eq!(refused(&doc(&[SWIM, r])), Invalid::Schema);
    }

    #[test]
    fn an_object_naming_a_member_twice_is_refused() {
        let text = r#"{"version":0,"hosts":[{"project":"swimcoach","project":"swimcoach","stack":"agentspace-host-swimcoach","state":"ready"}]}"#;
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
        hosts.hosts[1].stack = "agentspace-host-swimcoach".to_string();
        assert_eq!(
            serialize(&hosts).unwrap_err(),
            Invalid::StackOfAnotherProject
        );
        let mut hosts = two();
        hosts.hosts[1].stack = "agentspace".to_string();
        assert_eq!(serialize(&hosts).unwrap_err(), Invalid::Schema);
        // Removing a record leaves a valid registry (D128).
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
            target_for(&hosts, "agentspace").map(|h| h.project.as_str()),
            Some("agentspace")
        );
        // swimcoach's record is a host like any other (D128).
        assert_eq!(
            target_for(&hosts, "swimcoach").map(|h| h.project.as_str()),
            Some("swimcoach")
        );
        assert_eq!(target_for(&hosts, "creating-one"), None);
        assert_eq!(target_for(&hosts, "failed-one"), None);
        assert_eq!(target_for(&hosts, "no-record"), None);
        // A record that is not ready reaches nothing.
        let mut stopped = hosts.clone();
        stopped.hosts[0].state = HostState::Failed;
        assert_eq!(target_for(&stopped, "swimcoach"), None);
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
        let text = format!("{}\n", doc(&[SWIM, ARM, WIN]));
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
        let text = format!("{}\n", doc(&[SWIM, written]));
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
        assert!(parse(doc(&[SWIM, ARM, WIN]).as_bytes()).is_ok());
        assert_eq!(refused(&doc(&[SWIM, WIN, WIN])), Invalid::RepeatedProject);
        let written = r#"{"project":"agentspace","platform":"linux/arm64","stack":"agentspace-host-agentspace","state":"ready"}"#;
        assert_eq!(
            refused(&doc(&[SWIM, ARM, written])),
            Invalid::RepeatedProject
        );
        // A second windows record of one project with another stack is still the same key.
        let win2 = r#"{"project":"agentspace","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace","state":"failed"}"#;
        assert_eq!(refused(&doc(&[SWIM, WIN, win2])), Invalid::RepeatedProject);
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
                refused(&doc(&[SWIM, bad])),
                Invalid::StackOfAnotherProject,
                "{bad}"
            );
        }
        // A platform agentspace does not support is valid when its stack is its own.
        let other = r#"{"project":"example-one","platform":"example/one","stack":"agentspace-example-one-host-example-one","state":"failed"}"#;
        assert!(parse(doc(&[SWIM, other]).as_bytes()).is_ok());
    }

    #[test]
    fn a_stack_of_no_d91_form_is_refused_by_the_schema() {
        // swimcoach's records are like any other project's (D128).
        let win = r#"{"project":"swimcoach","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-swimcoach","state":"ready"}"#;
        assert!(parse(doc(&[SWIM, win]).as_bytes()).is_ok());
        assert!(parse(doc(&[win]).as_bytes()).is_ok());
        let written = r#"{"project":"swimcoach","platform":"linux/arm64","stack":"agentspace-host-swimcoach","state":"ready"}"#;
        assert_eq!(refused(&doc(&[SWIM, written])), Invalid::RepeatedProject);
        // A stack of neither of D91's forms is not valid, on any platform and for any project.
        for bad in [
            r#"{"project":"swimcoach","stack":"swimcoach","state":"ready"}"#,
            r#"{"project":"swimcoach","platform":"linux/arm64","stack":"agentspace","state":"ready"}"#,
            r#"{"project":"agentspace","stack":"agentspace","state":"ready"}"#,
            r#"{"project":"swimcoach","platform":"windows/amd64","stack":"swimcoach","state":"ready"}"#,
        ] {
            assert_eq!(refused(&doc(&[bad])), Invalid::Schema, "{bad}");
        }
    }

    #[test]
    fn the_keyed_lookups_never_cross_platforms() {
        let hosts = parse(doc(&[SWIM, WIN]).as_bytes()).unwrap();
        // agentspace has no linux/arm64 record: its linux/arm64 lease reaches nothing (D128).
        assert!(host_for(&hosts, "agentspace").is_none());
        assert_eq!(target_for(&hosts, "agentspace"), None);
        let win = HostKey::new("agentspace", "windows/amd64");
        assert_eq!(host_for_keyed(&hosts, &win), Some(&hosts.hosts[1]));
        // A creating windows host is no target, and nothing falls back to another host.
        assert_eq!(target_for_keyed(&hosts, &win), None);
        let mut ready = hosts.clone();
        ready.hosts[1].state = HostState::Ready;
        assert_eq!(
            target_for_keyed(&ready, &win).map(|h| h.project.as_str()),
            Some("agentspace")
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
        let mut hosts = one();
        hosts.hosts.push(arm);
        hosts.hosts.push(win);
        assert_eq!(
            String::from_utf8(serialize(&hosts).unwrap()).unwrap(),
            format!(
                "{}\n",
                doc(&[
                    SWIM,
                    r#"{"project":"agentspace","stack":"agentspace-host-agentspace","state":"creating"}"#,
                    WIN
                ])
            )
        );
        // swimcoach's record a writer adds is an ordinary one (D128).
        let swim = Host::new(&HostKey::linux_arm64("swimcoach"), HostState::Ready);
        assert_eq!(swim.stack, "agentspace-host-swimcoach");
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
            assert_eq!(refused(&doc(&[SWIM, &r])), Invalid::Schema, "{p}");
        }
    }

    // The full run's record, `full_run_at` and `fingerprint` (D162 Q2, Q3).

    const HEX64: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const CA: &str = "SHA256:abcdefghijklmnopqrstuvwxyzABCDEFGHIJ+/01234";
    const COMMIT: &str = "89abcdef0123456789abcdef0123456789abcdef";

    fn print() -> Fingerprint {
        Fingerprint {
            system: HEX64.to_string(),
            ca: CA.to_string(),
            claude_md: ABSENT.to_string(),
            localswim: format!("{COMMIT} go version go1.23.4 windows/amd64"),
            operator: HEX64.replace('0', "f"),
        }
    }

    /// A record with both members, the fingerprint's parts written in its own text as given.
    fn printed(full_run_at: &str, parts: &str) -> String {
        format!(
            r#"{{"project":"agentspace","stack":"agentspace-host-agentspace","state":"ready","last_success_at":"2026-12-13T18:00:00Z","full_run_at":{full_run_at},"fingerprint":{parts}}}"#
        )
    }

    fn parts_text(f: &Fingerprint) -> String {
        format!(
            r#"{{"system":"{}","ca":"{}","claude_md":"{}","localswim":"{}","operator":"{}"}}"#,
            f.system, f.ca, f.claude_md, f.localswim, f.operator
        )
    }

    #[test]
    fn the_full_run_members_are_written_last_in_their_order_and_read_back() {
        let mut hosts = two();
        hosts.hosts[1].last_success_at = Some("2026-12-13T18:00:00Z".to_string());
        hosts.hosts[1].full_run_at = Some("2026-12-13T18:00:00Z".to_string());
        hosts.hosts[1].fingerprint = Some(print());
        assert_eq!(print().bad_part(), None);
        let text = String::from_utf8(serialize(&hosts).unwrap()).unwrap();
        assert!(text.contains(&format!(
            "\"last_success_at\":\"2026-12-13T18:00:00Z\",\"full_run_at\":\"2026-12-13T18:00:00Z\",\"fingerprint\":{}}}",
            parts_text(&print())
        )));
        assert_eq!(text.matches("full_run_at").count(), 1);
        assert_eq!(parse(text.as_bytes()).unwrap(), hosts);
        // A record without them is written as before v1.06.
        assert_eq!(
            String::from_utf8(serialize(&two()).unwrap())
                .unwrap()
                .matches("fingerprint")
                .count(),
            0
        );
        // Each part's other forms: a CLAUDE.md's hash, and a localswim CLI that is absent.
        let mut other = print();
        other.claude_md = HEX64.to_string();
        other.localswim = ABSENT.to_string();
        assert_eq!(other.bad_part(), None);
        let ok =
            parse(doc(&[&printed("\"2026-12-13T18:00:00Z\"", &parts_text(&other))]).as_bytes())
                .unwrap();
        assert_eq!(ok.hosts[0].fingerprint.as_ref(), Some(&other));
    }

    #[test]
    fn a_fingerprint_with_a_sixth_member_or_without_one_of_its_five_is_refused() {
        let at = "\"2026-12-13T18:00:00Z\"";
        let five = parts_text(&print());
        let six = five.replacen('{', r#"{"extra":"x","#, 1);
        assert_eq!(refused(&doc(&[&printed(at, &six)])), Invalid::Schema);
        for name in ["system", "ca", "claude_md", "localswim", "operator"] {
            let value = print()
                .parts()
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap()
                .1
                .to_string();
            let without = five
                .replace(&format!("\"{name}\":\"{value}\","), "")
                .replace(&format!(",\"{name}\":\"{value}\""), "");
            assert_ne!(without, five, "{name}");
            assert_eq!(
                refused(&doc(&[&printed(at, &without)])),
                Invalid::Schema,
                "{name}"
            );
        }
        for bad in ["null", "[]", r#""x""#, "{}"] {
            assert_eq!(
                refused(&doc(&[&printed(at, bad)])),
                Invalid::Schema,
                "{bad}"
            );
        }
    }

    #[test]
    fn each_fingerprint_pattern_refuses_a_value_not_of_its_form() {
        let at = "\"2026-12-13T18:00:00Z\"";
        let upper = HEX64.to_uppercase();
        let short = &HEX64[..63];
        let lf = format!("{HEX64}\n");
        let cases: Vec<(&str, String)> = vec![
            ("system", upper.clone()),
            ("system", short.to_string()),
            ("system", lf.clone()),
            ("system", ABSENT.to_string()),
            ("ca", "SHA256:abc".to_string()),
            ("ca", format!("{CA}=")),
            ("ca", CA.replace("SHA256:", "MD5:")),
            ("ca", format!("{CA}\n")),
            ("claude_md", upper.clone()),
            ("claude_md", "Absent".to_string()),
            ("claude_md", lf.clone()),
            ("localswim", COMMIT.to_string()),
            ("localswim", format!("{COMMIT} go")),
            ("localswim", format!("{COMMIT}go version go1.23.4")),
            ("localswim", format!("{} go version go1", &COMMIT[..39])),
            ("localswim", format!("{COMMIT} go version\ngo1")),
            ("localswim", format!("{COMMIT} go version\rgo1")),
            ("localswim", format!("{COMMIT} go version go1\n")),
            ("localswim", "ABSENT".to_string()),
            ("operator", upper),
            ("operator", ABSENT.to_string()),
            ("operator", lf),
        ];
        for (name, value) in cases {
            let mut f = print();
            match name {
                "system" => f.system = value.clone(),
                "ca" => f.ca = value.clone(),
                "claude_md" => f.claude_md = value.clone(),
                "localswim" => f.localswim = value.clone(),
                _ => f.operator = value.clone(),
            }
            assert_eq!(f.bad_part(), Some(name), "{name} {value:?}");
            let quoted = serde_json::to_string(&value).unwrap();
            let parts = parts_text(&print()).replace(
                &format!(
                    "\"{name}\":\"{}\"",
                    print().parts().iter().find(|(n, _)| *n == name).unwrap().1
                ),
                &format!("\"{name}\":{quoted}"),
            );
            assert_eq!(
                refused(&doc(&[&printed(at, &parts)])),
                Invalid::Schema,
                "{name} {value:?}"
            );
            // A change to such a value is not serialized.
            let mut hosts = two();
            hosts.hosts[1].fingerprint = Some(f);
            hosts.hosts[1].full_run_at = Some("2026-12-13T18:00:00Z".to_string());
            assert_eq!(
                serialize(&hosts).unwrap_err(),
                Invalid::Schema,
                "{name} {value:?}"
            );
        }
    }

    #[test]
    fn a_full_run_time_not_of_its_form_or_naming_no_instant_makes_the_file_not_valid() {
        let five = parts_text(&print());
        for bad in [
            "null",
            "4",
            r#""2026-12-13T18:00:00+00:00""#,
            r#""2026-12-13T18:00:00Z\n""#,
            r#""""#,
        ] {
            assert_eq!(
                refused(&doc(&[&printed(bad, &five)])),
                Invalid::Schema,
                "{bad}"
            );
        }
        assert_eq!(
            refused(&doc(&[&printed(r#""2026-02-30T00:00:00Z""#, &five)])),
            Invalid::TimeNamesNoInstant
        );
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

    const VALID_SAMPLES: [(&str, &str); 9] = [
        sample!("hosts.state.creating-and-failed.json"),
        sample!("hosts.state.fingerprint.json"),
        sample!("hosts.state.full.json"),
        sample!("hosts.state.instance-type-on-one.json"),
        sample!("hosts.state.instance-type.json"),
        sample!("hosts.state.last-success.json"),
        sample!("hosts.state.platform-linux-arm64-written.json"),
        sample!("hosts.state.platforms.json"),
        sample!("hosts.state.region.json"),
    ];

    const INVALID_SAMPLES: [(&str, &str); 32] = [
        sample!("invalid/hosts.state.bad-instance-id.json"),
        sample!("invalid/hosts.state.bare-array.json"),
        sample!("invalid/hosts.state.extra-member.json"),
        sample!("invalid/hosts.state.extra-top-level-member.json"),
        sample!("invalid/hosts.state.fingerprint-bad-localswim.json"),
        sample!("invalid/hosts.state.fingerprint-missing-part.json"),
        sample!("invalid/hosts.state.fingerprint-sixth-member.json"),
        sample!("invalid/hosts.state.full-run-with-offset.json"),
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
        sample!("invalid/hosts.state.platform-with-variant.json"),
        sample!("invalid/hosts.state.region-bad.json"),
        sample!("invalid/hosts.state.region-trailing-line-feed.json"),
        sample!("invalid/hosts.state.region-trailing-space.json"),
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
    #[test]
    fn named_host_registry_looks_up_the_whole_key_and_checks_name_and_stack() {
        let named = r#"{"project":"agentspace","host":"build","stack":"agentspace-host-agentspace--build","state":"creating"}"#;
        let key = HostKey::named("agentspace", "linux/arm64", "build");
        for records in [[ARM, named], [named, ARM]] {
            let text = format!("{}\n", doc(&records));
            let hosts = parse(text.as_bytes()).unwrap();
            assert_eq!(
                host_for_keyed(&hosts, &key).unwrap().state,
                HostState::Creating
            );
            assert!(target_for_keyed(&hosts, &key).is_none());
            assert!(target_for(&hosts, "agentspace").is_some());
            assert!(serialize(&hosts).unwrap() == text.as_bytes());
        }
        let original = ARM.replace("\"stack\"", r#""host":"architect","stack""#);
        let hosts = parse(doc(&[&original]).as_bytes()).unwrap();
        assert!(serialize(&hosts).unwrap() == format!("{}\n", doc(&[ARM])).as_bytes());
        let windows = r#"{"project":"agentspace","host":"build","platform":"windows/amd64","stack":"agentspace-windows-amd64-host-agentspace--build","state":"ready"}"#;
        let clash = r#"{"project":"agentspace--build","stack":"agentspace-host-agentspace--build","state":"ready"}"#;
        for other in [named, windows, clash] {
            refused(&doc(&[named, other]));
        }
        for invalid in [
            named.replace("--build", ""),
            named.replace("--build", "--other"),
            named.replace("\"build\"", "null"),
            named.replace("build", "two--words"),
        ] {
            refused(&doc(&[&invalid]));
        }
    }
}
