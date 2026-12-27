use std::ffi::c_void;

use async_trait::async_trait;
use lingxia_webview::runtime as webview_runtime;

use super::Platform;
use crate::traits::screenshot::{NativeScreenshot, NativeWindowRaise, WindowInfo};
use lingxia_error::Error;

#[async_trait]
impl NativeScreenshot for Platform {
    async fn list_app_windows(&self) -> Result<Vec<WindowInfo>, Error> {
        list_app_windows()
    }

    async fn take_app_screenshot(&self, window_id: Option<&str>) -> Result<Vec<u8>, Error> {
        let hwnd = resolve_screenshot_window(window_id)?;
        capture_window_png(hwnd.0 as usize).await
    }

    async fn resolve_app_window(&self, window_id: Option<&str>) -> Result<WindowInfo, Error> {
        let hwnd = resolve_screenshot_window(window_id)?;
        let id = window_id_of(hwnd.0 as usize);
        list_app_windows()?
            .into_iter()
            .find(|window| window.id == id)
            .ok_or_else(|| Error::internal(format!("resolved window {id} disappeared")))
    }
}

fn list_app_windows() -> Result<Vec<WindowInfo>, Error> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    use windows::core::BOOL;

    struct EnumState {
        pid: u32,
        foreground: HWND,
        windows: Vec<WindowInfo>,
    }

    unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut EnumState) };
        let mut owner_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut owner_pid));
        }
        if owner_pid != state.pid {
            return BOOL(1);
        }

        let rect = content_window_rect(hwnd).ok();
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
        let title = window_title(hwnd);
        let width = if let Some(rect) = rect {
            (rect.right - rect.left).max(0) as u32
        } else {
            0
        };
        let height = if let Some(rect) = rect {
            (rect.bottom - rect.top).max(0) as u32
        } else {
            0
        };
        if !is_automation_window(&title, width, height) {
            return BOOL(1);
        }

        state.windows.push(WindowInfo {
            id: window_id_of(hwnd.0 as usize),
            title,
            focused: hwnd == state.foreground,
            main: false,
            visible,
            width,
            height,
        });
        BOOL(1)
    }

    let mut state = EnumState {
        pid: std::process::id(),
        foreground: unsafe { GetForegroundWindow() },
        windows: Vec::new(),
    };

    unsafe {
        EnumWindows(
            Some(enum_window),
            LPARAM((&mut state as *mut EnumState) as isize),
        )
    }
    .map_err(|err| Error::internal(format!("EnumWindows failed: {err}")))?;

    // The main window is the shell's, whether or not it has focus; without a shell, the
    // largest window presenting content (a parked page parent can be as large), else the
    // focused one.
    let primary = lingxia_windows_contract::primary_host_window().map(|id| id as usize);
    let hosts = webview_host_window_ids();
    let main = (state.windows.iter())
        .position(|window| primary.is_some() && window_handle(&window.id).ok() == primary)
        .or_else(|| {
            (state.windows.iter().enumerate())
                .filter(|(_, window)| {
                    window.visible && window_handle(&window.id).is_ok_and(|id| hosts.contains(&id))
                })
                .max_by_key(|(_, window)| u64::from(window.width) * u64::from(window.height))
                .map(|(index, _)| index)
        })
        .or_else(|| state.windows.iter().position(|window| window.focused));
    if let Some(main) = main {
        state.windows[main].main = true;
    }

    state.windows.sort_by(|a, b| {
        b.focused
            .cmp(&a.focused)
            .then_with(|| b.visible.cmp(&a.visible))
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(state.windows)
}

fn is_automation_window(title: &str, width: u32, height: u32) -> bool {
    width > 0
        && height > 0
        && title != "Default IME"
        && title != "MSCTFIME UI"
        && !title.starts_with("GDI+ Window (")
}

pub(super) fn resolve_screenshot_window(
    window_id: Option<&str>,
) -> Result<windows::Win32::Foundation::HWND, Error> {
    if let Some(window_id) = window_id {
        return hwnd_from_window_id(window_id);
    }

    let windows = list_app_windows()?;
    // Prefer the window actually presenting app content (a WebView host). The
    // device frame adds borderless companion windows (the bezel, overlays) that
    // are visible but untitled; one of those would otherwise win the default
    // pick and screenshot as an empty/black surface (no WebView2 to composite).
    let hosts = webview_host_window_ids();
    let selected = windows
        .iter()
        .find(|window| {
            window.visible
                && window.width > 0
                && window.height > 0
                && window_handle(&window.id).is_ok_and(|id| hosts.contains(&id))
        })
        .or_else(|| {
            windows.iter().find(|window| {
                window.focused && window.visible && window.width > 0 && window.height > 0
            })
        })
        .or_else(|| {
            windows
                .iter()
                .find(|window| window.visible && window.width > 0 && window.height > 0)
        })
        .ok_or_else(|| Error::internal("no visible Windows app window available to screenshot"))?;
    hwnd_from_window_id(&selected.id)
}

/// Window ids that currently host a visible WebView surface — the real app
/// content windows, as opposed to the device frame's companion windows.
fn webview_host_window_ids() -> std::collections::HashSet<usize> {
    let mut ids = std::collections::HashSet::new();
    // GPU pages present as native content in the same hosts.
    for webtag in lingxia_webview::platform::windows::list_content_webtags() {
        if let Ok(snapshot) = lingxia_windows_contract::webview_window_snapshot(&webtag)
            && snapshot.visible
            && snapshot.content_width > 0
            && snapshot.content_height > 0
        {
            ids.insert(snapshot.window_id);
        }
    }
    ids
}

fn hwnd_from_window_id(raw: &str) -> Result<windows::Win32::Foundation::HWND, Error> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsWindow};

    let id = window_handle(raw.trim())?;
    let hwnd = HWND(id as *mut c_void);
    if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        return Err(Error::invalid_arg(format!(
            "window id is not a live HWND: {raw}"
        )));
    }

    let mut owner_pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut owner_pid));
    }
    if owner_pid != std::process::id() {
        return Err(Error::invalid_arg(format!(
            "window id {raw} does not belong to this process"
        )));
    }
    Ok(hwnd)
}

async fn capture_window_png(window_id: usize) -> Result<Vec<u8>, Error> {
    let webviews = visible_webview_screenshots_for_window(window_id).await;
    tokio::task::spawn_blocking(move || -> Result<Vec<u8>, Error> {
        let hwnd = hwnd_from_usize(window_id);
        let (width, height, mut image) = capture_window_native_rgba(hwnd)?;
        for (snapshot, webview_image) in webviews {
            overlay_webview_screenshot(&mut image, &snapshot, webview_image)?;
        }
        overlay_gpu_pages(&mut image, hwnd);
        overlay_window_screenshots(&mut image, hwnd)?;
        overlay_surface_captures(&mut image, window_id);
        encode_rgba_png(width, height, image)
    })
    .await
    .map_err(|err| Error::internal(format!("Windows screenshot worker failed: {err}")))?
}

/// Paint in the rectangles the compositor owns. `BitBlt` cannot see them, so
/// without this the terminal grid is missing from every capture.
fn overlay_surface_captures(image: &mut image::RgbaImage, window_id: usize) {
    for capture in lingxia_windows_contract::surface_captures(window_id) {
        let expected = capture.width as usize * capture.height as usize * 4;
        if capture.pixels.len() < expected {
            continue;
        }
        for row in 0..capture.height {
            for column in 0..capture.width {
                let source = ((row * capture.width + column) * 4) as usize;
                let (x, y) = (capture.x + column as i32, capture.y + row as i32);
                if x < 0 || y < 0 || x as u32 >= image.width() || y as u32 >= image.height() {
                    continue;
                }
                let bgra = &capture.pixels[source..source + 4];
                image.put_pixel(
                    x as u32,
                    y as u32,
                    image::Rgba([bgra[2], bgra[1], bgra[0], 0xff]),
                );
            }
        }
    }
}

/// Paint in the GPU pages: they compose through DirectComposition, with their embedded web
/// views under them, which only `PrintWindow` renders.
fn overlay_gpu_pages(image: &mut image::RgbaImage, window: windows::Win32::Foundation::HWND) {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, GetWindowRect, IsWindowVisible,
    };
    use windows::core::BOOL;

    unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let pages = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
        if window_class_name(hwnd) == "LingXiaGpuPage" && unsafe { IsWindowVisible(hwnd) }.as_bool()
        {
            pages.push(hwnd);
        }
        BOOL(1)
    }

    let Ok(base) = content_window_rect(window) else {
        return;
    };
    let mut pages: Vec<HWND> = Vec::new();
    // SAFETY: the callback only reads the windows it is handed.
    unsafe {
        let _ = EnumChildWindows(
            Some(window),
            Some(collect),
            LPARAM((&mut pages as *mut Vec<HWND>) as isize),
        );
    }
    // Children come topmost first; paint the lowest first.
    for page in pages.into_iter().rev() {
        let mut rect = RECT::default();
        // SAFETY: reads a live window's rectangle.
        if unsafe { GetWindowRect(page, &mut rect) }.is_err() {
            continue;
        }
        let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
        // A page settling behind a one-pixel region is not on screen yet.
        if width <= 1 || height <= 1 || page_region_hides(page) {
            continue;
        }
        let Some(pixels) = print_window_bgra(page, width, height) else {
            continue;
        };
        let Ok(page_image) = bgra_top_down_image(width as u32, height as u32, &pixels) else {
            continue;
        };
        image::imageops::replace(
            image,
            &page_image,
            i64::from(rect.left - base.left),
            i64::from(rect.top - base.top),
        );
    }
}

fn page_region_hides(page: windows::Win32::Foundation::HWND) -> bool {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, NULLREGION, SIMPLEREGION};
    let mut region = RECT::default();
    // SAFETY: reads a live window's region box.
    let kind = unsafe { GetWindowRgnBox(page, &mut region) };
    (kind == SIMPLEREGION || kind == NULLREGION)
        && (region.right - region.left <= 1 || region.bottom - region.top <= 1)
}

fn print_window_bgra(
    hwnd: windows::Win32::Foundation::HWND,
    width: i32,
    height: i32,
) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
        DeleteDC, DeleteObject, HGDIOBJ, SelectObject,
    };
    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
    use windows::Win32::UI::WindowsAndMessaging::PW_RENDERFULLCONTENT;

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: a memory DC and DIB made and released here.
    unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let mut bits: *mut c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            return None;
        };
        let old = SelectObject(dc, HGDIOBJ(bitmap.0));
        let printed = PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        let pixels = (printed && !bits.is_null()).then(|| {
            std::slice::from_raw_parts(bits.cast::<u8>(), width as usize * height as usize * 4)
                .to_vec()
        });
        let _ = SelectObject(dc, old);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(dc);
        pixels
    }
}

fn hwnd_from_usize(window_id: usize) -> windows::Win32::Foundation::HWND {
    windows::Win32::Foundation::HWND(window_id as *mut c_void)
}

fn capture_window_native_rgba(
    hwnd: windows::Win32::Foundation::HWND,
) -> Result<(u32, u32, image::RgbaImage), Error> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
    };

    let rect = content_window_rect(hwnd)?;
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err(Error::internal(format!(
            "window has empty bounds: {width}x{height}"
        )));
    }

    if is_screen_capture_window_class(&window_class_name(hwnd)) {
        return capture_screen_rect_rgba(rect).map(|image| (width as u32, height as u32, image));
    }

    unsafe {
        let window_dc = GetDC(Some(hwnd));
        if window_dc.is_invalid() {
            return Err(Error::internal("GetDC failed".to_string()));
        }

        let memory_dc = CreateCompatibleDC(Some(window_dc));
        if memory_dc.is_invalid() {
            let _ = ReleaseDC(Some(hwnd), window_dc);
            return Err(Error::internal("CreateCompatibleDC failed".to_string()));
        }

        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                // 0 is valid for BI_RGB and avoids an overflowing multiply.
                biSizeImage: 0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(
            Some(window_dc),
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        ) {
            Ok(bitmap) => bitmap,
            Err(err) => {
                let _ = DeleteDC(memory_dc);
                let _ = ReleaseDC(Some(hwnd), window_dc);
                return Err(Error::internal(format!("CreateDIBSection failed: {err}")));
            }
        };

        let old_bitmap = SelectObject(memory_dc, HGDIOBJ(bitmap.0));
        let copied = BitBlt(
            memory_dc,
            0,
            0,
            width,
            height,
            Some(window_dc),
            0,
            0,
            SRCCOPY,
        )
        .is_ok();

        let result = if !copied || bits_ptr.is_null() {
            Err(Error::internal("BitBlt failed".to_string()))
        } else {
            let byte_len = (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4);
            let bgra = std::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len);
            bgra_top_down_image(width as u32, height as u32, bgra)
        };

        if !old_bitmap.is_invalid() {
            let _ = SelectObject(memory_dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory_dc);
        let _ = ReleaseDC(Some(hwnd), window_dc);

        result.map(|image| (width as u32, height as u32, image))
    }
}

fn visible_window_rect(
    hwnd: windows::Win32::Foundation::HWND,
) -> Result<windows::Win32::Foundation::RECT, Error> {
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
    use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

    let mut rect = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut _ as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
            && rect.right > rect.left
            && rect.bottom > rect.top
        {
            return Ok(rect);
        }
        GetWindowRect(hwnd, &mut rect)
            .map_err(|err| Error::internal(format!("GetWindowRect failed: {err}")))?;
    }
    Ok(rect)
}

/// Client bounds in screen coordinates. These dimensions and the native DC's
/// origin are the same coordinates accepted by app mouse messages.
fn content_window_rect(
    hwnd: windows::Win32::Foundation::HWND,
) -> Result<windows::Win32::Foundation::RECT, Error> {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

    let mut client = RECT::default();
    unsafe {
        GetClientRect(hwnd, &mut client)
            .map_err(|err| Error::internal(format!("GetClientRect failed: {err}")))?;
    }
    let mut origin = POINT {
        x: client.left,
        y: client.top,
    };
    if !unsafe { ClientToScreen(hwnd, &mut origin).as_bool() } {
        return Err(Error::internal("ClientToScreen failed".to_string()));
    }
    Ok(RECT {
        left: origin.x,
        top: origin.y,
        right: origin.x + (client.right - client.left),
        bottom: origin.y + (client.bottom - client.top),
    })
}

enum CapturedWebViewImage {
    Rgba(image::RgbaImage),
    Png(Vec<u8>),
}

async fn visible_webview_screenshots_for_window(
    window_id: usize,
) -> Vec<(
    lingxia_windows_contract::WindowsWebViewWindowSnapshot,
    CapturedWebViewImage,
)> {
    let mut captures = Vec::new();
    for webtag in webview_runtime::list_webviews() {
        let snapshot = match lingxia_windows_contract::webview_window_snapshot(&webtag) {
            Ok(snapshot)
                if snapshot.window_id == window_id
                    && snapshot.on_screen
                    && snapshot.content_width > 0
                    && snapshot.content_height > 0 =>
            {
                snapshot
            }
            _ => continue,
        };

        let composition_capture = lingxia_webview::platform::windows::find_webview_handler(&webtag)
            .filter(|handler| handler.is_composition_hosted())
            .map(|handler| {
                handler
                    .capture_composition_surface()
                    .map_err(|err| err.to_string())
                    .and_then(|capture| {
                        bgra_top_down_image(capture.width, capture.height, &capture.bgra)
                            .map_err(|err| err.to_string())
                    })
            })
            .transpose();

        match composition_capture {
            Ok(Some(image)) => {
                captures.push((snapshot, CapturedWebViewImage::Rgba(image)));
                continue;
            }
            Ok(None) => {}
            Err(err) => log::warn!(
                "failed to capture Windows composition surface for {}; falling back to WebView CapturePreview: {}",
                webtag.key(),
                err
            ),
        }

        let Some(webview) = webview_runtime::find_webview(&webtag) else {
            continue;
        };
        match webview.take_screenshot().await {
            Ok(bytes) => captures.push((snapshot, CapturedWebViewImage::Png(bytes))),
            Err(err) => log::warn!(
                "failed to capture Windows WebView screenshot for {}: {}",
                webtag.key(),
                err
            ),
        }
    }
    captures.sort_by_key(|(snapshot, _)| {
        std::cmp::Reverse(
            snapshot
                .content_width
                .saturating_mul(snapshot.content_height),
        )
    });
    captures
}

fn overlay_webview_screenshot(
    base: &mut image::RgbaImage,
    snapshot: &lingxia_windows_contract::WindowsWebViewWindowSnapshot,
    webview_image: CapturedWebViewImage,
) -> Result<(), Error> {
    if snapshot.content_left < 0 || snapshot.content_top < 0 {
        return Ok(());
    }
    let left = snapshot.content_left as u32;
    let top = snapshot.content_top as u32;
    if left >= base.width() || top >= base.height() {
        return Ok(());
    }
    let width = snapshot.content_width.min(base.width() - left);
    let height = snapshot.content_height.min(base.height() - top);
    if width == 0 || height == 0 {
        return Ok(());
    }

    let webview = match webview_image {
        CapturedWebViewImage::Rgba(image) => image,
        CapturedWebViewImage::Png(bytes) => image::load_from_memory(&bytes)
            .map_err(|err| Error::internal(format!("failed to decode WebView PNG: {err}")))?
            .into_rgba8(),
    };
    let mut webview = if webview.width() == width && webview.height() == height {
        webview
    } else {
        image::imageops::resize(
            &webview,
            width,
            height,
            image::imageops::FilterType::Lanczos3,
        )
    };
    // CapturePreview sees content pre-clip; reproduce the live surface's
    // composition-clip corners so screenshots match the screen.
    mask_corner_alpha(&mut webview, snapshot.content_corner_radii);
    image::imageops::overlay(base, &webview, i64::from(left), i64::from(top));
    Ok(())
}

/// Multiplies corner alpha by rounded coverage `[tl, tr, br, bl]` (the same
/// SDF the shell's corner masks use), leaving zero-radius corners untouched.
fn mask_corner_alpha(image: &mut image::RgbaImage, radii: [i32; 4]) {
    if radii == [0; 4] {
        return;
    }
    let (width, height) = (image.width() as i32, image.height() as i32);
    let [tl, tr, br, bl] = radii;
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let (x, y) = (x as i32, y as i32);
        let (radius, corner_x, corner_y) = if x < tl && y < tl {
            (tl, tl, tl)
        } else if x >= width - tr && y < tr {
            (tr, width - tr, tr)
        } else if x >= width - br && y >= height - br {
            (br, width - br, height - br)
        } else if x < bl && y >= height - bl {
            (bl, bl, height - bl)
        } else {
            continue;
        };
        let dx = x as f32 + 0.5 - corner_x as f32;
        let dy = y as f32 + 0.5 - corner_y as f32;
        let coverage = (radius as f32 - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
        pixel.0[3] = (pixel.0[3] as f32 * coverage) as u8;
    }
}

fn overlay_window_screenshots(
    base: &mut image::RgbaImage,
    hwnd: windows::Win32::Foundation::HWND,
) -> Result<(), Error> {
    let base_rect = content_window_rect(hwnd)?;
    let mut overlays = overlay_windows_for_window(hwnd, base_rect)?;
    overlays.reverse();
    for overlay in overlays {
        let Ok(overlay_image) = capture_screen_rect_rgba(overlay.rect) else {
            continue;
        };
        let x = i64::from(overlay.rect.left - base_rect.left);
        let y = i64::from(overlay.rect.top - base_rect.top);
        image::imageops::overlay(base, &overlay_image, x, y);
    }
    Ok(())
}

struct OverlayWindow {
    rect: windows::Win32::Foundation::RECT,
}

fn overlay_windows_for_window(
    base_window: windows::Win32::Foundation::HWND,
    base_rect: windows::Win32::Foundation::RECT,
) -> Result<Vec<OverlayWindow>, Error> {
    use windows::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    };
    use windows::core::BOOL;

    struct EnumState {
        pid: u32,
        base_window: HWND,
        base_rect: RECT,
        overlays: Vec<OverlayWindow>,
    }

    unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let state = unsafe { &mut *(lparam.0 as *mut EnumState) };
        let class_name = window_class_name(hwnd);
        if !is_screenshot_overlay_class(&class_name) {
            return BOOL(1);
        }

        let mut owner_pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut owner_pid));
        }
        if owner_pid != state.pid {
            return BOOL(1);
        }
        let owner = unsafe { GetWindow(hwnd, GW_OWNER).unwrap_or_default() };
        if owner != state.base_window {
            return BOOL(1);
        }
        if unsafe { !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() } {
            return BOOL(1);
        }

        let Ok(rect) = visible_window_rect(hwnd) else {
            return BOOL(1);
        };
        if !rects_intersect(state.base_rect, rect) {
            return BOOL(1);
        }

        state.overlays.push(OverlayWindow { rect });
        BOOL(1)
    }

    let mut state = EnumState {
        pid: std::process::id(),
        base_window,
        base_rect,
        overlays: Vec::new(),
    };
    unsafe {
        EnumWindows(
            Some(enum_window),
            LPARAM((&mut state as *mut EnumState) as isize),
        )
    }
    .map_err(|err| Error::internal(format!("EnumWindows failed: {err}")))?;
    Ok(state.overlays)
}

fn capture_screen_rect_rgba(
    rect: windows::Win32::Foundation::RECT,
) -> Result<image::RgbaImage, Error> {
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
    };

    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err(Error::internal(format!(
            "screen rect has empty bounds: {width}x{height}"
        )));
    }

    unsafe {
        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            return Err(Error::internal("GetDC(None) failed".to_string()));
        }
        let memory_dc = CreateCompatibleDC(Some(screen_dc));
        if memory_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            return Err(Error::internal("CreateCompatibleDC failed".to_string()));
        }

        let bitmap_info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let bitmap = match CreateDIBSection(
            Some(screen_dc),
            &bitmap_info,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            None,
            0,
        ) {
            Ok(bitmap) => bitmap,
            Err(err) => {
                let _ = DeleteDC(memory_dc);
                let _ = ReleaseDC(None, screen_dc);
                return Err(Error::internal(format!("CreateDIBSection failed: {err}")));
            }
        };
        let old_bitmap = SelectObject(memory_dc, HGDIOBJ(bitmap.0));
        let copied = BitBlt(
            memory_dc,
            0,
            0,
            width,
            height,
            Some(screen_dc),
            rect.left,
            rect.top,
            SRCCOPY,
        )
        .is_ok();

        let result = if !copied || bits_ptr.is_null() {
            Err(Error::internal("BitBlt failed".to_string()))
        } else {
            let byte_len = (width as usize)
                .saturating_mul(height as usize)
                .saturating_mul(4);
            let bgra = std::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len);
            bgra_top_down_image(width as u32, height as u32, bgra)
        };

        if !old_bitmap.is_invalid() {
            let _ = SelectObject(memory_dc, old_bitmap);
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(memory_dc);
        let _ = ReleaseDC(None, screen_dc);
        result
    }
}

fn is_screenshot_overlay_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "LingXiaTransparentTabbarOverlay"
            | "LingXiaDeviceCapsule"
            | "LingXiaDeviceCutout"
            | "LingXiaDeviceCornerMask"
            | "LingXiaDeviceStatusBar"
            | "LingXiaDeviceAboutMask"
            | "LingXiaDeviceAboutSheet"
    )
}

fn is_screen_capture_window_class(class_name: &str) -> bool {
    class_name == "LingXiaDeviceFrame" || is_screenshot_overlay_class(class_name)
}

fn rects_intersect(
    a: windows::Win32::Foundation::RECT,
    b: windows::Win32::Foundation::RECT,
) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

fn window_class_name(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::UI::WindowsAndMessaging::GetClassNameW;

    let mut buffer = vec![0u16; 128];
    let copied = unsafe { GetClassNameW(hwnd, &mut buffer) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..copied as usize])
}

fn bgra_top_down_image(width: u32, height: u32, bgra: &[u8]) -> Result<image::RgbaImage, Error> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for pixel in bgra.as_chunks::<4>().0 {
        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
    }

    image::ImageBuffer::<image::Rgba<u8>, Vec<u8>>::from_raw(width, height, rgba)
        .ok_or_else(|| Error::internal("failed to build screenshot image".to_string()))
}

fn encode_rgba_png(width: u32, height: u32, image: image::RgbaImage) -> Result<Vec<u8>, Error> {
    use image::ImageEncoder as _;
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};

    if image.width() != width || image.height() != height {
        return Err(Error::internal(format!(
            "screenshot image dimensions changed during composition: expected {width}x{height}, got {}x{}",
            image.width(),
            image.height()
        )));
    }
    let mut out = Vec::with_capacity((width as usize * height as usize) / 8);
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Sub)
        .write_image(
            image.as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|err| Error::internal(format!("failed to encode PNG: {err}")))?;
    Ok(out)
}

fn window_title(hwnd: windows::Win32::Foundation::HWND) -> String {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        SMTO_ABORTIFHUNG, SMTO_BLOCK, SendMessageTimeoutW, WM_GETTEXT,
    };

    let mut buffer = [0u16; 512];
    let mut copied = 0usize;
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_GETTEXT,
            WPARAM(buffer.len()),
            LPARAM(buffer.as_mut_ptr() as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            150,
            Some(&mut copied),
        )
    };
    if ok.0 == 0 || copied == 0 {
        return String::new();
    }
    let len = copied.min(buffer.len().saturating_sub(1));
    String::from_utf16_lossy(&buffer[..len])
}

#[async_trait]
impl NativeWindowRaise for Platform {
    async fn bring_app_window_to_front(
        &self,
        window_id: Option<&str>,
        focus: bool,
    ) -> Result<WindowInfo, Error> {
        let window = self.resolve_app_window(window_id).await?;
        raise_window(&window.id, focus)?;
        raised_window(list_app_windows()?, &window.id, focus)
    }

    async fn raise_app_window_if_hidden(&self) -> Result<Option<&'static str>, Error> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{IsIconic, IsWindowVisible};

        let window = self.resolve_app_window(None).await?;
        let hwnd = window_handle(&window.id)?;
        let reason = unsafe {
            if IsIconic(HWND(hwnd as *mut c_void)).as_bool() {
                "minimized"
            } else if !IsWindowVisible(HWND(hwnd as *mut c_void)).as_bool() {
                "hidden"
            } else {
                return Ok(None);
            }
        };
        raise_window(&window.id, false)?;
        Ok(Some(reason))
    }
}

fn raised_window(windows: Vec<WindowInfo>, id: &str, focus: bool) -> Result<WindowInfo, Error> {
    let window = windows
        .into_iter()
        .find(|listed| listed.id == id)
        .ok_or_else(|| Error::internal(format!("window {id} closed")))?;
    // The fresh listing compares each handle with GetForegroundWindow.
    if focus && !window.focused {
        return Err(Error::internal(
            "The system refused to give the requested window foreground focus.",
        ));
    }
    Ok(window)
}

/// A window's id as the desktop backend writes it (`0x` and the HWND in hex), so an app's own
/// window and the same window on the desktop compare equal.
pub(super) fn window_id_of(hwnd: usize) -> String {
    format!("0x{hwnd:X}")
}

fn window_handle(id: &str) -> Result<usize, Error> {
    id.strip_prefix("0x")
        .and_then(|hex| usize::from_str_radix(hex, 16).ok())
        .ok_or_else(|| Error::invalid_arg(format!("not a window id: {id}")))
}

/// Restore and order the window above others; `focus` also activates it.
/// Async window calls: the window's own thread may be waiting on this one.
fn raise_window(id: &str, focus: bool) -> Result<(), Error> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        HWND_TOP, IsIconic, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SetForegroundWindow, SetWindowPos, ShowWindowAsync,
    };

    let hwnd = HWND(window_handle(id)? as *mut c_void);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, if focus { SW_RESTORE } else { SW_SHOWNOACTIVATE });
        }
        let mut flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS;
        if !focus {
            flags |= SWP_NOACTIVATE;
        }
        SetWindowPos(hwnd, Some(HWND_TOP), 0, 0, 0, 0, flags)
            .map_err(|error| Error::internal(format!("SetWindowPos failed: {error}")))?;
        if focus {
            let _ = SetForegroundWindow(hwnd);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{WindowInfo, is_automation_window, raised_window, window_handle, window_id_of};

    #[test]
    fn raising_and_focusing_have_different_postconditions() {
        let windows = || {
            ["0x1", "0x2"]
                .map(|id| WindowInfo {
                    id: id.into(),
                    title: String::new(),
                    focused: id == "0x2",
                    main: id == "0x1",
                    visible: true,
                    width: 800,
                    height: 600,
                })
                .to_vec()
        };
        assert!(raised_window(windows(), "0x1", true).is_err());
        assert!(raised_window(windows(), "0x1", false).is_ok());
        assert!(raised_window(windows(), "0x2", true).unwrap().focused);
        assert!(raised_window(windows(), "0x3", false).is_err());
    }

    #[test]
    fn an_app_window_id_is_the_desktop_backends() {
        assert_eq!(window_id_of(0x1F106CE), "0x1F106CE");
        assert_eq!(window_handle("0x1F106CE").unwrap(), 0x1F106CE);
        assert!(window_handle("32573134").is_err());
    }

    #[test]
    fn filters_non_content_helper_windows() {
        assert!(!is_automation_window("Default IME", 120, 40));
        assert!(!is_automation_window("GDI+ Window (LingXiaDemo.exe)", 1, 1));
        assert!(!is_automation_window("LingXia", 1010, 0));
        assert!(is_automation_window("LingXia", 1010, 754));
    }
}
