# AI_CONTEXT — Contexto Técnico del Proyecto

## Resumen Ejecutivo
**Territorio Austral** es una aplicación Android nativa (`.apk`) de estrategia global en tiempo real cuyo núcleo gráfico y de simulación está escrito en **Rust**, con UI declarativa ornamentada en **`.txt`** y scripting en **Lua 5.5**. La parte web (`/src/App.tsx`) contiene únicamente `"Hello World"` para mantener compatible el entorno de previsualización.

## Decisiones de Ingeniería Clave

1. **Mapa `.glb` con IDs en dominio `POINT` (`COLOR_0`) y relieve continuo:**
   - `scripts/generate_world_map.py` usa `mathutils.geometry.delaunay_2d_cdt` dentro de Blender y construye las mallas finales mediante `mesh.from_pydata` con vértices independientes por polígono y atributo `COLOR_0` en dominio `POINT` (`FLOAT_COLOR`), evitando la corrupción de IDs que ocurre al escribir atributos de esquina en Blender 3.4+.
   - Cada vértice codifica el `province_id` de 16 bits (`R + G*256`), elevación continua `geo_elevation(lon, lat)` con normales topográficas por diferencias finitas y una red deduplicada de fronteras jerárquicas (`1.0` internacional, `0.6` costa, `0.25` estatal).
   - `renderer_gles3.rs` consulta una textura `128x64` RGBA8 (`8,192` entradas) vía `texelFetch` en `#version 300 es`, pinta el océano con cuadrícula de 15° protegida contra saltos en el antimeridiano (`fwidth(lon) > 10.0`) y resuelve picking exacto en un FBO offscreen.

2. **Carga Asíncrona en Segundo Plano y Pantalla de Carga:**
   - `EngineApp::new` inicializa únicamente los shaders mínimos, `FontAtlas` y `gui/screen_loading.txt` en el hilo OpenGL para mostrar el primer frame en milisegundos.
   - Un hilo secundario (`std::thread::spawn`) escanea `mods/`, parsea `gui/*.txt`, construye `WorldState` (4,198 estados + adyacencias + etiquetas metropolitanas `CountryLabel`) y decodifica `models/world_map.glb`.
   - Al completar, el hilo GL sube las mallas a VBO/VAO, precalienta el atlas tipográfico UTF-8 (`warmup_font`) e instancia `LuaHost` (`mlua 0.12` sin feature `send`, manteniéndose en el hilo propietario).

3. **Etiquetas Geográficas Adaptativas y Sistema UI `.txt`:**
   - `WorldState::compute_country_labels()` calcula centroides metropolitanos por país y `Gles3Renderer::draw_country_labels()` los proyecta sobre el globo entre la pasada 3D y la HUD 2D, filtrando horizonte, colisiones de cajas y escalando el tamaño de fuente según `cam_dist` hasta desvanecerse al hacer zoom cercano.
   - `ui_layout.rs` y `renderer_gles3.rs` soportan paneles con degradados verticales, biseles 3D, adornos dorados en esquinas (`frame = "ornate"`), marcos empotrados (`inset`), divisores (`divider`), alineación de texto (`align`) y barras de progreso (`bar`).

4. **Bucle en Tiempo Real y Separación Rust / Lua 5.5:**
   - Rust avanza los días de simulación (`step_day()`) según `dt` y velocidad (`x1` a `x5`, o `is_paused`).
   - Para evitar latencia en móvil, **Lua solo se ejecuta bajo demanda**: al pulsar botones, seleccionar provincias, iniciar campaña aleatoria (`world_gen.lua`) y una vez por mes simulado (`on_month_tick()`).

5. **Sin Fallbacks en Kotlin y Split de ABIs Debug:**
   - Kotlin únicamente inicializa `GLSurfaceView(EGLContextClientVersion = 3)` (cargando librerías GLES3/EGL explícitamente desde Rust vía `dlopen`), crea `mods/` y reenvía gestos/AAssetManager mediante JNI.
   - `android/app/build.gradle.kts` exige `minSdk = 26`, compila Rust vía `cargo-ndk` únicamente para `arm64-v8a` y `armeabi-v7a` (omitiendo `x86_64`) y el workflow genera APKs **Debug** separados por arquitectura.
