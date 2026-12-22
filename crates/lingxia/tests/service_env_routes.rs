//! `serviceEnv.*` serve the Control app and control surfaces only, as every host links them.

use lingxia::AppSessionClass;
use serde_json::{Value, json};

#[tokio::test(flavor = "multi_thread")]
async fn the_service_env_routes_admit_the_control_app_and_surfaces_only() {
    let guest = lingxia::test_host!(lingxia);
    for (route, input) in [
        ("serviceEnv.get", json!(null)),
        ("serviceEnv.set", json!({ "env": "prod" })),
    ] {
        // A refused caller is told the route is not there, as for a route that does not exist.
        let err = guest.call::<Value>(route, input).await.unwrap_err();
        assert!(err.to_string().contains("E_NOT_FOUND"), "{route}: {err}");
    }

    for class in [AppSessionClass::ControlApp, AppSessionClass::ControlSurface] {
        let host = lingxia::test_host!(lingxia).as_class(class);
        let state = host.call::<Value>("serviceEnv.get", ()).await.unwrap();
        for env in ["buildEnv", "serviceEnv", "nextLaunchEnv"] {
            let value = state[env].as_str().unwrap_or_default();
            assert!(["dev", "prod"].contains(&value), "{class:?} {env}: {state}");
        }
        assert!(state["available"].is_array(), "{state}");
        assert!(state["canSwitch"].is_boolean(), "{state}");

        let err = host
            .call::<Value>("serviceEnv.set", json!({ "env": "staging" }))
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("E_INVALID_ARG"),
            "{class:?}: {err}"
        );
    }
}
