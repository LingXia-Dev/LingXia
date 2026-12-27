//! A `lingxia.yaml` panel of lxapp content, for a host whose native side hosts the
//! panel but cannot open an lxapp itself.

use lingxia_platform::traits::app_runtime::LxAppOpenMode;

/// Put declared panel `surface_id` in the window graph, then open its lxapp as that
/// panel. The graph node exists when this returns, so the runtime can show it at once.
pub(crate) fn open(surface_id: &str, edge: &str) -> bool {
    let Some(content) = lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref())
        .and_then(|panels| panels.items.iter().find(|item| item.id == surface_id))
        .map(|item| item.content.clone())
        .filter(|content| content.kind.is_lxapp() && !content.app_id.is_empty())
    else {
        return false;
    };
    let Some(graph) = lingxia_host_config::home_app_id()
        .and_then(lxapp::try_get)
        .or_else(|| lxapp::try_get(&lxapp::get_current_lxapp().0))
    else {
        return false;
    };
    graph.register_host_lxapp_aside(surface_id, &content.app_id, edge);
    let surface_id = surface_id.to_string();
    std::mem::drop(crate::task::spawn(async move {
        let appid = content.app_id.clone();
        let channel = lxapp::resolve_open_channel(&appid, None);
        let opened = async {
            lxapp::prepare_lxapp_open(&appid, channel).await?;
            let path = initial_path(&content);
            lxapp::open_lxapp(
                &appid,
                lxapp::LxAppStartupOptions::new(&path)
                    .start_only()
                    .set_release_type(channel)
                    .set_open_mode(LxAppOpenMode::Panel)
                    .set_panel_id(surface_id.clone()),
            )?;
            Ok::<(), lingxia_error::Error>(())
        }
        .await;
        match opened {
            Ok(()) => lxapp::schedule_lxapp_update_check(&appid, channel),
            Err(err) => log::error!("declared panel {surface_id} could not open {appid}: {err}"),
        }
    }));
    true
}

/// The declared page and query, resolved against the live lxapp; its own path otherwise.
fn initial_path(content: &lingxia_host_config::PanelContent) -> String {
    let fallback = content.path.clone().unwrap_or_default();
    if content.page.is_none() && content.query.is_none() {
        return fallback;
    }
    let Some(app) = lxapp::try_get(&content.app_id) else {
        return fallback;
    };
    lxapp::LxAppStartupOptions::for_page(content.page.as_deref(), content.query.as_ref())
        .map_err(lingxia_error::Error::invalid_arg)
        .and_then(|options| options.resolved_url(&app))
        .unwrap_or_else(|err| {
            log::warn!("declared panel page for {}: {err}", content.app_id);
            fallback
        })
}

/// End the lxapp a declared panel showed.
pub(crate) fn close(appid: &str) -> bool {
    lxapp::close_lxapp(appid)
        .inspect_err(|err| log::warn!("declared panel lxapp {appid} did not close: {err}"))
        .is_ok()
}
