/**
 * A Minecraft block as written in a mapping file: a registry name plus properties.
 * Mirrors `block_map::BlockRef` in the converter — see `converter/src/mc112.rs` for the
 * name+properties → (id, meta) table the 1.12 writer resolves these through.
 */
export interface McBlockState {
  name: string;
  properties?: Record<string, string>;
}

/** The pre-Phase-6 numeric form. Only ever seen on import; the Rust side migrates it. */
export interface McBlockNumeric { id: number; meta: number; }

export type BlockRef = McBlockState | McBlockNumeric;

export function isNamed(b: BlockRef): b is McBlockState {
  return (b as McBlockState).name !== undefined;
}

/**
 * Stable key for a block state, used as the `<option>` value: `name` plus its properties
 * in sorted order, e.g. `minecraft:stone_stairs|facing=south`. Numeric leftovers (a
 * hand-edited mapping naming an (id, meta) the converter does not model) key as `#id:meta`.
 */
export function blockKey(b: BlockRef): string {
  if (!isNamed(b)) return `#${b.id}:${b.meta}`;
  const props = Object.entries(b.properties ?? {})
    .sort(([a], [c]) => a.localeCompare(c))
    .map(([k, v]) => `${k}=${v}`);
  return props.length ? `${b.name}|${props.join(",")}` : b.name;
}

/** Human-readable one-liner for a block state, for options the picker does not list. */
export function blockLabel(b: BlockRef): string {
  if (!isNamed(b)) return `Custom (id ${b.id}, meta ${b.meta})`;
  const props = Object.entries(b.properties ?? {}).map(([k, v]) => `${k}=${v}`);
  const short = b.name.replace(/^minecraft:/, "");
  return props.length ? `${short} [${props.join(", ")}]` : short;
}

export type PaintedFamily = "none" | "concrete" | "wool" | "stained_glass" | "terracotta";

export interface BlockEntry {
  unpainted: BlockRef;
  painted_family: PaintedFamily;
  /** Per-paint-byte overrides: key = Eden paint byte as string "1"–"54". Takes priority over painted_family. */
  paint_colors?: Record<string, BlockRef>;
}

/**
 * One problem with a mapping file, from the converter's `check_mapping_json()` (Stage R.2,
 * `working/rules-engine-plan-2026-10-30.md` §8). Key UI on `code` and `path`.
 */
export interface MappingDiagnostic {
  severity: "fatal" | "error" | "warning" | "info";
  code: string;
  rule_id: string | null;
  rule_index: number | null;
  path: string;
  message: string;
  hint: string | null;
}

/**
 * `check_mapping_json()`'s result: the file as a schema-3 rules mapping (user layer only;
 * `null` if it couldn't be read at all), and what's wrong with it. Rules with an error are
 * skipped when converting — the block keeps its default — rather than failing the conversion.
 */
export interface MappingCheck {
  mapping: unknown | null;
  diagnostics: MappingDiagnostic[];
  migrated_from: number | null;
}

/** A converted block as the converter reports it (`resolve_combos_json` / `explain_json`). */
export interface MappingResult {
  /** Flattened name, e.g. `minecraft:spruce_stairs`; `null` if 1.12 state has no registry entry. */
  block: string | null;
  properties: Record<string, string> | null;
  legacy: { id: number; meta: number };
  rgb: [number, number, number] | null;
}

/** Which layer produced a combo. `rule_index` indexes the file's `rules`. */
export interface MappingSource {
  layer: "user" | "default" | "fallback";
  rule_index: number | null;
  rule_id: string | null;
  label: string | null;
}

/** A shape a material had no slot for, and what it used instead. */
export interface ShapeFallbackInfo {
  material: string;
  wanted: string;
  used: string;
  message: string;
}

/** One entry of `resolve_combos_json()`'s array. */
export interface ResolvedCombo {
  type: number;
  paint: number;
  result: MappingResult;
  source: MappingSource;
  fallbacks: ShapeFallbackInfo[];
}

/** Returned instead of the normal payload when the mapping (or combo list) can't be read. */
export interface BoundaryError {
  error: MappingDiagnostic;
}

/** `explain_json()`'s result (rules-engine plan §9.1). */
export interface MappingExplanation {
  type: number;
  paint: number;
  eden: { name: string | null; shape: string; direction: string | null };
  result: MappingResult;
  source: MappingSource;
  trace: { rule_id: string | null; rule_index: number; outcome: "won" | "falls_through" | "shadowed" | "skipped_error" }[];
  fallbacks: ShapeFallbackInfo[];
}

/** One built-in material from `materials_json()`. Slots are flattened names (suffixes for dyed materials). */
export interface MaterialInfo {
  id: string;
  label: string;
  cube: string;
  stairs: string | null;
  slab: string | null;
  fence: string | null;
  wall: string | null;
  door: string | null;
  trapdoor: string | null;
  pane: string | null;
  stairs_fallback: string | null;
}

/** One built-in preset from `presets_json()`. */
export interface PresetInfo {
  id: string;
  label: string;
  rules: unknown[];
}

export interface BlockMapping {
  /** Mapping schema version. 2 since the block names replaced numeric (id, meta) pairs. */
  version?: number;
  blocks: Record<string, BlockEntry>;
}

/**
 * Eden paint palette labels: 54 colors, index 0 = paint byte 1. Organized as 6 brightness
 * rows × 9 hue columns.
 *
 * ⚠️ RGB values do NOT live here any more (Phase 9) — they used to be hand-copied from
 * VuencEdit's `PAINT_RGB` and could silently drift from it. The converter now ships
 * `colors::PAINT_RGB` to the web app at startup via the `paint_colors_json()` WASM export
 * (see `useWorldScan.ts`/`App.tsx`), so RGB has exactly one home. This array keeps only the
 * human-readable names, which aren't part of the file format and can't drift from anything —
 * pair `PAINT_LABELS[paintByte - 1]` with `paintRgb[paintByte]` (index 0 of `paintRgb` is the
 * no-paint sentinel, matching `PAINT_RGB`'s own indexing).
 */
export const PAINT_LABELS: string[] = [
  // Row 0: pastel (paint bytes 1–9)
  "Light Red", "Light Orange", "Light Yellow", "Light Cyan-Green", "Light Cyan",
  "Light Blue", "Light Magenta", "Light Pink", "White",
  // Row 1: medium (paint bytes 10–18)
  "Medium Red", "Medium Orange", "Medium Yellow", "Medium Cyan-Green", "Medium Cyan",
  "Medium Blue", "Medium Magenta", "Medium Pink", "Light Gray",
  // Row 2: pure (paint bytes 19–27)
  "Red", "Orange", "Yellow", "Cyan-Green", "Cyan", "Blue", "Magenta", "Pink", "Gray",
  // Row 3: dark (paint bytes 28–36)
  "Dark Red", "Dark Orange", "Dark Yellow", "Dark Cyan-Green", "Dark Cyan",
  "Dark Blue", "Dark Magenta", "Dark Pink", "Dark Gray",
  // Row 4: darker (paint bytes 37–45)
  "Darker Red", "Darker Orange", "Darker Yellow", "Darker Cyan-Green", "Darker Cyan",
  "Darker Blue", "Darker Magenta", "Darker Pink", "Charcoal",
  // Row 5: darkest (paint bytes 46–54)
  "Darkest Red", "Darkest Orange", "Darkest Yellow", "Darkest Cyan-Green", "Darkest Cyan",
  "Darkest Blue", "Darkest Magenta", "Darkest Pink", "Black",
];

export const EDEN_BLOCK_NAMES: Record<number, string> = {
  0: "Air", 1: "Bedrock", 2: "Stone", 3: "Dirt", 4: "Sand",
  5: "Leaves", 6: "Tree Trunk", 7: "Wood Planks", 8: "Grass",
  9: "TNT", 10: "Dark Stone", 11: "Grass 2", 12: "Grass 3",
  13: "Brick", 14: "Cobblestone", 15: "Ice", 16: "Crystal",
  17: "Trampoline", 18: "Ladder", 19: "Cloud", 20: "Water",
  21: "Weave", 22: "Vine", 23: "Lava",
  24: "Stone Ramp S", 25: "Stone Ramp W", 26: "Stone Ramp N", 27: "Stone Ramp E",
  28: "Wood Ramp S", 29: "Wood Ramp W", 30: "Wood Ramp N", 31: "Wood Ramp E",
  32: "Shingle Ramp S", 33: "Shingle Ramp W", 34: "Shingle Ramp N", 35: "Shingle Ramp E",
  36: "Ice Ramp S", 37: "Ice Ramp W", 38: "Ice Ramp N", 39: "Ice Ramp E",
  40: "Stone Corner SE", 41: "Stone Corner SW", 42: "Stone Corner NW", 43: "Stone Corner NE",
  44: "Wood Corner SE", 45: "Wood Corner SW", 46: "Wood Corner NW", 47: "Wood Corner NE",
  48: "Shingle Corner SE", 49: "Shingle Corner SW", 50: "Shingle Corner NW", 51: "Shingle Corner NE",
  52: "Ice Corner SE", 53: "Ice Corner SW", 54: "Ice Corner NW", 55: "Ice Corner NE",
  56: "Shingle", 57: "Gradient / Neon", 58: "Glass",
  59: "Water (3/4)", 60: "Water (1/2)", 61: "Water (1/4)",
  62: "Lava (3/4)", 63: "Lava (1/2)", 64: "Lava (1/4)",
  65: "Firework", 66: "Door S", 67: "Door W", 68: "Door N", 69: "Door E",
  70: "Door Top", 71: "Golden Cube", 72: "Lightbox", 73: "Flower",
  74: "Steel", 75: "Portal S", 76: "Portal W", 77: "Portal N", 78: "Portal E",
  79: "Portal Top", 80: "Custom", 81: "Block TNT",
  82: "BT Grass", 83: "BT Dark Stone", 84: "BT Stone", 85: "BT Dirt",
  86: "BT Sand", 87: "BT TNT", 88: "BT Wood", 89: "BT Shingle",
  90: "BT Glass", 91: "BT Gradient", 92: "BT Tree", 93: "BT Leaves",
  94: "BT Brick", 95: "BT Cobblestone", 96: "BT Vines", 97: "BT Ladder",
  98: "BT Ice", 99: "BT Crystal", 100: "BT Trampoline", 101: "BT Cloud",
  102: "BT Stone Side", 103: "BT Wood Side", 104: "BT Ice Side",
  105: "BT Shingle Side", 106: "BT Fence", 107: "BT Water",
  108: "BT Lava", 109: "BT Firework", 110: "BT Lightbox", 111: "BT Steel",
  // 112–127 arrived with the 2026-08 game update. Their real names are unknown — the
  // reference game source stops at 111 — so they are listed by the block each one reuses
  // the appearance of (VuencEdit's donor table).
  112: "Ore Sand", 113: "Space Stone", 114: "Carpet", 115: "Snakeskin",
  116: "Obsidian", 117: "Cheese", 118: "Space Dirt", 119: "Space Grass",
  120: "Moss", 121: "Dark Matter", 122: "Space Sand", 123: "Snow",
  124: "Moonrock", 125: "Basalt", 126: "Dark Tile", 127: "Algae",
};

/**
 * Stairs, one option per facing. Eden's ramp direction is the high-edge direction, and
 * 1.12's `facing` is the direction the stair ascends toward — the same thing.
 */
const STAIR_FACINGS: [string, string][] = [
  ["south", "S"], ["west", "W"], ["north", "N"], ["east", "E"],
];

const STAIR_OPTIONS: { label: string; block: McBlockState }[] =
  ([
    ["minecraft:stone_stairs", "Cobblestone Stairs"],
    ["minecraft:oak_stairs", "Oak Stairs"],
    ["minecraft:nether_brick_stairs", "Nether Brick Stairs"],
    ["minecraft:quartz_stairs", "Quartz Stairs"],
  ] as [string, string][]).flatMap(([name, label]) =>
    STAIR_FACINGS.map(([facing, short]) => ({
      label: `${label} (${short})`,
      block: { name, properties: { facing } },
    })),
  );

/**
 * Oak door halves. 1.12 needs a lower half with an upper half directly above it; a lone
 * half converts to air (and is counted in the report). Lower halves carry the facing, the
 * upper half the hinge — Eden's doors 66–69 face S/W/N/E like ramps, 70 is the top.
 */
const DOOR_OPTIONS: { label: string; block: McBlockState }[] = [
  ...STAIR_FACINGS.map(([facing, short]) => ({
    label: `Oak Door, bottom (${short})`,
    block: { name: "minecraft:wooden_door", properties: { half: "lower", facing } },
  })),
  {
    label: "Oak Door, top",
    block: { name: "minecraft:wooden_door", properties: { half: "upper", hinge: "left" } },
  },
];

/**
 * The blocks the picker offers. Every entry must be a state `converter/src/mc112.rs`
 * models — the converter rejects an unknown name rather than silently writing stone, so a
 * typo here surfaces as a failed conversion.
 */
export const MC_BLOCK_OPTIONS: { label: string; block: McBlockState }[] = [
  { label: "Air", block: { name: "minecraft:air" } },
  { label: "Stone", block: { name: "minecraft:stone" } },
  { label: "Grass Block", block: { name: "minecraft:grass" } },
  { label: "Dirt", block: { name: "minecraft:dirt" } },
  { label: "Cobblestone", block: { name: "minecraft:cobblestone" } },
  { label: "Oak Planks", block: { name: "minecraft:planks" } },
  { label: "Jungle Planks", block: { name: "minecraft:planks", properties: { variant: "jungle" } } },
  { label: "Bedrock", block: { name: "minecraft:bedrock" } },
  { label: "Water (full)", block: { name: "minecraft:water" } },
  { label: "Water (¾)", block: { name: "minecraft:water", properties: { level: "2" } } },
  { label: "Water (½)", block: { name: "minecraft:water", properties: { level: "4" } } },
  { label: "Water (¼)", block: { name: "minecraft:water", properties: { level: "6" } } },
  { label: "Lava (full)", block: { name: "minecraft:lava" } },
  { label: "Lava (¾)", block: { name: "minecraft:lava", properties: { level: "2" } } },
  { label: "Lava (½)", block: { name: "minecraft:lava", properties: { level: "4" } } },
  { label: "Lava (¼)", block: { name: "minecraft:lava", properties: { level: "6" } } },
  { label: "Sand", block: { name: "minecraft:sand" } },
  { label: "Gravel", block: { name: "minecraft:gravel" } },
  { label: "Oak Log", block: { name: "minecraft:log" } },
  { label: "Oak Leaves", block: { name: "minecraft:leaves" } },
  { label: "Glass", block: { name: "minecraft:glass" } },
  { label: "Smooth Sandstone", block: { name: "minecraft:sandstone", properties: { type: "smooth_sandstone" } } },
  { label: "White Wool", block: { name: "minecraft:wool" } },
  { label: "Poppy", block: { name: "minecraft:red_flower" } },
  { label: "Gold Block", block: { name: "minecraft:gold_block" } },
  { label: "Iron Block", block: { name: "minecraft:iron_block" } },
  { label: "Bricks", block: { name: "minecraft:brick_block" } },
  { label: "TNT", block: { name: "minecraft:tnt" } },
  { label: "Bookshelf", block: { name: "minecraft:bookshelf" } },
  { label: "Mossy Cobblestone", block: { name: "minecraft:mossy_cobblestone" } },
  { label: "Obsidian", block: { name: "minecraft:obsidian" } },
  { label: "Diamond Block", block: { name: "minecraft:diamond_block" } },
  ...DOOR_OPTIONS,
  { label: "Ladder", block: { name: "minecraft:ladder" } },
  { label: "Ice", block: { name: "minecraft:ice" } },
  { label: "Oak Fence", block: { name: "minecraft:fence" } },
  { label: "Glowstone", block: { name: "minecraft:glowstone" } },
  { label: "Stone Bricks", block: { name: "minecraft:stonebrick" } },
  { label: "Vines", block: { name: "minecraft:vine" } },
  { label: "Nether Brick", block: { name: "minecraft:nether_brick" } },
  { label: "End Portal Frame", block: { name: "minecraft:end_portal_frame" } },
  { label: "Cobblestone Wall", block: { name: "minecraft:cobblestone_wall" } },
  { label: "Block of Quartz", block: { name: "minecraft:quartz_block" } },
  { label: "Chiseled Quartz", block: { name: "minecraft:quartz_block", properties: { variant: "chiseled" } } },
  { label: "Stained Clay (white)", block: { name: "minecraft:stained_hardened_clay" } },
  { label: "Sea Lantern", block: { name: "minecraft:sea_lantern" } },
  { label: "Carpet (white)", block: { name: "minecraft:carpet" } },
  { label: "White Concrete", block: { name: "minecraft:concrete" } },
  { label: "Sponge", block: { name: "minecraft:sponge" } },
  { label: "Snow Block", block: { name: "minecraft:snow" } },
  { label: "End Stone", block: { name: "minecraft:end_stone" } },
  { label: "Prismarine", block: { name: "minecraft:prismarine" } },
  { label: "Red Sandstone", block: { name: "minecraft:red_sandstone" } },
  { label: "Coarse Dirt", block: { name: "minecraft:dirt", properties: { variant: "coarse_dirt" } } },
  { label: "Andesite", block: { name: "minecraft:stone", properties: { variant: "andesite" } } },
  { label: "Gray Terracotta", block: { name: "minecraft:stained_hardened_clay", properties: { color: "gray" } } },
  { label: "Brown Terracotta", block: { name: "minecraft:stained_hardened_clay", properties: { color: "brown" } } },
  { label: "Orange Terracotta", block: { name: "minecraft:stained_hardened_clay", properties: { color: "orange" } } },
  { label: "Cyan Wool", block: { name: "minecraft:wool", properties: { color: "cyan" } } },
  { label: "Purple Concrete", block: { name: "minecraft:concrete", properties: { color: "purple" } } },
  ...STAIR_OPTIONS,
];

export const PAINTED_FAMILIES: { value: PaintedFamily; label: string }[] = [
  { value: "none",          label: "None (ignore paint)" },
  { value: "concrete",      label: "Concrete (16 MC colors)" },
  { value: "wool",          label: "Wool (16 MC colors)" },
  { value: "stained_glass", label: "Stained Glass (16 MC colors)" },
  { value: "terracotta",    label: "Terracotta (16 MC colors)" },
];
