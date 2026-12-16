//! rust_core/src/renderer_gles3.rs
//!
//! Propósito y lógica:
//! Renderizador gráfico puro en OpenGL ES 3.0 (`#version 300 es` vía `glow`) en Rust:
//!   1) Sube a GPU las mallas del mapa mundial `.glb` generado en Blender
//!      (`Ocean_Globe`, `Latam_Provinces_Detailed`, `World_Countries_Simplified`, fronteras).
//!   2) Dibuja el globo 3D con iluminación direccional solar, brillo oceánico, relieve andino,
//!      paleta dinámica por nación/relieve/diplomacia y resaltado de provincia seleccionada.
//!   3) Implementa picking por GPU mediante un Framebuffer (`1x1` / offscreen) que codifica
//!      el ID exacto de provincia al tocar cualquier punto de la pantalla en el teléfono.
//!   4) Rasteriza la tipografía UTF-8 con `fontdue` en un atlas OpenGL `R8` y dibuja los
//!      paneles, bordes dorados, botones y textos definidos en `gui/*.txt`.

use std::collections::HashMap;
use std::mem::size_of;

use fontdue::{Font, FontSettings};
use glam::{Mat4, Vec3};
use glow::HasContext;

use crate::map_glb::{LoadedWorldGlb, MapMeshData, MapVertex};
use crate::ui_layout::{UiLayoutState, UiWidget};

const MAP_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec2 a_uv;
layout(location = 3) in vec4 a_color;

uniform mat4 u_mvp;
uniform mat4 u_model;

out vec3 v_normal;
out vec3 v_world_pos;
out vec4 v_color;

void main() {
    vec4 world = u_model * vec4(a_pos, 1.0);
    v_world_pos = world.xyz;
    v_normal = normalize(mat3(u_model) * a_normal);
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const MAP_FS: &str = r#"#version 300 es
precision highp float;
in vec3 v_normal;
in vec3 v_world_pos;
in vec4 v_color;

uniform sampler2D u_palette;
uniform vec3 u_light_dir;
uniform vec3 u_cam_pos;
uniform int u_pass_mode; // 0 = ocean, 1 = provinces, 2 = borders, 3 = picking
uniform float u_selected_id;

out vec4 frag_color;

void main() {
    float r_byte = floor(v_color.r * 255.0 + 0.5);
    float g_byte = floor(v_color.g * 255.0 + 0.5);
    float prov_id = r_byte + g_byte * 256.0;

    if (u_pass_mode == 3) {
        if (prov_id < 0.5) {
            frag_color = vec4(0.0, 0.0, 0.0, 1.0);
        } else {
            frag_color = vec4(r_byte / 255.0, g_byte / 255.0, 0.0, 1.0);
        }
        return;
    }

    vec3 n = normalize(v_normal);
    vec3 l = normalize(u_light_dir);
    vec3 v = normalize(u_cam_pos - v_world_pos);
    float diff = max(dot(n, l), 0.0);
    float ambient = 0.34;

    if (u_pass_mode == 0) {
        vec3 deep = vec3(0.03, 0.11, 0.21);
        vec3 shallow = vec3(0.06, 0.22, 0.36);
        float rim = pow(1.0 - max(dot(n, v), 0.0), 3.0);
        vec3 half_v = normalize(l + v);
        float spec = pow(max(dot(n, half_v), 0.0), 28.0) * 0.28;
        vec3 col = mix(deep, shallow, diff) * (ambient + 0.75 * diff) + vec3(0.10, 0.24, 0.38) * rim + spec;
        frag_color = vec4(col, 1.0);
        return;
    }

    if (u_pass_mode == 2) {
        vec3 bcol = vec3(0.08, 0.09, 0.12) * (ambient + 0.7 * diff);
        frag_color = vec4(bcol, 1.0);
        return;
    }

    int pid = int(prov_id + 0.5);
    ivec2 pcoord = ivec2(pid & 127, pid >> 7);
    vec3 base_col = texelFetch(u_palette, pcoord, 0).rgb;
    if (abs(prov_id - u_selected_id) < 0.4 && u_selected_id > 0.5) {
        base_col = mix(base_col, vec3(0.98, 0.84, 0.34), 0.52);
    }
    vec3 shaded = base_col * (ambient + 0.78 * diff);
    frag_color = vec4(shaded, 1.0);
}
"#;

const UI_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec4 a_col;

uniform vec2 u_viewport;
out vec2 v_uv;
out vec4 v_col;

void main() {
    vec2 ndc = (a_pos / u_viewport) * 2.0 - 1.0;
    ndc.y = -ndc.y;
    v_uv = a_uv;
    v_col = a_col;
    gl_Position = vec4(ndc, 0.0, 1.0);
}
"#;

const UI_FS: &str = r#"#version 300 es
precision highp float;
in vec2 v_uv;
in vec4 v_col;

uniform sampler2D u_font_tex;
uniform int u_is_text;

out vec4 frag_color;

void main() {
    if (u_is_text == 1) {
        float alpha = texture(u_font_tex, v_uv).r;
        frag_color = vec4(v_col.rgb, v_col.a * alpha);
    } else {
        frag_color = v_col;
    }
}
"#;

#[allow(dead_code)]
struct GpuMesh {
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    ebo: glow::Buffer,
    index_count: i32,
}

#[derive(Clone, Copy)]
struct GlyphMetrics {
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    w: f32,
    h: f32,
    xmin: f32,
    ymin: f32,
    advance: f32,
}

pub struct FontAtlas {
    font: Font,
    tex: glow::Texture,
    atlas_size: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    glyphs: HashMap<(char, u32), GlyphMetrics>,
}

impl FontAtlas {
    unsafe fn new(gl: &glow::Context, font_bytes: &[u8]) -> Result<Self, String> {
        let font = Font::from_bytes(font_bytes, FontSettings::default())
            .map_err(|e| format!("Error cargando fuente TTF: {e}"))?;
        let atlas_size = 1024u32;
        let tex = unsafe { gl.create_texture()? };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            let empty = vec![0u8; (atlas_size * atlas_size) as usize];
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8 as i32,
                atlas_size as i32,
                atlas_size as i32,
                0,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&empty)),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        }
        Ok(Self {
            font,
            tex,
            atlas_size,
            cursor_x: 2,
            cursor_y: 2,
            row_h: 0,
            glyphs: HashMap::new(),
        })
    }

    unsafe fn get_or_rasterize(&mut self, gl: &glow::Context, ch: char, px_size: u32) -> GlyphMetrics {
        if let Some(&m) = self.glyphs.get(&(ch, px_size)) {
            return m;
        }
        let (metrics, bitmap) = self.font.rasterize(ch, px_size as f32);
        let gw = metrics.width as u32;
        let gh = metrics.height as u32;
        if gw == 0 || gh == 0 {
            let gm = GlyphMetrics {
                u0: 0.0,
                v0: 0.0,
                u1: 0.0,
                v1: 0.0,
                w: 0.0,
                h: 0.0,
                xmin: metrics.xmin as f32,
                ymin: metrics.ymin as f32,
                advance: metrics.advance_width,
            };
            self.glyphs.insert((ch, px_size), gm);
            return gm;
        }

        if self.cursor_x + gw + 2 >= self.atlas_size {
            self.cursor_x = 2;
            self.cursor_y += self.row_h + 2;
            self.row_h = 0;
        }
        if self.cursor_y + gh + 2 >= self.atlas_size {
            // Resetear cursor si se llena en sesiones muy largas
            self.cursor_x = 2;
            self.cursor_y = 2;
            self.row_h = 0;
            self.glyphs.clear();
        }

        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.tex));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                self.cursor_x as i32,
                self.cursor_y as i32,
                gw as i32,
                gh as i32,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&bitmap)),
            );
        }

        let inv = 1.0 / (self.atlas_size as f32);
        let gm = GlyphMetrics {
            u0: (self.cursor_x as f32) * inv,
            v0: (self.cursor_y as f32) * inv,
            u1: ((self.cursor_x + gw) as f32) * inv,
            v1: ((self.cursor_y + gh) as f32) * inv,
            w: gw as f32,
            h: gh as f32,
            xmin: metrics.xmin as f32,
            ymin: metrics.ymin as f32,
            advance: metrics.advance_width,
        };
        self.cursor_x += gw + 2;
        self.row_h = self.row_h.max(gh);
        self.glyphs.insert((ch, px_size), gm);
        gm
    }
}

pub struct Gles3Renderer {
    gl: glow::Context,
    map_prog: glow::Program,
    ui_prog: glow::Program,
    ocean_mesh: Option<GpuMesh>,
    latam_mesh: Option<GpuMesh>,
    world_mesh: Option<GpuMesh>,
    border_meshes: Vec<GpuMesh>,
    palette_tex: glow::Texture,
    pick_fbo: glow::Framebuffer,
    pick_tex: glow::Texture,
    pick_rbo: glow::Renderbuffer,
    ui_vao: glow::VertexArray,
    ui_vbo: glow::Buffer,
    font: FontAtlas,
    pub width: i32,
    pub height: i32,
    pub cam_lon_deg: f32,
    pub cam_lat_deg: f32,
    pub cam_dist: f32,
}

impl Gles3Renderer {
    pub unsafe fn new(
        gl: glow::Context,
        glb: &LoadedWorldGlb,
        font_bytes: &[u8],
    ) -> Result<Self, String> {
        let map_prog = unsafe { compile_program(&gl, MAP_VS, MAP_FS)? };
        let ui_prog = unsafe { compile_program(&gl, UI_VS, UI_FS)? };

        let ocean_mesh = glb
            .ocean
            .as_ref()
            .map(|m| unsafe { upload_map_mesh(&gl, m) })
            .transpose()?;
        let latam_mesh = glb
            .latam
            .as_ref()
            .map(|m| unsafe { upload_map_mesh(&gl, m) })
            .transpose()?;
        let world_mesh = glb
            .world
            .as_ref()
            .map(|m| unsafe { upload_map_mesh(&gl, m) })
            .transpose()?;
        let mut border_meshes = Vec::new();
        for b in &glb.borders {
            border_meshes.push(unsafe { upload_map_mesh(&gl, b)? });
        }

        let palette_tex = unsafe { gl.create_texture()? };
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(palette_tex));
            let blank = vec![120u8; 128 * 64 * 4];
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                128,
                64,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&blank)),
            );
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
        }

        let pick_fbo = unsafe { gl.create_framebuffer()? };
        let pick_tex = unsafe { gl.create_texture()? };
        let pick_rbo = unsafe { gl.create_renderbuffer()? };
        unsafe { init_pick_target(&gl, pick_fbo, pick_tex, pick_rbo, 640, 360) };

        let ui_vao = unsafe { gl.create_vertex_array()? };
        let ui_vbo = unsafe { gl.create_buffer()? };
        unsafe {
            gl.bind_vertex_array(Some(ui_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(ui_vbo));
            let stride = 8 * size_of::<f32>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 8);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 16);
            gl.bind_vertex_array(None);
        }

        let font = unsafe { FontAtlas::new(&gl, font_bytes)? };

        Ok(Self {
            gl,
            map_prog,
            ui_prog,
            ocean_mesh,
            latam_mesh,
            world_mesh,
            border_meshes,
            palette_tex,
            pick_fbo,
            pick_tex,
            pick_rbo,
            ui_vao,
            ui_vbo,
            font,
            width: 1280,
            height: 720,
            cam_lon_deg: -62.0,
            cam_lat_deg: -16.0,
            cam_dist: 19.5,
        })
    }

    pub unsafe fn resize(&mut self, w: i32, h: i32) {
        self.width = w.max(1);
        self.height = h.max(1);
        unsafe {
            self.gl.viewport(0, 0, self.width, self.height);
            init_pick_target(
                &self.gl,
                self.pick_fbo,
                self.pick_tex,
                self.pick_rbo,
                self.width,
                self.height,
            );
        }
    }

    pub unsafe fn upload_palette(&self, rgba: &[u8]) {
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.palette_tex));
            self.gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                128,
                64,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(rgba)),
            );
        }
    }

    fn camera_matrices(&self) -> (Mat4, Mat4, Vec3) {
        let aspect = (self.width as f32) / (self.height as f32).max(1.0);
        let proj = Mat4::perspective_rh_gl(42.0_f32.to_radians(), aspect, 0.5, 120.0);

        // Coordenadas de Blender exportadas con +Y arriba:
        // Blender (x, y, z) -> glTF (x, z, -y)
        let phi = self.cam_lon_deg.to_radians();
        let theta = self.cam_lat_deg.to_radians();
        let dir = Vec3::new(
            theta.cos() * phi.cos(),
            theta.sin(),
            -theta.cos() * phi.sin(),
        )
        .normalize();
        let cam_pos = dir * self.cam_dist;
        let view = Mat4::look_at_rh(cam_pos, Vec3::ZERO, Vec3::Y);
        (proj * view, Mat4::IDENTITY, cam_pos)
    }

    pub unsafe fn pick_province_at(&self, px: f32, py: f32) -> Option<u32> {
        let ix = (px as i32).clamp(0, self.width - 1);
        let iy = (self.height - 1 - (py as i32)).clamp(0, self.height - 1);

        let (mvp, model, cam_pos) = self.camera_matrices();
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.pick_fbo));
            self.gl.viewport(0, 0, self.width, self.height);
            self.gl.enable(glow::DEPTH_TEST);
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            self.gl.use_program(Some(self.map_prog));
            set_mat4(&self.gl, self.map_prog, "u_mvp", &mvp);
            set_mat4(&self.gl, self.map_prog, "u_model", &model);
            set_vec3(&self.gl, self.map_prog, "u_cam_pos", cam_pos);
            set_i32(&self.gl, self.map_prog, "u_pass_mode", 3);

            if let Some(m) = &self.ocean_mesh {
                draw_mesh(&self.gl, m);
            }
            if let Some(m) = &self.latam_mesh {
                draw_mesh(&self.gl, m);
            }
            if let Some(m) = &self.world_mesh {
                draw_mesh(&self.gl, m);
            }

            let mut pixel = [0u8; 4];
            self.gl.read_pixels(
                ix,
                iy,
                1,
                1,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixel)),
            );
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            let id = (pixel[0] as u32) + ((pixel[1] as u32) << 8);
            if id > 0 { Some(id) } else { None }
        }
    }

    pub unsafe fn render_frame(
        &mut self,
        ui: &UiLayoutState,
        selected_prov_id: Option<u32>,
        show_borders: bool,
    ) {
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.gl.viewport(0, 0, self.width, self.height);
            self.gl.clear_color(0.03, 0.05, 0.09, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            if ui.current_shows_globe() {
                self.gl.enable(glow::DEPTH_TEST);
                self.gl.disable(glow::BLEND);
                let (mvp, model, cam_pos) = self.camera_matrices();
                self.gl.use_program(Some(self.map_prog));
                set_mat4(&self.gl, self.map_prog, "u_mvp", &mvp);
                set_mat4(&self.gl, self.map_prog, "u_model", &model);
                set_vec3(&self.gl, self.map_prog, "u_cam_pos", cam_pos);
                set_vec3(&self.gl, self.map_prog, "u_light_dir", (cam_pos + Vec3::new(14.0, 12.0, 10.0)).normalize());
                set_f32(&self.gl, self.map_prog, "u_selected_id", selected_prov_id.unwrap_or(0) as f32);

                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_texture(glow::TEXTURE_2D, Some(self.palette_tex));
                set_i32(&self.gl, self.map_prog, "u_palette", 0);

                if let Some(m) = &self.ocean_mesh {
                    set_i32(&self.gl, self.map_prog, "u_pass_mode", 0);
                    draw_mesh(&self.gl, m);
                }
                set_i32(&self.gl, self.map_prog, "u_pass_mode", 1);
                if let Some(m) = &self.latam_mesh {
                    draw_mesh(&self.gl, m);
                }
                if let Some(m) = &self.world_mesh {
                    draw_mesh(&self.gl, m);
                }
                if show_borders {
                    set_i32(&self.gl, self.map_prog, "u_pass_mode", 2);
                    for bm in &self.border_meshes {
                        draw_mesh(&self.gl, bm);
                    }
                }
            }

            // Pasada 2D de interfaz declarativa (.txt)
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.enable(glow::BLEND);
            self.gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            self.gl.use_program(Some(self.ui_prog));
            if let Some(loc) = self.gl.get_uniform_location(self.ui_prog, "u_viewport") {
                self.gl.uniform_2_f32(Some(&loc), self.width as f32, self.height as f32);
            }
            self.gl.bind_vertex_array(Some(self.ui_vao));

            if let Some(scr) = ui.screens.get(&ui.active_screen) {
                self.draw_ui_screen(ui, &scr.widgets);
            }
            if let Some(pop_id) = &ui.active_popup {
                if let Some(pop) = ui.popups.get(pop_id) {
                    self.draw_ui_screen(ui, &pop.widgets);
                }
            }
            self.gl.bind_vertex_array(None);
        }
    }

    unsafe fn draw_ui_screen(&mut self, ui: &UiLayoutState, widgets: &[UiWidget]) {
        let vw = self.width as f32;
        let vh = self.height as f32;
        let scale = (vh / 540.0).clamp(0.75, 2.5);

        let mut rect_verts: Vec<f32> = Vec::new();
        let mut text_verts: Vec<f32> = Vec::new();

        for w in widgets {
            match w {
                UiWidget::Panel { x, y, w: bw, h: bh, style, border, .. } => {
                    let px = x * vw;
                    let py = y * vh;
                    let pw = bw * vw;
                    let ph = bh * vh;
                    let col = ui.theme.color(style);
                    push_quad(&mut rect_verts, px, py, pw, ph, col);
                    if let Some(b_style) = border {
                        let bcol = ui.theme.color(b_style);
                        push_border(&mut rect_verts, px, py, pw, ph, 2.0 * scale, bcol);
                    }
                }
                UiWidget::Button { x, y, w: bw, h: bh, text, bind, style, text_color, .. } => {
                    let px = x * vw;
                    let py = y * vh;
                    let pw = bw * vw;
                    let ph = bh * vh;
                    let bg = ui.theme.color(style);
                    push_quad(&mut rect_verts, px, py, pw, ph, bg);
                    push_border(&mut rect_verts, px, py, pw, ph, 1.8 * scale, ui.theme.color("border_bronze"));

                    let txt = ui.resolve_text(text, bind);
                    let tcol = ui.theme.color(text_color);
                    let font_px = (14.0 * scale).round() as u32;
                    unsafe {
                        self.push_text_centered(&mut text_verts, txt, px, py, pw, ph, font_px, tcol);
                    }
                }
                UiWidget::Label { x, y, w: bw, text, bind, size, color, .. } => {
                    let px = x * vw;
                    let py = y * vh;
                    let pw = bw * vw;
                    let txt = ui.resolve_text(text, bind);
                    let tcol = ui.theme.color(color);
                    let font_px = (*size * scale).round().max(11.0) as u32;
                    unsafe {
                        self.push_text_wrapped(&mut text_verts, txt, px, py, pw, font_px, tcol);
                    }
                }
            }
        }

        if !rect_verts.is_empty() {
            unsafe {
                set_i32(&self.gl, self.ui_prog, "u_is_text", 0);
                self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.ui_vbo));
                self.gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    as_u8_slice(&rect_verts),
                    glow::DYNAMIC_DRAW,
                );
                self.gl.draw_arrays(glow::TRIANGLES, 0, (rect_verts.len() / 8) as i32);
            }
        }

        if !text_verts.is_empty() {
            unsafe {
                self.gl.active_texture(glow::TEXTURE0);
                self.gl.bind_texture(glow::TEXTURE_2D, Some(self.font.tex));
                set_i32(&self.gl, self.ui_prog, "u_font_tex", 0);
                set_i32(&self.gl, self.ui_prog, "u_is_text", 1);
                self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.ui_vbo));
                self.gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    as_u8_slice(&text_verts),
                    glow::DYNAMIC_DRAW,
                );
                self.gl.draw_arrays(glow::TRIANGLES, 0, (text_verts.len() / 8) as i32);
            }
        }
    }

    unsafe fn push_text_centered(
        &mut self,
        out: &mut Vec<f32>,
        text: &str,
        bx: f32,
        by: f32,
        bw: f32,
        bh: f32,
        px_size: u32,
        col: [f32; 4],
    ) {
        let mut total_w = 0.0f32;
        for ch in text.chars() {
            let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
            total_w += gm.advance;
        }
        let mut cx = bx + ((bw - total_w) * 0.5).max(4.0);
        let baseline = by + bh * 0.5 + (px_size as f32) * 0.34;
        for ch in text.chars() {
            let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
            if cx + gm.advance > bx + bw - 2.0 {
                break;
            }
            if gm.w > 0.0 && gm.h > 0.0 {
                let gx = cx + gm.xmin;
                let gy = baseline - gm.h - gm.ymin;
                push_tex_quad(out, gx, gy, gm.w, gm.h, gm.u0, gm.v0, gm.u1, gm.v1, col);
            }
            cx += gm.advance;
        }
    }

    unsafe fn push_text_wrapped(
        &mut self,
        out: &mut Vec<f32>,
        text: &str,
        bx: f32,
        by: f32,
        max_w: f32,
        px_size: u32,
        col: [f32; 4],
    ) {
        let line_h = (px_size as f32) * 1.28;
        let mut baseline = by + (px_size as f32);

        for raw_line in text.split('\n') {
            let mut cx = bx;
            for word in raw_line.split_inclusive(' ') {
                let mut word_w = 0.0f32;
                for ch in word.chars() {
                    let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
                    word_w += gm.advance;
                }
                if cx > bx && cx + word_w > bx + max_w {
                    cx = bx;
                    baseline += line_h;
                }
                for ch in word.chars() {
                    let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
                    if gm.w > 0.0 && gm.h > 0.0 {
                        let gx = cx + gm.xmin;
                        let gy = baseline - gm.h - gm.ymin;
                        push_tex_quad(out, gx, gy, gm.w, gm.h, gm.u0, gm.v0, gm.u1, gm.v1, col);
                    }
                    cx += gm.advance;
                }
            }
            baseline += line_h;
        }
    }
}

fn push_quad(out: &mut Vec<f32>, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
    push_tex_quad(out, x, y, w, h, 0.0, 0.0, 0.0, 0.0, col);
}

fn push_border(out: &mut Vec<f32>, x: f32, y: f32, w: f32, h: f32, t: f32, col: [f32; 4]) {
    push_quad(out, x, y, w, t, col);
    push_quad(out, x, y + h - t, w, t, col);
    push_quad(out, x, y, t, h, col);
    push_quad(out, x + w - t, y, t, h, col);
}

#[allow(clippy::too_many_arguments)]
fn push_tex_quad(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    c: [f32; 4],
) {
    let pts = [
        [x, y, u0, v0],
        [x + w, y, u1, v0],
        [x + w, y + h, u1, v1],
        [x, y, u0, v0],
        [x + w, y + h, u1, v1],
        [x, y + h, u0, v1],
    ];
    for p in pts {
        out.extend_from_slice(&[p[0], p[1], p[2], p[3], c[0], c[1], c[2], c[3]]);
    }
}

unsafe fn upload_map_mesh(gl: &glow::Context, mesh: &MapMeshData) -> Result<GpuMesh, String> {
    unsafe {
        let vao = gl.create_vertex_array()?;
        let vbo = gl.create_buffer()?;
        let ebo = gl.create_buffer()?;
        gl.bind_vertex_array(Some(vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            as_u8_slice(&mesh.vertices),
            glow::STATIC_DRAW,
        );
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));
        gl.buffer_data_u8_slice(
            glow::ELEMENT_ARRAY_BUFFER,
            as_u8_slice(&mesh.indices),
            glow::STATIC_DRAW,
        );

        let stride = size_of::<MapVertex>() as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 3, glow::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, stride, 24);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, stride, 32);
        gl.bind_vertex_array(None);

        Ok(GpuMesh {
            vao,
            vbo,
            ebo,
            index_count: mesh.indices.len() as i32,
        })
    }
}

unsafe fn draw_mesh(gl: &glow::Context, m: &GpuMesh) {
    unsafe {
        gl.bind_vertex_array(Some(m.vao));
        gl.draw_elements(glow::TRIANGLES, m.index_count, glow::UNSIGNED_INT, 0);
        gl.bind_vertex_array(None);
    }
}

unsafe fn init_pick_target(
    gl: &glow::Context,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    rbo: glow::Renderbuffer,
    w: i32,
    h: i32,
) {
    let safe_w = w.max(1);
    let safe_h = h.max(1);
    unsafe {
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            safe_w,
            safe_h,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(None),
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
        gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);

        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rbo));
        gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT16, safe_w, safe_h);
        gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(rbo));
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.bind_renderbuffer(glow::RENDERBUFFER, None);
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
    }
}

unsafe fn compile_program(gl: &glow::Context, vs_src: &str, fs_src: &str) -> Result<glow::Program, String> {
    unsafe {
        let prog = gl.create_program()?;
        let vs = gl.create_shader(glow::VERTEX_SHADER)?;
        gl.shader_source(vs, vs_src);
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            return Err(format!("Error VS GLES3: {}", gl.get_shader_info_log(vs)));
        }

        let fs = gl.create_shader(glow::FRAGMENT_SHADER)?;
        gl.shader_source(fs, fs_src);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            return Err(format!("Error FS GLES3: {}", gl.get_shader_info_log(fs)));
        }

        gl.attach_shader(prog, vs);
        gl.attach_shader(prog, fs);
        gl.link_program(prog);
        if !gl.get_program_link_status(prog) {
            return Err(format!("Error link GLES3: {}", gl.get_program_info_log(prog)));
        }
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        Ok(prog)
    }
}

unsafe fn set_mat4(gl: &glow::Context, prog: glow::Program, name: &str, m: &Mat4) {
    unsafe {
        if let Some(loc) = gl.get_uniform_location(prog, name) {
            gl.uniform_matrix_4_f32_slice(Some(&loc), false, &m.to_cols_array());
        }
    }
}

unsafe fn set_vec3(gl: &glow::Context, prog: glow::Program, name: &str, v: Vec3) {
    unsafe {
        if let Some(loc) = gl.get_uniform_location(prog, name) {
            gl.uniform_3_f32(Some(&loc), v.x, v.y, v.z);
        }
    }
}

unsafe fn set_i32(gl: &glow::Context, prog: glow::Program, name: &str, v: i32) {
    unsafe {
        if let Some(loc) = gl.get_uniform_location(prog, name) {
            gl.uniform_1_i32(Some(&loc), v);
        }
    }
}

unsafe fn set_f32(gl: &glow::Context, prog: glow::Program, name: &str, v: f32) {
    unsafe {
        if let Some(loc) = gl.get_uniform_location(prog, name) {
            gl.uniform_1_f32(Some(&loc), v);
        }
    }
}

fn as_u8_slice<T>(data: &[T]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(data))
    }
}
