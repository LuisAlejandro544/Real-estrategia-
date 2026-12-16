# AI_CONTEXT — Contexto Técnico del Proyecto

## Resumen Ejecutivo
**Territorio Austral** es una aplicación Android nativa (`.apk`) de estrategia global en tiempo real cuyo núcleo gráfico y de simulación está escrito en **Rust**, con estructura UI en **`.txt`**, diseño y lógica visual en **Lua 5.5** (`mlua 0.12`) y aceleración pura en **OpenGL ES 3.0**. La parte web (`/src/App.tsx`) contiene únicamente `"Hello World"` para mantener compatible el entorno de previsualización.

## Decisiones de Ingeniería Clave

1. **Mapa `.glb` con IDs en dominio `POINT` (`COLOR_0`) y relieve continuo:**
   - `scripts/generate_world_map.py` usa `mathutils.geometry.delaunay_2d_cdt` dentro de Blender y construye las mallas finales mediante `mesh.from_pydata` con vértices independientes por polígono y atributo `COLOR_0` en dominio `POINT` (`FLOAT_COLOR`), evitando la corrupción de IDs que ocurre al escribir atributos de esquina en Blender 3.4+.
   - Cada vértice codifica el `province_id` de 16 bits (`R + G*256`), elevación continua `geo_elevation(lon, lat)` con normales topográficas por diferencias finitas y una red deduplicada de fronteras jerárquicas (`1.0` internacional, `0.6` costa, `0.25` estatal).
   - `renderer_gles3.rs` consulta una textura `128x64` RGBA8 (`8,192` entradas) vía `texelFetch` en `#version 300 es`, pinta el océano con cuadrícula de 15° protegida contra saltos en el antimeridiano (`fwidth(lon) > 10.0`) y resuelve picking exacto en un FBO offscreen.

2. **Renderizado UI en Lua 5.5 + `.txt` con Shader SDF en OpenGL ES 3.0:**
   - `ui_layout.rs` parsea `gui/theme.txt` (colores RGBA + escalares como `panel_radius`, `button_radius`, `shadow_blur`) y `gui/*.txt` con un contador de revisión (`UiLayoutState::revision`).
   - `ui_lua.rs` (`UiLuaRenderer`) sincroniza las tablas `UI_THEME`, `UI_SCALARS`, `UI_SCREENS` y `UI_POPUPS` en una VM dedicada de **Lua 5.5** solo cuando cambia la revisión, y ejecuta `lua/ui_renderer.lua` (`on_render_ui`) cada frame para emitir primitivas `draw.*` (`rect`, `grad_rect`, `rounded_rect`, `rounded_grad`, `shadow`, `rounded_border`, `text_center`, `text_wrapped`). Además soporta sobrescritura dinámica de estilo por widget (`style_<id>`) desde `ui_controller.lua` para resaltar selecciones activas (como unidades en reclutamiento o toggles en Ajustes).
   - `renderer_gles3.rs` ejecuta el `UI_VS` / `UI_FS` unificado (12 floats por vértice) que dibuja cajas redondeadas SDF, sombras suaves reales, bordes anti-aliased y texto UTF-8 en orden estricto de pintado con un único draw call por frame.
   - Al recargar mods desde Ajustes, Gestor de Mods (`engine.reload_mods()`) o tras descargar un `.zip` de diseños, `ui_renderer_dirty` recarga en caliente `gui/*.txt`, `lua/ui_renderer.lua` y los scripts de `LuaHost`.

3. **Carga Asíncrona en Segundo Plano y Etiquetas Geográficas:**
   - `EngineApp::new` inicializa shaders mínimos, `FontAtlas`, `UiLuaRenderer` y `gui/screen_loading.txt` en el hilo OpenGL para mostrar el primer frame en milisegundos.
   - Un hilo secundario (`std::thread::spawn`) escanea `mods/`, parsea `gui/*.txt`, construye `WorldState` (4,198 estados + adyacencias + centroides metropolitanos `CountryLabel`) y decodifica `models/world_map.glb`.
   - `Gles3Renderer::draw_country_labels()` proyecta los nombres de países entre la pasada 3D y la UI 2D de Lua, filtrando horizonte/colisiones y escalando según `cam_dist` hasta desvanecerse en zoom cercano.

4. **Bucle en Tiempo Real y Separación Rust / Lua 5.5:**
   - Rust avanza los días de simulación (`step_day()`) según `dt` y velocidad (`x1` a `x5`, o `is_paused`).
   - La lógica de juego en `LuaHost` (`ui_controller.lua`, `ai_minor.lua`, `events.lua`, `world_gen.lua`) solo se ejecuta bajo demanda (toques, selección de estado y cada mes simulado).

5. **Sin Fallbacks en Kotlin y Split de ABIs Debug:**
   - Kotlin únicamente inicializa `GLSurfaceView(EGLContextClientVersion = 3)` (cargando GLES3/EGL desde Rust vía `dlopen`), crea `mods/`, gestiona la descarga asíncrona de diseños con corrutinas (`DesignUpdater.kt`) y reenvía gestos/AAssetManager por JNI.
   - `android/app/build.gradle.kts` exige `minSdk = 26`, compila Rust vía `cargo-ndk` únicamente para `arm64-v8a` y `armeabi-v7a` (omitiendo `x86_64`) y el workflow `.github/workflows/build-apk.yml` es **manual (`workflow_dispatch`)** para generar APKs **Debug** separados por arquitectura.

6. **Actualizaciones Incrementales de Diseño (`.lua` / `.txt`) vía GitHub Releases:**
   - `.github/workflows/release-design-zip.yml` se activa automáticamente en `push` cuando cambian archivos bajo `android/app/src/main/assets/gui/**/*.txt` o `lua/**/*.lua` (y también permite ejecución manual con `workflow_dispatch`).
   - El workflow calcula el `git diff` y empaqueta **exclusivamente los archivos modificados** (sin el prefijo `android/app/src/main/assets/`) dentro de un `.zip` publicado en `https://github.com/LuisAlejandro544/Real-estrategia-/releases` con etiqueta `design-<run>-<sha>`.
   - En el teléfono, `DesignUpdater.kt` (OkHttp + Kotlin Coroutines en `Dispatchers.IO`) consulta la API de GitHub Releases cuando el ajuste está aceptado (por defecto `true` en APK Debug vía `BuildConfig.DEBUG` y `false` en Release, modificable en `gui/screen_settings.txt`).
   - Solo descarga releases `design-*` posteriores a `BuildConfig.BUILD_TIME_EPOCH_MS` que aún no hayan sido aplicados, los extrae en orden cronológico dentro de `mods/` con protección Zip Slip y llama por JNI a `nativeOnDesignsUpdated` para recargar en caliente la UI y scripts Lua sin reiniciar ni reinstalar el APK.
