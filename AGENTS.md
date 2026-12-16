# AGENTS — Reglas de Desarrollo y Mantenimiento

1. **Separación estricta de capas:**
   - **Renderizado e interfaz:** Exclusivamente en Rust (`renderer_gles3.rs`) leyendo `gui/*.txt` y controlado por `lua/ui_controller.lua`. Nunca implementar pantallas o botones de juego en Kotlin.
   - **Web:** Mantener `src/App.tsx` únicamente con `Hello World` salvo instrucción explícita del usuario.
   - **Licencias:** Usar solo dependencias permisivas (MIT / Apache-2.0 / BSD / Zlib). No introducir librerías GPL/copyleft dentro del código compilado del `.apk`.

2. **Reglas de Rust y Compilación:**
   - Usar Rust estable (`Edition 2024`) con `mlua = "0.12"` (`lua55`, `vendored`).
   - Ejecutar `cargo check` y `cargo test` para verificar cambios en `rust_core/`, y ejecutar `cargo clean` al terminar para no dejar artefactos pesados en `rust_core/target/`.
   - Mantener los archivos de `rust_core/src/` modulares y con comentarios de cabecera que expliquen la lógica.

3. **Reglas de UI Moddeable (`.txt` y `.lua`):**
   - Evitar saturar una sola pantalla: cada sistema (Campaña, Alianzas, Ejército, Economía, Parlamento, Investigación, Mods, Ajustes) debe vivir en su propio archivo `gui/screen_*.txt` con botones claros de navegación o `gui/popup_*.txt` cuando sea contextual.
   - Evitar minimalismo extremo: conservar paneles delimitados, encabezados y paleta cartográfica definida en `gui/theme.txt`.

4. **Reglas de Android / Gradle:**
   - Conservar la tarea `buildRustCore` en `android/app/build.gradle.kts` conectada a `preBuild` para todas las arquitecturas (`arm64-v8a`, `armeabi-v7a`, `x86_64`).
   - No usar marcas registradas protegidas por derechos de autor en nombres de archivos o identificadores.
