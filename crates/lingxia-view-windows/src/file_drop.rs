//! Files dragged from the desktop onto a page window, through an OLE drop target: the `onDrop`
//! element under the drag takes them as copies in the page's lxapp temp storage.
use crate::transfer::{self, Source};
use std::cell::Cell;
use windows::Win32::Foundation::{HWND, POINT, POINTL, S_OK};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl,
    OleInitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::core::{Ref, Result, implement};

thread_local! {
    /// Whether this thread joined OLE, which drag and drop needs; once per thread.
    static OLE: bool = {
        // SAFETY: no arguments; a thread already in a multithreaded apartment refuses.
        unsafe { OleInitialize(None) }
            .inspect_err(|error| log::warn!(target: "lingxia_view", "file drops off: {error}"))
            .is_ok()
    };
}

/// Makes the page window `hwnd` a drop target. On the page's thread.
pub(crate) fn register(hwnd: isize) {
    if !OLE.with(|joined| *joined) {
        return;
    }
    let target: IDropTarget = Target {
        hwnd,
        files: Cell::new(false),
    }
    .into();
    // SAFETY: this thread's window, in an OLE apartment; OLE holds the target until revoked.
    if let Err(error) = unsafe { RegisterDragDrop(HWND(hwnd as *mut _), &target) } {
        log::warn!(target: "lingxia_view", "file drops off: {error}");
    }
}

/// The page window is going: OLE lets go of its drop target.
pub(crate) fn revoke(hwnd: HWND) {
    // SAFETY: a window of this thread; revoking one never registered fails harmlessly.
    let _ = unsafe { RevokeDragDrop(hwnd) };
}

fn hdrop() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn has_files(data: Option<&IDataObject>) -> bool {
    // SAFETY: a query on a live data object; S_FALSE also means no.
    data.is_some_and(|data| unsafe { data.QueryGetData(&hdrop()) } == S_OK)
}

fn paths(data: Option<&IDataObject>) -> Vec<std::path::PathBuf> {
    let Some(data) = data else {
        return Vec::new();
    };
    // SAFETY: the medium is read while held, then released once.
    unsafe {
        let Ok(mut medium) = data.GetData(&hdrop()) else {
            return Vec::new();
        };
        let paths = if medium.tymed == TYMED_HGLOBAL.0 as u32 {
            transfer::global_paths(medium.u.hGlobal)
        } else {
            Vec::new()
        };
        ReleaseStgMedium(&mut medium);
        paths
    }
}

fn set(effect: *mut DROPEFFECT, value: DROPEFFECT) {
    if !effect.is_null() {
        // SAFETY: OLE passes a writable effect for the call.
        unsafe { *effect = value };
    }
}

#[implement(IDropTarget)]
struct Target {
    hwnd: isize,
    /// The drag carries files; `DragOver` gets no data object to ask.
    files: Cell<bool>,
}

impl Target {
    fn page(&self) -> Option<std::rc::Rc<crate::Page>> {
        crate::view::page_in_callback(self.hwnd, "file drop")
    }

    /// A screen point as the page's device pixels.
    fn at(&self, page: &crate::Page, pt: &POINTL) -> [f32; 2] {
        let mut point = POINT { x: pt.x, y: pt.y };
        // SAFETY: maps a screen point into this thread's window.
        let _ = unsafe { ScreenToClient(HWND(self.hwnd as *mut _), &mut point) };
        let (x, y) = page.page_pixels((point.x as f32, point.y as f32));
        [x, y]
    }

    /// Moves the drag to `pt`; true when an `onDrop` element there takes files.
    fn drag(&self, pt: &POINTL, effect: *mut DROPEFFECT) -> bool {
        let Some(page) = self.page() else {
            set(effect, DROPEFFECT_NONE);
            return false;
        };
        let host = page.host();
        let point = (self.files.get() && !host.input_blocked()).then(|| self.at(&page, pt));
        // Blocked mid-drag, `None` makes the target it lit stop looking like one.
        let accepted = host.file_drag(point);
        set(
            effect,
            if accepted {
                DROPEFFECT_COPY
            } else {
                DROPEFFECT_NONE
            },
        );
        accepted
    }

    fn leave(&self) {
        self.files.set(false);
        if let Some(page) = self.page() {
            page.host().file_drag(None);
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.files.set(has_files(data.as_ref()));
        self.drag(pt, effect);
        Ok(())
    }

    fn DragOver(
        &self,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.drag(pt, effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.leave();
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _keys: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let paths = if self.drag(pt, effect) {
            paths(data.as_ref())
        } else {
            Vec::new()
        };
        let page = self.page();
        let (Some(page), false) = (page, paths.is_empty()) else {
            set(effect, DROPEFFECT_NONE);
            self.leave();
            return Ok(());
        };
        self.files.set(false);
        let at = self.at(&page, pt);
        let sources = paths.into_iter().map(Source::File).collect();
        // The target keeps its drag-over look until the copies exist and the drop lands.
        let started = transfer::copy(
            page.host().adapter(),
            sources,
            move |host, files, omitted| {
                if let Err(error) = host.file_drop(at, &transfer::drop_json(files, omitted)) {
                    log::warn!(target: "lingxia_view", "file drop: {error}");
                }
            },
        );
        if !started {
            set(effect, DROPEFFECT_NONE);
            page.host().file_drag(None);
        }
        Ok(())
    }
}
