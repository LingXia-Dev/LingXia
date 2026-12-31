//! The font files a theme names: what a build refuses and advises, and what it ships.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use anyhow::{Context, Result, bail};
use lingxia_theme::{FONTS_DIR, Font, PackedFont};
use skrifa::attribute::Style;
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider, Tag};

use super::file::{At, Fault, SLOTS, Source, Theme, listed};

/// A font file to ship, under the name the pack gives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFile {
    pub source: PathBuf,
    pub name: PackedFont,
    pub bytes: u64,
}

impl FontFile {
    /// Its contents, or an error once they are no longer the ones it is named for.
    pub fn read(&self) -> Result<Vec<u8>> {
        let shown = super::file::shown(&self.source);
        let data = fs::read(&self.source).with_context(|| format!("read {shown}"))?;
        if self.name.sha256() != sha256(&data) {
            bail!("{shown} changed while it was being built; build again");
        }
        Ok(data)
    }
}

/// What the files of one theme come to.
#[derive(Debug, Default)]
pub struct Found {
    pub faults: Vec<Fault>,
    pub warnings: Vec<Fault>,
    /// What to ship, each content once however many files have it.
    pub files: Vec<FontFile>,
}

/// What a build needs to know of one file.
struct Facts {
    file: FontFile,
    family: String,
    /// The weights it draws, from a weight axis or its only one twice.
    weights: (f32, f32),
    style: Style,
    width: f32,
    chars: HashSet<u32>,
    /// The digits are one width, or can be.
    even_digits: bool,
    even_letters: bool,
    /// How much more room is above a capital than under the baseline, of the size.
    lean: Option<f32>,
    /// Its maker forbids putting it in an app.
    restricted: bool,
}

/// Checks every file `theme` draws in, and has the theme call it by the name it ships under; one
/// that cannot ship is a fault. `languages` are those of the app.
pub fn inspect(theme: &mut Theme, languages: &[String]) -> Found {
    let mut found = Found::default();
    for (slot, face) in SLOTS.into_iter().zip(&mut theme.font) {
        let Some(face) = face else { continue };
        let Font::Files(files) = &mut face.font else {
            continue;
        };
        let mut list = Vec::new();
        for (file, at) in files.iter_mut().zip(&face.at) {
            let Source::Path(path) = file else { continue };
            match facts(Path::new(path)) {
                Ok(facts) => {
                    *file = Source::Packed(facts.file.name.clone());
                    list.push((*at, facts));
                }
                Err(why) => found.faults.push(Fault {
                    at: *at,
                    text: format!("font.{slot}: {why}"),
                }),
            }
        }
        if list.is_empty() || list.len() < files.len() {
            continue;
        }
        for (_, facts) in &list {
            if !found.files.iter().any(|file| file.name == facts.file.name) {
                found.files.push(facts.file.clone());
            }
        }
        let say = |(at, text): (At, String)| Fault {
            at,
            text: format!("font.{slot}: {text}"),
        };
        found.faults.extend(unused(&list).into_iter().map(say));
        found
            .warnings
            .extend(advice(slot, &list, languages).into_iter().map(say));
    }
    found
}

type Listed = [(At, Arc<Facts>)];

/// Whether `one` draws a character none of `before` has.
fn adds<'a>(one: &Facts, before: impl Iterator<Item = &'a Facts>) -> bool {
    let before: Vec<&Facts> = before.collect();
    one.chars.iter().any(|c| {
        char::from_u32(*c).is_some_and(|c| !c.is_whitespace() && !c.is_control())
            && !before.iter().any(|file| file.chars.contains(c))
    })
}

/// The Chinese font before the file at `place` that takes every Latin letter from it, when it is
/// the first of its family and would draw them if it came before that font.
fn behind_chinese(list: &Listed, place: usize) -> Option<&Facts> {
    let one = &*list[place].1;
    let before = || list[..place].iter().map(|(_, facts)| &**facts);
    let chinese = |facts: &&Facts| {
        (facts.chars.iter()).any(|c| matches!(c, 0x3400..=0x9fff | 0x20000..=0x3ffff))
    };
    let letters: Vec<u32> = (b'A'..=b'z')
        .filter(u8::is_ascii_alphabetic)
        .map(u32::from)
        .filter(|c| one.chars.contains(c))
        .collect();
    let has = |facts: &Facts, c: &u32| facts.chars.contains(c);
    if letters.is_empty() || chinese(&one) || before().any(|other| other.family == one.family) {
        return None;
    }
    let first = before()
        .filter(chinese)
        .find(|facts| letters.iter().all(|c| has(facts, c)))?;
    let free = |c: &u32| {
        !(before().take_while(|facts| !std::ptr::eq(*facts, first))).any(|facts| has(facts, c))
    };
    letters.iter().any(free).then_some(first)
}

/// The files no character is ever drawn from.
fn unused(list: &Listed) -> Vec<(At, String)> {
    let mut lines = Vec::new();
    for (place, (at, one)) in list.iter().enumerate() {
        let before = &list[..place];
        let kin = |other: &Facts| other.family == one.family;
        let named = |facts: &Facts| format!("{} (\"{}\")", name(&facts.file.source), facts.family);
        let all = || before.iter().map(|(_, other)| &**other);
        if !all().any(kin) {
            let Some(first) = all().next().filter(|_| !adds(one, all())) else {
                continue;
            };
            lines.push((*at, match behind_chinese(list, place) {
                Some(chinese) => format!(
                    "{} is never used after {}, which has Latin letters too; put {} before {}",
                    named(one),
                    named(chinese),
                    name(&one.file.source),
                    name(&chinese.file.source)
                ),
                None => format!(
                    "{} is never used after {}; give both one family name, or use a variable font",
                    named(one),
                    named(first)
                ),
            }));
            continue;
        }
        let same = |other: &&Facts| {
            kin(other)
                && (other.weights, other.style, other.width) == (one.weights, one.style, one.width)
        };
        if let Some(twin) = all().find(same)
            && !adds(one, all().filter(same))
        {
            lines.push((*at, format!(
                "{} is never used after {}, which has the same weight and the same characters; remove one",
                named(one),
                named(twin)
            )));
        }
    }
    lines
}

fn advice(slot: &str, list: &Listed, languages: &[String]) -> Vec<(At, String)> {
    let mut lines = Vec::new();
    let has = |facts: &Facts, c: char| facts.chars.contains(&u32::from(c));
    let first = &list[0];
    match uneven(list) {
        Some(line) => lines.push(line),
        None => lines.extend(plain_and_bold(list)),
    }
    for (place, (at, one)) in list.iter().enumerate() {
        let before = list[..place].iter().map(|(_, facts)| &**facts);
        // One that draws nothing at all stops the build instead.
        if let Some(chinese) = behind_chinese(list, place)
            && adds(one, before)
        {
            let (one, chinese) = (name(&one.file.source), name(&chinese.file.source));
            lines.push((*at, format!(
                "the Latin letters are drawn in {chinese} and never in {one}; put {one} before {chinese}"
            )));
        }
    }
    if slot == "sans"
        && languages.iter().any(|tag| tag.starts_with("zh"))
        && !list.iter().any(|(_, facts)| has(facts, '的'))
    {
        lines.push((
            first.0,
            "the app speaks Chinese and no file here has Chinese characters; they are drawn in the system's font"
                .to_owned(),
        ));
    }
    let others: Vec<&str> = languages
        .iter()
        .map(String::as_str)
        .filter(|tag| {
            ["ja", "ko", "zh-Hant", "zh-TW", "zh-HK", "zh-MO"]
                .iter()
                .any(|start| tag.starts_with(start))
        })
        .collect();
    if let Some((at, facts)) = list.iter().find(|(_, facts)| simplified(facts))
        && !others.is_empty()
    {
        lines.push((
            *at,
            format!(
                "{} draws characters as in mainland China, and so in {} too",
                name(&facts.file.source),
                listed(&others, "and")
            ),
        ));
    }
    if let Some((at, facts)) = list.iter().find(|(_, facts)| has(facts, '0')) {
        let file = name(&facts.file.source);
        if slot == "mono" && !(facts.even_letters && facts.even_digits) {
            lines.push((
                *at,
                format!("{file} is not monospaced; columns of code will not line up"),
            ));
        } else if !facts.even_digits {
            lines.push((*at, format!(
                "the digits of {file} differ in width and it has no `tnum`; clocks and prices will shift as they change"
            )));
        }
    }
    // The first font sets the baseline of a line with a height of its own. Common Chinese fonts
    // lean by 0.14 and look right.
    if let Some(lean) = first.1.lean.filter(|lean| lean.abs() > 0.15) {
        lines.push((first.0, format!(
            "{} leaves {:.0}% of the size more room {} its letters; in a button they sit too {}",
            name(&first.1.file.source),
            lean.abs() * 100.0,
            if lean > 0.0 { "above" } else { "below" },
            if lean > 0.0 { "low" } else { "high" }
        )));
    }
    for (at, facts) in list.iter().filter(|(_, facts)| facts.restricted) {
        lines.push((*at, format!(
            "the license bits of {} forbid embedding (fsType 2); shipping it needs its maker's leave",
            name(&facts.file.source)
        )));
    }
    lines
}

/// The families of a list in order, each with its files.
fn families(list: &Listed) -> Vec<Vec<&(At, Arc<Facts>)>> {
    let mut families: Vec<Vec<&(At, Arc<Facts>)>> = Vec::new();
    for one in list {
        match families
            .iter_mut()
            .find(|files| files[0].1.family == one.1.family)
        {
            Some(files) => files.push(one),
            None => families.push(vec![one]),
        }
    }
    families
}

/// Whether one of `files` draws `weight` upright; a family with no upright file counts as it is.
fn offers(files: &[&(At, Arc<Facts>)], weight: f32) -> bool {
    let upright = files.iter().any(|(_, facts)| facts.style == Style::Normal);
    files
        .iter()
        .filter(|(_, facts)| !upright || facts.style == Style::Normal)
        .any(|(_, facts)| (facts.weights.0..=facts.weights.1).contains(&weight))
}

/// The families of letters that lack a weight another one has.
fn uneven(list: &Listed) -> Option<(At, String)> {
    let letters = |facts: &Facts| {
        let letter = |c: &u32| char::from_u32(*c).is_some_and(char::is_alphabetic);
        facts.chars.iter().any(letter)
    };
    let families: Vec<_> = families(list)
        .into_iter()
        .filter(|files| files.iter().any(|(_, facts)| letters(facts)))
        .collect();
    // Of an axis only what pages ask for by name; of a single weight, that one.
    let wanted: BTreeSet<u16> = families
        .iter()
        .flatten()
        .flat_map(|(_, facts)| {
            let (least, most) = facts.weights;
            let steps = [400u16, 500, 600, 700]
                .into_iter()
                .filter(move |step| (least..=most).contains(&f32::from(*step)));
            let single = (least == most).then_some(least as u16);
            steps.chain(single)
        })
        .collect();
    let lacking: Vec<(At, String)> = families
        .iter()
        .filter_map(|files| {
            let missing: Vec<String> = wanted
                .iter()
                .filter(|weight| !offers(files, f32::from(**weight)))
                .map(u16::to_string)
                .collect();
            let names: Vec<String> = files
                .iter()
                .map(|(_, facts)| name(&facts.file.source))
                .collect();
            (!missing.is_empty()).then(|| {
                (
                    files[0].0,
                    format!(
                        "{} {} no {}",
                        names.join(", "),
                        if names.len() > 1 { "have" } else { "has" },
                        listed(&missing, "or")
                    ),
                )
            })
        })
        .collect();
    let at = lacking.first()?.0;
    let said: Vec<String> = lacking.into_iter().map(|(_, said)| said).collect();
    Some((
        at,
        format!(
            "the families do not offer the same weights, so one line is drawn in two: {}; add the files or use a variable font",
            said.join("; ")
        ),
    ))
}

fn plain_and_bold(list: &Listed) -> Option<(At, String)> {
    let files = families(list).into_iter().next()?;
    let some = |weights: std::ops::RangeInclusive<u16>| {
        weights
            .step_by(50)
            .any(|weight| offers(&files, f32::from(weight)))
    };
    (some(350..=450) && some(650..=900) && !some(500..=600)).then(|| {
        (
            files[0].0,
            format!(
                "\"{}\" has only regular and bold, so `font-medium` looks regular; a variable font has every weight",
                files[0].1.family
            ),
        )
    })
}

/// Whether the font draws the characters China, Japan and Korea share as mainland China does.
fn simplified(facts: &Facts) -> bool {
    let has = |c: char| facts.chars.contains(&u32::from(c));
    let named = || {
        facts
            .family
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| matches!(word, "SC" | "CN" | "GB" | "Hans"))
    };
    has('们') && (!has('們') || named())
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// [`read`], once for each state of a file: a build loads its themes several times.
fn facts(path: &Path) -> Result<Arc<Facts>, String> {
    type Known = HashMap<PathBuf, (SystemTime, u64, Arc<Facts>)>;
    static KNOWN: Mutex<Option<Known>> = Mutex::new(None);
    let stamp = fs::metadata(path)
        .ok()
        .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
    if let Some((time, bytes)) = stamp {
        let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = known.as_ref().and_then(|known| known.get(path));
        if let Some((.., facts)) = kept.filter(|kept| (kept.0, kept.1) == (time, bytes)) {
            return Ok(facts.clone());
        }
    }
    let facts = Arc::new(read(path)?);
    if let Some((time, bytes)) = stamp {
        KNOWN
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_default()
            .insert(path.to_path_buf(), (time, bytes, facts.clone()));
    }
    Ok(facts)
}

/// Reads the font at `path`, or says why the View could not draw in it.
fn read(path: &Path) -> Result<Facts, String> {
    let file = name(path);
    let data = fs::read(path).map_err(|error| format!("{file} cannot be read: {error}"))?;
    // What a file is stands in its first bytes, whatever its name says.
    match data.get(..4) {
        Some(b"ttcf") => {
            return Err(format!(
                "{file} holds several fonts; extract the one you need to .ttf or .otf"
            ));
        }
        Some(b"wOFF" | b"wOF2") => {
            return Err(format!("{file} cannot be used; convert it to .ttf or .otf"));
        }
        _ => {}
    }
    let broken = || format!("{file} is not a font, or is damaged");
    let font = FontRef::new(&data).map_err(|_| broken())?;
    let outlines = [b"glyf", b"CFF ", b"CFF2"]
        .iter()
        .any(|tag| font.table_data(Tag::new(tag)).is_some());
    let whole = font.head().is_ok()
        && font.maxp().is_ok()
        && font.hhea().is_ok()
        && font.hmtx().is_ok()
        && font.charmap().has_map();
    let family = [StringId::TYPOGRAPHIC_FAMILY_NAME, StringId::FAMILY_NAME]
        .into_iter()
        .find_map(|id| font.localized_strings(id).english_or_first())
        .map(|name| name.chars().collect::<String>());
    let (true, Some(family)) = (outlines && whole, family) else {
        return Err(broken());
    };

    let attributes = font.attributes();
    let own = attributes.weight.value();
    let weights = font
        .axes()
        .get_by_tag(Tag::new(b"wght"))
        .map_or((own, own), |axis| (axis.min_value(), axis.max_value()));
    let charmap = font.charmap();
    let widths = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let even = |chars: &str| {
        let mut widths = chars
            .chars()
            .filter_map(|c| widths.advance_width(charmap.map(c)?));
        let first = widths.next();
        widths.all(|width| Some(width) == first)
    };
    let tabular = font
        .gsub()
        .and_then(|gsub| gsub.feature_list())
        .is_ok_and(|list| {
            let tnum = Tag::new(b"tnum");
            list.feature_records()
                .iter()
                .any(|record| record.feature_tag() == tnum)
        });
    let metrics = font.metrics(Size::unscaled(), LocationRef::default());
    let em = f32::from(metrics.units_per_em.max(1));
    Ok(Facts {
        family,
        weights,
        style: attributes.style,
        width: attributes.stretch.ratio(),
        chars: charmap.mappings().map(|(c, _)| c).collect(),
        even_digits: tabular || even("0123456789"),
        even_letters: even("iWm.0"),
        lean: metrics
            .cap_height
            .filter(|height| *height > 0.0)
            .map(|height| (metrics.ascent - height + metrics.descent) / em),
        restricted: font.os2().is_ok_and(|os2| os2.fs_type() & 0xf == 2),
        file: FontFile {
            source: path.to_path_buf(),
            name: PackedFont::new(&sha256(&data), extension(path)).ok_or_else(broken)?,
            bytes: data.len() as u64,
        },
    })
}

fn extension(path: &Path) -> &'static str {
    let otf = path
        .extension()
        .is_some_and(|end| end.eq_ignore_ascii_case("otf"));
    if otf { "otf" } else { "ttf" }
}

fn sha256(data: &[u8]) -> String {
    use sha2::Digest;
    let hash = sha2::Sha256::digest(data);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Puts `fonts` under `root` where the runtime looks for a pack's files, and takes away the ones
/// of an earlier build, and nothing else. A file is never written over: an app may have it mapped.
pub fn place(root: &Path, fonts: &[FontFile]) -> Result<()> {
    let dir = root.join(FONTS_DIR);
    // Of a link, this asks about the link itself.
    if fs::symlink_metadata(&dir).is_ok_and(|meta| !meta.is_dir()) {
        if fonts.is_empty() {
            return Ok(());
        }
        bail!(
            "{} has to be a folder of this build's own; remove what is there",
            dir.display()
        );
    }
    for font in fonts {
        let target = dir.join(font.name.as_str());
        let placed = |meta: fs::Metadata| meta.is_file() && meta.len() == font.bytes;
        if fs::symlink_metadata(&target).is_ok_and(placed) {
            continue;
        }
        let data = font.read()?;
        fs::create_dir_all(&dir)?;
        let partial = dir.join(format!(".{}", font.name));
        let _ = fs::remove_file(&partial);
        fs::write(&partial, &data)
            .and_then(|()| fs::rename(&partial, &target))
            .with_context(|| format!("write {}", target.display()))?;
    }
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let partial = name.strip_prefix('.').and_then(PackedFont::parse);
        let gone = PackedFont::parse(&name)
            .is_some_and(|name| !fonts.iter().any(|font| font.name == name));
        if gone || partial.is_some() {
            // One that a running app still has open stays on Windows until the next build.
            let _ = fs::remove_file(entry.path());
        }
    }
    if fonts.is_empty() {
        let _ = fs::remove_dir(&dir);
    }
    Ok(())
}

/// What `fonts` add to a package, for the build to print; nothing without any.
pub fn added(fonts: &[FontFile]) -> Option<String> {
    let bytes: u64 = fonts.iter().map(|font| font.bytes).sum();
    (bytes > 0).then(|| format!("theme fonts add {:.1} MB", (bytes as f64 / 1e6).max(0.1)))
}
