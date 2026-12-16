//! rust_core/src/map_glb.rs
//!
//! Propósito y lógica:
//! Cargador real del archivo binario glTF 2.0 (`world_map.glb`) generado por Blender.
//! Extrae las mallas:
//!   - `Ocean_Globe` (o `Icosphere`): esfera oceánica
//!   - `Latam_Provinces_Detailed`: 460 provincias detalladas de Latinoamérica con COLOR_0
//!   - `World_Countries_Simplified`: 150 países simplificados del resto del mundo con COLOR_0
//!   - `Latam_Provinces_Detailed_Borders` y `World_Countries_Simplified_Borders`: fronteras 3D
//! Convierte los atributos a vértices intercalados listos para VBO/VAO en OpenGL ES 3.0.

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct MapVertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct MapMeshData {
    pub name: String,
    pub vertices: Vec<MapVertex>,
    pub indices: Vec<u32>,
}

#[derive(Debug, Clone)]
pub struct LoadedWorldGlb {
    pub ocean: Option<MapMeshData>,
    pub latam: Option<MapMeshData>,
    pub world: Option<MapMeshData>,
    pub borders: Vec<MapMeshData>,
}

pub fn load_world_glb(glb_bytes: &[u8]) -> Result<LoadedWorldGlb, String> {
    let (document, buffers, _images) =
        gltf::import_slice(glb_bytes).map_err(|e| format!("Error parseando world_map.glb: {e}"))?;

    let mut out = LoadedWorldGlb {
        ocean: None,
        latam: None,
        world: None,
        borders: Vec::new(),
    };

    for node in document.nodes() {
        let Some(mesh) = node.mesh() else {
            continue;
        };
        let node_name = node
            .name()
            .or_else(|| mesh.name())
            .unwrap_or("unnamed")
            .to_string();

        let mut merged_verts = Vec::new();
        let mut merged_indices = Vec::new();

        for prim in mesh.primitives() {
            let reader = prim.reader(|buf| buffers.get(buf.index()).map(|b| b.0.as_slice()));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let pos_vec: Vec<[f32; 3]> = positions.collect();
            let norm_vec: Vec<[f32; 3]> = reader
                .read_normals()
                .map(|it| it.collect())
                .unwrap_or_else(|| vec![[0.0, 1.0, 0.0]; pos_vec.len()]);
            let uv_vec: Vec<[f32; 2]> = reader
                .read_tex_coords(0)
                .map(|c| c.into_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0]; pos_vec.len()]);
            let col_vec: Vec<[f32; 4]> = reader
                .read_colors(0)
                .map(|c| c.into_rgba_f32().collect())
                .unwrap_or_else(|| vec![[0.0, 0.0, 0.0, 1.0]; pos_vec.len()]);

            let base_v = merged_verts.len() as u32;
            for i in 0..pos_vec.len() {
                merged_verts.push(MapVertex {
                    pos: pos_vec[i],
                    normal: norm_vec[i],
                    uv: uv_vec[i],
                    color: col_vec[i],
                });
            }

            if let Some(indices) = reader.read_indices() {
                for idx in indices.into_u32() {
                    merged_indices.push(base_v + idx);
                }
            } else {
                for idx in 0..pos_vec.len() as u32 {
                    merged_indices.push(base_v + idx);
                }
            }
        }

        let mesh_data = MapMeshData {
            name: node_name.clone(),
            vertices: merged_verts,
            indices: merged_indices,
        };

        if node_name.contains("Ocean") || node_name.contains("Icosphere") {
            out.ocean = Some(mesh_data);
        } else if node_name.contains("Latam_Provinces_Detailed_Borders")
            || node_name.contains("World_Countries_Simplified_Borders")
            || node_name.contains("Borders")
        {
            out.borders.push(mesh_data);
        } else if node_name.contains("Latam") {
            out.latam = Some(mesh_data);
        } else if node_name.contains("World") {
            out.world = Some(mesh_data);
        }
    }

    if out.latam.is_none() || out.world.is_none() {
        return Err("El archivo .glb no contiene las mallas esperadas de Latam y World".to_string());
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_blender_generated_glb() {
        let glb_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets/models/world_map.glb");
        let bytes = std::fs::read(&glb_path).expect("world_map.glb debe existir");
        let loaded = load_world_glb(&bytes).expect("El .glb debe parsearse correctamente");

        let latam = loaded.latam.as_ref().unwrap();
        let world = loaded.world.as_ref().unwrap();
        assert!(latam.indices.len() > 20_000, "LATAM debe tener alta resolución");
        assert!(world.indices.len() > 10_000, "Mundo debe tener geometría válida");

        // Verificar que COLOR_0 decodifica IDs válidos de estados (1..5000)
        let sample_col = latam.vertices[0].color;
        let decoded_id = (sample_col[0] * 255.0).round() as u32
            + (((sample_col[1] * 255.0).round() as u32) << 8);
        assert!(decoded_id >= 1 && decoded_id <= 5000, "ID estado decodificado={decoded_id}");
    }
}
