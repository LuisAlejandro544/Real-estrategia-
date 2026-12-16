-- lua/ui_renderer.lua
-- Motor visual declarativo en Lua 5.5 para renderizar las pantallas y popups `.txt`.
-- Lee `UI_THEME`, `UI_SCALARS`, `UI_SCREENS` y `UI_POPUPS` sincronizados desde los `.txt`,
-- y emite primitivas OpenGL ES 3.0 (esquinas redondeadas SDF, sombras suaves, degradados,
-- biseles, adornos dorados, barras animadas y tipografía UTF-8).

local function clamp(v, lo, hi)
    if v < lo then return lo end
    if v > hi then return hi end
    return v
end

local function tint(col, delta)
    return {
        clamp(col[1] + delta, 0.0, 1.0),
        clamp(col[2] + delta, 0.0, 1.0),
        clamp(col[3] + delta, 0.0, 1.0),
        col[4]
    }
end

local function with_alpha(col, a)
    return { col[1], col[2], col[3], a }
end

local function color_of(name)
    if name and UI_THEME and UI_THEME[name] then
        return UI_THEME[name]
    end
    return { 0.90, 0.90, 0.90, 1.0 }
end

local function scalar_of(name, fallback)
    if UI_SCALARS and UI_SCALARS[name] ~= nil then
        return UI_SCALARS[name]
    end
    return fallback
end

local function draw_corner_ornaments(x, y, w, h, arm, thick, col)
    if w < arm * 2.6 or h < arm * 2.6 then
        return
    end
    -- Escuadras doradas en las 4 esquinas
    draw.rect(x, y, arm, thick, col)
    draw.rect(x, y, thick, arm, col)

    draw.rect(x + w - arm, y, arm, thick, col)
    draw.rect(x + w - thick, y, thick, arm, col)

    draw.rect(x, y + h - thick, arm, thick, col)
    draw.rect(x, y + h - arm, thick, arm, col)

    draw.rect(x + w - arm, y + h - thick, arm, thick, col)
    draw.rect(x + w - thick, y + h - arm, thick, arm, col)

    -- Remaches sutiles interiores
    local dot = thick * 1.15
    local off = thick * 1.7
    local dot_col = tint(col, 0.12)
    draw.rounded_rect(x + off, y + off, dot, dot, dot * 0.45, dot_col)
    draw.rounded_rect(x + w - off - dot, y + off, dot, dot, dot * 0.45, dot_col)
    draw.rounded_rect(x + off, y + h - off - dot, dot, dot, dot * 0.45, dot_col)
    draw.rounded_rect(x + w - off - dot, y + h - off - dot, dot, dot, dot * 0.45, dot_col)
end

local function draw_helmet_icon(px, py, pw, ph, scale, time_s)
    -- Insignia cuadrada/redondeada contenedora con fondo empotrado y borde dorado/bronce
    local box_rad = math.max(4.0, 6.0 * scale)
    draw.shadow(px + 1.0 * scale, py + 2.0 * scale, pw, ph, box_rad, 4.5 * scale, { 0.0, 0.0, 0.02, 0.42 })
    draw.rounded_grad(px, py, pw, ph, box_rad, { 0.09, 0.13, 0.19, 0.98 }, { 0.05, 0.08, 0.12, 0.98 })
    draw.rounded_border(px, py, pw, ph, box_rad, 1.5 * scale, { 0.78, 0.65, 0.28, 0.85 })

    -- Tamaño proporcional cuadrado centrado para que el casco nunca se deforme
    local s = math.min(pw, ph) * 0.78
    local cx = px + pw * 0.50
    local cy = py + ph * 0.53

    -- Halo sutil tras el casco
    draw.rounded_rect(cx - s * 0.44, cy - s * 0.44, s * 0.88, s * 0.88, s * 0.44, { 0.22, 0.30, 0.22, 0.22 })

    -- Sombra interior debajo del casco
    draw.rounded_rect(cx - s * 0.41, cy - s * 0.31, s * 0.86, s * 0.56, s * 0.36, { 0.0, 0.0, 0.0, 0.42 })

    -- Cúpula principal del casco de combate (verde oliva acero con degradado)
    local dome_w = s * 0.76
    local dome_h = s * 0.54
    local dome_x = cx - dome_w * 0.50
    local dome_y = cy - s * 0.37
    local dome_rad = dome_w * 0.44
    draw.rounded_grad(
        dome_x, dome_y, dome_w, dome_h, dome_rad,
        { 0.39, 0.50, 0.33, 1.0 },
        { 0.19, 0.27, 0.17, 1.0 }
    )
    draw.rounded_border(dome_x, dome_y, dome_w, dome_h, dome_rad, math.max(1.2, 1.3 * scale), { 0.62, 0.72, 0.52, 0.92 })

    -- Brillo metálico en la parte superior izquierda de la cúpula
    draw.rounded_rect(
        cx - dome_w * 0.30, dome_y + dome_h * 0.13,
        dome_w * 0.36, dome_h * 0.14,
        dome_h * 0.07,
        { 0.82, 0.90, 0.74, 0.34 }
    )

    -- Banda táctica horizontal e insignia dorada frontal de Infantería
    local band_y = dome_y + dome_h * 0.56
    local band_h = math.max(2.0, s * 0.075)
    draw.rect(dome_x + dome_w * 0.05, band_y, dome_w * 0.90, band_h, { 0.14, 0.19, 0.13, 0.92 })
    local pulse = 0.88 + 0.10 * math.sin(time_s * 2.4)
    local crest_w = s * 0.15
    local crest_h = s * 0.17
    draw.rounded_grad(
        cx - crest_w * 0.5, band_y - crest_h * 0.42,
        crest_w, crest_h,
        crest_w * 0.28,
        { 0.96 * pulse, 0.82 * pulse, 0.34, 1.0 },
        { 0.72, 0.54, 0.16, 1.0 }
    )

    -- Visera / ala ensanchada del casco
    local brim_w = s * 0.92
    local brim_h = s * 0.155
    local brim_x = cx - brim_w * 0.50
    local brim_y = dome_y + dome_h - brim_h * 0.56
    local brim_rad = brim_h * 0.48
    draw.rounded_grad(
        brim_x, brim_y, brim_w, brim_h, brim_rad,
        { 0.44, 0.55, 0.37, 1.0 },
        { 0.16, 0.23, 0.15, 1.0 }
    )
    draw.rounded_border(brim_x, brim_y, brim_w, brim_h, brim_rad, math.max(1.1, 1.15 * scale), { 0.70, 0.79, 0.58, 0.90 })

    -- Sombra del interior bajo la visera (zona del rostro)
    draw.rounded_rect(
        cx - s * 0.30, brim_y + brim_h * 0.74,
        s * 0.60, s * 0.14,
        s * 0.05,
        { 0.04, 0.06, 0.08, 0.88 }
    )

    -- Correas laterales y hebilla del barboquejo
    local strap_w = math.max(2.0, s * 0.075)
    local strap_h = s * 0.20
    local strap_y = brim_y + brim_h * 0.68
    local leather = { 0.38, 0.25, 0.14, 0.96 }
    draw.rounded_rect(cx - s * 0.26, strap_y, strap_w, strap_h, strap_w * 0.4, leather)
    draw.rounded_rect(cx + s * 0.26 - strap_w, strap_y, strap_w, strap_h, strap_w * 0.4, leather)
    draw.rounded_rect(cx - s * 0.25, strap_y + strap_h - strap_w * 0.85, s * 0.50, strap_w * 0.85, strap_w * 0.4, leather)
    draw.rounded_rect(cx - s * 0.07, strap_y + strap_h - strap_w * 1.15, s * 0.14, strap_w * 1.25, strap_w * 0.3, { 0.86, 0.72, 0.30, 1.0 })
end

local function draw_politic_emblem(px, py, pw, ph, scale, time_s)
    local s = math.min(pw, ph) * 0.90
    local cx = px + pw * 0.50
    local cy = py + ph * 0.50
    local pulse = 0.86 + 0.14 * math.sin(time_s * 2.2)

    -- Medallón circular exterior con doble aro dorado
    local r_out = s * 0.48
    draw.shadow(cx - r_out + 1.0 * scale, cy - r_out + 2.5 * scale, r_out * 2.0, r_out * 2.0, r_out, 5.0 * scale, { 0.0, 0.0, 0.02, 0.50 })
    draw.rounded_grad(cx - r_out, cy - r_out, r_out * 2.0, r_out * 2.0, r_out, { 0.12, 0.20, 0.30, 1.0 }, { 0.05, 0.09, 0.15, 1.0 })
    draw.rounded_border(cx - r_out, cy - r_out, r_out * 2.0, r_out * 2.0, r_out, math.max(1.6, 1.8 * scale), { 0.88 * pulse, 0.72 * pulse, 0.26, 0.96 })

    -- Globo oceánico central con paralelos y meridianos dorados
    local r_gl = s * 0.31
    draw.rounded_grad(cx - r_gl, cy - r_gl, r_gl * 2.0, r_gl * 2.0, r_gl, { 0.15, 0.36, 0.54, 1.0 }, { 0.07, 0.18, 0.32, 1.0 })
    -- Continente estilizado verde oliva
    draw.rounded_rect(cx - r_gl * 0.55, cy - r_gl * 0.58, r_gl * 0.52, r_gl * 0.46, r_gl * 0.20, { 0.28, 0.48, 0.34, 0.92 })
    draw.rounded_rect(cx + r_gl * 0.08, cy - r_gl * 0.15, r_gl * 0.48, r_gl * 0.55, r_gl * 0.18, { 0.25, 0.44, 0.31, 0.92 })
    -- Líneas de latitud y meridiano doradas
    local line_t = math.max(1.2, 1.2 * scale)
    draw.rect(cx - r_gl * 0.92, cy - line_t * 0.5, r_gl * 1.84, line_t, { 0.90, 0.75, 0.30, 0.55 })
    draw.rect(cx - line_t * 0.5, cy - r_gl * 0.92, line_t, r_gl * 1.84, { 0.90, 0.75, 0.30, 0.55 })
    draw.rounded_border(cx - r_gl, cy - r_gl, r_gl * 2.0, r_gl * 2.0, r_gl, math.max(1.2, 1.3 * scale), { 0.88, 0.72, 0.28, 0.90 })

    -- Estrella / remate superior dorado
    local st = s * 0.14
    draw.rounded_grad(cx - st * 0.5, cy - r_out - st * 0.18, st, st, st * 0.28, { 0.98 * pulse, 0.84 * pulse, 0.36, 1.0 }, { 0.72, 0.54, 0.18, 1.0 })
end

local function render_panel(w, vw, vh, scale, time_s)
    local px = w.x * vw
    local py = w.y * vh
    local pw = w.w * vw
    local ph = w.h * vh
    local bg = color_of(w.style)
    local bcol = w.border and color_of(w.border) or nil
    local frame = w.frame or "auto"

    -- 0. Iconos y emblemas vectoriales SDF
    if frame == "icon_helmet" then
        draw_helmet_icon(px, py, pw, ph, scale, time_s)
        return
    elseif frame == "emblem_politic" then
        draw_politic_emblem(px, py, pw, ph, scale, time_s)
        return
    end

    -- 1. Divisores horizontales o verticales
    local is_divider = (frame == "divider") or (ph <= 4.5 * scale and pw > ph * 5.0) or (pw <= 4.5 * scale and ph > pw * 5.0)
    if is_divider then
        draw.rect(px, py, pw, ph, bg)
        if pw > ph then
            draw.rect(px + pw * 0.14, py, pw * 0.72, math.max(ph * 0.48, 1.0), tint(bg, 0.22))
        end
        return
    end

    -- 2. Cajas empotradas (inset)
    if frame == "inset" or w.style == "bg_inset" then
        local rad = math.max(2.0, scalar_of("bar_radius", 4.0) * scale)
        draw.rounded_grad(px, py, pw, ph, rad, tint(bg, -0.018), tint(bg, 0.022))
        local sh = 2.0 * scale
        draw.rect(px + 2.0 * scale, py + 1.0 * scale, math.max(0.0, pw - 4.0 * scale), sh, { 0.0, 0.0, 0.0, 0.42 })
        draw.rect(px + 1.0 * scale, py + 2.0 * scale, sh, math.max(0.0, ph - 4.0 * scale), { 0.0, 0.0, 0.0, 0.34 })
        if bcol then
            draw.rounded_border(px, py, pw, ph, rad, 1.4 * scale, bcol)
        end
        return
    end

    -- 3. Paneles, tarjetas y encabezados principales con sombra suave SDF y bordes redondeados
    local rad = (w.style == "bg_card" and scalar_of("card_radius", 6.0) or scalar_of("panel_radius", 6.0)) * scale
    if pw >= vw * 0.98 and ph >= vh * 0.98 then
        rad = 0.0
    end

    if pw > 38.0 * scale and ph > 38.0 * scale and rad > 0.0 then
        local blur = scalar_of("shadow_blur", 10.0) * scale
        draw.shadow(px + 1.5 * scale, py + 3.5 * scale, pw, ph, rad, blur, { 0.0, 0.01, 0.03, 0.44 })
    end

    local top_c = (w.style == "bg_header") and tint(bg, 0.065) or tint(bg, 0.035)
    local bot_c = tint(bg, -0.026)
    draw.rounded_grad(px, py, pw, ph, rad, top_c, bot_c)

    -- Destello superior metálico
    local sheen_w = math.max(0.0, pw - rad * 1.4)
    if sheen_w > 6.0 then
        draw.rect(px + rad * 0.7, py + 1.5 * scale, sheen_w, 1.2 * scale, { 0.98, 0.93, 0.80, 0.10 })
    end

    if bcol then
        draw.rounded_border(px, py, pw, ph, rad, 1.8 * scale, bcol)

        local is_ornate = (frame == "ornate") or (w.border == "border_gold")
        if is_ornate and pw > 54.0 * scale and ph > 40.0 * scale then
            local inner_col = with_alpha(bcol, bcol[4] * 0.28)
            local ins = 4.5 * scale
            draw.rounded_border(px + ins, py + ins, pw - ins * 2.0, ph - ins * 2.0, math.max(1.0, rad - ins * 0.5), 1.0 * scale, inner_col)
            draw_corner_ornaments(px + 1.0 * scale, py + 1.0 * scale, pw - 2.0 * scale, ph - 2.0 * scale, 9.5 * scale, 2.2 * scale, bcol)
        end
    end

    if w.style == "bg_header" then
        local trim = bcol or { 0.85, 0.70, 0.24, 0.90 }
        draw.rect(px + 2.0 * scale, py + ph - 2.2 * scale, math.max(0.0, pw - 4.0 * scale), 2.2 * scale, trim)
        local pulse = 0.06 + 0.04 * math.sin(time_s * 2.0)
        draw.rect(px + pw * 0.20, py + ph - 2.2 * scale, pw * 0.60, 2.2 * scale, { 1.0, 0.92, 0.60, pulse })
    end
end

local function render_button(w, vw, vh, scale, time_s)
    local px = w.x * vw
    local py = w.y * vh
    local pw = w.w * vw
    local ph = w.h * vh
    local style_name = w.style
    if w.id and w.id ~= "" then
        local override_style = draw.get_bound("style_" .. w.id, "")
        if override_style ~= "" then
            style_name = override_style
        end
    end
    local bg = color_of(style_name)
    local rad = scalar_of("button_radius", 5.0) * scale

    -- Sombra suave elevada
    draw.shadow(px + 1.0 * scale, py + 2.5 * scale, pw, ph, rad, 5.5 * scale, { 0.0, 0.0, 0.02, 0.42 })

    -- Cuerpo con degradado vertical
    local is_primary = (style_name == "bg_button_primary")
    local is_active = (style_name == "bg_button_active")
    local top_c = tint(bg, is_primary and 0.08 or 0.06)
    local bot_c = tint(bg, -0.05)
    draw.rounded_grad(px, py, pw, ph, rad, top_c, bot_c)

    -- Bisel superior sutil
    local bv_w = math.max(0.0, pw - rad * 1.4)
    if bv_w > 4.0 then
        draw.rect(px + rad * 0.7, py + 1.5 * scale, bv_w, 1.2 * scale, { 1.0, 0.98, 0.90, is_primary and 0.24 or 0.14 })
    end

    local border_col = color_of("border_bronze")
    if is_primary then
        border_col = color_of("border_gold")
    elseif is_active then
        border_col = tint(bg, 0.22)
    elseif style_name == "bg_button_danger" then
        border_col = tint(bg, 0.18)
    end
    draw.rounded_border(px, py, pw, ph, rad, 1.6 * scale, border_col)

    -- Indicador lateral estilizado en botones grandes principales/activos
    if pw > 86.0 * scale and ph > 24.0 * scale and (is_primary or is_active) then
        local pip_w = 3.0 * scale
        local pip_h = ph * 0.48
        local pip_y = py + (ph - pip_h) * 0.5
        local pip_col = is_primary
            and { 1.0, 0.90, 0.54, 0.72 + 0.16 * math.sin(time_s * 3.0) }
            or { 0.62, 0.96, 0.82, 0.68 }
        draw.rounded_rect(px + 5.0 * scale, pip_y, pip_w, pip_h, pip_w * 0.45, pip_col)
    end

    local txt = draw.get_bound(w.bind, w.text)
    local tcol = color_of(w.text_color)
    if is_primary then
        tcol = color_of("text_dark")
    elseif is_active or style_name == "bg_button" then
        tcol = color_of("text_primary")
    end
    local font_px = math.floor(clamp(13.5 * scale, 10.0, math.max(10.0, ph * 0.56)) + 0.5)
    draw.text_center(txt, px, py, pw, ph, font_px, tcol)
end

local function sanitize_loading_text(bind, txt)
    if not txt or txt == "" then return txt end
    if bind == "load_tip_text" then
        if string.find(txt, "mods/", 1, true) or string.find(txt, ".txt", 1, true) then
            return "Administra tus impuestos y construye fábricas para sostener ejércitos más grandes."
        end
    elseif bind == "load_phase_text" then
        if string.sub(txt, 1, 5) == "Error" then
            return txt
        end
        if string.find(txt, "Territorio Austral", 1, true) then
            return "¡Listo! Entrando a Politic War..."
        elseif string.find(txt, "OpenGL", 1, true) and string.find(txt, "Inicializando", 1, true) then
            return "Preparando el tablero mundial..."
        elseif string.find(txt, ".txt", 1, true) or string.find(txt, "Escaneando", 1, true) then
            return "Cargando escenarios y estrategia..."
        elseif string.find(txt, ".glb", 1, true) or string.find(txt, "Decodificando", 1, true) then
            return "Cartografiando continentes y fronteras..."
        elseif string.find(txt, "Lua", 1, true) or string.find(txt, "Subiendo", 1, true) or string.find(txt, "mallas", 1, true) then
            return "Ultimando órdenes de estado mayor..."
        end
    end
    return txt
end

local function render_label(w, vw, vh, scale)
    local px = w.x * vw
    local py = w.y * vh
    local pw = w.w * vw
    local txt = sanitize_loading_text(w.bind, draw.get_bound(w.bind, w.text))
    local tcol = color_of(w.color)
    local font_px = math.floor(math.max(11.0, (w.size or 14.0) * scale) + 0.5)
    if w.bind == "load_phase_text" and string.sub(txt, 1, 5) == "Error" then
        font_px = math.max(9, math.floor(font_px * 0.78))
    end
    draw.text_wrapped(txt, px, py, pw, font_px, tcol, w.align or "left")
end

local function render_bar(w, vw, vh, scale, time_s)
    local px = w.x * vw
    local py = w.y * vh
    local pw = w.w * vw
    local ph = w.h * vh
    local rad = scalar_of("bar_radius", 4.0) * scale

    local frac = w.value or 0.5
    if w.bind then
        local bound = draw.get_bound(w.bind, "")
        local parsed = tonumber(bound)
        if parsed then
            frac = parsed
        end
    end
    frac = clamp(frac, 0.0, 1.0)

    local bg = color_of(w.style)
    local fill = color_of(w.fill_style)
    local bcol = w.border and color_of(w.border) or color_of("border_bronze")

    draw.rounded_grad(px, py, pw, ph, rad, tint(bg, -0.02), tint(bg, 0.02))
    draw.rect(px + rad * 0.5, py + 1.0 * scale, math.max(0.0, pw - rad), 1.5 * scale, { 0.0, 0.0, 0.0, 0.45 })

    local pad = 2.2 * scale
    local inner_w = math.max(0.0, pw - pad * 2.0)
    local inner_h = math.max(0.0, ph - pad * 2.0)
    local fill_w = inner_w * frac
    if fill_w > 1.5 and inner_h > 1.5 then
        local inner_rad = math.max(1.5, rad - pad * 0.5)
        draw.rounded_grad(px + pad, py + pad, fill_w, inner_h, inner_rad, tint(fill, 0.14), tint(fill, -0.08))
        if fill_w > 5.0 * scale then
            local glow = 0.24 + 0.14 * math.sin(time_s * 5.0)
            draw.rounded_rect(px + pad + fill_w - 3.0 * scale, py + pad, 3.0 * scale, inner_h, 1.5 * scale, tint(fill, glow))
        end
    end

    draw.rounded_border(px, py, pw, ph, rad, 1.5 * scale, bcol)
end

local function render_widget_list(widgets, vw, vh, scale, time_s)
    if not widgets then return end
    for i = 1, #widgets do
        local w = widgets[i]
        local kind = w.kind
        if kind == "panel" then
            render_panel(w, vw, vh, scale, time_s)
        elseif kind == "button" then
            render_button(w, vw, vh, scale, time_s)
        elseif kind == "label" then
            render_label(w, vw, vh, scale)
        elseif kind == "bar" then
            render_bar(w, vw, vh, scale, time_s)
        end
    end
end

-- Punto de entrada invocado cada frame por Rust (`UiLuaRenderer::render_frame`).
function on_render_ui(screen_id, popup_id, vw, vh, scale, time_s)
    local scr = UI_SCREENS and UI_SCREENS[screen_id]
    if scr then
        render_widget_list(scr.widgets, vw, vh, scale, time_s)
    end
    if popup_id and popup_id ~= "" and UI_POPUPS and UI_POPUPS[popup_id] then
        -- Velo oscuro detrás del popup para destacar la ventana modal
        draw.rect(0.0, 0.0, vw, vh, { 0.01, 0.02, 0.04, 0.42 })
        render_widget_list(UI_POPUPS[popup_id].widgets, vw, vh, scale, time_s)
    end
end
