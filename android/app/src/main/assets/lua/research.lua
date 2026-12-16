-- lua/research.lua
-- Árbol de Investigación Global (preparado en Lua 5.5; tecnologías marcadas como Próximamente).

local selected_branch = "Industria y PIB"

function sync_research_ui()
    engine.set_ui_text("res_selected_title", "Rama seleccionada: " .. selected_branch)
    engine.set_ui_text("res_detail_body",
        "Estado del Árbol Global: PRÓXIMAMENTE\n\n" ..
        "Esta estructura permitirá a todas las naciones investigar mejoras de PIB, " ..
        "logística ferroviaria, doctrina andina y diplomacia avanzada.\n" ..
        "Los modders podrán añadir tecnologías directamente en common/ y lua/research.lua."
    )
end

function on_select_research_branch(branch_name)
    selected_branch = branch_name
    sync_research_ui()
end
