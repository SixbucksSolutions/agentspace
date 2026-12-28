//! How a test looks for a user's or a computer's name in a text (E1.18-T01-S02, #0630).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. A check that a message holds no
//! name MUST look with [`name_is_in`] and never with `contains`, which finds the user `agent` in
//! "agentspace". The conformance suite's `Test-ConformanceNameIn` (conformance/name-common.ps1) is the
//! same rule. The tests of agentspace-driver-ec2, agentspace-alias and agentspace-credential take this
//! file by its path.

use std::ops::Range;

/// True when `name` occurs in `text`, in any case, with no letter and no digit directly beside it.
///
/// `_`, `-`, `.`, `\` and `/` are neither, so a folder of a path is found. Every occurrence is looked
/// at: "agentspace for agent" holds `agent`. An empty name is never in a text, and there is no minimum
/// length.
///
/// agentspace's two profiles, [`PROFILES`], are words of its own that its messages name, so a name that
/// stands only inside one of them is not found: it says nothing of the user `agent`. A name that is itself
/// a profile's is found as any other.
pub fn name_is_in(text: &str, name: &str) -> bool {
    let name: Vec<char> = name.chars().flat_map(folded).collect();
    let mut text = text.to_string();
    for profile in PROFILES {
        if !profile.chars().eq(name.iter().copied()) && find(profile, &name).is_some() {
            let profile: Vec<char> = profile.chars().collect();
            while let Some(found) = find(&text, &profile) {
                text.replace_range(found, " ");
            }
        }
    }
    find(&text, &name).is_some()
}

const PROFILES: [&str; 2] = ["agent-linux", "agent-windows"];

/// Where `name`, already folded, first stands in `text` as a word of its own.
fn find(text: &str, name: &[char]) -> Option<Range<usize>> {
    if name.is_empty() {
        return None;
    }
    let mut before = None;
    for (at, c) in text.char_indices() {
        if before.is_none_or(|b: char| !b.is_alphanumeric())
            && let Some(after) = after_name(&text[at..], name)
            && !after.starts_with(char::is_alphanumeric)
        {
            return Some(at..text.len() - after.len());
        }
        before = Some(c);
    }
    None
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
