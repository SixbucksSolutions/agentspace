//! How a test looks for a user's or a computer's name in a text (E1.18-T01-S02, #0630).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. A check that a message holds no
//! name MUST look with [`name_is_in`] and never with `contains`, which finds the user `agent` in
//! "agentspace". The conformance suite's `Test-ConformanceNameIn` (conformance/name-common.ps1) is the
//! same rule. The tests of agentspace-driver-ec2 and agentspace-alias take this file by its path.

/// True when `name` occurs in `text`, in any case, with no letter and no digit directly beside it.
///
/// `_`, `-`, `.`, `\` and `/` are neither, so a folder of a path is found. Every occurrence is looked
/// at: "agentspace for agent" holds `agent`. An empty name is never in a text, and there is no minimum
/// length.
pub fn name_is_in(text: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().flat_map(folded).collect();
    if name.is_empty() {
        return false;
    }
    let mut before = None;
    for (at, c) in text.char_indices() {
        if before.is_none_or(|b: char| !b.is_alphanumeric())
            && after_name(&text[at..], &name)
                .is_some_and(|after| !after.starts_with(char::is_alphanumeric))
        {
            return true;
        }
        before = Some(c);
    }
    false
}

/// What follows `name`, already folded, when `text` starts with it. The text is folded one character at
/// a time, so a case that takes another number of characters or bytes moves no index, and a name that
/// ends inside a character's folded form is not there.
fn after_name<'a>(text: &'a str, name: &[char]) -> Option<&'a str> {
    let mut rest = name;
    let mut chars = text.chars();
    while !rest.is_empty() {
        for f in folded(chars.next()?) {
            rest = rest.strip_prefix(&[f])?;
        }
    }
    Some(chars.as_str())
}

/// A character without its case: its uppercase form in lowercase, so that both forms of a sigma agree.
fn folded(c: char) -> impl Iterator<Item = char> {
    c.to_uppercase().flat_map(char::to_lowercase)
}
