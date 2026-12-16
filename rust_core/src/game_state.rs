//! rust_core/src/game_state.rs
//!
//! Propósito y lógica:
//! Estado central de la simulación en Tiempo Real en Rust:
//! - Carga los 4,198 estados reales del planeta (`data/provinces.txt`), sus vecinos
//!   (`data/adjacency.txt`) y los nombres reales de 235 países (`data/world_countries.txt`).
//! - Almacena población civil real y PIB estatal/nacional en tiempo real.
//! - Modela ejércitos en **Batallones** (~800 efectivos por batallón) estacionados en centros
//!   estratégicos y en marcha en tiempo real sobre el mapa (`MarchOrder`), combates de varios
//!   días con bajas progresivas y retirada táctica a zonas seguras (`ActiveBattle`),
//!   reclamaciones territoriales (`ClaimFabrication`), belicosidad, pactos de pase territorial
//!   y capitulación de naciones enemigas con anexión de territorios.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::heavy_ai;
use crate::mod_loader::AssetRegistry;
use crate::parser_txt::{
    block_bool, block_f32, block_get, block_i32, block_str, block_u32, parse_txt,
};

#[derive(Debug, Clone)]
pub struct Province {
    pub id: u32,
    pub code: String,
    pub name: String,
    pub owner_iso: String,
    pub is_latam: bool,
    pub terrain: String,
    pub lon: f32,
    pub lat: f32,
    pub population: i64,
    pub gdp_md: i64,
    pub base_tax: i32,
    pub manpower: i32,
    pub battalions: u32,
    pub morale: f32,
    pub buildings: u32,
    pub defense_bonus: i32,
    pub neighbors: Vec<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Relation {
    pub score: i32,
    pub at_war: bool,
    pub allied: bool,
    pub trade: bool,
    #[serde(default)]
    pub military_access: bool,
}

impl Default for Relation {
    fn default() -> Self {
        Self {
            score: 10,
            at_war: false,
            allied: false,
            trade: false,
            military_access: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParliamentSeats {
    pub gov: i32,
    pub lib: i32,
    pub soc: i32,
    pub nat: i32,
}

impl Default for ParliamentSeats {
    fn default() -> Self {
        Self {
            gov: 42,
            lib: 24,
            soc: 20,
            nat: 14,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Nation {
    pub iso: String,
    pub name: String,
    pub short_name: String,
    pub region: String,
    pub color: [u8; 3],
    pub treasury: i32,
    pub manpower: i32,
    pub stability: i32,
    pub tax_level: i32,
    #[serde(default)]
    pub belligerence: i32,
    pub personality: String,
    pub president_name: String,
    pub party_name: String,
    pub trait_id: String,
    pub trait_label: String,
    pub parliament: ParliamentSeats,
    pub capital_prov_id: Option<u32>,
    pub relations: HashMap<String, Relation>,
    #[serde(default)]
    pub war_start_provinces: HashMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    pub cost_gold: i32,
    pub cost_manpower: i32,
    pub attack: i32,
    pub defense: i32,
    pub speed: i32,
    pub andes_bonus: f32,
}

#[derive(Debug, Clone)]
pub struct BuildingDef {
    pub id: String,
    pub name: String,
    pub cost_gold: i32,
    pub tax_bonus: i32,
    pub manpower_bonus: i32,
    pub defense_bonus: i32,
}

#[derive(Debug, Clone)]
pub struct CountryLabel {
    pub iso: String,
    pub name: String,
    pub anchor_dir: [f32; 3],
    pub spread_deg: f32,
    pub prov_count: usize,
}

fn default_morale() -> f32 {
    100.0
}

#[derive(Debug, Clone, Copy)]
pub struct TerrainModifiers {
    pub label: &'static str,
    pub attack_mod_pct: i32,
    pub defense_mod_pct: i32,
}

pub fn terrain_modifiers(terrain: &str) -> TerrainModifiers {
    match terrain {
        "andes" => TerrainModifiers {
            label: "Cordillera (Andes)",
            attack_mod_pct: -20,
            defense_mod_pct: 45,
        },
        "montana" => TerrainModifiers {
            label: "Montañoso",
            attack_mod_pct: -15,
            defense_mod_pct: 35,
        },
        "selva" => TerrainModifiers {
            label: "Selva Densa",
            attack_mod_pct: -15,
            defense_mod_pct: 28,
        },
        "desierto" => TerrainModifiers {
            label: "Desierto",
            attack_mod_pct: -10,
            defense_mod_pct: 12,
        },
        "costa" => TerrainModifiers {
            label: "Costa / Litoral",
            attack_mod_pct: 5,
            defense_mod_pct: 10,
        },
        _ => TerrainModifiers {
            label: "Llanura",
            attack_mod_pct: 10,
            defense_mod_pct: 0,
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarchOrder {
    pub id: u32,
    pub owner_iso: String,
    pub battalions: u32,
    #[serde(default = "default_morale")]
    pub morale: f32,
    pub path: Vec<u32>,
    pub step_idx: usize,
    pub progress_days: f32,
    pub days_per_hop: f32,
    #[serde(default)]
    pub is_retreat: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveBattle {
    pub id: u32,
    pub prov_id: u32,
    pub attacker_iso: String,
    pub defender_iso: String,
    pub attacker_origin_prov_id: u32,
    pub attacker_initial_bats: u32,
    pub attacker_battalions: u32,
    pub attacker_strength: f32,
    #[serde(default = "default_morale")]
    pub attacker_morale: f32,
    pub defender_initial_bats: u32,
    pub defender_battalions: u32,
    pub defender_strength: f32,
    #[serde(default = "default_morale")]
    pub defender_morale: f32,
    pub days_elapsed: u32,
    pub terrain: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaimFabrication {
    pub nation_iso: String,
    pub prov_id: u32,
    pub target_iso: String,
    pub days_remaining: u32,
    pub total_days: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingBorderPrompt {
    pub origin_prov_id: u32,
    pub target_prov_id: u32,
    pub target_iso: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingCapitulation {
    pub loser_iso: String,
    pub loser_name: String,
    pub claimed_prov_ids: Vec<u32>,
    pub total_remaining_provs: usize,
    pub reparations_gold: i32,
}

#[derive(Debug, Clone)]
pub enum MarchDispatchOutcome {
    Dispatched(u32),
    NeedsBorderPermission(PendingBorderPrompt),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct BattalionMapMarker {
    pub prov_id: u32,
    pub owner_iso: String,
    pub battalions: u32,
    pub morale: f32,
    pub dir: [f32; 3],
    /// 0 = neutral, 1 = jugador, 2 = aliado, 3 = en guerra
    pub relation: u8,
    pub is_march_origin: bool,
}

#[derive(Debug, Clone)]
pub struct MarchMapMarker {
    pub owner_iso: String,
    pub battalions: u32,
    pub morale: f32,
    pub from_dir: [f32; 3],
    pub to_dir: [f32; 3],
    pub cur_dir: [f32; 3],
    pub progress: f32,
    /// 0 = neutral, 1 = jugador, 2 = aliado, 3 = en guerra
    pub relation: u8,
}

#[derive(Debug, Clone)]
pub struct BattleMapMarker {
    pub prov_id: u32,
    pub attacker_iso: String,
    pub defender_iso: String,
    pub attacker_battalions: u32,
    pub defender_battalions: u32,
    pub days_elapsed: u32,
    pub dir: [f32; 3],
}

#[derive(Debug, Clone)]
pub struct CapitalMapMarker {
    pub prov_id: u32,
    pub owner_iso: String,
    pub name: String,
    pub dir: [f32; 3],
    /// 0 = neutral, 1 = jugador, 2 = aliado, 3 = en guerra
    pub relation: u8,
    pub prov_count: usize,
}

#[derive(Debug, Clone)]
pub struct WorldState {
    pub provinces: Vec<Province>,
    pub prov_index_by_id: HashMap<u32, usize>,
    pub nations: HashMap<String, Nation>,
    pub units: HashMap<String, UnitDef>,
    pub buildings: HashMap<String, BuildingDef>,
    pub player_iso: String,
    pub sim_day: u32,
    pub month_index: u32,
    pub is_paused: bool,
    pub speed: u8,
    pub random_mode: bool,
    pub selected_prov_id: Option<u32>,
    pub march_origin_prov_id: Option<u32>,
    pub march_orders: Vec<MarchOrder>,
    pub next_march_id: u32,
    pub active_battles: Vec<ActiveBattle>,
    pub next_battle_id: u32,
    pub claims: HashMap<String, Vec<u32>>,
    pub claim_fabrications: Vec<ClaimFabrication>,
    pub pending_border_prompt: Option<PendingBorderPrompt>,
    pub pending_capitulation: Option<PendingCapitulation>,
    pub autosave_enabled: bool,
    pub last_military_notice: String,
    pub map_mode: u8,
    pub palette_dirty: bool,
}

pub fn lon_lat_to_dir(lon_deg: f32, lat_deg: f32) -> [f32; 3] {
    let phi = lon_deg.to_radians();
    let theta = lat_deg.to_radians();
    [
        theta.cos() * phi.cos(),
        theta.sin(),
        -theta.cos() * phi.sin(),
    ]
}

fn hop_days_for_terrain(terrain: &str) -> f32 {
    match terrain {
        "andes" => 4.5,
        "montana" => 3.5,
        "selva" => 3.5,
        "desierto" => 2.5,
        _ => 2.0,
    }
}

impl WorldState {
    pub fn load_from_assets(assets: &AssetRegistry) -> Result<Self, String> {
        let nations_txt = assets.read_text("common/nations.txt")?;
        let units_txt = assets.read_text("common/units.txt")?;
        let buildings_txt = assets.read_text("common/buildings.txt")?;
        let provinces_txt = assets.read_text("data/provinces.txt")?;
        let adjacency_txt = assets.read_text("data/adjacency.txt")?;

        let mut country_names: HashMap<String, String> = HashMap::new();
        if let Ok(countries_txt) = assets.read_text("data/world_countries.txt") {
            if let Ok(entries) = parse_txt(&countries_txt) {
                for e in entries {
                    if e.key == "country" {
                        if let Some(blk) = e.value.as_block() {
                            if let (Some(iso), Some(name)) =
                                (block_str(blk, "iso"), block_str(blk, "name"))
                            {
                                country_names.insert(iso.to_string(), name.to_string());
                            }
                        }
                    }
                }
            }
        }

        let mut nations = HashMap::new();
        for entry in parse_txt(&nations_txt)? {
            if entry.key != "nation" {
                continue;
            }
            let Some(blk) = entry.value.as_block() else { continue };
            let iso = block_str(blk, "iso").unwrap_or("UNK").to_string();
            let color_list = block_get(blk, "color")
                .and_then(|v| v.as_list())
                .map(|l| {
                    let r = l.first().and_then(|s| s.parse::<u8>().ok()).unwrap_or(110);
                    let g = l.get(1).and_then(|s| s.parse::<u8>().ok()).unwrap_or(130);
                    let b = l.get(2).and_then(|s| s.parse::<u8>().ok()).unwrap_or(110);
                    [r, g, b]
                })
                .unwrap_or([120, 140, 120]);

            let short = block_str(blk, "short_name").unwrap_or(&iso).to_string();
            nations.insert(
                iso.clone(),
                Nation {
                    iso: iso.clone(),
                    name: block_str(blk, "name").unwrap_or(&short).to_string(),
                    short_name: short,
                    region: block_str(blk, "region").unwrap_or("world").to_string(),
                    color: color_list,
                    treasury: block_i32(blk, "treasury", 600),
                    manpower: block_i32(blk, "manpower", 1500),
                    stability: block_i32(blk, "stability", 70),
                    tax_level: 2,
                    belligerence: 0,
                    personality: block_str(blk, "personality")
                        .unwrap_or("balanced_industrial")
                        .to_string(),
                    president_name: "Gobierno Constitucional".to_string(),
                    party_name: "Coalición Nacional".to_string(),
                    trait_id: "reformer".to_string(),
                    trait_label: "Reformista (+Estabilidad)".to_string(),
                    parliament: ParliamentSeats::default(),
                    capital_prov_id: None,
                    relations: HashMap::new(),
                    war_start_provinces: HashMap::new(),
                },
            );
        }

        let mut units = HashMap::new();
        for entry in parse_txt(&units_txt)? {
            if entry.key != "unit" {
                continue;
            }
            let Some(blk) = entry.value.as_block() else { continue };
            let id = block_str(blk, "id").unwrap_or("infantry").to_string();
            units.insert(
                id.clone(),
                UnitDef {
                    id,
                    name: block_str(blk, "name").unwrap_or("Batallón").to_string(),
                    cost_gold: block_i32(blk, "cost_gold", 140),
                    cost_manpower: block_i32(blk, "cost_manpower", 450),
                    attack: block_i32(blk, "attack", 12),
                    defense: block_i32(blk, "defense", 15),
                    speed: block_i32(blk, "speed", 2),
                    andes_bonus: block_f32(blk, "andes_bonus", 1.0),
                },
            );
        }

        let mut buildings = HashMap::new();
        for entry in parse_txt(&buildings_txt)? {
            if entry.key != "building" {
                continue;
            }
            let Some(blk) = entry.value.as_block() else { continue };
            let id = block_str(blk, "id").unwrap_or("factory").to_string();
            buildings.insert(
                id.clone(),
                BuildingDef {
                    id,
                    name: block_str(blk, "name").unwrap_or("Edificio").to_string(),
                    cost_gold: block_i32(blk, "cost_gold", 220),
                    tax_bonus: block_i32(blk, "tax_bonus", 2),
                    manpower_bonus: block_i32(blk, "manpower_bonus", 40),
                    defense_bonus: block_i32(blk, "defense_bonus", 0),
                },
            );
        }

        let mut provinces = Vec::with_capacity(4300);
        let mut prov_index_by_id = HashMap::with_capacity(4300);
        for entry in parse_txt(&provinces_txt)? {
            if entry.key != "province" {
                continue;
            }
            let Some(blk) = entry.value.as_block() else { continue };
            let id = block_u32(blk, "id", 0);
            if id == 0 {
                continue;
            }
            let owner_iso = block_str(blk, "owner").unwrap_or("UNK").to_string();
            let is_latam = block_bool(blk, "is_latam", false);

            if !nations.contains_key(&owner_iso) {
                let [r, g, b] = cartographic_country_color(&owner_iso);
                let display = country_names
                    .get(&owner_iso)
                    .cloned()
                    .unwrap_or_else(|| owner_iso.clone());
                nations.insert(
                    owner_iso.clone(),
                    Nation {
                        iso: owner_iso.clone(),
                        name: display.clone(),
                        short_name: display,
                        region: if is_latam { "latam" } else { "world" }.to_string(),
                        color: [r, g, b],
                        treasury: 460,
                        manpower: 1400,
                        stability: 70,
                        tax_level: 2,
                        belligerence: 0,
                        personality: "diplomatic_defense".to_string(),
                        president_name: "Gobierno Nacional".to_string(),
                        party_name: "Coalición Cívica".to_string(),
                        trait_id: "reformer".to_string(),
                        trait_label: "Reformista".to_string(),
                        parliament: ParliamentSeats::default(),
                        capital_prov_id: Some(id),
                        relations: HashMap::new(),
                        war_start_provinces: HashMap::new(),
                    },
                );
            }
            if let Some(n) = nations.get_mut(&owner_iso) {
                if n.capital_prov_id.is_none() {
                    n.capital_prov_id = Some(id);
                }
            }

            let pop = block_str(blk, "population")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(250_000);
            let gdp = block_str(blk, "gdp_md")
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(1_200);

            let idx = provinces.len();
            prov_index_by_id.insert(id, idx);
            provinces.push(Province {
                id,
                code: block_str(blk, "code").unwrap_or("").to_string(),
                name: block_str(blk, "name").unwrap_or("Estado").to_string(),
                owner_iso,
                is_latam,
                terrain: block_str(blk, "terrain").unwrap_or("llanura").to_string(),
                lon: block_f32(blk, "lon", 0.0),
                lat: block_f32(blk, "lat", 0.0),
                population: pop,
                gdp_md: gdp,
                base_tax: block_i32(blk, "base_tax", 4),
                manpower: block_i32(blk, "manpower", 250),
                battalions: 0,
                morale: 100.0,
                buildings: 0,
                defense_bonus: 0,
                neighbors: Vec::new(),
            });
        }

        for entry in parse_txt(&adjacency_txt)? {
            if entry.key != "link" {
                continue;
            }
            let Some(blk) = entry.value.as_block() else { continue };
            let from_id = block_u32(blk, "from", 0);
            let Some(&from_idx) = prov_index_by_id.get(&from_id) else {
                continue;
            };
            if let Some(list) = block_get(blk, "to").and_then(|v| v.as_list()) {
                for tok in list {
                    if let Ok(to_id) = tok.parse::<u32>() {
                        if prov_index_by_id.contains_key(&to_id) {
                            provinces[from_idx].neighbors.push(to_id);
                        }
                    }
                }
            }
        }

        let default_sel = nations.get("BRA").and_then(|n| n.capital_prov_id);

        let mut world = Self {
            provinces,
            prov_index_by_id,
            nations,
            units,
            buildings,
            player_iso: "BRA".to_string(),
            sim_day: 1,
            month_index: 1,
            is_paused: true,
            speed: 1,
            random_mode: false,
            selected_prov_id: default_sel,
            march_origin_prov_id: None,
            march_orders: Vec::new(),
            next_march_id: 1,
            active_battles: Vec::new(),
            next_battle_id: 1,
            claims: HashMap::new(),
            claim_fabrications: Vec::new(),
            pending_border_prompt: None,
            pending_capitulation: None,
            autosave_enabled: true,
            last_military_notice: "Toca un estado con batallones para mover tropas.".to_string(),
            map_mode: 0,
            palette_dirty: true,
        };

        world.seed_initial_battalions();
        Ok(world)
    }

    /// Despliegue realista inicial: únicamente la capital y 1-2 centros urbanos estratégicos
    /// (nunca todas las provincias rurales del país) comienzan con batallones estacionados.
    fn seed_initial_battalions(&mut self) {
        let isos: Vec<String> = self.nations.keys().cloned().collect();
        for iso in isos {
            let pcount = self.nation_province_count(&iso);
            if pcount == 0 {
                continue;
            }
            let hubs = self.compute_recruitment_hubs(&iso);
            let cap_bats = if pcount >= 50 {
                4
            } else if pcount >= 15 {
                3
            } else {
                2
            };
            for (rank, hub_id) in hubs.into_iter().enumerate() {
                if let Some(p) = self.province_by_id_mut(hub_id) {
                    p.battalions = if rank == 0 { cap_bats } else { 2 };
                    p.morale = 100.0;
                }
            }
        }
    }

    pub fn start_campaign(&mut self, iso: &str, random_mode: bool) {
        if self.nations.contains_key(iso) {
            self.player_iso = iso.to_string();
            self.sim_day = 1;
            self.month_index = 1;
            self.is_paused = false;
            self.speed = 1;
            self.random_mode = random_mode;
            self.selected_prov_id = self.nations.get(iso).and_then(|n| n.capital_prov_id);
            self.march_origin_prov_id = None;
            self.march_orders.clear();
            self.active_battles.clear();
            self.claims.clear();
            self.claim_fabrications.clear();
            self.pending_border_prompt = None;
            self.pending_capitulation = None;
            for n in self.nations.values_mut() {
                n.belligerence = 0;
                n.war_start_provinces.clear();
            }
            self.last_military_notice = "Selecciona un estado propio para mover batallones.".to_string();
            self.palette_dirty = true;
        }
    }

    pub fn province_by_id(&self, id: u32) -> Option<&Province> {
        self.prov_index_by_id.get(&id).map(|&i| &self.provinces[i])
    }

    pub fn province_by_id_mut(&mut self, id: u32) -> Option<&mut Province> {
        let idx = *self.prov_index_by_id.get(&id)?;
        Some(&mut self.provinces[idx])
    }

    pub fn nation_province_count(&self, iso: &str) -> usize {
        self.provinces.iter().filter(|p| p.owner_iso == iso).count()
    }

    pub fn nation_battalions(&self, iso: &str) -> u32 {
        let garrisoned: u32 = self
            .provinces
            .iter()
            .filter(|p| p.owner_iso == iso)
            .map(|p| p.battalions)
            .sum();
        let marching: u32 = self
            .march_orders
            .iter()
            .filter(|m| m.owner_iso == iso)
            .map(|m| m.battalions)
            .sum();
        let battling: u32 = self
            .active_battles
            .iter()
            .map(|b| {
                let mut sum = 0;
                if b.attacker_iso == iso {
                    sum += b.attacker_battalions;
                }
                if b.defender_iso == iso {
                    sum += b.defender_battalions;
                }
                sum
            })
            .sum();
        garrisoned + marching + battling
    }

    /// Alias mantenido por compatibilidad con módulos previos.
    pub fn nation_divisions(&self, iso: &str) -> u32 {
        self.nation_battalions(iso)
    }

    pub fn nation_avg_morale(&self, iso: &str) -> i32 {
        let mut weighted = 0.0f32;
        let mut total = 0u32;
        for p in &self.provinces {
            if p.owner_iso == iso && p.battalions > 0 {
                weighted += p.morale * (p.battalions as f32);
                total += p.battalions;
            }
        }
        for m in &self.march_orders {
            if m.owner_iso == iso && m.battalions > 0 {
                weighted += m.morale * (m.battalions as f32);
                total += m.battalions;
            }
        }
        for b in &self.active_battles {
            if b.attacker_iso == iso && b.attacker_battalions > 0 {
                weighted += b.attacker_morale * (b.attacker_battalions as f32);
                total += b.attacker_battalions;
            }
            if b.defender_iso == iso && b.defender_battalions > 0 {
                weighted += b.defender_morale * (b.defender_battalions as f32);
                total += b.defender_battalions;
            }
        }
        if total == 0 {
            100
        } else {
            (weighted / (total as f32)).round().clamp(0.0, 100.0) as i32
        }
    }

    fn merge_battalions_into_province(&mut self, prov_id: u32, added_bats: u32, incoming_morale: f32) {
        if added_bats == 0 {
            return;
        }
        let clamped = incoming_morale.clamp(0.0, 100.0);
        if let Some(pm) = self.province_by_id_mut(prov_id) {
            if pm.battalions == 0 {
                pm.battalions = added_bats;
                pm.morale = clamped;
            } else {
                let total = pm.battalions + added_bats;
                pm.morale = ((pm.battalions as f32 * pm.morale + added_bats as f32 * clamped)
                    / (total as f32))
                    .clamp(0.0, 100.0);
                pm.battalions = total;
            }
        }
    }

    pub fn nation_population(&self, iso: &str) -> i64 {
        self.provinces
            .iter()
            .filter(|p| p.owner_iso == iso)
            .map(|p| p.population)
            .sum()
    }

    pub fn nation_gdp_md(&self, iso: &str) -> i64 {
        let base: i64 = self
            .provinces
            .iter()
            .filter(|p| p.owner_iso == iso)
            .map(|p| p.gdp_md)
            .sum();
        let trait_bonus = if self
            .nations
            .get(iso)
            .map(|n| n.trait_id == "economist")
            .unwrap_or(false)
        {
            1.12
        } else {
            1.0
        };
        ((base as f64) * trait_bonus).round() as i64
    }

    pub fn compute_nation_economy(&self, iso: &str) -> (i32, i32, i32) {
        let tax_mult = match self.nations.get(iso).map(|n| n.tax_level).unwrap_or(2) {
            1 => 0.75,
            3 => 1.30,
            _ => 1.0,
        };
        let mut tax_sum = 0i32;
        for p in &self.provinces {
            if p.owner_iso == iso {
                tax_sum += p.base_tax;
            }
        }
        let bats = self.nation_battalions(iso) as i32;
        let gdp_factor = ((self.nation_gdp_md(iso) as f64).sqrt() * 0.14).round() as i32;
        let trade_bonus: i32 = self
            .nations
            .get(iso)
            .map(|n| n.relations.values().filter(|r| r.trade && !r.at_war).count() as i32 * 18)
            .unwrap_or(0);
        let gross = ((tax_sum as f32) * 2.2 * tax_mult).round() as i32 + gdp_factor + trade_bonus;
        let upkeep = bats * 4;
        (gross, upkeep, gross - upkeep)
    }

    /// Calcula los centros reales de reclutamiento de una nación:
    /// siempre la capital y, solo en países medianos/grandes, 1 o 2 centros urbanos/industriales
    /// destacados. Nunca permite que la IA reclute tropas dispersas por provincias rurales.
    pub fn compute_recruitment_hubs(&self, iso: &str) -> Vec<u32> {
        let mut hubs = Vec::new();
        let cap_id = self
            .nations
            .get(iso)
            .and_then(|n| n.capital_prov_id)
            .filter(|&cid| {
                self.province_by_id(cid)
                    .map(|p| p.owner_iso == iso)
                    .unwrap_or(false)
            });

        let mut owned: Vec<&Province> = self
            .provinces
            .iter()
            .filter(|p| p.owner_iso == iso)
            .collect();
        if owned.is_empty() {
            return hubs;
        }

        if let Some(cid) = cap_id {
            hubs.push(cid);
        } else {
            // Si perdió la capital, usar la provincia más poblada/rica restante
            owned.sort_by_key(|p| std::cmp::Reverse(p.gdp_md + p.population / 500));
            hubs.push(owned[0].id);
        }

        let extra_slots = if owned.len() >= 26 {
            2
        } else if owned.len() >= 8 {
            1
        } else {
            0
        };
        if extra_slots == 0 {
            return hubs;
        }

        let primary_id = hubs[0];
        let mut secondary: Vec<(u32, i64)> = owned
            .into_iter()
            .filter(|p| p.id != primary_id)
            .map(|p| {
                let score = (p.gdp_md / 60)
                    + (p.population / 35_000)
                    + (p.buildings as i64) * 140
                    + (p.base_tax as i64) * 16;
                (p.id, score)
            })
            .collect();
        secondary.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        for (pid, _) in secondary.into_iter().take(extra_slots) {
            hubs.push(pid);
        }
        hubs
    }

    /// Tope realista de batallones según población real, tamaño territorial y estado de guerra.
    pub fn realistic_battalion_cap(&self, iso: &str) -> u32 {
        let prov_count = self.nation_province_count(iso) as u32;
        if prov_count == 0 {
            return 0;
        }
        let pop_m = (self.nation_population(iso) as f64 / 1_000_000.0).max(0.25);
        let at_war = self
            .nations
            .get(iso)
            .map(|n| n.relations.values().any(|r| r.at_war))
            .unwrap_or(false);
        let base_cap = ((pop_m.sqrt() * 2.2) as u32)
            .clamp(2, 24)
            .min(prov_count.saturating_mul(2).max(2));
        if at_war {
            ((base_cap as f32) * 1.6).round() as u32
        } else {
            base_cap
        }
    }

    /// Reclutamiento realista de IA: solo en sus centros estratégicos (capital + 0..2 ciudades clave),
    /// respetando tope poblacional, reservas del tesoro y proporción sostenible de mantenimiento.
    pub fn ai_recruit_realistic(&mut self, iso: &str, unit_id: &str) -> bool {
        let Some(unit) = self.units.get(unit_id).cloned() else {
            return false;
        };
        let cap = self.realistic_battalion_cap(iso);
        let current = self.nation_battalions(iso);
        if current >= cap {
            return false;
        }
        let at_war = self
            .nations
            .get(iso)
            .map(|n| n.relations.values().any(|r| r.at_war))
            .unwrap_or(false);

        let (gross, upkeep, _) = self.compute_nation_economy(iso);
        let next_upkeep = upkeep + 4;
        if !at_war && next_upkeep * 100 > gross.max(1) * 58 {
            return false;
        }

        let min_reserve = if at_war { 60 } else { 180 };
        let has_budget = self
            .nations
            .get(iso)
            .map(|n| n.treasury >= unit.cost_gold + min_reserve && n.manpower >= unit.cost_manpower)
            .unwrap_or(false);
        if !has_budget {
            return false;
        }

        let hubs = self.compute_recruitment_hubs(iso);
        let max_per_hub = if at_war { 9 } else { 6 };
        let best_hub = hubs
            .into_iter()
            .filter_map(|pid| {
                self.province_by_id(pid)
                    .filter(|p| p.owner_iso == iso && p.battalions < max_per_hub)
                    .map(|p| (pid, p.battalions))
            })
            .min_by_key(|&(_, bats)| bats)
            .map(|(pid, _)| pid);

        let Some(hub_id) = best_hub else {
            return false;
        };
        self.recruit_in_province(iso, hub_id, unit_id)
    }

    pub fn date_label(&self) -> String {
        let months = [
            "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic",
        ];
        let zero_day = self.sim_day.saturating_sub(1);
        let day_of_month = (zero_day % 30) + 1;
        let total_months = zero_day / 30;
        let m_idx = (total_months % 12) as usize;
        let year = 2027 + (total_months / 12);
        format!("{} {} {}", day_of_month, months[m_idx], year)
    }

    /// Avanza 1 día en tiempo real: progresa marchas, combates de varios días,
    /// recuperación de moral en guarniciones descansando, fabricación de pruebas territoriales
    /// y, cada 30 días, economía y decaimiento mensual de belicosidad (-1/mes).
    pub fn step_day(&mut self) -> bool {
        self.sim_day += 1;
        self.advance_march_orders_one_day();
        self.advance_battles_one_day();
        self.advance_claim_fabrications_one_day();
        self.recover_garrison_morale_one_day();

        let new_month = (self.sim_day - 1).is_multiple_of(30);
        if !new_month {
            return false;
        }
        self.month_index += 1;

        let isos: Vec<String> = self.nations.keys().cloned().collect();
        for iso in isos {
            let (_, _, net) = self.compute_nation_economy(&iso);
            let mp_gain: i32 = self
                .provinces
                .iter()
                .filter(|p| p.owner_iso == iso)
                .map(|p| (p.manpower / 14).max(4))
                .sum();
            if let Some(n) = self.nations.get_mut(&iso) {
                n.treasury = (n.treasury + net).max(0);
                n.manpower = (n.manpower + mp_gain.max(40)).min(2_500_000);
                if n.belligerence > 0 {
                    n.belligerence = (n.belligerence - 1).max(0);
                }
            }
        }

        // Crecimiento orgánico de población y PIB por estado
        for p in &mut self.provinces {
            p.population = (p.population as f64 * 1.0012).round() as i64;
            let bld_boost = 1.0015 + (p.buildings as f64) * 0.0018;
            p.gdp_md = ((p.gdp_md as f64) * bld_boost).round() as i64;
        }

        if self.map_mode == 4 {
            self.palette_dirty = true;
        }
        true
    }

    pub fn has_claim(&self, nation_iso: &str, prov_id: u32) -> bool {
        self.claims
            .get(nation_iso)
            .map(|list| list.contains(&prov_id))
            .unwrap_or(false)
    }

    pub fn has_claim_on_nation(&self, attacker_iso: &str, defender_iso: &str) -> bool {
        let Some(list) = self.claims.get(attacker_iso) else {
            return false;
        };
        list.iter().any(|&pid| {
            self.province_by_id(pid)
                .map(|p| p.owner_iso == defender_iso)
                .unwrap_or(false)
        })
    }

    pub fn active_fabrication_for(&self, nation_iso: &str, prov_id: u32) -> Option<&ClaimFabrication> {
        self.claim_fabrications
            .iter()
            .find(|c| c.nation_iso == nation_iso && c.prov_id == prov_id)
    }

    /// Inicia la recolección de pruebas reales/falsas para reclamar un territorio extranjero.
    /// Tarda días en completarse (20 días si es fronterizo, 30 días si es lejano).
    pub fn start_claim_fabrication(&mut self, nation_iso: &str, prov_id: u32) -> Result<u32, String> {
        let Some(prov) = self.province_by_id(prov_id).cloned() else {
            return Err("Estado inexistente.".to_string());
        };
        if prov.owner_iso == nation_iso {
            return Err("Este territorio ya te pertenece.".to_string());
        }
        if self.has_claim(nation_iso, prov_id) {
            return Err("Este territorio ya está en reclamación.".to_string());
        }
        if let Some(existing) = self.active_fabrication_for(nation_iso, prov_id) {
            return Err(format!(
                "Ya estás reuniendo pruebas ({} días restantes).",
                existing.days_remaining
            ));
        }

        let is_bordering = prov.neighbors.iter().any(|&nid| {
            self.province_by_id(nid)
                .map(|np| np.owner_iso == nation_iso)
                .unwrap_or(false)
        });
        let total_days = if is_bordering { 20 } else { 30 };

        self.claim_fabrications.push(ClaimFabrication {
            nation_iso: nation_iso.to_string(),
            prov_id,
            target_iso: prov.owner_iso.clone(),
            days_remaining: total_days,
            total_days,
        });

        if nation_iso == self.player_iso {
            self.last_military_notice = format!(
                "Reuniendo pruebas sobre {} ({} días).",
                prov.name, total_days
            );
        }
        Ok(total_days)
    }

    fn advance_claim_fabrications_one_day(&mut self) {
        if self.claim_fabrications.is_empty() {
            return;
        }
        let items = std::mem::take(&mut self.claim_fabrications);
        let mut remaining = Vec::with_capacity(items.len());
        let mut completed = Vec::new();

        for mut fab in items {
            if fab.days_remaining <= 1 {
                completed.push(fab);
            } else {
                fab.days_remaining -= 1;
                remaining.push(fab);
            }
        }
        self.claim_fabrications = remaining;

        for fab in completed {
            let still_foreign = self
                .province_by_id(fab.prov_id)
                .map(|p| p.owner_iso != fab.nation_iso)
                .unwrap_or(false);
            if still_foreign {
                let entry = self.claims.entry(fab.nation_iso.clone()).or_default();
                if !entry.contains(&fab.prov_id) {
                    entry.push(fab.prov_id);
                }
                if fab.nation_iso == self.player_iso {
                    let pname = self
                        .province_by_id(fab.prov_id)
                        .map(|p| p.name.clone())
                        .unwrap_or_else(|| "territorio".to_string());
                    self.last_military_notice = format!(
                        "¡Reclamación lista sobre {}! Guerra: +5 belic. | Toma: +20 belic.",
                        pname
                    );
                }
            }
        }
    }

    pub fn battle_at_province(&self, prov_id: u32) -> Option<&ActiveBattle> {
        self.active_battles.iter().find(|b| b.prov_id == prov_id)
    }

    fn advance_march_orders_one_day(&mut self) {
        if self.march_orders.is_empty() {
            return;
        }
        let orders = std::mem::take(&mut self.march_orders);
        let mut remaining = Vec::with_capacity(orders.len());

        for mut order in orders {
            if order.battalions == 0 || order.step_idx + 1 >= order.path.len() {
                continue;
            }
            order.progress_days += 1.0;
            let mut finished = false;

            while order.progress_days >= order.days_per_hop && order.step_idx + 1 < order.path.len() {
                order.progress_days -= order.days_per_hop;
                order.step_idx += 1;
                let cur_id = order.path[order.step_idx];
                let is_final = order.step_idx + 1 >= order.path.len();

                let Some(cur_prov) = self.province_by_id(cur_id).cloned() else {
                    finished = true;
                    break;
                };

                if cur_prov.owner_iso == order.owner_iso {
                    if is_final {
                        self.merge_battalions_into_province(cur_id, order.battalions, order.morale);
                        if order.owner_iso == self.player_iso {
                            self.last_military_notice = if order.is_retreat {
                                format!(
                                    "{} bat. completaron retirada a {} (Moral {:.0}%).",
                                    order.battalions, cur_prov.name, order.morale
                                )
                            } else {
                                format!(
                                    "{} batallón(es) llegaron a {}.",
                                    order.battalions, cur_prov.name
                                )
                            };
                        }
                        finished = true;
                        break;
                    } else if let Some(next_p) = self.province_by_id(order.path[order.step_idx + 1]) {
                        let mult = if order.is_retreat { 0.75 } else { 1.0 };
                        order.days_per_hop = hop_days_for_terrain(&next_p.terrain) * mult;
                    }
                } else {
                    if order.is_retreat {
                        // Una columna en retirada evita entrar en provincias hostiles nuevas;
                        // intenta volver a su provincia propia anterior, o es capturada si está rodeada/desmoralizada.
                        let mut fell_back = false;
                        if let Some(prev_id) = order.step_idx.checked_sub(1).and_then(|i| order.path.get(i).copied()) {
                            let prev_owned = self
                                .province_by_id(prev_id)
                                .map(|p| p.owner_iso == order.owner_iso)
                                .unwrap_or(false);
                            if prev_owned {
                                self.merge_battalions_into_province(prev_id, order.battalions, order.morale);
                                fell_back = true;
                            }
                        }
                        if !fell_back && order.owner_iso == self.player_iso {
                            self.last_military_notice = format!(
                                "¡{} bat. en retirada fueron capturados y eliminados al quedar rodeados!",
                                order.battalions
                            );
                        }
                        finished = true;
                        break;
                    }

                    let friendly_pass = self.are_allied(&order.owner_iso, &cur_prov.owner_iso)
                        || self.has_territorial_pass(&order.owner_iso, &cur_prov.owner_iso);
                    if friendly_pass {
                        if is_final {
                            if let Some(prev_id) = order.step_idx.checked_sub(1).and_then(|i| order.path.get(i).copied()) {
                                let prev_owned = self
                                    .province_by_id(prev_id)
                                    .map(|p| p.owner_iso == order.owner_iso)
                                    .unwrap_or(false);
                                if prev_owned {
                                    self.merge_battalions_into_province(prev_id, order.battalions, order.morale);
                                }
                            }
                            if order.owner_iso == self.player_iso {
                                self.last_military_notice = format!(
                                    "Paso respetado por pacto territorial en {}.",
                                    cur_prov.name
                                );
                            }
                            finished = true;
                            break;
                        }
                        if let Some(next_p) = self.province_by_id(order.path[order.step_idx + 1]) {
                            order.days_per_hop = hop_days_for_terrain(&next_p.terrain);
                        }
                        continue;
                    }

                    // Si no hay guerra declarada ni permiso de paso, no invadir automáticamente:
                    // regresar a la provincia anterior y avisar al jugador.
                    if !self.is_at_war_with(&order.owner_iso, &cur_prov.owner_iso) {
                        if let Some(prev_id) = order.step_idx.checked_sub(1).and_then(|i| order.path.get(i).copied()) {
                            let prev_owned = self
                                .province_by_id(prev_id)
                                .map(|p| p.owner_iso == order.owner_iso)
                                .unwrap_or(false);
                            if prev_owned {
                                self.merge_battalions_into_province(prev_id, order.battalions, order.morale);
                            }
                        }
                        if order.owner_iso == self.player_iso {
                            self.last_military_notice = format!(
                                "Frontera cerrada en {}. Pide pase territorial o declara la guerra.",
                                cur_prov.name
                            );
                        }
                        finished = true;
                        break;
                    }

                    let origin_id = order
                        .step_idx
                        .checked_sub(1)
                        .and_then(|i| order.path.get(i).copied())
                        .unwrap_or(cur_id);
                    let engaged = self.engage_battalion_entry(
                        &order.owner_iso,
                        origin_id,
                        cur_id,
                        order.battalions,
                        order.morale,
                    );
                    if engaged {
                        // La columna entró en combate de varios días o capturó la provincia sin defensa.
                        finished = true;
                        break;
                    }
                    if is_final {
                        self.merge_battalions_into_province(cur_id, order.battalions, order.morale);
                        finished = true;
                        break;
                    } else if let Some(next_p) = self.province_by_id(order.path[order.step_idx + 1]) {
                        order.days_per_hop = hop_days_for_terrain(&next_p.terrain);
                    }
                }
            }

            if !finished && order.battalions > 0 && order.step_idx + 1 < order.path.len() {
                remaining.push(order);
            }
        }

        self.march_orders.extend(remaining);
    }

    pub fn are_allied(&self, a: &str, b: &str) -> bool {
        self.nations
            .get(a)
            .and_then(|n| n.relations.get(b))
            .map(|r| r.allied && !r.at_war)
            .unwrap_or(false)
    }

    pub fn has_territorial_pass(&self, a: &str, b: &str) -> bool {
        self.nations
            .get(a)
            .and_then(|n| n.relations.get(b))
            .map(|r| (r.military_access || r.allied) && !r.at_war)
            .unwrap_or(false)
    }

    pub fn is_at_war_with(&self, a: &str, b: &str) -> bool {
        self.nations
            .get(a)
            .and_then(|n| n.relations.get(b))
            .map(|r| r.at_war)
            .unwrap_or(false)
    }

    /// Conquista una provincia, actualiza belicosidad (+20 si está en reclamación, +80 si no)
    /// y dispara comprobación de capitulación. Devuelve los puntos de belicosidad sumados.
    fn apply_province_conquest(&mut self, winner_iso: &str, prov_id: u32) -> i32 {
        let Some(prev_owner) = self.province_by_id(prov_id).map(|p| p.owner_iso.clone()) else {
            return 0;
        };
        if prev_owner == winner_iso {
            return 0;
        }
        let had_claim = self.has_claim(winner_iso, prov_id);
        let bell_gain = if had_claim { 20 } else { 80 };
        if had_claim {
            if let Some(list) = self.claims.get_mut(winner_iso) {
                list.retain(|&id| id != prov_id);
            }
        }
        if let Some(n) = self.nations.get_mut(winner_iso) {
            n.belligerence += bell_gain;
        }
        if let Some(d) = self.province_by_id_mut(prov_id) {
            d.owner_iso = winner_iso.to_string();
        }
        self.palette_dirty = true;
        self.check_capitulation(&prev_owner, winner_iso);
        bell_gain
    }

    /// Inicia o refuerza un combate real de varios días en `dst_id`.
    /// Si la provincia no tiene guarnición, se ocupa de inmediato; si tiene una guarnición
    /// desmoralizada con 1 solo batallón (<= 18% moral), se captura y borra del mapa.
    /// Devuelve `true` si la marcha queda consumida (ocupación o combate iniciado).
    fn engage_battalion_entry(
        &mut self,
        attacker_iso: &str,
        origin_prov_id: u32,
        dst_id: u32,
        sent: u32,
        attacker_morale: f32,
    ) -> bool {
        let Some(dst) = self.province_by_id(dst_id).cloned() else {
            return true;
        };

        if let Some(existing) = self.active_battles.iter_mut().find(|b| b.prov_id == dst_id) {
            if existing.attacker_iso == attacker_iso {
                let total = existing.attacker_battalions + sent;
                existing.attacker_morale = ((existing.attacker_morale
                    * (existing.attacker_battalions as f32)
                    + attacker_morale * (sent as f32))
                    / (total.max(1) as f32))
                    .clamp(0.0, 100.0);
                existing.attacker_battalions = total;
                existing.attacker_initial_bats += sent;
                existing.attacker_strength += sent as f32;
                return true;
            } else if existing.defender_iso == attacker_iso {
                let total = existing.defender_battalions + sent;
                existing.defender_morale = ((existing.defender_morale
                    * (existing.defender_battalions as f32)
                    + attacker_morale * (sent as f32))
                    / (total.max(1) as f32))
                    .clamp(0.0, 100.0);
                existing.defender_battalions = total;
                existing.defender_initial_bats += sent;
                existing.defender_strength += sent as f32;
                return true;
            }
        }

        if dst.battalions == 0 {
            let bell_gain = self.apply_province_conquest(attacker_iso, dst_id);
            self.merge_battalions_into_province(dst_id, sent, attacker_morale);
            if attacker_iso == self.player_iso {
                self.last_military_notice = format!(
                    "¡{} ocupada (+{} belic.)!",
                    dst.name, bell_gain
                );
            }
            return true;
        }

        // Captura inmediata si el batallón sorprendido está con moral crítica (<= 18%) y pocas tropas
        if dst.battalions <= 1 && dst.morale <= 18.0 && attacker_morale >= 40.0 {
            if let Some(d) = self.province_by_id_mut(dst_id) {
                d.battalions = 0;
                d.morale = 100.0;
            }
            let bell_gain = self.apply_province_conquest(attacker_iso, dst_id);
            self.merge_battalions_into_province(dst_id, sent, (attacker_morale + 4.0).min(100.0));
            if let Some(n) = self.nations.get_mut(attacker_iso) {
                n.treasury += 25;
            }
            if attacker_iso == self.player_iso || dst.owner_iso == self.player_iso {
                self.last_military_notice = format!(
                    "¡Batallón capturado por baja moral en {} y borrado del mapa (+{} belic.)!",
                    dst.name, bell_gain
                );
            }
            return true;
        }

        let def_bats = dst.battalions;
        let def_morale = dst.morale;
        let defender_iso = dst.owner_iso.clone();
        if let Some(d) = self.province_by_id_mut(dst_id) {
            d.battalions = 0;
            d.morale = 100.0;
        }

        let battle_id = self.next_battle_id;
        self.next_battle_id += 1;
        self.active_battles.push(ActiveBattle {
            id: battle_id,
            prov_id: dst_id,
            attacker_iso: attacker_iso.to_string(),
            defender_iso,
            attacker_origin_prov_id: origin_prov_id,
            attacker_initial_bats: sent,
            attacker_battalions: sent,
            attacker_strength: sent as f32,
            attacker_morale: attacker_morale.clamp(0.0, 100.0),
            defender_initial_bats: def_bats,
            defender_battalions: def_bats,
            defender_strength: def_bats as f32,
            defender_morale: def_morale.clamp(0.0, 100.0),
            days_elapsed: 0,
            terrain: dst.terrain.clone(),
        });

        if attacker_iso == self.player_iso || dst.owner_iso == self.player_iso {
            self.last_military_notice = format!(
                "Combate iniciado en {} ({} vs {} bat.).",
                dst.name, sent, def_bats
            );
        }
        true
    }

    fn tactical_roll(battle_id: u32, sim_day: u32, salt: u64) -> f32 {
        let mut x = (battle_id as u64)
            .wrapping_mul(6364136223846793005)
            .wrapping_add((sim_day as u64).wrapping_mul(1442695040888963407))
            .wrapping_add(salt.wrapping_mul(2685821657736338717));
        x ^= x >> 30;
        x = x.wrapping_mul(0xbf58476d1ce4e5b9);
        x ^= x >> 27;
        let unit = ((x & 0xFFFF) as f32) / 65535.0;
        0.70 + unit * 0.65
    }

    fn morale_combat_factor(morale: f32) -> f32 {
        0.35 + 0.65 * (morale / 100.0).clamp(0.0, 1.0)
    }

    fn morale_vulnerability(morale: f32) -> f32 {
        1.0 + (1.0 - (morale / 100.0).clamp(0.0, 1.0)) * 0.45
    }

    fn recover_garrison_morale_one_day(&mut self) {
        let busy_provs: HashSet<u32> = self.active_battles.iter().map(|b| b.prov_id).collect();
        let capitals: HashSet<u32> = self
            .nations
            .values()
            .filter_map(|n| n.capital_prov_id)
            .collect();
        for p in &mut self.provinces {
            if p.battalions > 0 && p.morale < 100.0 && !busy_provs.contains(&p.id) {
                let bonus = if capitals.contains(&p.id) || p.buildings > 0 {
                    3.2
                } else {
                    2.0
                };
                p.morale = (p.morale + bonus).min(100.0);
            }
        }
    }

    /// Avanza 1 día todos los combates activos:
    /// - Aplica ventajas porcentuales del terreno en ataque y defensa.
    /// - Escala rendimiento y bajas según la moral de cada bando.
    /// - Si un batallón derrotado queda con baja moral o bajas tropas, puede ser capturado
    ///   y eliminado definitivamente del mapa; en caso contrario se retira a una zona segura.
    fn advance_battles_one_day(&mut self) {
        if self.active_battles.is_empty() {
            return;
        }
        let battles = std::mem::take(&mut self.active_battles);
        let mut ongoing = Vec::with_capacity(battles.len());
        let mut resolved: Vec<(ActiveBattle, bool)> = Vec::new();

        for mut b in battles {
            b.days_elapsed += 1;

            let tmod = terrain_modifiers(&b.terrain);
            let terrain_atk_mult = (1.0 + (tmod.attack_mod_pct as f32) / 100.0).max(0.45);
            let terrain_def_mult = (1.0 + (tmod.defense_mod_pct as f32) / 100.0).max(0.55);

            let fort_bonus = self
                .province_by_id(b.prov_id)
                .map(|p| 1.0 + (p.defense_bonus as f32) * 0.08)
                .unwrap_or(1.0);
            let atk_trait = if self
                .nations
                .get(&b.attacker_iso)
                .map(|n| n.trait_id == "marshal")
                .unwrap_or(false)
            {
                1.18
            } else {
                1.0
            };
            let def_trait = if self
                .nations
                .get(&b.defender_iso)
                .map(|n| n.trait_id == "marshal")
                .unwrap_or(false)
            {
                1.15
            } else {
                1.0
            };

            let atk_roll = Self::tactical_roll(b.id, self.sim_day, 1);
            let def_roll = Self::tactical_roll(b.id, self.sim_day, 2);

            let total_scale = 0.22 * (2.0 / (b.attacker_strength + b.defender_strength).sqrt().max(1.5));
            let dmg_to_def = (b.attacker_strength.max(0.4)
                * terrain_atk_mult
                * atk_trait
                * Self::morale_combat_factor(b.attacker_morale)
                * atk_roll)
                * total_scale
                * Self::morale_vulnerability(b.defender_morale);
            let dmg_to_atk = (b.defender_strength.max(0.4)
                * terrain_def_mult
                * fort_bonus
                * def_trait
                * Self::morale_combat_factor(b.defender_morale)
                * def_roll)
                * total_scale
                * Self::morale_vulnerability(b.attacker_morale);

            let def_loss_ratio = dmg_to_def / b.defender_strength.max(0.5);
            let atk_loss_ratio = dmg_to_atk / b.attacker_strength.max(0.5);

            b.defender_strength = (b.defender_strength - dmg_to_def).max(0.0);
            b.attacker_strength = (b.attacker_strength - dmg_to_atk).max(0.0);

            b.defender_morale = (b.defender_morale - (2.2 + def_loss_ratio * 24.0)).clamp(0.0, 100.0);
            b.attacker_morale = (b.attacker_morale - (2.2 + atk_loss_ratio * 24.0)).clamp(0.0, 100.0);

            b.defender_battalions = (b.defender_strength.ceil() as u32).min(b.defender_battalions);
            b.attacker_battalions = (b.attacker_strength.ceil() as u32).min(b.attacker_battalions);

            let def_break_threshold = (b.defender_initial_bats as f32 * 0.34).max(0.35);
            let atk_break_threshold = (b.attacker_initial_bats as f32 * 0.34).max(0.35);

            let defender_collapsed = b.defender_strength <= 0.05
                || (b.days_elapsed >= 2 && b.defender_morale <= 15.0)
                || (b.days_elapsed >= 3 && b.defender_strength <= def_break_threshold);
            let attacker_collapsed = b.attacker_strength <= 0.05
                || (b.days_elapsed >= 2 && b.attacker_morale <= 15.0)
                || (b.days_elapsed >= 3 && b.attacker_strength <= atk_break_threshold);

            if defender_collapsed && !attacker_collapsed {
                resolved.push((b, true));
            } else if attacker_collapsed {
                resolved.push((b, false));
            } else {
                ongoing.push(b);
            }
        }

        self.active_battles = ongoing;

        for (b, attacker_won) in resolved {
            let prov_name = self
                .province_by_id(b.prov_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| "Estado".to_string());

            if attacker_won {
                let defeated_morale = (b.defender_morale - 22.0).clamp(0.0, 100.0);
                let winner_morale = (b.attacker_morale + 6.0).clamp(10.0, 100.0);
                let raw_survivors = if b.defender_strength <= 0.15 {
                    0
                } else {
                    let cap_loss = b.defender_initial_bats.saturating_sub(1);
                    (b.defender_strength.round() as u32)
                        .max(1)
                        .min(cap_loss.max(if b.defender_initial_bats == 1 { 1 } else { 0 }))
                };
                // Si el derrotado tiene baja moral o pocas tropas + moral deteriorada, es capturado y borrado del mapa
                let captured = raw_survivors == 0
                    || defeated_morale <= 25.0
                    || (raw_survivors <= 1 && defeated_morale <= 42.0);
                let mut def_survivors = if captured { 0 } else { raw_survivors };
                let atk_survivors = (b.attacker_strength.ceil() as u32).clamp(1, b.attacker_initial_bats);

                self.apply_province_conquest(&b.attacker_iso, b.prov_id);
                self.merge_battalions_into_province(b.prov_id, atk_survivors, winner_morale);

                let mut actually_captured = captured;
                if def_survivors > 0 {
                    if !self.dispatch_retreat(&b.defender_iso, b.prov_id, def_survivors, defeated_morale) {
                        def_survivors = 0;
                        actually_captured = true;
                    }
                }
                if actually_captured {
                    if let Some(n) = self.nations.get_mut(&b.attacker_iso) {
                        n.treasury += (b.defender_initial_bats as i32) * 20;
                    }
                }

                if b.attacker_iso == self.player_iso || b.defender_iso == self.player_iso {
                    self.last_military_notice = if actually_captured {
                        format!(
                            "¡Victoria en {} ({}d)! Guarnición derrotada capturada y eliminada del mapa.",
                            prov_name, b.days_elapsed
                        )
                    } else {
                        format!(
                            "¡Victoria atacante en {} ({}d)! ({} bat. ocupan; {} bat. se retiran con {:.0}% moral).",
                            prov_name, b.days_elapsed, atk_survivors, def_survivors, defeated_morale
                        )
                    };
                }
            } else {
                let defeated_morale = (b.attacker_morale - 22.0).clamp(0.0, 100.0);
                let winner_morale = (b.defender_morale + 6.0).clamp(10.0, 100.0);
                let raw_survivors = if b.attacker_strength <= 0.15 {
                    0
                } else {
                    let cap_loss = b.attacker_initial_bats.saturating_sub(1);
                    (b.attacker_strength.round() as u32)
                        .max(1)
                        .min(cap_loss.max(if b.attacker_initial_bats == 1 { 1 } else { 0 }))
                };
                let captured = raw_survivors == 0
                    || defeated_morale <= 25.0
                    || (raw_survivors <= 1 && defeated_morale <= 42.0);
                let mut atk_survivors = if captured { 0 } else { raw_survivors };
                let def_survivors = (b.defender_strength.ceil() as u32).clamp(1, b.defender_initial_bats);

                self.merge_battalions_into_province(b.prov_id, def_survivors, winner_morale);

                let mut actually_captured = captured;
                if atk_survivors > 0 {
                    if !self.dispatch_retreat_from_origin(
                        &b.attacker_iso,
                        b.prov_id,
                        b.attacker_origin_prov_id,
                        atk_survivors,
                        defeated_morale,
                    ) {
                        atk_survivors = 0;
                        actually_captured = true;
                    }
                }
                if actually_captured {
                    if let Some(n) = self.nations.get_mut(&b.defender_iso) {
                        n.treasury += (b.attacker_initial_bats as i32) * 20;
                    }
                }

                if b.attacker_iso == self.player_iso || b.defender_iso == self.player_iso {
                    self.last_military_notice = if actually_captured {
                        format!(
                            "Defensa victoriosa en {} ({}d). Atacantes derrotados capturados y eliminados.",
                            prov_name, b.days_elapsed
                        )
                    } else {
                        format!(
                            "Defensa victoriosa en {} ({}d). {} bat. atacantes se retiran ({:.0}% moral).",
                            prov_name, b.days_elapsed, atk_survivors, defeated_morale
                        )
                    };
                }
            }
        }
    }

    fn dispatch_retreat(&mut self, iso: &str, from_prov_id: u32, battalions: u32, morale: f32) -> bool {
        if let Some(path) = self.find_safe_retreat_path(iso, from_prov_id) {
            self.spawn_retreat_order(iso, battalions, morale, path);
            true
        } else {
            false
        }
    }

    fn dispatch_retreat_from_origin(
        &mut self,
        iso: &str,
        battle_prov_id: u32,
        origin_prov_id: u32,
        battalions: u32,
        morale: f32,
    ) -> bool {
        if let Some(mut path) = self.find_safe_retreat_path(iso, origin_prov_id) {
            if path.first().copied() != Some(battle_prov_id) {
                path.insert(0, battle_prov_id);
            }
            self.spawn_retreat_order(iso, battalions, morale, path);
            true
        } else if self
            .province_by_id(origin_prov_id)
            .map(|p| p.owner_iso == iso)
            .unwrap_or(false)
        {
            self.spawn_retreat_order(iso, battalions, morale, vec![battle_prov_id, origin_prov_id]);
            true
        } else {
            false
        }
    }

    fn spawn_retreat_order(&mut self, iso: &str, battalions: u32, morale: f32, path: Vec<u32>) {
        if path.len() < 2 || battalions == 0 {
            return;
        }
        let next_terrain = self
            .province_by_id(path[1])
            .map(|p| p.terrain.as_str())
            .unwrap_or("llanura");
        let days_per_hop = hop_days_for_terrain(next_terrain) * 0.75;
        let order_id = self.next_march_id;
        self.next_march_id += 1;
        self.march_orders.push(MarchOrder {
            id: order_id,
            owner_iso: iso.to_string(),
            battalions,
            morale: morale.clamp(0.0, 100.0),
            path,
            step_idx: 0,
            progress_days: 0.0,
            days_per_hop,
            is_retreat: true,
        });
    }

    /// Busca por BFS una provincia segura de `iso` alejada de los frentes enemigos
    /// (preferiblemente 2 a 4 saltos hacia el interior para que el enemigo tarde en alcanzarlos).
    pub fn find_safe_retreat_path(&self, iso: &str, start_id: u32) -> Option<Vec<u32>> {
        let mut queue: VecDeque<(u32, u32)> = VecDeque::new();
        let mut parent: HashMap<u32, u32> = HashMap::new();
        let mut visited: HashSet<u32> = HashSet::new();
        visited.insert(start_id);
        queue.push_back((start_id, 0));

        let mut best: Option<(u32, i32)> = None;
        let cap_id = self.nations.get(iso).and_then(|n| n.capital_prov_id);

        while let Some((cur_id, dist)) = queue.pop_front() {
            if dist > 0 {
                if let Some(p) = self.province_by_id(cur_id) {
                    if p.owner_iso == iso && self.battle_at_province(cur_id).is_none() {
                        let touches_enemy = p.neighbors.iter().any(|&nid| {
                            self.province_by_id(nid)
                                .map(|np| self.is_at_war_with(iso, &np.owner_iso))
                                .unwrap_or(false)
                        });
                        let mut score = (dist as i32).min(5) * 18;
                        if !touches_enemy {
                            score += 120;
                        }
                        if cap_id == Some(cur_id) {
                            score += 12;
                        }
                        if best.map(|(_, bs)| score > bs).unwrap_or(true) {
                            best = Some((cur_id, score));
                        }
                    }
                }
            }
            if dist >= 5 {
                continue;
            }
            let Some(cur_p) = self.province_by_id(cur_id) else {
                continue;
            };
            for &nid in &cur_p.neighbors {
                if visited.contains(&nid) {
                    continue;
                }
                let Some(np) = self.province_by_id(nid) else {
                    continue;
                };
                if np.owner_iso == iso || self.are_allied(iso, &np.owner_iso) {
                    visited.insert(nid);
                    parent.insert(nid, cur_id);
                    queue.push_back((nid, dist + 1));
                }
            }
        }

        let (goal_id, _) = best?;
        let mut path = vec![goal_id];
        let mut cur = goal_id;
        while let Some(&prev) = parent.get(&cur) {
            path.push(prev);
            cur = prev;
        }
        path.reverse();
        if path.len() >= 2 { Some(path) } else { None }
    }

    /// Comprueba si `loser_iso` agotó sus recursos/fuerzas y capitula ante `winner_iso`.
    pub fn check_capitulation(&mut self, loser_iso: &str, winner_iso: &str) {
        if loser_iso == winner_iso || !self.is_at_war_with(winner_iso, loser_iso) {
            return;
        }
        let remaining_provs = self.nation_province_count(loser_iso);
        let loser_bats = self.nation_battalions(loser_iso);
        let (has_capital, loser_treasury, loser_manpower, loser_name) = self
            .nations
            .get(loser_iso)
            .map(|n| {
                let cap_ok = n
                    .capital_prov_id
                    .and_then(|cid| self.province_by_id(cid))
                    .map(|p| p.owner_iso == loser_iso)
                    .unwrap_or(false);
                (cap_ok, n.treasury, n.manpower, n.short_name.clone())
            })
            .unwrap_or((false, 0, 0, loser_iso.to_string()));

        let start_provs = self
            .nations
            .get(loser_iso)
            .and_then(|n| n.war_start_provinces.get(winner_iso).copied())
            .unwrap_or_else(|| remaining_provs.max(1));

        let exhausted_resources = loser_treasury <= 60 && loser_manpower <= 300;
        let heavy_territorial_loss = remaining_provs * 100 <= start_provs * 45 && loser_bats <= 1;
        let collapsed = remaining_provs == 0
            || (!has_capital && (loser_bats == 0 || exhausted_resources || heavy_territorial_loss))
            || (remaining_provs <= 2 && loser_bats == 0 && loser_treasury < 150);

        if !collapsed {
            return;
        }

        if winner_iso == self.player_iso {
            if self.pending_capitulation.is_none() {
                let claimed_prov_ids: Vec<u32> = self
                    .provinces
                    .iter()
                    .filter(|p| p.owner_iso == loser_iso && self.has_claim(winner_iso, p.id))
                    .map(|p| p.id)
                    .collect();
                let reparations_gold = (loser_treasury.max(120) / 2).clamp(120, 1200);
                self.pending_capitulation = Some(PendingCapitulation {
                    loser_iso: loser_iso.to_string(),
                    loser_name: loser_name.clone(),
                    claimed_prov_ids,
                    total_remaining_provs: remaining_provs,
                    reparations_gold,
                });
                self.is_paused = true;
                self.last_military_notice = format!(
                    "¡{} ha capitulado! Elige qué territorios anexar.",
                    loser_name
                );
            }
        } else {
            // IA vs IA: anexa reclamaciones y firma paz
            let claimed: Vec<u32> = self
                .provinces
                .iter()
                .filter(|p| p.owner_iso == loser_iso && self.has_claim(winner_iso, p.id))
                .map(|p| p.id)
                .collect();
            for pid in claimed {
                self.apply_province_conquest(winner_iso, pid);
            }
            self.end_war_cleanup(winner_iso, loser_iso);
        }
    }

    fn end_war_cleanup(&mut self, a: &str, b: &str) {
        self.set_war_state(a, b, false);
        self.active_battles.retain(|bt| {
            !((bt.attacker_iso == a && bt.defender_iso == b)
                || (bt.attacker_iso == b && bt.defender_iso == a))
        });
        self.palette_dirty = true;
    }

    /// Aplica los términos de paz elegidos por el jugador tras la capitulación enemiga.
    pub fn resolve_capitulation(&mut self, mode: &str) -> String {
        let Some(cap) = self.pending_capitulation.take() else {
            return "No hay capitulación pendiente.".to_string();
        };
        let player = self.player_iso.clone();
        let loser = cap.loser_iso.clone();

        let msg = match mode {
            "annex_all" => {
                let remaining_ids: Vec<u32> = self
                    .provinces
                    .iter()
                    .filter(|p| p.owner_iso == loser)
                    .map(|p| p.id)
                    .collect();
                let mut claimed_cnt = 0i32;
                let mut unclaimed_cnt = 0i32;
                for pid in &remaining_ids {
                    if self.has_claim(&player, *pid) {
                        claimed_cnt += 1;
                    } else {
                        unclaimed_cnt += 1;
                    }
                    self.apply_province_conquest(&player, *pid);
                }
                self.end_war_cleanup(&player, &loser);
                format!(
                    "¡Anexión total de {} ({} estados: +{} belic.)!",
                    cap.loser_name,
                    remaining_ids.len(),
                    claimed_cnt * 20 + unclaimed_cnt * 80
                )
            }
            "annex_claims" => {
                let claimed_ids: Vec<u32> = self
                    .provinces
                    .iter()
                    .filter(|p| p.owner_iso == loser && self.has_claim(&player, p.id))
                    .map(|p| p.id)
                    .collect();
                let cnt = claimed_ids.len();
                for pid in claimed_ids {
                    self.apply_province_conquest(&player, pid);
                }
                if let Some(n) = self.nations.get_mut(&player) {
                    n.treasury += cap.reparations_gold;
                }
                self.end_war_cleanup(&player, &loser);
                format!(
                    "Paz con {}: {} territorios en reclamación anexados (+{} belic.) y +{} Oro.",
                    cap.loser_name,
                    cnt,
                    cnt * 20,
                    cap.reparations_gold
                )
            }
            _ => {
                if let Some(n) = self.nations.get_mut(&player) {
                    n.treasury += cap.reparations_gold;
                }
                self.end_war_cleanup(&player, &loser);
                format!(
                    "Paz firmada con {} (+{} Oro en reparaciones, 0 belicosidad extra).",
                    cap.loser_name, cap.reparations_gold
                )
            }
        };

        self.last_military_notice = msg.clone();
        self.palette_dirty = true;
        msg
    }

    pub fn recruit_in_province(&mut self, iso: &str, prov_id: u32, unit_id: &str) -> bool {
        let Some(unit) = self.units.get(unit_id).cloned() else {
            return false;
        };
        if self.province_by_id(prov_id).map(|p| p.owner_iso == iso) != Some(true) {
            return false;
        }
        let Some(nation) = self.nations.get_mut(iso) else {
            return false;
        };
        if nation.treasury < unit.cost_gold || nation.manpower < unit.cost_manpower {
            return false;
        }
        nation.treasury -= unit.cost_gold;
        nation.manpower -= unit.cost_manpower;
        self.merge_battalions_into_province(prov_id, 1, 100.0);
        true
    }

    pub fn build_in_province(&mut self, iso: &str, prov_id: u32, building_id: &str) -> bool {
        let Some(bld) = self.buildings.get(building_id).cloned() else {
            return false;
        };
        if self.province_by_id(prov_id).map(|p| p.owner_iso == iso) != Some(true) {
            return false;
        }
        let Some(nation) = self.nations.get_mut(iso) else {
            return false;
        };
        if nation.treasury < bld.cost_gold {
            return false;
        }
        nation.treasury -= bld.cost_gold;
        if let Some(p_mut) = self.province_by_id_mut(prov_id) {
            p_mut.buildings += 1;
            p_mut.base_tax += bld.tax_bonus;
            p_mut.manpower += bld.manpower_bonus;
            p_mut.defense_bonus += bld.defense_bonus;
            p_mut.gdp_md += (bld.tax_bonus as i64) * 320 + 180;
        }
        self.palette_dirty = true;
        true
    }

    pub fn set_territorial_pass(&mut self, a: &str, b: &str, active: bool) {
        if a == b || !self.nations.contains_key(a) || !self.nations.contains_key(b) {
            return;
        }
        if let Some(na) = self.nations.get_mut(a) {
            let r = na.relations.entry(b.to_string()).or_default();
            r.military_access = active;
            if active {
                r.at_war = false;
            }
        }
        if let Some(nb) = self.nations.get_mut(b) {
            let r = nb.relations.entry(a.to_string()).or_default();
            r.military_access = active;
            if active {
                r.at_war = false;
            }
        }
        self.palette_dirty = true;
    }

    pub fn set_pair_alliance(&mut self, a: &str, b: &str, allied: bool) {
        if a == b || !self.nations.contains_key(a) || !self.nations.contains_key(b) {
            return;
        }
        if let Some(na) = self.nations.get_mut(a) {
            let r = na.relations.entry(b.to_string()).or_default();
            r.allied = allied;
            if allied {
                r.at_war = false;
                if r.score < 25 {
                    r.score = 35;
                }
            }
        }
        if let Some(nb) = self.nations.get_mut(b) {
            let r = nb.relations.entry(a.to_string()).or_default();
            r.allied = allied;
            if allied {
                r.at_war = false;
                if r.score < 25 {
                    r.score = 35;
                }
            }
        }
        self.palette_dirty = true;
    }

    pub fn set_war_state(&mut self, a: &str, b: &str, at_war: bool) {
        if a == b {
            return;
        }
        let was_at_war = self.is_at_war_with(a, b);
        if at_war && !was_at_war {
            let a_provs = self.nation_province_count(a);
            let b_provs = self.nation_province_count(b);
            let bell_cost = if self.has_claim_on_nation(a, b) { 5 } else { 10 };
            if let Some(na) = self.nations.get_mut(a) {
                na.belligerence += bell_cost;
                na.war_start_provinces.insert(b.to_string(), a_provs);
            }
            if let Some(nb) = self.nations.get_mut(b) {
                nb.war_start_provinces.insert(a.to_string(), b_provs);
            }
        }

        if let Some(na) = self.nations.get_mut(a) {
            let rel = na.relations.entry(b.to_string()).or_default();
            rel.at_war = at_war;
            if at_war {
                rel.allied = false;
                rel.trade = false;
                rel.military_access = false;
                rel.score = -80;
            }
        }
        if let Some(nb) = self.nations.get_mut(b) {
            let rel = nb.relations.entry(a.to_string()).or_default();
            rel.at_war = at_war;
            if at_war {
                rel.allied = false;
                rel.trade = false;
                rel.military_access = false;
                rel.score = -80;
            }
        }
        self.palette_dirty = true;
    }

    /// Llama a todos los aliados defensivos del jugador para declarar la guerra a `enemy_iso`.
    pub fn call_allies_to_war(&mut self, enemy_iso: &str) -> u32 {
        let player = self.player_iso.clone();
        if enemy_iso == player {
            return 0;
        }
        self.set_war_state(&player, enemy_iso, true);
        let allies: Vec<String> = self
            .nations
            .get(&player)
            .map(|n| {
                n.relations
                    .iter()
                    .filter(|(iso, r)| r.allied && *iso != enemy_iso)
                    .map(|(iso, _)| iso.clone())
                    .collect()
            })
            .unwrap_or_default();

        let count = allies.len() as u32;
        for ally_iso in allies {
            self.set_war_state(&ally_iso, enemy_iso, true);
        }
        count
    }

    pub fn active_allies_summary(&self) -> String {
        let Some(player) = self.nations.get(&self.player_iso) else {
            return "Alianzas activas: Ninguna".to_string();
        };
        let names: Vec<String> = player
            .relations
            .iter()
            .filter(|(_, r)| r.allied && !r.at_war)
            .filter_map(|(iso, _)| self.nations.get(iso).map(|n| n.short_name.clone()))
            .collect();
        if names.is_empty() {
            "Alianzas activas: Ninguna todavía".to_string()
        } else {
            format!("Alianzas activas ({}): {}", names.len(), names.join(", "))
        }
    }

    /// Evalúa si el jugador intenta entrar en territorio extranjero sin guerra ni permiso de paso.
    pub fn request_player_march(
        &mut self,
        src_id: u32,
        dst_id: u32,
        count: Option<u32>,
    ) -> MarchDispatchOutcome {
        let player = self.player_iso.clone();
        let Some(dst) = self.province_by_id(dst_id).cloned() else {
            return MarchDispatchOutcome::Error("Provincia de destino inexistente.".to_string());
        };
        if dst.owner_iso != player
            && !self.are_allied(&player, &dst.owner_iso)
            && !self.has_territorial_pass(&player, &dst.owner_iso)
            && !self.is_at_war_with(&player, &dst.owner_iso)
        {
            let prompt = PendingBorderPrompt {
                origin_prov_id: src_id,
                target_prov_id: dst_id,
                target_iso: dst.owner_iso.clone(),
            };
            self.pending_border_prompt = Some(prompt.clone());
            return MarchDispatchOutcome::NeedsBorderPermission(prompt);
        }

        match self.dispatch_march(&player, src_id, dst_id, count) {
            Ok(sent) => MarchDispatchOutcome::Dispatched(sent),
            Err(e) => MarchDispatchOutcome::Error(e),
        }
    }

    /// Despacha un movimiento real de batallones (`MarchOrder`) desde `src_id` hacia `dst_id`
    /// usando pathfinding A* esférico. No declara guerras automáticamente al jugador.
    pub fn dispatch_march(
        &mut self,
        iso: &str,
        src_id: u32,
        dst_id: u32,
        count: Option<u32>,
    ) -> Result<u32, String> {
        if src_id == dst_id {
            return Err("El destino coincide con el origen.".to_string());
        }
        let Some(src) = self.province_by_id(src_id).cloned() else {
            return Err("Provincia de origen inexistente.".to_string());
        };
        let Some(dst) = self.province_by_id(dst_id).cloned() else {
            return Err("Provincia de destino inexistente.".to_string());
        };
        if src.owner_iso != iso {
            return Err("La provincia de origen no te pertenece.".to_string());
        }
        if src.battalions == 0 {
            return Err("No hay batallones en la provincia de origen.".to_string());
        }

        if dst.owner_iso != iso
            && !self.are_allied(iso, &dst.owner_iso)
            && !self.has_territorial_pass(iso, &dst.owner_iso)
            && !self.is_at_war_with(iso, &dst.owner_iso)
        {
            return Err(format!(
                "El territorio pertenece a {}. Declara la guerra o pide un pacto de pase territorial.",
                dst.owner_iso
            ));
        }

        let sent = count.unwrap_or(src.battalions).clamp(1, src.battalions);
        let path = heavy_ai::astar_shortest_path(self, src_id, dst_id, iso)
            .ok_or_else(|| "Sin ruta terrestre/estratégica al destino.".to_string())?;
        if path.len() < 2 {
            return Err("Ruta demasiado corta.".to_string());
        }

        let next_terrain = self
            .province_by_id(path[1])
            .map(|p| p.terrain.as_str())
            .unwrap_or("llanura");
        let days_per_hop = hop_days_for_terrain(next_terrain);

        let moving_morale = src.morale;
        if let Some(s_mut) = self.province_by_id_mut(src_id) {
            s_mut.battalions -= sent;
            if s_mut.battalions == 0 {
                s_mut.morale = 100.0;
            }
        }

        let order_id = self.next_march_id;
        self.next_march_id += 1;
        self.march_orders.push(MarchOrder {
            id: order_id,
            owner_iso: iso.to_string(),
            battalions: sent,
            morale: moving_morale,
            path,
            step_idx: 0,
            progress_days: 0.0,
            days_per_hop,
            is_retreat: false,
        });

        if iso == self.player_iso {
            self.last_military_notice = format!(
                "{} batallón(es) en marcha hacia {}.",
                sent, dst.name
            );
        }
        Ok(sent)
    }

    pub fn find_player_march_origin_for(&self, target_id: u32) -> Option<(u32, u32)> {
        let target = self.province_by_id(target_id)?;
        let player = &self.player_iso;

        if let Some(origin_id) = self.march_origin_prov_id {
            if origin_id != target_id {
                if let Some(op) = self.province_by_id(origin_id) {
                    if op.owner_iso == *player && op.battalions > 0 {
                        return Some((origin_id, op.battalions));
                    }
                }
            }
        }

        let mut best_neighbor: Option<(u32, u32)> = None;
        for &n_id in &target.neighbors {
            if let Some(np) = self.province_by_id(n_id) {
                if np.owner_iso == *player && np.battalions > 0 {
                    if best_neighbor.map(|(_, d)| np.battalions > d).unwrap_or(true) {
                        best_neighbor = Some((n_id, np.battalions));
                    }
                }
            }
        }
        if let Some((src_id, src_bats)) = best_neighbor {
            let send = if src_bats > 1 { src_bats - 1 } else { 1 };
            return Some((src_id, send));
        }

        let t_dir = lon_lat_to_dir(target.lon, target.lat);
        let mut candidates: Vec<(u32, u32, f32)> = self
            .provinces
            .iter()
            .filter(|p| p.owner_iso == *player && p.id != target_id && p.battalions > 0)
            .map(|p| {
                let d = lon_lat_to_dir(p.lon, p.lat);
                let dot = d[0] * t_dir[0] + d[1] * t_dir[1] + d[2] * t_dir[2];
                (p.id, p.battalions, dot)
            })
            .collect();
        candidates.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));
        candidates.into_iter().next().map(|(id, bats, _)| {
            let send = if bats > 1 { bats - 1 } else { 1 };
            (id, send)
        })
    }

    pub fn player_march_to_selected(&mut self) -> MarchDispatchOutcome {
        let Some(target_id) = self.selected_prov_id else {
            return MarchDispatchOutcome::Error("No hay provincia seleccionada.".to_string());
        };
        let Some((src_id, send)) = self.find_player_march_origin_for(target_id) else {
            return MarchDispatchOutcome::Error("No tienes batallones disponibles para marchar.".to_string());
        };
        let count_opt = if self.march_origin_prov_id == Some(src_id) {
            self.march_origin_prov_id = None;
            None
        } else {
            Some(send)
        };
        self.request_player_march(src_id, target_id, count_opt)
    }

    fn relation_code(&self, iso: &str) -> u8 {
        if iso == self.player_iso {
            return 1;
        }
        if let Some(rel) = self
            .nations
            .get(&self.player_iso)
            .and_then(|n| n.relations.get(iso))
        {
            if rel.at_war {
                return 3;
            }
            if rel.allied {
                return 2;
            }
        }
        0
    }

    /// Recolecta marcadores de batallones estacionados y columnas en marcha para dibujar en el globo 3D.
    pub fn collect_map_markers(&self, day_frac: f32) -> (Vec<BattalionMapMarker>, Vec<MarchMapMarker>) {
        let mut garrisons = Vec::with_capacity(512);
        for p in &self.provinces {
            if p.battalions == 0 {
                continue;
            }
            garrisons.push(BattalionMapMarker {
                prov_id: p.id,
                owner_iso: p.owner_iso.clone(),
                battalions: p.battalions,
                morale: p.morale,
                dir: lon_lat_to_dir(p.lon, p.lat),
                relation: self.relation_code(&p.owner_iso),
                is_march_origin: self.march_origin_prov_id == Some(p.id),
            });
        }
        // Priorizar jugador, guerras, aliados y pilas más grandes
        garrisons.sort_by(|a, b| {
            let rank = |m: &BattalionMapMarker| -> u8 {
                if m.is_march_origin {
                    4
                } else if m.relation == 1 {
                    3
                } else if m.relation == 3 {
                    2
                } else if m.relation == 2 {
                    1
                } else {
                    0
                }
            };
            rank(b)
                .cmp(&rank(a))
                .then_with(|| b.battalions.cmp(&a.battalions))
        });

        let mut marches = Vec::with_capacity(self.march_orders.len());
        for order in &self.march_orders {
            if order.step_idx + 1 >= order.path.len() || order.battalions == 0 {
                continue;
            }
            let Some(p_from) = self.province_by_id(order.path[order.step_idx]) else {
                continue;
            };
            let Some(p_to) = self.province_by_id(order.path[order.step_idx + 1]) else {
                continue;
            };
            let d_from = lon_lat_to_dir(p_from.lon, p_from.lat);
            let d_to = lon_lat_to_dir(p_to.lon, p_to.lat);
            let prog = ((order.progress_days + day_frac) / order.days_per_hop.max(0.5)).clamp(0.0, 1.0);
            let raw = [
                d_from[0] * (1.0 - prog) + d_to[0] * prog,
                d_from[1] * (1.0 - prog) + d_to[1] * prog,
                d_from[2] * (1.0 - prog) + d_to[2] * prog,
            ];
            let len = (raw[0] * raw[0] + raw[1] * raw[1] + raw[2] * raw[2])
                .sqrt()
                .max(1e-6);
            let cur_dir = [raw[0] / len, raw[1] / len, raw[2] / len];
            marches.push(MarchMapMarker {
                owner_iso: order.owner_iso.clone(),
                battalions: order.battalions,
                morale: order.morale,
                from_dir: d_from,
                to_dir: d_to,
                cur_dir,
                progress: prog,
                relation: self.relation_code(&order.owner_iso),
            });
        }
        (garrisons, marches)
    }

    pub fn collect_battle_markers(&self) -> Vec<BattleMapMarker> {
        let mut out = Vec::with_capacity(self.active_battles.len());
        for b in &self.active_battles {
            let Some(p) = self.province_by_id(b.prov_id) else {
                continue;
            };
            out.push(BattleMapMarker {
                prov_id: b.prov_id,
                attacker_iso: b.attacker_iso.clone(),
                defender_iso: b.defender_iso.clone(),
                attacker_battalions: b.attacker_battalions,
                defender_battalions: b.defender_battalions,
                days_elapsed: b.days_elapsed,
                dir: lon_lat_to_dir(p.lon, p.lat),
            });
        }
        out
    }

    /// Recolecta las capitales activas de todos los países para marcarlas con icono sobre el globo 3D.
    pub fn collect_capital_markers(&self) -> Vec<CapitalMapMarker> {
        let mut prov_counts: HashMap<&str, usize> = HashMap::new();
        for p in &self.provinces {
            *prov_counts.entry(p.owner_iso.as_str()).or_insert(0) += 1;
        }
        let mut out = Vec::with_capacity(self.nations.len());
        for nation in self.nations.values() {
            let Some(cid) = nation.capital_prov_id else {
                continue;
            };
            let Some(p) = self.province_by_id(cid) else {
                continue;
            };
            if p.owner_iso != nation.iso {
                continue;
            }
            let pcount = *prov_counts.get(nation.iso.as_str()).unwrap_or(&0);
            if pcount == 0 {
                continue;
            }
            out.push(CapitalMapMarker {
                prov_id: cid,
                owner_iso: nation.iso.clone(),
                name: p.name.clone(),
                dir: lon_lat_to_dir(p.lon, p.lat),
                relation: self.relation_code(&nation.iso),
                prov_count: pcount,
            });
        }
        out.sort_by(|a, b| {
            let rank = |r: u8| -> u8 {
                match r {
                    1 => 4,
                    3 => 3,
                    2 => 2,
                    _ => 1,
                }
            };
            rank(b.relation)
                .cmp(&rank(a.relation))
                .then_with(|| b.prov_count.cmp(&a.prov_count))
                .then_with(|| a.owner_iso.cmp(&b.owner_iso))
        });
        out
    }

    /// Genera una textura RGBA8 128x64 (8,192 estados) para `texelFetch` en OpenGL ES 3.0.
    pub fn build_gpu_palette_rgba(&self) -> Vec<u8> {
        let mut rgba = vec![0u8; 128 * 64 * 4];
        for p in &self.provinces {
            let pid = p.id as usize;
            if pid >= 8192 {
                continue;
            }
            let idx = pid * 4;
            let [r, g, b] = match self.map_mode {
                1 => match p.terrain.as_str() {
                    "andes" => [156, 126, 94],
                    "montana" => [136, 134, 118],
                    "selva" => [52, 124, 68],
                    "desierto" => [204, 178, 124],
                    "costa" => [96, 152, 102],
                    _ => [106, 154, 92],
                },
                2 => {
                    if p.owner_iso == self.player_iso {
                        [54, 164, 104]
                    } else if let Some(rel) = self
                        .nations
                        .get(&self.player_iso)
                        .and_then(|n| n.relations.get(&p.owner_iso))
                    {
                        if rel.at_war {
                            [188, 56, 60]
                        } else if rel.allied {
                            [64, 136, 204]
                        } else if rel.military_access {
                            [72, 170, 178]
                        } else if rel.trade {
                            [208, 172, 68]
                        } else {
                            [112, 120, 132]
                        }
                    } else {
                        [112, 120, 132]
                    }
                }
                3 => {
                    let t = ((p.base_tax * 10 + p.buildings as i32 * 22) as f32 / 220.0).clamp(0.0, 1.0);
                    [
                        (64.0 + 72.0 * t) as u8,
                        (104.0 + 96.0 * t) as u8,
                        (152.0 - 68.0 * t) as u8,
                    ]
                }
                // Modo 4: Mapa de calor de PIB estatal (azul pizarra -> esmeralda -> dorado)
                4 => {
                    let t = (((p.gdp_md.max(10) as f32).log10() - 1.5) / 4.5).clamp(0.0, 1.0);
                    let r_c = (46.0 + 186.0 * (t * t)) as u8;
                    let g_c = (78.0 + 126.0 * t) as u8;
                    let b_c = (118.0 - 62.0 * t) as u8;
                    [r_c, g_c, b_c]
                }
                _ => self
                    .nations
                    .get(&p.owner_iso)
                    .map(|n| n.color)
                    .unwrap_or([120, 128, 120]),
            };
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
        }
        rgba
    }

    /// Calcula las anclas geográficas principales de cada país (agrupación metropolitana)
    /// para dibujar los nombres de países sobre el globo 3D según la distancia de cámara.
    pub fn compute_country_labels(&self) -> Vec<CountryLabel> {
        let mut by_iso: HashMap<&str, Vec<[f32; 3]>> = HashMap::new();
        for p in &self.provinces {
            by_iso
                .entry(p.owner_iso.as_str())
                .or_default()
                .push(lon_lat_to_dir(p.lon, p.lat));
        }

        let cos_22 = 22.0_f32.to_radians().cos();
        let cos_28 = 28.0_f32.to_radians().cos();
        let mut labels = Vec::with_capacity(by_iso.len());

        for (iso, dirs) in by_iso {
            if dirs.is_empty() {
                continue;
            }
            let Some(nation) = self.nations.get(iso) else {
                continue;
            };

            let mut best_seed = dirs[0];
            let mut best_neighbors = 0usize;
            for &d in &dirs {
                let mut count = 0usize;
                for &other in &dirs {
                    let dot = d[0] * other[0] + d[1] * other[1] + d[2] * other[2];
                    if dot >= cos_22 {
                        count += 1;
                    }
                }
                if count > best_neighbors {
                    best_neighbors = count;
                    best_seed = d;
                }
            }

            let mut sum = [0.0f32; 3];
            let mut cluster_dirs = Vec::new();
            for &d in &dirs {
                let dot = d[0] * best_seed[0] + d[1] * best_seed[1] + d[2] * best_seed[2];
                if dot >= cos_28 {
                    sum[0] += d[0];
                    sum[1] += d[1];
                    sum[2] += d[2];
                    cluster_dirs.push(d);
                }
            }
            if cluster_dirs.is_empty() {
                sum = best_seed;
                cluster_dirs.push(best_seed);
            }
            let len = (sum[0] * sum[0] + sum[1] * sum[1] + sum[2] * sum[2])
                .sqrt()
                .max(1e-6);
            let anchor_dir = [sum[0] / len, sum[1] / len, sum[2] / len];

            let mut max_ang_deg = 0.0f32;
            for d in cluster_dirs {
                let dot = (d[0] * anchor_dir[0] + d[1] * anchor_dir[1] + d[2] * anchor_dir[2])
                    .clamp(-1.0, 1.0);
                let ang = dot.acos().to_degrees();
                if ang > max_ang_deg {
                    max_ang_deg = ang;
                }
            }
            let spread_deg = (max_ang_deg * 1.8 + 1.8).clamp(1.8, 38.0);
            let display_name = nation.short_name.to_uppercase();

            labels.push(CountryLabel {
                iso: iso.to_string(),
                name: display_name,
                anchor_dir,
                spread_deg,
                prov_count: dirs.len(),
            });
        }

        labels.sort_by(|a, b| {
            let sa = a.prov_count * 10 + (a.spread_deg as usize);
            let sb = b.prov_count * 10 + (b.spread_deg as usize);
            sb.cmp(&sa).then_with(|| a.iso.cmp(&b.iso))
        });
        labels
    }
}

/// Genera un color cartográfico HSL equilibrado y determinista por código ISO.
fn cartographic_country_color(iso: &str) -> [u8; 3] {
    let mut hash: u32 = 2166136261;
    for b in iso.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let hue = ((hash as f32 * 0.6180339887) % 1.0).abs();
    let sat = 0.40 + (((hash >> 8) & 0xFF) as f32 / 255.0) * 0.16;
    let lit = 0.48 + (((hash >> 16) & 0xFF) as f32 / 255.0) * 0.15;
    hsl_to_rgb(hue, sat, lit)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue2rgb = |mut t: f32| -> f32 {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        if t < 1.0 / 6.0 {
            return p + (q - p) * 6.0 * t;
        }
        if t < 0.5 {
            return q;
        }
        if t < 2.0 / 3.0 {
            return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
        }
        p
    };
    let r = (hue2rgb(h + 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = (hue2rgb(h) * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (hue2rgb(h - 1.0 / 3.0) * 255.0).round().clamp(0.0, 255.0) as u8;
    [r, g, b]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_valid_metropolitan_country_labels_and_realistic_hubs() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets");
        let mut reg = AssetRegistry::new();
        reg.load_base_from_dir(assets_dir).unwrap();
        let mut world = WorldState::load_from_assets(&reg).unwrap();
        let labels = world.compute_country_labels();

        assert!(labels.len() > 150, "Debe generar etiquetas para los países del mapa");
        let bra = labels.iter().find(|l| l.iso == "BRA").expect("BRA debe tener etiqueta");
        assert_eq!(bra.name, "BRASIL");
        let norm = (bra.anchor_dir[0].powi(2)
            + bra.anchor_dir[1].powi(2)
            + bra.anchor_dir[2].powi(2))
        .sqrt();
        assert!((norm - 1.0).abs() < 1e-3, "anchor_dir debe ser unitario");

        // Verificar que la IA solo recluta en sus centros estratégicos (<= 3 hubs) y no por todo el país
        let hubs = world.compute_recruitment_hubs("BRA");
        assert!(!hubs.is_empty() && hubs.len() <= 3, "Brasil debe reclutar solo en su capital y hasta 2 hubs urbanos");
        let rural_provs_with_troops = world
            .provinces
            .iter()
            .filter(|p| p.owner_iso == "BRA" && p.battalions > 0 && !hubs.contains(&p.id))
            .count();
        assert_eq!(rural_provs_with_troops, 0, "Provincias rurales no deben iniciar llenas de batallones");

        let cap_id = hubs[0];
        let other_id = world
            .provinces
            .iter()
            .find(|p| p.owner_iso == "BRA" && p.id != cap_id)
            .unwrap()
            .id;
        let sent = world.dispatch_march("BRA", cap_id, other_id, Some(1)).unwrap();
        assert_eq!(sent, 1);
        assert_eq!(world.march_orders.len(), 1);
        for _ in 0..45 {
            world.step_day();
        }
        assert!(world.march_orders.is_empty(), "El batallón debe completar su marcha por el mapa");
        assert!(world.province_by_id(other_id).unwrap().battalions >= 1);
    }

    #[test]
    fn border_crossing_claims_belligerence_multiday_combat_and_retreat_work() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets");
        let mut reg = AssetRegistry::new();
        reg.load_base_from_dir(assets_dir).unwrap();
        let mut world = WorldState::load_from_assets(&reg).unwrap();
        world.start_campaign("BRA", false);

        // Buscar frontera BRA <-> ARG
        let (bra_border_id, arg_border_id) = world
            .provinces
            .iter()
            .find_map(|p| {
                if p.owner_iso == "BRA" {
                    p.neighbors
                        .iter()
                        .copied()
                        .find(|&nid| world.province_by_id(nid).map(|np| np.owner_iso == "ARG").unwrap_or(false))
                        .map(|nid| (p.id, nid))
                } else {
                    None
                }
            })
            .expect("Debe existir frontera entre Brasil y Argentina");

        world.province_by_id_mut(bra_border_id).unwrap().battalions = 4;
        world.province_by_id_mut(arg_border_id).unwrap().battalions = 2;

        // 1) Intentar entrar sin guerra ni pase territorial NO declara guerra automática
        let outcome = world.request_player_march(bra_border_id, arg_border_id, Some(3));
        assert!(matches!(outcome, MarchDispatchOutcome::NeedsBorderPermission(_)));
        assert!(!world.is_at_war_with("BRA", "ARG"));
        assert_eq!(world.nations.get("BRA").unwrap().belligerence, 0);

        // 2) Pedir pase territorial permite cruzar sin guerra
        world.set_territorial_pass("BRA", "ARG", true);
        assert!(world.has_territorial_pass("BRA", "ARG"));
        world.set_territorial_pass("BRA", "ARG", false);

        // 3) Reunir pruebas para reclamación tarda días
        let days = world.start_claim_fabrication("BRA", arg_border_id).unwrap();
        assert!(days >= 15);
        for _ in 0..days {
            world.step_day();
        }
        assert!(world.has_claim("BRA", arg_border_id));

        // 4) Declarar guerra CON reclamación suma +5 de belicosidad (sin reclamación suma +10)
        world.set_war_state("BRA", "ARG", true);
        assert_eq!(world.nations.get("BRA").unwrap().belligerence, 5);
        world.set_war_state("BRA", "URY", true);
        assert_eq!(world.nations.get("BRA").unwrap().belligerence, 15);

        // 5) Combate dura varios días y reduce batallones con retirada a zona segura
        let res = world.request_player_march(bra_border_id, arg_border_id, Some(4));
        assert!(matches!(res, MarchDispatchOutcome::Dispatched(4)));
        for _ in 0..5 {
            world.step_day();
        }
        // Debe haber entrado en batalla (no instantánea en 1 día)
        assert!(world.active_battles.is_empty() || world.active_battles[0].days_elapsed >= 1);
        for _ in 0..20 {
            world.step_day();
        }
        assert!(world.active_battles.is_empty(), "El combate debe resolverse tras varios días");

        // 6) Decaimiento mensual de belicosidad (-1/mes)
        let bell_before = world.nations.get("BRA").unwrap().belligerence;
        for _ in 0..30 {
            world.step_day();
        }
        assert_eq!(world.nations.get("BRA").unwrap().belligerence, (bell_before - 1).max(0));

        // 7) Terrenos, moralidad de batallones, captura/eliminación y marcadores de capitales
        let andes_mod = terrain_modifiers("andes");
        assert!(andes_mod.defense_mod_pct > 0 && andes_mod.attack_mod_pct < 0);
        let capitals = world.collect_capital_markers();
        assert!(capitals.len() > 150, "Cada país activo debe tener marcador de capital");

        world.province_by_id_mut(bra_border_id).unwrap().battalions = 3;
        world.province_by_id_mut(bra_border_id).unwrap().morale = 95.0;
        world.province_by_id_mut(arg_border_id).unwrap().owner_iso = "ARG".to_string();
        world.province_by_id_mut(arg_border_id).unwrap().battalions = 1;
        world.province_by_id_mut(arg_border_id).unwrap().morale = 12.0;
        let cap_res = world.request_player_march(bra_border_id, arg_border_id, Some(3));
        assert!(matches!(cap_res, MarchDispatchOutcome::Dispatched(3)));
        for _ in 0..8 {
            world.step_day();
        }
        assert_eq!(
            world.province_by_id(arg_border_id).unwrap().owner_iso,
            "BRA",
            "Batallón con moral crítica debe ser capturado y borrado del mapa"
        );
    }
}
