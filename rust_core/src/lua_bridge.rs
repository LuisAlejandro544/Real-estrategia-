//! rust_core/src/lua_bridge.rs
//!
//! Propósito y lógica:
//! Puente bidireccional entre Rust y Lua 5.5 (`mlua` 0.12) cargando todos los scripts moddeables:
//! `lua/ai_minor.lua`, `lua/events.lua`, `lua/world_gen.lua`, `lua/parliament.lua`,
//! `lua/research.lua` y `lua/ui_controller.lua`.
//! Expone además los ajustes de calidad gráfica (`Patata`, `Ultra Bajos`, `Bajos`, `Medios`,
//! `Altos`, `Max`), el filtro cinemático HDR/Bloom y el sistema de batallones y marchas en tiempo real.

use std::sync::{Arc, Mutex};

use mlua::{Function, Lua, Table};

use crate::game_state::WorldState;
use crate::heavy_ai;
use crate::mod_loader::AssetRegistry;
use crate::ui_layout::UiLayoutState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i32)]
pub enum GraphicsQuality {
    Potato = 0,
    UltraLow = 1,
    Low = 2,
    Medium = 3,
    High = 4,
    Max = 5,
}

impl GraphicsQuality {
    pub fn from_id(id: &str) -> Self {
        match id {
            "potato" | "patata" => Self::Potato,
            "ultra_low" | "ultra_bajos" => Self::UltraLow,
            "low" | "bajos" => Self::Low,
            "medium" | "medios" => Self::Medium,
            "high" | "altos" => Self::High,
            "max" => Self::Max,
            _ => Self::High,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Potato => "potato",
            Self::UltraLow => "ultra_low",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Max => "max",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Potato => "Patata",
            Self::UltraLow => "Ultra Bajos",
            Self::Low => "Bajos",
            Self::Medium => "Medios",
            Self::High => "Altos",
            Self::Max => "Max",
        }
    }

    pub fn resolution_scale(self) -> f32 {
        match self {
            Self::Potato => 0.55,
            Self::UltraLow => 0.72,
            Self::Low => 0.85,
            Self::Medium | Self::High | Self::Max => 1.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CameraTarget {
    pub lon_deg: f32,
    pub lat_deg: f32,
    pub distance: f32,
    pub dirty: bool,
}

impl Default for CameraTarget {
    fn default() -> Self {
        Self {
            lon_deg: -62.0,
            lat_deg: -16.0,
            distance: 20.5,
            dirty: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RenderSettings {
    pub show_borders: bool,
    pub touch_sensitivity: f32,
    pub graphics_quality: GraphicsQuality,
    pub cinematic_filter: bool,
    pub design_downloads_enabled: bool,
    pub design_download_status: String,
    /// 0 = sin cambio, 1 = aceptar/sincronizar diseños, 2 = denegar descargas
    pub pending_design_action: i32,
}

impl Default for RenderSettings {
    fn default() -> Self {
        let default_enabled = cfg!(debug_assertions);
        Self {
            show_borders: true,
            touch_sensitivity: 1.0,
            graphics_quality: GraphicsQuality::High,
            cinematic_filter: false,
            design_downloads_enabled: default_enabled,
            design_download_status: if default_enabled {
                "Aceptado (activo en Debug)".to_string()
            } else {
                "Denegado (toca el botón para aceptar)".to_string()
            },
            pending_design_action: 0,
        }
    }
}

pub struct SharedEngineState {
    pub assets: AssetRegistry,
    pub world: WorldState,
    pub ui: UiLayoutState,
    pub camera: CameraTarget,
    pub settings: RenderSettings,
    pub ui_renderer_dirty: bool,
}

pub struct LuaHost {
    lua: Lua,
    pub state: Arc<Mutex<SharedEngineState>>,
}

impl LuaHost {
    pub fn new(state: Arc<Mutex<SharedEngineState>>) -> Result<Self, String> {
        let lua = Lua::new();
        register_engine_api(&lua, Arc::clone(&state))
            .map_err(|e| format!("Error registrando API Lua 5.5: {e}"))?;
        let host = Self { lua, state };
        host.reload_scripts()?;
        Ok(host)
    }

    pub fn reload_scripts(&self) -> Result<(), String> {
        let script_paths = [
            "lua/ai_minor.lua",
            "lua/events.lua",
            "lua/world_gen.lua",
            "lua/parliament.lua",
            "lua/research.lua",
            "lua/ui_controller.lua",
        ];
        let sources: Vec<(&str, String)> = {
            let guard = self.state.lock().map_err(|_| "Lock envenenado".to_string())?;
            let mut list = Vec::with_capacity(script_paths.len());
            for path in script_paths {
                list.push((path, guard.assets.read_text(path)?));
            }
            list
        };
        for (name, src) in sources {
            self.lua
                .load(&src)
                .set_name(name)
                .exec()
                .map_err(|e| format!("Error en {name}: {e}"))?;
        }
        Ok(())
    }

    pub fn call_button_click(&self, handler: &str) {
        if handler.is_empty() {
            return;
        }
        if let Ok(func) = self.lua.globals().get::<Function>("on_button_click") {
            if let Err(err) = func.call::<()>(handler) {
                log::error!("Error Lua en on_button_click({handler}): {err}");
            }
        }
    }

    pub fn call_province_selected(&self, prov_id: u32) {
        if let Ok(func) = self.lua.globals().get::<Function>("on_province_selected") {
            if let Err(err) = func.call::<()>(prov_id) {
                log::error!("Error Lua en on_province_selected({prov_id}): {err}");
            }
        }
    }

    pub fn call_month_tick(&self) {
        if let Ok(func) = self.lua.globals().get::<Function>("on_month_tick") {
            if let Err(err) = func.call::<()>(()) {
                log::error!("Error Lua en on_month_tick: {err}");
            }
        }
    }

    pub fn sync_hud(&self) {
        if let Ok(func) = self.lua.globals().get::<Function>("on_hud_sync") {
            let _ = func.call::<()>(());
        }
    }
}

fn register_engine_api(lua: &Lua, state: Arc<Mutex<SharedEngineState>>) -> mlua::Result<()> {
    let engine = lua.create_table()?;

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_screen",
            lua.create_function(move |_, screen_id: String| {
                if let Ok(mut g) = st.lock() {
                    if g.ui.screens.contains_key(&screen_id) {
                        g.ui.active_screen = screen_id;
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_popup",
            lua.create_function(move |_, popup_id: String| {
                if let Ok(mut g) = st.lock() {
                    if popup_id.is_empty() {
                        g.ui.active_popup = None;
                    } else if g.ui.popups.contains_key(&popup_id) {
                        g.ui.active_popup = Some(popup_id);
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_ui_text",
            lua.create_function(move |_, (key, value): (String, String)| {
                if let Ok(mut g) = st.lock() {
                    g.ui.bound_texts.insert(key, value);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_player_summary",
            lua.create_function(move |lua, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let iso = g.world.player_iso.clone();
                let Some(n) = g.world.nations.get(&iso) else {
                    return Ok(mlua::Value::Nil);
                };
                let (gross, upkeep, net) = g.world.compute_nation_economy(&iso);
                let bats = g.world.nation_battalions(&iso);
                let pop = g.world.nation_population(&iso);
                let gdp = g.world.nation_gdp_md(&iso);

                let tbl: Table = lua.create_table()?;
                tbl.set("iso", n.iso.clone())?;
                tbl.set("name", n.name.clone())?;
                tbl.set("short_name", n.short_name.clone())?;
                tbl.set("region", n.region.clone())?;
                tbl.set("treasury", n.treasury)?;
                tbl.set("manpower", n.manpower)?;
                tbl.set("stability", n.stability)?;
                tbl.set("tax_level", n.tax_level)?;
                tbl.set("population", pop)?;
                tbl.set("gdp_md", gdp)?;
                tbl.set("president_name", n.president_name.clone())?;
                tbl.set("party_name", n.party_name.clone())?;
                tbl.set("trait_id", n.trait_id.clone())?;
                tbl.set("trait_label", n.trait_label.clone())?;
                tbl.set("seats_gov", n.parliament.gov)?;
                tbl.set("seats_lib", n.parliament.lib)?;
                tbl.set("seats_soc", n.parliament.soc)?;
                tbl.set("seats_nat", n.parliament.nat)?;
                tbl.set("sim_day", g.world.sim_day)?;
                tbl.set("month_index", g.world.month_index)?;
                tbl.set("is_paused", g.world.is_paused)?;
                tbl.set("speed", g.world.speed)?;
                tbl.set("date_label", g.world.date_label())?;
                tbl.set("gross_income", gross)?;
                tbl.set("army_upkeep", upkeep)?;
                tbl.set("net_income", net)?;
                let capital_name = n
                    .capital_prov_id
                    .and_then(|cid| g.world.province_by_id(cid))
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| "Capital".to_string());
                tbl.set("capital_name", capital_name)?;
                tbl.set("total_battalions", bats)?;
                tbl.set("total_divisions", bats)?;
                tbl.set("effective_troops", bats * 800)?;
                tbl.set("total_power", bats * 15)?;
                tbl.set("active_marches", g.world.march_orders.len())?;
                let origin_id = g.world.march_origin_prov_id.unwrap_or(0);
                let origin_name = g
                    .world
                    .march_origin_prov_id
                    .and_then(|pid| g.world.province_by_id(pid))
                    .map(|p| p.name.clone())
                    .unwrap_or_default();
                tbl.set("march_origin_prov_id", origin_id)?;
                tbl.set("march_origin_name", origin_name)?;
                tbl.set("military_notice", g.world.last_military_notice.clone())?;
                Ok(mlua::Value::Table(tbl))
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_nation_info",
            lua.create_function(move |lua, iso: String| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let Some(n) = g.world.nations.get(&iso) else {
                    return Ok(mlua::Value::Nil);
                };
                let tbl = lua.create_table()?;
                tbl.set("iso", n.iso.clone())?;
                tbl.set("name", n.name.clone())?;
                tbl.set("short_name", n.short_name.clone())?;
                tbl.set("region", n.region.clone())?;
                tbl.set("treasury", n.treasury)?;
                tbl.set("manpower", n.manpower)?;
                tbl.set("stability", n.stability)?;
                tbl.set("personality", n.personality.clone())?;
                tbl.set("president_name", n.president_name.clone())?;
                tbl.set("population", g.world.nation_population(&iso))?;
                tbl.set("gdp_md", g.world.nation_gdp_md(&iso))?;
                tbl.set("province_count", g.world.nation_province_count(&iso))?;
                tbl.set("battalions", g.world.nation_battalions(&iso))?;
                Ok(mlua::Value::Table(tbl))
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_selected_province",
            lua.create_function(move |lua, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let Some(pid) = g.world.selected_prov_id else {
                    return Ok(mlua::Value::Nil);
                };
                let Some(p) = g.world.province_by_id(pid) else {
                    return Ok(mlua::Value::Nil);
                };
                let owner_name = g
                    .world
                    .nations
                    .get(&p.owner_iso)
                    .map(|n| n.short_name.clone())
                    .unwrap_or_else(|| p.owner_iso.clone());
                let tbl = lua.create_table()?;
                tbl.set("id", p.id)?;
                tbl.set("name", p.name.clone())?;
                tbl.set("owner_iso", p.owner_iso.clone())?;
                tbl.set("owner_name", owner_name)?;
                tbl.set("terrain", p.terrain.clone())?;
                tbl.set("population", p.population)?;
                tbl.set("gdp_md", p.gdp_md)?;
                tbl.set("base_tax", p.base_tax)?;
                tbl.set("manpower", p.manpower)?;
                tbl.set("battalions", p.battalions)?;
                tbl.set("divisions", p.battalions)?;
                tbl.set("buildings", p.buildings)?;
                Ok(mlua::Value::Table(tbl))
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_relation",
            lua.create_function(move |lua, target_iso: String| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let player = &g.world.player_iso;
                let rel = g
                    .world
                    .nations
                    .get(player)
                    .and_then(|n| n.relations.get(&target_iso))
                    .cloned()
                    .unwrap_or_default();
                let tbl = lua.create_table()?;
                tbl.set("score", rel.score)?;
                tbl.set("at_war", rel.at_war)?;
                tbl.set("allied", rel.allied)?;
                tbl.set("trade", rel.trade)?;
                Ok(tbl)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_active_allies_summary",
            lua.create_function(move |_, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                Ok(g.world.active_allies_summary())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_settings_summary",
            lua.create_function(move |lua, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let tbl = lua.create_table()?;
                tbl.set("borders", g.settings.show_borders)?;
                tbl.set("sensitivity", g.settings.touch_sensitivity)?;
                tbl.set("graphics_quality", g.settings.graphics_quality.id())?;
                tbl.set("graphics_label", g.settings.graphics_quality.label())?;
                tbl.set("cinematic_filter", g.settings.cinematic_filter)?;
                tbl.set("design_downloads_enabled", g.settings.design_downloads_enabled)?;
                tbl.set("design_download_status", g.settings.design_download_status.clone())?;
                tbl.set("mods_dir", g.assets.mods_dir_display())?;
                tbl.set("active_mods", g.assets.active_mod_files)?;
                let mod_files_tbl = lua.create_table()?;
                for (idx, path) in g.assets.active_mod_paths.iter().enumerate() {
                    mod_files_tbl.set(idx + 1, path.as_str())?;
                }
                tbl.set("mod_files", mod_files_tbl)?;
                tbl.set("province_count", g.world.provinces.len())?;
                Ok(tbl)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "start_campaign",
            lua.create_function(move |_, (iso, random_mode): (String, bool)| {
                if let Ok(mut g) = st.lock() {
                    g.world.start_campaign(&iso, random_mode);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "toggle_paused",
            lua.create_function(move |_, ()| {
                if let Ok(mut g) = st.lock() {
                    g.world.is_paused = !g.world.is_paused;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_paused",
            lua.create_function(move |_, paused: bool| {
                if let Ok(mut g) = st.lock() {
                    g.world.is_paused = paused;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_speed",
            lua.create_function(move |_, speed: u8| {
                if let Ok(mut g) = st.lock() {
                    g.world.speed = speed.clamp(1, 5);
                    g.world.is_paused = false;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "list_all_nation_isos",
            lua.create_function(move |lua, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let tbl = lua.create_table()?;
                for (idx, n) in g.world.nations.values().enumerate() {
                    let row = lua.create_table()?;
                    row.set("iso", n.iso.clone())?;
                    row.set("region", n.region.clone())?;
                    tbl.set(idx + 1, row)?;
                }
                Ok(tbl)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "apply_random_nation_leader",
            lua.create_function(
                move |_,
                      (
                    iso,
                    president,
                    party,
                    trait_id,
                    trait_label,
                    s1,
                    s2,
                    s3,
                    s4,
                    treasury_delta,
                    stab_delta,
                ): (
                    String,
                    String,
                    String,
                    String,
                    String,
                    i32,
                    i32,
                    i32,
                    i32,
                    i32,
                    i32,
                )| {
                    if let Ok(mut g) = st.lock() {
                        if let Some(n) = g.world.nations.get_mut(&iso) {
                            n.president_name = president;
                            n.party_name = party;
                            n.trait_id = trait_id;
                            n.trait_label = trait_label;
                            n.parliament.gov = s1;
                            n.parliament.lib = s2;
                            n.parliament.soc = s3;
                            n.parliament.nat = s4;
                            n.treasury = (n.treasury + treasury_delta).max(150);
                            n.stability = (n.stability + stab_delta).clamp(25, 95);
                        }
                    }
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_pair_alliance",
            lua.create_function(move |_, (a, b, allied): (String, String, bool)| {
                if let Ok(mut g) = st.lock() {
                    g.world.set_pair_alliance(&a, &b, allied);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "call_allies_to_war",
            lua.create_function(move |_, enemy_iso: String| {
                let joined = if let Ok(mut g) = st.lock() {
                    g.world.call_allies_to_war(&enemy_iso)
                } else {
                    0
                };
                Ok(joined)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "get_units_list",
            lua.create_function(move |lua, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let tbl = lua.create_table()?;
                for (id, u) in &g.world.units {
                    let row = lua.create_table()?;
                    row.set("id", u.id.as_str())?;
                    row.set("name", u.name.as_str())?;
                    row.set("cost_gold", u.cost_gold)?;
                    row.set("cost_manpower", u.cost_manpower)?;
                    row.set("attack", u.attack)?;
                    row.set("defense", u.defense)?;
                    row.set("speed", u.speed)?;
                    row.set("andes_bonus", u.andes_bonus)?;
                    tbl.set(id.as_str(), row)?;
                }
                Ok(tbl)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "recruit_unit",
            lua.create_function(move |_, unit_id: String| {
                let mut ok = false;
                if let Ok(mut g) = st.lock() {
                    let iso = g.world.player_iso.clone();
                    let target_prov = g
                        .world
                        .selected_prov_id
                        .filter(|&pid| g.world.province_by_id(pid).map(|p| p.owner_iso == iso).unwrap_or(false))
                        .or_else(|| g.world.nations.get(&iso).and_then(|n| n.capital_prov_id));
                    if let Some(pid) = target_prov {
                        ok = g.world.recruit_in_province(&iso, pid, &unit_id);
                    }
                }
                Ok(ok)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "build_structure",
            lua.create_function(move |_, bld_id: String| {
                if let Ok(mut g) = st.lock() {
                    let iso = g.world.player_iso.clone();
                    let target_prov = g
                        .world
                        .selected_prov_id
                        .filter(|&pid| g.world.province_by_id(pid).map(|p| p.owner_iso == iso).unwrap_or(false))
                        .or_else(|| g.world.nations.get(&iso).and_then(|n| n.capital_prov_id));
                    if let Some(pid) = target_prov {
                        g.world.build_in_province(&iso, pid, &bld_id);
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_tax_level",
            lua.create_function(move |_, lvl: i32| {
                if let Ok(mut g) = st.lock() {
                    let iso = g.world.player_iso.clone();
                    if let Some(n) = g.world.nations.get_mut(&iso) {
                        n.tax_level = lvl.clamp(1, 3);
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_march_origin",
            lua.create_function(move |_, prov_id: u32| {
                let mut ok = false;
                if let Ok(mut g) = st.lock() {
                    if prov_id == 0 {
                        g.world.march_origin_prov_id = None;
                    } else {
                        let player = g.world.player_iso.clone();
                        if let Some(p) = g.world.province_by_id(prov_id).cloned() {
                            if p.owner_iso == player && p.battalions > 0 {
                                g.world.march_origin_prov_id = Some(prov_id);
                                g.world.last_military_notice = format!(
                                    "Origen: {} ({} bat.). Toca destino en el mapa.",
                                    p.name, p.battalions
                                );
                                ok = true;
                            } else {
                                g.world.last_military_notice =
                                    "Necesitas batallones propios en el estado para marchar.".to_string();
                            }
                        }
                    }
                }
                Ok(ok)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "cancel_march_origin",
            lua.create_function(move |_, ()| {
                if let Ok(mut g) = st.lock() {
                    g.world.march_origin_prov_id = None;
                    g.world.last_military_notice = "Selección de marcha cancelada.".to_string();
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "march_to_selected",
            lua.create_function(move |_, ()| {
                let ok = if let Ok(mut g) = st.lock() {
                    g.world.player_march_to_selected()
                } else {
                    false
                };
                Ok(ok)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_trade_pact",
            lua.create_function(move |_, (iso, active): (String, bool)| {
                if let Ok(mut g) = st.lock() {
                    let p = g.world.player_iso.clone();
                    if let Some(n) = g.world.nations.get_mut(&p) {
                        n.relations.entry(iso).or_default().trade = active;
                    }
                    g.world.palette_dirty = true;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_alliance",
            lua.create_function(move |_, (iso, active): (String, bool)| {
                if let Ok(mut g) = st.lock() {
                    let p = g.world.player_iso.clone();
                    g.world.set_pair_alliance(&p, &iso, active);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "modify_relation",
            lua.create_function(move |_, (iso, delta): (String, i32)| {
                if let Ok(mut g) = st.lock() {
                    let p = g.world.player_iso.clone();
                    if let Some(n) = g.world.nations.get_mut(&p) {
                        let rel = n.relations.entry(iso).or_default();
                        rel.score = (rel.score + delta).clamp(-100, 100);
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "declare_war",
            lua.create_function(move |_, iso: String| {
                if let Ok(mut g) = st.lock() {
                    let p = g.world.player_iso.clone();
                    g.world.set_war_state(&p, &iso, true);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "add_player_resources",
            lua.create_function(move |_, (gold, mp, stab): (i32, i32, i32)| {
                if let Ok(mut g) = st.lock() {
                    let p = g.world.player_iso.clone();
                    if let Some(n) = g.world.nations.get_mut(&p) {
                        n.treasury = (n.treasury + gold).max(0);
                        n.manpower = (n.manpower + mp).max(0);
                        n.stability = (n.stability + stab).clamp(0, 100);
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "list_ai_nations",
            lua.create_function(move |lua, ()| {
                let g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let list = lua.create_table()?;
                let mut idx = 1;
                for n in g.world.nations.values() {
                    if n.iso == g.world.player_iso {
                        continue;
                    }
                    let pcount = g.world.nation_province_count(&n.iso);
                    if pcount == 0 {
                        continue;
                    }
                    let at_war = n.relations.values().any(|r| r.at_war);
                    let bats = g.world.nation_battalions(&n.iso);
                    let tbl = lua.create_table()?;
                    tbl.set("iso", n.iso.clone())?;
                    tbl.set("treasury", n.treasury)?;
                    tbl.set("personality", n.personality.clone())?;
                    tbl.set("province_count", pcount)?;
                    tbl.set("battalions", bats)?;
                    tbl.set("divisions", bats)?;
                    tbl.set("battalion_cap", g.world.realistic_battalion_cap(&n.iso))?;
                    tbl.set("at_war", at_war)?;
                    list.set(idx, tbl)?;
                    idx += 1;
                }
                Ok(list)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "ai_build_capital",
            lua.create_function(move |_, (iso, bld): (String, String)| {
                if let Ok(mut g) = st.lock() {
                    if let Some(cap_id) = g.world.nations.get(&iso).and_then(|n| n.capital_prov_id) {
                        g.world.build_in_province(&iso, cap_id, &bld);
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "ai_recruit_realistic",
            lua.create_function(move |_, (iso, unit): (String, String)| {
                let ok = if let Ok(mut g) = st.lock() {
                    g.world.ai_recruit_realistic(&iso, &unit)
                } else {
                    false
                };
                Ok(ok)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "ai_recruit_capital",
            lua.create_function(move |_, (iso, unit): (String, String)| {
                let ok = if let Ok(mut g) = st.lock() {
                    g.world.ai_recruit_realistic(&iso, &unit)
                } else {
                    false
                };
                Ok(ok)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "run_heavy_war_ai",
            lua.create_function(move |_, iso: String| {
                if let Ok(mut g) = st.lock() {
                    heavy_ai::run_heavy_war_ai(&mut g.world, &iso);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_map_mode",
            lua.create_function(move |_, mode: u8| {
                if let Ok(mut g) = st.lock() {
                    g.world.map_mode = mode;
                    g.world.palette_dirty = true;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "focus_latam",
            lua.create_function(move |_, ()| {
                if let Ok(mut g) = st.lock() {
                    g.camera = CameraTarget {
                        lon_deg: -62.0,
                        lat_deg: -16.0,
                        distance: 19.0,
                        dirty: true,
                    };
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "focus_nation",
            lua.create_function(move |_, iso: String| {
                if let Ok(mut g) = st.lock() {
                    if let Some(cap_id) = g.world.nations.get(&iso).and_then(|n| n.capital_prov_id) {
                        if let Some(p) = g.world.province_by_id(cap_id).cloned() {
                            g.camera = CameraTarget {
                                lon_deg: p.lon,
                                lat_deg: p.lat,
                                distance: if p.is_latam { 18.5 } else { 23.0 },
                                dirty: true,
                            };
                            g.world.selected_prov_id = Some(cap_id);
                        }
                    }
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "toggle_borders",
            lua.create_function(move |_, ()| {
                if let Ok(mut g) = st.lock() {
                    g.settings.show_borders = !g.settings.show_borders;
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "set_graphics_quality",
            lua.create_function(move |_, preset_id: String| {
                let q = GraphicsQuality::from_id(&preset_id);
                if let Ok(mut g) = st.lock() {
                    g.settings.graphics_quality = q;
                    g.settings.cinematic_filter = q == GraphicsQuality::Max;
                }
                Ok(q.label().to_string())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "toggle_cinematic_filter",
            lua.create_function(move |_, ()| {
                let enabled = if let Ok(mut g) = st.lock() {
                    g.settings.cinematic_filter = !g.settings.cinematic_filter;
                    g.settings.cinematic_filter
                } else {
                    false
                };
                Ok(enabled)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "adjust_sensitivity",
            lua.create_function(move |_, delta: f32| {
                if let Ok(mut g) = st.lock() {
                    g.settings.touch_sensitivity = (g.settings.touch_sensitivity + delta).clamp(0.4, 2.4);
                }
                Ok(())
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "toggle_design_downloads",
            lua.create_function(move |_, ()| {
                let enabled = if let Ok(mut g) = st.lock() {
                    let next = !g.settings.design_downloads_enabled;
                    g.settings.design_downloads_enabled = next;
                    g.settings.pending_design_action = if next { 1 } else { 2 };
                    g.settings.design_download_status = if next {
                        "Aceptado • Buscando diseños...".to_string()
                    } else {
                        "Denegado • Descargas bloqueadas".to_string()
                    };
                    next
                } else {
                    false
                };
                Ok(enabled)
            })?,
        )?;
    }

    {
        let st = Arc::clone(&state);
        engine.set(
            "reload_mods",
            lua.create_function(move |_, ()| {
                let mut g = st.lock().map_err(|_| mlua::Error::RuntimeError("Lock".into()))?;
                let count = g.assets.scan_mods();
                if let Ok(new_ui) = UiLayoutState::load_from_assets(&g.assets) {
                    let cur_screen = g.ui.active_screen.clone();
                    g.ui = new_ui;
                    g.ui.active_screen = cur_screen;
                }
                g.ui_renderer_dirty = true;
                Ok(count)
            })?,
        )?;
    }

    lua.globals().set("engine", engine)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_55_handles_random_mode_alliances_realtime_graphics_and_battalions() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets");
        let mut reg = AssetRegistry::new();
        reg.load_base_from_dir(assets_dir).unwrap();
        let world = WorldState::load_from_assets(&reg).unwrap();
        let ui = UiLayoutState::load_from_assets(&reg).unwrap();

        assert!(world.provinces.len() > 4000, "Debe cargar los >4000 estados reales del mundo");
        assert!(world.nation_gdp_md("BRA") > 1_000_000, "PIB real de Brasil debe reflejar datos reales");

        let shared = Arc::new(Mutex::new(SharedEngineState {
            assets: reg,
            world,
            ui,
            camera: CameraTarget::default(),
            settings: RenderSettings::default(),
            ui_renderer_dirty: false,
        }));

        let host = LuaHost::new(Arc::clone(&shared)).unwrap();
        host.call_button_click("on_quick_start_random");
        {
            let g = shared.lock().unwrap();
            assert_eq!(g.ui.active_screen, "campaign");
            assert!(g.world.random_mode);
            let col = g.world.nations.get("COL").unwrap();
            assert_ne!(col.president_name, "Gobierno Constitucional");
        }

        // Probar presets gráficos y filtro cinemático
        host.call_open_and_test_graphics(&shared);

        // Probar creación de alianza y navegación a Parlamento e Investigación
        host.call_button_click("on_open_diplomacy");
        host.call_button_click("on_diplo_target_ARG");
        host.call_button_click("on_diplo_gift");
        host.call_button_click("on_diplo_alliance");
        {
            let g = shared.lock().unwrap();
            let rel = g.world.nations.get("COL").unwrap().relations.get("ARG").unwrap();
            assert!(rel.allied, "La alianza con Argentina debe crearse correctamente");
        }

        host.call_button_click("on_open_parliament");
        assert_eq!(shared.lock().unwrap().ui.active_screen, "parliament");

        host.call_button_click("on_open_research");
        assert_eq!(shared.lock().unwrap().ui.active_screen, "research");

        host.call_button_click("on_open_settings");
        assert_eq!(shared.lock().unwrap().ui.active_screen, "settings");

        let initial_dl = shared.lock().unwrap().settings.design_downloads_enabled;
        host.call_button_click("on_toggle_design_downloads");
        {
            let g = shared.lock().unwrap();
            assert_eq!(g.settings.design_downloads_enabled, !initial_dl);
            assert_eq!(
                g.settings.pending_design_action,
                if !initial_dl { 1 } else { 2 }
            );
        }
        host.call_button_click("on_toggle_design_downloads");
        {
            let g = shared.lock().unwrap();
            assert_eq!(g.settings.design_downloads_enabled, initial_dl);
            assert_eq!(
                g.settings.pending_design_action,
                if initial_dl { 1 } else { 2 }
            );
        }

        // Probar apertura de popup contextual al seleccionar un estado y paso a reclutamiento de batallones
        host.call_button_click("on_back_campaign");
        assert_eq!(shared.lock().unwrap().ui.active_screen, "campaign");
        let cap_id = shared
            .lock()
            .unwrap()
            .world
            .nations
            .get("COL")
            .and_then(|n| n.capital_prov_id)
            .unwrap();
        shared.lock().unwrap().world.selected_prov_id = Some(cap_id);
        host.call_province_selected(cap_id);
        assert_eq!(
            shared.lock().unwrap().ui.active_popup.as_deref(),
            Some("province_info")
        );

        // Probar reclutamiento de 3 batallones de Infantería
        host.call_button_click("on_open_military");
        assert_eq!(shared.lock().unwrap().ui.active_screen, "military");
        let bats_before = shared.lock().unwrap().world.nation_battalions("COL");
        host.call_button_click("on_select_unit_infantry");
        host.call_button_click("on_select_qty_3");
        assert_eq!(shared.lock().unwrap().world.nation_battalions("COL"), bats_before);
        host.call_button_click("on_confirm_recruit");
        assert_eq!(shared.lock().unwrap().world.nation_battalions("COL"), bats_before + 3);
    }

    trait TestGfxHelper {
        fn call_open_and_test_graphics(&self, shared: &Arc<Mutex<SharedEngineState>>);
    }

    impl TestGfxHelper for LuaHost {
        fn call_open_and_test_graphics(&self, shared: &Arc<Mutex<SharedEngineState>>) {
            self.call_button_click("on_open_settings");
            self.call_button_click("on_gfx_max");
            {
                let g = shared.lock().unwrap();
                assert_eq!(g.settings.graphics_quality, GraphicsQuality::Max);
                assert!(g.settings.cinematic_filter);
            }
            self.call_button_click("on_gfx_potato");
            {
                let g = shared.lock().unwrap();
                assert_eq!(g.settings.graphics_quality, GraphicsQuality::Potato);
                assert!(!g.settings.cinematic_filter);
            }
            self.call_button_click("on_gfx_high");
            self.call_button_click("on_toggle_cinematic_filter");
            assert!(shared.lock().unwrap().settings.cinematic_filter);
        }
    }
}
