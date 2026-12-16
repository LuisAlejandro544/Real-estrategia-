# STRUCTURE — Estructura del Repositorio

```text
/
├── .github/workflows/
│   ├── build-apk.yml                # CI manual (workflow_dispatch): cargo test + APKs Debug separados (arm64-v8a y armeabi-v7a)
│   └── release-design-zip.yml       # CI automático/manual: empaqueta solo los .lua/.txt de diseño modificados en un .zip en GitHub Releases
├── scripts/
│   ├── prepare_geo_data.py          # Procesa Natural Earth (4,198 estados, población, PIB y adyacencias)
│   ├── generate_world_map.py        # Script de Blender: mallas, relieve continuo, fronteras jerárquicas y COLOR_0 POINT
│   └── build_flags_atlas.py         # Descarga y empaqueta 235 banderas en icons/flags_atlas.webp (lossless) + data/flags_uv.txt
├── rust_core/
│   ├── Cargo.toml                   # Rust Edition 2024: mlua (lua55+vendored), serde, serde_json, gltf, glow, glam, fontdue, image-webp, android_logger
│   └── src/
│       ├── lib.rs                   # Carga asíncrona (GLB + WebP), loop tiempo real, autoguardado mensual, tap-to-march y JNI Android
│       ├── mod_loader.rs            # Capa virtual de assets + overrides desde mods/, directorio saves/ y listado de archivos activos
│       ├── parser_txt.rs            # Parser léxico/sintáctico recursivo para archivos .txt
│       ├── map_glb.rs               # Lector del archivo binario world_map.glb
│       ├── game_state.rs            # Estado global: 4,198 estados, terrenos (% atq/def), moral y captura de batallones, combates multi-día, belicosidad y capitulación
│       ├── heavy_ai.rs              # IA pesada en Rust: pathfinding A* (incl. pase territorial), reclutamiento en hubs y soporte a combates
│       ├── save_system.rs           # Guardado/carga JSON persistente (incl. moralidad): 3 ranuras manuales + 1 ranura extra de auto-guardado mensual
│       ├── ui_layout.rs             # Cargador de theme.txt, widgets (panel/image/flag/label/button/bar) y hit-test
│       ├── ui_lua.rs                # Puente Lua 5.5 para diseño UI (`lua/ui_renderer.lua`) y primitivas `draw.*` (incl. image/flag)
│       ├── lua_bridge.rs            # Integración Lua 5.5 (mlua), GraphicsQuality, terreno/moral, belicosidad, guardados y API `engine.*`
│       └── renderer_gles3.rs        # Shaders GLES 3.0 (globo con u_quality, post-FBO Bloom+ACES, picking, capitales, barras de moral, marcadores y combates)
├── android/
│   ├── build.gradle.kts             # Plugins Android/Kotlin
│   ├── settings.gradle.kts          # Configuración de módulos Gradle
│   ├── gradlew                      # Wrapper de Gradle
│   └── app/
│       ├── build.gradle.kts         # Tarea buildRustCore (cargo-ndk), ABI splits, noCompress (glb/ttf/webp) y OkHttp/Coroutines
│       └── src/main/
│           ├── AndroidManifest.xml  # Permiso INTERNET, OpenGL ES 3.0 y orientación apaisada
│           ├── java/com/territorioaustral/game/
│           │   ├── MainActivity.kt          # Inicializa mods/, DesignUpdater (corrutinas) y GameGLSurfaceView sin UI Kotlin
│           │   ├── DesignUpdater.kt         # Descarga incremental de .zip de diseño desde Releases hacia mods/ (OkHttp + Coroutines)
│           │   ├── GameGLSurfaceView.kt     # Contexto GLES3, gestos táctiles y puente de acciones/recarga de diseños hacia Rust
│           │   └── NativeBridge.kt          # Declaraciones JNI hacia libestrategia_core.so
│           └── assets/
│               ├── models/world_map.glb     # Globo 3D real generado con Blender
│               ├── icons/
│               │   ├── infantry_helmet.webp # Icono militar de casco en WebP sin pérdida
│               │   └── flags_atlas.webp     # Atlas 1088x720 en WebP sin pérdida con 235 banderas nacionales
│               ├── fonts/ui_bold.ttf        # Fuente UTF-8 para el renderizador OpenGL ES 3.0
│               ├── data/                    # provinces.txt, adjacency.txt, world_countries.txt, flags_uv.txt
│               ├── common/                  # nations.txt, units.txt, buildings.txt, name_pools.txt
│               ├── gui/                     # theme.txt, manifest.txt, screen_saves.txt, popup_border_warning.txt, popup_capitulation.txt, screen_*.txt, popup_*.txt
│               └── lua/                     # ui_renderer.lua, ui_controller.lua, ai_minor.lua, events.lua, world_gen.lua, parliament.lua, research.lua
└── src/App.tsx                      # Vista web mínima ("Hello World") requerida por el entorno
```
