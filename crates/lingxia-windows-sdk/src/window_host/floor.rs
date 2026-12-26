//! What a page lies on until it draws: its lxapp's `canvas`, or `surface-overlay` in a float.

use super::*;
use lingxia_theme::Role;
use windows::Win32::Graphics::Gdi::{
    CreateRectRgnIndirect, CreateSolidBrush, FillRgn, InvalidateRect,
};

/// Lets every page's WebView come up on its floor.
pub fn install() {
    lingxia_webview::platform::windows::set_windows_page_floor_provider(of_page);
}

fn role(floats: bool) -> Role {
    if floats {
        Role::SurfaceOverlay
    } else {
        Role::Canvas
    }
}

fn floats(webtag_key: &str) -> bool {
    floating_overlay_host(webtag_key).is_some_and(|host| {
        floating_overlays(host)
            .iter()
            .any(|float| float.webtag_key == webtag_key && float.layout.comes_in())
    })
}

fn rgb(color: lingxia_theme::Rgba) -> u32 {
    let [r, g, b, _] = color.0;
    u32::from_be_bytes([0, r, g, b])
}

/// `0xRRGGBB`; `None` for content that is no lxapp's page.
fn of_page(webtag: &WebTag) -> Option<u32> {
    let page = lxapp::find_page_by_webtag(&webtag.extract_appid(), webtag.key())?;
    Some(rgb(page.theme_role(role(floats(webtag.key())))))
}

/// As [`of_page`], and a float's card also under a web address.
fn of_content(webtag: &WebTag) -> Option<u32> {
    of_page(webtag).or_else(|| {
        floats(webtag.key()).then(|| {
            let appid = webtag.extract_appid();
            let dark = lxapp::try_get(&appid).map_or_else(lxapp::host_appearance_dark, |app| {
                app.appearance_state().resolved.is_dark()
            });
            rgb(lxapp::theme::app_role(&appid, role(true), dark))
        })
    })
}

/// Fills the floors of the pages of `host` that have not drawn, over the chrome's own card; false
/// when there is none.
pub(super) fn paint(hdc: HDC, host: HWND, active_key: &str) -> bool {
    // A stand-in fills its main's card.
    let main = SHOWN_STAND_INS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(shown_in, _)| *shown_in == hwnd_handle(host))
        .map_or_else(|| active_key.to_string(), |(_, key)| key.clone());
    let mut contents = vec![(main, content_rect_for_window(host, active_key))];
    let mut client = RECT::default();
    if unsafe { WindowsAndMessaging::GetClientRect(host, &mut client) }.is_ok()
        && let Some(attached) = attached_layout_for_window(host, active_key, client)
    {
        for panel in attached.panels {
            if !panel.webtag_key.is_empty() {
                let mut rect = panel.rect;
                rect.top = panel_webview_top(&panel.panel_id, panel.rect, panel.header_rect);
                contents.push((panel.webtag_key, rect));
            }
        }
    }
    let mut painted = false;
    for (key, rect) in contents {
        if ground::has_drawn(&key) {
            continue;
        }
        let Some(floor) = webtag_for_key(&key).and_then(|webtag| of_content(&webtag)) else {
            continue;
        };
        let (radii, _) = surface_clip_style(host, &key, rect);
        let [_, r, g, b] = floor.to_be_bytes();
        // SAFETY: a paint DC on the host thread; the region and brush are freed here.
        unsafe {
            let region =
                rounded_content_region(rect, radii).unwrap_or_else(|| CreateRectRgnIndirect(&rect));
            let brush = CreateSolidBrush(COLORREF(u32::from_le_bytes([r, g, b, 0])));
            let _ = FillRgn(hdc, region, brush);
            let _ = DeleteObject(brush.into());
            let _ = DeleteObject(region.into());
        }
        painted = true;
    }
    painted
}

/// The theme, look or contrast of `appid`'s pages may have moved; of every page with `None`.
pub(crate) fn refresh(appid: Option<&str>) {
    for webtag in lingxia_webview::platform::windows::list_content_webtags() {
        if appid.is_none_or(|appid| webtag.extract_appid() == appid) {
            refresh_one(&webtag);
        }
    }
}

pub(super) fn refresh_one(webtag: &WebTag) {
    if let Some(handler) = find_webview_handler(webtag) {
        handler.refresh_page_floor();
    }
    if !ground::has_drawn(webtag.key())
        && let Some(window) = window_handle_for_key(webtag.key())
    {
        // Erased too: a window without chrome paints its floor there.
        let _ = unsafe { InvalidateRect(Some(window), None, true) };
    }
}
