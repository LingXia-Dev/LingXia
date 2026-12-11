//! Video frames on a Vulkan device. The decoder's OH_NativeImage latches in a private GL context
//! and each frame is drawn into an RGBA OH_NativeBuffer, which Vulkan samples in place. A buffer
//! goes to Vulkan only once the EGL fence after its draw has signalled, a refresh later, so the
//! render thread never waits on the GPU. Render thread only.
use crate::blit::Blit;
pub use crate::blit::Image;
use lingxia_view::renderer::gpu::video::import_native_buffer;
use lingxia_view::renderer::gpu::wgpu;
use std::ffi::c_void;
use std::sync::OnceLock;

/// Frames in flight: the one Vulkan samples, the one whose fence is pending, the one drawn next.
const SLOTS: usize = 4;

#[derive(Default)]
pub struct Frames {
    blit: Option<Blit>,
    /// The device the slots' textures belong to.
    device: Option<wgpu::Device>,
    slots: Vec<Slot>,
    next: usize,
    size: [u32; 2],
    /// The slot drawn last and the fence its draw signals.
    pending: Option<(usize, *mut c_void)>,
}

// GL names, EGL objects and buffers are used on the render thread only.
unsafe impl Send for Frames {}

struct Slot {
    buffer: *mut c_void,
    client: *mut c_void,
    image: *mut c_void,
    color: u32,
    texture: wgpu::Texture,
}

impl Frames {
    /// A drawn frame waits for its fence.
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// The frame whose fence signalled, after latching and drawing `image`'s newest one of
    /// `size` behind a new fence.
    pub fn next(
        &mut self,
        device: &wgpu::Device,
        image: &mut dyn Image,
        size: [u32; 2],
    ) -> Result<Option<(wgpu::Texture, [u16; 2])>, String> {
        if size[0] == 0 || size[1] == 0 {
            return Ok(None);
        }
        let egl = egl()?;
        let _current = egl.enter();
        if self.blit.is_none() {
            let blit = unsafe { Blit::new()? };
            if let Err(error) = image.attach(blit.external()) {
                unsafe { blit.delete() };
                return Err(error);
            }
            self.blit = Some(blit);
        }
        if size != self.size || self.device.as_ref() != Some(device) {
            self.release_slots();
            for _ in 0..SLOTS {
                self.slots.push(unsafe { Slot::new(egl, device, size)? });
            }
            self.size = size;
            self.device = Some(device.clone());
        }
        let ready = match self.pending {
            Some((slot, sync)) if unsafe { egl.signalled(sync) } => {
                if !sync.is_null() {
                    unsafe { (egl.destroy_sync)(egl.display, sync) };
                }
                self.pending = None;
                Some(slot)
            }
            _ => None,
        };
        if self.pending.is_none()
            && let Some(matrix) = image.latch()?
        {
            let index = self.next;
            self.next = (self.next + 1) % self.slots.len();
            let blit = self.blit.as_ref().ok_or("VIDEO_DECODE: no GL")?;
            unsafe { blit.draw(self.slots[index].color, size, &matrix)? };
            let sync =
                unsafe { (egl.create_sync)(egl.display, EGL_SYNC_FENCE_KHR, std::ptr::null()) };
            if sync.is_null() {
                unsafe { glFinish() };
            }
            self.pending = Some((index, sync));
        }
        Ok(ready.map(|slot| {
            (
                self.slots[slot].texture.clone(),
                [size[0].min(65535) as u16, size[1].min(65535) as u16],
            )
        }))
    }

    /// Detaches `image` and frees everything in the private context.
    pub fn release(&mut self, image: &mut dyn Image) {
        let Some(blit) = self.blit.take() else {
            return;
        };
        let Ok(egl) = egl() else { return };
        let _current = egl.enter();
        image.detach();
        self.release_slots();
        unsafe {
            if glIsTexture(blit.external()) != 0 {
                glDeleteTextures(1, &blit.external());
            }
            blit.delete_pipeline();
        }
    }

    /// Our context is current.
    fn release_slots(&mut self) {
        let Ok(egl) = egl() else { return };
        if let Some((_, sync)) = self.pending.take()
            && !sync.is_null()
        {
            unsafe { (egl.destroy_sync)(egl.display, sync) };
        }
        for slot in self.slots.drain(..) {
            unsafe {
                glDeleteTextures(1, &slot.color);
                (egl.destroy_image)(egl.display, slot.image);
                OH_NativeWindow_DestroyNativeWindowBuffer(slot.client);
                OH_NativeBuffer_Unreference(slot.buffer);
            }
        }
        self.next = 0;
        self.size = [0, 0];
        self.device = None;
    }
}

impl Slot {
    unsafe fn new(egl: &Egl, device: &wgpu::Device, size: [u32; 2]) -> Result<Self, String> {
        unsafe {
            let config = NativeBufferConfig {
                width: size[0] as i32,
                height: size[1] as i32,
                format: NATIVEBUFFER_PIXEL_FMT_RGBA_8888,
                usage: NATIVEBUFFER_USAGE_HW_RENDER | NATIVEBUFFER_USAGE_HW_TEXTURE,
                stride: 0,
            };
            let buffer = OH_NativeBuffer_Alloc(&config);
            if buffer.is_null() {
                return Err("VIDEO_DECODE: OH_NativeBuffer_Alloc failed".into());
            }
            let client = OH_NativeWindow_CreateNativeWindowBufferFromNativeBuffer(buffer);
            if client.is_null() {
                OH_NativeBuffer_Unreference(buffer);
                return Err("VIDEO_DECODE: no window buffer for the frame".into());
            }
            let attributes = [EGL_IMAGE_PRESERVED_KHR, 1, EGL_NONE];
            let image = (egl.create_image)(
                egl.display,
                std::ptr::null_mut(),
                EGL_NATIVE_BUFFER_OHOS,
                client,
                attributes.as_ptr(),
            );
            if image.is_null() {
                OH_NativeWindow_DestroyNativeWindowBuffer(client);
                OH_NativeBuffer_Unreference(buffer);
                return Err(format!(
                    "VIDEO_DECODE: eglCreateImageKHR {:#x}",
                    eglGetError()
                ));
            }
            let mut color = 0;
            glGenTextures(1, &mut color);
            glBindTexture(GL_TEXTURE_2D, color);
            (egl.target_texture)(GL_TEXTURE_2D, image);
            glBindTexture(GL_TEXTURE_2D, 0);
            match import_native_buffer(device, buffer, size) {
                Ok(texture) => Ok(Self {
                    buffer,
                    client,
                    image,
                    color,
                    texture,
                }),
                Err(error) => {
                    glDeleteTextures(1, &color);
                    (egl.destroy_image)(egl.display, image);
                    OH_NativeWindow_DestroyNativeWindowBuffer(client);
                    OH_NativeBuffer_Unreference(buffer);
                    Err(format!("VIDEO_DECODE: {error}"))
                }
            }
        }
    }
}

type CreateImage =
    unsafe extern "C" fn(*mut c_void, *mut c_void, u32, *mut c_void, *const i32) -> *mut c_void;
type DestroyImage = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;
type TargetTexture = unsafe extern "C" fn(u32, *mut c_void);
type CreateSync = unsafe extern "C" fn(*mut c_void, u32, *const i32) -> *mut c_void;
type ClientWaitSync = unsafe extern "C" fn(*mut c_void, *mut c_void, i32, u64) -> i32;
type DestroySync = unsafe extern "C" fn(*mut c_void, *mut c_void) -> u32;

/// The video GL context, current on the render thread only while a frame is drawn.
struct Egl {
    display: *mut c_void,
    context: *mut c_void,
    surface: *mut c_void,
    create_image: CreateImage,
    destroy_image: DestroyImage,
    target_texture: TargetTexture,
    create_sync: CreateSync,
    client_wait_sync: ClientWaitSync,
    destroy_sync: DestroySync,
}

unsafe impl Send for Egl {}
unsafe impl Sync for Egl {}

static EGL: OnceLock<Result<Egl, String>> = OnceLock::new();

fn egl() -> Result<&'static Egl, String> {
    EGL.get_or_init(|| unsafe { Egl::new() })
        .as_ref()
        .map_err(Clone::clone)
}

/// Restores the context that was current before [`Egl::enter`]; with none, ours stays.
struct Current {
    previous: Option<[*mut c_void; 4]>,
}

impl Drop for Current {
    fn drop(&mut self) {
        if let Some([display, draw, read, context]) = self.previous {
            unsafe { eglMakeCurrent(display, draw, read, context) };
        }
    }
}

impl Egl {
    unsafe fn new() -> Result<Self, String> {
        unsafe {
            let display = eglGetDisplay(std::ptr::null_mut());
            if display.is_null()
                || eglInitialize(display, std::ptr::null_mut(), std::ptr::null_mut()) == 0
            {
                return Err("VIDEO_DECODE: no EGL display".into());
            }
            let attributes = [
                EGL_RENDERABLE_TYPE,
                EGL_OPENGL_ES3_BIT,
                EGL_SURFACE_TYPE,
                EGL_PBUFFER_BIT,
                EGL_RED_SIZE,
                8,
                EGL_GREEN_SIZE,
                8,
                EGL_BLUE_SIZE,
                8,
                EGL_ALPHA_SIZE,
                8,
                EGL_NONE,
            ];
            let mut config = std::ptr::null_mut();
            let mut count = 0;
            if eglChooseConfig(display, attributes.as_ptr(), &mut config, 1, &mut count) == 0
                || count == 0
            {
                return Err("VIDEO_DECODE: no EGL config".into());
            }
            let context_attributes = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
            let context = eglCreateContext(
                display,
                config,
                std::ptr::null_mut(),
                context_attributes.as_ptr(),
            );
            if context.is_null() {
                return Err(format!(
                    "VIDEO_DECODE: eglCreateContext {:#x}",
                    eglGetError()
                ));
            }
            let surface_attributes = [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE];
            let surface = eglCreatePbufferSurface(display, config, surface_attributes.as_ptr());
            if surface.is_null() {
                return Err(format!(
                    "VIDEO_DECODE: eglCreatePbufferSurface {:#x}",
                    eglGetError()
                ));
            }
            macro_rules! proc {
                ($name:literal, $kind:ty) => {{
                    let address = eglGetProcAddress($name.as_ptr());
                    if address.is_null() {
                        return Err(format!("VIDEO_DECODE: no {:?}", $name));
                    }
                    std::mem::transmute::<*mut c_void, $kind>(address)
                }};
            }
            Ok(Self {
                display,
                context,
                surface,
                create_image: proc!(c"eglCreateImageKHR", CreateImage),
                destroy_image: proc!(c"eglDestroyImageKHR", DestroyImage),
                target_texture: proc!(c"glEGLImageTargetTexture2DOES", TargetTexture),
                create_sync: proc!(c"eglCreateSyncKHR", CreateSync),
                client_wait_sync: proc!(c"eglClientWaitSyncKHR", ClientWaitSync),
                destroy_sync: proc!(c"eglDestroySyncKHR", DestroySync),
            })
        }
    }

    /// The fence has signalled, without waiting; a missing fence means `glFinish` ran.
    unsafe fn signalled(&self, sync: *mut c_void) -> bool {
        sync.is_null()
            || unsafe { (self.client_wait_sync)(self.display, sync, 0, 0) }
                == EGL_CONDITION_SATISFIED_KHR
    }

    fn enter(&self) -> Current {
        unsafe {
            let context = eglGetCurrentContext();
            if context == self.context {
                return Current { previous: None };
            }
            let previous = (!context.is_null()).then(|| {
                [
                    eglGetCurrentDisplay(),
                    eglGetCurrentSurface(EGL_DRAW),
                    eglGetCurrentSurface(EGL_READ),
                    context,
                ]
            });
            eglMakeCurrent(self.display, self.surface, self.surface, self.context);
            Current { previous }
        }
    }
}

const EGL_NONE: i32 = 0x3038;
const EGL_RENDERABLE_TYPE: i32 = 0x3040;
const EGL_OPENGL_ES3_BIT: i32 = 0x40;
const EGL_SURFACE_TYPE: i32 = 0x3033;
const EGL_PBUFFER_BIT: i32 = 0x1;
const EGL_RED_SIZE: i32 = 0x3024;
const EGL_GREEN_SIZE: i32 = 0x3023;
const EGL_BLUE_SIZE: i32 = 0x3022;
const EGL_ALPHA_SIZE: i32 = 0x3021;
const EGL_WIDTH: i32 = 0x3057;
const EGL_HEIGHT: i32 = 0x3056;
const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
const EGL_DRAW: i32 = 0x3059;
const EGL_READ: i32 = 0x305A;
const EGL_NATIVE_BUFFER_OHOS: u32 = 0x34E1;
const EGL_IMAGE_PRESERVED_KHR: i32 = 0x30D2;
const EGL_SYNC_FENCE_KHR: u32 = 0x30F9;
const EGL_CONDITION_SATISFIED_KHR: i32 = 0x30F6;

const GL_TEXTURE_2D: u32 = 0x0DE1;

const NATIVEBUFFER_PIXEL_FMT_RGBA_8888: i32 = 12;
const NATIVEBUFFER_USAGE_HW_RENDER: i32 = 1 << 8;
const NATIVEBUFFER_USAGE_HW_TEXTURE: i32 = 1 << 9;

/// `OH_NativeBuffer_Config`.
#[repr(C)]
struct NativeBufferConfig {
    width: i32,
    height: i32,
    format: i32,
    usage: i32,
    stride: i32,
}

#[link(name = "native_buffer")]
unsafe extern "C" {
    fn OH_NativeBuffer_Alloc(config: *const NativeBufferConfig) -> *mut c_void;
    fn OH_NativeBuffer_Unreference(buffer: *mut c_void) -> i32;
}

#[link(name = "native_window")]
unsafe extern "C" {
    fn OH_NativeWindow_CreateNativeWindowBufferFromNativeBuffer(buffer: *mut c_void)
    -> *mut c_void;
    fn OH_NativeWindow_DestroyNativeWindowBuffer(buffer: *mut c_void);
}

#[link(name = "EGL")]
unsafe extern "C" {
    fn eglGetDisplay(id: *mut c_void) -> *mut c_void;
    fn eglInitialize(display: *mut c_void, major: *mut i32, minor: *mut i32) -> u32;
    fn eglChooseConfig(
        display: *mut c_void,
        attributes: *const i32,
        configs: *mut *mut c_void,
        size: i32,
        count: *mut i32,
    ) -> u32;
    fn eglCreateContext(
        display: *mut c_void,
        config: *mut c_void,
        share: *mut c_void,
        attributes: *const i32,
    ) -> *mut c_void;
    fn eglCreatePbufferSurface(
        display: *mut c_void,
        config: *mut c_void,
        attributes: *const i32,
    ) -> *mut c_void;
    fn eglMakeCurrent(
        display: *mut c_void,
        draw: *mut c_void,
        read: *mut c_void,
        context: *mut c_void,
    ) -> u32;
    fn eglGetCurrentContext() -> *mut c_void;
    fn eglGetCurrentDisplay() -> *mut c_void;
    fn eglGetCurrentSurface(which: i32) -> *mut c_void;
    fn eglGetProcAddress(name: *const std::ffi::c_char) -> *mut c_void;
    fn eglGetError() -> i32;
}

#[link(name = "GLESv3")]
unsafe extern "C" {
    fn glGenTextures(count: i32, names: *mut u32);
    fn glDeleteTextures(count: i32, names: *const u32);
    fn glIsTexture(name: u32) -> u8;
    fn glBindTexture(target: u32, name: u32);
    fn glFinish();
}
