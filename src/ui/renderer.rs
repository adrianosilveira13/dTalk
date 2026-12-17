//! Upload Y, U and V without an intermediate CPU copy to RGBA.
use eframe::{
    egui, egui_glow,
    glow::{self, HasContext},
};
use fluxo::media::video::Frame;
use parking_lot::Mutex;
use std::sync::Arc;

const VS: &str = r#"#version 330 core
out vec2 uv;
void main() {
    vec2 p=vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    uv=vec2(p.x,1.0-p.y);
    gl_Position=vec4(p*2.0-1.0,0.0,1.0);
}
"#;
const FS: &str = r#"#version 330 core
uniform sampler2D texY;
uniform sampler2D texU;
uniform sampler2D texV;
in vec2 uv;
out vec4 fragment;
void main() {
    float y=(texture(texY,uv).r-16.0/255.0)*1.164383;
    float u=texture(texU,uv).r-128.0/255.0;
    float v=texture(texV,uv).r-128.0/255.0;
    vec3 rgb=vec3(y+1.792741*v,y-0.213249*u-0.532909*v,y+2.112402*u);
    fragment=vec4(clamp(rgb,0.0,1.0),1.0);
}
"#;

struct GlVideo {
    program: glow::Program,
    vao: glow::VertexArray,
    planes: [glow::Texture; 3],
    dimensions: [usize; 2],
    last: u64,
}

// Video frame serials are process-wide. Pages share the same GL context
// and the desktop releases its resources once on exit.
#[derive(Clone)]
pub struct Renderer(Arc<Mutex<GlVideo>>);
impl Renderer {
    pub fn create(gl: &glow::Context) -> Result<Self, String> {
        // SAFETY: eframe creates, uses and releases these resources on its
        // render thread with the graphics context current.
        unsafe {
            let program = gl.create_program()?;
            for (kind, source) in [(glow::VERTEX_SHADER, VS), (glow::FRAGMENT_SHADER, FS)] {
                let shader = gl.create_shader(kind)?;
                gl.shader_source(shader, source);
                gl.compile_shader(shader);
                if !gl.get_shader_compile_status(shader) {
                    return Err(gl.get_shader_info_log(shader));
                }
                gl.attach_shader(program, shader);
                gl.delete_shader(shader);
            }
            gl.link_program(program);
            if !gl.get_program_link_status(program) {
                return Err(gl.get_program_info_log(program));
            }
            let vao = gl.create_vertex_array()?;
            let planes = [
                gl.create_texture()?,
                gl.create_texture()?,
                gl.create_texture()?,
            ];
            gl.use_program(Some(program));
            for (i, sampler) in ["texY", "texU", "texV"].iter().enumerate() {
                gl.uniform_1_i32(gl.get_uniform_location(program, sampler).as_ref(), i as i32);
                gl.bind_texture(glow::TEXTURE_2D, Some(planes[i]));
                for pname in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, pname, glow::LINEAR as i32);
                }
                for pname in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, pname, glow::CLAMP_TO_EDGE as i32);
                }
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
            Ok(Self(Arc::new(Mutex::new(GlVideo {
                program,
                vao,
                planes,
                dimensions: [0, 0],
                last: 0,
            }))))
        }
    }
    pub fn paint(&self, ui: &egui::Ui, r: egui::Rect, f: Arc<Frame>) {
        let inner = self.0.clone();
        ui.painter().add(egui::PaintCallback {
            rect: r,
            callback: Arc::new(egui_glow::CallbackFn::new(move |_info, painter| {
                inner.lock().draw(painter.gl(), &f);
            })),
        });
    }
    pub fn destroy(&self, gl: &glow::Context) {
        let inner = self.0.lock();
        // SAFETY: on_exit runs once while the graphics context is still current.
        unsafe {
            for tex in inner.planes {
                gl.delete_texture(tex);
            }
            gl.delete_vertex_array(inner.vao);
            gl.delete_program(inner.program);
        }
    }
}
impl GlVideo {
    fn draw(&mut self, gl: &glow::Context, f: &Frame) {
        let (w, h) = (f.width, f.height);
        let size = w * h;
        if f.pixels.len() != size * 3 / 2 {
            return;
        }
        // SAFETY: each tightly packed slice has exactly width times height bytes.
        // eframe restores its own state after the callback.
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            for i in 0..3 {
                gl.active_texture(glow::TEXTURE0 + i as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.planes[i]));
                if f.serial != self.last {
                    let (width, height, offset) = match i {
                        0 => (w, h, 0),
                        1 => (w / 2, h / 2, size),
                        _ => (w / 2, h / 2, size + size / 4),
                    };
                    let bytes = glow::PixelUnpackData::Slice(Some(
                        &f.pixels[offset..offset + width * height],
                    ));
                    if self.dimensions != [w, h] {
                        gl.tex_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            glow::R8 as i32,
                            width as i32,
                            height as i32,
                            0,
                            glow::RED,
                            glow::UNSIGNED_BYTE,
                            bytes,
                        );
                    } else {
                        gl.tex_sub_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            0,
                            0,
                            width as i32,
                            height as i32,
                            glow::RED,
                            glow::UNSIGNED_BYTE,
                            bytes,
                        );
                    }
                }
            }
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_vertex_array(None);
            gl.use_program(None);
            self.last = f.serial;
            self.dimensions = [w, h];
        }
    }
}
