//! Page identity and host admission stay above the device worker.
use crate::host::{AuthenticatedCaller, EffectiveRoutePolicy, RouteAudience, authorize};
use crate::{AppSessionClass, GpuPageView, PageInstance};
use lingxia_platform::sensors::{Kind, PageSensors, Sensors};
use std::sync::{Arc, Mutex, PoisonError, RwLock, Weak};

/// The part of a page that reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SensorOrigin {
    Logic,
    View,
    /// The View of a page that has no Logic.
    ViewWithoutLogic,
}

/// Which page wants to read a sensor. The runtime fills it in, never the page.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct SensorCaller {
    pub appid: String,
    pub session: u64,
    /// The page's instance, unique while the app runs.
    pub page: String,
    pub class: AppSessionClass,
    pub origin: SensorOrigin,
}

type Restriction = Box<dyn Fn(&SensorCaller, Kind) -> bool + Send + Sync>;
static RESTRICTIONS: RwLock<Vec<Restriction>> = RwLock::new(Vec::new());

/// Keep some pages away from some sensors. Otherwise any lxapp page on screen may
/// read them; a plugin's page never may.
///
/// `allow` runs on a worker before every reading, so it must answer from what it has at hand:
/// no prompt, no I/O. `false` ends a page's running streams. Of several, each must allow.
pub fn restrict_sensors(allow: impl Fn(&SensorCaller, Kind) -> bool + Send + Sync + 'static) {
    RESTRICTIONS
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .push(Box::new(allow));
}

fn allowed(caller: &SensorCaller, kind: Kind) -> bool {
    RESTRICTIONS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .all(|allow| allow(caller, kind))
}

/// The page service's leases, reachable without its worker.
#[derive(Default)]
pub(crate) struct LogicSensors(Mutex<Weak<Mutex<PageSensors>>>);

fn pause(leases: Weak<Mutex<PageSensors>>) {
    if let Some(leases) = leases.upgrade() {
        leases
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pause();
    }
}

impl PageInstance {
    /// Leases for a new page service. Its predecessor may be stuck and never let go of its own,
    /// so they end here, while there is still a way to them.
    pub(crate) fn logic_sensor_leases(&self) -> Arc<Mutex<PageSensors>> {
        let leases = Arc::new(Mutex::new(self.sensor_leases(SensorOrigin::Logic)));
        let previous = std::mem::replace(
            &mut *self
                .logic_sensors()
                .0
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
            Arc::downgrade(&leases),
        );
        pause(previous);
        leases
    }

    /// Stop the hardware from the hiding thread: a busy Logic worker may never run its hook.
    /// Call it after the page or app reads as hidden, holding no page or app lock.
    pub(crate) fn pause_logic_sensors(&self) {
        let leases = self
            .logic_sensors()
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        pause(leases);
    }

    pub(crate) fn sensor_caller(&self, origin: SensorOrigin) -> Option<SensorCaller> {
        let app = self.owning_lxapp();
        let caller = AuthenticatedCaller::for_lxapp(&app);
        if self.plugin_id().is_some()
            || !authorize(
                &caller,
                EffectiveRoutePolicy::new(RouteAudience::AppSessionOnly),
            )
        {
            return None;
        }
        Some(SensorCaller {
            appid: self.appid(),
            session: app.session_id(),
            page: self.instance_id_string(),
            class: caller.session_class(),
            origin,
        })
    }

    pub(crate) fn sensor_leases(&self, origin: SensorOrigin) -> PageSensors {
        let caller = self.sensor_caller(origin);
        self.owning_lxapp()
            .platform
            .sensors()
            .page()
            .with_policy(move |kind| caller.as_ref().is_some_and(|caller| allowed(caller, kind)))
    }

    /// Only a live page and the exact attached bridge connection may keep sampling.
    pub fn check_gpu_sensor(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
        generation: u64,
    ) -> Result<(), &'static str> {
        if self.plugin_id().is_some() {
            return Err("E_PERMISSION_DENIED");
        }
        if !self.is_current_gpu_endpoint(endpoint)
            || !self.is_visible()
            || !self.owning_lxapp().is_shown()
            || !self.bridge().matches_gpu_connection(endpoint, generation)
        {
            return Err("E_ABORT");
        }
        if self.logic_enabled() != (generation != 0) {
            return Err("E_PERMISSION_DENIED");
        }
        Ok(())
    }

    pub fn gpu_sensor_page(
        &self,
        endpoint: &Arc<dyn GpuPageView>,
        generation: u64,
    ) -> Result<PageSensors, &'static str> {
        self.check_gpu_sensor(endpoint, generation)?;
        if lingxia_platform::sensors::probe_pending() {
            return Err("E_ABORT");
        }
        Ok(self.sensor_leases(if generation == 0 {
            SensorOrigin::ViewWithoutLogic
        } else {
            SensorOrigin::View
        }))
    }
}
