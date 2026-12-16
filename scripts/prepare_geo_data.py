#!/usr/bin/env python3
"""
scripts/prepare_geo_data.py

Propósito y lógica:
Prepara los datos geográficos reales de Natural Earth para generar el mapa mundial .glb
con estados/provincias en TODOS los países del mundo:
- Utiliza `ne_10m_admin_1_states_provinces.geojson` para extraer las divisiones
  administrativas (estados, provincias, departamentos, óblasts) de todo el planeta.
- Mantiene máxima resolución en Latinoamérica (eps=0.04) y simplificación optimizada para
  móvil en el resto del mundo (eps=0.11) para conservar 60 FPS en OpenGL ES 3.0.
- Cruza cada país con `ne_50m_admin_0_countries.geojson` para asignar población civil real
  (`POP_EST`) y PIB real (`GDP_MD`, en millones USD) distribuidos proporcionalmente entre sus estados.
- Construye el grafo de adyacencia real y genera:
  1) /tmp/geo/processed_map.json (consumido por Blender)
  2) android/app/src/main/assets/data/provinces.txt (estados reales con población y PIB)
  3) android/app/src/main/assets/data/adjacency.txt (fronteras y cruces marítimos)
  4) android/app/src/main/assets/data/world_countries.txt (nombres en español y colores base)
"""

import json
import math
import os
import sys
from collections import defaultdict

LATAM_ISOS = {
    "ARG", "BLZ", "BOL", "BRA", "CHL", "COL", "CRI", "CUB", "DOM", "ECU",
    "SLV", "GTM", "GUY", "HTI", "HND", "JAM", "MEX", "NIC", "PAN", "PRY",
    "PER", "PRI", "SUR", "TTO", "URY", "VEN", "GUF",
}

RAW_10M_STATES = "/tmp/geo/ne_10m_states.geojson"
RAW_50M_COUNTRIES = "/tmp/geo/ne_50m_countries.geojson"

OUT_PROCESSED_JSON = "/tmp/geo/processed_map.json"
OUT_PROVINCES_TXT = "android/app/src/main/assets/data/provinces.txt"
OUT_ADJACENCY_TXT = "android/app/src/main/assets/data/adjacency.txt"
OUT_COUNTRIES_TXT = "android/app/src/main/assets/data/world_countries.txt"


def point_line_dist(pt, a, b):
    x, y = pt
    ax, ay = a
    bx, by = b
    dx = bx - ax
    dy = by - ay
    if dx == 0.0 and dy == 0.0:
        return math.hypot(x - ax, y - ay)
    t = ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)
    t = max(0.0, min(1.0, t))
    px = ax + t * dx
    py = ay + t * dy
    return math.hypot(x - px, y - py)


def douglas_peucker(pts, eps):
    if len(pts) <= 4:
        return pts
    dmax = 0.0
    idx = 0
    end = len(pts) - 1
    for i in range(1, end):
        d = point_line_dist(pts[i], pts[0], pts[end])
        if d > dmax:
            idx = i
            dmax = d
    if dmax > eps:
        left = douglas_peucker(pts[: idx + 1], eps)
        right = douglas_peucker(pts[idx:], eps)
        return left[:-1] + right
    return [pts[0], pts[end]]


def simplify_ring(ring, eps):
    if len(ring) < 4:
        return []
    closed = ring[0] == ring[-1]
    pts = ring[:-1] if closed else list(ring)
    if len(pts) < 3:
        return []
    mid = len(pts) // 2
    first = douglas_peucker(pts[: mid + 1], eps)
    second = douglas_peucker(pts[mid:] + [pts[0]], eps)
    res = first[:-1] + second[:-1]
    dedup = []
    for p in res:
        rx, ry = round(p[0], 3), round(p[1], 3)
        if not dedup or (abs(dedup[-1][0] - rx) > 1e-3 or abs(dedup[-1][1] - ry) > 1e-3):
            dedup.append([rx, ry])
    if len(dedup) < 3:
        return []
    return dedup


def ring_area(ring):
    if len(ring) < 3:
        return 0.0
    s = 0.0
    n = len(ring)
    for i in range(n):
        x1, y1 = ring[i]
        x2, y2 = ring[(i + 1) % n]
        s += x1 * y2 - x2 * y1
    return 0.5 * s


def ring_centroid(ring):
    area = ring_area(ring)
    if abs(area) < 1e-9:
        xs = [p[0] for p in ring]
        ys = [p[1] for p in ring]
        return (sum(xs) / len(xs), sum(ys) / len(ys))
    cx = 0.0
    cy = 0.0
    n = len(ring)
    for i in range(n):
        x1, y1 = ring[i]
        x2, y2 = ring[(i + 1) % n]
        cross = x1 * y2 - x2 * y1
        cx += (x1 + x2) * cross
        cy += (y1 + y2) * cross
    return (cx / (6.0 * area), cy / (6.0 * area))


def extract_polygons(geom, eps, min_area):
    polys = []
    gtype = geom.get("type")
    coords = geom.get("coordinates", [])
    raw_polys = [coords] if gtype == "Polygon" else (coords if gtype == "MultiPolygon" else [])
    for raw_poly in raw_polys:
        if not raw_poly:
            continue
        outer = simplify_ring(raw_poly[0], eps)
        if not outer:
            continue
        area = abs(ring_area(outer))
        if area < min_area:
            continue
        if ring_area(outer) < 0:
            outer.reverse()
        holes = []
        for h_ring in raw_poly[1:]:
            hole = simplify_ring(h_ring, eps)
            if hole and abs(ring_area(hole)) >= min_area * 0.5:
                if ring_area(hole) > 0:
                    hole.reverse()
                holes.append(hole)
        polys.append({"outer": outer, "holes": holes, "area": area})
    return polys


def sanitize_id(text):
    out = []
    for ch in text.upper():
        if ch.isalnum():
            out.append(ch)
        elif ch in (" ", "-", "_"):
            out.append("_")
    s = "".join(out).strip("_")
    while "__" in s:
        s = s.replace("__", "_")
    return s or "PROV"


def classify_terrain(lon, lat, is_latam):
    if is_latam:
        if -55.0 <= lat <= 11.0 and -81.5 <= lon <= -65.0:
            if (lat < -5.0 and lon < -66.0) or (lat >= -5.0 and -79.0 <= lon <= -71.0):
                return "andes"
        if 13.0 <= lat <= 29.0 and -109.0 <= lon <= -86.0:
            return "montana"
        if -12.0 <= lat <= 4.5 and -75.0 <= lon <= -49.0:
            return "selva"
        if (-27.0 <= lat <= -17.0 and -71.0 <= lon <= -67.5) or (23.0 <= lat <= 32.0 and -115.0 <= lon <= -103.0):
            return "desierto"
        if -42.0 <= lat <= -27.0 and -66.0 <= lon <= -53.0:
            return "llanura"
        return "costa"
    else:
        if 15.0 <= lat <= 33.0 and -15.0 <= lon <= 55.0:
            return "desierto"
        if 27.0 <= lat <= 42.0 and 70.0 <= lon <= 102.0:
            return "montana"
        if -10.0 <= lat <= 10.0 and 10.0 <= lon <= 145.0:
            return "selva"
        return "llanura"


def habitability_weight(lat, area, scalerank):
    # Pondera habitabilidad por latitud templada/subtropical y relevancia administrativa (scalerank)
    lat_factor = max(0.18, math.cos(math.radians(min(78.0, abs(lat)))) ** 1.4)
    rank_factor = 1.0 + max(0.0, 6.0 - float(scalerank or 5)) * 0.15
    return max(0.05, math.sqrt(max(area, 0.001)) * lat_factor * rank_factor)


def build_adjacency(provinces):
    cell_map = defaultdict(set)
    scale = 3.0  # celdas de 0.33 grados
    for idx, p in enumerate(provinces):
        for poly in p["polygons"]:
            for pt in poly["outer"]:
                gx = int(math.floor(pt[0] * scale))
                gy = int(math.floor(pt[1] * scale))
                for dx in (-1, 0, 1):
                    for dy in (-1, 0, 1):
                        cell_map[(gx + dx, gy + dy)].add(idx)

    neighbors = defaultdict(set)
    for cell_provs in cell_map.values():
        if len(cell_provs) < 2:
            continue
        plist = list(cell_provs)
        for i in range(len(plist)):
            a = plist[i]
            for j in range(i + 1, len(plist)):
                b = plist[j]
                neighbors[a].add(b)
                neighbors[b].add(a)

    # Conectar islas aisladas con su vecino más cercano por ruta marítima
    for idx, p in enumerate(provinces):
        if len(neighbors[idx]) == 0:
            cx, cy = p["centroid"]
            best_d = 1e9
            best_j = None
            for jdx, q in enumerate(provinces):
                if jdx == idx:
                    continue
                qx, qy = q["centroid"]
                d = math.hypot(cx - qx, cy - qy)
                if d < best_d:
                    best_d = d
                    best_j = jdx
            if best_j is not None:
                neighbors[idx].add(best_j)
                neighbors[best_j].add(idx)

    return neighbors


def main():
    if not os.path.exists(RAW_10M_STATES) or not os.path.exists(RAW_50M_COUNTRIES):
        print("Error: faltan archivos GeoJSON en /tmp/geo/", file=sys.stderr)
        sys.exit(1)

    with open(RAW_10M_STATES, "r", encoding="utf-8") as f:
        states_10m = json.load(f)
    with open(RAW_50M_COUNTRIES, "r", encoding="utf-8") as f:
        countries_50m = json.load(f)

    # Extraer población y PIB reales por país desde Natural Earth 50m
    country_meta = {}
    for feat in countries_50m.get("features", []):
        props = feat.get("properties", {})
        iso = props.get("ADM0_A3") or props.get("ISO_A3") or ""
        if not iso or iso == "ATA":
            continue
        pop = int(props.get("POP_EST") or 1_000_000)
        gdp = int(props.get("GDP_MD") or 5_000)
        name_es = props.get("NAME_ES") or props.get("NAME") or iso
        country_meta[iso] = {
            "iso": iso,
            "name": str(name_es).replace('"', "'"),
            "pop_est": max(50_000, pop),
            "gdp_md": max(200, gdp),
        }

    provinces = []
    seen_codes = set()
    prov_id = 1

    # Procesar estados/provincias para TODOS los países del mundo desde 10m admin-1
    for feat in states_10m.get("features", []):
        props = feat.get("properties", {})
        iso = props.get("adm0_a3", "")
        if not iso or iso == "ATA":
            continue
        name = props.get("name_es") or props.get("name") or props.get("admin") or "Estado"
        is_guf = (iso == "FRA" and "Guyane" in str(props.get("name") or ""))
        effective_iso = "GUF" if is_guf else iso
        is_latam = effective_iso in LATAM_ISOS

        eps = 0.04 if is_latam else 0.11
        min_area = 0.006 if is_latam else 0.015

        polys = extract_polygons(feat.get("geometry", {}), eps=eps, min_area=min_area)
        if not polys:
            polys = extract_polygons(feat.get("geometry", {}), eps=0.02 if is_latam else 0.05, min_area=0.0004)
        if not polys:
            continue

        largest = max(polys, key=lambda p: p["area"])
        cx, cy = ring_centroid(largest["outer"])
        total_area = sum(p["area"] for p in polys)
        scalerank = props.get("scalerank") or 5

        prefix = "LAT" if is_latam else "WLD"
        base_code = f"{prefix}_{effective_iso}_{sanitize_id(str(name))[:10]}"
        code = base_code
        suffix = 2
        while code in seen_codes:
            code = f"{base_code}_{suffix}"
            suffix += 1
        seen_codes.add(code)

        if effective_iso not in country_meta:
            country_meta[effective_iso] = {
                "iso": effective_iso,
                "name": str(props.get("admin") or effective_iso).replace('"', "'"),
                "pop_est": 250_000,
                "gdp_md": 1_200,
            }

        terrain = classify_terrain(cx, cy, is_latam)
        weight = habitability_weight(cy, total_area, scalerank)

        provinces.append({
            "id": prov_id,
            "code": code,
            "name": str(name).replace('"', "'"),
            "owner": effective_iso,
            "is_latam": is_latam,
            "terrain": terrain,
            "centroid": [round(cx, 3), round(cy, 3)],
            "weight": weight,
            "area": total_area,
            "population": 100_000,
            "gdp_md": 500,
            "base_tax": 4,
            "manpower": 250,
            "polygons": [{"outer": p["outer"], "holes": p["holes"]} for p in polys],
        })
        prov_id += 1

    # Distribuir la población real y el PIB real de cada país entre todos sus estados
    by_owner = defaultdict(list)
    for p in provinces:
        by_owner[p["owner"]].append(p)

    for iso, plist in by_owner.items():
        meta = country_meta.get(iso, {"pop_est": 1_000_000, "gdp_md": 5_000})
        total_pop = meta["pop_est"]
        total_gdp = meta["gdp_md"]
        sum_w = sum(p["weight"] for p in plist) or 1.0
        for p in plist:
            share = p["weight"] / sum_w
            st_pop = max(12_000, int(round(total_pop * share)))
            st_gdp = max(25, int(round(total_gdp * share)))
            p["population"] = st_pop
            p["gdp_md"] = st_gdp
            p["base_tax"] = max(2, min(28, int(round(2 + math.log10(max(st_gdp, 10)) * 3.8))))
            p["manpower"] = max(120, min(15_000, int(round(st_pop / 4500.0))))

    neighbors = build_adjacency(provinces)

    os.makedirs(os.path.dirname(OUT_PROCESSED_JSON), exist_ok=True)
    os.makedirs(os.path.dirname(OUT_PROVINCES_TXT), exist_ok=True)

    with open(OUT_PROCESSED_JSON, "w", encoding="utf-8") as f:
        json.dump({"provinces": provinces}, f)

    with open(OUT_PROVINCES_TXT, "w", encoding="utf-8") as f:
        f.write("# Base de datos mundial de estados/provincias reales (Natural Earth 1:10m)\n")
        f.write("# Incluye población civil real y PIB estatal base (en millones USD).\n\n")
        for p in provinces:
            f.write("province = {\n")
            f.write(f"    id = {p['id']}\n")
            f.write(f"    code = \"{p['code']}\"\n")
            f.write(f"    name = \"{p['name']}\"\n")
            f.write(f"    owner = \"{p['owner']}\"\n")
            f.write(f"    is_latam = {'yes' if p['is_latam'] else 'no'}\n")
            f.write(f"    terrain = \"{p['terrain']}\"\n")
            f.write(f"    lon = {p['centroid'][0]}\n")
            f.write(f"    lat = {p['centroid'][1]}\n")
            f.write(f"    population = {p['population']}\n")
            f.write(f"    gdp_md = {p['gdp_md']}\n")
            f.write(f"    base_tax = {p['base_tax']}\n")
            f.write(f"    manpower = {p['manpower']}\n")
            f.write("}\n\n")

    with open(OUT_ADJACENCY_TXT, "w", encoding="utf-8") as f:
        f.write("# Grafo global de adyacencia entre todos los estados del planeta.\n\n")
        for idx, p in enumerate(provinces):
            n_ids = sorted(provinces[j]["id"] for j in neighbors[idx])
            n_str = " ".join(str(x) for x in n_ids)
            f.write(f"link = {{ from = {p['id']} to = {{ {n_str} }} }}\n")

    with open(OUT_COUNTRIES_TXT, "w", encoding="utf-8") as f:
        f.write("# Catálogo automático de nombres reales de países presentes en el mapa .glb\n\n")
        for iso in sorted(by_owner.keys()):
            meta = country_meta.get(iso, {"name": iso})
            f.write(f"country = {{ iso = \"{iso}\" name = \"{meta['name']}\" }}\n")

    latam_count = sum(1 for p in provinces if p["is_latam"])
    print(f"Estados generados: {len(provinces)} en total ({latam_count} LATAM + {len(provinces)-latam_count} Resto del Mundo) para {len(by_owner)} paises.")


if __name__ == "__main__":
    main()
