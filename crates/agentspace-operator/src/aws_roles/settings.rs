//! The AWS CLI's settings file as `aws-roles` changes it: bytes in, bytes or a refusal out
//! (docs/operator.md, aws-roles, The settings file; D215 U3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **Nothing here reads or writes a file**, and no refusal quotes a byte of the settings.
//! - **Every byte outside the two profiles MUST stay as it was**: line endings of any kind, a byte
//!   order mark, comments, other profiles, text that is not UTF-8. The one byte or two that may be
//!   added there end a last line that had no ending ([`with_profile`]).
//! - **Lines and options are read as the AWS CLI's own parser reads them** (Python's
//!   `configparser`): a line indented further than the option above it is that option's next line,
//!   blank lines and comments between them notwithstanding, so a setting nested in another option
//!   is never taken for one of the profile's own.

use std::ops::Range;

/// The two options `aws-roles` answers for.
const ROLE_ARN: &str = "role_arn";
const SOURCE_PROFILE: &str = "source_profile";
/// The option [`keeps_history`] looks for, which `aws-roles` never writes.
const CLI_HISTORY: &str = "cli_history";

/// Why the settings cannot be changed: the `<reason>` of operator.md's line, with no value in it.
pub(super) type Refusal = String;

/// A profile's own two options as they stand, each `None` when it is missing or empty. A value that
/// goes on over more than one line holds a line feed for each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Profile {
    pub(super) role_arn: Option<Vec<u8>>,
    pub(super) source_profile: Option<Vec<u8>>,
}

/// One line: its text, and where it ends with its ending, which is `\n`, `\r`, `\r\n` or nothing.
struct Line {
    start: usize,
    text_end: usize,
    end: usize,
}

impl Line {
    fn text<'a>(&self, bytes: &'a [u8]) -> &'a [u8] {
        &bytes[self.start..self.text_end]
    }

    fn ending<'a>(&self, bytes: &'a [u8]) -> &'a [u8] {
        &bytes[self.text_end..self.end]
    }
}

fn lines(bytes: &[u8]) -> Vec<Line> {
    let mut found = Vec::new();
    let mut start = 0;
    while start < bytes.len() {
        let text_end = bytes[start..]
            .iter()
            .position(|b| matches!(b, b'\n' | b'\r'))
            .map_or(bytes.len(), |at| start + at);
        let ending = match bytes[text_end..] {
            [b'\r', b'\n', ..] => 2,
            [] => 0,
            _ => 1,
        };
        found.push(Line {
            start,
            text_end,
            end: text_end + ending,
        });
        start = text_end + ending;
    }
    found
}

fn is_blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | 0x0b | 0x0c)
}

/// How many blanks `text` starts with.
fn indent(text: &[u8]) -> usize {
    text.iter().take_while(|b| is_blank(**b)).count()
}

/// Where `text`, less the blanks around it, stands in it.
fn trimmed(text: &[u8]) -> Range<usize> {
    let from = indent(text);
    let to = text
        .iter()
        .rposition(|b| !is_blank(*b))
        .map_or(from, |at| at + 1);
    from..to
}

/// Whether a line is blank, or a comment at any indent: it says nothing to the AWS CLI.
fn says_nothing(text: &[u8]) -> bool {
    matches!(text.get(indent(text)), None | Some(b'#' | b';'))
}

/// Whether a line, less its indent, is some section's header to the AWS CLI: `[`, at least one character
/// and a `]`, whatever follows.
fn is_section(text: &[u8]) -> bool {
    text.starts_with(b"[")
        && text
            .iter()
            .rposition(|b| *b == b']')
            .is_some_and(|at| at > 1)
}

/// Whether a line is `profile`'s header, as `agentspace-run`'s `is_profile_header` takes one, which
/// decides whether a call goes through the profile: the two MUST agree.
fn is_header(text: &[u8], profile: &str) -> bool {
    const BLANK: [char; 2] = [' ', '\t'];
    let line = String::from_utf8_lossy(text);
    let header = line
        .strip_prefix('[')
        .and_then(|rest| rest.rfind(']').map(|end| &rest[..end]));
    let Some(rest) = header.and_then(|h| h.trim_end_matches(BLANK).strip_prefix("profile")) else {
        return false;
    };
    let name = rest.trim_start_matches(BLANK);
    if name.len() == rest.len() {
        // Nothing parts the two words.
        return false;
    }
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|&quote| name.strip_prefix(quote)?.strip_suffix(quote));
    unquoted.unwrap_or(name) == profile
}

/// One option of a profile, by the numbers of its lines.
struct Opt {
    name: Vec<u8>,
    /// Where its value stands on its first line, in the whole file: empty for no value.
    value: Range<usize>,
    /// Whether a blank parts the value, or its place, from the `=` or `:`.
    parted: bool,
    /// Its further lines, blank ones and comments left out.
    more: Vec<usize>,
}

/// Where a profile stands: its header's line, and its last line's number and one more.
struct Place {
    header: usize,
    end: usize,
}

/// `profile`'s place, `None` when it is not there, or the refusal of one that stands twice.
fn place(bytes: &[u8], lines: &[Line], profile: &str) -> Result<Option<Place>, Refusal> {
    let mut headers = (0..lines.len()).filter(|&at| is_header(lines[at].text(bytes), profile));
    let Some(header) = headers.next() else {
        return Ok(None);
    };
    if headers.next().is_some() {
        return Err(format!("it holds the profile {profile} twice"));
    }
    let end = end_of(bytes, lines, header);
    Ok(Some(Place { header, end }))
}

/// The number of the last line, and one more, of the profile whose header is the line `header`.
fn end_of(bytes: &[u8], lines: &[Line], header: usize) -> usize {
    let mut end = (header + 1..lines.len())
        .find(|&at| is_section(lines[at].text(bytes)))
        .unwrap_or(lines.len());
    while end > header + 1 && says_nothing(lines[end - 1].text(bytes)) {
        end -= 1;
    }
    end
}

/// The options of the profile at `place`.
fn options(bytes: &[u8], lines: &[Line], place: &Place) -> Vec<Opt> {
    let mut found: Vec<Opt> = Vec::new();
    // The indent of the option being read, once there is one.
    let mut open: Option<usize> = None;
    for (at, line) in lines
        .iter()
        .enumerate()
        .take(place.end)
        .skip(place.header + 1)
    {
        let text = line.text(bytes);
        if says_nothing(text) {
            continue;
        }
        let deep = indent(text);
        if open.is_some_and(|level| deep > level) {
            if let Some(last) = found.last_mut() {
                last.more.push(at);
            }
            continue;
        }
        let Some(mark) = text.iter().position(|b| matches!(b, b'=' | b':')) else {
            // No option: the AWS CLI refuses the whole file for such a line.
            open = None;
            continue;
        };
        open = Some(deep);
        let after = mark + 1;
        let value = trimmed(&text[after..]);
        found.push(Opt {
            name: text[..mark][trimmed(&text[..mark])].to_ascii_lowercase(),
            value: line.start + after + value.start..line.start + after + value.end,
            parted: value.start > 0,
            more: Vec::new(),
        });
    }
    found
}

/// The option `name` of `profile`, or the refusal of one given twice.
fn option<'a>(options: &'a [Opt], profile: &str, name: &str) -> Result<Option<&'a Opt>, Refusal> {
    let mut given = options.iter().filter(|o| o.name == name.as_bytes());
    let first = given.next();
    if given.next().is_some() {
        return Err(format!("its profile {profile} gives {name} twice"));
    }
    Ok(first)
}

/// An option's value as the AWS CLI reads it, `None` for an empty one.
fn value_of(bytes: &[u8], lines: &[Line], option: &Opt) -> Option<Vec<u8>> {
    let mut value = bytes[option.value.clone()].to_vec();
    for &at in &option.more {
        let text = lines[at].text(bytes);
        value.push(b'\n');
        value.extend_from_slice(&text[trimmed(text)]);
    }
    (!value.is_empty()).then_some(value)
}

/// The refusal of a file that this module and the AWS CLI's own parser would not read alike, so that no
/// change is made from a wrong reading.
fn check(bytes: &[u8]) -> Result<(), Refusal> {
    if bytes.contains(&0) {
        return Err("it holds a NUL byte".to_string());
    }
    let lines = lines(bytes);
    if lines
        .iter()
        .any(|line| odd_blank(&line.text(bytes)[indent(line.text(bytes))..], true))
    {
        return Err("a line of it begins with a blank that is no space or tab".to_string());
    }
    if has_indented_header(bytes, &lines) {
        return Err("it holds a section's header that does not begin its line".to_string());
    }
    Ok(())
}

/// Whether `text` begins with, or, unless `first` alone is asked, holds a character that Python takes for
/// a blank and this module does not. In text that is not UTF-8 the two are bytes of a Windows code page.
fn odd_blank(text: &[u8], first: bool) -> bool {
    let odd = |c: char| {
        matches!(c, '\u{1c}'..='\u{1f}') || (c.is_whitespace() && !c.is_ascii_whitespace())
    };
    match std::str::from_utf8(text) {
        Ok(text) => text
            .chars()
            .take(if first { 1 } else { usize::MAX })
            .any(odd),
        Err(_) => text
            .iter()
            .take(if first { 1 } else { usize::MAX })
            .any(|b| matches!(b, 0x1c..=0x1f | 0x85 | 0xa0)),
    }
}

/// Whether an indented line is a section's header to the AWS CLI: its parser takes one at any indent,
/// but where the line goes on with the option above it. `agentspace-run` takes none that is indented, and
/// what stands below one is not the section's above.
fn has_indented_header(bytes: &[u8], lines: &[Line]) -> bool {
    // The indent of the option being read, once there is one.
    let mut open: Option<usize> = None;
    for line in lines {
        let text = line.text(bytes);
        if says_nothing(text) {
            continue;
        }
        let deep = indent(text);
        if open.is_some_and(|level| deep > level) {
            continue;
        }
        open = Some(deep);
        if is_section(&text[deep..]) {
            if deep > 0 {
                return true;
            }
            open = None;
        }
    }
    false
}

/// `profile` as it stands in `bytes`, or `None` when it is not there.
pub(super) fn read_profile(bytes: &[u8], profile: &str) -> Result<Option<Profile>, Refusal> {
    check(bytes)?;
    let lines = lines(bytes);
    let Some(place) = place(bytes, &lines, profile)? else {
        return Ok(None);
    };
    let odd = (place.header + 1..place.end)
        .map(|at| lines[at].text(bytes))
        .any(|text| !says_nothing(text) && odd_blank(text, false));
    if odd {
        return Err(format!(
            "its profile {profile} holds a blank that is no space or tab"
        ));
    }
    let options = options(bytes, &lines, &place);
    let value = |name: &str| -> Result<Option<Vec<u8>>, Refusal> {
        Ok(option(&options, profile, name)?.and_then(|o| value_of(bytes, &lines, o)))
    };
    Ok(Some(Profile {
        role_arn: value(ROLE_ARN)?,
        source_profile: value(SOURCE_PROFILE)?,
    }))
}

/// Whether `profile`, `default` among them, turns on the AWS CLI's history of its own calls
/// (`cli_history = enabled`, in those letters), which holds each answer AWS gave. A profile that stands
/// twice does when either does, and nothing here is a refusal.
pub(super) fn keeps_history(bytes: &[u8], profile: &str) -> bool {
    let lines = lines(bytes);
    (0..lines.len())
        .filter(|&at| {
            let text = lines[at].text(bytes);
            is_header(text, profile) || (profile == "default" && text.starts_with(b"[default]"))
        })
        .any(|header| {
            let end = end_of(bytes, &lines, header);
            options(bytes, &lines, &Place { header, end })
                .iter()
                .any(|o| {
                    o.name == CLI_HISTORY.as_bytes()
                        && value_of(bytes, &lines, o).as_deref() == Some(b"enabled")
                })
        })
}

/// The ending new lines take: the first line's, and in a file with none, the system's own.
fn new_ending<'a>(bytes: &'a [u8], lines: &[Line]) -> &'a [u8] {
    let system: &[u8] = if cfg!(windows) { b"\r\n" } else { b"\n" };
    lines
        .first()
        .map(|line| line.ending(bytes))
        .filter(|ending| !ending.is_empty())
        .unwrap_or(system)
}

/// The empty line put below a line that ends in `above`, in a file whose new lines end in `ending`. Below
/// a carriage return alone it is another one, since a line feed there would make one ending of the two.
fn blank_line<'a>(above: &[u8], ending: &'a [u8]) -> &'a [u8] {
    if above == b"\r" && ending == b"\n" {
        b"\r"
    } else {
        ending
    }
}

/// `bytes` with `profile` taking `role_arn` through `source_profile`: added at the end when it is
/// not there, one blank line below what is above it, and else with those two options alone made so.
/// An option that already has its value is left byte for byte.
pub(super) fn with_profile(
    bytes: &[u8],
    profile: &str,
    role_arn: &[u8],
    source_profile: &[u8],
) -> Result<Vec<u8>, Refusal> {
    check(bytes)?;
    let lines = lines(bytes);
    let ending = new_ending(bytes, &lines);
    let wanted = [(ROLE_ARN, role_arn), (SOURCE_PROFILE, source_profile)];
    let Some(place) = place(bytes, &lines, profile)? else {
        let mut out = bytes.to_vec();
        if let Some(last) = lines.last() {
            if last.ending(bytes).is_empty() {
                out.extend_from_slice(ending);
            }
            out.extend_from_slice(blank_line(last.ending(bytes), ending));
        }
        out.extend_from_slice(format!("[profile {profile}]").as_bytes());
        out.extend_from_slice(ending);
        for (name, value) in wanted {
            out.extend_from_slice(format!("{name} = ").as_bytes());
            out.extend_from_slice(value);
            out.extend_from_slice(ending);
        }
        return Ok(out);
    };

    let options = options(bytes, &lines, &place);
    // A new line stands as deep as the option after it: at a lesser indent, the AWS CLI would read
    // that option as the new line's own value.
    let deep = (place.header + 1..place.end)
        .map(|at| lines[at].text(bytes))
        .find(|text| !says_nothing(text))
        .map_or(&[][..], |text| &text[..indent(text)]);
    let mut edits: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
    let mut added: Vec<u8> = Vec::new();
    for (name, value) in wanted {
        match option(&options, profile, name)? {
            None => {
                added.extend_from_slice(deep);
                added.extend_from_slice(format!("{name} = ").as_bytes());
                added.extend_from_slice(value);
                added.extend_from_slice(ending);
            }
            Some(o) if value_of(bytes, &lines, o).as_deref() == Some(value) => {}
            Some(o) => {
                let gap: &[u8] = if o.parted || !o.value.is_empty() {
                    b""
                } else {
                    b" "
                };
                edits.push((o.value.clone(), [gap, value].concat()));
                for &at in &o.more {
                    edits.push((lines[at].start..lines[at].end, Vec::new()));
                }
            }
        }
    }
    if !added.is_empty() {
        let header = &lines[place.header];
        if header.ending(bytes).is_empty() {
            added.splice(0..0, ending.iter().copied());
        }
        edits.push((header.end..header.end, added));
    }
    Ok(edited(bytes, edits))
}

/// `bytes` with each range of `edits`, none of which overlap, put in its new bytes' place.
fn edited(bytes: &[u8], mut edits: Vec<(Range<usize>, Vec<u8>)>) -> Vec<u8> {
    edits.sort_by_key(|(range, _)| range.start);
    let mut out = Vec::with_capacity(bytes.len());
    let mut from = 0;
    for (range, new) in edits {
        out.extend_from_slice(&bytes[from..range.start]);
        out.extend_from_slice(&new);
        from = range.end;
    }
    out.extend_from_slice(&bytes[from..]);
    out
}

/// `bytes` without `profiles`, each with the one blank line above it when [`with_profile`] could
/// have put it there: an empty line with the file's own ending and a line above it. The lowest in the
/// file goes first, so that the blank line between two of them goes too.
pub(super) fn without_profiles(bytes: &[u8], profiles: &[&str]) -> Result<Vec<u8>, Refusal> {
    check(bytes)?;
    let mut out = bytes.to_vec();
    loop {
        let lines = lines(&out);
        let mut lowest: Option<Place> = None;
        for profile in profiles {
            if let Some(place) = place(&out, &lines, profile)?
                && lowest.as_ref().is_none_or(|l| place.header > l.header)
            {
                lowest = Some(place);
            }
        }
        let Some(place) = lowest else {
            return Ok(out);
        };
        let mut first = place.header;
        let whole = |at: usize| &out[lines[at].start..lines[at].end];
        if first >= 2 {
            let above = lines[first - 2].ending(&out);
            if whole(first - 1) == blank_line(above, new_ending(&out, &lines)) {
                first -= 1;
            }
        }
        let gone = lines[first].start..lines[place.end - 1].end;
        out = edited(&out, vec![(gone, Vec::new())]);
    }
}

#[cfg(test)]
mod tests;
