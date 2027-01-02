//! The text as it is put together: up to a number of bytes, until a point in time.

use std::time::Instant;

pub struct Out {
    text: String,
    most: usize,
    until: Instant,
    cut: bool,
    /// Whether some of the file could not be read.
    missed: bool,
    /// Whether anything of the file itself is here, beside the lines over its parts.
    said: bool,
}

impl Out {
    pub fn new(most: usize, until: Instant) -> Out {
        Out { text: String::new(), most, until, cut: false, missed: false, said: false }
    }

    /// For something to be put in this one later: as long, until the same time.
    pub fn aside(&self) -> Out {
        Out::new(self.most, self.until)
    }

    /// What another one, put together aside, has is in this one too, by now.
    pub fn joined(&mut self, aside: &Out) {
        self.cut |= aside.cut;
        self.missed |= aside.missed;
    }

    /// Some of the file could not be read: the rest is told all the same.
    pub fn miss(&mut self) {
        self.missed = true;
    }

    pub fn missed(&self) -> bool {
        self.missed
    }

    pub fn said(&self) -> bool {
        self.said
    }

    pub fn push(&mut self, s: &str) {
        self.said |= !s.trim().is_empty();
        self.put(s);
    }

    fn put(&mut self, s: &str) {
        let left = self.most - self.text.len();
        if s.len() > left {
            self.cut = true;
        }
        self.text.push_str(&s[..s.floor_char_boundary(left)]);
    }

    /// End the line, when something stands on it.
    pub fn line(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.put("\n");
        }
    }

    /// Take back a space at the end.
    pub fn close_up(&mut self) {
        if self.text.ends_with(' ') {
            self.text.pop();
        }
    }

    /// A line of its own over a page, a slide or a sheet.
    pub fn over(&mut self, what: &str) {
        self.line();
        self.put(&format!("--- {what} ---\n"));
    }

    /// Whether there is no point in going on: full, or out of time.
    pub fn full(&mut self) -> bool {
        self.cut |= Instant::now() >= self.until;
        self.cut
    }

    pub fn done(self) -> (String, bool) {
        (self.text.trim_end().to_string(), self.cut || self.missed)
    }
}
