//! Delivers native extension calls to the ArkTS `NativeExtensions` registry.

use crate::extension_channel::{PlatformCall, PlatformFailure};
use lingxia_webview::platform::harmony::tsfn::call_arkts;

pub(crate) fn deliver_extension_call(call: PlatformCall) -> Result<(), PlatformFailure> {
    let call_id = call.call_id.to_string();
    call_arkts(
        "nativeExtensionCall",
        &[&call.extension, &call.method, &call.payload, &call_id],
    )
    .map_err(|err| {
        PlatformFailure::new(
            "E_INTERNAL",
            format!("deliver {}.{}: {err}", call.extension, call.method),
        )
    })
}
