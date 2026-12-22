//! Names the View engine in one cfg, `view_engine`: the system's on Apple and HarmonyOS, and on
//! Windows JavaScriptCore when the host picks it, else QuickJS.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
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
