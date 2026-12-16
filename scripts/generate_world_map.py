#!/usr/bin/env python3
"""
scripts/generate_world_map.py

Propósito y lógica:
Script ejecutado directamente dentro de Blender (--background --python) para construir
el mapa mundial 3D real en formato binario glTF 2.0 (.glb):
  1) Crea la esfera oceánica base (Ocean_Globe) con resolución geodésica alta (subdivisions=6)
     para un horizonte suave y sin facetas en pantallas móviles.
  2) Triangula con Constrained Delaunay Triangulation (delaunay_2d_cdt) y muestreo interior
     las 460 provincias detalladas de Latinoamérica (Latam_Provinces_Detailed) y los 3,738
     estados del resto del mundo (World_Countries_Simplified).
  3) Aplica una función de relieve geográfico continua geo_elevation(lon, lat) y calcula
     normales topográficas por diferencias finitas para evitar escalones entre provincias
     vecinas y ofrecer sombreado realista de cordilleras (Andes, Himalaya, Rocosas, Alpes).
  4) Codifica el ID exacto de provincia (1..4198) en COLOR_0 con dominio POINT (por vértice),
     garantizando exportación 1:1 sin corrupción en Blender 3.4 glTF I/O ni mezclas de color.
  5) Deduplica y clasifica las aristas de frontera (internacional, costa, estatal interna)
     generando cintas suaves con unión en inglete/chaflán (sin picos ni Z-fighting) y exporta a:
     android/app/src/main/assets/models/world_map.glb
"""

import json
import math
import os
import sys

import bpy
from mathutils import Vector
from mathutils.geometry import delaunay_2d_cdt

INPUT_JSON = "/tmp/geo/processed_map.json"
OUT_GLB = os.path.abspath("android/app/src/main/assets/models/world_map.glb")
EARTH_RADIUS = 10.0

# Cadenas montañosas principales: (lista de (lon, lat), ancho_deg, amplitud)
MOUNTAIN_CHAINS = [
    # Cordillera de los Andes
    ([(-75.0, 10.5), (-78.5, 0.0), (-75.5, -10.5), (-68.5, -18.0),
      (-69.5, -26.0), (-70.2, -35.0), (-72.0, -45.0), (-72.5, -53.0)], 3.4, 0.092),
    # Sierra Madre y Montañas Rocosas
    ([(-100.5, 19.0), (-105.0, 25.0), (-109.0, 33.0), (-111.0, 41.0),
      (-116.0, 49.0), (-124.0, 58.0), (-145.0, 63.0)], 4.2, 0.072),
    # Pirineos, Alpes, Cárpatos
    ([(-2.0, 42.6), (3.0, 42.8)], 1.9, 0.036),
    ([(6.2, 45.2), (11.2, 46.8), (15.5, 47.2)], 2.2, 0.056),
    ([(22.5, 48.2), (25.8, 45.6)], 2.2, 0.032),
    # Atlas, Cáucaso, Anatolia, Zagros
    ([(-6.5, 31.8), (4.5, 35.5)], 2.2, 0.038),
    ([(40.0, 43.2), (48.0, 41.0)], 2.0, 0.052),
    ([(32.0, 39.0), (41.0, 39.0), (45.0, 36.5), (52.5, 30.0)], 2.8, 0.044),
    # Rift Etíope / África Oriental / Drakensberg
    ([(38.8, 9.8), (36.8, 1.0), (33.5, -7.5)], 3.8, 0.050),
    ([(28.5, -29.5), (26.5, -32.2)], 2.4, 0.032),
    # Himalaya, Pamir, Kunlun
    ([(71.0, 36.5), (78.0, 32.5), (86.0, 28.2), (95.0, 29.0), (101.0, 31.0)], 3.8, 0.110),
    # Montes Escandinavos y Urales
    ([(7.0, 61.0), (16.5, 67.5)], 2.5, 0.035),
    ([(59.5, 53.0), (60.0, 65.0)], 2.2, 0.028),
]

# Mesetas amplias: (lon0, lat0, sx, sy, amplitud)
PLATEAUS = [
    (-68.0, -18.5, 4.0, 4.2, 0.034),   # Altiplano Boliviano-Peruano
    (-45.5, -16.5, 7.5, 6.5, 0.022),   # Planalto Brasileño
    (-61.0, 5.0, 5.5, 2.8, 0.020),     # Escudo Guayanés
    (88.0, 33.0, 9.5, 4.2, 0.052),     # Meseta del Tíbet
    (18.0, -76.0, 25.0, 8.0, 0.030),   # Meseta Antártica
]


def dist_point_to_seg_sq(px, py, ax, ay, bx, by):
    vx = bx - ax
    vy = by - ay
    wx = px - ax
    wy = py - ay
    seg_len_sq = vx * vx + vy * vy
    if seg_len_sq <= 1e-12:
        return wx * wx + wy * wy
    t = max(0.0, min(1.0, (wx * vx + wy * vy) / seg_len_sq))
    dx = px - (ax + t * vx)
    dy = py - (ay + t * vy)
    return dx * dx + dy * dy


def geo_elevation(lon, lat):
    """
    Función de elevación continua en todo el planeta (sin saltos entre vecinos).
    El océano está en r = EARTH_RADIUS - 0.006 y la tierra parte en EARTH_RADIUS + 0.018.
    """
    h = 0.018

    # Micro-ondulación armónica suave para evitar llanuras plásticas
    h += 0.0038 * math.sin(lon * 0.24) * math.cos(lat * 0.29)
    h += 0.0022 * math.sin(lon * 0.61 + lat * 0.47)

    for pts, width, amp in MOUNTAIN_CHAINS:
        # Descarte rápido por caja aproximada
        min_d2 = 1e9
        w2 = (width * 2.8) ** 2
        for i in range(len(pts) - 1):
            ax, ay = pts[i]
            bx, by = pts[i + 1]
            if max(abs(lon - 0.5 * (ax + bx)), abs(lat - 0.5 * (ay + by))) > width * 6.0:
                continue
            d2 = dist_point_to_seg_sq(lon, lat, ax, ay, bx, by)
            if d2 < min_d2:
                min_d2 = d2
        if min_d2 < w2:
            h += amp * math.exp(-min_d2 / (width * width))

    for lon0, lat0, sx, sy, amp in PLATEAUS:
        dx = (lon - lon0) / sx
        dy = (lat - lat0) / sy
        d2 = dx * dx + dy * dy
        if d2 < 8.0:
            h += amp * math.exp(-d2)

    return h


def sphere_point(lon, lat, r):
    phi = math.radians(lon)
    theta = math.radians(lat)
    c_theta = math.cos(theta)
    x = r * c_theta * math.cos(phi)
    y = r * c_theta * math.sin(phi)
    z = r * math.sin(theta)
    return (x, y, z)


def topographic_normal(lon, lat):
    """
    Calcula la normal perturbada por el gradiente del relieve (sombreado orográfico)
    idéntica para cualquier provincia que toque el mismo punto (lon, lat).
    """
    eps = 0.14
    exag = 2.6
    r0 = EARTH_RADIUS + exag * geo_elevation(lon, lat)
    lon_p = min(180.0, lon + eps)
    lat_p = min(89.8, lat + eps)
    lon_m = max(-180.0, lon - eps)
    lat_m = max(-89.8, lat - eps)

    p_e = Vector(sphere_point(lon_p, lat, EARTH_RADIUS + exag * geo_elevation(lon_p, lat)))
    p_w = Vector(sphere_point(lon_m, lat, EARTH_RADIUS + exag * geo_elevation(lon_m, lat)))
    p_n = Vector(sphere_point(lon, lat_p, EARTH_RADIUS + exag * geo_elevation(lon, lat_p)))
    p_s = Vector(sphere_point(lon, lat_m, EARTH_RADIUS + exag * geo_elevation(lon, lat_m)))

    tang_east = p_e - p_w
    tang_north = p_n - p_s
    nrm = tang_east.cross(tang_north)
    if nrm.length < 1e-8:
        return Vector(sphere_point(lon, lat, r0)).normalized()
    nrm.normalize()
    radial = Vector(sphere_point(lon, lat, 1.0)).normalized()
    if nrm.dot(radial) < 0.0:
        nrm = -nrm
    return (nrm.x, nrm.y, nrm.z)


def clean_ring(ring, min_dist=1e-5):
    cleaned = []
    for pt in ring:
        if not cleaned or math.hypot(pt[0] - cleaned[-1][0], pt[1] - cleaned[-1][1]) >= min_dist:
            cleaned.append((float(pt[0]), float(pt[1])))
    if len(cleaned) >= 2 and math.hypot(cleaned[0][0] - cleaned[-1][0], cleaned[0][1] - cleaned[-1][1]) < min_dist:
        cleaned.pop()
    return cleaned


def point_in_ring(x, y, ring):
    inside = False
    n = len(ring)
    j = n - 1
    for i in range(n):
        xi, yi = ring[i]
        xj, yj = ring[j]
        if ((yi > y) != (yj > y)) and (x < (xj - xi) * (y - yi) / ((yj - yi) + 1e-15) + xi):
            inside = not inside
        j = i
    return inside


def point_in_polygon(x, y, outer, holes):
    if not point_in_ring(x, y, outer):
        return False
    for h in holes:
        if point_in_ring(x, y, h):
            return False
    return True


def build_polygon_triangles(outer, holes, step):
    """
    Triangula un polígono geográfico (con posibles agujeros) usando delaunay_2d_cdt
    y puntos interiores de rejilla para adaptarse suavemente a la curvatura del globo.
    """
    outer_clean = clean_ring(outer)
    if len(outer_clean) < 3:
        return [], []
    holes_clean = [clean_ring(h) for h in holes]
    holes_clean = [h for h in holes_clean if len(h) >= 3]

    vert_coords = []
    edges = []

    def add_ring(ring):
        start_idx = len(vert_coords)
        for pt in ring:
            vert_coords.append(Vector((pt[0], pt[1])))
        m = len(ring)
        for i in range(m):
            edges.append((start_idx + i, start_idx + ((i + 1) % m)))

    add_ring(outer_clean)
    for h in holes_clean:
        add_ring(h)

    xs = [p[0] for p in outer_clean]
    ys = [p[1] for p in outer_clean]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)

    if (max_x - min_x) > step * 0.65 or (max_y - min_y) > step * 0.65:
        nx = min(44, max(1, int((max_x - min_x) / step)))
        ny = min(44, max(1, int((max_y - min_y) / step)))
        dx = (max_x - min_x) / (nx + 1)
        dy = (max_y - min_y) / (ny + 1)
        for ix in range(1, nx + 1):
            px = min_x + ix * dx
            for iy in range(1, ny + 1):
                py = min_y + iy * dy
                if point_in_polygon(px, py, outer_clean, holes_clean):
                    vert_coords.append(Vector((px, py)))

    try:
        out_verts, _, out_faces, _, _, _ = delaunay_2d_cdt(
            vert_coords, edges, [], 0, 1e-6, False
        )
    except Exception:
        return [], []

    valid_tris = []
    for face in out_faces:
        if len(face) != 3:
            continue
        v0 = out_verts[face[0]]
        v1 = out_verts[face[1]]
        v2 = out_verts[face[2]]
        cx = (v0.x + v1.x + v2.x) / 3.0
        cy = (v0.y + v1.y + v2.y) / 3.0
        if point_in_polygon(cx, cy, outer_clean, holes_clean):
            cross = (v1.x - v0.x) * (v2.y - v0.y) - (v1.y - v0.y) * (v2.x - v0.x)
            if cross < -1e-12:
                valid_tris.append((face[0], face[2], face[1]))
            elif cross > 1e-12:
                valid_tris.append((face[0], face[1], face[2]))

    return out_verts, valid_tris


def create_material(name, rgba, roughness=0.65, metallic=0.05):
    mat = bpy.data.materials.new(name=name)
    mat.use_nodes = True
    bsdf = mat.node_tree.nodes.get("Principled BSDF")
    if bsdf:
        bsdf.inputs["Base Color"].default_value = rgba
        bsdf.inputs["Roughness"].default_value = roughness
        bsdf.inputs["Metallic"].default_value = metallic
    return mat


def build_provinces_mesh(name, prov_list, step, mat):
    """
    Construye la malla de provincias usando mesh.from_pydata y atributo COLOR_0 en
    dominio POINT (por vértice), garantizando integridad absoluta de IDs (1..4198).
    """
    verts = []
    faces = []
    v_colors = []
    v_normals = []
    v_uvs = []
    total_tris = 0

    for prov in prov_list:
        pid = prov["id"]
        is_latam = prov["is_latam"]

        r_col = (pid & 0xFF) / 255.0
        g_col = ((pid >> 8) & 0xFF) / 255.0
        b_col = 1.0 if is_latam else 0.0
        col_val = (r_col, g_col, b_col, 1.0)

        for poly in prov["polygons"]:
            out_verts, tris = build_polygon_triangles(poly["outer"], poly["holes"], step)
            if not tris:
                continue

            local_to_global = {}
            for tri in tris:
                g_tri = []
                for vi in tri:
                    gi = local_to_global.get(vi)
                    if gi is None:
                        v2d = out_verts[vi]
                        lon, lat = v2d.x, v2d.y
                        r = EARTH_RADIUS + geo_elevation(lon, lat)
                        gi = len(verts)
                        verts.append(sphere_point(lon, lat, r))
                        v_colors.append(col_val)
                        v_normals.append(topographic_normal(lon, lat))
                        v_uvs.append(((lon + 180.0) / 360.0, (lat + 90.0) / 180.0))
                        local_to_global[vi] = gi
                    g_tri.append(gi)
                if g_tri[0] != g_tri[1] and g_tri[1] != g_tri[2] and g_tri[0] != g_tri[2]:
                    faces.append((g_tri[0], g_tri[1], g_tri[2]))
                    total_tris += 1

    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(verts, [], faces)
    mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
    mesh.normals_split_custom_set_from_vertices(v_normals)
    mesh.use_auto_smooth = True

    col_attr = mesh.color_attributes.new(name="Col", type="FLOAT_COLOR", domain="POINT")
    flat_cols = [c for rgba in v_colors for c in rgba]
    col_attr.data.foreach_set("color", flat_cols)

    uv_layer = mesh.uv_layers.new(name="UVMap")
    loop_vert_idx = [0] * len(mesh.loops)
    mesh.loops.foreach_get("vertex_index", loop_vert_idx)
    flat_uvs = []
    for vi in loop_vert_idx:
        u, v = v_uvs[vi]
        flat_uvs.append(u)
        flat_uvs.append(v)
    uv_layer.data.foreach_set("uv", flat_uvs)

    mesh.materials.append(mat)
    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)

    print(f"[{name}] vertices={len(verts)} triangulos={total_tris}")
    return obj


def classify_and_build_borders(provinces):
    """
    Deduplica y clasifica todas las aristas de frontera:
      - clase 2: frontera internacional (entre países distintos)
      - clase 0: línea de costa / isla
      - clase 1: frontera interna estatal / provincial
    Construye cadenas continuas con uniones en inglete/chaflán para evitar picos y Z-fighting.
    """
    cell_size = 0.12
    grid = {}
    raw_segments = []

    for prov in provinces:
        pid = prov["id"]
        iso = prov["owner"]
        is_latam = prov["is_latam"]
        for poly in prov["polygons"]:
            rings = [clean_ring(poly["outer"])] + [clean_ring(h) for h in poly["holes"]]
            for ring in rings:
                n = len(ring)
                if n < 3:
                    continue
                for i in range(n):
                    a = ring[i]
                    b = ring[(i + 1) % n]
                    if math.hypot(b[0] - a[0], b[1] - a[1]) < 1e-5:
                        continue
                    mx = 0.5 * (a[0] + b[0])
                    my = 0.5 * (a[1] + b[1])
                    seg_idx = len(raw_segments)
                    raw_segments.append((pid, iso, is_latam, a, b, mx, my))
                    cell = (int(math.floor(mx / cell_size)), int(math.floor(my / cell_size)))
                    grid.setdefault(cell, []).append(seg_idx)

    thr_sq = 0.045 * 0.045
    dedup_edges = {}

    for pid, iso, is_latam, a, b, mx, my in raw_segments:
        cx = int(math.floor(mx / cell_size))
        cy = int(math.floor(my / cell_size))
        has_diff_owner = False
        has_same_owner = False

        for dx in (-1, 0, 1):
            for dy in (-1, 0, 1):
                for idx in grid.get((cx + dx, cy + dy), ()):
                    opid, oiso, _, oa, ob, omx, omy = raw_segments[idx]
                    if opid == pid:
                        continue
                    if (mx - omx) * (mx - omx) + (my - omy) * (my - omy) > thr_sq * 9.0:
                        d2 = dist_point_to_seg_sq(mx, my, oa[0], oa[1], ob[0], ob[1])
                    else:
                        d2 = dist_point_to_seg_sq(mx, my, oa[0], oa[1], ob[0], ob[1])
                    if d2 <= thr_sq:
                        if oiso != iso:
                            has_diff_owner = True
                            break
                        else:
                            has_same_owner = True
                if has_diff_owner:
                    break
            if has_diff_owner:
                break

        cls = 2 if has_diff_owner else (1 if has_same_owner else 0)
        ka = (round(a[0], 4), round(a[1], 4))
        kb = (round(b[0], 4), round(b[1], 4))
        if ka == kb:
            continue
        ek = (ka, kb) if ka < kb else (kb, ka)
        prev = dedup_edges.get(ek)
        if prev is None:
            dedup_edges[ek] = [cls, is_latam, ka, kb]
        else:
            if cls > prev[0]:
                prev[0] = cls
            prev[1] = prev[1] or is_latam

    def build_border_mesh(mesh_name, target_latam):
        # Agrupar por clase para construir polilíneas continuas sin mezclar grosores
        verts = []
        faces = []
        v_colors = []
        v_normals = []

        # (half_w, h_off, color_r)
        if target_latam:
            styles = {
                2: (0.0062, 0.0044, 1.0),
                0: (0.0030, 0.0032, 0.60),
                1: (0.0026, 0.0024, 0.25),
            }
        else:
            styles = {
                2: (0.0072, 0.0046, 1.0),
                0: (0.0036, 0.0034, 0.60),
                1: (0.0032, 0.0026, 0.25),
            }

        for cls in (1, 0, 2):
            edges_cls = [(e[2], e[3]) for e in dedup_edges.values() if e[1] == target_latam and e[0] == cls]
            if not edges_cls:
                continue

            adj = {}
            for ei, (ka, kb) in enumerate(edges_cls):
                adj.setdefault(ka, []).append((ei, kb))
                adj.setdefault(kb, []).append((ei, ka))

            used = [False] * len(edges_cls)
            chains = []

            # Primero nodos que no son de grado 2 (extremos y uniones), luego lazos cerrados
            start_nodes = [k for k, lst in adj.items() if len(lst) != 2] + list(adj.keys())
            for start in start_nodes:
                for ei, nxt in adj[start]:
                    if used[ei]:
                        continue
                    used[ei] = True
                    chain = [start, nxt]
                    curr = nxt
                    while True:
                        found = None
                        for nei, nnxt in adj[curr]:
                            if not used[nei]:
                                found = (nei, nnxt)
                                break
                        if found is None:
                            break
                        used[found[0]] = True
                        chain.append(found[1])
                        curr = found[1]
                    chains.append((chain, len(chain) >= 4 and chain[0] == chain[-1]))

            half_w, h_off, col_r = styles[cls]
            col_val = (col_r, 0.0, 0.0, 1.0)

            for chain, is_closed in chains:
                pts_2d = chain[:-1] if is_closed else chain
                if len(pts_2d) < 2:
                    continue

                pts_3d = []
                nrms_3d = []
                for lon, lat in pts_2d:
                    r = EARTH_RADIUS + geo_elevation(lon, lat) + h_off
                    p = Vector(sphere_point(lon, lat, r))
                    pts_3d.append(p)
                    nrms_3d.append(p.normalized())

                m = len(pts_3d)
                pairs = []

                def emit_pair(p, offset_vec, nrm):
                    ia = len(verts)
                    verts.append((p.x - offset_vec.x, p.y - offset_vec.y, p.z - offset_vec.z))
                    v_normals.append((nrm.x, nrm.y, nrm.z))
                    v_colors.append(col_val)

                    ib = len(verts)
                    verts.append((p.x + offset_vec.x, p.y + offset_vec.y, p.z + offset_vec.z))
                    v_normals.append((nrm.x, nrm.y, nrm.z))
                    v_colors.append(col_val)
                    pairs.append((ia, ib))

                for i in range(m):
                    p_curr = pts_3d[i]
                    nrm = nrms_3d[i]

                    has_prev = is_closed or i > 0
                    has_next = is_closed or i < m - 1

                    s_in = None
                    s_out = None
                    if has_prev:
                        p_prev = pts_3d[(i - 1) % m]
                        t_in = p_curr - p_prev
                        if t_in.length > 1e-7:
                            s_in = t_in.cross(nrm)
                            if s_in.length > 1e-7:
                                s_in.normalize()
                            else:
                                s_in = None
                    if has_next:
                        p_next = pts_3d[(i + 1) % m]
                        t_out = p_next - p_curr
                        if t_out.length > 1e-7:
                            s_out = t_out.cross(nrm)
                            if s_out.length > 1e-7:
                                s_out.normalize()
                            else:
                                s_out = None

                    if s_in is not None and s_out is not None:
                        dot_s = s_in.dot(s_out)
                        if dot_s > 0.15:
                            miter = s_in + s_out
                            if miter.length > 1e-6:
                                miter.normalize()
                                scale = min(1.0 / max(miter.dot(s_out), 0.45), 1.55)
                                emit_pair(p_curr, miter * (half_w * scale), nrm)
                            else:
                                emit_pair(p_curr, s_out * half_w, nrm)
                        else:
                            # Chaflán limpio en giros muy cerrados para evitar picos o cruces
                            emit_pair(p_curr, s_in * half_w, nrm)
                            emit_pair(p_curr, s_out * half_w, nrm)
                    elif s_out is not None:
                        emit_pair(p_curr, s_out * half_w, nrm)
                    elif s_in is not None:
                        emit_pair(p_curr, s_in * half_w, nrm)

                num_p = len(pairs)
                limit = num_p if is_closed else num_p - 1
                for i in range(limit):
                    a0, b0 = pairs[i]
                    a1, b1 = pairs[(i + 1) % num_p]
                    faces.append((a0, a1, b1))
                    faces.append((a0, b1, b0))

        mesh = bpy.data.meshes.new(mesh_name)
        mesh.from_pydata(verts, [], faces)
        mesh.polygons.foreach_set("use_smooth", [True] * len(mesh.polygons))
        mesh.normals_split_custom_set_from_vertices(v_normals)
        mesh.use_auto_smooth = True

        col_attr = mesh.color_attributes.new(name="Col", type="FLOAT_COLOR", domain="POINT")
        flat_cols = [c for rgba in v_colors for c in rgba]
        col_attr.data.foreach_set("color", flat_cols)

        mat = create_material(f"{mesh_name}_Mat", (0.09, 0.11, 0.14, 1.0), roughness=0.9, metallic=0.1)
        mesh.materials.append(mat)
        obj = bpy.data.objects.new(mesh_name, mesh)
        bpy.context.collection.objects.link(obj)
        print(f"[{mesh_name}] vertices={len(verts)} tris={len(faces)}")
        return obj

    build_border_mesh("Latam_Provinces_Detailed_Borders", True)
    build_border_mesh("World_Countries_Simplified_Borders", False)


def main():
    if not os.path.exists(INPUT_JSON):
        print(f"No existe {INPUT_JSON}", file=sys.stderr)
        sys.exit(1)

    with open(INPUT_JSON, "r", encoding="utf-8") as f:
        data = json.load(f)
    provinces = data["provinces"]

    bpy.ops.wm.read_factory_settings(use_empty=True)

    # 1) Esfera oceánica de alta resolución (horizonte suave)
    bpy.ops.mesh.primitive_ico_sphere_add(
        subdivisions=6, radius=EARTH_RADIUS - 0.006, location=(0.0, 0.0, 0.0)
    )
    ocean = bpy.context.active_object
    ocean.name = "Ocean_Globe"
    for poly in ocean.data.polygons:
        poly.use_smooth = True
    ocean_mat = create_material("Ocean_Mat", (0.04, 0.14, 0.24, 1.0), roughness=0.35, metallic=0.15)
    ocean.data.materials.append(ocean_mat)

    # 2) Latinoamérica detallada (1:10m admin-1) y Resto del Mundo (1:50m admin-1)
    latam_provs = [p for p in provinces if p["is_latam"]]
    world_provs = [p for p in provinces if not p["is_latam"]]

    latam_mat = create_material("Latam_Mat", (0.28, 0.48, 0.32, 1.0), roughness=0.65, metallic=0.05)
    world_mat = create_material("World_Mat", (0.38, 0.42, 0.38, 1.0), roughness=0.75, metallic=0.02)

    build_provinces_mesh("Latam_Provinces_Detailed", latam_provs, step=0.65, mat=latam_mat)
    build_provinces_mesh("World_Countries_Simplified", world_provs, step=1.6, mat=world_mat)

    # 3) Fronteras deduplicadas, clasificadas y suavizadas
    classify_and_build_borders(provinces)

    os.makedirs(os.path.dirname(OUT_GLB), exist_ok=True)
    bpy.ops.export_scene.gltf(
        filepath=OUT_GLB,
        export_format="GLB",
        export_texcoords=True,
        export_normals=True,
        export_colors=True,
        export_materials="EXPORT",
        export_extras=True,
        export_yup=True,
        export_apply=True,
    )
    size_mb = os.path.getsize(OUT_GLB) / (1024.0 * 1024.0)
    print(f"GLB exportado correctamente en {OUT_GLB} ({size_mb:.2f} MB)")


if __name__ == "__main__":
    main()
