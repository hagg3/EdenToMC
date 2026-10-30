#!/usr/bin/env python3
"""Generate `converter/src/mc112_colors.rs`: an average colour per 1.12 block, read from the
user's own Minecraft 1.12.2 client jar (ROADMAP R.1/C.1, `working/rules-engine-plan-2026-10-30.md`
§4.4). Only numbers are written; no texture data is ever committed.

    cd converter
    python3 tools/gen_colors.py --jar ~/Library/Application\\ Support/minecraft/versions/1.12.2/1.12.2.jar
    python3 tools/gen_colors.py --self-test      # synthetic jar, no Minecraft needed

Per registry block (flattened 1.21 name, from `gen_registry.py`):

1. Find its 1.12 blockstate file. 1.12 names these after model locations, not registry
   names, so several candidates are tried (`CANDIDATES` rewrites, then the 1.12 registry
   name). The variant whose key shares the most `k=v` pairs with the block's canonical
   state wins; multipart files contribute every part.
2. Follow the model's `parent` chain, resolve `#texture` references, and collect the
   texture used on each face (`elements`), or every texture for element-less models.
3. Average each texture's opaque pixels, alpha-weighted, first animation frame only. Faces
   with a `tintindex` are multiplied by the plains-biome tint (`TINTS`).
4. `rgb` = mean of the faces present; `top_rgb` = the up face (else `rgb`).

Blocks it cannot resolve are listed on stderr and left out (`rgb: null` in `registry_json`).
Stdlib only; PNGs are decoded here (8-bit greyscale/RGB/palette/RGBA, non-interlaced).
"""

import argparse
import importlib.util
import io
import json
import os
import struct
import sys
import tempfile
import zipfile
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "src", "mc112_colors.rs")

# Plains-biome tints for `tintindex` faces, by flattened name (1.12 colormap values at the
# plains temperature/rainfall). Anything tinted and not listed uses the grass tint.
GRASS_TINT = (0x91, 0xBD, 0x59)
FOLIAGE_TINT = (0x77, 0xAB, 0x2F)
TINTS = {
    "spruce_leaves": (0x61, 0x99, 0x61),
    "birch_leaves": (0x80, 0xA7, 0x55),
    "oak_leaves": FOLIAGE_TINT, "jungle_leaves": FOLIAGE_TINT, "acacia_leaves": FOLIAGE_TINT,
    "dark_oak_leaves": FOLIAGE_TINT, "vine": FOLIAGE_TINT,
    "lily_pad": (0x20, 0x80, 0x30),
    "redstone_wire": (0xFF, 0x00, 0x00),
}

DYES_112 = {"light_gray": "silver"}

# Blocks with no usable blockstate/model in the 1.12 jar (entity-rendered, fluids, or renamed
# in 1.13): name -> (texture, tint or None[, top texture]). Entity-only blocks (air, barrier,
# chests, signs, beds, banners, skulls, portals, structure_void, moving_piston) stay unresolved.
WATER_TINT = (0x3F, 0x76, 0xE4)
_INFESTED = {"infested_stone": "stone", "infested_cobblestone": "cobblestone",
             "infested_stone_bricks": "stonebrick", "infested_mossy_stone_bricks": "stonebrick_mossy",
             "infested_cracked_stone_bricks": "stonebrick_cracked",
             "infested_chiseled_stone_bricks": "stonebrick_carved"}
TEXTURE_OVERRIDES = {
    "water": ("blocks/water_still", WATER_TINT),
    "lava": ("blocks/lava_still", None),
    "short_grass": ("blocks/tallgrass", GRASS_TINT),
    "large_fern": ("blocks/double_plant_fern_top", GRASS_TINT),
    "azure_bluet": ("blocks/flower_houstonia", None),
    "rose_bush": ("blocks/double_plant_rose_top", None),
    "lilac": ("blocks/double_plant_syringa_top", None),
    "peony": ("blocks/double_plant_paeonia_top", None),
    "smooth_quartz": ("blocks/quartz_block_bottom", None),
    "smooth_stone": ("blocks/stone_slab_top", None),
    **{k: ("blocks/" + v, None) for k, v in _INFESTED.items()},
}
for _wood in ("oak", "spruce", "birch", "jungle", "acacia", "dark_oak"):
    TEXTURE_OVERRIDES[_wood + "_wood"] = (
        "blocks/log_" + _wood, None, "blocks/log_" + _wood)
TEXTURE_OVERRIDES["dark_oak_wood"] = ("blocks/log_big_oak", None, "blocks/log_big_oak")
for _dye, _old in (("white", "white"), ("orange", "orange"), ("magenta", "magenta"),
                   ("light_blue", "light_blue"), ("yellow", "yellow"), ("lime", "lime"),
                   ("pink", "pink"), ("gray", "gray"), ("light_gray", "silver"),
                   ("cyan", "cyan"), ("purple", "purple"), ("blue", "blue"),
                   ("brown", "brown"), ("green", "green"), ("red", "red"), ("black", "black")):
    TEXTURE_OVERRIDES[_dye + "_shulker_box"] = ("blocks/shulker_top_" + _old, None)


def candidates(name, legacy_name):
    """Blockstate file names to try for a flattened name, most specific first."""
    out = [name]
    n = name
    for new, old in DYES_112.items():
        n = n.replace(new, old)
    out.append(n)
    rewrites = [
        ("_terracotta", "_stained_hardened_clay"), ("polished_", "smooth_"),
        ("stone_bricks", "stonebrick"), ("bricks", "brick"), ("_wood", "_bark"),
    ]
    for a, b in rewrites:
        if a in n:
            out.append(n.replace(a, b))
    if name == "terracotta":
        out.append("hardened_clay")
    if name == "bricks":
        out.append("brick_block")
    if name == "grass_block":
        out.append("grass")
    out.append(legacy_name)
    seen, uniq = set(), []
    for c in out:
        if c not in seen:
            seen.add(c)
            uniq.append(c)
    return uniq


# ── PNG ─────────────────────────────────────────────────────────────────────

def decode_png(data):
    """→ (width, height, rows of (r, g, b, a) tuples)."""
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos, idat, palette, trns = 8, b"", None, None
    width = height = depth = ctype = interlace = None
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, ctype, _, _, interlace = struct.unpack(">IIBBBBB", body)
        elif kind == b"PLTE":
            palette = [tuple(body[i:i + 3]) for i in range(0, len(body), 3)]
        elif kind == b"tRNS":
            trns = body
        elif kind == b"IDAT":
            idat += body
        elif kind == b"IEND":
            break
    if depth != 8 or interlace:
        raise ValueError(f"unsupported PNG (bit depth {depth}, interlace {interlace})")
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    stride = width * channels
    raw = zlib.decompress(idat)
    rows, prev = [], bytearray(stride)
    for y in range(height):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - channels] if i >= channels else 0
            b = prev[i]
            c = prev[i - channels] if i >= channels else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else b if pb <= pc else c
                line[i] = (line[i] + pred) & 255
        prev = line
        px = []
        for x in range(width):
            v = line[x * channels:(x + 1) * channels]
            if ctype == 0:
                px.append((v[0], v[0], v[0], 255))
            elif ctype == 2:
                px.append((v[0], v[1], v[2], 255))
            elif ctype == 3:
                alpha = trns[v[0]] if trns and v[0] < len(trns) else 255
                px.append(palette[v[0]] + (alpha,))
            elif ctype == 4:
                px.append((v[0], v[0], v[0], v[1]))
            else:
                px.append(tuple(v))
        rows.append(px)
    return width, height, rows


def average(png_bytes):
    """Alpha-weighted mean of the first animation frame, or None if fully transparent."""
    w, h, rows = decode_png(png_bytes)
    rows = rows[:min(w, h)]  # animated textures stack frames vertically
    tot, acc = 0, [0, 0, 0]
    for row in rows:
        for r, g, b, a in row:
            tot += a
            acc[0] += r * a
            acc[1] += g * a
            acc[2] += b * a
    if tot == 0:
        return None
    return tuple(c / tot for c in acc)


# ── models ──────────────────────────────────────────────────────────────────

class Jar:
    def __init__(self, path):
        self.zip = zipfile.ZipFile(path)
        self.names = set(self.zip.namelist())
        self._avg = {}

    def json(self, path):
        if path not in self.names:
            return None
        return json.loads(self.zip.read(path).decode("utf-8"))

    def texture_avg(self, ref):
        ref = ref.split(":")[-1]
        if ref not in self._avg:
            path = f"assets/minecraft/textures/{ref}.png"
            self._avg[ref] = average(self.zip.read(path)) if path in self.names else None
        return self._avg[ref]

    def model(self, ref):
        """Merged textures and elements of a model, following `parent`."""
        ref = ref.split(":")[-1]
        if not ref.startswith("block/"):
            ref = "block/" + ref
        textures, elements, depth = {}, None, 0
        while ref and depth < 16:
            m = self.json(f"assets/minecraft/models/{ref}.json")
            if m is None:
                break
            for k, v in m.get("textures", {}).items():
                textures.setdefault(k, v)
            if elements is None and "elements" in m:
                elements = m["elements"]
            ref = m.get("parent", "").split(":")[-1]
            if ref.startswith("builtin/"):
                break
            depth += 1

        def resolve(t):
            for _ in range(16):
                if not t.startswith("#"):
                    return t
                t = textures.get(t[1:], "")
            return None

        faces = []  # (direction, texture, tinted)
        if elements:
            for el in elements:
                for d, face in el.get("faces", {}).items():
                    t = resolve(face.get("texture", ""))
                    if t:
                        faces.append((d, t, "tintindex" in face))
        else:
            for k, v in textures.items():
                t = resolve(v)
                if t and k != "particle":
                    faces.append(("any", t, False))
        return faces


def state_score(variant_key, props):
    if variant_key in ("normal", ""):
        return 0.5
    pairs = dict(kv.split("=", 1) for kv in variant_key.split(",") if "=" in kv)
    return sum(1 for k, v in props.items() if pairs.get(k) == v)


def block_faces(jar, name, legacy_name, props):
    for cand in candidates(name, legacy_name):
        bs = jar.json(f"assets/minecraft/blockstates/{cand}.json")
        if bs is None:
            continue
        models = []
        if "variants" in bs:
            key = max(bs["variants"], key=lambda k: state_score(k, props))
            v = bs["variants"][key]
            models.append((v[0] if isinstance(v, list) else v)["model"])
        for part in bs.get("multipart", []):
            a = part["apply"]
            models.append((a[0] if isinstance(a, list) else a)["model"])
        faces = [f for m in models for f in jar.model(m)]
        if faces:
            return cand, faces
    return None, []


def colour(jar, name, faces):
    per_dir = {}
    for d, tex, tinted in faces:
        avg = jar.texture_avg(tex)
        if avg is None:
            continue
        if tinted:
            tint = TINTS.get(name, GRASS_TINT)
            avg = tuple(c * t / 255 for c, t in zip(avg, tint))
        per_dir.setdefault(d, []).append(avg)
    if not per_dir:
        return None
    mean = lambda xs: tuple(sum(x[i] for x in xs) / len(xs) for i in range(3))
    dirs = {d: mean(v) for d, v in per_dir.items()}
    rgb = mean(list(dirs.values()))
    top = dirs.get("up", rgb)
    clamp = lambda c: tuple(max(0, min(255, round(x))) for x in c)
    return clamp(rgb), clamp(top)


# ── output ──────────────────────────────────────────────────────────────────

def load_registry():
    spec = importlib.util.spec_from_file_location("gen_registry", os.path.join(HERE, "gen_registry.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    _, blocks, _, _, _ = mod.build()
    return blocks


def render(rows, jar_label):
    o = ["// @generated by converter/tools/gen_colors.py — do not edit by hand.",
         f"// Average face colours per 1.12 block, from {jar_label}. Numbers only: no texture",
         "// data is committed. Regenerate:",
         "//   cd converter && python3 tools/gen_colors.py --jar <path>/minecraft-1.12.2.jar",
         "",
         "/// `(flattened name, mean of the six faces, up face)`, sorted by name.",
         "pub(crate) static COLORS: &[(&str, [u8; 3], [u8; 3])] = &["]
    for name, rgb, top in sorted(rows):
        o.append(f"    (\"{name}\", [{rgb[0]}, {rgb[1]}, {rgb[2]}], [{top[0]}, {top[1]}, {top[2]}]),")
    o.append("];")
    return "\n".join(o) + "\n"


def override_colour(jar, spec):
    avg = jar.texture_avg(spec[0])
    if avg is None:
        return None
    if spec[1]:
        avg = tuple(c * t / 255 for c, t in zip(avg, spec[1]))
    top = jar.texture_avg(spec[2]) if len(spec) > 2 else None
    clamp = lambda c: tuple(max(0, min(255, round(x))) for x in c)
    return clamp(avg), clamp(top or avg)


def run(jar_path, out_path, blocks):
    jar = Jar(jar_path)
    rows, missing = [], []
    for b in blocks:
        props = dict(b["states"][0][0])
        _, faces = block_faces(jar, b["name"], b["legacy_name"], props)
        c = colour(jar, b["name"], faces) if faces else None
        if c is None and b["name"] in TEXTURE_OVERRIDES:
            c = override_colour(jar, TEXTURE_OVERRIDES[b["name"]])
        if c is None:
            missing.append(b["name"])
        else:
            rows.append((b["name"],) + c)
    with open(out_path, "w", encoding="utf-8") as f:
        f.write(render(rows, "the user's minecraft-1.12.2.jar"))
    print(f"wrote {os.path.relpath(out_path)}: {len(rows)} blocks coloured, {len(missing)} not",
          file=sys.stderr)
    if missing:
        print("unresolved (rgb stays null): " + ", ".join(missing), file=sys.stderr)
    return rows, missing


# ── self-test ───────────────────────────────────────────────────────────────

def png(w, h, pixels):
    """Minimal RGBA PNG encoder (filter 0 rows) for the self-test."""
    raw = b"".join(b"\x00" + bytes(c for px in pixels[y * w:(y + 1) * w] for c in px)
                   for y in range(h))
    chunk = lambda k, d: struct.pack(">I", len(d)) + k + d + struct.pack(">I", zlib.crc32(k + d))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b""))


def self_test():
    a = "assets/minecraft/"
    cube = {"elements": [{"faces": {d: {"texture": f"#{d}"} for d in
                                    ("down", "up", "north", "south", "west", "east")}}]}
    files = {
        a + "models/block/cube.json": cube,
        a + "models/block/cube_all.json": {"parent": "block/cube", "textures": {
            d: "#all" for d in ("down", "up", "north", "south", "west", "east")}},
        a + "models/block/cube_column.json": {"parent": "block/cube", "textures": {
            "up": "#end", "down": "#end", "north": "#side", "south": "#side",
            "west": "#side", "east": "#side"}},
        a + "models/block/stone.json": {"parent": "block/cube_all", "textures": {"all": "blocks/stone"}},
        a + "blockstates/stone.json": {"variants": {"normal": {"model": "stone"}}},
        a + "models/block/hay.json": {"parent": "block/cube_column", "textures": {
            "end": "blocks/hay_top", "side": "blocks/hay_side"}},
        a + "blockstates/hay_block.json": {"variants": {
            "axis=x": {"model": "hay", "x": 90}, "axis=y": {"model": "hay"}}},
        a + "models/block/red_clay.json": {"parent": "block/cube_all", "textures": {
            "all": "blocks/hardened_clay_stained_red"}},
        a + "blockstates/red_stained_hardened_clay.json": {"variants": {"normal": {"model": "red_clay"}}},
    }
    textures = {
        # Stone: half (100,100,100) opaque, half (0,0,0) transparent → (100,100,100).
        "blocks/stone": png(2, 2, [(100, 100, 100, 255), (0, 0, 0, 0)] * 2),
        "blocks/hay_top": png(1, 1, [(200, 0, 0, 255)]),
        # Animated: 1×2, only the first frame counts.
        "blocks/hay_side": png(1, 2, [(0, 200, 0, 255), (255, 255, 255, 255)]),
        "blocks/hardened_clay_stained_red": png(1, 1, [(143, 61, 46, 255)]),
    }
    with tempfile.TemporaryDirectory() as tmp:
        jar = os.path.join(tmp, "fake.jar")
        with zipfile.ZipFile(jar, "w") as z:
            for p, j in files.items():
                z.writestr(p, json.dumps(j))
            for t, data in textures.items():
                z.writestr(f"{a}textures/{t}.png", data)
        blocks = [
            {"name": "stone", "legacy_name": "stone", "states": [((), [])]},
            {"name": "hay_block", "legacy_name": "hay_block", "states": [((("axis", "y"),), [])]},
            {"name": "red_terracotta", "legacy_name": "stained_hardened_clay", "states": [((), [])]},
            {"name": "nothing", "legacy_name": "nothing", "states": [((), [])]},
        ]
        rows, missing = run(jar, os.path.join(tmp, "out.rs"), blocks)
    got = {r[0]: r[1:] for r in rows}
    assert got["stone"] == ((100, 100, 100), (100, 100, 100)), got["stone"]
    # Hay: 2 end faces red, 4 side faces green → mean (67, 133, 0); top red.
    assert got["hay_block"] == ((67, 133, 0), (200, 0, 0)), got["hay_block"]
    assert got["red_terracotta"] == ((143, 61, 46), (143, 61, 46)), got["red_terracotta"]
    assert missing == ["nothing"], missing
    print("gen_colors self-test ok", file=sys.stderr)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--jar", help="path to minecraft-1.12.2.jar")
    ap.add_argument("--out", default=OUT)
    ap.add_argument("--self-test", action="store_true")
    args = ap.parse_args()
    if args.self_test:
        self_test()
        return
    if not args.jar:
        ap.error("--jar is required (or --self-test)")
    run(args.jar, args.out, load_registry())


if __name__ == "__main__":
    main()
