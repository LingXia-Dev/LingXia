//! `lx.automation().sensors` and `session.sensors.*`: hold the device in a pose, or shake it.
//!
//! The pose is the whole process's, so it belongs to the run and attempt that set it and ends
//! with them. `lxdev` sets one outside a run, until it resets it or a run starts.

#[cfg(feature = "system-answer")]
use crate::auto_err;
use crate::require_host_context;
#[cfg(feature = "system-answer")]
use lingxia_platform::sensors::simulate::{self, Pose};
use rong::{HostError, JSContext, JSObject, JSResult, js_class, js_method};
#[cfg(feature = "system-answer")]
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[cfg(feature = "system-answer")]
#[derive(Clone)]
pub(crate) struct SensorRunScope {
    run_id: String,
    admit: Arc<dyn Fn() -> Result<Option<u64>, String> + Send + Sync>,
}

#[cfg(feature = "system-answer")]
pub(crate) fn attach_run_scope(
    ctx: &JSContext,
    run_id: String,
    admit: impl Fn() -> Result<Option<u64>, String> + Send + Sync + 'static,
) {
    // A run starts from the phone's own sensors, or lying flat, whatever `lxdev` left.
    let _ = reset_dev();
    ctx.set_state(SensorRunScope {
        run_id,
        admit: Arc::new(admit),
    });
}

/// The run that holds the device now, and its attempt.
#[cfg(feature = "system-answer")]
type Holder = Option<(String, Option<u64>)>;

#[cfg(feature = "system-answer")]
fn holder() -> MutexGuard<'static, Holder> {
    static HOLDER: Mutex<Holder> = Mutex::new(None);
    HOLDER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a caller does with the device; resolves once it is done.
#[cfg(feature = "system-answer")]
#[derive(Clone, Copy)]
pub enum Act {
    Pose(Pose),
    Shake,
}

#[cfg(feature = "system-answer")]
impl Act {
    fn start(self) -> Result<std::time::Duration, String> {
        match self {
            Act::Pose(pose) => simulate::pose(pose),
            Act::Shake => simulate::shake(),
        }
        .map_err(str::to_owned)
    }
}

#[cfg(feature = "system-answer")]
fn start_for(run_id: &str, attempt: Option<u64>, act: Act) -> Result<std::time::Duration, String> {
    let mut holder = holder();
    if holder.as_ref().is_some_and(|(held, _)| held != run_id) {
        return Err("E_INVALID_STATE: another automation run holds the sensors".into());
    }
    let length = act.start()?;
    *holder = Some((run_id.to_owned(), attempt));
    Ok(length)
}

#[cfg(feature = "system-answer")]
async fn in_run(ctx: &JSContext, act: Act) -> JSResult<()> {
    let scope = ctx.get_state::<SensorRunScope>().cloned().ok_or_else(|| {
        crate::error::outside_host_run(
            "the sensors are posed only inside a host automation run (lxdev test)",
        )
    })?;
    let attempt = (scope.admit)().map_err(auto_err)?;
    let length = start_for(&scope.run_id, attempt, act).map_err(auto_err)?;
    tokio::time::sleep(length).await;
    Ok(())
}

#[cfg(feature = "system-answer")]
fn outside_runs<T>(act: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let holder = holder();
    if holder.is_some() {
        return Err("E_INVALID_STATE: a test run holds the sensors".into());
    }
    act()
}

/// `session.sensors.pose` and `.shake`. Returns how long it takes.
#[cfg(feature = "system-answer")]
pub fn act_dev(act: Act) -> Result<std::time::Duration, String> {
    outside_runs(|| act.start())
}

/// `session.sensors.reset`.
#[cfg(feature = "system-answer")]
pub fn reset_dev() -> Result<(), String> {
    outside_runs(|| {
        simulate::reset();
        Ok(())
    })
}

#[cfg(feature = "system-answer")]
fn release(ended: impl FnOnce(&str, Option<u64>) -> bool) -> bool {
    let mut holder = holder();
    let held = holder
        .take_if(|(run_id, attempt)| ended(run_id, *attempt))
        .is_some();
    if held {
        simulate::reset();
    }
    held
}

/// Whether the attempt had posed the device.
#[cfg(feature = "system-answer")]
pub(crate) fn reclaim_attempt(run_id: &str, attempt: u64) -> bool {
    release(|held, of| held == run_id && of == Some(attempt))
}

#[cfg(feature = "system-answer")]
pub(crate) fn clear_run(run_id: &str) {
    release(|held, _| held == run_id);
}

#[js_class(clone)]
pub(crate) struct JSSensorDriver {}

#[js_class(rename = "SensorDriver")]
impl JSSensorDriver {
    #[js_method(constructor)]
    fn _ctor() -> JSResult<()> {
        Err(HostError::new(rong::error::E_ILLEGAL_CONSTRUCTOR, "Use lx.automation()").into())
    }

    /// Turn the device to a pose; resolves once it is there.
    #[js_method]
    async fn pose(&self, ctx: JSContext, options: JSObject) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            let options = crate::resolve::js_object_to_json(&options)?;
            let pose = serde_json::from_value::<Pose>(options)
                .map_err(|e| crate::error::invalid_arg(format!("sensors.pose: {e}")))?;
            in_run(&ctx, Act::Pose(pose)).await
        }
        #[cfg(not(feature = "system-answer"))]
        {
            let _ = options;
            Err(not_built())
        }
    }

    /// Shake the device once; resolves when it is over.
    #[js_method]
    async fn shake(&self, ctx: JSContext) -> JSResult<()> {
        require_host_context(&ctx)?;
        #[cfg(feature = "system-answer")]
        {
            in_run(&ctx, Act::Shake).await
        }
        #[cfg(not(feature = "system-answer"))]
        {
            Err(not_built())
        }
    }
}

#[cfg(not(feature = "system-answer"))]
fn not_built() -> rong::RongJSError {
    crate::error::not_supported("host was built without simulated sensors")
}

#[cfg(all(test, feature = "system-answer"))]
mod tests {
    use super::*;

    #[test]
    fn a_pose_ends_with_the_attempt_that_set_it_and_lxdev_waits_for_the_run() {
        // Under test the holder alone is checked: the test binary has no sensors to pose.
        *holder() = Some(("run".into(), Some(1)));
        assert!(!reclaim_attempt("run", 2));
        assert!(!reclaim_attempt("other", 1));
        for refused in [
            act_dev(Act::Shake).unwrap_err(),
            reset_dev().unwrap_err(),
            start_for("other", None, Act::Shake).unwrap_err(),
        ] {
            assert!(refused.starts_with("E_INVALID_STATE: "), "{refused}");
        }
        assert!(reclaim_attempt("run", 1));
        assert!(!reclaim_attempt("run", 1));
        assert!(reset_dev().is_ok());
        *holder() = Some(("run".into(), None));
        clear_run("run");
        assert!(holder().is_none());
    }
}
