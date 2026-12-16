//! rust_core/src/lib.rs
//!
//! Propósito y lógica:
//! Punto de entrada principal del motor Rust (`estrategia_core`).
//! Gestiona el bucle de simulación en Tiempo Real (Pausa + velocidades x1..x5),
//! la carga de los 4,198 estados desde el `.glb` y los archivos `.txt`/`.lua`,
//! y expone los endpoints JNI hacia Android.

pub mod game_state;
pub mod heavy_ai;
pub mod lua_bridge;
pub mod map_glb;
pub mod mod_loader;
pub mod parser_txt;
pub mod renderer_gles3;
pub mod ui_layout;

use std::sync::{Arc, Mutex};
use std::time::Instant;

use glow::Context as GlowContext;

use crate::game_state::WorldState;
use crate::lua_bridge::{CameraTarget, LuaHost, RenderSettings, SharedEngineState};
use crate::map_glb::load_world_glb;
use crate::mod_loader::AssetRegistry;
use crate::renderer_gles3::Gles3Renderer;
use crate::ui_layout::UiLayoutState;

pub struct EngineApp {
    shared: Arc<Mutex<SharedEngineState>>,
    lua: LuaHost,
    renderer: Gles3Renderer,
    pending_tap: Option<(f32, f32)>,
    last_frame: Instant,
    day_accum_secs: f32,
}

impl EngineApp {
    pub unsafe fn new(gl: GlowContext, mut assets: AssetRegistry) -> Result<Self, String> {
        let glb_bytes = assets.read_bytes("models/world_map.glb")?;
        let font_bytes = assets.read_bytes("fonts/ui_bold.ttf")?;
        let glb = load_world_glb(&glb_bytes)?;
        let world = WorldState::load_from_assets(&assets)?;
        let ui = UiLayoutState::load_from_assets(&assets)?;

        assets.scan_mods();
        let shared = Arc::new(Mutex::new(SharedEngineState {
            assets,
            world,
            ui,
            camera: CameraTarget::default(),
            settings: RenderSettings::default(),
        }));
        let lua = LuaHost::new(Arc::clone(&shared))?;
        lua.sync_hud();

        let renderer = unsafe { Gles3Renderer::new(gl, &glb, &font_bytes)? };

        Ok(Self {
            shared,
            lua,
            renderer,
            pending_tap: None,
            last_frame: Instant::now(),
            day_accum_secs: 0.0,
        })
    }

    pub unsafe fn resize(&mut self, w: i32, h: i32) {
        unsafe { self.renderer.resize(w, h) };
    }

    pub fn on_drag(&mut self, dx: f32, dy: f32) {
        let sens = self
            .shared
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
        if scale_factor > 0.01 {
            self.renderer.cam_dist = (self.renderer.cam_dist / scale_factor).clamp(12.2, 34.0);
        }
    }

    pub fn on_tap(&mut self, px: f32, py: f32) {
        let nx = px / (self.renderer.width as f32).max(1.0);
        let ny = py / (self.renderer.height as f32).max(1.0);

        let hit_handler = {
            let g = self.shared.lock().ok();
            g.and_then(|st| st.ui.hit_test(nx, ny))
        };

        if let Some(handler) = hit_handler {
            if !handler.is_empty() {
                self.lua.call_button_click(&handler);
            }
            return;
        }
        self.pending_tap = Some((px, py));
    }

    fn step_realtime_clock(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().min(0.25);
        self.last_frame = now;

        let (running, speed) = {
            let Ok(g) = self.shared.lock() else { return };
            let in_campaign = g.ui.active_screen == "campaign" && g.ui.active_popup.is_none();
            (in_campaign && !g.world.is_paused, g.world.speed)
        };

        if !running {
            return;
        }

        let secs_per_day = match speed {
            1 => 1.0,
            2 => 0.5,
            3 => 0.25,
            4 => 0.12,
            _ => 0.05,
        };

        self.day_accum_secs += dt;
        let mut advanced_days = false;
        let mut triggered_month = false;

        while self.day_accum_secs >= secs_per_day {
            self.day_accum_secs -= secs_per_day;
            if let Ok(mut g) = self.shared.lock() {
                advanced_days = true;
                if g.world.step_day() {
                    triggered_month = true;
                }
            }
        }

        if triggered_month {
            self.lua.call_month_tick();
        } else if advanced_days {
            self.lua.sync_hud();
        }
    }

    pub unsafe fn render_frame(&mut self) {
        if let Some((px, py)) = self.pending_tap.take() {
            if let Some(prov_id) = unsafe { self.renderer.pick_province_at(px, py) } {
                if let Ok(mut g) = self.shared.lock() {
                    g.world.selected_prov_id = Some(prov_id);
                }
                self.lua.call_province_selected(prov_id);
            }
        }

        self.step_realtime_clock();

        let (ui_snapshot, selected_id, show_borders, palette_rgba) = {
            let mut g = match self.shared.lock() {
                Ok(g) => g,
                Err(_) => return,
            };
            if g.camera.dirty {
                self.renderer.cam_lon_deg = g.camera.lon_deg;
                self.renderer.cam_lat_deg = g.camera.lat_deg;
                self.renderer.cam_dist = g.camera.distance;
                g.camera.dirty = false;
            }
            let palette = if g.world.palette_dirty {
                g.world.palette_dirty = false;
                Some(g.world.build_gpu_palette_rgba())
            } else {
                None
            };
            (
                g.ui.clone(),
                g.world.selected_prov_id,
                g.settings.show_borders,
                palette,
            )
        };

        if let Some(rgba) = palette_rgba {
            unsafe { self.renderer.upload_palette(&rgba) };
        }
        unsafe {
            self.renderer
                .render_frame(&ui_snapshot, selected_id, show_borders);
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
    use jni::sys::{jfloat, jint, jlong};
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
        "data/provinces.txt",
        "data/adjacency.txt",
        "data/world_countries.txt",
        "common/nations.txt",
        "common/units.txt",
        "common/buildings.txt",
        "common/name_pools.txt",
        "gui/theme.txt",
        "gui/manifest.txt",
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
        "gui/popup_province.txt",
        "gui/popup_event.txt",
        "gui/popup_pause.txt",
        "lua/ui_controller.lua",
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
    ) -> jlong {
        ensure_android_logging();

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

            match unsafe { EngineApp::new(gl, registry) } {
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
