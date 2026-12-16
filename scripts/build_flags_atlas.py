#!/usr/bin/env python3
"""
scripts/build_flags_atlas.py

Propósito y lógica:
Genera el atlas único de banderas nacionales en formato WebP sin pérdida de calidad
(`android/app/src/main/assets/icons/flags_atlas.webp`) junto a su tabla de coordenadas UV
(`android/app/src/main/assets/data/flags_uv.txt`) para los 235 países de `world_countries.txt`.
"""

import concurrent.futures
import json
import math
import os
import re
import subprocess
import urllib.request

WORLD_COUNTRIES_TXT = "android/app/src/main/assets/data/world_countries.txt"
NATIONS_TXT = "android/app/src/main/assets/common/nations.txt"
OUT_ATLAS = "android/app/src/main/assets/icons/flags_atlas.webp"
OUT_UV_TXT = "android/app/src/main/assets/data/flags_uv.txt"
CACHE_DIR = ".tmp_preview/flags_raw"

# Equivalencias especiales de Natural Earth / territorios hacia ISO-3166 alpha-2
SPECIAL_ISO3_TO_2 = {
    "ALD": "ax",
    "KOS": "xk",
    "PSX": "ps",
    "SAH": "eh",
    "SDS": "ss",
    "CYN": "cy",
    "CLP": "fr",
    "ESB": "gb",
    "WSB": "gb",
    "IOA": "au",
    "KAB": "kz",
    "KAS": "in",
    "SOL": "so",
    "TWN": "tw",
    "ATF": "tf",
    "SGS": "gs",
    "HMD": "hm",
    "SHN": "sh",
    "SXM": "sx",
    "CUW": "cw",
    "MAF": "mf",
    "BLM": "bl",
}


def load_isos():
    isos = set()
    for path in (WORLD_COUNTRIES_TXT, NATIONS_TXT):
        if os.path.exists(path):
            with open(path, "r", encoding="utf-8") as f:
                txt = f.read()
            for m in re.findall(r'iso\s*=\s*"([A-Z0-9]{2,4})"', txt):
                isos.add(m)
    return sorted(isos)


def fetch_iso3_to_2():
    url = "https://raw.githubusercontent.com/lukes/ISO-3166-Countries-with-Regional-Codes/master/all/all.json"
    req = urllib.request.Request(url, headers={"User-Agent": "TerritorioAustralBuilder/1.0"})
    with urllib.request.urlopen(req, timeout=20) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    mapping = {}
    for row in data:
        a3 = (row.get("alpha-3") or "").upper()
        a2 = (row.get("alpha-2") or "").lower()
        if a3 and a2:
            mapping[a3] = a2
    mapping.update(SPECIAL_ISO3_TO_2)
    return mapping


def download_and_normalize_flag(args):
    import time
    iso3, iso2 = args
    raw_path = os.path.join(CACHE_DIR, f"{iso3}.png")
    norm_path = os.path.join(CACHE_DIR, f"{iso3}_64x44.png")
    if not os.path.exists(raw_path) and iso2:
        url = f"https://flagcdn.com/w80/{iso2}.png"
        for attempt in range(3):
            try:
                req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
                with urllib.request.urlopen(req, timeout=15) as resp:
                    data = resp.read()
                if data[:4] == b"\x89PNG":
                    with open(raw_path, "wb") as f:
                        f.write(data)
                    break
            except Exception:
                time.sleep(0.4 * (attempt + 1))

    if os.path.exists(raw_path):
        subprocess.run(
            ["convert", raw_path, "-alpha", "on", "-resize", "64x44!", norm_path],
            check=True,
        )
        return iso3, norm_path, True

    # Fallback limpio si algún territorio especial no tiene bandera en CDN
    subprocess.run(
        [
            "convert",
            "-size",
            "64x44",
            "xc:#26405c",
            "-fill",
            "#d4af37",
            "-draw",
            "rectangle 0,18 64,26",
            "-alpha",
            "on",
            norm_path,
        ],
        check=True,
    )
    return iso3, norm_path, False


def main():
    os.makedirs(CACHE_DIR, exist_ok=True)
    os.makedirs(os.path.dirname(OUT_ATLAS), exist_ok=True)
    os.makedirs(os.path.dirname(OUT_UV_TXT), exist_ok=True)

    isos = load_isos()
    iso_map = fetch_iso3_to_2()
    tasks = [(iso3, iso_map.get(iso3)) for iso3 in isos]

    results = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as ex:
        for res in ex.map(download_and_normalize_flag, tasks):
            results.append(res)

    ok_count = sum(1 for _, _, ok in results if ok)
    print(f"Banderas descargadas: {ok_count}/{len(results)}")

    cols = 16
    cell_w, cell_h = 64, 44
    pad = 2
    slot_w = cell_w + pad * 2
    slot_h = cell_h + pad * 2
    rows = math.ceil(len(results) / cols)
    atlas_w = cols * slot_w
    atlas_h = rows * slot_h

    # Construir montaje en lote con ImageMagick
    cmd = ["convert", "-size", f"{atlas_w}x{atlas_h}", "xc:none"]
    uv_lines = [
        "# data/flags_uv.txt",
        f"# Atlas {atlas_w}x{atlas_h} en icons/flags_atlas.webp para {len(results)} países.",
        "",
    ]

    for idx, (iso3, norm_path, _) in enumerate(results):
        col = idx % cols
        row = idx // cols
        px = col * slot_w + pad
        py = row * slot_h + pad
        cmd.extend([norm_path, "-geometry", f"+{px}+{py}", "-composite"])

        # Medio texel interior para evitar sangrado bilinear en OpenGL ES 3.0
        u0 = (px + 0.5) / atlas_w
        v0 = (py + 0.5) / atlas_h
        u1 = (px + cell_w - 0.5) / atlas_w
        v1 = (py + cell_h - 0.5) / atlas_h
        uv_lines.append(
            f'flag = {{ iso = "{iso3}" u0 = {u0:.6f} v0 = {v0:.6f} u1 = {u1:.6f} v1 = {v1:.6f} }}'
        )

    cmd.extend(
        [
            "-define",
            "webp:lossless=true",
            "-define",
            "webp:method=6",
            "-quality",
            "100",
            OUT_ATLAS,
        ]
    )
    subprocess.run(cmd, check=True)

    with open(OUT_UV_TXT, "w", encoding="utf-8") as f:
        f.write("\n".join(uv_lines) + "\n")

    size_kb = os.path.getsize(OUT_ATLAS) / 1024.0
    print(f"Atlas WebP sin perdida generado: {OUT_ATLAS} ({atlas_w}x{atlas_h}, {size_kb:.1f} KB)")


if __name__ == "__main__":
    main()
