use crate::settings::ViewScale;
use glow::{Context, HasContext as _, PixelUnpackData};
use std::ffi::{c_char, c_void, CString};
use viewer_desktop::DecodedFrame;
#[link(name = "EGL")]
extern "C" {
    fn eglGetProcAddress(name: *const c_char) -> *const c_void;
}
const VERTEX:&str="out vec2 uv; void main(){vec2 v=vec2((gl_VertexID<<1)&2,gl_VertexID&2);uv=vec2(v.x,1.-v.y);gl_Position=vec4(v*2.-1.,0.,1.);}";
const FRAGMENT:&str="in vec2 uv;out vec4 color;uniform sampler2D luma,cb,cr;void main(){float y=(texture(luma,uv).r-16./255.)*1.164383;float u=texture(cb,uv).r-128./255.;float v=texture(cr,uv).r-128./255.;color=vec4(y+1.596027*v,y-.391762*u-.812968*v,y+2.017232*u,1.);}";
#[derive(Default, Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub fn picture([w, h]: [i32; 2], [sw, sh]: [i32; 2], scale: ViewScale) -> Self {
        if sw <= 0 || sh <= 0 {
            return Self::default();
        }
        let factor = if scale == ViewScale::Native {
            1.
        } else {
            (w as f64 / sw as f64).min(h as f64 / sh as f64)
        };
        let pw = (sw as f64 * factor).round() as i32;
        let ph = (sh as f64 * factor).round() as i32;
        Self {
            x: (w - pw) / 2,
            y: (h - ph) / 2,
            w: pw,
            h: ph,
        }
    }
    pub fn normalize(self, x: f64, y: f64) -> Option<(u16, u16, bool)> {
        if self.w <= 0 || self.h <= 0 {
            return None;
        }
        let nx = (x - self.x as f64) / self.w as f64;
        let ny = (y - self.y as f64) / self.h as f64;
        Some((
            (nx.clamp(0., 1.) * 65535.).round() as u16,
            (ny.clamp(0., 1.) * 65535.).round() as u16,
            (0. ..1.).contains(&nx) && (0. ..1.).contains(&ny),
        ))
    }
}
pub struct Video {
    g: Context,
    p: glow::Program,
    vao: Option<glow::VertexArray>,
    textures: Vec<glow::Texture>,
    size: [i32; 2],
}
impl Video {
    pub fn new(es: bool) -> Result<Self, String> {
        // GTK's render signal has made the GLArea's GDK context current on this thread.
        unsafe {
            let g = Context::from_loader_function(|s| {
                eglGetProcAddress(CString::new(s).unwrap().as_ptr())
            });
            let p = g.create_program()?;
            let mut video = Self {
                g,
                p,
                vao: None,
                textures: Vec::new(),
                size: [0; 2],
            };
            if let Err(e) = video.init(es) {
                video.delete();
                return Err(e);
            }
            Ok(video)
        }
    }
    // Only called during initialization with the creating context current.
    unsafe fn init(&mut self, es: bool) -> Result<(), String> {
        let g = &self.g;
        let p = self.p;
        let header = if es {
            "#version 300 es\nprecision highp float;\n"
        } else {
            "#version 150\n"
        };
        for (kind, source) in [
            (glow::VERTEX_SHADER, VERTEX),
            (glow::FRAGMENT_SHADER, FRAGMENT),
        ] {
            let sh = g.create_shader(kind)?;
            g.shader_source(sh, &format!("{header}{source}"));
            g.compile_shader(sh);
            if !g.get_shader_compile_status(sh) {
                let error = g.get_shader_info_log(sh);
                g.delete_shader(sh);
                return Err(error);
            }
            g.attach_shader(p, sh);
            g.delete_shader(sh);
        }
        g.link_program(p);
        if !g.get_program_link_status(p) {
            return Err(g.get_program_info_log(p));
        }
        g.use_program(Some(p));
        self.vao = Some(g.create_vertex_array()?);
        for (i, name) in ["luma", "cb", "cr"].into_iter().enumerate() {
            let t = g.create_texture()?;
            self.textures.push(t);
            g.bind_texture(glow::TEXTURE_2D, Some(t));
            for k in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                g.tex_parameter_i32(glow::TEXTURE_2D, k, glow::LINEAR as i32);
            }
            for k in [glow::TEXTURE_WRAP_S, glow::TEXTURE_WRAP_T] {
                g.tex_parameter_i32(glow::TEXTURE_2D, k, glow::CLAMP_TO_EDGE as i32);
            }
            g.uniform_1_i32(g.get_uniform_location(p, name).as_ref(), i as i32);
        }
        Ok(())
    }
    pub fn draw(
        &mut self,
        viewport: [i32; 2],
        frame: Option<&DecodedFrame>,
        scale: ViewScale,
    ) -> Result<Rect, String> {
        let g = &self.g;
        // GTK owns the bound framebuffer; each plane length is checked against GL's row stride before upload.
        unsafe {
            g.disable(glow::SCISSOR_TEST);
            g.disable(glow::DEPTH_TEST);
            g.disable(glow::BLEND);
            g.clear_color(0., 0., 0., 1.);
            g.clear(glow::COLOR_BUFFER_BIT);
            g.use_program(Some(self.p));
            g.bind_vertex_array(self.vao);
            g.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            for (i, &t) in self.textures.iter().enumerate() {
                g.active_texture(glow::TEXTURE0 + i as u32);
                g.bind_texture(glow::TEXTURE_2D, Some(t));
                if let Some(f) = frame {
                    if !(1..=8192).contains(&f.width) || !(1..=8192).contains(&f.height) {
                        return Err("invalid frame size".into());
                    }
                    let (w, h, stride, data) = match i {
                        0 => (f.width, f.height, f.y_stride, &f.y),
                        1 => (f.width.div_ceil(2), f.height.div_ceil(2), f.u_stride, &f.u),
                        _ => (f.width.div_ceil(2), f.height.div_ceil(2), f.v_stride, &f.v),
                    };
                    if stride < w as usize
                        || stride > i32::MAX as usize
                        || stride
                            .checked_mul(h as usize - 1)
                            .and_then(|n| n.checked_add(w as usize))
                            .is_none_or(|need| data.len() < need)
                    {
                        return Err("invalid I420 plane stride".into());
                    }
                    g.pixel_store_i32(glow::UNPACK_ROW_LENGTH, stride as i32);
                    if self.size != [f.width as i32, f.height as i32] {
                        g.tex_image_2d(
                            glow::TEXTURE_2D,
                            0,
                            glow::R8 as i32,
                            w as i32,
                            h as i32,
                            0,
                            glow::RED,
                            glow::UNSIGNED_BYTE,
                            PixelUnpackData::Slice(None),
                        );
                    }
                    g.tex_sub_image_2d(
                        glow::TEXTURE_2D,
                        0,
                        0,
                        0,
                        w as i32,
                        h as i32,
                        glow::RED,
                        glow::UNSIGNED_BYTE,
                        PixelUnpackData::Slice(Some(data)),
                    );
                }
            }
            g.pixel_store_i32(glow::UNPACK_ROW_LENGTH, 0);
            if let Some(f) = frame {
                self.size = [f.width as i32, f.height as i32];
            }
            let rect = Rect::picture(viewport, self.size, scale);
            if rect.w > 0 && rect.h > 0 {
                g.viewport(rect.x, viewport[1] - rect.y - rect.h, rect.w, rect.h);
                g.draw_arrays(glow::TRIANGLES, 0, 3);
            }
            Ok(rect)
        }
    }
    pub fn delete(self) {
        // Unrealize makes this same context current before deleting its names.
        unsafe {
            for t in self.textures {
                self.g.delete_texture(t)
            }
            if let Some(v) = self.vao {
                self.g.delete_vertex_array(v);
            }
            self.g.delete_program(self.p);
        }
    }
}
