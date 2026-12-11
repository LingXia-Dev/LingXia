//! Draws a decoder's latched external-OES image into a 2D texture, in the current GL context.
use std::ffi::CStr;

/// The platform image a decoder writes, driven in the current GL context.
pub trait Image {
    /// Attaches the image to external texture `external`.
    fn attach(&mut self, external: u32) -> Result<(), String>;
    /// Detaches the image; the context may then delete the external texture.
    fn detach(&mut self);
    /// Latches the newest decoded frame: its texture transform, or `None` with none new.
    fn latch(&mut self) -> Result<Option<[f32; 16]>, String>;
}

/// Draws a latched external-OES frame into a 2D texture in the current GL context.
pub(crate) struct Blit {
    external: u32,
    program: u32,
    transform: i32,
    framebuffer: u32,
}

const VERTEX: &CStr = c"#version 300 es
uniform mat4 transform;
out vec2 uv;
void main() {
    vec2 p = vec2(float(gl_VertexID & 1), float(gl_VertexID >> 1));
    uv = (transform * vec4(p.x, 1.0 - p.y, 0.0, 1.0)).xy;
    gl_Position = vec4(p * 2.0 - 1.0, 0.0, 1.0);
}";

const FRAGMENT: &CStr = c"#version 300 es
#extension GL_OES_EGL_image_external_essl3 : require
precision mediump float;
uniform samplerExternalOES frame;
in vec2 uv;
out vec4 color;
void main() { color = texture(frame, uv); }";

impl Blit {
    /// # Safety
    /// A GLES 3 context is current; the names belong to it.
    pub(crate) unsafe fn new() -> Result<Self, String> {
        unsafe {
            let vertex = shader(GL_VERTEX_SHADER, VERTEX)?;
            let fragment = match shader(GL_FRAGMENT_SHADER, FRAGMENT) {
                Ok(fragment) => fragment,
                Err(error) => {
                    glDeleteShader(vertex);
                    return Err(error);
                }
            };
            let program = glCreateProgram();
            glAttachShader(program, vertex);
            glAttachShader(program, fragment);
            glLinkProgram(program);
            glDeleteShader(vertex);
            glDeleteShader(fragment);
            let mut linked = 0;
            glGetProgramiv(program, GL_LINK_STATUS, &mut linked);
            if linked == 0 {
                glDeleteProgram(program);
                return Err("VIDEO_DECODE: blit program did not link".into());
            }
            let transform = glGetUniformLocation(program, c"transform".as_ptr());
            let mut external = 0;
            glGenTextures(1, &mut external);
            glBindTexture(GL_TEXTURE_EXTERNAL_OES, external);
            glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
            glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
            glBindTexture(GL_TEXTURE_EXTERNAL_OES, 0);
            let mut framebuffer = 0;
            glGenFramebuffers(1, &mut framebuffer);
            Ok(Self {
                external,
                program,
                transform,
                framebuffer,
            })
        }
    }

    /// The external texture the decoder's image attaches to.
    pub(crate) fn external(&self) -> u32 {
        self.external
    }

    /// Deletes the program and framebuffer; the external texture goes with its image.
    ///
    /// # Safety
    /// The context that made the names is current.
    pub(crate) unsafe fn delete_pipeline(&self) {
        unsafe {
            glDeleteProgram(self.program);
            glDeleteFramebuffers(1, &self.framebuffer);
        }
    }

    /// Deletes everything, for a blit no image was attached to.
    ///
    /// # Safety
    /// The context that made the names is current.
    pub(crate) unsafe fn delete(&self) {
        unsafe {
            glDeleteTextures(1, &self.external);
            self.delete_pipeline();
        }
    }

    /// Draws the latched frame into `color`.
    ///
    /// # Safety
    /// The context that made the names is current and `color` is a 2D texture of `size`.
    pub(crate) unsafe fn draw(
        &self,
        color: u32,
        size: [u32; 2],
        matrix: &[f32; 16],
    ) -> Result<(), String> {
        unsafe {
            glBindFramebuffer(GL_FRAMEBUFFER, self.framebuffer);
            glFramebufferTexture2D(
                GL_FRAMEBUFFER,
                GL_COLOR_ATTACHMENT0,
                GL_TEXTURE_2D,
                color,
                0,
            );
            let complete = glCheckFramebufferStatus(GL_FRAMEBUFFER) == GL_FRAMEBUFFER_COMPLETE;
            if complete {
                glViewport(0, 0, size[0] as i32, size[1] as i32);
                glDisable(GL_BLEND);
                glDisable(GL_SCISSOR_TEST);
                glDisable(GL_DEPTH_TEST);
                glDisable(GL_STENCIL_TEST);
                glDisable(GL_CULL_FACE);
                glColorMask(1, 1, 1, 1);
                glUseProgram(self.program);
                glUniformMatrix4fv(self.transform, 1, 0, matrix.as_ptr());
                glActiveTexture(GL_TEXTURE0);
                glBindTexture(GL_TEXTURE_EXTERNAL_OES, self.external);
                glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
                glBindTexture(GL_TEXTURE_EXTERNAL_OES, 0);
                glUseProgram(0);
            }
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, 0, 0);
            glBindFramebuffer(GL_FRAMEBUFFER, 0);
            glFlush();
            if complete {
                Ok(())
            } else {
                Err("VIDEO_DECODE: the frame texture is not renderable".into())
            }
        }
    }
}

unsafe fn shader(kind: u32, source: &CStr) -> Result<u32, String> {
    unsafe {
        let shader = glCreateShader(kind);
        let text = source.as_ptr();
        glShaderSource(shader, 1, &text, std::ptr::null());
        glCompileShader(shader);
        let mut compiled = 0;
        glGetShaderiv(shader, GL_COMPILE_STATUS, &mut compiled);
        if compiled == 0 {
            let mut log = [0u8; 512];
            let mut length = 0;
            glGetShaderInfoLog(
                shader,
                log.len() as i32,
                &mut length,
                log.as_mut_ptr().cast(),
            );
            glDeleteShader(shader);
            let length = (length.max(0) as usize).min(log.len());
            return Err(format!(
                "VIDEO_DECODE: shader: {}",
                String::from_utf8_lossy(&log[..length])
            ));
        }
        Ok(shader)
    }
}

const GL_TEXTURE_EXTERNAL_OES: u32 = 0x8D65;
const GL_TEXTURE_2D: u32 = 0x0DE1;
const GL_TEXTURE_MIN_FILTER: u32 = 0x2801;
const GL_TEXTURE_MAG_FILTER: u32 = 0x2800;
const GL_TEXTURE_WRAP_S: u32 = 0x2802;
const GL_TEXTURE_WRAP_T: u32 = 0x2803;
const GL_LINEAR: i32 = 0x2601;
const GL_CLAMP_TO_EDGE: i32 = 0x812F;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;
const GL_VERTEX_SHADER: u32 = 0x8B31;
const GL_FRAGMENT_SHADER: u32 = 0x8B30;
const GL_COMPILE_STATUS: u32 = 0x8B81;
const GL_LINK_STATUS: u32 = 0x8B82;
const GL_TRIANGLE_STRIP: u32 = 0x0005;
const GL_TEXTURE0: u32 = 0x84C0;
const GL_BLEND: u32 = 0x0BE2;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_DEPTH_TEST: u32 = 0x0B71;
const GL_STENCIL_TEST: u32 = 0x0B90;
const GL_CULL_FACE: u32 = 0x0B44;

#[link(name = "GLESv3")]
unsafe extern "C" {
    fn glGenTextures(count: i32, names: *mut u32);
    fn glDeleteTextures(count: i32, names: *const u32);
    fn glBindTexture(target: u32, name: u32);
    fn glTexParameteri(target: u32, name: u32, value: i32);
    fn glGenFramebuffers(count: i32, names: *mut u32);
    fn glDeleteFramebuffers(count: i32, names: *const u32);
    fn glBindFramebuffer(target: u32, name: u32);
    fn glFramebufferTexture2D(target: u32, attachment: u32, kind: u32, texture: u32, level: i32);
    fn glCheckFramebufferStatus(target: u32) -> u32;
    fn glCreateShader(kind: u32) -> u32;
    fn glShaderSource(
        shader: u32,
        count: i32,
        sources: *const *const std::ffi::c_char,
        lengths: *const i32,
    );
    fn glCompileShader(shader: u32);
    fn glGetShaderiv(shader: u32, name: u32, value: *mut i32);
    fn glGetShaderInfoLog(shader: u32, size: i32, length: *mut i32, log: *mut std::ffi::c_char);
    fn glDeleteShader(shader: u32);
    fn glCreateProgram() -> u32;
    fn glAttachShader(program: u32, shader: u32);
    fn glLinkProgram(program: u32);
    fn glGetProgramiv(program: u32, name: u32, value: *mut i32);
    fn glDeleteProgram(program: u32);
    fn glGetUniformLocation(program: u32, name: *const std::ffi::c_char) -> i32;
    fn glUseProgram(program: u32);
    fn glUniformMatrix4fv(location: i32, count: i32, transpose: u8, value: *const f32);
    fn glActiveTexture(unit: u32);
    fn glViewport(x: i32, y: i32, width: i32, height: i32);
    fn glDisable(capability: u32);
    fn glColorMask(red: u8, green: u8, blue: u8, alpha: u8);
    fn glDrawArrays(mode: u32, first: i32, count: i32);
    fn glFlush();
}
