-- lua/world_gen.lua
-- Generador de Modo "Presidentes y Mundo Aleatorio" en Lua 5.5.
-- Propósito:
--   Cuando el usuario activa el modo aleatorio antes de iniciar campaña,
--   asigna a los 235 países presidentes generados aleatoriamente, partidos,
--   rasgos con efecto real en Rust, escaños del parlamento futuro y tensiones/alianzas iniciales.

function generate_random_world(seed_val)
    math.randomseed(seed_val or os.time())

    local latam_first = { "Mateo", "Valentina", "Sebastián", "Camila", "Alejandro", "Sofía", "Gabriel", "Lucía", "Diego", "Mariana", "Emiliano", "Renata" }
    local latam_last  = { "Mendoza", "Silva", "Rojas", "Vargas", "Pereira", "Castro", "Morales", "Salazar", "Herrera", "Delgado", "Fuentes", "Córdoba" }
    local latam_party = { "Frente Austral", "Alianza Republicana", "Partido del Progreso", "Unión Federal", "Movimiento Cívico", "Coalición Andina" }

    local world_first = { "Marcus", "Elena", "Arthur", "Clara", "Viktor", "Nadia", "Kenji", "Amara", "Lucas", "Hanna", "Tariq", "Mei" }
    local world_last  = { "Vance", "Kovacs", "Mercer", "Lindqvist", "Sato", "Okafor", "Moreau", "Weber", "Chen", "Volkov", "Richter" }
    local world_party = { "Coalición Nacional", "Partido Reformista", "Unión Democrática", "Bloque Industrial", "Frente Popular" }

    local traits = {
        { id = "economist",  label = "Economista (+12% PIB)" },
        { id = "marshal",    label = "Mariscal (+15% Ataque)" },
        { id = "diplomat",   label = "Diplomático (+15 Relación)" },
        { id = "reformer",   label = "Reformista (+8 Estabilidad)" },
        { id = "industrial", label = "Desarrollista (Auge Fabril)" }
    }

    local all_isos = engine.list_all_nation_isos()
    if not all_isos then
        return 0
    end

    for _, item in ipairs(all_isos) do
        local is_lat = (item.region == "latam")
        local f_pool = is_lat and latam_first or world_first
        local l_pool = is_lat and latam_last or world_last
        local p_pool = is_lat and latam_party or world_party

        local pres = f_pool[math.random(#f_pool)] .. " " .. l_pool[math.random(#l_pool)]
        local party = p_pool[math.random(#p_pool)]
        local tr = traits[math.random(#traits)]

        -- Reparto aleatorio de 100 escaños parlamentarios entre 4 bloques
        local s1 = math.random(24, 46)
        local s2 = math.random(18, 34)
        local s3 = math.random(10, 24)
        local s4 = math.max(4, 100 - (s1 + s2 + s3))

        engine.apply_random_nation_leader(
            item.iso,
            pres,
            party,
            tr.id,
            tr.label,
            s1, s2, s3, s4,
            math.random(-150, 250),
            math.random(-8, 10)
        )
    end

    -- Generar algunas alianzas y rivalidades iniciales aleatorias entre potencias
    local majors = { "BRA", "ARG", "MEX", "COL", "PER", "CHL", "USA", "ESP", "FRA", "DEU", "CHN", "RUS" }
    for i = 1, 6 do
        local a = majors[math.random(#majors)]
        local b = majors[math.random(#majors)]
        if a ~= b then
            engine.set_pair_alliance(a, b, true)
        end
    end

    return #all_isos
end
