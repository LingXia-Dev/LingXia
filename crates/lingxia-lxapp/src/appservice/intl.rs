//! `Intl` for Logic on QuickJS (Android, Windows) and JSVM (HarmonyOS), which have none: rong's
//! ECMA-402 over the embedded locale data, with its default locale on the lxapp's language.
//! JavaScriptCore carries its own `Intl`.
use crate::lxapp::LxApp;
use rong::{JSContext, JSResult};
use std::sync::Arc;

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub(super) fn install(ctx: &JSContext, lxapp: &Arc<LxApp>) -> JSResult<()> {
    use rong::intl;
    thread_local! {
        static DATA: Result<intl::IntlData, String> =
            intl::IntlData::try_from_static_blob(lingxia_i18n::intl::INTL_DATA)
                .map_err(|e| e.to_string());
    }
    let data = DATA.with(Clone::clone).map_err(|error| {
        rong::RongJSError::from(rong::error::HostError::new(
            rong::error::E_INTERNAL,
            format!("the embedded locale data does not load: {error}"),
        ))
    })?;
    intl::configure(ctx, data, settings(lxapp));
    #[cfg(target_env = "ohos")]
    rong::jsvm::intl::init(ctx)?;
    #[cfg(not(target_env = "ohos"))]
    rong::quickjs::intl::init(ctx)?;
    // The lxapp language and the host region both feed the defaults.
    for event in [crate::DISPLAY_LANGUAGE_CHANGE_EVENT, crate::DEVICE_REGION_CHANGE_EVENT] {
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

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(super) fn install(_ctx: &JSContext, _lxapp: &Arc<LxApp>) -> JSResult<()> {
    Ok(())
}

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
fn settings(lxapp: &LxApp) -> rong::intl::IntlSettings {
    // Until the host reports its region, `Intl` keeps the system zone and the locale's clock.
    let (region, revision) = crate::device_region_snapshot();
    let reported = revision > 0;
    let hour_cycle = match region.hour_cycle.as_str() {
        "h12" if reported => Some(rong::intl::HourCycle::H12),
        "h23" if reported => Some(rong::intl::HourCycle::H23),
        _ => None,
    };
    rong::intl::IntlSettings {
        locale: Some(lxapp.content_language(&crate::display_language())),
        time_zone: reported.then_some(region.time_zone),
        hour_cycle,
    }
}
