//! The terminal panes of a host window for screen readers: the window is a UI Automation root
//! whose children are documents with the text on screen. Panes are painted by the host, so there
//! is no window of their own to ask.
#![allow(non_upper_case_globals)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use lingxia_terminal::ScreenText;
use windows::Win32::Foundation::{E_INVALIDARG, E_NOTIMPL, HWND, LPARAM, LRESULT, POINT, RECT};
use windows::Win32::Foundation::{S_OK, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_R8, VT_UNKNOWN};
use windows::Win32::UI::Accessibility::*;
use windows::core::{BOOL, BSTR, Error, IUnknown, Interface, Ref, Result, implement};

use super::{terminal_grid, terminal_panel};

thread_local! {
    static ROOTS: RefCell<HashMap<isize, IRawElementProviderSimple>> = RefCell::new(HashMap::new());
}

/// Answers `WM_GETOBJECT` for a window that shows a terminal.
pub(crate) fn get_object(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    let window = hwnd.0 as isize;
    if lparam.0 as i32 != UiaRootObjectId || panes(window).is_empty() {
        return None;
    }
    let root = ROOTS.with(|roots| {
        roots
            .borrow_mut()
            .entry(window)
            .or_insert_with(|| Window(window).into())
            .clone()
    });
    // SAFETY: answers the message being handled with a live provider.
    Some(unsafe { UiaReturnRawElementProvider(hwnd, wparam, lparam, &root) })
}

pub(crate) fn window_destroyed(hwnd: HWND) {
    let root = ROOTS.with(|roots| roots.borrow_mut().remove(&(hwnd.0 as isize)));
    if let Some(root) = root {
        // SAFETY: plain UIA calls on this thread's window.
        unsafe {
            let _ = UiaReturnRawElementProvider(hwnd, WPARAM(0), LPARAM(0), None);
            let _ = UiaDisconnectProvider(&root);
        }
    }
}

/// Tells screen readers that a pane's text or cursor changed.
pub(super) fn text_changed(hwnd: isize, session: u64) {
    raise(hwnd, session, UIA_Text_TextChangedEventId);
    raise(hwnd, session, UIA_Text_TextSelectionChangedEventId);
}

pub(super) fn focus_changed(hwnd: isize, session: u64) {
    raise(hwnd, session, UIA_AutomationFocusChangedEventId);
}

fn raise(hwnd: isize, session: u64, event: UIA_EVENT_ID) {
    // SAFETY: a query, and an event for a provider of our own.
    unsafe {
        if UiaClientsAreListening().as_bool() {
            let pane: IRawElementProviderSimple = Pane { hwnd, session }.into();
            let _ = UiaRaiseAutomationEvent(&pane, event);
        }
    }
}

fn panes(hwnd: isize) -> Vec<(String, terminal_panel::PaneFrame)> {
    terminal_panel::panel_ids()
        .into_iter()
        .filter(|panel| terminal_grid::panel_window(panel) == Some(hwnd))
        .filter(|panel| crate::window_host::is_panel_visible(panel))
        .filter_map(|panel| Some((terminal_grid::panel_body_rect(&panel)?, panel)))
        .flat_map(|(body, panel)| {
            terminal_panel::active_pane_frames(&panel, body)
                .into_iter()
                .map(move |frame| (panel.clone(), frame))
        })
        .collect()
}

/// UIA's way to say "there is none" without an error.
fn none<T>() -> Result<T> {
    Err(Error::from_hresult(S_OK))
}

fn gone() -> Error {
    Error::from_hresult(windows::core::HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}

fn to_screen(hwnd: isize, rect: RECT) -> UiaRect {
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    // SAFETY: maps a point of our own window.
    let _ = unsafe { ClientToScreen(HWND(hwnd as *mut _), &mut origin) };
    UiaRect {
        left: f64::from(origin.x),
        top: f64::from(origin.y),
        width: f64::from((rect.right - rect.left).max(0)),
        height: f64::from((rect.bottom - rect.top).max(0)),
    }
}

#[implement(
    IRawElementProviderSimple,
    IRawElementProviderFragment,
    IRawElementProviderFragmentRoot
)]
struct Window(isize);

impl IRawElementProviderSimple_Impl for Window_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, _pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        none()
    }

    fn GetPropertyValue(&self, _property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        // The window itself answers.
        Ok(VARIANT::default())
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        // SAFETY: our own window.
        unsafe { UiaHostProviderFromHwnd(HWND(self.0 as *mut _)) }
    }
}

impl IRawElementProviderFragment_Impl for Window_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let panes = panes(self.0);
        let pane = match direction {
            NavigateDirection_FirstChild => panes.first(),
            NavigateDirection_LastChild => panes.last(),
            _ => None,
        };
        match pane {
            Some((_, frame)) => Ok(Pane::new(self.0, frame.session_id).into()),
            None => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(UiaRect::default())
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Window(self.0).into())
    }
}

impl IRawElementProviderFragmentRoot_Impl for Window_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let mut point = POINT {
            x: x.round() as i32,
            y: y.round() as i32,
        };
        // SAFETY: maps a point of our own window.
        let _ = unsafe { ScreenToClient(HWND(self.0 as *mut _), &mut point) };
        let hit = panes(self.0).into_iter().find(|(_, frame)| {
            let rect = frame.rect;
            (rect.left..rect.right).contains(&point.x) && (rect.top..rect.bottom).contains(&point.y)
        });
        match hit {
            Some((_, frame)) => Ok(Pane::new(self.0, frame.session_id).into()),
            None => none(),
        }
    }

    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let focused = panes(self.0)
            .into_iter()
            .find(|(_, frame)| lingxia_terminal::terminal_is_focused(frame.session_id));
        match focused {
            Some((_, frame)) => Ok(Pane::new(self.0, frame.session_id).into()),
            None => none(),
        }
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, ITextProvider2)]
struct Pane {
    hwnd: isize,
    session: u64,
}

impl Pane {
    fn new(hwnd: isize, session: u64) -> Self {
        Self { hwnd, session }
    }

    fn rect(&self) -> Result<RECT> {
        panes(self.hwnd)
            .into_iter()
            .find(|(_, frame)| frame.session_id == self.session)
            .map(|(_, frame)| frame.rect)
            .ok_or_else(gone)
    }

    fn document(&self) -> Result<Arc<Document>> {
        let screen = lingxia_terminal::terminal_screen_text(self.session).ok_or_else(gone)?;
        Ok(Arc::new(Document::new(self.hwnd, self.session, &screen)))
    }

    fn caret(&self) -> Result<ITextRangeProvider> {
        let document = self.document()?;
        let caret = document.caret;
        Ok(Range::new(document, caret, caret).into())
    }
}

impl IRawElementProviderSimple_Impl for Pane_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider)
    }

    fn GetPatternProvider(&self, pattern: UIA_PATTERN_ID) -> Result<IUnknown> {
        if pattern == UIA_TextPatternId || pattern == UIA_TextPattern2Id {
            let provider: ITextProvider2 = Pane::new(self.hwnd, self.session).into();
            return provider.cast();
        }
        none()
    }

    fn GetPropertyValue(&self, property: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match property {
            UIA_ControlTypePropertyId => VARIANT::from(UIA_DocumentControlTypeId.0),
            UIA_NamePropertyId => {
                let label = lingxia_logic::i18n::t(lingxia_logic::I18nKey::TerminalLabel);
                VARIANT::from(BSTR::from(label.as_str()))
            }
            UIA_FrameworkIdPropertyId => VARIANT::from(BSTR::from("LingXia")),
            UIA_AutomationIdPropertyId => {
                VARIANT::from(BSTR::from(format!("terminal-{}", self.session)))
            }
            UIA_IsKeyboardFocusablePropertyId
            | UIA_IsEnabledPropertyId
            | UIA_IsControlElementPropertyId
            | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_HasKeyboardFocusPropertyId => {
                VARIANT::from(lingxia_terminal::terminal_is_focused(self.session))
            }
            UIA_IsOffscreenPropertyId => VARIANT::from(self.rect().is_err()),
            _ => VARIANT::default(),
        })
    }

    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        none()
    }
}

impl IRawElementProviderFragment_Impl for Pane_Impl {
    fn Navigate(&self, direction: NavigateDirection) -> Result<IRawElementProviderFragment> {
        if direction == NavigateDirection_Parent {
            return Ok(Window(self.hwnd).into());
        }
        let panes = panes(self.hwnd);
        let at = panes
            .iter()
            .position(|(_, frame)| frame.session_id == self.session);
        let sibling = match direction {
            NavigateDirection_NextSibling => at.map(|at| at + 1),
            NavigateDirection_PreviousSibling => at.and_then(|at| at.checked_sub(1)),
            _ => None,
        };
        match sibling.and_then(|at| panes.get(at)) {
            Some((_, frame)) => Ok(Pane::new(self.hwnd, frame.session_id).into()),
            None => none(),
        }
    }

    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        array(
            VT_I4,
            &[UiaAppendRuntimeId as i32, self.session as i32],
            |id| std::ptr::from_ref(id).cast(),
        )
    }

    fn BoundingRectangle(&self) -> Result<UiaRect> {
        Ok(to_screen(self.hwnd, self.rect()?))
    }

    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }

    fn SetFocus(&self) -> Result<()> {
        let panel = panes(self.hwnd)
            .into_iter()
            .find(|(_, frame)| frame.session_id == self.session);
        let (panel, _) = panel.ok_or_else(gone)?;
        terminal_panel::focus_pane(&panel, self.session);
        // The search field has a window of its own.
        crate::window_host::focus_host_window(HWND(self.hwnd as *mut _));
        Ok(())
    }

    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Window(self.hwnd).into())
    }
}

impl ITextProvider_Impl for Pane_Impl {
    fn GetSelection(&self) -> Result<*mut SAFEARRAY> {
        ranges(self.caret()?)
    }

    fn GetVisibleRanges(&self) -> Result<*mut SAFEARRAY> {
        ranges(self.DocumentRange()?)
    }

    fn RangeFromChild(&self, _: Ref<IRawElementProviderSimple>) -> Result<ITextRangeProvider> {
        Err(E_INVALIDARG.into())
    }

    fn RangeFromPoint(&self, point: &UiaPoint) -> Result<ITextRangeProvider> {
        let document = self.document()?;
        let rect = to_screen(self.hwnd, self.rect()?);
        let (width, height) = document.cell;
        let padding = f64::from(terminal_grid::grid_padding());
        let cell = |at: f64, from: f64, size: i32| {
            (((at - from - padding) / f64::from(size.max(1))).max(0.0)) as i32
        };
        let index = document.index(
            cell(point.y, rect.top, height),
            cell(point.x, rect.left, width) as u16,
        );
        Ok(Range::new(document, index, index).into())
    }

    fn DocumentRange(&self) -> Result<ITextRangeProvider> {
        let document = self.document()?;
        let end = document.text.len();
        Ok(Range::new(document, 0, end).into())
    }

    fn SupportedTextSelection(&self) -> Result<SupportedTextSelection> {
        Ok(SupportedTextSelection_None)
    }
}

impl ITextProvider2_Impl for Pane_Impl {
    fn RangeFromAnnotation(&self, _: Ref<IRawElementProviderSimple>) -> Result<ITextRangeProvider> {
        Err(E_NOTIMPL.into())
    }

    fn GetCaretRange(&self, active: *mut BOOL) -> Result<ITextRangeProvider> {
        if !active.is_null() {
            // SAFETY: an out-parameter of the caller.
            unsafe { *active = lingxia_terminal::terminal_is_focused(self.session).into() };
        }
        self.caret()
    }
}

/// A vector UIA takes ownership of.
fn array<T>(
    kind: windows::Win32::System::Variant::VARENUM,
    values: &[T],
    pointer: impl Fn(&T) -> *const core::ffi::c_void,
) -> Result<*mut SAFEARRAY> {
    // SAFETY: a new vector of `kind`, filled within its length.
    unsafe {
        let array = SafeArrayCreateVector(kind, 0, values.len() as u32);
        if array.is_null() {
            return Err(windows::Win32::Foundation::E_OUTOFMEMORY.into());
        }
        for (index, value) in values.iter().enumerate() {
            SafeArrayPutElement(array, &(index as i32), pointer(value))?;
        }
        Ok(array)
    }
}

fn ranges(range: ITextRangeProvider) -> Result<*mut SAFEARRAY> {
    array(VT_UNKNOWN, &[range], |range| range.as_raw())
}

/// The text on screen when a client asked. Offsets count UTF-16 units.
struct Document {
    hwnd: isize,
    session: u64,
    text: Vec<u16>,
    /// Where each row starts, and the grid column of each of its units.
    rows: Vec<(usize, Vec<u16>)>,
    caret: usize,
    cell: (i32, i32),
}

impl Document {
    fn new(hwnd: isize, session: u64, screen: &ScreenText) -> Self {
        let mut text = Vec::new();
        let mut rows = Vec::with_capacity(screen.rows.len());
        for row in &screen.rows {
            if !rows.is_empty() {
                text.push(u16::from(b'\n'));
            }
            rows.push((text.len(), row.columns.clone()));
            text.extend(row.text.encode_utf16());
        }
        let mut document = Self {
            hwnd,
            session,
            text,
            rows,
            caret: 0,
            cell: terminal_grid::cell_size(session).unwrap_or((1, 1)),
        };
        document.caret = document.index(screen.cursor_row, screen.cursor_column);
        document
    }

    /// The text at a cell; the end of its row for a blank one behind the text.
    fn index(&self, row: i32, column: u16) -> usize {
        let Some((start, columns)) = usize::try_from(row).ok().and_then(|row| self.rows.get(row))
        else {
            return if row < 0 { 0 } else { self.text.len() };
        };
        start + columns.partition_point(|at| *at < column)
    }

    fn row_of(&self, index: usize) -> usize {
        self.rows
            .partition_point(|(start, _)| *start <= index)
            .saturating_sub(1)
    }

    /// The rows of a range, each with its columns.
    fn spans(&self, start: usize, end: usize) -> Vec<(usize, u16, u16)> {
        let last = self.row_of(end.saturating_sub(1).max(start));
        (self.row_of(start)..=last)
            .filter_map(|row| {
                let (from, columns) = self.rows.get(row)?;
                let first = *columns.get(start.saturating_sub(*from))?;
                let units = end.saturating_sub(*from).min(columns.len());
                let last = *columns.get(units.checked_sub(1)?)?;
                (last >= first).then_some((row, first, last + 1))
            })
            .collect()
    }
}

/// Where the units of a text start. A unit terminals do not have counts as the next larger one.
fn unit_starts(text: &[u16], unit: TextUnit) -> Vec<usize> {
    let newline = u16::from(b'\n');
    let blank = |at: u16| at == newline || at == u16::from(b' ') || at == u16::from(b'\t');
    (0..text.len().max(1))
        .filter(|&at| {
            let Some(before) = at.checked_sub(1).map(|before| text[before]) else {
                return true;
            };
            match unit {
                TextUnit_Character => !(0xdc00..0xe000).contains(&text[at]),
                TextUnit_Format | TextUnit_Word => {
                    before == newline || (blank(before) && !blank(text[at]))
                }
                TextUnit_Line | TextUnit_Paragraph => before == newline,
                _ => false,
            }
        })
        .collect()
}

/// Moves by up to `count` units and returns how far it came.
fn moved(starts: &[usize], end: usize, at: usize, count: i32) -> (usize, i32) {
    let mut stops = starts.to_vec();
    if stops.last() != Some(&end) {
        stops.push(end);
    }
    let steps = count.unsigned_abs() as usize;
    if count >= 0 {
        let first = stops.partition_point(|stop| *stop <= at);
        let steps = steps.min(stops.len() - first);
        let to = steps.checked_sub(1).map_or(at, |step| stops[first + step]);
        (to, steps as i32)
    } else {
        let first = stops.partition_point(|stop| *stop < at);
        let steps = steps.min(first);
        let to = if steps == 0 { at } else { stops[first - steps] };
        (to, -(steps as i32))
    }
}

#[implement(ITextRangeProvider)]
struct Range {
    document: Arc<Document>,
    /// Start and end.
    ends: Mutex<(usize, usize)>,
}

impl Range {
    fn new(document: Arc<Document>, start: usize, end: usize) -> Self {
        Self {
            document,
            ends: Mutex::new((start, end)),
        }
    }

    fn ends(&self) -> (usize, usize) {
        // Rows may have gone since the other range was made.
        let (start, end) = *self.ends.lock().unwrap_or_else(PoisonError::into_inner);
        let length = self.document.text.len();
        (start.min(length), end.min(length))
    }

    fn set(&self, start: usize, end: usize) {
        *self.ends.lock().unwrap_or_else(PoisonError::into_inner) = (start, end);
    }

    fn end(&self, endpoint: TextPatternRangeEndpoint) -> usize {
        let (start, end) = self.ends();
        if endpoint == TextPatternRangeEndpoint_Start {
            start
        } else {
            end
        }
    }

    /// Takes the other end along if this one passes it.
    fn set_end(&self, endpoint: TextPatternRangeEndpoint, to: usize) {
        let (start, end) = self.ends();
        if endpoint == TextPatternRangeEndpoint_Start {
            self.set(to, end.max(to));
        } else {
            self.set(start.min(to), to);
        }
    }

    fn expand(&self, starts: &[usize], at: usize) {
        let next = starts.partition_point(|start| *start <= at);
        let end = starts.get(next).copied();
        self.set(
            starts[next.saturating_sub(1)],
            end.unwrap_or(self.document.text.len()),
        );
    }
}

impl ITextRangeProvider_Impl for Range_Impl {
    fn Clone(&self) -> Result<ITextRangeProvider> {
        let (start, end) = self.ends();
        Ok(Range::new(Arc::clone(&self.document), start, end).into())
    }

    fn Compare(&self, range: Ref<ITextRangeProvider>) -> Result<BOOL> {
        let other = range.ok()?.cast_object_ref::<Range>()?;
        Ok((self.document.session == other.document.session && self.ends() == other.ends()).into())
    }

    fn CompareEndpoints(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: Ref<ITextRangeProvider>,
        target: TextPatternRangeEndpoint,
    ) -> Result<i32> {
        let other = range.ok()?.cast_object_ref::<Range>()?;
        Ok(self.end(endpoint) as i32 - other.end(target) as i32)
    }

    fn ExpandToEnclosingUnit(&self, unit: TextUnit) -> Result<()> {
        self.expand(&unit_starts(&self.document.text, unit), self.ends().0);
        Ok(())
    }

    fn FindAttribute(
        &self,
        _: UIA_TEXTATTRIBUTE_ID,
        _: &VARIANT,
        _: BOOL,
    ) -> Result<ITextRangeProvider> {
        none()
    }

    fn FindText(&self, text: &BSTR, backward: BOOL, ignore: BOOL) -> Result<ITextRangeProvider> {
        let (start, end) = self.ends();
        // One unit stays one unit, so that places in the text stay right.
        let fold = |unit: &u16| match char::from_u32(u32::from(*unit)) {
            Some(ch) if ignore.as_bool() => {
                let mut lower = ch.to_lowercase();
                match (lower.next(), lower.next()) {
                    (Some(lower), None) => u16::try_from(u32::from(lower)).unwrap_or(*unit),
                    _ => *unit,
                }
            }
            _ => *unit,
        };
        let wanted: Vec<u16> = text.iter().map(fold).collect();
        let within: Vec<u16> = self.document.text[start..end].iter().map(fold).collect();
        if wanted.is_empty() || wanted.len() > within.len() {
            return none();
        }
        let mut found = within.windows(wanted.len());
        let at = if backward.as_bool() {
            found.rposition(|units| units == wanted)
        } else {
            found.position(|units| units == wanted)
        };
        match at {
            Some(at) => {
                let at = start + at;
                Ok(Range::new(Arc::clone(&self.document), at, at + wanted.len()).into())
            }
            None => none(),
        }
    }

    fn GetAttributeValue(&self, attribute: UIA_TEXTATTRIBUTE_ID) -> Result<VARIANT> {
        if attribute == UIA_IsReadOnlyAttributeId {
            return Ok(VARIANT::from(true));
        }
        // SAFETY: a value UIA keeps for the life of the process.
        unsafe { UiaGetReservedNotSupportedValue() }.map(VARIANT::from)
    }

    fn GetBoundingRectangles(&self) -> Result<*mut SAFEARRAY> {
        let document = &self.document;
        let pane = Pane::new(document.hwnd, document.session).rect()?;
        let (width, height) = document.cell;
        let padding = terminal_grid::grid_padding();
        let (start, end) = self.ends();
        let mut sides = Vec::new();
        for (row, first, last) in document.spans(start, end) {
            let top = pane.top + padding + row as i32 * height;
            let rect = to_screen(
                document.hwnd,
                RECT {
                    left: pane.left + padding + i32::from(first) * width,
                    top,
                    right: pane.left + padding + i32::from(last) * width,
                    bottom: top + height,
                },
            );
            sides.extend([rect.left, rect.top, rect.width, rect.height]);
        }
        array(VT_R8, &sides, |side| std::ptr::from_ref(side).cast())
    }

    fn GetEnclosingElement(&self) -> Result<IRawElementProviderSimple> {
        Ok(Pane::new(self.document.hwnd, self.document.session).into())
    }

    fn GetText(&self, limit: i32) -> Result<BSTR> {
        let (start, end) = self.ends();
        let end = usize::try_from(limit).map_or(end, |limit| end.min(start + limit));
        Ok(BSTR::from_wide(&self.document.text[start..end]))
    }

    fn Move(&self, unit: TextUnit, count: i32) -> Result<i32> {
        let (start, end) = self.ends();
        let starts = unit_starts(&self.document.text, unit);
        if start == end {
            let (to, steps) = moved(&starts, self.document.text.len(), start, count);
            self.set(to, to);
            return Ok(steps);
        }
        self.expand(&starts, start);
        // The last unit is the furthest a range with text can go.
        let last = starts[starts.len() - 1];
        let (to, steps) = moved(&starts, last, self.ends().0, count);
        self.expand(&starts, to);
        Ok(steps)
    }

    fn MoveEndpointByUnit(
        &self,
        endpoint: TextPatternRangeEndpoint,
        unit: TextUnit,
        count: i32,
    ) -> Result<i32> {
        let starts = unit_starts(&self.document.text, unit);
        let from = self.end(endpoint);
        let (to, steps) = moved(&starts, self.document.text.len(), from, count);
        self.set_end(endpoint, to);
        Ok(steps)
    }

    fn MoveEndpointByRange(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: Ref<ITextRangeProvider>,
        target: TextPatternRangeEndpoint,
    ) -> Result<()> {
        let other = range.ok()?.cast_object_ref::<Range>()?;
        self.set_end(endpoint, other.end(target).min(self.document.text.len()));
        Ok(())
    }

    fn Select(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn AddToSelection(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn RemoveFromSelection(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ScrollIntoView(&self, _: BOOL) -> Result<()> {
        Ok(())
    }

    fn GetChildren(&self) -> Result<*mut SAFEARRAY> {
        array::<i32>(VT_UNKNOWN, &[], |_| std::ptr::null())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(value: &str) -> Vec<u16> {
        value.encode_utf16().collect()
    }

    #[test]
    fn units_start_where_a_reader_expects_them() {
        let screen = text("ls  -a\nab");
        assert_eq!(unit_starts(&screen, TextUnit_Word), [0, 4, 7]);
        assert_eq!(unit_starts(&screen, TextUnit_Line), [0, 7]);
        assert_eq!(unit_starts(&screen, TextUnit_Page), [0]);
        assert_eq!(unit_starts(&text("a😀b"), TextUnit_Character), [0, 1, 3]);
        assert_eq!(unit_starts(&[], TextUnit_Line), [0]);
    }

    #[test]
    fn moving_stops_at_the_ends() {
        let starts = [0, 4, 7];
        assert_eq!(moved(&starts, 9, 0, 2), (7, 2));
        assert_eq!(moved(&starts, 9, 0, 9), (9, 3));
        assert_eq!(moved(&starts, 9, 5, -1), (4, -1));
        assert_eq!(moved(&starts, 9, 5, -9), (0, -2));
        assert_eq!(moved(&starts, 9, 0, -1), (0, 0));
    }

    #[test]
    fn a_range_knows_its_cells() {
        let screen = ScreenText {
            rows: vec![
                lingxia_terminal::ScreenRow {
                    text: "中a".into(),
                    columns: vec![0, 2],
                },
                lingxia_terminal::ScreenRow::default(),
                lingxia_terminal::ScreenRow {
                    text: "bc".into(),
                    columns: vec![0, 1],
                },
            ],
            cursor_row: 2,
            cursor_column: 2,
        };
        let document = Document::new(0, 0, &screen);
        assert_eq!(document.caret, document.text.len());
        assert_eq!(document.spans(1, 5), [(0, 2, 3), (2, 0, 1)]);
    }
}
