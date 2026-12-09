//! A real lxapp session for Rust route tests; `lingxia::testing` drives it.

use super::{AuthenticatedCaller, HostInvocationContext};
use crate::appservice::LxAppWorkers;
use crate::lxapp::{AppSessionClass, LxApp, LxAppSessionStatus};
use lingxia_platform::Platform;
use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// One lxapp session of `class` under its own data directory, removed on drop.
#[doc(hidden)]
pub struct TestSession {
    lxapp: Arc<LxApp>,
    root: PathBuf,
}

impl TestSession {
    /// `permissions` is the registry's grant; `None` leaves the session unrestricted.
    pub fn new(
        class: AppSessionClass,
        permissions: Option<crate::provider::LxAppPermissions>,
    ) -> lingxia_error::Result<Self> {
        static WORKERS: OnceLock<Arc<LxAppWorkers>> = OnceLock::new();
        // Host code's `Ext::acquire` needs the host's data directory, which an app records at
        // start; the test process gets one of its own.
        crate::host::set_host_data_dir(
            std::env::temp_dir().join(format!("lingxia-test-host-data-{}", uuid::Uuid::new_v4())),
        );
        let id = uuid::Uuid::new_v4();
        let root = std::env::temp_dir().join(format!("lingxia-test-host-{id}"));
        let dir = |name: &str| root.join(name).display().to_string();
        let runtime = Platform::new(dir("data"), dir("cache"), "en-US".to_string())
            .map_err(|err| lingxia_error::Error::internal(format!("test platform: {err}")))?;
        let app_id = format!("app.lingxia.test-host.{id}");
        crate::lxapp::register_synthetic_lxapp(app_id.clone());
        // A test session has no manifest to declare the extensions it calls.
        crate::lxapp::declare_every_extension_for_test(&app_id);
        let workers = Arc::clone(WORKERS.get_or_init(|| LxAppWorkers::init(1).unwrap()));
        let mut lxapp =
            LxApp::new_with_session_class_for_test(app_id, Arc::new(runtime), workers, class)?;
        match permissions {
            Some(permissions) => lxapp.grant_permissions_for_test(permissions),
            None => lxapp.approve_unrestricted_permissions_for_test(),
        }
        let lxapp = Arc::new(lxapp);
        lxapp.bind_arc();
        lxapp.set_status(LxAppSessionStatus::Opened);
        Ok(Self { lxapp, root })
    }

    /// What a route sees when this session calls it.
    pub fn invocation(&self) -> HostInvocationContext {
        let caller = AuthenticatedCaller::for_lxapp(&self.lxapp);
        HostInvocationContext::for_dispatch(Arc::clone(&self.lxapp), &caller, None)
            .expect("a session's own caller belongs to it")
    }

    pub fn lxapp(&self) -> Arc<LxApp> {
        Arc::clone(&self.lxapp)
    }

    /// A value this session's routes get in place of the host-wide one of its type.
    pub fn provide(&self, value: Arc<dyn Any + Send + Sync>) {
        self.lxapp
            .test_values
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(value);
    }
}

impl Drop for TestSession {
    fn drop(&mut self) {
        self.lxapp.lxapp_states.clear();
        crate::host::release_extension_states(&self.lxapp.appid, self.lxapp.session_id());
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A host's installed lxapps under their own root: a package goes through the install path a
/// downloaded update takes, then opens with its Logic running.
#[doc(hidden)]
pub struct TestStore {
    manager: crate::lxapp::LxApps,
    root: PathBuf,
}

impl TestStore {
    pub fn new() -> lingxia_error::Result<Self> {
        // The install records are process-wide; one store per process holds them.
        static RECORDS: OnceLock<PathBuf> = OnceLock::new();
        let records = RECORDS.get_or_init(|| {
            let dir =
                std::env::temp_dir().join(format!("lingxia-test-records-{}", uuid::Uuid::new_v4()));
            crate::lxapp::metadata::init(dir.join("metadata.redb")).expect("install records");
            dir
        });
        let root = records.join(uuid::Uuid::new_v4().to_string());
        // Host code's `Ext::acquire` needs the host's data directory, as in `TestSession`.
        crate::host::set_host_data_dir(root.join("host-data"));
        let dir = |name: &str| root.join(name).display().to_string();
        let runtime = Platform::new(dir("data"), dir("cache"), "en-US".to_string())
            .map_err(|err| lingxia_error::Error::internal(format!("test platform: {err}")))?;
        let manager = crate::lxapp::LxApps::for_test(runtime, LxAppWorkers::init(4), 4);
        Ok(Self { manager, root })
    }

    /// Installs `package`, an lxapp build's output directory, as a downloaded update and opens
    /// the app. A refused update leaves the installed version open; a refused first install fails.
    pub fn install(&self, package: &Path) -> lingxia_error::Result<Arc<LxApp>> {
        let manifest = std::fs::read_to_string(package.join("lxapp.json"))?;
        let manifest: serde_json::Value = serde_json::from_str(&manifest)
            .map_err(|err| lingxia_error::Error::invalid_data(err.to_string()))?;
        let field = |name: &str| {
            manifest[name].as_str().map(str::to_string).ok_or_else(|| {
                lingxia_error::Error::invalid_data(format!("lxapp.json has no {name}"))
            })
        };
        let (appid, version) = (field("appId")?, field("version")?);
        let channel = crate::default_channel();
        std::fs::create_dir_all(&self.root)?;
        let archive = self.root.join(format!("{appid}-{version}.lxapp"));
        let encoder = zstd::stream::write::Encoder::new(std::fs::File::create(&archive)?, 0)?;
        let mut builder = tar::Builder::new(encoder);
        builder.append_dir_all(".", package)?;
        builder.into_inner()?.finish()?;
        crate::lxapp::metadata::downloaded_upsert(&appid, channel, &version, &archive, None)?;
        let app = self.manager.ensure_lxapp(appid, channel)?;
        app.set_status(LxAppSessionStatus::Opened);
        app.ensure_app_service_running()?;
        Ok(app)
    }

    /// Closes `appid`'s session as the host does when the user leaves it.
    pub fn close(&self, appid: &str) -> lingxia_error::Result<()> {
        #[cfg(target_vendor = "apple")]
        let _headless = lingxia_platform::apple_host_stubs::headless_lifecycle();
        self.manager.retire_lxapp(appid).map(|_| ())
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
