# README_AI — Arquitectura de Inteligencia Artificial y Generación de Mundo

Este documento describe cómo se divide la Inteligencia Artificial entre **Lua 5.5** y **Rust** para combinar máxima capacidad de modding con rendimiento fluido en tiempo real sobre 4,198 estados y 235 países.

## 1. IA Ligera y Diplomacia en Lua 5.5 (`lua/ai_minor.lua`)
- **Frecuencia:** Se ejecuta una vez por mes simulado (`on_month_tick()` -> `run_ai_minor_month()`) y de forma reactiva cuando el jugador propone tratados.
- **Responsabilidades:**
  - Evaluar aceptación o rechazo de **Alianzas Defensivas**, **Pactos de Pase Territorial** (`military_access`) y **Pactos Comerciales** según relación bilateral, región, rasgo del líder (`diplomat`, `maritime_trade`, etc.) y **penalización por belicosidad** del jugador.
  - Decidir inversiones económicas ligeras en tiempo de paz (construcción de `factory` o `trade_port` en capitales).
  - Solicitar reclutamiento realista de batallones en tiempo de paz mediante `engine.ai_recruit_realistic(iso, "infantry")`, respetando el límite estratégico de cada país (`battalion_cap`).

## 2. IA Pesada de Guerra, Hubs Realistas y Pathfinding en Rust (`rust_core/src/heavy_ai.rs` y `game_state.rs`)
- **Reclutamiento realista en centros urbanos (`compute_recruitment_hubs`):** Ninguna nación de la IA puede reclutar batallones arbitrariamente en provincias rurales periféricas. Solo reclutan en su capital y hasta 1–2 grandes centros urbanos/económicos según el tamaño del país, sujetos a tesorería, mano de obra y tope de mantenimiento (`realistic_battalion_cap`).
- **Pathfinding A\* esférico:** Busca rutas reales sobre el grafo de 4,198 estados (`adjacency.txt`) atravesando territorio propio, aliado, con **pacto de pase territorial** o enemigo en guerra, con distancia Haversine y coste de terreno (`andes`, `selva`, `montana`).
- **Combates multi-día, Terrenos, Moral y Retiradas/Captura (`engage_battalion_entry`, `advance_battles_one_day`):** La IA despacha columnas (`MarchOrder`) y evalúa guarniciones más batallones ya comprometidos en batalla (`ActiveBattle`), aplicando los bonos porcentuales de ataque/defensa del terreno y la moral de combate. Al perder un combate, cae la moral y los sobrevivientes ejecutan una retirada hacia zonas seguras interiores (`find_safe_retreat_path`); si quedan con baja moral o pocas tropas al ser capturados/rodeados, se eliminan del mapa, mientras que el colapso total dispara la capitulación (`check_capitulation`).

## 3. Generador Aleatorio (`lua/world_gen.lua`)
- En el **Modo Presidentes y Mundo Aleatorio**, Lua lee los pools moddeables y asigna a los 235 países presidentes, partidos políticos, rasgos con efecto real en Rust, distribución inicial de escaños parlamentarios y alianzas iniciales aleatorias.
