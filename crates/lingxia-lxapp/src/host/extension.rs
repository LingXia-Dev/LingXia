//! Native extensions: the `(id, version)` table `lingxia::host!` hands over once from the host
//! crate's build script, and each extension's host-wide state, `Ext<T>`.

use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use tokio::sync::{OnceCell, watch};

use super::HostInvocationContext;
use crate::lxapp::LxAppSessionId;
use lingxia_platform::traits::app_runtime::AppRuntime;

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

/// The version of extension `id` this host links, if it links it.
pub fn linked_extension_version(id: &str) -> Option<&'static str> {
    linked().as_ref()?.get(id).copied()
}

/// A native extension's host-wide state, such as an SDK session: opened by the first call that
/// needs it, shared by every lxapp that calls the extension. Its `Drop` runs on a LingXia
/// thread once the last session using it closes (or where the last `Ext` held past that
/// drops), and the next activation waits for it, so it may block to release what it holds.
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

/// One extension state and the sessions that used it.
struct ExtensionState {
    slot: Slot,
    users: HashSet<(String, LxAppSessionId)>,
}

#[derive(Default)]
struct States {
    live: HashMap<StateKey, ExtensionState>,
    /// Released slots an in-flight call or a held `Ext` still keeps alive; the next user
    /// re-adopts one rather than activating a second `T`.
    released: HashMap<StateKey, Weak<OnceCell<Arc<dyn Any + Send + Sync>>>>,
    /// States being dropped on the drop thread; the sender closes once `T`'s `Drop` returns,
    /// and the next activation waits for it.
    dropping: HashMap<StateKey, watch::Receiver<()>>,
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
    let (held, last): (
        Vec<ExtensionState>,
        Vec<(ExtensionState, watch::Sender<()>)>,
    ) = {
        let mut states = states();
        let Some(states) = states.as_mut() else {
            return;
        };
        for state in states.live.values_mut() {
            state
                .users
                .retain(|(app, id)| !(app == appid && *id == session));
        }
        let idle: Vec<StateKey> = states
            .live
            .iter()
            .filter(|(_, state)| state.users.is_empty())
            .map(|(key, _)| *key)
            .collect();
        states.released.retain(|_, slot| slot.strong_count() > 0);
        states.dropping.retain(|_, done| done.has_changed().is_ok());
        let (mut held, mut last) = (Vec::new(), Vec::new());
        for key in idle {
            let Some(state) = states.live.remove(&key) else {
                continue;
            };
            // Under the lock only an `Ext` or an acquire in flight holds another reference, so
            // a count of one means nothing can re-adopt it: it is dropped, and the next user
            // activates anew.
            if Arc::strong_count(&state.slot) > 1 {
                states.released.insert(key, Arc::downgrade(&state.slot));
                held.push(state);
            } else {
                let (done, waiting) = watch::channel(());
                states.dropping.insert(key, waiting);
                last.push((state, done));
            }
        }
        (held, last)
    };
    // Outside the lock: a held state's `T` lives on in its `Ext`.
    drop(held);
    if last.is_empty() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("lingxia-extension-drop".into())
        .spawn(move || drop(last));
    if let Err(err) = spawned {
        // The closure, and every state in it, was dropped with the failed spawn.
        crate::warn!("extension states dropped on the closing thread: {}", err);
    }
}

/// A native extension route's shared `&T`, activated on first use and dropped once no open
/// lxapp that used it remains. No lock: `T` brings its own interior mutability.
pub struct Ext<T: Extension> {
    state: Arc<T>,
    // Keeps the slot re-adoptable while this handle lives past its last session.
    _slot: Slot,
}

impl<T: Extension> Ext<T> {
    #[doc(hidden)]
    pub async fn __acquire(invocation: &HostInvocationContext) -> lingxia_error::Result<Self> {
        let Some(id) = invocation.extension() else {
            return Err(lingxia_error::Error::invalid_state(format!(
                "Ext<{}> is only for a native extension's routes",
                std::any::type_name::<T>()
            )));
        };
        let app = invocation.lxapp();
        let (slot, dropping) = {
            let mut states = states();
            // Checked under the lock: close cancels the session before it releases its states.
            if app.session.is_cancelled() {
                return Err(lingxia_error::Error::invalid_state(format!(
                    "lxapp {} has closed",
                    app.appid
                )));
            }
            let states = states.get_or_insert_with(States::default);
            let key = (id, TypeId::of::<T>());
            let adopted = states.released.remove(&key).and_then(|slot| slot.upgrade());
            let state = states.live.entry(key).or_insert_with(|| ExtensionState {
                slot: adopted.unwrap_or_default(),
                users: HashSet::new(),
            });
            state.users.insert((app.appid.clone(), app.session_id()));
            (Arc::clone(&state.slot), states.dropping.get(&key).cloned())
        };
        let state = slot
            .get_or_try_init(|| async {
                // One `T` at a time: the previous one's `Drop` finishes first.
                if let Some(mut done) = dropping {
                    let _ = done.changed().await;
                }
                let data_dir = app
                    .runtime
                    .app_data_dir()
                    .join(crate::lxapp::LINGXIA_DIR)
                    .join("extensions")
                    .join(id);
                tokio::fs::create_dir_all(&data_dir).await?;
                let ctx = ExtensionContext { id, data_dir };
                T::activate(&ctx)
                    .await
                    .map(|state| Arc::new(state) as Arc<dyn Any + Send + Sync>)
            })
            .await?;
        let state = Arc::clone(state)
            .downcast::<T>()
            .unwrap_or_else(|_| unreachable!("extension states are keyed by TypeId"));
        Ok(Self { state, _slot: slot })
    }
}

impl<T: Extension> Clone for Ext<T> {
    fn clone(&self) -> Self {
        Self {
            state: Arc::clone(&self.state),
            _slot: Arc::clone(&self._slot),
        }
    }
}

impl<T: Extension> Deref for Ext<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.state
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
        let runtime =
            lingxia_platform::Platform::new(dir("data"), dir("cache"), "en-US".into()).unwrap();
        let appid = format!("app.lingxia.ext-state.{}", uuid::Uuid::new_v4());
        crate::lxapp::register_synthetic_lxapp(appid.clone());
        let mut app = LxApp::new_with_session_class_for_test(
            appid,
            Arc::new(runtime),
            crate::appservice::LxAppWorkers::init(1),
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

    /// Drops slowly, as a state closing an SDK session does.
    struct Slow;

    static SLOW_DROPS: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// How many drops had finished when each activation ran.
    static SLOW_ACTIVATIONS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    impl Extension for Slow {
        async fn activate(_: &ExtensionContext) -> lingxia_error::Result<Self> {
            let dropped = SLOW_DROPS.lock().unwrap().len();
            SLOW_ACTIVATIONS.lock().unwrap().push(dropped);
            Ok(Slow)
        }
    }

    impl Drop for Slow {
        fn drop(&mut self) {
            std::thread::sleep(Duration::from_millis(100));
            let thread = std::thread::current()
                .name()
                .unwrap_or_default()
                .to_string();
            SLOW_DROPS.lock().unwrap().push(thread);
        }
    }

    #[tokio::test]
    async fn the_last_close_drops_off_its_thread_and_the_next_activation_waits_for_it() {
        let (_root1, first) = session();
        drop(acquire_as::<Slow>(&first, "com.test.slow-drop").await);
        let closing = std::time::Instant::now();
        close(&first);
        assert!(
            closing.elapsed() < Duration::from_millis(100),
            "closing does not wait for Drop"
        );

        let (_root2, second) = session();
        drop(acquire_as::<Slow>(&second, "com.test.slow-drop").await);
        assert_eq!(*SLOW_ACTIVATIONS.lock().unwrap(), [0, 1]);
        assert_eq!(*SLOW_DROPS.lock().unwrap(), ["lingxia-extension-drop"]);
        close(&second);
    }
}
