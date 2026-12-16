# AI_CONTEXT — Contexto Técnico del Proyecto

## Resumen Ejecutivo
**Territorio Austral** es una aplicación Android nativa (`.apk`) de estrategia global en tiempo real cuyo núcleo gráfico y de simulación está escrito en **Rust**, con estructura UI en **`.txt`**, diseño y lógica visual en **Lua 5.5** (`mlua 0.12`) y aceleración pura en **OpenGL ES 3.0**. La parte web (`/src/App.tsx`) contiene únicamente `"Hello World"` para mantener compatible el entorno de previsualización.

## Decisiones de Ingeniería Clave

1. **Mapa `.glb` con IDs en dominio `POINT` (`COLOR_0`) y relieve continuo:**
   - `scripts/generate_world_map.py` usa `mathutils.geometry.delaunay_2d_cdt` dentro de Blender y construye las mallas finales mediante `mesh.from_pydata` con vértices independientes por polígono y atributo `COLOR_0` en dominio `POINT` (`FLOAT_COLOR`), evitando la corrupción de IDs que ocurre al escribir atributos de esquina en Blender 3.4+.
   - Cada vértice codifica el `province_id` de 16 bits (`R + G*256`), elevación continua `geo_elevation(lon, lat)` con normales topográficas por diferencias finitas y una red deduplicada de fronteras jerárquicas (`1.0` internacional, `0.6` costa, `0.25` estatal).
   - `renderer_gles3.rs` consulta una textura `128x64` RGBA8 (`8,192` entradas) vía `texelFetch` en `#version 300 es`, pinta el océano con cuadrícula de 15° protegida contra saltos en el antimeridiano (`fwidth(lon) > 10.0`) y resuelve picking exacto en un FBO offscreen.

2. **Presets Gráficos (Patata a Max) y Post-Procesado Cinemático en FBO:**
   - `lua_bridge.rs` define `GraphicsQuality` (`Potato`, `UltraLow`, `Low`, `Medium`, `High`, `Max`) con escalado de resolución offscreen (`0.55x` a `1.0x`) y el uniforme `u_quality` (`0..5`) en `MAP_FS`, degradando suavemente a sombreado rápido en `Patata` y activando micro-olas oceánicas, cumbres nevadas y Fresnel especular completo en `Max`.
   - Cuando `cinematic_filter` está activo (automático al seleccionar `Max` o conmutable manualmente en Ajustes), el globo 3D se renderiza a `scene_fbo`/`scene_tex` y pasa por `POST_FS`: Bloom radial de 12 muestras, aberración cromática sutil en bordes, tone mapping **ACES Filmic**, gradación cartográfica cálida y viñeta. Las etiquetas, marcadores de batallones y UI 2D se dibujan después en resolución nativa para mantener nitidez total.

3. **Iconografía WebP sin Pérdida y Atlas de 235 Banderas:**
   - `icons/infantry_helmet.webp` e `icons/flags_atlas.webp` (`1088x720`, generado por `scripts/build_flags_atlas.py` junto con `data/flags_uv.txt`) están comprimidos en **WebP lossless** y almacenados sin recompresión en el `.apk` (`androidResources.noCompress` incluye `"webp"`).
   - `renderer_gles3.rs` los decodifica en Rust mediante `image-webp` (`0.2`, pure Rust MIT/Apache-2.0) y los vincula a `TEXTURE1` (`u_helmet_tex`) y `TEXTURE2` (`u_flags_tex`) dentro del mismo shader unificado `UI_FS` (`mode = -2.0` y `-3.0`), conservando un único draw call para la UI Lua.

4. **Sistema de Batallones, Marchas en Tiempo Real e IA Realista:**
   - `game_state.rs` modela guarniciones por estado en **Batallones (`battalions`, ~800 efectivos)** con `seed_initial_battalions()` en los hubs principales y órdenes de movimiento `MarchOrder` interpoladas día a día (`advance_march_orders_one_day()`) según terreno (`hop_days_for_terrain`) y combate al llegar (`resolve_battalion_entry()`).
   - El jugador puede pulsar `"MOVER BATALLONES DESDE AQUÍ"` (`engine.set_march_origin`) y tocar cualquier destino en el globo para trazar y ejecutar una marcha en tiempo real; `draw_battalion_markers()` proyecta rutas punteadas, barras de progreso, banderas y contadores sobre el globo.
   - `compute_recruitment_hubs(iso)` y `ai_recruit_realistic()` restringen el reclutamiento de la IA exclusivamente a la capital y hasta 1–2 urbes clave según el tamaño/PIB del país, evitando spam en provincias rurales y respetando `realistic_battalion_cap()`.

5. **Renderizado UI en Lua 5.5 + `.txt` con Shader SDF en OpenGL ES 3.0:**
   - `ui_layout.rs` parsea `gui/theme.txt` y `gui/*.txt` (incluyendo bloques/frames `img:<ruta>` y `flag` con `bind`/`iso`) con un contador de revisión (`UiLayoutState::revision`).
   - `ui_lua.rs` (`UiLuaRenderer`) sincroniza `UI_THEME`, `UI_SCALARS`, `UI_SCREENS` y `UI_POPUPS` en **Lua 5.5** y ejecuta `lua/ui_renderer.lua` (`on_render_ui`) cada frame emitiendo primitivas `draw.*` (`rect`, `grad_rect`, `rounded_rect`, `rounded_grad`, `shadow`, `rounded_border`, `image`, `flag`, `text_center`, `text_wrapped`).
   - Al recargar mods (`engine.reload_mods()`) o tras descargar un `.zip` de diseños, `ui_renderer_dirty` recarga en caliente `gui/*.txt`, `lua/ui_renderer.lua` y `LuaHost`.

6. **Sin Fallbacks en Kotlin, Split de ABIs y Diseños OTA:**
   - Kotlin únicamente inicializa `GLSurfaceView(EGLContextClientVersion = 3)` (cargando GLES3/EGL desde Rust vía `dlopen`), crea `mods/`, gestiona `DesignUpdater.kt` con OkHttp + Coroutines y reenvía gestos/AAssetManager por JNI.
   - `.github/workflows/build-apk.yml` es manual (`workflow_dispatch`) para generar APKs Debug (`arm64-v8a` y `armeabi-v7a`).
   - `.github/workflows/release-design-zip.yml` empaqueta únicamente los `.txt`/`.lua` modificados en Releases `design-*`; los cambios de código Rust o assets binarios nuevos (`.webp`, `.glb`) sí requieren compilar un `.apk` nuevo.
