# ROADMAP — Territorio Austral

## Fase 1 (Completada — Base Jugable v0.1)
- [x] Mapa mundial 3D `.glb` generado con Blender desde Natural Earth (`4,198` estados en `235` países, detalle `1:10m` en Latinoamérica), con relieve continuo, sombreado topográfico, fronteras jerárquicas y cuadrícula oceánica de 15°.
- [x] Motor nativo en Rust (Edition 2024) con renderizador puro OpenGL ES 3.0 (`#version 300 es`), picking exacto por FBO y carga segura en Android (`dlopen`/`AAsset_read`).
- [x] Pantalla de carga asíncrona (`gui/screen_loading.txt`) que procesa estados, adyacencias y `.glb` en un hilo secundario mientras muestra progreso real y consejos.
- [x] Nombres de países proyectados sobre el globo 3D que aparecen al alejar la cámara, escalan con el zoom y se desvanecen al acercarse a las provincias.
- [x] Diseño y renderizado visual de interfaz controlado desde **Lua 5.5 (`lua/ui_renderer.lua`) + `.txt` (`gui/*.txt`, `gui/theme.txt`)**, con primitivas SDF en GPU (esquinas redondeadas, sombras suaves, bordes anti-aliased, degradados, adornos dorados, barras animadas y recarga en caliente).
- [x] Simulación en Tiempo Real (Pausa y velocidades `x1` a `x5`).
- [x] Población civil real por estado y cálculo dinámico de PIB estatal/nacional (+ mapa de calor de PIB).
- [x] Sistema de creación de Alianzas, pactos comerciales, misiones diplomáticas y llamado a aliados.
- [x] Modo **Presidentes y Mundo Aleatorio** (`lua/world_gen.lua` + `common/name_pools.txt`).
- [x] Pantallas preparatorias de **Parlamento** y **Árbol de Investigación Global** (*Próximamente*).
- [x] Pipeline CI manual (`workflow_dispatch`) en GitHub Actions para generar APKs **Debug** separados por arquitectura móvil (`arm64-v8a` y `armeabi-v7a`).
- [x] Pipeline CI de diseños (`.github/workflows/release-design-zip.yml`) que empaqueta solo los `.lua`/`.txt` modificados en un `.zip` en GitHub Releases + descarga configurable en Ajustes (`BuildConfig.DEBUG` activo por defecto) con recarga en caliente.
- [x] Pantallas mejoradas de Reclutamiento (selección previa, ficha de unidad y botón de confirmación) y Gestor de Mods (guía clara y listado real de archivos en `mods/`).

## Fase 2 — Activación del Parlamento (v0.2)
- [ ] Votación real de leyes en `lua/parliament.lua` condicionada a los escaños de cada partido.
- [ ] Elecciones periódicas configurables y mociones de censura si cae la estabilidad.
- [ ] Nuevos rasgos de partidos y coaliciones parlamentarias moddeables en `.txt`.

## Fase 3 — Árbol de Investigación Global Activo (v0.3)
- [ ] Definición de tecnologías globales moddeables en `common/technologies.txt`.
- [ ] Puntos de investigación derivados del PIB y alfabetización/población de cada estado.
- [ ] Desbloqueo progresivo de unidades avanzadas, bonos de infraestructura y doctrinas.

## Fase 4 — Economía Profunda y Logística (v0.4)
- [ ] Rutas de suministro ferroviarias y marítimas con desgaste militar en Cordillera de los Andes y Amazonía.
- [ ] Deuda pública, emisión de bonos e inflación ligada al PIB.
- [ ] Guardado rápido y autoguardado mensual local en el dispositivo Android.
