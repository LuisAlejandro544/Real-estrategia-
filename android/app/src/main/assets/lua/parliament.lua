-- lua/parliament.lua
-- Controlador base del Sistema de Parlamento (preparado para futura activación en Lua 5.5).
-- Por ahora muestra la composición de escaños del congreso/parlamento, presidente actual,
-- partido gobernante y proyectos de ley marcados como "Próximamente".

function sync_parliament_ui()
    local player = engine.get_player_summary()
    if not player then
        return
    end

    engine.set_ui_text("parl_leader_info", string.format(
        "Presidente: %s\nPartido de Gobierno: %s • Rasgo: %s",
        player.president_name, player.party_name, player.trait_label
    ))

    engine.set_ui_text("parl_seats_info", string.format(
        "Distribución de 100 Escaños:\n• Oficialismo (%s): %d escaños\n• Oposición Liberal: %d escaños\n• Bloque Social: %d escaños\n• Ala Nacionalista: %d escaños\n\nAprobación Legislativa: %d%%",
        player.party_name,
        player.seats_gov,
        player.seats_lib,
        player.seats_soc,
        player.seats_nat,
        player.stability
    ))

    engine.set_ui_text("parl_status_msg", "Estructura legislativa lista. Las votaciones de leyes estarán activas en una futura actualización.")
end

function on_parliament_bill_preview(bill_name)
    engine.set_ui_text("parl_status_msg", "Proyecto '" .. bill_name .. "': PRÓXIMAMENTE (Parlamento en fase preparatoria).")
end
