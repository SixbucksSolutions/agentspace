//! The masking of a line that came from a host or from ssh, before a person sees it
//! (docs/operator.md, desktop, "What it shows of another program's output"; #0552, A4).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! **It masks too much rather than too little**: any word that holds a run of eight or more
//! hexadecimal digits is taken for an ID. Nothing here is a parser of any program's output.

use std::path::Path;

/// The longest line shown, in characters.
pub(crate) const SHOWN: usize = 200;

const ID: &str = "<id>";
const ADDRESS: &str = "<address>";
const ALIAS: &str = "<alias>";
const HOME: &str = "<home>";
const URL: &str = "<url>";
const NAME: &str = "<name>";

/// How a line of ssh's starts that tells how it works, and not what went wrong. The tunnel's ssh says
/// them, and those it says last would hide the reason of a failure. The last four have no level
/// before them, since ssh gives its VERBOSE lines none.
const SSHS_OWN: [&str; 7] = [
    "debug1: ",
    "debug2: ",
    "debug3: ",
    "Transferred: sent ",
    "Bytes per second: sent ",
    "Authenticated to ",
    "Authenticated using ",
];

/// The last line of `bytes` that holds more than whitespace, masked, or `None` when there is none. One
/// of [`SSHS_OWN`] is as if it were not there.
pub(crate) fn last_line(bytes: &[u8], alias: &str, home: &Path) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let line = text
        .split(['\n', '\r'])
        .map(str::trim)
        .rfind(|line| !line.is_empty() && !SSHS_OWN.iter().any(|own| line.starts_with(own)))?;
    Some(mask(line, alias, home))
}

/// `line` with each control character written `?`, everything A4 names replaced by a word in angle
/// brackets, and then cut at [`SHOWN`] characters.
pub(crate) fn mask(line: &str, alias: &str, home: &Path) -> String {
    let chars: Vec<char> = line
        .chars()
        .map(|c| if is_hidden(c) { '?' } else { c })
        .collect();
    let alias: Vec<char> = alias.chars().collect();
    let home: Vec<char> = home.to_string_lossy().chars().collect();
    let mut out = String::new();
    // Every step writes a character or more, so a line of any length takes at most `SHOWN` steps.
    let mut written = 0;
    let mut at = 0;
    while at < chars.len() && written < SHOWN {
        match found(&chars[at..], &chars[..at], &alias, &home) {
            Some((length, word)) => {
                out.push_str(word);
                written += word.chars().count();
                at += length;
            }
            None => {
                out.push(chars[at]);
                written += 1;
                at += 1;
            }
        }
    }
    out.chars().take(SHOWN).collect()
}

/// A character that a terminal acts on or does not show: a control character, a mark that turns the
/// direction of text, or one of no width.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
}

/// What stands at the start of `rest`, if it is to be masked: how many characters it takes, and the
/// word that replaces it. `front` is all that stands in front of it.
fn found(
    rest: &[char],
    front: &[char],
    alias: &[char],
    home: &[char],
) -> Option<(usize, &'static str)> {
    let before = front.last().copied();
    if starts_with(rest, alias, same_letter) {
        return Some((alias.len(), ALIAS));
    }
    // A home as short as `/` or `C:\` names nobody, and stands in every path.
    if home.len() > 3
        && let Some(length) = path_length(rest, home)
    {
        // A longer name that starts as this home's does is another's.
        let more = run(&rest[length..], |c| {
            c.is_alphanumeric() || matches!(c, '.' | '_' | '-')
        });
        return Some((length + more, HOME));
    }
    if let Some(length) = users_folder(rest, &FOLDERS) {
        return Some((length, HOME));
    }
    // Not from the middle of a longer number, such as `1.2.3.4.5`.
    let is_in_number = match front {
        [.., digit, '.'] => digit.is_ascii_digit(),
        [.., last] => last.is_ascii_digit(),
        [] => false,
    };
    if !is_in_number && let Some(length) = ipv4(rest) {
        return Some((length, ADDRESS));
    }
    if !before.is_some_and(|c| c.is_ascii_hexdigit() || c == ':')
        && let Some(length) = ipv6(rest)
    {
        return Some((length, ADDRESS));
    }
    if before.is_some_and(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    // From here on, only what starts a word.
    if let Some(length) = users_folder(rest, &FOLDERS.map(|folder| &folder[1..])) {
        return Some((length, HOME));
    }
    let until_space = run(rest, |c| {
        !c.is_whitespace() && !matches!(c, '"' | '\'' | '<' | '>')
    });
    let whole = text(&rest[..until_space]);
    let scheme = run(rest, |c| {
        c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-')
    });
    if scheme > 0 && starts_with(&rest[scheme..], &[':', '/', '/'], same_letter) {
        return Some((until_space, URL));
    }
    if whole.contains("tailscale.com/") || whole.starts_with("www.") {
        return Some((until_space, URL));
    }
    if whole.starts_with("arn:") {
        return Some((until_space, ID));
    }
    let local = run(rest, |c| {
        c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '%' | '+' | '-')
    });
    if local > 0 && rest.get(local) == Some(&'@') {
        let domain = run(&rest[local + 1..], |c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-')
        });
        if domain > 0 {
            return Some((local + 1 + domain, "<email>"));
        }
    }
    let name = run(rest, |c| {
        c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-')
    });
    let named = text(&rest[..name]);
    if named.starts_with("agentspace-host.")
        || named.starts_with("agentspace-project.")
        || named.contains(".project.agentspace")
        || named.contains(".ts.net")
    {
        return Some((name, ALIAS));
    }
    // A path's own parts, such as `\.ssh\config`, name nobody.
    if !before.is_some_and(|c| is_separator(c) || matches!(c, '.' | '_' | '-' | '$'))
        && let Some(length) = account(rest)
    {
        return Some((length, NAME));
    }
    let word = run(rest, |c| {
        c.is_ascii_alphanumeric() || matches!(c, '_' | '-')
    });
    let worded = text(&rest[..word]);
    if ["tskey-", "akia", "asia", "ec2amaz-"]
        .iter()
        .any(|start| worded.len() > start.len() + 6 && worded.starts_with(start))
    {
        return Some((word, ID));
    }
    let parts: Vec<&str> = worded.split(['_', '-']).collect();
    // `ip-10-0-0-1`, the name EC2 gives an instance by its address.
    let is_number = |p: &&str| (1..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit());
    if parts.windows(4).any(|four| four.iter().all(is_number)) {
        return Some((word, ADDRESS));
    }
    // An account is twelve digits, an AWS ID eight or seventeen hexadecimal ones after its prefix, a
    // UUID five groups of them, and a lease's alias ends in its ID's first eight.
    parts
        .iter()
        .any(|p| p.len() >= 8 && p.bytes().all(|b| b.is_ascii_hexdigit()))
        .then_some((word, ID))
}

/// How many characters at the start of `rest` pass `is_in`.
fn run(rest: &[char], is_in: impl Fn(char) -> bool) -> usize {
    rest.iter().take_while(|&&c| is_in(c)).count()
}

/// `chars` as text, in lowercase.
fn text(chars: &[char]) -> String {
    chars.iter().map(char::to_ascii_lowercase).collect()
}

fn same_letter(a: char, b: char) -> bool {
    a.eq_ignore_ascii_case(&b)
}

fn is_separator(c: char) -> bool {
    matches!(c, '/' | '\\')
}

/// How many characters of `rest` the path `what` takes at its start, if it stands there. `/` and `\`
/// are one, and so is a run of them: Windows OpenSSH prints a path's `\` twice.
fn path_length(rest: &[char], what: &[char]) -> Option<usize> {
    let mut at = 0;
    for &c in what {
        if is_separator(c) {
            let separators = run(&rest[at..], is_separator);
            if separators == 0 {
                return None;
            }
            at += separators;
        } else if rest.get(at).is_some_and(|&r| same_letter(r, c)) {
            at += 1;
        } else {
            return None;
        }
    }
    (at > 0).then_some(at)
}

/// `<domain>\<user>`, a Windows account, with one `\` or a run of them, and no path after it. The
/// user's name goes on over a space that a capital follows, as in `Made Up`.
fn account(rest: &[char]) -> Option<usize> {
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '.' | '_' | '-' | '$');
    let domain = run(rest, is_name);
    let bars = run(&rest[domain..], |c| c == '\\');
    let user = run(&rest[domain + bars..], is_name);
    let mut length = domain + bars + user;
    while let [' ', next, ..] = &rest[length..]
        && next.is_uppercase()
    {
        length += 1 + run(&rest[length + 1..], is_name);
    }
    let goes_on = rest.get(length).copied().is_some_and(is_separator);
    (domain > 0 && bars > 0 && user > 0 && !goes_on).then_some(length)
}

/// Whether `rest` starts with `what`, which is not empty.
fn starts_with(rest: &[char], what: &[char], same: fn(char, char) -> bool) -> bool {
    !what.is_empty() && rest.len() >= what.len() && rest.iter().zip(what).all(|(&a, &b)| same(a, b))
}

/// The folders that hold a home folder for each user.
const FOLDERS: [&str; 4] = [
    "/users/",
    "/home/",
    "/documents and settings/",
    "/profiles/",
];

/// `\Users\<name>`, `/home/<name>` and their like: a home folder of the host's or the laptop's,
/// whoever's it is. The name goes to the next `\` or `/`, since it MAY hold a space or a `'`, or to
/// the end.
fn users_folder(rest: &[char], folders: &[&str]) -> Option<usize> {
    let length = folders
        .iter()
        .find_map(|f| path_length(rest, &f.chars().collect::<Vec<_>>()))?;
    let name = run(&rest[length..], |c| !matches!(c, '/' | '\\' | '"' | ':'));
    (name > 0).then_some(length + name)
}

/// Four numbers of one to three digits, joined by dots, with no digit after them.
fn ipv4(rest: &[char]) -> Option<usize> {
    let mut at = 0;
    for part in 0..4 {
        if part > 0 {
            if rest.get(at) != Some(&'.') {
                return None;
            }
            at += 1;
        }
        let digits = run(&rest[at..], |c| c.is_ascii_digit());
        if !(1..=3).contains(&digits) {
            return None;
        }
        at += digits;
    }
    Some(at)
}

/// A run of hexadecimal digits and colons that is an IPv6 address, or near enough to one: `::` in
/// it or four colons or more, which no time of day has, and a digit.
fn ipv6(rest: &[char]) -> Option<usize> {
    let length = run(rest, |c| c.is_ascii_hexdigit() || c == ':');
    let part = text(&rest[..length]);
    let is_one = (part.contains("::") || part.matches(':').count() >= 4)
        && part.bytes().any(|b| b.is_ascii_digit());
    is_one.then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEASE: &str = "agentspace-xpired-0a1b2c3d";

    fn masked(line: &str) -> String {
        mask(line, LEASE, Path::new("C:\\Users\\Some One"))
    }

    /// Every made-up value here is masked, and the words around it stay.
    #[test]
    fn everything_a4_names_is_masked() {
        for (case, line, want) in [
            (
                "An instance",
                "id i-0123456789abcdef0 is up",
                "id <id> is up",
            ),
            ("An old instance", "i-0a1b2c3d", "<id>"),
            (
                "A home as Windows OpenSSH prints one",
                "Bad owner or permissions on C:\\\\Users\\\\Made Up/.ssh/config",
                "Bad owner or permissions on C:<home>/.ssh/config",
            ),
            (
                "A home in a path of `\\` alone",
                "on C:\\Users\\Made Up\\.ssh\\config now",
                "on C:<home>\\.ssh\\config now",
            ),
            (
                "This laptop's home, its separators doubled",
                "Load key \"C:\\\\Users\\\\Some One/.ssh/key\"",
                "Load key \"<home>/.ssh/key\"",
            ),
            (
                "A Windows account",
                "for user: DESK-PC\\\\made.up (x)",
                "for user: <name> (x)",
            ),
            ("An account at the end", "by DESK\\made", "by <name>"),
            (
                "An account with a space in its name",
                "for user: DESK-PC\\\\Made Up (x)",
                "for user: <name> (x)",
            ),
            (
                "An account in a sentence",
                "DESK\\made was refused",
                "<name> was refused",
            ),
            (
                "A path that is no account",
                "bin\\win\\ssh.exe",
                "bin\\win\\ssh.exe",
            ),
            (
                "A name with an apostrophe",
                "C:\\Users\\O'Made\\.ssh",
                "C:<home>\\.ssh",
            ),
            (
                "A home whose name starts as this laptop's",
                "in C:\\Users\\Some Oneness\\x",
                "in <home>\\x",
            ),
            (
                "An old home",
                "C:\\Documents and Settings\\made\\x",
                "C:<home>\\x",
            ),
            (
                "A home with no start",
                "in Users\\made\\.ssh",
                "in <home>\\.ssh",
            ),
            (
                "A roaming home",
                "D:\\\\Profiles\\\\made\\\\x",
                "D:<home>\\\\x",
            ),
            (
                "An address after dots",
                "connecting...100.64.1.2",
                "connecting...<address>",
            ),
            (
                "A name on Tailscale",
                "to desk-pc.tail1a2b3.ts.net now",
                "to <alias> now",
            ),
            ("A volume", "vol-0123456789abcdef0.", "<id>."),
            ("A VPC", "(vpc-0a1b2c3d)", "(<id>)"),
            ("A subnet", "subnet-0123456789abcdef0", "<id>"),
            ("An account", "for 123456789012, no", "for <id>, no"),
            (
                "An ARN",
                "arn:aws:iam::123456789012:role/x denied",
                "<id> denied",
            ),
            (
                "A UUID",
                "x 01234567-89ab-4cde-8f01-23456789abcd y",
                "x <id> y",
            ),
            (
                "The lease's alias",
                "to AGENTSPACE-xpired-0a1b2c3d:",
                "to <alias>:",
            ),
            ("Another lease's alias", "agentspace-other-ffffffff", "<id>"),
            (
                "A stable name",
                "host-001.xpired.project.agentspace port 65535",
                "<alias> port 65535",
            ),
            (
                "A host's alias",
                "agentspace-host.xpired.windows-amd64 no",
                "<alias> no",
            ),
            ("An IPv4 address", "to 100.64.1.2:8443", "to <address>:8443"),
            ("One after a letter", "v10.20.30.40", "v<address>"),
            ("An EC2 host's name", "ip-10-0-12-1.ec2", "<address>.ec2"),
            (
                "An IPv6 address",
                "at fd7a:115c:a1e0::1 now",
                "at <address> now",
            ),
            (
                "An e-mail address",
                "as some.one+x@example.com,",
                "as <email>,",
            ),
            ("A login", "agent@somewhere: denied", "<email>: denied"),
            (
                "The home",
                "read c:/users/some one/.ssh/config",
                "read <home>/.ssh/config",
            ),
            (
                "Another home",
                "C:\\Users\\agent\\x and /home/ubuntu/y",
                "C:<home>\\x and <home>/y",
            ),
            (
                "A link",
                "go to https://login.tailscale.com/a/0a1b now",
                "go to <url> now",
            ),
            ("One with no scheme", "login.tailscale.com/a/xyz", "<url>"),
            ("A file link", "'FILE://server/x'", "'<url>'"),
            ("A Tailscale key", "tskey-auth-kABCDEF-xyz", "<id>"),
            ("An access key", "AKIAABCDEFGHIJKLMNOP", "<id>"),
        ] {
            assert!(masked(line) == want, "{case} is masked");
        }
    }

    #[test]
    fn plain_words_paths_and_times_stay() {
        for line in [
            "Tailscale is not installed.",
            "C:/ProgramData/agentspace/agentspace-tailscale.ps1 is missing",
            "kex_exchange_identification: Connection closed by remote host",
            "Connection timed out at 12:34:56, port 8443, exit 1",
            "[Console]::Error said no",
            "1.2.3",
        ] {
            assert_eq!(masked(line), line);
        }
    }

    #[test]
    fn a_control_character_is_a_question_mark_and_a_line_is_cut_at_200() {
        assert_eq!(masked("a\u{1b}[31mb\tc\u{202e}d"), "a?[31mb?c?d");
        assert_eq!(masked(&"é ".repeat(300)).chars().count(), SHOWN);
        // A mask is made before the cut, so no half of an ID is shown.
        let line = format!("{} i-0123456789abcdef0", "x".repeat(SHOWN - 8));
        assert!(masked(&line).ends_with(" <id>"));
        assert_eq!(masked(&"z".repeat(5000)), "z".repeat(SHOWN));
        // Masks that shorten a line bring no half of an ID into it.
        let line = format!("{} i-0123456789abcdef0", "/home/a/".repeat(20));
        assert!(masked(&line).ends_with(" <id>"));
    }

    #[test]
    fn the_last_line_is_the_last_with_a_word_in_it() {
        let home = Path::new("/home/someone");
        let of = |bytes: &[u8]| last_line(bytes, LEASE, home);
        assert_eq!(of(b"one\r\ntwo \r\n\r\n  \n").as_deref(), Some("two"));
        assert_eq!(of(b"bad \xff").as_deref(), Some("bad \u{fffd}"));
        assert_eq!(of(b" \r\n"), None);
        let failed =
            b"No route.\r\ndebug1: Exit status -1\r\nTransferred: sent 1, received 2 bytes\r\n\
            Bytes per second: sent 1.0, received 2.0\r\ndebug1: x\r\n";
        assert_eq!(of(failed).as_deref(), Some("No route."));
        assert_eq!(of(b"debug1: x\r\n"), None);
        assert_eq!(of(b""), None);
    }

    /// A home too short to name anybody is left, and so is an empty alias.
    #[test]
    fn a_short_home_and_an_empty_alias_mask_nothing() {
        assert_eq!(mask("/usr/bin", "", Path::new("/")), "/usr/bin");
        assert_eq!(mask("/usr/bin", "", Path::new("")), "/usr/bin");
    }
}
