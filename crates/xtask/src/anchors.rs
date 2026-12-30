//! `cargo xtask anchors`: every fragment link of the repository's tracked Markdown, checked against
//! its target's headings and explicit ids (D141 A7, #0323).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing.
//!
//! A link is checked when it carries a `#` fragment and points at the same file or at a `.md`
//! file. The fragment MUST then name an anchor of the target: a heading's slug by GitHub's rule, or
//! an explicit id. A link inside a code span or a fenced block is not a link. This module reads no
//! file and runs no program: the binary lists and reads the files, and hands their text here, so
//! every rule below is tested on planted documents.
//!
//! The rule's edge cases, each decided here and each tested in this file:
//!
//! - **The slug is made from the heading's rendered text**, as GitHub makes it. A code span keeps
//!   its content, its backticks dropping as punctuation. A link `[text](url)` keeps its text and
//!   drops its destination; an image `![alt](src)` keeps nothing. An HTML tag (`<br>`) drops whole;
//!   an autolink (`<https://...>`) keeps its text. A backslash escape keeps the escaped character.
//!   The entities `&amp;`, `&lt;`, `&gt;`, `&quot;` and numeric ones are decoded first.
//! - **An underscore outside a code span** stays when it sits between two letters or digits
//!   (`check_pending`), since it cannot be emphasis there and is a kept character; anywhere else it
//!   is taken as an emphasis delimiter and dropped. An unpaired underscore at a word's edge
//!   (`_private`) is dropped too, where GitHub would keep it; no tracked heading has one.
//! - **Letters are Unicode letters**, lowercased as Rust lowercases them, and digits Unicode
//!   digits, as GitHub keeps them.
//! - **A heading is an ATX heading**: one to six `#`, indented at most three spaces, then a space,
//!   a tab or the line's end. A closing run of `#` after a space is not part of it. A setext
//!   heading (a `===` or `---` underline) is not read: no tracked file has one. A heading inside a
//!   fence is not a heading.
//! - **A fence opens on a line that starts, after any indentation, with three or more backticks or
//!   tildes**, any indentation since list items nest them, and closes on a line of the same
//!   character at least as long. An unclosed fence runs to the end of the file. An indented code
//!   block (four spaces after a blank line) is not recognised, since list items indent their text
//!   the same way; its text is read as prose.
//! - **A code span** is a run of backticks closed by a run of the same length within its paragraph,
//!   so it MAY span lines. An unclosed run is literal text.
//! - **A link** is an inline link or a link definition. An inline link is `[text](destination)`,
//!   with an optional title (`"..."`, `'...'` or `(...)`) and an angle-bracket destination
//!   (`<...>`) read as its inside. Its line is the line its destination starts on.
//! - **A link definition** is `[label]: destination` on one line, indented at most three spaces,
//!   with an optional title, outside fences, and where no paragraph is open, since it cannot
//!   break one. A footnote (`[^1]: text`) is none. A reference (`[text][label]`) is not followed:
//!   its definition is what is checked. A definition in a block quote or a list item, or with its
//!   destination on the next line, is not read.
//! - **What is checked:** a destination with a URL scheme (`https:`, `mailto:`, a drive letter's
//!   `C:`) or starting `//` is not checked, nor one with no `#`, nor one whose fragment is empty
//!   (`#` alone is the top of the page), nor one whose path does not end `.md`. A link to a `.md`
//!   file with no fragment is not checked, as A7 asks: a missing file is reported only when a
//!   fragment link points at it.
//! - **The path** is percent-decoded and resolved from the linking file's folder, or from the
//!   repository's root when it starts with `/`, as GitHub resolves it. A target that is not a
//!   tracked `.md` file, or that climbs above the root, is broken.
//! - **The fragment** is percent-decoded and then MUST equal an anchor exactly. A fragment with a
//!   capital never matches a slug, which is lowercase, so it is broken unless an explicit id has
//!   that case. No tracked link has a capital in its fragment.
//! - **A repeated slug** gains `-1`, `-2` and on, skipping one already taken, as GitHub's slugger
//!   does.
//! - **An explicit id** is the `id` or `name` attribute of an `<a>` tag outside code, quoted with
//!   `"` or `'` or unquoted.
//!
//! Known gaps from GitHub's rendering, found in #0373's review and not tested here: no tracked file
//! has one, and every tracked heading's slug matched a CommonMark rendering of it at the review.
//!
//! - **An unpaired underscore beside punctuation or at a word's end** (`A_*_B`, `foo_bar_`) is
//!   dropped, where GitHub keeps it.
//! - **A `<`, then a letter, `/` or `!`, up to the next `>`** drops as a tag even when CommonMark
//!   keeps it as text (`<os/arch>` outside a code span). Only the entities above are decoded.
//! - **A combining mark** (U+0308) drops, where GitHub keeps it.
//! - **A heading inside a block quote or a list item** (`> ## x`, `- ## x`) is not read.
//! - **A code span is paired within a run of lines with no blank line**, so a backtick in one list
//!   item or table row MAY pair with one in the next, where CommonMark pairs only within one block.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::Path;

/// A link whose fragment names no anchor of its target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Broken {
    /// The linking file, relative to the repository's root, with forward slashes.
    pub file: String,
    /// The line the link's destination starts on, counted from 1.
    pub line: usize,
    /// The destination as written.
    pub link: String,
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.file, self.line, self.link)
    }
}

/// A link found in a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The line its destination starts on, counted from 1.
    pub line: usize,
    /// The destination as written, inside any angle brackets.
    pub destination: String,
}

/// A heading, as the document has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Heading {
    /// Its line, counted from 1.
    pub(crate) line: usize,
    /// What it says, as written, without its runs of `#`.
    pub(crate) content: String,
    /// The anchor it gets: its slug, with `-1` and on for a repeat.
    pub(crate) slug: String,
}

/// What the checker reads from one document.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scan {
    /// Every heading's slug and every explicit id.
    pub anchors: HashSet<String>,
    /// Every inline link and link definition outside code, in order.
    pub links: Vec<Link>,
    /// Every heading, in order.
    pub(crate) headings: Vec<Heading>,
}

/// A slug by GitHub's rule, from a heading's rendered text: lowercase; every character that is
/// not a letter, digit, space, hyphen or underscore dropped; each space made a hyphen.
pub fn slug(text: &str) -> String {
    text.trim()
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// GitHub's slugger: a slug already taken gains `-1`, `-2` and on, skipping any taken.
#[derive(Debug, Default)]
struct Slugger {
    seen: HashMap<String, usize>,
}

impl Slugger {
    fn next(&mut self, text: &str) -> String {
        let base = slug(text);
        let mut result = base.clone();
        while self.seen.contains_key(&result) {
            let count = self.seen.entry(base.clone()).or_insert(0);
            *count += 1;
            result = format!("{base}-{count}");
        }
        self.seen.insert(result.clone(), 0);
        result
    }
}

/// Reads one document's anchors and links.
pub fn scan(text: &str) -> Scan {
    let mut found = Scan::default();
    let mut slugger = Slugger::default();
    let mut block: Vec<(usize, &str)> = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        if let Some((mark, length)) = fence {
            if closes_fence(line, mark, length) {
                fence = None;
            }
            continue;
        }
        if let Some(open) = opens_fence(line) {
            scan_block(&block, &mut found);
            block.clear();
            fence = Some(open);
            continue;
        }
        if line.trim().is_empty() {
            scan_block(&block, &mut found);
            block.clear();
            continue;
        }
        if let Some(content) = atx_heading(line) {
            scan_block(&block, &mut found);
            block.clear();
            let slug = slugger.next(&rendered(content));
            found.anchors.insert(slug.clone());
            found.headings.push(Heading {
                line: number,
                content: content.to_string(),
                slug,
            });
            scan_block(&[(number, content)], &mut found);
            continue;
        }
        if block.is_empty()
            && let Some(destination) = definition(line)
        {
            found.links.push(Link {
                line: number,
                destination: destination.to_string(),
            });
            continue;
        }
        block.push((number, line));
    }
    scan_block(&block, &mut found);
    found
}

/// The destination of the link definition that a line is, inside any angle brackets.
fn definition(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let (label, after) = rest.strip_prefix('[')?.split_once("]:")?;
    // A `^` makes it a footnote, and a bracket inside makes it no label.
    if label.trim().is_empty() || label.starts_with('^') || label.contains(['[', ']']) {
        return None;
    }
    let after = after.trim();
    let (destination, title) = match after.strip_prefix('<') {
        Some(inside) => inside.split_once('>')?,
        None => after.split_once([' ', '\t']).unwrap_or((after, "")),
    };
    // Anything but a title after the destination makes the line plain text.
    let title = title.trim_start();
    let titled = title.is_empty()
        || [('"', '"'), ('\'', '\''), ('(', ')')]
            .iter()
            .any(|&(open, close)| {
                title.len() > 1 && title.starts_with(open) && title.ends_with(close)
            });
    (titled && !after.is_empty()).then_some(destination)
}

/// The fence a line opens: its character and its length.
pub(crate) fn opens_fence(line: &str) -> Option<(u8, usize)> {
    let text = line.trim_start_matches([' ', '\t']);
    let mark = *text.as_bytes().first()?;
    if mark != b'`' && mark != b'~' {
        return None;
    }
    let length = text.bytes().take_while(|&b| b == mark).count();
    if length < 3 {
        return None;
    }
    // A backtick fence's info string MUST NOT hold a backtick, or the line is a code span.
    if mark == b'`' && text[length..].contains('`') {
        return None;
    }
    Some((mark, length))
}

pub(crate) fn closes_fence(line: &str, mark: u8, length: usize) -> bool {
    let text = line.trim();
    text.len() >= length && text.bytes().all(|b| b == mark)
}

/// An ATX heading's content, without its opening and closing runs of `#`.
pub(crate) fn atx_heading(line: &str) -> Option<&str> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let hashes = rest.bytes().take_while(|&b| b == b'#').count();
    if hashes == 0 || hashes > 6 {
        return None;
    }
    let after = &rest[hashes..];
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let content = after.trim();
    let unclosed = content.trim_end_matches('#');
    if unclosed.is_empty() {
        Some("")
    } else if unclosed.len() < content.len() && unclosed.ends_with([' ', '\t']) {
        Some(unclosed.trim_end())
    } else {
        Some(content)
    }
}

/// Which bytes are inside a code span, backticks included. A backslash escapes the byte after it,
/// a backtick among them; an unclosed run of backticks is literal.
pub(crate) fn code_spans(bytes: &[u8]) -> Vec<bool> {
    let mut code = vec![false; bytes.len()];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'`' => {
                let start = i;
                let open = run_end(bytes, i, b'`');
                let length = open - start;
                let mut k = open;
                let mut close = None;
                while k < bytes.len() {
                    if bytes[k] == b'`' {
                        let end = run_end(bytes, k, b'`');
                        if end - k == length {
                            close = Some(end);
                            break;
                        }
                        k = end;
                    } else {
                        k += 1;
                    }
                }
                match close {
                    Some(end) => {
                        code[start..end].iter_mut().for_each(|c| *c = true);
                        i = end;
                    }
                    None => i = open,
                }
            }
            _ => i += 1,
        }
    }
    code
}

fn run_end(bytes: &[u8], from: usize, mark: u8) -> usize {
    from + bytes[from..].iter().take_while(|&&b| b == mark).count()
}

/// An inline link's destination after `](`: the destination's bytes, where it starts, and the
/// index after the closing `)`. `None` when the text there is not a destination.
fn destination(bytes: &[u8], from: usize) -> Option<(usize, usize, usize)> {
    let mut i = skip_space(bytes, from);
    let (start, end);
    if bytes.get(i) == Some(&b'<') {
        start = i + 1;
        let mut k = start;
        while k < bytes.len() && bytes[k] != b'>' {
            if bytes[k] == b'\n' || bytes[k] == b'<' {
                return None;
            }
            if bytes[k] == b'\\' {
                k += 1;
            }
            k += 1;
        }
        if k >= bytes.len() {
            return None;
        }
        end = k;
        i = k + 1;
    } else {
        start = i;
        let mut depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 1,
                b'(' => depth += 1,
                b')' if depth == 0 => break,
                b')' => depth -= 1,
                b if b.is_ascii_whitespace() || b.is_ascii_control() => break,
                _ => {}
            }
            i += 1;
        }
        end = i.min(bytes.len());
        i = end;
    }
    let after = skip_space(bytes, i);
    let close = match bytes.get(after) {
        Some(b')') => after,
        Some(&quote @ (b'"' | b'\'' | b'(')) if after > i => {
            let closer = if quote == b'(' { b')' } else { quote };
            let mut k = after + 1;
            while k < bytes.len() && bytes[k] != closer {
                if bytes[k] == b'\\' {
                    k += 1;
                }
                k += 1;
            }
            let k = skip_space(bytes, k + 1);
            if bytes.get(k) != Some(&b')') {
                return None;
            }
            k
        }
        _ => return None,
    };
    Some((start, end, close + 1))
}

/// Spaces and tabs, and at most one line end.
fn skip_space(bytes: &[u8], mut i: usize) -> usize {
    let mut line_ends = 0;
    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' => {}
            b'\n' if line_ends == 0 => line_ends += 1,
            _ => break,
        }
        i += 1;
    }
    i
}

/// Reads the links and explicit ids of one paragraph or heading, given as numbered lines.
fn scan_block(lines: &[(usize, &str)], found: &mut Scan) {
    if lines.is_empty() {
        return;
    }
    let mut text = String::new();
    let mut starts = Vec::with_capacity(lines.len());
    for (number, line) in lines {
        starts.push((text.len(), *number));
        text.push_str(line);
        text.push('\n');
    }
    let line_of = |offset: usize| {
        let at = starts.partition_point(|&(start, _)| start <= offset);
        starts[at.saturating_sub(1)].1
    };
    let bytes = text.as_bytes();
    let code = code_spans(bytes);
    let mut opens: Vec<usize> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if code[i] {
            i += 1;
            continue;
        }
        match bytes[i] {
            b'\\' => {
                i += 2;
                continue;
            }
            b'[' => opens.push(i),
            b']' => {
                if opens.pop().is_some()
                    && bytes.get(i + 1) == Some(&b'(')
                    && let Some((start, end, after)) = destination(bytes, i + 2)
                {
                    found.links.push(Link {
                        line: line_of(start),
                        destination: text[start..end].to_string(),
                    });
                    i = after;
                    continue;
                }
            }
            b'<' => {
                if let Some(id) = explicit_id(&text[i..]) {
                    found.anchors.insert(id);
                }
            }
            _ => {}
        }
        i += 1;
    }
}

/// The `id` or `name` of an `<a>` tag at the start of `text`.
fn explicit_id(text: &str) -> Option<String> {
    let rest = text.strip_prefix("<a")?;
    if !rest.starts_with([' ', '\t', '\n']) {
        return None;
    }
    let tag = &rest[..rest.find('>')?];
    let mut previous = ' ';
    for (i, c) in tag.char_indices() {
        let after_space = previous.is_ascii_whitespace();
        previous = c;
        if !after_space {
            continue;
        }
        let rest = &tag[i..];
        let Some(name) = ["id=", "name="].into_iter().find(|n| {
            rest.get(..n.len())
                .is_some_and(|r| r.eq_ignore_ascii_case(n))
        }) else {
            continue;
        };
        let value = &rest[name.len()..];
        return match value.chars().next() {
            Some(quote @ ('"' | '\'')) => {
                let inner = &value[1..];
                Some(inner[..inner.find(quote)?].to_string())
            }
            Some(_) => value
                .split(|c: char| c.is_ascii_whitespace() || c == '/')
                .next()
                .map(str::to_string),
            None => None,
        };
    }
    None
}

/// A heading's rendered text, the text GitHub's slug is made from.
fn rendered(content: &str) -> String {
    let content = decode_entities(content);
    let bytes = content.as_bytes();
    let code = code_spans(bytes);
    let mut out = String::new();
    // Each open bracket: whether it opens an image, and how long the output was before it.
    let mut opens: Vec<(bool, usize)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let c = content[i..].chars().next().unwrap_or_default();
        if code[i] {
            out.push(c);
            i += c.len_utf8();
            continue;
        }
        match c {
            '\\' => {
                if let Some(next) = bytes.get(i + 1).filter(|b| b.is_ascii_punctuation()) {
                    out.push(*next as char);
                    i += 2;
                } else {
                    out.push('\\');
                    i += 1;
                }
                continue;
            }
            '!' if bytes.get(i + 1) == Some(&b'[') => {
                opens.push((true, out.len()));
                i += 2;
                continue;
            }
            '[' => opens.push((false, out.len())),
            ']' if bytes.get(i + 1) == Some(&b'(') && !opens.is_empty() => {
                if let Some((_, _, after)) = destination(bytes, i + 2) {
                    if let Some((true, length)) = opens.pop() {
                        out.truncate(length);
                    }
                    i = after;
                    continue;
                }
            }
            '<' => {
                if let Some(end) = content[i..].find('>') {
                    let inside = &content[i + 1..i + end];
                    let tag = inside
                        .chars()
                        .next()
                        .is_some_and(|f| f.is_ascii_alphabetic() || f == '/' || f == '!');
                    if tag && !inside.contains('<') {
                        // An autolink keeps its text; an HTML tag drops whole.
                        if inside.contains(':') && !inside.contains(char::is_whitespace) {
                            out.push_str(inside);
                        }
                        i += end + 1;
                        continue;
                    }
                }
            }
            '_' => {
                let before = content[..i].chars().next_back();
                let after = content[i + 1..].chars().next();
                if before.is_some_and(char::is_alphanumeric)
                    && after.is_some_and(char::is_alphanumeric)
                {
                    out.push('_');
                }
                i += 1;
                continue;
            }
            _ => {}
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// The entities a heading MAY hold: `&amp;`, `&lt;`, `&gt;`, `&quot;` and numeric ones.
fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let decoded = rest.find(';').filter(|&end| end <= 10).and_then(|end| {
            let name = &rest[1..end];
            let c = match name {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                _ => {
                    let number = name.strip_prefix('#')?;
                    let value = match number.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => number.parse().ok()?,
                    };
                    char::from_u32(value)
                }
            }?;
            Some((c, end + 1))
        });
        match decoded {
            Some((c, length)) => {
                out.push(c);
                rest = &rest[length..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// `%XX` sequences decoded; `None` when the result is not UTF-8 or a sequence is malformed.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// A destination's backslash escapes removed.
fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && let Some(&next) = chars.peek().filter(|n| n.is_ascii_punctuation())
        {
            out.push(next);
            chars.next();
            continue;
        }
        out.push(c);
    }
    out
}

/// What a link asks to be checked against.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    /// Not a fragment link to a `.md` file or to the same file.
    Unchecked,
    /// The file, relative to the root, or `None` when it is not inside the repository, and the
    /// fragment, decoded.
    Check(Option<String>, String),
}

fn has_scheme(text: &str) -> bool {
    let Some(colon) = text.find(':') else {
        return false;
    };
    let scheme = &text[..colon];
    scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-'))
}

fn target(file: &str, destination: &str) -> Target {
    let destination = unescape(destination);
    if has_scheme(&destination) || destination.starts_with("//") {
        return Target::Unchecked;
    }
    let Some((path, fragment)) = destination.split_once('#') else {
        return Target::Unchecked;
    };
    if fragment.is_empty() {
        return Target::Unchecked;
    }
    let fragment = percent_decode(fragment).unwrap_or_else(|| fragment.to_string());
    if path.is_empty() {
        return Target::Check(Some(file.to_string()), fragment);
    }
    let path = percent_decode(path).unwrap_or_else(|| path.to_string());
    if !path.ends_with(".md") {
        return Target::Unchecked;
    }
    let mut parts: Vec<&str> = Vec::new();
    if !path.starts_with('/') {
        parts.extend(file.split('/'));
        parts.pop();
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Target::Check(None, fragment);
                }
            }
            other => parts.push(other),
        }
    }
    Target::Check(Some(parts.join("/")), fragment)
}

/// Every broken fragment link of `files`, which maps each tracked `.md` file, relative to the
/// root with forward slashes, to its text. In the files' order, then the links' order.
pub fn check(files: &BTreeMap<String, String>) -> Vec<Broken> {
    let scans: BTreeMap<&str, Scan> = files
        .iter()
        .map(|(name, text)| (name.as_str(), scan(text)))
        .collect();
    let mut broken = Vec::new();
    for (file, found) in &scans {
        for link in &found.links {
            let Target::Check(path, fragment) = target(file, &link.destination) else {
                continue;
            };
            let good = path
                .as_deref()
                .and_then(|p| scans.get(p))
                .is_some_and(|t| t.anchors.contains(&fragment));
            if !good {
                broken.push(Broken {
                    file: (*file).to_string(),
                    line: link.line,
                    link: link.destination.clone(),
                });
            }
        }
    }
    broken
}

/// A tracked file that could not be read as UTF-8 text, named relative to the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable(pub String);

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} could not be read.", self.0)
    }
}

impl std::error::Error for Unreadable {}

/// Reads each named file under `root` as UTF-8 text. The first that cannot be read is the error,
/// named as it was given, never with the root.
pub fn read_documents(
    root: &Path,
    names: &[String],
) -> Result<BTreeMap<String, String>, Unreadable> {
    let mut files = BTreeMap::new();
    for name in names {
        let text = std::fs::read(root.join(name))
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .ok_or_else(|| Unreadable(name.clone()))?;
        files.insert(name.clone(), text);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn docs(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(n, t)| (n.to_string(), t.to_string()))
            .collect()
    }

    fn broken(pairs: &[(&str, &str)]) -> Vec<String> {
        check(&docs(pairs))
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn anchors(text: &str) -> Vec<String> {
        let mut found: Vec<String> = scan(text).anchors.into_iter().collect();
        found.sort();
        found
    }

    // A7's five.

    #[test]
    fn a_broken_fragment_is_found_with_its_file_and_line() {
        let found = broken(&[
            (
                "docs/a.md",
                "# Title\n\nSee [b](b.md#gone) and\n[here](#nowhere).\n",
            ),
            ("docs/b.md", "## There\n"),
        ]);
        assert_eq!(found, ["docs/a.md:3: b.md#gone", "docs/a.md:4: #nowhere"]);
    }

    #[test]
    fn a_good_fragment_is_not_reported() {
        let found = broken(&[
            (
                "docs/a.md",
                "# Title\n\nSee [b](b.md#there) and [me](#title).\n",
            ),
            ("docs/b.md", "## There\n"),
        ]);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_repeated_heading_gains_1_then_2() {
        assert_eq!(
            anchors("## Notes\n\n## Notes\n\n## Notes\n"),
            ["notes", "notes-1", "notes-2"]
        );
        let found = broken(&[(
            "a.md",
            "## Notes\n## Notes\n## Notes\n[1](#notes-1) [2](#notes-2) [3](#notes-3)\n",
        )]);
        assert_eq!(found, ["a.md:4: #notes-3"]);
    }

    #[test]
    fn a_repeat_skips_a_slug_already_taken() {
        // GitHub's slugger: "a-1" is taken by a heading, so the second "A" becomes "a-2".
        assert_eq!(anchors("# A-1\n# A\n# A\n"), ["a", "a-1", "a-2"]);
    }

    #[test]
    fn an_explicit_id_is_an_anchor() {
        let text = "<a id=\"starting-it\"></a>\n\nText <a name='old-name'></a> and <a id=bare>.\n";
        assert_eq!(anchors(text), ["bare", "old-name", "starting-it"]);
        let found = broken(&[(
            "a.md",
            &format!("{text}\n[s](#starting-it) [o](#old-name)\n"),
        )]);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_link_in_a_fence_is_ignored() {
        let text = "# T\n\n```\n[x](#gone)\n```\n\n  ~~~~text\n  [y](#gone)\n  ~~~\n  ~~~~\n";
        assert!(scan(text).links.is_empty());
        assert!(broken(&[("a.md", text)]).is_empty());
    }

    #[test]
    fn a_link_in_a_code_span_is_ignored() {
        let text = "One `[x](#gone)` and ``a ` [y](#gone)`` and `split\n[z](#gone)` here.\n";
        assert!(scan(text).links.is_empty(), "{:?}", scan(text).links);
    }

    #[test]
    fn an_unclosed_backtick_is_literal_text() {
        let found = scan("A ` stray [x](#gone).\n");
        assert_eq!(found.links.len(), 1);
    }

    #[test]
    fn an_id_in_a_code_span_or_fence_is_not_an_anchor() {
        assert!(anchors("Write `<a id=\"x\">` here.\n\n```\n<a id=\"y\"></a>\n```\n").is_empty());
    }

    // The slug's edge cases.

    #[test]
    fn the_slug_follows_githubs_rule() {
        // decisions.md's D112 heading: "10.10.10.0/24" keeps its nine digits, 101010024. The
        // index's link had eleven, 10101000024, and was broken (#0323).
        assert_eq!(
            slug(
                "D112. In us-east-2, every host goes in the region's one VPC, in its public subnet 10.10.10.0/24"
            ),
            "d112-in-us-east-2-every-host-goes-in-the-regions-one-vpc-in-its-public-subnet-101010024"
        );
        assert_eq!(slug("  Two  spaces  "), "two--spaces");
        assert_eq!(slug("Café Ünïcode"), "café-ünïcode");
        assert_eq!(slug("check_pending (v1)"), "check_pending-v1");
    }

    #[test]
    fn a_headings_code_span_keeps_its_text() {
        assert_eq!(
            anchors("### The run of `<lease W2>` (`provision.log`)\n"),
            ["the-run-of-lease-w2-provisionlog"]
        );
        assert_eq!(anchors("## `a_b` and `*c*`\n"), ["a_b-and-c"]);
    }

    #[test]
    fn a_headings_link_keeps_its_text_and_drops_its_url() {
        assert_eq!(
            anchors("## See [the docs](other.md#x \"title\") now\n"),
            ["see-the-docs-now"]
        );
        assert_eq!(
            anchors("## Logo ![alt text](logo.png) here\n"),
            ["logo--here"]
        );
    }

    #[test]
    fn emphasis_drops_and_an_inner_underscore_stays() {
        assert_eq!(
            anchors("## **Bold** and _em_ and check_pending\n"),
            ["bold-and-em-and-check_pending"]
        );
    }

    #[test]
    fn escapes_entities_and_tags_render_first() {
        assert_eq!(
            anchors("### D21. State lives in %USERPROFILE%\\.agentspace\n"),
            ["d21-state-lives-in-userprofileagentspace"]
        );
        assert_eq!(anchors("## A &amp; B<br> &#65;\n"), ["a--b-a"]);
        assert_eq!(anchors("## See <https://x.io/a>\n"), ["see-httpsxioa"]);
    }

    #[test]
    fn a_closing_run_of_hashes_is_not_part_of_the_heading() {
        assert_eq!(
            anchors("## Title ##\n### C# ###\n#### Tag\\#\n"),
            ["c", "tag", "title"]
        );
    }

    #[test]
    fn only_an_atx_heading_is_a_heading() {
        // A setext underline, four spaces of indent, seven hashes and no space are not headings.
        let text = "Setext\n======\n\n    # Indented\n\n####### Seven\n\n#Tight\n\n   ### Three\n";
        assert_eq!(anchors(text), ["three"]);
    }

    #[test]
    fn a_heading_in_a_fence_is_not_a_heading() {
        assert_eq!(anchors("```bat\n# not a heading\n```\n# Real\n"), ["real"]);
    }

    // The links' edge cases.

    #[test]
    fn a_title_and_angle_brackets_are_read() {
        let found = scan("[a](b.md#c \"T\") [d](<e f.md#g>) [h](#i 'T') [j](#k (T))\n").links;
        let dests: Vec<&str> = found.iter().map(|l| l.destination.as_str()).collect();
        assert_eq!(dests, ["b.md#c", "e f.md#g", "#i", "#k"]);
    }

    #[test]
    fn a_link_names_the_line_its_destination_starts_on() {
        let found = scan("Text [a link\nwhose text wraps](#x) and [b](\n#y).\n").links;
        let lines: Vec<usize> = found.iter().map(|l| l.line).collect();
        assert_eq!(lines, [2, 3]);
    }

    #[test]
    fn urls_other_files_and_bare_files_are_not_checked() {
        let text = "[a](https://x.io/a.md#gone) [b](mailto:x@y.md#z) [c](C:/x.md#y) \
                    [d](//h/a.md#q) [e](script.ps1#L10) [f](missing.md) [g](#) [h](a.md)\n";
        assert!(broken(&[("a.md", text)]).is_empty());
    }

    #[test]
    fn a_missing_target_with_a_fragment_is_broken() {
        let found = broken(&[("docs/a.md", "[a](gone.md#x) [b](../../up.md#x)\n")]);
        assert_eq!(
            found,
            ["docs/a.md:1: gone.md#x", "docs/a.md:1: ../../up.md#x"]
        );
    }

    #[test]
    fn paths_resolve_from_the_linking_files_folder() {
        let files = [
            (
                "README.md",
                "# Top\n[o](docs/runs/one.md#one) [x](./AGENTS.md#agents)\n",
            ),
            (
                "AGENTS.md",
                "# Agents\n[r](README.md#top) [o](/docs/runs/one.md#one)\n",
            ),
            (
                "docs/runs/one.md",
                "# One\n[r](../../README.md#top) [s](./../runs/one.md#one)\n",
            ),
        ];
        let found = broken(&files);
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn a_fragment_and_a_path_are_percent_decoded() {
        let files = [
            (
                "a.md",
                "# Café\n[x](#caf%C3%A9) [y](my%20file.md#two%2Dthree)\n",
            ),
            ("my file.md", "# Two-three\n"),
        ];
        assert!(broken(&files).is_empty());
    }

    #[test]
    fn a_fragment_with_a_capital_is_broken_unless_an_id_has_it() {
        let found = broken(&[(
            "a.md",
            "# Title\n<a id=\"Mixed\"></a>\n\n[x](#Title) [y](#Mixed)\n",
        )]);
        assert_eq!(found, ["a.md:4: #Title"]);
    }

    #[test]
    fn a_link_definition_is_checked() {
        let text = "# T\n[a]: #gone\n\n[b]: b.md#there \"Title\"\n   [c]: <#gone two> (T)\n\
                    See [a] and [c][].\n";
        let found = broken(&[("a.md", text), ("b.md", "## There\n")]);
        assert_eq!(found, ["a.md:2: #gone", "a.md:5: #gone two"]);
    }

    #[test]
    fn what_only_looks_like_a_definition_is_not_one() {
        // A footnote, four spaces of indent, a line inside a paragraph or a fence, words after
        // the destination, and no destination.
        let text = "[^1]: #a\n\n    [b]: #b\n\nText\n[c]: #c\n\n```\n[d]: #d\n```\n\n\
                    [e]: #123 needs work\n\n[f]:\n";
        assert!(scan(text).links.is_empty(), "{:?}", scan(text).links);
    }

    #[test]
    fn an_escaped_bracket_is_not_a_link() {
        assert!(scan("\\[x](#gone) and [y\\](#gone)\n").links.is_empty());
    }

    #[test]
    fn a_link_in_a_heading_and_a_table_is_checked() {
        let found = broken(&[(
            "a.md",
            "# T\n## See [x](#gone)\n\n| a | [b](#t) [c](#gone2) |\n",
        )]);
        assert_eq!(found, ["a.md:2: #gone", "a.md:4: #gone2"]);
    }

    #[test]
    fn crlf_line_ends_read_as_lf() {
        let found = broken(&[("a.md", "# T\r\n\r\n[x](#t)\r\n[y](#u)\r\n")]);
        assert_eq!(found, ["a.md:4: #u"]);
    }

    #[test]
    fn an_unreadable_file_is_named_relative_to_the_root() {
        let root =
            std::env::temp_dir().join(format!("agentspace-xtask-anchors-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("good.md"), "# G\n").unwrap();
        std::fs::write(root.join("bad.md"), [0xff, 0xfe]).unwrap();
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let read = read_documents(&root, &names(&["good.md", "bad.md"]));
        let missing = read_documents(&root, &names(&["docs/gone.md"]));
        let good = read_documents(&root, &names(&["good.md"]));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(read, Err(Unreadable("bad.md".into())));
        assert_eq!(
            missing.unwrap_err().to_string(),
            "docs/gone.md could not be read."
        );
        assert_eq!(good.unwrap().len(), 1);
    }
}
