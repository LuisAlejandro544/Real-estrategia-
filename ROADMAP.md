# ROADMAP — Territorio Austral

## Fase 1 (Completada — Base Jugable v0.1)
- [x] Mapa mundial 3D `.glb` generado con Blender desde Natural Earth (`4,198` estados en `235` países, detalle `1:10m` en Latinoamérica).
- [x] Motor nativo en Rust (`1.100+`) con renderizador puro OpenGL ES 3.0 (`#version 300 es`) y picking por FBO.
- [x] Sistema de interfaz declarativa moddeable en `.txt` y control/eventos en Lua 5.5 (`mlua 0.12`).
- [x] Simulación en Tiempo Real (Pausa y velocidades `x1` a `x5`).
- [x] Población civil real por estado y cálculo dinámico de PIB estatal/nacional (+ mapa de calor de PIB).
- [x] Sistema de creación de Alianzas, pactos comerciales, misiones diplomáticas y llamado a aliados.
- [x] Modo **Presidentes y Mundo Aleatorio** (`lua/world_gen.lua` + `common/name_pools.txt`).
- [x] Pantallas preparatorias de **Parlamento** y **Árbol de Investigación Global** (*Próximamente*).
- [x] Pipeline CI en GitHub Actions para generar `.apk` de 32 y 64 bits.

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
