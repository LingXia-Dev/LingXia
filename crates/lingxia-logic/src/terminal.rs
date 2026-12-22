//! Trusted terminal-settings API.

use crate::authorization::{self, LogicRoute};
use lingxia_terminal::TerminalTheme;
use lingxia_terminal_config::runtime::{MutationError, ThemePreviewLease};
use lingxia_terminal_config::{ConfigError, SETTINGS_APP_ID, ThemeStore};
use lxapp::LxApp;
use rong::{
    FromJSObject, HostError, JSContext, JSContextService, JSFunc, JSObject, JSResult, JSValue,
    JsonToJSValue, Promise, RongJSError, function::Optional,
};
use serde::Serialize;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

type ChangeListeners = Rc<RefCell<Vec<Option<JSFunc>>>>;

#[derive(FromJSObject)]
#[ts_skip]
struct RevisionOptions {
    #[js_name = "baseRevision"]
    base_revision: u64,
}

#[derive(FromJSObject)]
#[ts_skip]
struct ResetOptions {
    #[js_name = "baseRevision"]
    base_revision: u64,
    scope: Option<String>,
}

#[derive(FromJSObject)]
#[ts_skip]
struct ImportOptions {
    text: String,
    name: Option<String>,
    overwrite: Option<bool>,
}

#[derive(FromJSObject, Default)]
#[ts_skip]
struct ImportFileOptions {
    overwrite: Option<bool>,
}

#[cfg(target_os = "windows")]
#[derive(FromJSObject)]
#[ts_skip]
struct InstallConptyOptions {
    path: String,
}

#[cfg(target_os = "windows")]
#[derive(FromJSObject)]
#[ts_skip]
struct SetConptyEnabledOptions {
    enabled: bool,
}

struct TerminalContextService {
    app_data_dir: PathBuf,
    active: Rc<Cell<bool>>,
    listeners: ChangeListeners,
    previews: Rc<RefCell<HashSet<ThemePreviewLease>>>,
    change_pump: RefCell<Option<Promise>>,
}

impl JSContextService for TerminalContextService {
    fn on_shutdown(&self) {
        self.active.set(false);
        self.listeners.borrow_mut().clear();
        self.change_pump.borrow_mut().take();
        let system_is_dark = lxapp::host_appearance_dark();
        for lease in self.previews.borrow_mut().drain() {
            lingxia_terminal_config::runtime::end_theme_preview_for_request(
                lingxia_terminal_config::runtime::create_theme_preview_request(lease),
                &self.app_data_dir,
                system_is_dark,
            );
            lingxia_terminal_config::runtime::retire_theme_preview_lease(lease);
        }
    }
}

pub(crate) fn eligible(app: &Arc<LxApp>) -> bool {
    cfg!(any(target_os = "macos", target_os = "windows"))
        && lingxia_host_config::terminal_enabled()
        // Presence is presentation only. Every call below independently uses
        // the central invocation authorization path.
        && app.app_session_class() == lxapp::AppSessionClass::ControlSurface
}

pub(crate) fn owns_context(ctx: &JSContext) -> JSResult<bool> {
    let invocation = authorization::invocation_from_context(ctx)?;
    let app = invocation.lxapp();
    // This chooses the focused settings runtime profile; it is not an
    // authorization decision. Every API call below separately requires the
    // native-assigned ControlSurface session.
    Ok(eligible(&app)
        && authorization::authorize(&invocation, LogicRoute::TerminalSettingsGet).is_ok()
        && app.appid == SETTINGS_APP_ID
        && app.is_host_bundled())
}

fn require_access(ctx: &JSContext, route: LogicRoute) -> JSResult<Arc<LxApp>> {
    let invocation = authorization::invocation_from_context(ctx)?;
    authorization::authorize(&invocation, route).map_err(|denied| {
        HostError::new(
            rong::error::E_PERMISSION_DENIED,
            format!(
                "{} requires the host-bundled Terminal Settings control surface",
                denied.route().name()
            ),
        )
    })?;
    if !cfg!(any(target_os = "macos", target_os = "windows"))
        || !lingxia_host_config::terminal_enabled()
    {
        return Err(HostError::new(
            rong::error::E_PERMISSION_DENIED,
            "lx.control.terminal requires native host terminal support",
        )
        .into());
    }
    Ok(invocation.lxapp())
}

fn terminal_namespace(ctx: &JSContext) -> JSResult<JSObject> {
    crate::namespace::child(ctx, &crate::namespace::control(ctx)?, "terminal")
}

fn child_namespace(parent: &JSObject, ctx: &JSContext, name: &str) -> JSResult<JSObject> {
    match parent.get::<_, JSObject>(name) {
        Ok(value) => Ok(value),
        Err(_) => {
            let value = JSObject::new(ctx);
            parent.set(name, value.clone())?;
            Ok(value)
        }
    }
}

fn context(ctx: &JSContext, route: LogicRoute) -> JSResult<(Arc<LxApp>, PathBuf, bool)> {
    let app = require_access(ctx, route)?;
    let data_dir = app.app_data_dir();
    let system_is_dark = lxapp::host_appearance_dark();
    Ok((app, data_dir, system_is_dark))
}

fn to_js<T: Serialize>(ctx: &JSContext, value: &T) -> JSResult<JSValue> {
    let json = serde_json::to_string(value).map_err(|error| {
        HostError::new(
            rong::error::E_INTERNAL,
            format!("failed to serialize terminal API result: {error}"),
        )
    })?;
    json.as_str().json_to_js_value(ctx)
}

fn object_json(object: &JSObject, label: &str) -> JSResult<serde_json::Value> {
    let json = object.to_json_string().map_err(|error| {
        HostError::new(
            rong::error::E_INVALID_ARG,
            format!("{label} must be a JSON object: {error}"),
        )
    })?;
    serde_json::from_str(&json).map_err(|error| {
        HostError::new(
            rong::error::E_INVALID_ARG,
            format!("{label} is not valid JSON: {error}"),
        )
        .into()
    })
}

fn config_error(error: ConfigError) -> RongJSError {
    let (code, message) = match error {
        ConfigError::Io(error) => (
            rong::error::E_IO,
            format!("terminal settings could not be stored: {error}"),
        ),
        ConfigError::Invalid { reason, .. } => (rong::error::E_INVALID_ARG, reason),
    };
    HostError::new(code, message).into()
}

fn mutation_outcome(
    ctx: &JSContext,
    result: Result<lingxia_terminal_config::runtime::MutationResult, MutationError>,
    data_dir: &Path,
    system_is_dark: bool,
) -> JSResult<JSValue> {
    let outcome = match result {
        Ok(_) => "saved",
        Err(MutationError::RevisionConflict { .. }) => "conflict",
        Err(MutationError::Config(error)) => return Err(config_error(error)),
    };
    to_js(
        ctx,
        &serde_json::json!({
            "outcome": outcome,
            "snapshot": snapshot_value(data_dir, system_is_dark),
        }),
    )
}

fn snapshot_value(data_dir: &Path, system_is_dark: bool) -> serde_json::Value {
    let state = lingxia_terminal_config::runtime::settings_snapshot(data_dir, system_is_dark);
    let selected = state.value.theme.selected(system_is_dark);
    let scheme_exists = ThemeStore::new(data_dir).get(selected).is_some();
    let mut warnings = Vec::new();
    if let Some(error) = state.warning {
        let message = match error {
            ConfigError::Invalid { reason, .. } => {
                format!("User terminal settings are invalid: {reason}")
            }
            ConfigError::Io(error) => format!("User terminal settings could not be read: {error}"),
        };
        warnings.push(serde_json::json!({
            "code": "invalidUserFile",
            "message": message,
        }));
    }
    if !scheme_exists {
        warnings.push(serde_json::json!({
            "code": "missingColorScheme",
            "message": format!("Color scheme '{selected}' is not installed"),
        }));
    }
    let resolved = lingxia_terminal_config::resolve_font(
        &state.value.font,
        &lingxia_terminal_config::runtime::installed_fonts(),
    );
    serde_json::json!({
        "revision": state.revision,
        "defaults": state.defaults,
        "overrides": state.overrides,
        "value": state.value,
        "effective": {
            // The terminal ships a light scheme and a dark one; which is in
            // use follows the product, so there is one answer, not two.
            "appearance": if system_is_dark { "dark" } else { "light" },
            "colorScheme": scheme_exists.then_some(selected),
            "font": resolved,
        },
        "warnings": warnings,
    })
}

fn snapshot_to_js(ctx: &JSContext, route: LogicRoute) -> JSResult<JSValue> {
    let (_, data_dir, system_is_dark) = context(ctx, route)?;
    to_js(ctx, &snapshot_value(&data_dir, system_is_dark))
}

async fn settings_get(ctx: JSContext) -> JSResult<JSValue> {
    snapshot_to_js(&ctx, LogicRoute::TerminalSettingsGet)
}

async fn settings_update(ctx: JSContext, patch: JSValue) -> JSResult<JSValue> {
    let (_, data_dir, system_is_dark) = context(&ctx, LogicRoute::TerminalSettingsUpdate)?;
    let options = patch
        .clone()
        .to_rust::<RevisionOptions>()
        .map_err(|error| error.at_argument(1))?;
    let patch = patch.into_object().ok_or_else(|| {
        RongJSError::from(HostError::new(
            rong::error::E_INVALID_ARG,
            "terminal settings patch must be an object",
        ))
    })?;
    let mut patch = object_json(&patch, "terminal settings patch")?;
    // The revision rides in the patch; the stored settings never see it.
    if let Some(fields) = patch.as_object_mut() {
        fields.remove("baseRevision");
    }
    let result = lingxia_terminal_config::runtime::apply_config_at_base_revision(
        &data_dir,
        &patch,
        options.base_revision,
        system_is_dark,
    );
    mutation_outcome(&ctx, result, &data_dir, system_is_dark)
}

async fn settings_reset(ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
    let (_, data_dir, system_is_dark) = context(&ctx, LogicRoute::TerminalSettingsReset)?;
    let options = options
        .to_rust::<ResetOptions>()
        .map_err(|error| error.at_argument(1))?;
    let result = lingxia_terminal_config::runtime::reset_config_at_base_revision(
        &data_dir,
        options.scope.as_deref(),
        options.base_revision,
        system_is_dark,
    );
    mutation_outcome(&ctx, result, &data_dir, system_is_dark)
}

async fn schemes_list(ctx: JSContext) -> JSResult<JSValue> {
    let (_, data_dir, _) = context(&ctx, LogicRoute::TerminalSchemesList)?;
    to_js(&ctx, &ThemeStore::new(&data_dir).list_with_schemes())
}

async fn schemes_import(ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
    let (_, data_dir, _) = context(&ctx, LogicRoute::TerminalSchemesImport)?;
    let options = options
        .to_rust::<ImportOptions>()
        .map_err(|error| error.at_argument(1))?;
    let details = import_scheme_text(
        &data_dir,
        &options.text,
        options.name.as_deref(),
        options.overwrite.unwrap_or(false),
    )?;
    to_js(&ctx, &details)
}

/// The scheme formats `parse_scheme` reads, for the picker's filter.
const SCHEME_FILE_EXTENSIONS: &[&str] = &["json", "conf", "txt", "xresources", "xdefaults"];
/// Far above any real scheme; keeps a mistaken pick from being read whole.
const SCHEME_FILE_MAX_BYTES: u64 = 1024 * 1024;

async fn schemes_import_file(
    ctx: JSContext,
    options: Optional<ImportFileOptions>,
) -> JSResult<JSObject> {
    let (app, data_dir, _) = context(&ctx, LogicRoute::TerminalSchemesImportFile)?;
    let overwrite = options.0.unwrap_or_default().overwrite.unwrap_or(false);
    let request = lingxia_service::file::PickFiles {
        multiple: false,
        filters: vec![lingxia_service::file::FileDialogFilter {
            name: None,
            extensions: SCHEME_FILE_EXTENSIONS
                .iter()
                .map(|ext| ext.to_string())
                .collect(),
        }],
        title: None,
        start_in: None,
        owner: app.dialog_owner(),
    };
    let picker = app.clone();
    let work = async move {
        // The picker's own future holds the gate: after an abort it runs on until the person
        // closes the picker.
        let _picker = picker.begin_modal_picker().map_err(crate::i18n::js_error)?;
        lingxia_platform::dialog_scope::presented(
            &picker.appid,
            crate::dialog_scope_kinds::PICK_FILE,
            serde_json::Value::default,
            |result| {
                crate::dialog_scope_kinds::choice(
                    result,
                    |files: &Vec<lingxia_platform::traits::file::PickedPath>| {
                        (
                            crate::dialog_scope_kinds::first_file_name(files),
                            String::new(),
                        )
                    },
                )
            },
            || lingxia_service::file::pick_files(&*picker.platform, request),
        )
        .await
        .map_err(|error| crate::i18n::js_error(error))
    };
    let picked = crate::pick::abortable(
        &ctx,
        None,
        crate::ui::owner_end(&app),
        work,
        || lingxia_service::file::PickedFiles::Dismissed,
        |_| {},
    )
    .await?;
    let Some(entry) = picked
        .chosen()
        .and_then(|entries| entries.into_iter().next())
    else {
        return crate::dismissal::canceled(&ctx);
    };
    let path = PathBuf::from(entry.path.trim());
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(ToOwned::to_owned);
    let text = read_scheme_file(&path)?;
    let details = import_scheme_text(&data_dir, &text, name.as_deref(), overwrite)?;
    let result = JSObject::new(&ctx);
    result.set("status", "ok")?;
    result.set("scheme", to_js(&ctx, &details)?)?;
    Ok(result)
}

fn read_scheme_file(path: &Path) -> JSResult<String> {
    let io_error = |error: std::io::Error| {
        HostError::new(
            rong::error::E_IO,
            format!("failed to read {}: {error}", path.display()),
        )
    };
    let size = std::fs::metadata(path).map_err(io_error)?.len();
    if size > SCHEME_FILE_MAX_BYTES {
        return Err(HostError::new(
            rong::error::E_INVALID_DATA,
            format!("{} is too large to be a color scheme", path.display()),
        )
        .into());
    }
    let bytes = std::fs::read(path).map_err(io_error)?;
    String::from_utf8(bytes).map_err(|_| {
        HostError::new(
            rong::error::E_INVALID_DATA,
            format!("{} is not a text file", path.display()),
        )
        .into()
    })
}

fn import_scheme_text(
    data_dir: &Path,
    text: &str,
    name: Option<&str>,
    overwrite: bool,
) -> JSResult<lingxia_terminal_config::ThemeDetails> {
    let invalid = |error: String| {
        HostError::new(
            rong::error::E_INVALID_DATA,
            format!("invalid terminal color scheme: {error}"),
        )
    };
    let scheme =
        lingxia_terminal_config::parse_scheme(text).map_err(|error| invalid(error.to_string()))?;
    scheme
        .to_colors()
        .map_err(|error| invalid(error.to_string()))?;
    let name = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToOwned::to_owned)
        .or_else(|| scheme.name.clone())
        .unwrap_or_else(|| "imported".to_string());
    lingxia_terminal_config::runtime::import_theme(
        data_dir,
        &name,
        &scheme,
        overwrite,
        lxapp::host_appearance_dark(),
    )
    .map_err(|error| {
        match error {
            lingxia_terminal_config::runtime::ThemeImportError::AlreadyExists(_) => {
                HostError::new(rong::error::E_ALREADY_EXISTS, error.to_string())
            }
            lingxia_terminal_config::runtime::ThemeImportError::Io(_) => HostError::new(
                rong::error::E_IO,
                format!("failed to import terminal color scheme: {error}"),
            ),
        }
        .into()
    })
}

async fn fonts_list(ctx: JSContext) -> JSResult<JSValue> {
    require_access(&ctx, LogicRoute::TerminalFontsList)?;
    to_js(&ctx, &lingxia_terminal_config::runtime::installed_fonts())
}

#[cfg(target_os = "windows")]
async fn conpty_status(ctx: JSContext) -> JSResult<JSValue> {
    let (_, data_dir, _) = context(&ctx, LogicRoute::TerminalConptyStatus)?;
    to_js(&ctx, &lingxia_terminal_config::windows::status(&data_dir))
}

#[cfg(target_os = "windows")]
async fn conpty_install(ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
    let (app, data_dir, _) = context(&ctx, LogicRoute::TerminalConptyInstall)?;
    let options = options
        .to_rust::<InstallConptyOptions>()
        .map_err(|error| error.at_argument(1))?;
    let logical_path = options.path.trim();
    if !logical_path.starts_with("lx://temp/") {
        return Err(HostError::new(
            rong::error::E_PERMISSION_DENIED,
            "ConPTY package must be an lxapp-owned temp file",
        )
        .into());
    }
    let package_path = app.resolve_accessible_path(logical_path).map_err(|_| {
        HostError::new(
            rong::error::E_PERMISSION_DENIED,
            "ConPTY package must be an lxapp-owned temp file",
        )
    })?;
    let temp_dir = std::fs::canonicalize(&app.temp_dir).unwrap_or_else(|_| app.temp_dir.clone());
    if !package_path.starts_with(temp_dir) || !package_path.is_file() {
        return Err(HostError::new(
            rong::error::E_PERMISSION_DENIED,
            "ConPTY package must be an lxapp-owned temp file",
        )
        .into());
    }
    let status = lingxia_terminal_config::windows::install(&data_dir, &package_path)
        .map_err(|error| HostError::new(rong::error::E_INVALID_DATA, error.to_string()))?;
    to_js(&ctx, &status)
}

#[cfg(target_os = "windows")]
async fn conpty_set_enabled(ctx: JSContext, options: JSValue) -> JSResult<JSValue> {
    let (_, data_dir, _) = context(&ctx, LogicRoute::TerminalConptySetEnabled)?;
    let options = options
        .to_rust::<SetConptyEnabledOptions>()
        .map_err(|error| error.at_argument(1))?;
    let status = lingxia_terminal_config::windows::set_enabled(&data_dir, options.enabled)
        .map_err(|error| HostError::new(rong::error::E_INVALID_STATE, error.to_string()))?;
    to_js(&ctx, &status)
}

fn preview_theme(input: JSValue, data_dir: &Path) -> JSResult<TerminalTheme> {
    let theme = if input.is_string() {
        let name = input.to_rust::<String>().map_err(|_| {
            HostError::new(
                rong::error::E_INVALID_ARG,
                "terminal preview name must be a string",
            )
        })?;
        ThemeStore::new(data_dir).get(name.trim()).ok_or_else(|| {
            HostError::new(
                rong::error::E_NOT_FOUND,
                format!("no terminal color scheme named '{}'", name.trim()),
            )
        })?
    } else {
        let object = input.into_object().ok_or_else(|| {
            HostError::new(
                rong::error::E_INVALID_ARG,
                "terminal preview expects a color-scheme name or object",
            )
        })?;
        let json = object.to_json_string()?;
        serde_json::from_str::<TerminalTheme>(&json).map_err(|error| {
            HostError::new(
                rong::error::E_INVALID_DATA,
                format!("invalid terminal preview scheme: {error}"),
            )
        })?
    };
    theme.to_colors().map_err(|error| {
        RongJSError::from(HostError::new(
            rong::error::E_INVALID_DATA,
            format!("invalid terminal preview scheme: {error}"),
        ))
    })?;
    Ok(theme)
}

fn promise_from_result(ctx: &JSContext, result: JSResult<()>) -> JSResult<Promise> {
    Promise::from_future(ctx, None, async move { result })
}

fn create_preview(ctx: JSContext) -> JSResult<JSObject> {
    let (_, data_dir, _) = context(&ctx, LogicRoute::TerminalPreviewCreate)?;
    let lease = lingxia_terminal_config::runtime::create_theme_preview_lease();
    let service = ctx
        .get_service::<TerminalContextService>()
        .expect("terminal context service is installed with lx.control.terminal");
    service.previews.borrow_mut().insert(lease);
    let leases = service.previews.clone();
    let closed = Rc::new(Cell::new(false));
    let handle = JSObject::new(&ctx);

    let show_data_dir = data_dir.clone();
    let show_closed = closed.clone();
    handle.set(
        "show",
        JSFunc::new(
            &ctx,
            move |ctx: JSContext, input: JSValue| -> JSResult<Promise> {
                let result = (|| {
                    require_access(&ctx, LogicRoute::TerminalPreviewShow)?;
                    if show_closed.get() {
                        return Err(HostError::new(
                            rong::error::E_INVALID_STATE,
                            "terminal preview controller is closed",
                        )
                        .into());
                    }
                    let theme = preview_theme(input, &show_data_dir)?;
                    lingxia_terminal_config::runtime::preview_theme_for_request(
                        lingxia_terminal_config::runtime::create_theme_preview_request(lease),
                        &theme,
                    )
                    .map_err(|error| {
                        HostError::new(
                            rong::error::E_INVALID_DATA,
                            format!("terminal preview failed: {error}"),
                        )
                        .into()
                    })
                })();
                promise_from_result(&ctx, result)
            },
        )?
        .name("show")?,
    )?;

    let clear_data_dir = data_dir.clone();
    let clear_closed = closed.clone();
    handle.set(
        "clear",
        JSFunc::new(&ctx, move |ctx: JSContext| -> JSResult<Promise> {
            let result = (|| {
                require_access(&ctx, LogicRoute::TerminalPreviewClear)?;
                if clear_closed.get() {
                    return Ok(());
                }
                lingxia_terminal_config::runtime::end_theme_preview_for_request(
                    lingxia_terminal_config::runtime::create_theme_preview_request(lease),
                    &clear_data_dir,
                    lxapp::host_appearance_dark(),
                );
                Ok(())
            })();
            promise_from_result(&ctx, result)
        })?
        .name("clear")?,
    )?;

    let close_data_dir = data_dir;
    handle.set(
        "close",
        JSFunc::new(&ctx, move |ctx: JSContext| -> JSResult<Promise> {
            let result = (|| {
                require_access(&ctx, LogicRoute::TerminalPreviewClose)?;
                if closed.replace(true) {
                    return Ok(());
                }
                lingxia_terminal_config::runtime::end_theme_preview_for_request(
                    lingxia_terminal_config::runtime::create_theme_preview_request(lease),
                    &close_data_dir,
                    lxapp::host_appearance_dark(),
                );
                lingxia_terminal_config::runtime::retire_theme_preview_lease(lease);
                leases.borrow_mut().remove(&lease);
                Ok(())
            })();
            promise_from_result(&ctx, result)
        })?
        .name("close")?,
    )?;
    Ok(handle)
}

fn install_on_change(
    ctx: &JSContext,
    settings: &JSObject,
    listeners: &ChangeListeners,
) -> JSResult<()> {
    let listeners = listeners.clone();
    let on_change = JSFunc::new(
        ctx,
        move |ctx: JSContext, listener: JSValue, options: Optional<JSValue>| -> JSResult<JSFunc> {
            lxapp::lx::subscribe(&ctx, options.0, || {
                require_access(&ctx, LogicRoute::TerminalSettingsOnChange)?;
                let listener = listener
                    .to_rust::<JSFunc>()
                    .map_err(|error| error.at_argument(1))?;
                let listener = crate::callback::reported(
                    &ctx,
                    "lx.control.terminal.settings.onChange",
                    listener,
                )?;
                let slot = {
                    let mut slots = listeners.borrow_mut();
                    slots.push(Some(listener));
                    slots.len() - 1
                };
                let listeners = listeners.clone();
                JSFunc::new(&ctx, move || -> JSResult<()> {
                    if let Some(entry) = listeners.borrow_mut().get_mut(slot) {
                        *entry = None;
                    }
                    Ok(())
                })
            })
        },
    )?
    .name("onChange")?;
    settings.set("onChange", on_change)?;
    Ok(())
}

fn install_change_pump(ctx: &JSContext) -> JSResult<()> {
    let service = ctx
        .get_service::<TerminalContextService>()
        .expect("terminal context service is installed with lx.control.terminal");
    let active = service.active.clone();
    let listeners = service.listeners.clone();
    let ctx_for_pump = ctx.clone();
    let pump = Promise::from_future(&ctx.clone(), None, async move {
        let mut seen_revision = lingxia_terminal_config::runtime::generation();
        let mut seen_fonts = lingxia_terminal_config::runtime::font_generation();
        let mut seen_dark = lxapp::host_appearance_dark();
        while active.get() {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !active.get() || listeners.borrow().iter().all(Option::is_none) {
                continue;
            }
            let revision = lingxia_terminal_config::runtime::generation();
            let fonts = lingxia_terminal_config::runtime::font_generation();
            let system_is_dark = lxapp::host_appearance_dark();
            if (revision, fonts, system_is_dark) == (seen_revision, seen_fonts, seen_dark) {
                continue;
            }
            seen_revision = revision;
            seen_fonts = fonts;
            seen_dark = system_is_dark;
            let value = snapshot_to_js(&ctx_for_pump, LogicRoute::TerminalSettingsOnChange)?;
            let callbacks: Vec<JSFunc> = listeners.borrow().iter().flatten().cloned().collect();
            for callback in callbacks {
                let _ = callback.call::<_, JSValue>(None, (value.clone(),));
            }
        }
        Ok::<(), RongJSError>(())
    })?;
    service.change_pump.borrow_mut().replace(pump);
    Ok(())
}

/// The whole `lx.control.terminal`, for the Terminal Settings lxapp's own runtime only.
pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    let invocation = authorization::invocation_from_context(ctx)?;
    let app = invocation.lxapp();

    let active = Rc::new(Cell::new(true));
    let listeners = Rc::new(RefCell::new(Vec::new()));
    let previews = Rc::new(RefCell::new(HashSet::new()));
    ctx.set_service(TerminalContextService {
        app_data_dir: app.app_data_dir(),
        active,
        listeners: listeners.clone(),
        previews,
        change_pump: RefCell::new(None),
    });

    let terminal = terminal_namespace(ctx)?;
    terminal.set(
        "open",
        JSFunc::new(ctx, crate::surface::open_terminal)?.name("open")?,
    )?;
    let settings = child_namespace(&terminal, ctx, "settings")?;
    let schemes = child_namespace(&terminal, ctx, "colorSchemes")?;
    let fonts = child_namespace(&terminal, ctx, "fonts")?;

    settings.set("get", JSFunc::new(ctx, settings_get)?.name("get")?)?;
    settings.set("update", JSFunc::new(ctx, settings_update)?.name("update")?)?;
    settings.set("reset", JSFunc::new(ctx, settings_reset)?.name("reset")?)?;
    install_on_change(ctx, &settings, &listeners)?;

    schemes.set("list", JSFunc::new(ctx, schemes_list)?.name("list")?)?;
    schemes.set("import", JSFunc::new(ctx, schemes_import)?.name("import")?)?;
    schemes.set(
        "importFile",
        JSFunc::new(ctx, schemes_import_file)?.name("importFile")?,
    )?;
    schemes.set(
        "createPreview",
        JSFunc::new(ctx, create_preview)?.name("createPreview")?,
    )?;

    fonts.set("list", JSFunc::new(ctx, fonts_list)?.name("list")?)?;
    #[cfg(not(target_os = "windows"))]
    crate::capability::unsupported_namespace(
        ctx,
        &terminal,
        "lx.control.terminal.conpty",
        "control.terminal.conpty",
    )?;
    #[cfg(target_os = "windows")]
    {
        let conpty = child_namespace(&terminal, ctx, "conpty")?;
        conpty.set("status", JSFunc::new(ctx, conpty_status)?.name("status")?)?;
        conpty.set(
            "install",
            JSFunc::new(ctx, conpty_install)?.name("install")?,
        )?;
        conpty.set(
            "setEnabled",
            JSFunc::new(ctx, conpty_set_enabled)?.name("setEnabled")?,
        )?;
    }
    install_change_pump(ctx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_terminal_api_is_in_the_central_control_inventory() {
        for route in LogicRoute::ALL
            .iter()
            .filter(|route| route.name().starts_with("lx.control.terminal."))
        {
            let expected = if route.name() == "lx.control.terminal.open" {
                lxapp::host::RouteAudience::ControlAppOnly
            } else {
                lxapp::host::RouteAudience::ControlSurfaceApp("app.lingxia.terminal-settings")
            };
            assert_eq!(
                authorization::logic_route_inventory()[route.name()]
                    .policy()
                    .audience(),
                expected
            );
        }
    }
}
