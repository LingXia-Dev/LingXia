use crate::lxapp::LxApp;
use crate::lxapp::uri as lx_uri;
use crate::{plugin, startup};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RouteTarget {
    Normal { path: String },
    Plugin { plugin_id: String, path: String },
}

impl RouteTarget {
    pub(crate) fn internal_path(&self) -> String {
        match self {
            RouteTarget::Normal { path } => path.clone(),
            RouteTarget::Plugin { plugin_id, path } => {
                plugin::build_plugin_page_path(plugin_id, path)
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedRoute {
    pub(crate) original: String,
    pub(crate) query: Option<String>,
    pub(crate) target: RouteTarget,
}

impl ResolvedRoute {
    pub(crate) fn internal_path(&self) -> String {
        self.target.internal_path()
    }
}

pub(crate) fn resolve_route(
    lxapp: &LxApp,
    url: &str,
) -> Result<ResolvedRoute, lingxia_error::Error> {
    let original = url.to_string();
    let (path, query) = startup::split_path_query(url);

    // Public `lx://plugin/...` and `plugin/...` routes were removed: lxapps cannot
    // navigate directly to plugin pages (`lxplugin.md`).
    if path.starts_with("lx://plugin/") || path.starts_with("plugin/") {
        return Err(lingxia_error::Error::not_found(format!(
            "direct plugin page navigation is not supported: {path}"
        )));
    }

    if let Some((appid, page_path)) = lx_uri::parse_lxapp_url(&path) {
        if appid != lxapp.appid {
            return Err(lingxia_error::Error::not_found(path));
        }

        let actual_path = lxapp.find_page_path(&page_path).unwrap_or(page_path);
        return Ok(ResolvedRoute {
            original,
            query,
            target: RouteTarget::Normal { path: actual_path },
        });
    }

    // Internal runtime paths (`lxplugin/<lxPluginId>/<page_path>`) constructed by
    // `lx.plugin.open` and plugin-scoped `lx.nav`.
    if let Some((plugin_id, page_path)) =
        plugin::parse_plugin_url(&path).or_else(|| plugin::parse_plugin_page_path(&path))
    {
        if !lxapp.is_plugin_id_declared(&plugin_id) {
            return Err(lingxia_error::Error::not_found(format!(
                "Plugin not configured: {plugin_id}"
            )));
        }
        let resolved_path = lxapp
            .find_plugin_page_path(&plugin_id, &page_path)
            .unwrap_or(page_path);
        return Ok(ResolvedRoute {
            original,
            query,
            target: RouteTarget::Plugin {
                plugin_id,
                path: resolved_path,
            },
        });
    }

    let actual_path = lxapp.find_page_path(&path).unwrap_or(path);

    Ok(ResolvedRoute {
        original,
        query,
        target: RouteTarget::Normal { path: actual_path },
    })
}
