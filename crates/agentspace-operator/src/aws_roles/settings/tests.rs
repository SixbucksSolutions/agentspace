//! The settings file's editor: every byte outside the two profiles stays (D215 U3).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.

use super::*;

const RUN: &str = "agentspace-run-command";
const STACKS: &str = "agentspace-stacks";
const BOTH: [&str; 2] = [RUN, STACKS];
const ARN: &[u8] = b"arn:aws:iam::000000000000:role/r";
/// The ending of a new line in a file that has none.
const SYSTEM: &str = if cfg!(windows) { "\r\n" } else { "\n" };

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8(bytes).unwrap()
}

fn made(before: &str) -> String {
    text(with_profile(before.as_bytes(), RUN, ARN, b"default").unwrap())
}

/// The three lines of a profile this program adds, each with `ending`.
fn added(ending: &str) -> String {
    [
        "[profile agentspace-run-command]",
        "role_arn = arn:aws:iam::000000000000:role/r",
        "source_profile = default",
        "",
    ]
    .join(ending)
}

fn profile(role_arn: Option<&str>, source_profile: Option<&str>) -> Option<Profile> {
    Some(Profile {
        role_arn: role_arn.map(|v| v.as_bytes().to_vec()),
        source_profile: source_profile.map(|v| v.as_bytes().to_vec()),
    })
}

#[test]
fn an_empty_file_gets_the_profile_alone_with_the_systems_line_ending() {
    assert_eq!(made(""), added(SYSTEM));
}

#[test]
fn a_profile_is_added_at_the_end_one_blank_line_below_with_the_first_lines_ending() {
    for ending in ["\r\n", "\n", "\r"] {
        let before = format!("[default]{ending}region = us-east-1{ending}");
        assert_eq!(made(&before), format!("{before}{ending}{}", added(ending)));
        // A last line with no ending gets one, the one thing added outside the profile.
        let cut = before.strip_suffix(ending).unwrap();
        assert_eq!(made(cut), format!("{before}{ending}{}", added(ending)));
    }
    // Mixed endings all stay, and the first line's is the new lines'.
    let mixed = "[default]\r\nregion = a\n[profile x]\rregion = b\n";
    assert_eq!(made(mixed), format!("{mixed}\r\n{}", added("\r\n")));
}

#[test]
fn bytes_outside_the_profile_stay_whatever_they_are() {
    let before = b"\xef\xbb\xbf# A note\n[default]\nname = \xff\xfe\x80\n\t; more\n   \n";
    let after = with_profile(before, RUN, ARN, b"default").unwrap();
    let expected = [&before[..], b"\n", added("\n").as_bytes()].concat();
    assert_eq!(after, expected);
    // A value that is not UTF-8 is found and carried like any other.
    let odd = b"[profile agentspace-run-command]\nsource_profile = \xff\n";
    let read = read_profile(odd, RUN).unwrap().unwrap();
    assert_eq!(read.source_profile.as_deref(), Some(&b"\xff"[..]));
}

#[test]
fn making_and_then_removing_gives_back_the_bytes_there_were() {
    for before in [
        "",
        "[default]\n",
        "[default]\r\nregion = a\r\n",
        "[default]\rregion = a\r",
        "[default]\n\n",
        "[default]\n\n\n",
        "\n",
        "# A note\r\n\r\n[profile x]\nregion = b\n   \n",
    ] {
        let mut after = before.as_bytes().to_vec();
        for name in BOTH {
            after = with_profile(&after, name, ARN, b"default").unwrap();
        }
        let gone = without_profiles(&after, &BOTH).unwrap();
        assert_eq!(text(gone), before, "{before:?}");
    }
    let after = with_profile(b"[default]", RUN, ARN, b"default").unwrap();
    let gone = text(without_profiles(&after, &BOTH).unwrap());
    assert_eq!(gone, format!("[default]{SYSTEM}"));
}

/// The two may stand in either order, when one was taken out by hand and made again.
#[test]
fn both_are_removed_whichever_stands_first() {
    for names in [BOTH, [STACKS, RUN]] {
        let mut after = Vec::new();
        for name in names {
            after = with_profile(&after, name, ARN, b"default").unwrap();
        }
        assert_eq!(without_profiles(&after, &BOTH).unwrap(), b"");
        assert_eq!(without_profiles(&after, &names).unwrap(), b"");
    }
}

#[test]
fn removing_leaves_what_belongs_to_the_others() {
    let before = "[default]\nregion = a\n   \n[profile agentspace-stacks]\nrole_arn = x\n  y\n\n; For the next\n[profile z]\nregion = b\n";
    // The line above holds blanks, so the append rule did not put it there.
    assert_eq!(
        text(without_profiles(before.as_bytes(), &BOTH).unwrap()),
        "[default]\nregion = a\n   \n\n; For the next\n[profile z]\nregion = b\n"
    );
    // Nor did it put a blank line at the top of a file, or one with another ending.
    for (before, after) in [
        ("\n[profile agentspace-stacks]\nrole_arn = x\n", "\n"),
        (
            "[default]\r\n\n[profile agentspace-stacks]\nrole_arn = x\n",
            "[default]\r\n\n",
        ),
        (
            "[default]\n\n\n[profile agentspace-stacks]\nrole_arn = x",
            "[default]\n\n",
        ),
        (
            "[default]\n[profile agentspace-stacks]\n[profile z]\n",
            "[default]\n[profile z]\n",
        ),
    ] {
        assert_eq!(
            text(without_profiles(before.as_bytes(), &BOTH).unwrap()),
            after
        );
    }
    assert_eq!(without_profiles(b"[default]", &BOTH).unwrap(), b"[default]");
}

#[test]
fn a_header_is_taken_as_agentspace_run_takes_it() {
    for header in [
        "[profile agentspace-run-command]",
        "[profile \t agentspace-run-command \t]",
        "[profile \"agentspace-run-command\"]",
        "[profile 'agentspace-run-command']",
        "[profile agentspace-run-command] ; a note",
    ] {
        let before = format!("{header}\nrole_arn = a\nsource_profile = b\n");
        assert_eq!(
            read_profile(before.as_bytes(), RUN).unwrap(),
            profile(Some("a"), Some("b")),
            "{header}"
        );
        assert!(
            made(&before).starts_with(&format!("{header}\nrole_arn = arn:")),
            "{header}"
        );
    }
    for header in [
        "[ profile agentspace-run-command]",
        "[agentspace-run-command]",
        "[profile agentspace-run-command-2]",
        "[profile Agentspace-Run-Command]",
        "[profile \"agentspace-run-command']",
        "[profileagentspace-run-command]",
        "# [profile agentspace-run-command]",
        "[profile agentspace-run-command",
    ] {
        let before = format!("{header}\nrole_arn = a\n");
        assert_eq!(
            read_profile(before.as_bytes(), RUN).unwrap(),
            None,
            "{header}"
        );
        assert_eq!(made(&before), format!("{before}\n{}", added("\n")));
    }
}

#[test]
fn options_are_read_as_the_aws_cli_reads_them() {
    for (lines, role_arn, source_profile) in [
        ("role_arn=a\nsource_profile:b\n", Some("a"), Some("b")),
        (
            "ROLE_ARN \t=  a  \nSource_Profile : b\t\n",
            Some("a"),
            Some("b"),
        ),
        // The first of the two signs parts the name from the value.
        (
            "role_arn = a:b=c\nsource_profile : =b\n",
            Some("a:b=c"),
            Some("=b"),
        ),
        ("role_arn =\nsource_profile = \t \n", None, None),
        ("role_arn_2 = a\nx = role_arn\n", None, None),
        ("# role_arn = a\n ; source_profile = b\n", None, None),
        // Nested in another option, or going on over more lines, blank ones and comments between.
        ("s3 =\n  role_arn = a\n\n  source_profile = b\n", None, None),
        (
            "role_arn = a\n\tb\n\n# c\n d\nsource_profile = e\n",
            Some("a\nb\nd"),
            Some("e"),
        ),
        // A profile whose options are all indented.
        (
            "  role_arn = a\n  source_profile = b\n",
            Some("a"),
            Some("b"),
        ),
        // The next section's are its own.
        ("[profile z]\nrole_arn = a\n", None, None),
    ] {
        let before = format!("[profile agentspace-run-command]\n{lines}");
        assert_eq!(
            read_profile(before.as_bytes(), RUN).unwrap(),
            profile(role_arn, source_profile),
            "{lines:?}"
        );
    }
}

#[test]
fn a_correction_changes_the_one_value_and_nothing_else() {
    let arn = "arn:aws:iam::000000000000:role/r";
    let head = "[profile a]\r\n\r\n[profile agentspace-run-command]\r\n";
    let tail = "\r\n; For z\r\n[profile z]\r\nrole_arn = z\r\n";
    for (before, after) in [
        (
            "Role_ARN : old  \nregion = us-east-1\r\nsource_profile=default\r\n",
            format!("Role_ARN : {arn}  \nregion = us-east-1\r\nsource_profile=default\r\n"),
        ),
        (
            "role_arn=old\r\n\r\n# Kept\r\n more\r\nsource_profile = \r\n",
            format!("role_arn={arn}\r\n\r\n# Kept\r\nsource_profile = default\r\n"),
        ),
        (
            "role_arn =\r\nsource_profile:\r\n",
            format!("role_arn = {arn}\r\nsource_profile: default\r\n"),
        ),
        // A missing line goes right after the header.
        (
            "region = us-east-1\r\nsource_profile = default\r\n",
            format!("role_arn = {arn}\r\nregion = us-east-1\r\nsource_profile = default\r\n"),
        ),
        (
            "",
            format!("role_arn = {arn}\r\nsource_profile = default\r\n"),
        ),
    ] {
        let whole = |lines: &str| format!("{head}{lines}{tail}");
        assert_eq!(made(&whole(before)), whole(&after), "{before:?}");
        // What is right already stays byte for byte.
        assert_eq!(made(&whole(&after)), whole(&after), "{before:?}");
    }
}

/// At a lesser indent, the options below a new line would be read as its own value.
#[test]
fn a_new_line_stands_as_deep_as_the_options_below_it() {
    let after =
        made("[profile agentspace-run-command]\n\n# A note\n  region = a\n  output = json\n");
    assert_eq!(
        after,
        "[profile agentspace-run-command]\n  role_arn = arn:aws:iam::000000000000:role/r\n  source_profile = default\n\n# A note\n  region = a\n  output = json\n"
    );
    assert_eq!(
        read_profile(after.as_bytes(), RUN).unwrap(),
        profile(Some("arn:aws:iam::000000000000:role/r"), Some("default"))
    );
}

#[test]
fn a_header_with_no_ending_gets_one_before_its_new_lines() {
    assert_eq!(
        made("[default]\n[profile agentspace-run-command]"),
        format!("[default]\n{}", added("\n"))
    );
}

#[test]
fn what_cannot_be_changed_safely_is_refused_by_every_function() {
    let twice = "it holds the profile agentspace-run-command twice";
    for (before, why) in [
        (
            "[profile agentspace-run-command]\n[default]\n[profile \"agentspace-run-command\"]\n",
            twice,
        ),
        ("[default]\n\0", "it holds a NUL byte"),
    ] {
        let before = before.as_bytes();
        assert_eq!(read_profile(before, RUN).unwrap_err(), why);
        assert_eq!(with_profile(before, RUN, ARN, b"default").unwrap_err(), why);
        assert_eq!(without_profiles(before, &BOTH).unwrap_err(), why);
    }
    for (lines, name) in [
        ("role_arn = a\nROLE_ARN: a\n", "role_arn"),
        (
            "source_profile = a\nx = 1\nsource_profile =\n",
            "source_profile",
        ),
    ] {
        let before = format!("[profile agentspace-run-command]\n{lines}");
        let why = format!("its profile agentspace-run-command gives {name} twice");
        assert_eq!(read_profile(before.as_bytes(), RUN).unwrap_err(), why);
        assert_eq!(
            with_profile(before.as_bytes(), RUN, ARN, b"default").unwrap_err(),
            why
        );
    }
    // Another profile's own faults are not this command's.
    let other = "[profile z]\nrole_arn = a\nrole_arn = b\n[profile z]\n";
    assert!(read_profile(other.as_bytes(), RUN).unwrap().is_none());
}

#[test]
fn a_history_of_the_aws_clis_calls_is_seen_in_the_profile_that_asks_for_it_alone() {
    let on = |text: &str, profile: &str| keeps_history(text.as_bytes(), profile);
    for text in [
        "[default]\ncli_history = enabled\n",
        "[profile default]\r\nregion = x\r\nCLI_History:enabled",
        "[default]\nregion = x\n[profile default]\ncli_history=enabled\n",
    ] {
        assert!(on(text, "default"), "{text}");
        assert!(!on(text, STACKS), "{text}");
    }
    let ours = "[default]\nregion = x\n[profile agentspace-stacks]\ncli_history = enabled\n";
    assert!(on(ours, STACKS));
    assert!(!on(ours, "default"));
    for text in [
        "",
        "[default]\nregion = x\n",
        "[default]\ncli_history = disabled\n",
        // The AWS CLI looks for the one word, in these letters.
        "[default]\ncli_history = Enabled\n",
        "[default]\n# cli_history = enabled\n",
        "[default]\ns3 =\n  cli_history = enabled\n",
        "[default-2]\ncli_history = enabled\n",
    ] {
        assert!(!on(text, "default"), "{text}");
    }
}

/// Each is a file the AWS CLI reads, or may read, another way than this module does.
#[test]
fn a_file_the_aws_cli_reads_another_way_is_refused_by_every_function() {
    let header = "it holds a section's header that does not begin its line";
    let first = "a line of it begins with a blank that is no space or tab";
    let inside = "its profile agentspace-run-command holds a blank that is no space or tab";
    let ours = "[profile agentspace-run-command]\n";
    let cases: Vec<(Vec<u8>, &str)> = vec![
        // Every section indented, ours among them: a second one would break the file.
        (
            b"  [default]\n  region = x\n  [profile agentspace-run-command]\n  role_arn = a\n"
                .to_vec(),
            header,
        ),
        // Another's section below ours, which taking ours out would take too.
        (
            format!("{ours}  role_arn = a\n  [profile work]\n  region = x\n").into(),
            header,
        ),
        (format!("{ours}  [plugins]\nROLE_ARN: x\n").into(), header),
        (b"[default]\n\t[profile \"x\"] # y\n".to_vec(), header),
        (format!("{ours}\u{a0}\u{a0}role_arn = a\n").into(), first),
        ("[default]\n\u{2003}[x]\n".into(), first),
        (b"[default]\n \x1cregion = x\n".to_vec(), first),
        // A blank of a Windows code page, in text that is not UTF-8.
        (b"[default]\n\xa0region = \xe9\n".to_vec(), first),
        (format!("{ours}role_arn\u{a0}= a\n").into(), inside),
        (format!("{ours}source_profile = \u{3000}a\n").into(), inside),
    ];
    for (before, why) in cases {
        let named = String::from_utf8_lossy(&before).into_owned();
        assert_eq!(read_profile(&before, RUN).unwrap_err(), why, "{named}");
        if why != inside {
            assert_eq!(
                with_profile(&before, RUN, ARN, b"default").unwrap_err(),
                why,
                "{named}"
            );
            assert_eq!(
                without_profiles(&before, &BOTH).unwrap_err(),
                why,
                "{named}"
            );
        }
    }
    // A line that goes on with the option above it is no header, whatever it holds, and a comment and
    // another profile's own text may hold any blank.
    for before in [
        "[default]\ns3 =\n  [x]\n  [profile agentspace-run-command]\n",
        "[default]\nx = y\n\n# z\n  [x]\n",
        "[default]\nx = a\u{a0}b\n",
        "[profile agentspace-run-command]\nrole_arn = a\n# a\u{a0}b\n",
        "[default]\n  []\n  [\n",
    ] {
        assert!(read_profile(before.as_bytes(), RUN).is_ok(), "{before}");
    }
}

/// `[` alone begins no section, so what is below it is still the profile's.
#[test]
fn a_line_that_only_begins_with_a_bracket_ends_no_profile() {
    let before =
        "[profile agentspace-run-command]\n[a = b\nrole_arn = x\n[]=c\nsource_profile = y\n";
    assert_eq!(
        read_profile(before.as_bytes(), RUN).unwrap(),
        profile(Some("x"), Some("y"))
    );
}

/// A line feed below a carriage return would make one ending of the two.
#[test]
fn making_and_removing_gives_back_a_file_that_ends_in_a_carriage_return_alone() {
    for before in ["a\nb\r", "\n\r", "a\r\nb\r", "a\rb\r", "a\nb\r\r"] {
        let after = made(before);
        assert!(after.starts_with(before), "{after:?}");
        assert!(read_profile(after.as_bytes(), RUN).unwrap().is_some());
        let back = without_profiles(after.as_bytes(), &BOTH).unwrap();
        assert_eq!(text(back), before);
    }
}
