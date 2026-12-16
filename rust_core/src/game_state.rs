//! rust_core/src/game_state.rs
//!
//! Propósito y lógica:
//! Estado central de la simulación en Tiempo Real en Rust:
//! - Carga los 4,198 estados reales del planeta (`data/provinces.txt`), sus vecinos
//!   (`data/adjacency.txt`) y los nombres reales de 235 países (`data/world_countries.txt`).
//! - Almacena población civil real y PIB estatal/nacional en tiempo real.
//! - Modela ejércitos en **Batallones** (~800 efectivos por batallón) estacionados en centros
//!   estratégicos y en marcha en tiempo real sobre el mapa (`MarchOrder`), con reclutamiento
//!   realista de la IA limitado a centros logísticos/capitales y topes económicos/demográficos.
//! - Gestiona reloj en tiempo real (Pausa y velocidades x1..x5), liderazgo presidencial,
//!   alianzas defensivas y paleta GPU 128x64 (8,192 estados).

use std::collections::HashMap;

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
    pub buildings: u32,
    pub defense_bonus: i32,
    pub neighbors: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct Relation {
    pub score: i32,
    pub at_war: bool,
    pub allied: bool,
    pub trade: bool,
}

impl Default for Relation {
    fn default() -> Self {
        Self {
            score: 10,
            at_war: false,
            allied: false,
            trade: false,
        }
    }
}

#[derive(Debug, Clone)]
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

#[derive(Debug, Clone)]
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
    pub personality: String,
    pub president_name: String,
    pub party_name: String,
    pub trait_id: String,
    pub trait_label: String,
    pub parliament: ParliamentSeats,
    pub capital_prov_id: Option<u32>,
    pub relations: HashMap<String, Relation>,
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

#[derive(Debug, Clone)]
pub struct MarchOrder {
    pub id: u32,
    pub owner_iso: String,
    pub battalions: u32,
    pub path: Vec<u32>,
    pub step_idx: usize,
    pub progress_days: f32,
    pub days_per_hop: f32,
}

#[derive(Debug, Clone)]
pub struct BattalionMapMarker {
    pub prov_id: u32,
    pub owner_iso: String,
    pub battalions: u32,
    pub dir: [f32; 3],
    /// 0 = neutral, 1 = jugador, 2 = aliado, 3 = en guerra
    pub relation: u8,
    pub is_march_origin: bool,
}

#[derive(Debug, Clone)]
pub struct MarchMapMarker {
    pub owner_iso: String,
    pub battalions: u32,
    pub from_dir: [f32; 3],
    pub to_dir: [f32; 3],
    pub cur_dir: [f32; 3],
    pub progress: f32,
    /// 0 = neutral, 1 = jugador, 2 = aliado, 3 = en guerra
    pub relation: u8,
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
                        personality: "diplomatic_defense".to_string(),
                        president_name: "Gobierno Nacional".to_string(),
                        party_name: "Coalición Cívica".to_string(),
                        trait_id: "reformer".to_string(),
                        trait_label: "Reformista".to_string(),
                        parliament: ParliamentSeats::default(),
                        capital_prov_id: Some(id),
                        relations: HashMap::new(),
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
        garrisoned + marching
    }

    /// Alias mantenido por compatibilidad con módulos previos.
    pub fn nation_divisions(&self, iso: &str) -> u32 {
        self.nation_battalions(iso)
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

    /// Avanza 1 día en tiempo real: progresa marchas de batallones en el mapa y,
    /// cada 30 días, ejecuta economía y crecimiento mensual. Devuelve `true` si inicia mes.
    pub fn step_day(&mut self) -> bool {
        self.sim_day += 1;
        self.advance_march_orders_one_day();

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
                        if let Some(pm) = self.province_by_id_mut(cur_id) {
                            pm.battalions += order.battalions;
                        }
                        if order.owner_iso == self.player_iso {
                            self.last_military_notice = format!(
                                "{} batallón(es) llegaron a {}.",
                                order.battalions, cur_prov.name
                            );
                        }
                        finished = true;
                        break;
                    } else if let Some(next_p) = self.province_by_id(order.path[order.step_idx + 1]) {
                        order.days_per_hop = hop_days_for_terrain(&next_p.terrain);
                    }
                } else {
                    // Paso por territorio extranjero/hostil
                    let allied = self.are_allied(&order.owner_iso, &cur_prov.owner_iso);
                    if allied {
                        if is_final {
                            // No estacionar permanentemente sobre un aliado: detener en la anterior si existe
                            if let Some(prev_id) = order.step_idx.checked_sub(1).and_then(|i| order.path.get(i).copied()) {
                                if let Some(pm) = self.province_by_id_mut(prev_id) {
                                    if pm.owner_iso == order.owner_iso {
                                        pm.battalions += order.battalions;
                                    }
                                }
                            }
                            finished = true;
                            break;
                        }
                        if let Some(next_p) = self.province_by_id(order.path[order.step_idx + 1]) {
                            order.days_per_hop = hop_days_for_terrain(&next_p.terrain);
                        }
                        continue;
                    }

                    self.set_war_state(&order.owner_iso, &cur_prov.owner_iso, true);
                    let survived = self.resolve_battalion_entry(&order.owner_iso, cur_id, order.battalions);
                    if survived == 0 {
                        if order.owner_iso == self.player_iso {
                            self.last_military_notice = format!(
                                "Asalto rechazado en {}.",
                                cur_prov.name
                            );
                        }
                        order.battalions = 0;
                        finished = true;
                        break;
                    }
                    order.battalions = survived;
                    if is_final {
                        if let Some(pm) = self.province_by_id_mut(cur_id) {
                            pm.battalions += order.battalions;
                        }
                        if order.owner_iso == self.player_iso {
                            self.last_military_notice = format!(
                                "¡{} capturada con {} batallón(es)!",
                                cur_prov.name, order.battalions
                            );
                        }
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

        self.march_orders = remaining;
    }

    pub fn are_allied(&self, a: &str, b: &str) -> bool {
        self.nations
            .get(a)
            .and_then(|n| n.relations.get(b))
            .map(|r| r.allied && !r.at_war)
            .unwrap_or(false)
    }

    pub fn is_at_war_with(&self, a: &str, b: &str) -> bool {
        self.nations
            .get(a)
            .and_then(|n| n.relations.get(b))
            .map(|r| r.at_war)
            .unwrap_or(false)
    }

    /// Resuelve la entrada de `sent` batallones de `attacker_iso` en `dst_id`.
    /// Devuelve cuántos batallones atacantes sobreviven (0 si la defensa resiste).
    fn resolve_battalion_entry(&mut self, attacker_iso: &str, dst_id: u32, sent: u32) -> u32 {
        let Some(dst) = self.province_by_id(dst_id).cloned() else {
            return 0;
        };
        if dst.battalions == 0 {
            if let Some(d) = self.province_by_id_mut(dst_id) {
                d.owner_iso = attacker_iso.to_string();
            }
            self.palette_dirty = true;
            return sent;
        }

        let terrain_def_mult = match dst.terrain.as_str() {
            "andes" => 1.45,
            "montana" => 1.30,
            "selva" => 1.25,
            _ => 1.0,
        };
        let atk_trait = if self
            .nations
            .get(attacker_iso)
            .map(|n| n.trait_id == "marshal")
            .unwrap_or(false)
        {
            1.15
        } else {
            1.0
        };
        let def_power = ((dst.battalions as f32) * 1.15 + (dst.defense_bonus as f32) * 0.25)
            * terrain_def_mult;
        let atk_power = (sent as f32) * atk_trait;

        if atk_power > def_power {
            let survivors = ((atk_power - def_power * 0.6).ceil() as u32).clamp(1, sent);
            if let Some(d) = self.province_by_id_mut(dst_id) {
                d.owner_iso = attacker_iso.to_string();
                d.battalions = 0;
            }
            self.palette_dirty = true;
            survivors
        } else {
            let def_left = ((def_power - atk_power * 0.5).ceil() as u32).clamp(1, dst.battalions);
            if let Some(d) = self.province_by_id_mut(dst_id) {
                d.battalions = def_left;
            }
            0
        }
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
        if let Some(p_mut) = self.province_by_id_mut(prov_id) {
            p_mut.battalions += 1;
        }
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
        if let Some(na) = self.nations.get_mut(a) {
            let rel = na.relations.entry(b.to_string()).or_default();
            rel.at_war = at_war;
            if at_war {
                rel.allied = false;
                rel.trade = false;
                rel.score = -80;
            }
        }
        if let Some(nb) = self.nations.get_mut(b) {
            let rel = nb.relations.entry(a.to_string()).or_default();
            rel.at_war = at_war;
            if at_war {
                rel.allied = false;
                rel.trade = false;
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

    /// Despacha un movimiento real de batallones (`MarchOrder`) desde `src_id` hacia `dst_id`
    /// usando pathfinding A* esférico.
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

        let sent = count.unwrap_or(src.battalions).clamp(1, src.battalions);
        let path = heavy_ai::astar_shortest_path(self, src_id, dst_id, iso)
            .ok_or_else(|| "Sin ruta terrestre/estratégica al destino.".to_string())?;
        if path.len() < 2 {
            return Err("Ruta demasiado corta.".to_string());
        }

        if dst.owner_iso != iso && !self.are_allied(iso, &dst.owner_iso) {
            self.set_war_state(iso, &dst.owner_iso, true);
        }

        let next_terrain = self
            .province_by_id(path[1])
            .map(|p| p.terrain.as_str())
            .unwrap_or("llanura");
        let days_per_hop = hop_days_for_terrain(next_terrain);

        if let Some(s_mut) = self.province_by_id_mut(src_id) {
            s_mut.battalions -= sent;
        }

        let order_id = self.next_march_id;
        self.next_march_id += 1;
        self.march_orders.push(MarchOrder {
            id: order_id,
            owner_iso: iso.to_string(),
            battalions: sent,
            path,
            step_idx: 0,
            progress_days: 0.0,
            days_per_hop,
        });

        if iso == self.player_iso {
            self.last_military_notice = format!(
                "{} batallón(es) en marcha hacia {}.",
                sent, dst.name
            );
        }
        Ok(sent)
    }

    pub fn player_march_to_selected(&mut self) -> bool {
        let Some(target_id) = self.selected_prov_id else {
            return false;
        };
        let Some(target) = self.province_by_id(target_id).cloned() else {
            return false;
        };
        let player = self.player_iso.clone();

        // 1) Si el jugador marcó un origen explícito, marchar desde allí
        if let Some(origin_id) = self.march_origin_prov_id.take() {
            if origin_id != target_id {
                if self.dispatch_march(&player, origin_id, target_id, None).is_ok() {
                    return true;
                }
            }
        }

        // 2) Buscar primero una provincia vecina con batallones (priorizando reservas > 1)
        let mut best_neighbor: Option<(u32, u32)> = None;
        for &n_id in &target.neighbors {
            if let Some(np) = self.province_by_id(n_id) {
                if np.owner_iso == player && np.battalions > 0 {
                    if best_neighbor.map(|(_, d)| np.battalions > d).unwrap_or(true) {
                        best_neighbor = Some((n_id, np.battalions));
                    }
                }
            }
        }
        if let Some((src_id, src_bats)) = best_neighbor {
            let send = if src_bats > 1 { src_bats - 1 } else { 1 };
            return self.dispatch_march(&player, src_id, target_id, Some(send)).is_ok();
        }

        // 3) Si no hay vecino inmediato, buscar el batallón propio más cercano por A*
        let t_dir = lon_lat_to_dir(target.lon, target.lat);
        let mut candidates: Vec<(u32, u32, f32)> = self
            .provinces
            .iter()
            .filter(|p| p.owner_iso == player && p.id != target_id && p.battalions > 0)
            .map(|p| {
                let d = lon_lat_to_dir(p.lon, p.lat);
                let dot = d[0] * t_dir[0] + d[1] * t_dir[1] + d[2] * t_dir[2];
                (p.id, p.battalions, dot)
            })
            .collect();
        candidates.sort_by(|a, b| b.2.partial_cmp(&a.2).unwrap_or(std::cmp::Ordering::Equal));

        for (src_id, src_bats, _) in candidates.into_iter().take(6) {
            let send = if src_bats > 1 { src_bats - 1 } else { 1 };
            if self.dispatch_march(&player, src_id, target_id, Some(send)).is_ok() {
                return true;
            }
        }
        false
    }

    pub fn resolve_province_attack(&mut self, src_id: u32, dst_id: u32, sent: u32) -> bool {
        let Some(dst) = self.province_by_id(dst_id).cloned() else {
            return false;
        };
        let Some(src) = self.province_by_id(src_id).cloned() else {
            return false;
        };
        if sent == 0 || src.battalions < sent {
            return false;
        }
        if let Some(s) = self.province_by_id_mut(src_id) {
            s.battalions -= sent;
        }
        let survived = self.resolve_battalion_entry(&src.owner_iso, dst_id, sent);
        if survived > 0 {
            if let Some(d) = self.province_by_id_mut(dst_id) {
                d.battalions = survived;
            }
            if dst.owner_iso != src.owner_iso {
                self.palette_dirty = true;
            }
            true
        } else {
            false
        }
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
                from_dir: d_from,
                to_dir: d_to,
                cur_dir,
                progress: prog,
                relation: self.relation_code(&order.owner_iso),
            });
        }
        (garrisons, marches)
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
}
