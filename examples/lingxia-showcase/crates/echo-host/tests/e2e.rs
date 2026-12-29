//! The extension end to end on this machine: the host's build script links it, an lxapp's
//! manifest requires it at install, that lxapp's Logic calls it, the registry authorizes it.

use lingxia::provider::{
    BoxFuture, LxAppPermissions, LxAppRegistryInfo, LxAppRegistryProvider, LxAppRegistryRequest,
    ProviderError,
};
use lingxia::testing::TestApp;
use serde_json::{Value, json};
use std::path::Path;

const HOME: &str = "com.example.echo-home";

/// Grants by app id; an app it does not name keeps the unrestricted default.
struct Registry;

impl LxAppRegistryProvider for Registry {
    fn fetch_registry_info<'a>(
        &'a self,
        app: LxAppRegistryRequest<'a>,
    ) -> BoxFuture<'a, Result<Option<LxAppRegistryInfo>, ProviderError>> {
        let privileges: Option<&[&str]> = match app.appid {
            "com.example.granted" => Some(&["com.example.echo"]),
            "com.example.restricted" | HOME => Some(&["downloads"]),
            _ => None,
        };
        let info = privileges.map(|privileges| LxAppRegistryInfo {
            permissions: Some(LxAppPermissions::privileges(privileges.iter().copied())),
            ..Default::default()
        });
        Box::pin(async move { Ok(info) })
    }
}

/// The sample app as `appid` at `version`, needing the extension at `line`; `""` leaves it out.
fn package(appid: &str, version: &str, line: &str) -> tempfile::TempDir {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/echo-app");
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(sample.join("logic.js"), dir.path().join("logic.js")).unwrap();
    let mut manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(sample.join("lxapp.json")).unwrap()).unwrap();
    manifest["appId"] = json!(appid);
    manifest["version"] = json!(version);
    if line.is_empty() {
        manifest.as_object_mut().unwrap().remove("nativeExtensions");
    } else {
        manifest["nativeExtensions"] = json!({ "com.example.echo": line });
    }
    std::fs::write(dir.path().join("lxapp.json"), manifest.to_string()).unwrap();
    dir
}

async fn say(app: &TestApp, text: &str) -> lingxia::Result<Value> {
    app.eval(&format!("echo.say({text:?})")).await
}

async fn said(app: &TestApp) -> u32 {
    app.eval("echo.said()").await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_lxapp_installs_against_the_linked_extension_and_calls_it_from_logic() {
    let store = lingxia::test_store!(lingxia_example_extension_host)
        .home(HOME)
        .registry(Registry);

    // Install: the host links 1.3.0, so a 1.3 requirement installs and a 2.0 one does not.
    let first = store
        .install(package("com.example.open", "1.0.0", "1.3"))
        .unwrap();
    assert_eq!(first.version(), "1.0.0");
    let refused = store
        .install(package("com.example.future", "1.0.0", "2.0"))
        .err()
        .unwrap();
    assert!(
        refused.to_string().contains("com.example.echo"),
        "{refused}"
    );

    // Logic dispatch, and one extension state shared by every lxapp that uses it.
    assert_eq!(say(&first, "hi").await.unwrap(), json!({ "text": "hi" }));
    let second = store
        .install(package("com.example.granted", "1.0.0", "1.3"))
        .unwrap();
    say(&second, "again").await.unwrap();
    assert_eq!(said(&first).await, 2);
    // Host code, such as an agent, holds the same state.
    let held = echo::open().await.unwrap();
    assert_eq!(held.said(), 2);
    drop(held);

    // The registry decides who reaches it; the home app needs no grant.
    let restricted = store
        .install(package("com.example.restricted", "1.0.0", "1.3"))
        .unwrap();
    let denied = say(&restricted, "no").await.unwrap_err();
    assert_eq!(denied.code(), "E_NOT_FOUND", "{denied:?}");
    // Only an lxapp that declares the extension may call it.
    let undeclared = store
        .install(package("com.example.undeclared", "1.0.0", ""))
        .unwrap();
    let denied = say(&undeclared, "no").await.unwrap_err();
    assert_eq!(denied.code(), "E_NOT_FOUND", "{denied:?}");
    store.close(undeclared).unwrap();
    let home = store.install(package(HOME, "1.0.0", "1.3")).unwrap();
    say(&home, "home").await.unwrap();
    assert_eq!(said(&second).await, 3);

    // The state outlives one user and ends with the last; the next use activates it anew.
    for app in [first, second, home] {
        store.close(app).unwrap();
    }
    store.close(restricted).unwrap();
    let reopened = store
        .install(package("com.example.open", "1.0.0", "1.3"))
        .unwrap();
    assert_eq!(said(&reopened).await, 0);

    // An update needing a newer extension is refused, and the installed version opens instead.
    store.close(reopened).unwrap();
    let kept = store
        .install(package("com.example.open", "1.1.0", "1.4"))
        .unwrap();
    assert_eq!(kept.version(), "1.0.0");
    say(&kept, "still here").await.unwrap();

    // A channel Logic left open ends when that Logic does.
    let held = echo::open().await.unwrap();
    let reply: Value = kept.eval("echo.chat('hi')").await.unwrap();
    assert_eq!(reply, json!({ "text": "hi" }));
    assert_eq!(held.chats(), 1);
    store.close(kept).unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while held.chats() > 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "the channel outlived its Logic"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(
        held.last_end().as_deref(),
        Some("E_ABORT"),
        "told, not dropped"
    );
}
