//! The names of a host's stable alias on its `Host` line (docs/state.md, "A project's stable
//! alias", Its names, Its number and Its bytes; D194, Y1 to Y3 and D259 H4, H6).
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. Every folder is a
//! throwaway one, and no test reads or writes the real `.ssh` or `.agentspace`. Each `Host` line
//! expected is written out here from the spec, never made by the code under test.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use agentspace_alias::{StableDone, StableLease, StableNumber, StableWhy, keep_stable_alias};

/// The reading's time of every write here.
const NOW: i64 = 1_800_000_000;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const A_ALIAS: &str = "agentspace-swim-aaaaaaaa";
const B_ALIAS: &str = "agentspace-swim-bbbbbbbb";

/// The old name of `swim`'s stable alias on `linux/arm64`, which is its file's name.
const OLD: &str = "agentspace-project.swim";

/// The owner mark of `swim`'s stable alias on `linux/arm64`, without its LF.
const MARK: &str = "# agentspace project alias swim linux/arm64; written by agentspace; it follows \
                    the project's ready lease that expires last, and MUST NOT be edited";

/// The `Host` line of the old form.
const OLD_LINE: &str = "Host agentspace-project.swim\n";

/// The preferred name and the file name, with no number available.
const UNNUMBERED: &str = "Host swim-architect.swim.project.agentspace agentspace-project.swim\n";

/// The OpenSSH client folder, a throwaway one, removed when dropped.
struct Ssh(PathBuf);

impl Drop for Ssh {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What follows the first two lines of the alias file of the lease `alias` names, a CRLF and a
/// missing last LF included, so that a changed byte shows.
fn tail(alias: &str) -> String {
    format!("  User ubuntu\n  IdentityFile \"C:/h/{alias}\"\r\n  ProxyCommand \"p\" {alias}")
}

impl Ssh {
    /// A folder holding both leases' alias files.
    fn new() -> Ssh {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let ssh =
            Ssh(std::env::temp_dir()
                .join(format!("agentspace-stable-name-{}-{n}", std::process::id())));
        let _ = fs::remove_dir_all(&ssh.0);
        fs::create_dir_all(ssh.0.join("agentspace.d")).unwrap();
        for (id, alias) in [(A, A_ALIAS), (B, B_ALIAS)] {
            ssh.put(
                alias,
                &format!("# agentspace lease {id}; x\nHost {alias}\n{}", tail(alias)),
            );
        }
        ssh
    }

    fn put(&self, name: &str, text: &str) {
        fs::write(self.0.join("agentspace.d").join(name), text).unwrap();
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.0.join("agentspace.d").join(name)).unwrap()
    }

    fn keep(&self, lease: StableLease<'_>, number: StableNumber) -> Result<StableDone, StableWhy> {
        let (project, platform) = (lease.project, lease.platform);
        keep_stable_alias(
            &self.0,
            &[lease],
            &agentspace_values::HostKey::new(project, platform),
            number,
            NOW,
        )
    }
}

/// A `ready` lease of `swim` on `linux/arm64`.
fn ready<'a>(id: &'a str, alias: &'a str) -> StableLease<'a> {
    StableLease {
        id,
        host: None,
        project: "swim",
        platform: "linux/arm64",
        state: "ready",
        ec2: true,
        created_at: Some(NOW - 60),
        expires_at: Some(NOW + 60),
        host_alias: Some(alias),
    }
}

/// The whole stable alias on `linux/arm64` with this `Host` line, copied from the lease `alias`
/// names.
fn file(line: &str, alias: &str) -> String {
    format!("{MARK}\n{line}{}", tail(alias))
}

/// H4, H6 and D194 N1. Numbering starts at one, with at least three digits.
#[test]
fn the_preferred_name_precedes_the_number_and_the_file_name() {
    for (place, digits) in [
        (1, "001"),
        (2, "002"),
        (12, "012"),
        (999, "999"),
        (1000, "1000"),
    ] {
        let ssh = Ssh::new();
        let done = ssh.keep(ready(A, A_ALIAS), StableNumber::Listed(place));
        assert_eq!(done, Ok(StableDone::Written), "{place}");
        let line = format!(
            "Host swim-architect.swim.project.agentspace host-{digits}.swim.project.agentspace \
             agentspace-project.swim\n"
        );
        assert!(ssh.text(OLD) == file(&line, A_ALIAS), "Place {place}");
    }
}

/// Y2. A platform that is not listed has no number. Zero is no place either.
#[test]
fn an_unlisted_platform_still_has_the_preferred_name_and_the_file_name() {
    for number in [StableNumber::NotListed, StableNumber::Listed(0)] {
        let ssh = Ssh::new();
        ssh.keep(ready(A, A_ALIAS), number).unwrap();
        assert!(ssh.text(OLD) == file(UNNUMBERED, A_ALIAS), "{number:?}");
    }
}

/// A saved file with just the file name upgrades in place and only once.
#[test]
fn an_old_form_file_becomes_the_new_form_and_a_second_write_is_unchanged() {
    let ssh = Ssh::new();
    ssh.put(OLD, &file(OLD_LINE, A_ALIAS));
    let first = ssh.keep(ready(A, A_ALIAS), StableNumber::Listed(1));
    let second = ssh.keep(ready(A, A_ALIAS), StableNumber::Listed(1));
    assert_eq!(
        (first, second),
        (Ok(StableDone::Written), Ok(StableDone::Unchanged))
    );
    let line = "Host swim-architect.swim.project.agentspace host-001.swim.project.agentspace \
                agentspace-project.swim\n";
    assert!(ssh.text(OLD) == file(line, A_ALIAS));
}

/// A readable list that omits the platform removes only the number.
#[test]
fn an_unlisted_platform_loses_only_its_number() {
    let ssh = Ssh::new();
    ssh.put(
        OLD,
        &file(
            "Host swim-architect.swim.project.agentspace host-002.swim.project.agentspace \
             agentspace-project.swim\n",
            A_ALIAS,
        ),
    );
    let done = ssh.keep(ready(A, A_ALIAS), StableNumber::NotListed);
    assert_eq!(done, Ok(StableDone::Written));
    assert!(ssh.text(OLD) == file(UNNUMBERED, A_ALIAS));
}

/// H6 and Y3. With an unreadable list the first write after v1.22 keeps
/// the number. Subsequent writes can still read it from the new form.
#[test]
fn an_unreadable_list_keeps_the_number_across_an_upgrade_and_a_change_of_lease() {
    for digits in ["001", "042", "1000"] {
        let ssh = Ssh::new();
        let old = format!("Host host-{digits}.swim.project.agentspace agentspace-project.swim\n");
        let line = format!(
            "Host swim-architect.swim.project.agentspace host-{digits}.swim.project.agentspace \
             agentspace-project.swim\n"
        );
        ssh.put(OLD, &file(&old, A_ALIAS));
        let upgrade = ssh.keep(ready(A, A_ALIAS), StableNumber::Unreadable);
        assert_eq!(upgrade, Ok(StableDone::Written));
        assert!(ssh.text(OLD) == file(&line, A_ALIAS));
        let same = ssh.keep(ready(A, A_ALIAS), StableNumber::Unreadable);
        assert_eq!(same, Ok(StableDone::Unchanged));
        let other = ssh.keep(ready(B, B_ALIAS), StableNumber::Unreadable);
        assert_eq!(other, Ok(StableDone::Written));
        assert!(ssh.text(OLD) == file(&line, B_ALIAS));
    }
}

#[test]
fn an_unreadable_list_and_no_file_give_no_number() {
    let ssh = Ssh::new();
    let done = ssh.keep(ready(A, A_ALIAS), StableNumber::Unreadable);
    assert_eq!(done, Ok(StableDone::Written));
    assert!(ssh.text(OLD) == file(UNNUMBERED, A_ALIAS));
}

/// Y3. Only exact lines of the previous and current forms carry a number.
#[test]
fn a_host_line_of_any_other_form_carries_no_number() {
    for (what, line) in [
        (
            "Another project in the new name",
            "Host host-002.other.project.agentspace agentspace-project.swim\n",
        ),
        (
            "Another project in the old name",
            "Host host-002.swim.project.agentspace agentspace-project.other\n",
        ),
        (
            "The names swapped",
            "Host agentspace-project.swim host-002.swim.project.agentspace\n",
        ),
        (
            "One digit",
            "Host host-1.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "Four digits for 1",
            "Host host-0001.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "Zero",
            "Host host-000.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "A sign",
            "Host host-+02.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "No digits",
            "Host host-.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "Two spaces between the names",
            "Host host-002.swim.project.agentspace  agentspace-project.swim\n",
        ),
        (
            "Two spaces after Host",
            "Host  host-002.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "A trailing space",
            "Host host-002.swim.project.agentspace agentspace-project.swim \n",
        ),
        (
            "CRLF",
            "Host host-002.swim.project.agentspace agentspace-project.swim\r\n",
        ),
        (
            "A third name",
            "Host host-002.swim.project.agentspace agentspace-project.swim more\n",
        ),
        ("No second name", "Host host-002.swim.project.agentspace\n"),
        (
            "Another platform's old name",
            "Host host-002.swim.project.agentspace agentspace-project.swim.linux-amd64\n",
        ),
        (
            "Host in lower case",
            "host host-002.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "A number too large for the type",
            "Host host-99999999999999999999999999.swim.project.agentspace agentspace-project.swim\n",
        ),
        (
            "Another host in the preferred name",
            "Host swim-builder.swim.project.agentspace host-002.swim.project.agentspace \
             agentspace-project.swim\n",
        ),
        (
            "An extra space in the current form",
            "Host swim-architect.swim.project.agentspace  host-002.swim.project.agentspace \
             agentspace-project.swim\n",
        ),
    ] {
        let ssh = Ssh::new();
        ssh.put(OLD, &file(line, A_ALIAS));
        let done = ssh.keep(ready(A, A_ALIAS), StableNumber::Unreadable);
        assert_eq!(done, Ok(StableDone::Written), "{what}");
        assert!(ssh.text(OLD) == file(UNNUMBERED, A_ALIAS), "{what}");
    }
}

/// Y3: a file that ends before its `Host` line does, or whose exact `Host` line is not its second,
/// carries no number.
#[test]
fn a_file_with_no_whole_host_line_second_carries_no_number() {
    let line = "Host host-002.swim.project.agentspace agentspace-project.swim\n";
    for text in [
        MARK.to_string(),
        format!("{MARK}\n"),
        format!("{MARK}\n{}", line.trim_end()),
        format!("{MARK}\n\n{line}"),
    ] {
        let ssh = Ssh::new();
        ssh.put(OLD, &text);
        let done = ssh.keep(ready(A, A_ALIAS), StableNumber::Unreadable);
        assert_eq!(done, Ok(StableDone::Written));
        assert!(ssh.text(OLD) == file(UNNUMBERED, A_ALIAS));
    }
}

/// Y3: a file whose owner mark is not this alias's own is refused as before, whatever its `Host`
/// line says, and is kept as it was.
#[test]
fn a_file_with_a_foreign_mark_is_refused_and_kept() {
    let line = "Host host-002.swim.project.agentspace agentspace-project.swim\n";
    for mark in [
        "# agentspace project alias other linux/arm64; x",
        "# agentspace project alias swim linux/amd64; x",
        "# my own",
    ] {
        for number in [
            StableNumber::Listed(1),
            StableNumber::NotListed,
            StableNumber::Unreadable,
        ] {
            let ssh = Ssh::new();
            let before = format!("{mark}\n{line}  User me\n");
            ssh.put(OLD, &before);
            let done = ssh.keep(ready(A, A_ALIAS), number);
            assert_eq!(done, Err(StableWhy::Foreign), "{mark} {number:?}");
            assert_eq!(ssh.text(OLD), before, "{mark} {number:?}");
        }
    }
}

/// The Windows host keeps both of its old names behind its preferred name.
#[test]
fn another_platforms_host_line_has_its_own_number_and_its_own_old_name() {
    let ssh = Ssh::new();
    let mut lease = ready(A, A_ALIAS);
    lease.platform = "windows/amd64";
    ssh.keep(lease, StableNumber::Listed(3)).unwrap();
    let text = ssh.text("agentspace-project.swim.windows-amd64");
    assert_eq!(
        text.lines().nth(1),
        Some(
            "Host swim-gpu-desktop.swim.project.agentspace host-003.swim.project.agentspace \
              agentspace-project.swim.windows-amd64"
        )
    );
}
