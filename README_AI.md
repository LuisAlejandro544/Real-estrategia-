# README_AI — Arquitectura de Inteligencia Artificial y Generación de Mundo

Este documento describe cómo se divide la Inteligencia Artificial entre **Lua 5.5** y **Rust** para combinar máxima capacidad de modding con rendimiento fluido en tiempo real sobre 4,198 estados.

## 1. IA Ligera y Diplomacia en Lua 5.5 (`lua/ai_minor.lua`)
- **Frecuencia:** Se ejecuta una vez por mes simulado (`on_month_tick()` -> `run_ai_minor_month()`) y de forma reactiva cuando el jugador propone tratados.
- **Responsabilidades:**
  - Evaluar aceptación o rechazo de **Alianzas Defensivas** y **Pactos Comerciales** según relación bilateral, región y rasgo del líder (`diplomat`, `maritime_trade`, etc.).
  - Decidir inversiones económicas ligeras en tiempo de paz (construcción de `factory` o `trade_port` en capitales).
  - Reclutar guarniciones básicas según personalidad nacional.

## 2. IA Pesada de Guerra y Pathfinding en Rust (`rust_core/src/heavy_ai.rs`)
- **Invocación:** `lua/ai_minor.lua` delega explícitamente mediante `engine.run_heavy_war_ai(iso)` cuando una nación entra en guerra.
- **Responsabilidades:**
  - **Pathfinding A\* esférico:** Busca rutas óptimas sobre el grafo de 4,198 estados (`adjacency.txt`) usando distancia Haversine y penalizaciones de terreno (`andes`, `selva`, `montana`).
  - **Evaluación de frentes:** Identifica provincias fronterizas hostiles, puntúa valor estratégico (`base_tax` vs guarnición) y refuerza el frente desde la retaguardia.
  - **Resolución táctica:** Lanza ataques coordinados aplicando bonificadores defensivos de cordillera y rasgos militares (`marshal`).

## 3. Generador Aleatorio (`lua/world_gen.lua`)
- En el **Modo Presidentes y Mundo Aleatorio**, Lua lee los pools moddeables y asigna a los 235 países presidentes, partidos políticos, rasgos con efecto real en Rust, distribución inicial de escaños parlamentarios y alianzas iniciales aleatorias.
