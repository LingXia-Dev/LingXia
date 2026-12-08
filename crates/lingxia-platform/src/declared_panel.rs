//! Which `lingxia.yaml` panel a managed-surface request names, on hosts whose native
//! side shows a declared panel's lxapp in the side panel and has no native panels.

use crate::traits::ui::{ManagedSurfaceProvider, SurfaceRole};
use lingxia_error::Error;

/// The lxapp declared panel `surface_id` shows.
pub(crate) fn lxapp_of(
    surface_id: &str,
    provider: &ManagedSurfaceProvider,
    role: Option<SurfaceRole>,
) -> Result<String, Error> {
    if let ManagedSurfaceProvider::Native { capability, .. } = provider {
        return Err(Error::not_supported(format!(
            "native panel '{capability}' on this platform"
        )));
    }
    if role.is_some_and(|role| role != SurfaceRole::Aside) {
        return Err(Error::not_supported(
            "a declared panel shows only as an aside on this platform".to_string(),
        ));
    }
    let item = lingxia_host_config::app_config()
        .and_then(|config| config.panels.as_ref())
        .and_then(|panels| panels.items.iter().find(|item| item.id == surface_id))
        .ok_or_else(|| Error::not_found(format!("unknown managed surface: {surface_id}")))?;
    if !item.content.kind.is_lxapp() {
        return Err(Error::not_supported(format!(
            "panel '{surface_id}' has native content, which this platform cannot show"
        )));
    }
    if item.content.app_id.is_empty() {
        return Err(Error::invalid_arg(format!(
            "panel '{surface_id}' names no lxapp"
        )));
    }
    Ok(item.content.app_id.clone())
}
