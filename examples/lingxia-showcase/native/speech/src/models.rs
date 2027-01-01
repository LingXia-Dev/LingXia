use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
};

const BASE: &str = "https://raw.githubusercontent.com/dkaraush/tinyasr/388ffb2eb7d3ba39d9c6b39272f2d6a47b1dc454/models";
#[derive(Clone, Copy)]
pub(super) struct Pack {
    pub code: &'static str,
    file: &'static str,
    bytes: u32,
    raw: u64,
    digest: &'static str,
}
// One verified file can serve several decoder languages. Prefer the original
// English pack for compatibility with existing installs.
const PACKS: &[(&[&str], Pack)] = &[
    (
        &["am"],
        Pack {
            code: "",
            file: "am.tzf",
            bytes: 36730123,
            raw: 41182851,
            digest: "a055c0c0e7b50a5ee20f1a7185f8da096138e3f6f863abac93cb2eae8f4b59e6",
        },
    ),
    (
        &[
            "ar",
            "ar-EG",
            "ar-Levantine",
            "ar-Gulf",
            "ar-IQ",
            "ar-MA",
            "ar-DZ",
            "ar-TN",
            "ar-LY",
            "ar-SD",
            "ar-YE",
            "ar-MR",
        ],
        Pack {
            code: "",
            file: "ar.tzf",
            bytes: 31288207,
            raw: 47732701,
            digest: "9d7104277ee5cb5e6e2b66ad135ea1eea841ea43b1eb4108227e1ad47bcfaf41",
        },
    ),
    (
        &["be"],
        Pack {
            code: "",
            file: "be.tzf",
            bytes: 36771925,
            raw: 41182431,
            digest: "9a7deed4e0a6d5e9a6c700b4f50a450fccd0866c13aebea8cd6600aca3491e40",
        },
    ),
    (
        &["bg", "sr", "sr_latn", "hr", "bs", "sl", "mk"],
        Pack {
            code: "",
            file: "bg-sr-hr-bs-sl-mk.tzf",
            bytes: 36792926,
            raw: 41178617,
            digest: "e368b3d48c6cf6d33f7b601eda3eed32c29240ac84ee03950daedcc41e4f9eb3",
        },
    ),
    (
        &["bn"],
        Pack {
            code: "",
            file: "bn.tzf",
            bytes: 35834382,
            raw: 40115488,
            digest: "4ffebaba81f6b29ea4a17e36c7027469b582ef53bd813c640176db3418bb8d04",
        },
    ),
    (
        &["el"],
        Pack {
            code: "",
            file: "el.tzf",
            bytes: 35845004,
            raw: 40113843,
            digest: "1812d4438bf59356ffc03658f2a6889b59a7dec00269f3735a0c7465e55c5c6a",
        },
    ),
    (
        &["es", "it", "pt"],
        Pack {
            code: "",
            file: "en-es-it-pt.tzf",
            bytes: 32201841,
            raw: 36923569,
            digest: "93d31b5893148bc52012611ad0075fd84d1b51eee5b32bac8fca39fa1c8afdf3",
        },
    ),
    (
        &["km"],
        Pack {
            code: "",
            file: "en-km.tzf",
            bytes: 30127841,
            raw: 34618350,
            digest: "5ab914b9d8e694ebfbb97483e732b0988ba2921baf4d36ce65f75182ca8d92d1",
        },
    ),
    (
        &["en", "ru", "uk"],
        Pack {
            code: "",
            file: "en-ru-uk.tzf",
            bytes: 33400935,
            raw: 38257705,
            digest: "78ab8bfdf294829dcc804ec9403283bb9ce4e69483ea59812c49ea5934b7ee69",
        },
    ),
    (
        &["fa"],
        Pack {
            code: "",
            file: "fa.tzf",
            bytes: 35815700,
            raw: 40114515,
            digest: "a80a02ad9ebf8d07b44ab748f7117a76406dab060b4db24d919095e4aab18d8e",
        },
    ),
    (
        &["fr", "de"],
        Pack {
            code: "",
            file: "fr-de.tzf",
            bytes: 32274593,
            raw: 37013290,
            digest: "18d414e8063fc51930fde88790432d1072043f8a23962c494371471d3cdbb4dc",
        },
    ),
    (
        &["gu", "pa", "si", "or", "as"],
        Pack {
            code: "",
            file: "gu-bn-pa-si-or-as.tzf",
            bytes: 38290793,
            raw: 42788832,
            digest: "51e11a0bd0b8f4d5ca1f5fd30211fb9f5f06e9de6a19a7a14af079e7c96bbab1",
        },
    ),
    (
        &["he"],
        Pack {
            code: "",
            file: "he.tzf",
            bytes: 37799563,
            raw: 42249722,
            digest: "5e31c234cc34fa53237b0064ddf077f2d82379948b7897390817b63c9e6e02bf",
        },
    ),
    (
        &["hi", "hi-Deva", "mr", "mr-Deva", "ur"],
        Pack {
            code: "",
            file: "hi-mr-ur.tzf",
            bytes: 31845599,
            raw: 42916681,
            digest: "8b936c34c4aa1857425c016e5e304db87419129d3509835fd539ade5ddd4a133",
        },
    ),
    (
        &["hu", "fi", "et"],
        Pack {
            code: "",
            file: "hu-fi-et.tzf",
            bytes: 37774766,
            raw: 42240304,
            digest: "0195c174615b8ebf537631b4d7e701afccb4267fbca371d0db6b58ab89790566",
        },
    ),
    (
        &["id", "ms"],
        Pack {
            code: "",
            file: "id-ms.tzf",
            bytes: 31307751,
            raw: 37020915,
            digest: "6cf71c6dff66da4e56b82cba4aa1b2042674cd3da3ba599e84e9fdf9b3533b3b",
        },
    ),
    (
        &["ja", "ja-Hira", "ja-Kana"],
        Pack {
            code: "",
            file: "ja.tzf",
            bytes: 38764152,
            raw: 43302166,
            digest: "a26b9d0a81371d26fd8bb53feff6488051496d9843da86a74f5838dc560b6da8",
        },
    ),
    (
        &["ka", "hy"],
        Pack {
            code: "",
            file: "ka-hy.tzf",
            bytes: 36813389,
            raw: 41183471,
            digest: "597b4283e5d0656afa6442e6e01d080370b4706e089fc518c429cc75a971d2df",
        },
    ),
    (
        &["kk", "ky"],
        Pack {
            code: "",
            file: "kk-ky.tzf",
            bytes: 37766871,
            raw: 42249763,
            digest: "10a4794ec58ad81a25be9e41e15c06f7a0e8fb567091730cdf69309a50a094fd",
        },
    ),
    (
        &["ko"],
        Pack {
            code: "",
            file: "ko.tzf",
            bytes: 37771646,
            raw: 42241406,
            digest: "e35c44fd5da9f41daed7a7a2f18ef5cf3c00946a828de698258a28dce367dc4b",
        },
    ),
    (
        &["ku-Kurmanji", "ku-Sorani"],
        Pack {
            code: "",
            file: "ku.tzf",
            bytes: 36787172,
            raw: 41178347,
            digest: "0c0a05fb7876b20ebe3abbe58ccddf56f2294561bd75ee175e4a8939f26d20ca",
        },
    ),
    (
        &["lt", "lv"],
        Pack {
            code: "",
            file: "lt-lv.tzf",
            bytes: 36807639,
            raw: 41175992,
            digest: "6b9cd898258b9e7eef85879e0b41a2af56e91ca6975aa5a570ef3e5f3b388148",
        },
    ),
    (
        &["mn"],
        Pack {
            code: "",
            file: "mn.tzf",
            bytes: 36715471,
            raw: 41184009,
            digest: "499b413f1e53cedb90c535c62ed024622130e67bfe0762fcf4b8a075b583d32d",
        },
    ),
    (
        &["my"],
        Pack {
            code: "",
            file: "my.tzf",
            bytes: 35838550,
            raw: 40117529,
            digest: "98a6517d220300f8fe9ff2a40b54097a0157149f2efbdf3bc453377b4c65ea09",
        },
    ),
    (
        &["nl", "sv", "no-Bokmål", "no-Nynorsk", "da", "is", "af"],
        Pack {
            code: "",
            file: "nl-sv-no-da-is-af.tzf",
            bytes: 38278216,
            raw: 42774575,
            digest: "e1e95c3cee91f2c3f812ef772588260b91312858924b791976af831baa1604be",
        },
    ),
    (
        &["pl", "cs", "sk"],
        Pack {
            code: "",
            file: "pl-cs-sk.tzf",
            bytes: 31813790,
            raw: 39697123,
            digest: "85fe86f3c4dd21c290d8e564def1b3c0b45c92590a39f17baf3205d16189ca84",
        },
    ),
    (
        &["ro", "sq"],
        Pack {
            code: "",
            file: "ro-sq.tzf",
            bytes: 36809390,
            raw: 41175750,
            digest: "4e87e1938a0ec5c6e709c9e8188cb206e70c85abaa02097ce4ea2d7e6da335bf",
        },
    ),
    (
        &["ta", "te", "kn", "ml"],
        Pack {
            code: "",
            file: "ta-te-kn-ml.tzf",
            bytes: 38749394,
            raw: 43324246,
            digest: "f00f25e36f8c93b2fa5dc013551082da6084efc23154eab9f60aaf35500659e4",
        },
    ),
    (
        &["tg"],
        Pack {
            code: "",
            file: "tg.tzf",
            bytes: 36742404,
            raw: 41182427,
            digest: "1b08f1e609a6d5f92e7f1e38ef9177318736edba49846278df07078a0ae0fd21",
        },
    ),
    (
        &["th", "lo"],
        Pack {
            code: "",
            file: "th-lo.tzf",
            bytes: 36804890,
            raw: 41183271,
            digest: "2d80ed75a6ac3e7e7bf7a584f8ec3c879e82f100e5d0a5559147623e1764a42e",
        },
    ),
    (
        &["tk"],
        Pack {
            code: "",
            file: "tk.tzf",
            bytes: 36778359,
            raw: 41178490,
            digest: "949368e54cf9627e7efb169359b4efbc371a05f72db30a0065d5cb939d579fac",
        },
    ),
    (
        &["tr", "az"],
        Pack {
            code: "",
            file: "tr-az.tzf",
            bytes: 31313514,
            raw: 37020527,
            digest: "7026d94521e77c9a85daa14a24a5b255cb27fce9455de2bb4d1c92a3ff2cd3e6",
        },
    ),
    (
        &["tt", "ba"],
        Pack {
            code: "",
            file: "tt-ba.tzf",
            bytes: 37754690,
            raw: 42248672,
            digest: "ec7282b816c9a8f2086b3ca97ee88a585f14b576c27fed3679b79039700b326c",
        },
    ),
    (
        &["uz-Latn", "uz-Latin-Russian", "uz-Cyrl"],
        Pack {
            code: "",
            file: "uz.tzf",
            bytes: 34192850,
            raw: 39151265,
            digest: "1d792a998e99f902e9fb5222efcbf9c0672bcd933f7b547f796dc5e29586058a",
        },
    ),
    (
        &["vi"],
        Pack {
            code: "",
            file: "vi.tzf",
            bytes: 36794081,
            raw: 41179177,
            digest: "6c4f2ad58ad6444bae8c636c98d0ed6ef8305f266bac5769d948dcb366ade31f",
        },
    ),
    (
        &["yue"],
        Pack {
            code: "",
            file: "yue.tzf",
            bytes: 39728127,
            raw: 44359429,
            digest: "a1976fee77ded43003a17bfd6c77645b264c79b3d09543e2bb07d26fa648132c",
        },
    ),
    (
        &["zh-Hans", "zh-Hant"],
        Pack {
            code: "",
            file: "zh.tzf",
            bytes: 37248441,
            raw: 49852403,
            digest: "77e634e6b16298862169df056b9f279dc9d4fd13f982eccc4f690c86a35e1bdd",
        },
    ),
];
pub(super) const VAD: Pack = Pack {
    code: "",
    file: "silero_vad.onnx",
    bytes: 1936861,
    raw: 2204103,
    digest: "f6f4407b41e05e277e7f5cfd9b9ae957b1dfe763c6076a934734c0b448e09b31",
};

pub(super) fn pack(language: &str) -> Result<Pack> {
    let language = if language == "zh" {
        "zh-Hans"
    } else {
        language
    };
    for &(languages, pack) in PACKS {
        if let Some(&code) = languages.iter().find(|&&code| code == language) {
            return Ok(Pack { code, ..pack });
        }
    }
    Err(Error::invalid_arg("unsupported language"))
}

impl Pack {
    pub fn path(self, dir: &Path) -> PathBuf {
        dir.join(format!("{}-{}", self.file, self.digest))
    }
    async fn present(self, dir: &Path) -> bool {
        tokio::fs::metadata(self.path(dir))
            .await
            .is_ok_and(|m| m.is_file() && m.len() == self.raw)
    }
}

async fn missing(dir: &Path, lang: &str) -> Result<Vec<Pack>> {
    let mut missing = Vec::new();
    for item in [VAD, pack(lang)?] {
        if !item.present(dir).await {
            missing.push(item);
        }
    }
    Ok(missing)
}

pub(super) async fn status(dir: &Path, lang: &str) -> Result<SpeechPack> {
    let missing = missing(dir, lang).await?;
    Ok(SpeechPack {
        installed: missing.is_empty(),
        missing: missing
            .into_iter()
            .map(|item| SpeechFile {
                url: format!("{BASE}/{}.gz", item.file),
                bytes: item.bytes,
            })
            .collect(),
    })
}

async fn erase(path: PathBuf) -> Result<()> {
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(Error::io("cannot delete speech model")),
    }
}
pub(super) async fn remove(dir: &Path, lang: &str) -> Result<SpeechPack> {
    erase(pack(lang)?.path(dir)).await?;
    for &(_, model) in PACKS {
        if model.present(dir).await {
            return status(dir, lang).await;
        }
    }
    erase(VAD.path(dir)).await?;
    status(dir, lang).await
}

fn unpack(source: &Path, dir: &Path, item: Pack) -> Result<()> {
    let mut output = tempfile::NamedTempFile::new_in(dir)?;
    let mut decoder = flate2::read::GzDecoder::new(File::open(source)?).take(item.raw + 1);
    let mut hash = Sha256::new();
    let mut buf = [0; 65536];
    let mut count = 0;
    loop {
        let n = decoder.read(&mut buf)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        hash.update(&buf[..n]);
        output.write_all(&buf[..n])?;
    }
    let digest = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    if count != item.raw || digest != item.digest {
        return Err(Error::invalid_data("model integrity check failed"));
    }
    output.as_file().sync_all()?;
    output
        .persist(item.path(dir))
        .map_err(|e| Error::io(e.to_string()))?;
    Ok(())
}

/// Verifies, unpacks and deletes the files Logic downloaded, in the order `status` listed them.
pub(super) async fn install(dir: &Path, lang: &str, files: Vec<PathBuf>) -> Result<SpeechPack> {
    let missing = missing(dir, lang).await?;
    if files.len() != missing.len() {
        return Err(Error::invalid_arg("expected one file per missing entry"));
    }
    let root = dir.to_owned();
    tokio::task::spawn_blocking(move || {
        for (item, file) in missing.into_iter().zip(files) {
            unpack(&file, &root, item)?;
            let _ = std::fs::remove_file(file);
        }
        Ok::<_, Error>(())
    })
    .await
    .map_err(|_| Error::internal("model unpack failed"))??;
    status(dir, lang).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoder_languages_share_files_but_keep_distinct_codes() {
        for &(languages, model) in PACKS {
            for &language in languages {
                let selected = pack(language).unwrap();
                assert_eq!(selected.file, model.file);
                assert_eq!(selected.code, language);
            }
        }
        assert_eq!(pack("zh").unwrap().file, pack("zh-Hant").unwrap().file);
        assert_eq!(pack("ru").unwrap().file, pack("en").unwrap().file);
        assert!(pack("../model").is_err());
    }
}
