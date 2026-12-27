use crate::dialog_scope_kinds as kinds;
use crate::dismissal::{canceled, completed};
use crate::i18n::js_invalid_parameter_error;
use lingxia_platform::dialog_scope::presented;
use lingxia_service::media::{ScanCodeRequest, ScanType, UserChoice};
use lxapp::LxApp;
use rong::{FromJSObject, JSContext, JSObject, JSResult, function::Optional};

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
/// @throws {E_INVALID_STATE} Another system picker is open: `reason` `'pickerOpen'`.
/// @throws {E_ABORT} `signal` aborted.
/// @throws {E_TIMEOUT} `signal` came from `AbortSignal.timeout` and its time ran out.
/// @throws {E_IO} The scanner failed.
async fn scan(ctx: JSContext, options: Optional<JSScanOptions>) -> JSResult<JSObject> {
    let lxapp = LxApp::from_ctx(&ctx)?;
    let opts = options.as_ref().cloned().unwrap_or_default();
    let scan_types = parse_scan_types(opts.formats)?;
    let only_from_camera = opts.only_from_camera.unwrap_or(true);

    crate::ui::wait_for_prompt(&ctx, &lxapp, "pick.code", opts.signal.as_ref()).await?;
    let request = ScanCodeRequest {
        scan_types,
        only_from_camera,
    };

    let app = lxapp.clone();
    let work = async move {
        // The picker's own future holds the gate: after an abort it runs on until the person
        // closes the picker.
        let _picker = app.begin_modal_picker().map_err(crate::i18n::js_error)?;
        Ok(presented(
            &app.appid,
            kinds::PICK_CODE,
            serde_json::Value::default,
            kinds::settled,
            || lingxia_service::media::scan_code(&*app.platform, request),
        )
        .await)
    };
    let owner = crate::ui::owner_end(&lxapp);
    let scanned = crate::pick::abortable(
        &ctx,
        opts.signal.clone(),
        owner,
        work,
        || Ok(UserChoice::Dismissed),
        |_| {},
    )
    .await?;
    let code = match scanned {
        Ok(UserChoice::Chosen(code)) => code,
        Ok(UserChoice::Dismissed) => return canceled(&ctx),
        Err(err) => {
            return Err(crate::i18n::js_refused_error(lingxia_error::code::IO, err));
        }
    };
    let scan_result = code.value;
    let normalized_format = normalize_result_format(&code.format);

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
