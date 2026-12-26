//! The last test of the library's test binary: that no test in it started a program (D162 R2, #0595).
//!
//! RFC 2119 keywords, and the capitals are load-bearing.
//!
//! - **No test of the library MAY start a program off Windows.** Until its exec a started child holds a duplicate
//!   of every descriptor open in its process, a lock that another test holds included, so that test's next look
//!   finds the lock held (#0402). A test that must start one goes into a binary of its own under `tests/`.
//! - **This module's name MUST stay the last of the crate's**: tests are begun in the order of their names, so this
//!   one begins once every other has.
//! - **It can miss a start**, one made by a test that is still running when this one ends. It MUST NOT be read
//!   as more than a check that finds most of them.

/// The kernel counts the page faults of every child that this process has waited for, and a child that ran has
/// some. cargo starts this process anew, so the count begins at 0 however many programs cargo ran.
#[cfg(target_os = "linux")]
#[test]
fn no_test_here_started_a_program() {
    for _ in 0..10 {
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap();
        // The second field, the program's name in brackets, can hold a space; `cminflt` is the 11th.
        let faults = stat.rsplit_once(") ").unwrap().1.split(' ').nth(8).unwrap();
        assert_eq!(
            faults, "0",
            "A test of the library started a program. `strace -f -e trace=execve` on this binary names the program"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}
