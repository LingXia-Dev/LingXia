//! Swift marshalling for GPU pages. Rust owns each page's `ViewHost`; Swift
//! owns its `GpuPageView` and reports measurements to it by token.
use crate::gpu_page::{self, AutomationReply, Creation, NativeFactory, NativePage, Token};
use lingxia_view_apple::lingxia_view::interaction::view::WheelPhase;
use lxapp::{GpuViewGeneration, PageInstance};

#[swift_bridge::bridge]
mod bridge {
    // The page behind a GPU view, for host chrome that acts on it (pull to refresh).
    #[swift_bridge(swift_repr = "struct")]
    struct GpuPageInfo {
        app_id: String,
        path: String,
        webtag: String,
        page_instance_id: String,
    }

    extern "Rust" {
        #[swift_bridge(swift_name = "gpuPageSelectionLens")]
        fn gpu_page_selection_lens(token: i64, x: f32, y: f32, width: f32, height: f32);

        // The view's size, scale and surroundings after layout; device pixels.
        #[swift_bridge(swift_name = "gpuPageMeasured")]
        fn gpu_page_measured(
            token: i64,
            width: u32,
            height: u32,
            scale: f32,
            dark: bool,
            inset_top: f32,
            inset_right: f32,
            inset_bottom: f32,
            inset_left: f32,
            chrome_top: f32,
            chrome_bottom: f32,
            keyboard: f32,
            locale: &str,
            reduce_motion: bool,
            high_contrast: bool,
            // `[authored, shown]` font sizes flattened; empty when the system has no text size.
            text_scale: Vec<f32>,
            // The user's clock (`h12`/`h23`), IANA time zone and first weekday (1 = Sunday), from the system settings.
            hour_cycle: &str,
            first_weekday: u8,
            time_zone: &str,
            // The bottom tab bar's `[x, y, width, height, radius]` as laid out; empty without one.
            tab_bar: Vec<f32>,
        );

        // Pixels per point the view is shown at when it is not `scale` (a simulated device on
        // the Mac's screen), 0 when it is; frames draw at it, screenshots stay device pixels.
        #[swift_bridge(swift_name = "gpuPageRaster")]
        fn gpu_page_raster(token: i64, scale: f32);

        // Page-local simulated fold hinge JSON for Runner foldable postures; empty string clears it.
        #[swift_bridge(swift_name = "gpuPageSetSimulatedHinge")]
        fn gpu_page_set_simulated_hinge(token: i64, hinge_json: &str);

        // The hardware of the device the Runner shows the page in, which its glass is judged by;
        // empty for this computer. Only a dev build listens.
        #[swift_bridge(swift_name = "gpuPageSetSimulatedDevice")]
        fn gpu_page_set_simulated_device(token: i64, device_json: &str);

        #[swift_bridge(swift_name = "gpuPageSetReduceTransparency")]
        fn gpu_page_set_reduce_transparency(enabled: bool);

        #[swift_bridge(swift_name = "gpuPageSetVisible")]
        fn gpu_page_set_visible(token: i64, visible: bool);

        // While the top layer is open, draw the host's bar at `edge` (0 top, 1 bottom) under
        // it: premultiplied RGBA8, valid only for this call, placed at `x, y, w, h` in device
        // pixels. Returns the generation a presented frame reports once it shows the bar.
        #[swift_bridge(swift_name = "gpuPageChromeSnapshot")]
        fn gpu_page_chrome_snapshot(
            token: i64,
            edge: u8,
            pixels: usize,
            length: usize,
            width: u32,
            height: u32,
            x: f32,
            y: f32,
            w: f32,
            h: f32,
        ) -> u64;

        // The host shows its bars again before the top layer closed.
        #[swift_bridge(swift_name = "gpuPageDeclineChromeSnapshot")]
        fn gpu_page_decline_chrome_snapshot(token: i64);

        // The window became occluded, minimized or hidden, or came back.
        #[swift_bridge(swift_name = "gpuPageWindowVisible")]
        fn gpu_page_window_visible(token: i64, visible: bool);

        // Bind the view's CAMetalLayer to a Metal presenter; device pixels.
        #[swift_bridge(swift_name = "gpuPageAttach")]
        fn gpu_page_attach(token: i64, view: usize, width: u32, height: u32);

        // The view left its window or the app went to the background.
        #[swift_bridge(swift_name = "gpuPageSuspend")]
        fn gpu_page_suspend(token: i64);

        // Hidden but kept: drop what a redraw rebuilds; the layer keeps its surface, parked.
        #[swift_bridge(swift_name = "gpuPageTrim")]
        fn gpu_page_trim(token: i64);

        // The view shows its snapshot of the last frame over the layer: the next frame
        // presented at its size calls `GpuPages.uncover`.
        #[swift_bridge(swift_name = "gpuPageCover")]
        fn gpu_page_cover(token: i64);

        // Show the page in place of the one on screen once it presents a frame that is not
        // busy (a first visit waits out a skeleton briefly): `GpuPages.revealed` says when.
        // `surface_holds_frame`: the layer still shows a frame this page presented.
        #[swift_bridge(swift_name = "gpuPageReveal")]
        fn gpu_page_reveal(token: i64, surface_holds_frame: bool);

        // A panel can order in on a held frame, before the window can present a drawable.
        #[swift_bridge(swift_name = "gpuPageWatchFrame")]
        fn gpu_page_watch_frame(token: i64, watch: bool) -> bool;

        // The newest frame for a host screenshot: width and height as
        // little-endian u32, then RGBA rows; empty when no frame is held.
        #[swift_bridge(swift_name = "gpuPageReadback")]
        fn gpu_page_readback(token: i64) -> Vec<u8>;

        // A pointer in device pixels: phase 0 down, 1 move, 2 up, 3 cancel; `id` stable from
        // its down to its up; kind 0 touch, 1 pen, 2 mouse; `pressure` negative when none;
        // modifiers 1 shift, 2 alt, 4 meta, 8 ctrl; velocity in px/s on release; `age_ms` how
        // long ago the platform saw it (negative when unknown). True when the page consumed it.
        #[swift_bridge(swift_name = "gpuPagePointer")]
        fn gpu_page_pointer(
            token: i64,
            phase: u8,
            id: u64,
            kind: u8,
            middle: bool,
            x: f32,
            y: f32,
            pressure: f32,
            modifiers: u8,
            slop: f32,
            velocity_x: f32,
            velocity_y: f32,
            min_fling: f32,
            age_ms: f64,
        ) -> bool;

        // A wheel or trackpad scroll in device pixels (notches when not precise), positive
        // toward the end of the axis; phase 0 discrete, 1 began, 2 changed, 3 ended, 4 momentum.
        #[swift_bridge(swift_name = "gpuPageWheel")]
        fn gpu_page_wheel(
            token: i64,
            x: f32,
            y: f32,
            dx: f32,
            dy: f32,
            precise: bool,
            phase: u8,
            modifiers: u8,
        ) -> bool;

        // A trackpad pinch at a device-pixel point: `scale` the factor since the previous
        // event; phase codes as the wheel's (1 began, 2 changed, 3 ended).
        #[swift_bridge(swift_name = "gpuPageMagnify")]
        fn gpu_page_magnify(token: i64, x: f32, y: f32, scale: f32, phase: u8) -> bool;

        // A hardware key while no editor has focus: 0 tab, 1 up, 2 down, 3 left, 4 right,
        // 5 home, 6 end, 7 activate, 8 escape. False leaves it to the platform (Tab leaves the
        // page).
        #[swift_bridge(swift_name = "gpuPageKey")]
        fn gpu_page_key(token: i64, key: i64, shift: bool, repeating: bool) -> bool;

        // Physical Space: 0 down, 1 up, 2 interrupted; 3 asks whether the focused editor lists it.
        #[swift_bridge(swift_name = "gpuPageHeldSpace")]
        fn gpu_page_held_space(token: i64, phase: u8, repeating: bool, modifiers: u8) -> bool;

        // A hardware key while an editor has focus, offered before the editor and its input
        // method; true when the editor's `keys`, a page key command or an open overlay took it.
        #[swift_bridge(swift_name = "gpuPageEditorKey")]
        fn gpu_page_editor_key(token: i64, key: i64, repeating: bool) -> bool;

        // Whether the page's `useKeyCommand` binds the key now, for a menu entry to gray without it.
        #[swift_bridge(swift_name = "gpuPageBindsKey")]
        fn gpu_page_binds_key(token: i64, key: i64) -> bool;

        // Keyboard focus moved into the page (`entered`, `backward` when by Shift-Tab) or out.
        #[swift_bridge(swift_name = "gpuPageFocus")]
        fn gpu_page_focus(token: i64, entered: bool, backward: bool);

        // The window gained or lost input focus.
        #[swift_bridge(swift_name = "gpuPageWindowFocus")]
        fn gpu_page_window_focus(token: i64, focused: bool);

        // After a session failure the page takes no input, platform gestures included.
        #[swift_bridge(swift_name = "gpuPageInputBlocked")]
        fn gpu_page_input_blocked(token: i64) -> bool;

        // Select All with no editor focused: every selectable text in the static selection's
        // dialog, popover or page. False when there is no static selection.
        #[swift_bridge(swift_name = "gpuPageSelectAllText")]
        fn gpu_page_select_all_text(token: i64) -> bool;

        // An input-method protocol request (a generated `GpuFrameInputRequestMessage`); its
        // reply arrives through `GpuPages.inputReply` with `reply`, unless it went stale.
        #[swift_bridge(swift_name = "gpuPageInput")]
        fn gpu_page_input(token: i64, request: &str, reply: u64);

        // The connected editor's text, UTF-16 selection and composition (-1 when none), for
        // the caret blink; `connected` false when no editor is focused.
        #[swift_bridge(swift_name = "gpuPageCaret")]
        fn gpu_page_caret(
            token: i64,
            eligible: bool,
            connected: bool,
            text: &str,
            anchor: i32,
            focus: i32,
            composition_start: i32,
            composition_end: i32,
        );

        // A double click selects the word of selectable text at a device-pixel point.
        #[swift_bridge(swift_name = "gpuPageSelectWordAt")]
        fn gpu_page_select_word_at(token: i64, x: f32, y: f32);

        // A secondary click at a device-pixel point: true when it opened a text menu.
        #[swift_bridge(swift_name = "gpuPageContextMenu")]
        fn gpu_page_context_menu(token: i64, x: f32, y: f32) -> bool;

        // A text menu item: 0 cut, 1 copy, 2 paste, 3 select all, 4 undo, 5 redo. True when
        // the core ran it; an editor's items run in the platform's input connection.
        #[swift_bridge(swift_name = "gpuPageTextMenuAction")]
        fn gpu_page_text_menu_action(token: i64, action: u8) -> bool;

        // The user closed the text menu without an item.
        #[swift_bridge(swift_name = "gpuPageTextMenuDismissed")]
        fn gpu_page_text_menu_dismissed(token: i64);

        // Copy the static-text selection to the pasteboard, if there is one.
        #[swift_bridge(swift_name = "gpuPageCopySelection")]
        fn gpu_page_copy_selection(token: i64);

        // Static-text selection handles, logical pixels: `[which, x, bottom, middle]` per
        // visible end; empty without a selection.
        #[swift_bridge(swift_name = "gpuPageSelectionHandles")]
        fn gpu_page_selection_handles(token: i64) -> Vec<f32>;

        // The selection handles' ARGB colour from the page's feedback style.
        #[swift_bridge(swift_name = "gpuPageSelectionHandleColor")]
        fn gpu_page_selection_handle_color(token: i64) -> u32;

        // A touch at a logical point on a handle: `[which, dx, dy]` grab offset, or empty.
        #[swift_bridge(swift_name = "gpuPageHandleHit")]
        fn gpu_page_handle_hit(token: i64, x: f32, y: f32) -> Vec<f32>;

        // A grabbed handle `which` moved to a logical point; `which` -1 lets it go.
        #[swift_bridge(swift_name = "gpuPageHandleDrag")]
        fn gpu_page_handle_drag(token: i64, which: i32, x: f32, y: f32);

        // Present again for an input reply: `rebuild` reruns the View, otherwise redraws.
        #[swift_bridge(swift_name = "gpuPageRender")]
        fn gpu_page_render(token: i64, rebuild: bool);

        // The layer no longer holds the page's frame: nothing of it shows until the next one.
        #[swift_bridge(swift_name = "gpuPageFrameLost")]
        fn gpu_page_frame_lost(token: i64);

        // The presented frame's node `identity` as frame-contract `Node` JSON; empty when gone.
        #[swift_bridge(swift_name = "gpuPageNode")]
        fn gpu_page_node(token: i64, identity: &str) -> String;

        // The presented frame's credential fields (`CredentialField` JSON array): AutoFill sees
        // only native text fields, one laid over each.
        #[swift_bridge(swift_name = "gpuPageCredentialFields")]
        fn gpu_page_credential_fields(token: i64) -> String;

        // A fine pointer moved over the page (device pixels), or left it (`inside` false).
        #[swift_bridge(swift_name = "gpuPageHover")]
        fn gpu_page_hover(token: i64, inside: bool, x: f32, y: f32);

        // A file drag from the desktop at a device-pixel point, or gone (`inside` false): true
        // when an `onDrop` element there takes a drop.
        #[swift_bridge(swift_name = "gpuPageFileDrag")]
        fn gpu_page_file_drag(token: i64, inside: bool, x: f32, y: f32) -> bool;

        // Files dropped at a device-pixel point: `drop` is the frame contract's `FileDrop` of
        // `gpuPageImportFile` copies. True when an `onDrop` element took them.
        #[swift_bridge(swift_name = "gpuPageFileDrop")]
        fn gpu_page_file_drop(token: i64, x: f32, y: f32, drop: &str) -> bool;

        // Copies a pasted or dropped file (`path` on disk, else `bytes`) into the page's lxapp
        // temp storage; the frame contract's `HostFile` JSON, empty when it could not. Off the
        // main thread: a large file takes a while.
        #[swift_bridge(swift_name = "gpuPageImportFile")]
        fn gpu_page_import_file(
            token: i64,
            path: &str,
            bytes: &[u8],
            name: &str,
            mime: &str,
        ) -> String;

        // Empty strings when the token names no live page.
        #[swift_bridge(swift_name = "gpuPageInfo")]
        fn gpu_page_info(token: i64) -> GpuPageInfo;

        // Whether the regions under a point (device pixels) can scroll up (`direction` -1)
        // or down (1).
        #[swift_bridge(swift_name = "gpuPageCanScrollVertically")]
        fn gpu_page_can_scroll_vertically(token: i64, x: f32, y: f32, direction: i32) -> bool;

        // The semantic roots of the presented frame, in order; empty without a frame.
        #[swift_bridge(swift_name = "gpuPageSemanticRoots")]
        fn gpu_page_semantic_roots(token: i64) -> Vec<u32>;

        // A semantic node as the frame contract's `SemanticNode` JSON; empty when gone.
        #[swift_bridge(swift_name = "gpuPageSemanticNode")]
        fn gpu_page_semantic_node(token: i64, id: u32) -> String;

        // An assistive action on node `id`: 0 focus, 1 clear focus, 2 click, 3 show on screen,
        // 4 scroll forward, 5 scroll backward, 6 set progress `number`, 7 set text `argument`,
        // 8 set selection `number`..`argument`, 9 clear selection, 10 select item `number`,
        // 11 copy, 12 cut, 13 paste `argument`, 14 custom `number`, 15 dismiss, 16 zoom in,
        // 17 zoom out. True when the page took it.
        #[swift_bridge(swift_name = "gpuPageAccessibility")]
        fn gpu_page_accessibility(
            token: i64,
            id: u32,
            action: u8,
            number: f64,
            argument: &str,
        ) -> bool;

        // The long-press delay armed by the page elapsed.
        #[swift_bridge(swift_name = "gpuPageLongPress")]
        fn gpu_page_long_press(token: i64);

        // One fling frame's distance in device pixels; false when the region did not move.
        #[swift_bridge(swift_name = "gpuPageScrollBy")]
        fn gpu_page_scroll_by(token: i64, region: &str, delta: f32) -> bool;

        // The display link fired for a requested frame.
        #[swift_bridge(swift_name = "gpuPageVsync")]
        fn gpu_page_vsync(token: i64);

        // The display link fired: the frame shows `present_in_us` from now, refreshes every
        // `interval_us`.
        #[swift_bridge(swift_name = "gpuPageVsyncAt")]
        fn gpu_page_vsync_at(token: i64, present_in_us: i64, interval_us: u64);

        // The input event delivered next happened `age_us` ago.
        #[swift_bridge(swift_name = "gpuPageInputAge")]
        fn gpu_page_input_age(token: i64, age_us: u64);

        // The recovery chrome's button was pressed.
        #[swift_bridge(swift_name = "gpuPageRetry")]
        fn gpu_page_retry(token: i64);

        // The recovery chrome's Back was pressed; false when the page could not leave.
        #[swift_bridge(swift_name = "gpuPageBack")]
        fn gpu_page_back(token: i64) -> bool;

        // Hit-test logical point `(x, y)` for a live `<webview>`: returns its `web_id` or `""`.
        #[swift_bridge(swift_name = "gpuPageWebViewAt")]
        fn gpu_page_webview_at(token: i64, x: f32, y: f32) -> String;

        // Raw `WKWebView*` pointer for `(token, web_id)`, or 0 when not yet created.
        #[swift_bridge(swift_name = "gpuPageEmbeddedWebView")]
        fn gpu_page_embedded_webview(token: i64, web_id: &str) -> usize;

        // Close the topmost closable overlay / fullscreen `<webview>`; false when none is open.
        #[swift_bridge(swift_name = "gpuPageCloseRequest")]
        fn gpu_page_close_request(token: i64) -> bool;

        // A PNG picture of `web_id`, answering `GpuPages.pictureWebViews`; empty when it failed.
        #[swift_bridge(swift_name = "gpuPageWebViewPicture")]
        fn gpu_page_webview_picture(token: i64, web_id: &str, png: &[u8]);

        // `app_id`'s presentation (the shell when empty) is in window number `window`;
        // `touched` when the user brought it forward, not only showed it.
        #[swift_bridge(swift_name = "gpuOverlayPresents")]
        fn gpu_overlay_presents(app_id: &str, window: u64, touched: bool);

        // Window number `window` closed.
        #[swift_bridge(swift_name = "gpuOverlayWindowClosed")]
        fn gpu_overlay_window_closed(window: u64);

        // Window number `window` left the screen for another one; its overlay stays with it.
        #[swift_bridge(swift_name = "gpuOverlayWindowReplaced")]
        fn gpu_overlay_window_replaced(window: u64);

        // The page under overlay `token` covers this box of it, each a share of its size.
        #[swift_bridge(swift_name = "gpuOverlayPlace")]
        fn gpu_overlay_place(token: i64, x: f32, y: f32, width: f32, height: f32);

        // The app went to the background or memory runs low: kept overlays close.
        #[swift_bridge(swift_name = "gpuOverlayRelease")]
        fn gpu_overlay_release();

        // The system runs low on memory: hidden GPU pages give up their surfaces.
        #[swift_bridge(swift_name = "gpuMemoryPressure")]
        fn gpu_memory_pressure();

        // Open a standalone Runner Inspector GPU page; returns its token or 0.
        #[swift_bridge(swift_name = "gpuInspectorOpen")]
        fn gpu_inspector_open() -> i64;

        // Close a standalone Runner Inspector GPU page by token.
        #[swift_bridge(swift_name = "gpuInspectorClose")]
        fn gpu_inspector_close(token: i64);
    }

    extern "Swift" {
        // Show the premultiplied BGRA8 rows of [x0, y0, x1, y1] over the frame shown before,
        // valid only for this call; false when that frame is not held.
        #[swift_bridge(swift_name = "GpuPages.presentPixels")]
        fn gpu_pages_present_pixels(
            token: i64,
            pixels: usize,
            length: usize,
            x0: u32,
            y0: u32,
            x1: u32,
            y1: u32,
            width: u32,
            height: u32,
        ) -> bool;

        #[swift_bridge(swift_name = "GpuPages.dispose")]
        fn gpu_pages_dispose(token: i64);
        // A hidden page not kept lets go of its layer's last frame and drawables.
        #[swift_bridge(swift_name = "GpuPages.releaseSurface")]
        fn gpu_pages_release_surface(token: i64);

        #[swift_bridge(swift_name = "GpuPages.armLongPress")]
        fn gpu_pages_arm_long_press(token: i64);
        #[swift_bridge(swift_name = "GpuPages.cancelLongPress")]
        fn gpu_pages_cancel_long_press(token: i64);
        #[swift_bridge(swift_name = "GpuPages.fling")]
        fn gpu_pages_fling(token: i64, region: &str, horizontal: bool, velocity: f32);
        #[swift_bridge(swift_name = "GpuPages.stopFling")]
        fn gpu_pages_stop_fling(token: i64);
        // Press (`ring` false) or focus-ring feedback: `count` floats at `shape`, valid only
        // for this call, 12 per rounded rect (x, y, w, h, then rx, ry per corner from the
        // top left, clockwise) in points; the first is drawn, the rest clip it. None clears.
        #[swift_bridge(swift_name = "GpuPages.feedback")]
        fn gpu_pages_feedback(
            token: i64,
            ring: bool,
            shape: usize,
            count: usize,
            color: u32,
            width: f32,
        );
        // The input method: a presented frame's focused editor node (empty for none), a
        // focus request, an activation elsewhere, a page reset, and an assistive edit
        // (`GpuPlatform.editText` codes: 0 applied, 1 not ready, 2 failed).
        #[swift_bridge(swift_name = "GpuPages.imePresented")]
        fn gpu_pages_ime_presented(token: i64, generation: u64, node: &str);
        #[swift_bridge(swift_name = "GpuPages.imeFocus")]
        fn gpu_pages_ime_focus(
            token: i64,
            generation: u64,
            node: &str,
            touch: bool,
            x: f32,
            y: f32,
            word: bool,
        );
        #[swift_bridge(swift_name = "GpuPages.autofillEnded")]
        fn gpu_pages_autofill_ended(token: i64);
        #[swift_bridge(swift_name = "GpuPages.imeActivation")]
        fn gpu_pages_ime_activation(token: i64);
        // Input typed behind a key the page took waits (0), goes on (1) or is dropped (2).
        #[swift_bridge(swift_name = "GpuPages.imeHold")]
        fn gpu_pages_ime_hold(token: i64, state: u8);
        // The page let the key it took pass: the editor does what it does with it unlisted.
        #[swift_bridge(swift_name = "GpuPages.imeKeyLeft")]
        fn gpu_pages_ime_key_left(token: i64);
        #[swift_bridge(swift_name = "GpuPages.imeReset")]
        fn gpu_pages_ime_reset(token: i64);
        #[swift_bridge(swift_name = "GpuPages.imeEdit")]
        fn gpu_pages_ime_edit(
            token: i64,
            generation: u64,
            node: &str,
            replace: bool,
            text: &str,
            start: i32,
            end: i32,
        ) -> u8;
        // The reply to `gpuPageInput` request `reply`: `value` is its JSON when `present`.
        #[swift_bridge(swift_name = "GpuPages.inputReply")]
        fn gpu_pages_input_reply(token: i64, reply: u64, present: bool, value: &str);
        // The host chrome around the page, as ARGB: canvas, bars, their line, their content,
        // muted content and accent; `dark` when system glyphs over them go light.
        #[swift_bridge(swift_name = "GpuPages.hostChrome")]
        fn gpu_pages_host_chrome(
            token: i64,
            canvas: u32,
            bar: u32,
            bar_line: u32,
            content: u32,
            content_muted: u32,
            accent: u32,
            dark: bool,
        );
        // Whether the pasteboard holds something a paste takes, without reading it.
        #[swift_bridge(swift_name = "GpuPages.canPaste")]
        fn gpu_pages_can_paste() -> bool;
        // Show or move the text menu (frame-contract `TextMenu` JSON), or close it (empty).
        #[swift_bridge(swift_name = "GpuPages.textMenu")]
        fn gpu_pages_text_menu(token: i64, menu: &str);
        // The mouse or pen cursor over the page, by `cursor` wire name; empty leaves it.
        #[swift_bridge(swift_name = "GpuPages.cursor")]
        fn gpu_pages_cursor(token: i64, cursor: &str);
        #[swift_bridge(swift_name = "GpuPages.haptic")]
        fn gpu_pages_haptic(token: i64);
        #[swift_bridge(swift_name = "GpuPages.uncover")]
        fn gpu_pages_uncover(token: i64);
        #[swift_bridge(swift_name = "GpuPages.frameCompleted")]
        fn gpu_pages_frame_completed(token: i64);
        #[swift_bridge(swift_name = "GpuPages.revealed")]
        fn gpu_pages_revealed(token: i64, hold: bool);
        // `key` (a DOM name) as the page's window takes it when nothing in it did; whether it
        // did anything.
        #[swift_bridge(swift_name = "GpuPages.windowKey")]
        fn gpu_pages_window_key(token: i64, key: &str) -> bool;
        #[swift_bridge(swift_name = "GpuPages.topLayer")]
        fn gpu_pages_top_layer(token: i64, modal: bool);
        #[swift_bridge(swift_name = "GpuPages.videoFullscreen")]
        fn gpu_pages_video_fullscreen(token: i64, on: bool);
        // A presented frame draws the bar snapshots up to `generation`; 0 when none.
        #[swift_bridge(swift_name = "GpuPages.chromeSnapshot")]
        fn gpu_pages_chrome_snapshot(token: i64, generation: u64);
        #[swift_bridge(swift_name = "GpuPages.claim")]
        fn gpu_pages_claim(token: i64, exclusive: bool);
        #[swift_bridge(swift_name = "GpuPages.copy")]
        fn gpu_pages_copy(text: &str, html: &str) -> bool;
        #[swift_bridge(swift_name = "GpuPages.accessibilityEvent")]
        fn gpu_pages_accessibility_event(token: i64, kind: u8, id: u32, text: &str);

        // Show recovery chrome (`message`, `action`: the core's codes; -1 clears), covering
        // the page or as a banner under a retained frame; `back` offers Back beside it;
        // `detail`, when not empty, is the error shown under the message (dev builds).
        #[swift_bridge(swift_name = "GpuPages.recovery")]
        fn gpu_pages_recovery(
            token: i64,
            message: i32,
            action: i32,
            covers: bool,
            back: bool,
            detail: &str,
        );

        // Call `gpuPageVsync` on the next display refresh; false without a display link.
        #[swift_bridge(swift_name = "GpuPages.requestVsync")]
        fn gpu_pages_request_vsync(token: i64) -> bool;

        #[swift_bridge(swift_name = "GpuPages.syncWebViews")]
        fn gpu_pages_sync_webviews(token: i64, mounts: &str);

        // Picture each web view of the JSON array `web_ids` at `scale` device pixels per point,
        // answering each with `gpuPageWebViewPicture`.
        #[swift_bridge(swift_name = "GpuPages.pictureWebViews")]
        fn gpu_pages_picture_webviews(token: i64, web_ids: &str, scale: f32);

        // Show overlay page `token` in a transparent window over window number `window`,
        // passing input through and unfocused; false when no such window is open. `whole` covers
        // the whole window, otherwise the shell's page area.
        #[swift_bridge(swift_name = "GpuOverlays.open")]
        fn gpu_overlays_open(token: i64, window: u64, whole: bool) -> bool;
        // `block` takes every click over the window; otherwise they reach the window below.
        #[swift_bridge(swift_name = "GpuOverlays.input")]
        fn gpu_overlays_input(token: i64, block: bool);
        // Take key focus, or give it back to the window below.
        #[swift_bridge(swift_name = "GpuOverlays.focus")]
        fn gpu_overlays_focus(token: i64, focused: bool);
        // The overlay's glass looks at page `page`, 0 for none; Swift says where it lies.
        #[swift_bridge(swift_name = "GpuOverlays.beneath")]
        fn gpu_overlays_beneath(token: i64, page: i64);
        #[swift_bridge(swift_name = "GpuOverlays.close")]
        fn gpu_overlays_close(token: i64);
        // Hide the overlay, keeping its window and page; input and focus go back first.
        #[swift_bridge(swift_name = "GpuOverlays.hide")]
        fn gpu_overlays_hide(token: i64);
        // Show an overlay `hide` kept, over the window it covered.
        #[swift_bridge(swift_name = "GpuOverlays.show")]
        fn gpu_overlays_show(token: i64);
    }
}

#[cfg(feature = "standard")]
#[path = "overlay.rs"]
mod overlay;

#[cfg(feature = "devtool")]
#[path = "inspector.rs"]
mod inspector;

#[cfg(feature = "standard")]
pub(super) use overlay::install as install_overlays;

fn gpu_inspector_open() -> i64 {
    #[cfg(feature = "devtool")]
    {
        inspector::open()
    }
    #[cfg(not(feature = "devtool"))]
    {
        0
    }
}

fn gpu_inspector_close(token: i64) {
    #[cfg(feature = "devtool")]
    inspector::close(token);
    #[cfg(not(feature = "devtool"))]
    let _ = token;
}

fn gpu_overlay_presents(app_id: &str, window: u64, touched: bool) {
    #[cfg(feature = "standard")]
    overlay::presents((!app_id.is_empty()).then_some(app_id), window, touched);
    #[cfg(not(feature = "standard"))]
    let _ = (app_id, window, touched);
}

fn gpu_overlay_window_closed(window: u64) {
    #[cfg(feature = "standard")]
    overlay::window_closed(window);
    #[cfg(not(feature = "standard"))]
    let _ = window;
}

fn gpu_overlay_window_replaced(window: u64) {
    #[cfg(feature = "standard")]
    overlay::window_replaced(window);
    #[cfg(not(feature = "standard"))]
    let _ = window;
}

fn window_top_inset_px(token: i64, scale: f32) -> f32 {
    crate::gpu_page::page_of(token)
        .and_then(|page| {
            lxapp::try_get(&page.appid())
                .map(|app| (app.full_chrome_drag_strip_inset(&page) as f32 * scale).round())
        })
        .unwrap_or(0.0)
}

fn gpu_overlay_place(token: i64, x: f32, y: f32, width: f32, height: f32) {
    lingxia_view_apple::lingxia_view::renderer::beneath::place(token, [x, y, width, height]);
}

fn gpu_overlay_release() {
    #[cfg(feature = "standard")]
    overlay::release();
}

fn gpu_memory_pressure() {
    lxapp::release_retained_surfaces();
    lingxia_view_apple::release_transient();
    lingxia_view_apple::lingxia_view::memory_pressure();
}

#[allow(clippy::too_many_arguments)]
fn gpu_page_measured(
    token: i64,
    width: u32,
    height: u32,
    scale: f32,
    dark: bool,
    inset_top: f32,
    inset_right: f32,
    inset_bottom: f32,
    inset_left: f32,
    chrome_top: f32,
    chrome_bottom: f32,
    keyboard: f32,
    locale: &str,
    reduce_motion: bool,
    high_contrast: bool,
    text_scale: Vec<f32>,
    hour_cycle: &str,
    first_weekday: u8,
    time_zone: &str,
    tab_bar: Vec<f32>,
) {
    let effective_chrome_top = chrome_top.max(window_top_inset_px(token, scale));
    let facts = lingxia_view_apple::lingxia_view::platform::DeviceFacts {
        width,
        height,
        scale,
        os: if cfg!(target_os = "macos") {
            "macos"
        } else {
            "ios"
        }
        .into(),
        dark,
        system_insets: [inset_top, inset_right, inset_bottom, inset_left],
        chrome_insets: [effective_chrome_top, 0.0, chrome_bottom, 0.0],
        keyboard,
        locale: locale.into(),
        fine_pointer: cfg!(target_os = "macos"),
        animation_scale: 1.0,
        reduce_motion,
        high_contrast,
        text_scale: (!text_scale.is_empty()).then(|| {
            text_scale
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| [p[0], p[1]])
                .collect()
        }),
        hour_cycle: Some(hour_cycle.to_owned()),
        // Calendar.firstWeekday counts 1 = Sunday.
        first_weekday:
            lingxia_view_apple::lingxia_view::platform::DeviceFacts::weekday_from_sunday_first(
                first_weekday.into(),
            ),
        time_zone: (!time_zone.is_empty()).then(|| time_zone.to_owned()),
        hinge: current_simulated_hinge(token),
        tab_bar: tab_bar_shape(&tab_bar),
    };
    lxapp::set_system_high_contrast(high_contrast);
    live::record_measured_facts(token, chrome_top, facts.clone());
    with_page(token, |page| page.measured(facts));
}

// A display-link tick reuses layout facts, including the scale for this surface.
fn gpu_page_selection_lens(token: i64, x: f32, y: f32, width: f32, height: f32) {
    live::update_lens(token, [x, y, width, height]);
}

/// Bar and optional bar-local selection rect in device pixels.
fn tab_bar_shape(
    values: &[f32],
) -> Option<lingxia_view_apple::lingxia_view::platform::ChromeShape> {
    match *values {
        [x, y, width, height, radius, ref tail @ ..] if tail.is_empty() || tail.len() == 4 => {
            Some(lingxia_view_apple::lingxia_view::platform::ChromeShape {
                rect: [x, y, width, height],
                radius,
                lens: tail.try_into().ok(),
                solid: false,
            })
        }
        _ => None,
    }
}

static SIMULATED_HINGES: std::sync::Mutex<
    Option<std::collections::HashMap<i64, serde_json::Value>>,
> = std::sync::Mutex::new(None);

fn current_simulated_hinge(token: i64) -> Option<serde_json::Value> {
    SIMULATED_HINGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|map| map.get(&token).cloned())
}

fn clear_simulated_hinge(token: i64) {
    if let Some(map) = SIMULATED_HINGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_mut()
    {
        map.remove(&token);
    }
}

fn gpu_page_set_reduce_transparency(enabled: bool) {
    use lingxia_view_apple::lingxia_view::scene::glass;
    if glass::reduce_transparency() != enabled {
        glass::set_reduce_transparency(enabled);
        live::redraw_materials();
    }
}

fn gpu_page_set_simulated_hinge(token: i64, hinge_json: &str) {
    let trimmed = hinge_json.trim();
    let parsed = if trimmed.is_empty() {
        None
    } else {
        serde_json::from_str::<serde_json::Value>(trimmed).ok()
    };
    let mut guard = SIMULATED_HINGES.lock().unwrap_or_else(|e| e.into_inner());
    match parsed {
        Some(value) => {
            guard
                .get_or_insert_with(Default::default)
                .insert(token, value);
        }
        None => {
            if let Some(map) = guard.as_mut() {
                map.remove(&token);
            }
        }
    }
}

fn gpu_page_set_simulated_device(token: i64, device_json: &str) {
    #[cfg(feature = "devtool")]
    {
        let device = (!device_json.is_empty())
            .then(|| serde_json::from_str(device_json))
            .transpose()
            .unwrap_or_else(|error| {
                log::warn!(target: "lingxia_view", "simulated device {device_json}: {error}");
                None
            });
        with_page(token, |page| page.host().simulate_device(device.as_ref()));
    }
    #[cfg(not(feature = "devtool"))]
    let _ = (token, device_json);
}

fn gpu_page_raster(token: i64, scale: f32) {
    with_page(token, |page| page.raster((scale > 0.0).then_some(scale)));
}

fn is_inspector_page(token: i64) -> bool {
    #[cfg(feature = "devtool")]
    {
        inspector::is_inspector_token(token)
    }
    #[cfg(not(feature = "devtool"))]
    {
        let _ = token;
        false
    }
}

fn gpu_page_attach(token: i64, view: usize, width: u32, height: u32) {
    if !is_inspector_page(token) {
        log::debug!(target: "lingxia_view", "attach token={token} {width}x{height}");
    }
    with_page(token, |page| page.attach(view, width, height));
}

fn gpu_page_suspend(token: i64) {
    if !is_inspector_page(token) {
        log::debug!(target: "lingxia_view", "suspend token={token}");
    }
    with_page(token, |page| page.suspend());
}

fn gpu_page_trim(token: i64) {
    if !is_inspector_page(token) {
        log::debug!(target: "lingxia_view", "trim token={token}");
    }
    with_page(token, |page| page.trim());
}

fn gpu_page_cover(token: i64) {
    with_page(token, |page| page.cover());
}

fn gpu_page_reveal(token: i64, surface_holds_frame: bool) {
    with_page(token, |page| page.reveal(surface_holds_frame));
}

fn gpu_page_set_visible(token: i64, visible: bool) {
    with_page(token, |page| page.host().set_visible(visible));
}

#[allow(clippy::too_many_arguments)]
fn gpu_page_chrome_snapshot(
    token: i64,
    edge: u8,
    pixels: usize,
    length: usize,
    width: u32,
    height: u32,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> u64 {
    use lingxia_view_apple::lingxia_view::ChromeEdge;
    if pixels == 0 || length as u64 != u64::from(width) * u64::from(height) * 4 {
        return 0;
    }
    let edge = match edge {
        0 => ChromeEdge::Top,
        1 => ChromeEdge::Bottom,
        _ => ChromeEdge::Floating,
    };
    // SAFETY: Swift keeps `length` bytes at `pixels` alive for this call.
    let rgba = unsafe { std::slice::from_raw_parts(pixels as *const u8, length) }.to_vec();
    let mut generation = 0;
    with_page(token, |page| {
        generation = page
            .host()
            .set_chrome_snapshot(edge, rgba, width, height, [x, y, w, h]);
    });
    generation
}

fn gpu_page_decline_chrome_snapshot(token: i64) {
    with_page(token, |page| page.host().decline_chrome_snapshot());
}

fn gpu_page_readback(token: i64) -> Vec<u8> {
    let mut out = Vec::new();
    with_page(token, |page| match page.readback() {
        Ok(Some((width, height, pixels))) => {
            out.reserve(8 + pixels.len());
            out.extend_from_slice(&width.to_le_bytes());
            out.extend_from_slice(&height.to_le_bytes());
            out.extend_from_slice(&pixels);
        }
        Ok(None) => {}
        Err(error) => log::warn!(target: "lingxia_view", "GPU readback: {error}"),
    });
    out
}

#[allow(clippy::too_many_arguments)]
fn gpu_page_pointer(
    token: i64,
    phase: u8,
    id: u64,
    kind: u8,
    middle: bool,
    x: f32,
    y: f32,
    pressure: f32,
    modifiers: u8,
    slop: f32,
    velocity_x: f32,
    velocity_y: f32,
    min_fling: f32,
    age_ms: f64,
) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::{
        Modifiers, Pointer, PointerButton, PointerKind, PointerPhase,
    };
    use lingxia_view_apple::lingxia_view::platform::Clock;
    let phase = match phase {
        0 => PointerPhase::Down,
        1 => PointerPhase::Move,
        2 => PointerPhase::Up,
        _ => PointerPhase::Cancel,
    };
    let mut handled = false;
    with_page(token, |page| {
        handled = page.host().pointer(Pointer {
            phase,
            button: if middle {
                PointerButton::Middle
            } else {
                PointerButton::Primary
            },
            id,
            kind: PointerKind::from_code(kind),
            x,
            y,
            pressure: (pressure >= 0.0).then_some(pressure.min(1.0)),
            modifiers: Modifiers::from_bits(modifiers),
            slop,
            velocity: [velocity_x, velocity_y],
            min_fling,
            // The platform's event age against the adapter's own clock, so no epoch is shared.
            time: (age_ms.is_finite() && age_ms >= 0.0).then(|| {
                page.host()
                    .adapter()
                    .now()
                    .saturating_sub(std::time::Duration::from_secs_f64(age_ms / 1000.0))
            }),
        })
    });
    handled
}

fn wheel_phase(phase: u8) -> WheelPhase {
    match phase {
        1 => WheelPhase::Began,
        2 => WheelPhase::Changed,
        3 => WheelPhase::Ended,
        4 => WheelPhase::Momentum,
        _ => WheelPhase::Discrete,
    }
}

#[allow(clippy::too_many_arguments)]
fn gpu_page_wheel(
    token: i64,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    precise: bool,
    phase: u8,
    modifiers: u8,
) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::{Modifiers, Wheel};
    let mut moved = false;
    with_page(token, |page| {
        moved = page.host().wheel(Wheel {
            x,
            y,
            dx,
            dy,
            precise,
            phase: wheel_phase(phase),
            modifiers: Modifiers::from_bits(modifiers),
            touchpad_pinch: false,
        })
    });
    moved
}

fn gpu_page_magnify(token: i64, x: f32, y: f32, scale: f32, phase: u8) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::Magnify;
    if !scale.is_finite() || scale <= 0.0 {
        return false;
    }
    let mut handled = false;
    with_page(token, |page| {
        handled = page.host().magnify(Magnify {
            x,
            y,
            scale,
            phase: wheel_phase(phase),
        })
    });
    handled
}

fn gpu_page_hover(token: i64, inside: bool, x: f32, y: f32) {
    with_page(token, |page| page.host().hover(inside.then_some([x, y])));
}

fn gpu_page_file_drag(token: i64, inside: bool, x: f32, y: f32) -> bool {
    let mut taken = false;
    with_page(token, |page| {
        taken = page.host().file_drag(inside.then_some([x, y]))
    });
    taken
}

fn gpu_page_file_drop(token: i64, x: f32, y: f32, drop: &str) -> bool {
    let mut taken = false;
    with_page(token, |page| match page.host().file_drop([x, y], drop) {
        Ok(took) => taken = took,
        Err(error) => log::warn!(target: "lingxia::gpu_page", "file drop refused: {error}"),
    });
    taken
}

fn gpu_page_import_file(token: i64, path: &str, bytes: &[u8], name: &str, mime: &str) -> String {
    let source = if path.is_empty() {
        lxapp::GpuFileSource::Bytes(bytes)
    } else {
        lxapp::GpuFileSource::Path(std::path::Path::new(path))
    };
    gpu_page::import_file(token, source, name, mime).unwrap_or_else(|error| {
        log::warn!(target: "lingxia::gpu_page", "pasted or dropped file not copied: {error}");
        String::new()
    })
}

fn gpu_page_key(token: i64, key: i64, shift: bool, repeating: bool) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::Key;
    let Some(key) = Key::from_code(key) else {
        return false;
    };
    let mut handled = false;
    with_page(token, |page| {
        handled = page.host().key(key, shift, repeating)
    });
    handled
}

fn gpu_page_held_space(token: i64, phase: u8, repeating: bool, modifiers: u8) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::{HeldKey, Modifiers};
    if phase == 3 {
        let mut listed = false;
        with_page(token, |page| listed = page.host().lists_held_space());
        return listed;
    }
    let event = match phase {
        0 => HeldKey::SpaceDown {
            repeat: repeating,
            modifiers: Modifiers::from_bits(modifiers),
        },
        1 => HeldKey::SpaceUp,
        _ => HeldKey::End,
    };
    let mut taken = false;
    with_page(token, |page| taken = page.host().held_key(event));
    taken
}

fn gpu_page_editor_key(token: i64, key: i64, repeating: bool) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::Key;
    let Some(key) = Key::from_code(key) else {
        return false;
    };
    let mut handled = false;
    with_page(token, |page| {
        handled = page.host().editor_key_repeating(key, Some(repeating))
    });
    handled
}

fn gpu_page_binds_key(token: i64, key: i64) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::Key;
    let Some(key) = Key::from_code(key) else {
        return false;
    };
    let mut bound = false;
    with_page(token, |page| bound = page.host().binds_key(key));
    bound
}

fn gpu_page_focus(token: i64, entered: bool, backward: bool) {
    with_page(token, |page| {
        if entered {
            page.host().focus_entered(backward)
        } else {
            page.host().focus_left()
        }
    });
}

fn gpu_page_window_focus(token: i64, focused: bool) {
    with_page(token, |page| page.host().window_focus(focused));
}

fn gpu_page_select_all_text(token: i64) -> bool {
    let mut taken = false;
    with_page(token, |page| taken = page.host().select_all_text());
    taken
}

fn gpu_page_input_blocked(token: i64) -> bool {
    let mut blocked = false;
    with_page(token, |page| blocked = page.host().input_blocked());
    blocked
}

fn gpu_page_input(token: i64, request: &str, reply: u64) {
    with_page(token, |page| {
        page.host().input(request.to_owned(), move |value| {
            bridge::gpu_pages_input_reply(
                token,
                reply,
                value.is_some(),
                value.as_deref().unwrap_or_default(),
            )
        })
    });
}

#[allow(clippy::too_many_arguments)]
fn gpu_page_caret(
    token: i64,
    eligible: bool,
    connected: bool,
    text: &str,
    anchor: i32,
    focus: i32,
    composition_start: i32,
    composition_end: i32,
) {
    with_page(token, |page| {
        use lingxia_view_apple::lingxia_view::session::host::CaretState;
        page.host().caret(
            eligible,
            connected.then(|| CaretState {
                text: text.to_owned(),
                anchor,
                focus,
                composition: (composition_start, composition_end),
            }),
        )
    });
}

fn gpu_page_select_word_at(token: i64, x: f32, y: f32) {
    with_page(token, |page| page.host().select_word_at([x, y]));
}

fn gpu_page_context_menu(token: i64, x: f32, y: f32) -> bool {
    let mut opened = false;
    with_page(token, |page| opened = page.host().context_menu([x, y]));
    opened
}

fn gpu_page_text_menu_action(token: i64, action: u8) -> bool {
    use lingxia_view_apple::lingxia_view::session::host::MenuAction;
    let action = match action {
        0 => MenuAction::Cut,
        1 => MenuAction::Copy,
        2 => MenuAction::Paste,
        3 => MenuAction::SelectAll,
        4 => MenuAction::Undo,
        5 => MenuAction::Redo,
        _ => return false,
    };
    let mut ran = false;
    with_page(token, |page| ran = page.host().text_menu_action(action));
    ran
}

fn gpu_page_text_menu_dismissed(token: i64) {
    with_page(token, |page| page.host().text_menu_dismissed());
}

fn gpu_page_copy_selection(token: i64) {
    with_page(token, |page| {
        page.host().copy_text_selection(|text| {
            if let Some(text) = text {
                bridge::gpu_pages_copy(&text, "");
            }
        })
    });
}

fn gpu_page_selection_handles(token: i64) -> Vec<f32> {
    let mut handles = Vec::new();
    with_page(token, |page| handles = page.selection_handles().1);
    handles
}

fn gpu_page_selection_handle_color(token: i64) -> u32 {
    let mut color = 0;
    with_page(token, |page| color = page.selection_handles().0);
    color
}

fn gpu_page_handle_hit(token: i64, x: f32, y: f32) -> Vec<f32> {
    let mut hit = Vec::new();
    with_page(token, |page| {
        hit = page.handle_hit(x, y).map(Vec::from).unwrap_or_default()
    });
    hit
}

fn gpu_page_handle_drag(token: i64, which: i32, x: f32, y: f32) {
    with_page(token, |page| {
        page.handle_drag(u8::try_from(which).ok(), x, y)
    });
}

fn gpu_page_render(token: i64, rebuild: bool) {
    with_page(token, |page| {
        if rebuild {
            page.host().request_frame()
        } else {
            page.host().redraw()
        }
    });
}

fn gpu_page_frame_lost(token: i64) {
    with_page(token, |page| page.host().surface_changed());
}

fn gpu_page_node(token: i64, identity: &str) -> String {
    let mut node = String::new();
    with_page(token, |page| {
        node = page
            .host()
            .snapshot()
            .and_then(|frame| {
                let found = frame.frame.nodes.iter().find(|n| n.identity == identity)?;
                serde_json::to_string(found).ok()
            })
            .unwrap_or_default()
    });
    node
}

fn gpu_page_credential_fields(token: i64) -> String {
    let mut fields = String::new();
    with_page(token, |page| {
        fields = page
            .host()
            .snapshot()
            .and_then(|frame| {
                let list = lingxia_view_apple::lingxia_view::interaction::ime::credential_fields(
                    &frame.frame.nodes,
                );
                serde_json::to_string(&list).ok()
            })
            .unwrap_or_default()
    });
    fields
}

fn gpu_page_info(token: i64) -> bridge::GpuPageInfo {
    let page = crate::gpu_page::page_of(token);
    bridge::GpuPageInfo {
        app_id: page.as_ref().map(|p| p.appid()).unwrap_or_default(),
        path: page.as_ref().map(|p| p.path()).unwrap_or_default(),
        webtag: page
            .as_ref()
            .map(|p| p.webtag().as_str().to_owned())
            .unwrap_or_default(),
        page_instance_id: page
            .as_ref()
            .map(|p| p.instance_id_string())
            .unwrap_or_default(),
    }
}

fn gpu_page_can_scroll_vertically(token: i64, x: f32, y: f32, direction: i32) -> bool {
    let mut can = false;
    with_page(token, |page| {
        can = page.host().can_scroll_vertically_at([x, y], direction)
    });
    can
}

fn gpu_page_semantic_roots(token: i64) -> Vec<u32> {
    let mut roots = Vec::new();
    with_page(token, |page| {
        roots = page
            .host()
            .semantics(|projection, _| projection.map(|p| p.roots()).unwrap_or_default())
    });
    roots
}

fn gpu_page_semantic_node(token: i64, id: u32) -> String {
    let mut node = String::new();
    with_page(token, |page| {
        node = page.host().semantics(|projection, _| {
            projection
                .and_then(|p| p.node(id))
                .and_then(|n| serde_json::to_string(&n).ok())
                .unwrap_or_default()
        })
    });
    node
}

fn gpu_page_accessibility(token: i64, id: u32, action: u8, number: f64, argument: &str) -> bool {
    use lingxia_view_apple::lingxia_view::interaction::view::AccessibilityAction as A;
    let action = match action {
        0 => A::Focus,
        1 => A::ClearFocus,
        2 => A::Click,
        3 => A::ShowOnScreen,
        4 => A::ScrollForward,
        5 => A::ScrollBackward,
        6 => A::SetProgress(number),
        7 => A::SetText(argument.to_owned()),
        8 => A::SetSelection(number as i32, argument.parse().unwrap_or(-1)),
        11 => A::Copy,
        12 => A::Cut,
        13 => A::Paste(argument.to_owned()),
        14 => A::Custom(number as usize),
        15 => A::Dismiss,
        16 => A::ZoomIn,
        17 => A::ZoomOut,
        18 => A::MoveBackward,
        19 => A::MoveForward,
        _ => return false,
    };
    let mut handled = false;
    with_page(token, |page| {
        handled = page.host().accessibility(id, action)
    });
    handled
}

fn gpu_page_long_press(token: i64) {
    with_page(token, |page| page.host().long_press());
}

fn gpu_page_scroll_by(token: i64, region: &str, delta: f32) -> bool {
    let mut moved = false;
    with_page(token, |page| moved = page.host().scroll_by(region, delta));
    moved
}

fn gpu_page_vsync(token: i64) {
    with_page(token, |page| page.host().vsync());
}

fn gpu_page_vsync_at(token: i64, present_in_us: i64, interval_us: u64) {
    with_page(token, |page| {
        page.host().vsync_at(present_in_us, interval_us)
    });
}

fn gpu_page_input_age(token: i64, age_us: u64) {
    with_page(token, |page| page.host().input_age(age_us));
}

fn gpu_page_retry(token: i64) {
    with_page(token, |page| page.host().retry());
}

fn gpu_page_back(token: i64) -> bool {
    crate::gpu_page::go_back(token)
}

fn gpu_page_webview_at(token: i64, x: f32, y: f32) -> String {
    let mut hit = String::new();
    with_page(token, |page| {
        if let Some(mount) = page.host().webview_at_logical([x, y]) {
            hit = mount.web_id;
        }
    });
    hit
}

fn gpu_page_embedded_webview(token: i64, web_id: &str) -> usize {
    gpu_page::webviews::apple_webview_ptr(token, web_id)
}

fn gpu_page_webview_picture(token: i64, web_id: &str, png: &[u8]) {
    if png.is_empty() {
        return;
    }
    let (web_id, png) = (web_id.to_owned(), png.to_vec());
    with_page(token, move |page| page.host().webview_picture(web_id, png));
}

fn gpu_page_close_request(token: i64) -> bool {
    let mut closed = false;
    with_page(token, |page| {
        closed = page.host().close_request();
    });
    closed
}

fn gpu_page_window_visible(token: i64, visible: bool) {
    if !is_inspector_page(token) {
        log::debug!(target: "lingxia_view", "window token={token} visible={visible}");
    }
    // AppKit reports occlusion: a covered window's surface stays live (minimized and hidden
    // windows suspend their presenter separately).
    with_page(token, |page| {
        // A dev session drives and captures the page whatever is in front of its window.
        #[cfg(feature = "devtool")]
        if !inspector::is_inspector_token(token) && crate::devtool::lxapp_dev_config().is_some() {
            return page.host().window_covered_watched(!visible);
        }
        page.host().window_covered(!visible)
    });
}

use live::gpu_page_watch_frame;
pub(super) use live::{broadcast_time_changed, install, token_of};

mod live {
    use super::*;
    use lingxia_view_apple::lingxia_view::renderer::change::Change;
    use lingxia_view_apple::lingxia_view::session::lifecycle::ConnectionTicket;
    use lingxia_view_apple::{Page, Shell};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    thread_local! {
        /// Main thread only: every page call is posted there.
        static PAGES: RefCell<HashMap<Token, Page>> = RefCell::new(HashMap::new());
        static FRAME_WATCHES: RefCell<std::collections::HashSet<Token>> = RefCell::default();
        static MEASURED_FACTS: RefCell<
            HashMap<Token, (f32, lingxia_view_apple::lingxia_view::platform::DeviceFacts)>,
        > = RefCell::new(HashMap::new());
    }

    /// Read and subscribe on the same main-thread turn. The next completion is only a
    /// wake-up: layout or appearance may have changed again by the time Swift acts.
    pub(super) fn gpu_page_watch_frame(token: Token, watch: bool) -> bool {
        let mut current = false;
        with_page(token, |page| {
            FRAME_WATCHES.with_borrow_mut(|tokens| {
                if watch {
                    tokens.insert(token);
                } else {
                    tokens.remove(&token);
                }
            });
            current = page.host().frame_is_current();
        });
        current
    }

    // Transparency changes leave DeviceFacts equal, so measured() alone skips the redraw.
    pub(super) fn redraw_materials() {
        PAGES.with(|pages| {
            for page in pages.borrow().values() {
                page.host().redraw_behind();
            }
        });
    }

    pub(super) fn record_measured_facts(
        token: Token,
        raw_chrome_top: f32,
        facts: lingxia_view_apple::lingxia_view::platform::DeviceFacts,
    ) {
        MEASURED_FACTS.with(|slot| {
            slot.borrow_mut().insert(token, (raw_chrome_top, facts));
        });
    }

    pub(super) fn update_lens(token: Token, rect: [f32; 4]) {
        let updated = MEASURED_FACTS.with(|slot| {
            let mut map = slot.borrow_mut();
            let (_, facts) = map.get_mut(&token)?;
            let lens = Some(rect.map(|v| v * facts.scale));
            let bar = facts.tab_bar.as_mut()?;
            if bar.lens == lens || bar.radius <= 0.0 {
                return None;
            }
            bar.lens = lens;
            Some(facts.clone())
        });
        if let Some(facts) = updated {
            with_page(token, |page| page.measured(facts));
        }
    }

    fn refresh_window_chrome_insets(token: Token, page: &Page) {
        let updated = MEASURED_FACTS.with(|slot| {
            let mut map = slot.borrow_mut();
            let (raw_top, facts) = map.get_mut(&token)?;
            let next_top = raw_top.max(super::window_top_inset_px(token, facts.scale));
            if (facts.chrome_insets[0] - next_top).abs() <= f32::EPSILON {
                return None;
            }
            facts.chrome_insets[0] = next_top;
            Some(facts.clone())
        });
        if let Some(facts) = updated {
            page.measured(facts);
        }
    }

    pub(super) fn with_page(token: Token, work: impl FnOnce(&Page)) {
        PAGES.with(|pages| {
            if let Some(page) = pages.borrow().get(&token) {
                work(page);
            }
        });
    }

    #[cfg(any(feature = "standard", feature = "devtool"))]
    pub(super) fn insert_page(token: Token, page: Page) {
        PAGES.with(|pages| pages.borrow_mut().insert(token, page));
    }

    pub(super) fn remove_page(token: Token) -> Option<Page> {
        super::clear_simulated_hinge(token);
        FRAME_WATCHES.with_borrow_mut(|tokens| tokens.remove(&token));
        MEASURED_FACTS.with(|slot| slot.borrow_mut().remove(&token));
        PAGES.with(|pages| pages.borrow_mut().remove(&token))
    }

    fn on_page(token: Token, work: impl FnOnce(&Page) + Send + 'static) {
        lingxia_view_apple::post_main(Box::new(move || with_page(token, work)));
    }

    pub(crate) fn broadcast_time_changed() {
        lingxia_view_apple::post_main(Box::new(|| {
            PAGES.with(|pages| {
                for page in pages.borrow().values() {
                    page.host().time_changed();
                }
            });
        }));
    }

    /// The live GPU page token of `page`, or 0.
    pub(crate) fn token_of(page: &PageInstance) -> i64 {
        gpu_page::native_view(page)
            .and_then(|native| native.as_any().downcast_ref::<ApplePage>().map(|p| p.token))
            .unwrap_or(0)
    }

    pub(super) struct Bridge;

    impl Shell for Bridge {
        fn present_pixels(&self, token: i64, change: &Change) -> bool {
            let [x0, y0, x1, y1] = change.area;
            super::bridge::gpu_pages_present_pixels(
                token,
                change.bgra.as_ptr() as usize,
                change.bgra.len(),
                x0,
                y0,
                x1,
                y1,
                change.width,
                change.height,
            )
        }
        fn loaded(&self, _: i64) {}
        fn request_vsync(&self, token: i64) -> bool {
            super::bridge::gpu_pages_request_vsync(token)
        }
        fn arm_long_press(&self, token: i64) {
            super::bridge::gpu_pages_arm_long_press(token);
        }
        fn cancel_long_press(&self, token: i64) {
            super::bridge::gpu_pages_cancel_long_press(token);
        }
        fn fling(&self, token: i64, region: &str, horizontal: bool, velocity: f32) {
            super::bridge::gpu_pages_fling(token, region, horizontal, velocity);
        }
        fn stop_fling(&self, token: i64) {
            super::bridge::gpu_pages_stop_fling(token);
        }
        fn feedback(&self, token: i64, ring: bool, shape: &[f32], color: u32, width: f32) {
            super::bridge::gpu_pages_feedback(
                token,
                ring,
                shape.as_ptr() as usize,
                shape.len(),
                color,
                width,
            );
        }
        fn ime_presented(&self, token: i64, generation: u64, node: &str) {
            super::bridge::gpu_pages_ime_presented(token, generation, node);
        }
        fn ime_focus(
            &self,
            token: i64,
            generation: u64,
            node: &str,
            point: Option<[f32; 2]>,
            word: bool,
        ) {
            let [x, y] = point.unwrap_or([f32::NAN; 2]);
            super::bridge::gpu_pages_ime_focus(
                token,
                generation,
                node,
                point.is_some(),
                x,
                y,
                word,
            );
        }
        fn autofill_ended(&self, token: i64) {
            super::bridge::gpu_pages_autofill_ended(token);
        }
        fn ime_activation(&self, token: i64) {
            super::bridge::gpu_pages_ime_activation(token);
        }
        fn ime_hold(&self, token: i64, state: u8) {
            super::bridge::gpu_pages_ime_hold(token, state);
        }
        fn ime_key_left(&self, token: i64) {
            super::bridge::gpu_pages_ime_key_left(token);
        }
        fn ime_reset(&self, token: i64) {
            super::bridge::gpu_pages_ime_reset(token);
        }
        fn ime_edit(
            &self,
            token: i64,
            generation: u64,
            node: &str,
            text: Option<&str>,
            start: i32,
            end: i32,
        ) -> lingxia_view_apple::lingxia_view::platform::EditOutcome {
            use lingxia_view_apple::lingxia_view::platform::EditOutcome;
            match super::bridge::gpu_pages_ime_edit(
                token,
                generation,
                node,
                text.is_some(),
                text.unwrap_or_default(),
                start,
                end,
            ) {
                0 => EditOutcome::Applied,
                1 => EditOutcome::NotReady,
                _ => EditOutcome::Failed,
            }
        }
        fn host_chrome(
            &self,
            token: i64,
            chrome: &lingxia_view_apple::lingxia_view::platform::HostChrome,
        ) {
            let argb = |[r, g, b, a]: [u8; 4]| u32::from_be_bytes([a, r, g, b]);
            super::bridge::gpu_pages_host_chrome(
                token,
                argb(chrome.canvas),
                argb(chrome.bar),
                argb(chrome.bar_line),
                argb(chrome.content),
                argb(chrome.content_muted),
                argb(chrome.accent),
                chrome.dark,
            );
        }
        fn can_paste(&self) -> bool {
            super::bridge::gpu_pages_can_paste()
        }
        fn text_menu(&self, token: i64, menu: &str) {
            super::bridge::gpu_pages_text_menu(token, menu);
        }
        fn cursor(&self, token: i64, cursor: &str) {
            super::bridge::gpu_pages_cursor(token, cursor);
        }
        fn haptic(
            &self,
            token: i64,
            pulse: lingxia_view_apple::lingxia_view::interaction::view::HapticKind,
        ) {
            use lingxia_view_apple::lingxia_view::interaction::view::HapticKind;
            match pulse {
                // The tick plays from the view, honouring the person's touch-feedback setting.
                HapticKind::Selection => super::bridge::gpu_pages_haptic(token),
                HapticKind::Short => {
                    let _ = crate::device::haptics(crate::device::HapticKind::Short);
                }
                HapticKind::Long => {
                    let _ = crate::device::haptics(crate::device::HapticKind::Long);
                }
            }
        }
        fn top_layer(&self, token: i64, modal: bool) {
            super::bridge::gpu_pages_top_layer(token, modal);
        }
        fn revealed(&self, token: i64, hold_surface: bool) {
            super::bridge::gpu_pages_revealed(token, hold_surface);
        }
        fn uncover(&self, token: i64) {
            super::bridge::gpu_pages_uncover(token);
        }
        fn chrome_snapshot(&self, token: i64, generation: u64) {
            super::bridge::gpu_pages_chrome_snapshot(token, generation);
        }
        fn video_fullscreen(&self, token: i64, on: bool) {
            super::bridge::gpu_pages_video_fullscreen(token, on);
        }
        fn video_orientation(
            &self,
            token: i64,
            orientation: Option<lingxia_view_apple::lingxia_view::scene::video::Orientation>,
        ) {
            gpu_page::video_orientation(token, orientation.map(gpu_page::state::page_orientation));
        }
        fn console(&self, token: i64, level: log::Level, message: &str) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return;
            }
            gpu_page::console(token, level, message);
        }
        fn claim(&self, token: i64, exclusive: bool) {
            super::bridge::gpu_pages_claim(token, exclusive);
        }
        fn copy(&self, text: &str, html: Option<&str>) -> bool {
            super::bridge::gpu_pages_copy(text, html.unwrap_or_default())
        }
        fn accessibility_event(&self, token: i64, kind: u8, id: u32, text: &str) {
            super::bridge::gpu_pages_accessibility_event(token, kind, id, text);
        }
        fn presented(&self, token: i64, connection: u64) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return;
            }
            gpu_page::presented(token, connection);
            if FRAME_WATCHES.with_borrow_mut(|tokens| tokens.remove(&token)) {
                super::bridge::gpu_pages_frame_completed(token);
            }
        }
        fn logic(
            &self,
            token: i64,
            connection: u64,
            messages: Vec<lingxia_view_apple::lingxia_view::session::logic::ToLogic>,
        ) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                if let Some(session) = super::inspector::logic_of(token) {
                    session.handle_messages(messages);
                }
                return;
            }
            #[cfg(feature = "standard")]
            if let Some(logic) = super::overlay::logic_of(token) {
                return logic(messages);
            }
            gpu_page::view_events(token, connection, messages);
        }
        fn state(
            &self,
            token: i64,
            connection: u64,
            signal: lingxia_view_apple::lingxia_view::session::state::StateSignal,
        ) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return;
            }
            gpu_page::state_signal(token, connection, gpu_page::state::from_view(signal));
        }
        fn restart(&self, token: i64, connection: u64) -> bool {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return false;
            }
            gpu_page::restart(token, connection)
        }
        fn recovery(
            &self,
            token: i64,
            failure: Option<&lingxia_view_apple::lingxia_view::session::host::Failure>,
        ) {
            use lingxia_view_apple::lingxia_view::session::host::RecoveryAction;
            let Some(failure) = failure else {
                return super::bridge::gpu_pages_recovery(token, -1, -1, false, false, "");
            };
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                log::warn!(
                    target: "lingxia::inspector",
                    "runner inspector {token} failed: {}",
                    failure.error
                );
                return super::bridge::gpu_pages_recovery(
                    token,
                    failure.message.code(),
                    RecoveryAction::code(failure.action),
                    failure.covers_page(),
                    false,
                    failure.detail.as_deref().unwrap_or_default(),
                );
            }
            log::warn!("GPU page {token} failed: {}", failure.error);
            gpu_page::failed(token, &failure.error);
            super::bridge::gpu_pages_recovery(
                token,
                failure.message.code(),
                RecoveryAction::code(failure.action),
                failure.covers_page(),
                crate::gpu_page::can_go_back(token),
                failure.detail.as_deref().unwrap_or_default(),
            );
            if failure.message
                != lingxia_view_apple::lingxia_view::session::host::RecoveryMessage::SlowLoad
                && let Some(page) = gpu_page::page_of_any(token)
            {
                lxapp::home_failed_to_render(&page);
            }
        }
        fn frame_gap(&self, token: i64, owed_ms: u64) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return;
            }
            gpu_page::frame_gap(token, owed_ms);
        }
        fn blank_shown(&self, token: i64, blank_ms: u64) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return;
            }
            gpu_page::blank_shown(token, blank_ms);
        }
        fn load_image(
            &self,
            token: i64,
            source: String,
            done: Box<dyn FnOnce(Result<Vec<u8>, String>) + Send>,
        ) -> Box<dyn Send> {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                done(crate::inspector::load_inspector_image(&source));
                return Box::new(());
            }
            Box::new(gpu_page::load_image(token, source, done))
        }
        fn video_url(&self, token: i64, source: &str) -> Result<String, String> {
            gpu_page::video_url(token, source)
        }
        fn write_picture(
            &self,
            token: i64,
            bytes: &[u8],
            extension: &str,
        ) -> Result<String, String> {
            gpu_page::write_picture(token, bytes, extension)
        }
        fn sync_webviews(
            &self,
            token: i64,
            mounts: &[lingxia_view_apple::lingxia_view::scene::webview::WebViewMount],
        ) {
            gpu_page::webviews::sync_webviews(
                token,
                mounts,
                deliver_apple_webview_event,
                sync_apple_webviews_ui,
            );
        }
        fn picture_webviews(&self, token: i64, web_ids: &[String], scale: f32) {
            let ids = serde_json::to_string(web_ids).unwrap_or_default();
            lingxia_view_apple::post_main(Box::new(move || {
                super::bridge::gpu_pages_picture_webviews(token, &ids, scale);
            }));
        }
        fn exit_webview_fullscreen(&self, token: i64, web_id: &str) {
            gpu_page::webviews::exit_webview_fullscreen(token, web_id);
        }
        fn command_webview(
            &self,
            token: i64,
            web_id: &str,
            command: lingxia_view_apple::lingxia_view::WebViewCommand,
        ) {
            gpu_page::webviews::command_webview(
                token,
                web_id,
                command,
                deliver_apple_webview_event,
                sync_apple_webviews_ui,
            );
        }
        fn clear_webviews(&self, token: i64) {
            #[cfg(feature = "devtool")]
            if super::inspector::is_inspector_token(token) {
                return;
            }
            gpu_page::webviews::clear_webviews(token, Some(clear_apple_webviews_ui));
        }
    }

    fn deliver_apple_webview_event(
        token: Token,
        web_id: String,
        event: lingxia_view_apple::lingxia_view::WebViewInbound,
    ) {
        on_page(token, move |page| page.host().webview_event(web_id, event));
    }

    fn sync_apple_webviews_ui(
        token: Token,
        mounts: &[lingxia_view_apple::lingxia_view::scene::webview::WebViewMount],
    ) {
        let items: Vec<serde_json::Value> = mounts
            .iter()
            .map(|m| {
                let clips: Vec<serde_json::Value> = m
                    .clips
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "bounds": c.bounds,
                            "radius": c.radius,
                            "radii": c.radii,
                        })
                    })
                    .collect();
                serde_json::json!({
                    "webId": m.web_id,
                    "bounds": m.bounds,
                    "visibleBounds": m.visible_bounds,
                    "radius": m.radius,
                    "radii": m.radii,
                    "clips": clips,
                    "occluders": m.occluders.iter().map(|c| serde_json::json!({
                        "bounds": c.bounds,
                        "radius": c.radius,
                        "radii": c.radii,
                    })).collect::<Vec<_>>(),
                    "degraded": m.degraded,
                    "accessibilityHidden": m.accessibility_hidden,
                    "handlesDrags": m.handles_drags,
                    "dark": m.dark,
                })
            })
            .collect();
        let json = serde_json::Value::Array(items).to_string();
        // iOS debug builds: with the adapter's `present` lines, shows each move lands in its
        // frame's turn (`turn=None` is a posted move, a frame late).
        #[cfg(all(debug_assertions, target_os = "ios"))]
        log::info!(
            target: "lingxia_view::websync",
            "move turn={:?} y={:?}",
            lingxia_view_apple::present_turn(),
            mounts.first().map(|m| m.bounds[1])
        );
        // Moved in the turn that presented their frame, the views and the frame show together.
        if lingxia_view_apple::presenting_with_transaction() {
            super::bridge::gpu_pages_sync_webviews(token, &json);
            return;
        }
        lingxia_view_apple::post_main(Box::new(move || {
            super::bridge::gpu_pages_sync_webviews(token, &json);
        }));
    }

    fn clear_apple_webviews_ui(token: Token) {
        lingxia_view_apple::post_main(Box::new(move || {
            super::bridge::gpu_pages_sync_webviews(token, "[]");
        }));
    }

    struct ApplePage {
        token: Token,
        port: lingxia_view_apple::lingxia_view::session::host::LogicPort,
        stale: lingxia_view_apple::lingxia_view::session::host::StaleMark,
    }

    impl NativePage for ApplePage {
        fn connect(&self, generation: GpuViewGeneration) -> Result<(), lingxia_error::Error> {
            on_page(self.token, move |page| {
                page.host().connect(ConnectionTicket::new(generation.get()))
            });
            Ok(())
        }
        fn deliver(
            &self,
            generation: GpuViewGeneration,
            message: lxapp::GpuViewMessage,
        ) -> Result<(), lingxia_error::Error> {
            self.port.deliver(
                ConnectionTicket::new(generation.get()),
                gpu_page::state::message_to_view(message),
            );
            Ok(())
        }
        fn write_state(
            &self,
            generation: GpuViewGeneration,
            write: lxapp::GpuStateWrite,
        ) -> Result<(), lingxia_error::Error> {
            self.port.write_state(
                ConnectionTicket::new(generation.get()),
                gpu_page::state::to_view(write),
            );
            Ok(())
        }
        fn request_leave(
            &self,
            generation: GpuViewGeneration,
            reason: &str,
        ) -> Result<(), lingxia_error::Error> {
            let reason = reason.to_owned();
            on_page(self.token, move |page| {
                page.host()
                    .request_leave(ConnectionTicket::new(generation.get()), reason)
            });
            Ok(())
        }
        fn update_environment(
            &self,
            update: &serde_json::Value,
        ) -> Result<(), lingxia_error::Error> {
            let chrome_changed = update.get("chrome").is_some();
            let token = self.token;
            let update = update.to_string();
            on_page(token, move |page| {
                if chrome_changed {
                    refresh_window_chrome_insets(token, page);
                }
                if let Err(error) = page.host().update_environment(&update) {
                    log::warn!("GPU environment update rejected: {error}");
                }
            });
            Ok(())
        }
        fn reload(&self, source: &str) -> Result<(), lingxia_error::Error> {
            self.stale.set();
            let source = source.to_owned();
            on_page(self.token, move |page| page.host().load(source));
            Ok(())
        }
        #[cfg(feature = "devtool")]
        fn swap_module(&self, source: &str) -> Result<(), lingxia_error::Error> {
            let source = source.to_owned();
            on_page(self.token, move |page| page.host().swap_module(source));
            Ok(())
        }
        fn park(&self) -> Result<(), lingxia_error::Error> {
            self.stale.set();
            on_page(self.token, |page| page.host().park());
            Ok(())
        }
        fn page_left(&self) -> Result<(), lingxia_error::Error> {
            on_page(self.token, |page| page.host().page_left());
            Ok(())
        }
        // A hidden Apple page is already trimmed under its cover; only giving up the layer and
        // the cover is left to do.
        fn retain_surface(&self, retained: bool) -> Result<(), lingxia_error::Error> {
            if !retained {
                let token = self.token;
                lingxia_view_apple::post_main(Box::new(move || {
                    super::bridge::gpu_pages_release_surface(token)
                }));
            }
            Ok(())
        }
        fn automation(&self, request: serde_json::Value, reply: AutomationReply) {
            automate(self.token, request, reply);
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    /// Answers automation `request` on page `token` after its presented frame. A screenshot
    /// is answered from the render thread: the main thread never waits for it.
    pub(super) fn automate(token: Token, request: serde_json::Value, reply: AutomationReply) {
        lingxia_view_apple::post_main(Box::new(move || {
            let mut reply = Some(reply);
            with_page(token, |page| {
                let Some(reply) = reply.take() else { return };
                if request["op"] == "windowKey" {
                    let key = request["key"].as_str().unwrap_or_default();
                    return reply(Ok(super::bridge::gpu_pages_window_key(token, key).into()));
                }
                if request["op"] != "screenshot" {
                    return reply(page.host().automation_request(&request));
                }
                let allow = request["allowNotReady"] == true;
                if let Err(error) = page.host().prepare_web_capture(allow) {
                    return reply(Err(error));
                }
                let not_ready = page
                    .host()
                    .first_frame_failure()
                    .unwrap_or_else(|| "E_PAGE_NOT_READY: no presented frame".into());
                page.screenshot_png(move |png| {
                    use base64::Engine;
                    reply(match png {
                        Ok(Some(png)) => Ok(serde_json::json!({
                            "png": base64::engine::general_purpose::STANDARD.encode(png)
                        })),
                        Ok(None) => Err(not_ready),
                        Err(error) => Err(error),
                    })
                });
            });
            if let Some(reply) = reply {
                reply(Err("page is not active".into()));
            }
        }));
    }

    struct Factory;

    impl NativeFactory for Factory {
        fn create(
            &self,
            token: Token,
            _: &PageInstance,
            request: Creation,
        ) -> Result<(), lingxia_error::Error> {
            lingxia_view_apple::post_main(Box::new(move || {
                let created = Page::new(token, Arc::new(Bridge), &request.worker, request.logic)
                    .map(|page| {
                        page.host().load(request.source);
                        let port = page.host().logic_port();
                        let stale = page.host().stale_mark();
                        PAGES.with(|pages| pages.borrow_mut().insert(token, page));
                        Arc::new(ApplePage { token, port, stale }) as Arc<dyn NativePage>
                    });
                gpu_page::created(token, created);
            }));
            Ok(())
        }

        fn dispose(&self, token: Token) {
            lingxia_view_apple::post_main(Box::new(move || {
                drop(remove_page(token));
                super::bridge::gpu_pages_dispose(token);
            }));
        }
    }

    /// Register the GPU page factory; called once at startup.
    pub(crate) fn install(data_dir: &str) {
        // Only an Intel Mac is judged by how it scrolls, so only it keeps a record.
        #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
        lingxia_view_apple::lingxia_view::renderer::glass_gate::install(Box::new(
            lingxia_view_apple::lingxia_view::renderer::sentinel::FileStore(
                std::path::Path::new(data_dir).join("lingxia-glass"),
            ),
        ));
        #[cfg(not(all(target_os = "macos", target_arch = "x86_64")))]
        let _ = data_dir;
        if lxapp::register_gpu_page_view_factory(Arc::new(gpu_page::Binding(Arc::new(Factory))))
            .is_err()
        {
            log::warn!("GPU page factory already registered");
        }
    }
}

use live::with_page;

#[cfg(test)]
mod tests {
    use super::tab_bar_shape;
    use lingxia_view_apple::lingxia_view::platform::ChromeShape;

    #[test]
    fn a_tab_bar_accepts_an_optional_selection_rect() {
        assert_eq!(
            tab_bar_shape(&[51.0, 816.0, 312.0, 60.0, 30.0]),
            Some(ChromeShape {
                rect: [51.0, 816.0, 312.0, 60.0],
                radius: 30.0,
                lens: None,
                solid: false,
            })
        );
        assert_eq!(
            tab_bar_shape(&[51., 816., 312., 60., 30., 4., 4., 60., 52.])
                .unwrap()
                .lens,
            Some([4., 4., 60., 52.])
        );
        assert_eq!(tab_bar_shape(&[]), None);
        assert_eq!(tab_bar_shape(&[0.0, 0.0, 414.0, 84.0]), None);
        assert_eq!(tab_bar_shape(&[0.0, 0.0, 414.0, 84.0, 0.0, 1.0]), None);
    }
}
