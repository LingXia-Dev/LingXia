//! WebView2 controller and settings setup.

use super::*;

pub(crate) fn create_controller(
    env: &ICoreWebView2Environment,
    hwnd: HWND,
) -> StdResult<ICoreWebView2Controller> {
    let env = env.clone();
    let (tx, rx) = mpsc::channel();

    CreateCoreWebView2ControllerCompletedHandler::wait_for_async_operation(
        Box::new(move |handler| unsafe {
            env.CreateCoreWebView2Controller(hwnd, &handler)
                .map_err(webview2_com::Error::WindowsError)
        }),
        Box::new(move |result, controller| {
            result?;
            tx.send(controller.ok_or_else(|| windows::core::Error::from(E_POINTER)))
                .map_err(|_| windows::core::Error::from(E_POINTER))?;
            Ok(())
        }),
    )
    .map_err(map_webview2_error)?;

    rx.recv()
        .map_err(|_| WebViewError::WebView("Controller callback channel failed".to_string()))?
        .map_err(|err| WebViewError::WebView(format!("Controller creation failed: {err}")))
}

pub(crate) fn configure_controller(controller: &ICoreWebView2Controller) -> StdResult<()> {
    use windows::core::Interface as _;
    unsafe {
        // Keep the controller transparent until the document paints so the
        // native host canvas remains visible during cold start and reload.
        // Best-effort: older WebView2 runtimes lack Controller2.
        if let Ok(controller2) = controller.cast::<ICoreWebView2Controller2>() {
            let _ = controller2.SetDefaultBackgroundColor(COREWEBVIEW2_COLOR {
                A: 0,
                R: 0,
                G: 0,
                B: 0,
            });
        }
        // LingXia host windows author their content rectangles in physical
        // pixels, so the controller takes raw-pixel bounds. The rasterization
        // scale (physical px per CSS px) is owned by the host, which sets the
        // monitor scale for shell windows and the fit factor for a simulated
        // device frame; 1.0 here is only the value until the first bounds sync.
        if let Ok(controller3) = controller.cast::<ICoreWebView2Controller3>() {
            let _ = controller3.SetShouldDetectMonitorScaleChanges(false);
            let _ = controller3.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS);
            let _ = controller3.SetRasterizationScale(1.0);
        }
        controller
            .SetBounds(RECT {
                left: 0,
                top: 0,
                right: 1024,
                bottom: 768,
            })
            .map_err(|err| WebViewError::WebView(format!("SetBounds failed: {err}")))?;
        controller
            .SetIsVisible(false)
            .map_err(|err| WebViewError::WebView(format!("SetIsVisible failed: {err}")))?;
    }
    Ok(())
}

/// Refuses camera, microphone, location and the rest without WebView2 asking the person.
pub(crate) fn deny_permissions(webview: &ICoreWebView2) -> StdResult<()> {
    let mut token = 0;
    unsafe {
        webview
            .add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(|_sender, args| {
                    if let Some(args) = args {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_PermissionRequested failed: {err}")))
    }
}

/// Camera and microphone: refused, or asked of the person once the document's owner allows them.
pub(crate) fn judge_capture(
    webview: &ICoreWebView2,
    webtag: WebTag,
    native_view_id: NativeWebViewId,
    denies: bool,
) -> StdResult<()> {
    let mut token = 0;
    unsafe {
        webview
            .add_PermissionRequested(
                &PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    args.PermissionKind(&mut kind)?;
                    let microphone = kind == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE;
                    if !microphone && kind != COREWEBVIEW2_PERMISSION_KIND_CAMERA {
                        return Ok(());
                    }
                    let mut uri = PWSTR::null();
                    args.Uri(&mut uri)?;
                    let uri = CoTaskMemPWSTR::from(uri).to_string();
                    let allowed = !denies
                        && find_webview_by_native_view_id(&webtag, native_view_id).is_some_and(
                            |webview| webview.check_permission_origin(&uri, None, microphone),
                        );
                    if !allowed {
                        args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?;
                    }
                    Ok(())
                })),
                &mut token,
            )
            .map_err(|err| WebViewError::WebView(format!("add_PermissionRequested failed: {err}")))
    }
}

pub(crate) fn configure_settings(
    webview: &ICoreWebView2,
    effective_options: &EffectiveWebViewCreateOptions,
) -> StdResult<()> {
    unsafe {
        let settings = webview
            .Settings()
            .map_err(|err| WebViewError::WebView(format!("Settings failed: {err}")))?;
        settings
            .SetIsScriptEnabled(true)
            .map_err(|err| WebViewError::WebView(format!("SetIsScriptEnabled failed: {err}")))?;
        settings
            .SetAreDefaultScriptDialogsEnabled(effective_options.rules().js_dialogs)
            .map_err(|err| {
                WebViewError::WebView(format!("SetAreDefaultScriptDialogsEnabled failed: {err}"))
            })?;
        // Keep the default context menu available for every profile. lxapp pages
        // (non-relaxed) get it trimmed to the editing items by
        // `configure_context_menu`; browser tabs (relaxed) keep the full menu.
        // (Previously lxapp pages had no menu at all, so users could not even copy.)
        settings
            .SetAreDefaultContextMenusEnabled(true)
            .map_err(|err| {
                WebViewError::WebView(format!("SetAreDefaultContextMenusEnabled failed: {err}"))
            })?;
        // Off, `chrome.webview.postMessage` does not exist in the page.
        let rules = effective_options.rules();
        let web_messages = rules.bridge_transport || rules.embed_mailbox;
        settings
            .SetIsWebMessageEnabled(web_messages)
            .map_err(|err| {
                WebViewError::WebView(format!("SetIsWebMessageEnabled failed: {err}"))
            })?;
        settings
            .SetIsStatusBarEnabled(false)
            .map_err(|err| WebViewError::WebView(format!("SetIsStatusBarEnabled failed: {err}")))?;
        settings
            .SetAreDevToolsEnabled(webview_devtools_enabled())
            .map_err(|err| WebViewError::WebView(format!("SetAreDevToolsEnabled failed: {err}")))?;
    }
    Ok(())
}

/// Standard editing commands kept on the trimmed lxapp context menu, matched by
/// WebView2's locale-independent `ICoreWebView2ContextMenuItem::Name`. Everything
/// else (back/forward/reload, save, print, share, inspect element, …) is removed.
const EDITING_ITEM_NAMES: &[&str] = &[
    "cut",
    "copy",
    "paste",
    "pasteAsPlainText",
    "selectAll",
    "undo",
    "redo",
];

/// Supplies the lxapp page "Refresh" right-click entry. Registered by the host
/// SDK, which knows pull-down-refresh state, i18n, and how to fire a refresh;
/// lingxia-webview sits below that layer, so the context-menu handler calls back
/// through this hook. Both take the tag of the WebView that was right-clicked:
/// `label` returns `Some(localized title)` for a page that opted into
/// pull-down refresh (else `None`); `trigger` starts a refresh.
type RefreshMenuLabelFn = Arc<dyn Fn(&WebTag) -> Option<String> + Send + Sync>;
type RefreshMenuTriggerFn = Arc<dyn Fn(&WebTag) + Send + Sync>;
static REFRESH_MENU_PROVIDER: Mutex<Option<(RefreshMenuLabelFn, RefreshMenuTriggerFn)>> =
    Mutex::new(None);

/// Register the pull-down-refresh context-menu provider (host SDK -> webview).
pub fn set_windows_context_menu_refresh_provider(
    label: RefreshMenuLabelFn,
    trigger: RefreshMenuTriggerFn,
) {
    if let Ok(mut slot) = REFRESH_MENU_PROVIDER.lock() {
        *slot = Some((label, trigger));
    }
}

fn refresh_menu_label(webtag: &WebTag) -> Option<String> {
    let provider = REFRESH_MENU_PROVIDER
        .lock()
        .ok()
        .and_then(|slot| slot.clone())?;
    (provider.0)(webtag)
}

fn trigger_refresh_menu(webtag: &WebTag) {
    let provider = REFRESH_MENU_PROVIDER
        .lock()
        .ok()
        .and_then(|slot| slot.clone());
    if let Some((_, trigger)) = provider {
        trigger(webtag);
    }
}

/// Trim the WebView2 context menu for lxapp pages.
///
/// lxapp pages are not a browser, so WebView2's default right-click menu is
/// inappropriate — the macOS SDK strips it down to Copy plus the standard editing
/// commands. We do the same here by handling `ContextMenuRequested` and removing
/// every non-editing item from the menu before it is shown. On a page that opted
/// into pull-down refresh we then prepend an app-level "Refresh" entry (matching
/// the macOS lxapp menu). With no item left no menu opens. Web flows use the same
/// menu. Persistent browser tabs keep the full one.
pub(crate) fn configure_context_menu(
    webview: &ICoreWebView2,
    env: &ICoreWebView2Environment,
    webtag: &WebTag,
    effective_options: &EffectiveWebViewCreateOptions,
) -> StdResult<()> {
    if effective_options.rules().full_context_menu {
        return Ok(());
    }

    // The ContextMenuRequested event needs ICoreWebView2_11. On older runtimes
    // lxapp pages simply keep the default menu rather than failing creation.
    let webview11 = match webview.cast::<ICoreWebView2_11>() {
        Ok(webview11) => webview11,
        Err(err) => {
            log::warn!("ContextMenuRequested unavailable; lxapp keeps default menu: {err}");
            return Ok(());
        }
    };

    let env = env.clone();
    let webtag = webtag.clone();
    let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let shown = unsafe {
            args.MenuItems().and_then(|items| {
                trim_to_editing_items(&items)?;
                insert_refresh_item(&env, &items, &webtag)?;
                let mut count = 0u32;
                items.Count(&mut count)?;
                Ok(count > 0)
            })
        };
        let shown = shown.unwrap_or_else(|err| {
            log::warn!("no context menu, it could not be trimmed: {err}");
            false
        });
        if !shown {
            // Handled, so the engine opens none of its own.
            unsafe { args.SetHandled(true)? };
        }
        Ok(())
    }));

    let mut token = 0;
    unsafe {
        webview11
            .add_ContextMenuRequested(&handler, &mut token)
            .map_err(|err| {
                WebViewError::WebView(format!("add_ContextMenuRequested failed: {err}"))
            })?;
    }
    Ok(())
}

/// On a pull-down-refresh page, prepend an app-level "Refresh" item (plus a
/// separator) that fires `onRefresh`, mirroring the macOS lxapp menu.
/// We deliberately do NOT keep WebView2's native Reload: a real reload re-fetches
/// the lxapp bundle and drops runtime state.
fn insert_refresh_item(
    env: &ICoreWebView2Environment,
    items: &ICoreWebView2ContextMenuItemCollection,
    webtag: &WebTag,
) -> WinResult<()> {
    let Some(label) = refresh_menu_label(webtag) else {
        return Ok(());
    };
    // CreateContextMenuItem needs ICoreWebView2Environment9; skip on older runtimes.
    let Ok(env9) = env.cast::<ICoreWebView2Environment9>() else {
        return Ok(());
    };
    let no_icon: Option<&IStream> = None;
    let label_w: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let item = env9.CreateContextMenuItem(
            PCWSTR(label_w.as_ptr()),
            no_icon,
            COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
        )?;
        let webtag = webtag.clone();
        let selected = CustomItemSelectedEventHandler::create(Box::new(move |_item, _args| {
            trigger_refresh_menu(&webtag);
            Ok(())
        }));
        let mut token = 0i64;
        item.add_CustomItemSelected(&selected, &mut token)?;
        items.InsertValueAtIndex(0, &item)?;

        // Separate Refresh from the editing items only when some remain.
        let mut count = 0u32;
        items.Count(&mut count)?;
        if count > 1 {
            let separator = env9.CreateContextMenuItem(
                PCWSTR::null(),
                no_icon,
                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
            )?;
            items.InsertValueAtIndex(1, &separator)?;
        }
    }
    Ok(())
}

/// The indices of `items` that stay on an lxapp's menu: the editing commands, and a separator
/// only between two of them. An item is its WebView2 name, a separator `None`.
fn editing_items(items: &[Option<String>]) -> Vec<usize> {
    let mut kept = Vec::new();
    let mut separator = None;
    for (index, name) in items.iter().enumerate() {
        match name {
            None => separator = Some(index),
            Some(name) if EDITING_ITEM_NAMES.contains(&name.as_str()) => {
                kept.extend(separator.take().filter(|_| !kept.is_empty()));
                kept.push(index);
            }
            Some(_) => {}
        }
    }
    kept
}

fn trim_to_editing_items(items: &ICoreWebView2ContextMenuItemCollection) -> WinResult<()> {
    unsafe {
        let mut count = 0u32;
        items.Count(&mut count)?;
        let names = (0..count)
            .map(|index| {
                let item = items.GetValueAtIndex(index)?;
                let mut kind = COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR;
                item.Kind(&mut kind)?;
                if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
                    return Ok(None);
                }
                let mut name = PWSTR::null();
                item.Name(&mut name)?;
                Ok(Some(CoTaskMemPWSTR::from(name).to_string()))
            })
            .collect::<WinResult<Vec<_>>>()?;
        let kept = editing_items(&names);
        // Back to front, so that the indices stay valid.
        for index in (0..names.len()).rev().filter(|index| !kept.contains(index)) {
            items.RemoveValueAtIndex(index as u32)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::editing_items;

    /// The names that stay, `-` for a separator.
    fn left_of(menu: &[&str]) -> Vec<String> {
        let items: Vec<_> = menu
            .iter()
            .map(|name| (*name != "-").then(|| name.to_string()))
            .collect();
        editing_items(&items)
            .into_iter()
            .map(|index| menu[index].to_string())
            .collect()
    }

    #[test]
    fn nothing_stays_of_a_menu_without_editing_items() {
        let empty_ground = [
            "back",
            "reload",
            "-",
            "saveAs",
            "print",
            "-",
            "other",
            "-",
            "inspectElement",
        ];
        assert!(left_of(&empty_ground).is_empty());
        assert!(left_of(&["-", "-"]).is_empty());
        assert!(left_of(&[]).is_empty());
    }

    #[test]
    fn a_field_keeps_its_editing_items_in_their_groups() {
        let field = [
            "emoji",
            "-",
            "undo",
            "redo",
            "-",
            "cut",
            "copy",
            "paste",
            "-",
            "share",
            "-",
            "selectAll",
            "-",
            "inspectElement",
        ];
        assert_eq!(
            left_of(&field),
            [
                "undo",
                "redo",
                "-",
                "cut",
                "copy",
                "paste",
                "-",
                "selectAll"
            ]
        );
    }

    #[test]
    fn a_selection_keeps_copy_alone() {
        let selection = ["copy", "-", "print", "-", "inspectElement"];
        assert_eq!(left_of(&selection), ["copy"]);
    }
}
