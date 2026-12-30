//! A stand-in for what `create` says and asks before it makes a lease (D249 W5, W6), shared by the crate's
//! unit tests and its integration tests, so that no test writes to a real stderr or reads a real stdin.
//!
//! RFC 2119 keywords in these comments; the capitals are load-bearing. **It is at no console unless a test
//! says so, and a run that reads an answer the test did not give fails the test.** The module that holds
//! this file has `Talk` in scope.

use super::Talk;
use std::cell::{Cell, RefCell};

/// What a run said, and what it is answered.
#[derive(Default)]
pub struct TalkStandIn {
    /// Whether somebody can be asked.
    pub console: Cell<bool>,
    /// The answer to the next question, `None` in it for an end of the input. It is given once.
    pub answer: RefCell<Option<Option<String>>>,
    /// Whether every write fails.
    pub broken: Cell<bool>,
    /// Everything said, as it was said.
    said: RefCell<String>,
    /// Runs inside each `say`, before the text is kept.
    pub on_say: RefCell<Option<Box<dyn Fn()>>>,
}

impl TalkStandIn {
    /// Everything said so far, as it was said, and none of it kept.
    pub fn take(&self) -> String {
        std::mem::take(&mut *self.said.borrow_mut())
    }

    /// A console whose next answer is `answer`, `None` for an end of the input.
    pub fn answering(&self, answer: Option<&str>) {
        self.console.set(true);
        *self.answer.borrow_mut() = Some(answer.map(str::to_owned));
    }
}

impl Talk for TalkStandIn {
    fn say(&self, text: &str) -> std::io::Result<()> {
        if let Some(run) = &*self.on_say.borrow() {
            run();
        }
        if self.broken.get() {
            return Err(std::io::Error::other("no console"));
        }
        self.said.borrow_mut().push_str(text);
        Ok(())
    }

    fn at_console(&self) -> bool {
        self.console.get()
    }

    fn answer(&self) -> Option<String> {
        self.answer
            .borrow_mut()
            .take()
            .expect("The test gave an answer to this question")
    }
}
