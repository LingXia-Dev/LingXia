//! A real lxapp session for Rust route tests; `lingxia::testing` drives it.

use super::{AuthenticatedCaller, HostInvocationContext};
use crate::appservice::LxAppWorkers;
use crate::lxapp::{AppSessionClass, LxApp, LxAppSessionStatus};
use crate::page::PageInstance;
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
    pub fn invocation(&self, page: Option<&PageInstance>) -> HostInvocationContext {
        let caller = AuthenticatedCaller::for_lxapp(&self.lxapp);
        HostInvocationContext::for_dispatch(Arc::clone(&self.lxapp), &caller, page)
            .expect("a session's own caller belongs to it")
    }

    /// A GPU View page of this session.
    pub fn page(&self) -> PageInstance {
        PageInstance::new_gpu_for_test(&self.lxapp)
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
        super::extension::forget_test_app(&self.lxapp.appid);
        self.lxapp.lxapp_states.clear();
        crate::host::release_extension_states(&self.lxapp.appid, self.lxapp.session_id());
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A host's installed lxapps under their own root: a package goes through the install path a
/// downloaded update takes, then opens with its Logic running.
#[doc(hidden)]
pub struct TestStore {
    manager: Arc<crate::lxapp::LxApps>,
    root: PathBuf,
}

impl TestStore {
    /// `on` makes of the plain fake platform the machine the store's apps run on.
    pub fn new(on: impl FnOnce(Platform) -> Platform) -> lingxia_error::Result<Self> {
        // A page whose WebView fails is dropped, and a test process has no window to make one in.
        #[cfg(feature = "webview")]
        lingxia_webview::headless_process();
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
        let manager = Arc::new(crate::lxapp::LxApps::for_test(
            on(runtime),
            LxAppWorkers::init(4)?,
            4,
        ));
        // The first store is the process's runtime, as an app's manager is: lifecycle paths
        // (an open, a lease drop, low memory) find it there.
        let _ = crate::lxapp::set_lxapps_manager(manager.clone());
        Ok(Self { manager, root })
    }

    /// Installs `package`, an lxapp build's output directory, as a downloaded update and opens
    /// the app. A refused update leaves the installed version open; a refused first install fails.
    pub fn install(&self, package: &Path) -> lingxia_error::Result<Arc<LxApp>> {
        let appid = self.stage(package)?;
        let app = self.manager.ensure_lxapp(appid, crate::default_channel())?;
        app.set_status(LxAppSessionStatus::Opened);
        app.ensure_app_service_running()?;
        app.ensure_app_launch_dispatched()?;
        Ok(app)
    }

    /// Puts `package` where the next session of its app starts from, without starting one.
    pub fn stage(&self, package: &Path) -> lingxia_error::Result<String> {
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
        Ok(appid)
    }

    /// Starts `package`'s app as a host control surface, as the native bootstrap does; it is
    /// read in place, as a host-bundled one is.
    pub fn control_surface(&self, package: &Path) -> lingxia_error::Result<Arc<LxApp>> {
        let appid = self.stage(package)?;
        crate::lxapp::register_dev_bundle_source(appid.clone(), package);
        self.manager.ensure_lxapp_with_session_class(
            appid,
            crate::default_channel(),
            crate::lxapp::AppSessionClass::ControlSurface,
        )
    }

    /// When `appid`'s pending destroy fires, if one is pending.
    pub fn pending_destroy_deadline(&self, appid: &str) -> Option<std::time::Instant> {
        self.manager
            .pending_destroy_when(appid)
            .map(|(_, deadline)| deadline)
    }

    /// The platform the store's apps run on; the recording fake in tests.
    pub fn platform(&self) -> Arc<Platform> {
        self.manager.platform.clone()
    }

    /// `appid`'s next Logic context fails to start in its worker, as a failed init does.
    #[cfg(feature = "js-appservice")]
    pub fn fail_next_logic_start(&self, appid: &str) {
        crate::appservice::fail_next_logic_start(appid);
    }

    /// The delay of `appid`'s pending destroy, if one is pending.
    pub fn pending_destroy(&self, appid: &str) -> Option<std::time::Duration> {
        self.manager.pending_destroy_delay(appid)
    }

    /// Opens `appid` as a sheet whose opener is already gone, so the open is refused.
    pub fn open_refused(&self, appid: &str) -> lingxia_error::Error {
        let mut options = crate::LxAppStartupOptions::new("");
        options.opener = Some(std::sync::Weak::new());
        match crate::lxapp::open_lxapp(appid, options) {
            Ok(_) => panic!("an open with a dead opener went through"),
            Err(error) => error,
        }
    }

    /// Makes `appid` live with neither Logic nor a page, as a host has home as it starts.
    pub fn make_live(&self, appid: &str) -> lingxia_error::Result<()> {
        self.manager
            .ensure_lxapp(appid.to_string(), crate::default_channel())
            .map(|_| ())
    }

    /// Starts `appid`'s Logic with no page, as the host starts home's at launch.
    pub fn start_logic(&self, appid: &str) -> lingxia_error::Result<Arc<LxApp>> {
        let app = self
            .manager
            .ensure_lxapp(appid.to_string(), crate::default_channel())?;
        app.ensure_app_service_running()?;
        app.ensure_app_launch_dispatched()?;
        Ok(app)
    }

    /// Whether `appid`'s current page counts as shown; `None` without a page.
    pub fn page_shown(&self, appid: &str) -> Option<bool> {
        let page = crate::try_get(appid)?.current_page().ok()?;
        Some(page.is_visible())
    }

    /// Finishes the load of `appid`'s current page, whose hooks its Logic hears from then on. The
    /// page has no WebView, whose creation makes the Logic side of a page elsewhere.
    pub async fn load_page(&self, appid: &str) -> lingxia_error::Result<()> {
        let app = crate::try_get(appid)
            .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
        let page = app.current_page()?;
        Self::make_logic(&app, &page).await?;
        page.complete_test_document_load();
        Ok(())
    }

    /// Makes the views `appid`'s pages wait for, which lets its Logic navigate to them.
    pub async fn make_views(&self, appid: &str) -> lingxia_error::Result<()> {
        let app = crate::try_get(appid)
            .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
        let pages: Vec<_> = {
            let state = app.state.lock().unwrap();
            let pages = state.pages_by_id.lock().unwrap();
            pages.values().cloned().collect()
        };
        for page in pages {
            if page.test_view_waits() {
                Self::make_logic(&app, &page).await?;
                page.complete_test_view();
            }
        }
        Ok(())
    }

    async fn make_logic(app: &Arc<LxApp>, page: &PageInstance) -> lingxia_error::Result<()> {
        let (ack, made) = tokio::sync::oneshot::channel();
        app.executor.create_page_svc_with_ack(
            Arc::clone(app),
            page.path(),
            Some(page.instance_id_string()),
            ack,
        )?;
        made.await
            .unwrap_or_else(|gone| Err(gone.to_string()))
            .map_err(lingxia_error::Error::internal)
    }

    /// Lays a page of `appid` over the whole window, as a host opens a plugin's cover.
    pub fn cover(&self, appid: &str, page: &str) -> lingxia_error::Result<String> {
        let app = crate::try_get(appid)
            .ok_or_else(|| lingxia_error::Error::not_found(appid.to_string()))?;
        let target = crate::PageSurfaceTarget::Page(crate::PageTarget::Path(page.into()));
        let mut request = crate::PageSurfaceRequest::new(uuid::Uuid::new_v4().to_string(), target);
        request.interaction = Some(crate::SurfaceInteraction {
            close_button: false,
            dismiss: crate::FloatDismiss::Manual,
            modal: true,
        });
        app.open_host_page_surface(request, crate::WindowChrome::Full)
            .map(|surface| surface.id)
    }

    /// Moves `appid` to opening, as an open does once it holds the presentation lock.
    pub fn begin_open(&self, appid: &str) -> bool {
        crate::try_get(appid).is_some_and(|app| {
            app.cas_status(LxAppSessionStatus::Closed, LxAppSessionStatus::Opening)
        })
    }

    /// Ends `appid` for a user open's worker if it may be; whether it did.
    #[cfg(feature = "js-appservice")]
    pub fn preempt(&self, appid: &str) -> bool {
        crate::try_get(appid).is_some_and(|app| self.manager.retire_windowless(&app).is_some())
    }

    /// Closes `appid`'s session as the host does when the user leaves it.
    pub fn close(&self, appid: &str) -> lingxia_error::Result<()> {
        self.manager.retire_lxapp(appid).map(|_| ())
    }
}

impl Drop for TestStore {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}
