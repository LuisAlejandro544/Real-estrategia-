//! rust_core/src/mod_loader.rs
//!
//! Propósito y lógica:
//! Sistema de archivos virtual con soporte para mods en Android y escritorio.
//! Permite superponer archivos `.txt` y `.lua` colocados por el usuario en la carpeta
//! externa `mods/` sobre los recursos empaquetados dentro del APK (`assets/`).
//! De este modo cualquier jugador en teléfono puede modificar interfaces, naciones o IA
//! sin recompilar el `.apk`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Default)]
pub struct AssetRegistry {
    base_assets: HashMap<String, Vec<u8>>,
    mods_dir: Option<PathBuf>,
    saves_dir: Option<PathBuf>,
    pub active_mod_files: usize,
    pub active_mod_paths: Vec<String>,
}

impl AssetRegistry {
    pub fn new() -> Self {
        Self {
            base_assets: HashMap::new(),
            mods_dir: None,
            saves_dir: None,
            active_mod_files: 0,
            active_mod_paths: Vec::new(),
        }
    }

    /// Registra un archivo leído desde el AssetManager de Android o disco local.
    pub fn insert_base_asset(&mut self, rel_path: &str, bytes: Vec<u8>) {
        let norm = normalize_rel_path(rel_path);
        self.base_assets.insert(norm, bytes);
    }

    /// Configura el directorio externo de mods (en Android: filesDir/mods) y escanea overrides.
    /// También prepara el directorio paralelo `saves/` para partidas guardadas locales.
    pub fn set_mods_dir<P: AsRef<Path>>(&mut self, path: P) {
        let dir = path.as_ref().to_path_buf();
        if !dir.exists() {
            let _ = fs::create_dir_all(&dir);
        }
        if self.saves_dir.is_none() {
            let saves = dir
                .parent()
                .map(|p| p.join("saves"))
                .unwrap_or_else(|| dir.join("saves"));
            let _ = fs::create_dir_all(&saves);
            self.saves_dir = Some(saves);
        }
        self.mods_dir = Some(dir);
        self.scan_mods();
    }

    /// Configura explícitamente el directorio de partidas guardadas (útil en pruebas unitarias).
    pub fn set_saves_dir<P: AsRef<Path>>(&mut self, path: P) {
        let dir = path.as_ref().to_path_buf();
        let _ = fs::create_dir_all(&dir);
        self.saves_dir = Some(dir);
    }

    pub fn saves_dir(&self) -> Option<&PathBuf> {
        self.saves_dir.as_ref()
    }

    pub fn mods_dir_display(&self) -> String {
        self.mods_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "Interno (sin carpeta mods)".to_string())
    }

    pub fn scan_mods(&mut self) -> usize {
        let mut paths = Vec::new();
        if let Some(dir) = &self.mods_dir {
            collect_mod_files_recursive(dir, dir, &mut paths);
            paths.sort();
        }
        self.active_mod_files = paths.len();
        self.active_mod_paths = paths;
        self.active_mod_files
    }

    /// Lee bytes priorizando el directorio `mods/` sobre los assets internos del APK.
    pub fn read_bytes(&self, rel_path: &str) -> Result<Vec<u8>, String> {
        let norm = normalize_rel_path(rel_path);
        if let Some(dir) = &self.mods_dir {
            let mod_candidate = dir.join(&norm);
            if mod_candidate.is_file() {
                if let Ok(bytes) = fs::read(&mod_candidate) {
                    return Ok(bytes);
                }
            }
        }
        self.base_assets
            .get(&norm)
            .cloned()
            .ok_or_else(|| format!("Recurso no encontrado: {norm}"))
    }

    /// Lee texto UTF-8 priorizando mods externos.
    pub fn read_text(&self, rel_path: &str) -> Result<String, String> {
        let bytes = self.read_bytes(rel_path)?;
        String::from_utf8(bytes).map_err(|e| format!("UTF-8 inválido en {rel_path}: {e}"))
    }

    /// Carga recursiva desde una carpeta local (útil para pruebas unitarias en PC/CI).
    pub fn load_base_from_dir<P: AsRef<Path>>(&mut self, root: P) -> Result<(), String> {
        let root_path = root.as_ref();
        collect_dir_into_map(root_path, root_path, &mut self.base_assets)
    }
}

fn normalize_rel_path(p: &str) -> String {
    p.trim_start_matches('/').replace('\\', "/")
}

fn collect_mod_files_recursive(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_mod_files_recursive(root, &p, out);
        } else if p.is_file() {
            if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
                if ext.eq_ignore_ascii_case("txt") || ext.eq_ignore_ascii_case("lua") {
                    if let Ok(rel) = p.strip_prefix(root) {
                        out.push(rel.to_string_lossy().replace('\\', "/"));
                    }
                }
            }
        }
    }
}

fn collect_dir_into_map(
    root: &Path,
    current: &Path,
    out: &mut HashMap<String, Vec<u8>>,
) -> Result<(), String> {
    let entries = fs::read_dir(current).map_err(|e| format!("Error leyendo {}: {e}", current.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_dir_into_map(root, &p, out)?;
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                let key = rel.to_string_lossy().replace('\\', "/");
                let data = fs::read(&p).map_err(|e| format!("Error leyendo {}: {e}", p.display()))?;
                out.insert(key, data);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mod_override_takes_precedence_over_base() {
        let tmp = std::env::temp_dir().join("ta_mod_test_dir");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("gui")).unwrap();
        fs::write(tmp.join("gui/theme.txt"), b"theme = { name = \"Modded\" }").unwrap();

        let mut reg = AssetRegistry::new();
        reg.insert_base_asset("gui/theme.txt", b"theme = { name = \"Base\" }".to_vec());
        reg.set_mods_dir(&tmp);

        let txt = reg.read_text("gui/theme.txt").unwrap();
        assert!(txt.contains("Modded"));
        assert_eq!(reg.active_mod_files, 1);

        let _ = fs::remove_dir_all(&tmp);
    }
}
