//! Windows terminal font discovery.
//!
//! Read from the DirectWrite collection the renderer resolves names in, so every family offered
//! here is one it can find.

use lingxia_terminal_config::InstalledFont;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWriteCreateFactory, IDWriteFactory, IDWriteFont1,
    IDWriteFontCollection, IDWriteFontFace, IDWriteLocalizedStrings,
};
use windows::core::{BOOL, Interface, Result, w};

/// The Powerline arrow, which every patched font carries.
const POWERLINE_GLYPH: u32 = 0xE0B0;

pub(crate) fn installed_fonts() -> Vec<InstalledFont> {
    let mut fonts = enumerate().unwrap_or_else(|error| {
        log::warn!("terminal fonts could not be listed: {error}");
        Vec::new()
    });
    fonts.sort_by(|a, b| a.family.cmp(&b.family));
    fonts.dedup_by(|a, b| a.family == b.family);
    fonts
}

fn enumerate() -> Result<Vec<InstalledFont>> {
    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let mut collection = None;
    unsafe { factory.GetSystemFontCollection(&mut collection, false)? };
    let Some(collection) = collection else {
        return Ok(Vec::new());
    };
    let count = unsafe { collection.GetFontFamilyCount() };
    // One damaged font must not hide the rest.
    Ok((0..count)
        .filter_map(|index| describe(&collection, index).ok().flatten())
        .collect())
}

/// The family at `index`, or `None` when it is not monospaced.
fn describe(collection: &IDWriteFontCollection, index: u32) -> Result<Option<InstalledFont>> {
    unsafe {
        let family = collection.GetFontFamily(index)?;
        let font = family.GetFirstMatchingFont(
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
        )?;
        if !font.cast::<IDWriteFont1>()?.IsMonospacedFont().as_bool() {
            return Ok(None);
        }
        Ok(Some(InstalledFont {
            family: family_name(&family.GetFamilyNames()?)?,
            monospace: true,
            nerd_icons: font.HasCharacter(POWERLINE_GLYPH)?.as_bool(),
            ligatures: has_ligatures(&font.CreateFontFace()?),
        }))
    }
}

/// The English name where there is one: it is what configurations are written with.
fn family_name(names: &IDWriteLocalizedStrings) -> Result<String> {
    unsafe {
        let mut index = 0;
        let mut exists = BOOL(0);
        names.FindLocaleName(w!("en-us"), &mut index, &mut exists)?;
        if !exists.as_bool() {
            index = 0;
        }
        let mut name = vec![0_u16; names.GetStringLength(index)? as usize + 1];
        names.GetString(index, &mut name)?;
        name.pop();
        Ok(String::from_utf16_lossy(&name))
    }
}

/// Whether the font substitutes glyphs the way programming ligatures do.
fn has_ligatures(face: &IDWriteFontFace) -> bool {
    let mut data = std::ptr::null_mut();
    let mut size = 0;
    let mut context = std::ptr::null_mut();
    let mut exists = BOOL(0);
    unsafe {
        let tag = u32::from_le_bytes(*b"GSUB");
        if face
            .TryGetFontTable(tag, &mut data, &mut size, &mut context, &mut exists)
            .is_err()
        {
            return false;
        }
        let found = exists.as_bool()
            && !data.is_null()
            && gsub_has_ligatures(std::slice::from_raw_parts(data.cast::<u8>(), size as usize));
        face.ReleaseFontTable(context);
        found
    }
}

/// Looks for `calt` or `liga` in a `GSUB` table's feature list.
fn gsub_has_ligatures(table: &[u8]) -> bool {
    let u16_at = |offset: usize| {
        let bytes = table.get(offset..offset + 2)?;
        Some(usize::from(u16::from_be_bytes([bytes[0], bytes[1]])))
    };
    // Version (4 bytes), script list offset, feature list offset.
    let Some(features) = u16_at(6) else {
        return false;
    };
    let count = u16_at(features).unwrap_or(0);
    // Each record is a tag and an offset.
    (0..count).any(|index| {
        let record = features + 2 + index * 6;
        matches!(table.get(record..record + 4), Some(b"calt" | b"liga"))
    })
}

#[cfg(test)]
mod tests {
    use super::gsub_has_ligatures;

    fn gsub(tags: &[&[u8; 4]]) -> Vec<u8> {
        let mut table = vec![0, 1, 0, 0, 0, 10, 0, 10, 0, 0];
        table.extend((tags.len() as u16).to_be_bytes());
        for tag in tags {
            table.extend(*tag);
            table.extend([0, 0]);
        }
        table
    }

    #[test]
    fn reads_ligature_features_from_gsub() {
        assert!(gsub_has_ligatures(&gsub(&[b"aalt", b"calt"])));
        assert!(gsub_has_ligatures(&gsub(&[b"liga"])));
        assert!(!gsub_has_ligatures(&gsub(&[b"aalt", b"zero"])));
        assert!(!gsub_has_ligatures(&[]));
        assert!(!gsub_has_ligatures(&gsub(&[b"calt"])[..12]));
    }
}
