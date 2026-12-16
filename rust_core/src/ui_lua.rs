//! rust_core/src/ui_lua.rs
//!
//! Propósito y lógica:
//! Motor de diseño visual en Lua 5.5 (`mlua` 0.12) para las interfaces declarativas `.txt`.
//! Sincroniza `UI_THEME`, `UI_SCALARS`, `UI_SCREENS` y `UI_POPUPS` hacia Lua cuando cambia
//! la revisión del layout, y ejecuta `lua/ui_renderer.lua` cada frame para generar una lista
//! ordenada de primitivas gráficas (cajas redondeadas SDF, sombras suaves, bordes, degradados,
//! imágenes WebP, banderas de 235 países y textos UTF-8) que OpenGL ES 3.0 dibuja en un único lote.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mlua::{Function, Lua, Table};

use crate::ui_layout::{UiLayoutState, UiScreen, UiWidget};

#[derive(Debug, Clone)]
pub enum UiDrawCmd {
    Quad {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        top_col: [f32; 4],
        bot_col: [f32; 4],
    },
    RoundedQuad {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        softness: f32,
        top_col: [f32; 4],
        bot_col: [f32; 4],
    },
    RoundedBorder {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        thick: f32,
        col: [f32; 4],
    },
    Image {
        asset: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tint: [f32; 4],
    },
    Flag {
        iso: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    },
    TextCentered {
        text: String,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        px_size: u32,
        col: [f32; 4],
    },
    TextWrapped {
        text: String,
        x: f32,
        y: f32,
        max_w: f32,
        px_size: u32,
        col: [f32; 4],
        align: String,
    },
}

struct DrawBridgeState {
    cmds: Vec<UiDrawCmd>,
    bounds: HashMap<String, String>,
}

pub struct UiLuaRenderer {
    lua: Lua,
    bridge: Rc<RefCell<DrawBridgeState>>,
    synced_revision: u64,
}

impl UiLuaRenderer {
    pub fn new(script_src: &str) -> Result<Self, String> {
        let lua = Lua::new();
        let bridge = Rc::new(RefCell::new(DrawBridgeState {
            cmds: Vec::with_capacity(256),
            bounds: HashMap::new(),
        }));
        register_draw_api(&lua, Rc::clone(&bridge))
            .map_err(|e| format!("Error registrando API draw en Lua 5.5: {e}"))?;

        let renderer = Self {
            lua,
            bridge,
            synced_revision: 0,
        };
        renderer.reload_script(script_src)?;
        Ok(renderer)
    }

    pub fn reload_script(&self, script_src: &str) -> Result<(), String> {
        self.lua
            .load(script_src)
            .set_name("lua/ui_renderer.lua")
            .exec()
            .map_err(|e| format!("Error en lua/ui_renderer.lua: {e}"))
    }

    pub fn force_resync(&mut self) {
        self.synced_revision = 0;
    }

    /// Sincroniza tablas `UI_THEME`, `UI_SCALARS`, `UI_SCREENS` y `UI_POPUPS` en Lua
    /// solo cuando cambia `ui.revision` (arranque, fin de carga o recarga de mods).
    pub fn sync_layout_if_needed(&mut self, ui: &UiLayoutState) -> Result<(), String> {
        if self.synced_revision == ui.revision {
            return Ok(());
        }

        let theme_tbl = self
            .lua
            .create_table()
            .map_err(|e| format!("Lua table UI_THEME: {e}"))?;
        for (k, c) in &ui.theme.colors {
            let rgba = self
                .lua
                .create_table()
                .map_err(|e| format!("Lua rgba: {e}"))?;
            rgba.set(1, c[0]).map_err(|e| e.to_string())?;
            rgba.set(2, c[1]).map_err(|e| e.to_string())?;
            rgba.set(3, c[2]).map_err(|e| e.to_string())?;
            rgba.set(4, c[3]).map_err(|e| e.to_string())?;
            theme_tbl.set(k.as_str(), rgba).map_err(|e| e.to_string())?;
        }
        self.lua
            .globals()
            .set("UI_THEME", theme_tbl)
            .map_err(|e| e.to_string())?;

        let scalars_tbl = self
            .lua
            .create_table()
            .map_err(|e| format!("Lua table UI_SCALARS: {e}"))?;
        for (k, v) in &ui.theme.scalars {
            scalars_tbl.set(k.as_str(), *v).map_err(|e| e.to_string())?;
        }
        self.lua
            .globals()
            .set("UI_SCALARS", scalars_tbl)
            .map_err(|e| e.to_string())?;

        let screens_tbl = screens_to_lua(&self.lua, &ui.screens)?;
        let popups_tbl = screens_to_lua(&self.lua, &ui.popups)?;
        self.lua
            .globals()
            .set("UI_SCREENS", screens_tbl)
            .map_err(|e| e.to_string())?;
        self.lua
            .globals()
            .set("UI_POPUPS", popups_tbl)
            .map_err(|e| e.to_string())?;

        self.synced_revision = ui.revision;
        Ok(())
    }

    pub fn render_ui(
        &mut self,
        ui: &UiLayoutState,
        vw: f32,
        vh: f32,
        scale: f32,
        time_s: f32,
    ) -> Vec<UiDrawCmd> {
        if let Err(err) = self.sync_layout_if_needed(ui) {
            log::error!("Error sincronizando UI Lua: {err}");
            return Vec::new();
        }

        {
            let mut st = self.bridge.borrow_mut();
            st.cmds.clear();
            st.bounds.clone_from(&ui.bound_texts);
        }

        let popup_id = ui.active_popup.as_deref().unwrap_or("");
        if let Ok(func) = self.lua.globals().get::<Function>("on_render_ui") {
            if let Err(err) = func.call::<()>((
                ui.active_screen.as_str(),
                popup_id,
                vw,
                vh,
                scale,
                time_s,
            )) {
                log::error!("Error Lua en on_render_ui({}): {err}", ui.active_screen);
            }
        }

        let mut st = self.bridge.borrow_mut();
        std::mem::take(&mut st.cmds)
    }
}

fn lua_col(t: &Table) -> [f32; 4] {
    [
        t.get::<f32>(1).unwrap_or(1.0),
        t.get::<f32>(2).unwrap_or(1.0),
        t.get::<f32>(3).unwrap_or(1.0),
        t.get::<f32>(4).unwrap_or(1.0),
    ]
}

fn register_draw_api(lua: &Lua, bridge: Rc<RefCell<DrawBridgeState>>) -> mlua::Result<()> {
    let draw = lua.create_table()?;

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "rect",
            lua.create_function(move |_, (x, y, w, h, col): (f32, f32, f32, f32, Table)| {
                let c = lua_col(&col);
                br.borrow_mut().cmds.push(UiDrawCmd::Quad {
                    x,
                    y,
                    w,
                    h,
                    top_col: c,
                    bot_col: c,
                });
                Ok(())
            })?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "grad_rect",
            lua.create_function(
                move |_, (x, y, w, h, top_col, bot_col): (f32, f32, f32, f32, Table, Table)| {
                    br.borrow_mut().cmds.push(UiDrawCmd::Quad {
                        x,
                        y,
                        w,
                        h,
                        top_col: lua_col(&top_col),
                        bot_col: lua_col(&bot_col),
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "rounded_rect",
            lua.create_function(
                move |_, (x, y, w, h, radius, col): (f32, f32, f32, f32, f32, Table)| {
                    let c = lua_col(&col);
                    br.borrow_mut().cmds.push(UiDrawCmd::RoundedQuad {
                        x,
                        y,
                        w,
                        h,
                        radius,
                        softness: 1.15,
                        top_col: c,
                        bot_col: c,
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "rounded_grad",
            lua.create_function(
                move |_,
                      (x, y, w, h, radius, top_col, bot_col): (
                    f32,
                    f32,
                    f32,
                    f32,
                    f32,
                    Table,
                    Table,
                )| {
                    br.borrow_mut().cmds.push(UiDrawCmd::RoundedQuad {
                        x,
                        y,
                        w,
                        h,
                        radius,
                        softness: 1.15,
                        top_col: lua_col(&top_col),
                        bot_col: lua_col(&bot_col),
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "shadow",
            lua.create_function(
                move |_, (x, y, w, h, radius, blur, col): (f32, f32, f32, f32, f32, f32, Table)| {
                    let c = lua_col(&col);
                    br.borrow_mut().cmds.push(UiDrawCmd::RoundedQuad {
                        x,
                        y,
                        w,
                        h,
                        radius,
                        softness: blur.max(1.5),
                        top_col: c,
                        bot_col: c,
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "rounded_border",
            lua.create_function(
                move |_, (x, y, w, h, radius, thick, col): (f32, f32, f32, f32, f32, f32, Table)| {
                    br.borrow_mut().cmds.push(UiDrawCmd::RoundedBorder {
                        x,
                        y,
                        w,
                        h,
                        radius,
                        thick,
                        col: lua_col(&col),
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "image",
            lua.create_function(
                move |_, (asset, x, y, w, h, tint_opt): (String, f32, f32, f32, f32, Option<Table>)| {
                    let tint = tint_opt.map(|t| lua_col(&t)).unwrap_or([1.0, 1.0, 1.0, 1.0]);
                    br.borrow_mut().cmds.push(UiDrawCmd::Image {
                        asset,
                        x,
                        y,
                        w,
                        h,
                        tint,
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "flag",
            lua.create_function(
                move |_, (iso, x, y, w, h, alpha_opt): (String, f32, f32, f32, f32, Option<f32>)| {
                    br.borrow_mut().cmds.push(UiDrawCmd::Flag {
                        iso,
                        x,
                        y,
                        w,
                        h,
                        alpha: alpha_opt.unwrap_or(1.0),
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "text_center",
            lua.create_function(
                move |_, (text, x, y, w, h, px_size, col): (String, f32, f32, f32, f32, u32, Table)| {
                    br.borrow_mut().cmds.push(UiDrawCmd::TextCentered {
                        text,
                        x,
                        y,
                        w,
                        h,
                        px_size: px_size.max(8),
                        col: lua_col(&col),
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "text_wrapped",
            lua.create_function(
                move |_,
                      (text, x, y, max_w, px_size, col, align): (
                    String,
                    f32,
                    f32,
                    f32,
                    u32,
                    Table,
                    String,
                )| {
                    br.borrow_mut().cmds.push(UiDrawCmd::TextWrapped {
                        text,
                        x,
                        y,
                        max_w,
                        px_size: px_size.max(8),
                        col: lua_col(&col),
                        align,
                    });
                    Ok(())
                },
            )?,
        )?;
    }

    {
        let br = Rc::clone(&bridge);
        draw.set(
            "get_bound",
            lua.create_function(move |_, (bind, fallback): (Option<String>, String)| {
                if let Some(key) = bind {
                    if let Some(val) = br.borrow().bounds.get(&key) {
                        return Ok(val.clone());
                    }
                }
                Ok(fallback)
            })?,
        )?;
    }

    lua.globals().set("draw", draw)?;
    Ok(())
}

fn screens_to_lua(lua: &Lua, map: &HashMap<String, UiScreen>) -> Result<Table, String> {
    let out = lua.create_table().map_err(|e| e.to_string())?;
    for (id, scr) in map {
        let scr_tbl = lua.create_table().map_err(|e| e.to_string())?;
        scr_tbl.set("id", scr.id.as_str()).map_err(|e| e.to_string())?;
        scr_tbl
            .set("show_globe", scr.show_globe)
            .map_err(|e| e.to_string())?;

        let widgets_tbl = lua.create_table().map_err(|e| e.to_string())?;
        for (idx, w) in scr.widgets.iter().enumerate() {
            let wt = lua.create_table().map_err(|e| e.to_string())?;
            match w {
                UiWidget::Panel {
                    id,
                    x,
                    y,
                    w,
                    h,
                    style,
                    border,
                    frame,
                    bind,
                } => {
                    wt.set("kind", "panel").map_err(|e| e.to_string())?;
                    wt.set("id", id.as_str()).map_err(|e| e.to_string())?;
                    wt.set("x", *x).map_err(|e| e.to_string())?;
                    wt.set("y", *y).map_err(|e| e.to_string())?;
                    wt.set("w", *w).map_err(|e| e.to_string())?;
                    wt.set("h", *h).map_err(|e| e.to_string())?;
                    wt.set("style", style.as_str()).map_err(|e| e.to_string())?;
                    if let Some(b) = border {
                        wt.set("border", b.as_str()).map_err(|e| e.to_string())?;
                    }
                    wt.set("frame", frame.as_str()).map_err(|e| e.to_string())?;
                    if let Some(b) = bind {
                        wt.set("bind", b.as_str()).map_err(|e| e.to_string())?;
                    }
                }
                UiWidget::Label {
                    id,
                    x,
                    y,
                    w,
                    h,
                    text,
                    bind,
                    size,
                    color,
                    align,
                } => {
                    wt.set("kind", "label").map_err(|e| e.to_string())?;
                    wt.set("id", id.as_str()).map_err(|e| e.to_string())?;
                    wt.set("x", *x).map_err(|e| e.to_string())?;
                    wt.set("y", *y).map_err(|e| e.to_string())?;
                    wt.set("w", *w).map_err(|e| e.to_string())?;
                    wt.set("h", *h).map_err(|e| e.to_string())?;
                    wt.set("text", text.as_str()).map_err(|e| e.to_string())?;
                    if let Some(b) = bind {
                        wt.set("bind", b.as_str()).map_err(|e| e.to_string())?;
                    }
                    wt.set("size", *size).map_err(|e| e.to_string())?;
                    wt.set("color", color.as_str()).map_err(|e| e.to_string())?;
                    wt.set("align", align.as_str()).map_err(|e| e.to_string())?;
                }
                UiWidget::Button {
                    id,
                    x,
                    y,
                    w,
                    h,
                    text,
                    bind,
                    style,
                    text_color,
                    on_click,
                } => {
                    wt.set("kind", "button").map_err(|e| e.to_string())?;
                    wt.set("id", id.as_str()).map_err(|e| e.to_string())?;
                    wt.set("x", *x).map_err(|e| e.to_string())?;
                    wt.set("y", *y).map_err(|e| e.to_string())?;
                    wt.set("w", *w).map_err(|e| e.to_string())?;
                    wt.set("h", *h).map_err(|e| e.to_string())?;
                    wt.set("text", text.as_str()).map_err(|e| e.to_string())?;
                    if let Some(b) = bind {
                        wt.set("bind", b.as_str()).map_err(|e| e.to_string())?;
                    }
                    wt.set("style", style.as_str()).map_err(|e| e.to_string())?;
                    wt.set("text_color", text_color.as_str())
                        .map_err(|e| e.to_string())?;
                    wt.set("on_click", on_click.as_str())
                        .map_err(|e| e.to_string())?;
                }
                UiWidget::Bar {
                    id,
                    x,
                    y,
                    w,
                    h,
                    value,
                    bind,
                    style,
                    fill_style,
                    border,
                } => {
                    wt.set("kind", "bar").map_err(|e| e.to_string())?;
                    wt.set("id", id.as_str()).map_err(|e| e.to_string())?;
                    wt.set("x", *x).map_err(|e| e.to_string())?;
                    wt.set("y", *y).map_err(|e| e.to_string())?;
                    wt.set("w", *w).map_err(|e| e.to_string())?;
                    wt.set("h", *h).map_err(|e| e.to_string())?;
                    wt.set("value", *value).map_err(|e| e.to_string())?;
                    if let Some(b) = bind {
                        wt.set("bind", b.as_str()).map_err(|e| e.to_string())?;
                    }
                    wt.set("style", style.as_str()).map_err(|e| e.to_string())?;
                    wt.set("fill_style", fill_style.as_str())
                        .map_err(|e| e.to_string())?;
                    if let Some(b) = border {
                        wt.set("border", b.as_str()).map_err(|e| e.to_string())?;
                    }
                }
            }
            widgets_tbl
                .set(idx + 1, wt)
                .map_err(|e| e.to_string())?;
        }

        scr_tbl
            .set("widgets", widgets_tbl)
            .map_err(|e| e.to_string())?;
        out.set(id.as_str(), scr_tbl).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mod_loader::AssetRegistry;

    #[test]
    fn lua_55_renders_all_txt_screens_without_errors() {
        let assets_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../android/app/src/main/assets");
        let mut reg = AssetRegistry::new();
        reg.load_base_from_dir(assets_dir).unwrap();

        let src = reg.read_text("lua/ui_renderer.lua").unwrap();
        let mut renderer = UiLuaRenderer::new(&src).unwrap();

        let loading_ui = UiLayoutState::load_loading_only(&reg);
        let load_cmds = renderer.render_ui(&loading_ui, 1280.0, 720.0, 1.33, 0.5);
        assert!(load_cmds.len() > 10, "loading screen debe emitir comandos desde Lua 5.5");

        let mut ui = UiLayoutState::load_from_assets(&reg).unwrap();
        let screen_ids: Vec<String> = ui.screens.keys().cloned().collect();
        for sid in screen_ids {
            ui.active_screen = sid.clone();
            ui.active_popup = None;
            let cmds = renderer.render_ui(&ui, 1280.0, 720.0, 1.33, 1.25);
            assert!(!cmds.is_empty(), "pantalla {sid} debe emitir primitivas desde Lua");
        }

        ui.active_screen = "campaign".to_string();
        for pop_id in ["province_info", "border_warning", "capitulation_modal"] {
            ui.active_popup = Some(pop_id.to_string());
            let pop_cmds = renderer.render_ui(&ui, 1280.0, 720.0, 1.33, 2.0);
            assert!(pop_cmds.len() > 20, "campaign + popup {pop_id} debe renderizarse completo en Lua");
        }
    }
}
