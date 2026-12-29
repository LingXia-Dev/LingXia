use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone)]
struct TestHost {
    channel: Channel,
    package: UpdatePackageInfo,
    checksum: Option<String>,
    checksum_error: bool,
    pending_checksum: Option<String>,
    downloads: Arc<AtomicUsize>,
    exact_checks: Arc<AtomicUsize>,
    installed: bool,
    provider: bool,
    published: bool,
}

impl TestHost {
    fn new(channel: Channel) -> Self {
        Self {
            channel,
            package: UpdatePackageInfo {
                version: "1.0.0".into(),
                url: "https://example.test/package.tar.zst".into(),
                checksum_sha256: "new".into(),
                size: None,
                release_notes: None,
                min_runtime: None,
                authentication: None,
            },
            checksum: Some("old".into()),
            checksum_error: false,
            pending_checksum: None,
            downloads: Arc::new(AtomicUsize::new(0)),
            exact_checks: Arc::new(AtomicUsize::new(0)),
            installed: true,
            provider: true,
            published: true,
        }
    }
}

impl LxAppUpdateHost for TestHost {
    fn spawn_detached(&self, _: BoxFuture<'static, ()>) {
        unreachable!()
    }
    fn target_appid(&self) -> &str {
        "test-app"
    }
    fn channel(&self) -> Channel {
        self.channel
    }
    fn is_ota_managed(&self) -> bool {
        true
    }
    fn runtime_version(&self) -> &str {
        "1.0.0"
    }
    fn current_version_hint(&self) -> Option<String> {
        Some("1.0.0".into())
    }
    fn installed_version(&self) -> BoxFuture<'_, Result<Option<String>, UpdateError>> {
        Box::pin(async { Ok(Some("1.0.0".into())) })
    }
    fn installed_checksum(&self) -> BoxFuture<'_, Result<Option<String>, UpdateError>> {
        Box::pin(async {
            if self.checksum_error {
                Err(UpdateError::io("checksum unavailable"))
            } else {
                Ok(self.checksum.clone())
            }
        })
    }
    fn is_installed(&self) -> BoxFuture<'_, Result<bool, UpdateError>> {
        Box::pin(async { Ok(self.installed) })
    }
    fn check_latest_update<'a>(
        &'a self,
        _: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>> {
        Box::pin(async { Ok(self.published.then(|| self.package.clone())) })
    }
    fn check_exact_update<'a>(
        &'a self,
        _: &'a str,
    ) -> BoxFuture<'a, Result<Option<UpdatePackageInfo>, UpdateError>> {
        self.exact_checks.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(Some(self.package.clone())) })
    }
    fn has_downloaded_update<'a>(
        &'a self,
        version: &'a str,
        checksum: &'a str,
    ) -> BoxFuture<'a, Result<bool, UpdateError>> {
        Box::pin(async move {
            Ok(version == self.package.version
                && self.pending_checksum.as_deref() == Some(checksum))
        })
    }
    fn download_update<'a>(
        &'a self,
        _: &'a UpdatePackageInfo,
    ) -> BoxFuture<'a, Result<(), UpdateError>> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Ok(()) })
    }
    fn emit_update_ready(&self, _: &str) -> Result<(), UpdateError> {
        Ok(())
    }
    fn emit_update_failed(&self, _: &UpdatePackageInfo, _: UpdateError) -> Result<(), UpdateError> {
        Ok(())
    }
    fn is_bundled_available(&self) -> bool {
        false
    }
    fn register_builtin_bundle(&self) -> Result<(), UpdateError> {
        unreachable!()
    }
    fn has_update_provider(&self) -> bool {
        self.provider
    }
    fn log_warning(&self, _: &str) {}
}

#[tokio::test]
async fn exact_draft_version_downloads_republished_package() {
    let mut host = TestHost::new(Channel::Draft);
    host.pending_checksum = Some("old".into());
    ensure_target_version_ready(&host, "1.0.0").await.unwrap();
    assert_eq!(host.downloads.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn exact_draft_version_skips_installed_or_pending_checksum() {
    let mut host = TestHost::new(Channel::Draft);
    host.checksum = Some("new".into());
    ensure_target_version_ready(&host, "1.0.0").await.unwrap();
    assert_eq!(host.exact_checks.load(Ordering::SeqCst), 1);
    assert_eq!(host.downloads.load(Ordering::SeqCst), 0);

    host.checksum = None;
    host.pending_checksum = Some("new".into());
    ensure_target_version_ready(&host, "1.0.0").await.unwrap();
    assert_eq!(host.downloads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn exact_and_normal_installed_opens_do_not_wait_for_background_downloads() {
    let host = TestHost::new(Channel::Release);
    let _background = request_lock(&host).lock_owned().await;
    tokio::time::timeout(std::time::Duration::from_secs(1), async {
        ensure_first_install(&host).await.unwrap();
        ensure_target_version_ready(&host, "1.0.0").await.unwrap();
    })
    .await
    .expect("an installed release must open while a download owns the lock");
    assert_eq!(host.exact_checks.load(Ordering::SeqCst), 0);
    assert_eq!(host.downloads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn exact_version_older_than_the_install_is_rejected() {
    for channel in [Channel::Release, Channel::Draft] {
        let host = TestHost::new(channel);
        let err = ensure_target_version_ready(&host, "0.9.0")
            .await
            .unwrap_err();
        assert!(
            err.to_string().contains("downgrades are not supported"),
            "{err}"
        );
        assert_eq!(host.exact_checks.load(Ordering::SeqCst), 0);
        assert_eq!(host.downloads.load(Ordering::SeqCst), 0);
    }
}

#[tokio::test]
async fn an_app_nothing_can_install_is_not_installed() {
    let mut host = TestHost::new(Channel::Release);
    host.installed = false;
    host.provider = false;
    let error: lingxia_error::Error = ensure_first_install(&host).await.unwrap_err().into();
    assert_eq!(error.code(), lingxia_error::code::NOT_FOUND);
    assert_eq!(error.reason(), Some(crate::error::APP_NOT_INSTALLED_REASON));
}

#[tokio::test]
async fn an_app_the_provider_does_not_publish_is_only_not_found() {
    let mut host = TestHost::new(Channel::Release);
    host.installed = false;
    host.published = false;
    let error: lingxia_error::Error = ensure_first_install(&host).await.unwrap_err().into();
    assert_eq!(error.code(), lingxia_error::code::NOT_FOUND);
    assert_eq!(error.reason(), None);
}

#[test]
fn response_floor_does_not_identify_the_package_format() {
    let mut host = TestHost::new(Channel::Release);
    for (floor, allowed) in [
        ("0.1.0", true),
        ("1.0.9", true),
        ("1.1.0", false),
        ("bad", false),
    ] {
        host.package.min_runtime = Some(floor.into());
        assert_eq!(
            ensure_runtime_version_compatible(&host, &host.package).is_ok(),
            allowed,
            "{floor}"
        );
    }
}

#[tokio::test]
async fn exact_query_cannot_stage_another_version() {
    let host = TestHost::new(Channel::Release);
    assert!(ensure_target_version_ready(&host, "1.1.0").await.is_err());
    assert_eq!(host.downloads.load(Ordering::SeqCst), 0);
}
