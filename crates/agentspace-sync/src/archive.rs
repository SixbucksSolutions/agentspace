//! The archive a provisioning run sends a new host on its first connection (docs/operator.md, provision;
//! D244 B3; its form is [`HostSetup`]'s).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **It is one gzip'd tar**: `manifest.json` first, then the platform's scripts, each of the sync row's
//!   files as `system/<name>`, the CA's line as `system/agentspace_ca.pub`, and the laptop's `CLAUDE.md`
//!   when there is one.
//! - **Every entry is a regular file of mode 0600**, in the ustar format, with no user, no group and one
//!   fixed time, so nothing of the laptop but the files' own bytes is in it.
//! - **A name that the format or the host's end would not take MUST fail, and MUST NOT be cut short**: one
//!   over 100 characters, one with any other character than [`is_good_path`] allows, or one given twice.
//! - **The manifest names every other entry with its SHA-256**, and the host checks each before it uses any.

use std::io::Write;

use agentspace_operator_api::{Failure, HostSetup, SyncPlan};
use flate2::Compression;
use flate2::write::GzEncoder;

use crate::fingerprint::sha256_hex;
use crate::step_failed;

/// The manifest's name in the archive.
const MANIFEST: &str = "manifest.json";
/// The most characters of an entry's name: what ustar's own name field holds.
const NAME_LIMIT: usize = 100;
/// A tar's block, which every header is and every file is filled up to.
const BLOCK: usize = 512;
/// The time every entry has, 2020-01-01 in UTC. A time that is not long past or ahead makes no tar warn.
const ENTRY_TIME: u64 = 1_577_836_800;

/// One file of the archive: its path there, and its bytes.
struct Entry<'a> {
    path: String,
    bytes: &'a [u8],
}

/// The whole archive for a host whose rows are `setup` and `rows`. `ca_line` is the CA's derived public key
/// line with its line feed, and `claude_md` the laptop's `CLAUDE.md`, or `None` when it has none.
pub(crate) fn build(
    setup: &HostSetup,
    rows: &SyncPlan,
    ca_line: &[u8],
    claude_md: Option<&[u8]>,
) -> Result<Vec<u8>, Failure> {
    let entry = |path: &str, bytes| Entry {
        path: path.to_string(),
        bytes,
    };
    let mut entries: Vec<Entry> = setup.scripts.iter().map(|(p, b)| entry(p, *b)).collect();
    let system = rows.files.iter();
    entries.extend(system.map(|(name, bytes)| entry(&format!("system/{name}"), *bytes)));
    entries.push(entry("system/agentspace_ca.pub", ca_line));
    entries.extend(claude_md.map(|bytes| entry("CLAUDE.md", bytes)));

    let manifest = manifest(&entries)?;
    let mut tar = Vec::new();
    add_file(&mut tar, MANIFEST, manifest.as_bytes());
    for e in &entries {
        add_file(&mut tar, &e.path, e.bytes);
    }
    // A tar ends in two blocks of zeros.
    tar.resize(tar.len() + 2 * BLOCK, 0);
    gzip(&tar)
}

/// `bytes`, gzip'd at level 9.
pub(crate) fn gzip(bytes: &[u8]) -> Result<Vec<u8>, Failure> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(bytes)
        .and_then(|()| encoder.finish())
        .map_err(|e| {
            step_failed(&format!(
                "agentspace: What the host is set up with could not be compressed: {}.",
                crate::provision::error_text(&e)
            ))
        })
}

/// The manifest's text for `entries`, which fails for a path that MUST NOT be sent.
fn manifest(entries: &[Entry]) -> Result<String, Failure> {
    let mut text = String::from("{\"format\":1,\"entries\":[\n");
    for (n, e) in entries.iter().enumerate() {
        let twice = entries[..n].iter().any(|before| before.path == e.path);
        if !is_good_path(&e.path) || twice || e.path == MANIFEST {
            return Err(step_failed(&format!(
                "agentspace: The file '{}' cannot be sent to the host under that name.",
                crate::provision::log_reason(&e.path)
            )));
        }
        let comma = if n + 1 < entries.len() { "," } else { "" };
        text.push_str(&format!(
            "{{\"path\":\"{}\",\"sha256\":\"{}\"}}{comma}\n",
            e.path,
            sha256_hex(e.bytes)
        ));
    }
    text.push_str("]}\n");
    Ok(text)
}

/// Whether `path` is one the archive can hold: 1 to 100 of the letters, the digits, `.`, `_`, `-` and `/`,
/// which starts with none of the last four but `_` and has no `..`.
fn is_good_path(path: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"._-/".contains(&b);
    (1..=NAME_LIMIT).contains(&path.len())
        && path.bytes().all(plain)
        && !path.starts_with(['.', '-', '/'])
        && !path.contains("..")
}

/// Adds one regular file to `tar`: its ustar header, its bytes, and zeros up to the next block.
fn add_file(tar: &mut Vec<u8>, path: &str, bytes: &[u8]) {
    tar.extend_from_slice(&header(path, bytes.len()));
    tar.extend_from_slice(bytes);
    tar.resize(tar.len().next_multiple_of(BLOCK), 0);
}

/// The ustar header of a regular file of mode 0600 whose name is `path`, of at most 100 bytes, and whose
/// size is `size`, under 8 GiB.
fn header(path: &str, size: usize) -> [u8; BLOCK] {
    let mut block = [0u8; BLOCK];
    let mut put = |at: usize, field: &[u8]| block[at..at + field.len()].copy_from_slice(field);
    put(0, path.as_bytes());
    put(100, b"0000600\0");
    // The user, then the group: none.
    put(108, b"0000000\0");
    put(116, b"0000000\0");
    put(124, format!("{size:011o}\0").as_bytes());
    put(136, format!("{ENTRY_TIME:011o}\0").as_bytes());
    // The checksum is made with its own field as spaces.
    put(148, b"        ");
    put(156, b"0");
    put(257, b"ustar\x0000");
    // The two device numbers.
    put(329, b"0000000\0");
    put(337, b"0000000\0");
    let sum: u32 = block.iter().map(|b| u32::from(*b)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    block
}

#[cfg(test)]
mod tests {
    use super::*;
    use agentspace_operator_api::HostPlatform;
    use std::io::Read;

    /// `linux/arm64`'s sync row with `files` for its own.
    fn rows(files: &'static [(&'static str, &'static [u8])]) -> SyncPlan {
        SyncPlan {
            files,
            ..agentspace_platforms::LINUX_ARM64.sync_plan().unwrap()
        }
    }

    fn setup(scripts: &'static [(&'static str, &'static [u8])]) -> HostSetup {
        HostSetup {
            scripts,
            run_command: "run".to_string(),
            localswim_command: "localswim".to_string(),
        }
    }

    fn unzipped(archive: &[u8]) -> Vec<u8> {
        let mut tar = Vec::new();
        flate2::read::GzDecoder::new(archive)
            .read_to_end(&mut tar)
            .unwrap();
        tar
    }

    /// Each file of a tar as its name and its bytes, by the header's own fields.
    fn files_of(tar: &[u8]) -> Vec<(String, Vec<u8>)> {
        let text = |field: &[u8]| {
            let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
            String::from_utf8(field[..end].to_vec()).unwrap()
        };
        let mut files = Vec::new();
        let mut at = 0;
        while tar[at..at + BLOCK].iter().any(|b| *b != 0) {
            let head = &tar[at..at + BLOCK];
            let size = usize::from_str_radix(&text(&head[124..136]), 8).unwrap();
            at += BLOCK;
            files.push((text(&head[..100]), tar[at..at + size].to_vec()));
            at += size.next_multiple_of(BLOCK);
        }
        assert_eq!(tar.len(), at + 2 * BLOCK, "Two blocks of zeros end it");
        files
    }

    const SCRIPTS: &[(&str, &[u8])] = &[("setup.sh", b"one"), ("bootstrap.sh", b"")];
    const FILES: &[(&str, &[u8])] = &[("install.sh", b"two\n"), ("a/b.conf", b"\0\xff")];

    /// The archive's files in their order, and the manifest's exact text.
    #[test]
    fn the_archive_holds_its_files_in_order_and_a_manifest_of_every_other_one() {
        let built = build(
            &setup(SCRIPTS),
            &rows(FILES),
            b"key line\n",
            Some(b"# Notes"),
        )
        .unwrap();
        let files = files_of(&unzipped(&built));
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "manifest.json",
                "setup.sh",
                "bootstrap.sh",
                "system/install.sh",
                "system/a/b.conf",
                "system/agentspace_ca.pub",
                "CLAUDE.md"
            ]
        );
        let line = |path: &str, bytes: &[u8]| {
            format!(
                "{{\"path\":\"{path}\",\"sha256\":\"{}\"}}",
                sha256_hex(bytes)
            )
        };
        let want = format!(
            "{{\"format\":1,\"entries\":[\n{},\n{},\n{},\n{},\n{},\n{}\n]}}\n",
            line("setup.sh", b"one"),
            line("bootstrap.sh", b""),
            line("system/install.sh", b"two\n"),
            line("system/a/b.conf", b"\0\xff"),
            line("system/agentspace_ca.pub", b"key line\n"),
            line("CLAUDE.md", b"# Notes"),
        );
        assert_eq!(String::from_utf8(files[0].1.clone()).unwrap(), want);
        assert_eq!(files[4].1, b"\0\xff");
        assert_eq!(files[6].1, b"# Notes");
    }

    #[test]
    fn a_laptop_with_no_claude_md_sends_none() {
        let built = build(&setup(SCRIPTS), &rows(FILES), b"key line\n", None).unwrap();
        let files = files_of(&unzipped(&built));
        assert_eq!(files.len(), 6);
        assert!(files.iter().all(|(name, _)| name != "CLAUDE.md"));
        assert!(
            !String::from_utf8(files[0].1.clone())
                .unwrap()
                .contains("CLAUDE.md")
        );
    }

    /// A name of 100 characters is sent whole, and one of 101 fails, as does any other the host would refuse. (plant l16)
    #[test]
    fn a_name_the_archive_cannot_hold_fails_and_is_never_cut() {
        const HUNDRED: &str = "abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghij";
        const LONGER: &str = "abcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijabcdefghijk";
        assert_eq!((HUNDRED.len(), LONGER.len()), (100, 101));
        let built = build(&setup(&[(HUNDRED, b"x")]), &rows(FILES), b"k\n", None).unwrap();
        assert_eq!(files_of(&unzipped(&built))[1].0, HUNDRED);
        const BAD: [&[(&str, &[u8])]; 9] = [
            &[(LONGER, b"x")],
            &[("", b"x")],
            &[("/etc/x", b"x")],
            &[("-rf", b"x")],
            &[(".hidden", b"x")],
            &[("a/../b", b"x")],
            &[("a b", b"x")],
            &[("manifest.json", b"x")],
            &[("same", b"x"), ("same", b"y")],
        ];
        for scripts in BAD {
            let path = scripts.last().unwrap().0;
            let failure = build(&setup(scripts), &rows(FILES), b"k\n", None).unwrap_err();
            assert_eq!(
                failure.message,
                format!(
                    "agentspace: The file '{path}' cannot be sent to the host under that name."
                )
            );
        }
    }

    /// A header is ustar's: the magic, the mode, no owner, a regular file, and a checksum that adds up.
    #[test]
    fn a_header_is_a_regular_file_of_mode_0600_with_a_right_checksum() {
        let mut head = header("setup.sh", 1000);
        assert_eq!(&head[100..108], b"0000600\0");
        assert_eq!(&head[108..124], b"0000000\x000000000\0");
        assert_eq!(&head[124..136], b"00000001750\0");
        assert_eq!(head[156], b'0');
        assert_eq!(&head[257..265], b"ustar\x0000");
        let written = head[148..156].to_vec();
        head[148..156].fill(b' ');
        let sum: u32 = head.iter().map(|b| u32::from(*b)).sum();
        assert_eq!(written, format!("{sum:06o}\0 ").as_bytes());
    }

    /// Every file the real Linux rows send can be sent.
    #[test]
    fn every_linux_file_has_a_name_the_archive_takes() {
        for platform in [
            &agentspace_platforms::LINUX_ARM64 as &dyn HostPlatform,
            &agentspace_platforms::LINUX_AMD64,
        ] {
            let plan = platform.sync_plan().unwrap();
            let own = platform.host_setup().unwrap();
            let setup = own.unwrap_or_else(|| setup(SCRIPTS));
            build(&setup, &plan, b"k\n", Some(b"x")).unwrap();
        }
    }
}
