//! Paste-risk classification.
//!
//! Pure functions hosts apply to clipboard text before writing it to a
//! PTY. The crate only classifies; confirmation UI and ask/allow/deny
//! policy belong to hosts.

use serde::Serialize;

/// Risk flags for text about to be pasted into a terminal.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteRisk {
    /// Newlines beyond a single trailing terminator: pasting would
    /// run multiple commands.
    pub multiline: bool,
    /// Ends with a line terminator: the last command would execute
    /// immediately on paste.
    pub trailing_newline: bool,
    /// C0/C1/DEL control characters other than tab/CR/LF — escape
    /// sequences and control bytes can smuggle arbitrary terminal
    /// behavior into a paste.
    pub control_chars: bool,
}

impl PasteRisk {
    /// Conservative default: any flag warrants a host confirmation.
    pub fn is_dangerous(&self) -> bool {
        self.multiline || self.trailing_newline || self.control_chars
    }
}

/// Classify clipboard text for paste risk.
pub fn classify_paste(text: &str) -> PasteRisk {
    let trailing_newline = text.ends_with('\n') || text.ends_with('\r');
    let body = if trailing_newline {
        text.trim_end_matches(['\n', '\r'])
    } else {
        text
    };
    let multiline = body.contains('\n') || body.contains('\r');
    let control_chars = text.chars().any(|ch| {
        let code = ch as u32;
        (code < 0x20 && !matches!(ch, '\t' | '\n' | '\r')) || (0x7f..=0x9f).contains(&code)
    });
    PasteRisk {
        multiline,
        trailing_newline,
        control_chars,
    }
}

/// The paths as `shell`, a program's name, reads them, for files dropped on a terminal. A space
/// follows, so more can.
pub fn quoted_paths(paths: &[String], shell: Option<&str>) -> String {
    let quoting = Quoting::of(shell);
    paths
        .iter()
        .map(|path| quoted_path(path, quoting) + " ")
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Quoting {
    Posix,
    PowerShell,
    Cmd,
}

impl Quoting {
    fn of(shell: Option<&str>) -> Self {
        let name = shell.map(str::to_ascii_lowercase);
        match name.as_deref().map(|name| name.trim_end_matches(".exe")) {
            Some("pwsh" | "powershell") => Self::PowerShell,
            Some("cmd") => Self::Cmd,
            None if cfg!(windows) => Self::Cmd,
            _ => Self::Posix,
        }
    }
}

fn quoted_path(path: &str, quoting: Quoting) -> String {
    let plain = |ch: char| {
        ch.is_alphanumeric()
            || "/._-+:@%".contains(ch)
            || (quoting != Quoting::Posix && "\\~".contains(ch))
    };
    if path.chars().all(plain) {
        return path.to_string();
    }
    match quoting {
        // No file name has one.
        Quoting::Cmd => format!("\"{path}\""),
        // Double quotes would fill in variables. A typographic quote ends the text as well.
        Quoting::PowerShell => {
            let mut quoted = String::from("'");
            for ch in path.chars() {
                quoted.push(ch);
                if matches!(ch, '\'' | '\u{2018}'..='\u{201b}') {
                    quoted.push(ch);
                }
            }
            quoted + "'"
        }
        Quoting::Posix => format!("'{}'", path.replace('\'', r"'\''")),
    }
}

/// The bytes a paste sends: line breaks become the carriage return Enter sends. A bracketed
/// paste is wrapped, and loses the control characters that could end the bracket early.
pub fn paste_payload(text: &str, bracketed: bool) -> String {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return text;
    }
    let text: String = text
        .chars()
        .filter(|ch| !ch.is_control() || matches!(ch, '\t' | '\r'))
        .collect();
    format!("\x1b[200~{text}\x1b[201~")
}

/// JSON variant of [`classify_paste`] for FFI hosts.
pub fn classify_paste_json(text: &str) -> String {
    serde_json::to_string(&classify_paste(text)).unwrap_or_else(|_| "{}".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_path_is_one_word_to_the_shell() {
        let unix = |path| quoted_path(path, Quoting::Posix);
        assert_eq!(unix("/tmp/a-b_c.txt"), "/tmp/a-b_c.txt");
        assert_eq!(unix("/tmp/文件"), "/tmp/文件");
        assert_eq!(unix("/tmp/it's $x"), r"'/tmp/it'\''s $x'");
        assert_eq!(unix("~x"), "'~x'");
        assert_eq!(unix(r"C:\a\b.txt"), r"'C:\a\b.txt'");
        let cmd = |path| quoted_path(path, Quoting::Cmd);
        assert_eq!(cmd(r"C:\a\b.txt"), r"C:\a\b.txt");
        assert_eq!(cmd(r"C:\$a b (1)"), "\"C:\\$a b (1)\"");
        let power_shell = |path| quoted_path(path, Quoting::PowerShell);
        assert_eq!(power_shell(r"C:\a\b.txt"), r"C:\a\b.txt");
        assert_eq!(power_shell(r"C:\$PID.txt"), r"'C:\$PID.txt'");
        assert_eq!(power_shell("C:\\it's ’x"), "'C:\\it''s ’’x'");
        assert_eq!(quoted_paths(&["a".into(), "b".into()], None), "a b ");
        let shell = |name| Quoting::of(Some(name));
        assert_eq!(shell("pwsh.exe"), Quoting::PowerShell);
        assert_eq!(shell("CMD.EXE"), Quoting::Cmd);
        assert_eq!(shell("bash.exe"), Quoting::Posix);
    }

    #[test]
    fn clean_single_line_is_safe() {
        let risk = classify_paste("git status");
        assert_eq!(risk, PasteRisk::default());
        assert!(!risk.is_dangerous());
        // Tabs are legitimate paste content.
        assert_eq!(classify_paste("a\tb"), PasteRisk::default());
    }

    #[test]
    fn trailing_newline_executes_immediately() {
        let risk = classify_paste("make install\n");
        assert!(risk.trailing_newline);
        assert!(!risk.multiline, "a lone trailing newline is one command");
        assert!(risk.is_dangerous());
    }

    #[test]
    fn embedded_newlines_are_multiline() {
        let risk = classify_paste("ls\nrm -rf build\n");
        assert!(risk.multiline);
        assert!(risk.trailing_newline);
        let risk = classify_paste("ls\r\nrm -rf build");
        assert!(risk.multiline);
        assert!(!risk.trailing_newline);
    }

    #[test]
    fn control_characters_are_flagged() {
        assert!(classify_paste("a\u{1b}[2jb").control_chars);
        assert!(classify_paste("a\u{7}b").control_chars);
        assert!(classify_paste("a\u{7f}b").control_chars);
        assert!(classify_paste("a\u{85}b").control_chars);
        assert!(!classify_paste("ok").control_chars);
    }

    #[test]
    fn a_bracketed_payload_cannot_close_its_own_bracket() {
        assert_eq!(
            paste_payload("a\x1b[201~\r\nrm\u{9b}\tb", true),
            "\x1b[200~a[201~\rrm\tb\x1b[201~"
        );
        assert_eq!(paste_payload("a\nb", false), "a\rb");
    }

    #[test]
    fn json_shape_is_camel_case_flags() {
        let json = classify_paste_json("a\nb\n");
        assert!(json.contains("\"multiline\":true"), "{json}");
        assert!(json.contains("\"trailingNewline\":true"), "{json}");
        assert!(json.contains("\"controlChars\":false"), "{json}");
    }
}
