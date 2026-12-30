//! `attention.log`, its two lines and its memory (`attention`; #0680, D252 A19; the story's pin P1).
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. Every file is in a throwaway
//! folder under the test's temp folder, the clock is the test's own, no program is started, and
//! fixtures name made-up values. A plant id on a test (`kw...`) is a patch of
//! `conformance/keeper/plants/patches` that MUST fail it (`conformance/keeper/waiting-plants.md`).

use crate::attention::{ATTENTION_AFTER, ATTENTION_LOG, Attention, Thing, Word};
use agentspace_keeper_api::Clock;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

/// 2026-12-01T12:00:00Z.
const NOW: &str = "2026-12-01T12:00:00Z";

/// A clock the test sets, in whole seconds.
struct FakeClock {
    s: AtomicI64,
}

impl FakeClock {
    fn new() -> FakeClock {
        FakeClock {
            s: AtomicI64::new(agentspace_state::parse_time(NOW).unwrap()),
        }
    }
    fn pass(&self, seconds: i64) {
        self.s.fetch_add(seconds, Ordering::SeqCst);
    }
}

impl Clock for FakeClock {
    fn utc_now_ms(&self) -> i64 {
        self.s.load(Ordering::SeqCst) * 1000 + 789
    }
    fn monotonic(&self) -> Duration {
        Duration::from_secs(1000)
    }
    fn sleep(&self, _: Duration) {}
}

struct Place {
    _tmp: tempfile::TempDir,
    state: PathBuf,
    clock: FakeClock,
}

fn place() -> Place {
    let tmp = tempfile::Builder::new()
        .prefix("agentspace-keeper-unit-attention-")
        .tempdir()
        .expect("A throwaway folder can be made");
    let state = tmp.path().to_path_buf();
    Place {
        _tmp: tmp,
        state,
        clock: FakeClock::new(),
    }
}

impl Place {
    fn file(&self) -> PathBuf {
        self.state.join(ATTENTION_LOG)
    }

    /// `attention.log`'s bytes as text, or `None` when there is no file.
    fn log(&self) -> Option<String> {
        std::fs::read_to_string(self.file()).ok()
    }

    fn holds(&self, text: &str) {
        std::fs::write(self.file(), text).unwrap();
    }

    /// A new memory for `words` that has read the log.
    fn loaded(&self, words: &'static [Word]) -> Attention {
        let mut a = Attention::new(words);
        assert!(a.load(&self.state), "The log could not be read");
        a
    }

    fn begin(&self, a: &mut Attention, thing: &Thing, reason: &str) {
        a.begin(&self.state, &self.clock, thing, reason);
    }

    fn over(&self, a: &mut Attention, word: Word, key: &str, reason: &str) {
        a.over(&self.state, &self.clock, word, key, reason);
    }
}

fn id(n: u8) -> String {
    format!("5c1e0a{n:02x}-1111-4222-8333-444455556666")
}

fn thing(word: Word, n: u8, project: &str, host: &str) -> Thing {
    Thing {
        word,
        lease: id(n),
        project: project.to_string(),
        host: host.to_string(),
    }
}

fn waiting(n: u8) -> Thing {
    thing(Word::Waiting, n, "demo", "demo")
}

/// The open things of `word` as `(lease, project, host)`, in order.
fn open(a: &Attention, word: Word) -> Vec<(String, String, String)> {
    a.open(word)
        .into_iter()
        .map(|t| (t.lease, t.project, t.host))
        .collect()
}

fn named(n: u8, project: &str, host: &str) -> (String, String, String) {
    (id(n), project.to_string(), host.to_string())
}

const ALL: &[Word] = &[Word::Waiting, Word::Unreadable, Word::NoBoard];

// ---------------------------------------------------------------------------------------------
// The pinned names.

#[test]
fn the_file_and_the_wait_are_the_pinned_ones() {
    assert_eq!(ATTENTION_LOG, "attention.log");
    assert_eq!(ATTENTION_AFTER, Duration::from_secs(900));
}

#[test]
fn a_waiting_thing_is_keyed_by_its_lease_and_the_other_two_by_their_host() {
    let at = |word| thing(word, 1, "demo", "demo.linux-amd64");
    assert_eq!(at(Word::Waiting).key(), id(1));
    assert_eq!(at(Word::Unreadable).key(), "demo.linux-amd64");
    assert_eq!(at(Word::NoBoard).key(), "demo.linux-amd64");
}

// ---------------------------------------------------------------------------------------------
// The two lines.

/// Byte for byte, the time cut to the second, one LF each.
#[test]
fn the_two_lines_are_exact() {
    let p = place();
    let mut a = p.loaded(ALL);
    let t = thing(Word::Waiting, 1, "demo", "demo.linux-amd64");
    p.begin(&mut a, &t, "The lease gives no reason yet.");
    p.clock.pass(61);
    p.over(&mut a, Word::Waiting, &id(1), "The lease is ready.");
    let lease = id(1);
    assert_eq!(
        p.log().unwrap(),
        format!(
            "2026-12-01T12:00:00Z waiting begun lease={lease} project=demo \
             host=demo.linux-amd64 reason=The lease gives no reason yet.\n\
             2026-12-01T12:01:01Z waiting over lease={lease} project=demo \
             host=demo.linux-amd64 reason=The lease is ready.\n"
        )
    );
}

#[test]
fn the_words_of_the_three_kinds_are_the_pinned_ones() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.begin(&mut a, &thing(Word::Unreadable, 1, "demo", "demo"), "A.");
    p.begin(&mut a, &thing(Word::NoBoard, 2, "demo", "demo"), "B.");
    assert_eq!(
        p.log().unwrap(),
        format!(
            "2026-12-01T12:00:00Z unreadable begun lease={} project=demo host=demo reason=A.\n\
             2026-12-01T12:00:00Z no-board begun lease={} project=demo host=demo reason=B.\n",
            id(1),
            id(2)
        )
    );
}

/// A reason is written as everywhere: each run of control characters one space, trimmed, and an
/// empty one `Unknown.`, so no reason can break the file into two lines.
#[test]
fn a_reason_is_cleaned_as_every_other_is() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.begin(&mut a, &waiting(1), " two\r\nlines\there \n");
    p.begin(&mut a, &waiting(2), "\n");
    let log = p.log().unwrap();
    let reasons: Vec<&str> = log
        .lines()
        .map(|l| l.split_once(" reason=").unwrap().1)
        .collect();
    assert_eq!(reasons, vec!["two lines here", "Unknown."]);
    assert_eq!(log.matches('\n').count(), 2);
    assert!(!log.contains('\r'));
}

// ---------------------------------------------------------------------------------------------
// One line at each end of a thing.

// Plant: kw2-said-again.
#[test]
fn a_thing_that_is_open_is_not_begun_again_whatever_its_reason() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.begin(&mut a, &waiting(1), "First.");
    let first = p.log();
    p.clock.pass(60);
    p.begin(&mut a, &waiting(1), "Another.");
    p.begin(&mut a, &waiting(1), "First.");
    assert_eq!(p.log(), first);
    assert_eq!(a.open(Word::Waiting).len(), 1);
}

/// Unreadable and no-board are one a host, whatever the lease they name.
#[test]
fn a_hosts_thing_is_one_whatever_lease_it_names() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.begin(&mut a, &thing(Word::NoBoard, 1, "demo", "demo"), "First.");
    let first = p.log();
    p.begin(&mut a, &thing(Word::NoBoard, 2, "demo", "demo"), "Second.");
    assert_eq!(p.log(), first);
    // The same host under another word is another thing.
    p.begin(
        &mut a,
        &thing(Word::Unreadable, 2, "demo", "demo"),
        "Third.",
    );
    assert_eq!(p.log().unwrap().lines().count(), 2);
}

#[test]
fn over_of_a_thing_that_is_not_open_does_nothing() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.over(&mut a, Word::Waiting, &id(1), "The lease has ended.");
    assert_eq!(p.log(), None);
    p.begin(&mut a, &waiting(1), "Why.");
    let first = p.log();
    p.over(&mut a, Word::Waiting, &id(2), "The lease has ended.");
    p.over(&mut a, Word::NoBoard, "demo", "The board is connected.");
    assert_eq!(p.log(), first);
}

#[test]
fn a_thing_that_is_over_is_not_over_again_and_can_begin_again() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.begin(&mut a, &waiting(1), "Why.");
    p.over(&mut a, Word::Waiting, &id(1), "The lease is ready.");
    p.over(&mut a, Word::Waiting, &id(1), "The lease is ready.");
    assert_eq!(p.log().unwrap().lines().count(), 2);
    assert!(a.open(Word::Waiting).is_empty());
    p.begin(&mut a, &waiting(1), "Why.");
    assert_eq!(p.log().unwrap().lines().count(), 3);
    assert_eq!(a.open(Word::Waiting).len(), 1);
}

#[test]
fn the_open_things_are_in_the_logs_order() {
    let p = place();
    let mut a = p.loaded(ALL);
    for n in [3, 1, 2] {
        p.begin(&mut a, &waiting(n), "Why.");
    }
    p.over(&mut a, Word::Waiting, &id(1), "The lease has ended.");
    assert_eq!(
        open(&a, Word::Waiting),
        vec![named(3, "demo", "demo"), named(2, "demo", "demo")]
    );
    assert!(a.open(Word::NoBoard).is_empty());
}

// ---------------------------------------------------------------------------------------------
// The log is its own memory.

#[test]
fn a_missing_log_is_known_and_empty() {
    let p = place();
    let mut a = Attention::new(ALL);
    assert!(a.load(&p.state));
    for word in [Word::Waiting, Word::Unreadable, Word::NoBoard] {
        assert!(a.open(word).is_empty());
    }
    assert_eq!(p.log(), None, "A read makes no file");
}

/// A keeper started in the place of one that said a thing does not say it again, and says `over`
/// with the lease, project and host of the line that began it.
// Plant: kw3-restart-forgets.
#[test]
fn a_memory_read_back_says_nothing_twice_and_still_says_over() {
    let p = place();
    let mut first = p.loaded(ALL);
    let t = thing(Word::NoBoard, 7, "other", "other.windows-amd64");
    p.begin(&mut first, &t, "No board.");
    p.begin(&mut first, &waiting(1), "Why.");
    let before = p.log().unwrap();
    let mut again = p.loaded(ALL);
    assert_eq!(
        open(&again, Word::NoBoard),
        vec![named(7, "other", "other.windows-amd64")]
    );
    assert_eq!(open(&again, Word::Waiting), vec![named(1, "demo", "demo")]);
    p.begin(&mut again, &t, "No board.");
    p.begin(&mut again, &waiting(1), "Why.");
    assert_eq!(p.log().unwrap(), before);
    p.clock.pass(5);
    p.over(
        &mut again,
        Word::NoBoard,
        "other.windows-amd64",
        "The host does not run.",
    );
    assert_eq!(
        p.log().unwrap(),
        format!(
            "{before}2026-12-01T12:00:05Z no-board over lease={} project=other \
             host=other.windows-amd64 reason=The host does not run.\n",
            id(7)
        )
    );
}

#[test]
fn a_begun_that_the_log_shows_over_is_not_open() {
    let p = place();
    let lease = id(1);
    p.holds(&format!(
        "2026-12-01T10:00:00Z waiting begun lease={lease} project=demo host=demo reason=A.\n\
         2026-12-01T10:30:00Z waiting over lease={lease} project=demo host=demo reason=B.\n\
         2026-12-01T11:00:00Z unreadable begun lease={lease} project=demo host=demo reason=C.\n"
    ));
    let a = p.loaded(ALL);
    assert!(a.open(Word::Waiting).is_empty());
    assert_eq!(open(&a, Word::Unreadable), vec![named(1, "demo", "demo")]);
}

#[test]
fn a_line_that_is_not_of_the_form_is_passed_over() {
    let p = place();
    let other = format!(
        "\nNot a line of the form.\n\
         2026-12-01T10:00:00Z sleeping begun lease={0} project=demo host=demo reason=A.\n\
         2026-12-01T10:00:00Z waiting started lease={0} project=demo host=demo reason=A.\n\
         yesterday waiting begun lease={0} project=demo host=demo reason=A.\n\
         2026-12-01T10:00:00Z waiting begun project=demo host=demo reason=A.\n\
         2026-12-01T10:00:00Z waiting begun lease={0} project=demo reason=A.\n",
        id(9)
    );
    p.holds(&format!(
        "{other}2026-12-01T10:00:00Z waiting begun lease={} project=demo host=demo reason=A.\n",
        id(1)
    ));
    let a = p.loaded(ALL);
    assert_eq!(open(&a, Word::Waiting), vec![named(1, "demo", "demo")]);
}

/// A line of the whole form counts though the file ends without its LF (pin-changes 3), and the
/// next line begins a line of its own.
#[test]
fn a_whole_last_line_with_no_lf_counts() {
    let p = place();
    let whole = format!(
        "2026-12-01T10:00:00Z waiting begun lease={} project=demo host=demo reason=A.",
        id(1)
    );
    p.holds(&whole);
    let mut a = p.loaded(ALL);
    assert_eq!(open(&a, Word::Waiting), vec![named(1, "demo", "demo")]);
    p.begin(&mut a, &waiting(2), "Why.");
    assert_eq!(
        p.log().unwrap(),
        format!(
            "{whole}\n2026-12-01T12:00:00Z waiting begun lease={} project=demo host=demo \
             reason=Why.\n",
            id(2)
        )
    );
}

/// A memory says nothing of a word it was not made for (pin-changes 5).
#[test]
fn a_word_that_is_not_its_own_is_not_said() {
    let p = place();
    let mut a = p.loaded(&[Word::Unreadable]);
    p.begin(&mut a, &waiting(1), "Why.");
    p.over(&mut a, Word::Waiting, &id(1), "The lease has ended.");
    assert_eq!(p.log(), None);
    p.begin(&mut a, &thing(Word::Unreadable, 1, "demo", "demo"), "Why.");
    assert_eq!(p.log().unwrap().lines().count(), 1);
}

/// A log whose last line was cut short gets an LF before the next line, so the new line is whole.
#[test]
fn a_torn_last_line_is_ended_before_the_next_line() {
    let p = place();
    let torn = "2026-12-01T11:00:00Z waiting beg";
    p.holds(torn);
    let mut a = p.loaded(ALL);
    assert!(a.open(Word::Waiting).is_empty());
    p.begin(&mut a, &waiting(1), "Why.");
    let line = format!(
        "2026-12-01T12:00:00Z waiting begun lease={} project=demo host=demo reason=Why.\n",
        id(1)
    );
    assert_eq!(p.log().unwrap(), format!("{torn}\n{line}"));
    // Only once: the file now ends in an LF.
    p.begin(&mut a, &waiting(2), "Why.");
    assert!(!p.log().unwrap().contains("\n\n"));
    assert_eq!(p.log().unwrap().lines().count(), 3);
    // And the line written after the torn one is read back.
    assert_eq!(p.loaded(ALL).open(Word::Waiting).len(), 2);
}

#[test]
fn the_log_is_read_once() {
    let p = place();
    let mut a = p.loaded(ALL);
    p.holds(&format!(
        "2026-12-01T10:00:00Z waiting begun lease={} project=demo host=demo reason=A.\n",
        id(1)
    ));
    assert!(a.load(&p.state));
    assert!(a.open(Word::Waiting).is_empty());
}

// ---------------------------------------------------------------------------------------------
// A log that cannot be read or written.

#[test]
fn nothing_is_said_before_the_log_has_been_read() {
    let p = place();
    let mut a = Attention::new(ALL);
    p.begin(&mut a, &waiting(1), "Why.");
    p.over(&mut a, Word::Waiting, &id(1), "The lease has ended.");
    assert_eq!(p.log(), None);
    assert!(a.open(Word::Waiting).is_empty());
}

/// A log that cannot be read says nothing, and is read once it can be.
#[test]
fn a_log_that_cannot_be_read_says_nothing_until_it_can_be() {
    let p = place();
    std::fs::create_dir(p.file()).unwrap();
    let mut a = Attention::new(ALL);
    assert!(!a.load(&p.state));
    p.begin(&mut a, &waiting(1), "Why.");
    assert!(a.open(Word::Waiting).is_empty(), "Never counted as said");
    std::fs::remove_dir(p.file()).unwrap();
    p.holds(&format!(
        "2026-12-01T10:00:00Z waiting begun lease={} project=demo host=demo reason=A.\n",
        id(1)
    ));
    let before = p.log();
    assert!(a.load(&p.state));
    p.begin(&mut a, &waiting(1), "Why.");
    assert_eq!(p.log(), before, "What the log held is not said again");
}

/// Makes `attention.log` a file that can be read and not appended to.
fn read_only(path: &Path, on: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    #[expect(
        clippy::permissions_set_readonly_false,
        reason = "The file is one of this test's own, in a throwaway folder that goes with it"
    )]
    permissions.set_readonly(on);
    std::fs::set_permissions(path, permissions).unwrap();
}

/// A line that could not be written changes nothing in memory: it is not open, and it is written at
/// the next look. The same for an `over`: the thing stays open until its line is written.
#[test]
fn a_line_that_could_not_be_written_is_written_the_next_time() {
    let p = place();
    p.holds("");
    let mut a = p.loaded(ALL);
    read_only(&p.file(), true);
    assert!(
        std::fs::OpenOptions::new()
            .append(true)
            .open(p.file())
            .is_err(),
        "The fixture makes the log one that cannot be written (not so for root)"
    );
    p.begin(&mut a, &waiting(1), "Why.");
    assert_eq!(p.log().unwrap(), "");
    assert!(a.open(Word::Waiting).is_empty());
    read_only(&p.file(), false);
    p.begin(&mut a, &waiting(1), "Why.");
    assert_eq!(p.log().unwrap().lines().count(), 1);
    assert_eq!(a.open(Word::Waiting).len(), 1);

    read_only(&p.file(), true);
    p.over(&mut a, Word::Waiting, &id(1), "The lease is ready.");
    assert_eq!(a.open(Word::Waiting).len(), 1, "Still open");
    read_only(&p.file(), false);
    p.over(&mut a, Word::Waiting, &id(1), "The lease is ready.");
    assert_eq!(p.log().unwrap().lines().count(), 2);
    assert!(a.open(Word::Waiting).is_empty());
}
