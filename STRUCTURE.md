# STRUCTURE — Estructura del Repositorio

```text
/
├── .github/workflows/
│   └── build-apk.yml                # Compilación automática del APK (32 y 64 bits) en GitHub Actions
├── scripts/
│   ├── prepare_geo_data.py          # Procesa Natural Earth (4,198 estados, población, PIB y adyacencias)
│   └── generate_world_map.py        # Script de Blender para exportar world_map.glb
├── rust_core/
│   ├── Cargo.toml                   # Rust Edition 2024: mlua (lua55+vendored), gltf, glow, glam, fontdue
│   └── src/
│       ├── lib.rs                   # Loop tiempo real, gestión de eventos táctiles y JNI Android
│       ├── mod_loader.rs            # Capa virtual de assets + overrides externos desde mods/
│       ├── parser_txt.rs            # Parser léxico/sintáctico recursivo para archivos .txt
│       ├── map_glb.rs               # Lector del archivo binario world_map.glb
│       ├── game_state.rs            # Estado global: 4,198 estados, PIB, población, alianzas y reloj
│       ├── heavy_ai.rs              # IA pesada en Rust: pathfinding A* y coordinación de frentes
│       ├── ui_layout.rs             # Cargador de pantallas/popups gui/*.txt y hit-testing táctil
│       ├── lua_bridge.rs            # Integración Lua 5.5 (mlua) y API engine.*
│       └── renderer_gles3.rs        # Shaders OpenGL ES 3.0 (#version 300 es), picking FBO y atlas TTF
├── android/
│   ├── build.gradle.kts             # Plugins Android/Kotlin
│   ├── settings.gradle.kts          # Configuración de módulos Gradle
│   ├── gradlew                      # Wrapper de Gradle
│   └── app/
│       ├── build.gradle.kts         # Tarea buildRustCore (cargo-ndk) obligatoria para 32/64 bits
│       └── src/main/
│           ├── AndroidManifest.xml  # Exige OpenGL ES 3.0 y orientación apaisada
│           ├── java/com/territorioaustral/game/
│           │   ├── MainActivity.kt          # Inicializa carpeta mods/ y vista OpenGL ES 3.0
│           │   ├── GameGLSurfaceView.kt     # Contexto GLES3 y envío de gestos táctiles a Rust
│           │   └── NativeBridge.kt          # Declaraciones JNI hacia libestrategia_core.so
│           └── assets/
│               ├── models/world_map.glb     # Globo 3D real generado con Blender
│               ├── fonts/ui_bold.ttf        # Fuente UTF-8 para el renderizador OpenGL ES 3.0
│               ├── data/                    # provinces.txt, adjacency.txt, world_countries.txt
│               ├── common/                  # nations.txt, units.txt, buildings.txt, name_pools.txt
│               ├── gui/                     # theme.txt, manifest.txt, screen_*.txt, popup_*.txt
│               └── lua/                     # ui_controller.lua, ai_minor.lua, events.lua, world_gen.lua, parliament.lua, research.lua
└── src/App.tsx                      # Vista web mínima ("Hello World") requerida por el entorno
```
