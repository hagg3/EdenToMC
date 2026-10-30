#!/usr/bin/env python3
"""Generate `converter/src/mc112_registry.rs`: the full Minecraft 1.12 block registry in
current (1.21) flattened names (ROADMAP R.1, `working/rules-engine-plan-2026-10-30.md` §4).

    python3 tools/gen_registry.py            # rewrite src/mc112_registry.rs
    python3 tools/gen_registry.py --check    # exit 1 if it is out of date

Run from `converter/`. Stdlib only, no network: the inputs are vendored under
`tools/data/minecraft-data/` (see the README there for the pinned commit).

What it does:

1. Reads `legacy.json` — every valid 1.12 `id:meta` and the 1.13 flattened state it became.
2. Renames 1.13 names that changed by 1.21 (`RENAMES`, `STATE_RENAMES`), and checks every
   resulting name, property and value against the 1.21.11 block list.
3. Works out which properties 1.12 actually **stores** per state. A property whose value is
   the same in every row of a name is render-only or derived (stairs `shape`, fence
   connections, `snowy`, `waterlogged`) and is dropped. Doors pack different properties
   per half (`SPLIT`), and a trapdoor's `powered` just mirrors `open` (`UNSTORED`).
4. Merges `id:meta` keys that flatten to the same stored state (still vs flowing water,
   leaves' check-decay bit, …) and picks the canonical one by `SECONDARY_IDS`, then
   `(id, meta)`. Canonical order is also the default order: a property left unset resolves
   to the first matching state, i.e. the 1.12 metadata-0 value (plan §4.3).
5. Asserts the per-name state sets are what step 3 claims (full products, except the
   declared `SPARSE` names), and writes the table.

Hand-maintained judgement lives in the ALL_CAPS tables below; everything else is derived.
"""

import json
import os
import re
import sys
from collections import OrderedDict, defaultdict

HERE = os.path.dirname(os.path.abspath(__file__))
DATA = os.path.join(HERE, "data", "minecraft-data")
OUT = os.path.join(HERE, "..", "src", "mc112_registry.rs")

# ── hand tables ─────────────────────────────────────────────────────────────

# 1.13 names gone by 1.21, for blocks that exist in 1.12. Each cites the renaming version.
RENAMES = {
    "sign": ("oak_sign", "1.14"),
    "wall_sign": ("oak_wall_sign", "1.14"),
    "grass_path": ("dirt_path", "1.17"),
    "grass": ("short_grass", "1.20.3"),
}

# 1.13 names that 1.21 *reused* for a different block. Not a rename the "missing name" check
# can find, so listed by hand: 1.13 `stone_slab` (1.12's stone_slab[variant=stone]) became
# `smooth_stone_slab` in 1.14, and `stone_slab` now names a new plain-stone slab 1.12 lacks.
REUSED = {
    "stone_slab": ("smooth_stone_slab", "1.14"),
}

# State-dependent renames: 1.17 split the cauldron into an empty `cauldron` and a filled
# `water_cauldron[level=1..3]`.
def state_rename(name, props):
    if name == "cauldron" and props.get("level", "0") != "0":
        return "water_cauldron", props
    if name == "cauldron":
        return "cauldron", {k: v for k, v in props.items() if k != "level"}
    return name, props

# 1.13 names accepted in v3 files as aliases (plan §4.2): renamed names 1.21 has not reused.
# `grass` is deliberately excluded even though 1.21 has no block by that name: it is in the
# collision list (1.12's `grass` is the grass *block*), and resolving it to the short-grass
# plant would silently swap blocks for anyone writing it by habit. It gets a hint instead.
ALIAS_EXCLUDE = {"grass"}

# "Did you mean" for 1.21 names that are not in 1.12 but have an obvious 1.12 stand-in, and
# for the excluded alias. Free-text; shown verbatim after "did you mean".
HINTS = {
    "stone_slab": "minecraft:smooth_stone_slab",
    "stone_stairs": "minecraft:cobblestone_stairs",
    "grass": "minecraft:grass_block (or minecraft:short_grass for the plant)",
}

# Blocks whose halves store different properties in the same metadata bits.
SPLIT = {name: "half" for name in (
    "oak_door", "iron_door", "spruce_door", "birch_door", "jungle_door", "acacia_door",
    "dark_oak_door",
)}

# Properties legacy.json carries but 1.12 derives from another stored one.
UNSTORED = {
    "oak_trapdoor": {"powered"},  # always equal to `open` in legacy.json; 1.12 stores open
    "iron_trapdoor": {"powered"},
}

# Names whose stored states are a genuine subset of the property product: 1.12 encodes only
# some combinations (floor/ceiling levers have two orientations, buttons one, mushroom
# blocks eleven face patterns). A combination outside the set is an error, not ignored.
SPARSE = {"lever", "stone_button", "oak_button", "brown_mushroom_block",
          "red_mushroom_block", "mushroom_stem"}

# Legacy ids that lose a tie: when two `id:meta` keys flatten to the same state, or a request
# leaves the distinguishing property unset, the other id wins. Flowing fluids, double slabs,
# lit/powered variants (except the lit redstone torch, which is the normal one), and
# tallgrass's dead-bush meta in favour of the real dead bush.
SECONDARY_IDS = {8, 10, 31, 43, 62, 74, 75, 94, 100, 124, 125, 150, 178, 181, 204}

DYES = ["white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
        "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black"]

GRAVITY = {"sand", "red_sand", "gravel", "anvil", "chipped_anvil", "damaged_anvil",
           "dragon_egg"} | {f"{c}_concrete_powder" for c in DYES}

# Blocks that break without a supporting block (plan §4.1's `attachment` tag).
ATTACHMENT_EXACT = {
    "torch", "wall_torch", "redstone_torch", "redstone_wall_torch", "ladder", "vine", "lever",
    "oak_sign", "oak_wall_sign", "rail", "powered_rail", "detector_rail", "activator_rail",
    "redstone_wire", "repeater", "comparator", "snow", "cactus", "sugar_cane", "lily_pad",
    "cocoa", "nether_wart", "wheat", "carrots", "potatoes", "beetroots", "pumpkin_stem",
    "melon_stem", "attached_pumpkin_stem", "attached_melon_stem", "short_grass", "fern",
    "dead_bush", "tall_grass", "large_fern", "sunflower", "lilac", "rose_bush", "peony",
    "brown_mushroom", "red_mushroom", "dandelion", "poppy", "blue_orchid", "allium",
    "azure_bluet", "red_tulip", "orange_tulip", "white_tulip", "pink_tulip", "oxeye_daisy",
    "tripwire_hook", "tripwire", "stone_pressure_plate", "oak_pressure_plate",
    "light_weighted_pressure_plate", "heavy_weighted_pressure_plate", "flower_pot", "cake",
    "fire", "chorus_flower", "chorus_plant",
}
ATTACHMENT_SUFFIX = ("_sapling", "_button", "_carpet", "_door", "_banner")

# Blocks 1.12 only renders correctly with a tile entity, which this converter does not write.
TILE_ENTITY_EXACT = {
    "chest", "trapped_chest", "ender_chest", "furnace", "dispenser", "dropper", "hopper",
    "brewing_stand", "enchanting_table", "beacon", "spawner", "note_block", "jukebox",
    "oak_sign", "oak_wall_sign", "flower_pot", "command_block", "repeating_command_block",
    "chain_command_block", "structure_block", "end_portal", "end_gateway",
    "daylight_detector", "comparator", "moving_piston",
}
TILE_ENTITY_SUFFIX = ("_bed", "_banner", "_shulker_box", "_skull", "_head")
TILE_ENTITY_PREFIX = ("potted_",)

DOOR_SUFFIX = "_door"

# Picker categories (plan §4.5). Hand lists, checked in order; the first hit wins.
NATURAL = {
    "stone", "granite", "diorite", "andesite", "dirt", "coarse_dirt", "podzol", "grass_block",
    "mycelium", "sand", "red_sand", "gravel", "clay", "bedrock", "ice", "packed_ice",
    "frosted_ice", "snow", "snow_block", "netherrack", "soul_sand", "end_stone", "obsidian",
    "water", "lava", "brown_mushroom_block", "red_mushroom_block", "mushroom_stem", "pumpkin",
    "carved_pumpkin", "melon", "sponge", "wet_sponge", "farmland", "dirt_path", "cobweb",
    "magma_block", "bone_block", "hay_block",
}
NATURAL_SUFFIX = ("_ore", "_log", "_wood", "_leaves")
NATURAL_PREFIX = ("infested_",)
COLOURED_KINDS = ("wool", "terracotta", "concrete", "concrete_powder", "carpet",
                  "glazed_terracotta")
LIGHT = {"glowstone", "sea_lantern", "jack_o_lantern", "redstone_lamp", "torch", "wall_torch",
         "end_rod", "magma_block"}
PLANTS_EXTRA = {"vine", "lily_pad", "cactus", "sugar_cane", "cocoa", "nether_wart", "wheat",
                "carrots", "potatoes", "beetroots", "pumpkin_stem", "melon_stem",
                "attached_pumpkin_stem", "attached_melon_stem", "chorus_plant",
                "chorus_flower"}
UTILITY = {
    "crafting_table", "furnace", "anvil", "chipped_anvil", "damaged_anvil", "enchanting_table",
    "brewing_stand", "cauldron", "water_cauldron", "ladder", "tnt", "piston", "sticky_piston",
    "piston_head", "moving_piston", "observer", "dispenser", "dropper", "hopper", "note_block",
    "jukebox", "daylight_detector", "tripwire", "tripwire_hook", "redstone_wire", "repeater",
    "comparator", "redstone_torch", "redstone_wall_torch", "redstone_block", "lever", "rail",
    "powered_rail", "detector_rail", "activator_rail", "command_block",
    "repeating_command_block", "chain_command_block", "structure_block", "structure_void",
    "barrier", "end_portal", "end_gateway", "nether_portal", "end_portal_frame", "spawner",
    "chest", "trapped_chest", "ender_chest", "cake", "flower_pot", "oak_sign", "oak_wall_sign",
    "beacon", "slime_block", "fire", "dragon_egg", "air",
}
UTILITY_SUFFIX = ("_button", "_pressure_plate", "_bed", "_banner", "_shulker_box", "_skull",
                  "_head")

# Shapes that are not a full cube although 1.12's bounding box says "block".
NOT_CUBE = {
    "chest", "trapped_chest", "ender_chest", "cactus", "cake", "snow", "farmland", "dirt_path",
    "enchanting_table", "end_portal_frame", "brewing_stand", "cauldron", "water_cauldron",
    "hopper", "anvil", "chipped_anvil", "damaged_anvil", "daylight_detector", "flower_pot",
    "piston_head", "moving_piston", "dragon_egg", "chorus_plant", "chorus_flower", "cocoa",
    "lily_pad", "repeater", "comparator", "ladder", "end_rod", "beacon", "iron_bars",
}

# ── helpers ─────────────────────────────────────────────────────────────────

STATE_RE = re.compile(r"^minecraft:([a-z0-9_]+)(?:\[(.*)\])?$")


def parse_state(s):
    m = STATE_RE.match(s)
    if not m:
        raise SystemExit(f"unparseable legacy state {s!r}")
    props = OrderedDict()
    if m.group(2):
        for kv in m.group(2).split(","):
            k, v = kv.split("=")
            props[k] = v
    return m.group(1), props


def load(name):
    with open(os.path.join(DATA, name), encoding="utf-8") as f:
        return json.load(f)


def modern_domains(block):
    """Property name → allowed values for a 1.21 block."""
    out = {}
    for st in block["states"]:
        if st["type"] == "bool":
            out[st["name"]] = ["true", "false"]
        else:
            out[st["name"]] = [str(v) for v in st["values"]]
    return out


def shape_of(name, bbox_112):
    if name in ("water", "lava"):
        return "fluid"
    for suffix, shape in (("_stairs", "stairs"), ("_slab", "slab"),
                          ("_fence_gate", "fence_gate"), ("_fence", "fence"),
                          ("_trapdoor", "trapdoor"), ("_door", "door"), ("_pane", "pane")):
        if name.endswith(suffix):
            return shape
    if name.endswith("_wall") and not name.endswith(("_banner", "_sign")):
        return "wall"
    if name == "iron_bars":
        return "pane"
    if bbox_112 == "block" and name not in NOT_CUBE and not is_attachment(name) \
            and not is_tile_entity(name):
        return "cube"
    return "other"


def is_attachment(name):
    return name in ATTACHMENT_EXACT or name.endswith(ATTACHMENT_SUFFIX)


def is_tile_entity(name):
    return (name in TILE_ENTITY_EXACT or name.endswith(TILE_ENTITY_SUFFIX)
            or name.startswith(TILE_ENTITY_PREFIX))


def category_of(name, material_112):
    if name in UTILITY or name.endswith(UTILITY_SUFFIX) or is_tile_entity(name):
        return "utility"
    if "glass" in name:
        return "glass"
    for c in DYES:
        if name.startswith(c + "_") and name[len(c) + 1:] in COLOURED_KINDS:
            return "coloured"
    if name in NATURAL or name.endswith(NATURAL_SUFFIX) or name.startswith(NATURAL_PREFIX):
        return "natural"
    if name in LIGHT:
        return "light"
    if name == "terracotta":
        return "coloured"
    if name in PLANTS_EXTRA or material_112 == "plant" or (
            is_attachment(name) and not name.endswith(("_carpet", "_door", "_button"))):
        return "plants"
    return "building"


def rust_str(s):
    return json.dumps(s)  # JSON string escaping is valid Rust for these ASCII names


# ── build ───────────────────────────────────────────────────────────────────

def build():
    legacy = load("legacy.json")["blocks"]
    blocks112 = {b["id"]: b for b in load("blocks-1.12.json")}
    modern = {b["name"]: b for b in load("blocks-1.21.11.json")}
    with open(os.path.join(DATA, "COMMIT"), encoding="utf-8") as f:
        commit = f.read().strip()

    all_renames = dict(RENAMES)
    all_renames.update(REUSED)

    # rows[name] = list of (id, meta, props) after renaming, in legacy.json order.
    rows = defaultdict(list)
    names_113 = set()
    for key, state in legacy.items():
        id_s, meta_s = key.split(":")
        bid, meta = int(id_s), int(meta_s)
        name, props = parse_state(state)
        names_113.add(name)
        if name in all_renames:
            name = all_renames[name][0]
        name, props = state_rename(name, props)
        rows[name].append((bid, meta, props))

    errors = []
    blocks = []
    for name in sorted(rows):
        rs = rows[name]
        if name not in modern:
            errors.append(f"{name}: not a 1.21.11 block — add it to RENAMES/REUSED")
            continue
        domains = modern_domains(modern[name])
        keys = list(rs[0][2].keys())
        for _, _, p in rs:
            if list(p.keys()) != keys and set(p.keys()) != set(keys):
                errors.append(f"{name}: rows disagree on property keys")
        # Name-level unstored: constant across every row, or declared.
        varying = [k for k in keys if len({p[k] for _, _, p in rs}) > 1]
        varying = [k for k in varying if k not in UNSTORED.get(name, set())]

        split = SPLIT.get(name)
        stored_rows = []
        for bid, meta, p in rs:
            if split:
                part = [q for _, _, q in rs if q[split] == p[split]]
                keep = [k for k in varying
                        if k == split or len({q[k] for q in part}) > 1]
            else:
                keep = varying
            stored = OrderedDict((k, p[k]) for k in sorted(keep))
            for k, v in stored.items():
                if k not in domains or v not in domains[k]:
                    errors.append(f"{name}: stored {k}={v} is not valid in 1.21.11")
            stored_rows.append((bid, meta, stored))

        # Merge `id:meta` keys that flatten to the same stored state; canonical order.
        def rank(row):
            bid, meta, _ = row
            return (bid in SECONDARY_IDS, bid, meta)

        stored_rows.sort(key=rank)
        states = OrderedDict()
        for bid, meta, stored in stored_rows:
            states.setdefault(tuple(stored.items()), []).append((bid, meta))

        # Product check: every name is a full product of its stored domains, per partition
        # for split names, unless declared sparse.
        if name not in SPARSE:
            parts = defaultdict(list)
            for st in states:
                d = dict(st)
                parts[d.get(split) if split else None].append(d)
            for part_key, part in parts.items():
                pkeys = sorted(part[0].keys())
                size = 1
                for k in pkeys:
                    size *= len({d[k] for d in part})
                if size != len(part):
                    errors.append(
                        f"{name}[{split}={part_key}]: {len(part)} stored states of {size} — "
                        "declare it in SPLIT, UNSTORED or SPARSE")

        # Exported property domains: stored keys, values in canonical-state order.
        prop_values = OrderedDict()
        for st in states:
            for k, v in st:
                vals = prop_values.setdefault(k, [])
                if v not in vals:
                    vals.append(v)
        ignored = sorted(k for k in domains if k not in prop_values)

        primary_id = next(iter(states.values()))[0][0]
        b112 = blocks112[primary_id]
        blocks.append({
            "name": name,
            "legacy_id": primary_id,
            "legacy_name": b112["name"],
            "category": category_of(name, b112.get("material")),
            "shape": shape_of(name, b112.get("boundingBox")),
            "tags": [t for t, hit in (
                ("gravity", name in GRAVITY),
                ("attachment", is_attachment(name)),
                ("tile_entity", is_tile_entity(name)),
                ("door", name.endswith(DOOR_SUFFIX)),
            ) if hit],
            "props": prop_values,
            "ignored": ignored,
            "states": list(states.items()),
        })

    # Aliases: renamed 1.13 names that 1.21 has not reused, minus the excluded ones.
    aliases = sorted((old, new, ver) for old, (new, ver) in RENAMES.items()
                     if old not in modern and old not in ALIAS_EXCLUDE)

    registry_names = {b["name"] for b in blocks}
    modern_only = sorted(n for n in modern if n not in registry_names)
    for n in HINTS:
        if n in registry_names:
            errors.append(f"HINTS: {n} is a 1.12 block; a hint would shadow it")

    # Collisions (plan §4.2): 1.12 registry names that also exist as a flattened (1.13 or
    # 1.21) name meaning something else.
    by_name = {b["name"]: b for b in blocks}
    alias_map = {old: new for old, new, _ in aliases}

    def ids_of(flat_name):
        b = by_name.get(flat_name)
        return {i for _, keys in b["states"] for i, _ in keys} if b else set()

    collisions = []
    for bid, b in sorted(blocks112.items()):
        n = b["name"]
        if n not in names_113 and n not in modern:
            continue
        # What a v3 reader would make of `n`: the flattened block, or an alias's target.
        if bid in ids_of(alias_map.get(n, n)):
            continue  # same block in both vocabularies (`water`, `wall_sign` → oak_wall_sign)
        if n in by_name:
            meaning = f"{n} (1.12 id {sorted(ids_of(n))[0]})"
        elif n in all_renames:
            meaning = f"1.13 `{n}`, now {all_renames[n][0]}"
        else:
            meaning = f"{n}, a 1.21 block not in 1.12"
        collisions.append((n, bid, meaning))

    if errors:
        raise SystemExit("gen_registry: " + "\n  ".join(["inconsistent input:"] + errors))
    return commit, blocks, aliases, modern_only, collisions


def render(commit, blocks, aliases, modern_only, collisions):
    o = []
    w = o.append
    w("// @generated by converter/tools/gen_registry.py — do not edit by hand.")
    w(f"// Source: PrismarineJS/minecraft-data@{commit} (MIT), vendored in tools/data/.")
    w("// Regenerate: `cd converter && python3 tools/gen_registry.py`.")
    w("")
    w(f"/// The minecraft-data commit this registry was generated from.")
    w(f"pub const REGISTRY_SOURCE: &str = \"PrismarineJS/minecraft-data@{commit}\";")
    w("")
    w("/// Every 1.12 block, by its current (1.21) flattened name, sorted by name.")
    w("pub(crate) static REGISTRY: &[RegBlock] = &[")
    for b in blocks:
        w("    RegBlock {")
        w(f"        name: {rust_str(b['name'])},")
        w(f"        legacy_id: {b['legacy_id']},")
        w(f"        legacy_name: {rust_str(b['legacy_name'])},")
        w(f"        category: Category::{b['category'].capitalize()},")
        w(f"        shape: Shape::{''.join(p.capitalize() for p in b['shape'].split('_'))},")
        tags = " | ".join(f"TAG_{t.upper()}" for t in b["tags"]) or "0"
        w(f"        tags: {tags},")
        if b["props"]:
            ps = ", ".join(
                f"({rust_str(k)}, &[{', '.join(rust_str(v) for v in vs)}])"
                for k, vs in b["props"].items())
            w(f"        properties: &[{ps}],")
        else:
            w("        properties: &[],")
        w(f"        ignored: &[{', '.join(rust_str(k) for k in b['ignored'])}],")
        w("        states: &[")
        for st, keys in b["states"]:
            ps = ", ".join(f"({rust_str(k)}, {rust_str(v)})" for k, v in st)
            ls = ", ".join(f"({i}, {m})" for i, m in keys)
            w(f"            RegState {{ props: &[{ps}], legacy: &[{ls}] }},")
        w("        ],")
        w("    },")
    w("];")
    w("")
    w("/// 1.13 names accepted in v3 files: `(old, current, version that renamed it)`.")
    w("pub(crate) static ALIASES: &[(&str, &str, &str)] = &[")
    for old, new, ver in aliases:
        w(f"    ({rust_str(old)}, {rust_str(new)}, {rust_str(ver)}),")
    w("];")
    w("")
    w("/// \"Did you mean\" for names that are not 1.12 blocks but have an obvious stand-in.")
    w("pub(crate) static HINTS: &[(&str, &str)] = &[")
    for n, h in sorted(HINTS.items()):
        w(f"    ({rust_str(n)}, {rust_str(h)}),")
    w("];")
    w("")
    w("/// 1.21.11 block names with no 1.12 equivalent, sorted (`not_in_1_12`, plan §8).")
    w("pub(crate) static MODERN_ONLY: &[&str] = &[")
    line = "   "
    for n in modern_only:
        piece = f" {rust_str(n)},"
        if len(line) + len(piece) > 96:
            w(line)
            line = "   "
        line += piece
    w(line)
    w("];")
    w("")
    w("/// 1.12 registry names that also exist as a flattened name meaning another block")
    w("/// (plan §4.2): `(1.12 name, 1.12 id, what the flattened name means)`. Why v1/v2 and v3")
    w("/// files are each read in exactly one namespace.")
    w("pub static NAME_COLLISIONS: &[(&str, u8, &str)] = &[")
    for n, bid, meaning in collisions:
        w(f"    ({rust_str(n)}, {bid}, {rust_str(meaning)}),")
    w("];")
    return "\n".join(o) + "\n"


def main():
    text = render(*build())
    if "--check" in sys.argv[1:]:
        try:
            with open(OUT, encoding="utf-8") as f:
                current = f.read()
        except FileNotFoundError:
            current = None
        if current != text:
            print("src/mc112_registry.rs is out of date: run python3 tools/gen_registry.py",
                  file=sys.stderr)
            sys.exit(1)
        return
    with open(OUT, "w", encoding="utf-8") as f:
        f.write(text)
    print(f"wrote {os.path.relpath(OUT)}")


if __name__ == "__main__":
    main()
