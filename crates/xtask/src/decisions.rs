//! `cargo xtask decisions`: docs/decisions-index.md, checked against docs/decisions.md (#0687).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing.
//!
//! A decision is a heading of docs/decisions.md that starts with `D` and a number, which MUST NOT be
//! given twice. The index MUST have an entry for each, one list line under a `## ` heading:
//!
//! - `- [D65] **Changed by [D193].** What it is about. **Before you** add a size.`
//! - The names of the rulings meant MAY stand between the number and the state. The state is
//!   `Holds`, `Changed by ...`, `Replaced by ...` or `Done`, in bold, with its full stop inside.
//!   `Replaced by` and `Done` MAY leave **Before you** out.
//! - A decision MAY have several entries. List lines above the first `## ` heading are free.
//!
//! Every D-number of the index MUST be a decision's, written `[Dn]`, and defined by one line,
//! `[Dn]: decisions.md#<the heading's slug>`. Nothing in a code span or a fence is read. A code span
//! that runs over a line's end is not seen as one, since every entry is one line.
//!
//! What it does not see: whether an entry is right. It does not compare the entry's state with the
//! one in the decision's own header, since many headers are older than what changed them.
//!
//! This module reads no file and runs no program: it is handed the two texts.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::anchors::{self, Heading};

/// The decisions, from the repository's root.
pub const DECISIONS: &str = "docs/decisions.md";
/// Their index, from the repository's root.
pub const INDEX: &str = "docs/decisions-index.md";

/// How an entry reads.
const FORM: &str = "`- [Dn] **Holds.** What it is about. **Before you** change it.`";

/// One thing that is wrong, and what to write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The file the line is in: the index, or the decisions for a heading that has no entry.
    pub file: &'static str,
    /// The line, counted from 1.
    pub line: usize,
    /// What is wrong, and what to write.
    pub what: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.what)
    }
}

/// What a check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    /// How many decisions there are.
    pub decisions: usize,
    /// The index's problems by line, then the numbers given twice, then the decisions that have no
    /// entry.
    pub problems: Vec<Problem>,
}

/// A decision, as its heading gives it.
struct Decision<'a> {
    /// `D` and its number.
    name: &'a str,
    title: &'a str,
    heading: &'a Heading,
}

impl<'a> Decision<'a> {
    fn of(heading: &'a Heading) -> Option<Self> {
        let content = heading.content.as_str();
        let (name, title) = content.split_once(['.', ':', ' ']).unwrap_or((content, ""));
        is_name(name).then(|| Decision {
            name,
            title: title.trim(),
            heading,
        })
    }

    /// Where its definition MUST point.
    fn address(&self) -> String {
        format!("decisions.md#{}", self.heading.slug)
    }

    /// Its definition, as the index MUST have it.
    fn definition(&self) -> String {
        format!("[{}]: {}", self.name, self.address())
    }
}

/// Whether `text` is `D` and a number.
fn is_name(text: &str) -> bool {
    text.strip_prefix('D')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Each D-number of a line that stands alone: where it starts, and the number as written.
fn d_numbers(line: &str) -> impl Iterator<Item = (usize, &str)> {
    line.match_indices('D').filter_map(|(at, _)| {
        let digits = line[at + 1..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count();
        let end = at + 1 + digits;
        let alone = !line[..at].ends_with(char::is_alphanumeric)
            && !line[end..].starts_with(char::is_alphanumeric);
        (digits > 0 && alone).then(|| (at, &line[at..end]))
    })
}

/// Whether the number at `at` is written `[Dn]`, and so links by its definition: a `(` or a `[`
/// after it would give it another address.
fn bracketed(line: &str, at: usize, name: &str) -> bool {
    line[..at].ends_with('[')
        && line[at + name.len()..]
            .strip_prefix(']')
            .is_some_and(|after| !after.starts_with(['(', '[']))
}

/// Whether `text` names a decision other than `own`.
fn names_another(text: &str, own: &str) -> bool {
    d_numbers(text).any(|(at, name)| name != own && bracketed(text, at, name))
}

/// Whether `text` names a card, `#` and four digits.
fn names_card(text: &str) -> bool {
    text.match_indices('#').any(|(at, _)| {
        text[at + 1..]
            .bytes()
            .take_while(u8::is_ascii_digit)
            .count()
            == 4
    })
}

/// The line with each byte of a code span made `~`, so that nothing in one is read.
fn without_code(line: &str) -> String {
    let bytes: Vec<u8> = line
        .bytes()
        .zip(anchors::code_spans(line.as_bytes()))
        .map(|(byte, code)| if code { b'~' } else { byte })
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A line that defines a D-number: the number, and all that follows the colon.
fn definition(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let (name, after) = rest.strip_prefix('[')?.split_once("]:")?;
    is_name(name).then_some((name, after.trim()))
}

fn is_list_line(line: &str) -> bool {
    let text = line.trim_start();
    let numbered = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let after = match numbered.strip_prefix(['.', ')']) {
        Some(after) if numbered.len() < text.len() => Some(after),
        _ => text.strip_prefix(['-', '*', '+']),
    };
    after.is_some_and(|after| after.is_empty() || after.starts_with([' ', '\t']))
}

/// What is wrong with the entry of `name`, given what follows its `[Dn]`.
fn entry_fault(name: &str, after: &str) -> Option<String> {
    let form = || Some(format!("This entry is not in the form {FORM}"));
    let Some((rulings, rest)) = after.strip_prefix(' ').and_then(|r| r.split_once("**")) else {
        return form();
    };
    let Some((state, rest)) = rest.split_once("**") else {
        return form();
    };
    // With no state in bold, the first bold run is the one of **Before you**.
    if state == "Before you"
        || rulings.contains('*')
        || !(rulings.is_empty() || rulings.ends_with(' '))
    {
        return form();
    }
    let states = "`**Holds.**`, `**Changed by [Dn].**`, `**Replaced by [Dn].**` or `**Done.**`";
    let Some(state) = state.strip_suffix('.') else {
        return Some(format!(
            "The state MUST end with a full stop inside the bold: write {states}"
        ));
    };
    let binds = if let Some(by) = state.strip_prefix("Changed by") {
        if !names_another(by, name) {
            return Some(format!(
                "`Changed by` MUST name the decision that changed {name}, as [Dn]"
            ));
        }
        true
    } else if let Some(by) = state.strip_prefix("Replaced by") {
        if !(names_another(by, name) || names_card(by) || !anchors::scan(by).links.is_empty()) {
            return Some(format!(
                "`Replaced by` MUST name what replaced {name}: another [Dn], a card #nnnn or a link"
            ));
        }
        false
    } else if state == "Holds" || state == "Done" {
        state == "Holds"
    } else {
        return Some(format!("There is no such state: write {states}"));
    };
    let Some(rest) = rest.strip_prefix(' ') else {
        return form();
    };
    let (about, before) = match rest.split_once("**Before you**") {
        Some((about, before)) => (about, Some(before.trim())),
        None => (rest, None),
    };
    if about.trim().is_empty() {
        return form();
    }
    match before {
        Some("") => Some("Name the change after `**Before you**`".to_string()),
        None if binds => Some(format!(
            "An entry that holds or was changed MUST end with `**Before you**` and a change: {FORM}"
        )),
        _ => None,
    }
}

/// What the index says, as far as it has been read.
#[derive(Default)]
struct Index<'a> {
    problems: Vec<Problem>,
    /// The decisions that have an entry.
    entered: HashSet<&'a str>,
    /// The line each decision is first named on as `[Dn]`.
    used: HashMap<&'a str, usize>,
    /// The line of each decision's definition.
    defined: HashMap<&'a str, usize>,
}

impl<'a> Index<'a> {
    fn problem(&mut self, line: usize, what: String) {
        self.problems.push(Problem {
            file: INDEX,
            line,
            what,
        });
    }

    fn read(&mut self, text: &str, decisions: &HashMap<&'a str, &Decision<'a>>) {
        let mut fence = None;
        // Whether a part's `## ` heading has been met.
        let mut in_parts = false;
        // Whether text is open above, so that a definition would be read as more of it.
        let mut open = false;
        for (number, line) in (1..).zip(text.lines()) {
            if let Some((mark, length)) = fence {
                if anchors::closes_fence(line, mark, length) {
                    fence = None;
                }
                continue;
            }
            fence = anchors::opens_fence(line);
            if fence.is_some() || line.trim().is_empty() {
                open = false;
                continue;
            }
            let line = without_code(line);
            if let Some((name, address)) = definition(&line) {
                self.read_definition(number, name, address, open, decisions);
                open = false;
                continue;
            }
            for (at, name) in d_numbers(&line) {
                match decisions.get_key_value(name) {
                    None => self.problem(
                        number,
                        format!("{name} is no decision of {DECISIONS}: name one that is"),
                    ),
                    Some((&known, _)) if bracketed(&line, at, name) => {
                        self.used.entry(known).or_insert(number);
                    }
                    Some(_) => self.problem(number, format!("Write {name} as [{name}], alone")),
                }
            }
            in_parts |= line.trim_start_matches(' ').starts_with("## ");
            open = anchors::atx_heading(&line).is_none();
            if in_parts && is_list_line(&line) {
                let entry = line
                    .strip_prefix("- [")
                    .and_then(|rest| rest.split_once(']'))
                    .filter(|(name, _)| is_name(name));
                let Some((name, after)) = entry else {
                    self.problem(number, format!("This list line is no entry: write {FORM}"));
                    continue;
                };
                if let Some((&known, _)) = decisions.get_key_value(name) {
                    self.entered.insert(known);
                }
                if let Some(what) = entry_fault(name, after) {
                    self.problem(number, what);
                }
            }
        }
    }

    fn read_definition(
        &mut self,
        number: usize,
        name: &str,
        address: &str,
        open: bool,
        decisions: &HashMap<&'a str, &Decision<'a>>,
    ) {
        let Some((&known, decision)) = decisions.get_key_value(name) else {
            let what = format!("{name} is no decision of {DECISIONS}: take this line out");
            self.problem(number, what);
            return;
        };
        if let Some(first) = self.defined.get(known) {
            let what = format!("{name} is defined at line {first} already: take this line out");
            self.problem(number, what);
            return;
        }
        self.defined.insert(known, number);
        let right = decision.definition();
        if address != decision.address() {
            let what = format!("{name} does not point at its heading: write {right}");
            self.problem(number, what);
        }
        if open {
            let what = format!(
                "This definition is read as part of the text above it: put a blank line before {right}"
            );
            self.problem(number, what);
        }
    }

    /// What only the whole index shows: a definition that is missing, or that nothing uses.
    fn close(&mut self, decisions: &HashMap<&'a str, &Decision<'a>>) {
        let mut found = Vec::new();
        for (name, &line) in &self.used {
            if !self.defined.contains_key(name) {
                let right = decisions[name].definition();
                found.push((
                    line,
                    format!("{name} has no definition: write this line at the file's end: {right}"),
                ));
            }
        }
        for (name, &line) in &self.defined {
            if !self.used.contains_key(name) {
                found.push((
                    line,
                    format!("Nothing names [{name}]: name it in its entry, or take this line out"),
                ));
            }
        }
        for (line, what) in found {
            self.problem(line, what);
        }
        self.problems
            .sort_by(|a, b| (a.line, &a.what).cmp(&(b.line, &b.what)));
        self.problems.dedup();
    }
}

/// Checks the index's text against the decisions' text, or `None` when the decisions hold no
/// decision: nothing was checked then, which MUST NOT pass.
pub fn check(decisions: &str, index: &str) -> Option<Checked> {
    let headings = anchors::scan(decisions).headings;
    let all: Vec<Decision<'_>> = headings.iter().filter_map(Decision::of).collect();
    if all.is_empty() {
        return None;
    }
    let mut known: HashMap<&str, &Decision<'_>> = HashMap::new();
    let mut twice = Vec::new();
    for decision in &all {
        // Two branches MAY each have taken the next number.
        match known.entry(decision.name) {
            Entry::Vacant(place) => _ = place.insert(decision),
            Entry::Occupied(first) => twice.push(Problem {
                file: DECISIONS,
                line: decision.heading.line,
                what: format!(
                    "{} is the decision at line {} already: give this one the next free number",
                    decision.name,
                    first.get().heading.line
                ),
            }),
        }
    }
    let mut found = Index::default();
    found.read(index, &known);
    found.close(&known);
    found.problems.append(&mut twice);
    for decision in &all {
        if found.entered.contains(decision.name) {
            continue;
        }
        let Decision { name, title, .. } = decision;
        let mut what = format!(
            "{name} ({title}) has no entry in {INDEX}: write one under a `## ` heading, as {FORM}"
        );
        if !found.defined.contains_key(name) {
            what.push_str(" Then this line at the file's end: ");
            what.push_str(&decision.definition());
        }
        found.problems.push(Problem {
            file: DECISIONS,
            line: decision.heading.line,
            what,
        });
    }
    Some(Checked {
        decisions: known.len(),
        problems: found.problems,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: &str = "\
# Decisions

### D1. Clients never know the backend

## D2: Sizes, `m` by default

### D3. A size by hand

### D4. v0.07's turns

```
### D9. In a fence, so none
```
";

    /// Sound, with each thing that the form allows. Line 9 is D1's entry, and line 17 its
    /// definition.
    const SOUND: &str = "\
# The index

Free prose may name [D1], and `D999` in code is not read.

- A list above the parts is free.

## Sizes

- [D1] **Holds.** What a client sees. **Before you** add a field.
- [D2] M1 to M3, E1 **Changed by [D1].** The sizes. **Before you** add one.
- [D3] **Replaced by [D2].** A size by hand, `**/*.rs` and all.
- [D3] **Replaced by #0011.** A size by hand.
- [D3] **Replaced by [AGENTS.md](../AGENTS.md).** A size by hand.
- [D4] **Done.** v0.07's turns.

```
- D999 in a fence is not read
[D1]: nowhere
```

[D1]: decisions.md#d1-clients-never-know-the-backend
[D2]: decisions.md#d2-sizes-m-by-default
[D3]: decisions.md#d3-a-size-by-hand
[D4]: decisions.md#d4-v007s-turns
";

    const D1: &str = "- [D1] **Holds.** What a client sees. **Before you** add a field.";

    fn lines(index: &str) -> Vec<String> {
        let checked = check(DOC, index).expect("The planted decisions are read");
        checked.problems.iter().map(ToString::to_string).collect()
    }

    /// The problems of the sound index with `old`, which MUST be in it, made `new`.
    fn changed(old: &str, new: &str) -> Vec<String> {
        assert!(SOUND.contains(old), "{old}");
        lines(&SOUND.replacen(old, new, 1))
    }

    /// Asserts that there is one problem, on `line` of the index, saying `part`.
    fn one(found: &[String], line: usize, part: &str) {
        let at = format!("docs/decisions-index.md:{line}: ");
        assert!(
            found.len() == 1 && found[0].starts_with(&at) && found[0].contains(part),
            "wanted {at}...{part}, found {found:#?}"
        );
    }

    #[test]
    fn a_sound_index_has_no_problem() {
        let checked = check(DOC, SOUND).expect("The planted decisions are read");
        assert_eq!(checked.problems, []);
        assert_eq!(checked.decisions, 4);
    }

    #[test]
    fn decisions_with_none_in_them_are_not_a_pass() {
        assert_eq!(check("# Decisions\n\n### Later\n", SOUND), None);
        assert_eq!(check("", ""), None);
    }

    #[test]
    fn a_decision_with_no_entry_is_told_by_its_heading() {
        // Neither an entry above the first part nor a mention is an entry.
        let index = "- [D4] **Done.** Above the parts.\n".to_string()
            + &SOUND.replace("- [D4] **Done.** v0.07's turns.\n", "See [D4].\n");
        assert_eq!(
            lines(&index),
            [format!(
                "docs/decisions.md:9: D4 (v0.07's turns) has no entry in docs/decisions-index.md: \
                 write one under a `## ` heading, as {FORM}"
            )]
        );
    }

    #[test]
    fn a_new_decision_is_told_with_its_definition_line() {
        let doc = format!("{DOC}\n## D5: A new one\n");
        let found = check(&doc, SOUND).expect("read").problems;
        assert_eq!(found.len(), 1, "{found:#?}");
        assert!(
            found[0]
                .what
                .ends_with("at the file's end: [D5]: decisions.md#d5-a-new-one"),
            "{}",
            found[0]
        );
    }

    #[test]
    fn a_number_given_to_two_decisions_is_refused() {
        let doc = format!("{DOC}\n## D2: Another branch's\n");
        let found = check(&doc, SOUND).expect("read").problems;
        assert_eq!(found.len(), 1, "{found:#?}");
        assert_eq!(
            found[0].to_string(),
            "docs/decisions.md:15: D2 is the decision at line 5 already: give this one the next free \
             number"
        );
    }

    #[test]
    fn a_number_that_is_no_decision_is_refused_anywhere() {
        one(
            &changed("name [D1]", "name [D999]"),
            3,
            "D999 is no decision",
        );
        one(&changed("name [D1]", "name D9"), 3, "D9 is no decision");
        one(
            &changed("add a field.", "add [D999]."),
            9,
            "D999 is no decision",
        );
        one(
            &changed("[D4]: decisions", "[D7]: decisions.md#x\n[D4]: decisions"),
            24,
            "D7 is no decision",
        );
        // Part of a longer word is no number.
        assert!(changed("name [D1]", "name D3D11, AD7 and D7s").is_empty());
    }

    #[test]
    fn a_change_or_a_replacement_that_names_nothing_is_refused() {
        for by in ["", " the new rule", " [D3]", " `[D2]`", " #11", " `#0011`"] {
            one(
                &changed("Replaced by [D2].", &format!("Replaced by{by}.")),
                11,
                "`Replaced by` MUST name what replaced D3",
            );
        }
        for by in ["", " [D2]", " #0011", " [x](y.md)"] {
            one(
                &changed("Changed by [D1].", &format!("Changed by{by}.")),
                10,
                "`Changed by` MUST name the decision that changed D2",
            );
        }
    }

    #[test]
    fn a_list_line_that_is_not_in_the_form_is_refused() {
        for (new, part) in [
            ("- [D1] Holds. What. **Before you** go.", "not in the form"),
            ("- [D1] M1: Holds. What.", "not in the form"),
            (
                "- [D1]**Holds.** What. **Before you** go.",
                "not in the form",
            ),
            (
                "- [D1] *M1* **Holds.** What. **Before you** go.",
                "not in the form",
            ),
            (
                "- [D1] **Holds.**What. **Before you** go.",
                "not in the form",
            ),
            ("- [D1] **Holds.** **Before you** go.", "not in the form"),
            (
                "- [D1] **Holds** What. **Before you** go.",
                "full stop inside",
            ),
            (
                "- [D1] **Stands.** What. **Before you** go.",
                "no such state",
            ),
            ("- [D1] **Holds.** What.", "MUST end with `**Before you**`"),
            ("- [D1] **Holds.** What. **Before you**", "Name the change"),
            ("- [D1] **Done.** What. **Before you**", "Name the change"),
        ] {
            one(&changed(D1, new), 9, part);
        }
        one(
            &changed(
                "- [D2] M1 to M3, E1 **Changed by [D1].** The sizes. **Before you** add one.",
                "- [D2] **Changed by [D1].** The sizes.",
            ),
            10,
            "MUST end with `**Before you**`",
        );
        for other in ["- See also.", "* [D1] too", "  - A sub-item", "1. First"] {
            one(
                &changed(D1, &format!("{D1}\n{other}")),
                10,
                "This list line is no entry",
            );
        }
        assert!(changed(D1, &format!("{D1}\n\nProse, **bold** and 2 words.")).is_empty());
    }

    #[test]
    fn a_number_that_is_not_in_brackets_alone_is_refused() {
        for new in [
            "D2",
            "[D2](decisions.md#d2-sizes-m-by-default)",
            "[D2][D1]",
            "[D2, D3]",
        ] {
            let found = changed("name [D1]", &format!("name {new}"));
            assert!(
                found
                    .iter()
                    .any(|p| p.starts_with("docs/decisions-index.md:3: Write D2 as [D2]")),
                "{new}: {found:#?}"
            );
        }
    }

    #[test]
    fn a_missing_definition_is_told_with_the_line_to_write() {
        let found = changed("[D2]: decisions.md#d2-sizes-m-by-default\n", "");
        assert_eq!(
            found,
            [
                "docs/decisions-index.md:10: D2 has no definition: write this line at the file's end: \
              [D2]: decisions.md#d2-sizes-m-by-default"
            ]
        );
    }

    #[test]
    fn a_wrong_address_is_told_with_the_line_to_write() {
        for wrong in [
            "decisions.md#d2-sizes",
            "decisions.md#d1-clients-never-know-the-backend",
            "",
        ] {
            one(
                &changed("decisions.md#d2-sizes-m-by-default", wrong),
                22,
                "does not point at its heading: write [D2]: decisions.md#d2-sizes-m-by-default",
            );
        }
    }

    #[test]
    fn a_definition_written_twice_is_refused() {
        let twice = "[D4]: decisions.md#d4-v007s-turns\n";
        one(
            &changed(twice, &format!("{twice}{twice}")),
            25,
            "D4 is defined at line 24 already",
        );
    }

    #[test]
    fn a_definition_that_nothing_uses_is_refused() {
        let found = changed("- [D4] **Done.** v0.07's turns.\n", "");
        assert!(
            found[0].starts_with("docs/decisions-index.md:23: Nothing names [D4]"),
            "{found:#?}"
        );
    }

    #[test]
    fn a_definition_right_under_text_is_refused_once() {
        one(
            &changed("\n\n[D1]: decisions", "\nThe addresses:\n[D1]: decisions"),
            21,
            "put a blank line before [D1]:",
        );
    }
}
