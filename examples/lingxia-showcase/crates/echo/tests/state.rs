//! `Ext<T>` is one state for every lxapp, dropped when the last lxapp that used it closes.

use lingxia::testing::TestHost;
use serde_json::json;

async fn said(host: &TestHost) -> u32 {
    host.call("echo.said", ()).await.unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn extension_state_is_shared_and_ends_with_its_last_user() {
    let host = || lingxia::test_host!(lingxia_example_echo);
    let first = host();
    let second = host();
    first
        .call::<serde_json::Value>("echo.say", json!({ "text": "a" }))
        .await
        .unwrap();
    second
        .call::<serde_json::Value>("echo.say", json!({ "text": "b" }))
        .await
        .unwrap();
    assert_eq!(said(&first).await, 2, "both lxapps share one state");

    drop(first);
    assert_eq!(said(&second).await, 2, "a remaining user keeps it");
    drop(second);
    assert_eq!(said(&host()).await, 0, "the last user's close dropped it");
}
