//! Native extensions: the `(id, version)` table `lingxia::host!` hands over once from the host
//! crate's build script, and each extension's host-wide state, `Ext<T>`.

use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, Weak};
use std::time::Duration;

use tokio::sync::{OnceCell, watch};

use super::HostInvocationContext;
use crate::lxapp::LxAppSessionId;

static LINKED: Mutex<Option<HashMap<&'static str, &'static str>>> = Mutex::new(None);

fn linked() -> MutexGuard<'static, Option<HashMap<&'static str, &'static str>>> {
    LINKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Records the host's linked extensions; `lingxia::host!` calls it with its generated table.
#[doc(hidden)]
pub fn register_linked_extensions(table: &'static [(&'static str, &'static str)]) {
    linked()
        .get_or_insert_with(HashMap::new)
        .extend(table.iter().copied());
}

pub(crate) fn linked_versions() -> Vec<(&'static str, &'static str)> {
    let mut versions: Vec<_> = linked()
        .iter()
        .flat_map(|table| table.iter().map(|(&id, &v)| (id, v)))
        .collect();
    versions.sort_unstable();
    versions
}

/// The version of extension `id` this host links, if it links it.
pub fn linked_extension_version(id: &str) -> Option<&'static str> {
    linked().as_ref()?.get(id).copied()
}

/// By extension id, the lxapps this host's `Cargo.toml` names for an extension whose `access`
/// is `"host"`.
static NAMED_APPS: Mutex<Option<HashMap<String, HashSet<String>>>> = Mutex::new(None);

fn named_apps() -> MutexGuard<'static, Option<HashMap<String, HashSet<String>>>> {
    NAMED_APPS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Names `apps` for extension `id`; the host's generated install chain calls it.
#[doc(hidden)]
pub fn name_extension_apps(id: &str, apps: &[&str]) {
    named_apps()
        .get_or_insert_with(HashMap::new)
        .entry(id.to_string())
        .or_default()
        .extend(apps.iter().map(|app| app.to_string()));
}

/// Whether this host names `appid` for extension `id`.
#[doc(hidden)]
pub fn host_names_app(id: &str, appid: &str) -> bool {
    named_apps()
        .as_ref()
        .and_then(|named| named.get(id))
        .is_some_and(|apps| apps.contains(appid))
}

#[cfg(feature = "testing")]
pub(super) fn forget_test_app(appid: &str) {
    if let Some(named) = named_apps().as_mut() {
        named.retain(|_, apps| {
            apps.remove(appid);
            !apps.is_empty()
        });
    }
}

/// A native extension's host-wide state, such as an SDK session: opened by the first call that
/// needs it, shared by every lxapp that calls the extension. Its `Drop` runs on a LingXia
/// thread once no session or `Ext` uses it, and the next activation waits for it, so it may
/// block to release what it holds.
pub trait Extension: Sized + Send + Sync + 'static {
    /// Runs on first use; concurrent first calls wait for the same `activate`, and a failure
    /// fails that call and lets the next one try again.
    fn activate(ctx: &ExtensionContext)
    -> impl Future<Output = lingxia_error::Result<Self>> + Send;
}

/// What [`Extension::activate`] gets.
pub struct ExtensionContext {
    id: &'static str,
    data_dir: PathBuf,
}

impl ExtensionContext {
    /// The extension's id.
    pub fn id(&self) -> &'static str {
        self.id
    }

    /// A directory only this extension uses, shared by every lxapp; it exists.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// This extension's platform side: the Kotlin, Swift, ArkTS or Windows Rust module the host
    /// app registers for its id, or a Rust handler from `lingxia::extension_platform::handle`.
    pub fn platform(&self) -> PlatformChannel {
        PlatformChannel {
            id: self.id,
            deadline: PlatformChannel::DEFAULT_DEADLINE,
        }
    }
}

/// Calls into a native extension's platform side.
#[derive(Debug, Clone, Copy)]
pub struct PlatformChannel {
    id: &'static str,
    deadline: Duration,
}

impl PlatformChannel {
    /// Long enough for a platform screen the user works through, such as a scan or a payment.
    pub const DEFAULT_DEADLINE: Duration = Duration::from_secs(5 * 60);

    /// The same channel with calls failing `E_TIMEOUT` when unanswered after `deadline`.
    pub fn within(self, deadline: Duration) -> Self {
        Self { deadline, ..self }
    }

    /// Calls `method` with `input` as JSON. A refusal keeps the platform side's code; a platform
    /// with no module for this extension refuses with `E_NOT_SUPPORTED`, and a call unanswered
    /// within the deadline fails `E_TIMEOUT`.
    pub async fn call<O: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        input: &impl serde::Serialize,
    ) -> lingxia_error::Result<O> {
        let id = self.id;
        let payload = serde_json::to_string(input)
            .map_err(|err| lingxia_error::Error::invalid_arg(format!("{id} {method}: {err}")))?;
        let answer = lingxia_platform::extension_channel::call(id, method, payload, self.deadline)
            .await
            .map_err(|failure| lingxia_error::Error::new(failure.code, failure.message))?;
        serde_json::from_str(&answer)
            .map_err(|err| lingxia_error::Error::invalid_data(format!("{id} {method}: {err}")))
    }
}

type Slot = Arc<OnceCell<Arc<dyn Any + Send + Sync>>>;

/// A state is per extension and type: two extensions sharing a `T` get one `T` each.
type StateKey = (&'static str, TypeId);

/// Who keeps an extension state alive.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum User {
    /// A session of an lxapp that called one of the extension's routes; released when it closes.
    Session(String, LxAppSessionId),
    /// Host code that acquired it with [`Ext::acquire`]; released when its last clone drops.
    Native(u64),
}

/// One extension state and who uses it.
struct ExtensionState {
    slot: Slot,
    users: HashSet<User>,
}

#[derive(Default)]
struct States {
    live: HashMap<StateKey, ExtensionState>,
    /// Released slots an in-flight call or a held `Ext` still keeps alive; the next user
    /// re-adopts one rather than activating a second `T`.
    released: HashMap<StateKey, Weak<OnceCell<Arc<dyn Any + Send + Sync>>>>,
    /// Per key, one signal per activation begun: it closes when that activation fails or is
    /// cancelled, or once its `T`'s `Drop` has returned. An activation waits for all earlier.
    incarnations: HashMap<StateKey, Vec<watch::Receiver<()>>>,
}

/// An activated `T` with its incarnation's signal. Whichever reference drops last, its `Drop`
/// hands both to a `lingxia-extension-drop` thread, which closes the signal after `T::drop`.
struct Owned<T: Send + 'static> {
    value: Option<T>,
    done: Option<watch::Sender<()>>,
}

impl<T: Send + 'static> Drop for Owned<T> {
    fn drop(&mut self) {
        let dropping = Dropping {
            _value: self.value.take(),
            _done: self.done.take(),
        };
        let (send, receive) = std::sync::mpsc::channel::<Dropping<T>>();
        let spawned = std::thread::Builder::new()
            .name("lingxia-extension-drop".into())
            .spawn(move || drop(receive.recv()));
        match spawned {
            Ok(_) => {
                let _ = send.send(dropping);
            }
            Err(err) => {
                crate::warn!("extension state dropped on its releasing thread: {}", err);
                drop(dropping);
            }
        }
    }
}

/// Fields drop in declaration order: the signal closes only after `T::drop` returns.
struct Dropping<T> {
    _value: Option<T>,
    _done: Option<watch::Sender<()>>,
}

/// Begins an activation of `key`: its signal, and those of every earlier one still open.
fn incarnate(key: StateKey) -> (watch::Sender<()>, Vec<watch::Receiver<()>>) {
    let mut states = states();
    let incarnations = states
        .get_or_insert_with(States::default)
        .incarnations
        .entry(key)
        .or_default();
    incarnations.retain(|done| done.has_changed().is_ok());
    let earlier = incarnations.clone();
    let (done, receiver) = watch::channel(());
    incarnations.push(receiver);
    (done, earlier)
}

static STATES: Mutex<Option<States>> = Mutex::new(None);

fn states() -> MutexGuard<'static, Option<States>> {
    STATES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Lets go of every extension state session `session` of `appid` used; a state no open
/// session uses any more is dropped. Called where the lxapp's Logic is terminated, often on
/// the UI thread, so `T`'s `Drop` runs on a thread of its own.
pub(crate) fn release_extension_states(appid: &str, session: LxAppSessionId) {
    release(|user| matches!(user, User::Session(app, id) if app == appid && *id == session));
}

/// Removes the users `gone` matches; a state left with none stays re-adoptable only while
/// something else still references it.
fn release(gone: impl Fn(&User) -> bool) {
    let idle: Vec<ExtensionState> = {
        let mut states = states();
        let Some(states) = states.as_mut() else {
            return;
        };
        for state in states.live.values_mut() {
            state.users.retain(|user| !gone(user));
        }
        let keys: Vec<StateKey> = states
            .live
            .iter()
            .filter(|(_, state)| state.users.is_empty())
            .map(|(key, _)| *key)
            .collect();
        states.released.retain(|_, slot| slot.strong_count() > 0);
        keys.into_iter()
            .filter_map(|key| {
                let state = states.live.remove(&key)?;
                states.released.insert(key, Arc::downgrade(&state.slot));
                Some(state)
            })
            .collect()
    };
    // Outside the lock, as this may be a `T`'s last reference.
    drop(idle);
}

/// A native extension route's shared `&T`, activated on first use and dropped once no open
/// lxapp that used it remains. No lock: `T` brings its own interior mutability.
pub struct Ext<T: Extension> {
    state: Arc<Owned<T>>,
    // Keeps the slot re-adoptable while this handle lives past its last session.
    _slot: Slot,
    // Host code's hold, from `acquire`; released with this handle's last clone.
    _holder: Option<Arc<NativeHolder>>,
}

struct NativeHolder(u64);

impl Drop for NativeHolder {
    fn drop(&mut self) {
        let holder = self.0;
        release(|user| *user == User::Native(holder));
    }
}

/// The host's data directory, for host code's states: recorded when the runtime starts, and by
/// a test session, which installs no platform the rest of its test binary would then reach.
static HOST_DATA_DIR: OnceLock<PathBuf> = OnceLock::new();

pub(crate) fn set_host_data_dir(dir: PathBuf) {
    let _ = HOST_DATA_DIR.set(dir);
}

static NEXT_HOLDER: AtomicU64 = AtomicU64::new(1);

impl<T: Extension> Ext<T> {
    /// Extension `id`'s state for host code outside a route, such as an agent: the same `T` the
    /// extension's routes get, activated on first use, kept until this handle's last clone
    /// drops. Inside the extension, `lingxia::extension_id!()` names its own id. Host code is
    /// trusted: no registry grant applies. Fails `E_NOT_FOUND` when the host does not link `id`.
    pub async fn acquire(id: &'static str) -> lingxia_error::Result<Self> {
        if linked_extension_version(id).is_none() {
            return Err(lingxia_error::Error::not_found(format!(
                "native extension {id} is not linked into this host"
            )));
        }
        let data_dir = HOST_DATA_DIR.get().cloned().ok_or_else(|| {
            lingxia_error::Error::invalid_state(format!(
                "native extension {id}: the LingXia runtime is not initialized"
            ))
        })?;
        let holder = Arc::new(NativeHolder(NEXT_HOLDER.fetch_add(1, Ordering::Relaxed)));
        let (state, slot) = Self::hold(id, User::Native(holder.0), data_dir, || Ok(())).await?;
        Ok(Self {
            state,
            _slot: slot,
            _holder: Some(holder),
        })
    }

    #[doc(hidden)]
    pub async fn __acquire(invocation: &HostInvocationContext) -> lingxia_error::Result<Self> {
        let Some(id) = invocation.extension() else {
            return Err(lingxia_error::Error::invalid_state(format!(
                "Ext<{}> is only for a native extension's routes",
                std::any::type_name::<T>()
            )));
        };
        let app = invocation.lxapp();
        let user = User::Session(app.appid.clone(), app.session_id());
        // Checked under the lock: close cancels the session before it releases its states.
        let open = || {
            if app.session.is_cancelled() {
                Err(lingxia_error::Error::invalid_state(format!(
                    "lxapp {} has closed",
                    app.appid
                )))
            } else {
                Ok(())
            }
        };
        let (state, slot) = Self::hold(id, user, app.app_data_dir(), open).await?;
        Ok(Self {
            state,
            _slot: slot,
            _holder: None,
        })
    }

    /// Records `user` on extension `id`'s state, activating it if no `T` is live; `admit` runs
    /// under the states lock first.
    async fn hold(
        id: &'static str,
        user: User,
        app_data_dir: PathBuf,
        admit: impl FnOnce() -> lingxia_error::Result<()>,
    ) -> lingxia_error::Result<(Arc<Owned<T>>, Slot)> {
        let key = (id, TypeId::of::<T>());
        let slot = {
            let mut states = states();
            admit()?;
            let states = states.get_or_insert_with(States::default);
            let adopted = states.released.remove(&key).and_then(|slot| slot.upgrade());
            let state = states.live.entry(key).or_insert_with(|| ExtensionState {
                slot: adopted.unwrap_or_default(),
                users: HashSet::new(),
            });
            state.users.insert(user);
            Arc::clone(&state.slot)
        };
        let state = slot
            .get_or_try_init(|| async {
                // One `T` at a time: every earlier one's `Drop` finishes first.
                let (done, earlier) = incarnate(key);
                for mut previous in earlier {
                    let _ = previous.changed().await;
                }
                let data_dir = app_data_dir
                    .join(crate::lxapp::LINGXIA_DIR)
                    .join("extensions")
                    .join(id);
                tokio::fs::create_dir_all(&data_dir).await?;
                let ctx = ExtensionContext { id, data_dir };
                let value = T::activate(&ctx).await?;
                Ok::<_, lingxia_error::Error>(Arc::new(Owned {
                    value: Some(value),
                    done: Some(done),
                }) as Arc<dyn Any + Send + Sync>)
            })
            .await?;
        let state = Arc::clone(state)
            .downcast::<Owned<T>>()
            .unwrap_or_else(|_| unreachable!("extension states are keyed by TypeId"));
        Ok((state, slot))
    }
}

impl<T: Extension> Clone for Ext<T> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            _slot: Arc::clone(&self._slot),
            _holder: self._holder.clone(),
        }
    }
}

impl<T: Extension> Deref for Ext<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.state
            .value
            .as_ref()
            .unwrap_or_else(|| unreachable!("taken only by Drop"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::AuthenticatedCaller;
    use crate::lxapp::{AppSessionClass, LxApp, LxAppSessionStatus};
    static ACTIVATIONS: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    fn activations(id: &str) -> usize {
        ACTIVATIONS
            .lock()
            .unwrap()
            .iter()
            .filter(|seen| **seen == id)
            .count()
    }

    struct Counter {
        id: &'static str,
        data_dir: PathBuf,
    }

    impl Extension for Counter {
        async fn activate(ctx: &ExtensionContext) -> lingxia_error::Result<Self> {
            ACTIVATIONS.lock().unwrap().push(ctx.id());
            Ok(Counter {
                id: ctx.id(),
                data_dir: ctx.data_dir().to_path_buf(),
            })
        }
    }

    fn session() -> (tempfile::TempDir, Arc<LxApp>) {
        let root = tempfile::tempdir().unwrap();
        let dir = |name: &str| root.path().join(name).display().to_string();
        let runtime = lingxia_platform::Platform::new(dir("data"), dir("cache"), "en-US").unwrap();
        let appid = format!("app.lingxia.ext-state.{}", uuid::Uuid::new_v4());
        crate::lxapp::register_synthetic_lxapp(appid.clone());
        let mut app = LxApp::new_with_session_class_for_test(
            appid,
            Arc::new(runtime),
            crate::appservice::LxAppWorkers::init(1).unwrap(),
            AppSessionClass::StandardApp,
        )
        .unwrap();
        app.approve_unrestricted_permissions_for_test();
        let app = Arc::new(app);
        app.bind_arc();
        app.set_status(LxAppSessionStatus::Opened);
        (root, app)
    }

    async fn acquire(app: &Arc<LxApp>, id: &'static str) -> Ext<Counter> {
        acquire_as(app, id).await
    }

    async fn acquire_as<T: Extension>(app: &Arc<LxApp>, id: &'static str) -> Ext<T> {
        let caller = AuthenticatedCaller::for_lxapp(app);
        let mut invocation =
            HostInvocationContext::for_dispatch(Arc::clone(app), &caller, None).unwrap();
        invocation.extension = Some(id);
        Ext::<T>::__acquire(&invocation).await.unwrap()
    }

    fn close(app: &LxApp) {
        app.session.cancel();
        release_extension_states(&app.appid, app.session_id());
    }

    #[tokio::test]
    async fn two_extensions_sharing_a_type_each_get_their_own_state() {
        let (_root, app) = session();
        let a = acquire(&app, "com.test.share-a").await;
        let b = acquire(&app, "com.test.share-b").await;
        assert_eq!((a.id, b.id), ("com.test.share-a", "com.test.share-b"));
        assert!(a.data_dir.ends_with("extensions/com.test.share-a"));
        assert!(b.data_dir.ends_with("extensions/com.test.share-b"));
        assert!(!Arc::ptr_eq(&a.state, &b.state));
        assert!(Arc::ptr_eq(
            &a.state,
            &acquire(&app, "com.test.share-a").await.state
        ));
        close(&app);
    }

    #[tokio::test]
    async fn a_state_still_held_after_its_last_session_is_adopted_not_activated_again() {
        let (_root1, first) = session();
        let held = acquire(&first, "com.test.held").await;
        close(&first);

        let (_root2, second) = session();
        let again = acquire(&second, "com.test.held").await;
        assert!(Arc::ptr_eq(&held.state, &again.state));
        assert_eq!(activations("com.test.held"), 1);

        drop((held, again));
        close(&second);
        let (_root3, third) = session();
        let fresh = acquire(&third, "com.test.held").await;
        assert_eq!(activations("com.test.held"), 2);
        drop(fresh);
        close(&third);
    }

    /// Drops slowly, as a state closing an SDK session does; each test uses its own `N`.
    struct Slow<const N: usize>;

    struct Probe {
        started: std::sync::atomic::AtomicUsize,
        /// The thread each finished drop ran on.
        dropped: Mutex<Vec<String>>,
        /// How many drops had finished when each activation ran.
        activated: Mutex<Vec<usize>>,
    }

    static PROBES: [Probe; 3] = [const {
        Probe {
            started: std::sync::atomic::AtomicUsize::new(0),
            dropped: Mutex::new(Vec::new()),
            activated: Mutex::new(Vec::new()),
        }
    }; 3];

    impl<const N: usize> Extension for Slow<N> {
        async fn activate(_: &ExtensionContext) -> lingxia_error::Result<Self> {
            let dropped = PROBES[N].dropped.lock().unwrap().len();
            PROBES[N].activated.lock().unwrap().push(dropped);
            Ok(Slow)
        }
    }

    impl<const N: usize> Drop for Slow<N> {
        fn drop(&mut self) {
            PROBES[N].started.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(300));
            let thread = std::thread::current()
                .name()
                .unwrap_or_default()
                .to_string();
            PROBES[N].dropped.lock().unwrap().push(thread);
        }
    }

    async fn drop_started<const N: usize>() {
        tokio::time::timeout(Duration::from_secs(5), async {
            while PROBES[N].started.load(Ordering::SeqCst) == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .expect("the drop starts");
    }

    /// The process runtime `Ext::acquire` reads its data directory from; set once per process.
    fn runtime() {
        set_host_data_dir(
            std::env::temp_dir().join(format!("lingxia-ext-native-{}", uuid::Uuid::new_v4())),
        );
    }

    fn link(id: &'static str) {
        let table: &'static [(&'static str, &'static str)] = Box::leak(Box::new([(id, "1.0.0")]));
        register_linked_extensions(table);
    }

    #[tokio::test]
    async fn host_code_shares_the_routes_state_and_its_last_clone_lets_go() {
        runtime();
        link("com.test.native-share");
        let native = Ext::<Counter>::acquire("com.test.native-share")
            .await
            .unwrap();
        assert!(
            native
                .data_dir
                .ends_with("extensions/com.test.native-share")
        );

        let (_root, app) = session();
        let routed = acquire(&app, "com.test.native-share").await;
        assert!(
            Arc::ptr_eq(&native.state, &routed.state),
            "one T for routes and host code"
        );
        drop(routed);
        close(&app);

        // Host code still holds it: the session closing does not drop it.
        let again = native.clone();
        drop(native);
        let (_root2, second) = session();
        assert!(Arc::ptr_eq(
            &again.state,
            &acquire(&second, "com.test.native-share").await.state
        ));
        close(&second);
        assert_eq!(activations("com.test.native-share"), 1);

        // The last clone gone and no session left, the next user activates anew.
        drop(again);
        let fresh = Ext::<Counter>::acquire("com.test.native-share")
            .await
            .unwrap();
        assert_eq!(activations("com.test.native-share"), 2);
        drop(fresh);
    }

    #[tokio::test]
    async fn host_code_cannot_acquire_an_extension_the_host_does_not_link() {
        runtime();
        let err = match Ext::<Counter>::acquire("com.test.not-linked").await {
            Err(err) => err,
            Ok(_) => panic!("an unlinked extension"),
        };
        assert_eq!(err.code(), lingxia_error::Error::not_found("").code());
        assert!(err.to_string().contains("com.test.not-linked"), "{err}");
        assert_eq!(activations("com.test.not-linked"), 0);
    }

    #[tokio::test]
    async fn the_last_close_drops_off_its_thread_and_the_next_activation_waits_for_it() {
        let (_root1, first) = session();
        drop(acquire_as::<Slow<0>>(&first, "com.test.slow-drop").await);
        let closing = std::time::Instant::now();
        close(&first);
        assert!(
            closing.elapsed() < Duration::from_millis(300),
            "closing does not wait for Drop"
        );

        let (_root2, second) = session();
        drop(acquire_as::<Slow<0>>(&second, "com.test.slow-drop").await);
        assert_eq!(*PROBES[0].activated.lock().unwrap(), [0, 1]);
        assert_eq!(
            *PROBES[0].dropped.lock().unwrap(),
            ["lingxia-extension-drop"]
        );
        close(&second);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_ext_held_past_its_session_drops_off_its_thread_before_the_next_activation() {
        let (_root1, first) = session();
        let held = acquire_as::<Slow<1>>(&first, "com.test.held-drop").await;
        close(&first);

        let route_task = std::thread::Builder::new()
            .name("route-task".into())
            .spawn(move || drop(held))
            .unwrap();
        drop_started::<1>().await;
        let (_root2, second) = session();
        drop(acquire_as::<Slow<1>>(&second, "com.test.held-drop").await);
        route_task.join().unwrap();

        assert_eq!(*PROBES[1].activated.lock().unwrap(), [0, 1]);
        assert_eq!(
            *PROBES[1].dropped.lock().unwrap(),
            ["lingxia-extension-drop"]
        );
        close(&second);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_cancelled_activation_does_not_stop_the_next_from_waiting_for_the_last_drop() {
        let (_root1, first) = session();
        drop(acquire_as::<Slow<2>>(&first, "com.test.cancelled").await);
        close(&first);
        drop_started::<2>().await;

        // Waits for the first `T`'s drop, then is cancelled: its slot is left empty.
        let (_root2, second) = session();
        let cancelled = tokio::time::timeout(
            Duration::from_millis(20),
            acquire_as::<Slow<2>>(&second, "com.test.cancelled"),
        )
        .await;
        assert!(cancelled.is_err());
        close(&second);

        let (_root3, third) = session();
        drop(acquire_as::<Slow<2>>(&third, "com.test.cancelled").await);
        assert_eq!(*PROBES[2].activated.lock().unwrap(), [0, 1]);
        close(&third);
    }
}
