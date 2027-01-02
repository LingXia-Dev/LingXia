//! OSC and Kitty APC tapping plus semantic OSC parsing.
//!
//! `alacritty_terminal`'s vte parser dispatches only the OSC sequences it
//! understands internally (title, colors, hyperlink, clipboard); semantic
//! sequences like OSC 7/9/99/133/777 are silently dropped. This module
//! taps the raw byte stream alongside the parser so the crate can turn
//! those sequences into typed events for hosts.

use crate::keyboard::KeyboardRequest;
use crate::queries::Request;
use crate::{inline_file, sixel};

/// A completed OSC sequence located in a fed byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TappedOsc {
    /// Byte offset of the leading `ESC ]` within the current feed call;
    /// `0` when the sequence started in an earlier feed call.
    pub start: usize,
    /// Byte offset one past the terminator within the current feed call.
    pub end: usize,
    /// OSC body: the bytes between `ESC ]` and the BEL/ST terminator.
    pub body: Vec<u8>,
}

/// A completed control string that the shared engine handles alongside the
/// VT parser. Kitty bodies omit the leading G protocol discriminator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TappedControl {
    Osc(TappedOsc),
    KittyGraphics {
        start: usize,
        end: usize,
        body: Vec<u8>,
    },
    ClearScreen {
        start: usize,
        end: usize,
        /// ED parameter (`0`, `2`, or `3`, which is also ConPTY's clear-buffer marker).
        mode: u8,
        /// Full lines erased immediately before ConPTY's ED 3 marker.
        erased_lines: usize,
    },
    /// RIS: the screen and its history are gone.
    Reset {
        start: usize,
        end: usize,
    },
    Keyboard {
        start: usize,
        end: usize,
        request: KeyboardRequest,
    },
    Request {
        start: usize,
        end: usize,
        request: Request,
    },
    Sixel {
        start: usize,
        end: usize,
        body: Vec<u8>,
    },
    /// The end of a synchronized update (DEC 2026).
    SyncEnd {
        start: usize,
        end: usize,
    },
    /// Part of an OSC too long to be meant, to be kept from the emulator, which has no limit of
    /// its own. `first` is where the emulator must abandon what it has of it.
    Skipped {
        start: usize,
        end: usize,
        first: bool,
    },
}

impl TappedControl {
    /// Where the sequence is in the bytes of the feed call that completed it.
    pub fn span(&self) -> (usize, usize) {
        match self {
            Self::Osc(osc) => (osc.start, osc.end),
            Self::KittyGraphics { start, end, .. }
            | Self::ClearScreen { start, end, .. }
            | Self::Reset { start, end }
            | Self::Keyboard { start, end, .. }
            | Self::Request { start, end, .. }
            | Self::Sixel { start, end, .. }
            | Self::SyncEnd { start, end }
            | Self::Skipped { start, end, .. } => (*start, *end),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum TapState {
    #[default]
    Ground,
    Esc,
    Csi,
    Osc,
    OscEsc,
    OscSkipped,
    Apc,
    ApcEsc,
    Dcs,
    DcsEsc,
    String,
    StringEsc,
}

/// Incrementally scans terminal output for OSC and Kitty APC sequences.
///
/// Controls count only in their `ESC` form, as for the emulator: the bytes of the 8-bit forms are
/// also parts of UTF-8 text, such as Chinese.
///
/// Tracks CSI and DCS/SOS/PM/APC string states so `ESC ]` bytes inside
/// them are not misread as OSC starts. State persists across feed calls;
/// offsets in the emitted sequences are relative to the bytes of the
/// call that completed them.
#[derive(Default)]
pub struct OscTap {
    state: TapState,
    buffer: Vec<u8>,
    csi: Vec<u8>,
    linefeeds: Vec<usize>,
    erased_lines: usize,
    /// Length so far of the OSC being read, kept or not.
    osc_len: usize,
    /// Where this call's part of an `OscSkipped` starts, and whether that is its beginning.
    skipped_from: (usize, bool),
}

impl OscTap {
    /// Maximum control body retained; oversized sequences are dropped to
    /// bound memory when a peer floods the stream.
    const MAX_OSC_BODY: usize = 256 * 1024;
    /// Longer than the longest copy (OSC 52) we take, encoded.
    const MAX_OSC_LENGTH: usize = 8 * 1024 * 1024;
    const MAX_APC_BODY: usize = 96 * 1024 * 1024;
    /// Only pictures are longer than questions.
    const MAX_DCS_BODY: usize = 4096;
    const MAX_SIXEL_BODY: usize = 64 * 1024 * 1024;

    #[cfg(test)]
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<TappedOsc> {
        self.feed_controls(bytes)
            .into_iter()
            .filter_map(|control| match control {
                TappedControl::Osc(osc) => Some(osc),
                _ => None,
            })
            .collect()
    }

    pub fn feed_controls(&mut self, bytes: &[u8]) -> Vec<TappedControl> {
        let mut tapped = Vec::new();
        self.linefeeds.clear();
        self.skipped_from = (0, false);
        let mut start = 0_usize;
        for (index, &byte) in bytes.iter().enumerate() {
            if byte == b'\n'
                && matches!(self.state, TapState::Ground | TapState::Esc | TapState::Csi)
            {
                self.linefeeds.push(index);
            }
            if byte != b'\\'
                && matches!(
                    self.state,
                    TapState::OscEsc | TapState::ApcEsc | TapState::DcsEsc | TapState::StringEsc
                )
            {
                // Not the end but another sequence, for which the emulator drops this one.
                self.buffer.clear();
                start = index.saturating_sub(1);
                self.state = TapState::Esc;
            }
            match self.state {
                TapState::Ground => match byte {
                    0x1b => {
                        start = index;
                        self.state = TapState::Esc;
                    }
                    b'\r' | b'\n' => {}
                    _ => self.erased_lines = 0,
                },
                TapState::Esc => {
                    if byte == 0x1b {
                        start = index;
                    }
                    self.state = match byte {
                        b'[' => {
                            self.csi.clear();
                            TapState::Csi
                        }
                        b']' => {
                            self.buffer.clear();
                            self.osc_len = 0;
                            TapState::Osc
                        }
                        b'_' => {
                            self.buffer.clear();
                            TapState::Apc
                        }
                        b'P' => {
                            self.buffer.clear();
                            TapState::Dcs
                        }
                        b'X' | b'^' => TapState::String,
                        b'c' => {
                            let end = index + 1;
                            tapped.push(TappedControl::Reset { start, end });
                            TapState::Ground
                        }
                        0x1b => TapState::Esc,
                        _ => TapState::Ground,
                    };
                }
                TapState::Csi => {
                    if byte == 0x1b {
                        start = index;
                        self.state = TapState::Esc;
                    } else if (0x40..=0x7e).contains(&byte) {
                        let end = index + 1;
                        if byte == b'u'
                            && let Some(request) = KeyboardRequest::parse(&self.csi)
                        {
                            tapped.push(TappedControl::Keyboard {
                                start,
                                end,
                                request,
                            });
                        } else if let Some(request) = Request::parse_csi(&self.csi, byte) {
                            tapped.push(TappedControl::Request {
                                start,
                                end,
                                request,
                            });
                        } else if byte == b'l' && self.csi == b"?2026" {
                            tapped.push(TappedControl::SyncEnd { start, end });
                        }
                        let mode = match self.csi.as_slice() {
                            b"" | b"0" => 0,
                            b"2" => 2,
                            b"3" => 3,
                            _ => u8::MAX,
                        };
                        if byte == b'K' && mode == 0 {
                            self.erased_lines = self.erased_lines.saturating_add(1);
                        } else if byte == b'J' && matches!(mode, 0 | 2 | 3) {
                            tapped.push(TappedControl::ClearScreen {
                                start,
                                end: index + 1,
                                mode,
                                erased_lines: self.erased_lines,
                            });
                            self.erased_lines = 0;
                        } else if !(matches!(byte, b'H' | b'f')
                            || (matches!(byte, b'h' | b'l') && self.csi == b"?25"))
                        {
                            self.erased_lines = 0;
                        }
                        self.csi.clear();
                        self.state = TapState::Ground;
                    } else if self.csi.len() < 32 {
                        self.csi.push(byte);
                    }
                }
                TapState::Osc => match byte {
                    0x07 => {
                        self.end_osc(&mut tapped, start, index + 1);
                        self.state = TapState::Ground;
                    }
                    // Cancelled, as in the emulator.
                    0x18 | 0x1a => self.state = TapState::Ground,
                    0x1b => self.state = TapState::OscEsc,
                    _ => {
                        self.osc_len += 1;
                        if self.osc_len <= Self::MAX_OSC_BODY
                            || (self.osc_len <= Self::MAX_OSC_LENGTH && self.brings_file())
                        {
                            self.buffer.push(byte);
                        } else if self.osc_len > Self::MAX_OSC_LENGTH {
                            self.skipped_from = (index, true);
                            self.state = TapState::OscSkipped;
                        }
                    }
                },
                TapState::OscSkipped => {
                    let end = match byte {
                        0x07 | 0x18 | 0x1a => index + 1,
                        0x1b => index,
                        _ => continue,
                    };
                    let (from, first) = self.skipped_from;
                    tapped.push(TappedControl::Skipped {
                        start: from,
                        end,
                        first,
                    });
                    self.state = if byte == 0x1b {
                        start = index;
                        TapState::Esc
                    } else {
                        TapState::Ground
                    };
                }
                TapState::OscEsc => {
                    self.end_osc(&mut tapped, start, index + 1);
                    self.state = TapState::Ground;
                }
                TapState::Apc => match byte {
                    0x1b => self.state = TapState::ApcEsc,
                    _ => {
                        if self.buffer.len() >= Self::MAX_APC_BODY {
                            self.buffer.clear();
                            self.state = TapState::String;
                        } else {
                            self.buffer.push(byte);
                        }
                    }
                },
                TapState::ApcEsc => {
                    push_apc(&mut tapped, start, index + 1, &mut self.buffer);
                    self.state = TapState::Ground;
                }
                TapState::Dcs => match byte {
                    0x1b => self.state = TapState::DcsEsc,
                    // Cancelled, as in the emulator.
                    0x18 | 0x1a => self.state = TapState::Ground,
                    _ if self.buffer.len() >= Self::MAX_SIXEL_BODY
                        || (self.buffer.len() == Self::MAX_DCS_BODY
                            && !sixel::starts(&self.buffer)) =>
                    {
                        self.buffer.clear();
                        self.state = TapState::String;
                    }
                    _ => self.buffer.push(byte),
                },
                TapState::DcsEsc => {
                    if sixel::starts(&self.buffer) {
                        tapped.push(TappedControl::Sixel {
                            start,
                            end: index + 1,
                            body: std::mem::take(&mut self.buffer),
                        });
                    } else if let Some(request) = Request::parse_dcs(&self.buffer) {
                        tapped.push(TappedControl::Request {
                            start,
                            end: index + 1,
                            request,
                        });
                    }
                    self.state = TapState::Ground;
                }
                TapState::String => match byte {
                    // Cancelled, as in the emulator.
                    0x18 | 0x1a => self.state = TapState::Ground,
                    0x1b => self.state = TapState::StringEsc,
                    _ => {}
                },
                TapState::StringEsc => self.state = TapState::Ground,
            }
        }
        if self.state == TapState::OscSkipped {
            let (start, first) = self.skipped_from;
            tapped.push(TappedControl::Skipped {
                start,
                end: bytes.len(),
                first,
            });
        }
        tapped
    }

    fn brings_file(&self) -> bool {
        inline_file::PREFIXES
            .iter()
            .any(|prefix| self.buffer.starts_with(prefix))
    }

    fn end_osc(&mut self, tapped: &mut Vec<TappedControl>, start: usize, end: usize) {
        let body = std::mem::take(&mut self.buffer);
        if self.osc_len == body.len() {
            tapped.push(TappedControl::Osc(TappedOsc { start, end, body }));
        }
    }

    pub fn take_linefeeds(&mut self) -> Vec<usize> {
        std::mem::take(&mut self.linefeeds)
    }
}

fn push_apc(tapped: &mut Vec<TappedControl>, start: usize, end: usize, buffer: &mut Vec<u8>) {
    let body = std::mem::take(buffer);
    if let Some(body) = body.strip_prefix(b"G") {
        tapped.push(TappedControl::KittyGraphics {
            start,
            end,
            body: body.to_vec(),
        });
    }
}

/// Progress state from OSC 9;4 (ConEmu/Windows Terminal semantics).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OscProgress {
    Idle,
    Running { percent: Option<u8> },
    Paused { percent: Option<u8> },
    Failed,
}

/// Semantic interpretation of one OSC body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OscSemantic {
    /// OSC 7: current working directory (file:// URL), and whether it is a directory here
    /// rather than on another machine.
    Cwd {
        path: String,
        here: bool,
    },
    /// OSC 9;4: progress / task state.
    Progress(OscProgress),
    /// OSC 9 / 777: user-facing notification.
    Notification {
        title: Option<String>,
        body: String,
    },
    /// OSC 99: a piece of the notification `id`, whose text is not checked yet.
    NotificationPart {
        id: String,
        title: bool,
        text: Vec<u8>,
        last: bool,
    },
    /// OSC 133 A/B/C/D shell integration marks.
    PromptStart,
    InputStart {
        /// By the prompt for one more line of the same command (`k=s`).
        continued: bool,
    },
    OutputStart {
        command: Option<String>,
    },
    CommandFinished {
        exit_code: Option<i32>,
        command: Option<String>,
    },
}

/// A longer command line is not kept.
const COMMAND_LIMIT: usize = 16 * 1024;

/// Maximum bytes kept from a notification payload.
pub const NOTIFICATION_PAYLOAD_LIMIT: usize = 1024;

/// Interpret a tapped OSC body. Returns `None` for sequences without
/// crate-level semantics (title, colors, hyperlink, clipboard — those
/// are handled by the terminal emulator itself).
pub fn parse_osc(body: &[u8]) -> Option<OscSemantic> {
    let mut parts = body.split(|&b| b == b';');
    let code = parts.next()?;
    match code {
        b"7" => {
            // Shells send the path as it is, and `;` may be part of it.
            let url = std::str::from_utf8(body.get(2..)?).ok()?;
            let (path, here) = file_url_path(url)?;
            Some(OscSemantic::Cwd { path, here })
        }
        b"9" => {
            let first = parts.next()?;
            if first == b"9" {
                return reported_directory(body.get(b"9;9;".len()..)?);
            }
            if first == b"4" {
                let state = parse_u8(parts.next()?)?;
                let percent = parts.next().and_then(parse_u8).map(|p| p.min(100));
                let progress = match state {
                    0 => OscProgress::Idle,
                    1 => OscProgress::Running { percent },
                    2 => OscProgress::Failed,
                    3 => OscProgress::Running { percent: None },
                    4 => OscProgress::Paused { percent },
                    _ => return None,
                };
                Some(OscSemantic::Progress(progress))
            } else {
                // ConEmu's other commands, such as the directory some prompts report by `9;9`.
                if parts.next().is_some() && parse_u8(first).is_some() {
                    return None;
                }
                let body = sanitize_payload(body.get(2..)?)?;
                Some(OscSemantic::Notification { title: None, body })
            }
        }
        b"99" => {
            // Kitty notification: OSC 99 ; metadata ; payload.
            let metadata = parts.next()?;
            let payload = body.get(code.len() + metadata.len() + 2..)?;
            let field = |key: &[u8]| {
                metadata
                    .split(|&b| b == b':')
                    .find_map(|field| field.strip_prefix(key)?.strip_prefix(b"="))
            };
            let title = match field(b"p") {
                None | Some(b"title") => true,
                Some(b"body") => false,
                // Icons, buttons, queries and the like.
                Some(_) => return None,
            };
            let text = if field(b"e") == Some(b"1") {
                use base64::Engine as _;
                base64::engine::general_purpose::STANDARD_NO_PAD
                    .decode(payload.trim_ascii_end().split(|&b| b == b'=').next()?)
                    .ok()?
            } else {
                payload.to_vec()
            };
            Some(OscSemantic::NotificationPart {
                id: String::from_utf8_lossy(field(b"i").unwrap_or_default()).into_owned(),
                title,
                text,
                last: field(b"d") != Some(b"0"),
            })
        }
        b"777" => {
            // OSC 777 ; notify ; title ; body.
            match parts.next()? {
                b"notify" => {
                    let title = parts.next()?;
                    let rest = body.get(b"777;notify;".len() + title.len() + 1..);
                    let title = sanitize_payload(title)?;
                    let body = sanitize_payload(rest.unwrap_or_default())?;
                    Some(OscSemantic::Notification {
                        title: Some(title),
                        body,
                    })
                }
                _ => None,
            }
        }
        // VS Code's and iTerm2's.
        b"633" => reported_directory(body.strip_prefix(b"633;P;Cwd=")?),
        b"1337" => reported_directory(body.strip_prefix(b"1337;CurrentDir=")?),
        b"133" => match parts.next()? {
            b"A" => Some(OscSemantic::PromptStart),
            b"B" => Some(OscSemantic::InputStart {
                continued: parts.any(|part| part == b"k=s"),
            }),
            b"C" => {
                let command = parts.find_map(command_text);
                Some(OscSemantic::OutputStart { command })
            }
            b"D" => {
                let exit_code = parts.next().and_then(|raw| {
                    let raw = std::str::from_utf8(raw).ok()?;
                    raw.trim().parse::<i32>().ok()
                });
                let command = parts.find_map(command_text);
                Some(OscSemantic::CommandFinished { exit_code, command })
            }
            _ => None,
        },
        _ => None,
    }
}

fn command_text(part: &[u8]) -> Option<String> {
    let command = percent_decode(part.strip_prefix(b"cmdline_url=")?)?;
    let command = command.trim();
    (!command.is_empty() && command.len() <= COMMAND_LIMIT).then(|| command.to_string())
}

/// A directory given as a path, which says nothing of the machine it is on.
fn reported_directory(path: &[u8]) -> Option<OscSemantic> {
    let path = std::str::from_utf8(path).ok()?.trim_matches('"');
    let absolute = path.starts_with(['/', '\\']) || path.as_bytes().get(1) == Some(&b':');
    absolute.then(|| OscSemantic::Cwd {
        path: path.to_string(),
        here: true,
    })
}

/// The percent-decoded path in a `file://` URL, and whether it is on this machine.
fn file_url_path(url: &str) -> Option<(String, bool)> {
    let rest = url.strip_prefix("file://")?;
    let (host, path) = rest.split_at(rest.find('/')?);
    let path = percent_decode(path.as_bytes())?;
    // `/C:/work` names a drive path; its URL slash is not part of it.
    let path = match path.as_bytes() {
        [b'/', drive, b':', b'/' | b'\\', ..] | [b'/', drive, b':']
            if drive.is_ascii_alphabetic() =>
        {
            path[1..].to_string()
        }
        _ => path,
    };
    // On Windows only a drive path is here: WSL shares this machine's name but not its paths, and
    // merely looking at `//server/share` signs in to that server.
    let here =
        is_this_machine(host) && (cfg!(not(windows)) || path.as_bytes()[1..].starts_with(b":"));
    Some((path, here))
}

/// The path in a `file://` URL, if it names this machine.
pub fn local_file_url_path(url: &str) -> Option<String> {
    file_url_path(url).and_then(|(path, here)| here.then_some(path))
}

/// Compares only the first label: `mac` and `mac.local` are the same machine.
fn is_this_machine(host: &str) -> bool {
    let label = |name: &str| name.split('.').next().unwrap_or("").to_ascii_lowercase();
    host.is_empty()
        || host.eq_ignore_ascii_case("localhost")
        || host_name().is_some_and(|name| label(&name) == label(host))
}

#[cfg(unix)]
fn host_name() -> Option<String> {
    let mut buffer = [0_u8; 256];
    let status = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len()) };
    let end = buffer.iter().position(|&byte| byte == 0)?;
    (status == 0 && end > 0).then(|| String::from_utf8_lossy(&buffer[..end]).into_owned())
}

#[cfg(not(unix))]
fn host_name() -> Option<String> {
    std::env::var("COMPUTERNAME").ok()
}

/// Decodes `%XX`. A `%` that starts no escape stays: not every shell encodes its path.
pub fn percent_decode(bytes: &[u8]) -> Option<String> {
    let hex = |byte: Option<&u8>| byte.and_then(|&byte| char::from(byte).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let (Some(high), Some(low)) = (hex(bytes.get(index + 1)), hex(bytes.get(index + 2)))
        {
            out.push((high * 16 + low) as u8);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Sanitize a protocol payload destined for host UI: strip C0/C1
/// control characters and cap the length.
pub fn sanitize_payload(bytes: &[u8]) -> Option<String> {
    let bytes = &bytes[..bytes.len().min(NOTIFICATION_PAYLOAD_LIMIT * 4)];
    let text = String::from_utf8_lossy(bytes);
    let filtered: String = text
        .chars()
        .filter(|ch| !ch.is_control() || *ch == ' ')
        .take(NOTIFICATION_PAYLOAD_LIMIT)
        .collect();
    let trimmed = filtered.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

/// A notification that arrives in pieces.
#[derive(Debug, Default)]
pub struct PartialNotification {
    id: String,
    title: Vec<u8>,
    body: Vec<u8>,
}

impl PartialNotification {
    /// Adds a piece, and returns the title and body once it was the last.
    pub fn add(
        &mut self,
        id: String,
        title: bool,
        text: &[u8],
        last: bool,
    ) -> Option<(Option<String>, String)> {
        if self.id != id {
            *self = Self {
                id,
                ..Self::default()
            };
        }
        let part = if title {
            &mut self.title
        } else {
            &mut self.body
        };
        let room = (NOTIFICATION_PAYLOAD_LIMIT * 4).saturating_sub(part.len());
        part.extend_from_slice(&text[..text.len().min(room)]);
        if !last {
            return None;
        }
        let whole = std::mem::take(self);
        match (
            sanitize_payload(&whole.title),
            sanitize_payload(&whole.body),
        ) {
            (title, Some(body)) => Some((title, body)),
            (Some(title), None) => Some((None, title)),
            (None, None) => None,
        }
    }
}

fn parse_u8(bytes: &[u8]) -> Option<u8> {
    std::str::from_utf8(bytes).ok()?.trim().parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tap_all(chunks: &[&[u8]]) -> Vec<TappedOsc> {
        let mut tap = OscTap::default();
        let mut out = Vec::new();
        for chunk in chunks {
            out.extend(tap.feed(chunk));
        }
        out
    }

    #[test]
    fn taps_bel_and_st_terminated_osc() {
        let tapped = tap_all(&[b"plain \x1b]7;file:///tmp\x07 mid \x1b]133;A\x1b\\ end"]);
        assert_eq!(tapped.len(), 2);
        assert_eq!(tapped[0].body, b"7;file:///tmp");
        assert_eq!(tapped[0].start, 6);
        assert_eq!(tapped[1].body, b"133;A");
    }

    #[test]
    fn an_escape_ends_any_string_as_in_the_emulator() {
        for cut_off in [
            "\x1bPq#0",
            "\x1bXtext",
            "\x1b^text",
            "\x1b_Gtext",
            "\x1b[31;1m",
        ] {
            let whole = format!("{cut_off}\x1b]7;file:///tmp\x07");
            assert_eq!(tap_all(&[whole.as_bytes()]).len(), 1, "{cut_off:?}");
            let tapped = tap_all(&[cut_off.as_bytes(), b"\x1b", b"]7;file:///tmp\x07"]);
            assert_eq!(tapped.len(), 1, "{cut_off:?} in pieces");
        }
        assert!(tap_all(&[b"\x1bPq ]7;file:///nope\x07 \x1b\\"]).is_empty());
    }

    #[test]
    fn osc_spanning_feed_chunks_completes() {
        let tapped = tap_all(&[b"\x1b]133;", b"D;9\x07"]);
        assert_eq!(tapped.len(), 1);
        assert_eq!(
            parse_osc(&tapped[0].body),
            Some(OscSemantic::CommandFinished {
                exit_code: Some(9),
                command: None
            })
        );
    }

    #[test]
    fn drops_oversized_osc_body() {
        let mut bytes = b"\x1b]7;".to_vec();
        bytes.extend(std::iter::repeat_n(b'a', OscTap::MAX_OSC_BODY + 16));
        bytes.push(0x07);
        bytes.extend_from_slice(b"\x1b]7;file:///tmp\x07");
        let tapped = tap_all(&[&bytes]);
        // The one after it counts again.
        assert_eq!(tapped.len(), 1);
        assert_eq!(tapped[0].body, b"7;file:///tmp");
    }

    #[test]
    fn parses_the_other_ways_to_report_a_directory() {
        for (body, expected) in [
            (r#"9;9;"C:\a;b""#, r"C:\a;b"),
            ("633;P;Cwd=/tmp/a", "/tmp/a"),
            ("1337;CurrentDir=/tmp/a", "/tmp/a"),
        ] {
            assert_eq!(
                parse_osc(body.as_bytes()),
                Some(OscSemantic::Cwd {
                    path: expected.to_string(),
                    here: true
                }),
                "{body}"
            );
        }
        assert_eq!(parse_osc(b"1337;CurrentDir=~"), None);
        assert_eq!(parse_osc(b"1337;SetMark"), None);
    }

    #[test]
    fn parses_cwd_with_percent_decoding() {
        let path = |body: &[u8]| match parse_osc(body) {
            Some(OscSemantic::Cwd { path, .. }) => Some(path),
            _ => None,
        };
        for (body, expected) in [
            (&b"7;file://host/Users/a%20b/work"[..], "/Users/a b/work"),
            (b"7;file:///C:/work", "C:/work"),
            (b"7;file://localhost/C%3A%5CUsers%5Cdev", "C:\\Users\\dev"),
            (b"7;file:///tmp/100%/a;b", "/tmp/100%/a;b"),
            (b"7;file:///tmp/100%25", "/tmp/100%"),
        ] {
            assert_eq!(path(body).as_deref(), Some(expected));
        }
        assert_eq!(parse_osc(b"7;https://nope"), None);
    }

    #[test]
    fn a_file_url_on_another_machine_is_not_local() {
        let local = if cfg!(windows) { "/C:/work" } else { "/work" };
        let path = if cfg!(windows) { "C:/work" } else { "/work" };
        for host in ["", "localhost", &host_name().unwrap_or_default()] {
            let url = format!("file://{host}{local}");
            assert_eq!(local_file_url_path(&url).as_deref(), Some(path), "{url}");
        }
        let elsewhere = format!("file://no-such-host.invalid{local}");
        assert_eq!(local_file_url_path(&elsewhere), None);
        #[cfg(windows)]
        for url in ["file://localhost//server/share", "file:///home/dev"] {
            assert_eq!(local_file_url_path(url), None, "{url}");
        }
    }

    #[test]
    fn parses_progress_states() {
        assert_eq!(
            parse_osc(b"9;4;1;42"),
            Some(OscSemantic::Progress(OscProgress::Running {
                percent: Some(42)
            }))
        );
        assert_eq!(
            parse_osc(b"9;4;3;0"),
            Some(OscSemantic::Progress(OscProgress::Running {
                percent: None
            }))
        );
        assert_eq!(
            parse_osc(b"9;4;2;55"),
            Some(OscSemantic::Progress(OscProgress::Failed))
        );
        assert_eq!(
            parse_osc(b"9;4;0"),
            Some(OscSemantic::Progress(OscProgress::Idle))
        );
    }

    #[test]
    fn parses_notifications_sanitized() {
        assert_eq!(
            parse_osc(b"9;build done"),
            Some(OscSemantic::Notification {
                title: None,
                body: "build done".to_string()
            })
        );
        assert_eq!(
            parse_osc(b"777;notify;title;body text"),
            Some(OscSemantic::Notification {
                title: Some("title".to_string()),
                body: "body text".to_string()
            })
        );
        assert_eq!(
            parse_osc(b"9;a;b"),
            Some(OscSemantic::Notification {
                title: None,
                body: "a;b".to_string()
            })
        );
        assert_eq!(
            parse_osc(b"777;notify;title;one;two"),
            Some(OscSemantic::Notification {
                title: Some("title".to_string()),
                body: "one;two".to_string()
            })
        );
        // Not notifications but ConEmu's commands.
        assert_eq!(parse_osc(b"9;1;100"), None);
        // Control characters are stripped, empty payloads dropped.
        assert_eq!(
            parse_osc(b"9;a\x07b"),
            Some(OscSemantic::Notification {
                title: None,
                body: "ab".to_string()
            })
        );
        assert_eq!(parse_osc(b"9;\x01\x02"), None);
    }

    #[test]
    fn a_notification_arrives_in_pieces() {
        let mut partial = PartialNotification::default();
        let mut add = |body: &[u8]| match parse_osc(body) {
            Some(OscSemantic::NotificationPart {
                id,
                title,
                text,
                last,
            }) => partial.add(id, title, &text, last),
            other => panic!("{other:?}"),
        };
        assert_eq!(add(b"99;;Hello"), Some((None, "Hello".to_string())));
        assert_eq!(add(b"99;i=1:d=0;Build "), None);
        assert_eq!(add(b"99;i=1:d=0;done"), None);
        assert_eq!(
            add(b"99;i=1:p=body:e=1;YTtiCg=="),
            Some((Some("Build done".to_string()), "a;b".to_string()))
        );
        // One that never ended gives way to the next.
        assert_eq!(add(b"99;i=2:d=0;lost"), None);
        assert_eq!(add(b"99;i=3;new"), Some((None, "new".to_string())));
        assert_eq!(parse_osc(b"99;i=1:p=?;"), None);
        assert_eq!(parse_osc(b"99;i=1:p=icon;x"), None);
    }

    #[test]
    fn parses_semantic_marks() {
        assert_eq!(parse_osc(b"133;A"), Some(OscSemantic::PromptStart));
        assert_eq!(parse_osc(b"133;A;aid=x"), Some(OscSemantic::PromptStart));
        assert_eq!(
            parse_osc(b"133;B"),
            Some(OscSemantic::InputStart { continued: false })
        );
        assert_eq!(
            parse_osc(b"133;B;k=s"),
            Some(OscSemantic::InputStart { continued: true })
        );
        assert_eq!(
            parse_osc(b"133;C"),
            Some(OscSemantic::OutputStart { command: None })
        );
        assert_eq!(
            parse_osc(b"133;C;cmdline_url=echo a%3B b"),
            Some(OscSemantic::OutputStart {
                command: Some("echo a; b".to_string())
            })
        );
        assert_eq!(
            parse_osc(b"133;D;0"),
            Some(OscSemantic::CommandFinished {
                exit_code: Some(0),
                command: None
            })
        );
        assert_eq!(
            parse_osc(b"133;D"),
            Some(OscSemantic::CommandFinished {
                exit_code: None,
                command: None
            })
        );
        assert_eq!(
            parse_osc(b"133;D;1;cmdline_url=a%3B b"),
            Some(OscSemantic::CommandFinished {
                exit_code: Some(1),
                command: Some("a; b".to_string())
            })
        );
    }

    #[test]
    fn ignores_non_semantic_osc() {
        assert_eq!(parse_osc(b"0;title"), None);
        assert_eq!(parse_osc(b"8;;https://example.com"), None);
        assert_eq!(parse_osc(b"52;c;aGVsbG8="), None);
    }

    #[test]
    fn taps_kitty_apc_across_chunks_without_exposing_it_as_osc() {
        let mut tap = OscTap::default();
        assert!(tap.feed_controls(b"before\x1b_Gi=4,m=1;").is_empty());
        let controls = tap.feed_controls(b"AAAA\x1b\\after");
        assert_eq!(controls.len(), 1);
        assert!(matches!(
            &controls[0],
            TappedControl::KittyGraphics { body, .. } if body == b"i=4,m=1;AAAA"
        ));
    }

    #[test]
    fn taps_clear_screen_in_stream_order() {
        let mut tap = OscTap::default();
        let controls = tap.feed_controls(b"before\x1b[2Jafter\x1b[2J");

        assert_eq!(
            controls,
            vec![
                TappedControl::ClearScreen {
                    start: 6,
                    end: 10,
                    mode: 2,
                    erased_lines: 0,
                },
                TappedControl::ClearScreen {
                    start: 15,
                    end: 19,
                    mode: 2,
                    erased_lines: 0,
                },
            ]
        );
    }

    #[test]
    fn text_is_not_taken_for_a_control() {
        let mut tap = OscTap::default();
        // Together these hold every byte an 8-bit control could be.
        let text: String = ('\u{4e00}'..'\u{9fa5}').collect();
        for byte in 0x80..=0x9f {
            assert!(text.as_bytes().contains(&byte));
        }
        assert!(tap.feed_controls(text.as_bytes()).is_empty());
        let osc = |tap: &mut OscTap, body: &str| {
            let mut found = tap.feed(format!("\x1b]{body}\x07").as_bytes());
            assert_eq!(found.len(), 1);
            found.remove(0).body
        };
        for body in ["7;file:///日本/说明", "2;本"] {
            assert_eq!(osc(&mut tap, body), body.as_bytes());
        }
    }

    #[test]
    fn taps_clear_screen_across_chunks() {
        let mut tap = OscTap::default();
        assert!(tap.feed_controls(b"\x1b[").is_empty());
        assert_eq!(
            tap.feed_controls(b"2Jafter"),
            vec![TappedControl::ClearScreen {
                start: 0,
                end: 2,
                mode: 2,
                erased_lines: 0,
            }]
        );
    }

    #[test]
    fn taps_erase_to_end_and_history_and_ignores_other_modes() {
        let mut tap = OscTap::default();
        assert_eq!(
            tap.feed_controls(b"\x1b[J\x1b[0J\x1b[1J\x1b[3J\x1b[2K"),
            vec![
                TappedControl::ClearScreen {
                    start: 0,
                    end: 3,
                    mode: 0,
                    erased_lines: 0,
                },
                TappedControl::ClearScreen {
                    start: 3,
                    end: 7,
                    mode: 0,
                    erased_lines: 0,
                },
                TappedControl::ClearScreen {
                    start: 11,
                    end: 15,
                    mode: 3,
                    erased_lines: 0,
                },
            ]
        );
    }

    #[test]
    fn taps_conpty_console_clear_across_chunks() {
        let mut tap = OscTap::default();
        assert!(tap.feed_controls(b"\x1b[H\x1b[K\r\n\x1b[K\r\n").is_empty());
        assert_eq!(
            tap.feed_controls(b"\x1b[H\x1b[3J"),
            vec![TappedControl::ClearScreen {
                start: 3,
                end: 7,
                mode: 3,
                erased_lines: 2,
            }]
        );
    }
}
