//! The link under a cell: a hyperlink the program declared (OSC 8), a URL in the text, or a name
//! that exists on this machine.
//!
//! A [`LinkProbe`] copies what is needed off the grid. Resolving it reads the filesystem, which a
//! dead network drive can stall for a long time, so that happens without the session's lock and
//! off the UI thread.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use crate::osc::local_file_url_path;
use crate::places::Place;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TerminalLinkTarget {
    Url {
        /// In lowercase.
        scheme: String,
        url: String,
    },
    /// An existing regular file on this machine.
    File {
        path: PathBuf,
        /// In lowercase, without the dot.
        extension: Option<String>,
        /// From a `:line[:column]` suffix.
        line: Option<u32>,
        column: Option<u32>,
    },
    /// An existing directory on this machine.
    Directory { path: PathBuf },
}

/// Part of a link on one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalLinkSpan {
    /// Absolute line (oldest scrollback line = 0).
    pub line: i64,
    pub start_col: u16,
    /// Exclusive.
    pub end_col: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerminalLink {
    pub target: TerminalLinkTarget,
    /// One per row the text covers, from the top.
    pub spans: Vec<TerminalLinkSpan>,
    /// The program declared the target (OSC 8), so the text may say something else.
    pub declared: bool,
}

impl TerminalLink {
    pub fn covers(&self, line: i64, col: u16) -> bool {
        self.spans
            .iter()
            .any(|span| span.line == line && (span.start_col..span.end_col).contains(&col))
    }
}

/// A character and the cell it is in.
#[derive(Debug, Clone, Copy)]
pub struct ProbeChar {
    pub ch: char,
    pub line: i64,
    pub col: u16,
    pub width: u8,
}

/// The text around a cell, with wrapped rows joined.
#[derive(Debug)]
pub struct LinkProbe {
    pub text: Vec<ProbeChar>,
    /// The character in the cell asked about.
    pub at: usize,
    /// The hyperlink that character belongs to, and its extent.
    pub declared: Option<(String, Range<usize>)>,
    /// Every place the text may have been printed from.
    pub places: Vec<Place>,
}

impl LinkProbe {
    /// Finds the link, reading the filesystem for names.
    pub fn resolve(&self) -> Option<TerminalLink> {
        if let Some((url, range)) = &self.declared {
            let target = self.url_target(url)?;
            return Some(self.link(target, range.clone(), true));
        }
        let text: Vec<char> = self.text.iter().map(|cell| cell.ch).collect();
        if let Some(range) = url_around(&text, self.at) {
            let url: String = text[range.clone()].iter().collect();
            let target = self.url_target(&url)?;
            return Some(self.link(target, range, false));
        }
        self.name(&text)
    }

    fn url_target(&self, url: &str) -> Option<TerminalLinkTarget> {
        let (scheme, _) = url.split_once(':')?;
        let scheme = scheme.to_ascii_lowercase();
        if !is_scheme(&scheme) {
            return None;
        }
        if scheme == "file" {
            if self.places.contains(&Place::Elsewhere) {
                return None;
            }
            let path = local_file_url_path(url)?;
            return existing(&normalize_path(Path::new(&path)), None, None);
        }
        Some(TerminalLinkTarget::Url {
            scheme,
            url: url.to_string(),
        })
    }

    fn name(&self, text: &[char]) -> Option<TerminalLink> {
        if self.places.contains(&Place::Elsewhere) {
            return None;
        }
        for candidate in candidates(text, self.at) {
            let mut found: Vec<TerminalLinkTarget> = self
                .paths(&candidate.path)
                .iter()
                .filter_map(|path| existing(path, candidate.line, candidate.column))
                .collect();
            found.dedup();
            match found.as_slice() {
                [] => {}
                [target] => {
                    return Some(self.link(target.clone(), candidate.range, false));
                }
                // The same name in both directories: which one was meant cannot be told, unless
                // the two are one directory under two names.
                [first, rest @ ..] => {
                    let real = |target: &TerminalLinkTarget| target.path()?.canonicalize().ok();
                    let expected = real(first)?;
                    return rest
                        .iter()
                        .all(|target| real(target).as_ref() == Some(&expected))
                        .then(|| self.link(first.clone(), candidate.range, false));
                }
            }
        }
        None
    }

    /// Where a name may point.
    fn paths(&self, name: &str) -> Vec<PathBuf> {
        let path = Path::new(name);
        if let Some(rest) = name.strip_prefix('~')
            && rest.starts_with(is_separator)
        {
            let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"));
            return home
                .map(|home| normalize_path(&Path::new(&home).join(&rest[1..])))
                .into_iter()
                .collect();
        }
        if path.is_absolute() {
            return vec![normalize_path(path)];
        }
        // A root without a drive, or a drive without a root, depends on more than a directory.
        if path.has_root() || matches!(path.components().next(), Some(Component::Prefix(_))) {
            return Vec::new();
        }
        self.places
            .iter()
            .map(|place| match place {
                Place::Here(dir) => Some(normalize_path(&dir.join(path))),
                Place::Unknown | Place::Elsewhere => None,
            })
            .collect::<Option<Vec<_>>>()
            .unwrap_or_default()
    }

    fn link(
        &self,
        target: TerminalLinkTarget,
        range: Range<usize>,
        declared: bool,
    ) -> TerminalLink {
        let mut spans: Vec<TerminalLinkSpan> = Vec::new();
        for cell in &self.text[range] {
            let end_col = cell.col + u16::from(cell.width);
            match spans.last_mut() {
                Some(span) if span.line == cell.line => span.end_col = span.end_col.max(end_col),
                _ => spans.push(TerminalLinkSpan {
                    line: cell.line,
                    start_col: cell.col,
                    end_col,
                }),
            }
        }
        TerminalLink {
            target,
            spans,
            declared,
        }
    }
}

impl TerminalLinkTarget {
    /// What to show before a click: the text of a link may name something else. Characters that
    /// draw nothing or reorder the rest are spelled out.
    pub fn label(&self) -> String {
        let text = match self {
            Self::Url { url, .. } => url.clone(),
            Self::File {
                path, line, column, ..
            } => {
                let mut text = path.display().to_string();
                for number in [line, column].into_iter().flatten() {
                    text.push_str(&format!(":{number}"));
                }
                text
            }
            Self::Directory { path } => path.display().to_string(),
        };
        let mut label = String::with_capacity(text.len());
        for ch in text.chars() {
            if ch.is_control() || is_invisible(ch) {
                label.extend(ch.escape_unicode());
            } else {
                label.push(ch);
            }
        }
        label
    }

    fn path(&self) -> Option<&Path> {
        match self {
            Self::Url { .. } => None,
            Self::File { path, .. } | Self::Directory { path } => Some(path),
        }
    }
}

fn existing(path: &Path, line: Option<u32>, column: Option<u32>) -> Option<TerminalLinkTarget> {
    if !may_probe(path) {
        return None;
    }
    let metadata = path.metadata().ok()?;
    let path = path.to_path_buf();
    if metadata.is_dir() {
        Some(TerminalLinkTarget::Directory { path })
    } else if metadata.is_file() {
        Some(TerminalLinkTarget::File {
            extension: path
                .extension()
                .map(|extension| extension.to_string_lossy().to_lowercase()),
            path,
            line,
            column,
        })
    } else {
        // Opening a pipe or a device can block or act.
        None
    }
}

/// Whether looking at a path has no effect beyond this machine: Windows signs in to the server a
/// UNC path names, and gives device names a meaning in every directory.
fn may_probe(path: &Path) -> bool {
    if !cfg!(windows) {
        return true;
    }
    path.components().all(|component| match component {
        Component::Prefix(prefix) => matches!(prefix.kind(), std::path::Prefix::Disk(_)),
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            !name.contains(':') && !is_device_name(&name)
        }
        _ => true,
    })
}

fn is_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = ["COM", "LPT"].iter().any(|device| {
        stem.strip_prefix(device)
            .is_some_and(|rest| rest.chars().count() == 1 && rest != "0")
    });
    numbered || ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
}

/// Zero-width characters and those that set the direction of the text around them.
fn is_invisible(ch: char) -> bool {
    matches!(
        ch,
        '\u{00ad}'
            | '\u{061c}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
    )
}

fn is_separator(ch: char) -> bool {
    ch == '/' || (cfg!(windows) && ch == '\\')
}

/// Two characters at least: one is a drive.
fn is_scheme(text: &str) -> bool {
    text.len() >= 2
        && text.starts_with(|ch: char| ch.is_ascii_alphabetic())
        && text.chars().all(is_scheme_char)
}

fn is_scheme_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '+' | '.' | '-')
}

/// Punctuation of Chinese and Japanese text, which is written without spaces around it.
fn is_wide_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '，' | '。'
            | '、'
            | '；'
            | '：'
            | '！'
            | '？'
            | '（'
            | '）'
            | '【'
            | '】'
            | '「'
            | '」'
            | '『'
            | '』'
            | '《'
            | '》'
            | '“'
            | '”'
            | '‘'
            | '’'
    )
}

/// The URL that includes `at`: any `scheme://`, or `mailto:`.
fn url_around(text: &[char], at: usize) -> Option<Range<usize>> {
    const AUTHORITY: [char; 3] = [':', '/', '/'];
    const MAILTO: [char; 7] = ['m', 'a', 'i', 'l', 't', 'o', ':'];

    let mut index = 0;
    while index < text.len() {
        let rest = &text[index..];
        let (start, body) = if rest.starts_with(&AUTHORITY) {
            let scheme = text[..index]
                .iter()
                .rev()
                .take_while(|ch| is_scheme_char(**ch))
                .count();
            let start = (index - scheme..index).find(|&start| text[start].is_ascii_alphabetic());
            match start {
                Some(start) if index - start >= 2 => (start, index + AUTHORITY.len()),
                _ => {
                    index += 1;
                    continue;
                }
            }
        } else if rest.starts_with(&MAILTO) && (index == 0 || !is_scheme_char(text[index - 1])) {
            (index, index + MAILTO.len())
        } else {
            index += 1;
            continue;
        };
        let end = url_end(text, start, body);
        if end > body && (start..end).contains(&at) {
            return Some(start..end);
        }
        index = end.max(body);
    }
    None
}

fn url_end(text: &[char], start: usize, body: usize) -> usize {
    let mut end = body
        + text[body..]
            .iter()
            .take_while(|ch| {
                !ch.is_whitespace()
                    && !matches!(ch, '<' | '>' | '"' | '\'' | '`' | '|')
                    && !is_wide_punctuation(**ch)
            })
            .count();
    while end > body {
        let count = |wanted: char| text[start..end].iter().filter(|ch| **ch == wanted).count();
        let trailing = match text[end - 1] {
            '.' | ',' | ';' | ':' | '!' | '?' | ']' | '}' => true,
            // Kept when the URL opened it, as Wikipedia's do.
            ')' => count(')') > count('('),
            _ => false,
        };
        if !trailing {
            break;
        }
        end -= 1;
    }
    end
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    range: Range<usize>,
    path: String,
    line: Option<u32>,
    column: Option<u32>,
}

/// What the text at `at` may name, the likeliest first. Only what exists becomes a link, so this
/// is generous; it is also short, as each costs a look at the disk.
fn candidates(text: &[char], at: usize) -> Vec<Candidate> {
    let mut out = Candidates {
        text,
        at,
        found: Vec::new(),
    };
    if let Some(range) = quoted_around(text, at) {
        out.add(range);
    }
    let words = words(text);
    // Names with spaces: up to four words, a single space apart.
    for count in (2..=4).rev() {
        for run in words.windows(count) {
            let single = run
                .windows(2)
                .all(|pair| pair[1].start - pair[0].end == 1 && text[pair[0].end] == ' ');
            if single {
                let range = run[0].start..run[count - 1].end;
                out.add(range.clone());
                out.add_unmarked(range);
            }
        }
    }
    if let Some(word) = words.iter().find(|word| word.contains(&at)) {
        out.add_variants(word.clone());
        // `--out=dist/a.js`, `[guide](docs/a.md)`, `见（README.md）`
        let part = run_around(text, at, |ch| {
            matches!(
                ch,
                '(' | ')' | '[' | ']' | '{' | '}' | ':' | ';' | ',' | '=' | '\''
            ) || is_wide_punctuation(ch)
        });
        if let Some(part) = part {
            let part = part.start.max(word.start)..part.end.min(word.end);
            if part != *word {
                out.add_variants(part);
            }
        }
    }
    out.found
}

struct Candidates<'a> {
    text: &'a [char],
    at: usize,
    found: Vec<Candidate>,
}

impl Candidates<'_> {
    fn add(&mut self, range: Range<usize>) {
        let path = self.text[range.clone()].iter().collect();
        self.push(range, path, None, None);
    }

    fn push(&mut self, range: Range<usize>, path: String, line: Option<u32>, column: Option<u32>) {
        const MAX_CHARS: usize = 1024;

        let names_something = path.chars().any(|ch| ch != '.' && !is_separator(ch));
        // `$ cd ../..` is no path, though its `..` would cancel the words before it.
        let cancels_words = path.contains(' ')
            && Path::new(&path)
                .components()
                .skip_while(|part| !matches!(part, Component::Normal(_)))
                .any(|part| part == Component::ParentDir);
        let candidate = Candidate {
            range,
            path,
            line,
            column,
        };
        if candidate.range.contains(&self.at)
            && candidate.range.len() <= MAX_CHARS
            && names_something
            && !cancels_words
            && !candidate.path.contains(char::is_control)
            && !self.found.contains(&candidate)
        {
            self.found.push(candidate);
        }
    }

    /// Without the mark `ls -F` puts after a name.
    fn add_unmarked(&mut self, range: Range<usize>) {
        if range.len() > 1 && matches!(self.text[range.end - 1], '*' | '@' | '=' | '|') {
            self.add(range.start..range.end - 1);
        }
    }

    fn add_variants(&mut self, range: Range<usize>) {
        self.add(range.clone());
        self.add_unmarked(range.clone());
        let trimmed = trim_punctuation(self.text, range);
        if trimmed.is_empty() {
            return;
        }
        self.add(trimmed.clone());
        let text: String = self.text[trimmed.clone()].iter().collect();
        let (path, position) = match split_position(&text) {
            Some((path, position)) => {
                let end = trimmed.start + position.end;
                self.push(
                    trimmed.start..end,
                    path.to_string(),
                    Some(position.line),
                    position.column,
                );
                (path, Some((end, position)))
            }
            None => (text.as_str(), None),
        };
        // The sides of a git diff.
        if let Some(path) = path.strip_prefix("a/").or_else(|| path.strip_prefix("b/")) {
            let (end, line, column) = match position {
                Some((end, position)) => (end, Some(position.line), position.column),
                None => (trimmed.end, None, None),
            };
            self.push(trimmed.start + 2..end, path.to_string(), line, column);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Position {
    line: u32,
    column: Option<u32>,
    /// Characters up to the end of the numbers.
    end: usize,
}

/// Splits `path:line[:column]`, whatever follows it: compilers and `grep -n` go on with `:`.
fn split_position(text: &str) -> Option<(&str, Position)> {
    let number = |from: usize| {
        let digits = text[from..].bytes().take_while(u8::is_ascii_digit).count();
        let end = from + digits;
        let ends = text[end..].is_empty() || text[end..].starts_with(':');
        let value = text[from..end].parse::<u32>().ok()?;
        ends.then_some((value, end))
    };
    text.match_indices(':').find_map(|(colon, _)| {
        if colon == 0 {
            return None;
        }
        let (line, mut end) = number(colon + 1)?;
        let column = text[end..]
            .starts_with(':')
            .then(|| number(end + 1))
            .flatten()
            .map(|(column, column_end)| {
                end = column_end;
                column
            });
        let position = Position {
            line,
            column,
            end: text[..end].chars().count(),
        };
        Some((&text[..colon], position))
    })
}

fn trim_punctuation(text: &[char], mut range: Range<usize>) -> Range<usize> {
    while !range.is_empty() && matches!(text[range.start], '(' | '[' | '{' | '\'' | ',') {
        range.start += 1;
    }
    while !range.is_empty()
        && matches!(
            text[range.end - 1],
            '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '\''
        )
    {
        range.end -= 1;
    }
    range
}

fn is_word_break(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '"' | '`' | '<' | '>')
}

fn words(text: &[char]) -> Vec<Range<usize>> {
    let mut words = Vec::new();
    let mut start = None;
    for (index, &ch) in text.iter().enumerate() {
        match (start, is_word_break(ch)) {
            (None, false) => start = Some(index),
            (Some(from), true) => {
                words.push(from..index);
                start = None;
            }
            _ => {}
        }
    }
    words.extend(start.map(|from| from..text.len()));
    words
}

/// The run around `at` that `stops` does not interrupt.
fn run_around(text: &[char], at: usize, stops: impl Fn(char) -> bool) -> Option<Range<usize>> {
    if stops(text[at]) {
        return None;
    }
    let before = text[..at]
        .iter()
        .rev()
        .take_while(|ch| !stops(**ch))
        .count();
    let after = text[at..].iter().take_while(|ch| !stops(**ch)).count();
    Some(at - before..at + after)
}

/// The inside of the quotes around `at`, which is how GNU `ls` prints a name with a space.
fn quoted_around(text: &[char], at: usize) -> Option<Range<usize>> {
    ['\'', '"', '`'].into_iter().find_map(|quote| {
        let mut open = None;
        for (index, _) in text.iter().enumerate().filter(|(_, ch)| **ch == quote) {
            match open.take() {
                // An apostrophe inside a word opens nothing.
                None if index == 0 || !text[index - 1].is_alphanumeric() => {
                    open = Some(index + 1);
                }
                None => {}
                Some(from) if (from..index).contains(&at) => return Some(from..index),
                Some(_) => {}
            }
        }
        None
    })
}

/// Resolves `.` and `..` by their spelling, and on Windows turns `/` into `\`.
pub fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A probe of one row, at the first character of `at`.
    fn probe(text: &str, at: &str, places: &[Place]) -> LinkProbe {
        let byte = text.find(at).expect("the text has it");
        LinkProbe {
            text: text
                .chars()
                .enumerate()
                .map(|(col, ch)| ProbeChar {
                    ch,
                    line: 0,
                    col: col as u16,
                    width: 1,
                })
                .collect(),
            at: text[..byte].chars().count(),
            declared: None,
            places: places.to_vec(),
        }
    }

    #[test]
    fn a_label_cannot_hide_where_a_link_goes() {
        let label = |url: &str| {
            TerminalLinkTarget::Url {
                scheme: "https".to_string(),
                url: url.to_string(),
            }
            .label()
        };
        assert_eq!(label("https://例え.jp/a%20b"), "https://例え.jp/a%20b");
        assert_eq!(
            label("https://a/\u{202e}cod.exe"),
            "https://a/\\u{202e}cod.exe"
        );
        assert_eq!(label("https://a\u{200b}b"), "https://a\\u{200b}b");
        let file = TerminalLinkTarget::File {
            path: "/src/说明.md".into(),
            extension: Some("md".to_string()),
            line: Some(12),
            column: Some(3),
        };
        assert_eq!(file.label(), "/src/说明.md:12:3");
    }

    fn url(text: &str, at: &str) -> Option<String> {
        match probe(text, at, &[]).resolve()?.target {
            TerminalLinkTarget::Url { url, .. } => Some(url),
            _ => None,
        }
    }

    /// A directory with these files, removed when dropped.
    struct Files(PathBuf);

    impl Files {
        fn new(name: &str, files: &[&str]) -> Self {
            let root = std::env::temp_dir().join(format!("lx-links-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            for file in files {
                let path = root.join(file);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "").unwrap();
            }
            Self(root)
        }

        fn place(&self) -> Place {
            Place::Here(self.0.clone())
        }

        /// The file found at `at`, relative to the root, with its position.
        fn find(&self, text: &str, at: &str) -> Option<(String, Option<u32>, Option<u32>)> {
            match probe(text, at, &[self.place()]).resolve()?.target {
                TerminalLinkTarget::File {
                    path, line, column, ..
                } => Some((self.relative(&path), line, column)),
                TerminalLinkTarget::Directory { path } => Some((self.relative(&path), None, None)),
                TerminalLinkTarget::Url { .. } => None,
            }
        }

        fn relative(&self, path: &Path) -> String {
            let path = path.strip_prefix(&self.0).unwrap();
            path.to_string_lossy().replace('\\', "/")
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_the_url_under_the_pointer() {
        let text = "see https://example.com/a?b=1, or (https://en.wikipedia.org/wiki/A_(b)).";
        assert_eq!(
            url(text, "example"),
            Some("https://example.com/a?b=1".into())
        );
        assert_eq!(
            url(text, "wikipedia"),
            Some("https://en.wikipedia.org/wiki/A_(b)".into())
        );
        assert_eq!(url(text, "see"), None);
        assert_eq!(
            url("write to mailto:a@b.c now", "a@"),
            Some("mailto:a@b.c".into())
        );
        assert_eq!(
            url("open vscode://file/x", "file"),
            Some("vscode://file/x".into())
        );
        assert_eq!(
            url("见https://a.com/b，谢谢", "a.com"),
            Some("https://a.com/b".into())
        );
        assert_eq!(url("C://x", "x"), None);
    }

    #[test]
    fn finds_the_names_ls_prints() {
        let files = Files::new(
            "ls",
            &[
                "README.md",
                "文档/说明.md",
                "My File.md",
                "src/a.rs",
                "run.sh",
            ],
        );
        let found = |text, at| files.find(text, at).map(|(path, ..)| path);
        assert_eq!(
            found("README.md  src  文档", "EAD"),
            Some("README.md".into())
        );
        assert_eq!(found("README.md  src  文档", "src"), Some("src".into()));
        assert_eq!(found("README.md  src  文档", "文"), Some("文档".into()));
        assert_eq!(found("文档/说明.md", "说"), Some("文档/说明.md".into()));
        assert_eq!(
            found("README.md My File.md src", "File"),
            Some("My File.md".into())
        );
        assert_eq!(
            found("README.md My File.md src", " F"),
            Some("My File.md".into())
        );
        assert_eq!(found("'My File.md'  src", "My"), Some("My File.md".into()));
        assert_eq!(found("run.sh*  src/", "run"), Some("run.sh".into()));
        assert_eq!(found("run.sh*  src/", "src"), Some("src".into()));
        assert_eq!(found("hello world", "hello"), None);
        assert_eq!(found(".  ..", "."), None);
        assert_eq!(found("$ cd src/../..", "cd"), None);
        assert_eq!(found("$ ls ../..", "ls"), None);
    }

    #[test]
    fn finds_names_inside_other_text() {
        let files = Files::new("text", &["src/a.rs", "app/[id]/page.tsx", "README.md"]);
        let a = |line, column| Some(("src/a.rs".to_string(), line, column));
        assert_eq!(
            files.find("src/a.rs:42:10: error", "a.rs"),
            a(Some(42), Some(10))
        );
        assert_eq!(files.find("src/a.rs:7:fn main", "src"), a(Some(7), None));
        assert_eq!(files.find("--> ./src/a.rs:3", "a.rs"), a(Some(3), None));
        assert_eq!(files.find("+++ b/src/a.rs", "src"), a(None, None));
        assert_eq!(files.find("at (src/a.rs).", "src"), a(None, None));
        assert_eq!(files.find("--file=src/a.rs", "src"), a(None, None));
        assert_eq!(files.find("看src/a.rs，再说", "看"), None);
        let page = files
            .find("app/[id]/page.tsx", "page")
            .map(|(path, ..)| path);
        assert_eq!(page, Some("app/[id]/page.tsx".into()));
        let readme = files.find("见（README.md）", "READ").map(|(path, ..)| path);
        assert_eq!(readme, Some("README.md".into()));
    }

    #[test]
    fn a_name_needs_a_known_directory_on_this_machine() {
        let files = Files::new("places", &["README.md"]);
        let other = Files::new("places-other", &["README.md"]);
        let empty = Files::new("places-empty", &["x"]);
        let resolve = |places: &[Place]| probe("README.md", "README", places).resolve();
        assert!(resolve(&[files.place()]).is_some());
        assert!(resolve(&[Place::Unknown]).is_none());
        assert!(resolve(&[Place::Unknown, files.place()]).is_none());
        assert!(resolve(&[Place::Elsewhere, files.place()]).is_none());
        // Printed from one of two directories: only one of them has it.
        assert!(resolve(&[empty.place(), files.place()]).is_some());
        assert!(resolve(&[other.place(), files.place()]).is_none());
        assert!(resolve(&[files.place(), files.place()]).is_some());

        let absolute = files.0.join("README.md");
        let absolute = absolute.to_string_lossy();
        assert!(
            probe(&absolute, "README", &[Place::Unknown])
                .resolve()
                .is_some()
        );
        assert!(
            probe(&absolute, "README", &[Place::Elsewhere])
                .resolve()
                .is_none()
        );
    }

    #[test]
    fn a_declared_link_is_what_the_program_says() {
        let files = Files::new("declared", &["a b.MD"]);
        let mut probe = probe("README.md rest", "README", &[files.place()]);
        let path = files.0.join("a%20b.MD");
        let path = path.to_string_lossy().replace('\\', "/");
        let slash = if path.starts_with('/') { "" } else { "/" };
        probe.declared = Some((format!("file://localhost{slash}{path}"), 0..9));
        let link = probe.resolve().expect("a link");
        assert!(link.declared);
        assert!(link.covers(0, 8) && !link.covers(0, 9));
        let TerminalLinkTarget::File {
            path, extension, ..
        } = link.target
        else {
            panic!("a file")
        };
        assert_eq!(files.relative(&path), "a b.MD");
        assert_eq!(extension.as_deref(), Some("md"));

        // What it declares is all there is, even if the text happens to name a file.
        probe.declared = Some(("file://no-such-host.invalid/README.md".into(), 0..9));
        assert_eq!(probe.resolve(), None);
    }

    #[test]
    fn device_names_are_not_files() {
        for name in ["NUL", "con.txt", "COM1", "lpt9.log"] {
            assert!(is_device_name(name), "{name}");
        }
        for name in ["console.md", "COM", "COM10", "nullable"] {
            assert!(!is_device_name(name), "{name}");
        }
    }

    #[test]
    fn normalizes_by_spelling() {
        let normal = |path: &str| normalize_path(Path::new(path));
        assert_eq!(normal("/a/./b/../c"), PathBuf::from("/a/c"));
        assert_eq!(normal("/../a"), PathBuf::from("/a"));
    }
}
