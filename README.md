# Territorio Austral: Estrategia Global (.apk)

Juego móvil de estrategia global en **tiempo real** para Android (`.apk`, compilado en paquetes Debug separados para 32 y 64 bits: `armeabi-v7a` y `arm64-v8a`), construido sobre **OpenGL ES 3.0**, **Rust (Edition 2024)**, **Lua 5.5** (`mlua 0.12`) y archivos moddeables **`.txt`**.

## Características principales

- **Mapa mundial 3D cartográfico (`.glb` generado en Blender):** 4,198 estados/provincias reales en 235 países (`460` en Latinoamérica con definición `1:10m` y `3,738` estados en el resto del mundo), con elevación topográfica continua, sombreado orográfico, fronteras jerárquicas diferenciadas (internacionales, costeras y estatales), cuadrícula oceánica cada 15° y picking táctil exacto por GPU.
- **Banderas nacionales de los 235 países e iconos WebP sin pérdida:** Atlas `icons/flags_atlas.webp` (`1088x720`, WebP lossless a máxima compresión con coordenadas en `data/flags_uv.txt`) e insignia `icons/infantry_helmet.webp` decodificados nativamente en Rust con `image-webp` para mostrar banderas en todo el HUD, popups, diplomacia y marcadores sobre el mapa.
- **Batallones tácticos en el mapa y marchas en tiempo real:** Las fuerzas armadas se organizan en **Batallones** (~800 efectivos cada uno) representados directamente sobre el globo 3D con la bandera del país y su contador. El jugador puede seleccionar cualquier estado propio con batallones y tocar su destino en el mapa para despachar columnas en tiempo real con rutas punteadas, barras de avance, penalizaciones de terreno y combates al llegar.
- **Reclutamiento realista de la IA:** Las naciones controladas por la IA (`rust_core/src/game_state.rs`, `heavy_ai.rs` y `lua/ai_minor.lua`) reclutan batallones únicamente en su capital y hasta 1–2 centros urbanos/estratégicos principales (`compute_recruitment_hubs`), respetando límites realistas de población, tesorería y mantenimiento en lugar de generar tropas en provincias rurales aisladas.
- **6 niveles gráficos + Filtro Cinemático HDR/Bloom:** Desde **Ajustes**, el jugador puede elegir entre **Patata**, **Ultra Bajos**, **Bajos**, **Medios**, **Altos** y **Max** (con escalado dinámico de resolución y detalle de iluminación/relieve/mar), además de activar el **Filtro Cinemático** (FBO offscreen con Bloom radial de 12 muestras, aberración cromática sutil, tone mapping ACES Filmic, gradación cartográfica y viñeta suave).
- **Nombres de países adaptativos al zoom:** Los rótulos geográficos aparecen al alejar la cámara según la jerarquía y tamaño del país, adaptan su tipografía al nivel de zoom y se desvanecen suavemente al acercarse a los estados.
- **Pantalla de carga asíncrona en segundo plano:** Abre al instante (`gui/screen_loading.txt`) con barra de progreso animada y consejos estratégicos mientras un hilo secundario carga estados, adyacencias, texturas WebP, interfaces `.txt` y decodifica `world_map.glb`.
- **Diseño de interfaz en Lua 5.5 + `.txt`:** La maquetación declarativa vive en `gui/*.txt` y `gui/theme.txt`, mientras que **Lua 5.5 (`lua/ui_renderer.lua`)** controla el acabado visual (esquinas redondeadas SDF, sombras difuminadas, degradados metálicos, biseles, escuadras doradas, imágenes WebP, banderas, barras animadas y velos modales) sobre un único lote OpenGL ES 3.0.
- **Tiempo Real (Pausa + velocidades x1 a x5):** Simulación diaria continua en Rust con ticks mensuales hacia Lua para mantener fluidez en dispositivos móviles.
- **Población real y Sistema de PIB:** Cada estado cuenta con población civil y PIB real distribuidos desde datos de Natural Earth; incluye modo de mapa de calor de PIB en OpenGL ES 3.0.
- **Alianzas y Diplomacia completa:** Creación y ruptura de alianzas defensivas, pactos comerciales, misiones diplomáticas y llamado a aliados en guerra contra cualquiera de los 235 países.
- **Modo "Presidentes y Mundo Aleatorio":** Generación procedural en Lua 5.5 (`lua/world_gen.lua`) de presidentes, partidos, rasgos con efecto real, escaños parlamentarios y alianzas iniciales.
- **Parlamento y Árbol de Investigación Global:** Pantallas dedicadas (`gui/screen_parliament.txt`, `gui/screen_research.txt`) preparadas y enlazadas para próximas actualizaciones (marcadas como *Próximamente*).
- **Arquitectura abierta a mods y actualizaciones de diseño OTA:** Cualquier archivo `.txt` o `.lua` (incluidos `lua/ui_renderer.lua` y `gui/theme.txt`) puede sobreescribirse desde `mods/` en el teléfono y recargarse en caliente. Desde **Ajustes**, el jugador puede aceptar o denegar la descarga automática de nuevos diseños `.zip` publicados en GitHub Releases (activo por defecto en compilaciones **Debug** para testeo).

## Compilación del `.apk` y Releases de Diseño (Sin necesidad de PC)

- **APK Debug manual (`.github/workflows/build-apk.yml`):** Se ejecuta **únicamente de forma manual** (`workflow_dispatch`). Corre `cargo test`, compila `rust_core` mediante `cargo-ndk` para `arm64-v8a` y `armeabi-v7a` (omitiendo `x86_64`), y genera dos `.apk` Debug separados por arquitectura.
- **Paquetes incrementales de diseño (`.github/workflows/release-design-zip.yml`):** Se dispara automáticamente al modificar archivos `.txt` en `gui/` o `.lua` en `lua/` (y también manualmente). Toma **únicamente los archivos de diseño modificados**, los comprime en un `.zip` con rutas relativas a `mods/` y los publica en [GitHub Releases](https://github.com/LuisAlejandro544/Real-estrategia-/releases) con etiqueta `design-*` para actualizar la interfaz sin compilar un nuevo `.apk` (los cambios en Rust o nuevos assets binarios como `.webp` sí requieren generar un nuevo `.apk`).

Para detalles completos consulta:
- `STRUCTURE.md` — Árbol de archivos y módulos
- `ROADMAP.md` — Hoja de ruta de versiones
- `AI_CONTEXT.md` — Contexto técnico del motor
- `AGENTS.md` — Reglas de desarrollo para agentes
- `README_AI.md` — Arquitectura de IA híbrida (Lua 5.5 + Rust)
