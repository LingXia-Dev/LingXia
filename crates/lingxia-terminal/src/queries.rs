//! Questions about the terminal that `alacritty_terminal` leaves unanswered, and the reports a
//! program can turn on.

use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, CursorStyle, NamedColor};

/// `CSI ? 2031 h`: tell the program when the theme turns light or dark.
pub const COLOR_SCHEME_REPORTS: u16 = 2031;
/// `CSI ? 2048 h`: tell the program each new size in the stream, which signals cannot do in order.
pub const SIZE_REPORTS: u16 = 2048;
/// `CSI ? 5 h`: text and background change places.
pub const REVERSE_SCREEN: u16 = 5;
/// Older ways to the alternate screen than 1049, and to what 1049 does with the cursor.
pub const ALTERNATE_SCREEN: u16 = 47;
pub const CLEARED_ALTERNATE_SCREEN: u16 = 1047;
pub const SAVED_CURSOR: u16 = 1048;

/// A sequence the emulator drops, by what stands between `CSI` and its final byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// `CSI c`: what kind of terminal this is.
    Attributes,
    /// `CSI ? … ; 1 S`: the limits of Sixel pictures, 1 for colors and 2 for pixels.
    PictureLimits(u8),
    /// `CSI > q`: name and version.
    Version,
    /// `CSI 16 t`: the size of a cell in pixels.
    CellSize,
    /// `CSI ? 996 n`: light or dark.
    ColorScheme,
    /// Modes of ours turned on or off.
    SetModes { modes: Vec<u16>, on: bool },
    /// Whether a mode of ours is on.
    ModeState(u16),
    /// `DCS + q`: terminfo entries, their names in hex.
    Capabilities(Vec<String>),
    /// `DCS $ q`: a setting, by the sequence that would set it.
    Setting(String),
    /// `CSI 22 t`: puts the title aside.
    PushTitle,
    /// `CSI 23 t`: brings it back.
    PopTitle,
    /// `CSI > 4 ; … m`: xterm's `modifyOtherKeys`, by its level.
    ModifyOtherKeys(u8),
    /// `CSI ? 4 m`
    ModifyOtherKeysState,
    /// `CSI … m` with 21 for a double underline, which the emulator takes for the end of bold.
    /// Written the newer way.
    Pen(String),
    /// `CSI ! p`: back to the modes a program expects, with the screen and cursor left alone.
    SoftReset,
}

fn own_mode(mode: &[u8]) -> Option<u16> {
    match mode {
        b"2031" => Some(COLOR_SCHEME_REPORTS),
        b"2048" => Some(SIZE_REPORTS),
        b"5" => Some(REVERSE_SCREEN),
        b"47" => Some(ALTERNATE_SCREEN),
        b"1047" => Some(CLEARED_ALTERNATE_SCREEN),
        b"1048" => Some(SAVED_CURSOR),
        _ => None,
    }
}

/// Writes 21 among the parameters of `CSI … m` as `4:2`.
fn with_double_underline(csi: &[u8]) -> Option<String> {
    /// Longer ones come here cut short.
    const LONGEST: usize = 31;

    if csi.len() > LONGEST || !csi.windows(2).any(|pair| pair == b"21") {
        return None;
    }
    let text = std::str::from_utf8(csi).ok()?;
    let mut params: Vec<&str> = text.split(';').collect();
    let mut changed = false;
    let mut index = 0;
    while index < params.len() {
        index += match (params[index], params.get(index + 1)) {
            // The number of a color, or its parts.
            ("38" | "48" | "58", Some(&"5")) => 3,
            ("38" | "48" | "58", Some(&"2")) => 5,
            ("21", _) => {
                params[index] = "4:2";
                changed = true;
                1
            }
            _ => 1,
        };
    }
    changed.then(|| params.join(";"))
}

impl Request {
    pub fn parse_csi(csi: &[u8], last: u8) -> Option<Self> {
        match (csi, last) {
            (b"" | b"0", b'c') => Some(Self::Attributes),
            (_, b'S') => match csi
                .strip_prefix(b"?")?
                .split(|&byte| byte == b';')
                .collect::<Vec<_>>()[..]
            {
                // Read, or read the most there may be.
                [b"1", b"1" | b"4", ..] => Some(Self::PictureLimits(1)),
                [b"2", b"1" | b"4", ..] => Some(Self::PictureLimits(2)),
                _ => None,
            },
            (b">" | b">0", b'q') => Some(Self::Version),
            (b"?996", b'n') => Some(Self::ColorScheme),
            (b"!", b'p') => Some(Self::SoftReset),
            (b"?4", b'm') => Some(Self::ModifyOtherKeysState),
            (b">" | b">4" | b">4;", b'm') | (b">4", b'n') => Some(Self::ModifyOtherKeys(0)),
            ([b'>', b'4', b';', level @ b'0'..=b'3'], b'm') => {
                Some(Self::ModifyOtherKeys((level - b'0').min(2)))
            }
            (_, b'm') => with_double_underline(csi).map(Self::Pen),
            (_, b't') => match csi.split(|&byte| byte == b';').next() {
                Some(b"16") => Some(Self::CellSize),
                Some(b"22") => Some(Self::PushTitle),
                Some(b"23") => Some(Self::PopTitle),
                _ => None,
            },
            (_, b'h' | b'l') => {
                let modes: Vec<u16> = csi
                    .strip_prefix(b"?")?
                    .split(|&byte| byte == b';')
                    .filter_map(own_mode)
                    .collect();
                (!modes.is_empty()).then_some(Self::SetModes {
                    modes,
                    on: last == b'h',
                })
            }
            (_, b'p') => own_mode(csi.strip_prefix(b"?")?.strip_suffix(b"$")?).map(Self::ModeState),
            _ => None,
        }
    }

    pub fn parse_dcs(body: &[u8]) -> Option<Self> {
        let text = std::str::from_utf8(body).ok()?;
        if let Some(names) = text.strip_prefix("+q") {
            return Some(Self::Capabilities(
                names.split(';').map(str::to_owned).collect(),
            ));
        }
        text.strip_prefix("$q")
            .map(|setting| Self::Setting(setting.to_owned()))
    }

    /// The emulator would answer this one too, and wrongly, or keep titles without limit.
    pub fn is_ours_alone(&self) -> bool {
        matches!(
            self,
            Self::Attributes | Self::ModeState(_) | Self::PushTitle | Self::PopTitle | Self::Pen(_)
        )
    }
}

/// Answers one `DCS + q` name.
pub fn capability(name: &str) -> String {
    let value = decode_hex(name).and_then(|name| {
        Some(match name.as_str() {
            "TN" | "name" => "xterm-256color",
            "Co" | "colors" => "256",
            "RGB" => "8/8/8",
            // Styled and coloured underlines, and the clipboard.
            "Smulx" => "\x1b[4:%p1%dm",
            "Setulc" => "\x1b[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm",
            "Ms" => "\x1b]52;%p1%s;%p2%s\x1b\\",
            "Ss" => "\x1b[%p1%d q",
            "Se" => "\x1b[2 q",
            "Tc" => "",
            _ => return None,
        })
    });
    match value {
        Some("") => format!("\x1bP1+r{name}\x1b\\"),
        Some(value) => {
            let hex: String = value.bytes().map(|byte| format!("{byte:02X}")).collect();
            format!("\x1bP1+r{name}={hex}\x1b\\")
        }
        // The name is echoed only if it is one, for the answer is typed into the program.
        None if decode_hex(name).is_some() => format!("\x1bP0+r{name}\x1b\\"),
        None => "\x1bP0+r\x1b\\".to_string(),
    }
}

fn decode_hex(text: &str) -> Option<String> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    let bytes = text
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<u8>>>()?;
    String::from_utf8(bytes).ok()
}

pub struct Pen {
    pub flags: Flags,
    pub fg: Color,
    pub bg: Color,
    pub underline: Option<Color>,
}

/// Answers `DCS $ q`.
pub fn setting(name: &str, pen: &Pen, cursor: CursorStyle) -> String {
    let value = match name {
        "m" => pen_sgr(pen),
        " q" => {
            let shape = match cursor.shape {
                CursorShape::Underline => 3,
                CursorShape::Beam => 5,
                _ => 1,
            };
            (shape + u8::from(!cursor.blinking)).to_string()
        }
        _ => return "\x1bP0$r\x1b\\".to_string(),
    };
    format!("\x1bP1$r{value}{name}\x1b\\")
}

fn pen_sgr(pen: &Pen) -> String {
    let mut sgr = String::from("0");
    let underline = [
        (Flags::DOUBLE_UNDERLINE, "4:2"),
        (Flags::UNDERCURL, "4:3"),
        (Flags::DOTTED_UNDERLINE, "4:4"),
        (Flags::DASHED_UNDERLINE, "4:5"),
        (Flags::UNDERLINE, "4"),
    ];
    let styles = [
        (Flags::BOLD, "1"),
        (Flags::DIM, "2"),
        (Flags::ITALIC, "3"),
        (Flags::INVERSE, "7"),
        (Flags::HIDDEN, "8"),
        (Flags::STRIKEOUT, "9"),
    ];
    for (flag, code) in styles.into_iter().chain(underline) {
        if pen.flags.contains(flag) {
            sgr.push(';');
            sgr.push_str(code);
        }
    }
    for (color, base) in [(Some(pen.fg), 30), (Some(pen.bg), 40), (pen.underline, 50)] {
        let Some(color) = color else { continue };
        let extended = base + 8;
        let code = match color {
            Color::Spec(rgb) => format!("{extended}:2::{}:{}:{}", rgb.r, rgb.g, rgb.b),
            Color::Indexed(index) => format!("{extended}:5:{index}"),
            Color::Named(name) => match name as usize {
                index @ 0..=7 => (base + index).to_string(),
                index @ 8..=15 => (base + 60 + index - 8).to_string(),
                _ => continue,
            },
        };
        sgr.push(';');
        sgr.push_str(&code);
    }
    sgr
}

/// Whether a background is a dark one.
pub fn is_dark([r, g, b]: [u8; 3]) -> bool {
    2126 * u32::from(r) + 7152 * u32::from(g) + 722 * u32::from(b) < 10_000 * 128
}

pub fn color_scheme_report(background: [u8; 3]) -> String {
    format!("\x1b[?997;{}n", if is_dark(background) { 1 } else { 2 })
}

const _: () = assert!(NamedColor::Foreground as usize > 15);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_answer_in_hex() {
        assert_eq!(capability("436F"), "\x1bP1+r436F=323536\x1b\\");
        assert_eq!(capability("5463"), "\x1bP1+r5463\x1b\\");
        assert_eq!(capability("7878"), "\x1bP0+r7878\x1b\\");
        assert_eq!(capability("rm -rf\n"), "\x1bP0+r\x1b\\");
        assert_eq!(capability(""), "\x1bP0+r\x1b\\");
    }

    #[test]
    fn requests_are_told_from_the_emulators_own() {
        let csi = |csi: &str, last| Request::parse_csi(csi.as_bytes(), last);
        assert_eq!(csi(">0", b'q'), Some(Request::Version));
        // Sets the cursor style.
        assert_eq!(csi("2 ", b'q'), None);
        assert_eq!(csi("?1049", b'h'), None);
        assert_eq!(
            csi("?1004;2031", b'h'),
            Some(Request::SetModes {
                modes: vec![COLOR_SCHEME_REPORTS],
                on: true
            })
        );
        assert_eq!(csi("?2048$", b'p'), Some(Request::ModeState(SIZE_REPORTS)));
        assert_eq!(csi("?2026$", b'p'), None);
        assert_eq!(csi("!", b'p'), Some(Request::SoftReset));
        assert_eq!(
            Request::parse_dcs(b"$q q"),
            Some(Request::Setting(" q".to_string()))
        );
    }
}
