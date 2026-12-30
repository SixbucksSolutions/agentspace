//! A project's stable alias (docs/state.md, "A project's stable alias"; D118, #0281; the
//! architect's rulings P1, P2 and P11 for v1.0-T00b, pins S-MARK, S-TIE, S-EXPIRED, S-DRIVER and
//! S-WARN). E1.0-T00-S02.
//!
//! RFC 2119 keywords in these comments, and the capitals are load-bearing. Every folder is a
//! throwaway one, and no test reads or writes the real `.ssh` or `.agentspace` (P10). Each test
//! asserts one outcome and names the plant of the story's brief it is meant to fail on, or says
//! that it guards a rule no plant breaks.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use agentspace_alias::{
    AliasFailureKind, AliasFile, StableDone, StableLease, StableNumber, StableWhy,
    alias_file_bytes, check_alias_owner, keep_stable_alias, remove_alias, remove_host_alias,
    stable_alias_name, stable_warning, write_alias, write_host_alias,
};

/// The reading's time of every write here.
const NOW: i64 = 1_800_000_000;

const A: &str = "aaaaaaaa-1111-4111-8111-111111111111";
const B: &str = "bbbbbbbb-2222-4222-8222-222222222222";
const C: &str = "cccccccc-3333-4333-8333-333333333333";

/// The OpenSSH client folder's throwaway home, removed when dropped.
struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Home {
    fn new(tag: &str) -> Home {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let n = COUNT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "agentspace-stable-alias-{}-{tag}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("ssh")).unwrap();
        Home(root)
    }

    fn ssh(&self) -> PathBuf {
        self.0.join("ssh")
    }

    fn aliases(&self) -> PathBuf {
        self.ssh().join("agentspace.d")
    }

    fn stable(&self, project: &str, platform: &str) -> PathBuf {
        self.aliases().join(stable_alias_name(project, platform))
    }

    /// Writes the lease's alias file as the EC2 driver writes it, and returns its bytes.
    fn put_lease(&self, id: &str, project: &str) -> Vec<u8> {
        let alias = lease_alias(project, id);
        let proxy = format!("\"C:\\tools\\agentspace-ssh-proxy.exe\" {alias}");
        let bytes = alias_file_bytes(&AliasFile {
            id,
            comment: "Written by agentspace. Do not edit.",
            alias: &alias,
            user: "ubuntu",
            key_path: "C:/h/.agentspace/leases/x/id_ed25519",
            cert_path: "C:/h/.agentspace/leases/x/id_ed25519-cert.pub",
            host_key_alias: "agentspace-host.swimcoach",
            known_hosts: "C:/h/.agentspace/known_hosts",
            proxy_command: &proxy,
        })
        .unwrap();
        fs::create_dir_all(self.aliases()).unwrap();
        fs::write(self.aliases().join(&alias), &bytes).unwrap();
        bytes
    }

    fn keep(
        &self,
        leases: &[StableLease<'_>],
        project: &str,
        platform: &str,
    ) -> Result<StableDone, StableWhy> {
        let number = StableNumber::NotListed;
        keep_stable_alias(
            &self.ssh(),
            leases,
            &agentspace_values::HostKey::new(project, platform),
            number,
            NOW,
        )
    }
}

fn lease_alias(project: &str, id: &str) -> String {
    format!("agentspace-{project}-{}", &id[..8])
}

/// A `ready` lease of the EC2 driver, whose alias is `alias`, expiring and created as given.
fn ready<'a>(id: &'a str, alias: &'a str, expires_at: i64, created_at: i64) -> StableLease<'a> {
    StableLease {
        id,
        host: None,
        project: "swimcoach",
        platform: "linux/arm64",
        state: "ready",
        ec2: true,
        created_at: Some(created_at),
        expires_at: Some(expires_at),
        host_alias: Some(alias),
    }
}

/// The bytes docs/state.md gives the stable alias for a lease's alias file, worked out here from
/// the spec and not from the code: the owner mark, `Host <stable name>`, and every byte after the
/// lease file's second line.
fn expected(lease: &[u8], project: &str, platform: &str) -> Vec<u8> {
    let text = std::str::from_utf8(lease).unwrap();
    let mut lines = text.splitn(3, '\n');
    let _mark = lines.next().unwrap();
    let _host = lines.next().unwrap();
    let tail = lines.next().unwrap();
    let name = if platform == "linux/arm64" {
        format!("agentspace-project.{project}")
    } else {
        format!(
            "agentspace-project.{project}.{}",
            platform.replace('/', "-")
        )
    };
    format!(
        "# agentspace project alias {project} {platform}; written by agentspace; it follows the \
         project's ready lease that expires last, and MUST NOT be edited\nHost {name}\n{tail}"
    )
    .into_bytes()
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

// ---- Its name -----------------------------------------------------------------------------------

/// Plant pl07-arm64-name: the `linux/arm64` name carries no platform suffix.
#[test]
fn the_linux_arm64_name_has_no_platform_suffix() {
    assert_eq!(
        stable_alias_name("agentspace", "linux/arm64"),
        "agentspace-project.agentspace"
    );
}

/// Plant pl06-platform: another platform's name carries `<os>-<arch>`.
#[test]
fn another_platforms_name_carries_its_os_and_arch() {
    assert_eq!(
        stable_alias_name("agentspace", "windows/amd64"),
        "agentspace-project.agentspace.windows-amd64"
    );
}

/// Plant pl07-arm64-name: swimcoach's stable alias is `agentspace-project.swimcoach`.
#[test]
fn swimcoachs_stable_alias_is_agentspace_project_swimcoach() {
    let h = Home::new("box");
    h.put_lease(A, "swimcoach");
    let alias = lease_alias("swimcoach", A);
    h.keep(
        &[ready(A, &alias, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    assert!(h.aliases().join("agentspace-project.swimcoach").is_file());
}

/// Plant pl06-platform: two platforms of one project have two files, each its own.
#[test]
fn two_platforms_of_one_project_are_two_files() {
    let h = Home::new("platforms");
    h.put_lease(A, "swimcoach");
    h.put_lease(B, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let b = lease_alias("swimcoach", B);
    let mut on_amd = ready(B, &b, NOW + 60, NOW - 60);
    on_amd.platform = "linux/amd64";
    let leases = [ready(A, &a, NOW + 60, NOW - 60), on_amd];
    let _ = h.keep(&leases, "swimcoach", "linux/arm64");
    let _ = h.keep(&leases, "swimcoach", "linux/amd64");
    assert_eq!(
        names(&h.aliases()),
        [
            "agentspace-project.swimcoach",
            "agentspace-project.swimcoach.linux-amd64",
            a.as_str(),
            b.as_str(),
        ]
    );
}

// ---- Its bytes ----------------------------------------------------------------------------------

/// Plant pl13-mark: the first line is S-MARK's owner mark, byte for byte, its platform written
/// `<os>/<arch>`.
#[test]
fn the_owner_mark_is_exactly_s_marks_form() {
    let h = Home::new("mark");
    h.put_lease(A, "swimcoach");
    let alias = lease_alias("swimcoach", A);
    h.keep(
        &[ready(A, &alias, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    let bytes = fs::read(h.stable("swimcoach", "linux/arm64")).unwrap();
    let first = bytes.split(|&b| b == b'\n').next().unwrap();
    assert_eq!(
        std::str::from_utf8(first).unwrap(),
        "# agentspace project alias swimcoach linux/arm64; written by agentspace; it follows the \
         project's ready lease that expires last, and MUST NOT be edited"
    );
}

/// Plant pl14-copy: the file is the lease's alias file with its first two lines replaced and
/// every other byte kept.
#[test]
fn the_copy_changes_only_the_first_two_lines() {
    let h = Home::new("copy");
    let lease = h.put_lease(A, "swimcoach");
    let alias = lease_alias("swimcoach", A);
    h.keep(
        &[ready(A, &alias, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    assert_eq!(
        fs::read(h.stable("swimcoach", "linux/arm64")).unwrap(),
        expected(&lease, "swimcoach", "linux/arm64")
    );
}

/// Plant pl14-copy: the ProxyCommand keeps naming the lease's own alias, never the stable one.
#[test]
fn the_proxycommand_keeps_naming_the_leases_own_alias() {
    let h = Home::new("proxy");
    h.put_lease(A, "swimcoach");
    let alias = lease_alias("swimcoach", A);
    h.keep(
        &[ready(A, &alias, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    let text = fs::read_to_string(h.stable("swimcoach", "linux/arm64")).unwrap();
    let proxy = text
        .lines()
        .find(|l| l.trim_start().starts_with("ProxyCommand "))
        .unwrap();
    assert!(proxy.ends_with(&format!(" {alias}")), "{proxy}");
}

// ---- The lease it points at ---------------------------------------------------------------------

/// Plant pl08-by-created: the latest `expires_at` wins over a newer `created_at`.
#[test]
fn the_latest_expiry_wins_over_a_newer_creation() {
    let h = Home::new("by-expiry");
    let later = h.put_lease(A, "swimcoach");
    h.put_lease(B, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let b = lease_alias("swimcoach", B);
    let leases = [
        ready(A, &a, NOW + 7200, NOW - 600),
        ready(B, &b, NOW + 3600, NOW - 60),
    ];
    h.keep(&leases, "swimcoach", "linux/arm64").unwrap();
    assert_eq!(
        fs::read(h.stable("swimcoach", "linux/arm64")).unwrap(),
        expected(&later, "swimcoach", "linux/arm64")
    );
}

/// Plant pl16-no-created: of the same `expires_at`, the newest `created_at` wins (D118's second
/// key). The newer lease has the smaller ID, so the ID's tie-break alone would take the other.
#[test]
fn a_tie_on_expiry_takes_the_newest_creation() {
    let h = Home::new("by-created");
    let newer = h.put_lease(A, "swimcoach");
    h.put_lease(B, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let b = lease_alias("swimcoach", B);
    let leases = [
        ready(A, &a, NOW + 3600, NOW - 60),
        ready(B, &b, NOW + 3600, NOW - 600),
    ];
    h.keep(&leases, "swimcoach", "linux/arm64").unwrap();
    assert_eq!(
        fs::read(h.stable("swimcoach", "linux/arm64")).unwrap(),
        expected(&newer, "swimcoach", "linux/arm64")
    );
}

/// Plant pl09-tie: of the same two times, the greatest lease ID wins (pin S-TIE), whatever the
/// order of the records.
#[test]
fn a_tie_on_both_times_takes_the_greatest_id() {
    let h = Home::new("by-id");
    h.put_lease(A, "swimcoach");
    let greatest = h.put_lease(C, "swimcoach");
    h.put_lease(B, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let b = lease_alias("swimcoach", B);
    let c = lease_alias("swimcoach", C);
    let leases = [
        ready(B, &b, NOW + 3600, NOW - 60),
        ready(C, &c, NOW + 3600, NOW - 60),
        ready(A, &a, NOW + 3600, NOW - 60),
    ];
    h.keep(&leases, "swimcoach", "linux/arm64").unwrap();
    assert_eq!(
        fs::read(h.stable("swimcoach", "linux/arm64")).unwrap(),
        expected(&greatest, "swimcoach", "linux/arm64")
    );
}

/// Plant pl10-expired: a lease stored `ready` whose `expires_at` is the reading's time is
/// `expired`, and is never chosen (pin S-EXPIRED), so nothing is written.
#[test]
fn a_lease_at_its_expiry_is_not_chosen_and_nothing_is_written() {
    let h = Home::new("expired");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let _ = h.keep(&[ready(A, &a, NOW, NOW - 3600)], "swimcoach", "linux/arm64");
    assert!(!h.stable("swimcoach", "linux/arm64").exists());
}

/// Plant pl05-remove: with no `ready` lease of the project on the platform left, the stable alias
/// is removed.
#[test]
fn with_no_ready_lease_left_the_stable_alias_is_removed() {
    let h = Home::new("removed");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let mut live = ready(A, &a, NOW + 60, NOW - 60);
    h.keep(std::slice::from_ref(&live), "swimcoach", "linux/arm64")
        .unwrap();
    live.state = "released";
    let _ = h.keep(&[live], "swimcoach", "linux/arm64");
    assert!(!h.stable("swimcoach", "linux/arm64").exists());
}

/// Pin S-DRIVER, which no plant of the 15 breaks: a lease another driver placed is never chosen.
#[test]
fn a_lease_of_another_driver_is_never_chosen() {
    let h = Home::new("driver");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let mut other = ready(A, &a, NOW + 60, NOW - 60);
    other.ec2 = false;
    let _ = h.keep(&[other], "swimcoach", "linux/arm64");
    assert!(!h.stable("swimcoach", "linux/arm64").exists());
}

// ---- A write ------------------------------------------------------------------------------------

/// No plant of the 15: bytes that would not change are not written, so the file keeps its time.
#[test]
fn equal_bytes_write_nothing() {
    let h = Home::new("equal");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let leases = [ready(A, &a, NOW + 60, NOW - 60)];
    h.keep(&leases, "swimcoach", "linux/arm64").unwrap();
    let path = h.stable("swimcoach", "linux/arm64");
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let _ = h.keep(&leases, "swimcoach", "linux/arm64");
    assert_eq!(fs::metadata(&path).unwrap().modified().unwrap(), old);
}

/// No plant of the 15: the temporary file is made in the OpenSSH client folder, never in
/// `agentspace.d`, and does not stay.
#[test]
fn no_temporary_file_stays_in_either_folder() {
    let h = Home::new("temporary");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    let mut both = names(&h.ssh());
    both.extend(names(&h.aliases()));
    assert_eq!(
        both,
        ["agentspace.d", "agentspace-project.swimcoach", a.as_str()]
    );
}

/// No plant of the 15: a file at its place that is not its own (a person's, a lease's, a host's,
/// another platform's or another project's stable alias) fails the write, and is kept as it was.
#[test]
fn a_file_at_its_place_that_is_not_its_own_is_refused_and_kept() {
    let others: [&[u8]; 5] = [
        b"Host mine\n  User me\n",
        format!("# agentspace lease {A}; x\nHost y\n")
            .leak()
            .as_bytes(),
        b"# agentspace host swimcoach; x\nHost y\n",
        b"# agentspace project alias swimcoach linux/amd64; x\nHost y\n",
        b"# agentspace project alias other linux/arm64; x\nHost y\n",
    ];
    for other in others {
        let h = Home::new("foreign");
        h.put_lease(A, "swimcoach");
        let a = lease_alias("swimcoach", A);
        let path = h.stable("swimcoach", "linux/arm64");
        fs::write(&path, other).unwrap();
        let got = h.keep(
            &[ready(A, &a, NOW + 60, NOW - 60)],
            "swimcoach",
            "linux/arm64",
        );
        assert_eq!(
            (got, fs::read(&path).unwrap()),
            (Err(StableWhy::Foreign), other.to_vec()),
            "{}",
            String::from_utf8_lossy(other)
        );
    }
}

/// No plant of the 15: with no lease left, a file at its place that is not its own is never
/// removed, and the write fails.
#[test]
fn with_no_lease_a_file_that_is_not_its_own_is_not_removed() {
    let h = Home::new("foreign-removal");
    fs::create_dir_all(h.aliases()).unwrap();
    let path = h.stable("swimcoach", "linux/arm64");
    fs::write(&path, b"Host mine\n").unwrap();
    let got = h.keep(&[], "swimcoach", "linux/arm64");
    assert_eq!(
        (got, fs::read(&path).unwrap()),
        (Err(StableWhy::Foreign), b"Host mine\n".to_vec())
    );
}

/// No plant of the 15: a folder at its place fails the write and is never replaced or removed.
#[test]
fn a_folder_at_its_place_is_refused_and_kept() {
    let h = Home::new("folder");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let path = h.stable("swimcoach", "linux/arm64");
    fs::create_dir_all(path.join("inside")).unwrap();
    let got = h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    );
    assert_eq!(
        (got, names(&path)),
        (Err(StableWhy::NotAFile), vec!["inside".to_string()])
    );
}

/// No plant of the 15: a directory junction, a reparse point, at its place is never followed,
/// replaced or removed, and fails the write.
#[cfg(windows)]
#[test]
fn a_junction_at_its_place_is_never_followed() {
    let h = Home::new("junction");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let target = h.0.join("target");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("kept"), b"kept").unwrap();
    let path = h.stable("swimcoach", "linux/arm64");
    let made = std::process::Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&path)
        .arg(&target)
        .output()
        .unwrap();
    assert!(made.status.success(), "The junction can be made");
    let got = h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    );
    let still_a_link = fs::symlink_metadata(&path)
        .map(|m| m.file_type().is_symlink() || !m.is_file())
        .unwrap_or(false);
    assert_eq!(
        (got, names(&target), still_a_link),
        (Err(StableWhy::NotAFile), vec!["kept".to_string()], true)
    );
}

/// No plant of the 15: a chosen lease whose alias file is missing fails the copy, and the stable
/// alias stays as it was.
#[test]
fn a_missing_lease_alias_file_fails_the_copy_and_leaves_the_stable_alias() {
    let h = Home::new("missing");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    let b = lease_alias("swimcoach", B);
    h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    let path = h.stable("swimcoach", "linux/arm64");
    let before = fs::read(&path).unwrap();
    let leases = [
        ready(A, &a, NOW + 60, NOW - 60),
        ready(B, &b, NOW + 120, NOW - 60),
    ];
    let got = h.keep(&leases, "swimcoach", "linux/arm64");
    assert_eq!(
        (got, fs::read(&path).unwrap()),
        (Err(StableWhy::CopyFailed), before)
    );
}

/// No plant of the 15: an alias file whose first line names another lease, or whose second line is
/// not `Host <alias>`, is not copied.
#[test]
fn a_lease_alias_file_that_is_not_that_leases_is_not_copied() {
    let a = lease_alias("swimcoach", A);
    for bytes in [
        format!("# agentspace lease {B}; x\nHost {a}\n  User u\n"),
        format!("# agentspace lease {A}; x\nHost other\n  User u\n"),
        format!("# agentspace lease {A}; x\n  User u\nHost {a}\n"),
        format!("# agentspace lease {A}; x"),
    ] {
        let h = Home::new("not-its-own");
        fs::create_dir_all(h.aliases()).unwrap();
        fs::write(h.aliases().join(&a), &bytes).unwrap();
        let got = h.keep(
            &[ready(A, &a, NOW + 60, NOW - 60)],
            "swimcoach",
            "linux/arm64",
        );
        assert_eq!(
            (got, h.stable("swimcoach", "linux/arm64").exists()),
            (Err(StableWhy::CopyFailed), false),
            "{bytes}"
        );
    }
}

/// Plant pl15-file-first: with a lease chosen, a file where `agentspace.d` has to be fails the
/// write with its own why, checked before the copy (the architect's ruling P12), so the copy's why
/// is not given.
#[test]
fn a_file_where_agentspace_d_has_to_be_fails_the_write_with_a_lease_chosen() {
    let h = Home::new("dir-file-lease");
    fs::write(h.aliases(), b"x").unwrap();
    let a = lease_alias("swimcoach", A);
    let got = h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    );
    assert_eq!(got, Err(StableWhy::AliasDirIsFile));
}

/// Plant pl15-file-first: with no lease chosen, a file where `agentspace.d` has to be still fails
/// the write with its own why (P12), and is never taken for nothing there.
#[test]
fn a_file_where_agentspace_d_has_to_be_fails_the_write_with_no_lease_chosen() {
    let h = Home::new("dir-file-none");
    fs::write(h.aliases(), b"x").unwrap();
    let got = h.keep(&[], "swimcoach", "linux/arm64");
    assert_eq!(got, Err(StableWhy::AliasDirIsFile));
}

/// Plant pl15-file-first: with a lease chosen, a file where the OpenSSH client folder has to be
/// fails the write with its own why, checked before the copy (P12), so the copy's why is not
/// given.
#[test]
fn a_file_where_the_ssh_folder_has_to_be_fails_the_write_with_a_lease_chosen() {
    let h = Home::new("ssh-file-lease");
    fs::remove_dir_all(h.ssh()).unwrap();
    fs::write(h.ssh(), b"x").unwrap();
    let a = lease_alias("swimcoach", A);
    let got = h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    );
    assert_eq!(got, Err(StableWhy::SshDirIsFile));
}

/// Plant pl15-file-first: with no lease chosen, a file where the OpenSSH client folder has to be
/// still fails the write with its own why (P12), and is never taken for nothing there.
#[test]
fn a_file_where_the_ssh_folder_has_to_be_fails_the_write_with_no_lease_chosen() {
    let h = Home::new("ssh-file-none");
    fs::remove_dir_all(h.ssh()).unwrap();
    fs::write(h.ssh(), b"x").unwrap();
    let got = h.keep(&[], "swimcoach", "linux/arm64");
    assert_eq!(got, Err(StableWhy::SshDirIsFile));
}

// ---- Its owner mark, and the other writers (P1, P2) ---------------------------------------------

/// P2, which no plant of the 15 breaks: a lease's write, check and removal treat a stable alias as
/// a file with no owner mark of theirs, and change nothing.
#[test]
fn a_lease_writer_leaves_a_stable_alias_alone() {
    let h = Home::new("lease-writer");
    h.put_lease(A, "swimcoach");
    let a = lease_alias("swimcoach", A);
    h.keep(
        &[ready(A, &a, NOW + 60, NOW - 60)],
        "swimcoach",
        "linux/arm64",
    )
    .unwrap();
    let name = stable_alias_name("swimcoach", "linux/arm64");
    let path = h.stable("swimcoach", "linux/arm64");
    let before = fs::read(&path).unwrap();
    let kinds = [
        write_alias(&h.ssh(), &name, A, b"# agentspace lease x; y\n").map_err(|e| e.kind),
        check_alias_owner(&h.ssh(), &name, A).map_err(|e| e.kind),
        remove_alias(&h.ssh(), &name, A).map_err(|e| e.kind),
    ];
    assert_eq!(
        (kinds, fs::read(&path).unwrap()),
        ([Err(AliasFailureKind::Foreign); 3], before)
    );
}

/// P2, which no plant of the 15 breaks: an operator's write and removal of a host's alias treat a
/// stable alias's mark as no host's, and change nothing.
#[test]
fn an_operator_writer_leaves_a_file_with_the_stable_mark_alone() {
    let h = Home::new("operator-writer");
    fs::create_dir_all(h.aliases()).unwrap();
    let path = h.aliases().join("agentspace-host.swimcoach");
    let marked = b"# agentspace project alias swimcoach linux/arm64; x\nHost y\n";
    fs::write(&path, marked).unwrap();
    let kinds = [
        write_host_alias(&h.ssh(), "swimcoach", b"# agentspace host swimcoach; x\n")
            .map_err(|e| e.kind),
        remove_host_alias(&h.ssh(), "swimcoach").map_err(|e| e.kind),
    ];
    assert_eq!(
        (kinds, fs::read(&path).unwrap()),
        ([Err(AliasFailureKind::Foreign); 2], marked.to_vec())
    );
}

// ---- Its warning (pin S-WARN) -------------------------------------------------------------------

/// Plant pl06-platform: pin S-WARN's line, exactly, for another platform's stable alias, whose
/// name in the line carries the platform.
#[test]
fn the_warning_line_is_s_warns_exactly() {
    assert_eq!(
        stable_warning(
            "renew",
            &agentspace_values::HostKey::new("agentspace", "windows/amd64"),
            StableWhy::Foreign
        ),
        "agentspace lease renew: warning: The stable host alias \
         agentspace-project.agentspace.windows-amd64 could not be updated: a file at its place is \
         not agentspace's, so a person has to move it. The next create, renew or release of the \
         project's leases on windows/amd64 updates it."
    );
}

/// No plant of the 15: docs/state.md's table of seven, row by row.
#[test]
fn each_why_is_the_tables() {
    let got: Vec<&str> = [
        StableWhy::CopyFailed,
        StableWhy::Foreign,
        StableWhy::NotAFile,
        StableWhy::SshDirIsFile,
        StableWhy::AliasDirIsFile,
        StableWhy::WriteFailed,
        StableWhy::RemoveFailed,
    ]
    .iter()
    .map(|w| w.text())
    .collect();
    assert_eq!(
        got,
        [
            "the host alias file of the lease it would point at could not be copied",
            "a file at its place is not agentspace's, so a person has to move it",
            "something at its place is not a file, so a person has to move it",
            "the OpenSSH client folder is a file, not a folder",
            "the folder for host aliases is a file, not a folder",
            "it could not be written",
            "it could not be removed",
        ]
    );
}

#[test]
fn named_host_owns_only_its_own_alias_even_when_the_sibling_lasts_longer() {
    let h = Home::new("named-host");
    let project = "swimcoach";
    let platform = "linux/arm64";
    h.put_lease(A, project);
    let bytes = h.put_lease(B, project);
    let (a, b) = (lease_alias(project, A), lease_alias(project, B));
    let mut build = ready(B, &b, NOW + 60, NOW);
    build.host = Some("build");
    let leases = [ready(A, &a, NOW + 120, NOW), build];
    h.keep(&leases, project, platform).unwrap();
    let original = h.stable(project, platform);
    let before = fs::read(&original).unwrap();
    let key = agentspace_values::HostKey::named(project, platform, "build");
    let keep = |leases: &[StableLease<'_>]| {
        keep_stable_alias(&h.ssh(), leases, &key, StableNumber::Listed(1), NOW)
    };
    keep(&leases).unwrap();
    let path = h
        .aliases()
        .join("agentspace-project.swimcoach.linux-arm64.build");
    assert!(fs::read(&path).unwrap() == expected(&bytes, "swimcoach.linux-arm64.build", platform));
    keep(&leases[..1]).unwrap();
    assert!(!path.exists());
    assert!(fs::read(original).unwrap() == before);
    fs::write(&path, &before).unwrap();
    assert_eq!(keep(&[]), Err(StableWhy::Foreign));
    assert!(fs::read(path).unwrap() == before);
}
