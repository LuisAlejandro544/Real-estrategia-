//! rust_core/src/save_system.rs
//!
//! Propósito y lógica:
//! Sistema de guardado local persistente en JSON (`serde` / `serde_json`) con:
//! - 1 ranura automática (`slot = 0`, `autosave.json`) ejecutada al cierre de cada mes de campaña.
//! - 3 ranuras de guardado manual (`slot = 1..=3`, `save_slot_1.json` .. `save_slot_3.json`).
//! Guarda y restaura el estado mutable de las 4,198 provincias, naciones, relaciones
//! (incluido pase territorial y belicosidad), marchas en curso, combates de varios días,
//! reclamaciones territoriales en curso y capitulaciones pendientes.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::game_state::{
    ActiveBattle, ClaimFabrication, MarchOrder, Nation, PendingCapitulation, WorldState,
};
use crate::mod_loader::AssetRegistry;

pub const AUTOSAVE_SLOT: u8 = 0;
pub const MAX_MANUAL_SLOTS: u8 = 3;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveSlotMeta {
    pub slot: u8,
    pub is_autosave: bool,
    pub exists: bool,
    pub nation_iso: String,
    pub nation_name: String,
    pub date_label: String,
    pub sim_day: u32,
    pub treasury: i32,
    pub battalions: u32,
    pub belligerence: i32,
    pub saved_at_label: String,
}

impl SaveSlotMeta {
    pub fn empty(slot: u8) -> Self {
        Self {
            slot,
            is_autosave: slot == AUTOSAVE_SLOT,
            exists: false,
            nation_iso: String::new(),
            nation_name: if slot == AUTOSAVE_SLOT {
                "Auto-guardado vacío".to_string()
            } else {
                format!("Ranura {slot} vacía")
            },
            date_label: String::new(),
            sim_day: 0,
            treasury: 0,
            battalions: 0,
            belligerence: 0,
            saved_at_label: "Sin partida guardada".to_string(),
        }
    }
}

fn default_morale() -> f32 {
    100.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProvinceSaveState {
    pub id: u32,
    pub owner_iso: String,
    pub population: i64,
    pub gdp_md: i64,
    pub base_tax: i32,
    pub manpower: i32,
    pub battalions: u32,
    #[serde(default = "default_morale")]
    pub morale: f32,
    pub buildings: u32,
    pub defense_bonus: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveGamePayload {
    pub version: u32,
    pub meta: SaveSlotMeta,
    pub player_iso: String,
    pub sim_day: u32,
    pub month_index: u32,
    pub speed: u8,
    pub random_mode: bool,
    pub map_mode: u8,
    pub selected_prov_id: Option<u32>,
    pub next_march_id: u32,
    pub next_battle_id: u32,
    pub autosave_enabled: bool,
    pub last_military_notice: String,
    pub nations: HashMap<String, Nation>,
    pub provinces: Vec<ProvinceSaveState>,
    pub march_orders: Vec<MarchOrder>,
    pub active_battles: Vec<ActiveBattle>,
    pub claims: HashMap<String, Vec<u32>>,
    pub claim_fabrications: Vec<ClaimFabrication>,
    pub pending_capitulation: Option<PendingCapitulation>,
}

fn slot_filename(slot: u8) -> Result<&'static str, String> {
    match slot {
        0 => Ok("autosave.json"),
        1 => Ok("save_slot_1.json"),
        2 => Ok("save_slot_2.json"),
        3 => Ok("save_slot_3.json"),
        _ => Err(format!("Ranura de guardado inválida: {slot}")),
    }
}

fn slot_path(assets: &AssetRegistry, slot: u8) -> Result<PathBuf, String> {
    let fname = slot_filename(slot)?;
    let dir = assets
        .saves_dir()
        .ok_or_else(|| "Directorio de guardados no disponible en este dispositivo.".to_string())?;
    let _ = fs::create_dir_all(dir);
    Ok(dir.join(fname))
}

fn format_timestamp_label() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mins = (secs / 60) % 60;
    let hours = (secs / 3600) % 24;
    format!("{hours:02}:{mins:02} UTC")
}

pub fn list_save_slots(assets: &AssetRegistry) -> Vec<SaveSlotMeta> {
    let mut out = Vec::with_capacity(4);
    for slot in 0..=MAX_MANUAL_SLOTS {
        let meta = match slot_path(assets, slot) {
            Ok(path) if path.exists() => match fs::read_to_string(&path) {
                Ok(raw) => match serde_json::from_str::<SaveGamePayload>(&raw) {
                    Ok(mut payload) => {
                        payload.meta.slot = slot;
                        payload.meta.is_autosave = slot == AUTOSAVE_SLOT;
                        payload.meta.exists = true;
                        payload.meta
                    }
                    Err(_) => SaveSlotMeta::empty(slot),
                },
                Err(_) => SaveSlotMeta::empty(slot),
            },
            _ => SaveSlotMeta::empty(slot),
        };
        out.push(meta);
    }
    out
}

pub fn save_to_slot(
    assets: &AssetRegistry,
    world: &WorldState,
    slot: u8,
) -> Result<SaveSlotMeta, String> {
    let path = slot_path(assets, slot)?;
    let player = world
        .nations
        .get(&world.player_iso)
        .ok_or_else(|| "Nación del jugador no encontrada.".to_string())?;

    let meta = SaveSlotMeta {
        slot,
        is_autosave: slot == AUTOSAVE_SLOT,
        exists: true,
        nation_iso: player.iso.clone(),
        nation_name: player.short_name.clone(),
        date_label: world.date_label(),
        sim_day: world.sim_day,
        treasury: player.treasury,
        battalions: world.nation_battalions(&player.iso),
        belligerence: player.belligerence,
        saved_at_label: if slot == AUTOSAVE_SLOT {
            format!("Auto • {} ({})", world.date_label(), format_timestamp_label())
        } else {
            format!("Guardado • {} ({})", world.date_label(), format_timestamp_label())
        },
    };

    let provinces: Vec<ProvinceSaveState> = world
        .provinces
        .iter()
        .map(|p| ProvinceSaveState {
            id: p.id,
            owner_iso: p.owner_iso.clone(),
            population: p.population,
            gdp_md: p.gdp_md,
            base_tax: p.base_tax,
            manpower: p.manpower,
            battalions: p.battalions,
            morale: p.morale,
            buildings: p.buildings,
            defense_bonus: p.defense_bonus,
        })
        .collect();

    let payload = SaveGamePayload {
        version: 1,
        meta: meta.clone(),
        player_iso: world.player_iso.clone(),
        sim_day: world.sim_day,
        month_index: world.month_index,
        speed: world.speed,
        random_mode: world.random_mode,
        map_mode: world.map_mode,
        selected_prov_id: world.selected_prov_id,
        next_march_id: world.next_march_id,
        next_battle_id: world.next_battle_id,
        autosave_enabled: world.autosave_enabled,
        last_military_notice: world.last_military_notice.clone(),
        nations: world.nations.clone(),
        provinces,
        march_orders: world.march_orders.clone(),
        active_battles: world.active_battles.clone(),
        claims: world.claims.clone(),
        claim_fabrications: world.claim_fabrications.clone(),
        pending_capitulation: world.pending_capitulation.clone(),
    };

    let json = serde_json::to_string(&payload)
        .map_err(|e| format!("Error serializando partida: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json).map_err(|e| format!("Error escribiendo archivo de guardado: {e}"))?;
    fs::rename(&tmp_path, &path)
        .or_else(|_| fs::copy(&tmp_path, &path).map(|_| ()))
        .map_err(|e| format!("Error finalizando guardado: {e}"))?;
    let _ = fs::remove_file(&tmp_path);

    Ok(meta)
}

pub fn load_from_slot(
    assets: &AssetRegistry,
    world: &mut WorldState,
    slot: u8,
) -> Result<SaveSlotMeta, String> {
    let path = slot_path(assets, slot)?;
    if !path.exists() {
        return Err(if slot == AUTOSAVE_SLOT {
            "No hay ningún auto-guardado disponible.".to_string()
        } else {
            format!("La ranura {slot} está vacía.")
        });
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| format!("No se pudo leer el archivo guardado: {e}"))?;
    let payload: SaveGamePayload = serde_json::from_str(&raw)
        .map_err(|e| format!("Archivo de guardado incompatible o corrupto: {e}"))?;

    world.player_iso = payload.player_iso;
    world.sim_day = payload.sim_day;
    world.month_index = payload.month_index;
    world.speed = payload.speed.clamp(1, 5);
    world.is_paused = true;
    world.random_mode = payload.random_mode;
    world.map_mode = payload.map_mode;
    world.selected_prov_id = payload.selected_prov_id;
    world.march_origin_prov_id = None;
    world.next_march_id = payload.next_march_id.max(1);
    world.next_battle_id = payload.next_battle_id.max(1);
    world.autosave_enabled = payload.autosave_enabled;
    world.last_military_notice = format!("Partida cargada: {}.", payload.meta.date_label);

    for (iso, saved_n) in payload.nations {
        world.nations.insert(iso, saved_n);
    }

    for sp in payload.provinces {
        if let Some(p) = world.province_by_id_mut(sp.id) {
            p.owner_iso = sp.owner_iso;
            p.population = sp.population;
            p.gdp_md = sp.gdp_md;
            p.base_tax = sp.base_tax;
            p.manpower = sp.manpower;
            p.battalions = sp.battalions;
            p.morale = sp.morale.clamp(0.0, 100.0);
            p.buildings = sp.buildings;
            p.defense_bonus = sp.defense_bonus;
        }
    }

    world.march_orders = payload.march_orders;
    world.active_battles = payload.active_battles;
    world.claims = payload.claims;
    world.claim_fabrications = payload.claim_fabrications;
    world.pending_border_prompt = None;
    world.pending_capitulation = payload.pending_capitulation;
    world.palette_dirty = true;

    Ok(payload.meta)
}

pub fn delete_save_slot(assets: &AssetRegistry, slot: u8) -> Result<(), String> {
    let path = slot_path(assets, slot)?;
    if path.exists() {
        fs::remove_file(&path).map_err(|e| format!("No se pudo borrar la ranura: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autosave_and_three_manual_slots_roundtrip() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets");
        let tmp_saves = std::env::temp_dir().join("territorio_austral_test_saves");
        let _ = fs::remove_dir_all(&tmp_saves);
        fs::create_dir_all(&tmp_saves).unwrap();

        let mut reg = AssetRegistry::new();
        reg.load_base_from_dir(assets_dir).unwrap();
        reg.set_saves_dir(&tmp_saves);

        let mut world = WorldState::load_from_assets(&reg).unwrap();
        world.start_campaign("COL", false);
        world.nations.get_mut("COL").unwrap().treasury = 4321;
        world.nations.get_mut("COL").unwrap().belligerence = 35;
        world.claims.insert("COL".to_string(), vec![10, 20]);
        world.set_territorial_pass("COL", "PER", true);

        // Guardar en ranura 0 (autosave) y en las 3 ranuras manuales
        let m0 = save_to_slot(&reg, &world, 0).unwrap();
        assert!(m0.is_autosave);
        for slot in 1..=3 {
            world.nations.get_mut("COL").unwrap().treasury = 1000 + (slot as i32) * 100;
            let meta = save_to_slot(&reg, &world, slot).unwrap();
            assert_eq!(meta.slot, slot);
            assert!(!meta.is_autosave);
        }

        let list = list_save_slots(&reg);
        assert_eq!(list.len(), 4);
        assert!(list.iter().all(|m| m.exists));

        // Modificar estado y restaurar ranura 2
        world.nations.get_mut("COL").unwrap().treasury = 50;
        world.nations.get_mut("COL").unwrap().belligerence = 0;
        world.claims.clear();
        world.set_territorial_pass("COL", "PER", false);

        load_from_slot(&reg, &mut world, 2).unwrap();
        assert_eq!(world.nations.get("COL").unwrap().treasury, 1200);
        assert_eq!(world.nations.get("COL").unwrap().belligerence, 35);
        assert!(world.has_claim("COL", 10));
        assert!(world.has_territorial_pass("COL", "PER"));

        delete_save_slot(&reg, 2).unwrap();
        let list_after = list_save_slots(&reg);
        assert!(!list_after[2].exists);

        let _ = fs::remove_dir_all(&tmp_saves);
    }
}
