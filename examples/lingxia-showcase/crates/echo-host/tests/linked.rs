//! The host crate's build script finds the extension it depends on and installs it.

use serde_json::json;

#[tokio::test(flavor = "multi_thread")]
async fn a_dependency_on_an_extension_links_it() {
    let host = lingxia::test_host!(lingxia_example_extension_host);
    assert_eq!(
        lingxia::host::linked_extension_version("com.example.echo"),
        Some("1.3.0")
    );
    let reply: serde_json::Value = host
        .call("echo.say", json!({ "text": "hi" }))
        .await
        .expect("the extension's route is installed with the host's");
    assert_eq!(reply, json!({ "text": "hi" }));
}
