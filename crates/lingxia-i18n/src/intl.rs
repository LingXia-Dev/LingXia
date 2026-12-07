//! The locale data `Intl` reads on QuickJS and HarmonyOS's JSVM, which have none of their own.
//! JavaScriptCore carries its own; elsewhere every Logic and View context loads this one blob.

/// The ICU4X data blob (`data/intl.postcard`, described by `data/intl.toml`).
pub static INTL_DATA: &[u8] = include_bytes!("../data/intl.postcard");

/// The Chinese and Japanese word dictionary `Intl.Segmenter` reads (`data/cjdict.postcard`, 2 MB),
/// a supplement to [`INTL_DATA`]; only with the `cjdict` feature, else Han and kana split one
/// character a word.
#[cfg(feature = "cjdict")]
pub static CJ_DICTIONARY: Option<&[u8]> = Some(include_bytes!("../data/cjdict.postcard"));
/// The Chinese and Japanese word dictionary `Intl.Segmenter` reads: not in this build.
#[cfg(not(feature = "cjdict"))]
pub static CJ_DICTIONARY: Option<&[u8]> = None;

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    fn check(blob: &[u8], key: &str) {
        let manifest = include_str!("../data/intl.toml");
        let named = manifest
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix(" = \""))
            .and_then(|rest| rest.strip_suffix('"'))
            .expect("the manifest names a sha256");
        let actual: String = Sha256::digest(blob)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            actual, named,
            "regenerate data/intl.toml's {key} with the blob"
        );
    }

    #[test]
    fn the_blob_is_the_one_its_manifest_names() {
        check(super::INTL_DATA, "sha256");
    }

    #[test]
    fn the_dictionary_is_the_one_its_manifest_names() {
        check(include_bytes!("../data/cjdict.postcard"), "cjdict_sha256");
    }
}
