//! The names of the processes above this one, as `start.log`'s last field gives them (D171 G3,
//! D172 K12).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! The walk is over a table of processes it is given, and asks for a process's creation time only
//! when it comes to that process, so it is checked on any system with made-up tables. `process_table`
//! gives it the running system's, on Windows.
//!
//! **A parent MUST be taken only when its creation time was read and is strictly before its
//! child's.** Windows keeps a process's parent as a process ID, and gives the ID of a process that
//! has ended to a new one, so the process that has the ID now may be a stranger.

/// The most names one line gives, a last `?` among them.
const MOST: usize = 12;

/// The field when no parent was read at all.
pub(crate) const NO_NAMES: &str = "-";

/// The last name of a list that ends at a parent that is running, and whose creation time this user
/// may not read. The name the table gives for it MUST NOT be written, since it was not shown to be
/// the parent.
const NOT_READABLE: &str = "?";

/// One process of a table, as it stood when the table was taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Process {
    pub(crate) id: u32,
    /// The ID of the process that made it, which may be another process's by now.
    pub(crate) parent: u32,
    /// Its image's file name, never a path.
    pub(crate) name: String,
}

/// What asking for a process's creation time gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Created {
    /// The time, in any unit that grows.
    At(u64),
    /// The process is running, and this user may not read its time.
    NotReadable,
    /// The process has ended since the table was taken.
    Ended,
}

/// The names from `own`'s parent up, joined by `<`, at most [`MOST`], or [`NO_NAMES`] for none.
///
/// The first parent that is not taken ends the list, and so do process ID 0 and a process the table
/// does not hold. A parent that is running and whose time may not be read ends it with
/// [`NOT_READABLE`].
pub(crate) fn names_above(own: u32, table: &[Process], created: &dyn Fn(u32) -> Created) -> String {
    let find = |id: u32| table.iter().find(|process| process.id == id);
    let mut names: Vec<String> = Vec::new();
    if let (Some(mut child), Created::At(mut child_at)) = (find(own), created(own)) {
        while names.len() < MOST && child.parent != 0 {
            let Some(parent) = find(child.parent) else {
                break;
            };
            match created(parent.id) {
                Created::At(at) if at < child_at => {
                    names.push(shown(&parent.name));
                    child = parent;
                    child_at = at;
                }
                Created::NotReadable => {
                    names.push(NOT_READABLE.to_string());
                    break;
                }
                Created::At(_) | Created::Ended => break,
            }
        }
    }
    if names.is_empty() {
        NO_NAMES.to_string()
    } else {
        names.join("<")
    }
}

/// A name as the line writes it: each control character, and each `<`, which joins the names,
/// written as `?`.
fn shown(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_control() || c == '<' { '?' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up table: each row a process's ID, its parent's, its name and its creation time.
    type Row = (u32, u32, &'static str, Created);

    fn walk(own: u32, rows: &[Row]) -> String {
        let table: Vec<Process> = rows
            .iter()
            .map(|(id, parent, name, _)| Process {
                id: *id,
                parent: *parent,
                name: name.to_string(),
            })
            .collect();
        names_above(own, &table, &|id| {
            rows.iter()
                .find(|row| row.0 == id)
                .map_or(Created::Ended, |row| row.3)
        })
    }

    use Created::{At, Ended, NotReadable};

    #[test]
    fn the_names_run_from_the_parent_up_and_leave_out_the_program_itself() {
        let rows = [
            (10, 0, "explorer.exe", At(100)),
            (40, 30, "agentspace-ssh-proxy.exe", At(400)),
            (20, 10, "pwsh.exe", At(200)),
            (99, 10, "other.exe", At(150)),
            (30, 20, "ssh.exe", At(300)),
        ];
        assert_eq!(walk(40, &rows), "ssh.exe<pwsh.exe<explorer.exe");
        assert_eq!(walk(30, &rows), "pwsh.exe<explorer.exe");
        assert_eq!(walk(10, &rows), "-");
    }

    /// The parent's ID belongs to a younger process now: neither it nor anything above it is given.
    /// (plant st13-age)
    #[test]
    fn a_parent_made_after_its_child_is_not_taken_and_ends_the_list() {
        let rows = [
            (10, 0, "explorer.exe", At(100)),
            (20, 10, "stranger.exe", At(350)),
            (30, 20, "ssh.exe", At(300)),
            (40, 30, "own.exe", At(400)),
        ];
        assert_eq!(walk(40, &rows), "ssh.exe");
        assert_eq!(walk(30, &rows), "-");
    }

    /// (plant st13-age)
    #[test]
    fn a_parent_made_at_the_same_instant_is_not_taken() {
        let rows = [
            (10, 0, "explorer.exe", At(100)),
            (20, 10, "same.exe", At(200)),
            (30, 20, "own.exe", At(200)),
        ];
        assert_eq!(walk(30, &rows), "-");
    }

    #[test]
    fn a_running_parent_whose_time_may_not_be_read_ends_the_list_with_a_question_mark() {
        let rows = [
            (10, 0, "wininit.exe", At(100)),
            (20, 10, "svchost.exe", NotReadable),
            (30, 20, "pwsh.exe", At(300)),
            (40, 30, "own.exe", At(400)),
        ];
        assert_eq!(walk(40, &rows), "pwsh.exe<?");
        assert_eq!(walk(30, &rows), "?");
    }

    #[test]
    fn a_parent_that_has_ended_ends_the_list_with_nothing_after_the_last_name() {
        let in_the_table = [
            (10, 0, "explorer.exe", At(100)),
            (20, 10, "cmd.exe", Ended),
            (30, 20, "pwsh.exe", At(300)),
            (40, 30, "own.exe", At(400)),
        ];
        assert_eq!(walk(40, &in_the_table), "pwsh.exe");
        assert_eq!(walk(30, &in_the_table), "-");
        let not_in_it = [(30, 20, "pwsh.exe", At(300)), (40, 30, "own.exe", At(400))];
        assert_eq!(walk(40, &not_in_it), "pwsh.exe");
        assert_eq!(walk(30, &not_in_it), "-");
    }

    #[test]
    fn process_id_0_ends_the_list_even_when_the_table_has_it() {
        let rows = [
            (0, 0, "[System Process]", At(0)),
            (4, 0, "System", At(1)),
            (30, 4, "own.exe", At(300)),
        ];
        assert_eq!(walk(30, &rows), "System");
        assert_eq!(walk(4, &rows), "-");
    }

    #[test]
    fn a_program_the_table_does_not_hold_or_whose_own_time_is_not_read_has_no_names() {
        let parent = (20, 0, "pwsh.exe", At(200));
        assert_eq!(walk(30, &[parent]), "-");
        assert_eq!(walk(30, &[]), "-");
        assert_eq!(walk(30, &[parent, (30, 20, "own.exe", NotReadable)]), "-");
        assert_eq!(walk(30, &[parent, (30, 20, "own.exe", Ended)]), "-");
    }

    /// Parent IDs that go round, as reused IDs can: the times end it. A process that is its own
    /// parent ends at once.
    #[test]
    fn a_cycle_ends() {
        let rows = [
            (10, 30, "a.exe", At(100)),
            (20, 10, "b.exe", At(200)),
            (30, 20, "c.exe", At(300)),
        ];
        assert_eq!(walk(30, &rows), "b.exe<a.exe");
        assert_eq!(walk(5, &[(5, 5, "self.exe", At(1))]), "-");
    }

    #[test]
    fn at_most_twelve_names_are_given_a_question_mark_among_them() {
        // Process n's parent is n - 1, made before it.
        let name = |n: u32| -> &'static str {
            [
                "", "p1", "p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9", "p10", "p11", "p12",
                "p13", "p14", "own",
            ][n as usize]
        };
        let mut rows: Vec<Row> = (1..=15)
            .map(|n| (n, n - 1, name(n), At(u64::from(n))))
            .collect();
        assert_eq!(walk(15, &rows), "p14<p13<p12<p11<p10<p9<p8<p7<p6<p5<p4<p3");
        assert_eq!(walk(13, &rows), "p12<p11<p10<p9<p8<p7<p6<p5<p4<p3<p2<p1");
        // The twelfth place can be the `?`.
        rows[2].3 = NotReadable;
        assert_eq!(walk(15, &rows), "p14<p13<p12<p11<p10<p9<p8<p7<p6<p5<p4<?");
        // A thirteenth is not looked at.
        rows[2].3 = At(3);
        rows[1].3 = NotReadable;
        assert_eq!(walk(15, &rows), "p14<p13<p12<p11<p10<p9<p8<p7<p6<p5<p4<p3");
    }

    #[test]
    fn a_name_keeps_its_spaces_and_loses_what_would_break_the_line() {
        let rows = [
            (10, 0, "a<b\r\nc\u{7}\u{85}.exe", At(100)),
            (20, 10, "My Tool \u{e9}.exe", At(200)),
            (30, 20, "own.exe", At(300)),
        ];
        assert_eq!(walk(30, &rows), "My Tool \u{e9}.exe<a?b??c??.exe");
    }
}
