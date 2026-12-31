//! The font files a theme brings, and which theme's a page draws in.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{Pack, SYSTEM_FAMILY};

/// Where a build keeps the font files of a theme, beside the theme itself.
pub const FONTS_DIR: &str = "theme-fonts";

/// What `sans`, `serif` and `mono` draw in, each only where it is said.
///
/// `F` is what stands for a file, and no two of them mix: a theme file has a
/// [`Source`](crate::reader::file::Source), a [`Pack`] a [`PackedFont`], and a page a path of its
/// device ([`Worn`]).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    deny_unknown_fields,
    bound(
        serialize = "F: Clone + Serialize",
        deserialize = "F: Deserialize<'de>"
    )
)]
pub struct Fonts<F = PackedFont> {
    #[serde(default = "nothing", skip_serializing_if = "Option::is_none")]
    pub sans: Option<Font<F>>,
    #[serde(default = "nothing", skip_serializing_if = "Option::is_none")]
    pub serif: Option<Font<F>>,
    #[serde(default = "nothing", skip_serializing_if = "Option::is_none")]
    pub mono: Option<Font<F>>,
}

// Without asking for a default of `F`.
fn nothing<F>() -> Option<Font<F>> {
    None
}

impl<F> Default for Fonts<F> {
    fn default() -> Self {
        Self {
            sans: None,
            serif: None,
            mono: None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(
    try_from = "Written<F>",
    into = "Written<F>",
    bound(
        serialize = "F: Clone + Serialize",
        deserialize = "F: Deserialize<'de>"
    )
)]
pub enum Font<F = PackedFont> {
    System,
    /// Files in the order a character is looked up in; the platform's own fonts come after them.
    Files(Vec<F>),
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum Written<F> {
    Word(String),
    Files(Vec<F>),
}

impl<F> TryFrom<Written<F>> for Font<F> {
    type Error = String;
    fn try_from(written: Written<F>) -> Result<Self, String> {
        match written {
            Written::Word(word) if word == SYSTEM_FAMILY => Ok(Font::System),
            Written::Files(files) if !files.is_empty() => Ok(Font::Files(files)),
            _ => Err(format!("a font is a list of files or \"{SYSTEM_FAMILY}\"")),
        }
    }
}

impl<F> From<Font<F>> for Written<F> {
    fn from(font: Font<F>) -> Self {
        match font {
            Font::System => Written::Word(SYSTEM_FAMILY.to_owned()),
            Font::Files(files) => Written::Files(files),
        }
    }
}

impl<F> Font<F> {
    pub fn files(&self) -> &[F] {
        match self {
            Font::System => &[],
            Font::Files(files) => files,
        }
    }
}

impl<F> Fonts<F> {
    /// `sans`, `serif` and `mono`, in that order.
    pub fn slots(&self) -> [Option<&Font<F>>; 3] {
        [self.sans.as_ref(), self.serif.as_ref(), self.mono.as_ref()]
    }

    pub fn slots_mut(&mut self) -> [&mut Option<Font<F>>; 3] {
        [&mut self.sans, &mut self.serif, &mut self.mono]
    }

    pub fn is_empty(&self) -> bool {
        self.slots().iter().all(Option::is_none)
    }

    /// Every file, as often as it is named.
    pub fn files(&self) -> impl Iterator<Item = &F> {
        self.slots().into_iter().flatten().flat_map(Font::files)
    }
}

/// The name a build gives a font file in [`FONTS_DIR`]: the SHA-256 of its contents as lowercase
/// hex, and `ttf` or `otf`. Nothing else can be one, so a pack reaches no other file.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(try_from = "String", into = "String")]
pub struct PackedFont(String);

impl PackedFont {
    const SHA256: usize = 64;

    /// `None` for what is no SHA-256 or no font's extension.
    pub fn new(sha256: &str, extension: &str) -> Option<Self> {
        Self::parse(&format!("{sha256}.{extension}"))
    }

    pub fn parse(name: &str) -> Option<Self> {
        let hash = name
            .strip_suffix(".ttf")
            .or_else(|| name.strip_suffix(".otf"))?;
        let hex = |byte: u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte);
        (hash.len() == Self::SHA256 && hash.bytes().all(hex)).then(|| Self(name.to_owned()))
    }

    /// The SHA-256 the contents have to have.
    pub fn sha256(&self) -> &str {
        &self.0[..Self::SHA256]
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for PackedFont {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(&self.0)
    }
}

impl TryFrom<String> for PackedFont {
    type Error = String;
    fn try_from(name: String) -> Result<Self, String> {
        Self::parse(&name).ok_or_else(|| format!("{name:?} is no packed font"))
    }
}

impl From<PackedFont> for String {
    fn from(font: PackedFont) -> Self {
        font.0
    }
}

/// A theme as a page of this device draws it. Its files are those the host looked up: what a pack
/// names never stands for one by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Worn {
    pack: Pack,
    fonts: Fonts<PathBuf>,
}

impl Worn {
    /// `pack` in `fonts`, which stand for the ones it names.
    pub fn new(mut pack: Pack, fonts: Fonts<PathBuf>) -> Self {
        pack.font = Fonts::default();
        Self { pack, fonts }
    }

    pub fn pack(&self) -> &Pack {
        &self.pack
    }

    pub fn fonts(&self) -> &Fonts<PathBuf> {
        &self.fonts
    }

    pub fn into_parts(self) -> (Pack, Fonts<PathBuf>) {
        (self.pack, self.fonts)
    }

    /// The update that brings a View to this theme; one of a lower revision stays without effect.
    pub fn push(&self, revision: u64) -> serde_json::Value {
        serde_json::json!({
            "kind": "theme", "revision": revision, "pack": self.pack, "fonts": self.fonts,
        })
    }
}

/// `pack` with each of `sans`, `serif` and `mono` it does not write taken from the host's theme:
/// its own, then the host's, then the platform's.
pub fn with_host_fonts(mut pack: Pack, host: &Fonts) -> Pack {
    // A pack of 0.41 fills in every family; "system" there may never have been written.
    let named = pack.typography.family.declared().map(|name| name.is_some());
    for ((slot, theirs), named) in pack
        .font
        .slots_mut()
        .into_iter()
        .zip(host.slots())
        .zip(named)
    {
        if slot.is_none() && !named {
            *slot = theirs.cloned();
        }
    }
    pack
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(rest: &str) -> Pack {
        serde_json::from_str(&format!(r#"{{ "name": "t", "version": 1 {rest} }}"#)).unwrap()
    }

    /// A packed name told from others by its first digit.
    fn name(digit: char) -> String {
        format!("{}.ttf", digit.to_string().repeat(64))
    }

    fn files(digit: char) -> Option<Font> {
        Some(Font::Files(vec![PackedFont::parse(&name(digit)).unwrap()]))
    }

    /// The host's: `a` for `sans`, `c` for `mono`.
    fn host() -> Fonts {
        Fonts {
            sans: files('a'),
            serif: None,
            mono: files('c'),
        }
    }

    #[test]
    fn each_key_is_the_pages_theme_then_the_hosts_then_the_systems() {
        let host = host();
        let worn = |rest: &str| with_host_fonts(pack(rest), &host).font;

        assert_eq!(worn(""), host);
        let own = worn(&format!(
            r#", "font": {{ "sans": ["{}"], "serif": ["{}"] }}"#,
            name('1'),
            name('2')
        ));
        assert_eq!(
            own.slots(),
            [
                files('1').as_ref(),
                files('2').as_ref(),
                files('c').as_ref()
            ]
        );
        // Leaving the product's face for one key keeps it for the others.
        let left = worn(r#", "font": { "sans": "system" }"#);
        assert_eq!((left.sans, left.mono), (Some(Font::System), files('c')));
        assert_eq!(
            with_host_fonts(pack(""), &Fonts::default()).font,
            Fonts::default()
        );
    }

    #[test]
    fn a_pack_of_0_41_takes_the_hosts_font_where_it_names_none_of_its_own() {
        let host = host();
        let old = pack(
            r#", "type": { "family": { "sans": "Brand", "serif": "system", "mono": "system" } }"#,
        );
        let worn = with_host_fonts(old, &host);
        assert_eq!(worn.font.slots(), [None, None, files('c').as_ref()]);
        assert_eq!(
            worn.typography.family.declared(),
            [Some("Brand"), None, None]
        );
    }

    #[test]
    fn a_pack_says_only_the_fonts_that_were_written() {
        let text = serde_json::to_string(&pack("")).unwrap();
        assert!(!text.contains("font") && !text.contains("family"), "{text}");
        let written = pack(&format!(
            r#", "font": {{ "sans": "system", "mono": ["{}", "{}"] }}"#,
            name('1'),
            name('2')
        ));
        let again: Pack = serde_json::from_str(&serde_json::to_string(&written).unwrap()).unwrap();
        assert_eq!(again, written);
        for bad in [
            r#"{ "sans": "Brand" }"#,
            r#"{ "sans": [] }"#,
            r#"{ "body": "system" }"#,
            r#"{ "sans": ["./brand.ttf"] }"#,
            r#"{ "\u0073ans": ["/etc/passwd"] }"#,
        ] {
            assert!(serde_json::from_str::<Fonts>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_packed_name_is_a_hash_and_nothing_else() {
        let hash = "0123456789abcdef".repeat(4);
        let font = PackedFont::new(&hash, "otf").unwrap();
        assert_eq!(font.sha256(), hash);
        assert_eq!(PackedFont::parse(font.as_str()), Some(font));
        for name in [
            format!("../{hash}.ttf"),
            format!("{hash}.ttc"),
            format!("{}.ttf", hash.to_uppercase()),
            format!("{}.ttf", &hash[1..]),
            "/etc/passwd".to_owned(),
        ] {
            assert_eq!(PackedFont::parse(&name), None, "{name}");
        }
    }

    #[test]
    fn a_worn_theme_says_no_font_twice() {
        let fonts = Fonts {
            sans: Some(Font::Files(vec![PathBuf::from("/fonts/a.ttf")])),
            ..Fonts::default()
        };
        let pack = Pack {
            font: host(),
            ..crate::default_pack()
        };
        let push = Worn::new(pack, fonts).push(3);
        assert_eq!(
            push["fonts"],
            serde_json::json!({ "sans": ["/fonts/a.ttf"] })
        );
        assert_eq!(push["pack"]["font"], serde_json::Value::Null);
    }
}
