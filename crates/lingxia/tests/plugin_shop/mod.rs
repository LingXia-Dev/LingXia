//! A server with plugins to download, and a project in a Runner that was launched for one service.

use lingxia::testing::TestStore;
use lingxia_update::{
    Channel, SignRequest, UpdatePackageInfo, UpdateProvider, UpdateTarget, archive_sha256_hex,
    sign_package,
};
use lxapp::plugin_page::prepare_registered_plugin;
use lxapp::{LxApp, LxAppDelegate, ProviderError, ProviderErrorCode};
use serde_json::json;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const HOME: &str = "com.example.project";
pub const OWNER: &str = "app.lingxia.plugin-owner";
// An id needs no dot.
pub const PLUGIN: &str = "account";
pub const OTHER: &str = "com.example.pay";
pub const STRANGER: [u8; 32] = [8; 32];

pub type Answer = Result<Option<UpdatePackageInfo>, ProviderErrorCode>;

/// What the server says about each plugin.
static ANSWERS: Mutex<Option<HashMap<String, Answer>>> = Mutex::new(None);

/// While set, the server takes a request and never answers it.
pub static SILENT: AtomicBool = AtomicBool::new(false);
pub static UNANSWERED: AtomicUsize = AtomicUsize::new(0);

struct Server;

impl UpdateProvider for Server {
    fn check_update<'a>(
        &'a self,
        target: UpdateTarget,
    ) -> futures::future::BoxFuture<'a, Result<Option<UpdatePackageInfo>, ProviderError>> {
        let UpdateTarget::Plugin { id, channel, .. } = target else {
            return Box::pin(async { Ok(None) });
        };
        if SILENT.load(Ordering::SeqCst) {
            UNANSWERED.fetch_add(1, Ordering::SeqCst);
            return Box::pin(std::future::pending());
        }
        let answers = ANSWERS.lock().unwrap();
        let answer = answers.as_ref().and_then(|all| all.get(&id)).cloned();
        let answer = answer.filter(|_| channel == Channel::Release);
        Box::pin(async move {
            answer
                .unwrap_or(Ok(None))
                .map_err(|code| ProviderError::new(code, "socket closed"))
        })
    }
}

impl lxapp::FingerprintProvider for Server {}
impl lxapp::PushNotificationProvider for Server {}

pub fn answers(id: &str, answer: Answer) {
    let mut answers = ANSWERS.lock().unwrap();
    answers.get_or_insert_default().insert(id.into(), answer);
}

/// Serves `archives` by path until the process ends.
fn serve(archives: Arc<Mutex<HashMap<String, Vec<u8>>>>) -> String {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                head.push(byte[0]);
            }
            let head = String::from_utf8_lossy(&head);
            let path = head.split(' ').nth(1).unwrap_or_default().to_string();
            let body = archives.lock().unwrap().get(&path).cloned();
            let (status, body) = match body {
                Some(body) => ("200 OK", body),
                None => ("404 Not Found", Vec::new()),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    format!("http://{address}")
}

pub struct Shop {
    url: String,
    pub archives: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl Shop {
    pub fn package(&self, id: &str, version: &str, needs: &str, seed: Option<&[u8; 32]>) -> Answer {
        let manifest = json!({
            "lxPluginId": id, "version": version, "minRuntime": needs, "logic": true, "pages": [],
        })
        .to_string();
        let mut tar = tar::Builder::new(Vec::new());
        for (name, text) in [
            ("lxplugin.json", manifest.as_str()),
            ("logic.js", "registerPlugin({});"),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(text.len() as u64);
            header.set_mode(0o644);
            tar.append_data(&mut header, name, text.as_bytes()).unwrap();
        }
        let archive = zstd::encode_all(&*tar.into_inner().unwrap(), 0).unwrap();
        let sha256 = archive_sha256_hex(&archive);
        let path = format!("/{id}-{version}");
        self.archives.lock().unwrap().insert(path.clone(), archive);
        Ok(Some(UpdatePackageInfo {
            version: version.into(),
            url: format!("{}{path}", self.url),
            checksum_sha256: sha256.clone(),
            size: None,
            release_notes: None,
            min_runtime: Some(needs.into()),
            authentication: seed.map(|seed| {
                let request = SignRequest {
                    kind: "lxplugin",
                    target_id: id,
                    channel: "release",
                    platform: "any",
                    version,
                    sha256: &sha256,
                };
                sign_package(seed, &request).unwrap()
            }),
        }))
    }
}

/// The code, the reason and the message of a refusal.
pub async fn refused() -> (String, Option<String>, String) {
    let error = prepare_registered_plugin().await.unwrap_err();
    (
        error.code().into(),
        error.reason().map(str::to_string),
        error.message().into(),
    )
}

fn install_routes() {
    lxapp::host::register_builtin_routes();
}

/// Runs `test` as a dev build of the Runner that `lingxia dev --env <env>` launched. One launch per
/// test binary: a process keeps its service env.
pub fn launched_for(env: &str, test: impl Future<Output = ()>) {
    lingxia_host_config::register_runner_host();
    // Before the runtime below has threads that could read it.
    unsafe { std::env::set_var("LINGXIA_RUNNER_ENV", env) };
    let config = json!({
        "productName": "Test", "productVersion": "1.0.0",
        "homeAppId": HOME, "homeAppVersion": "1.0.0", "env": "dev",
    });
    let config = lingxia_host_config::AppConfig::parse_and_validate(&config.to_string()).unwrap();
    let data = tempfile::tempdir().unwrap();
    let snapshot = lingxia_host_config::service_env::install(data.path(), &config).unwrap();
    assert_eq!(snapshot.build_env.as_str(), "dev");
    assert_eq!(lingxia_host_config::service_env().as_str(), env);
    lingxia_host_config::set_app_config(config).unwrap();
    lxapp::register_provider(Box::new(Server));
    tokio::runtime::Runtime::new().unwrap().block_on(test);
}

pub struct Project {
    pub store: TestStore,
    pub home: Arc<LxApp>,
    pub shop: Shop,
    pub files: tempfile::TempDir,
}

/// Opens the project, which declares the plugin `OTHER`, after `register` named the hidden owner.
pub fn open_project(register: impl FnOnce()) -> Project {
    let store = TestStore::__new(install_routes);
    lxapp::register_gpu_page_view_factory(Arc::new(crate::plugin_views::Views)).unwrap();
    let files = tempfile::tempdir().unwrap();
    let manifest = json!({
        "minRuntime": env!("CARGO_PKG_VERSION"),
        "appId": HOME, "version": "1.0.0", "logic": true, "renderer": "gpu",
        "pages": [{ "name": "home", "path": "pages/home/index.js" }],
        "plugins": { "pay": { "lxPluginId": OTHER, "version": "^1.0.0" } },
    });
    std::fs::create_dir_all(files.path().join("pages/home")).unwrap();
    std::fs::write(files.path().join("lxapp.json"), manifest.to_string()).unwrap();
    std::fs::write(
        files.path().join("logic.js"),
        r#"__registerApp({}); __registerPage("pages/home/index.js", { data: {} });"#,
    )
    .unwrap();
    std::fs::write(files.path().join("pages/home/index.js"), "export {};").unwrap();
    lxapp::register_dev_bundle_source(HOME, files.path());
    register();

    lxapp::open_lxapp(HOME, lxapp::LxAppStartupOptions::new("")).unwrap();
    let home = lxapp::try_get(HOME).unwrap();
    home.clone()
        .on_lxapp_opened(String::new(), home.session_id());

    let archives = Arc::<Mutex<HashMap<_, _>>>::default();
    let shop = Shop {
        url: serve(archives.clone()),
        archives,
    };
    Project {
        store,
        home,
        shop,
        files,
    }
}
