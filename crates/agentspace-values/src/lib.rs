//! agentspace-values (docs/decisions.md, D38).
//!
//! The accepted forms, normal forms and refusal messages of a lease's values, as
//! docs/lease-api.md's Input tolerance, Values and Messages say them. RFC 2119 keywords, and the
//! capitals are load-bearing.
//!
//! This crate is pure: it MUST NOT touch a file, the clock or the environment, and it MUST NOT
//! write to stdout or stderr or panic on any input. Every check matches the whole value. Letters
//! and digits are ASCII only, and "any case" means ASCII case.

mod disks;
mod key;
mod ttl;

pub use disks::{
    DISK_MIN_GIB, DISK_NAME_ADVICE, DiskNameError, DiskSizeError, FAST_SCRATCH, check_disk_gib,
    disk_letter, disk_max_gib, disk_name, is_disk_name_form,
};
pub use key::{
    HostKey, LINUX_ARM64, default_host, is_host_name_form, is_host_platform, is_normalized_project,
    platform_in_name,
};
pub use ttl::ttl;

/// The two codes a value check refuses with (lease-api.md, Exit codes and errors).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueCode {
    /// A value outside its accepted forms.
    InvalidValue,
    /// A well-formed value outside its allowed range.
    OutOfRange,
}

/// A refused value: its code, the field at fault without dashes, and the message for a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueError {
    pub code: ValueCode,
    pub field: &'static str,
    pub message: String,
}

/// The state names, in the order of lease-api.md's States table.
const STATE_NAMES: [&str; 5] = ["pending", "ready", "expired", "released", "unsatisfiable"];

/// Whether a character has the Unicode `White_Space` property, as Input tolerance lists it
/// character by character. U+FEFF is not whitespace.
pub(crate) fn is_trim_space(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'..='\u{000D}'
            | '\u{0020}'
            | '\u{0085}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

/// The value without the whitespace before its first and after its last other character.
pub(crate) fn trim(v: &str) -> &str {
    v.trim_matches(is_trim_space)
}

/// A value as a message quotes it: as given, untrimmed, in single quotes, with each control
/// character (U+0000 to U+001F and U+007F) written as `\u` and four lowercase hex digits.
pub fn quote(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('\'');
    for c in v.chars() {
        if c.is_ascii_control() {
            out.push_str(&format!("\\u{:04x}", c as u32));
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

fn invalid(field: &'static str, message: String) -> ValueError {
    ValueError {
        code: ValueCode::InvalidValue,
        field,
        message,
    }
}

/// Whether the whole string is one or more ASCII letters and digits.
fn is_alnum(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

/// Whether the whole string is 1 to `max` characters of ASCII letters, digits and `-`, starting
/// and ending with a letter or digit.
fn is_dashed_name(s: &str, max: usize) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= max
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')
        && b[0].is_ascii_alphanumeric()
        && b[b.len() - 1].is_ascii_alphanumeric()
}

/// A lease ID: a UUIDv4 in any case, with surrounding whitespace. Normal form: lowercase,
/// trimmed. The field is `id`.
pub fn lease_id(v: &str) -> Result<String, ValueError> {
    let t = trim(v);
    let b = t.as_bytes();
    let ok = b.len() == 36
        && b.iter().enumerate().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => *c == b'-',
            14 => *c == b'4',
            19 => matches!(*c, b'8' | b'9' | b'a' | b'b' | b'A' | b'B'),
            _ => c.is_ascii_hexdigit(),
        });
    if ok {
        Ok(t.to_ascii_lowercase())
    } else {
        Err(invalid(
            "id",
            format!(
                "Lease ID {} is not a UUIDv4. Give the id that create printed.",
                quote(v)
            ),
        ))
    }
}

/// A project: 1 to 32 letters, digits and `-`, starting and ending with a letter or digit.
/// Normal form: lowercase, trimmed. The field is `project`.
pub fn project(v: &str) -> Result<String, ValueError> {
    let t = trim(v);
    if is_dashed_name(t, 32) {
        Ok(t.to_ascii_lowercase())
    } else {
        Err(invalid(
            "project",
            format!(
                "Project {} is not a project name. Use 1 to 32 letters, digits and '-', \
                 starting and ending with a letter or digit.",
                quote(v)
            ),
        ))
    }
}

/// The name for `project create`. Two hyphens separate the project from
/// the hostname in a stack name (D259 H7). Older records stay readable.
pub fn new_project(v: &str) -> Result<String, ValueError> {
    let name = project(v)?;
    if name.contains("--") {
        return Err(invalid(
            "project",
            format!(
                "Project {} has two hyphens together. Use a single hyphen between words.",
                quote(v)
            ),
        ));
    }
    Ok(name)
}

/// A hostname as requested, without trimming or case folding (D259 H3). Only
/// requests check what the words say, so an older record stays readable.
pub fn host(v: &str) -> Result<String, ValueError> {
    const GENERIC: &[&str] = &[
        "host", "server", "machine", "box", "vm", "instance", "node", "computer", "new", "temp",
        "tmp", "linux", "windows", "win", "arm64", "amd64", "x64", "x86",
    ];
    let number = |word: &str| word.bytes().all(|b| b.is_ascii_digit());
    if is_host_name_form(v) {
        let ticket = v.split_once('-').is_some_and(|(first, rest)| {
            (4..=6).contains(&first.len())
                && number(first)
                && rest.bytes().any(|b| b.is_ascii_alphabetic())
        });
        if ticket
            || v.split('-')
                .any(|word| !number(word) && !GENERIC.contains(&word))
        {
            return Ok(v.to_owned());
        }
    }
    Err(invalid(
        "host",
        format!(
            "Host {} needs a name that says what it is for, such as architect or 0789-win-test-01. \
             Use 3 to 30 lowercase letters, digits and single hyphens, with no hyphen first or last.",
            quote(v)
        ),
    ))
}

/// The project a lease's host is for, from v1.20 (lease-api.md, For; D248): a project name by the rule of
/// [`project`], with its normal form and its message. The field is `for`.
pub fn for_project(v: &str) -> Result<String, ValueError> {
    project(v).map_err(|e| ValueError { field: "for", ..e })
}

/// A platform: `os/arch` or `os/arch/variant`. Normal form: lowercase, trimmed, `aarch64`
/// written `arm64`, `x86_64` and `x86-64` written `amd64`, and the variant `v8` of `arm64`
/// dropped. The field is `platform`.
pub fn platform(v: &str) -> Result<String, ValueError> {
    let lower = trim(v).to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    // Only the architecture MAY also be `x86_64` or `x86-64`.
    let well_formed = match parts.as_slice() {
        [os, arch] => is_alnum(os) && (is_alnum(arch) || is_x86_spelling(arch)),
        [os, arch, variant] => {
            is_alnum(os) && (is_alnum(arch) || is_x86_spelling(arch)) && is_alnum(variant)
        }
        _ => false,
    };
    if !well_formed {
        return Err(invalid(
            "platform",
            format!(
                "Platform {} is not an os/arch pair. Give one as in 'linux/arm64'.",
                quote(v)
            ),
        ));
    }
    let arch = match parts[1] {
        "aarch64" => "arm64",
        "x86_64" | "x86-64" => "amd64",
        other => other,
    };
    Ok(match parts.get(2) {
        Some(&"v8") if arch == "arm64" => format!("{}/{arch}", parts[0]),
        Some(variant) => format!("{}/{arch}/{variant}", parts[0]),
        None => format!("{}/{arch}", parts[0]),
    })
}

fn is_x86_spelling(s: &str) -> bool {
    s == "x86_64" || s == "x86-64"
}

/// A profile: `name` or `name@version`. Normal form: lowercase, trimmed, leading zeros dropped
/// from the version. The field is `profile`.
pub fn profile(v: &str) -> Result<String, ValueError> {
    let refused = || {
        invalid(
            "profile",
            format!(
                "Profile {} is not a profile name. Give name or name@version, as in \
                 'agent-linux'; a version is 1 or more.",
                quote(v)
            ),
        )
    };
    let lower = trim(v).to_ascii_lowercase();
    let (name, version) = match lower.split_once('@') {
        Some((n, ver)) => (n, Some(ver)),
        None => (lower.as_str(), None),
    };
    if !is_dashed_name(name, 64) {
        return Err(refused());
    }
    match version {
        None => Ok(name.to_string()),
        Some(ver) => {
            if ver.is_empty() || !ver.bytes().all(|b| b.is_ascii_digit()) {
                return Err(refused());
            }
            let digits = ver.trim_start_matches('0');
            if digits.is_empty() {
                return Err(refused());
            }
            Ok(format!("{name}@{digits}"))
        }
    }
}

/// A size: 1 to 8 letters and digits. Normal form: lowercase, trimmed. The field is `size`.
pub fn size(v: &str) -> Result<String, ValueError> {
    let t = trim(v);
    if is_alnum(t) && t.len() <= 8 {
        Ok(t.to_ascii_lowercase())
    } else {
        Err(invalid(
            "size",
            format!(
                "Size {} is not a size. Use 1 to 8 letters and digits, as in 'm'.",
                quote(v)
            ),
        ))
    }
}

/// A GPU model, from v1.15: `l4` or `l40s` (lease-api.md, GPU; D206 G1). Normal form: lowercase,
/// trimmed. The field is `gpu`.
pub fn gpu(v: &str) -> Result<String, ValueError> {
    let t = trim(v).to_ascii_lowercase();
    if GPU_MODELS.contains(&t.as_str()) {
        Ok(t)
    } else {
        Err(invalid(
            "gpu",
            format!(
                "GPU {} is not a GPU that agentspace offers. Use l4 or l40s.",
                quote(v)
            ),
        ))
    }
}

/// The GPU models a lease MAY ask for, normalized (D206 G1).
const GPU_MODELS: [&str; 2] = ["l4", "l40s"];

/// A class, from v1.15: `c`, `m` or `r` (lease-api.md, Class; D206 G4c, G4f). Normal form: lowercase, trimmed.
/// The field is `class`.
pub fn class(v: &str) -> Result<String, ValueError> {
    let t = trim(v).to_ascii_lowercase();
    if CLASSES.contains(&t.as_str()) {
        Ok(t)
    } else {
        Err(invalid(
            "class",
            format!(
                "Class {} is not a class that agentspace offers. Use c, m or r.",
                quote(v)
            ),
        ))
    }
}

/// The classes a lease MAY ask for, normalized (D206 G4c, G4f).
const CLASSES: [&str; 3] = ["c", "m", "r"];

/// The memory a lease asks for, from v1.16, in GiB: a whole number from 1 to 65536 (lease-api.md, Memory;
/// D217 M2). Normal form: the number, trimmed, its leading zeros dropped. The field is `memory`.
pub fn memory(v: &str) -> Result<u32, ValueError> {
    match whole(trim(v)) {
        Some(gib) if (1..=MOST_MEMORY_GIB).contains(&gib) => Ok(gib),
        _ => Err(invalid(
            "memory",
            format!(
                "Memory {} is not a whole number of GiB that agentspace takes. Give 1 to \
                 {MOST_MEMORY_GIB}, as in '64'.",
                quote(v)
            ),
        )),
    }
}

/// The most GiB of memory a lease MAY ask for. It bounds the value alone: what a host has is a driver's
/// to say.
const MOST_MEMORY_GIB: u32 = 65_536;

/// A whole number of ASCII digits alone, its leading zeros dropped. One past `u32` is the largest `u32`,
/// which is outside every range here.
fn whole(v: &str) -> Option<u32> {
    (!v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())).then(|| v.parse().unwrap_or(u32::MAX))
}

/// A disk a lease asks for, normalized (lease-api.md, Disk; D219 N1, D230 X2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// The disk's name, in lower case, or on Windows its letter, in upper case.
    pub name: String,
    /// Zero only while the size of a copy is still to be read.
    pub gib: i32,
    pub from: Option<String>,
}

/// A disk, from v1.16: `<name>:<GiB>` (lease-api.md, Disk; D219 N1 and N2, D230 X3, D234 P3). `platform` is
/// normalized, and its OS part decides: `windows` takes a letter for the name, and every other a name of two
/// words or more. The rules of a name, a letter and a size are `disks.rs`'s, and a size that is no whole
/// number is refused where its range is checked. A text that asks for a speed is refused as that, whatever
/// else is wrong with it. The field is `disk`, and the code is always `invalid_value`.
pub fn disk(platform: &str, v: &str) -> Result<Disk, ValueError> {
    let on_windows = platform.split('/').next() == Some("windows");
    let refused = |why: String| invalid("disk", format!("Disk {} {why}", quote(v)));
    let (form, example) = if on_windows {
        ("<letter>", "D")
    } else {
        ("<name>", "agentspace-git-repo")
    };
    let t = trim(v);
    if asks_for_a_speed(t) {
        return Err(refused(format!(
            "asks for a speed, and a disk has a size alone. Leave out what comes after the GiB, as in \
             '{example}:128'."
        )));
    }
    let Some((name, gib, from)) = disk_parts(t) else {
        return Err(refused(format!(
            "is not a disk. Give {form}:<GiB>, as in '{example}:128'."
        )));
    };
    if name.eq_ignore_ascii_case(FAST_SCRATCH) {
        return Err(refused(
            "uses the name reserved for --ephemeral-local-nvme. Give --ephemeral-local-nvme without a size."
                .to_owned(),
        ));
    }
    let name = if on_windows {
        disk_letter(name).map(String::from).ok_or_else(|| {
            refused(
                "is not named by a letter from D to G, which every disk on Windows is, as in 'D:128'."
                    .to_owned(),
            )
        })?
    } else if name.len() == 1 && name.bytes().all(|b| b.is_ascii_alphabetic()) {
        return Err(refused(format!(
            "is named by a letter, which is for Windows alone. Name it for what is on it or for its \
             ticket, {GOOD_DISK_NAMES}."
        )));
    } else {
        disk_name(&name.to_ascii_lowercase()).map_err(|_| {
            refused(format!(
                "has no useful name. Use at least two words of lowercase letters and digits with single \
                 hyphens between them, 3 to 40 characters in all, that say what is on it or which \
                 ticket it is for, {GOOD_DISK_NAMES}."
            ))
        })?
    };
    // One Windows platform's limits are every Windows platform's here, since a lease on one that is not
    // supported is still recorded with its letters.
    let limits_of = if on_windows { WINDOWS } else { platform };
    if gib != 0 || from.is_none() {
        check_disk_gib(limits_of, gib).map_err(|limit| {
        refused(format!(
            "has no size that agentspace takes. Give a whole number of GiB from {DISK_MIN_GIB} to {}.",
            limit.max
        ))
    })?;
    }
    Ok(Disk { name, gib, from })
}

/// The platform whose limits `disks.rs` gives a disk with a letter.
const WINDOWS: &str = "windows/amd64";

/// A good name of each kind, for the end of a refused name's message.
const GOOD_DISK_NAMES: &str = "as in 'agentspace-git-repo' or '9876-scratch-storage'";

/// Whether a disk's text gives an `iops` or an `mbps` after its GiB, in any case and with any value or none.
fn asks_for_a_speed(t: &str) -> bool {
    let after = t.split_once(':').map_or("", |(_, after)| after);
    after.split(',').skip(1).any(|part| {
        let key = trim(part.split('=').next().unwrap_or_default());
        key.eq_ignore_ascii_case("iops") || key.eq_ignore_ascii_case("mbps")
    })
}

/// A copy ID is a long EBS snapshot ID. Only a newly made snapshot can have the copy tags.
pub fn is_copy_id(value: &str) -> bool {
    value.strip_prefix("snap-").is_some_and(|digits| {
        digits.len() == 17
            && digits
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

/// Accept a size, a copy, or a size followed by a copy. The zero for an omitted size never
/// reaches a record. A zero explicitly requested with a copy is invalid.
fn disk_parts(t: &str) -> Option<(&str, i32, Option<String>)> {
    if t.contains(is_trim_space) {
        return None;
    }
    let (name, rest) = t.split_once(':')?;
    if name.is_empty() || rest.contains(':') {
        return None;
    }
    let (size, source) = match rest.split_once(',') {
        Some((size, source)) if !size.is_empty() => (Some(size), Some(source)),
        Some(_) => return None,
        None if rest
            .split_once('=')
            .is_some_and(|(key, _)| key.eq_ignore_ascii_case("from")) =>
        {
            (None, Some(rest))
        }
        None => (Some(rest), None),
    };
    let from = if let Some(source) = source {
        let (key, id) = source.split_once('=')?;
        if !key.eq_ignore_ascii_case("from") || !is_copy_id(id) {
            return None;
        }
        Some(id.to_owned())
    } else {
        None
    };
    let gib = size
        .and_then(whole)
        .map_or(0, |n| i32::try_from(n).unwrap_or(i32::MAX));
    if size.is_some() && gib == 0 && from.is_some() {
        return None;
    }
    Some((name, gib, from))
}

/// Refuses disks of one lease that name one disk twice (lease-api.md, Disk). The field is `disk`.
pub fn disks_named_once(disks: &[Disk]) -> Result<(), ValueError> {
    for (at, disk) in disks.iter().enumerate() {
        if disks[..at].iter().any(|earlier| earlier.name == disk.name) {
            return Err(invalid(
                "disk",
                format!(
                    "Disk {} is given twice. Give each disk once.",
                    quote(&disk.name)
                ),
            ));
        }
    }
    Ok(())
}

/// A label, from v1.15: what a lease's host is for, a ticket or a keyword (lease-api.md, Label; D210
/// Y9). A ticket is 1 to 6 digits, with or without one `#` before them, and its normal form is `#` and
/// the number with at least four digits. A keyword is 1 to 40 letters, digits, `.`, `_` and `-`, starting
/// with a letter, and its normal form is itself, trimmed, its case kept. From v1.20 (D248) a ticket MAY
/// have `-` and a word behind it, a keyword by the same rule, which is kept as typed. The field is
/// `label`.
pub fn label(v: &str) -> Result<String, ValueError> {
    let t = trim(v);
    if is_keyword(t) {
        return Ok(t.to_owned());
    }
    let (ticket, word) = match t.split_once('-') {
        Some((ticket, word)) => (ticket, Some(word)),
        None => (t, None),
    };
    let digits = ticket.strip_prefix('#').unwrap_or(ticket);
    if (1..=6).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && word.is_none_or(is_keyword)
    {
        let ticket = format!("#{:0>4}", digits.trim_start_matches('0'));
        return Ok(word.map_or_else(|| ticket.clone(), |word| format!("{ticket}-{word}")));
    }
    Err(invalid(
        "label",
        format!(
            "Label {} is not a label. Give a ticket, 1 to 6 digits with or without '#', alone or with a \
             word behind it, as in '0553-tests', or a keyword of 1 to 40 letters, digits, '.', '_' and \
             '-' that starts with a letter.",
            quote(v)
        ),
    ))
}

/// Whether the whole string is 1 to 40 ASCII letters, digits, `.`, `_` and `-`, starting with a letter.
fn is_keyword(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=40).contains(&b.len())
        && b[0].is_ascii_alphabetic()
        && b.iter()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
}

/// A repository, from v1.13: `<owner>/<name>` (lease-api.md, Repository). The owner is 1 to 39 letters,
/// digits and `-`, starting and ending with a letter or digit; the name is 1 to 100 letters, digits,
/// `.`, `_` and `-`, and neither `.` nor `..`. Normal form: trimmed, its case kept. The field is
/// `repository`.
pub fn repository(v: &str) -> Result<String, ValueError> {
    let t = trim(v);
    let is_name = |s: &str| {
        (1..=100).contains(&s.len())
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            && s != "."
            && s != ".."
    };
    match t.split_once('/') {
        Some((owner, name)) if is_dashed_name(owner, 39) && is_name(name) => Ok(t.to_owned()),
        _ => Err(invalid(
            "repository",
            format!(
                "Repository {} is not a GitHub repository. Give it as <owner>/<name>, as in \
                 'example/demo'.",
                quote(v)
            ),
        )),
    }
}

/// The state filter of `list --state`. Each item is one `--state` value, split at commas here,
/// and each name is trimmed and matched in any ASCII case. The result is the state names in the
/// order of the States table, without duplicates. No occurrence at all gives an empty result,
/// meaning the filter was not given. The field is `state`.
pub fn states(occurrences: &[&str]) -> Result<Vec<&'static str>, ValueError> {
    let mut seen = [false; 5];
    for occurrence in occurrences {
        for raw in occurrence.split(',') {
            let name = trim(raw);
            match STATE_NAMES
                .iter()
                .position(|s| s.eq_ignore_ascii_case(name))
            {
                Some(i) => seen[i] = true,
                None => {
                    return Err(invalid(
                        "state",
                        format!(
                            "State {} is not a state. Use pending, ready, expired, released or \
                             unsatisfiable.",
                            quote(name)
                        ),
                    ));
                }
            }
        }
    }
    Ok(STATE_NAMES
        .iter()
        .zip(seen)
        .filter(|(_, s)| *s)
        .map(|(n, _)| *n)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ttl_code(v: &str) -> ValueCode {
        ttl(v).unwrap_err().code
    }

    #[test]
    fn ttl_forms_and_limits() {
        for (v, s) in [
            ("8h", 28800),
            ("90m", 5400),
            ("1h30m", 5400),
            ("1h 30m", 5400),
            ("2 hours", 7200),
            ("45 min", 2700),
            ("1d", 86400),
            ("23h59m60s", 86400),
            ("PT8H", 28800),
            ("pt90m", 5400),
            ("P1D", 86400),
            ("1440m", 86400),
            ("60s", 60),
            ("\u{3000}8h\n", 28800),
        ] {
            assert_eq!(ttl(v), Ok(s), "{v:?}");
        }
        for v in [
            "59s",
            "0m",
            "PT0S",
            "24h1s",
            "86401s",
            "P1DT2H",
            "99999999999999999999h",
        ] {
            assert_eq!(ttl_code(v), ValueCode::OutOfRange, "{v:?}");
        }
        for v in [
            "8",
            "0",
            "8M",
            "8 M",
            "1w",
            "P1M",
            "P8M",
            "1.5h",
            "-5m",
            "+5m",
            "1h1h",
            "30m1h",
            "PT",
            "P",
            "",
            " ",
            "1:30",
            "8\u{feff}h",
            "1m\u{feff}",
            "PT1H\u{feff}",
            "1 5h",
            "h",
        ] {
            assert_eq!(ttl_code(v), ValueCode::InvalidValue, "{v:?}");
        }
    }

    #[test]
    fn ttl_messages() {
        assert_eq!(
            ttl("8\n").unwrap_err().message,
            "TTL '8\\u000a' has no unit. Give one, as in '8h'."
        );
        assert!(ttl("8 M").unwrap_err().message.contains("uses 'M'"));
        assert!(ttl("P8M").unwrap_err().message.contains("uses 'M'"));
        assert!(ttl(" ").unwrap_err().message.contains("is not a duration"));
        assert!(
            ttl("8Mx")
                .unwrap_err()
                .message
                .contains("is not a duration")
        );
    }

    #[test]
    fn values_normalize() {
        assert_eq!(
            lease_id(" 123E4567-E89B-42D3-A456-426614174000\n").as_deref(),
            Ok("123e4567-e89b-42d3-a456-426614174000")
        );
        assert!(lease_id("123e4567-e89b-12d3-a456-426614174000").is_err());
        assert_eq!(project(" My-App ").as_deref(), Ok("my-app"));
        assert!(project("-a").is_err() && project("a-").is_err());
        assert_eq!(platform("Linux/AArch64/v8").as_deref(), Ok("linux/arm64"));
        assert_eq!(platform("linux/x86_64").as_deref(), Ok("linux/amd64"));
        assert_eq!(platform("linux/arm64/v9").as_deref(), Ok("linux/arm64/v9"));
        assert_eq!(platform("linux/amd64/v8").as_deref(), Ok("linux/amd64/v8"));
        assert!(platform("linux").is_err() && platform("linux/arm64/v8/x").is_err());
        assert!(platform("linux/arm_64").is_err() && platform("x86_64/arm64").is_err());
        assert_eq!(profile("Agent-Linux@03").as_deref(), Ok("agent-linux@3"));
        assert!(profile("agent-linux@0").is_err() && profile("agent-linux@").is_err());
        assert_eq!(size(" M ").as_deref(), Ok("m"));
        assert!(size("toolarge9").is_err());
    }

    #[test]
    fn a_gpu_is_l4_or_l40s_in_any_case_and_any_other_value_is_refused_as_given() {
        for (given, normal) in [
            ("l4", "l4"),
            ("L4", "l4"),
            (" L4\n", "l4"),
            ("l40s", "l40s"),
            ("L40S", "l40s"),
            ("\u{3000}l40S\t", "l40s"),
        ] {
            assert_eq!(gpu(given).as_deref(), Ok(normal), "{given:?}");
        }
        for bad in [
            "",
            " ",
            "l",
            "4",
            "l40",
            "l4s",
            "l4 0s",
            "l4,l40s",
            "l4x",
            "xl4",
            "a10g",
            "nvidia-l4",
            "g6",
            "\u{ff4c}4",
            "l4\u{feff}",
            "l4\n\u{0}",
        ] {
            let e = gpu(bad).unwrap_err();
            assert_eq!(e.code, ValueCode::InvalidValue, "{bad:?}");
            assert_eq!(e.field, "gpu");
            assert_eq!(
                e.message,
                format!(
                    "GPU {} is not a GPU that agentspace offers. Use l4 or l40s.",
                    quote(bad)
                )
            );
        }
        // Written out, with the value as given and not as normalized.
        assert_eq!(
            gpu(" A10G ").unwrap_err().message,
            "GPU ' A10G ' is not a GPU that agentspace offers. Use l4 or l40s."
        );
    }

    #[test]
    fn a_class_is_c_m_or_r_in_any_case_and_nothing_else() {
        for (given, normal) in [
            ("c", "c"),
            ("m", "m"),
            ("C", "c"),
            (" M ", "m"),
            ("r", "r"),
            (" R ", "r"),
            ("\u{3000}C\t", "c"),
        ] {
            assert_eq!(class(given).as_deref(), Ok(normal), "{given:?}");
        }
        for bad in [
            "",
            " ",
            "x",
            "t",
            "cm",
            "mr",
            "r8a",
            "c m",
            "c,m",
            "c8a",
            "c8a.8xlarge",
            "compute",
            "2xl",
            "l4",
            "\u{ff43}",
            "c\u{feff}",
            "m\n\u{0}",
        ] {
            let e = class(bad).unwrap_err();
            assert_eq!(e.code, ValueCode::InvalidValue, "{bad:?}");
            assert_eq!(e.field, "class");
            assert_eq!(
                e.message,
                format!(
                    "Class {} is not a class that agentspace offers. Use c, m or r.",
                    quote(bad)
                )
            );
        }
        // Written out, with the value as given and not as normalized.
        assert_eq!(
            class(" X ").unwrap_err().message,
            "Class ' X ' is not a class that agentspace offers. Use c, m or r."
        );
    }

    #[test]
    fn a_label_that_is_a_ticket_is_a_hash_and_at_least_four_digits() {
        for (given, normal) in [
            ("5", "#0005"),
            ("#5", "#0005"),
            ("0005", "#0005"),
            ("#000005", "#0005"),
            ("000005", "#0005"),
            ("0553", "#0553"),
            ("#0553", "#0553"),
            (" 553\n", "#0553"),
            ("12345", "#12345"),
            ("012345", "#12345"),
            ("#999999", "#999999"),
            // The form alone is read, so the ticket 0 is one.
            ("0", "#0000"),
            ("000000", "#0000"),
        ] {
            assert_eq!(label(given).as_deref(), Ok(normal), "{given:?}");
        }
    }

    /// The ticket is in its normal form, and the word behind it is kept as typed, with every `-` in it.
    #[test]
    fn a_label_that_is_a_ticket_with_a_word_behind_it_keeps_the_word() {
        let longest = format!("a{}", "9".repeat(39));
        for (given, normal) in [
            ("0660-win-11", "#0660-win-11"),
            ("#0660-win-11", "#0660-win-11"),
            ("660-win-11", "#0660-win-11"),
            (" 000660-win-11\n", "#0660-win-11"),
            ("5-A", "#0005-A"),
            ("12345-x", "#12345-x"),
            ("#999999-x", "#999999-x"),
            ("0-a", "#0000-a"),
            ("5-a--", "#0005-a--"),
            ("5-Linux_arm64.02a", "#0005-Linux_arm64.02a"),
            (&format!("123456-{longest}"), &format!("#123456-{longest}")),
        ] {
            assert_eq!(label(given).as_deref(), Ok(normal), "{given:?}");
            // The normal form of a normal form is itself.
            assert_eq!(label(normal).as_deref(), Ok(normal));
        }
    }

    /// Whom a host is for follows `--project`'s rule and message, on its own field (D248).
    #[test]
    fn for_is_a_project_name_with_that_message_on_the_field_for() {
        let longest = "a".repeat(32);
        for (given, normal) in [
            ("agentspace", "agentspace"),
            (" AgentSpace\t", "agentspace"),
            ("0660", "0660"),
            ("a-1", "a-1"),
            (longest.as_str(), longest.as_str()),
        ] {
            assert_eq!(for_project(given).as_deref(), Ok(normal), "{given:?}");
        }
        let too_long = "a".repeat(33);
        for bad in [
            "", " ", "-a", "a-", "a_b", "a b", "a.b", "#0660", "\u{e9}", &too_long,
        ] {
            let e = for_project(bad).unwrap_err();
            assert_eq!(
                (e.code, e.field),
                (ValueCode::InvalidValue, "for"),
                "{bad:?}"
            );
            assert_eq!(e.message, project(bad).unwrap_err().message);
        }
        assert_eq!(
            for_project(" my_project").unwrap_err().message,
            "Project ' my_project' is not a project name. Use 1 to 32 letters, digits and '-', starting \
             and ending with a letter or digit."
        );
    }

    #[test]
    fn a_label_that_is_a_keyword_is_kept_as_typed() {
        let longest = format!("a{}", "9".repeat(39));
        for keyword in [
            "security_test",
            "Security_Test",
            "architect",
            "a",
            "Z",
            "v1.15-T02",
            "a.",
            "a--",
            longest.as_str(),
        ] {
            assert_eq!(label(keyword).as_deref(), Ok(keyword));
            assert_eq!(
                label(&format!("\u{3000}{keyword}\t")).as_deref(),
                Ok(keyword)
            );
        }
    }

    #[test]
    fn any_other_label_is_refused_and_none_is_guessed_at() {
        let too_long = format!("a{}", "b".repeat(40));
        let word_too_long = format!("5-{too_long}");
        for bad in [
            "",
            " ",
            "#",
            "# 5",
            "##5",
            "5#",
            "1234567",
            "#1234567",
            "0000005",
            "#abc",
            "5a",
            "0x5",
            "-5",
            "+5",
            "5.0",
            "-x",
            "_x",
            ".x",
            "a b",
            "a,b",
            "a=b",
            "a'b",
            "a\"b",
            "a/b",
            "a#5",
            too_long.as_str(),
            "\u{e9}tude",
            "caf\u{e9}",
            // Digits that are not ASCII's.
            "\u{0665}",
            "\u{ff15}",
            "a\u{feff}",
            "\u{feff}0553",
            "a\nb",
            // A ticket with no word behind it, or with something that is no word (D248).
            "5-",
            "#5-",
            "5-1",
            "5--a",
            "5-_a",
            "5-.a",
            "5 -a",
            "5- a",
            "5-a b",
            "5-a=b",
            "5-a/b",
            "5-#a",
            "5-\u{e9}",
            "5a-b",
            "5_a",
            "5.a",
            "#-a",
            "-a",
            "##5-a",
            "1234567-a",
            "#0000005-a",
            word_too_long.as_str(),
        ] {
            let e = label(bad).unwrap_err();
            assert_eq!(e.code, ValueCode::InvalidValue, "{bad:?}");
            assert_eq!(e.field, "label");
            assert_eq!(
                e.message,
                format!(
                    "Label {} is not a label. Give a ticket, 1 to 6 digits with or without '#', alone or \
                     with a word behind it, as in '0553-tests', or a keyword of 1 to 40 letters, \
                     digits, '.', '_' and '-' that starts with a letter.",
                    quote(bad)
                )
            );
        }
        // Written out, with the value as given and not as normalized.
        assert_eq!(
            label(" #abc ").unwrap_err().message,
            "Label ' #abc ' is not a label. Give a ticket, 1 to 6 digits with or without '#', alone or with \
             a word behind it, as in '0553-tests', or a keyword of 1 to 40 letters, digits, '.', '_' and \
             '-' that starts with a letter."
        );
    }

    #[test]
    fn a_repository_keeps_its_case_and_is_refused_outside_its_form() {
        let longest = format!("{}/{}", "o".repeat(39), "n".repeat(100));
        for (given, normal) in [
            (" Example/Demo.x_y-z\n", "Example/Demo.x_y-z"),
            ("a/...", "a/..."),
            ("a-1/-", "a-1/-"),
            (longest.as_str(), longest.as_str()),
        ] {
            assert_eq!(repository(given).as_deref(), Ok(normal), "{given:?}");
        }
        let owner = format!("{}/n", "o".repeat(40));
        let name = format!("o/{}", "n".repeat(101));
        for bad in [
            "",
            " ",
            "demo",
            "/demo",
            "example/",
            "example/.",
            "example/..",
            "example/de mo",
            "example/demo/",
            "example/demo/x",
            "-a/demo",
            "a-/demo",
            "a.b/demo",
            "https://github.com/example/demo",
            "example/d\u{e9}mo",
            "example/demo\nx",
            owner.as_str(),
            name.as_str(),
        ] {
            let e = repository(bad).unwrap_err();
            assert_eq!(e.code, ValueCode::InvalidValue, "{bad:?}");
            assert_eq!(e.field, "repository");
            assert_eq!(
                e.message,
                format!(
                    "Repository {} is not a GitHub repository. Give it as <owner>/<name>, as in \
                     'example/demo'.",
                    quote(bad)
                )
            );
        }
    }

    #[test]
    fn states_filter() {
        assert_eq!(
            states(&["ready, PENDING", "ready"]),
            Ok(vec!["pending", "ready"])
        );
        let e = states(&["ready,"]).unwrap_err();
        assert_eq!(
            e.message,
            "State '' is not a state. Use pending, ready, expired, released or unsatisfiable."
        );
    }

    #[test]
    fn quoting() {
        assert_eq!(quote(" a\u{7f}\u{0}'"), "' a\\u007f\\u0000''");
    }
}
