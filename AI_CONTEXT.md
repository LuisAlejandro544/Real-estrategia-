# AI_CONTEXT — Contexto Técnico del Proyecto

## Resumen Ejecutivo
**Territorio Austral** es una aplicación Android nativa (`.apk`) de estrategia global en tiempo real cuyo núcleo gráfico y de simulación está escrito en **Rust**, con UI declarativa en **`.txt`** y scripting en **Lua 5.5**. La parte web (`/src/App.tsx`) contiene únicamente `"Hello World"` para mantener compatible el entorno de previsualización.

## Decisiones de Ingeniería Clave

1. **Mapa `.glb` e IDs en Vertex Color (`COLOR_0`):**
   - `scripts/generate_world_map.py` usa `mathutils.geometry.delaunay_2d_cdt` dentro de Blender para triangular 4,198 estados reales sobre una esfera de radio `10.0`.
   - Cada vértice de un estado almacena el `province_id` de 16 bits en `COLOR_0.xy` como float lineal (`FLOAT_COLOR`), evitando interpolación entre estados al usar vértices independientes por polígono.
   - `renderer_gles3.rs` usa una textura `128x64` RGBA8 (`8,192` entradas) consultada vía `texelFetch` en `#version 300 es`, pintando todo el planeta en 3 draw calls principales.

2. **Bucle en Tiempo Real y Separación Rust / Lua 5.5:**
   - Rust avanza los días de simulación (`step_day()`) según el acumulador de tiempo `dt` y velocidad (`x1` a `x5`, o `is_paused`).
   - Para evitar sobrecarga de GC o latencia en Lua, **Lua solo se ejecuta bajo demanda**: al pulsar botones, al seleccionar provincias, al iniciar campaña aleatoria (`world_gen.lua`) y una vez por mes simulado (`on_month_tick()` cada 30 días).

3. **Sin Fallbacks en Kotlin:**
   - Kotlin únicamente abre `GLSurfaceView(EGLContextClientVersion = 3)`, crea el directorio externo `mods/` y reenvía gestos táctiles/Android `AssetManager` a `libestrategia_core.so`.
   - Toda la UI se dibuja en OpenGL ES 3.0 leyendo `gui/*.txt` y rasterizando glifos con `fontdue`.

4. **Compatibilidad 32 y 64 bits:**
   - `android/app/build.gradle.kts` exige `minSdk = 26` y compila Rust vía `cargo-ndk` para `arm64-v8a`, `armeabi-v7a` y `x86_64`.
