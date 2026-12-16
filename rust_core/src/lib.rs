//! rust_core/src/lib.rs
//!
//! Propósito y lógica:
//! Punto de entrada principal del motor Rust (`estrategia_core`).
//! Gestiona el bucle de simulación en Tiempo Real (Pausa + velocidades x1..x5),
//! la carga asíncrona de los 4,198 estados desde el `.glb`, texturas WebP sin pérdida
//! (`icons/infantry_helmet.webp`, `icons/flags_atlas.webp`) y archivos `.txt`/`.lua`,
//! sincroniza marcadores de batallones/marchas y calidad gráfica al renderizador GLES 3.0,
//! y expone los endpoints JNI hacia Android.

pub mod game_state;
pub mod heavy_ai;
pub mod lua_bridge;
pub mod map_glb;
pub mod mod_loader;
pub mod parser_txt;
pub mod renderer_gles3;
pub mod save_system;
pub mod ui_layout;
pub mod ui_lua;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use glow::Context as GlowContext;

use crate::game_state::{CountryLabel, MarchDispatchOutcome, WorldState};
use crate::lua_bridge::{CameraTarget, GraphicsQuality, LuaHost, RenderSettings, SharedEngineState};
use crate::map_glb::{load_world_glb, LoadedWorldGlb};
use crate::mod_loader::AssetRegistry;
use crate::renderer_gles3::Gles3Renderer;
use crate::ui_layout::UiLayoutState;
use crate::ui_lua::UiLuaRenderer;

const LOADING_TIPS: &[&str] = &[
    "Toca cualquier estado en el mapa para consultar su economía, población y batallones.",
    "La Cordillera de los Andes y las selvas otorgan ventaja defensiva y ralentizan las marchas.",
    "Puedes seleccionar un estado con batallones y tocar el destino en el mapa para moverlos.",
    "Ajusta la calidad gráfica de Patata a Max y prueba el Filtro Cinemático HDR en Ajustes.",
    "Administra tus impuestos y construye fábricas para sostener ejércitos más grandes.",
];

struct ReadyBootPayload {
    assets: AssetRegistry,
    world: WorldState,
    ui: UiLayoutState,
    glb: LoadedWorldGlb,
    country_labels: Vec<CountryLabel>,
    helmet_webp: Option<Vec<u8>>,
    flags_webp: Option<Vec<u8>>,
    flags_uv_txt: Option<String>,
}

struct BootProgress {
    progress: f32,
    phase: String,
    result: Option<Result<ReadyBootPayload, String>>,
}

pub struct EngineApp {
    shared: Option<Arc<Mutex<SharedEngineState>>>,
    lua: Option<LuaHost>,
    ui_lua: UiLuaRenderer,
    loading_ui: UiLayoutState,
    boot_progress: Arc<Mutex<BootProgress>>,
    boot_started_at: Instant,
    gpu_finalized: bool,
    boot_error: Option<String>,
    renderer: Gles3Renderer,
    pending_tap: Option<(f32, f32)>,
    last_frame: Instant,
    day_accum_secs: f32,
    initial_design_downloads: bool,
    pending_design_sync: Option<(i32, String)>,
}

impl EngineApp {
    pub unsafe fn new(
        gl: GlowContext,
        assets: AssetRegistry,
        design_downloads_enabled: bool,
    ) -> Result<Self, String> {
        let font_bytes = assets.read_bytes("fonts/ui_bold.ttf")?;
        let ui_lua_src = assets.read_text("lua/ui_renderer.lua")?;
        let mut loading_ui = UiLayoutState::load_loading_only(&assets);
        loading_ui
            .bound_texts
            .insert("load_phase_text".into(), "Preparando el tablero mundial...".into());
        loading_ui
            .bound_texts
            .insert("load_progress_val".into(), "8%".into());
        loading_ui
            .bound_texts
            .insert("load_progress_bar".into(), "0.08".into());
        loading_ui
            .bound_texts
            .insert("load_tip_text".into(), LOADING_TIPS[0].into());

        let mut ui_lua = UiLuaRenderer::new(&ui_lua_src)?;
        let _ = ui_lua.sync_layout_if_needed(&loading_ui);

        let renderer = unsafe { Gles3Renderer::new_minimal(gl, &font_bytes)? };

        let boot_progress = Arc::new(Mutex::new(BootProgress {
            progress: 0.08,
            phase: "Preparando mapas y diplomacia...".to_string(),
            result: None,
        }));

        let worker_prog = Arc::clone(&boot_progress);
        std::thread::spawn(move || {
            let mut worker_assets = assets;
            let update = |p: f32, msg: &str| {
                if let Ok(mut bp) = worker_prog.lock() {
                    bp.progress = p;
                    bp.phase = msg.to_string();
                }
            };

            update(0.18, "Organizando naciones y alianzas...");
            worker_assets.scan_mods();
            let ui = match UiLayoutState::load_from_assets(&worker_assets) {
                Ok(u) => u,
                Err(e) => {
                    if let Ok(mut bp) = worker_prog.lock() {
                        bp.result = Some(Err(e));
                    }
                    return;
                }
            };

            update(0.42, "Desplegando 4,198 estados y 235 banderas...");
            let world = match WorldState::load_from_assets(&worker_assets) {
                Ok(w) => w,
                Err(e) => {
                    if let Ok(mut bp) = worker_prog.lock() {
                        bp.result = Some(Err(e));
                    }
                    return;
                }
            };
            let country_labels = world.compute_country_labels();
            let helmet_webp = worker_assets.read_bytes("icons/infantry_helmet.webp").ok();
            let flags_webp = worker_assets.read_bytes("icons/flags_atlas.webp").ok();
            let flags_uv_txt = worker_assets.read_text("data/flags_uv.txt").ok();

            update(0.70, "Cartografiando continentes y fronteras...");
            let glb_bytes = match worker_assets.read_bytes("models/world_map.glb") {
                Ok(b) => b,
                Err(e) => {
                    if let Ok(mut bp) = worker_prog.lock() {
                        bp.result = Some(Err(e));
                    }
                    return;
                }
            };
            let glb = match load_world_glb(&glb_bytes) {
                Ok(g) => g,
                Err(e) => {
                    if let Ok(mut bp) = worker_prog.lock() {
                        bp.result = Some(Err(e));
                    }
                    return;
                }
            };

            update(0.90, "Estableciendo cuarteles generales...");
            if let Ok(mut bp) = worker_prog.lock() {
                bp.progress = 0.92;
                bp.phase = "Ultimando órdenes de estado mayor...".to_string();
                bp.result = Some(Ok(ReadyBootPayload {
                    assets: worker_assets,
                    world,
                    ui,
                    glb,
                    country_labels,
                    helmet_webp,
                    flags_webp,
                    flags_uv_txt,
                }));
            }
        });

        Ok(Self {
            shared: None,
            lua: None,
            ui_lua,
            loading_ui,
            boot_progress,
            boot_started_at: Instant::now(),
            gpu_finalized: false,
            boot_error: None,
            renderer,
            pending_tap: None,
            last_frame: Instant::now(),
            day_accum_secs: 0.0,
            initial_design_downloads: design_downloads_enabled,
            pending_design_sync: None,
        })
    }

    pub unsafe fn resize(&mut self, w: i32, h: i32) {
        unsafe { self.renderer.resize(w, h) };
    }

    pub fn on_drag(&mut self, dx: f32, dy: f32) {
        let Some(shared) = &self.shared else {
            return;
        };
        let sens = shared
            .lock()
            .map(|g| g.settings.touch_sensitivity)
            .unwrap_or(1.0);
        let zoom_factor = (self.renderer.cam_dist - 10.0) / 14.0;
        let speed = 0.14 * sens * zoom_factor.clamp(0.25, 1.5);
        self.renderer.cam_lon_deg -= dx * speed;
        if self.renderer.cam_lon_deg > 180.0 {
            self.renderer.cam_lon_deg -= 360.0;
        } else if self.renderer.cam_lon_deg < -180.0 {
            self.renderer.cam_lon_deg += 360.0;
        }
        self.renderer.cam_lat_deg = (self.renderer.cam_lat_deg + dy * speed).clamp(-78.0, 78.0);
    }

    pub fn on_zoom(&mut self, scale_factor: f32) {
        if self.shared.is_none() {
            return;
        }
        if scale_factor > 0.01 {
            self.renderer.cam_dist = (self.renderer.cam_dist / scale_factor).clamp(12.2, 34.0);
        }
    }

    pub fn on_tap(&mut self, px: f32, py: f32) {
        let (Some(shared), Some(lua)) = (&self.shared, &self.lua) else {
            return;
        };
        let nx = px / (self.renderer.width as f32).max(1.0);
        let ny = py / (self.renderer.height as f32).max(1.0);

        let hit_handler = {
            let g = shared.lock().ok();
            g.and_then(|st| st.ui.hit_test(nx, ny))
        };

        if let Some(handler) = hit_handler {
            if !handler.is_empty() {
                lua.call_button_click(&handler);
            }
            return;
        }
        self.pending_tap = Some((px, py));
    }

    pub fn consume_design_action(&mut self) -> i32 {
        let Some(shared) = &self.shared else {
            return 0;
        };
        let Ok(mut g) = shared.lock() else {
            return 0;
        };
        let action = g.settings.pending_design_action;
        g.settings.pending_design_action = 0;
        action
    }

    pub fn on_designs_updated(&mut self, updated_count: i32, status_message: String) {
        let Some(shared) = &self.shared else {
            self.pending_design_sync = Some((updated_count, status_message));
            return;
        };

        if let Ok(mut g) = shared.lock() {
            g.settings.design_download_status = status_message;
            if updated_count > 0 {
                g.assets.scan_mods();
                if let Ok(mut new_ui) = UiLayoutState::load_from_assets(&g.assets) {
                    new_ui.active_screen = g.ui.active_screen.clone();
                    new_ui.active_popup = g.ui.active_popup.clone();
                    new_ui.bound_texts = g.ui.bound_texts.clone();
                    g.ui = new_ui;
                }
                g.ui_renderer_dirty = true;
            }
        }

        if let Some(lua) = &self.lua {
            if updated_count > 0 {
                let _ = lua.reload_scripts();
            }
            lua.sync_hud();
        }
    }

    fn secs_per_day_for_speed(speed: u8) -> f32 {
        match speed {
            1 => 1.0,
            2 => 0.5,
            3 => 0.25,
            4 => 0.12,
            _ => 0.05,
        }
    }

    fn step_realtime_clock(&mut self) {
        let (Some(shared), Some(lua)) = (&self.shared, &self.lua) else {
            return;
        };
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.25);
        self.last_frame = now;

        let (running, speed) = {
            let Ok(g) = shared.lock() else { return };
            let in_campaign = g.ui.active_screen == "campaign" && g.ui.active_popup.is_none();
            (in_campaign && !g.world.is_paused, g.world.speed)
        };

        if !running {
            return;
        }

        let secs_per_day = Self::secs_per_day_for_speed(speed);
        self.day_accum_secs += dt;
        let mut advanced_days = false;
        let mut triggered_month = false;

        let mut autosave_err: Option<String> = None;
        let mut capitulation_pending = false;

        while self.day_accum_secs >= secs_per_day {
            self.day_accum_secs -= secs_per_day;
            if let Ok(mut g) = shared.lock() {
                advanced_days = true;
                if g.world.step_day() {
                    triggered_month = true;
                    if g.world.autosave_enabled {
                        if let Err(e) = save_system::save_to_slot(&g.assets, &g.world, save_system::AUTOSAVE_SLOT) {
                            autosave_err = Some(e);
                        }
                    }
                }
                if g.world.pending_capitulation.is_some()
                    && g.ui.active_popup.as_deref() != Some("capitulation_modal")
                {
                    capitulation_pending = true;
                }
            }
        }

        if let Some(err) = autosave_err {
            log::warn!("Auto-guardado mensual omitido: {err}");
        }

        if triggered_month {
            lua.call_month_tick();
        }
        if capitulation_pending {
            lua.call_capitulation_pending();
        } else if !triggered_month && advanced_days {
            lua.sync_hud();
        }
    }

    fn poll_background_boot(&mut self) -> bool {
        if self.gpu_finalized && self.shared.is_some() {
            return true;
        }

        let elapsed = self.boot_started_at.elapsed().as_secs_f32();
        let tip_idx = ((elapsed / 2.6) as usize) % LOADING_TIPS.len();
        self.loading_ui
            .bound_texts
            .insert("load_tip_text".into(), LOADING_TIPS[tip_idx].to_string());

        if let Some(err) = &self.boot_error {
            self.loading_ui
                .bound_texts
                .insert("load_phase_text".into(), format!("Error de carga: {err}"));
            return false;
        }

        let (prog, phase, ready_res) = {
            let Ok(mut bp) = self.boot_progress.lock() else {
                return false;
            };
            (bp.progress, bp.phase.clone(), bp.result.take())
        };

        if let Some(res) = ready_res {
            match res {
                Ok(payload) => {
                    if let Err(e) = unsafe { self.renderer.attach_world_glb(&payload.glb) } {
                        self.boot_error = Some(e);
                        return false;
                    }
                    unsafe {
                        self.renderer.upload_webp_assets(
                            payload.helmet_webp.as_deref(),
                            payload.flags_webp.as_deref(),
                            payload.flags_uv_txt.as_deref(),
                        );
                        self.renderer.warmup_font();
                    }
                    self.renderer.set_country_labels(payload.country_labels);

                    let mut settings = RenderSettings::default();
                    settings.design_downloads_enabled = self.initial_design_downloads;
                    settings.design_download_status = if self.initial_design_downloads {
                        "Aceptado • Comprobando diseños...".to_string()
                    } else {
                        "Denegado • Descargas desactivadas".to_string()
                    };

                    let shared = Arc::new(Mutex::new(SharedEngineState {
                        assets: payload.assets,
                        world: payload.world,
                        ui: payload.ui,
                        camera: CameraTarget::default(),
                        settings,
                        ui_renderer_dirty: false,
                    }));
                    match LuaHost::new(Arc::clone(&shared)) {
                        Ok(lua) => {
                            lua.sync_hud();
                            self.shared = Some(shared);
                            self.lua = Some(lua);
                            self.gpu_finalized = true;
                            self.last_frame = Instant::now();
                            if let Some((cnt, msg)) = self.pending_design_sync.take() {
                                self.on_designs_updated(cnt, msg);
                            }
                        }
                        Err(e) => {
                            self.boot_error = Some(e);
                            return false;
                        }
                    }
                }
                Err(e) => {
                    log::error!("Error cargando datos en segundo plano: {e}");
                    self.boot_error = Some(e);
                    return false;
                }
            }
        }

        let display_prog = if self.gpu_finalized {
            (0.92 + ((elapsed - 0.55).max(0.0) / 0.35) * 0.08).clamp(0.92, 1.0)
        } else {
            prog.clamp(0.05, 0.92)
        };
        let pct = (display_prog * 100.0).round() as i32;
        self.loading_ui
            .bound_texts
            .insert("load_phase_text".into(), if self.gpu_finalized {
                "¡Listo! Entrando a Politic War...".to_string()
            } else {
                phase
            });
        self.loading_ui
            .bound_texts
            .insert("load_progress_val".into(), format!("{pct}%"));
        self.loading_ui
            .bound_texts
            .insert("load_progress_bar".into(), format!("{display_prog:.3}"));

        self.gpu_finalized && elapsed >= 0.85
    }

    pub unsafe fn render_frame(&mut self) {
        let vw = self.renderer.width as f32;
        let vh = self.renderer.height as f32;
        let scale = (vh / 540.0).clamp(0.75, 2.5);
        let time_s = self.boot_started_at.elapsed().as_secs_f32();

        if !self.poll_background_boot() {
            let show_globe = self.loading_ui.current_shows_globe();
            let ui_cmds = self.ui_lua.render_ui(&self.loading_ui, vw, vh, scale, time_s);
            unsafe {
                self.renderer.render_frame(
                    show_globe,
                    &ui_cmds,
                    None,
                    false,
                    GraphicsQuality::Medium,
                    false,
                    time_s,
                );
            }
            return;
        }

        if let Some((px, py)) = self.pending_tap.take() {
            if let Some(prov_id) = unsafe { self.renderer.pick_province_at(px, py) } {
                let mut dispatched_march = false;
                let mut open_border_popup = false;
                if let Some(shared) = &self.shared {
                    if let Ok(mut g) = shared.lock() {
                        if let Some(origin_id) = g.world.march_origin_prov_id {
                            if origin_id != prov_id && g.ui.active_screen == "campaign" {
                                match g.world.request_player_march(origin_id, prov_id, None) {
                                    MarchDispatchOutcome::Dispatched(_) => {
                                        dispatched_march = true;
                                    }
                                    MarchDispatchOutcome::NeedsBorderPermission(_) => {
                                        open_border_popup = true;
                                    }
                                    MarchDispatchOutcome::Error(err_msg) => {
                                        g.world.last_military_notice = err_msg;
                                        dispatched_march = true;
                                    }
                                }
                                g.world.march_origin_prov_id = None;
                                g.world.selected_prov_id = Some(prov_id);
                            } else {
                                g.world.march_origin_prov_id = None;
                                g.world.selected_prov_id = Some(prov_id);
                            }
                        } else {
                            g.world.selected_prov_id = Some(prov_id);
                        }
                    }
                }
                if let Some(lua) = &self.lua {
                    if open_border_popup {
                        lua.call_border_permission_needed();
                    } else if dispatched_march {
                        lua.sync_hud();
                    } else {
                        lua.call_province_selected(prov_id);
                    }
                }
            }
        }

        self.step_realtime_clock();

        let (
            ui_snapshot,
            selected_id,
            show_borders,
            quality,
            cinematic_filter,
            palette_and_labels,
            markers,
            reload_ui_lua_src,
        ) = {
            let Some(shared) = &self.shared else {
                return;
            };
            let mut g = match shared.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if g.camera.dirty {
                self.renderer.cam_lon_deg = g.camera.lon_deg;
                self.renderer.cam_lat_deg = g.camera.lat_deg;
                self.renderer.cam_dist = g.camera.distance;
                g.camera.dirty = false;
            }
            let palette_and_labels = if g.world.palette_dirty {
                g.world.palette_dirty = false;
                Some((
                    g.world.build_gpu_palette_rgba(),
                    g.world.compute_country_labels(),
                ))
            } else {
                None
            };
            let reload_ui_lua_src = if g.ui_renderer_dirty {
                g.ui_renderer_dirty = false;
                g.assets.read_text("lua/ui_renderer.lua").ok()
            } else {
                None
            };
            let day_frac = if !g.world.is_paused && g.ui.active_screen == "campaign" {
                (self.day_accum_secs / Self::secs_per_day_for_speed(g.world.speed)).clamp(0.0, 0.99)
            } else {
                0.0
            };
            let markers = if g.ui.current_shows_globe() {
                let (gar, mar) = g.world.collect_map_markers(day_frac);
                let bat = g.world.collect_battle_markers();
                let caps = g.world.collect_capital_markers();
                Some((gar, mar, bat, caps))
            } else {
                None
            };
            (
                g.ui.clone(),
                g.world.selected_prov_id,
                g.settings.show_borders,
                g.settings.graphics_quality,
                g.settings.cinematic_filter,
                palette_and_labels,
                markers,
                reload_ui_lua_src,
            )
        };

        if let Some(ui_src) = reload_ui_lua_src {
            if let Err(e) = self.ui_lua.reload_script(&ui_src) {
                log::error!("Error recargando lua/ui_renderer.lua: {e}");
            } else {
                self.ui_lua.force_resync();
            }
            if let Some(lua) = &self.lua {
                if let Err(e) = lua.reload_scripts() {
                    log::error!("Error recargando scripts Lua: {e}");
                }
            }
        }

        if let Some((rgba, labels)) = palette_and_labels {
            unsafe { self.renderer.upload_palette(&rgba) };
            self.renderer.set_country_labels(labels);
        }
        if let Some((garrisons, marches, battles, capitals)) = markers {
            self.renderer.set_map_battalions(garrisons, marches, battles, capitals);
        }

        let show_globe = ui_snapshot.current_shows_globe();
        let ui_cmds = self.ui_lua.render_ui(&ui_snapshot, vw, vh, scale, time_s);
        unsafe {
            self.renderer.render_frame(
                show_globe,
                &ui_cmds,
                selected_id,
                show_borders,
                quality,
                cinematic_filter,
                time_s,
            );
        }
    }
}

#[cfg(target_os = "android")]
mod android_jni {
    use super::*;
    use std::ffi::{c_void, CString};
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use std::ptr::NonNull;
    use std::sync::OnceLock;

    use jni::objects::{JClass, JObject, JString};
    use jni::sys::{jboolean, jfloat, jint, jlong};
    use jni::JNIEnv;

    static LOG_INIT: OnceLock<()> = OnceLock::new();

    struct AndroidGlLibs {
        gles3: *mut c_void,
        gles2: *mut c_void,
        egl_get_proc: Option<unsafe extern "C" fn(*const std::ffi::c_char) -> *const c_void>,
    }

    unsafe impl Send for AndroidGlLibs {}
    unsafe impl Sync for AndroidGlLibs {}

    static GL_LIBS: OnceLock<AndroidGlLibs> = OnceLock::new();

    fn ensure_android_logging() {
        LOG_INIT.get_or_init(|| {
            android_logger::init_once(
                android_logger::Config::default()
                    .with_max_level(log::LevelFilter::Info)
                    .with_tag("TerritorioAustral"),
            );
            std::panic::set_hook(Box::new(|info| {
                log::error!("PANIC en rust_core: {info}");
            }));
        });
    }

    fn get_gl_libs() -> &'static AndroidGlLibs {
        GL_LIBS.get_or_init(|| unsafe {
            let gles3 = libc::dlopen(c"libGLESv3.so".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            let gles2 = libc::dlopen(c"libGLESv2.so".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            let egl = libc::dlopen(c"libEGL.so".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            let egl_get_proc = if !egl.is_null() {
                let sym = libc::dlsym(egl, c"eglGetProcAddress".as_ptr());
                if !sym.is_null() {
                    Some(std::mem::transmute::<
                        *mut c_void,
                        unsafe extern "C" fn(*const std::ffi::c_char) -> *const c_void,
                    >(sym))
                } else {
                    None
                }
            } else {
                None
            };
            AndroidGlLibs {
                gles3,
                gles2,
                egl_get_proc,
            }
        })
    }

    fn resolve_gl_proc(name: &str) -> *const c_void {
        let Ok(cname) = CString::new(name) else {
            return std::ptr::null();
        };
        let libs = get_gl_libs();
        unsafe {
            if !libs.gles3.is_null() {
                let p = libc::dlsym(libs.gles3, cname.as_ptr());
                if !p.is_null() {
                    return p;
                }
            }
            if !libs.gles2.is_null() {
                let p = libc::dlsym(libs.gles2, cname.as_ptr());
                if !p.is_null() {
                    return p;
                }
            }
            let p_default = libc::dlsym(libc::RTLD_DEFAULT, cname.as_ptr());
            if !p_default.is_null() {
                return p_default;
            }
            if let Some(egl_fn) = libs.egl_get_proc {
                return egl_fn(cname.as_ptr());
            }
        }
        std::ptr::null()
    }

    const PRELOAD_ASSETS: &[&str] = &[
        "models/world_map.glb",
        "fonts/ui_bold.ttf",
        "icons/infantry_helmet.webp",
        "icons/flags_atlas.webp",
        "data/flags_uv.txt",
        "data/provinces.txt",
        "data/adjacency.txt",
        "data/world_countries.txt",
        "common/nations.txt",
        "common/units.txt",
        "common/buildings.txt",
        "common/name_pools.txt",
        "gui/theme.txt",
        "gui/manifest.txt",
        "gui/screen_loading.txt",
        "gui/screen_main_menu.txt",
        "gui/screen_nation_select.txt",
        "gui/screen_campaign.txt",
        "gui/screen_diplomacy.txt",
        "gui/screen_military.txt",
        "gui/screen_economy.txt",
        "gui/screen_parliament.txt",
        "gui/screen_research.txt",
        "gui/screen_mods.txt",
        "gui/screen_settings.txt",
        "gui/screen_saves.txt",
        "gui/popup_province.txt",
        "gui/popup_event.txt",
        "gui/popup_pause.txt",
        "gui/popup_border_warning.txt",
        "gui/popup_capitulation.txt",
        "lua/ui_controller.lua",
        "lua/ui_renderer.lua",
        "lua/ai_minor.lua",
        "lua/events.lua",
        "lua/world_gen.lua",
        "lua/parliament.lua",
        "lua/research.lua",
    ];

    fn read_ndk_asset(mgr: *mut ndk_sys::AAssetManager, path: &str) -> Option<Vec<u8>> {
        if mgr.is_null() {
            return None;
        }
        let cpath = CString::new(path).ok()?;
        unsafe {
            let asset = ndk_sys::AAssetManager_open(
                mgr,
                cpath.as_ptr(),
                ndk_sys::AASSET_MODE_BUFFER as i32,
            );
            let ptr = NonNull::new(asset)?;
            let raw_len = ndk_sys::AAsset_getLength64(ptr.as_ptr());
            if raw_len < 0 {
                ndk_sys::AAsset_close(ptr.as_ptr());
                return None;
            }
            let len = raw_len as usize;
            let mut buf = vec![0u8; len];
            let mut offset = 0usize;
            while offset < len {
                let chunk = ndk_sys::AAsset_read(
                    ptr.as_ptr(),
                    buf[offset..].as_mut_ptr().cast(),
                    len - offset,
                );
                if chunk <= 0 {
                    break;
                }
                offset += chunk as usize;
            }
            ndk_sys::AAsset_close(ptr.as_ptr());
            buf.truncate(offset);
            Some(buf)
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeInit(
        mut env: JNIEnv,
        _class: JClass,
        asset_manager: JObject,
        mods_dir: JString,
        design_downloads_enabled: jboolean,
    ) -> jlong {
        ensure_android_logging();

        let downloads_enabled = design_downloads_enabled != 0;
        let res = catch_unwind(AssertUnwindSafe(|| {
            let mgr_ptr = unsafe {
                ndk_sys::AAssetManager_fromJava(env.get_native_interface(), asset_manager.as_raw())
            };
            let mut registry = AssetRegistry::new();
            for path in PRELOAD_ASSETS {
                if let Some(bytes) = read_ndk_asset(mgr_ptr, path) {
                    registry.insert_base_asset(path, bytes);
                } else {
                    log::warn!("Asset faltante en APK: {path}");
                }
            }

            if let Ok(mods_jstr) = env.get_string(&mods_dir) {
                let path_str: String = mods_jstr.into();
                if !path_str.is_empty() {
                    registry.set_mods_dir(&path_str);
                }
            }

            let gl = unsafe { GlowContext::from_loader_function(resolve_gl_proc) };

            match unsafe { EngineApp::new(gl, registry, downloads_enabled) } {
                Ok(app) => Box::into_raw(Box::new(app)) as usize as jlong,
                Err(err) => {
                    log::error!("Error inicializando EngineApp: {err}");
                    0
                }
            }
        }));

        match res {
            Ok(handle) => handle,
            Err(_) => {
                log::error!("Panic capturado en nativeInit");
                0
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeResize(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
        width: jint,
        height: jint,
    ) {
        if handle == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            unsafe { app.resize(width, height) };
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeRender(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) {
        if handle == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            unsafe { app.render_frame() };
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeOnTap(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
        x: jfloat,
        y: jfloat,
    ) {
        if handle == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            app.on_tap(x, y);
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeOnDrag(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
        dx: jfloat,
        dy: jfloat,
    ) {
        if handle == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            app.on_drag(dx, dy);
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeOnZoom(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
        scale: jfloat,
    ) {
        if handle == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            app.on_zoom(scale);
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeConsumeDesignAction(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jint {
        if handle == 0 {
            return 0;
        }
        let res = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            app.consume_design_action()
        }));
        res.unwrap_or(0)
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeOnDesignsUpdated(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        updated_count: jint,
        status_message: JString,
    ) {
        if handle == 0 {
            return;
        }
        let msg = env
            .get_string(&status_message)
            .map(String::from)
            .unwrap_or_else(|_| "Actualización procesada".to_string());
        let _ = catch_unwind(AssertUnwindSafe(|| {
            let app = unsafe { &mut *(handle as usize as *mut EngineApp) };
            app.on_designs_updated(updated_count, msg);
        }));
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_com_territorioaustral_game_NativeBridge_nativeDestroy(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) {
        if handle == 0 {
            return;
        }
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            drop(Box::from_raw(handle as usize as *mut EngineApp));
        }));
    }
}
