-- lua/ui_controller.lua
-- Controlador principal de interfaz, tiempo real, batallones y marchas en el mapa,
-- banderas nacionales, presets gráficos (Patata a Max + Filtro Cinemático),
-- alianzas, modo aleatorio, Parlamento e Investigación (Lua 5.5).

local UI = {}

UI.current_screen = "main_menu"
UI.previous_screen = "main_menu"
UI.active_popup = nil
UI.selected_nation_iso = "BRA"
UI.diplo_target_iso = "ARG"
UI.diplo_feedback = "Selecciona o toca un país en el mapa para negociar alianzas y tratados."
UI.active_event = nil
UI.random_mode = false
UI.selected_unit_id = "infantry"
UI.recruit_qty = 1
UI.military_feedback = "Elige la cantidad (1x, 3x o 5x) y pulsa CONFIRMAR RECLUTAMIENTO."
UI.mods_feedback = "Motor activo: " .. _VERSION .. " integrado en Rust vía mlua."
UI.saves_feedback = "Elige una ranura para guardar o cargar tu campaña."
UI.saves_return_screen = "main_menu"

local DEFAULT_UNITS = {
    infantry = {
        id = "infantry",
        name = "Batallón de Infantería",
        cost_gold = 140,
        cost_manpower = 450,
        attack = 12,
        defense = 15,
        speed = 2,
        andes_bonus = 1.0,
    },
}

local function get_infantry_spec()
    if type(engine.get_units_list) == "function" then
        local ok, units = pcall(engine.get_units_list)
        if ok and type(units) == "table" and units.infantry then
            return units.infantry
        end
    end
    return DEFAULT_UNITS.infantry
end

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
        local bats = player.total_battalions or player.total_divisions or 0
        local eff_troops = player.effective_troops or (bats * 800)
        local active_marches = player.active_marches or 0

        engine.set_ui_text("hud_player_flag", player.iso)
        engine.set_ui_text("hud_nation_name", player.short_name)
        engine.set_ui_text("hud_treasury", string.format("Tesoro: %d (+%d/m)", player.treasury, player.net_income))
        engine.set_ui_text("hud_belligerence", string.format("Belic: %d", player.belligerence or 0))
        engine.set_ui_text("hud_gdp_pop", string.format("PIB: %s | Pob: %s", format_gdp(player.gdp_md), format_pop(player.population)))
        engine.set_ui_text("hud_manpower", string.format("Reclutas: %s | %d bat.", format_pop(player.manpower), bats))
        local speed_txt = player.is_paused and "PAUSA" or ("x" .. tostring(player.speed))
        engine.set_ui_text("hud_clock_date", string.format("%s • %s", player.date_label, speed_txt))
        engine.set_ui_text("btn_pause_label", player.is_paused and "REANUDAR" or "PAUSA")

        local has_origin = (player.march_origin_prov_id or 0) > 0
        if has_origin then
            engine.set_ui_text("hud_march_status", string.format(
                "MARCHA DESDE %s: Toca un estado destino en el mapa",
                player.march_origin_name or "origen"
            ))
            engine.set_ui_text("style_btn_cancel_march", "bg_button_danger")
            engine.set_ui_text("btn_cancel_march_txt", "CANCELAR")
        else
            local notice = player.military_notice
            if notice and notice ~= "" then
                engine.set_ui_text("hud_march_status", notice)
            else
                engine.set_ui_text("hud_march_status", string.format(
                    "Fuerza activa: %d bat. (~%s efec.) • En marcha: %d",
                    bats, format_pop(eff_troops), active_marches
                ))
            end
            engine.set_ui_text("style_btn_cancel_march", "bg_button")
            engine.set_ui_text("btn_cancel_march_txt", "LIMPIAR")
        end

        local prov = engine.get_selected_province()
        local deploy_target = player.capital_name or "Capital"
        local deploy_note = " (Capital)"
        if prov and prov.owner_iso == player.iso then
            deploy_target = prov.name
            deploy_note = " (Estado seleccionado)"
        end

        engine.set_ui_text("military_summary", string.format(
            "Líder: %s\nRasgo: %s\nBatallones: %d (~%s efec.) | Moral: %d%%\nTesoro: %d Oro | Reclutas: %s\nDespliegue: %s%s",
            player.president_name, player.trait_label, bats, format_pop(eff_troops), player.avg_morale or 100,
            player.treasury, format_pop(player.manpower), deploy_target, deploy_note
        ))

        local u = get_infantry_spec()
        local qty = UI.recruit_qty or 1
        local total_gold = u.cost_gold * qty
        local total_mp = u.cost_manpower * qty
        local can_gold = player.treasury >= total_gold
        local can_mp = player.manpower >= total_mp
        local status_txt = (can_gold and can_mp)
            and string.format("Listo para reclutar %dx", qty)
            or (not can_gold and string.format("Falta Oro (%d req.)", total_gold)
                or string.format("Faltan reclutas (%d req.)", total_mp))

        engine.set_ui_text("mil_selected_unit_title", "• " .. u.name)
        engine.set_ui_text("mil_selected_unit_stats", string.format(
            "Unitario: %d Oro • %d Rec. (~800 efec.)\nAtaque: %d | Defensa: %d | Vel: %d\nTerreno: Estándar global\nEstado: %s",
            u.cost_gold, u.cost_manpower, u.attack, u.defense, u.speed, status_txt
        ))
        engine.set_ui_text("mil_confirm_btn_text", string.format(
            qty == 1 and "CONFIRMAR: %dx BATALLÓN" or "CONFIRMAR: %dx BATALLONES",
            qty
        ))
        engine.set_ui_text("mil_recruit_feedback", UI.military_feedback)

        engine.set_ui_text("style_rec_inf", "bg_button_active")
        engine.set_ui_text("btn_unit_infantry", "• Batallón de Infantería [ACTIVO]")
        engine.set_ui_text("mil_infantry_subtitle", string.format(
            "Batallón regular de línea (~800 efectivos).\n%d Oro y %d Reclutas por batallón.",
            u.cost_gold, u.cost_manpower
        ))

        for _, q in ipairs({ 1, 3, 5 }) do
            local active = (qty == q)
            engine.set_ui_text("style_btn_qty_" .. q, active and "bg_button_active" or "bg_button")
            engine.set_ui_text("btn_qty_" .. q .. "_text", active and (q .. "x [OK]") or (q .. "x Bat."))
        end

        engine.set_ui_text("mil_order_summary", string.format(
            "Unidad: %s (%dx)\nCosto total: %d Oro | %d Reclutas\nPoder añadido: +%d | Despliegue: %s",
            u.name, qty, total_gold, total_mp, u.attack * qty, deploy_target
        ))
        engine.set_ui_text("mil_hint_text",
            "1. Revisa la ficha del Batallón y elige 1x, 3x o 5x.\n" ..
            "2. Pulsa CONFIRMAR a la izquierda para desplegar en el mapa.")

        engine.set_ui_text("economy_summary", string.format(
            "PIB Nacional: %s\nPoblación Civil: %s\nIngresos fiscales/mes: +%d Oro\nMantenimiento: -%d Oro | Neto: +%d Oro",
            format_gdp(player.gdp_md), format_pop(player.population), player.gross_income, player.army_upkeep, player.net_income
        ))
        local tax_names = { [1] = "Baja (75%)", [2] = "Media (100%)", [3] = "Alta (130%)" }
        engine.set_ui_text("tax_policy_label", "Presión Fiscal: " .. (tax_names[player.tax_level] or "Media"))

        local allies = engine.get_active_allies_summary()
        engine.set_ui_text("diplo_allies_summary", string.format(
            "%s\nBelicosidad actual: %d (-1/mes)\nReclamaciones activas: %d",
            allies or "Alianzas activas: Ninguna",
            player.belligerence or 0,
            player.active_claims_count or 0
        ))
    end

    local sel_ns = engine.get_nation_info(UI.selected_nation_iso)
    if sel_ns then
        engine.set_ui_text("selected_nation_flag", sel_ns.iso)
        engine.set_ui_text("selected_nation_title", "Nación: " .. sel_ns.name)
        engine.set_ui_text("selected_nation_stats", string.format(
            "PIB: %s | Pob: %s | Estados: %d\nPresidente: %s",
            format_gdp(sel_ns.gdp_md), format_pop(sel_ns.population), sel_ns.province_count, sel_ns.president_name
        ))
    end
    engine.set_ui_text("ns_mode_btn_text", UI.random_mode and "MODO: PRESIDENTES ALEATORIOS" or "MODO: HISTÓRICO BASE")

    local prov = engine.get_selected_province()
    if prov then
        local p_bats = prov.battalions or prov.divisions or 0
        local t_lbl = prov.terrain_label or prov.terrain or "Llanura"
        local atk_pct = prov.terrain_attack_pct or 0
        local def_pct = prov.terrain_defense_pct or 0
        local cap_tag = prov.is_capital and " • Capital" or ""
        engine.set_ui_text("prov_popup_flag", prov.owner_iso)
        engine.set_ui_text("selected_province_summary", string.format("Estado activo: %s (%s)", prov.name, prov.owner_name))
        engine.set_ui_text("prov_popup_name", prov.is_capital and (prov.name .. " [CAPITAL]") or prov.name)
        engine.set_ui_text("prov_popup_owner", string.format("País: %s%s • %s", prov.owner_name, cap_tag, t_lbl))

        local extra_line = ""
        if prov.battle then
            extra_line = string.format(
                "\nCombate (%dd): %s %d (%d%%) vs %s %d (%d%%)",
                prov.battle.days_elapsed,
                prov.battle.attacker_iso, prov.battle.attacker_battalions, prov.battle.attacker_morale or 100,
                prov.battle.defender_iso, prov.battle.defender_battalions, prov.battle.defender_morale or 100
            )
        elseif prov.has_claim then
            extra_line = "\nReclamación lista (Guerra +5 | Toma +20 belic.)"
        elseif (prov.claim_fab_days_remaining or 0) > 0 then
            extra_line = string.format(
                "\nReuniendo pruebas: faltan %d/%d días",
                prov.claim_fab_days_remaining, prov.claim_fab_total_days
            )
        end

        local garrison_line = (p_bats > 0)
            and string.format("Guarnición: %d bat. (~%s) | Moral: %d%%", p_bats, format_pop(p_bats * 800), prov.morale or 100)
            or "Guarnición: 0 batallones"

        engine.set_ui_text("prov_popup_stats", string.format(
            "Terreno: Atq %+d%% | Def %+d%% | Edif: %d\nPob: %s | PIB: %s\n%s%s",
            atk_pct, def_pct, prov.buildings,
            format_pop(prov.population), format_gdp(prov.gdp_md),
            garrison_line, extra_line
        ))

        local is_own = (player and prov.owner_iso == player.iso)
        local can_origin = (is_own and p_bats > 0)
        engine.set_ui_text("style_pp_btn_origin", can_origin and "bg_button_active" or "bg_button")

        if is_own then
            engine.set_ui_text("prov_claim_btn_txt", "TERRITORIO PROPIO")
            engine.set_ui_text("style_pp_btn_claim", "bg_button")
        elseif prov.has_claim then
            engine.set_ui_text("prov_claim_btn_txt", "EN RECLAMACIÓN (+5 guerra / +20 toma)")
            engine.set_ui_text("style_pp_btn_claim", "bg_button_primary")
        elseif (prov.claim_fab_days_remaining or 0) > 0 then
            engine.set_ui_text("prov_claim_btn_txt", string.format(
                "REUNIENDO PRUEBAS (%d/%d d.)",
                prov.claim_fab_days_remaining, prov.claim_fab_total_days
            ))
            engine.set_ui_text("style_pp_btn_claim", "bg_button_active")
        else
            engine.set_ui_text("prov_claim_btn_txt", "REUNIR PRUEBAS REALES/FALSAS")
            engine.set_ui_text("style_pp_btn_claim", "bg_button")
        end
    end

    if type(engine.get_pending_border_prompt) == "function" then
        local bp = engine.get_pending_border_prompt()
        if bp then
            engine.set_ui_text("border_target_flag", bp.target_iso)
            engine.set_ui_text("border_warning_body", string.format(
                "El territorio %s pertenece a %s.\n\n" ..
                "Tus batallones no cruzarán sin permiso. Puedes pedir un Pacto de Pase Territorial o declarar la guerra.\n\n" ..
                "Declarar guerra aquí suma +%d de belicosidad%s.",
                bp.target_prov_name, bp.target_name, bp.war_belligerence_cost,
                bp.war_belligerence_cost <= 5 and " (tienes reclamación)." or " (sin reclamación)."
            ))
            engine.set_ui_text("border_war_btn_txt", string.format("DECLARAR GUERRA (+%d BELIC.)", bp.war_belligerence_cost))
        end
    end

    if type(engine.get_pending_capitulation) == "function" then
        local cap = engine.get_pending_capitulation()
        if cap then
            engine.set_ui_text("cap_loser_flag", cap.loser_iso)
            engine.set_ui_text("cap_title_text", "¡CAPITULACIÓN DE " .. string.upper(cap.loser_name) .. "!")
            engine.set_ui_text("cap_body_text", string.format(
                "%s agotó sus recursos y tropas y ha capitulado ante ti.\n\n" ..
                "Territorios restantes: %d (en reclamación: %d).\n" ..
                "• Cada territorio en reclamación suma +20 belicosidad.\n" ..
                "• Cada territorio SIN reclamación suma +80 belicosidad.\n" ..
                "• Reparaciones disponibles: +%d Oro.",
                cap.loser_name, cap.total_remaining_provs, cap.claimed_count, cap.reparations_gold
            ))
            engine.set_ui_text("cap_btn_claims_txt", string.format(
                "ANEXAR %d RECLAMACIONES (+%d BELIC.) + %d ORO",
                cap.claimed_count, cap.bell_claims, cap.reparations_gold
            ))
            engine.set_ui_text("cap_btn_all_txt", string.format(
                "ANEXIÓN TOTAL: %d TERRITORIOS (+%d BELIC.)",
                cap.total_remaining_provs, cap.bell_all
            ))
            engine.set_ui_text("cap_btn_rep_txt", string.format(
                "FIRMAR PAZ Y REPARACIONES (+%d ORO, +0 BELIC.)",
                cap.reparations_gold
            ))
        end
    end

    if type(engine.list_save_slots) == "function" then
        local slots = engine.list_save_slots()
        local auto_on = player and (player.autosave_enabled ~= false) or true
        engine.set_ui_text("saves_autosave_btn", auto_on and "AUTO-GUARDADO MENSUAL: ON" or "AUTO-GUARDADO MENSUAL: OFF")
        engine.set_ui_text("style_sv_auto_tog", auto_on and "bg_button_active" or "bg_button")
        if slots then
            for _, s in ipairs(slots) do
                local idx = s.slot
                engine.set_ui_text("save_flag_" .. idx, s.exists and s.nation_iso or "")
                if s.exists then
                    local kind = s.is_autosave and "AUTO-GUARDADO" or ("RANURA " .. idx)
                    engine.set_ui_text("save_title_" .. idx, string.format("%s • %s (%s)", kind, s.nation_name, s.date_label))
                    engine.set_ui_text("save_info_" .. idx, string.format(
                        "Tesoro: %d Oro | Batallones: %d | Belicosidad: %d\n%s",
                        s.treasury, s.battalions, s.belligerence, s.saved_at_label
                    ))
                else
                    engine.set_ui_text("save_title_" .. idx, s.is_autosave and "AUTO-GUARDADO MENSUAL (VACÍO)" or ("RANURA MANUAL " .. idx .. " (VACÍA)"))
                    engine.set_ui_text("save_info_" .. idx, s.saved_at_label or "Sin partida guardada.")
                end
            end
        end
        engine.set_ui_text("saves_feedback", UI.saves_feedback)
    end

    local target = engine.get_nation_info(UI.diplo_target_iso)
    if target then
        local rel = engine.get_relation(UI.diplo_target_iso)
        local state_lbl = rel.at_war and "EN GUERRA"
            or (rel.allied and "ALIADO"
            or (rel.military_access and "Pase Territorial"
            or (rel.trade and "Pacto Comercial" or "Neutral")))
        local claim_note = rel.has_claim_on_target and " | Con Reclamación" or ""
        engine.set_ui_text("diplo_target_flag", target.iso)
        engine.set_ui_text("diplo_target_name", string.format("%s (%s)", target.name, target.iso))
        engine.set_ui_text("diplo_target_status", string.format(
            "Relación: %+d (%s%s) | PIB: %s\nLíder: %s",
            rel.score, state_lbl, claim_note, format_gdp(target.gdp_md), target.president_name
        ))
        engine.set_ui_text("diplo_pass_btn_txt",
            rel.military_access and "REVOCAR PASE TERRITORIAL" or "PEDIR PACTO DE PASE TERRITORIAL")
        engine.set_ui_text("style_dip_act_pass",
            rel.military_access and "bg_button_primary" or "bg_button_active")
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

        local cur_gfx = cfg.graphics_quality or "high"
        local gfx_lbl = cfg.graphics_label or "Altos"
        local cin_on = (cfg.cinematic_filter == true)
        for _, gid in ipairs({ "potato", "ultra_low", "low", "medium", "high", "max" }) do
            local active = (cur_gfx == gid)
            local st = "bg_button"
            if active then
                st = (gid == "max") and "bg_button_primary" or "bg_button_active"
            end
            engine.set_ui_text("style_btn_gfx_" .. gid, st)
        end
        engine.set_ui_text("settings_gfx_val", gfx_lbl)
        engine.set_ui_text("settings_cinematic_btn", cin_on and "FILTRO CINEMÁTICO: ON" or "FILTRO CINEMÁTICO: OFF")
        engine.set_ui_text("style_btn_tog_cinematic", cin_on and "bg_button_primary" or "bg_button")

        engine.set_ui_text("settings_summary", string.format(
            "API: OpenGL ES 3.0\nCalidad: %s | Filtro: %s\nEstados: %d | Fronteras: %s\nSensibilidad: %.1fx | Lua: %s\nMods activos: %d",
            gfx_lbl, cin_on and "HDR+Bloom" or "Desactivado",
            cfg.province_count, borders_txt, cfg.sensitivity, _VERSION, cfg.active_mods
        ))
        engine.set_ui_text("settings_design_dl_btn",
            cfg.design_downloads_enabled and "DISEÑOS: ACEPTADOS" or "DISEÑOS: DENEGADOS")
        engine.set_ui_text("style_btn_tog_design_dl",
            cfg.design_downloads_enabled and "bg_button_active" or "bg_button_danger")
        engine.set_ui_text("settings_design_dl_status",
            "Estado: " .. (cfg.design_download_status or "Listo"))

        engine.set_ui_text("mods_badge_count", string.format("%d MODS ACTIVOS", cfg.active_mods))
        engine.set_ui_text("mods_path_only", cfg.mods_dir)
        engine.set_ui_text("mods_feedback_text", UI.mods_feedback)
        engine.set_ui_text("mods_subfolders_text",
            "• gui/*.txt — Pantallas, botones, colores y tema\n" ..
            "• lua/*.lua — Render SDF, eventos, IA y menús\n" ..
            "• common/*.txt — Naciones, unidades y edificios\n" ..
            "• data/*.txt — Provincias y adyacencias del mapa")

        local files = cfg.mod_files or {}
        if #files == 0 then
            engine.set_ui_text("mods_file_list",
                "No hay archivos personalizados en mods/.\n\n" ..
                "El juego usa los archivos base del APK.\n" ..
                "Si descargas diseños desde Ajustes o copias .txt / .lua en esta carpeta, aparecerán listados aquí.")
        else
            local lines = {}
            local max_show = math.min(#files, 10)
            for i = 1, max_show do
                lines[#lines + 1] = "• " .. files[i]
            end
            if #files > max_show then
                lines[#lines + 1] = string.format("... y %d archivos más", #files - max_show)
            end
            engine.set_ui_text("mods_file_list", table.concat(lines, "\n"))
        end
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
    if UI.current_screen == "campaign" and UI.active_popup ~= "event_modal" then
        UI.active_popup = "province_info"
        engine.set_popup("province_info")
    end
    pcall(refresh_hud)
end

function on_hud_sync()
    refresh_hud()
end

function on_border_permission_needed()
    if UI.current_screen == "campaign" then
        open_popup("border_warning")
    else
        pcall(refresh_hud)
    end
end

function on_capitulation_pending()
    if UI.current_screen == "campaign" then
        engine.set_paused(true)
        open_popup("capitulation_modal")
    else
        pcall(refresh_hud)
    end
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
handlers.on_open_saves      = function()
    UI.saves_return_screen = (UI.current_screen == "campaign") and "campaign" or "main_menu"
    goto_screen("saves")
end
handlers.on_back_from_saves = function()
    goto_screen(UI.saves_return_screen or "main_menu")
end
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

-- Selección previa, cantidad (1x/3x/5x) y confirmación de reclutamiento de Batallones
handlers.on_select_unit_infantry = function()
    UI.selected_unit_id = "infantry"
    UI.military_feedback = string.format(
        "Batallón de Infantería seleccionado (%dx). Pulsa CONFIRMAR para desplegar.",
        UI.recruit_qty or 1
    )
    refresh_hud()
end

local function select_recruit_qty(qty)
    UI.selected_unit_id = "infantry"
    UI.recruit_qty = qty
    UI.military_feedback = string.format(
        "Orden preparada: %dx %s. Pulsa CONFIRMAR.",
        qty, qty == 1 and "Batallón" or "Batallones"
    )
    refresh_hud()
end

handlers.on_select_qty_1 = function() select_recruit_qty(1) end
handlers.on_select_qty_3 = function() select_recruit_qty(3) end
handlers.on_select_qty_5 = function() select_recruit_qty(5) end

handlers.on_confirm_recruit = function()
    local u = get_infantry_spec()
    local qty = UI.recruit_qty or 1
    local recruited = 0

    for _ = 1, qty do
        local before = engine.get_player_summary()
        local before_bats = before and (before.total_battalions or before.total_divisions) or 0
        local ok = engine.recruit_unit("infantry")
        local after = engine.get_player_summary()
        local after_bats = after and (after.total_battalions or after.total_divisions) or before_bats
        if ok == true or (ok == nil and after_bats > before_bats) then
            recruited = recruited + 1
        else
            break
        end
    end

    local player = engine.get_player_summary()
    if recruited > 0 then
        local prov = engine.get_selected_province()
        local dest = (prov and player and prov.owner_iso == player.iso) and prov.name
            or (player and player.capital_name or "tu capital")
        if recruited == qty then
            UI.military_feedback = string.format(
                "¡Reclutamiento confirmado! %dx %s en %s.",
                recruited, recruited == 1 and "Batallón desplegado" or "Batallones desplegados", dest
            )
        else
            UI.military_feedback = string.format(
                "Desplegados %dx de %dx batallones en %s (límite de recursos).",
                recruited, qty, dest
            )
        end
    else
        if player and player.treasury < u.cost_gold then
            UI.military_feedback = string.format("No alcanza el Oro: necesitas %d Oro por batallón.", u.cost_gold)
        elseif player and player.manpower < u.cost_manpower then
            UI.military_feedback = string.format("Falta mano de obra: necesitas %d reclutas por batallón.", u.cost_manpower)
        else
            UI.military_feedback = "No se pudo completar el reclutamiento en este momento."
        end
    end
    refresh_hud()
end

-- Compatibilidad con handlers previos
handlers.on_select_unit_andean    = handlers.on_select_unit_infantry
handlers.on_select_unit_artillery = handlers.on_select_unit_infantry
handlers.on_select_unit_armored   = handlers.on_select_unit_infantry
handlers.on_recruit_infantry      = handlers.on_select_unit_infantry
handlers.on_recruit_andean        = handlers.on_select_unit_infantry
handlers.on_recruit_artillery     = handlers.on_select_unit_infantry
handlers.on_recruit_armored       = handlers.on_select_unit_infantry

handlers.on_build_factory  = function() engine.build_structure("factory"); refresh_hud() end
handlers.on_build_port     = function() engine.build_structure("trade_port"); refresh_hud() end
handlers.on_build_fortress = function() engine.build_structure("fortress"); refresh_hud() end
handlers.on_build_railroad = function() engine.build_structure("railroad"); refresh_hud() end

handlers.on_tax_low  = function() engine.set_tax_level(1); refresh_hud() end
handlers.on_tax_med  = function() engine.set_tax_level(2); refresh_hud() end
handlers.on_tax_high = function() engine.set_tax_level(3); refresh_hud() end

-- Movimiento de batallones en tiempo real sobre el mapa 3D
handlers.on_prov_select_march_origin = function()
    local prov = engine.get_selected_province()
    if prov and type(engine.set_march_origin) == "function" then
        local ok = engine.set_march_origin(prov.id)
        if ok then
            close_popup()
            return
        end
    end
    refresh_hud()
end

handlers.on_cancel_march = function()
    if type(engine.cancel_march_origin) == "function" then
        engine.cancel_march_origin()
    end
    refresh_hud()
end

handlers.on_prov_march = function()
    local status = engine.march_to_selected()
    if status == "needs_border" then
        open_popup("border_warning")
        return
    end
    close_popup()
end

handlers.on_prov_fabricate_claim = function()
    local prov = engine.get_selected_province()
    if prov and type(engine.start_claim_fabrication) == "function" then
        engine.start_claim_fabrication(prov.id)
    end
    refresh_hud()
end

handlers.on_border_declare_war = function()
    if type(engine.resolve_border_prompt) == "function" then
        engine.resolve_border_prompt("war")
    end
    close_popup()
end

handlers.on_border_request_pass = function()
    if type(engine.resolve_border_prompt) == "function" then
        engine.resolve_border_prompt("pass")
    end
    close_popup()
end

handlers.on_border_cancel = function()
    if type(engine.resolve_border_prompt) == "function" then
        engine.resolve_border_prompt("cancel")
    end
    close_popup()
end

handlers.on_cap_annex_claims = function()
    if type(engine.resolve_capitulation) == "function" then
        engine.resolve_capitulation("annex_claims")
    end
    close_popup()
end

handlers.on_cap_annex_all = function()
    if type(engine.resolve_capitulation) == "function" then
        engine.resolve_capitulation("annex_all")
    end
    close_popup()
end

handlers.on_cap_reparations = function()
    if type(engine.resolve_capitulation) == "function" then
        engine.resolve_capitulation("reparations")
    end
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

handlers.on_diplo_pass = function()
    if type(evaluate_lua_diplomacy) == "function" then
        UI.diplo_feedback = evaluate_lua_diplomacy(UI.diplo_target_iso, "military_access")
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
    local rel = engine.get_relation(UI.diplo_target_iso)
    local cost = (rel and rel.has_claim_on_target) and 5 or 10
    engine.declare_war(UI.diplo_target_iso)
    UI.diplo_feedback = string.format(
        "¡Guerra declarada contra %s (+%d belicosidad)! La IA de Rust coordina los frentes.",
        UI.diplo_target_iso, cost
    )
    refresh_hud()
end

-- Sistema de Guardado (1 Auto-guardado mensual + 3 Ranuras Manuales)
handlers.on_toggle_autosave = function()
    if type(engine.toggle_autosave) == "function" then
        local on = engine.toggle_autosave()
        UI.saves_feedback = on
            and "Auto-guardado mensual ACTIVADO (se guarda al final de cada mes)."
            or "Auto-guardado mensual DESACTIVADO."
    end
    refresh_hud()
end

local function handle_save_slot(slot)
    if type(engine.save_game_slot) == "function" then
        local ok, msg = engine.save_game_slot(slot)
        UI.saves_feedback = msg or (ok and "Partida guardada." or "Error al guardar.")
    end
    refresh_hud()
end

local function handle_load_slot(slot)
    if type(engine.load_game_slot) == "function" then
        local ok, msg = engine.load_game_slot(slot)
        UI.saves_feedback = msg or (ok and "Partida cargada." or "Error al cargar.")
        if ok then
            local p = engine.get_player_summary()
            if p and p.iso then
                engine.focus_nation(p.iso)
            end
            goto_screen("campaign")
            return
        end
    end
    refresh_hud()
end

local function handle_delete_slot(slot)
    if type(engine.delete_save_slot) == "function" then
        local _, msg = engine.delete_save_slot(slot)
        UI.saves_feedback = msg or "Ranura limpiada."
    end
    refresh_hud()
end

handlers.on_save_slot_1 = function() handle_save_slot(1) end
handlers.on_save_slot_2 = function() handle_save_slot(2) end
handlers.on_save_slot_3 = function() handle_save_slot(3) end

handlers.on_load_slot_0 = function() handle_load_slot(0) end
handlers.on_load_slot_1 = function() handle_load_slot(1) end
handlers.on_load_slot_2 = function() handle_load_slot(2) end
handlers.on_load_slot_3 = function() handle_load_slot(3) end

handlers.on_delete_slot_1 = function() handle_delete_slot(1) end
handlers.on_delete_slot_2 = function() handle_delete_slot(2) end
handlers.on_delete_slot_3 = function() handle_delete_slot(3) end

-- Parlamento (Próximamente) e Investigación Global (Próximamente)
handlers.on_parl_bill_tax = function() if type(on_parliament_bill_preview) == "function" then on_parliament_bill_preview("Reforma Tributaria del PIB") end end
handlers.on_parl_bill_def = function() if type(on_parliament_bill_preview) == "function" then on_parliament_bill_preview("Ley de Defensa Nacional") end end
handlers.on_parl_bill_fed = function() if type(on_parliament_bill_preview) == "function" then on_parliament_bill_preview("Estatuto de Autonomía Estatal") end end

handlers.on_res_branch_eco  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Industria y PIB") end end
handlers.on_res_branch_mil  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Doctrina Militar") end end
handlers.on_res_branch_log  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Logística Global") end end
handlers.on_res_branch_dip  = function() if type(on_select_research_branch) == "function" then on_select_research_branch("Estado y Diplomacia") end end

-- Mods y ajustes gráficos
handlers.on_reload_mods = function()
    local count = engine.reload_mods()
    UI.mods_feedback = string.format("Mods recargados en caliente correctamente (%d archivos activos).", count)
    refresh_hud()
end

handlers.on_verify_lua = function()
    UI.mods_feedback = string.format("Prueba correcta: %s activo en Rust (mlua) con recarga SDF.", _VERSION)
    refresh_hud()
end

local function set_gfx_preset(preset_id)
    if type(engine.set_graphics_quality) == "function" then
        local lbl = engine.set_graphics_quality(preset_id)
        engine.set_ui_text("settings_cam_hint", "Calidad gráfica aplicada: " .. tostring(lbl))
    end
    refresh_hud()
end

handlers.on_gfx_potato    = function() set_gfx_preset("potato") end
handlers.on_gfx_ultra_low = function() set_gfx_preset("ultra_low") end
handlers.on_gfx_low       = function() set_gfx_preset("low") end
handlers.on_gfx_medium    = function() set_gfx_preset("medium") end
handlers.on_gfx_high      = function() set_gfx_preset("high") end
handlers.on_gfx_max       = function() set_gfx_preset("max") end

handlers.on_toggle_cinematic_filter = function()
    if type(engine.toggle_cinematic_filter) == "function" then
        local enabled = engine.toggle_cinematic_filter()
        engine.set_ui_text("settings_cam_hint",
            enabled and "Filtro Cinemático (HDR + Bloom + ACES) activado."
            or "Filtro Cinemático desactivado para priorizar FPS y batería.")
    end
    refresh_hud()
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
    if type(engine.toggle_design_downloads) == "function" then
        local enabled = engine.toggle_design_downloads()
        engine.set_ui_text("settings_cam_hint",
            enabled and "Descarga de nuevos diseños ACEPTADA." or "Descarga de nuevos diseños DENEGADA.")
    else
        engine.set_ui_text("settings_cam_hint", "Actualiza el APK para activar descargas OTA de diseños.")
    end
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
