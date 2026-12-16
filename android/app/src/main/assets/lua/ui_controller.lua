-- lua/ui_controller.lua
-- Controlador principal de interfaz, tiempo real, alianzas, modo aleatorio, Parlamento e Investigación (Lua 5.5).

local UI = {}

UI.current_screen = "main_menu"
UI.previous_screen = "main_menu"
UI.active_popup = nil
UI.selected_nation_iso = "BRA"
UI.diplo_target_iso = "ARG"
UI.diplo_feedback = "Selecciona o toca un país en el mapa para negociar alianzas y tratados."
UI.active_event = nil
UI.random_mode = false

local function format_pop(pop)
    if pop >= 1000000 then
        return string.format("%.2fM", pop / 1000000.0)
    elseif pop >= 1000 then
        return string.format("%.1fK", pop / 1000.0)
    end
    return tostring(pop)
end

local function format_gdp(gdp_md)
    if gdp_md >= 1000000 then
        return string.format("$%.2fT", gdp_md / 1000000.0)
    elseif gdp_md >= 1000 then
        return string.format("$%.1fB", gdp_md / 1000.0)
    end
    return string.format("$%dM", gdp_md)
end

local function refresh_hud()
    local player = engine.get_player_summary()
    if player then
        engine.set_ui_text("hud_nation_name", player.short_name)
        engine.set_ui_text("hud_treasury", string.format("Tesoro: %d (+%d/mes)", player.treasury, player.net_income))
        engine.set_ui_text("hud_gdp_pop", string.format("PIB: %s | Pob: %s", format_gdp(player.gdp_md), format_pop(player.population)))
        engine.set_ui_text("hud_manpower", string.format("Reclutas: %s", format_pop(player.manpower)))
        local speed_txt = player.is_paused and "PAUSA" or ("x" .. tostring(player.speed))
        engine.set_ui_text("hud_clock_date", string.format("%s • %s", player.date_label, speed_txt))
        engine.set_ui_text("btn_pause_label", player.is_paused and "REANUDAR" or "PAUSA")

        engine.set_ui_text("military_summary", string.format(
            "Presidente: %s (%s)\nDivisiones: %d | Poder total: %d\nMano de obra: %s",
            player.president_name, player.trait_label, player.total_divisions, player.total_power, format_pop(player.manpower)
        ))
        engine.set_ui_text("economy_summary", string.format(
            "PIB Nacional: %s\nPoblación Civil: %s\nIngresos fiscales/mes: +%d Oro\nMantenimiento: -%d Oro | Neto: +%d Oro",
            format_gdp(player.gdp_md), format_pop(player.population), player.gross_income, player.army_upkeep, player.net_income
        ))
        local tax_names = { [1] = "Baja (75%)", [2] = "Media (100%)", [3] = "Alta (130%)" }
        engine.set_ui_text("tax_policy_label", "Presión Fiscal: " .. (tax_names[player.tax_level] or "Media"))

        local allies = engine.get_active_allies_summary()
        engine.set_ui_text("diplo_allies_summary", allies or "Alianzas activas: Ninguna")
    end

    local sel_ns = engine.get_nation_info(UI.selected_nation_iso)
    if sel_ns then
        engine.set_ui_text("selected_nation_title", "Nación: " .. sel_ns.name)
        engine.set_ui_text("selected_nation_stats", string.format(
            "PIB: %s | Pob: %s | Estados: %d\nPresidente: %s",
            format_gdp(sel_ns.gdp_md), format_pop(sel_ns.population), sel_ns.province_count, sel_ns.president_name
        ))
    end
    engine.set_ui_text("ns_mode_btn_text", UI.random_mode and "MODO: PRESIDENTES ALEATORIOS" or "MODO: HISTÓRICO BASE")

    local prov = engine.get_selected_province()
    if prov then
        engine.set_ui_text("selected_province_summary", string.format("Estado activo: %s (%s)", prov.name, prov.owner_name))
        engine.set_ui_text("prov_popup_name", prov.name)
        engine.set_ui_text("prov_popup_owner", string.format("País: %s • Terreno: %s", prov.owner_name, prov.terrain))
        engine.set_ui_text("prov_popup_stats", string.format(
            "Población: %s | PIB Estatal: %s\nImpuesto: %d | Guarnición: %d div. | Edif: %d",
            format_pop(prov.population), format_gdp(prov.gdp_md), prov.base_tax, prov.divisions, prov.buildings
        ))
    end

    local target = engine.get_nation_info(UI.diplo_target_iso)
    if target then
        local rel = engine.get_relation(UI.diplo_target_iso)
        local state_lbl = rel.at_war and "EN GUERRA" or (rel.allied and "ALIADO" or (rel.trade and "Pacto Comercial" or "Neutral"))
        engine.set_ui_text("diplo_target_name", string.format("%s (%s)", target.name, target.iso))
        engine.set_ui_text("diplo_target_status", string.format(
            "Relación: %+d (%s) | PIB: %s\nLíder: %s",
            rel.score, state_lbl, format_gdp(target.gdp_md), target.president_name
        ))
        engine.set_ui_text("diplo_feedback", UI.diplo_feedback)
    end

    local cfg = engine.get_settings_summary()
    if cfg then
        local borders_txt = cfg.borders and "Visibles" or "Ocultas"
        engine.set_ui_text("settings_borders_val", cfg.borders and "VISIBLES (Activadas)" or "OCULTAS (Desactivadas)")
        engine.set_ui_text("settings_borders_btn", cfg.borders and "OCULTAR" or "MOSTRAR")
        engine.set_ui_text("settings_sens_val", string.format("%.1fx", cfg.sensitivity))
        local sens_frac = math.max(0.0, math.min(1.0, (cfg.sensitivity - 0.4) / 2.0))
        engine.set_ui_text("settings_sens_bar", string.format("%.3f", sens_frac))

        engine.set_ui_text("settings_summary", string.format(
            "API Gráfica: OpenGL ES 3.0\nEstados reales: %d\nFronteras 3D: %s\nSensibilidad: %.1fx\nMotor Script: %s\nMods activos: %d",
            cfg.province_count, borders_txt, cfg.sensitivity, _VERSION, cfg.active_mods
        ))
        engine.set_ui_text("settings_design_dl_btn",
            cfg.design_downloads_enabled and "DISEÑOS: ACEPTADOS" or "DISEÑOS: DENEGADOS")
        engine.set_ui_text("settings_design_dl_status",
            "Estado: " .. (cfg.design_download_status or "Listo"))
        engine.set_ui_text("mods_status_text", string.format(
            "Carpeta de mods: %s\nArchivos moddeados activos: %d\nMotor de scripts: %s",
            cfg.mods_dir, cfg.active_mods, _VERSION
        ))
    end

    if type(sync_parliament_ui) == "function" then
        sync_parliament_ui()
    end
    if type(sync_research_ui) == "function" then
        sync_research_ui()
    end
end

local function goto_screen(screen_id)
    UI.previous_screen = UI.current_screen
    UI.current_screen = screen_id
    UI.active_popup = nil
    engine.set_screen(screen_id)
    engine.set_popup("")
    refresh_hud()
end

local function open_popup(popup_id)
    UI.active_popup = popup_id
    engine.set_popup(popup_id)
    refresh_hud()
end

local function close_popup()
    UI.active_popup = nil
    engine.set_popup("")
    refresh_hud()
end

function on_province_selected(prov_id)
    refresh_hud()
    if UI.current_screen == "campaign" and UI.active_popup ~= "event_modal" then
        open_popup("province_info")
    end
end

function on_hud_sync()
    refresh_hud()
end

-- Llamado por Rust cada vez que avanza un mes en tiempo real (cada 30 días de simulación)
function on_month_tick()
    if type(run_ai_minor_month) == "function" then
        run_ai_minor_month()
    end
    if type(check_month_events) == "function" then
        local ev = check_month_events(engine.get_player_summary())
        if ev then
            UI.active_event = ev
            engine.set_ui_text("event_title", ev.title)
            engine.set_ui_text("event_body", ev.body)
            engine.set_ui_text("event_opt_a", ev.opt_a_label)
            engine.set_ui_text("event_opt_b", ev.opt_b_label)
            engine.set_paused(true)
            open_popup("event_modal")
            return
        end
    end
    refresh_hud()
end

local handlers = {}

handlers.on_open_nation_select = function() goto_screen("nation_select") end

handlers.on_toggle_random_mode = function()
    UI.random_mode = not UI.random_mode
    refresh_hud()
end

local function launch_campaign(iso)
    if type(reset_turn_events) == "function" then
        reset_turn_events()
    end
    engine.start_campaign(iso, UI.random_mode)
    if UI.random_mode and type(generate_random_world) == "function" then
        generate_random_world(os.time())
    end
    if iso == "USA" or iso == "ESP" or iso == "CHN" then
        engine.focus_nation(iso)
    else
        engine.focus_latam()
    end
    goto_screen("campaign")
end

handlers.on_quick_start_latam = function()
    UI.selected_nation_iso = "BRA"
    launch_campaign("BRA")
end

handlers.on_quick_start_random = function()
    UI.random_mode = true
    UI.selected_nation_iso = "COL"
    launch_campaign("COL")
end

handlers.on_start_campaign = function()
    launch_campaign(UI.selected_nation_iso)
end

handlers.on_back_main_menu = function()
    engine.set_paused(true)
    goto_screen("main_menu")
end

handlers.on_back_campaign = function() goto_screen("campaign") end

handlers.on_back_previous = function()
    local target = UI.previous_screen
    if target == "mods" or target == "settings" then
        target = "main_menu"
    end
    goto_screen(target)
end

handlers.on_open_diplomacy  = function() goto_screen("diplomacy") end
handlers.on_open_military   = function() goto_screen("military") end
handlers.on_open_economy    = function() goto_screen("economy") end
handlers.on_open_parliament = function() goto_screen("parliament") end
handlers.on_open_research   = function() goto_screen("research") end
handlers.on_open_mods       = function() goto_screen("mods") end
handlers.on_open_settings   = function() goto_screen("settings") end
handlers.on_open_pause      = function() engine.set_paused(true); open_popup("pause_modal") end
handlers.on_close_popup     = function() close_popup() end

-- Control de Tiempo Real (Pausa y velocidades x1 a x5)
handlers.on_toggle_pause = function() engine.toggle_paused(); refresh_hud() end
handlers.on_speed_1 = function() engine.set_speed(1); refresh_hud() end
handlers.on_speed_2 = function() engine.set_speed(2); refresh_hud() end
handlers.on_speed_3 = function() engine.set_speed(3); refresh_hud() end
handlers.on_speed_4 = function() engine.set_speed(4); refresh_hud() end
handlers.on_speed_5 = function() engine.set_speed(5); refresh_hud() end

-- Selección de naciones
for _, iso in ipairs({ "BRA", "ARG", "MEX", "COL", "PER", "CHL", "VEN", "USA", "ESP", "CHN" }) do
    handlers["on_pick_" .. iso] = function()
        UI.selected_nation_iso = iso
        engine.focus_nation(iso)
        refresh_hud()
    end
    handlers["on_diplo_target_" .. iso] = function()
        UI.diplo_target_iso = iso
        UI.diplo_feedback = "Listo para negociar con " .. iso .. "."
        refresh_hud()
    end
end

-- Ir a diplomacia directamente con el país del estado tocado en el globo 3D
handlers.on_diplo_from_province = function()
    local prov = engine.get_selected_province()
    if prov and prov.owner_iso then
        UI.diplo_target_iso = prov.owner_iso
        UI.diplo_feedback = "Embajada abierta con " .. prov.owner_name .. "."
    end
    goto_screen("diplomacy")
end

-- Modos de mapa OpenGL ES 3.0
handlers.on_mapmode_political = function() engine.set_map_mode(0); refresh_hud() end
handlers.on_mapmode_terrain   = function() engine.set_map_mode(1); refresh_hud() end
handlers.on_mapmode_diplomacy = function() engine.set_map_mode(2); refresh_hud() end
handlers.on_mapmode_supply    = function() engine.set_map_mode(3); refresh_hud() end
handlers.on_mapmode_gdp       = function() engine.set_map_mode(4); refresh_hud() end

handlers.on_event_choice_a = function()
    if UI.active_event and UI.active_event.on_a then
        UI.active_event.on_a()
    end
    UI.active_event = nil
    close_popup()
end

handlers.on_event_choice_b = function()
    if UI.active_event and UI.active_event.on_b then
        UI.active_event.on_b()
    end
    UI.active_event = nil
    close_popup()
end

-- Reclutamiento y construcción
handlers.on_recruit_infantry  = function() engine.recruit_unit("infantry"); refresh_hud() end
handlers.on_recruit_andean    = function() engine.recruit_unit("andean_mountaineers"); refresh_hud() end
handlers.on_recruit_artillery = function() engine.recruit_unit("artillery"); refresh_hud() end
handlers.on_recruit_armored   = function() engine.recruit_unit("armored"); refresh_hud() end

handlers.on_build_factory  = function() engine.build_structure("factory"); refresh_hud() end
handlers.on_build_port     = function() engine.build_structure("trade_port"); refresh_hud() end
handlers.on_build_fortress = function() engine.build_structure("fortress"); refresh_hud() end
handlers.on_build_railroad = function() engine.build_structure("railroad"); refresh_hud() end

handlers.on_tax_low  = function() engine.set_tax_level(1); refresh_hud() end
handlers.on_tax_med  = function() engine.set_tax_level(2); refresh_hud() end
handlers.on_tax_high = function() engine.set_tax_level(3); refresh_hud() end

handlers.on_prov_march = function()
    engine.march_to_selected()
    close_popup()
end

-- Diplomacia y Alianzas en Lua
handlers.on_diplo_gift = function()
    if type(evaluate_lua_diplomacy) == "function" then
        UI.diplo_feedback = evaluate_lua_diplomacy(UI.diplo_target_iso, "gift")
    end
    refresh_hud()
end

handlers.on_diplo_trade = function()
    if type(evaluate_lua_diplomacy) == "function" then
        UI.diplo_feedback = evaluate_lua_diplomacy(UI.diplo_target_iso, "trade")
    end
    refresh_hud()
end

handlers.on_diplo_alliance = function()
    if type(evaluate_lua_diplomacy) == "function" then
        UI.diplo_feedback = evaluate_lua_diplomacy(UI.diplo_target_iso, "alliance")
    end
    refresh_hud()
end

handlers.on_diplo_break_alliance = function()
    if type(evaluate_lua_diplomacy) == "function" then
        UI.diplo_feedback = evaluate_lua_diplomacy(UI.diplo_target_iso, "break_alliance")
    end
    refresh_hud()
end

handlers.on_diplo_call_allies = function()
    if type(evaluate_lua_diplomacy) == "function" then
        UI.diplo_feedback = evaluate_lua_diplomacy(UI.diplo_target_iso, "call_allies")
    end
    refresh_hud()
end

handlers.on_diplo_war = function()
    engine.declare_war(UI.diplo_target_iso)
    UI.diplo_feedback = "¡Guerra declarada contra " .. UI.diplo_target_iso .. "! La IA pesada de Rust coordina los frentes."
    refresh_hud()
end

-- Parlamento (Próximamente) e Investigación Global (Próximamente)
handlers.on_parl_bill_tax = function() if type(on_parliament_bill_preview) == "function" then on_parliament_bill_preview("Reforma Tributaria del PIB") end end
handlers.on_parl_bill_def = function() if type(on_parliament_bill_preview) == "function" then on_parliament_bill_preview("Ley de Defensa Nacional") end end
handlers.on_parl_bill_fed = function() if type(on_parliament_bill_preview) == "function" then on_parliament_bill_preview("Estatuto de Autonomía Estatal") end end

handlers.on_res_branch_eco  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Industria y PIB") end end
handlers.on_res_branch_mil  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Doctrina Militar") end end
handlers.on_res_branch_log  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Logística Global") end end
handlers.on_res_branch_dip  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Estado y Diplomacia") end end

-- Mods y ajustes
handlers.on_reload_mods = function()
    local count = engine.reload_mods()
    engine.set_ui_text("mods_status_text", string.format("Mods recargados en caliente. Archivos activos: %d", count))
end

handlers.on_verify_lua = function()
    engine.set_ui_text("mods_status_text", "Motor Lua activo: " .. _VERSION .. " integrado en Rust vía mlua.")
end

handlers.on_toggle_borders = function()
    engine.toggle_borders()
    engine.set_ui_text("settings_cam_hint", "Visibilidad de fronteras 3D actualizada.")
    refresh_hud()
end
handlers.on_focus_latam = function()
    engine.focus_latam()
    engine.set_ui_text("settings_cam_hint", "Cámara centrada en Latinoamérica.")
    refresh_hud()
end
handlers.on_focus_usa = function()
    engine.focus_nation("USA")
    engine.set_ui_text("settings_cam_hint", "Cámara centrada en Norteamérica.")
    refresh_hud()
end
handlers.on_focus_europe = function()
    engine.focus_nation("ESP")
    engine.set_ui_text("settings_cam_hint", "Cámara centrada en Europa Occidental.")
    refresh_hud()
end
handlers.on_sens_down = function()
    engine.adjust_sensitivity(-0.2)
    refresh_hud()
end
handlers.on_sens_reset = function()
    local cfg = engine.get_settings_summary()
    if cfg then
        engine.adjust_sensitivity(1.0 - cfg.sensitivity)
    end
    engine.set_ui_text("settings_cam_hint", "Sensibilidad táctil restablecida a 1.0x.")
    refresh_hud()
end
handlers.on_sens_up = function()
    engine.adjust_sensitivity(0.2)
    refresh_hud()
end
handlers.on_toggle_design_downloads = function()
    local enabled = engine.toggle_design_downloads()
    engine.set_ui_text("settings_cam_hint",
        enabled and "Descarga de nuevos diseños ACEPTADA." or "Descarga de nuevos diseños DENEGADA.")
    refresh_hud()
end

handlers.on_reload_ui_settings = function()
    local count = engine.reload_mods()
    engine.set_ui_text("settings_cam_hint", string.format("Interfaz .txt y scripts recargados (%d mods activos).", count))
    refresh_hud()
end

function on_button_click(handler_name)
    local fn = handlers[handler_name]
    if fn then
        fn()
    end
end

refresh_hud()
