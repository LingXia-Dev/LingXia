//! Selecting text with the keyboard: keys move a cursor over the screen and the history.

use std::ops::ControlFlow;

/// A line counted from the start of the session, and a column.
type Place = (i64, u16);

/// The text the cursor moves over.
pub trait Text {
    /// The first and the last line.
    fn lines(&self) -> (i64, i64);
    /// The first line in view, and how many there are.
    fn view(&self) -> (i64, i64);
    /// What each cell of a line shows; `None` in the second half of a wide character.
    fn cells(&self, line: i64) -> Vec<Option<char>>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Cells,
    Lines,
    Block,
}

/// How [`CopyMode::press`] ends the mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leave {
    Copy,
    Cancel,
}

/// What to show as selected; `end` is exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selected {
    pub start: Place,
    pub end: Place,
    pub block: bool,
}

#[derive(Debug, Clone)]
pub struct CopyMode {
    at: Place,
    /// The column to go back to after shorter lines.
    column: u16,
    from: Option<(Place, Shape)>,
}

impl CopyMode {
    pub fn new(at: Place) -> Self {
        Self {
            at,
            column: at.1,
            from: None,
        }
    }

    pub fn line(&self) -> i64 {
        self.at.0
    }

    /// `key` is a character, `ctrl+` and a letter, or a name such as `pageup`.
    pub fn press(&mut self, key: &str, text: &impl Text) -> ControlFlow<Leave> {
        let (first, last) = text.lines();
        let (top, rows) = text.view();
        self.at.0 = self.at.0.clamp(first, last);
        let (line, column) = self.at;
        let cells = text.cells(line);
        let filled = |cell: &Option<char>| kind(*cell) != Kind::Blank;
        match key {
            "escape" | "q" | "ctrl+c" => return ControlFlow::Break(Leave::Cancel),
            "y" | "enter" if self.from.is_some() => return ControlFlow::Break(Leave::Copy),
            "v" | "space" => self.select(Shape::Cells),
            "V" => self.select(Shape::Lines),
            "ctrl+v" => self.select(Shape::Block),
            "o" => {
                if let Some((from, _)) = self.from.as_mut() {
                    std::mem::swap(from, &mut self.at);
                    self.column = self.at.1;
                }
            }
            "h" | "left" => {
                let to = (0..column)
                    .rev()
                    .find(|&at| cells[usize::from(at)].is_some());
                self.go_to_column(to.unwrap_or(column));
            }
            "l" | "right" => {
                let after = usize::from(column) + 1;
                let to = (after..cells.len()).find(|&at| cells[at].is_some());
                self.go_to_column(to.map_or(column, |at| at as u16));
            }
            "0" | "home" => self.go_to_column(0),
            "^" => self.go_to_column(cells.iter().position(filled).unwrap_or(0) as u16),
            "$" | "end" => self.go_to_column(cells.iter().rposition(filled).unwrap_or(0) as u16),
            "w" => self.go_to_next_word(text, last),
            "b" | "e" => self.go_to_word_edge(key == "e", text, (first, last)),
            "j" | "down" => self.go_to_line(line + 1, text),
            "k" | "up" => self.go_to_line(line - 1, text),
            "ctrl+d" => self.go_to_line(line + rows / 2, text),
            "ctrl+u" => self.go_to_line(line - rows / 2, text),
            "ctrl+f" | "pagedown" => self.go_to_line(line + rows, text),
            "ctrl+b" | "pageup" => self.go_to_line(line - rows, text),
            "g" => self.go_to_line(first, text),
            "G" => {
                // The screen is mostly empty below a prompt near its top.
                let end = (last - rows..=last)
                    .rev()
                    .find(|&line| line >= first && text.cells(line).iter().any(filled));
                self.go_to_line(end.unwrap_or(last), text);
            }
            "H" => self.go_to_line(top, text),
            "M" => self.go_to_line(top + rows / 2, text),
            "L" => self.go_to_line(top + rows - 1, text),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    /// Without a selection, the cell of the cursor.
    pub fn selected(&self, text: &impl Text) -> Selected {
        let (from, shape) = self.from.unwrap_or((self.at, Shape::Cells));
        let after = |(line, column): Place| {
            let wide = text
                .cells(line)
                .get(usize::from(column) + 1)
                .is_some_and(Option::is_none);
            column + 1 + u16::from(wide)
        };
        let (start, end) = (from.min(self.at), from.max(self.at));
        match shape {
            Shape::Cells => Selected {
                start,
                end: (end.0, after(end)),
                block: false,
            },
            Shape::Lines => Selected {
                start: (start.0, 0),
                end: (end.0, text.cells(end.0).len() as u16),
                block: false,
            },
            Shape::Block => Selected {
                start: (start.0, from.1.min(self.at.1)),
                end: (end.0, after(from).max(after(self.at))),
                block: true,
            },
        }
    }

    /// The same key again ends the selection; another changes its shape.
    fn select(&mut self, shape: Shape) {
        self.from = match self.from {
            Some((_, current)) if current == shape => None,
            Some((from, _)) => Some((from, shape)),
            None => Some((self.at, shape)),
        };
    }

    fn go_to_column(&mut self, column: u16) {
        self.at.1 = column;
        self.column = column;
    }

    fn go_to_line(&mut self, line: i64, text: &impl Text) {
        let (first, last) = text.lines();
        let line = line.clamp(first, last);
        let cells = text.cells(line);
        let mut column = usize::from(self.column).min(cells.len().saturating_sub(1));
        if column > 0 && cells[column].is_none() {
            column -= 1;
        }
        self.at = (line, column as u16);
    }

    fn go_to_next_word(&mut self, text: &impl Text, last: i64) {
        let (line, column) = self.at;
        let cells = text.cells(line);
        let mut before = kind(cells[usize::from(column).min(cells.len() - 1)]);
        let mut from = usize::from(column) + 1;
        let mut cells = Some(cells);
        for line in line..=last.min(line + MOST_LINES) {
            let cells = cells.take().unwrap_or_else(|| text.cells(line));
            for (at, cell) in cells.iter().enumerate().skip(from) {
                if cell.is_none() {
                    continue;
                }
                let here = kind(*cell);
                if here != Kind::Blank && here != before {
                    self.at.0 = line;
                    self.go_to_column(at as u16);
                    return;
                }
                before = here;
            }
            (before, from) = (Kind::Blank, 0);
        }
    }

    /// To the end of a word ahead, or the start of one behind.
    fn go_to_word_edge(&mut self, ahead: bool, text: &impl Text, (first, last): (i64, i64)) {
        let (mut line, column) = self.at;
        let mut cells = text.cells(line);
        let mut at = Some(usize::from(column));
        for _ in 0..MOST_LINES {
            let step = |at: usize| {
                if ahead {
                    (at + 1..cells.len()).find(|&at| cells[at].is_some())
                } else {
                    (0..at).rev().find(|&at| cells[at].is_some())
                }
            };
            // The cell beside, then on over blanks, then to the far edge of the word.
            let mut next = match at {
                Some(at) => step(at),
                None if ahead => Some(0),
                None => (0..cells.len()).rev().find(|&at| cells[at].is_some()),
            };
            while let Some(here) = next.filter(|&here| kind(cells[here]) == Kind::Blank) {
                next = step(here);
            }
            if let Some(mut here) = next {
                while let Some(beside) =
                    step(here).filter(|&to| kind(cells[to]) == kind(cells[here]))
                {
                    here = beside;
                }
                self.at.0 = line;
                self.go_to_column(here as u16);
                return;
            }
            line += if ahead { 1 } else { -1 };
            if !(first..=last).contains(&line) {
                return;
            }
            cells = text.cells(line);
            at = None;
        }
    }
}

/// A word further away than this is not looked for.
const MOST_LINES: i64 = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Blank,
    Word,
    Other,
}

fn kind(cell: Option<char>) -> Kind {
    match cell {
        Some(ch) if is_in_word(ch) => Kind::Word,
        Some(ch) if !ch.is_whitespace() && ch != '\0' => Kind::Other,
        _ => Kind::Blank,
    }
}

/// Paths and URLs are words.
pub fn is_in_word(ch: char) -> bool {
    ch.is_alphanumeric() || "_-./\\~:?&=%+#@".contains(ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Page(&'static [&'static str]);

    impl Text for Page {
        fn lines(&self) -> (i64, i64) {
            (10, 9 + self.0.len() as i64)
        }

        fn view(&self) -> (i64, i64) {
            (10, 4)
        }

        fn cells(&self, line: i64) -> Vec<Option<char>> {
            let mut cells = Vec::new();
            for ch in self.0[(line - 10) as usize].chars() {
                cells.push(Some(ch));
                if !ch.is_ascii() {
                    cells.push(None);
                }
            }
            cells.resize(12, Some(' '));
            cells
        }
    }

    const PAGE: Page = Page(&["ls -la (x)", "", "字 end", "$", "", ""]);

    fn go(keys: &[&str]) -> CopyMode {
        let mut mode = CopyMode::new((10, 0));
        for key in keys {
            assert_eq!(mode.press(key, &PAGE), ControlFlow::Continue(()), "{key}");
        }
        mode
    }

    #[test]
    fn keys_move_over_words_lines_and_wide_characters() {
        for (keys, at) in [
            (&["w"][..], (10, 3)),
            (&["w", "w"], (10, 7)),
            (&["w", "w", "w"], (10, 8)),
            (&["$", "w"], (12, 0)),
            (&["e"], (10, 1)),
            (&["e", "e"], (10, 5)),
            (&["$", "e"], (12, 0)),
            (&["$", "b"], (10, 8)),
            (&["$", "w", "b"], (10, 9)),
            (&["b"], (10, 0)),
            (&["$", "w", "l"], (12, 2)),
            (&["$", "w", "l", "h"], (12, 0)),
            (&["l", "j", "j"], (12, 0)),
            (&["$", "j", "j", "k", "k"], (10, 9)),
            (&["G"], (13, 0)),
            (&["pagedown", "pagedown"], (15, 0)),
            (&["G", "g"], (10, 0)),
            (&["L", "H", "M"], (12, 0)),
            (&["unknown", "y"], (10, 0)),
        ] {
            assert_eq!(go(keys).at, at, "{keys:?}");
        }
    }

    #[test]
    fn a_selection_holds_both_of_its_ends() {
        let selected = |keys: &[&str]| {
            let selected = go(keys).selected(&PAGE);
            (selected.start, selected.end, selected.block)
        };
        assert_eq!(selected(&[]), ((10, 0), (10, 1), false));
        assert_eq!(selected(&["v", "e"]), ((10, 0), (10, 2), false));
        assert_eq!(selected(&["w", "v", "0"]), ((10, 0), (10, 4), false));
        assert_eq!(selected(&["w", "V", "j"]), ((10, 0), (11, 12), false));
        assert_eq!(
            selected(&["l", "ctrl+v", "j", "j"]),
            ((10, 0), (12, 2), true)
        );
        assert_eq!(selected(&["v", "j", "v"]), ((11, 0), (11, 1), false));
        assert_eq!(go(&["v", "e", "o"]).at, (10, 0));
    }

    #[test]
    fn enter_copies_what_is_selected_and_escape_leaves() {
        let mut mode = go(&["enter", "v"]);
        assert_eq!(mode.press("enter", &PAGE), ControlFlow::Break(Leave::Copy));
        assert_eq!(
            mode.press("escape", &PAGE),
            ControlFlow::Break(Leave::Cancel)
        );
    }
}
