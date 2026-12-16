# ROADMAP — Territorio Austral

## Fase 1 (Completada — Base Jugable v0.1)
- [x] Mapa mundial 3D `.glb` generado con Blender desde Natural Earth (`4,198` estados en `235` países, detalle `1:10m` en Latinoamérica), con relieve continuo, sombreado topográfico, fronteras jerárquicas y cuadrícula oceánica de 15°.
- [x] Motor nativo en Rust (Edition 2024) con renderizador puro OpenGL ES 3.0 (`#version 300 es`), picking exacto por FBO y carga segura en Android (`dlopen`/`AAsset_read`).
- [x] Pantalla de carga asíncrona (`gui/screen_loading.txt`) que procesa estados, adyacencias, texturas WebP y `.glb` en un hilo secundario mientras muestra progreso real y consejos.
- [x] Nombres de países proyectados sobre el globo 3D que aparecen al alejar la cámara, escalan con el zoom y se desvanecen al acercarse a las provincias.
- [x] Diseño y renderizado visual de interfaz controlado desde **Lua 5.5 (`lua/ui_renderer.lua`) + `.txt` (`gui/*.txt`, `gui/theme.txt`)**, con primitivas SDF en GPU (esquinas redondeadas, sombras suaves, bordes anti-aliased, degradados, adornos dorados, imágenes WebP, banderas, barras animadas y recarga en caliente).
- [x] Iconografía WebP sin pérdida a máxima compresión (`icons/infantry_helmet.webp`), atlas completo de **235 banderas nacionales** (`icons/flags_atlas.webp` + `data/flags_uv.txt`) e **iconos de capitales** en el globo 3D.
- [x] **Sistema de Batallones (~800 efectivos), moralidad, marchas en tiempo real y reclutamiento realista de IA** restringido a centros urbanos principales (`compute_recruitment_hubs`) con topes por población/tesorería.
- [x] **Terrenos por estado con ventajas porcentuales y guerra táctica:** Cada estado aplica bonos/penalizaciones porcentuales de ataque y defensa por terreno (`Andes`, `Montañoso`, `Selva`, `Desierto`, `Costa`, `Llanura`); aviso fronterizo sin guerra automática (`popup_border_warning.txt`), combates multi-día con baja de moral tras derrotas, captura/eliminación del mapa de batallones con baja moral o pocas tropas, retirada segura y capitulación con anexión.
- [x] **Reclamaciones territoriales y Belicosidad:** Recolección temporal de pruebas reales/falsas en territorios extranjeros, +5/+10 belicosidad al declarar guerra según reclamación, +20/+80 por conquista/anexión y decaimiento mensual (-1/mes).
- [x] **Guardado local persistente (3 ranuras manuales + 1 ranura extra de auto-guardado mensual)** en JSON (`save_system.rs` + `gui/screen_saves.txt`).
- [x] **6 niveles gráficos (`Patata`, `Ultra Bajos`, `Bajos`, `Medios`, `Altos`, `Max`) y Filtro Cinemático HDR** (Bloom radial de 12 muestras + ACES Filmic Tone Mapping + aberración cromática sutil + viñeta en FBO offscreen).
- [x] Simulación en Tiempo Real (Pausa y velocidades `x1` a `x5`).
- [x] Población civil real por estado y cálculo dinámico de PIB estatal/nacional (+ mapa de calor de PIB).
- [x] Sistema de creación de Alianzas, pactos de pase territorial, pactos comerciales, misiones diplomáticas y llamado a aliados.
- [x] Modo **Presidentes y Mundo Aleatorio** (`lua/world_gen.lua` + `common/name_pools.txt`).
- [x] Pantallas preparatorias de **Parlamento** y **Árbol de Investigación Global** (*Próximamente*).
- [x] Pipeline CI manual (`workflow_dispatch`) en GitHub Actions para generar APKs **Debug** separados por arquitectura móvil (`arm64-v8a` y `armeabi-v7a`).
- [x] Pipeline CI de diseños (`.github/workflows/release-design-zip.yml`) que empaqueta solo los `.lua`/`.txt` modificados en un `.zip` en GitHub Releases + descarga configurable en Ajustes (`BuildConfig.DEBUG` activo por defecto) con recarga en caliente.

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
- [x] Guardado rápido (3 ranuras manuales) y autoguardado mensual local en el dispositivo Android.
