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

export interface BlockMapping {
  /** Mapping schema version. 2 since the block names replaced numeric (id, meta) pairs. */
  version?: number;
  blocks: Record<string, BlockEntry>;
}

/**
 * Eden paint palette: 54 colors, index 0 = paint byte 1.
 * Organized as 6 brightness rows × 9 hue columns.
 * RGB values sourced from PAINT_RGB in eden-world-editor/src-tauri/src/lib.rs.
 */
export const EDEN_PAINT_COLORS: { label: string; rgb: [number, number, number] }[] = [
  // Row 0: pastel (paint bytes 1–9)
  { label: "Light Red",        rgb: [255, 170, 170] },
  { label: "Light Orange",     rgb: [255, 233, 170] },
  { label: "Light Yellow",     rgb: [250, 255, 170] },
  { label: "Light Cyan-Green", rgb: [170, 255, 191] },
  { label: "Light Cyan",       rgb: [170, 255, 255] },
  { label: "Light Blue",       rgb: [170, 191, 255] },
  { label: "Light Magenta",    rgb: [212, 170, 255] },
  { label: "Light Pink",       rgb: [255, 170, 233] },
  { label: "White",            rgb: [255, 255, 255] },
  // Row 1: medium (paint bytes 10–18)
  { label: "Medium Red",        rgb: [255,  85,  85] },
  { label: "Medium Orange",     rgb: [255, 212,  85] },
  { label: "Medium Yellow",     rgb: [246, 255,  85] },
  { label: "Medium Cyan-Green", rgb: [ 85, 255, 127] },
  { label: "Medium Cyan",       rgb: [ 85, 255, 255] },
  { label: "Medium Blue",       rgb: [ 85, 127, 255] },
  { label: "Medium Magenta",    rgb: [170,  85, 255] },
  { label: "Medium Pink",       rgb: [255,  85, 212] },
  { label: "Light Gray",        rgb: [204, 204, 204] },
  // Row 2: pure (paint bytes 19–27)
  { label: "Red",        rgb: [255,   0,   0] },
  { label: "Orange",     rgb: [255, 191,   0] },
  { label: "Yellow",     rgb: [242, 255,   0] },
  { label: "Cyan-Green", rgb: [  0, 255,  63] },
  { label: "Cyan",       rgb: [  0, 255, 255] },
  { label: "Blue",       rgb: [  0,  63, 255] },
  { label: "Magenta",    rgb: [127,   0, 255] },
  { label: "Pink",       rgb: [255,   0, 191] },
  { label: "Gray",       rgb: [153, 153, 153] },
  // Row 3: dark (paint bytes 28–36)
  { label: "Dark Red",        rgb: [191,   0,   0] },
  { label: "Dark Orange",     rgb: [191, 143,   0] },
  { label: "Dark Yellow",     rgb: [181, 191,   0] },
  { label: "Dark Cyan-Green", rgb: [  0, 191,  47] },
  { label: "Dark Cyan",       rgb: [  0, 191, 191] },
  { label: "Dark Blue",       rgb: [  0,  47, 191] },
  { label: "Dark Magenta",    rgb: [ 95,   0, 191] },
  { label: "Dark Pink",       rgb: [191,   0, 143] },
  { label: "Dark Gray",       rgb: [102, 102, 102] },
  // Row 4: darker (paint bytes 37–45)
  { label: "Darker Red",        rgb: [127,   0,   0] },
  { label: "Darker Orange",     rgb: [127,  95,   0] },
  { label: "Darker Yellow",     rgb: [121, 127,   0] },
  { label: "Darker Cyan-Green", rgb: [  0, 127,  31] },
  { label: "Darker Cyan",       rgb: [  0, 127, 127] },
  { label: "Darker Blue",       rgb: [  0,  31, 127] },
  { label: "Darker Magenta",    rgb: [ 63,   0, 127] },
  { label: "Darker Pink",       rgb: [127,   0,  95] },
  { label: "Charcoal",          rgb: [ 50,  50,  50] },
  // Row 5: darkest (paint bytes 46–54)
  { label: "Darkest Red",        rgb: [ 63,   0,   0] },
  { label: "Darkest Orange",     rgb: [ 63,  47,   0] },
  { label: "Darkest Yellow",     rgb: [ 60,  63,   0] },
  { label: "Darkest Cyan-Green", rgb: [  0,  63,  15] },
  { label: "Darkest Cyan",       rgb: [  0,  63,  63] },
  { label: "Darkest Blue",       rgb: [  0,  15,  63] },
  { label: "Darkest Magenta",    rgb: [ 31,   0,  63] },
  { label: "Darkest Pink",       rgb: [ 63,   0,  47] },
  { label: "Black",              rgb: [  2,   2,   2] },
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
  40: "Stone Side S", 41: "Stone Side W", 42: "Stone Side N", 43: "Stone Side E",
  44: "Wood Side S", 45: "Wood Side W", 46: "Wood Side N", 47: "Wood Side E",
  48: "Shingle Side S", 49: "Shingle Side W", 50: "Shingle Side N", 51: "Shingle Side E",
  52: "Ice Side S", 53: "Ice Side W", 54: "Ice Side N", 55: "Ice Side E",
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
  112: "New Block 112 (Stone)", 113: "New Block 113 (Dirt)",
  114: "New Block 114 (Sand)", 115: "New Block 115 (Leaves)",
  116: "New Block 116 (Trunk)", 117: "New Block 117 (Wood)",
  118: "New Block 118 (Brick)", 119: "New Block 119 (Slate)",
  120: "New Block 120 (Ice)", 121: "New Block 121 (Cloud)",
  122: "New Block 122 (Water)", 123: "New Block 123 (Fence)",
  124: "New Block 124 (Lava)", 125: "New Block 125 (Steel)",
  126: "New Block 126 (Golden Cube)", 127: "New Block 127 (Lightbox)",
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
  { label: "Oak Door", block: { name: "minecraft:wooden_door" } },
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
  ...STAIR_OPTIONS,
];

export const PAINTED_FAMILIES: { value: PaintedFamily; label: string }[] = [
  { value: "none",          label: "None (ignore paint)" },
  { value: "concrete",      label: "Concrete (16 MC colors)" },
  { value: "wool",          label: "Wool (16 MC colors)" },
  { value: "stained_glass", label: "Stained Glass (16 MC colors)" },
  { value: "terracotta",    label: "Terracotta (16 MC colors)" },
];
