//! rust_core/src/renderer_gles3.rs
//!
//! Propósito y lógica:
//! Renderizador gráfico puro en OpenGL ES 3.0 (`#version 300 es` vía `glow`) en Rust:
//!   1) Sube a GPU las mallas del mapa mundial `.glb` generado en Blender.
//!   2) Dibuja el globo 3D con 6 niveles de calidad gráfica (`Patata` a `Max`) e iluminación
//!      solar + cielo + reflejo oceánico + relieve andino, más un **Filtro Cinemático**
//!      opcional (activo en `Max`) ejecutado sobre un FBO offscreen (`POST_FS`: Bloom multi-tap,
//!      ACES Filmic Tone Mapping, aberración micro-cromática, gradación cálida y viñeta).
//!   3) Implementa picking por GPU mediante Framebuffer offscreen para tocar estados exactos.
//!   4) Decodifica texturas `.webp` sin pérdida (`icons/infantry_helmet.webp` y atlas de 235
//!      banderas `icons/flags_atlas.webp`) mediante `image-webp` puro en Rust.
//!   5) Dibuja marcadores tácticos de batallones y columnas en marcha sobre el globo 3D,
//!      etiquetas de países adaptativas al zoom y toda la UI declarativa generada por Lua 5.5.

use std::collections::HashMap;
use std::io::Cursor;
use std::mem::size_of;

use fontdue::{Font, FontSettings};
use glam::{Mat4, Vec3};
use glow::HasContext;

use crate::game_state::{
    BattalionMapMarker, BattleMapMarker, CapitalMapMarker, CountryLabel, MarchMapMarker,
};
use crate::lua_bridge::GraphicsQuality;
use crate::map_glb::{LoadedWorldGlb, MapMeshData, MapVertex};
use crate::parser_txt::{block_f32, block_str, parse_txt};
use crate::ui_lua::UiDrawCmd;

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
out vec3 v_obj_pos;
out vec4 v_color;

void main() {
    vec4 world = u_model * vec4(a_pos, 1.0);
    v_world_pos = world.xyz;
    v_obj_pos = a_pos;
    v_normal = normalize(mat3(u_model) * a_normal);
    v_color = a_color;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
"#;

const MAP_FS: &str = r#"#version 300 es
precision highp float;
in vec3 v_normal;
in vec3 v_world_pos;
in vec3 v_obj_pos;
in vec4 v_color;

uniform sampler2D u_palette;
uniform vec3 u_light_dir;
uniform vec3 u_cam_pos;
uniform int u_pass_mode; // 0 = ocean, 1 = provinces, 2 = borders, 3 = picking
uniform float u_selected_id;
uniform int u_quality;   // 0=Patata, 1=U.Bajos, 2=Bajos, 3=Medios, 4=Altos, 5=Max
uniform float u_time;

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

    if (u_pass_mode == 0) {
        if (u_quality == 0) {
            // Patata: océano plano ultra-rápido sin cálculos trigonométricos ni especular
            vec3 flat_sea = vec3(0.036, 0.125, 0.220) * (0.62 + 0.38 * diff);
            frag_color = vec4(flat_sea, 1.0);
            return;
        }

        float radius = max(length(v_obj_pos), 0.001);
        float lat = asin(clamp(v_obj_pos.y / radius, -1.0, 1.0)) * 57.2957795;
        float polar = smoothstep(15.0, 82.0, abs(lat));
        vec3 mid_sea = vec3(0.042, 0.148, 0.260);
        vec3 deep_sea = vec3(0.020, 0.078, 0.160);
        vec3 sea_base = mix(mid_sea, deep_sea, polar);

        if (u_quality <= 2) {
            float rim_lo = (u_quality == 2) ? pow(1.0 - max(dot(n, v), 0.0), 3.6) * 0.45 : 0.0;
            vec3 col_lo = sea_base * (0.48 + 0.56 * diff) + vec3(0.10, 0.26, 0.42) * rim_lo;
            frag_color = vec4(col_lo, 1.0);
            return;
        }

        float lon = atan(-v_obj_pos.z, v_obj_pos.x) * 57.2957795;
        // Cuadrícula cartográfica sutil cada 15 grados (sin costura en +/-180)
        float d_lon = abs(mod(lon + 7.5, 15.0) - 7.5);
        float d_lat = abs(mod(lat + 7.5, 15.0) - 7.5);
        float raw_fw_lon = fwidth(lon);
        float fw_lat = max(fwidth(lat), 0.04);
        float g_lon = (raw_fw_lon > 10.0)
            ? 0.0
            : (1.0 - smoothstep(0.0, max(raw_fw_lon, 0.04) * 1.35, d_lon));
        float g_lat = 1.0 - smoothstep(0.0, fw_lat * 1.35, d_lat);
        float grid = max(g_lon, g_lat) * 0.16;

        // Olas micro-animadas y reflejo solar enriquecido en Altos/Max
        vec3 wave_n = n;
        if (u_quality >= 5) {
            float w1 = sin(lon * 0.85 + u_time * 0.9) * cos(lat * 0.95 - u_time * 0.7);
            float w2 = cos(lon * 1.6 - u_time * 1.2) * sin(lat * 1.5 + u_time * 0.85);
            vec3 tangent = normalize(cross(vec3(0.0, 1.0, 0.001), n));
            vec3 bitan = cross(n, tangent);
            wave_n = normalize(n + tangent * (w1 * 0.045) + bitan * (w2 * 0.045));
        }

        float ndotl = max(dot(wave_n, l), 0.0);
        float rim = pow(1.0 - max(dot(wave_n, v), 0.0), 3.2);
        vec3 half_v = normalize(l + v);
        float spec_pow = (u_quality >= 5) ? 54.0 : 36.0;
        float spec_str = (u_quality >= 5) ? 0.34 : ((u_quality == 4) ? 0.22 : 0.14);
        float spec = pow(max(dot(wave_n, half_v), 0.0), spec_pow) * spec_str;

        float sky_bounce = 0.40 + 0.65 * ndotl + ((u_quality >= 4) ? max(wave_n.y, 0.0) * 0.08 : 0.0);
        vec3 col = sea_base * sky_bounce;
        col = mix(col, vec3(0.14, 0.34, 0.48), grid);
        col += vec3(0.16, 0.38, 0.62) * rim * ((u_quality >= 5) ? 1.15 : 0.85);
        col += vec3(1.0, 0.94, 0.82) * spec;
        frag_color = vec4(col, 1.0);
        return;
    }

    if (u_pass_mode == 2) {
        float cls = v_color.r;
        vec3 bcol = vec3(0.07, 0.08, 0.10);
        float alpha = (u_quality == 0) ? 0.26 : 0.34;
        if (cls > 0.8) {
            bcol = vec3(0.05, 0.06, 0.08);
            alpha = 0.86;
        } else if (cls > 0.45) {
            bcol = vec3(0.04, 0.10, 0.16);
            alpha = 0.56;
        }
        bcol *= (0.55 + 0.45 * diff);
        frag_color = vec4(bcol, alpha);
        return;
    }

    int pid = int(prov_id + 0.5);
    ivec2 pcoord = ivec2(pid & 127, pid >> 7);
    vec3 base_col = texelFetch(u_palette, pcoord, 0).rgb;
    base_col = mix(base_col, vec3(0.82, 0.80, 0.74), 0.08);

    if (u_quality == 0) {
        vec3 flat_col = base_col * (0.65 + 0.35 * diff);
        if (abs(prov_id - u_selected_id) < 0.4 && u_selected_id > 0.5) {
            flat_col = mix(flat_col, vec3(0.98, 0.82, 0.34), 0.46);
        }
        frag_color = vec4(flat_col, 1.0);
        return;
    }

    vec3 radial = normalize(v_obj_pos);
    float elev = clamp((length(v_obj_pos) - 10.018) / 0.11, 0.0, 1.0);

    if (u_quality >= 2) {
        float slope = 1.0 - clamp(dot(n, radial), 0.0, 1.0);
        float slope_amt = (u_quality >= 4) ? 0.22 : 0.16;
        base_col *= (1.0 - slope_amt * slope);
        base_col = mix(base_col, vec3(0.82, 0.78, 0.72), elev * ((u_quality >= 5) ? 0.24 : 0.16));
    }

    if (u_quality >= 5 && elev > 0.52) {
        // Cumbres nevadas sutiles en cordilleras altas en calidad Max
        float snow = smoothstep(0.52, 0.88, elev) * 0.38;
        base_col = mix(base_col, vec3(0.95, 0.96, 0.98), snow);
    }

    float rim = (u_quality >= 3) ? pow(1.0 - max(dot(radial, v), 0.0), 3.4) : 0.0;
    float sky_fill = (u_quality >= 4) ? (0.44 + 0.62 * diff + max(n.y, 0.0) * 0.06) : (0.44 + 0.58 * diff);
    vec3 rim_col = (u_quality >= 5) ? vec3(0.22, 0.44, 0.68) * rim * 0.62 : vec3(0.11, 0.24, 0.38) * rim * 0.42;

    vec3 shaded = base_col * sky_fill + rim_col;
    if (u_quality >= 5) {
        vec3 half_l = normalize(l + v);
        float land_spec = pow(max(dot(n, half_l), 0.0), 22.0) * 0.07;
        shaded += vec3(1.0, 0.95, 0.85) * land_spec;
    }

    if (abs(prov_id - u_selected_id) < 0.4 && u_selected_id > 0.5) {
        float glow_p = (u_quality >= 5) ? 0.14 : 0.08;
        shaded = mix(shaded, vec3(0.98, 0.82, 0.34), 0.46) + vec3(glow_p, glow_p * 0.75, 0.01);
    }
    frag_color = vec4(shaded, 1.0);
}
"#;

const POST_VS: &str = r#"#version 300 es
precision highp float;
out vec2 v_uv;
void main() {
    vec2 pos = vec2((gl_VertexID == 1) ? 3.0 : -1.0, (gl_VertexID == 2) ? 3.0 : -1.0);
    v_uv = pos * 0.5 + 0.5;
    gl_Position = vec4(pos, 0.0, 1.0);
}
"#;

const POST_FS: &str = r#"#version 300 es
precision highp float;
in vec2 v_uv;

uniform sampler2D u_scene_tex;
uniform vec2 u_texel_size;
uniform int u_cinematic;

out vec4 frag_color;

vec3 aces_film(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec3 base = texture(u_scene_tex, v_uv).rgb;
    if (u_cinematic == 0) {
        frag_color = vec4(base, 1.0);
        return;
    }

    vec2 offsets[12] = vec2[12](
        vec2( 1.0,  0.0), vec2(-1.0,  0.0), vec2( 0.0,  1.0), vec2( 0.0, -1.0),
        vec2( 2.2,  2.2), vec2(-2.2,  2.2), vec2( 2.2, -2.2), vec2(-2.2, -2.2),
        vec2( 4.0,  1.4), vec2(-4.0, -1.4), vec2( 1.4, -4.0), vec2(-1.4,  4.0)
    );

    vec3 bloom = vec3(0.0);
    float w_sum = 0.0;
    for (int i = 0; i < 12; ++i) {
        vec3 s = texture(u_scene_tex, clamp(v_uv + offsets[i] * u_texel_size * 1.9, vec2(0.001), vec2(0.999))).rgb;
        float lum = dot(s, vec3(0.2126, 0.7152, 0.0722));
        float bright = smoothstep(0.45, 0.95, lum);
        float w = (i < 4) ? 1.0 : ((i < 8) ? 0.65 : 0.38);
        bloom += s * bright * w;
        w_sum += w;
    }
    bloom /= max(w_sum, 1.0);

    vec2 center_vec = v_uv - vec2(0.5);
    float dist2 = dot(center_vec, center_vec);
    vec2 shift = center_vec * dist2 * u_texel_size * 3.2;
    base.r = mix(base.r, texture(u_scene_tex, clamp(v_uv + shift, vec2(0.001), vec2(0.999))).r, 0.35);
    base.b = mix(base.b, texture(u_scene_tex, clamp(v_uv - shift, vec2(0.001), vec2(0.999))).b, 0.35);

    vec3 hdr = base * 1.15 + bloom * 0.62;
    vec3 mapped = aces_film(hdr);
    mapped = pow(mapped, vec3(0.95));
    mapped = mix(mapped, mapped * vec3(1.04, 1.01, 0.96), 0.35);

    float vig = 1.0 - smoothstep(0.34, 0.99, length(center_vec * vec2(1.15, 1.0)) * 1.24);
    mapped *= mix(0.75, 1.0, vig);

    frag_color = vec4(mapped, 1.0);
}
"#;

const UI_VS: &str = r#"#version 300 es
precision highp float;
layout(location = 0) in vec2 a_pos;
layout(location = 1) in vec2 a_uv;
layout(location = 2) in vec4 a_col;
layout(location = 3) in vec4 a_params; // (half_w, half_h, radius, mode)

uniform vec2 u_viewport;
out vec2 v_uv;
out vec4 v_col;
out vec4 v_params;

void main() {
    vec2 ndc = (a_pos / u_viewport) * 2.0 - 1.0;
    ndc.y = -ndc.y;
    v_uv = a_uv;
    v_col = a_col;
    v_params = a_params;
    gl_Position = vec4(ndc, 0.0, 1.0);
}
"#;

const UI_FS: &str = r#"#version 300 es
precision highp float;
in vec2 v_uv;
in vec4 v_col;
in vec4 v_params;

uniform sampler2D u_font_tex;
uniform sampler2D u_helmet_tex;
uniform sampler2D u_flags_tex;

out vec4 frag_color;

void main() {
    float mode = v_params.w;
    if (mode < -2.5) {
        vec4 tx = texture(u_flags_tex, v_uv);
        frag_color = vec4(tx.rgb * v_col.rgb, tx.a * v_col.a);
        return;
    }
    if (mode < -1.5) {
        vec4 tx = texture(u_helmet_tex, v_uv);
        frag_color = tx * v_col;
        return;
    }
    if (mode < -0.5) {
        float alpha = texture(u_font_tex, v_uv).r;
        frag_color = vec4(v_col.rgb, v_col.a * alpha);
        return;
    }

    if (mode <= 0.001) {
        frag_color = v_col;
        return;
    }

    vec2 half_sz = max(v_params.xy, vec2(1.0));
    float rad = clamp(v_params.z, 0.0, min(half_sz.x, half_sz.y));
    vec2 q = abs(v_uv) - (half_sz - vec2(rad));
    float dist = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - rad;

    if (mode >= 500.0) {
        float half_t = max((mode - 500.0) * 0.5, 0.5);
        float ring = abs(dist + half_t) - half_t;
        float mask = 1.0 - smoothstep(-0.85, 0.85, ring);
        frag_color = vec4(v_col.rgb, v_col.a * mask);
    } else {
        float soft = max(mode, 0.85);
        float mask = 1.0 - smoothstep(-soft * 0.5, soft * 0.5, dist);
        frag_color = vec4(v_col.rgb, v_col.a * mask);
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
    post_prog: glow::Program,
    ui_prog: glow::Program,
    ocean_mesh: Option<GpuMesh>,
    latam_mesh: Option<GpuMesh>,
    world_mesh: Option<GpuMesh>,
    border_meshes: Vec<GpuMesh>,
    palette_tex: glow::Texture,
    helmet_tex: glow::Texture,
    flags_tex: glow::Texture,
    flags_uv: HashMap<String, [f32; 4]>,
    pick_fbo: glow::Framebuffer,
    pick_tex: glow::Texture,
    pick_rbo: glow::Renderbuffer,
    scene_fbo: glow::Framebuffer,
    scene_tex: glow::Texture,
    scene_rbo: glow::Renderbuffer,
    scene_w: i32,
    scene_h: i32,
    post_vao: glow::VertexArray,
    ui_vao: glow::VertexArray,
    ui_vbo: glow::Buffer,
    font: FontAtlas,
    country_labels: Vec<CountryLabel>,
    battalion_markers: Vec<BattalionMapMarker>,
    march_markers: Vec<MarchMapMarker>,
    battle_markers: Vec<BattleMapMarker>,
    capital_markers: Vec<CapitalMapMarker>,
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
        let mut renderer = unsafe { Self::new_minimal(gl, font_bytes)? };
        unsafe { renderer.attach_world_glb(glb)? };
        Ok(renderer)
    }

    /// Inicializa shaders, FBOs, texturas WebP placeholder y fuente TTF para el primer frame inmediato.
    pub unsafe fn new_minimal(gl: glow::Context, font_bytes: &[u8]) -> Result<Self, String> {
        let map_prog = unsafe { compile_program(&gl, MAP_VS, MAP_FS)? };
        let post_prog = unsafe { compile_program(&gl, POST_VS, POST_FS)? };
        let ui_prog = unsafe { compile_program(&gl, UI_VS, UI_FS)? };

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

        let helmet_tex = unsafe { create_rgba_tex(&gl, 1, 1, &[255, 255, 255, 0], true)? };
        let flags_tex = unsafe { create_rgba_tex(&gl, 1, 1, &[40, 56, 76, 255], true)? };

        let pick_fbo = unsafe { gl.create_framebuffer()? };
        let pick_tex = unsafe { gl.create_texture()? };
        let pick_rbo = unsafe { gl.create_renderbuffer()? };
        unsafe { init_pick_target(&gl, pick_fbo, pick_tex, pick_rbo, 640, 360) };

        let scene_fbo = unsafe { gl.create_framebuffer()? };
        let scene_tex = unsafe { gl.create_texture()? };
        let scene_rbo = unsafe { gl.create_renderbuffer()? };
        unsafe { init_scene_target(&gl, scene_fbo, scene_tex, scene_rbo, 1280, 720) };

        let post_vao = unsafe { gl.create_vertex_array()? };

        let ui_vao = unsafe { gl.create_vertex_array()? };
        let ui_vbo = unsafe { gl.create_buffer()? };
        unsafe {
            gl.bind_vertex_array(Some(ui_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(ui_vbo));
            let stride = 12 * size_of::<f32>() as i32;
            gl.enable_vertex_attrib_array(0);
            gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, stride, 0);
            gl.enable_vertex_attrib_array(1);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 8);
            gl.enable_vertex_attrib_array(2);
            gl.vertex_attrib_pointer_f32(2, 4, glow::FLOAT, false, stride, 16);
            gl.enable_vertex_attrib_array(3);
            gl.vertex_attrib_pointer_f32(3, 4, glow::FLOAT, false, stride, 32);
            gl.bind_vertex_array(None);
        }

        let font = unsafe { FontAtlas::new(&gl, font_bytes)? };

        Ok(Self {
            gl,
            map_prog,
            post_prog,
            ui_prog,
            ocean_mesh: None,
            latam_mesh: None,
            world_mesh: None,
            border_meshes: Vec::new(),
            palette_tex,
            helmet_tex,
            flags_tex,
            flags_uv: HashMap::new(),
            pick_fbo,
            pick_tex,
            pick_rbo,
            scene_fbo,
            scene_tex,
            scene_rbo,
            scene_w: 1280,
            scene_h: 720,
            post_vao,
            ui_vao,
            ui_vbo,
            font,
            country_labels: Vec::new(),
            battalion_markers: Vec::new(),
            march_markers: Vec::new(),
            battle_markers: Vec::new(),
            capital_markers: Vec::new(),
            width: 1280,
            height: 720,
            cam_lon_deg: -62.0,
            cam_lat_deg: -16.0,
            cam_dist: 19.5,
        })
    }

    /// Decodifica y sube a GPU las texturas WebP sin pérdida (`icons/infantry_helmet.webp` y `icons/flags_atlas.webp`)
    /// junto al diccionario UV de 235 países (`data/flags_uv.txt`).
    pub unsafe fn upload_webp_assets(
        &mut self,
        helmet_webp: Option<&[u8]>,
        flags_webp: Option<&[u8]>,
        flags_uv_txt: Option<&str>,
    ) {
        if let Some(bytes) = helmet_webp {
            match decode_webp_rgba(bytes) {
                Ok((w, h, rgba)) => unsafe {
                    upload_rgba_into_tex(&self.gl, self.helmet_tex, w, h, &rgba);
                },
                Err(e) => log::warn!("No se pudo decodificar infantry_helmet.webp: {e}"),
            }
        }
        if let Some(bytes) = flags_webp {
            match decode_webp_rgba(bytes) {
                Ok((w, h, rgba)) => unsafe {
                    upload_rgba_into_tex(&self.gl, self.flags_tex, w, h, &rgba);
                },
                Err(e) => log::warn!("No se pudo decodificar flags_atlas.webp: {e}"),
            }
        }
        if let Some(txt) = flags_uv_txt {
            if let Ok(entries) = parse_txt(txt) {
                self.flags_uv.clear();
                for e in entries {
                    if e.key == "flag" {
                        if let Some(blk) = e.value.as_block() {
                            if let Some(iso) = block_str(blk, "iso") {
                                let u0 = block_f32(blk, "u0", 0.0);
                                let v0 = block_f32(blk, "v0", 0.0);
                                let u1 = block_f32(blk, "u1", 1.0);
                                let v1 = block_f32(blk, "v1", 1.0);
                                self.flags_uv.insert(iso.to_string(), [u0, v0, u1, v1]);
                            }
                        }
                    }
                }
            }
        }
    }

    pub unsafe fn attach_world_glb(&mut self, glb: &LoadedWorldGlb) -> Result<(), String> {
        self.ocean_mesh = glb
            .ocean
            .as_ref()
            .map(|m| unsafe { upload_map_mesh(&self.gl, m) })
            .transpose()?;
        self.latam_mesh = glb
            .latam
            .as_ref()
            .map(|m| unsafe { upload_map_mesh(&self.gl, m) })
            .transpose()?;
        self.world_mesh = glb
            .world
            .as_ref()
            .map(|m| unsafe { upload_map_mesh(&self.gl, m) })
            .transpose()?;
        self.border_meshes.clear();
        for b in &glb.borders {
            self.border_meshes
                .push(unsafe { upload_map_mesh(&self.gl, b)? });
        }
        Ok(())
    }

    /// Pre-rasteriza los glifos comunes (ASCII + español) durante la carga inicial.
    pub unsafe fn warmup_font(&mut self) {
        let chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZÁÉÍÓÚÜÑabcdefghijklmnopqrstuvwxyzáéíóúüñ0123456789.,:%+-/()•|~ ";
        for px in [12u32, 16u32, 20u32] {
            for ch in chars.chars() {
                unsafe {
                    self.font.get_or_rasterize(&self.gl, ch, px);
                }
            }
        }
    }

    pub fn set_country_labels(&mut self, labels: Vec<CountryLabel>) {
        self.country_labels = labels;
    }

    pub fn set_map_battalions(
        &mut self,
        battalions: Vec<BattalionMapMarker>,
        marches: Vec<MarchMapMarker>,
        battles: Vec<BattleMapMarker>,
        capitals: Vec<CapitalMapMarker>,
    ) {
        self.battalion_markers = battalions;
        self.march_markers = marches;
        self.battle_markers = battles;
        self.capital_markers = capitals;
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
            self.ensure_scene_target_size(self.width, self.height);
        }
    }

    unsafe fn ensure_scene_target_size(&mut self, target_w: i32, target_h: i32) {
        let tw = target_w.max(64);
        let th = target_h.max(64);
        if self.scene_w == tw && self.scene_h == th {
            return;
        }
        self.scene_w = tw;
        self.scene_h = th;
        unsafe {
            init_scene_target(&self.gl, self.scene_fbo, self.scene_tex, self.scene_rbo, tw, th);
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
            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

            self.gl.use_program(Some(self.map_prog));
            set_mat4(&self.gl, self.map_prog, "u_mvp", &mvp);
            set_mat4(&self.gl, self.map_prog, "u_model", &model);
            set_vec3(&self.gl, self.map_prog, "u_cam_pos", cam_pos);
            set_i32(&self.gl, self.map_prog, "u_pass_mode", 3);
            set_i32(&self.gl, self.map_prog, "u_quality", 0);
            set_f32(&self.gl, self.map_prog, "u_time", 0.0);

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
        show_globe: bool,
        ui_cmds: &[UiDrawCmd],
        selected_prov_id: Option<u32>,
        show_borders: bool,
        quality: GraphicsQuality,
        cinematic_filter: bool,
        time_s: f32,
    ) {
        let res_scale = quality.resolution_scale();
        let use_offscreen = show_globe && (cinematic_filter || res_scale < 0.99);

        if use_offscreen {
            let sw = ((self.width as f32) * res_scale).round() as i32;
            let sh = ((self.height as f32) * res_scale).round() as i32;
            unsafe { self.ensure_scene_target_size(sw, sh) };
        }

        unsafe {
            if show_globe {
                if use_offscreen {
                    self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.scene_fbo));
                    self.gl.viewport(0, 0, self.scene_w, self.scene_h);
                } else {
                    self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    self.gl.viewport(0, 0, self.width, self.height);
                }
                self.gl.clear_color(0.025, 0.045, 0.085, 1.0);
                self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);

                self.gl.enable(glow::DEPTH_TEST);
                self.gl.depth_mask(true);
                self.gl.disable(glow::BLEND);
                let (mvp, model, cam_pos) = self.camera_matrices();
                let forward = (-cam_pos).normalize();
                let cam_right = forward.cross(Vec3::Y).normalize_or_zero();
                let light_dir = (cam_pos - cam_right * 11.0 + Vec3::Y * 13.0).normalize();

                self.gl.use_program(Some(self.map_prog));
                set_mat4(&self.gl, self.map_prog, "u_mvp", &mvp);
                set_mat4(&self.gl, self.map_prog, "u_model", &model);
                set_vec3(&self.gl, self.map_prog, "u_cam_pos", cam_pos);
                set_vec3(&self.gl, self.map_prog, "u_light_dir", light_dir);
                set_f32(&self.gl, self.map_prog, "u_selected_id", selected_prov_id.unwrap_or(0) as f32);
                set_i32(&self.gl, self.map_prog, "u_quality", quality as i32);
                set_f32(&self.gl, self.map_prog, "u_time", time_s);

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
                    self.gl.enable(glow::BLEND);
                    self.gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
                    self.gl.depth_mask(false);
                    set_i32(&self.gl, self.map_prog, "u_pass_mode", 2);
                    for bm in &self.border_meshes {
                        draw_mesh(&self.gl, bm);
                    }
                    self.gl.depth_mask(true);
                    self.gl.disable(glow::BLEND);
                }

                if use_offscreen {
                    self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    self.gl.viewport(0, 0, self.width, self.height);
                    self.gl.disable(glow::DEPTH_TEST);
                    self.gl.disable(glow::BLEND);
                    self.gl.use_program(Some(self.post_prog));
                    self.gl.active_texture(glow::TEXTURE0);
                    self.gl.bind_texture(glow::TEXTURE_2D, Some(self.scene_tex));
                    set_i32(&self.gl, self.post_prog, "u_scene_tex", 0);
                    if let Some(loc) = self.gl.get_uniform_location(self.post_prog, "u_texel_size") {
                        self.gl.uniform_2_f32(
                            Some(&loc),
                            1.0 / (self.scene_w as f32).max(1.0),
                            1.0 / (self.scene_h as f32).max(1.0),
                        );
                    }
                    set_i32(&self.gl, self.post_prog, "u_cinematic", if cinematic_filter { 1 } else { 0 });
                    self.gl.bind_vertex_array(Some(self.post_vao));
                    self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
                    self.gl.bind_vertex_array(None);
                }
            } else {
                self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                self.gl.viewport(0, 0, self.width, self.height);
                self.gl.clear_color(0.03, 0.05, 0.09, 1.0);
                self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            }

            // Pasada 2D nítida: etiquetas de países, batallones sobre el mapa y UI Lua 5.5
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.enable(glow::BLEND);
            self.gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            self.gl.use_program(Some(self.ui_prog));
            if let Some(loc) = self.gl.get_uniform_location(self.ui_prog, "u_viewport") {
                self.gl.uniform_2_f32(Some(&loc), self.width as f32, self.height as f32);
            }

            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.font.tex));
            set_i32(&self.gl, self.ui_prog, "u_font_tex", 0);

            self.gl.active_texture(glow::TEXTURE1);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.helmet_tex));
            set_i32(&self.gl, self.ui_prog, "u_helmet_tex", 1);

            self.gl.active_texture(glow::TEXTURE2);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.flags_tex));
            set_i32(&self.gl, self.ui_prog, "u_flags_tex", 2);

            self.gl.bind_vertex_array(Some(self.ui_vao));

            if show_globe {
                self.draw_country_labels();
                self.draw_battalion_markers(time_s);
            }

            self.draw_ui_commands(ui_cmds);
            self.gl.bind_vertex_array(None);
        }
    }

    fn project_sphere_dir(&self, mvp: &Mat4, cam_dir: Vec3, dir_arr: [f32; 3], min_dot: f32) -> Option<(f32, f32)> {
        let dir = Vec3::from_array(dir_arr);
        if dir.dot(cam_dir) < min_dot {
            return None;
        }
        let world_p = dir * 10.07;
        let clip = *mvp * world_p.extend(1.0);
        if clip.w <= 0.001 {
            return None;
        }
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        if ndc_x.abs() > 0.96 || ndc_y.abs() > 0.92 {
            return None;
        }
        let sx = (ndc_x * 0.5 + 0.5) * (self.width as f32);
        let sy = (0.5 - ndc_y * 0.5) * (self.height as f32);
        Some((sx, sy))
    }

    /// Dibuja iconos de capitales de países, combates activos, columnas en marcha
    /// y guarniciones con indicador de moral sobre el globo 3D.
    unsafe fn draw_battalion_markers(&mut self, time_s: f32) {
        if self.battalion_markers.is_empty()
            && self.march_markers.is_empty()
            && self.battle_markers.is_empty()
            && self.capital_markers.is_empty()
        {
            return;
        }
        let vw = self.width as f32;
        let vh = self.height as f32;
        let ui_scale = (vh / 540.0).clamp(0.75, 2.2);
        let (mvp, _, cam_pos) = self.camera_matrices();
        let cam_dir = cam_pos.normalize();
        let cam_d = self.cam_dist;

        let mut verts: Vec<f32> = Vec::with_capacity(3072);
        let mut placed_boxes: Vec<[f32; 4]> = Vec::new();
        let mut cap_boxes: Vec<[f32; 4]> = Vec::new();
        let px_size = (11.0 * ui_scale).round().clamp(10.0, 18.0) as u32;

        let mut capital_prov_ids = std::collections::HashSet::with_capacity(self.capital_markers.len());
        for c in &self.capital_markers {
            capital_prov_ids.insert(c.prov_id);
        }

        // -1) Iconos de capitales nacionales sobre el globo 3D (estrella dorada en sello oscuro)
        let cap_count = self.capital_markers.len();
        for idx in 0..cap_count {
            let c = self.capital_markers[idx].clone();
            if cam_d > 26.5 && c.relation == 0 && c.prov_count < 4 {
                continue;
            }
            let Some((cx, cy)) = self.project_sphere_dir(&mvp, cam_dir, c.dir, 0.20) else {
                continue;
            };
            let star_r = (if c.relation == 1 { 7.8 } else { 6.4 }) * ui_scale;
            if cx - star_r < 4.0 || cx + star_r > vw - 4.0 || cy - star_r < vh * 0.145 || cy + star_r > vh * 0.79 {
                continue;
            }
            let crect = [cx - star_r - 2.0, cy - star_r - 2.0, cx + star_r + 2.0, cy + star_r + 2.0];
            if cap_boxes.iter().any(|b| crect[0] < b[2] && crect[2] > b[0] && crect[1] < b[3] && crect[3] > b[1]) {
                continue;
            }
            cap_boxes.push(crect);
            let ring_col = match c.relation {
                1 => [0.98, 0.84, 0.30, 1.0],
                3 => [0.92, 0.30, 0.28, 0.98],
                2 => [0.34, 0.68, 0.96, 0.98],
                _ => [0.85, 0.74, 0.44, 0.92],
            };
            let star_col = if c.relation == 1 {
                [1.0, 0.90, 0.34, 1.0]
            } else {
                [0.97, 0.88, 0.56, 0.96]
            };
            push_capital_star_icon(&mut verts, cx, cy, star_r, star_col, ring_col);
        }

        // 0) Combates activos de varios días (máxima prioridad táctica)
        let battle_count = self.battle_markers.len();
        for idx in 0..battle_count {
            let b = self.battle_markers[idx].clone();
            let Some((cx, cy)) = self.project_sphere_dir(&mvp, cam_dir, b.dir, 0.14) else {
                continue;
            };
            let bw = 62.0 * ui_scale;
            let bh = 22.0 * ui_scale;
            let bx = cx - bw * 0.5;
            let by = cy - bh * 0.5;
            if bx < 4.0 || bx + bw > vw - 4.0 || by < vh * 0.14 || by + bh > vh * 0.80 {
                continue;
            }
            placed_boxes.push([bx - 3.0, by - 3.0, bx + bw + 3.0, by + bh + 3.0]);

            let pulse = 0.78 + 0.22 * (time_s * 5.2).sin();
            let ring_col = [0.95 * pulse, 0.28 * pulse, 0.20, 0.98];
            push_ui_sdf_box(&mut verts, bx - 2.0 * ui_scale, by - 2.0 * ui_scale, bw + 4.0 * ui_scale, bh + 4.0 * ui_scale, 5.0 * ui_scale, 501.8, ring_col, ring_col);
            push_ui_sdf_box(&mut verts, bx + 1.0, by + 2.0, bw, bh, 4.0 * ui_scale, 3.0, [0.0, 0.0, 0.0, 0.52], [0.0, 0.0, 0.0, 0.52]);
            push_ui_sdf_box(&mut verts, bx, by, bw, bh, 4.0 * ui_scale, 1.1, [0.22, 0.06, 0.07, 0.97], [0.11, 0.03, 0.04, 0.97]);
            push_ui_sdf_box(&mut verts, bx, by, bw, bh, 4.0 * ui_scale, 501.4, [0.92, 0.72, 0.26, 0.96], [0.92, 0.72, 0.26, 0.96]);

            let fw = 13.0 * ui_scale;
            let fh = 9.0 * ui_scale;
            if let Some(&uv) = self.flags_uv.get(&b.attacker_iso) {
                push_flag_quad(&mut verts, bx + 3.0 * ui_scale, by + (bh - fh) * 0.5, fw, fh, uv, 1.0);
            }
            if let Some(&uv) = self.flags_uv.get(&b.defender_iso) {
                push_flag_quad(&mut verts, bx + bw - fw - 3.0 * ui_scale, by + (bh - fh) * 0.5, fw, fh, uv, 1.0);
            }
            let battle_txt = format!("{}v{}", b.attacker_battalions, b.defender_battalions);
            unsafe {
                self.push_text_centered(&mut verts, &battle_txt, bx + fw + 3.0 * ui_scale, by, bw - (fw + 3.0 * ui_scale) * 2.0, bh, px_size, [1.0, 0.94, 0.78, 1.0]);
            }
        }

        // 1) Columnas en marcha en tiempo real (máxima prioridad visual)
        let march_count = self.march_markers.len();
        for idx in 0..march_count {
            let m = self.march_markers[idx].clone();
            let Some((cx, cy)) = self.project_sphere_dir(&mvp, cam_dir, m.cur_dir, 0.16) else {
                continue;
            };
            let accent = match m.relation {
                1 => [0.22, 0.80, 0.52, 0.95],
                3 => [0.88, 0.25, 0.26, 0.95],
                2 => [0.28, 0.62, 0.94, 0.95],
                _ => [0.76, 0.72, 0.56, 0.90],
            };
            if let (Some((fx, fy)), Some((tx, ty))) = (
                self.project_sphere_dir(&mvp, cam_dir, m.from_dir, 0.10),
                self.project_sphere_dir(&mvp, cam_dir, m.to_dir, 0.10),
            ) {
                for step in 1..=5 {
                    let t = (step as f32) / 6.0;
                    let dx = fx + (tx - fx) * t;
                    let dy = fy + (ty - fy) * t;
                    let dot_r = 2.2 * ui_scale;
                    push_ui_sdf_box(&mut verts, dx - dot_r, dy - dot_r, dot_r * 2.0, dot_r * 2.0, dot_r, 1.0, accent, accent);
                }
            }

            let bw = 42.0 * ui_scale;
            let bh = 21.0 * ui_scale;
            let bx = cx - bw * 0.5;
            let by = cy - bh * 0.5;
            if bx < 4.0 || bx + bw > vw - 4.0 || by < vh * 0.14 || by + bh > vh * 0.80 {
                continue;
            }
            placed_boxes.push([bx - 2.0, by - 2.0, bx + bw + 2.0, by + bh + 2.0]);

            push_ui_sdf_box(&mut verts, bx + 1.0, by + 2.0, bw, bh, 4.0 * ui_scale, 3.0, [0.0, 0.0, 0.0, 0.48], [0.0, 0.0, 0.0, 0.48]);
            push_ui_sdf_box(&mut verts, bx, by, bw, bh, 4.0 * ui_scale, 1.1, [0.07, 0.11, 0.16, 0.96], [0.04, 0.07, 0.10, 0.96]);
            push_ui_sdf_box(&mut verts, bx, by, bw, bh, 4.0 * ui_scale, 501.4, accent, accent);

            // Barra superior de moralidad + barra inferior de progreso de marcha
            let morale_col = morale_bar_color(m.morale);
            push_ui_quad(&mut verts, bx + 3.0 * ui_scale, by + 1.6 * ui_scale, (bw - 6.0 * ui_scale) * (m.morale / 100.0).clamp(0.06, 1.0), 1.6 * ui_scale, morale_col, morale_col);
            push_ui_quad(&mut verts, bx + 3.0 * ui_scale, by + bh - 3.2 * ui_scale, (bw - 6.0 * ui_scale) * m.progress.clamp(0.08, 1.0), 2.0 * ui_scale, accent, accent);

            let fw = 15.0 * ui_scale;
            let fh = 10.5 * ui_scale;
            if let Some(&uv) = self.flags_uv.get(&m.owner_iso) {
                push_flag_quad(&mut verts, bx + 3.5 * ui_scale, by + 4.4 * ui_scale, fw, fh, uv, 1.0);
            }
            let num = format!("{}", m.battalions);
            unsafe {
                self.push_text_centered(&mut verts, &num, bx + 20.0 * ui_scale, by + 1.8 * ui_scale, bw - 21.0 * ui_scale, bh - 5.0 * ui_scale, px_size, [0.98, 0.95, 0.85, 1.0]);
            }
        }

        // 2) Guarniciones estacionadas (con barra de moral y estrella de capital si aplica)
        let bat_count = self.battalion_markers.len();
        for idx in 0..bat_count {
            let m = self.battalion_markers[idx].clone();
            if cam_d > 29.0 && m.relation == 0 && m.battalions < 2 {
                continue;
            }
            let Some((cx, cy)) = self.project_sphere_dir(&mvp, cam_dir, m.dir, 0.22) else {
                continue;
            };
            let is_cap = capital_prov_ids.contains(&m.prov_id);
            let bw = 40.0 * ui_scale;
            let bh = 20.0 * ui_scale;
            let bx = cx - bw * 0.5;
            let by = cy - bh * 0.5 + if is_cap { 7.5 * ui_scale } else { 0.0 };
            if bx < 4.0 || bx + bw > vw - 4.0 || by < vh * 0.145 || by + bh > vh * 0.79 {
                continue;
            }
            let rect = [bx - 2.0, by - 2.0, bx + bw + 2.0, by + bh + 2.0];
            let overlaps = placed_boxes.iter().any(|b| {
                rect[0] < b[2] && rect[2] > b[0] && rect[1] < b[3] && rect[3] > b[1]
            });
            if overlaps {
                continue;
            }
            placed_boxes.push(rect);

            let border_col = if m.is_march_origin {
                let p = 0.82 + 0.18 * (time_s * 5.0).sin();
                [1.0 * p, 0.85 * p, 0.25, 1.0]
            } else {
                match m.relation {
                    1 => [0.22, 0.78, 0.48, 0.95],
                    3 => [0.84, 0.24, 0.24, 0.95],
                    2 => [0.26, 0.58, 0.90, 0.95],
                    _ => [0.55, 0.60, 0.68, 0.85],
                }
            };

            if m.is_march_origin {
                push_ui_sdf_box(&mut verts, bx - 2.5 * ui_scale, by - 2.5 * ui_scale, bw + 5.0 * ui_scale, bh + 5.0 * ui_scale, 5.5 * ui_scale, 502.0, border_col, border_col);
            }
            push_ui_sdf_box(&mut verts, bx + 1.0, by + 1.8, bw, bh, 3.8 * ui_scale, 2.8, [0.0, 0.0, 0.0, 0.40], [0.0, 0.0, 0.0, 0.40]);
            push_ui_sdf_box(&mut verts, bx, by, bw, bh, 3.8 * ui_scale, 1.1, [0.08, 0.12, 0.17, 0.93], [0.05, 0.08, 0.12, 0.93]);
            push_ui_sdf_box(&mut verts, bx, by, bw, bh, 3.8 * ui_scale, 501.2, border_col, border_col);

            // Barra de moralidad en el pie de la ficha de guarnición
            let m_col = morale_bar_color(m.morale);
            push_ui_quad(&mut verts, bx + 3.0 * ui_scale, by + bh - 3.3 * ui_scale, bw - 6.0 * ui_scale, 1.8 * ui_scale, [0.04, 0.06, 0.09, 0.85], [0.04, 0.06, 0.09, 0.85]);
            push_ui_quad(&mut verts, bx + 3.0 * ui_scale, by + bh - 3.3 * ui_scale, (bw - 6.0 * ui_scale) * (m.morale / 100.0).clamp(0.06, 1.0), 1.8 * ui_scale, m_col, m_col);

            let fw = 15.0 * ui_scale;
            let fh = 10.5 * ui_scale;
            if let Some(&uv) = self.flags_uv.get(&m.owner_iso) {
                push_flag_quad(&mut verts, bx + 3.5 * ui_scale, by + 3.0 * ui_scale, fw, fh, uv, 1.0);
            }
            let num = format!("{}", m.battalions);
            unsafe {
                self.push_text_centered(&mut verts, &num, bx + 19.5 * ui_scale, by, bw - 20.5 * ui_scale, bh - 3.0 * ui_scale, px_size, [0.96, 0.93, 0.85, 1.0]);
            }
            if is_cap {
                push_capital_star_icon(&mut verts, bx, by + 1.0, 5.4 * ui_scale, [1.0, 0.88, 0.30, 1.0], [0.95, 0.78, 0.25, 1.0]);
            }
        }

        if !verts.is_empty() {
            unsafe {
                self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.ui_vbo));
                self.gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    as_u8_slice(&verts),
                    glow::DYNAMIC_DRAW,
                );
                self.gl.draw_arrays(glow::TRIANGLES, 0, (verts.len() / 12) as i32);
            }
        }
    }

    /// Dibuja los nombres de los países proyectados sobre el globo 3D.
    unsafe fn draw_country_labels(&mut self) {
        if self.country_labels.is_empty() || self.cam_dist <= 13.8 {
            return;
        }

        let vw = self.width as f32;
        let vh = self.height as f32;
        let ui_scale = (vh / 540.0).clamp(0.75, 2.5);
        let (mvp, _, cam_pos) = self.camera_matrices();
        let cam_dir = cam_pos.normalize();
        let cam_d = self.cam_dist;

        let mut text_verts: Vec<f32> = Vec::new();
        let mut placed_boxes: Vec<[f32; 4]> = Vec::new();

        let label_count = self.country_labels.len();
        for idx in 0..label_count {
            let (anchor_arr, spread_deg, prov_count) = {
                let lbl = &self.country_labels[idx];
                (lbl.anchor_dir, lbl.spread_deg, lbl.prov_count)
            };

            let anchor = Vec3::from_array(anchor_arr);
            let dot_cam = anchor.dot(cam_dir);
            if dot_cam < 0.22 {
                continue;
            }
            let horizon_fade = ((dot_cam - 0.22) / 0.22).clamp(0.0, 1.0);

            let (appear_far, disappear_start, disappear_end) = if prov_count >= 12 || spread_deg >= 12.0 {
                (42.0_f32, 18.0_f32, 14.0_f32)
            } else if prov_count >= 4 || spread_deg >= 4.5 {
                (31.0_f32, 17.2_f32, 13.8_f32)
            } else {
                (24.5_f32, 16.4_f32, 13.8_f32)
            };

            let far_fade = if cam_d > appear_far - 3.5 {
                ((appear_far - cam_d) / 3.5).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let near_fade = ((cam_d - disappear_end) / (disappear_start - disappear_end)).clamp(0.0, 1.0);
            let alpha = horizon_fade * far_fade * near_fade;
            if alpha <= 0.04 {
                continue;
            }

            let world_p = anchor * 10.07;
            let clip = mvp * world_p.extend(1.0);
            if clip.w <= 0.001 {
                continue;
            }
            let ndc_x = clip.x / clip.w;
            let ndc_y = clip.y / clip.w;
            if ndc_x.abs() > 0.94 || ndc_y.abs() > 0.88 {
                continue;
            }

            let sx = (ndc_x * 0.5 + 0.5) * vw;
            let sy = (0.5 - ndc_y * 0.5) * vh;

            let zoom_scale = (22.0 / cam_d).clamp(0.74, 1.32);
            let tier_base = 10.0 + (spread_deg * 0.26).min(6.5);
            let raw_px = tier_base * zoom_scale * ui_scale;
            let px_size = (((raw_px / 2.0).round() as u32) * 2).clamp(10, 26);

            let name = self.country_labels[idx].name.clone();
            let mut total_w = 0.0f32;
            for ch in name.chars() {
                let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
                total_w += gm.advance;
            }

            let pad_x = 10.0 * ui_scale;
            let pad_y = 6.0 * ui_scale;
            let box_rect = [
                sx - total_w * 0.5 - pad_x,
                sy - (px_size as f32) * 0.55 - pad_y,
                sx + total_w * 0.5 + pad_x,
                sy + (px_size as f32) * 0.55 + pad_y,
            ];

            let overlaps = placed_boxes.iter().any(|b| {
                box_rect[0] < b[2] && box_rect[2] > b[0] && box_rect[1] < b[3] && box_rect[3] > b[1]
            });
            if overlaps {
                continue;
            }
            placed_boxes.push(box_rect);

            let shadow_col = [0.03, 0.04, 0.07, alpha * 0.86];
            let main_col = [0.97, 0.94, 0.84, alpha * 0.92];
            let sh_off = 1.6 * ui_scale;

            let mut cx = sx - total_w * 0.5;
            let baseline = sy + (px_size as f32) * 0.34;
            for ch in name.chars() {
                let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
                if gm.w > 0.0 && gm.h > 0.0 {
                    let gx = cx + gm.xmin;
                    let gy = baseline - gm.h - gm.ymin;
                    push_tex_quad(&mut text_verts, gx + sh_off, gy + sh_off, gm.w, gm.h, gm.u0, gm.v0, gm.u1, gm.v1, shadow_col);
                    push_tex_quad(&mut text_verts, gx, gy, gm.w, gm.h, gm.u0, gm.v0, gm.u1, gm.v1, main_col);
                }
                cx += gm.advance;
            }
        }

        if !text_verts.is_empty() {
            unsafe {
                self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.ui_vbo));
                self.gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    as_u8_slice(&text_verts),
                    glow::DYNAMIC_DRAW,
                );
                self.gl.draw_arrays(glow::TRIANGLES, 0, (text_verts.len() / 12) as i32);
            }
        }
    }

    /// Ejecuta en orden estricto de pintado las primitivas emitidas por Lua 5.5 (`lua/ui_renderer.lua`)
    /// en una sola llamada de dibujo OpenGL ES 3.0.
    unsafe fn draw_ui_commands(&mut self, cmds: &[UiDrawCmd]) {
        if cmds.is_empty() {
            return;
        }
        let mut verts: Vec<f32> = Vec::with_capacity(cmds.len() * 72);

        for cmd in cmds {
            match cmd {
                UiDrawCmd::Quad { x, y, w, h, top_col, bot_col } => {
                    push_ui_quad(&mut verts, *x, *y, *w, *h, *top_col, *bot_col);
                }
                UiDrawCmd::RoundedQuad { x, y, w, h, radius, softness, top_col, bot_col } => {
                    push_ui_sdf_box(&mut verts, *x, *y, *w, *h, *radius, *softness, *top_col, *bot_col);
                }
                UiDrawCmd::RoundedBorder { x, y, w, h, radius, thick, col } => {
                    let mode = 500.0 + thick.max(0.5);
                    push_ui_sdf_box(&mut verts, *x, *y, *w, *h, *radius, mode, *col, *col);
                }
                UiDrawCmd::Image { asset: _, x, y, w, h, tint } => {
                    push_image_quad(&mut verts, *x, *y, *w, *h, *tint);
                }
                UiDrawCmd::Flag { iso, x, y, w, h, alpha } => {
                    if let Some(&uv) = self.flags_uv.get(iso.as_str()) {
                        push_flag_quad(&mut verts, *x, *y, *w, *h, uv, *alpha);
                    } else {
                        push_ui_quad(&mut verts, *x, *y, *w, *h, [0.16, 0.24, 0.34, *alpha], [0.10, 0.16, 0.24, *alpha]);
                    }
                }
                UiDrawCmd::TextCentered { text, x, y, w, h, px_size, col } => {
                    unsafe {
                        self.push_text_centered(&mut verts, text, *x, *y, *w, *h, *px_size, *col);
                    }
                }
                UiDrawCmd::TextWrapped { text, x, y, max_w, px_size, col, align } => {
                    unsafe {
                        self.push_text_wrapped(&mut verts, text, *x, *y, *max_w, *px_size, *col, align);
                    }
                }
            }
        }

        if !verts.is_empty() {
            unsafe {
                self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.ui_vbo));
                self.gl.buffer_data_u8_slice(
                    glow::ARRAY_BUFFER,
                    as_u8_slice(&verts),
                    glow::DYNAMIC_DRAW,
                );
                self.gl.draw_arrays(glow::TRIANGLES, 0, (verts.len() / 12) as i32);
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

    #[allow(clippy::too_many_arguments)]
    unsafe fn push_text_wrapped(
        &mut self,
        out: &mut Vec<f32>,
        text: &str,
        bx: f32,
        by: f32,
        max_w: f32,
        px_size: u32,
        col: [f32; 4],
        align: &str,
    ) {
        let line_h = (px_size as f32) * 1.28;
        let mut baseline = by + (px_size as f32);

        for raw_line in text.split('\n') {
            if align == "center" || align == "right" {
                let mut line_w = 0.0f32;
                for ch in raw_line.chars() {
                    let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
                    line_w += gm.advance;
                }
                let mut cx = if align == "right" {
                    bx + (max_w - line_w).max(0.0)
                } else {
                    bx + ((max_w - line_w) * 0.5).max(0.0)
                };
                for ch in raw_line.chars() {
                    let gm = unsafe { self.font.get_or_rasterize(&self.gl, ch, px_size) };
                    if gm.w > 0.0 && gm.h > 0.0 {
                        let gx = cx + gm.xmin;
                        let gy = baseline - gm.h - gm.ymin;
                        push_tex_quad(out, gx, gy, gm.w, gm.h, gm.u0, gm.v0, gm.u1, gm.v1, col);
                    }
                    cx += gm.advance;
                }
                baseline += line_h;
                continue;
            }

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

fn decode_webp_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut dec = image_webp::WebPDecoder::new(Cursor::new(bytes))
        .map_err(|e| format!("Error abriendo WebP: {e:?}"))?;
    let (w, h) = dec.dimensions();
    let has_alpha = dec.has_alpha();
    let buf_size = dec
        .output_buffer_size()
        .ok_or_else(|| "Buffer WebP excede tamaño soportado".to_string())?;
    let mut raw = vec![0u8; buf_size];
    dec.read_image(&mut raw)
        .map_err(|e| format!("Error decodificando WebP: {e:?}"))?;
    if has_alpha {
        Ok((w, h, raw))
    } else {
        let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
        for chunk in raw.chunks_exact(3) {
            rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
        }
        Ok((w, h, rgba))
    }
}

unsafe fn create_rgba_tex(
    gl: &glow::Context,
    w: u32,
    h: u32,
    rgba: &[u8],
    clamp_edge: bool,
) -> Result<glow::Texture, String> {
    let tex = unsafe { gl.create_texture()? };
    unsafe {
        upload_rgba_into_tex(gl, tex, w, h, rgba);
        let wrap = if clamp_edge {
            glow::CLAMP_TO_EDGE as i32
        } else {
            glow::REPEAT as i32
        };
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, wrap);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, wrap);
    }
    Ok(tex)
}

unsafe fn upload_rgba_into_tex(
    gl: &glow::Context,
    tex: glow::Texture,
    w: u32,
    h: u32,
    rgba: &[u8],
) {
    unsafe {
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 4);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA8 as i32,
            w as i32,
            h as i32,
            0,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
            glow::PixelUnpackData::Slice(Some(rgba)),
        );
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    }
}

fn push_ui_quad(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    top_col: [f32; 4],
    bot_col: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let pts = [
        (x, y, top_col),
        (x + w, y, top_col),
        (x + w, y + h, bot_col),
        (x, y, top_col),
        (x + w, y + h, bot_col),
        (x, y + h, bot_col),
    ];
    for (vx, vy, c) in pts {
        out.extend_from_slice(&[vx, vy, 0.0, 0.0, c[0], c[1], c[2], c[3], 0.0, 0.0, 0.0, 0.0]);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_ui_sdf_box(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    mode: f32,
    top_col: [f32; 4],
    bot_col: [f32; 4],
) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let hw = w * 0.5;
    let hh = h * 0.5;
    let expand = if mode >= 500.0 {
        1.5
    } else if mode > 2.0 {
        mode * 0.55
    } else {
        1.2
    };
    let lx0 = -hw - expand;
    let lx1 = hw + expand;
    let ly0 = -hh - expand;
    let ly1 = hh + expand;
    let x0 = x - expand;
    let x1 = x + w + expand;
    let y0 = y - expand;
    let y1 = y + h + expand;

    let pts = [
        (x0, y0, lx0, ly0, top_col),
        (x1, y0, lx1, ly0, top_col),
        (x1, y1, lx1, ly1, bot_col),
        (x0, y0, lx0, ly0, top_col),
        (x1, y1, lx1, ly1, bot_col),
        (x0, y1, lx0, ly1, bot_col),
    ];
    for (vx, vy, uvx, uvy, c) in pts {
        out.extend_from_slice(&[vx, vy, uvx, uvy, c[0], c[1], c[2], c[3], hw, hh, radius, mode]);
    }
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
        out.extend_from_slice(&[p[0], p[1], p[2], p[3], c[0], c[1], c[2], c[3], 0.0, 0.0, 0.0, -1.0]);
    }
}

fn push_image_quad(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    c: [f32; 4],
) {
    let pts = [
        [x, y, 0.0, 0.0],
        [x + w, y, 1.0, 0.0],
        [x + w, y + h, 1.0, 1.0],
        [x, y, 0.0, 0.0],
        [x + w, y + h, 1.0, 1.0],
        [x, y + h, 0.0, 1.0],
    ];
    for p in pts {
        out.extend_from_slice(&[p[0], p[1], p[2], p[3], c[0], c[1], c[2], c[3], 0.0, 0.0, 0.0, -2.0]);
    }
}

fn push_flag_quad(
    out: &mut Vec<f32>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    uv: [f32; 4],
    alpha: f32,
) {
    let [u0, v0, u1, v1] = uv;
    let pts = [
        [x, y, u0, v0],
        [x + w, y, u1, v0],
        [x + w, y + h, u1, v1],
        [x, y, u0, v0],
        [x + w, y + h, u1, v1],
        [x, y + h, u0, v1],
    ];
    for p in pts {
        out.extend_from_slice(&[p[0], p[1], p[2], p[3], 1.0, 1.0, 1.0, alpha, 0.0, 0.0, 0.0, -3.0]);
    }
}

fn morale_bar_color(morale: f32) -> [f32; 4] {
    if morale >= 65.0 {
        [0.24, 0.84, 0.48, 0.96]
    } else if morale >= 35.0 {
        [0.94, 0.72, 0.22, 0.96]
    } else {
        [0.92, 0.24, 0.24, 0.96]
    }
}

fn push_capital_star_icon(
    out: &mut Vec<f32>,
    cx: f32,
    cy: f32,
    radius: f32,
    star_col: [f32; 4],
    ring_col: [f32; 4],
) {
    let d = radius * 2.0;
    push_ui_sdf_box(
        out,
        cx - radius + 0.8,
        cy - radius + 1.2,
        d,
        d,
        radius,
        2.2,
        [0.0, 0.0, 0.0, 0.48],
        [0.0, 0.0, 0.0, 0.48],
    );
    push_ui_sdf_box(
        out,
        cx - radius,
        cy - radius,
        d,
        d,
        radius,
        1.1,
        [0.10, 0.14, 0.20, 0.96],
        [0.06, 0.09, 0.14, 0.96],
    );
    push_ui_sdf_box(
        out,
        cx - radius,
        cy - radius,
        d,
        d,
        radius,
        501.2,
        ring_col,
        ring_col,
    );

    let outer_r = radius * 0.72;
    let inner_r = radius * 0.30;
    let mut pts = [[0.0f32; 2]; 10];
    for k in 0..10 {
        let ang = -std::f32::consts::FRAC_PI_2 + (k as f32) * (std::f32::consts::PI / 5.0);
        let r = if k % 2 == 0 { outer_r } else { inner_r };
        pts[k] = [cx + ang.cos() * r, cy + ang.sin() * r];
    }
    for k in 0..10 {
        let a = pts[k];
        let b = pts[(k + 1) % 10];
        for (vx, vy) in [(cx, cy), (a[0], a[1]), (b[0], b[1])] {
            out.extend_from_slice(&[
                vx, vy, 0.0, 0.0,
                star_col[0], star_col[1], star_col[2], star_col[3],
                0.0, 0.0, 0.0, 0.0,
            ]);
        }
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

unsafe fn init_scene_target(
    gl: &glow::Context,
    fbo: glow::Framebuffer,
    tex: glow::Texture,
    rbo: glow::Renderbuffer,
    w: i32,
    h: i32,
) {
    let safe_w = w.max(64);
    let safe_h = h.max(64);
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
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
        gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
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
