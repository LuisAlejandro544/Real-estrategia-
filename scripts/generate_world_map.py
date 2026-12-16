#!/usr/bin/env python3
"""
scripts/generate_world_map.py

Propósito y lógica:
Script ejecutado directamente dentro de Blender (--background --python) para construir
el mapa mundial 3D real en formato binario glTF 2.0 (.glb):
  1) Crea la esfera oceánica base (Ocean_Globe) con geometría geodésica suave.
  2) Triangula con Constrained Delaunay Triangulation (delaunay_2d_cdt) y muestreo interior
     las 460 provincias detalladas de Latinoamérica (Latam_Provinces_Detailed) y los 150
     países simplificados del resto del mundo (World_Countries_Simplified).
  3) Proyecta cada vértice sobre el globo terráqueo 3D aplicando relieve topográfico real
     (Cordillera de los Andes, Sierra Madre, Himalaya) para que el mapa tenga volumen táctil.
  4) Codifica en el atributo COLOR_0 de cada vértice el ID exacto de la provincia y si
     pertenece a Latinoamérica, permitiendo en OpenGL ES 3.0 renderizar todo el planeta en
     pocas llamadas de dibujado y realizar picking táctil con precisión de provincia.
  5) Genera un mallado de fronteras (Province_Borders) y exporta el resultado final a:
     android/app/src/main/assets/models/world_map.glb
"""

import json
import math
import os
import sys

import bmesh
import bpy
from mathutils import Vector
from mathutils.geometry import delaunay_2d_cdt

INPUT_JSON = "/tmp/geo/processed_map.json"
OUT_GLB = os.path.abspath("android/app/src/main/assets/models/world_map.glb")
EARTH_RADIUS = 10.0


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


def terrain_elevation(lon, lat, terrain, is_latam):
    base = 0.032 if is_latam else 0.025
    if terrain == "andes":
        # Relieve andino pronunciado siguiendo la cordillera occidental sudamericana
        ridge = max(0.0, 1.0 - abs(lon - (-70.0 + max(0.0, (lat + 18.0) * 0.12))) / 5.5)
        return base + 0.035 + 0.075 * ridge
    if terrain == "montana":
        return base + 0.045
    if terrain == "selva":
        return base + 0.012
    if terrain == "desierto":
        return base + 0.018
    return base + 0.008


def sphere_point(lon, lat, r):
    phi = math.radians(lon)
    theta = math.radians(lat)
    c_theta = math.cos(theta)
    x = r * c_theta * math.cos(phi)
    y = r * c_theta * math.sin(phi)
    z = r * math.sin(theta)
    return (x, y, z)


def build_polygon_triangles(outer, holes, step):
    """
    Triangula un polígono geográfico (con posibles islas interiores/agujeros) usando
    la triangulación Delaunay restringida de Blender y puntos interiores de rejilla
    para que las mallas se adapten suavemente a la curvatura de la Tierra.
    """
    vert_coords = []
    edges = []

    def add_ring(ring):
        start_idx = len(vert_coords)
        for pt in ring:
            vert_coords.append(Vector((pt[0], pt[1])))
        m = len(ring)
        for i in range(m):
            edges.append((start_idx + i, start_idx + ((i + 1) % m)))

    add_ring(outer)
    for h in holes:
        add_ring(h)

    xs = [p[0] for p in outer]
    ys = [p[1] for p in outer]
    min_x, max_x = min(xs), max(xs)
    min_y, max_y = min(ys), max(ys)

    # Muestrear puntos interiores para evitar cuerdas planas sobre el globo
    if (max_x - min_x) > step * 0.7 or (max_y - min_y) > step * 0.7:
        nx = min(40, max(1, int((max_x - min_x) / step)))
        ny = min(40, max(1, int((max_y - min_y) / step)))
        dx = (max_x - min_x) / (nx + 1)
        dy = (max_y - min_y) / (ny + 1)
        for ix in range(1, nx + 1):
            px = min_x + ix * dx
            for iy in range(1, ny + 1):
                py = min_y + iy * dy
                if point_in_polygon(px, py, outer, holes):
                    vert_coords.append(Vector((px, py)))

    try:
        out_verts, _, out_faces, _, _, _ = delaunay_2d_cdt(
            vert_coords, edges, [], 0, 1e-5, False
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
        if point_in_polygon(cx, cy, outer, holes):
            # Asegurar ordenamiento outward-facing (CCW en lon/lat)
            cross = (v1.x - v0.x) * (v2.y - v0.y) - (v1.y - v0.y) * (v2.x - v0.x)
            if cross < 0:
                valid_tris.append((face[0], face[2], face[1]))
            elif cross > 1e-10:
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


def add_provinces_mesh(name, prov_list, step, mat):
    bm = bmesh.new()
    color_layer = bm.loops.layers.float_color.new("Col")
    uv_layer = bm.loops.layers.uv.new("UVMap")

    border_bm = bmesh.new()
    total_tris = 0

    for prov in prov_list:
        pid = prov["id"]
        is_latam = prov["is_latam"]
        terrain = prov["terrain"]

        # Codificar ID de provincia de 16 bits en R y G (lineal directo en FLOAT_COLOR)
        r_col = (pid & 0xFF) / 255.0
        g_col = ((pid >> 8) & 0xFF) / 255.0
        b_col = 1.0 if is_latam else 0.0
        col_val = (r_col, g_col, b_col, 1.0)

        for poly in prov["polygons"]:
            outer = poly["outer"]
            holes = poly["holes"]
            out_verts, tris = build_polygon_triangles(outer, holes, step)
            if not tris:
                continue

            # Crear vértices exclusivos por provincia para evitar interpolación de ID en bordes
            bm_verts = {}
            for tri in tris:
                for vi in tri:
                    if vi not in bm_verts:
                        v2d = out_verts[vi]
                        r = EARTH_RADIUS + terrain_elevation(v2d.x, v2d.y, terrain, is_latam)
                        pos = sphere_point(v2d.x, v2d.y, r)
                        bm_verts[vi] = bm.verts.new(pos)

            for tri in tris:
                v_a, v_b, v_c = bm_verts[tri[0]], bm_verts[tri[1]], bm_verts[tri[2]]
                if v_a == v_b or v_b == v_c or v_a == v_c:
                    continue
                try:
                    face = bm.faces.new((v_a, v_b, v_c))
                except ValueError:
                    continue
                face.smooth = True
                for loop, vi in zip(face.loops, tri):
                    v2d = out_verts[vi]
                    loop[color_layer] = col_val
                    loop[uv_layer].uv = ((v2d.x + 180.0) / 360.0, (v2d.y + 90.0) / 180.0)
                total_tris += 1

            # Construir cinta delgada de frontera sobre el anillo exterior
            ring_len = len(outer)
            half_w = 0.008 if is_latam else 0.012
            prev_pair = None
            first_pair = None
            for i in range(ring_len + 1):
                pt = outer[i % ring_len]
                nxt = outer[(i + 1) % ring_len]
                r_b = EARTH_RADIUS + terrain_elevation(pt[0], pt[1], terrain, is_latam) + 0.006
                p0 = Vector(sphere_point(pt[0], pt[1], r_b))
                p1 = Vector(sphere_point(nxt[0], nxt[1], r_b))
                tang = p1 - p0
                if tang.length < 1e-6:
                    continue
                nrm = p0.normalized()
                side = tang.cross(nrm).normalized() * half_w
                va = border_bm.verts.new(p0 - side)
                vb = border_bm.verts.new(p0 + side)
                if prev_pair is not None:
                    try:
                        border_bm.faces.new((prev_pair[0], prev_pair[1], vb, va))
                    except ValueError:
                        pass
                else:
                    first_pair = (va, vb)
                prev_pair = (va, vb)
            if prev_pair is not None and first_pair is not None and prev_pair != first_pair:
                try:
                    border_bm.faces.new((prev_pair[0], prev_pair[1], first_pair[1], first_pair[0]))
                except ValueError:
                    pass

    mesh = bpy.data.meshes.new(name)
    bm.to_mesh(mesh)
    bm.free()
    mesh.materials.append(mat)

    obj = bpy.data.objects.new(name, mesh)
    bpy.context.collection.objects.link(obj)

    border_mesh = bpy.data.meshes.new(f"{name}_Borders")
    border_bm.to_mesh(border_mesh)
    border_bm.free()
    border_mat = create_material(f"{name}_BorderMat", (0.09, 0.11, 0.14, 1.0), roughness=0.9, metallic=0.1)
    border_mesh.materials.append(border_mat)
    border_obj = bpy.data.objects.new(f"{name}_Borders", border_mesh)
    bpy.context.collection.objects.link(border_obj)

    print(f"[{name}] triangulos generados: {total_tris}")
    return obj, border_obj


def main():
    if not os.path.exists(INPUT_JSON):
        print(f"No existe {INPUT_JSON}", file=sys.stderr)
        sys.exit(1)

    with open(INPUT_JSON, "r", encoding="utf-8") as f:
        data = json.load(f)
    provinces = data["provinces"]

    bpy.ops.wm.read_factory_settings(use_empty=True)

    # 1) Esfera oceánica
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=5, radius=EARTH_RADIUS - 0.035, location=(0.0, 0.0, 0.0))
    ocean = bpy.context.active_object
    ocean.name = "Ocean_Globe"
    for poly in ocean.data.polygons:
        poly.use_smooth = True
    ocean_mat = create_material("Ocean_Mat", (0.04, 0.14, 0.24, 1.0), roughness=0.35, metallic=0.15)
    ocean.data.materials.append(ocean_mat)

    # 2) Latinoamérica detallada (1:10m admin-1) y Resto del Mundo simplificado (1:110m admin-0)
    latam_provs = [p for p in provinces if p["is_latam"]]
    world_provs = [p for p in provinces if not p["is_latam"]]

    latam_mat = create_material("Latam_Mat", (0.28, 0.48, 0.32, 1.0), roughness=0.65, metallic=0.05)
    world_mat = create_material("World_Mat", (0.38, 0.42, 0.38, 1.0), roughness=0.75, metallic=0.02)

    add_provinces_mesh("Latam_Provinces_Detailed", latam_provs, step=0.9, mat=latam_mat)
    add_provinces_mesh("World_Countries_Simplified", world_provs, step=2.8, mat=world_mat)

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
