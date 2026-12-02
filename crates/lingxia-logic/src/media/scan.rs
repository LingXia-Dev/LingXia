use crate::dismissal::{USER_DISMISSED, canceled, completed};
use crate::i18n::{js_error, js_internal_error, js_invalid_parameter_error};
use lingxia_error::Error;
use lingxia_service::media::{ScanCodeRequest, ScanType};
use lxapp::LxApp;
use rong::{FromJSObject, JSContext, JSObject, JSResult, function::Optional};
use serde_json::Value;

#[derive(FromJSObject, Clone, Default)]
#[ts_skip]
struct JSScanOptions {
    #[js_name = "onlyFromCamera"]
    only_from_camera: Option<bool>,
    formats: Option<Vec<String>>,
    signal: Option<JSObject>,
}

pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    register_api(ctx)
}

rong::js_api! {
    fn register_api(ctx) {
        namespace PickApi = crate::pick::pick_namespace(ctx)?;
        fn code(
            ts_params = "options?: PickCodeOptions",
            ts_return = "Promise<PickCodeResult>"
        ) = scan;
    }
}

/// Scans a barcode or QR code with the camera.
///
/// Resolves `{ status: 'canceled' }` only when the user dismisses the scanner. A
/// completed scan resolves `{ status: 'ok', value, format }`; nothing is opened,
/// so pass an app link to `lx.nav.go` yourself. Rejects when scanning fails or the host returns an invalid payload.
///
/// @throws {E_INVALID_ARG} An unknown entry in `formats`.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_INTERNAL} The scanner failed or returned an invalid payload.
async fn scan(ctx: JSContext, options: Optional<JSScanOptions>) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let opts = options.as_ref().cloned().unwrap_or_default();
    let scan_types = parse_scan_types(opts.formats)?;
    let only_from_camera = opts.only_from_camera.unwrap_or(true);

    let request = ScanCodeRequest {
        scan_types,
        only_from_camera,
    };

    let app = lxapp.clone();
    let work = async move { Ok(lingxia_service::media::scan_code(&*app.runtime, request).await) };
    let owner = crate::ui::owner_end(&lxapp);
    let scanned = crate::pick::abortable(
        &ctx,
        opts.signal.clone(),
        owner,
        work,
        || Err(Error::business(USER_DISMISSED, "scan canceled")),
        |_| {},
    )
    .await?;
    let data = match scanned {
        Ok(data) => data,
        // Business code 2000 is the platform's "user dismissed the scanner";
        // every other platform error stays a rejection.
        Err(error) if lingxia_platform::error::is_user_dismissed(&error) => return canceled(&ctx),
        Err(err) => return Err(js_error(err)),
    };

    let payload: Value = serde_json::from_str(&data)
        .map_err(|e| js_internal_error(format!("pick.code invalid payload: {}", e)))?;

    let scan_result = payload
        .get("scanResult")
        .and_then(Value::as_str)
        .ok_or_else(|| js_internal_error("pick.code payload missing string `scanResult`"))?
        .to_string();

    let scan_type = payload
        .get("scanType")
        .and_then(Value::as_str)
        .ok_or_else(|| js_internal_error("pick.code payload missing string `scanType`"))?;
    let normalized_format = normalize_result_format(scan_type);

    let result = completed(&ctx)?;
    result.set("value", scan_result)?;
    result.set("format", normalized_format)?;
    Ok(result)
}

fn parse_scan_types(value: Option<Vec<String>>) -> JSResult<Vec<ScanType>> {
    let mut out: Vec<ScanType> = Vec::new();
    if let Some(list) = value {
        for token in list {
            let t = ScanType::from_name(token.as_str())
                .ok_or_else(|| js_invalid_parameter_error("invalid code format"))?;
            if !out.contains(&t) {
                out.push(t);
            }
        }
    }
    Ok(out)
}

fn normalize_result_format(raw: &str) -> &'static str {
    if let Some(known) = ScanType::from_name(raw) {
        return known.as_str();
    }
    match raw {
        "datamatrix" => "data_matrix",
        "code_39_mod_43" => "code_39",
        "INTERLEAVED_2_OF_5" => "itf",
        _ => "unknown",
    }
}
