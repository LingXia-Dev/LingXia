//! `Intl` for Logic: rong's ECMA-402 over the embedded locale data where the engine has none, with
//! its default locale on the lxapp's language. An engine with its own `Intl` keeps it.
use crate::lxapp::LxApp;
use rong::{JSContext, JSResult, intl};
use std::sync::Arc;

/// The embedded locale data, loaded once a thread.
fn data() -> JSResult<intl::IntlData> {
    thread_local! {
        static DATA: Result<intl::IntlData, String> =
            intl::IntlData::try_from_static_blob(lingxia_i18n::intl::INTL_DATA)
                .and_then(|data| match lingxia_i18n::intl::CJ_DICTIONARY {
                    Some(dictionary) => data.with_supplement(dictionary),
                    None => Ok(data),
                })
                .map_err(|e| e.to_string());
    }
    DATA.with(Clone::clone).map_err(|error| {
        rong::RongJSError::from(rong::error::HostError::new(
            rong::error::E_INTERNAL,
            format!("the embedded locale data does not load: {error}"),
        ))
    })
}

/// `Intl` with the system's locale and zone, for a context no lxapp owns: an automation spec
/// reads the same `Intl` its app does.
pub fn install_system(ctx: &JSContext) -> JSResult<()> {
    intl::install(ctx, data, intl::IntlSettings::default())
}

pub(super) fn install(ctx: &JSContext, lxapp: &Arc<LxApp>) -> JSResult<()> {
    intl::install(ctx, data, settings(lxapp))?;
    // The lxapp language and the host region both feed the defaults.
    for event in [
        crate::DISPLAY_LANGUAGE_CHANGE_EVENT,
        crate::DEVICE_REGION_CHANGE_EVENT,
    ] {
        let app = Arc::downgrade(lxapp);
        // The callback's own context, not a captured clone: a clone owns the context, and an
        // engine may free this function only when it collects it, so the context would leak.
        let follow = rong::JSFunc::new(ctx, move |own: JSContext| {
            if let Some(app) = app.upgrade() {
                intl::set_settings(&own, settings(&app));
            }
        })?;
        super::event_bus::register_app_handler(ctx, event, follow)?;
    }
    Ok(())
}

fn settings(lxapp: &LxApp) -> intl::IntlSettings {
    // Until the host reports its region, `Intl` keeps the system zone and the locale's clock.
    let (region, revision) = crate::device_region_snapshot();
    let reported = revision > 0;
    let hour_cycle = match region.hour_cycle.as_str() {
        "h12" if reported => Some(intl::HourCycle::H12),
        "h23" if reported => Some(intl::HourCycle::H23),
        _ => None,
    };
    intl::IntlSettings {
        locale: Some(lxapp.content_language(&crate::display_language())),
        time_zone: reported.then_some(region.time_zone),
        hour_cycle,
    }
}
