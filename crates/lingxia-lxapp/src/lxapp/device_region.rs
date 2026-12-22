//! Process-wide host region settings (`timeZone`, `hourCycle`, `firstWeekday`), sampled once
//! per host and pushed to Logic (`lx.device.timeZone` / `hourCycle`, `Intl` defaults) and every live View.
use crate::lxapp::get_lxapps_manager;
use std::sync::{LazyLock, Mutex};

const DEFAULT_TIME_ZONE: &str = "UTC";
const DEFAULT_HOUR_CYCLE: &str = "h23";
const DEFAULT_FIRST_WEEKDAY: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceRegion {
    /// IANA time zone name (e.g. `Asia/Shanghai`, `Europe/Berlin`), or `UTC` until reported.
    pub time_zone: String,
    /// `"h12"` or `"h23"`.
    pub hour_cycle: String,
    /// ISO weekday `1 = Monday .. 7 = Sunday`.
    pub first_weekday: u8,
}

impl Default for DeviceRegion {
    fn default() -> Self {
        Self {
            time_zone: DEFAULT_TIME_ZONE.into(),
            hour_cycle: DEFAULT_HOUR_CYCLE.into(),
            first_weekday: DEFAULT_FIRST_WEEKDAY,
        }
    }
}

struct State {
    revision: u64,
    region: DeviceRegion,
}

static REGION: LazyLock<Mutex<State>> = LazyLock::new(|| {
    Mutex::new(State {
        revision: 0,
        region: DeviceRegion::default(),
    })
});

/// Convert a Sunday-first weekday (1 = Sunday .. 7 = Saturday, as Java/Foundation/ICU use)
/// into ISO 8601 (1 = Monday .. 7 = Sunday).
pub fn weekday_from_sunday_first(day: i32) -> Option<u8> {
    match day {
        1 => Some(7),
        2..=7 => Some((day - 1) as u8),
        _ => None,
    }
}

pub fn device_region() -> DeviceRegion {
    REGION
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .region
        .clone()
}

pub fn device_region_snapshot() -> (DeviceRegion, u64) {
    let guard = REGION.lock().unwrap_or_else(|p| p.into_inner());
    (guard.region.clone(), guard.revision)
}

/// Update any provided valid host region fields; broadcasts to Logic and every live View
/// when any field changed. Returns `true` when the effective record changed.
pub fn update_device_region(
    time_zone: Option<&str>,
    hour_cycle: Option<&str>,
    first_weekday: Option<u8>,
) -> bool {
    let (region, revision) = {
        let mut guard = REGION.lock().unwrap_or_else(|p| p.into_inner());
        let mut next = guard.region.clone();
        if let Some(zone) = time_zone
            .map(str::trim)
            .filter(|z| !z.is_empty() && z.len() <= 128)
        {
            next.time_zone = zone.to_owned();
        }
        if let Some(cycle) = hour_cycle.filter(|c| matches!(*c, "h12" | "h23")) {
            next.hour_cycle = cycle.to_owned();
        }
        if let Some(day) = first_weekday.filter(|d| (1..=7).contains(d)) {
            next.first_weekday = day;
        }
        if next == guard.region && guard.revision > 0 {
            return false;
        }
        guard.revision += 1;
        guard.region = next.clone();
        (next, guard.revision)
    };
    publish_region(&region, revision);
    true
}

fn publish_region(region: &DeviceRegion, revision: u64) {
    let Some(manager) = get_lxapps_manager() else {
        return;
    };
    let apps: Vec<_> = manager
        .lxapps
        .iter()
        .map(|entry| (entry.key().clone(), entry.value().clone()))
        .collect();
    let payload = serde_json::to_string(&serde_json::json!({
        "revision": revision,
        "timeZone": region.time_zone,
        "hourCycle": region.hour_cycle,
        "firstWeekday": region.first_weekday,
    }))
    .ok();
    for (appid, app) in apps {
        for page in app.live_page_instances() {
            page.push_view_environment(crate::page::PageViewEnvironment::DeviceRegion {
                time_zone: region.time_zone.clone(),
                hour_cycle: region.hour_cycle.clone(),
                first_weekday: region.first_weekday,
                revision,
            });
        }
        crate::appservice::event_bus::publish_app_event(
            &appid,
            crate::DEVICE_REGION_CHANGE_EVENT,
            payload.clone(),
        );
    }
}
