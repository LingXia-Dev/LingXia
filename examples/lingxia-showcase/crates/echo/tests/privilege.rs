//! An extension's routes need the caller's registry privilege class, the extension's id.

use lingxia::provider::LxAppPermissions;
use lingxia::testing::TestHost;
use serde_json::json;

async fn say(host: TestHost) -> lingxia::Result<serde_json::Value> {
    host.call("echo.say", json!({ "text": "hi" })).await
}

#[tokio::test(flavor = "multi_thread")]
async fn the_registry_grant_decides_who_reaches_an_extension() {
    let host = || lingxia::test_host!(lingxia_example_echo);
    assert!(
        say(host()).await.is_ok(),
        "no registry grant: default allow"
    );
    let granted = LxAppPermissions::privileges(["com.example.echo"]);
    assert!(say(host().with_permissions(granted)).await.is_ok());
    let other = LxAppPermissions::privileges(["downloads"]);
    let denied = say(host().with_permissions(other)).await.unwrap_err();
    assert_eq!(denied.code(), "E_NOT_FOUND", "{denied}");
}
