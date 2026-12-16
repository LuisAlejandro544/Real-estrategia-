# Territorio Austral: Estrategia Global (.apk)

Juego móvil de estrategia global en **tiempo real** para Android (`.apk`, compatible con 32 y 64 bits: `armeabi-v7a`, `arm64-v8a`, `x86_64`), construido sobre **OpenGL ES 3.0**, **Rust 1.100+**, **Lua 5.5** (`mlua 0.12`) y archivos moddeables **`.txt`**.

## Características principales

- **Mapa mundial 3D real (`.glb` generado en Blender):** 4,198 estados/provincias reales en 235 países de todo el mundo (`460` en Latinoamérica con máxima definición `1:10m` y `3,738` estados en el resto del mundo), con relieve andino y picking táctil en GPU.
- **Tiempo Real (Pausa + velocidades x1 a x5):** Simulación diaria continua en Rust con ticks mensuales hacia Lua para evitar lag en dispositivos móviles.
- **Población real y Sistema de PIB:** Cada estado cuenta con población civil y PIB real distribuidos desde datos de Natural Earth; incluye modo de mapa de calor de PIB en OpenGL ES 3.0.
- **Alianzas y Diplomacia completa:** Creación y ruptura de alianzas defensivas, pactos comerciales, misiones diplomáticas y llamado a aliados en guerra contra cualquiera de los 235 países.
- **Modo "Presidentes y Mundo Aleatorio":** Generación procedural en Lua 5.5 (`lua/world_gen.lua`) de presidentes, partidos, rasgos con efecto real, escaños parlamentarios y alianzas iniciales.
- **Parlamento y Árbol de Investigación Global:** Pantallas dedicadas (`gui/screen_parliament.txt`, `gui/screen_research.txt`) preparadas y enlazadas para próximas actualizaciones (marcadas como *Próximamente*).
- **Arquitectura abierta a mods:** Cualquier archivo `.txt` o `.lua` puede sobreescribirse desde la carpeta `mods/` del teléfono.

## Compilación del `.apk` (Sin necesidad de PC)

El flujo `.github/workflows/build-apk.yml` ejecuta pruebas unitarias en Rust (`cargo test`), compila `rust_core` mediante `cargo-ndk` para `arm64-v8a`, `armeabi-v7a` y `x86_64`, firma el paquete y genera el `.apk` descargable desde GitHub Actions listo para instalar o publicar en Uptodown.

Para detalles completos consulta:
- `STRUCTURE.md` — Árbol de archivos y módulos
- `ROADMAP.md` — Hoja de ruta de versiones
- `AI_CONTEXT.md` — Contexto técnico del motor
- `AGENTS.md` — Reglas de desarrollo para agentes
- `README_AI.md` — Arquitectura de IA híbrida (Lua 5.5 + Rust)
