//! Which directory the shell was in when each row was printed.
//!
//! `ls` prints bare names, so a name can only be found again in the directory it was printed
//! from, not the one the shell has moved to since.

use std::collections::VecDeque;
use std::path::PathBuf;

/// Where names in a stretch of output refer to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Place {
    /// Not known: before the first report, or inside tmux and the like.
    #[default]
    Unknown,
    /// Another machine, container or namespace: no path in it means anything here.
    Elsewhere,
    Here(PathBuf),
}

/// What the program in the foreground says about its output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Foreground {
    #[default]
    Local,
    /// Relays a shell on another machine.
    Remote,
    /// Shows shells of its own, whose directories are not the session's.
    Multiplexer,
}

impl Foreground {
    pub fn of(program: &str) -> Self {
        // Linux reports `tmux: client`.
        let name = program.split(':').next().unwrap_or("").to_ascii_lowercase();
        match name.strip_suffix(".exe").unwrap_or(&name) {
            "ssh" | "mosh" | "mosh-client" | "telnet" | "docker" | "podman" | "nerdctl"
            | "kubectl" | "wsl" => Self::Remote,
            "tmux" | "screen" | "zellij" => Self::Multiplexer,
            _ => Self::Local,
        }
    }
}

#[derive(Debug)]
struct Mark {
    /// The last row known to belong to the place before. The change happened between it and
    /// `line`, so the rows from here to there may belong to either.
    since: i64,
    line: i64,
    place: Place,
}

/// Changes of place, by lines numbered from the start of the session.
#[derive(Debug, Default)]
pub struct PlaceLog {
    marks: VecDeque<Mark>,
    /// Where the current place was last confirmed.
    seen: i64,
}

impl PlaceLog {
    const MAX_MARKS: usize = 4096;

    pub fn current(&self) -> &Place {
        self.marks
            .back()
            .map_or(&Place::Unknown, |mark| &mark.place)
    }

    /// Records where the session is while the cursor is on `line`. At a prompt, whatever was below
    /// it is gone; a program moving the cursor up may yet return.
    pub fn observe(&mut self, line: i64, place: Place, at_prompt: bool) {
        if at_prompt {
            self.erase_from(line);
        }
        if place != *self.current() {
            let since = self.take_from(line).min(self.seen);
            if place != *self.current() {
                self.marks.push_back(Mark { since, line, place });
                if self.marks.len() > Self::MAX_MARKS {
                    self.marks.pop_front();
                }
            }
        }
        self.seen = line;
    }

    /// The rows from `line` on are gone, and what is printed there next comes from the current
    /// place.
    pub fn erase_from(&mut self, line: i64) {
        let place = self.current().clone();
        let since = self.take_from(line);
        self.seen = self.seen.min(line);
        if place != *self.current() {
            self.marks.push_back(Mark { since, line, place });
        }
    }

    /// Removes the marks from `line` on, and returns the first row they left in doubt.
    fn take_from(&mut self, line: i64) -> i64 {
        let mut since = line;
        while let Some(mark) = self.marks.back()
            && mark.line >= line
        {
            since = since.min(mark.since);
            self.marks.pop_back();
        }
        since
    }

    /// Every place the row may have been printed from.
    pub fn at(&self, line: i64) -> Vec<Place> {
        let next = self.marks.partition_point(|mark| mark.line <= line);
        let before = match next.checked_sub(1) {
            Some(index) => self.marks[index].place.clone(),
            None => Place::Unknown,
        };
        let mut places = vec![before];
        places.extend(
            self.marks
                .range(next..)
                .take_while(|mark| mark.since <= line)
                .map(|mark| mark.place.clone()),
        );
        places
    }

    /// Forgets which rows are which, and starts again at `line` in the current place.
    pub fn restart(&mut self, line: i64) {
        let place = self.current().clone();
        self.marks.clear();
        self.seen = line;
        if place != Place::Unknown {
            self.marks.push_back(Mark {
                since: line,
                line,
                place,
            });
        }
    }

    /// Drops marks that only concern rows before `line`.
    pub fn forget_before(&mut self, line: i64) {
        while self.marks.get(1).is_some_and(|mark| mark.line <= line) {
            self.marks.pop_front();
        }
    }

    /// Moves every line to where `moved` says it now is.
    pub fn renumber(&mut self, mut moved: impl FnMut(i64) -> i64) {
        for mark in &mut self.marks {
            mark.since = moved(mark.since);
            mark.line = moved(mark.line);
        }
        self.seen = moved(self.seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn here(path: &str) -> Place {
        Place::Here(PathBuf::from(path))
    }

    #[test]
    fn a_row_keeps_the_place_it_was_printed_from() {
        let mut log = PlaceLog::default();
        log.observe(0, here("/a"), true);
        log.observe(5, here("/a"), true);
        // `cd /b` typed at the prompt on row 5; the next prompt is on row 6.
        log.observe(6, here("/b"), true);
        assert_eq!(log.at(3), [here("/a")]);
        assert_eq!(log.at(20), [here("/b")]);
        assert_eq!(*log.current(), here("/b"));
    }

    #[test]
    fn rows_between_two_reports_may_belong_to_either() {
        let mut log = PlaceLog::default();
        log.observe(0, here("/a"), true);
        // `cd /b && ls` prints rows 1 to 8 before anything reports the new directory.
        log.observe(9, here("/b"), true);
        assert_eq!(log.at(4), [here("/a"), here("/b")]);
        assert_eq!(log.at(9), [here("/b")]);
    }

    #[test]
    fn output_before_the_first_report_is_unknown() {
        let mut log = PlaceLog::default();
        assert_eq!(log.at(0), [Place::Unknown]);
        log.observe(4, here("/a"), false);
        assert_eq!(log.at(2), [Place::Unknown, here("/a")]);
    }

    #[test]
    fn a_prompt_above_old_rows_replaces_them() {
        let mut log = PlaceLog::default();
        log.observe(0, here("/a"), true);
        log.observe(10, here("/b"), true);
        // The console was cleared without its rows entering history.
        log.observe(0, here("/b"), true);
        assert_eq!(log.at(3), [here("/b")]);

        // A progress display moving up and down again replaces nothing.
        let mut log = PlaceLog::default();
        log.observe(0, here("/a"), true);
        log.observe(10, here("/b"), true);
        log.observe(4, here("/b"), false);
        assert_eq!(log.at(7), [here("/a"), here("/b")]);
        assert_eq!(log.at(12), [here("/b")]);
    }

    #[test]
    fn restarting_keeps_only_the_current_place() {
        let mut log = PlaceLog::default();
        log.observe(0, here("/a"), true);
        log.observe(10, here("/b"), true);
        log.restart(12);
        assert_eq!(log.at(11), [Place::Unknown]);
        assert_eq!(log.at(12), [here("/b")]);
    }

    #[test]
    fn recognises_programs_that_show_other_shells() {
        assert_eq!(Foreground::of("ssh"), Foreground::Remote);
        assert_eq!(Foreground::of("WSL.exe"), Foreground::Remote);
        assert_eq!(Foreground::of("tmux: client"), Foreground::Multiplexer);
        assert_eq!(Foreground::of("sshd-keygen"), Foreground::Local);
    }
}
