//! Text, html and files on the system clipboard.
use lingxia_view::platform::ClipboardContent;
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::core::w;

pub(crate) fn write(content: &ClipboardContent) -> Result<(), String> {
    let text: Vec<u8> = content
        .text
        .encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect();
    // SAFETY: the clipboard stays open from `EmptyClipboard` to the last `put`.
    unsafe {
        OpenClipboard(None).map_err(|e| format!("open clipboard: {e}"))?;
        let result = (|| {
            EmptyClipboard().map_err(|e| e.to_string())?;
            put(CF_UNICODETEXT.0 as u32, &text)?;
            if let Some(html) = &content.html {
                put(
                    RegisterClipboardFormatW(w!("HTML Format")),
                    cf_html(html).as_bytes(),
                )?;
            }
            Ok(())
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Hands `bytes` to the clipboard, which the caller holds open, as `format`.
unsafe fn put(format: u32, bytes: &[u8]) -> Result<(), String> {
    // SAFETY: the clipboard owns the global once SetClipboardData succeeds; otherwise it is
    // freed here. The copy stays inside the locked allocation of `bytes.len()` bytes.
    unsafe {
        let global = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|e| e.to_string())?;
        let target = GlobalLock(global).cast::<u8>();
        if target.is_null() {
            let _ = GlobalFree(Some(global));
            return Err("lock clipboard memory".to_string());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
        let _ = GlobalUnlock(global);
        if let Err(error) = SetClipboardData(format, Some(HANDLE(global.0))) {
            let _ = GlobalFree(Some(global));
            return Err(error.to_string());
        }
        Ok(())
    }
}

/// `html` as the `CF_HTML` format wants it: behind a header of byte offsets, NUL at the end.
fn cf_html(html: &str) -> String {
    const OPEN: &str = "<html><body>\r\n<!--StartFragment-->";
    const CLOSE: &str = "<!--EndFragment-->\r\n</body></html>";
    let header = |all: usize, start: usize, end: usize, until: usize| {
        format!(
            "Version:0.9\r\nStartHTML:{all:010}\r\nEndHTML:{until:010}\r\n\
             StartFragment:{start:010}\r\nEndFragment:{end:010}\r\n"
        )
    };
    let all = header(0, 0, 0, 0).len();
    let start = all + OPEN.len();
    let end = start + html.len();
    let header = header(all, start, end, end + CLOSE.len());
    format!("{header}{OPEN}{html}{CLOSE}\0")
}

pub(crate) fn text() -> Option<String> {
    // SAFETY: reads a locked clipboard global up to its terminating NUL, then releases both.
    unsafe {
        OpenClipboard(None).ok()?;
        let result = (|| {
            let handle = GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?;
            let global = HGLOBAL(handle.0);
            let source = GlobalLock(global).cast::<u16>();
            if source.is_null() {
                return None;
            }
            let units = GlobalSize(global) / 2;
            let slice = std::slice::from_raw_parts(source, units);
            let end = slice.iter().position(|&unit| unit == 0).unwrap_or(units);
            let text = String::from_utf16_lossy(&slice[..end]);
            let _ = GlobalUnlock(global);
            Some(text)
        })();
        let _ = CloseClipboard();
        result
    }
}

/// Reads the `CF_HTML` ("HTML Format") fragment from the Windows clipboard, if present.
pub(crate) fn html() -> Option<String> {
    // SAFETY: reads a locked CF_HTML global (UTF-8 payload) and extracts its fragment slice.
    unsafe {
        let format = RegisterClipboardFormatW(w!("HTML Format"));
        if format == 0 {
            return None;
        }
        OpenClipboard(None).ok()?;
        let result = (|| {
            let handle = GetClipboardData(format).ok()?;
            let global = HGLOBAL(handle.0);
            let source = GlobalLock(global).cast::<u8>();
            if source.is_null() {
                return None;
            }
            let size = GlobalSize(global);
            let slice = std::slice::from_raw_parts(source, size);
            let end = slice.iter().position(|&b| b == 0).unwrap_or(size);
            let raw = String::from_utf8_lossy(&slice[..end]).into_owned();
            let _ = GlobalUnlock(global);
            Some(extract_cf_html_fragment(&raw))
        })();
        let _ = CloseClipboard();
        result.filter(|s| !s.is_empty())
    }
}

/// Copied files (`CF_HDROP`), else a copied picture when no text came with it: what a paste
/// hands the page as `files`.
pub(crate) fn files(with_text: bool) -> Vec<crate::transfer::Source> {
    use crate::transfer::Source;
    // SAFETY: the clipboard is open while its globals are read; both readers copy out.
    unsafe {
        if OpenClipboard(None).is_err() {
            return Vec::new();
        }
        let paths = GetClipboardData(CF_HDROP.0 as u32)
            .map(|handle| crate::transfer::global_paths(HGLOBAL(handle.0)))
            .unwrap_or_default();
        // Text that comes with a picture of itself (cells, a chart) is pasted as text.
        let picture = if paths.is_empty() && !with_text {
            png()
        } else {
            None
        };
        let _ = CloseClipboard();
        if !paths.is_empty() {
            return paths.into_iter().map(Source::File).collect();
        }
        picture.map(Source::Picture).into_iter().collect()
    }
}

/// The registered `PNG` flavour's bytes; the clipboard must be open.
unsafe fn png() -> Option<Vec<u8>> {
    // SAFETY: the caller holds the clipboard open; the global is read within its size.
    unsafe {
        let format = RegisterClipboardFormatW(w!("PNG"));
        if format == 0 {
            return None;
        }
        let global = HGLOBAL(GetClipboardData(format).ok()?.0);
        let source = GlobalLock(global).cast::<u8>();
        if source.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(source, GlobalSize(global)).to_vec();
        let _ = GlobalUnlock(global);
        Some(bytes).filter(|bytes| !bytes.is_empty())
    }
}

fn extract_cf_html_fragment(raw: &str) -> String {
    let parse_offset = |prefix: &str| -> Option<usize> {
        raw.lines()
            .find_map(|line| line.strip_prefix(prefix)?.trim().parse::<usize>().ok())
    };
    if let (Some(start), Some(end)) = (parse_offset("StartFragment:"), parse_offset("EndFragment:"))
        && start <= end
        && end <= raw.len()
        && raw.is_char_boundary(start)
        && raw.is_char_boundary(end)
    {
        return raw[start..end].to_string();
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn html_comes_back_from_the_clipboard_as_it_went() {
        for html in ["<b>a</b>", "<p>\u{4f60}\u{597d}</p>", ""] {
            let written = cf_html(html);
            assert_eq!(extract_cf_html_fragment(&written), html);
            let offset = |name: &str| -> usize {
                let line = written.lines().find_map(|line| line.strip_prefix(name));
                line.unwrap().parse().unwrap()
            };
            let whole = &written[offset("StartHTML:")..offset("EndHTML:")];
            assert!(whole.starts_with("<html>") && whole.ends_with("</html>"));
        }
    }
}
