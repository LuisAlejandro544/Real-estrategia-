//! rust_core/src/ui_layout.rs
//!
//! Propósito y lógica:
//! Representación en memoria de la interfaz declarativa cargada desde `gui/theme.txt`,
//! `gui/manifest.txt`, `gui/screen_*.txt` y `gui/popup_*.txt`.
//! Permite que Lua 5.5 actualice textos e insignias dinámicas (`bind` para texto, banderas e imágenes WebP),
//! cambie de pantalla o popup y que OpenGL ES 3.0 dibuje y detecte toques táctiles sin lógica UI en Kotlin.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::mod_loader::AssetRegistry;
use crate::parser_txt::{block_bool, block_f32, block_get, block_str, parse_txt, TxtEntry};

static NEXT_UI_REVISION: AtomicU64 = AtomicU64::new(1);

fn next_ui_revision() -> u64 {
    NEXT_UI_REVISION.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone)]
pub struct UiTheme {
    pub colors: HashMap<String, [f32; 4]>,
    pub scalars: HashMap<String, f32>,
}

impl Default for UiTheme {
    fn default() -> Self {
        let mut colors = HashMap::new();
        colors.insert("bg_panel".into(), [0.06, 0.09, 0.12, 0.93]);
        colors.insert("bg_card".into(), [0.09, 0.13, 0.18, 0.96]);
        colors.insert("bg_inset".into(), [0.04, 0.06, 0.09, 0.96]);
        colors.insert("bg_badge".into(), [0.11, 0.16, 0.23, 0.98]);
        colors.insert("bg_header".into(), [0.13, 0.18, 0.24, 0.99]);
        colors.insert("bg_button".into(), [0.15, 0.22, 0.30, 0.97]);
        colors.insert("bg_button_primary".into(), [0.69, 0.52, 0.16, 1.0]);
        colors.insert("bg_button_danger".into(), [0.60, 0.17, 0.19, 1.0]);
        colors.insert("bg_button_active".into(), [0.16, 0.45, 0.38, 1.0]);
        colors.insert("accent_gold".into(), [0.83, 0.69, 0.22, 1.0]);
        colors.insert("accent_emerald".into(), [0.18, 0.61, 0.44, 1.0]);
        colors.insert("accent_crimson".into(), [0.69, 0.23, 0.24, 1.0]);
        colors.insert("border_gold".into(), [0.83, 0.69, 0.22, 1.0]);
        colors.insert("border_bronze".into(), [0.52, 0.42, 0.23, 0.88]);
        colors.insert("border_subtle".into(), [0.26, 0.33, 0.42, 0.72]);
        colors.insert("text_primary".into(), [0.96, 0.93, 0.85, 1.0]);
        colors.insert("text_secondary".into(), [0.72, 0.76, 0.82, 1.0]);
        colors.insert("text_gold".into(), [0.95, 0.80, 0.38, 1.0]);
        colors.insert("text_dark".into(), [0.07, 0.09, 0.11, 1.0]);

        let mut scalars = HashMap::new();
        scalars.insert("panel_radius".into(), 6.0);
        scalars.insert("card_radius".into(), 6.0);
        scalars.insert("button_radius".into(), 5.0);
        scalars.insert("bar_radius".into(), 4.0);
        scalars.insert("shadow_blur".into(), 10.0);

        Self { colors, scalars }
    }
}

impl UiTheme {
    pub fn color(&self, name: &str) -> [f32; 4] {
        self.colors
            .get(name)
            .copied()
            .unwrap_or([0.9, 0.9, 0.9, 1.0])
    }
}

#[derive(Debug, Clone)]
pub enum UiWidget {
    Panel {
        id: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        style: String,
        border: Option<String>,
        frame: String,
        bind: Option<String>,
    },
    Label {
        id: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: String,
        bind: Option<String>,
        size: f32,
        color: String,
        align: String,
    },
    Button {
        id: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        text: String,
        bind: Option<String>,
        style: String,
        text_color: String,
        on_click: String,
    },
    Bar {
        id: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        value: f32,
        bind: Option<String>,
        style: String,
        fill_style: String,
        border: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct UiScreen {
    pub id: String,
    pub show_globe: bool,
    pub widgets: Vec<UiWidget>,
}

#[derive(Debug, Clone)]
pub struct UiLayoutState {
    pub revision: u64,
    pub theme: UiTheme,
    pub screens: HashMap<String, UiScreen>,
    pub popups: HashMap<String, UiScreen>,
    pub active_screen: String,
    pub active_popup: Option<String>,
    pub bound_texts: HashMap<String, String>,
}

fn load_theme(assets: &AssetRegistry) -> UiTheme {
    let mut theme = UiTheme::default();
    if let Ok(theme_txt) = assets.read_text("gui/theme.txt") {
        if let Ok(entries) = parse_txt(&theme_txt) {
            for e in entries {
                if e.key == "theme" {
                    if let Some(blk) = e.value.as_block() {
                        for item in blk {
                            if let Some(list) = item.value.as_list() {
                                if list.len() >= 3 {
                                    let r = list[0].parse::<f32>().unwrap_or(200.0) / 255.0;
                                    let g = list[1].parse::<f32>().unwrap_or(200.0) / 255.0;
                                    let b = list[2].parse::<f32>().unwrap_or(200.0) / 255.0;
                                    let a = list.get(3).and_then(|s| s.parse::<f32>().ok()).unwrap_or(255.0) / 255.0;
                                    theme.colors.insert(item.key.clone(), [r, g, b, a]);
                                }
                            } else if let Some(atom) = item.value.as_atom() {
                                if let Ok(num) = atom.parse::<f32>() {
                                    theme.scalars.insert(item.key.clone(), num);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    theme
}

impl UiLayoutState {
    /// Carga únicamente el tema y `gui/screen_loading.txt` para mostrar el primer frame al instante.
    pub fn load_loading_only(assets: &AssetRegistry) -> Self {
        let theme = load_theme(assets);
        let mut screens = HashMap::new();
        if let Ok(loading_txt) = assets.read_text("gui/screen_loading.txt") {
            if let Ok(parsed) = parse_txt(&loading_txt) {
                for root in parsed {
                    if root.key == "screen" {
                        if let Some(s_blk) = root.value.as_block() {
                            let scr = parse_screen_block(s_blk);
                            screens.insert(scr.id.clone(), scr);
                        }
                    }
                }
            }
        }
        Self {
            revision: next_ui_revision(),
            theme,
            screens,
            popups: HashMap::new(),
            active_screen: "loading".to_string(),
            active_popup: None,
            bound_texts: HashMap::new(),
        }
    }

    pub fn load_from_assets(assets: &AssetRegistry) -> Result<Self, String> {
        let theme = load_theme(assets);

        let manifest_txt = assets.read_text("gui/manifest.txt")?;
        let manifest_entries = parse_txt(&manifest_txt)?;
        let mut screens = HashMap::new();
        let mut popups = HashMap::new();

        for entry in manifest_entries {
            if entry.key != "manifest" {
                continue;
            }
            let Some(blk) = entry.value.as_block() else { continue };
            for item in blk {
                let Some(path) = item.value.as_atom() else { continue };
                let file_txt = assets.read_text(path)?;
                let parsed = parse_txt(&file_txt)?;
                for root in parsed {
                    if let Some(s_blk) = root.value.as_block() {
                        let parsed_screen = parse_screen_block(s_blk);
                        if root.key == "screen" {
                            screens.insert(parsed_screen.id.clone(), parsed_screen);
                        } else if root.key == "popup" {
                            popups.insert(parsed_screen.id.clone(), parsed_screen);
                        }
                    }
                }
            }
        }

        Ok(Self {
            revision: next_ui_revision(),
            theme,
            screens,
            popups,
            active_screen: "main_menu".to_string(),
            active_popup: None,
            bound_texts: HashMap::new(),
        })
    }

    pub fn resolve_text<'a>(&'a self, fallback: &'a str, bind: &'a Option<String>) -> &'a str {
        if let Some(key) = bind {
            if let Some(val) = self.bound_texts.get(key) {
                return val.as_str();
            }
        }
        fallback
    }

    pub fn current_shows_globe(&self) -> bool {
        self.screens
            .get(&self.active_screen)
            .map(|s| s.show_globe)
            .unwrap_or(true)
    }

    /// Detecta si un toque en coordenadas normalizadas (0..1) golpea un botón activo.
    pub fn hit_test(&self, nx: f32, ny: f32) -> Option<String> {
        if let Some(pop_id) = &self.active_popup {
            if let Some(pop) = self.popups.get(pop_id) {
                for w in pop.widgets.iter().rev() {
                    if let UiWidget::Button { x, y, w: bw, h: bh, on_click, .. } = w {
                        if nx >= *x && nx <= *x + *bw && ny >= *y && ny <= *y + *bh {
                            return Some(on_click.clone());
                        }
                    }
                }
                for w in &pop.widgets {
                    if let UiWidget::Panel { x, y, w: pw, h: ph, .. } = w {
                        if nx >= *x && nx <= *x + *pw && ny >= *y && ny <= *y + *ph {
                            return Some(String::new());
                        }
                    }
                }
            }
        }

        if let Some(scr) = self.screens.get(&self.active_screen) {
            for w in scr.widgets.iter().rev() {
                if let UiWidget::Button { x, y, w: bw, h: bh, on_click, .. } = w {
                    if nx >= *x && nx <= *x + *bw && ny >= *y && ny <= *y + *bh {
                        return Some(on_click.clone());
                    }
                }
            }
            if !scr.show_globe {
                return Some(String::new());
            }
            for w in &scr.widgets {
                if let UiWidget::Panel { x, y, w: pw, h: ph, .. } = w {
                    if nx >= *x && nx <= *x + *pw && ny >= *y && ny <= *y + *ph {
                        return Some(String::new());
                    }
                }
            }
        }
        None
    }
}

fn parse_screen_block(entries: &[TxtEntry]) -> UiScreen {
    let id = block_str(entries, "id").unwrap_or("unnamed").to_string();
    let show_globe = block_bool(entries, "show_globe", true);
    let mut widgets = Vec::new();

    for e in entries {
        let Some(blk) = e.value.as_block() else { continue };
        match e.key.as_str() {
            "panel" => widgets.push(UiWidget::Panel {
                id: block_str(blk, "id").unwrap_or("").to_string(),
                x: block_f32(blk, "x", 0.0),
                y: block_f32(blk, "y", 0.0),
                w: block_f32(blk, "w", 0.2),
                h: block_f32(blk, "h", 0.2),
                style: block_str(blk, "style").unwrap_or("bg_panel").to_string(),
                border: block_str(blk, "border").map(|s| s.to_string()),
                frame: block_str(blk, "frame").unwrap_or("auto").to_string(),
                bind: block_get(blk, "bind").and_then(|v| v.as_atom()).map(|s| s.to_string()),
            }),
            "image" => {
                let asset = block_str(blk, "src")
                    .or_else(|| block_str(blk, "frame"))
                    .unwrap_or("icons/infantry_helmet.webp");
                let frame = if asset.starts_with("img:") {
                    asset.to_string()
                } else {
                    format!("img:{asset}")
                };
                widgets.push(UiWidget::Panel {
                    id: block_str(blk, "id").unwrap_or("").to_string(),
                    x: block_f32(blk, "x", 0.0),
                    y: block_f32(blk, "y", 0.0),
                    w: block_f32(blk, "w", 0.08),
                    h: block_f32(blk, "h", 0.12),
                    style: block_str(blk, "style").unwrap_or("bg_badge").to_string(),
                    border: block_str(blk, "border").map(|s| s.to_string()),
                    frame,
                    bind: block_get(blk, "bind").and_then(|v| v.as_atom()).map(|s| s.to_string()),
                });
            }
            "flag" => widgets.push(UiWidget::Panel {
                id: block_str(blk, "id").unwrap_or("").to_string(),
                x: block_f32(blk, "x", 0.0),
                y: block_f32(blk, "y", 0.0),
                w: block_f32(blk, "w", 0.06),
                h: block_f32(blk, "h", 0.08),
                style: block_str(blk, "style").unwrap_or("bg_badge").to_string(),
                border: Some(block_str(blk, "border").unwrap_or("border_gold").to_string()),
                frame: "flag".to_string(),
                bind: block_get(blk, "bind")
                    .and_then(|v| v.as_atom())
                    .map(|s| s.to_string())
                    .or_else(|| block_str(blk, "iso").map(|s| format!("iso:{s}"))),
            }),
            "label" => widgets.push(UiWidget::Label {
                id: block_str(blk, "id").unwrap_or("").to_string(),
                x: block_f32(blk, "x", 0.0),
                y: block_f32(blk, "y", 0.0),
                w: block_f32(blk, "w", 0.2),
                h: block_f32(blk, "h", 0.05),
                text: block_str(blk, "text").unwrap_or("").to_string(),
                bind: block_get(blk, "bind").and_then(|v| v.as_atom()).map(|s| s.to_string()),
                size: block_f32(blk, "size", 14.0),
                color: block_str(blk, "color").unwrap_or("text_primary").to_string(),
                align: block_str(blk, "align").unwrap_or("left").to_string(),
            }),
            "button" => widgets.push(UiWidget::Button {
                id: block_str(blk, "id").unwrap_or("").to_string(),
                x: block_f32(blk, "x", 0.0),
                y: block_f32(blk, "y", 0.0),
                w: block_f32(blk, "w", 0.15),
                h: block_f32(blk, "h", 0.08),
                text: block_str(blk, "text").unwrap_or("Botón").to_string(),
                bind: block_get(blk, "bind").and_then(|v| v.as_atom()).map(|s| s.to_string()),
                style: block_str(blk, "style").unwrap_or("bg_button").to_string(),
                text_color: block_str(blk, "text_color").unwrap_or("text_primary").to_string(),
                on_click: block_str(blk, "on_click").unwrap_or("").to_string(),
            }),
            "bar" => widgets.push(UiWidget::Bar {
                id: block_str(blk, "id").unwrap_or("").to_string(),
                x: block_f32(blk, "x", 0.0),
                y: block_f32(blk, "y", 0.0),
                w: block_f32(blk, "w", 0.2),
                h: block_f32(blk, "h", 0.03),
                value: block_f32(blk, "value", 0.5).clamp(0.0, 1.0),
                bind: block_get(blk, "bind").and_then(|v| v.as_atom()).map(|s| s.to_string()),
                style: block_str(blk, "style").unwrap_or("bg_inset").to_string(),
                fill_style: block_str(blk, "fill_style").unwrap_or("accent_gold").to_string(),
                border: block_str(blk, "border").map(|s| s.to_string()),
            }),
            _ => {}
        }
    }

    UiScreen {
        id,
        show_globe,
        widgets,
    }
}
