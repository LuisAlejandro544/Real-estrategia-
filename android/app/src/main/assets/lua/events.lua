-- lua/events.lua
-- Eventos narrativos y estratégicos moddeables en tiempo real (Lua 5.5).

local fired_events = {}

function reset_turn_events()
    fired_events = {}
end

function check_month_events(player)
    if not player then
        return nil
    end

    if player.month_index == 2 and not fired_events["cumbre_austral"] then
        fired_events["cumbre_austral"] = true
        return {
            title = "CUMBRE DE INTEGRACIÓN AUSTRAL",
            body = "Delegaciones comerciales de Sudamérica y el Caribe proponen reducir aranceles fronterizos e impulsar el PIB regional.",
            opt_a_label = "Firmar acuerdo (+220 Oro, +5 Estabilidad)",
            opt_b_label = "Priorizar rearme interno (+1200 Reclutas)",
            on_a = function()
                engine.add_player_resources(220, 0, 5)
            end,
            on_b = function()
                engine.add_player_resources(0, 1200, 0)
            end
        }
    end

    if player.month_index == 4 and not fired_events["paso_andino"] then
        fired_events["paso_andino"] = true
        return {
            title = "INFRAESTRUCTURA EN LA CORDILLERA",
            body = "Ingenieros militares proponen reforzar los corredores logísticos en los Andes y estimular la industria estatal.",
            opt_a_label = "Financiar corredores (-150 Oro, +10 Estabilidad)",
            opt_b_label = "Ahorrar reservas (+120 Oro)",
            on_a = function()
                engine.add_player_resources(-150, 0, 10)
            end,
            on_b = function()
                engine.add_player_resources(120, 0, -2)
            end
        }
    end

    return nil
end
