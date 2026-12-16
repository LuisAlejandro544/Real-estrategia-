//! rust_core/src/heavy_ai.rs
//!
//! Propósito y lógica:
//! Subsistema de Inteligencia Artificial pesada en Rust.
//! Mientras que `lua/ai_minor.lua` decide tratados diplomáticos y construcción ligera,
//! este módulo asume las tareas computacionalmente intensivas para evitar cualquier lag:
//!   - Pathfinding A* sobre el grafo real de 4,198 provincias usando distancia esférica (Haversine).
//!   - Evaluación de amenaza/oportunidad en fronteras activas durante conflictos.
//!   - Despliegue realista mediante `MarchOrder` desde retaguardia hacia frentes activos.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

use crate::game_state::WorldState;

#[derive(Clone, Copy)]
struct AStarNode {
    prov_id: u32,
    f_cost: f32,
}

impl PartialEq for AStarNode {
    fn eq(&self, other: &Self) -> bool {
        self.prov_id == other.prov_id
    }
}
impl Eq for AStarNode {}

impl Ord for AStarNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f_cost
            .partial_cmp(&self.f_cost)
            .unwrap_or(Ordering::Equal)
    }
}
impl PartialOrd for AStarNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn spherical_heuristic(lon1: f32, lat1: f32, lon2: f32, lat2: f32) -> f32 {
    let dlat = (lat2 - lat1).to_radians();
    let dlon = (lon2 - lon1).to_radians();
    let a = (dlat * 0.5).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon * 0.5).sin().powi(2);
    2.0 * a.sqrt().asin() * 57.29578
}

/// Encuentra la ruta óptima A* entre `start_id` y `goal_id` cruzando territorio propio,
/// aliado, provincias enemigas ya en guerra o el objetivo final.
pub fn astar_shortest_path(
    state: &WorldState,
    start_id: u32,
    goal_id: u32,
    nation_iso: &str,
) -> Option<Vec<u32>> {
    let goal = state.province_by_id(goal_id)?;
    let mut open = BinaryHeap::new();
    let mut g_score: HashMap<u32, f32> = HashMap::new();
    let mut came_from: HashMap<u32, u32> = HashMap::new();

    g_score.insert(start_id, 0.0);
    if let Some(start) = state.province_by_id(start_id) {
        let h = spherical_heuristic(start.lon, start.lat, goal.lon, goal.lat);
        open.push(AStarNode {
            prov_id: start_id,
            f_cost: h,
        });
    }

    while let Some(current) = open.pop() {
        if current.prov_id == goal_id {
            let mut path = vec![goal_id];
            let mut cur = goal_id;
            while let Some(&prev) = came_from.get(&cur) {
                path.push(prev);
                cur = prev;
            }
            path.reverse();
            return Some(path);
        }

        let Some(cur_prov) = state.province_by_id(current.prov_id) else {
            continue;
        };
        let cur_g = *g_score.get(&current.prov_id).unwrap_or(&f32::INFINITY);

        for &n_id in &cur_prov.neighbors {
            let Some(np) = state.province_by_id(n_id) else {
                continue;
            };
            let traversable = np.owner_iso == nation_iso
                || n_id == goal_id
                || state.are_allied(nation_iso, &np.owner_iso)
                || state.has_territorial_pass(nation_iso, &np.owner_iso)
                || state.is_at_war_with(nation_iso, &np.owner_iso);
            if !traversable {
                continue;
            }
            let step_cost = match np.terrain.as_str() {
                "andes" => 2.2,
                "selva" => 1.8,
                "montana" => 1.6,
                _ => 1.0,
            };
            let tentative_g = cur_g + step_cost;
            if tentative_g < *g_score.get(&n_id).unwrap_or(&f32::INFINITY) {
                came_from.insert(n_id, current.prov_id);
                g_score.insert(n_id, tentative_g);
                let h = spherical_heuristic(np.lon, np.lat, goal.lon, goal.lat);
                open.push(AStarNode {
                    prov_id: n_id,
                    f_cost: tentative_g + h,
                });
            }
        }
    }
    None
}

/// Ejecuta la IA militar pesada de Rust para `nation_iso`:
/// recluta refuerzos únicamente en sus centros logísticos si está en guerra,
/// mueve batallones en tiempo real desde la retaguardia hacia el frente y lanza ataques tácticos.
pub fn run_heavy_war_ai(state: &mut WorldState, nation_iso: &str) {
    let enemies: Vec<String> = state
        .nations
        .get(nation_iso)
        .map(|n| {
            n.relations
                .iter()
                .filter(|(_, r)| r.at_war)
                .map(|(k, _)| k.clone())
                .collect()
        })
        .unwrap_or_default();

    if enemies.is_empty() {
        return;
    }

    // Reclutamiento de guerra realista (solo en centros estratégicos y bajo tope nacional)
    let _ = state.ai_recruit_realistic(nation_iso, "infantry");

    let mut best_target: Option<(u32, f32)> = None;
    let mut border_own_ids = Vec::new();

    for p in &state.provinces {
        if p.owner_iso == nation_iso {
            let has_hostile_neighbor = p.neighbors.iter().any(|&nid| {
                state
                    .province_by_id(nid)
                    .map(|np| enemies.contains(&np.owner_iso))
                    .unwrap_or(false)
            });
            if has_hostile_neighbor {
                border_own_ids.push(p.id);
            }
        } else if enemies.contains(&p.owner_iso) {
            let touches_us = p.neighbors.iter().any(|&nid| {
                state
                    .province_by_id(nid)
                    .map(|np| np.owner_iso == nation_iso)
                    .unwrap_or(false)
            });
            if touches_us {
                let effective_def = p.battalions
                    + state
                        .battle_at_province(p.id)
                        .map(|b| b.defender_battalions)
                        .unwrap_or(0);
                let score = (p.base_tax as f32) * 2.0 - (effective_def as f32) * 3.0;
                if best_target.map(|(_, s)| score > s).unwrap_or(true) {
                    best_target = Some((p.id, score));
                }
            }
        }
    }

    // 1) Reforzar el frente desde la retaguardia mediante marchas reales sobre el mapa
    if let Some(&front_id) = border_own_ids.first() {
        let rear_candidates: Vec<(u32, u32)> = state
            .provinces
            .iter()
            .filter(|p| {
                p.owner_iso == nation_iso
                    && p.battalions > 1
                    && !border_own_ids.contains(&p.id)
            })
            .map(|p| (p.id, p.battalions))
            .collect();

        for (rear_id, bats) in rear_candidates.into_iter().take(2) {
            let move_amt = (bats - 1).max(1);
            let _ = state.dispatch_march(nation_iso, rear_id, front_id, Some(move_amt));
        }
    }

    // 2) Despachar ataque táctico en tiempo real si una provincia fronteriza supera al objetivo enemigo
    if let Some((target_id, _)) = best_target {
        let target_bats = state
            .province_by_id(target_id)
            .map(|p| {
                p.battalions
                    + state
                        .battle_at_province(target_id)
                        .map(|b| b.defender_battalions)
                        .unwrap_or(0)
            })
            .unwrap_or(0);
        let attacker = state
            .province_by_id(target_id)
            .and_then(|t| {
                t.neighbors.iter().copied().find(|&nid| {
                    state
                        .province_by_id(nid)
                        .map(|np| np.owner_iso == nation_iso && np.battalions > target_bats)
                        .unwrap_or(false)
                })
            });
        if let Some(src_id) = attacker {
            let sent = state
                .province_by_id(src_id)
                .map(|p| if p.battalions > 1 { p.battalions - 1 } else { 1 })
                .unwrap_or(0);
            if sent > 0 {
                let _ = state.dispatch_march(nation_iso, src_id, target_id, Some(sent));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mod_loader::AssetRegistry;

    #[test]
    fn astar_finds_path_across_real_latam_provinces() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets");
        let mut reg = AssetRegistry::new();
        reg.load_base_from_dir(assets_dir).unwrap();
        let state = WorldState::load_from_assets(&reg).unwrap();

        let bra_provs: Vec<u32> = state
            .provinces
            .iter()
            .filter(|p| p.owner_iso == "BRA")
            .map(|p| p.id)
            .collect();
        assert!(bra_provs.len() >= 20);
        let start = bra_provs[0];
        let goal = bra_provs[bra_provs.len() / 2];
        let path = astar_shortest_path(&state, start, goal, "BRA");
        assert!(path.is_some(), "A* debe encontrar ruta interna en Brasil");
    }
}
