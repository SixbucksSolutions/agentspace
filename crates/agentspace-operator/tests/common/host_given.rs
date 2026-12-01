//! `-Host swimcoach` added to a command line that names a command needing a host and gives none
//! (D128, the last command-line check). RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The cases that show a line is accepted, whatever its command then does, use it, because a line
//! with no host is refused after every other command-line check, which the cases of
//! `host_required.rs` show on their own. It leaves a line alone that names `-Host`, `-All`,
//! `-Platform` (check 4a refuses `-Platform` with no `-Host` first, and a case that shows that is
//! left to it) or a help flag, and a line whose command is `ca`, `guard`, `provision` or `retire`
//! (check 4 refuses the last two with no `-Host` first) or none.
#![allow(dead_code)]

/// The line with `-Host swimcoach` at its end when the rule above applies, else as it was.
pub fn host_given_words(words: Vec<String>) -> Vec<String> {
    let valued = [
        "-GiB",
        "-Alias",
        "-Host",
        "-InstanceType",
        "-Platform",
        "-Confirm",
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
        .is_some_and(|c| !matches!(c, "ca" | "guard" | "provision" | "retire"))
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
