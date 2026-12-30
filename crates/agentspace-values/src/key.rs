//! Host identity and canonical names (docs/state.md, D91 and D259 H1, H5 and H7).
//! RFC 2119 keywords in this module state requirements.

/// The platform of every host before v0.12, and of a registry record without `platform` (D91,
/// D101).
pub const LINUX_ARM64: &str = "linux/arm64";

/// The prefix of every `linux/arm64` host's stack (D44, D128).
const STACK_PREFIX: &str = "agentspace-host-";

/// The prefix of a host's operator alias and of its key's name in agentspace's `known_hosts` (D47).
const ALIAS_PREFIX: &str = "agentspace-host.";

/// A host's project, platform and hostname, in their stored forms. Nothing here
/// normalizes a stored name. A caller MUST check [`HostKey::is_valid`] before
/// making a path from an untrusted key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HostKey {
    /// The project the host serves.
    pub project: String,
    /// The platform the host serves, `<os>/<arch>`.
    pub platform: String,
    /// The hostname, including for an older record that left it out.
    pub host: String,
}

impl HostKey {
    /// The default host for the platform (D259 H5).
    pub fn new(project: impl Into<String>, platform: impl Into<String>) -> Self {
        let platform = platform.into();
        let host = default_host(&platform);
        Self::named(project, platform, host)
    }

    /// A particular host, with all three members used as given.
    pub fn named(
        project: impl Into<String>,
        platform: impl Into<String>,
        host: impl Into<String>,
    ) -> Self {
        Self {
            project: project.into(),
            platform: platform.into(),
            host: host.into(),
        }
    }

    /// A key from stored fields. Only an absent hostname means the default.
    pub fn from_parts(project: &str, platform: &str, host: Option<&str>) -> Self {
        Self::named(
            project,
            platform,
            host.unwrap_or_else(|| default_host(platform)),
        )
    }

    /// Whether these stored fields identify this host, without allocating a key.
    pub fn matches(&self, project: &str, platform: &str, host: Option<&str>) -> bool {
        self.project == project
            && self.platform == platform
            && self.host == host.unwrap_or_else(|| default_host(platform))
    }

    /// Whether this host keeps the platform's original names (D259 H5).
    pub fn is_default(&self) -> bool {
        self.host == default_host(&self.platform)
    }

    /// The value of the operator's `-Host` argument (D260 P2). The platform
    /// is a separate argument, never part of this name.
    pub fn operator_host(&self) -> String {
        if self.is_default() {
            self.project.clone()
        } else {
            format!("{}.{}", self.project, self.host)
        }
    }

    /// The optional hostname a registry writer stores (D259 H5).
    pub fn record_host(&self) -> Option<&str> {
        (!self.is_default()).then_some(&self.host)
    }

    /// Inverse of [`HostKey::host_name`]. A second spelling for the same key is refused.
    pub fn parse_host_name(name: &str) -> Option<Self> {
        let mut parts = name.split('.');
        let project = parts.next()?;
        let key = match parts.next() {
            None => Self::linux_arm64(project),
            Some(platform) => {
                let (os, arch) = platform.split_once('-')?;
                Self::from_parts(project, &format!("{os}/{arch}"), parts.next())
            }
        };
        (key.is_valid() && key.host_name() == name).then_some(key)
    }

    /// Reads a canonical host name only for platforms supported by the driver.
    pub fn parse_supported(name: &str) -> Option<Self> {
        Self::parse_host_name(name).filter(|key| {
            matches!(
                key.platform.as_str(),
                LINUX_ARM64 | "linux/amd64" | "windows/amd64"
            )
        })
    }

    /// The `linux/arm64` host of `project`: the host every function that takes a project alone
    /// means (E0.12-T02-S01).
    pub fn linux_arm64(project: impl Into<String>) -> HostKey {
        HostKey::new(project, LINUX_ARM64)
    }

    /// Whether the platform is `linux/arm64`, compared exactly.
    pub fn is_linux_arm64(&self) -> bool {
        self.platform == LINUX_ARM64
    }

    /// Whether a name or a path MAY be made from the key: the project is in the lease contract's
    /// normalized form, and the platform is a registry record's form, `^[a-z0-9]+/[a-z0-9]+$` with
    /// an architecture other than `aarch64` (docs/state.md, the member table's `platform`). A
    /// platform with a variant makes no host, so it makes no key that is valid.
    pub fn is_valid(&self) -> bool {
        is_normalized_project(&self.project)
            && is_host_platform(&self.platform)
            && is_host_name_form(&self.host)
    }

    /// An older host keeps its original name. Every other host carries the
    /// platform, even on Linux arm64, followed by its hostname (D259 H7).
    pub fn host_name(&self) -> String {
        if !self.is_default() {
            format!(
                "{}.{}.{}",
                self.project,
                platform_in_name(&self.platform),
                self.host
            )
        } else if self.is_linux_arm64() {
            self.project.clone()
        } else {
            format!("{}.{}", self.project, platform_in_name(&self.platform))
        }
    }

    /// The host's name on Tailscale, at most 63 characters on Windows (D208 S5, D259 H7).
    pub fn tailscale_name(&self) -> String {
        if self.is_default() {
            self.host_name().replace('.', "-")
        } else {
            format!("{}-{}", self.project, self.host)
        }
    }

    /// The stack's name keeps D91's prefix for the platform. Only a host
    /// outside D259 H5 has the suffix `--<hostname>`.
    pub fn stack_name(&self) -> String {
        let mut stack = if self.is_linux_arm64() {
            format!("{STACK_PREFIX}{}", self.project)
        } else {
            format!(
                "agentspace-{}-host-{}",
                platform_in_name(&self.platform),
                self.project
            )
        };
        if !self.is_default() {
            stack.push_str("--");
            stack.push_str(&self.host);
        }
        stack
    }

    /// The host's operator alias, its file's name in `agentspace.d` and its `Host` name (D47,
    /// D91): `agentspace-host.<host name>`, swimcoach's `agentspace-host.swimcoach` included (D128).
    pub fn operator_alias(&self) -> String {
        format!("{ALIAS_PREFIX}{}", self.host_name())
    }

    /// The name of the host's key in agentspace's `known_hosts`, and so a lease alias's
    /// `HostKeyAlias` on a host of an ordinary record: the same string as
    /// [`HostKey::operator_alias`], since D91's table gives one name for both.
    pub fn host_key_name(&self) -> String {
        self.operator_alias()
    }

    /// The name of the host's folder in `%USERPROFILE%\.agentspace\hosts`: its host name (D48, D55,
    /// D91).
    pub fn folder_name(&self) -> String {
        self.host_name()
    }
}

/// The hostname of a record without `host` (D259 H5). An unsupported platform
/// keeps its old project-and-platform name too.
pub fn default_host(platform: &str) -> &'static str {
    match platform {
        "windows/amd64" => "gpu-desktop",
        "linux/amd64" => "architect-amd64",
        _ => "architect",
    }
}

/// Whether the stored hostname has D259 H3's spelling. As with disk names,
/// the check for words that say nothing belongs to the request.
pub fn is_host_name_form(s: &str) -> bool {
    s.len() >= 3
        && super::is_dashed_name(s, 30)
        && !s.contains("--")
        && !s.bytes().any(|b| b.is_ascii_uppercase())
}

/// Whether the stored project is in the lease contract's normalized form.
pub fn is_normalized_project(s: &str) -> bool {
    super::is_dashed_name(s, 32) && !s.bytes().any(|b| b.is_ascii_uppercase())
}

/// A normalized platform as a name writes it, `<os>-<arch>`: every `/` written `-` (D91). A
/// registry record's platform holds exactly one.
pub fn platform_in_name(platform: &str) -> String {
    platform.replace('/', "-")
}

/// Whether `s` is a platform in a registry record's form (docs/state.md, the member table's
/// `platform`): `^[a-z0-9]+/[a-z0-9]+$`, with no variant, and not one whose architecture is
/// `aarch64`, which normalizes to `arm64`.
pub fn is_host_platform(s: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    match s.split_once('/') {
        Some((os, arch)) => plain(os) && plain(arch) && arch != "aarch64",
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linux_arm64_hosts_names_are_byte_for_byte_v011s() {
        let k = HostKey::linux_arm64("agentspace");
        assert_eq!(k.platform, "linux/arm64");
        assert_eq!(k.host_name(), "agentspace");
        assert_eq!(k.stack_name(), "agentspace-host-agentspace");
        assert_eq!(k.operator_alias(), "agentspace-host.agentspace");
        assert_eq!(k.host_key_name(), "agentspace-host.agentspace");
        assert_eq!(k.folder_name(), "agentspace");
        let b = HostKey::linux_arm64("swimcoach");
        assert_eq!(b.stack_name(), "agentspace-host-swimcoach");
        assert_eq!(b.operator_alias(), "agentspace-host.swimcoach");
        assert_eq!(b.folder_name(), "swimcoach");
    }

    #[test]
    fn another_platforms_names_carry_it_written_with_a_dash() {
        let w = HostKey::new("agentspace", "windows/amd64");
        assert_eq!(w.host_name(), "agentspace.windows-amd64");
        assert_eq!(w.stack_name(), "agentspace-windows-amd64-host-agentspace");
        assert_eq!(
            w.operator_alias(),
            "agentspace-host.agentspace.windows-amd64"
        );
        assert_eq!(w.host_key_name(), w.operator_alias());
        assert_eq!(w.folder_name(), "agentspace.windows-amd64");
        let l = HostKey::new("swimcoach", "linux/amd64");
        assert_eq!(l.stack_name(), "agentspace-linux-amd64-host-swimcoach");
        assert_eq!(l.host_name(), "swimcoach.linux-amd64");
        assert_eq!(platform_in_name("linux/amd64"), "linux-amd64");
    }

    #[test]
    fn the_longest_names_stay_inside_their_limits() {
        let k = HostKey::new("a".repeat(32), "windows/amd64");
        assert_eq!(k.stack_name().len(), 62);
        assert_eq!(k.operator_alias().len(), 62);
    }

    /// The host's script takes a name of 1 to 63 letters, digits and hyphens, with no hyphen first or
    /// last.
    #[test]
    fn a_name_on_tailscale_has_no_dot_and_the_longest_fits() {
        let name = |project: &str| HostKey::new(project, "windows/amd64").tailscale_name();
        assert_eq!(name("gpu"), "gpu-windows-amd64");
        let longest = name(&"a".repeat(32));
        assert_eq!(longest.len(), 46);
        assert!(
            longest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        );
    }

    #[test]
    fn a_key_is_valid_only_with_a_normalized_project_and_a_records_platform() {
        for ok in ["linux/arm64", "linux/amd64", "windows/amd64", "example/one"] {
            assert!(HostKey::new("p", ok).is_valid(), "{ok}");
        }
        for bad in [
            "",
            "linux",
            "linux/",
            "/arm64",
            "Linux/arm64",
            "linux/amd64/v3",
            "linux/aarch64",
            "linux/arm64\n",
            "linux-arm64",
            "../x",
            "a/b/c",
        ] {
            assert!(!HostKey::new("p", bad).is_valid(), "{bad:?}");
        }
        assert!(!HostKey::new("P", "linux/amd64").is_valid());
        assert!(!HostKey::new("a.b", "linux/amd64").is_valid());
    }
    #[test]
    fn named_host_has_one_spelling_on_each_platform() {
        for (platform, original, old_name) in [
            ("linux/arm64", "architect", "demo"),
            ("linux/amd64", "architect-amd64", "demo.linux-amd64"),
            ("windows/amd64", "gpu-desktop", "demo.windows-amd64"),
        ] {
            let old = HostKey::new("demo", platform);
            assert_eq!(old.host, original);
            assert_eq!(HostKey::parse_host_name(old_name), Some(old.clone()));
            assert_eq!(old.operator_host(), "demo");
            let part = platform.replace('/', "-");
            let key = HostKey::named("demo", platform, "0789-win-test-01");
            let name = format!("demo.{part}.0789-win-test-01");
            assert_eq!(HostKey::parse_host_name(&name), Some(key.clone()));
            assert_eq!(key.folder_name(), name);
            assert_eq!(key.operator_alias(), format!("agentspace-host.{name}"));
            assert_eq!(
                key.stack_name(),
                format!("{}--0789-win-test-01", old.stack_name())
            );
            assert_eq!(key.tailscale_name(), "demo-0789-win-test-01");
            assert_eq!(key.operator_host(), "demo.0789-win-test-01");
            assert!(HostKey::parse_host_name(&format!("demo.{part}.{original}")).is_none());
        }
        for name in [
            "demo.linux-arm64",
            "demo.linux-arm64.build.more",
            "demo.linux-arm64.two--words",
            "demo.linux-arm64.Demo",
            "demo.windows-amd64.ab",
            "demo.windows-amd64.",
        ] {
            assert!(HostKey::parse_host_name(name).is_none());
        }
        let longest = HostKey::named("a".repeat(32), "windows/amd64", "b".repeat(30));
        assert_eq!(longest.tailscale_name().len(), 63);
        assert_eq!(
            HostKey::parse_supported(&longest.host_name()),
            Some(longest)
        );
    }
}
