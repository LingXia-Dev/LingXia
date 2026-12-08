use crate::i18n::{js_error, js_invalid_parameter_error};
use lingxia_platform::HapticKind;
use lingxia_platform::traits::prelude::*;
use lxapp::LxApp;
use rong::{JSContext, JSResult, function::Optional};

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace DeviceApi = crate::namespace::device(ctx)?;
        fn haptics(ts_params = "kind?: HapticKind", ts_return = "void") = haptics;
    }
}

/// A haptic pulse: a light `selection` tick, or a `short` or `long` vibration.
///
/// @default 'selection'
/// @supports device.haptics
/// @throws {E_NOT_SUPPORTED} The device has no vibrator.
fn haptics(ctx: JSContext, kind: Optional<String>) -> JSResult<()> {
    let kind = match kind.0.as_deref() {
        None | Some("selection") => HapticKind::Selection,
        Some("short") => HapticKind::Short,
        Some("long") => HapticKind::Long,
        Some(other) => {
            return Err(js_invalid_parameter_error(format!(
                "haptics takes 'selection', 'short' or 'long', not '{other}'"
            )));
        }
    };
    let lxapp = LxApp::from_ctx(&ctx)?;
    lxapp
        .platform
        .require_handheld("haptics")
        .and_then(|handheld| handheld.haptics(kind))
        .map_err(js_error)
}
