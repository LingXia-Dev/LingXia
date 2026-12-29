use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use tokio::sync::Notify;

fn __lingxia_install_routes() {}

struct Offline(Arc<Notify>);

impl lxapp::FingerprintProvider for Offline {}
impl lxapp::PushNotificationProvider for Offline {}
impl lxapp::UpdateProvider for Offline {
    fn check_update<'a>(
        &'a self,
        target: lxapp::UpdateTarget,
    ) -> lxapp::BoxFuture<'a, Result<Option<lxapp::UpdatePackageInfo>, lxapp::ProviderError>> {
        Box::pin(async move {
            if matches!(target, lxapp::UpdateTarget::LxApp { id, .. } if id == "com.example.retry")
            {
                return Err(lxapp::ProviderError::network("offline"));
            }
            self.0.notify_one();
            std::future::pending().await
        })
    }
}

struct SlowRegistry {
    checking: Arc<Notify>,
    answer: Arc<Notify>,
}

impl lxapp::LxAppRegistryProvider for SlowRegistry {
    fn fetch_registry_info<'a>(
        &'a self,
        _: lxapp::LxAppRegistryRequest<'a>,
    ) -> lxapp::BoxFuture<'a, Result<Option<lxapp::LxAppRegistryInfo>, lxapp::ProviderError>> {
        Box::pin(async move {
            self.checking.notify_one();
            self.answer.notified().await;
            Ok(None)
        })
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn home_is_released_before_the_update_provider_answers() {
    let checking = Arc::new(Notify::new());
    lxapp::register_provider(Box::new(Offline(checking.clone())));
    let store = lingxia::test_store!();
    let home = "com.example.home";
    let config = json!({
        "productName": "Test", "productVersion": "1.0.0",
        "homeAppId": home, "homeAppVersion": "1.0.0",
        "updateTrustedPublicKeys": ["6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"]
    });
    lingxia_host_config::AppConfig::parse_and_validate(&config.to_string())
        .and_then(lingxia_host_config::set_app_config)
        .unwrap();
    let package = tempfile::tempdir().unwrap();
    let manifest = json!({
        "minRuntime": env!("CARGO_PKG_VERSION"),
        "appId": home, "version": "1.0.0", "logic": false,
        "pages": [{ "name": "home", "path": "pages/home/index" }]
    });
    std::fs::write(package.path().join("lxapp.json"), manifest.to_string()).unwrap();
    store.stage(package.path()).unwrap();
    store.make_live(home).unwrap();

    let released = Arc::new(AtomicBool::new(false));
    let release = released.clone();
    let prepare = lxapp::prepare_lxapp_open("com.example.missing", lxapp::Channel::Release);
    let preparing = lxapp::__private::ON_NETWORK_NEEDED.scope(
        Box::new(move || release.store(true, Ordering::SeqCst)),
        prepare,
    );
    tokio::select! {
        result = preparing => panic!("the provider never answers: {result:?}"),
        _ = checking.notified() => assert!(released.load(Ordering::SeqCst)),
    }
    let error = lxapp::prepare_lxapp_open("com.example.retry", lxapp::Channel::Release)
        .await
        .unwrap_err();
    assert_eq!(error.reason(), Some("networkUnavailable"));

    // A link to the installed home itself must keep its turn through the registry check.
    let answer = Arc::new(Notify::new());
    lxapp::register_lxapp_registry_provider(Box::new(SlowRegistry {
        checking: checking.clone(),
        answer: answer.clone(),
    }));
    let prepare = lxapp::__private::ON_NETWORK_NEEDED.scope(
        Box::new(|| panic!("the registry released home")),
        lxapp::prepare_lxapp_open(home, lxapp::Channel::Release),
    );
    tokio::pin!(prepare);
    tokio::select! {
        result = &mut prepare => panic!("the registry has not answered: {result:?}"),
        _ = checking.notified() => {}
    }
    answer.notify_one();
    prepare.await.unwrap();
}
