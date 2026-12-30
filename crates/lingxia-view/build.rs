//! Names the View engine in one cfg, `view_engine`: the system's on Apple and HarmonyOS, and on
//! Windows JavaScriptCore when the host picks it, else QuickJS.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    sdk_runtimes();
    println!("cargo:rustc-check-cfg=cfg(view_engine, values(\"jscore\", \"jsvm\", \"quickjs\"))");
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    let windows_jscore = std::env::var_os("CARGO_FEATURE_WINDOWS_JSCORE").is_some();
    let engine = match (os.as_str(), env.as_str()) {
        ("ios" | "macos", _) => "jscore",
        (_, "ohos") => "jsvm",
        ("windows", _) if windows_jscore => "jscore",
        _ => "quickjs",
    };
    println!("cargo:rustc-cfg=view_engine=\"{engine}\"");
}

// Historical releases keep their JS bindings alongside the native wire readers.
fn sdk_runtimes() {
    use std::{env, fs, path::Path};
    let dir = Path::new("src/engine/sdk-runtimes");
    println!("cargo:rerun-if-changed={}", dir.display());
    let mut entries = Vec::new();
    for item in fs::read_dir(dir).expect("View runtime history") {
        let file = item.unwrap().path();
        if file.extension().is_some_and(|ext| ext == "js") {
            let stem = file.file_stem().unwrap().to_str().unwrap();
            let (abi, hash) = stem.split_once('-').expect("expected <abi>-<hash>.js");
            let abi = abi.parse::<u32>().expect("numeric View ABI");
            assert!(
                hash.len() == 16
                    && hash
                        .bytes()
                        .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
            );
            entries.push(format!(r#"({abi}, "{hash}", include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/engine/sdk-runtimes/{stem}.js")))"#));
        }
    }
    entries.sort();
    let out = Path::new(&env::var_os("OUT_DIR").unwrap()).join("sdk-runtimes.rs");
    fs::write(out, format!("&[{}]", entries.join(",\n"))).unwrap();
}
