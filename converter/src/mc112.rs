//! The numeric side of the Minecraft 1.12 writer: `minecraft:*` block name + properties
//! ↔ `(id, meta)`.
//!
//! Added in Phase 6. The mapping JSON users export is written in terms of names and
//! properties (`minecraft:stone_stairs` + `{"facing": "south"}`); the region encoder still
//! wants a `u8` id and a `u8` metadata nibble. This module is the only place the two meet
//! (`AUDIT-2026-08-22.md` §4: "this is where the real portability lives — not in the
//! region encoder"), and it is also what migrates legacy numeric mapping files, by running
//! the same table backwards.
//!
//! The table covers every block the default mapping and the web UI's picker can emit —
//! deliberately not all 1.12 blocks. An unknown name is an error at mapping-parse time,
//! which is where a typo should surface; it is never a silent stone fallback.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A Minecraft 1.12 block: numeric ID + metadata nibble. What the Anvil encoder writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct McBlock {
    pub id: u8,
    pub meta: u8,
}

impl McBlock {
    pub const fn new(id: u8, meta: u8) -> Self {
        Self { id, meta }
    }
    pub const AIR: Self = Self::new(0, 0);
}

/// One block property and the metadata bits each of its values contributes. The first
/// value is the default — the one assumed when the property is absent, and the one
/// omitted again when going back the other way.
struct PropSpec {
    key: &'static str,
    values: &'static [(&'static str, u8)],
}

/// A 1.12 block: registry name, numeric id, and the properties that make up its metadata.
/// Metadata is the **sum** of the contributions of each property's chosen value, which is
/// how 1.12 packs every family listed here.
struct BlockDef {
    name: &'static str,
    id: u8,
    props: &'static [PropSpec],
}

// ── shared property specs ───────────────────────────────────────────────────

/// Stair facing. In 1.12 the facing is the direction the stair *ascends toward*, which is
/// exactly Eden's ramp convention (the direction of the high edge) — see the ramp block of
/// `block_map::default_mapping`.
const STAIR_FACING: &[(&str, u8)] = &[("east", 0), ("west", 1), ("south", 2), ("north", 3)];
const STAIR_HALF: &[(&str, u8)] = &[("bottom", 0), ("top", 4)];
const STAIRS: &[PropSpec] = &[
    PropSpec { key: "facing", values: STAIR_FACING },
    PropSpec { key: "half", values: STAIR_HALF },
];

/// The 16 dye colours, in metadata order. `silver` is 1.12's name for light gray.
const DYE_COLORS: &[(&str, u8)] = &[
    ("white", 0), ("orange", 1), ("magenta", 2), ("light_blue", 3),
    ("yellow", 4), ("lime", 5), ("pink", 6), ("gray", 7),
    ("silver", 8), ("cyan", 9), ("purple", 10), ("blue", 11),
    ("brown", 12), ("green", 13), ("red", 14), ("black", 15),
];
const COLORED: &[PropSpec] = &[PropSpec { key: "color", values: DYE_COLORS }];

/// Fluid level. 0 is a full source block; 1–7 are progressively shallower flowing levels
/// (rendered height ≈ `(8 - level)/8`), which is what Eden's ¾/½/¼ fluids map onto.
const FLUID_LEVEL: &[(&str, u8)] = &[
    ("0", 0), ("1", 1), ("2", 2), ("3", 3), ("4", 4), ("5", 5), ("6", 6), ("7", 7),
    ("8", 8), ("9", 9), ("10", 10), ("11", 11), ("12", 12), ("13", 13), ("14", 14), ("15", 15),
];
const FLUID: &[PropSpec] = &[PropSpec { key: "level", values: FLUID_LEVEL }];

const NO_PROPS: &[PropSpec] = &[];

/// 1.12 door metadata is half-dependent (the lower half packs facing and open, the upper
/// half packs hinge and powered), so only `half` is modelled here — enough to place a
/// plain door, not enough to misrepresent the rest. Doors are otherwise untouched in
/// Phase 6; see the plan's Phase 6 notes.
const DOOR: &[PropSpec] = &[PropSpec {
    key: "half",
    values: &[("lower", 0), ("upper", 8)],
}];

macro_rules! variant {
    ($key:literal, $($name:literal => $meta:literal),+ $(,)?) => {
        &[PropSpec { key: $key, values: &[$(($name, $meta)),+] }]
    };
}

/// Every block the converter can emit. Ids are 1.12 numeric ids.
static BLOCKS: &[BlockDef] = &[
    BlockDef { name: "minecraft:air", id: 0, props: NO_PROPS },
    BlockDef {
        name: "minecraft:stone",
        id: 1,
        props: variant!("variant",
            "stone" => 0, "granite" => 1, "smooth_granite" => 2, "diorite" => 3,
            "smooth_diorite" => 4, "andesite" => 5, "smooth_andesite" => 6),
    },
    BlockDef { name: "minecraft:grass", id: 2, props: NO_PROPS },
    BlockDef {
        name: "minecraft:dirt",
        id: 3,
        props: variant!("variant", "dirt" => 0, "coarse_dirt" => 1, "podzol" => 2),
    },
    BlockDef { name: "minecraft:cobblestone", id: 4, props: NO_PROPS },
    BlockDef {
        name: "minecraft:planks",
        id: 5,
        props: variant!("variant",
            "oak" => 0, "spruce" => 1, "birch" => 2, "jungle" => 3,
            "acacia" => 4, "dark_oak" => 5),
    },
    BlockDef { name: "minecraft:bedrock", id: 7, props: NO_PROPS },
    BlockDef { name: "minecraft:water", id: 9, props: FLUID },
    BlockDef { name: "minecraft:lava", id: 11, props: FLUID },
    BlockDef {
        name: "minecraft:sand",
        id: 12,
        props: variant!("variant", "sand" => 0, "red_sand" => 1),
    },
    BlockDef { name: "minecraft:gravel", id: 13, props: NO_PROPS },
    BlockDef {
        name: "minecraft:log",
        id: 17,
        props: &[
            PropSpec {
                key: "variant",
                values: &[("oak", 0), ("spruce", 1), ("birch", 2), ("jungle", 3)],
            },
            PropSpec {
                key: "axis",
                values: &[("y", 0), ("x", 4), ("z", 8), ("none", 12)],
            },
        ],
    },
    BlockDef {
        name: "minecraft:leaves",
        id: 18,
        props: variant!("variant", "oak" => 0, "spruce" => 1, "birch" => 2, "jungle" => 3),
    },
    BlockDef { name: "minecraft:glass", id: 20, props: NO_PROPS },
    BlockDef {
        name: "minecraft:sandstone",
        id: 24,
        props: variant!("type",
            "sandstone" => 0, "chiseled_sandstone" => 1, "smooth_sandstone" => 2),
    },
    BlockDef { name: "minecraft:wool", id: 35, props: COLORED },
    BlockDef {
        name: "minecraft:red_flower",
        id: 38,
        props: variant!("type",
            "poppy" => 0, "blue_orchid" => 1, "allium" => 2, "houstonia" => 3,
            "red_tulip" => 4, "orange_tulip" => 5, "white_tulip" => 6,
            "pink_tulip" => 7, "oxeye_daisy" => 8),
    },
    BlockDef { name: "minecraft:gold_block", id: 41, props: NO_PROPS },
    BlockDef { name: "minecraft:iron_block", id: 42, props: NO_PROPS },
    BlockDef { name: "minecraft:brick_block", id: 45, props: NO_PROPS },
    BlockDef { name: "minecraft:tnt", id: 46, props: NO_PROPS },
    BlockDef { name: "minecraft:bookshelf", id: 47, props: NO_PROPS },
    BlockDef { name: "minecraft:mossy_cobblestone", id: 48, props: NO_PROPS },
    BlockDef { name: "minecraft:obsidian", id: 49, props: NO_PROPS },
    BlockDef { name: "minecraft:oak_stairs", id: 53, props: STAIRS },
    BlockDef { name: "minecraft:diamond_block", id: 57, props: NO_PROPS },
    BlockDef { name: "minecraft:wooden_door", id: 64, props: DOOR },
    BlockDef { name: "minecraft:ladder", id: 65, props: NO_PROPS },
    BlockDef { name: "minecraft:stone_stairs", id: 67, props: STAIRS },
    BlockDef { name: "minecraft:ice", id: 79, props: NO_PROPS },
    BlockDef { name: "minecraft:fence", id: 85, props: NO_PROPS },
    BlockDef { name: "minecraft:glowstone", id: 89, props: NO_PROPS },
    BlockDef { name: "minecraft:stained_glass", id: 95, props: COLORED },
    BlockDef {
        name: "minecraft:stonebrick",
        id: 98,
        props: variant!("variant",
            "stonebrick" => 0, "mossy_stonebrick" => 1,
            "cracked_stonebrick" => 2, "chiseled_stonebrick" => 3),
    },
    BlockDef { name: "minecraft:vine", id: 106, props: NO_PROPS },
    BlockDef { name: "minecraft:nether_brick", id: 112, props: NO_PROPS },
    BlockDef { name: "minecraft:nether_brick_stairs", id: 114, props: STAIRS },
    BlockDef { name: "minecraft:end_portal_frame", id: 120, props: NO_PROPS },
    BlockDef {
        name: "minecraft:cobblestone_wall",
        id: 139,
        props: variant!("variant", "cobblestone" => 0, "mossy_cobblestone" => 1),
    },
    BlockDef {
        name: "minecraft:quartz_block",
        id: 155,
        props: variant!("variant",
            "default" => 0, "chiseled" => 1, "lines_y" => 2, "lines_x" => 3, "lines_z" => 4),
    },
    BlockDef { name: "minecraft:quartz_stairs", id: 156, props: STAIRS },
    BlockDef { name: "minecraft:stained_hardened_clay", id: 159, props: COLORED },
    BlockDef { name: "minecraft:sea_lantern", id: 169, props: NO_PROPS },
    BlockDef { name: "minecraft:carpet", id: 171, props: COLORED },
    BlockDef { name: "minecraft:concrete", id: 251, props: COLORED },
];

fn find_by_name(name: &str) -> Option<&'static BlockDef> {
    BLOCKS.iter().find(|d| d.name == name)
}

fn find_by_id(id: u8) -> Option<&'static BlockDef> {
    BLOCKS.iter().find(|d| d.id == id)
}

/// `minecraft:foo` + properties → `(id, meta)`.
///
/// An unknown *name* is an error: it is a typo in a mapping file and should be reported,
/// not silently converted to stone. An unknown property *key* is ignored (1.12 blocks
/// carry render-only properties this table has no reason to model); an unknown property
/// *value* is an error for the same reason a bad name is.
pub fn to_numeric(name: &str, properties: &BTreeMap<String, String>) -> Result<McBlock, String> {
    let def = find_by_name(name).ok_or_else(|| format!("unknown Minecraft 1.12 block `{name}`"))?;
    let mut meta = 0u8;
    for spec in def.props {
        let Some(chosen) = properties.get(spec.key) else {
            meta += spec.values[0].1;
            continue;
        };
        let (_, bits) = spec
            .values
            .iter()
            .find(|(v, _)| v == chosen)
            .ok_or_else(|| format!("`{name}` has no {}={chosen}", spec.key))?;
        meta += bits;
    }
    Ok(McBlock::new(def.id, meta))
}

/// `(id, meta)` → `minecraft:foo` + properties, for migrating legacy numeric mapping
/// files. Returns `None` when no modelled block produces that exact metadata — the caller
/// keeps the numeric pair rather than failing, so a hand-edited legacy mapping still
/// converts.
pub fn from_numeric(block: McBlock) -> Option<(String, BTreeMap<String, String>)> {
    let def = find_by_id(block.id)?;
    // Metadata is a sum, and a greedy per-property match gets it wrong (a stair's
    // `facing=north` (3) and `half=top` (4) both fit under meta 6, but only
    // `facing=south` + `half=top` sums to it). The combination space is at most a few
    // dozen per block, so enumerate it and take the first exact hit.
    let mut cursor = vec![0usize; def.props.len()];
    loop {
        let total: u8 = def
            .props
            .iter()
            .zip(&cursor)
            .map(|(spec, &i)| spec.values[i].1)
            .sum();
        if total == block.meta {
            let mut props = BTreeMap::new();
            for (spec, &i) in def.props.iter().zip(&cursor) {
                if i != 0 {
                    props.insert(spec.key.to_string(), spec.values[i].0.to_string());
                }
            }
            return Some((def.name.to_string(), props));
        }
        // Odometer step over the property values; done once it wraps past the last.
        let mut place = 0usize;
        loop {
            if place == cursor.len() {
                // No combination produces this metadata — keep the numeric form.
                return None;
            }
            cursor[place] += 1;
            if cursor[place] < def.props[place].values.len() {
                break;
            }
            cursor[place] = 0;
            place += 1;
        }
    }
}

/// The dye-colour name for a metadata value 0–15, for building coloured block states.
pub fn dye_color_name(meta: u8) -> &'static str {
    DYE_COLORS[(meta & 0x0F) as usize].0
}

/// Every block this converter can emit, as `(name, id)` — the source of truth for the web
/// UI's block picker. Exposed so the picker cannot drift from what the writer accepts.
pub fn known_block_names() -> impl Iterator<Item = (&'static str, u8)> {
    BLOCKS.iter().map(|d| (d.name, d.id))
}
