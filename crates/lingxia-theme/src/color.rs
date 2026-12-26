//! sRGB colors, WCAG contrast and OKLCH lightness moves.
//!
//! Transcendental maths goes through `libm`, so a pack resolves to the same bytes on every target.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::Role;
use crate::colorspace::{ColorSpace, Float, HueMethod, mix_float};

/// Straight-alpha sRGB color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rgba(pub [u8; 4]);

impl Rgba {
    /// `#rrggbb` or `#rrggbbaa`, the wire's hex; [`parse_color`] takes every CSS form.
    pub fn parse(text: &str) -> Option<Rgba> {
        let hex = text.strip_prefix('#')?;
        matches!(hex.len(), 6 | 8)
            .then(|| hex_digits(hex))
            .flatten()
            .map(Rgba)
    }

    pub fn hex(self) -> String {
        let [r, g, b, a] = self.0;
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }

    /// `#rrggbb` or `#aarrggbb`, as Android and ArkUI read a colour.
    pub fn argb_hex(self) -> String {
        let [r, g, b, a] = self.0;
        if a == 255 {
            self.hex()
        } else {
            format!("#{a:02x}{r:02x}{g:02x}{b:02x}")
        }
    }

    /// WCAG 2 relative luminance, ignoring alpha.
    pub fn luminance(self) -> f64 {
        let [r, g, b, _] = self.0.map(|channel| linear(f64::from(channel) / 255.0));
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    /// OKLab lightness and the two opponent axes.
    pub(crate) fn oklab(self) -> [f64; 3] {
        let [r, g, b, _] = self.0.map(|channel| linear(f64::from(channel) / 255.0));
        let l = libm::cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
        let m = libm::cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
        let s = libm::cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
        [
            0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        ]
    }

    pub fn oklch(self) -> Oklch {
        let [l, a, b] = self.oklab();
        Oklch {
            l,
            c: (a * a + b * b).sqrt(),
            h: libm::atan2(b, a).to_degrees().rem_euclid(360.0),
        }
    }
}

/// How far apart two colors look, alpha ignored: Euclidean in OKLab × 100, where about 2 is
/// a just-visible step.
pub fn distance(a: Rgba, b: Rgba) -> f64 {
    let (x, y) = (a.oklab(), b.oklab());
    let squares: f64 = (0..3)
        .map(|axis| (x[axis] - y[axis]) * (x[axis] - y[axis]))
        .sum();
    100.0 * squares.sqrt()
}

/// The cone a color-blind reader lacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cone {
    Red,
    Green,
}

impl Rgba {
    /// The color as a reader without `cone` sees it (Machado 2009, full severity, linear light).
    pub fn seen_without(self, cone: Cone) -> Rgba {
        let rows = match cone {
            Cone::Red => [
                [0.152286, 1.052583, -0.204868],
                [0.114503, 0.786281, 0.099216],
                [-0.003882, -0.048116, 1.051998],
            ],
            Cone::Green => [
                [0.367322, 0.860646, -0.227968],
                [0.280085, 0.672501, 0.047413],
                [-0.011820, 0.042940, 0.968881],
            ],
        };
        let [r, g, b, alpha] = self.0;
        let light = [r, g, b].map(|channel| linear(f64::from(channel) / 255.0));
        let seen = rows.map(|row| {
            let sum: f64 = (0..3).map(|i| row[i] * light[i]).sum();
            sum.clamp(0.0, 1.0)
        });
        pack(seen, alpha)
    }
}

/// `top` laid over the opaque `under` by its alpha, blended in sRGB as a renderer does.
pub fn over(top: Rgba, under: Rgba) -> Rgba {
    let alpha = f64::from(top.0[3]) / 255.0;
    let mix = |i: usize| {
        (f64::from(top.0[i]) * alpha + f64::from(under.0[i]) * (1.0 - alpha)).round() as u8
    };
    Rgba([mix(0), mix(1), mix(2), 255])
}

/// WCAG contrast ratio of two opaque colors, 1–21.
pub fn contrast(a: Rgba, b: Rgba) -> f64 {
    let (x, y) = (a.luminance(), b.luminance());
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// `ratio` as a message shows it, rounded down: a miss never reads as the ratio it misses.
pub fn ratio_text(ratio: f64) -> String {
    format!("{:.2}:1", (ratio * 100.0 + 1e-6).floor() / 100.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f64,
    pub c: f64,
    pub h: f64,
}

impl Oklch {
    /// The nearest in-gamut sRGB color, reducing chroma at fixed lightness and hue.
    pub fn rgba(self, alpha: u8) -> Rgba {
        let l = self.l.clamp(0.0, 1.0);
        let mut low = 0.0;
        let mut high = self.c.max(0.0);
        if let Some(rgb) = srgb(l, high, self.h) {
            return pack(rgb, alpha);
        }
        for _ in 0..24 {
            let mid = (low + high) / 2.0;
            if srgb(l, mid, self.h).is_some() {
                low = mid;
            } else {
                high = mid;
            }
        }
        pack(srgb(l, low, self.h).unwrap_or([l, l, l]), alpha)
    }
}

fn pack(rgb: [f64; 3], alpha: u8) -> Rgba {
    let [r, g, b] = rgb.map(|channel| (encode(channel) * 255.0).round().clamp(0.0, 255.0) as u8);
    Rgba([r, g, b, alpha])
}

fn srgb(l: f64, c: f64, h: f64) -> Option<[f64; 3]> {
    let (a, b) = (c * libm::cos(h.to_radians()), c * libm::sin(h.to_radians()));
    let cube = |value: f64| value * value * value;
    let l_ = cube(l + 0.3963377774 * a + 0.2158037573 * b);
    let m_ = cube(l - 0.1055613458 * a - 0.0638541728 * b);
    let s_ = cube(l - 0.0894841775 * a - 1.2914855480 * b);
    let rgb = [
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
    ];
    rgb.iter()
        .all(|channel| (-1e-4..=1.0001).contains(channel))
        .then(|| rgb.map(|channel| channel.clamp(0.0, 1.0)))
}

fn linear(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        libm::pow((channel + 0.055) / 1.055, 2.4)
    }
}

fn encode(channel: f64) -> f64 {
    if channel <= 0.0031308 {
        channel * 12.92
    } else {
        1.055 * libm::pow(channel, 1.0 / 2.4) - 0.055
    }
}

/// `foreground` moved in OKLCH lightness, away from `background`, until it reaches `ratio`.
pub fn ensure_contrast(foreground: Rgba, background: Rgba, ratio: f64) -> Rgba {
    if contrast(foreground, background) >= ratio {
        return foreground;
    }
    let walk = |darker: bool| {
        let mut color = foreground.oklch();
        for _ in 0..200 {
            color.l = (color.l + if darker { -0.005 } else { 0.005 }).clamp(0.0, 1.0);
            let candidate = color.rgba(foreground.0[3]);
            if contrast(candidate, background) >= ratio || color.l == 0.0 || color.l == 1.0 {
                return candidate;
            }
        }
        color.rgba(foreground.0[3])
    };
    let darker = background.luminance() > 0.18;
    let primary = walk(darker);
    if contrast(primary, background) >= ratio {
        return primary;
    }
    let opposite = walk(!darker);
    if contrast(opposite, background) > contrast(primary, background) {
        opposite
    } else {
        primary
    }
}

impl Serialize for Rgba {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.hex())
    }
}

/// A pack color is any fixed CSS color; a role or `light-dark()` would make the pack refer to itself.
impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        match parse_color(&text) {
            Ok(Color::Rgba(rgba)) => Ok(rgba),
            Ok(_) => Err(serde::de::Error::custom(format!(
                "a theme color is a fixed CSS color such as #365cdd or oklch(0.55 0.2 265), not {text}"
            ))),
            Err(ColorError::Invalid(why) | ColorError::Unsupported(why)) => {
                Err(serde::de::Error::custom(why))
            }
        }
    }
}

/// A parsed `<color>`: CSS Color 4/5 plus theme roles, `role/NN` and `app.<name>[/NN]`.
#[derive(Clone, Debug, PartialEq)]
pub enum Color {
    /// A fixed color, gamut-mapped to sRGB.
    Rgba(Rgba),
    /// A role at an alpha percent, 0–100.
    Role(Role, u8),
    /// An app color by name at an alpha percent.
    App(String, u8),
    LightDark(Box<Color>, Box<Color>),
    CurrentColor,
    /// A `color-mix()` resolved at paint because an operand follows the theme.
    Mix(Box<ColorMix>),
}

/// `color-mix(in space hue, a a_percent%, b b_percent%)`; percentages summing under 100 scale alpha.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorMix {
    pub space: ColorSpace,
    pub hue: HueMethod,
    pub a: Color,
    pub a_percent: f64,
    pub b: Color,
    pub b_percent: f64,
}

/// Why a color is refused: not CSS, or valid CSS this grammar leaves out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ColorError {
    Invalid(String),
    Unsupported(String),
}

impl fmt::Display for ColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (ColorError::Invalid(message) | ColorError::Unsupported(message)) = self;
        write!(f, "VIEW_COLOR: {message}")
    }
}

impl std::error::Error for ColorError {}

#[rustfmt::skip]
const NAMED: [(&str, u32); 148] = [
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("rebeccapurple", 0x663399),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

/// CSS system colors mean "the platform's color for this job", which in LingXia is the theme.
pub const SYSTEM_COLORS: [(&str, Role); 19] = [
    ("canvas", Role::Canvas),
    ("canvastext", Role::Text),
    ("accentcolor", Role::AccentSolid),
    ("accentcolortext", Role::OnAccentSolid),
    ("field", Role::Surface),
    ("fieldtext", Role::Text),
    ("graytext", Role::TextFaint),
    ("highlight", Role::Selection),
    ("highlighttext", Role::Text),
    ("linktext", Role::Accent),
    ("visitedtext", Role::Accent),
    ("activetext", Role::Accent),
    ("mark", Role::WarningSoft),
    ("marktext", Role::Text),
    ("buttonface", Role::NeutralSoft),
    ("buttontext", Role::Text),
    ("buttonborder", Role::LineStrong),
    ("selecteditem", Role::AccentSolid),
    ("selecteditemtext", Role::OnAccentSolid),
];

const DEPRECATED_SYSTEM: [&str; 23] = [
    "activeborder",
    "activecaption",
    "appworkspace",
    "background",
    "buttonhighlight",
    "buttonshadow",
    "captiontext",
    "inactiveborder",
    "inactivecaption",
    "inactivecaptiontext",
    "infobackground",
    "infotext",
    "menu",
    "menutext",
    "scrollbar",
    "threeddarkshadow",
    "threedface",
    "threedhighlight",
    "threedlightshadow",
    "threedshadow",
    "window",
    "windowframe",
    "windowtext",
];

const MATH_FUNCTIONS: [&str; 25] = [
    "calc", "min", "max", "clamp", "var", "env", "attr", "round", "mod", "rem", "abs", "sign",
    "sin", "cos", "tan", "pow", "sqrt", "exp", "log", "hypot", "atan2", "asin", "acos", "atan",
    "progress",
];

type Parsed<T> = Result<T, ColorError>;

fn invalid<T>(message: impl Into<String>) -> Parsed<T> {
    Err(ColorError::Invalid(message.into()))
}
fn unsupported<T>(message: impl Into<String>) -> Parsed<T> {
    Err(ColorError::Unsupported(message.into()))
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Ws,
    Ident(String, String),
    Func(String, String),
    Hash(String),
    Num {
        value: f64,
        unit: String,
        integer: bool,
    },
    Delim(char),
}

#[derive(Clone, Debug)]
struct Token {
    tok: Tok,
    at: usize,
    end: usize,
}

fn ident_start(c: u8) -> bool {
    c.is_ascii_alphabetic() || c == b'_'
}

fn number_len(s: &[u8]) -> Option<usize> {
    let mut i = usize::from(matches!(s.first(), Some(b'+' | b'-')));
    let int = s[i..].iter().take_while(|c| c.is_ascii_digit()).count();
    i += int;
    if s.get(i) == Some(&b'.') && s.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i += 1 + s[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
    } else if int == 0 {
        return None;
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        let sign = usize::from(matches!(s.get(i + 1), Some(b'+' | b'-')));
        let digits = s[(i + 1 + sign).min(s.len())..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if digits > 0 {
            i += 1 + sign + digits;
        }
    }
    Some(i)
}

fn ident_len(s: &[u8], dots: bool) -> Option<usize> {
    let dashes = s.iter().take(2).take_while(|c| **c == b'-').count();
    if !s.get(dashes).copied().is_some_and(ident_start) {
        return None;
    }
    Some(
        dashes
            + s[dashes..]
                .iter()
                .take_while(|c| {
                    c.is_ascii_alphanumeric() || **c == b'_' || **c == b'-' || (dots && **c == b'.')
                })
                .count(),
    )
}

fn tokenize(text: &str) -> Parsed<Vec<Token>> {
    let bytes = text.as_bytes();
    let mut tokens: Vec<Token> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        let c = rest[0];
        if c.is_ascii_whitespace() {
            if !matches!(tokens.last(), Some(Token { tok: Tok::Ws, .. })) {
                tokens.push(Token {
                    tok: Tok::Ws,
                    at: i,
                    end: i + 1,
                });
            }
            i += 1;
            continue;
        }
        if rest.starts_with(b"/*") {
            let Some(end) = text[i + 2..].find("*/") else {
                return invalid("an unclosed comment");
            };
            i += end + 4;
            continue;
        }
        if let Some(len) = number_len(rest) {
            let after = &rest[len..];
            let unit_len = if after.first() == Some(&b'%') {
                1
            } else {
                ident_len(after, false)
                    .filter(|_| after[0] != b'-' || after.len() > 1)
                    .unwrap_or(0)
            };
            let unit = text[i + len..i + len + unit_len].to_ascii_lowercase();
            let digits = &text[i..i + len];
            tokens.push(Token {
                tok: Tok::Num {
                    value: digits
                        .parse()
                        .map_err(|_| ColorError::Invalid(format!("{digits} is not a number")))?,
                    unit,
                    integer: digits.bytes().all(|b| b.is_ascii_digit()),
                },
                at: i,
                end: i + len + unit_len,
            });
            i += len + unit_len;
            continue;
        }
        if c == b'#' {
            let len = rest[1..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_' || **c == b'-')
                .count();
            tokens.push(Token {
                tok: Tok::Hash(text[i + 1..i + 1 + len].to_string()),
                at: i,
                end: i + 1 + len,
            });
            i += 1 + len;
            continue;
        }
        if let Some(len) = ident_len(rest, true) {
            let raw = text[i..i + len].to_string();
            let lower = raw.to_ascii_lowercase();
            let func = rest.get(len) == Some(&b'(');
            tokens.push(Token {
                tok: if func {
                    Tok::Func(lower, raw)
                } else {
                    Tok::Ident(lower, raw)
                },
                at: i,
                end: i + len,
            });
            i += len + usize::from(func);
            continue;
        }
        let ch = text[i..].chars().next().unwrap_or('?');
        tokens.push(Token {
            tok: Tok::Delim(ch),
            at: i,
            end: i + ch.len_utf8(),
        });
        i += ch.len_utf8();
    }
    Ok(tokens)
}

struct Cursor {
    tokens: Vec<Token>,
    i: usize,
}

impl Cursor {
    fn peek(&mut self) -> Option<&Token> {
        while matches!(self.tokens.get(self.i), Some(Token { tok: Tok::Ws, .. })) {
            self.i += 1;
        }
        self.tokens.get(self.i)
    }
    fn next(&mut self) -> Option<Token> {
        self.peek()?;
        self.i += 1;
        Some(self.tokens[self.i - 1].clone())
    }
    fn delim(&mut self) -> Option<char> {
        match self.next()?.tok {
            Tok::Delim(c) => Some(c),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
enum Value {
    Fixed(Float),
    Role(Role, u8),
    App(String, u8),
    Look(Box<Value>, Box<Value>),
    Current,
    Mix(Box<MixValue>),
}

#[derive(Clone, Debug)]
struct MixValue {
    space: ColorSpace,
    hue: HueMethod,
    a: Value,
    p: f64,
    b: Value,
    q: f64,
}

fn fixed(space: ColorSpace, c: [Option<f64>; 3], alpha: Option<f64>) -> Value {
    Value::Fixed(Float { space, c, alpha })
}

fn hex_digits(digits: &str) -> Option<[u8; 4]> {
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let nibble = |i: usize| u8::from_str_radix(&digits[i..i + 1], 16).ok();
    let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).ok();
    Some(match digits.len() {
        3 | 4 => {
            let alpha = if digits.len() == 4 {
                nibble(3)? * 17
            } else {
                255
            };
            [nibble(0)? * 17, nibble(1)? * 17, nibble(2)? * 17, alpha]
        }
        6 | 8 => [
            byte(0)?,
            byte(2)?,
            byte(4)?,
            if digits.len() == 8 { byte(6)? } else { 255 },
        ],
        _ => return None,
    })
}

fn hex_value(digits: &str) -> Parsed<Value> {
    match hex_digits(digits) {
        Some(rgba) => Ok(Value::Fixed(Float::from_rgba(Rgba(rgba)))),
        None => invalid(format!(
            "#{digits} is not a hex color; write #rgb, #rgba, #rrggbb or #rrggbbaa"
        )),
    }
}

fn levenshtein(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (row[j + 1] + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(x != *y));
            diagonal = above;
        }
    }
    row[b.len()]
}

/// The one of `names` that `word` was most likely meant to be, when one is close enough.
pub fn closest<'a>(word: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    names
        .map(|name| (name, levenshtein(word, &name.to_ascii_lowercase())))
        .min_by_key(|(_, score)| *score)
        .filter(|(_, score)| *score <= (word.len() / 3).max(1))
        .map(|(name, _)| name)
}

fn nearest(word: &str) -> String {
    let names = Role::ALL
        .iter()
        .filter(|role| role.authorable())
        .map(|role| role.name())
        .chain(NAMED.iter().map(|(name, _)| *name))
        .chain(["transparent", "currentColor"]);
    closest(word, names).map_or(String::new(), |best| format!("; did you mean '{best}'?"))
}

fn kebab(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

// `role/NN`: the slash and digits must touch the name, as Tailwind writes it.
fn alpha_suffix(cursor: &mut Cursor, name: &Token, raw: &str) -> Parsed<u8> {
    let slash = cursor.tokens.get(cursor.i);
    let Some(slash) = slash.filter(|t| t.tok == Tok::Delim('/') && t.at == name.end) else {
        return Ok(100);
    };
    let slash_end = slash.end;
    match cursor.tokens.get(cursor.i + 1) {
        Some(Token {
            tok:
                Tok::Num {
                    value,
                    unit,
                    integer: true,
                },
            at,
            ..
        }) if *at == slash_end && unit.is_empty() && *value <= 100.0 => {
            let value = *value as u8;
            cursor.i += 2;
            Ok(value)
        }
        _ => invalid(format!(
            "{raw}/… takes an alpha percent 0-100, as in {raw}/40"
        )),
    }
}

fn ident_value(cursor: &mut Cursor, token: &Token, word: &str, raw: &str) -> Parsed<Value> {
    match word {
        "currentcolor" => return Ok(Value::Current),
        "transparent" => return Ok(fixed(ColorSpace::Srgb, [Some(0.0); 3], Some(0.0))),
        _ => {}
    }
    if let Some(name) = word.strip_prefix("app.") {
        if !kebab(name) {
            return invalid(format!(
                "{raw} is not an app color name; app colors are kebab-case, as in app.trend-up"
            ));
        }
        return Ok(Value::App(
            name.to_string(),
            alpha_suffix(cursor, token, raw)?,
        ));
    }
    let role = SYSTEM_COLORS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, role)| *role)
        .or_else(|| Role::from_name(word).filter(|role| role.authorable()));
    if let Some(role) = role {
        return Ok(Value::Role(role, alpha_suffix(cursor, token, raw)?));
    }
    if Role::from_name(word).is_some_and(Role::host_only) {
        return unsupported(format!(
            "{word} belongs to the host's theme; leave the page's background out, and use 'surface' for what lies on it"
        ));
    }
    if let Some((_, hex)) = NAMED.iter().find(|(name, _)| *name == word) {
        let [_, r, g, b] = hex.to_be_bytes();
        return Ok(Value::Fixed(Float::from_rgba(Rgba([r, g, b, 255]))));
    }
    if DEPRECATED_SYSTEM.contains(&word) {
        return unsupported(format!(
            "{raw} is a deprecated CSS system color; use a role such as 'surface' or 'text'"
        ));
    }
    invalid(format!("'{raw}' is not a color{}", nearest(word)))
}

#[derive(Clone, Debug)]
enum Arg {
    Comma,
    Slash,
    Value(Token),
}

struct Args {
    items: Vec<Arg>,
    commas: usize,
    slash: Option<usize>,
}

fn function_args(cursor: &mut Cursor, name: &str) -> Parsed<Args> {
    let mut args = Args {
        items: Vec::new(),
        commas: 0,
        slash: None,
    };
    loop {
        let Some(token) = cursor.next() else {
            return invalid(format!("{name}() is not closed"));
        };
        match &token.tok {
            Tok::Delim(')') => break,
            Tok::Delim(',') => {
                args.commas += 1;
                args.items.push(Arg::Comma);
            }
            Tok::Delim('/') => {
                if args.slash.is_some() {
                    return invalid(format!("{name}() takes one '/'"));
                }
                args.slash = Some(args.items.len());
                args.items.push(Arg::Slash);
            }
            Tok::Func(f, raw) => {
                return if MATH_FUNCTIONS.contains(&f.as_str()) {
                    unsupported(format!(
                        "{f}() inside {name}() is not supported; write the number"
                    ))
                } else {
                    invalid(format!("{raw}() is not a {name}() argument"))
                };
            }
            Tok::Ident(word, _) if word == "from" && args.items.is_empty() => {
                return unsupported(
                    "relative color syntax (from …) is valid CSS but not supported; use a role with /NN for alpha, or color-mix()",
                );
            }
            Tok::Num { .. } | Tok::Ident(..) => args.items.push(Arg::Value(token)),
            _ => return invalid(format!("unexpected text in {name}()")),
        }
    }
    Ok(args)
}

struct Channels {
    legacy: bool,
    values: Vec<Token>,
    alpha: Option<Token>,
}

fn channels(name: &str, args: &Args, legacy_allowed: bool) -> Parsed<Channels> {
    let value = |arg: &Arg| match arg {
        Arg::Value(token) => Some(token.clone()),
        _ => None,
    };
    if args.commas > 0 {
        if !legacy_allowed {
            return invalid(format!("{name}() separates values with spaces, not commas"));
        }
        if args.slash.is_some() {
            return invalid(format!(
                "{name}() with commas takes alpha as a fourth value, not after '/'"
            ));
        }
        let items = &args.items;
        let shaped = items.len() % 2 == 1
            && items
                .iter()
                .enumerate()
                .all(|(i, arg)| (i % 2 == 1) == matches!(arg, Arg::Comma));
        let values: Vec<Token> = items.iter().filter_map(value).collect();
        if !shaped || !(3..=4).contains(&values.len()) {
            return invalid(format!(
                "{name}() with commas takes three values and an optional alpha, comma-separated"
            ));
        }
        if values.iter().any(|t| matches!(t.tok, Tok::Ident(..))) {
            return invalid(format!("{name}() with commas does not take 'none'"));
        }
        return Ok(Channels {
            legacy: true,
            alpha: values.get(3).cloned(),
            values: values[..3].to_vec(),
        });
    }
    let split = args.slash.unwrap_or(args.items.len());
    let values: Vec<Token> = args.items[..split].iter().filter_map(value).collect();
    let alpha: Vec<Token> = args.items[(split + 1).min(args.items.len())..]
        .iter()
        .filter_map(value)
        .collect();
    if values.len() != 3 || (args.slash.is_some() && alpha.len() != 1) {
        return invalid(format!(
            "{name}() takes three values and an optional '/ alpha'"
        ));
    }
    Ok(Channels {
        legacy: false,
        values,
        alpha: alpha.into_iter().next(),
    })
}

#[derive(Clone, Copy)]
struct Accepts {
    percent: Option<f64>,
    number: Option<f64>,
    angle: bool,
    none: bool,
}

const fn accepts(percent: Option<f64>, number: Option<f64>) -> Accepts {
    Accepts {
        percent,
        number,
        angle: false,
        none: true,
    }
}

fn angle_degrees(unit: &str) -> Option<f64> {
    Some(match unit {
        "deg" => 1.0,
        "grad" => 0.9,
        "rad" => 180.0 / std::f64::consts::PI,
        "turn" => 360.0,
        _ => return None,
    })
}

fn component(token: &Token, name: &str, accepts: Accepts) -> Parsed<Option<f64>> {
    match &token.tok {
        Tok::Ident(word, _) if word == "none" && accepts.none => Ok(None),
        Tok::Num { value, unit, .. } if unit == "%" => match accepts.percent {
            Some(scale) => Ok(Some(value / 100.0 * scale)),
            None => invalid(format!("{name}() does not take a percentage here")),
        },
        Tok::Num { value, unit, .. } if unit.is_empty() => match accepts.number {
            Some(scale) => Ok(Some(value * scale)),
            None => invalid(format!("{name}() needs a percentage here")),
        },
        Tok::Num { value, unit, .. } => match angle_degrees(unit).filter(|_| accepts.angle) {
            Some(scale) => Ok(Some(value * scale)),
            None => invalid(format!("{name}() does not take {value}{unit}")),
        },
        Tok::Ident(_, raw) | Tok::Func(_, raw) => {
            invalid(format!("'{raw}' is not a {name}() value"))
        }
        _ => invalid(format!("unexpected text in {name}()")),
    }
}

fn alpha_of(token: Option<&Token>, name: &str, legacy: bool) -> Parsed<Option<f64>> {
    let Some(token) = token else {
        return Ok(Some(1.0));
    };
    let mut accept = accepts(Some(1.0), Some(1.0));
    accept.none = !legacy;
    Ok(component(token, name, accept)?.map(|v| v.clamp(0.0, 1.0)))
}

fn clamp(v: Option<f64>, lo: f64, hi: f64) -> Option<f64> {
    v.map(|v| v.clamp(lo, hi))
}

fn color_function(cursor: &mut Cursor, name: &str) -> Parsed<Value> {
    let args = function_args(cursor, name)?;
    match name {
        "rgb" | "rgba" => {
            let ch = channels(name, &args, true)?;
            if ch.legacy {
                let unit = |t: &Token| match &t.tok {
                    Tok::Num { unit, .. } => unit.clone(),
                    _ => String::new(),
                };
                if ch.values.iter().any(|t| unit(t) != unit(&ch.values[0])) {
                    return invalid(format!(
                        "{name}() with commas takes three numbers or three percentages"
                    ));
                }
            }
            let mut accept = accepts(Some(1.0), Some(1.0 / 255.0));
            accept.none = !ch.legacy;
            let mut c = [None; 3];
            for (slot, token) in c.iter_mut().zip(&ch.values) {
                *slot = clamp(component(token, name, accept)?, 0.0, 1.0);
            }
            Ok(fixed(
                ColorSpace::Srgb,
                c,
                alpha_of(ch.alpha.as_ref(), name, ch.legacy)?,
            ))
        }
        "hsl" | "hsla" | "hwb" => {
            let ch = channels(name, &args, name != "hwb")?;
            let hue = component(
                &ch.values[0],
                name,
                Accepts {
                    percent: None,
                    number: Some(1.0),
                    angle: true,
                    none: !ch.legacy,
                },
            )?;
            let accept = Accepts {
                percent: Some(1.0),
                number: (!ch.legacy).then_some(0.01),
                angle: false,
                none: !ch.legacy,
            };
            let x = component(&ch.values[1], name, accept)?;
            let y = component(&ch.values[2], name, accept)?;
            let space = if name == "hwb" {
                ColorSpace::Hwb
            } else {
                ColorSpace::Hsl
            };
            let x = if space == ColorSpace::Hsl {
                x.map(|s| s.max(0.0))
            } else {
                x
            };
            Ok(fixed(
                space,
                [hue, x, y],
                alpha_of(ch.alpha.as_ref(), name, ch.legacy)?,
            ))
        }
        "lab" | "oklab" | "lch" | "oklch" => {
            let ch = channels(name, &args, false)?;
            let cie = name == "lab" || name == "lch";
            let (l_max, ab, chroma) = if cie {
                (100.0, 125.0, 150.0)
            } else {
                (1.0, 0.4, 0.4)
            };
            let l = clamp(
                component(&ch.values[0], name, accepts(Some(l_max), Some(1.0)))?,
                0.0,
                l_max,
            );
            let polar = name.ends_with("ch");
            let c = if polar {
                [
                    l,
                    component(&ch.values[1], name, accepts(Some(chroma), Some(1.0)))?
                        .map(|c| c.max(0.0)),
                    component(
                        &ch.values[2],
                        name,
                        Accepts {
                            percent: None,
                            number: Some(1.0),
                            angle: true,
                            none: true,
                        },
                    )?,
                ]
            } else {
                [
                    l,
                    component(&ch.values[1], name, accepts(Some(ab), Some(1.0)))?,
                    component(&ch.values[2], name, accepts(Some(ab), Some(1.0)))?,
                ]
            };
            let space = ColorSpace::from_name(name).unwrap_or(ColorSpace::Lab);
            Ok(fixed(space, c, alpha_of(ch.alpha.as_ref(), name, false)?))
        }
        _ => {
            let Some(Arg::Value(Token {
                tok: Tok::Ident(word, raw),
                ..
            })) = args.items.first()
            else {
                return invalid("color() names a color space first, as in color(display-p3 1 0 0)");
            };
            let Some(space) = ColorSpace::from_name(word).filter(|space| space.predefined()) else {
                return if word.starts_with("--") {
                    unsupported(format!(
                        "color({raw} …) needs @color-profile, which is not supported"
                    ))
                } else {
                    invalid(format!(
                        "{raw} is not a color() space; use srgb, srgb-linear, display-p3, a98-rgb, prophoto-rgb, rec2020, xyz, xyz-d50 or xyz-d65"
                    ))
                };
            };
            let rest = Args {
                items: args.items[1..].to_vec(),
                commas: args.commas,
                slash: args.slash.map(|s| s.saturating_sub(1)),
            };
            let ch = channels("color", &rest, false)?;
            let mut c = [None; 3];
            for (slot, token) in c.iter_mut().zip(&ch.values) {
                *slot = component(token, "color", accepts(Some(1.0), Some(1.0)))?;
            }
            Ok(fixed(
                space,
                c,
                alpha_of(ch.alpha.as_ref(), "color", false)?,
            ))
        }
    }
}

fn operand(cursor: &mut Cursor, place: &str) -> Parsed<Value> {
    let value = color_at(cursor)?;
    if matches!(value, Value::Current) {
        return unsupported(format!(
            "currentColor inside {place} is valid CSS but not supported"
        ));
    }
    Ok(value)
}

// A light-dark() inside one side of another collapses to that side.
fn side(value: Value, dark: bool) -> Value {
    match value {
        Value::Look(light, dark_side) => *if dark { dark_side } else { light },
        other => other,
    }
}

fn pick_sides(value: Value, dark: bool) -> Parsed<Value> {
    match value {
        Value::Mix(mix) => {
            let MixValue {
                space,
                hue,
                a,
                p,
                b,
                q,
            } = *mix;
            mix_value(space, hue, side(a, dark), p, side(b, dark), q)
        }
        other => Ok(other),
    }
}

fn look(light: Value, dark: Value) -> Parsed<Value> {
    Ok(Value::Look(
        Box::new(pick_sides(light, false)?),
        Box::new(pick_sides(dark, true)?),
    ))
}

fn light_dark(cursor: &mut Cursor) -> Parsed<Value> {
    let light = operand(cursor, "light-dark()")?;
    if cursor.delim() != Some(',') {
        return invalid("light-dark() takes two colors, comma-separated");
    }
    let dark = operand(cursor, "light-dark()")?;
    if cursor.delim() != Some(')') {
        return invalid("light-dark() takes exactly two colors");
    }
    look(side(light, false), side(dark, true))
}

fn color_mix(cursor: &mut Cursor) -> Parsed<Value> {
    let (mut space, mut hue) = (ColorSpace::Oklab, HueMethod::Shorter);
    if matches!(cursor.peek(), Some(Token { tok: Tok::Ident(word, _), .. }) if word == "in") {
        cursor.next();
        let name = cursor.next();
        space = match name.as_ref().map(|t| &t.tok) {
            Some(Tok::Ident(word, _)) if ColorSpace::from_name(word).is_some() => {
                ColorSpace::from_name(word).unwrap_or(ColorSpace::Oklab)
            }
            Some(Tok::Ident(word, raw)) if word.starts_with("--") => {
                return unsupported(format!(
                    "color-mix(in {raw}) needs @color-profile, which is not supported"
                ));
            }
            _ => {
                return invalid(
                    "color-mix() mixes in srgb, srgb-linear, display-p3, a98-rgb, prophoto-rgb, rec2020, lab, oklab, xyz, xyz-d50, xyz-d65, hsl, hwb, lch or oklch",
                );
            }
        };
        if let Some(Token {
            tok: Tok::Ident(..),
            ..
        }) = cursor.peek()
        {
            let Some(Token {
                tok: Tok::Ident(method, raw),
                ..
            }) = cursor.next()
            else {
                unreachable!()
            };
            if !space.polar() {
                return invalid(format!(
                    "a hue method needs a polar space (hsl, hwb, lch, oklch), not {}",
                    space.name()
                ));
            }
            hue = match HueMethod::from_name(&method) {
                Some(hue) => hue,
                None => {
                    return invalid(format!(
                        "{raw} is not a hue method; use shorter, longer, increasing or decreasing"
                    ));
                }
            };
            if !matches!(cursor.next(), Some(Token { tok: Tok::Ident(word, _), .. }) if word == "hue")
            {
                return invalid(format!("write the hue method as '{method} hue'"));
            }
        }
        if cursor.delim() != Some(',') {
            return invalid("expected ',' after the color space");
        }
    }
    let mut sides: Vec<(Value, Option<f64>)> = Vec::new();
    loop {
        let mut percent = None;
        let mut take = |cursor: &mut Cursor| -> Parsed<()> {
            if let Some(Token {
                tok: Tok::Num { value, unit, .. },
                ..
            }) = cursor.peek()
                && unit == "%"
            {
                let value = *value;
                if percent.is_some() {
                    return invalid("a color-mix() color takes one percentage");
                }
                cursor.next();
                if !(0.0..=100.0).contains(&value) {
                    return invalid("color-mix() percentages are 0%-100%");
                }
                percent = Some(value);
            }
            Ok(())
        };
        take(cursor)?;
        let color = operand(cursor, "color-mix()")?;
        take(cursor)?;
        sides.push((color, percent));
        match cursor.delim() {
            Some(')') => break,
            Some(',') if sides.len() == 2 => {
                return unsupported("color-mix() of more than two colors is not supported");
            }
            Some(',') => {}
            _ => return invalid("color-mix() separates its colors with commas"),
        }
    }
    if sides.len() != 2 {
        return unsupported("color-mix() of one color is not supported; write the color");
    }
    let (b, q) = sides.pop().unwrap_or((Value::Current, None));
    let (a, p) = sides.pop().unwrap_or((Value::Current, None));
    let (mut p, mut q) = match (p, q) {
        (None, None) => (50.0, 50.0),
        (Some(p), None) => (p, 100.0 - p),
        (None, Some(q)) => (100.0 - q, q),
        (Some(p), Some(q)) => (p, q),
    };
    if p + q == 0.0 {
        return invalid("color-mix() percentages cannot both be 0%");
    }
    if p + q > 100.0 {
        let sum = p + q;
        (p, q) = (p * 100.0 / sum, q * 100.0 / sum);
    }
    mix_value(space, hue, a, p, b, q)
}

fn fixed_look(value: &Value) -> bool {
    matches!(value, Value::Look(light, dark) if matches!(**light, Value::Fixed(_)) && matches!(**dark, Value::Fixed(_)))
}

fn mix_value(
    space: ColorSpace,
    hue: HueMethod,
    a: Value,
    p: f64,
    b: Value,
    q: f64,
) -> Parsed<Value> {
    if matches!(a, Value::Mix(_)) || matches!(b, Value::Mix(_)) {
        return unsupported("a color-mix() of a theme color cannot be mixed again");
    }
    if let (Value::Fixed(x), Value::Fixed(y)) = (&a, &b) {
        return Ok(Value::Fixed(mix_float(space, hue, *x, p, *y, q)));
    }
    let settled = |v: &Value| matches!(v, Value::Fixed(_)) || fixed_look(v);
    if settled(&a) && settled(&b) {
        return look(
            mix_value(
                space,
                hue,
                side(a.clone(), false),
                p,
                side(b.clone(), false),
                q,
            )?,
            mix_value(space, hue, side(a, true), p, side(b, true), q)?,
        );
    }
    // `X p%` with transparent is X at p% alpha, which the wire already says.
    for (live, percent, other) in [(&a, p, &b), (&b, q, &a)] {
        let clear = matches!(other, Value::Fixed(f) if f.alpha == Some(0.0));
        let scaled = |alpha: u8| f64::from(alpha) * percent / 100.0;
        if clear && p + q == 100.0 {
            match live {
                Value::Role(role, alpha) if scaled(*alpha).fract() == 0.0 => {
                    return Ok(Value::Role(*role, scaled(*alpha) as u8));
                }
                Value::App(name, alpha) if scaled(*alpha).fract() == 0.0 => {
                    return Ok(Value::App(name.clone(), scaled(*alpha) as u8));
                }
                _ => {}
            }
        }
    }
    Ok(Value::Mix(Box::new(MixValue {
        space,
        hue,
        a,
        p,
        b,
        q,
    })))
}

fn color_at(cursor: &mut Cursor) -> Parsed<Value> {
    let Some(token) = cursor.next() else {
        return invalid("expected a color");
    };
    match &token.tok {
        Tok::Hash(digits) => hex_value(digits),
        Tok::Ident(word, raw) => ident_value(cursor, &token, word, raw),
        Tok::Func(name, raw) => match name.as_str() {
            "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch"
            | "color" => color_function(cursor, name),
            "light-dark" => light_dark(cursor),
            "color-mix" => color_mix(cursor),
            "var" | "env" | "attr" => unsupported(format!(
                "{name}() is not a color here; the stylesheet resolves var()"
            )),
            "device-cmyk" | "contrast-color" | "color-contrast" => {
                unsupported(format!("{name}() is valid CSS but not supported"))
            }
            _ => invalid(format!("{raw}() is not a color function")),
        },
        Tok::Num { value, unit, .. } => invalid(format!("{value}{unit} is not a color")),
        _ => invalid("expected a color"),
    }
}

fn finish(value: Value) -> Color {
    match value {
        Value::Fixed(color) => Color::Rgba(color.rgba()),
        Value::Role(role, alpha) => Color::Role(role, alpha),
        Value::App(name, alpha) => Color::App(name, alpha),
        Value::Look(light, dark) => {
            Color::LightDark(Box::new(finish(*light)), Box::new(finish(*dark)))
        }
        Value::Current => Color::CurrentColor,
        Value::Mix(mix) => {
            let MixValue {
                space,
                hue,
                a,
                p,
                b,
                q,
            } = *mix;
            Color::Mix(Box::new(ColorMix {
                space,
                hue,
                a: finish(a),
                a_percent: p,
                b: finish(b),
                b_percent: q,
            }))
        }
    }
}

/// One authored color, normalized: fixed colors to gamut-mapped sRGB, the rest kept for paint.
pub fn parse_color(text: &str) -> Result<Color, ColorError> {
    let mut cursor = Cursor {
        tokens: tokenize(text)?,
        i: 0,
    };
    let value = color_at(&mut cursor)?;
    if cursor.peek().is_some() {
        return invalid(format!(
            "unexpected text after the color in {:?}",
            text.trim()
        ));
    }
    Ok(finish(value))
}

fn percent_text(value: f64) -> String {
    let rounded = (value * 1000.0).round() / 1000.0;
    let text = format!("{rounded:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

impl Color {
    /// The wire form: `#rrggbb[aa]`, `role[/NN]`, `app.x[/NN]`, `light-dark(a,b)`,
    /// `currentColor`, or `color-mix(in <space>[ <hue> hue], a p%, b q%)` with wire operands.
    pub fn wire(&self) -> String {
        let alpha = |name: &str, alpha: u8| {
            if alpha == 100 {
                name.to_string()
            } else {
                format!("{name}/{alpha}")
            }
        };
        match self {
            Color::Rgba(rgba) => rgba.hex(),
            Color::Role(role, a) => alpha(role.name(), *a),
            Color::App(name, a) => alpha(&format!("app.{name}"), *a),
            Color::CurrentColor => "currentColor".into(),
            Color::LightDark(light, dark) => {
                format!("light-dark({},{})", light.wire(), dark.wire())
            }
            Color::Mix(mix) => {
                let method = if mix.hue == HueMethod::Shorter {
                    String::new()
                } else {
                    format!(" {} hue", mix.hue.name())
                };
                format!(
                    "color-mix(in {}{method}, {} {}%, {} {}%)",
                    mix.space.name(),
                    mix.a.wire(),
                    percent_text(mix.a_percent),
                    mix.b.wire(),
                    percent_text(mix.b_percent)
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mix_rgba;

    #[test]
    fn contrast_matches_wcag_reference_values() {
        let black = Rgba::parse("#000000").unwrap();
        let white = Rgba::parse("#ffffff").unwrap();
        assert!((contrast(black, white) - 21.0).abs() < 1e-9);
        let gray = Rgba::parse("#767676").unwrap();
        assert!((contrast(gray, white) - 4.54).abs() < 0.01);
    }

    #[test]
    fn oklch_round_trips_and_parses_alpha() {
        for hex in ["#365cdd", "#c93434", "#0f131a", "#ffffff", "#2f9e44"] {
            let color = Rgba::parse(hex).unwrap();
            assert_eq!(color.oklch().rgba(255), color, "{hex}");
        }
        assert_eq!(Rgba::parse("#0f131a80").unwrap().0, [15, 19, 26, 128]);
        assert_eq!(Rgba::parse("#0f131a80").unwrap().hex(), "#0f131a80");
        assert_eq!(Rgba::parse("#0f131a80").unwrap().argb_hex(), "#800f131a");
        assert_eq!(Rgba::parse("#0f131a").unwrap().argb_hex(), "#0f131a");
        assert!(Rgba::parse("#12345").is_none() && Rgba::parse("123456").is_none());
    }

    #[test]
    fn ensure_contrast_moves_away_from_the_background() {
        let white = Rgba::parse("#ffffff").unwrap();
        let pale = Rgba::parse("#9db0f0").unwrap();
        let fixed = ensure_contrast(pale, white, 4.5);
        assert!(contrast(fixed, white) >= 4.5);
        assert!(fixed.luminance() < pale.luminance());
        let navy = Rgba::parse("#0f131a").unwrap();
        let dim = Rgba::parse("#2a3550").unwrap();
        let lifted = ensure_contrast(dim, navy, 4.5);
        assert!(contrast(lifted, navy) >= 4.5 && lifted.luminance() > dim.luminance());
    }

    // Hex inside a function form's result may differ by 1 per channel; everything else is exact.
    fn same_wire(actual: &str, expected: &str, loose: bool) -> bool {
        if actual == expected {
            return true;
        }
        let split = |text: &str| {
            let mut shape = String::new();
            let mut hexes = Vec::new();
            let mut rest = text;
            while let Some(at) = rest.find('#') {
                shape.push_str(&rest[..=at]);
                let len = rest[at + 1..]
                    .bytes()
                    .take_while(u8::is_ascii_hexdigit)
                    .count();
                hexes.push(rest[at + 1..at + 1 + len].to_string());
                rest = &rest[at + 1 + len..];
            }
            shape.push_str(rest);
            (shape, hexes)
        };
        let ((shape_a, hex_a), (shape_b, hex_b)) = (split(actual), split(expected));
        loose
            && shape_a == shape_b
            && hex_a.iter().zip(&hex_b).all(|(a, b)| {
                a.len() == b.len()
                    && (0..a.len()).step_by(2).all(|i| {
                        let x = i32::from_str_radix(&a[i..i + 2], 16).unwrap();
                        let y = i32::from_str_radix(&b[i..i + 2], 16).unwrap();
                        (x - y).abs() <= 1
                    })
            })
    }

    #[test]
    fn the_shared_conformance_cases_parse_as_the_contract_says() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../contracts/view/colors.json"
        );
        let file: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let cases = file["cases"].as_array().unwrap();
        let mut failures = Vec::new();
        for case in cases {
            let input = case["in"].as_str().unwrap();
            let parsed = parse_color(input);
            match (case["wire"].as_str(), case["refuse"].as_str(), &parsed) {
                (Some(wire), _, Ok(color))
                    if same_wire(&color.wire(), wire, input.contains('(')) => {}
                (_, Some("invalid"), Err(ColorError::Invalid(_))) => {}
                (_, Some("unsupported"), Err(ColorError::Unsupported(_))) => {}
                _ => failures.push(format!(
                    "{input:?}: expected {}, got {:?}",
                    case.get("wire").or(case.get("refuse")).unwrap(),
                    parsed.map(|color| color.wire())
                )),
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
        assert!(cases.len() > 400);
    }

    #[test]
    fn a_theme_mix_keeps_its_operands_and_resolves_by_blending() {
        let Color::Mix(mix) =
            parse_color("color-mix(in oklch longer hue, Accent 30%, app.brand/50)").unwrap()
        else {
            panic!("expected a mix");
        };
        assert_eq!((mix.space, mix.hue), (ColorSpace::Oklch, HueMethod::Longer));
        assert_eq!(
            (&mix.a, mix.a_percent),
            (&Color::Role(Role::Accent, 100), 30.0)
        );
        assert_eq!(
            (&mix.b, mix.b_percent),
            (&Color::App("brand".into(), 50), 70.0)
        );
        let (red, blue) = (Rgba([255, 0, 0, 255]), Rgba([0, 0, 255, 255]));
        assert_eq!(
            mix_rgba(ColorSpace::Srgb, HueMethod::Shorter, red, 50.0, blue, 50.0).hex(),
            "#800080"
        );
        assert_eq!(
            mix_rgba(ColorSpace::Srgb, HueMethod::Shorter, red, 30.0, blue, 30.0).hex(),
            "#80008099"
        );
        assert!(
            matches!(parse_color("accnt"), Err(ColorError::Invalid(m)) if m.contains("'accent'"))
        );
    }
}
