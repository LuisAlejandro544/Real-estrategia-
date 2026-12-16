# STRUCTURE — Estructura del Repositorio

```text
/
├── .github/workflows/
│   ├── build-apk.yml                # CI manual (workflow_dispatch): cargo test + APKs Debug separados (arm64-v8a y armeabi-v7a)
│   └── release-design-zip.yml       # CI automático/manual: empaqueta solo los .lua/.txt de diseño modificados en un .zip en GitHub Releases
├── scripts/
│   ├── prepare_geo_data.py          # Procesa Natural Earth (4,198 estados, población, PIB y adyacencias)
│   └── generate_world_map.py        # Script de Blender: mallas, relieve continuo, fronteras jerárquicas y COLOR_0 POINT
├── rust_core/
│   ├── Cargo.toml                   # Rust Edition 2024: mlua (lua55+vendored), gltf, glow, glam, fontdue, android_logger
│   └── src/
│       ├── lib.rs                   # Carga asíncrona, loop tiempo real, gestos táctiles, recarga OTA de diseños y JNI Android
│       ├── mod_loader.rs            # Capa virtual de assets + overrides desde mods/ y listado de archivos activos
│       ├── parser_txt.rs            # Parser léxico/sintáctico recursivo para archivos .txt
│       ├── map_glb.rs               # Lector del archivo binario world_map.glb
│       ├── game_state.rs            # Estado global: 4,198 estados, PIB, alianzas, reloj y anclas CountryLabel
│       ├── heavy_ai.rs              # IA pesada en Rust: pathfinding A* y coordinación de frentes
│       ├── ui_layout.rs             # Cargador de theme.txt (colores + escalares), carga rápida de loading y hit-test
│       ├── ui_lua.rs                # Puente Lua 5.5 para diseño UI (`lua/ui_renderer.lua`) y primitivas `draw.*`
│       ├── lua_bridge.rs            # Integración Lua 5.5 (mlua), API `engine.*` (unidades, mods, toggle de diseños)
│       └── renderer_gles3.rs        # Shaders GLES 3.0 (globo, picking FBO, atlas TTF, SDF redondeado/sombras y DrawCmds)
├── android/
│   ├── build.gradle.kts             # Plugins Android/Kotlin
│   ├── settings.gradle.kts          # Configuración de módulos Gradle
│   ├── gradlew                      # Wrapper de Gradle
│   └── app/
│       ├── build.gradle.kts         # Tarea buildRustCore (cargo-ndk), ABI splits, BuildConfig (timestamp/API) y OkHttp/Coroutines
│       └── src/main/
│           ├── AndroidManifest.xml  # Permiso INTERNET, OpenGL ES 3.0 y orientación apaisada
│           ├── java/com/territorioaustral/game/
│           │   ├── MainActivity.kt          # Inicializa mods/, DesignUpdater (corrutinas) y GameGLSurfaceView sin UI Kotlin
│           │   ├── DesignUpdater.kt         # Descarga incremental de .zip de diseño desde Releases hacia mods/ (OkHttp + Coroutines)
│           │   ├── GameGLSurfaceView.kt     # Contexto GLES3, gestos táctiles y puente de acciones/recarga de diseños hacia Rust
│           │   └── NativeBridge.kt          # Declaraciones JNI hacia libestrategia_core.so
│           └── assets/
│               ├── models/world_map.glb     # Globo 3D real generado con Blender
│               ├── fonts/ui_bold.ttf        # Fuente UTF-8 para el renderizador OpenGL ES 3.0
│               ├── data/                    # provinces.txt, adjacency.txt, world_countries.txt
│               ├── common/                  # nations.txt, units.txt, buildings.txt, name_pools.txt
│               ├── gui/                     # theme.txt, manifest.txt, screen_loading.txt, screen_*.txt, popup_*.txt
│               └── lua/                     # ui_renderer.lua, ui_controller.lua, ai_minor.lua, events.lua, world_gen.lua, parliament.lua, research.lua
└── src/App.tsx                      # Vista web mínima ("Hello World") requerida por el entorno
```
