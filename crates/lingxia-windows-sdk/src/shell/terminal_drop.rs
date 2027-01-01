//! Files and text dropped on a terminal. Pages in the window have drop targets of their own.

use std::cell::Cell;
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex, PoisonError};

use windows::Win32::Foundation::{HGLOBAL, HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::{
    CF_HDROP, CF_UNICODETEXT, CLIPBOARD_FORMAT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
    IDropTarget, IDropTarget_Impl, OleInitialize, RegisterDragDrop, ReleaseStgMedium,
    RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::{Ref, Result, implement};

static REGISTERED: LazyLock<Mutex<HashSet<isize>>> = LazyLock::new(Mutex::default);

fn registered() -> std::sync::MutexGuard<'static, HashSet<isize>> {
    REGISTERED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets a window with a terminal take drops. Any thread; again does nothing.
pub(crate) fn accept(window: isize) {
    if !registered().insert(window) {
        return;
    }
    let register = move || {
        let target: IDropTarget = TerminalDropTarget {
            window: HWND(window as *mut _),
            usable: Cell::new(false),
        }
        .into();
        let result = unsafe {
            // Once more is fine on a thread that has it.
            OleInitialize(None).and_then(|()| RegisterDragDrop(HWND(window as *mut _), &target))
        };
        if let Err(error) = result {
            log::warn!("terminals take no drops: {error}");
        }
    };
    if !lingxia_windows_contract::post_to_window_thread(window, Box::new(register)) {
        registered().remove(&window);
    }
}

pub(crate) fn window_destroyed(window: HWND) {
    if registered().remove(&(window.0 as isize)) {
        let _ = unsafe { RevokeDragDrop(window) };
    }
}

#[implement(IDropTarget)]
struct TerminalDropTarget {
    window: HWND,
    /// What is dragged is something to insert.
    usable: Cell<bool>,
}

impl TerminalDropTarget {
    fn panel_at(&self, at: &POINTL) -> Option<(String, (i32, i32))> {
        let mut point = POINT { x: at.x, y: at.y };
        unsafe { ScreenToClient(self.window, &mut point) }
            .ok()
            .ok()?;
        let point = (point.x, point.y);
        Some((
            crate::window_host::terminal_panel_at(self.window, point)?,
            point,
        ))
    }

    fn effect(&self, at: &POINTL) -> DROPEFFECT {
        if self.usable.get() && self.panel_at(at).is_some() {
            DROPEFFECT_COPY
        } else {
            DROPEFFECT_NONE
        }
    }
}

impl IDropTarget_Impl for TerminalDropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let has = |kind| {
            data.as_ref()
                .is_some_and(|data| unsafe { data.QueryGetData(&format(kind)) }.is_ok())
        };
        self.usable.set(has(CF_HDROP) || has(CF_UNICODETEXT));
        unsafe { *effect = self.effect(at) };
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe { *effect = self.effect(at) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe { *effect = DROPEFFECT_NONE };
        let Some((panel, point)) = self.panel_at(at) else {
            return Ok(());
        };
        let Some(data) = data.as_ref() else {
            return Ok(());
        };
        let files = files(data);
        let text = text(data).filter(|_| files.is_empty());
        if text.is_some() || !files.is_empty() {
            unsafe { *effect = DROPEFFECT_COPY };
            super::terminal_panel::insert_dropped(&panel, point, |session| {
                text.unwrap_or_else(|| lingxia_terminal::terminal_quoted_paths(session, &files))
            });
        }
        Ok(())
    }
}

fn format(kind: CLIPBOARD_FORMAT) -> FORMATETC {
    FORMATETC {
        cfFormat: kind.0,
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
        ..Default::default()
    }
}

/// Reads one format of what was dropped.
fn read<T>(
    data: &IDataObject,
    kind: CLIPBOARD_FORMAT,
    take: impl FnOnce(HGLOBAL) -> T,
) -> Option<T> {
    unsafe {
        let mut medium = data.GetData(&format(kind)).ok()?;
        let taken = take(medium.u.hGlobal);
        ReleaseStgMedium(&mut medium);
        Some(taken)
    }
}

fn files(data: &IDataObject) -> Vec<String> {
    let names = read(data, CF_HDROP, |memory| {
        let drop = HDROP(memory.0);
        let count = unsafe { DragQueryFileW(drop, u32::MAX, None) };
        (0..count)
            .map(|index| unsafe {
                let mut name = vec![0; DragQueryFileW(drop, index, None) as usize + 1];
                let length = DragQueryFileW(drop, index, Some(&mut name)) as usize;
                String::from_utf16_lossy(&name[..length])
            })
            .filter(|name| !name.is_empty())
            .collect()
    });
    names.unwrap_or_default()
}

fn text(data: &IDataObject) -> Option<String> {
    let text = read(data, CF_UNICODETEXT, |memory| unsafe {
        let start = GlobalLock(memory).cast::<u16>();
        if start.is_null() {
            return String::new();
        }
        let units = std::slice::from_raw_parts(start, GlobalSize(memory) / 2);
        let end = units.iter().position(|unit| *unit == 0);
        let text = String::from_utf16_lossy(&units[..end.unwrap_or(units.len())]);
        let _ = GlobalUnlock(memory);
        text
    });
    text.filter(|text| !text.is_empty())
}
