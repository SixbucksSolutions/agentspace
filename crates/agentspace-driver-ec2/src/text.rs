//! The driver's words, and how it names a file in them (docs/lease-api.md, "Messages" and
//! "Concurrency and atomicity"; docs/driver.md, "Failure").
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **A message MUST be in agentspace's own words:** no absolute path, no user name, no driver or
//!   backend name, and no other program's or library's error text.
//! - **A file or folder is named only home-relative** (`~/.agentspace/leases/<id>/id_ed25519`), or,
//!   for an alias file outside the home folder, as `the host alias file <alias>` (gap FA-04).
//! - **A message MUST NOT be empty or start with a space.**

use std::path::{Component, Path};

use agentspace_driver_api::Failure;

/// A value quoted in a message: each control character (U+0000 to U+001F, U+007F) written as `\u`
/// and four lowercase hex digits (lease-api.md, "Exit codes and errors").
pub fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if (c as u32) < 0x20 || c as u32 == 0x7f {
            out.push_str(&format!("\\u{:04x}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

fn key(part: &str) -> String {
    if cfg!(windows) {
        part.to_lowercase()
    } else {
        part.to_string()
    }
}

/// The components of a path, as (as written, as compared). A `.` is dropped.
fn parts(path: &Path) -> Option<Vec<(String, String)>> {
    let mut out = Vec::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            // A path with `..` in it cannot be said to be under the home folder by looking at it.
            Component::ParentDir => return None,
            other => {
                let s = other.as_os_str().to_string_lossy().into_owned();
                let k = key(&s);
                out.push((s, k));
            }
        }
    }
    Some(out)
}

/// `~/<rest>` when `path` is under `home`, compared by components (without regard to case on
/// Windows), and `None` when it is not, or is the home folder itself.
pub fn home_relative(home: &Path, path: &Path) -> Option<String> {
    let h = parts(home)?;
    let p = parts(path)?;
    if p.len() <= h.len() || h.iter().zip(&p).any(|(a, b)| a.1 != b.1) {
        return None;
    }
    let rest: Vec<&str> = p[h.len()..].iter().map(|(s, _)| s.as_str()).collect();
    Some(format!("~/{}", rest.join("/")))
}

/// How a message names a lease's alias file: home-relative when the OpenSSH client folder is under
/// the home folder, and otherwise by what it is and its own name (gap FA-04).
pub fn alias_leftover(home: &Path, ssh_dir: &Path, alias: &str) -> String {
    let path = ssh_dir.join("agentspace.d").join(alias);
    home_relative(home, &path).unwrap_or_else(|| format!("the host alias file {alias}"))
}

/// A lease's folder, home-relative.
pub fn lease_folder_name(id: &str) -> String {
    format!("~/.agentspace/leases/{id}")
}

/// A file in a lease's folder, home-relative.
pub fn lease_file_name(id: &str, file: &str) -> String {
    format!("~/.agentspace/leases/{id}/{file}")
}

/// `a`, `a and b`, `a, b and c`.
pub fn list(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// The `<why>` that names what is left: `a is still there`, `a and b are still there`.
pub fn still_there(leftovers: &[String]) -> String {
    let verb = if leftovers.len() == 1 { "is" } else { "are" };
    format!("{} {verb} still there", list(leftovers))
}

/// Puts a capital on the first letter of a phrase that has none.
pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The message with each leftover named in it, as a last sentence.
pub fn with_leftovers(message: String, leftovers: &[String]) -> String {
    if leftovers.is_empty() {
        message
    } else {
        format!("{message} Still there: {}.", leftovers.join(", "))
    }
}

/// A failure whose message names its leftovers, in the message and in `leftovers` both.
pub fn failure(message: String, leftovers: Vec<String>) -> Failure {
    Failure {
        message: with_leftovers(message, &leftovers),
        leftovers,
    }
}

/// lease-api.md's "Alias cannot be set up (`create`)" message, `<why>` filled in.
pub fn alias_setup_failed(why: &str) -> String {
    format!(
        "The host alias could not be added to the OpenSSH client configuration: {why}. No lease was recorded."
    )
}

/// lease-api.md's "Way to reach the host not found (`create`)" message.
pub const TRANSPORT_MISSING: &str = "The lease's way to reach its host cannot be found: agentspace's ProxyCommand program is not installed beside this program. No lease was recorded.";

/// The message for a transport that cannot be made for a reason other than a missing program,
/// from the alias crate's phrase, which has no capital and no full stop.
pub fn transport_failed(why: &str) -> String {
    format!("{}. No lease was recorded.", capitalize(why))
}

/// lease-api.md's "Alias file is not this lease's (`release`)" message.
pub const FOREIGN_ALIAS: &str = "The lease's host alias file belongs to another lease or to no lease, so nothing was deleted. A person has to move that file.";

/// A release check that could not be made, `<why>` filled in.
pub fn alias_check_failed(why: &str) -> String {
    format!("The lease's host alias file could not be checked: {why}. Nothing was deleted.")
}

/// lease-api.md's "Credential or alias not deleted (`release`)" message, `<why>` filled in.
pub fn delete_failed(why: &str) -> String {
    format!(
        "The lease's local key, certificate or host alias could not be deleted: {why}. Run release again to finish."
    )
}

/// driver.md's "The lease's host could not be looked up" message (Where it places a lease),
/// `<why>` filled in: the host registry, its lock or the project list could not be used.
pub fn host_lookup_failed(why: &str) -> String {
    format!("The lease's host could not be looked up: {why}. Nothing was recorded.")
}

/// A request made before hostnames keeps its original wording (D259 H2).
fn subject(host: Option<&str>, old: &str) -> String {
    host.map_or_else(|| old.to_owned(), |name| format!("host '{}'", quote(name)))
}

fn sentence_subject(host: Option<&str>) -> String {
    host.map_or_else(
        || "Its host".to_owned(),
        |name| format!("Host '{}'", quote(name)),
    )
}

/// The limit applies to new hosts only, across every platform (D259 H11).
pub fn no_capacity_at_limit(key: &agentspace_hosts::HostKey, limit: usize) -> String {
    let unit = if limit == 1 { "host" } else { "hosts" };
    format!(
        "No capacity can be found for host '{}' of project '{}'. The project has reached its limit of {limit} {unit}. Ask agentspace's keeper to raise it.",
        quote(&key.host),
        quote(&key.project)
    )
}

/// driver.md's `no_capacity` message from v0.12 (Where it places a lease; D91; pin P3), for a
/// project with no host on the lease's platform whose entry on the project list does not approve
/// that platform, and for no other lease. **It MUST be emitted byte for byte.** `project` and
/// `platform` are the normalized values, quoted as every reason quotes.
pub fn no_capacity_on_platform(project: &str, host: Option<&str>, platform: &str) -> String {
    format!(
        "No capacity can be found for project '{}' on platform '{}': it has no {} there and is not approved for that platform on agentspace's project list.",
        quote(project),
        quote(platform),
        subject(host, "host")
    )
}

/// D66's `no_capacity` message (driver.md, "On a `ready` host"; lease-api.md, Fields), for a lease
/// whose project's host is smaller than the size asked for while another live `ready` lease of the
/// project holds it. **It MUST be emitted byte for byte** (D71; pin P8). `project` and `size` are
/// the normalized values, quoted as every reason quotes.
pub fn no_capacity_at_size(project: &str, host: Option<&str>, size: &str) -> String {
    let who = subject(host, "its host");
    format!(
        "No capacity can be found for project '{}' at size '{}': {who} is serving other leases at a smaller size. Release them, or ask for a size they fit.",
        quote(project),
        quote(size)
    )
}

/// D206 G4f's `no_capacity` message (v1.15; driver.md, "On a `ready` host"), for a lease that asks for a
/// class while another live `ready` lease of its project holds the host, and the host has the vCPUs of
/// the size asked for and less memory than the lease asks. No other lease can get it: every host of a
/// size has at least the memory that size asks with no class. **It MUST be emitted byte for byte.** It
/// names no instance type (D1). `project`, `size` and `class` are the normalized values, quoted as every
/// reason quotes.
pub fn no_capacity_less_memory(
    project: &str,
    host: Option<&str>,
    size: &str,
    class: &str,
) -> String {
    let who = subject(host, "its host");
    format!(
        "No capacity can be found for project '{}' at size '{}' with class '{}': {who} is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class.",
        quote(project),
        quote(size),
        quote(class)
    )
}

/// D217 M2's `no_capacity` message (v1.16; driver.md, "On a `ready` host"), for a lease that asks for `gib`
/// GiB of memory while another live `ready` lease of its project holds the host, and the host has the vCPUs
/// of the size asked for and less memory than that. **It MUST be emitted byte for byte.** It names no
/// instance type (D1). `project` and `size` are the normalized values, quoted as every reason quotes.
pub fn no_capacity_less_than_asked(
    project: &str,
    host: Option<&str>,
    size: &str,
    gib: u32,
) -> String {
    let who = subject(host, "its host");
    format!(
        "No capacity can be found for project '{}' at size '{}' with {gib} GiB of memory: {who} is serving other leases with less memory. Release them, or ask for less memory.",
        quote(project),
        quote(size)
    )
}

/// D183 Z2's `no_capacity` message (v1.11; driver.md, "Unsatisfiable requests"), for a `pending`
/// lease whose size's instance type no zone of the current region with a subnet in agentspace's
/// network offers, so that no host can be made for it there and no stack is made. `project` and
/// `size` are the normalized values, quoted as every reason quotes. **It MUST be emitted byte for
/// byte** (the architect's wording, 2026-12-18), and it is written here alone. It names no backend
/// (D1), and no region or zone by name.
pub fn no_capacity_no_place(project: &str, size: &str) -> String {
    format!(
        "No capacity for project '{}' at size '{}': no zone of agentspace's current region offers it.",
        quote(project),
        quote(size)
    )
}

/// As [`no_capacity_no_place`], for a lease that asks for `gib` GiB of memory, more than its size's own
/// (D217 M2), so that a larger size, or the same with less memory, can still be offered. **It MUST be
/// emitted byte for byte.** It names no backend, no instance type (D1), and no region or zone by name.
pub fn no_capacity_no_place_for_memory(project: &str, size: &str, gib: u32) -> String {
    format!(
        "No capacity for project '{}' at size '{}' with {gib} GiB of memory: no zone of agentspace's current region offers it.",
        quote(project),
        quote(size)
    )
}

/// D206 G5's `no_capacity` message (v1.15; driver.md, "On a `ready` host"), for a lease that asks for
/// the GPU `gpu` while another live `ready` lease of its project holds the host, and the host has no
/// GPU or the other model. **It MUST be emitted byte for byte.** `project`, `size` and `gpu` are the
/// normalized values, quoted as every reason quotes.
pub fn no_capacity_without_gpu(project: &str, host: Option<&str>, size: &str, gpu: &str) -> String {
    let who = subject(host, "its host");
    format!(
        "No capacity can be found for project '{}' at size '{}' with GPU '{}': {who} is serving other leases without that GPU. Release them first.",
        quote(project),
        quote(size),
        quote(gpu)
    )
}

/// The opening of a fast scratch refusal, shared by placement and zone checks.
fn scratch_request(project: &str, size: &str) -> String {
    format!(
        "No capacity for project '{}' at size '{}' with fast scratch.",
        quote(project),
        quote(size)
    )
}

/// A lease holds the host, so it cannot take the NVMe twin yet (D257 F4).
pub fn no_capacity_without_scratch(project: &str, host: Option<&str>, size: &str) -> String {
    let who = sentence_subject(host);
    format!(
        "{} {who} is serving other leases without a fast scratch disk. Release them first.",
        scratch_request(project, size)
    )
}

/// A new host has no eligible zone, or an existing host keeps its own zone (D206 G6, D257 F4).
pub fn no_capacity_scratch_zone(
    project: &str,
    host: Option<&str>,
    size: &str,
    zone: Option<&str>,
) -> String {
    let who = sentence_subject(host);
    let request = scratch_request(project, size);
    match zone {
        Some(zone) => format!(
            "{request} {who} is in zone '{}', which does not offer the requested machine with fast scratch.",
            quote(zone)
        ),
        None => format!(
            "{request} No zone of agentspace's current region offers the requested machine with fast scratch."
        ),
    }
}

/// D206 G6's `no_capacity` message (v1.15; driver.md, "Unsatisfiable requests"), for a `pending`
/// lease that asks for the GPU `gpu` when no zone of the current region offers the type its host was
/// to be made at, that model at `asked`, the largest size the waiting leases ask. **It MUST be
/// emitted byte for byte.** It names no backend, no instance type (D1), and no region or zone.
pub fn no_capacity_gpu_no_zone(project: &str, size: &str, gpu: &str, asked: &str) -> String {
    format!(
        "No capacity for project '{}' at size '{}' with GPU '{}': no zone of agentspace's current region offers that GPU at size '{}', the largest the waiting leases ask.",
        quote(project),
        quote(size),
        quote(gpu),
        quote(asked)
    )
}

/// As [`no_capacity_gpu_no_zone`], for a host that exists in `zone`, which does not offer the type
/// it was to become. **The zone's name is an exception to D1** (D206 G6; driver.md, "What a driver
/// never exposes"), since the caller can do nothing without it.
pub fn no_capacity_gpu_host_zone(
    project: &str,
    host: Option<&str>,
    size: &str,
    gpu: &str,
    zone: &str,
    asked: &str,
) -> String {
    let who = subject(host, "its host");
    format!(
        "No capacity for project '{}' at size '{}' with GPU '{}': {who} is in zone '{}', which does not offer that GPU at size '{}', the largest the waiting leases ask.",
        quote(project),
        quote(size),
        quote(gpu),
        quote(zone),
        quote(asked)
    )
}

/// driver.md's message for an operator program that is not beside the CLI, with
/// `AGENTSPACE_PROVISION_CMD` unset or empty (Starting a provisioning run, step 3).
pub const OPERATOR_NOT_BESIDE: &str = "The lease's host cannot be made: agentspace's operator program is not installed beside this program. Nothing was recorded.";

/// driver.md's message for an `AGENTSPACE_PROVISION_CMD` that names no existing file.
pub const OPERATOR_NAMED_MISSING: &str = "The lease's host cannot be made: the program that AGENTSPACE_PROVISION_CMD names does not exist. Nothing was recorded.";

/// driver.md's message for a `.cmd` or `.bat` program with `SystemRoot` unset or empty.
pub const OPERATOR_NO_INTERPRETER: &str = "The lease's host cannot be made: Windows' command interpreter cannot be found, because SystemRoot is not set. Nothing was recorded.";

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn control_characters_are_escaped_and_others_kept() {
        assert_eq!(quote("a\nb\u{7f}c\u{1}"), "a\\u000ab\\u007fc\\u0001");
        assert_eq!(quote("linux/arm64 é"), "linux/arm64 é");
    }

    #[test]
    fn a_path_under_the_home_folder_is_named_home_relative() {
        let home = PathBuf::from(r"C:\Users\someone");
        let path = home.join(".ssh").join("agentspace.d").join("a");
        assert_eq!(
            home_relative(&home, &path).as_deref(),
            Some("~/.ssh/agentspace.d/a")
        );
    }

    #[cfg(windows)]
    #[test]
    fn the_comparison_ignores_case_on_windows() {
        let home = PathBuf::from(r"C:\Users\Someone");
        let path = PathBuf::from(r"c:\users\someone\.ssh");
        assert_eq!(home_relative(&home, &path).as_deref(), Some("~/.ssh"));
    }

    #[test]
    fn a_path_elsewhere_the_home_itself_and_a_dotdot_path_are_not_home_relative() {
        let home = PathBuf::from("/a/home");
        assert_eq!(home_relative(&home, Path::new("/a/other/x")), None);
        assert_eq!(home_relative(&home, Path::new("/a/homey/x")), None);
        assert_eq!(home_relative(&home, &home), None);
        assert_eq!(home_relative(&home, Path::new("/a/home/../x")), None);
    }

    #[test]
    fn an_alias_outside_the_home_is_named_by_what_it_is() {
        let home = PathBuf::from("/a/home");
        let ssh = PathBuf::from("/b/ssh");
        assert_eq!(
            alias_leftover(&home, &ssh, "agentspace-p-12345678"),
            "the host alias file agentspace-p-12345678"
        );
        assert_eq!(
            alias_leftover(&home, &home.join(".ssh"), "agentspace-p-12345678"),
            "~/.ssh/agentspace.d/agentspace-p-12345678"
        );
    }

    #[test]
    fn lists_and_still_there_read_as_lease_api_does() {
        let one = vec!["a".to_string()];
        let two = vec!["a".to_string(), "b".to_string()];
        let three = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(still_there(&one), "a is still there");
        assert_eq!(still_there(&two), "a and b are still there");
        assert_eq!(list(&three), "a, b and c");
    }

    #[test]
    fn leftovers_are_named_in_the_message_and_in_the_list() {
        let f = failure("It failed.".to_string(), vec!["~/x".to_string()]);
        assert_eq!(f.message, "It failed. Still there: ~/x.");
        assert_eq!(f.leftovers, ["~/x"]);
        let f = failure("It failed.".to_string(), Vec::new());
        assert_eq!(f.message, "It failed.");
    }

    #[test]
    fn the_no_capacity_message_for_less_memory_is_d206s_byte_for_byte() {
        assert_eq!(
            no_capacity_less_memory("demo", None, "2xl", "r"),
            "No capacity can be found for project 'demo' at size '2xl' with class 'r': its host is serving other leases with less memory. Release them, or ask for less memory: a smaller size, another class, or no class."
        );
        let odd = no_capacity_less_memory("a\nb", None, "2\nxl", "r\n");
        for part in ["'a\\u000ab'", "'2\\u000axl'", "'r\\u000a'"] {
            assert!(odd.contains(part), "{odd}");
        }
    }

    #[test]
    fn the_no_capacity_message_for_a_smaller_host_is_d66s_byte_for_byte() {
        assert_eq!(
            no_capacity_at_size("agentspace", None, "xl"),
            "No capacity can be found for project 'agentspace' at size 'xl': its host is serving other leases at a smaller size. Release them, or ask for a size they fit."
        );
    }

    #[test]
    fn the_no_capacity_message_for_a_platform_not_approved_is_driver_mds_byte_for_byte() {
        assert_eq!(
            no_capacity_on_platform("other", None, "linux/amd64"),
            "No capacity can be found for project 'other' on platform 'linux/amd64': it has no host there and is not approved for that platform on agentspace's project list."
        );
    }

    #[test]
    fn the_no_place_message_names_the_project_and_the_size_and_no_backend() {
        let m = no_capacity_no_place("other", "l");
        assert_eq!(
            m,
            "No capacity for project 'other' at size 'l': no zone of agentspace's current region offers it."
        );
        for word in ["AWS", "EC2", "ec2", "us-east", "subnet", "vpc-"] {
            assert!(!m.contains(word), "{word}");
        }
        assert_eq!(
            no_capacity_no_place("a\nb", "m"),
            "No capacity for project 'a\\u000ab' at size 'm': no zone of agentspace's current region offers it."
        );
    }

    #[test]
    fn the_messages_of_a_lease_that_asks_for_memory_are_byte_for_byte_and_name_no_backend() {
        // D217 M2, M3.
        let held = no_capacity_less_than_asked("demo", None, "m", 16);
        let no_zone = no_capacity_no_place_for_memory("demo", "xl", 128);
        assert_eq!(
            held,
            "No capacity can be found for project 'demo' at size 'm' with 16 GiB of memory: its host is serving other leases with less memory. Release them, or ask for less memory."
        );
        assert_eq!(
            no_zone,
            "No capacity for project 'demo' at size 'xl' with 128 GiB of memory: no zone of agentspace's current region offers it."
        );
        for m in [&held, &no_zone] {
            for word in ["AWS", "EC2", "ec2", "xlarge", "us-east", "subnet", "vpc-"] {
                assert!(!m.contains(word), "{word}: {m}");
            }
        }
        for odd in [
            no_capacity_less_than_asked("a\nb", None, "2\nxl", 1),
            no_capacity_no_place_for_memory("a\nb", "2\nxl", 1),
        ] {
            assert!(
                odd.contains("'a\\u000ab' at size '2\\u000axl' with 1 GiB"),
                "{odd}"
            );
        }
    }

    #[test]
    fn the_gpu_messages_are_byte_for_byte_and_name_no_instance_type() {
        // D206 G5, G6.
        let all = [
            no_capacity_without_gpu("other", None, "l", "l4"),
            no_capacity_gpu_no_zone("other", "m", "l4", "xl"),
            no_capacity_gpu_host_zone("other", None, "m", "l40s", "us-east-2b", "xl"),
        ];
        assert_eq!(
            all,
            [
                "No capacity can be found for project 'other' at size 'l' with GPU 'l4': its host is serving other leases without that GPU. Release them first.",
                "No capacity for project 'other' at size 'm' with GPU 'l4': no zone of agentspace's current region offers that GPU at size 'xl', the largest the waiting leases ask.",
                "No capacity for project 'other' at size 'm' with GPU 'l40s': its host is in zone 'us-east-2b', which does not offer that GPU at size 'xl', the largest the waiting leases ask.",
            ]
        );
        for m in &all {
            for word in ["AWS", "EC2", "ec2", "g6", "xlarge", "subnet", "vpc-"] {
                assert!(!m.contains(word), "{word}: {m}");
            }
        }
        // Each value is quoted as every reason quotes.
        assert_eq!(
            no_capacity_gpu_host_zone("p", None, "m", "l4", "a\nb", "m"),
            "No capacity for project 'p' at size 'm' with GPU 'l4': its host is in zone 'a\\u000ab', which does not offer that GPU at size 'm', the largest the waiting leases ask."
        );
    }

    #[test]
    fn templates_follow_lease_api_wording() {
        assert_eq!(
            alias_setup_failed("x is wrong"),
            "The host alias could not be added to the OpenSSH client configuration: x is wrong. No lease was recorded."
        );
        assert_eq!(
            delete_failed("a is still there"),
            "The lease's local key, certificate or host alias could not be deleted: a is still there. Run release again to finish."
        );
        assert_eq!(
            transport_failed("the way is not known"),
            "The way is not known. No lease was recorded."
        );
    }
}
