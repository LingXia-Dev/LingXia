//! CPU frames written straight into the page's `Surface` buffer: no Java bitmap to fill and
//! draw again, so a frame costs one copy of its rows.
use std::ffi::c_void;
use std::mem::MaybeUninit;

/// `ANativeWindow_Buffer`.
#[repr(C)]
struct Buffer {
    width: i32,
    height: i32,
    stride: i32,
    format: i32,
    bits: *mut c_void,
    reserved: [u32; 6],
}

#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
    fn ANativeWindow_getFormat(window: *mut c_void) -> i32;
    fn ANativeWindow_lock(window: *mut c_void, buffer: *mut Buffer, dirty: *mut c_void) -> i32;
    fn ANativeWindow_unlockAndPost(window: *mut c_void) -> i32;
}

const RGBA_8888: i32 = 1;
const RGBX_8888: i32 = 2;

pub(super) enum Present {
    Shown,
    /// The surface could not take a frame now; the host prepares again.
    Refused,
    /// A buffer format the RGBA rows cannot be copied into; Java draws the frame instead.
    Unsupported,
}

/// Copies `pixels` (premultiplied RGBA rows of `width`) into the surface and posts it. The lock
/// keeps nothing for us (asked to keep the last frame outside a box, it waits for that frame's
/// buffer and copies it back, which costs more than writing every row): `kept` says what the
/// buffer it gives already holds, and only what changed since is written.
///
/// # Safety
/// `env` must be this thread's JNI environment and `surface` a live `android.view.Surface`.
pub(super) unsafe fn present(
    env: *mut jni::sys::JNIEnv,
    surface: jni::sys::jobject,
    pixels: &[u8],
    width: u16,
    height: u16,
    kept: &mut super::buffer_age::Kept,
) -> Present {
    // A reference per frame: the window can never outlive the Java surface it came from.
    let window = unsafe { ANativeWindow_fromSurface(env.cast(), surface.cast()) };
    if window.is_null() {
        return Present::Refused;
    }
    let shown = unsafe {
        write(
            window,
            pixels,
            usize::from(width),
            usize::from(height),
            kept,
        )
    };
    unsafe { ANativeWindow_release(window) };
    shown
}

unsafe fn write(
    window: *mut c_void,
    pixels: &[u8],
    width: usize,
    height: usize,
    kept: &mut super::buffer_age::Kept,
) -> Present {
    let format = unsafe { ANativeWindow_getFormat(window) };
    if format != RGBA_8888 && format != RGBX_8888 {
        return Present::Unsupported;
    }
    if pixels.len() < width * height * 4 {
        return Present::Refused;
    }
    let mut buffer = MaybeUninit::<Buffer>::zeroed();
    if unsafe { ANativeWindow_lock(window, buffer.as_mut_ptr(), std::ptr::null_mut()) } != 0 {
        return Present::Refused;
    }
    // SAFETY: a successful lock filled the buffer.
    let buffer = unsafe { buffer.assume_init() };
    let bits = buffer.bits.cast::<u8>();
    let (buffer_width, buffer_height) = (
        usize::try_from(buffer.width).unwrap_or(0),
        usize::try_from(buffer.height).unwrap_or(0),
    );
    let stride = usize::try_from(buffer.stride).unwrap_or(0) * 4;
    if bits.is_null() || stride < buffer_width * 4 {
        // Nothing can be written: post the buffer anyway, as a lock must be released.
        unsafe { ANativeWindow_unlockAndPost(window) };
        return Present::Refused;
    }
    let key = (bits as usize, [buffer_width, buffer_height, stride]);
    let stale = kept
        .stale(key)
        .filter(|_| (width, height) == (buffer_width, buffer_height));
    // Only what changed since the frame the buffer holds; else every row, clearing what the
    // frame does not reach (a resize in flight) rather than showing it stale.
    let ([x0, y0, x1, y1], whole) = match stale {
        Some([x0, y0, x1, y1]) => ([x0, y0, x1.min(width), y1.min(height)], false),
        None => ([0, 0, buffer_width, buffer_height], true),
    };
    if y0 < y1 && x0 < x1 {
        let (columns, rows) = (width.min(buffer_width), height.min(buffer_height));
        // SAFETY: the locked buffer holds `stride` bytes for each of its rows, the last at
        // least `buffer_width * 4`, and `y1 <= buffer_height`; nothing else writes it until
        // the post below.
        let target = unsafe {
            std::slice::from_raw_parts_mut(
                bits.add(y0 * stride),
                (y1 - y0 - 1) * stride + buffer_width * 4,
            )
        };
        let bytes = (y1 - y0) * (x1 - x0) * 4;
        lingxia_view::renderer::raster::in_row_pieces(target, stride, bytes, &|first, piece| {
            for (k, line) in piece.chunks_mut(stride).enumerate() {
                let row = y0 + first + k;
                if !whole {
                    let source = &pixels[(row * width + x0) * 4..(row * width + x1) * 4];
                    line[x0 * 4..x1 * 4].copy_from_slice(source);
                    continue;
                }
                let copied = if row < rows { columns * 4 } else { 0 };
                line[..copied].copy_from_slice(&pixels[row * width * 4..][..copied]);
                line[copied..buffer_width * 4].fill(0);
            }
        });
    }
    // A buffer that did not post never shows: the host draws the frame again.
    if unsafe { ANativeWindow_unlockAndPost(window) } != 0 {
        return Present::Refused;
    }
    kept.hold(key);
    Present::Shown
}
