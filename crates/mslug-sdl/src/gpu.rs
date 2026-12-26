//! CRT filters on the GPU.
//!
//! The same as `mslug_core::post`, in a shader (`crt.glsl`) drawn with OpenGL
//! over the window of the SDL2 renderer: only the game's picture is uploaded
//! and the rest of the interface stays with SDL. If the renderer is not OpenGL
//! or the shader does not compile, [`Gpu::new`] returns an error and the filter
//! is computed on the CPU (`MSLUG_GPU=0` forces it).

use mslug_core::post::{glow_argb, Preset, Quality};
use sdl2::rect::Rect;
use sdl2::render::WindowCanvas;
use sdl2::VideoSubsystem;
use std::ffi::{c_char, c_void, CString};

const SHADER: &str = include_str!("crt.glsl");
/// Picture height from which the phosphor mask takes two pixels (in 4K, at a
/// single pixel, it would hardly be seen).
const MASK_H: f32 = 1440.0;

type Enum = u32;
type Int = i32;

const TEXTURE_2D: Enum = 0x0DE1;
const TEXTURE0: Enum = 0x84C0;
const NEAREST: Int = 0x2600;
const CLAMP_TO_EDGE: Int = 0x812F;
const TEXTURE_MAG_FILTER: Enum = 0x2800;
const TEXTURE_MIN_FILTER: Enum = 0x2801;
const TEXTURE_WRAP_S: Enum = 0x2802;
const TEXTURE_WRAP_T: Enum = 0x2803;
const RGBA: Enum = 0x1908;
const RGBA8: Int = 0x8058;
const BGRA: Enum = 0x80E1;
const UNSIGNED_INT_8_8_8_8: Enum = 0x8035;
const UNSIGNED_INT_8_8_8_8_REV: Enum = 0x8367;
const UNPACK_ROW_LENGTH: Enum = 0x0CF2;
const UNPACK_SKIP_ROWS: Enum = 0x0CF3;
const UNPACK_SKIP_PIXELS: Enum = 0x0CF4;
const UNPACK_ALIGNMENT: Enum = 0x0CF5;
const FRAGMENT_SHADER: Enum = 0x8B30;
const COMPILE_STATUS: Enum = 0x8B81;
const LINK_STATUS: Enum = 0x8B82;
const CURRENT_PROGRAM: Enum = 0x8B8D;
const BLEND: Enum = 0x0BE2;
const SCISSOR_TEST: Enum = 0x0C11;
/// Viewport, enables, blending, textures and clipping.
const SAVED: u32 = 0x0800 | 0x2000 | 0x4000 | 0x0004_0000 | 0x0008_0000;
/// `GL_CLIENT_PIXEL_STORE_BIT`.
const SAVED_CLIENT: u32 = 1;

/// Declares the table of OpenGL functions and its loading.
macro_rules! gl_table {
    ($($field:ident = $name:literal ($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        struct Gl { $($field: unsafe extern "system" fn($($arg),*) $(-> $ret)?,)* }
        impl Gl {
            fn load(video: &VideoSubsystem) -> Result<Self, String> {
                Ok(Self { $($field: {
                    let p = video.gl_get_proc_address($name);
                    if p.is_null() {
                        return Err(format!("{} is missing", $name));
                    }
                    // SAFETY: the signature is that of the OpenGL specification.
                    unsafe { std::mem::transmute::<*const (), unsafe extern "system" fn($($arg),*) $(-> $ret)?>(p) }
                },)* })
            }
        }
    };
}

gl_table! {
    push_attrib = "glPushAttrib"(u32);
    pop_attrib = "glPopAttrib"();
    push_client_attrib = "glPushClientAttrib"(u32);
    pop_client_attrib = "glPopClientAttrib"();
    disable = "glDisable"(Enum);
    viewport = "glViewport"(Int, Int, Int, Int);
    rectf = "glRectf"(f32, f32, f32, f32);
    get_integer = "glGetIntegerv"(Enum, *mut Int);
    pixel_store = "glPixelStorei"(Enum, Int);
    gen_textures = "glGenTextures"(Int, *mut u32);
    bind_texture = "glBindTexture"(Enum, u32);
    tex_parameter = "glTexParameteri"(Enum, Enum, Int);
    tex_image = "glTexImage2D"(Enum, Int, Int, Int, Int, Int, Enum, Enum, *const c_void);
    active_texture = "glActiveTexture"(Enum);
    create_shader = "glCreateShader"(Enum) -> u32;
    shader_source = "glShaderSource"(u32, Int, *const *const c_char, *const Int);
    compile_shader = "glCompileShader"(u32);
    get_shader = "glGetShaderiv"(u32, Enum, *mut Int);
    shader_log = "glGetShaderInfoLog"(u32, Int, *mut Int, *mut c_char);
    delete_shader = "glDeleteShader"(u32);
    create_program = "glCreateProgram"() -> u32;
    attach_shader = "glAttachShader"(u32, u32);
    link_program = "glLinkProgram"(u32);
    get_program = "glGetProgramiv"(u32, Enum, *mut Int);
    use_program = "glUseProgram"(u32);
    uniform_location = "glGetUniformLocation"(u32, *const c_char) -> Int;
    uniform1i = "glUniform1i"(Int, Int);
    uniform4f = "glUniform4f"(Int, f32, f32, f32, f32);
    uniform2f = "glUniform2f"(Int, f32, f32);
    uniform1f = "glUniform1f"(Int, f32);
}

/// Asks SDL for the OpenGL renderer (on Windows the default is Direct3D). Must
/// be called before creating the `canvas`; if there is no OpenGL, SDL picks
/// another one. `SDL_RENDER_DRIVER` in the environment overrides this.
pub fn request() {
    if enabled() {
        sdl2::hint::set("SDL_RENDER_DRIVER", "opengl");
        // When a specific renderer is requested, SDL stops batching the draws.
        sdl2::hint::set("SDL_RENDER_BATCHING", "1");
    }
}

fn enabled() -> bool {
    std::env::var_os("MSLUG_GPU").is_none_or(|v| v != "0")
}

/// The game's picture in `0xRRGGBBAA`: `w × h` pixels from column `x0` of rows
/// of `stride`.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub px: &'a [u32],
    pub stride: usize,
    pub x0: usize,
    pub w: usize,
    pub h: usize,
}

/// Locations of the shader's `uniform`s.
struct Uniforms {
    origin: Int,
    dsize: Int,
    src: Int,
    gsize: Int,
    cell: Int,
    p0: Int,
    p1: Int,
    p2: Int,
    p3: Int,
    cab: Int,
}

/// Filter prepared on the GPU. It lives as long as the `canvas`'s OpenGL
/// context, which frees its textures and program on closing.
pub struct Gpu {
    gl: Gl,
    program: u32,
    /// The game's picture and brightness map.
    textures: [u32; 2],
    at: Uniforms,
    argb: Vec<u32>,
    glow: Vec<u32>,
}

impl Gpu {
    /// Compiles the shader in the context of `canvas`.
    pub fn new(video: &VideoSubsystem, canvas: &WindowCanvas) -> Result<Self, String> {
        if !enabled() {
            return Err("disabled with MSLUG_GPU=0".into());
        }
        let name = canvas.info().name;
        if name != "opengl" {
            return Err(format!("the renderer is {name}"));
        }
        let gl = Gl::load(video)?;
        // SAFETY: the `canvas` context is the only one and is current;
        // SDL's queue is flushed and its state is left as it was.
        unsafe {
            sdl2::sys::SDL_RenderFlush(canvas.raw());
            let program = build(&gl)?;
            let at = |n: &str| {
                let n = CString::new(n).unwrap_or_default();
                (gl.uniform_location)(program, n.as_ptr())
            };
            let uniforms = Uniforms {
                origin: at("origin"),
                dsize: at("dsize"),
                src: at("src"),
                gsize: at("gsize"),
                cell: at("cell"),
                p0: at("p0"),
                p1: at("p1"),
                p2: at("p2"),
                p3: at("p3"),
                cab: at("cab"),
            };
            let mut old = 0;
            (gl.get_integer)(CURRENT_PROGRAM, &mut old);
            (gl.use_program)(program);
            (gl.uniform1i)(at("image"), 0);
            (gl.uniform1i)(at("glow"), 1);
            (gl.use_program)(old as u32);
            let mut textures = [0; 2];
            (gl.push_attrib)(SAVED);
            (gl.gen_textures)(2, textures.as_mut_ptr());
            for t in textures {
                (gl.bind_texture)(TEXTURE_2D, t);
                for (k, v) in [(TEXTURE_MIN_FILTER, NEAREST), (TEXTURE_MAG_FILTER, NEAREST), (TEXTURE_WRAP_S, CLAMP_TO_EDGE), (TEXTURE_WRAP_T, CLAMP_TO_EDGE)] {
                    (gl.tex_parameter)(TEXTURE_2D, k, v);
                }
            }
            (gl.pop_attrib)();
            Ok(Self { gl, program, textures, at: uniforms, argb: Vec::new(), glow: Vec::new() })
        }
    }

    /// Draws `from` with the filter in area `to` of the window, which is
    /// `out_h` pixels high. `false` if the preset does not filter.
    pub fn draw(&mut self, canvas: &WindowCanvas, from: Source, preset: Preset, quality: Quality, to: Rect, out_h: u32) -> bool {
        let Some(p) = preset.gpu_params() else { return false };
        let k = preset.gpu_cabinet(quality);
        let Source { px, stride, x0, w, h } = from;
        assert!(w > 0 && h > 0 && x0 + w <= stride && px.len() >= stride * h);
        let (mut gw, mut gh) = (1, 1);
        if k[1] > 0.0 || k[2] > 0.0 {
            self.argb.clear();
            for row in px.chunks(stride).take(h) {
                self.argb.extend(row[x0..x0 + w].iter().map(|&c| c >> 8));
            }
            (gw, gh) = glow_argb(&self.argb, w, h, &mut self.glow);
        } else {
            self.glow.clear();
            self.glow.push(0);
        }
        let (x, y) = (to.x(), out_h as i32 - to.y() - to.height() as i32);
        let (dw, dh) = (to.width() as f32, to.height() as f32);
        let (gl, at) = (&self.gl, &self.at);
        // SAFETY: the buffers are as long as declared (checked above), and
        // the OpenGL state that SDL owns is saved and restored.
        unsafe {
            sdl2::sys::SDL_RenderFlush(canvas.raw());
            let mut old = 0;
            (gl.get_integer)(CURRENT_PROGRAM, &mut old);
            (gl.push_attrib)(SAVED);
            (gl.push_client_attrib)(SAVED_CLIENT);
            (gl.disable)(BLEND);
            (gl.disable)(SCISSOR_TEST);
            (gl.pixel_store)(UNPACK_ALIGNMENT, 4);
            (gl.pixel_store)(UNPACK_SKIP_ROWS, 0);
            (gl.active_texture)(TEXTURE0 + 1);
            (gl.bind_texture)(TEXTURE_2D, self.textures[1]);
            (gl.pixel_store)(UNPACK_ROW_LENGTH, 0);
            (gl.pixel_store)(UNPACK_SKIP_PIXELS, 0);
            (gl.tex_image)(TEXTURE_2D, 0, RGBA8, gw as Int, gh as Int, 0, BGRA, UNSIGNED_INT_8_8_8_8_REV, self.glow.as_ptr().cast());
            (gl.active_texture)(TEXTURE0);
            (gl.bind_texture)(TEXTURE_2D, self.textures[0]);
            (gl.pixel_store)(UNPACK_ROW_LENGTH, stride as Int);
            (gl.pixel_store)(UNPACK_SKIP_PIXELS, x0 as Int);
            (gl.tex_image)(TEXTURE_2D, 0, RGBA8, w as Int, h as Int, 0, RGBA, UNSIGNED_INT_8_8_8_8, px.as_ptr().cast());
            (gl.use_program)(self.program);
            (gl.uniform2f)(at.origin, x as f32, y as f32);
            (gl.uniform2f)(at.dsize, dw, dh);
            (gl.uniform2f)(at.src, w as f32, h as f32);
            (gl.uniform2f)(at.gsize, gw as f32, gh as f32);
            (gl.uniform1f)(at.cell, (dh / MASK_H).round().max(1.0));
            (gl.uniform4f)(at.p0, p[0], p[1], p[2], p[3]);
            (gl.uniform4f)(at.p1, p[4], p[5], p[6], p[7]);
            (gl.uniform4f)(at.p2, p[8], p[9], p[10], 0.0);
            (gl.uniform4f)(at.p3, k[0], k[1], k[2], k[3]);
            (gl.uniform2f)(at.cab, k[4], k[5]);
            (gl.viewport)(x, y, to.width() as Int, to.height() as Int);
            // Without vertex arrays: this way none of SDL's are touched.
            (gl.rectf)(-1.0, -1.0, 1.0, 1.0);
            (gl.use_program)(old as u32);
            (gl.pop_client_attrib)();
            (gl.pop_attrib)();
        }
        true
    }
}

/// Removes the comments without moving the lines: GLSL 1.20 only accepts ASCII
/// and some driver could reject other characters.
fn strip_comments(text: &str) -> String {
    text.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n")
}

/// Compiles and links the program.
unsafe fn build(gl: &Gl) -> Result<u32, String> {
    let program = (gl.create_program)();
    // The rectangle is already in clip coordinates.
    let vertex = "#version 120\nvoid main() { gl_Position = gl_Vertex; }\n";
    for (kind, text) in [(FRAGMENT_SHADER + 1, vertex), (FRAGMENT_SHADER, SHADER)] {
        let text = strip_comments(text);
        let shader = (gl.create_shader)(kind);
        let ptr = text.as_ptr().cast::<c_char>();
        (gl.shader_source)(shader, 1, &ptr, &(text.len() as Int));
        (gl.compile_shader)(shader);
        let mut ok = 0;
        (gl.get_shader)(shader, COMPILE_STATUS, &mut ok);
        if ok == 0 {
            let mut log = vec![0u8; 2048];
            let mut n = 0;
            (gl.shader_log)(shader, log.len() as Int, &mut n, log.as_mut_ptr().cast());
            return Err(format!("the shader does not compile: {}", String::from_utf8_lossy(&log[..(n.max(0) as usize).min(log.len())])));
        }
        (gl.attach_shader)(program, shader);
        (gl.delete_shader)(shader);
    }
    (gl.link_program)(program);
    let mut ok = 0;
    (gl.get_program)(program, LINK_STATUS, &mut ok);
    if ok == 0 {
        return Err("the shader does not link".into());
    }
    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mslug_core::post::Post;
    use sdl2::pixels::{Color, PixelFormatEnum};
    use std::time::Instant;

    #[test]
    fn shader_is_ascii_without_comments() {
        let text = strip_comments(SHADER);
        assert!(text.is_ascii());
        assert_eq!(text.lines().count(), SHADER.lines().count());
    }

    /// The GPU and the CPU give the same picture with every filter and quality,
    /// and SDL goes on drawing correctly afterwards. Needs a screen (`xvfb-run`
    /// will do):
    ///
    /// `cargo test --release -p mslug-sdl gpu_matches_cpu -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a display with OpenGL"]
    fn gpu_matches_cpu() {
        let sdl = sdl2::init().unwrap();
        let video = sdl.video().unwrap();
        request();
        // Coloured squares with a gradient, in rows of 320 (304 are visible).
        let (stride, x0, sw, sh) = (320usize, 8usize, 304usize, 224usize);
        let src: Vec<u32> = (0..stride * sh)
            .map(|i| {
                let (x, y) = ((i % stride) as u32, (i / stride) as u32);
                let c = (x / 16 + y / 16) % 8;
                let v = 255 - (x % 16) * 8 - (y % 16) * 4;
                let on = |b: u32| if c >> b & 1 == 1 { v } else { 24 };
                on(0) << 24 | on(1) << 16 | on(2) << 8 | 0xFF
            })
            .collect();
        let mut bad = Vec::new();
        for (ow, oh) in [(912u32, 672u32), (1500, 1080)] {
            let window = video.window("gpu", ow + 60, oh + 40).borderless().build().unwrap();
            let mut canvas = window.into_canvas().build().unwrap();
            let mut gpu = Gpu::new(&video, &canvas).unwrap();
            let to = Rect::new(40, 10, ow, oh);
            let tc = canvas.texture_creator();
            let mut small = tc.create_texture_static(PixelFormatEnum::ABGR8888, 2, 1).unwrap();
            small.update(None, &[255, 0, 0, 255, 0, 0, 255, 255], 8).unwrap();
            for preset in Preset::ALL {
                for quality in Quality::ALL {
                    if preset != Preset::Cabinet && quality != Quality::High {
                        continue;
                    }
                    let Some(mut post) = Post::with_quality(preset, quality, sw, sh, ow as usize, oh as usize) else { continue };
                    let mut cpu = vec![0u32; (ow * oh) as usize];
                    let t = Instant::now();
                    for _ in 0..10 {
                        post.apply(&src, stride, x0, &mut cpu);
                    }
                    let cpu_ms = t.elapsed().as_secs_f64() * 100.0;
                    canvas.set_draw_color(Color::RGB(0, 0, 90));
                    canvas.clear();
                    let from = Source { px: &src, stride, x0, w: sw, h: sh };
                    let one = Rect::new(0, 0, 1, 1);
                    canvas.read_pixels(one, PixelFormatEnum::ARGB8888).unwrap();
                    // Reading a pixel forces the GPU to finish.
                    let t = Instant::now();
                    for _ in 0..10 {
                        assert!(gpu.draw(&canvas, from, preset, quality, to, canvas.output_size().unwrap().1));
                        canvas.read_pixels(one, PixelFormatEnum::ARGB8888).unwrap();
                    }
                    let gpu_ms = t.elapsed().as_secs_f64() * 100.0;
                    // What SDL draws afterwards, on top of and outside the
                    // picture.
                    canvas.set_draw_color(Color::RGB(0, 200, 0));
                    canvas.fill_rect(Rect::new(2, 2, 10, 10)).unwrap();
                    canvas.copy(&small, None, Rect::new(2, 20, 20, 10)).unwrap();
                    let read = |r: Rect| -> Vec<[u8; 4]> { canvas.read_pixels(r, PixelFormatEnum::ARGB8888).unwrap().as_chunks::<4>().0.to_vec() };
                    let at = |x, y| u32::from_le_bytes(read(Rect::new(x, y, 1, 1))[0]) & 0xFF_FFFF;
                    assert_eq!([at(5, 5), at(4, 25), at(18, 25), at(30, 5)], [0x00_C800, 0xFF_0000, 0x00_00FF, 0x00_005A], "SDL after {}", preset.id());
                    let got = read(to);
                    let (mut sum, mut far) = (0u64, 0u64);
                    for (g, c) in got.iter().zip(&cpu) {
                        let c = c.to_le_bytes();
                        for i in 0..3 {
                            let d = u64::from(g[i].abs_diff(c[i]));
                            sum += d;
                            far += u64::from(d > 12);
                        }
                    }
                    let n = (got.len() * 3) as f64;
                    let (mean, far) = (sum as f64 / n, far as f64 * 100.0 / n);
                    println!("{ow}x{oh} {:<10} {:<6} dif. media {mean:.2}/255, >12: {far:.2} %  CPU {cpu_ms:.2} ms  GPU {gpu_ms:.2} ms", preset.id(), quality.id());
                    if mean > 1.5 || far > 1.0 {
                        bad.push((preset.id(), quality.id(), mean, far));
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
