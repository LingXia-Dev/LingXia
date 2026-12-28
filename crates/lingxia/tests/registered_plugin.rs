//! On the prod service a development host installs the plugin it registered only when that is
//! signed for its own key, the newest in its range, and says so when it cannot be had.

mod plugin_shop;
#[allow(dead_code)]
mod plugin_views;

use lingxia_update::public_key_base64url;
use lxapp::ProviderErrorCode;
use lxapp::plugin_page::{
    self, PluginPagePlacement, PluginPageRequest, RegisteredPlugin, prepare_registered_plugin,
    register_owner,
};
use plugin_shop::{
    OTHER, OWNER, PLUGIN, Project, STRANGER, answers, launched_for, open_project, refused,
};
use serde_json::json;
use std::time::Duration;

const PUBLISHER: [u8; 32] = [7; 32];

#[test]
fn a_development_host_gets_its_signed_plugin_or_says_why_not() {
    launched_for("prod", signed_or_refused());
}

async fn signed_or_refused() {
    let Project {
        store,
        home,
        shop,
        files: _files,
    } = open_project(|| {
        register_owner(OWNER, PLUGIN, "^1.0.0", &[public_key_base64url(&PUBLISHER)]).unwrap();
    });
    let here = lxapp::SDK_RUNTIME_VERSION;

    assert_eq!(
        refused().await,
        (
            "E_NOT_FOUND".into(),
            None,
            "The server has no released version of the plugin account.".into()
        )
    );
    for code in [ProviderErrorCode::Network, ProviderErrorCode::Timeout] {
        answers(PLUGIN, Err(code));
        let (code, _, message) = refused().await;
        assert_eq!(code, "E_NETWORK");
        assert_eq!(
            message,
            "Could not download the plugin account. Check the network connection, then try again."
        );
    }
    answers(
        PLUGIN,
        shop.package(PLUGIN, "2.0.0", here, Some(&PUBLISHER)),
    );
    let (code, _, message) = refused().await;
    assert_eq!(code, "E_NOT_FOUND");
    assert_eq!(
        message,
        "The newest version of the plugin account is 2.0.0, but this app asks for ^1.0.0."
    );
    answers(
        PLUGIN,
        shop.package(PLUGIN, "1.2.0", "99.0.0", Some(&PUBLISHER)),
    );
    let (code, reason, message) = refused().await;
    assert_eq!(code, "E_NOT_SUPPORTED");
    assert_eq!(reason.as_deref(), Some("hostUpgradeRequired"));
    assert_eq!(
        message,
        format!("The plugin account 1.2.0 needs LingXia 99.0 or later; this app has {here}.")
    );
    for signer in [None, Some(&STRANGER)] {
        answers(PLUGIN, shop.package(PLUGIN, "1.2.0", here, signer));
        let (code, _, message) = refused().await;
        assert_eq!(code, "E_INVALID_DATA");
        assert_eq!(
            message,
            "The plugin account 1.2.0 was not installed: its signature is missing or not from a \
             publisher this app trusts."
        );
    }

    let package = shop.package(PLUGIN, "1.2.0", here, Some(&PUBLISHER));
    let path = format!("/{PLUGIN}-1.2.0");
    shop.archives.lock().unwrap().insert(path, b"cut".to_vec());
    answers(PLUGIN, package);
    let (code, _, message) = refused().await;
    assert_eq!(code, "E_INVALID_DATA");
    assert_eq!(
        message,
        "The plugin account 1.2.0 was not installed: the download is damaged."
    );

    // An unsigned package is fine for the project's own plugin: this build is a dev one.
    answers(OTHER, shop.package(OTHER, "1.0.0", here, None));
    home.wait_launch_settled().await;
    let ask =
        r#"requirePlugin("pay").then(() => "in", error => error.code + ": " + error.message)"#;
    assert_eq!(home.eval_logic(ask.into()).await.unwrap(), json!("in"));

    // Two asks at once share one install.
    answers(
        PLUGIN,
        shop.package(PLUGIN, "1.2.0", here, Some(&PUBLISHER)),
    );
    let ready = RegisteredPlugin {
        version: "1.2.0".into(),
        declared_by_home: false,
    };
    let (one, two) = tokio::join!(prepare_registered_plugin(), prepare_registered_plugin());
    assert_eq!((one.unwrap(), two.unwrap()), (ready.clone(), ready.clone()));
    drop(home);

    // A newer version comes down beside the running one and runs from the next start on. What is
    // there runs without the server, and after a refusal.
    answers(PLUGIN, Err(ProviderErrorCode::Network));
    assert_eq!(prepare_registered_plugin().await.unwrap(), ready);
    answers(PLUGIN, shop.package(PLUGIN, "1.3.0", here, None));
    assert_eq!(prepare_registered_plugin().await.unwrap(), ready);
    answers(
        PLUGIN,
        shop.package(PLUGIN, "1.3.0", here, Some(&PUBLISHER)),
    );
    assert_eq!(prepare_registered_plugin().await.unwrap(), ready);
    let mut version = String::new();
    for _ in 0..100 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        // The plugin has no page, but asking for one starts the owner's Logic, which can end.
        let page = plugin_page::open(PluginPageRequest::new(PLUGIN), PluginPagePlacement::Cover);
        let refused = page.await.err().unwrap();
        assert_eq!(refused.code(), "E_NOT_FOUND", "{refused}");
        assert!(store.preempt(OWNER));
        version = prepare_registered_plugin().await.unwrap().version;
        if version == "1.3.0" {
            break;
        }
    }
    assert_eq!(version, "1.3.0");
}
