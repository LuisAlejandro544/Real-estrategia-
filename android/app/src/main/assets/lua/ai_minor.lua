-- lua/ai_minor.lua
-- Lógica de IA ligera / menor ejecutada en Lua 5.5 (moddeable).
-- En modo Tiempo Real, Rust ejecuta ticks diarios de movimiento/economía y llama a
-- `run_ai_minor_month()` una vez al mes para evitar lag en el teléfono.
-- El reclutamiento realista limita los batallones de cada país a sus centros urbanos principales
-- (capital + grandes ciudades estratégicas), nunca en todas las provincias rurales.

function evaluate_lua_diplomacy(target_iso, proposal_type)
    local target = engine.get_nation_info(target_iso)
    local player = engine.get_player_summary()
    if not target or not player then
        return "Nación objetivo no disponible."
    end
    if target_iso == player.iso then
        return "No puedes negociar un tratado contigo mismo."
    end

    local rel = engine.get_relation(target_iso)
    if proposal_type == "break_alliance" then
        if not rel.allied then
            return "No existe una alianza activa con " .. target.short_name .. "."
        end
        engine.set_alliance(target_iso, false)
        engine.modify_relation(target_iso, -30)
        return "Alianza disuelta con " .. target.short_name .. " (-30 relación)."
    end

    if proposal_type == "call_allies" then
        local joined = engine.call_allies_to_war(target_iso)
        return string.format("Llamado a aliados enviado: %d naciones aliadas se sumaron al frente.", joined)
    end

    if rel.at_war then
        return target.short_name .. " rechaza tratados mientras exista guerra abierta."
    end

    local bell_penalty = math.floor((player.belligerence or 0) / 15) * 4

    if proposal_type == "gift" then
        if player.treasury < 150 then
            return "Necesitas 150 Oro en el tesoro para enviar una misión diplomática."
        end
        engine.add_player_resources(-150, 0, 0)
        engine.modify_relation(target_iso, 18)
        return "Misión diplomática enviada a " .. target.short_name .. " (+18 relación)."
    elseif proposal_type == "military_access" then
        if rel.military_access then
            engine.set_territorial_pass(target_iso, false)
            return "Pacto de Pase Territorial revocado con " .. target.short_name .. "."
        end
        local threshold = -5 + bell_penalty
        if player.trait_id == "diplomat" then
            threshold = threshold - 15
        end
        if rel.score >= threshold then
            engine.set_territorial_pass(target_iso, true)
            engine.modify_relation(target_iso, 6)
            return target.short_name .. " aceptó el Pacto de Pase Territorial (+6 relación). Tus tropas ya pueden cruzar."
        else
            return target.short_name .. string.format(" rechazó el pase territorial (req: %+d, actual: %+d).", threshold, rel.score)
        end
    elseif proposal_type == "trade" then
        local threshold = ((target.personality == "maritime_trade" or target.personality == "expansionist_trade") and -15 or 5) + bell_penalty
        if player.trait_id == "diplomat" then
            threshold = threshold - 15
        end
        if rel.score >= threshold then
            engine.set_trade_pact(target_iso, true)
            engine.modify_relation(target_iso, 12)
            return target.short_name .. " aceptó el Pacto Comercial (+12 relación, +PIB comercial)."
        else
            return target.short_name .. " rechazó el pacto (mejora la relación o reduce tu belicosidad)."
        end
    elseif proposal_type == "alliance" then
        if rel.allied then
            return "Ya tienes una alianza defensiva activa con " .. target.short_name .. "."
        end
        local min_rel = ((target.region == player.region) and 15 or 25) + bell_penalty
        if player.trait_id == "diplomat" then
            min_rel = min_rel - 15
        end
        if rel.score >= min_rel then
            engine.set_alliance(target_iso, true)
            engine.modify_relation(target_iso, 22)
            return "¡Alianza creada con " .. target.short_name .. "! Se coordinarán ante guerras."
        else
            return target.short_name .. string.format(" requiere relación +%d para crear alianza (actual: %+d).", min_rel, rel.score)
        end
    end
    return "Propuesta procesada."
end

function run_ai_minor_month()
    local nations = engine.list_ai_nations()
    if not nations then
        return
    end

    for _, n in ipairs(nations) do
        if not n.at_war then
            if n.treasury > 520 and n.province_count > 0 then
                if n.personality == "maritime_trade" or n.personality == "expansionist_trade" then
                    engine.ai_build_capital(n.iso, "trade_port")
                else
                    engine.ai_build_capital(n.iso, "factory")
                end
            elseif n.treasury > 340 and (n.battalions or n.divisions or 0) < (n.battalion_cap or 6) then
                if type(engine.ai_recruit_realistic) == "function" then
                    engine.ai_recruit_realistic(n.iso, "infantry")
                else
                    engine.ai_recruit_capital(n.iso, "infantry")
                end
            end
        else
            -- Delegar pathfinding A*, reclutamiento realista y marchas en tiempo real a Rust
            engine.run_heavy_war_ai(n.iso)
        end
    end
end
