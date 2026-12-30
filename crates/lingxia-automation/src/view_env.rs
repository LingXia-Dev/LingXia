//! `page.environment()` — a spec pins a GPU page's appearance and stills its motion;
//! `page.pinState()` holds one of its elements hovered.
//!
//! The override lives in the page, never in device or product settings, and
//! belongs to the run and attempt that set it: the attempt's end, and every
//! terminal transition of the run, clears it on the page.

use crate::gpu::{GpuPageAutomation, TestEnvironment, WebGpuRefusal};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Once, OnceLock, Weak};

/// What a lease holds on its page; each is leased and cleared on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Pin {
    Environment,
    Hover,
    MotionClock,
}

impl Pin {
    async fn clear(self, page: &Arc<dyn GpuPageAutomation>) {
        let _ = match self {
            Pin::Environment => page.environment(None).await,
            Pin::Hover => page.pin_state("", None, false).await,
            Pin::MotionClock => page.advance_motion(None).await,
        };
    }
}

struct Lease {
    run_id: String,
    /// The spec attempt that set it; `None` for the whole run.
    attempt: Option<u64>,
    page: Weak<dyn GpuPageAutomation>,
}

/// By page instance id and what is pinned.
type Leases = HashMap<(String, Pin), Lease>;

fn leases() -> &'static Mutex<Leases> {
    static LEASES: OnceLock<Mutex<Leases>> = OnceLock::new();
    LEASES.get_or_init(Default::default)
}

fn with_leases<T>(f: impl FnOnce(&mut Leases) -> T) -> T {
    let mut leases = leases().lock().unwrap_or_else(|err| err.into_inner());
    leases.retain(|_, lease| lease.page.strong_count() > 0);
    f(&mut leases)
}

/// Parse `{ appearance?: 'light' | 'dark' | null, still?: boolean, textScale?: number | null,
/// contrast?: 'standard' | 'high' | null, now?: number, glass?: 'solid' | 'glass' }`.
/// The page checks the scale's range.
pub(crate) fn parse_pin(
    appearance: Option<&str>,
    still: Option<bool>,
    text_scale: Option<f64>,
    contrast: Option<&str>,
    now: Option<f64>,
    glass: Option<&str>,
) -> Result<TestEnvironment, String> {
    let glass = glass
        .map(|name| {
            crate::gpu::TestGlass::parse(name).ok_or_else(|| {
                format!("E_INVALID_ARG: glass must be 'solid' or 'glass', not '{name}'")
            })
        })
        .transpose()?;
    let now = match now {
        None => None,
        Some(ms) if ms.is_finite() && ms >= 0.0 => Some(ms as u64),
        Some(_) => return Err("E_INVALID_ARG: now is epoch milliseconds, 0 or more".into()),
    };
    let high_contrast = match contrast {
        None => None,
        Some("standard") => Some(false),
        Some("high") => Some(true),
        Some(other) => {
            return Err(format!(
                "E_INVALID_ARG: contrast must be 'standard', 'high' or null, not '{other}'"
            ));
        }
    };
    let dark = match appearance {
        None => None,
        Some("light") => Some(false),
        Some("dark") => Some(true),
        Some(other) => {
            return Err(format!(
                "E_INVALID_ARG: appearance must be 'light', 'dark' or null, not '{other}'"
            ));
        }
    };
    Ok(TestEnvironment {
        dark,
        still: still.unwrap_or(false),
        text_scale: text_scale.map(|scale| scale as f32),
        high_contrast,
        now,
        glass,
    })
}

/// Lease `kind` on page `instance` to the run's attempt (`hold`) or release it, then apply.
async fn lease(
    run_id: &str,
    attempt: Option<u64>,
    instance: &str,
    page: Arc<dyn GpuPageAutomation>,
    kind: Pin,
    hold: bool,
    apply: crate::gpu::GpuFuture<Value>,
) -> Result<Value, String> {
    let key = (instance.to_owned(), kind);
    with_leases(|leases| match leases.get(&key) {
        Some(lease) if lease.run_id != run_id => Err(match kind {
            Pin::Environment => {
                "E_INVALID_STATE: this page's environment is pinned by another automation run"
            }
            Pin::Hover => "E_INVALID_STATE: this page's hover is pinned by another automation run",
            Pin::MotionClock => {
                "E_INVALID_STATE: this page's motion clock is pinned by another automation run"
            }
        }
        .to_owned()),
        _ => {
            if hold {
                leases.insert(
                    key.clone(),
                    Lease {
                        run_id: run_id.to_owned(),
                        attempt,
                        page: Arc::downgrade(&page),
                    },
                );
            } else {
                leases.remove(&key);
            }
            Ok(())
        }
    })?;
    let applied = apply.await;
    if applied.is_err() && hold {
        with_leases(|leases| leases.remove(&key));
    }
    applied
}

/// The active run-scoped environment override applied to every GPU page in the app
/// (existing and newly pushed) until cleared or the attempt/run ends.
#[derive(Clone)]
struct RunEnvPin {
    run_id: String,
    attempt: Option<u64>,
    pin: TestEnvironment,
}

fn run_env_pin() -> &'static Mutex<Option<RunEnvPin>> {
    static RUN_PIN: OnceLock<Mutex<Option<RunEnvPin>>> = OnceLock::new();
    RUN_PIN.get_or_init(|| Mutex::new(None))
}

fn ensure_register_hook() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        crate::gpu::set_on_register(Arc::new(|instance, page| {
            let active = run_env_pin()
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clone();
            let Some(active) = active else {
                return;
            };
            with_leases(|leases| {
                leases.insert(
                    (instance.to_owned(), Pin::Environment),
                    Lease {
                        run_id: active.run_id.clone(),
                        attempt: active.attempt,
                        page: Arc::downgrade(&page),
                    },
                );
            });
            let pin = active.pin;
            let _ = std::thread::Builder::new()
                .name("lingxia-test-view-env-inherit".into())
                .spawn(move || {
                    let _ = futures::executor::block_on(page.environment(Some(pin)));
                    // The run may have ended while the pin was applying; its reclaim found the
                    // lease but cleared before this landed, so undo it here.
                    let still_pinned = run_env_pin()
                        .lock()
                        .unwrap_or_else(|err| err.into_inner())
                        .as_ref()
                        .is_some_and(|p| p.run_id == active.run_id && p.attempt == active.attempt);
                    if !still_pinned {
                        let _ = futures::executor::block_on(page.environment(None));
                    }
                });
        }));
    });
}

/// Apply `pin` (or clear it, `None`) to page `instance` and every other live GPU page
/// for the run's attempt, and inherit it onto pages created later in the same run/attempt.
pub(crate) async fn set(
    run_id: &str,
    attempt: Option<u64>,
    instance: &str,
    page: Arc<dyn GpuPageAutomation>,
    pin: Option<TestEnvironment>,
) -> Result<Value, String> {
    ensure_register_hook();
    {
        let mut active = run_env_pin().lock().unwrap_or_else(|err| err.into_inner());
        if let Some(existing) = active.as_ref()
            && existing.run_id != run_id
        {
            return Err(
                "E_INVALID_STATE: the app's environment is pinned by another automation run"
                    .to_owned(),
            );
        }
        *active = pin.map(|pin| RunEnvPin {
            run_id: run_id.to_owned(),
            attempt,
            pin,
        });
    }
    let apply = page.environment(pin);
    let result = lease(
        run_id,
        attempt,
        instance,
        page,
        Pin::Environment,
        pin.is_some(),
        apply,
    )
    .await;
    if result.is_err() && pin.is_some() {
        let mut active = run_env_pin().lock().unwrap_or_else(|err| err.into_inner());
        if active.as_ref().is_some_and(|p| p.run_id == run_id) {
            *active = None;
        }
        return result;
    }
    // Propagate to all other live registered GPU pages so tab switches and back-stack pages match.
    for (other_id, other_page) in crate::gpu::active_pages() {
        if other_id == instance {
            continue;
        }
        let apply_other = other_page.environment(pin);
        let _ = lease(
            run_id,
            attempt,
            &other_id,
            other_page,
            Pin::Environment,
            pin.is_some(),
            apply_other,
        )
        .await;
    }
    result
}

/// Hold the `index`th match of `css` hovered on page `instance` for the run's attempt, or
/// lift the pin (`hover: false`).
pub(crate) async fn pin_hover(
    run_id: &str,
    attempt: Option<u64>,
    instance: &str,
    page: Arc<dyn GpuPageAutomation>,
    css: &str,
    index: Option<usize>,
    hover: bool,
) -> Result<Value, String> {
    let apply = page.pin_state(css, index, hover);
    lease(run_id, attempt, instance, page, Pin::Hover, hover, apply).await
}

/// The run a page call belongs to, and the attempt it may act for.
#[derive(Clone)]
pub(crate) struct ViewEnvRunScope {
    run_id: String,
    admit: Arc<dyn Fn() -> Result<Option<u64>, String> + Send + Sync>,
}

pub(crate) fn attach_run_scope(
    ctx: &rong::JSContext,
    run_id: String,
    admit: impl Fn() -> Result<Option<u64>, String> + Send + Sync + 'static,
) {
    ctx.set_state(ViewEnvRunScope {
        run_id,
        admit: Arc::new(admit),
    });
}

/// `set` for the run `ctx` belongs to.
pub(crate) async fn set_in_run(
    ctx: &rong::JSContext,
    instance: &str,
    page: Arc<dyn GpuPageAutomation>,
    pin: Option<TestEnvironment>,
) -> Result<Value, String> {
    let scope = ctx
        .get_state::<ViewEnvRunScope>()
        .cloned()
        .ok_or("a page's environment is pinned only inside a host automation run (lxdev test)")?;
    let attempt = (scope.admit)()?;
    set(&scope.run_id, attempt, instance, page, pin).await
}

/// `pin_hover` for the run `ctx` belongs to.
pub(crate) async fn pin_hover_in_run(
    ctx: &rong::JSContext,
    instance: &str,
    page: Arc<dyn GpuPageAutomation>,
    css: &str,
    index: Option<usize>,
    hover: bool,
) -> Result<Value, String> {
    let scope = ctx
        .get_state::<ViewEnvRunScope>()
        .cloned()
        .ok_or("a page's hover is pinned only inside a host automation run (lxdev test)")?;
    let attempt = (scope.admit)()?;
    pin_hover(&scope.run_id, attempt, instance, page, css, index, hover).await
}

/// Admits a call that only a host automation run (`lxdev test`) may make.
pub(crate) fn in_run(ctx: &rong::JSContext, what: &str) -> Result<(), String> {
    let scope = ctx
        .get_state::<ViewEnvRunScope>()
        .cloned()
        .ok_or_else(|| format!("{what} only inside a host automation run (lxdev test)"))?;
    (scope.admit)().map(|_| ())
}

/// Freeze and advance the page's motion clock for the run `ctx` belongs to, or restore real time (`None`).
pub(crate) async fn advance_motion_in_run(
    ctx: &rong::JSContext,
    instance: &str,
    page: Arc<dyn GpuPageAutomation>,
    ms: Option<f64>,
) -> Result<Value, String> {
    let scope = ctx.get_state::<ViewEnvRunScope>().cloned().ok_or(
        "a page's motion clock is controlled only inside a host automation run (lxdev test)",
    )?;
    let attempt = (scope.admit)()?;
    let apply = page.advance_motion(ms);
    lease(
        &scope.run_id,
        attempt,
        instance,
        page,
        Pin::MotionClock,
        ms.is_some(),
        apply,
    )
    .await
}

/// The page's pin and the facts a visual baseline records. A read changes
/// nothing, so it never consults the leases: any run, or none, may read.
pub(crate) async fn read(page: Arc<dyn GpuPageAutomation>) -> Result<Value, String> {
    page.environment_facts().await
}

fn take(keep: impl Fn(&Lease) -> bool) -> Vec<(Pin, Arc<dyn GpuPageAutomation>)> {
    with_leases(|leases| {
        let mut taken = Vec::new();
        leases.retain(|(_, kind), lease| {
            if keep(lease) {
                return true;
            }
            taken.extend(lease.page.upgrade().map(|page| (*kind, page)));
            false
        });
        taken
    })
}

/// The run attempt that refuses WebGPU, until it ends. The refusal is the process's, not a
/// page's: pages opened later are refused too.
struct RunRefusal {
    run_id: String,
    attempt: Option<u64>,
}

fn run_refusal() -> &'static Mutex<Option<RunRefusal>> {
    static REFUSAL: Mutex<Option<RunRefusal>> = Mutex::new(None);
    &REFUSAL
}

/// `refuseWebGPU` for the run `ctx` belongs to; `None` lifts it.
pub(crate) fn refuse_webgpu_in_run(
    ctx: &rong::JSContext,
    refusal: Option<WebGpuRefusal>,
) -> Result<Value, String> {
    let scope = ctx
        .get_state::<ViewEnvRunScope>()
        .cloned()
        .ok_or("WebGPU is refused only inside a host automation run (lxdev test)")?;
    let attempt = (scope.admit)()?;
    let mut held = run_refusal().lock().unwrap_or_else(|err| err.into_inner());
    if held
        .as_ref()
        .is_some_and(|held| held.run_id != scope.run_id)
    {
        return Err("E_INVALID_STATE: WebGPU is refused by another automation run".into());
    }
    crate::gpu::refuse_webgpu(refusal)?;
    *held = refusal.map(|_| RunRefusal {
        run_id: scope.run_id.clone(),
        attempt,
    });
    Ok(Value::Null)
}

/// Lift the refusal when `ends` says its run or attempt is over.
fn lift_refusal(ends: impl Fn(&RunRefusal) -> bool) {
    let mut held = run_refusal().lock().unwrap_or_else(|err| err.into_inner());
    if held.as_ref().is_some_and(ends) {
        *held = None;
        let _ = crate::gpu::refuse_webgpu(None);
    }
}

/// Clear the pins attempt `attempt` of `run_id` set; answers how many pages.
/// A page that fails to clear is already gone or disposing.
pub(crate) async fn reclaim_attempt(run_id: &str, attempt: u64) -> usize {
    lift_refusal(|held| held.run_id == run_id && held.attempt == Some(attempt));
    {
        let mut active = run_env_pin().lock().unwrap_or_else(|err| err.into_inner());
        if active
            .as_ref()
            .is_some_and(|p| p.run_id == run_id && p.attempt == Some(attempt))
        {
            *active = None;
        }
    }
    let pages = take(|lease| !(lease.run_id == run_id && lease.attempt == Some(attempt)));
    for (kind, page) in &pages {
        kind.clear(page).await;
    }
    pages.len()
}

/// Clear every pin of a run. Called on every terminal transition of the run,
/// which may be on a thread without an async runtime.
pub(crate) fn clear_run(run_id: &str) {
    lift_refusal(|held| held.run_id == run_id);
    {
        let mut active = run_env_pin().lock().unwrap_or_else(|err| err.into_inner());
        if active.as_ref().is_some_and(|p| p.run_id == run_id) {
            *active = None;
        }
    }
    let pages = take(|lease| lease.run_id != run_id);
    if pages.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("lingxia-test-view-env-clear".into())
        .spawn(move || {
            futures::executor::block_on(async {
                for (kind, page) in &pages {
                    kind.clear(page).await;
                }
            })
        });
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::gpu::{GpuAction, GpuFuture};
    use serde_json::json;
    use std::time::{Duration, Instant};

    /// Records the environments it was sent, once the request is polled.
    #[derive(Default)]
    pub(crate) struct FakePage {
        pub(crate) sent: Arc<Mutex<Vec<Option<TestEnvironment>>>>,
        pub(crate) hovers: Arc<Mutex<Vec<bool>>>,
    }

    impl GpuPageAutomation for FakePage {
        fn query(&self, _: &str, _: Option<usize>, _: bool, _: Option<usize>) -> GpuFuture<Value> {
            Box::pin(async { Ok(Value::Null) })
        }
        fn act(&self, _: &str, _: Option<usize>, _: GpuAction) -> GpuFuture<()> {
            Box::pin(async { Ok(()) })
        }
        fn screenshot(&self, _: bool) -> GpuFuture<Vec<u8>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn environment_facts(&self) -> GpuFuture<Value> {
            let sent = self.sent.clone();
            Box::pin(async move {
                let pin = sent.lock().unwrap().last().copied().flatten();
                Ok(
                    json!({ "appearance": pin.and_then(|p| p.dark).map(|d| if d { "dark" } else { "light" }) }),
                )
            })
        }
        fn environment(&self, pin: Option<TestEnvironment>) -> GpuFuture<Value> {
            let sent = self.sent.clone();
            Box::pin(async move {
                sent.lock().unwrap().push(pin);
                Ok(Value::Null)
            })
        }
        fn pin_state(&self, _: &str, _: Option<usize>, hover: bool) -> GpuFuture<Value> {
            let hovers = self.hovers.clone();
            Box::pin(async move {
                hovers.lock().unwrap().push(hover);
                Ok(Value::Null)
            })
        }
    }

    pub(crate) fn sent(page: &FakePage) -> Vec<Option<TestEnvironment>> {
        page.sent.lock().unwrap().clone()
    }

    pub(crate) fn wait_cleared(page: &FakePage) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while sent(page).last() != Some(&None) {
            assert!(Instant::now() < deadline, "the page was not cleared");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub(crate) const DARK: TestEnvironment = TestEnvironment {
        dark: Some(true),
        still: true,
        text_scale: None,
        high_contrast: None,
        now: None,
        glass: None,
    };

    /// The run pin is app-wide, as in a host: tests that pin take turns.
    pub(crate) fn serial() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: Mutex<()> = Mutex::new(());
        SERIAL.lock().unwrap_or_else(|err| err.into_inner())
    }

    pub(crate) fn pin(run_id: &str, attempt: Option<u64>, instance: &str) -> Arc<FakePage> {
        let page = Arc::new(FakePage::default());
        futures::executor::block_on(set(run_id, attempt, instance, page.clone(), Some(DARK)))
            .unwrap();
        page
    }

    /// A refusal lasts until its own attempt or run ends; another attempt's or run's end
    /// leaves it.
    #[test]
    fn only_its_own_attempt_or_run_lifts_a_webgpu_refusal() {
        let _serial = serial();
        let lifted = Arc::new(Mutex::new(Vec::new()));
        let seen = lifted.clone();
        crate::gpu::set_refuse_webgpu(Arc::new(move |refusal| seen.lock().unwrap().push(refusal)));
        let hold = |attempt| {
            *run_refusal().lock().unwrap() = Some(RunRefusal {
                run_id: "refusing".into(),
                attempt: Some(attempt),
            });
        };
        hold(2);
        futures::executor::block_on(reclaim_attempt("refusing", 1));
        clear_run("another");
        assert!(lifted.lock().unwrap().is_empty());
        futures::executor::block_on(reclaim_attempt("refusing", 2));
        assert_eq!(*lifted.lock().unwrap(), [None]);
        hold(3);
        clear_run("refusing");
        assert_eq!(*lifted.lock().unwrap(), [None, None]);
        assert!(run_refusal().lock().unwrap().is_none());
    }

    #[test]
    fn pins_parse_strictly() {
        assert_eq!(
            parse_pin(Some("dark"), Some(true), None, None, None, None),
            Ok(DARK)
        );
        assert_eq!(
            parse_pin(None, None, Some(1.3), Some("high"), None, Some("solid")),
            Ok(TestEnvironment {
                dark: None,
                still: false,
                text_scale: Some(1.3),
                high_contrast: Some(true),
                now: None,
                glass: Some(crate::gpu::TestGlass::Solid),
            })
        );
        for bad in [
            parse_pin(Some("sepia"), None, None, None, None, None),
            parse_pin(None, None, None, Some("more"), None, None),
            parse_pin(None, None, None, None, Some(-1.0), None),
            parse_pin(None, None, None, None, None, Some("clear")),
        ] {
            assert!(bad.unwrap_err().starts_with("E_INVALID_ARG"));
        }
    }

    #[test]
    fn an_attempt_end_clears_only_that_attempts_pins() {
        let _serial = serial();
        let ended = pin("env-attempt", Some(1), "env-attempt-a");
        let next = pin("env-attempt", Some(2), "env-attempt-b");
        assert_eq!(
            futures::executor::block_on(reclaim_attempt("env-attempt", 1)),
            1
        );
        assert_eq!(sent(&ended), vec![Some(DARK), None]);
        assert_eq!(sent(&next), vec![Some(DARK)]);
        clear_run("env-attempt");
        wait_cleared(&next);
    }

    #[test]
    fn an_attempt_end_lifts_its_hover_pin_and_leaves_the_environment_to_its_own_lease() {
        let _serial = serial();
        let page = pin("hover-attempt", Some(1), "hover-attempt-a");
        futures::executor::block_on(pin_hover(
            "hover-attempt",
            Some(1),
            "hover-attempt-a",
            page.clone(),
            "#b",
            None,
            true,
        ))
        .unwrap();
        let busy = futures::executor::block_on(pin_hover(
            "hover-intruder",
            Some(1),
            "hover-attempt-a",
            page.clone(),
            "#b",
            None,
            false,
        ));
        assert!(busy.unwrap_err().starts_with("E_INVALID_STATE"));
        assert_eq!(
            futures::executor::block_on(reclaim_attempt("hover-attempt", 1)),
            2
        );
        assert_eq!(*page.hovers.lock().unwrap(), vec![true, false]);
        assert_eq!(sent(&page), vec![Some(DARK), None]);
    }

    #[test]
    fn another_run_cannot_take_a_pinned_page() {
        let _serial = serial();
        let page = pin("env-owner", Some(1), "env-owned");
        let other = futures::executor::block_on(set(
            "env-intruder",
            Some(1),
            "env-owned",
            page.clone(),
            None,
        ));
        assert!(other.unwrap_err().starts_with("E_INVALID_STATE"));
        // Reading is not taking: another run's read answers the owner's pin.
        let read = futures::executor::block_on(read(page.clone())).unwrap();
        assert_eq!(read["appearance"], "dark");
        assert_eq!(sent(&page), vec![Some(DARK)]);
        // Clearing its own pin by hand releases the page.
        futures::executor::block_on(set("env-owner", Some(1), "env-owned", page.clone(), None))
            .unwrap();
        assert_eq!(
            futures::executor::block_on(reclaim_attempt("env-owner", 1)),
            0
        );
        assert_eq!(sent(&page), vec![Some(DARK), None]);
    }
}
