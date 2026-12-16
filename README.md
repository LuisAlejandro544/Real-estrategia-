# Territorio Austral: Estrategia Global (.apk)

Juego móvil de estrategia global en **tiempo real** para Android (`.apk`, compilado en paquetes Debug separados para 32 y 64 bits: `armeabi-v7a` y `arm64-v8a`), construido sobre **OpenGL ES 3.0**, **Rust (Edition 2024)**, **Lua 5.5** (`mlua 0.12`) y archivos moddeables **`.txt`**.

## Características principales

- **Mapa mundial 3D cartográfico (`.glb` generado en Blender):** 4,198 estados/provincias reales en 235 países (`460` en Latinoamérica con definición `1:10m` y `3,738` estados en el resto del mundo), con elevación topográfica continua, sombreado orográfico, fronteras jerárquicas diferenciadas (internacionales, costeras y estatales), cuadrícula oceánica cada 15° y picking táctil exacto por GPU.
- **Nombres de países adaptativos al zoom:** Los rótulos geográficos aparecen al alejar la cámara según la jerarquía y tamaño del país, adaptan su tipografía al nivel de zoom y se desvanecen suavemente al acercarse a los estados.
- **Pantalla de carga asíncrona en segundo plano:** Abre al instante (`gui/screen_loading.txt`) con barra de progreso animada y consejos estratégicos mientras un hilo secundario carga estados, adyacencias, interfaces `.txt` y decodifica `world_map.glb`.
- **Diseño de interfaz en Lua 5.5 + `.txt`:** La maquetación declarativa vive en `gui/*.txt` y `gui/theme.txt`, mientras que **Lua 5.5 (`lua/ui_renderer.lua`)** controla el acabado visual (esquinas redondeadas SDF, sombras difuminadas, degradados metálicos, biseles, escuadras doradas, barras animadas y velos modales) sobre un único lote OpenGL ES 3.0.
- **Tiempo Real (Pausa + velocidades x1 a x5):** Simulación diaria continua en Rust con ticks mensuales hacia Lua para mantener fluidez en dispositivos móviles.
- **Población real y Sistema de PIB:** Cada estado cuenta con población civil y PIB real distribuidos desde datos de Natural Earth; incluye modo de mapa de calor de PIB en OpenGL ES 3.0.
- **Alianzas y Diplomacia completa:** Creación y ruptura de alianzas defensivas, pactos comerciales, misiones diplomáticas y llamado a aliados en guerra contra cualquiera de los 235 países.
- **Modo "Presidentes y Mundo Aleatorio":** Generación procedural en Lua 5.5 (`lua/world_gen.lua`) de presidentes, partidos, rasgos con efecto real, escaños parlamentarios y alianzas iniciales.
- **Parlamento y Árbol de Investigación Global:** Pantallas dedicadas (`gui/screen_parliament.txt`, `gui/screen_research.txt`) preparadas y enlazadas para próximas actualizaciones (marcadas como *Próximamente*).
- **Arquitectura abierta a mods:** Cualquier archivo `.txt` o `.lua` (incluidos `lua/ui_renderer.lua` y `gui/theme.txt`) puede sobreescribirse desde `mods/` en el teléfono y recargarse en caliente.

## Compilación del `.apk` (Sin necesidad de PC)

El flujo `.github/workflows/build-apk.yml` ejecuta las pruebas unitarias en Rust (`cargo test`), compila `rust_core` mediante `cargo-ndk` para `arm64-v8a` y `armeabi-v7a` (omitiendo `x86_64`), y genera **dos `.apk` Debug separados por arquitectura** descargables desde GitHub Actions para depuración e instalación directa en teléfono.

Para detalles completos consulta:
- `STRUCTURE.md` — Árbol de archivos y módulos
- `ROADMAP.md` — Hoja de ruta de versiones
- `AI_CONTEXT.md` — Contexto técnico del motor
- `AGENTS.md` — Reglas de desarrollo para agentes
- `README_AI.md` — Arquitectura de IA híbrida (Lua 5.5 + Rust)
