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

/// `ARect`.
#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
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

/// Copies `pixels` (premultiplied RGBA rows of `width`) into the surface and posts it. With
/// `dirty` (`[x0, y0, x1, y1]`), only that box changed since the frame the surface last
/// showed: the system keeps the rest from it.
///
/// # Safety
/// `env` must be this thread's JNI environment and `surface` a live `android.view.Surface`.
pub(super) unsafe fn present(
    env: *mut jni::sys::JNIEnv,
    surface: jni::sys::jobject,
    pixels: &[u8],
    width: u16,
    height: u16,
    dirty: Option<[u16; 4]>,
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
            dirty,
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
    dirty: Option<[u16; 4]>,
) -> Present {
    let format = unsafe { ANativeWindow_getFormat(window) };
    if format != RGBA_8888 && format != RGBX_8888 {
        return Present::Unsupported;
    }
    if pixels.len() < width * height * 4 {
        return Present::Refused;
    }
    let mut buffer = MaybeUninit::<Buffer>::zeroed();
    // The lock may grow the box (another buffer, a new size): it says which pixels to write.
    let mut rect = dirty.map(|[x0, y0, x1, y1]| Rect {
        left: i32::from(x0),
        top: i32::from(y0),
        right: i32::from(x1),
        bottom: i32::from(y1),
    });
    let rect_ptr = rect
        .as_mut()
        .map_or(std::ptr::null_mut(), |rect| std::ptr::from_mut(rect).cast());
    if unsafe { ANativeWindow_lock(window, buffer.as_mut_ptr(), rect_ptr) } != 0 {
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
    let (columns, rows) = (width.min(buffer_width), height.min(buffer_height));
    let clamp = |v: i32, max: usize| usize::try_from(v).unwrap_or(0).min(max);
    let (x0, y0, x1, y1) = rect.map_or((0, 0, buffer_width, buffer_height), |r| {
        (
            clamp(r.left, buffer_width),
            clamp(r.top, buffer_height),
            clamp(r.right, buffer_width),
            clamp(r.bottom, buffer_height),
        )
    });
    // Inside the box the buffer holds an older frame: what this frame does not reach (a resize
    // in flight) is cleared rather than shown stale.
    for row in y0..y1 {
        // SAFETY: the locked buffer holds `stride` bytes per row for `buffer_height` rows,
        // `x0 <= x1 <= buffer_width`, and a source row below `rows` lies inside `pixels`.
        unsafe {
            let target = bits.add(row * stride + x0 * 4);
            let end = if row < rows {
                columns.clamp(x0, x1)
            } else {
                x0
            };
            let copied = (end - x0) * 4;
            if copied > 0 {
                let source = pixels.as_ptr().add((row * width + x0) * 4);
                std::ptr::copy_nonoverlapping(source, target, copied);
            }
            std::ptr::write_bytes(target.add(copied), 0, (x1 - x0) * 4 - copied);
        }
    }
    unsafe { ANativeWindow_unlockAndPost(window) };
    Present::Shown
}
