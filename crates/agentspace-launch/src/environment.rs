//! The holder's environment (docs/keeper.md, Streams and environment; D252 A10): the launcher's own, which
//! WMI gave the user's logon environment, with `AGENTSPACE_NO_START=1` in place of any value of that name.
//! With it the holder's ProxyCommand starts no host, so nobody but a lease or a session does.
//!
//! This is the block's logic alone, which every system builds and tests. `win::spawn` reads the launcher's
//! block and gives this one to `CreateProcessW`. The launcher's own environment is never changed.

/// The holder's one variable beside the logon environment's.
const NO_START: &str = "AGENTSPACE_NO_START=1";

const EQUALS: u16 = b'=' as u16;

/// An environment block for `CreateProcessW`, made from another: each entry `NAME=value` ends in a NUL, and
/// one more NUL ends the block. It holds every entry of `block` but those named `AGENTSPACE_NO_START`, in
/// any case, and then `AGENTSPACE_NO_START=1`. Windows asks for a block sorted by name with no regard to
/// case, so this one is, whatever the order of `block`.
pub(crate) fn with_no_start(block: &[u16]) -> Vec<u16> {
    let ours: Vec<u16> = NO_START.encode_utf16().collect();
    let mut entries: Vec<&[u16]> = block
        .split(|unit| *unit == 0)
        .take_while(|entry| !entry.is_empty())
        .filter(|entry| upper(name(entry)) != name(&ours))
        .collect();
    entries.push(&ours);
    entries.sort_by_cached_key(|entry| upper(name(entry)));
    let mut out = Vec::new();
    for entry in entries {
        out.extend_from_slice(entry);
        out.push(0);
    }
    out.push(0);
    out
}

/// An entry's name. The hidden entries of a drive's own folder, `=C:=C:\folder`, have a name that begins
/// with `=`, so the first unit never ends one.
fn name(entry: &[u16]) -> &[u16] {
    entry
        .iter()
        .skip(1)
        .position(|unit| *unit == EQUALS)
        .map_or(entry, |at| &entry[..=at])
}

/// A name in capitals, unit by unit, as Windows compares names. A letter outside ASCII whose capital is an
/// ASCII one, such as the long s, stays itself there, and so does one whose capital is several letters.
fn upper(name: &[u16]) -> Vec<u16> {
    name.iter()
        .map(|unit| {
            let Some(letter) = char::from_u32(u32::from(*unit)) else {
                return *unit;
            };
            let mut capitals = letter.to_uppercase();
            match (capitals.next(), capitals.next()) {
                (Some(capital), None) if capital.is_ascii() == letter.is_ascii() => {
                    u16::try_from(u32::from(capital)).unwrap_or(*unit)
                }
                _ => *unit,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block of these made-up entries.
    fn block(entries: &[&str]) -> Vec<u16> {
        let mut text = entries.join("\0");
        text.push_str("\0\0");
        text.encode_utf16().collect()
    }

    // Plant: nb1-env-missing.
    #[test]
    fn the_variable_is_added_in_its_place_and_every_other_entry_stays() {
        assert_eq!(
            with_no_start(&block(&["ALPHA=1", "Path=C:\\a;C:\\b", "zeta=x=y"])),
            block(&[
                "AGENTSPACE_NO_START=1",
                "ALPHA=1",
                "Path=C:\\a;C:\\b",
                "zeta=x=y"
            ])
        );
    }

    #[test]
    fn a_value_of_that_name_is_replaced_in_any_case_and_a_longer_name_is_another() {
        assert_eq!(
            with_no_start(&block(&[
                "agentspace_no_start=0",
                "AGENTSPACE_NO_START=",
                "Agentspace_No_Start=1=2",
                "AGENTSPACE_NO_START_X=5",
                "AGENTSPACE_NO=6",
            ])),
            block(&[
                "AGENTSPACE_NO=6",
                "AGENTSPACE_NO_START=1",
                "AGENTSPACE_NO_START_X=5"
            ])
        );
    }

    #[test]
    fn the_entries_are_sorted_by_name_with_no_regard_to_case() {
        assert_eq!(
            with_no_start(&block(&[
                "b=1",
                "_u=2",
                "C=3",
                "a=4",
                "\u{e9}a=5",
                "\u{c9}B=6"
            ])),
            // `_` comes after the capitals and before the small letters, so names are compared in capitals.
            block(&[
                "a=4",
                "AGENTSPACE_NO_START=1",
                "b=1",
                "C=3",
                "_u=2",
                "\u{e9}a=5",
                "\u{c9}B=6"
            ])
        );
    }

    /// The name alone decides, not the whole entry: `=` would come after a digit and before a letter.
    #[test]
    fn a_name_that_begins_with_another_comes_after_it() {
        assert_eq!(
            with_no_start(&block(&["X1=a", "X=b", "x-y=c"])),
            block(&["AGENTSPACE_NO_START=1", "X=b", "x-y=c", "X1=a"])
        );
    }

    #[test]
    fn the_hidden_entries_of_the_drives_are_kept_and_come_first() {
        assert_eq!(
            with_no_start(&block(&[
                "Path=p",
                "=d:=D:\\work",
                "=C:=C:\\here",
                "=::=::\\"
            ])),
            block(&[
                "=::=::\\",
                "=C:=C:\\here",
                "=d:=D:\\work",
                "AGENTSPACE_NO_START=1",
                "Path=p"
            ])
        );
    }

    #[test]
    fn a_block_with_no_entry_gives_the_variable_alone_and_ends_in_two_nuls() {
        for empty in [&[][..], &[0][..], &[0, 0][..]] {
            let made = with_no_start(empty);
            assert_eq!(made, block(&["AGENTSPACE_NO_START=1"]));
            assert_eq!(made[made.len() - 2..], [0, 0]);
        }
    }

    /// What ends the block is its first empty entry, whatever memory holds after it.
    #[test]
    fn nothing_after_the_blocks_end_is_read() {
        let mut units = block(&["A=1"]);
        units.extend(block(&["LATER=2"]));
        assert_eq!(
            with_no_start(&units),
            block(&["A=1", "AGENTSPACE_NO_START=1"])
        );
    }

    #[test]
    fn a_letter_whose_capital_is_ascii_or_several_letters_stays_and_so_does_half_a_pair() {
        let of = |text: &str| upper(&text.encode_utf16().collect::<Vec<_>>());
        let units = |text: &str| text.encode_utf16().collect::<Vec<_>>();
        assert_eq!(
            of("a\u{e9}\u{17f}\u{131}\u{df}"),
            units("A\u{c9}\u{17f}\u{131}\u{df}")
        );
        assert_eq!(upper(&[0xd83d, 0x0061]), [0xd83d, 0x0041]);
    }
}
