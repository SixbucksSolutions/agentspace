//! `-Host swimcoach` added to a command line that names a command and no host (D128, the last
//! command-line check). RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **What it does, exactly.** It appends the two words `-Host swimcoach` to the end of the line when
//! all three of these hold, and returns the line unchanged otherwise:
//! - The line's command word, its first word that does not start with `-` once the value after each
//!   of `-GiB`, `-Alias`, `-Host`, `-InstanceType`, `-Platform`, `-Confirm` and, from v1.10,
//!   `-Project`, and from v1.11 `-Set` and `-Region` (in any case) is skipped, is there and is not
//!   `ca`, `guard`, `provision`, `retire`, `github-token`, `region`, `network`, from v1.15
//!   `tailscale-client` or, from v1.16, `aws-roles` (in any case). A word that is no command at all counts as a command here.
//! - No word of the line is `-Host`, `-All`, `-Platform`, `-h`, `--help` or `-?` (in any case).
//! - The line's last word is not one of the nine valued parameters above, which would take the added
//!   `-Host` as its value.
//!
//! **Who uses it (ruling R4 of v1.0-T04).** `Rig::op` and `Rig::run` (rig.rs) and `host_given`
//! (cli.rs) apply it, for the cases that show a line is accepted, whatever its command then does:
//! a line with no host is refused after every other command-line check, which the cases of
//! `host_required.rs` show on their own. **A case that tests a refusal MUST NOT apply it**: it uses
//! `Rig::op_raw` or `Rig::run_raw`, or cli.rs's `run` and `assert_failure`, which run the line as
//! given.
#![allow(
    dead_code,
    reason = "A program whose lines all name their host, or none, never calls it"
)]

/// The line with `-Host swimcoach` at its end when the three conditions above hold, else as it
/// was.
pub fn host_given_words(words: Vec<String>) -> Vec<String> {
    let valued = [
        "-GiB",
        "-Alias",
        "-Host",
        "-InstanceType",
        "-Platform",
        "-Confirm",
        "-Project",
        "-Set",
        "-Region",
        "-Add",
        "-Grow",
    ];
    let mut command = None;
    let mut next = words.iter();
    while let Some(word) = next.next() {
        if valued.iter().any(|p| word.eq_ignore_ascii_case(p)) {
            next.next();
        } else if !word.starts_with('-') && command.is_none() {
            command = Some(word.to_lowercase());
        }
    }
    let named = |names: &[&str]| {
        words
            .iter()
            .any(|w| names.iter().any(|n| w.eq_ignore_ascii_case(n)))
    };
    let needs = command
        .as_deref()
        // `github-token` takes no host: its `-Project` names a project (D181 G4); nor do `region`
        // and `network`, from v1.11 (D183 R4), nor `tailscale-client`, from v1.15 (D208 S11),
        // nor `aws-roles`, from v1.16 (D215 U1), nor `shared`, from v1.19 (D244 B1).
        .is_some_and(|c| {
            !matches!(
                c,
                "ca" | "guard"
                    | "provision"
                    | "retire"
                    | "github-token"
                    | "region"
                    | "network"
                    | "shared"
                    | "tailscale-client"
                    | "aws-roles"
            )
        })
        && !named(&["-Host", "-All", "-Platform", "-h", "--help", "-?"]);
    // A valued parameter that ends the line has no value yet, and the host MUST NOT become it.
    let ends_on_a_valued = words
        .last()
        .is_some_and(|w| valued.iter().any(|p| w.eq_ignore_ascii_case(p)));
    let mut line = words;
    if needs && !ends_on_a_valued {
        line.push("-Host".to_string());
        line.push("swimcoach".to_string());
    }
    line
}
