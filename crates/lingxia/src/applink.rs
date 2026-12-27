use lingxia_service::applink::AppLinkTarget;
use lxapp::LxAppStartupOptions;

pub(crate) fn install_handler() {
    lingxia_service::applink::register_handler(open_target);
}

/// Deliver `url` as if the OS posted an App Link.
///
/// Same codes as the platform FFI: `1` delivered, `0` not https or host not
/// configured, `-1` malformed `/lxapp/*` or no handler. Delivery is not
/// navigation complete — `open_lxapp` is spawned after this returns.
#[cfg(feature = "devtool")]
pub fn inject(url: &str) -> i32 {
    lingxia_service::applink::deliver(url)
}

fn open_target(target: AppLinkTarget) -> i32 {
    let Some(appid) = resolve_target_appid(&target) else {
        log::warn!("AppLink missing appId and the host has no homeAppId");
        return -1;
    };
    let release_type = lxapp::resolve_open_channel(&appid, target.release_type);
    log::info!(
        "AppLink accepted: appid={}, path={}, releaseType={}",
        appid,
        target.path,
        release_type
    );

    let options = LxAppStartupOptions::new(&target.path)
        .set_query(target.query)
        .set_release_type(release_type)
        .set_link_url(target.url);

    std::mem::drop(crate::task::spawn(crate::navigation::open_or_say(
        appid, options,
    )));
    1
}

fn resolve_target_appid(target: &AppLinkTarget) -> Option<String> {
    let appid = target.appid.trim();
    if !appid.is_empty() {
        return Some(appid.to_string());
    }
    lingxia_host_config::home_app_id().map(str::to_string)
}
