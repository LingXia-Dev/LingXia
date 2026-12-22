//! Files a paste or a drop hands a page. Each is copied into the page's lxapp temp storage off
//! the page thread; the page sees only the copies, never a native path.
use crate::{FileSource, WindowsAdapter};
use lingxia_view::protocol::limits::{PASTE_HTML_BYTES, PASTE_REQUEST_BYTES, TRANSFER_FILES};
use lingxia_view::session::host::ViewHost;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::{PCWSTR, w};

type Host = ViewHost<WindowsAdapter>;

/// A pasted or dropped file before it is copied.
pub(crate) enum Source {
    File(PathBuf),
    /// A copied picture's PNG bytes.
    Picture(Vec<u8>),
}

/// `DROPFILES` is 20 bytes: the list's offset, a point, and two flags, the last one wide.
const DROPFILES_HEADER: usize = 20;

/// The paths of a `DROPFILES` block (`CF_HDROP`) as UTF-16. Only wide lists are read: every
/// current source writes one.
pub(crate) fn dropped_paths(block: &[u8]) -> Vec<Vec<u16>> {
    let word = |at: usize| {
        block
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    };
    let (Some(start), Some(wide)) = (word(0), word(16)) else {
        return Vec::new();
    };
    if wide == 0 || start < DROPFILES_HEADER || start > block.len() {
        return Vec::new();
    }
    let units: Vec<u16> = block[start..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    units
        .split(|unit| *unit == 0)
        .take_while(|path| !path.is_empty())
        .map(<[u16]>::to_vec)
        .collect()
}

/// The paths of a `CF_HDROP` global, from the clipboard or a drag's data object.
pub(crate) fn global_paths(global: HGLOBAL) -> Vec<PathBuf> {
    // SAFETY: reads the locked global within its reported size, then unlocks it.
    let paths = unsafe {
        let base = GlobalLock(global).cast::<u8>();
        if base.is_null() {
            return Vec::new();
        }
        let paths = dropped_paths(std::slice::from_raw_parts(base, GlobalSize(global)));
        let _ = GlobalUnlock(global);
        paths
    };
    paths
        .into_iter()
        .map(|path| PathBuf::from(OsString::from_wide(&path)))
        .collect()
}

/// A file's MIME type as Windows registers it for the extension; empty when it has none.
fn mime_of(name: &str) -> String {
    let Some((_, extension)) = name.rsplit_once('.').filter(|(stem, ext)| {
        !stem.is_empty() && !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric())
    }) else {
        return String::new();
    };
    let key: Vec<u16> = format!(".{extension}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut value = [0u16; 128];
    let mut bytes = std::mem::size_of_val(&value) as u32;
    // SAFETY: a NUL-terminated key and a sized stack buffer.
    let status = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            PCWSTR(key.as_ptr()),
            w!("Content Type"),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if status.is_err() {
        return String::new();
    }
    let units = (bytes as usize / 2).min(value.len());
    let end = value[..units].iter().position(|u| *u == 0).unwrap_or(units);
    String::from_utf16_lossy(&value[..end])
}

/// What a worker thread needs to copy files for a page.
struct Imports {
    shell: std::sync::Arc<dyn crate::Shell>,
    token: i64,
}

/// One copy as the frame contract's `HostFile`; `None` when it could not be made.
fn import(imports: &Imports, source: &Source) -> Option<Value> {
    let result = match source {
        Source::File(path) => {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mime = mime_of(&name);
            imports.shell.import_file(
                imports.token,
                FileSource::Path(path.as_path()),
                &name,
                &mime,
            )
        }
        Source::Picture(png) => imports.shell.import_file(
            imports.token,
            FileSource::Bytes(png.as_slice()),
            "image.png",
            "image/png",
        ),
    };
    match result.and_then(|json| serde_json::from_str(&json).map_err(|e| e.to_string())) {
        Ok(file) => Some(file),
        Err(error) => {
            log::warn!(target: "lingxia_view", "file not copied: {error}");
            None
        }
    }
}

/// Copies `sources` on a worker thread; `done` runs on the page thread with the copies and
/// whether any were left out (past the limit, a folder, over the temp quota). False when the
/// copy could not start, and `done` never runs.
pub(crate) fn copy(
    adapter: &WindowsAdapter,
    sources: Vec<Source>,
    done: impl FnOnce(&Host, Vec<Value>, bool) + Send + 'static,
) -> bool {
    let Some(weak) = adapter.host.get().cloned() else {
        return false;
    };
    let imports = Imports {
        shell: adapter.shell.clone(),
        token: adapter.token,
    };
    let dispatcher = adapter.dispatcher;
    std::thread::Builder::new()
        .name("lingxia-view-transfer".into())
        .spawn(move || {
            let files: Vec<Value> = sources
                .iter()
                .take(TRANSFER_FILES)
                .filter_map(|source| import(&imports, source))
                .collect();
            let omitted = files.len() < sources.len();
            dispatcher.post(Box::new(move || {
                if let Some(host) = weak.upgrade() {
                    done(&host, files, omitted);
                }
            }));
        })
        .inspect_err(|error| log::warn!(target: "lingxia_view", "file copy: {error}"))
        .is_ok()
}

/// The frame contract's `FileDrop` for copied `files`.
pub(crate) fn drop_json(files: Vec<Value>, omitted: bool) -> String {
    let mut drop = json!({ "files": files });
    if omitted {
        drop["omitted"] = json!(["files"]);
    }
    drop.to_string()
}

/// The input protocol's `paste` request. Html past its cap or the request's budget is left
/// out and named in `omitted`, never sent to be refused.
pub(crate) fn paste_request(
    identity: &str,
    token: u64,
    text: &str,
    html: Option<&str>,
    files: Vec<Value>,
    files_omitted: bool,
) -> Value {
    let build = |html: Option<&str>, html_omitted: bool| {
        let mut request = json!({
            "op": "paste",
            "identity": identity,
            "token": token,
            "text": text,
            "plain": false,
        });
        if let Some(html) = html {
            request["html"] = json!(html);
        }
        if !files.is_empty() {
            request["files"] = json!(files);
        }
        let omitted: Vec<&str> = [(html_omitted, "html"), (files_omitted, "files")]
            .into_iter()
            .filter_map(|(left_out, name)| left_out.then_some(name))
            .collect();
        if !omitted.is_empty() {
            request["omitted"] = json!(omitted);
        }
        request
    };
    let html_fits = html.is_none_or(|html| html.len() <= PASTE_HTML_BYTES);
    let request = build(html.filter(|_| html_fits), !html_fits);
    if html_fits && html.is_some() && request.to_string().len() > PASTE_REQUEST_BYTES {
        return build(None, true);
    }
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(paths: &[&str], wide: bool) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(DROPFILES_HEADER as u32).to_le_bytes());
        bytes.extend_from_slice(&[0; 12]);
        bytes.extend_from_slice(&u32::from(wide).to_le_bytes());
        for path in paths {
            for unit in path.encode_utf16().chain(std::iter::once(0)) {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        }
        bytes.extend_from_slice(&[0, 0]);
        bytes
    }

    fn strings(paths: Vec<Vec<u16>>) -> Vec<String> {
        paths.iter().map(|p| String::from_utf16_lossy(p)).collect()
    }

    #[test]
    fn a_wide_drop_list_reads_every_path_up_to_its_double_nul() {
        let paths = [r"C:\Users\me\图片.png", r"D:\a b\report.pdf"];
        assert_eq!(strings(dropped_paths(&block(&paths, true))), paths);
    }

    #[test]
    fn a_narrow_truncated_or_malformed_drop_list_reads_nothing() {
        assert!(dropped_paths(&block(&[r"C:\a.txt"], false)).is_empty());
        assert!(dropped_paths(&[0; 8]).is_empty());
        let mut past_end = block(&[r"C:\a.txt"], true);
        past_end[0] = 0xff;
        assert!(dropped_paths(&past_end).is_empty());
        // A list cut off before its terminator keeps the paths it holds.
        let mut cut = block(&[r"C:\a.txt"], true);
        cut.truncate(cut.len() - 4);
        assert_eq!(strings(dropped_paths(&cut)), [r"C:\a.txt"]);
    }

    #[test]
    fn a_drop_names_files_omitted_only_when_some_were_left_out() {
        let file = json!({"path": "lx://temp/abc", "type": "image/png", "size": 3});
        let all: Value = serde_json::from_str(&drop_json(vec![file.clone()], false)).unwrap();
        assert_eq!(all, json!({"files": [file]}));
        let some: Value = serde_json::from_str(&drop_json(Vec::new(), true)).unwrap();
        assert_eq!(some, json!({"files": [], "omitted": ["files"]}));
    }

    #[test]
    fn a_paste_carries_its_files_and_names_what_it_left_out() {
        let file = json!({"path": "lx://temp/abc", "type": "text/plain", "size": 1});
        let request = paste_request("doc", 7, "x", Some("<b>x</b>"), vec![file.clone()], true);
        assert_eq!(
            request,
            json!({
                "op": "paste", "identity": "doc", "token": 7, "text": "x", "plain": false,
                "html": "<b>x</b>", "files": [file], "omitted": ["files"],
            })
        );
        let bare = paste_request("doc", 7, "x", None, Vec::new(), false);
        assert!(bare.get("files").is_none() && bare.get("omitted").is_none());
    }

    #[test]
    fn html_past_its_cap_or_the_request_budget_is_left_out_and_named() {
        let long = "a".repeat(PASTE_HTML_BYTES + 1);
        let request = paste_request("doc", 1, "x", Some(&long), Vec::new(), false);
        assert!(request.get("html").is_none());
        assert_eq!(request["omitted"], json!(["html"]));

        let text = "t".repeat(PASTE_REQUEST_BYTES - PASTE_HTML_BYTES + 1);
        let html = "h".repeat(PASTE_HTML_BYTES);
        let request = paste_request("doc", 1, &text, Some(&html), Vec::new(), true);
        assert!(request.get("html").is_none());
        assert_eq!(request["omitted"], json!(["html", "files"]));
    }
}
