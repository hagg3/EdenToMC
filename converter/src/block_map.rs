//! Eden block type + paint byte → a Minecraft block state.
//!
//! Three things live here (`working/rules-engine-plan-2026-10-30.md` §2, §6, §10):
//!
//! - **The Classic layer** — today's default mapping, one entry per Eden id 1–127, written in
//!   flattened (1.21) names ([`classic_entry`]). It is the bottom layer under every mapping
//!   file's rules, and what a conversion without a file uses.
//! - **[`CompiledMapping`]** — the whole mapping (user rules → preset → Classic → stone)
//!   flattened into a 256 × 256 table of `McBlock` once per conversion, so a voxel costs two
//!   array indexes. It also keeps which layer won each combo (`source`), for `explain` and
//!   the outcome report; [`CompiledMapping::lookup`] never reads it.
//! - **The v1/v2 per-id schema** ([`BlockMapping`]) and its migration to v3 rules
//!   ([`migrate_v2`]). v2 is still what the pre-Stage-U web editor edits, so the types, the
//!   1.12-name view of Classic ([`default_mapping`]) and the v2 → v2 import migration
//!   ([`legacy_mapping_from_json`]) stay until U replaces that editor.
//!
//! Rule parsing and diagnostics are [`crate::rules`].

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

use crate::eden_blocks::{self, EdenShape};
use crate::historical_defaults::HISTORICAL_DEFAULTS;
pub use crate::mc112::McBlock;
use crate::mc112::{self, from_numeric, from_numeric_explicit, registry_state, to_numeric};
pub use crate::rules::{mapping_from_json, Diagnostic, Mapping, Severity};
use crate::rules::{self, for_each_bit, has, BlockOut, Bits, ShapeFallback, ALL_BITS};

/// The `version` the v2 per-id schema writes. 1 (or absent) is the pre-Phase-6 numeric
/// schema. v3 files carry `"schema": 3` instead ([`rules::SCHEMA`]).
pub const V2_SCHEMA_VERSION: u32 = 2;

// ── The v1/v2 per-id schema ─────────────────────────────────────────────────

/// A block as written in a v1/v2 mapping file: a **1.12** registry name plus properties, or
/// a raw numeric pair (the pre-Phase-6 schema).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BlockRef {
    /// `{"name": "minecraft:stone_stairs", "properties": {"facing": "south"}}`
    State {
        name: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        properties: BTreeMap<String, String>,
    },
    /// `{"id": 67, "meta": 2}` — the pre-Phase-6 schema.
    Numeric(McBlock),
}

impl BlockRef {
    /// A named state with no properties.
    pub fn named(name: &str) -> Self {
        BlockRef::State { name: name.to_string(), properties: BTreeMap::new() }
    }

    /// A named state with properties, e.g. `BlockRef::with("minecraft:water", &[("level", "2")])`.
    pub fn with(name: &str, properties: &[(&str, &str)]) -> Self {
        BlockRef::State {
            name: name.to_string(),
            properties: properties.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }

    /// Resolve through the frozen 1.12-name table.
    pub fn to_numeric(&self) -> Result<McBlock, String> {
        match self {
            BlockRef::State { name, properties } => to_numeric(name, properties),
            BlockRef::Numeric(b) => Ok(*b),
        }
    }

    /// Migrate a legacy numeric pair to its named form. A pair no modelled block produces
    /// is left numeric.
    pub fn migrated(self) -> Self {
        match self {
            BlockRef::Numeric(b) => match from_numeric(b) {
                Some((name, properties)) => BlockRef::State { name, properties },
                None => BlockRef::Numeric(b),
            },
            state => state,
        }
    }
}

/// One Eden id in a v1/v2 file.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockEntry {
    pub unpainted: BlockRef,
    /// The dyed family painted voxels use: "concrete", "wool", "stained_glass",
    /// "terracotta", or "none" (= the unpainted block for every paint).
    #[serde(default = "default_painted_family")]
    pub painted_family: String,
    /// Per-paint-byte overrides; win over `painted_family`. Paint 0 never reads them.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub paint_colors: HashMap<u8, BlockRef>,
}

fn default_painted_family() -> String {
    "none".into()
}

/// A v1/v2 mapping file: one entry per Eden id.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockMapping {
    /// Absent or 1 in files exported before Phase 6.
    #[serde(default)]
    pub version: u32,
    pub blocks: HashMap<u8, BlockEntry>,
}

// ── Paint → dye colour ──────────────────────────────────────────────────────

/// Eden paint byte → Minecraft dye colour (0–15, 1.12 metadata order). Index 0 (unpainted)
/// is white; bytes past 54 never occur and are white too.
const MC_COLORS: [u8; 55] = [
    0,  // 0  Unpainted → white (unused; unpainted blocks go through `unpainted` field)
    14, // 1  Light Red → red
    1,  // 2  Light Orange → orange
    4,  // 3  Light Yellow → yellow
    5,  // 4  Light Cyan-Green → lime
    9,  // 5  Light Cyan → cyan
    3,  // 6  Light Blue → light_blue
    10, // 7  Light Magenta → purple
    6,  // 8  Light Pink → pink
    0,  // 9  White → white
    14, // 10 Medium Red → red
    1,  // 11 Medium Orange → orange
    4,  // 12 Medium Yellow → yellow
    13, // 13 Medium Cyan-Green → green
    9,  // 14 Medium Cyan → cyan
    11, // 15 Medium Blue → blue
    10, // 16 Medium Magenta → purple
    6,  // 17 Medium Pink → pink
    8,  // 18 Light Gray → light_gray
    14, // 19 Red → red
    1,  // 20 Orange → orange
    4,  // 21 Yellow → yellow
    13, // 22 Cyan-Green → green
    9,  // 23 Cyan → cyan
    11, // 24 Blue → blue
    10, // 25 Magenta → purple
    6,  // 26 Pink → pink
    7,  // 27 Gray → gray
    14, // 28 Dark Red → red
    1,  // 29 Dark Orange → orange
    4,  // 30 Dark Yellow → yellow
    13, // 31 Dark Cyan-Green → green
    9,  // 32 Dark Cyan → cyan
    11, // 33 Dark Blue → blue
    10, // 34 Dark Magenta → purple
    6,  // 35 Dark Pink → pink
    7,  // 36 Dark Gray → gray
    14, // 37 Darker Red → red
    12, // 38 Darker Orange → brown
    4,  // 39 Darker Yellow → yellow
    13, // 40 Darker Cyan-Green → green
    9,  // 41 Darker Cyan → cyan
    11, // 42 Darker Blue → blue
    10, // 43 Darker Magenta → purple
    6,  // 44 Darker Pink → pink
    7,  // 45 Charcoal → gray
    14, // 46 Darkest Red → red
    12, // 47 Darkest Orange → brown
    4,  // 48 Darkest Yellow → yellow
    13, // 49 Darkest Cyan-Green → green
    9,  // 50 Darkest Cyan → cyan
    11, // 51 Darkest Blue → blue
    10, // 52 Darkest Magenta → purple
    6,  // 53 Darkest Pink → pink
    15, // 54 Black → black
];

/// Paint byte (0 = unpainted, 1–54 = the game's paints) → dye colour 0–15.
pub fn paint_to_mc_color(paint_byte: u8) -> u8 {
    MC_COLORS.get(paint_byte as usize).copied().unwrap_or(0)
}

/// The 16 dye colours by 1.12 metadata, in flattened (1.21) names — `light_gray`, not 1.12's
/// `silver`. Also the values a v3 material's `color` accepts.
pub const FLAT_DYE_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray",
    "light_gray", "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// A dyed material: a block that comes in all 16 colours, chosen per voxel from its paint.
/// The v2 schema's `painted_family` (the first four only), and a v3 dyed material
/// ([`crate::materials`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dyed {
    Concrete,
    Wool,
    StainedGlass,
    Terracotta,
    /// R.3. Not a v2 `painted_family`.
    Carpet,
    /// R.3. Not a v2 `painted_family`.
    ConcretePowder,
}

impl Dyed {
    pub const ALL: [Dyed; 6] =
        [Dyed::Concrete, Dyed::Wool, Dyed::StainedGlass, Dyed::Terracotta, Dyed::Carpet, Dyed::ConcretePowder];
    /// The families a v1/v2 file's `painted_family` can name.
    pub const V2: [Dyed; 4] = [Dyed::Concrete, Dyed::Wool, Dyed::StainedGlass, Dyed::Terracotta];

    /// The material name (v3 `material`, v2 `painted_family`), which is also the block-name
    /// suffix: `red_` + name.
    pub fn name(self) -> &'static str {
        match self {
            Dyed::Concrete => "concrete",
            Dyed::Wool => "wool",
            Dyed::StainedGlass => "stained_glass",
            Dyed::Terracotta => "terracotta",
            Dyed::Carpet => "carpet",
            Dyed::ConcretePowder => "concrete_powder",
        }
    }

    /// A v1/v2 `painted_family`; anything else (including `carpet`) is "none", as v2 read it.
    pub fn from_v2_name(name: &str) -> Option<Dyed> {
        Dyed::V2.into_iter().find(|d| d.name() == name)
    }

    /// The `historical_defaults` family code (1–4; 0 is "none").
    fn code(self) -> u8 {
        self as u8 + 1
    }
}

/// The dyed block of `material` in dye colour `color` (0–15).
pub fn dyed_block(material: Dyed, color: u8) -> McBlock {
    static TABLE: OnceLock<[[McBlock; 16]; 6]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [[McBlock::AIR; 16]; 6];
        for d in Dyed::ALL {
            for (c, cname) in FLAT_DYE_COLORS.iter().enumerate() {
                t[d as usize][c] = mc112::flat_to_numeric(&format!("{cname}_{}", d.name()), &BTreeMap::new())
                    .expect("every dyed block is in the 1.12 registry");
            }
        }
        t
    })[material as usize][(color & 0x0F) as usize]
}

// ── Classic ─────────────────────────────────────────────────────────────────

type Props = &'static [(&'static str, &'static str)];

const NO: Props = &[];
const RAMP_FACING: [Props; 4] =
    [&[("facing", "south")], &[("facing", "west")], &[("facing", "north")], &[("facing", "east")]];
const DOOR_LOWER: [Props; 4] = [
    &[("half", "lower"), ("facing", "south")],
    &[("half", "lower"), ("facing", "west")],
    &[("half", "lower"), ("facing", "north")],
    &[("half", "lower"), ("facing", "east")],
];

/// Classic, the default mapping, in flattened (1.21) names: `(block, properties, dyed)`.
/// Paint 0 → the block; a painted voxel → the dyed material in the paint's colour if there
/// is one, else the block again. `None` = no default (stone, counted as unknown).
///
/// This is the Phase 6 / Stage F table renamed (R.2) — `tests/rules_tests.rs` pins it to the
/// last shipped v2 default over all 65,536 combos, so the golden outputs can't move by
/// accident. Fidelity notes:
///
/// - Ramps (24–39) and wedges (40–55) ignore paint: 1.12 has no coloured stairs, and a
///   painted ramp keeps its slope rather than becoming a coloured cube. Eden's ramp direction
///   is its high edge, which is 1.12's stair `facing` (verified in game for ramps).
/// - Wedges (F.3) are full blocks of the family's material; stairs-facing is N.3.
/// - Fluids (Phase 6) use real levels: ¾/½/¼ = 2/4/6.
/// - Doors (F.4): 66–69 are lower halves facing S/W/N/E (inferred from MC's placement rule,
///   UX-AUDIT §4.1), 70 the upper half, hinge left. Lone halves become air in the writer.
/// - Ladder (18, 97) and vine (22) stay planks/mossy cobblestone: 1.12's real ones pop off
///   without a supporting wall (Stage N lifts this). 96 (BT Vines) is a real vine.
/// - 112–127 (F.2) are real materials picked to match each block's colour; paint ignored.
pub fn classic_entry(id: u8) -> Option<(&'static str, Props, Option<Dyed>)> {
    use Dyed::*;
    Some(match id {
        1 => ("bedrock", NO, None),
        2 | 80 | 84 => ("stone", NO, Some(Concrete)),
        3 | 85 => ("dirt", NO, Some(Terracotta)),
        4 | 86 => ("sand", NO, Some(Terracotta)),
        5 | 93 => ("oak_leaves", NO, Some(Wool)),
        6 | 92 => ("oak_log", NO, Some(Terracotta)),
        7 | 88 => ("oak_planks", NO, Some(Wool)),
        8 | 11 | 12 | 82 => ("grass_block", NO, Some(Concrete)),
        9 | 81 | 87 => ("tnt", NO, None),
        10 | 83 => ("cobblestone", NO, Some(Concrete)), // Dark Stone
        13 | 94 => ("bricks", NO, Some(Concrete)),
        14 | 95 => ("stone_bricks", NO, Some(Concrete)), // Cobblestone / Slate
        15 | 98 => ("ice", NO, Some(StainedGlass)),
        16 | 99 => ("chiseled_quartz_block", NO, Some(StainedGlass)), // Crystal
        17 | 100 => ("white_carpet", NO, Some(Wool)), // Trampoline
        18 | 97 => ("jungle_planks", NO, None), // Ladder
        19 | 101 => ("white_wool", NO, Some(Wool)), // Cloud
        20 | 107 => ("water", NO, None),
        21 | 103 | 106 => ("oak_fence", NO, None), // Weave, BT Wood Side, BT Fence
        22 => ("mossy_cobblestone", NO, None), // Vine
        23 | 108 => ("lava", NO, None),
        24..=27 => ("cobblestone_stairs", RAMP_FACING[(id - 24) as usize], None),
        28..=31 => ("oak_stairs", RAMP_FACING[(id - 28) as usize], None),
        32..=35 => ("nether_brick_stairs", RAMP_FACING[(id - 32) as usize], None),
        36..=39 => ("quartz_stairs", RAMP_FACING[(id - 36) as usize], None),
        40..=43 => ("stone", NO, Some(Concrete)),
        44..=47 => ("oak_planks", NO, Some(Wool)),
        48..=51 | 56 | 89 => ("nether_bricks", NO, None), // Shingle
        52..=55 => ("ice", NO, Some(StainedGlass)),
        57 | 91 => ("white_concrete", NO, Some(Concrete)), // Gradient / Neon
        58 | 90 => ("glass", NO, Some(StainedGlass)),
        59 => ("water", &[("level", "2")], None),
        60 => ("water", &[("level", "4")], None),
        61 => ("water", &[("level", "6")], None),
        62 => ("lava", &[("level", "2")], None),
        63 => ("lava", &[("level", "4")], None),
        64 => ("lava", &[("level", "6")], None),
        65 | 73 | 109 => ("poppy", NO, None), // Firework, Flower
        66..=69 => ("oak_door", DOOR_LOWER[(id - 66) as usize], None),
        70 => ("oak_door", &[("half", "upper"), ("hinge", "left")], None),
        71 => ("gold_block", NO, None),
        72 | 110 => ("glowstone", NO, None), // Lightbox
        74 | 111 => ("iron_block", NO, None), // Steel
        75..=79 => ("end_portal_frame", NO, None),
        96 => ("vine", NO, None),
        102 | 104 | 105 => ("cobblestone_wall", NO, None), // BT Stone/Ice/Shingle Side
        112 => ("red_sandstone", NO, None),     // Ore Sand
        113 => ("gray_terracotta", NO, None),   // Space Stone
        114 => ("cyan_wool", NO, None),         // Carpet
        115 => ("brown_terracotta", NO, None),  // Snakeskin
        116 => ("obsidian", NO, None),
        117 => ("sponge", NO, None),            // Cheese
        118 => ("coarse_dirt", NO, None),       // Space Dirt
        119 => ("grass_block", NO, None),       // Space Grass
        120 => ("mossy_cobblestone", NO, None), // Moss
        121 => ("purple_concrete", NO, None),   // Dark Matter
        122 => ("orange_terracotta", NO, None), // Space Sand
        123 => ("snow_block", NO, None),
        124 => ("end_stone", NO, None),         // Moonrock
        125 => ("andesite", NO, None),          // Basalt
        126 => ("stone_bricks", NO, None),      // Dark Tile
        127 => ("prismarine", NO, None),        // Algae
        _ => return None,
    })
}

/// Classic resolved to numbers: per Eden id, `(unpainted block, dyed material)`.
type ClassicTable = [Option<(McBlock, Option<Dyed>)>; 256];

fn classic_table() -> &'static ClassicTable {
    static TABLE: OnceLock<ClassicTable> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = [None; 256];
        for id in 1..=255u8 {
            if let Some((name, props, dyed)) = classic_entry(id) {
                let props = props.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
                let b = mc112::flat_to_numeric(name, &props)
                    .unwrap_or_else(|e| panic!("Classic entry {id} ({name}) doesn't resolve: {e}"));
                t[id as usize] = Some((b, dyed));
            }
        }
        t
    })
}

/// Classic's block for one combo, or `None` if Classic has no entry for the type.
pub fn classic_lookup(block_type: u8, paint: u8) -> Option<McBlock> {
    let (b, dyed) = classic_table()[block_type as usize]?;
    Some(match dyed {
        Some(d) if paint != 0 => dyed_block(d, paint_to_mc_color(paint)),
        _ => b,
    })
}

/// Classic as a v2 per-id table in 1.12 names, every stored property spelled out. The
/// pre-Stage-U web editor starts from this (`default_mapping_json()`); delete with U.
pub fn default_mapping() -> BlockMapping {
    let mut blocks = HashMap::new();
    for (id, entry) in classic_table().iter().enumerate() {
        let Some((b, dyed)) = entry else { continue };
        let (name, properties) =
            from_numeric_explicit(*b).expect("every Classic state is in the 1.12-name table");
        blocks.insert(
            id as u8,
            BlockEntry {
                unpainted: BlockRef::State { name, properties },
                painted_family: dyed.map_or("none", |d| d.name()).to_string(),
                paint_colors: HashMap::new(),
            },
        );
    }
    BlockMapping { version: V2_SCHEMA_VERSION, blocks }
}

// ── v1/v2 files ─────────────────────────────────────────────────────────────

/// Parse a v1/v2 file and keep it in v2 form, numeric pairs renamed where the 1.12-name table
/// models them. This is what the pre-Stage-U editor imports through
/// (`migrate_mapping_json()`); a v3 file is refused, since that editor can't show rules.
/// Conversions don't use it: they go through [`mapping_from_json`], which migrates to v3.
pub fn legacy_mapping_from_json(json: &str) -> Result<BlockMapping, String> {
    let value: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if value.get("schema").is_some_and(|s| s.as_u64() != Some(1) && s.as_u64() != Some(2)) {
        return Err("this is a schema 3 (rules) mapping file, which this mapping editor can't show yet; \
                    it still converts if loaded as-is"
            .into());
    }
    let mut mapping: BlockMapping = serde_json::from_value(value).map_err(|e| e.to_string())?;
    for entry in mapping.blocks.values_mut() {
        entry.unpainted = std::mem::replace(&mut entry.unpainted, BlockRef::Numeric(McBlock::AIR)).migrated();
        for over in entry.paint_colors.values_mut() {
            *over = std::mem::replace(over, BlockRef::Numeric(McBlock::AIR)).migrated();
        }
    }
    mapping.version = V2_SCHEMA_VERSION;
    Ok(mapping)
}

/// The v2 semantics, verbatim: every combo of a per-id table, an absent id as stone. Kept as
/// the reference [`migrate_v2`] is tested against — a v2 file and its v3 migration must
/// convert identically wherever the migration keeps the user's edits.
pub fn v2_table(mapping: &BlockMapping) -> Result<Vec<McBlock>, String> {
    let mut table = vec![McBlock::AIR; 256 * 256];
    for block_type in 1..=255usize {
        let Some(entry) = mapping.blocks.get(&(block_type as u8)) else {
            table[block_type * 256..(block_type + 1) * 256].fill(McBlock::new(1, 0));
            continue;
        };
        let unpainted = entry.unpainted.to_numeric()?;
        let dyed = Dyed::from_v2_name(&entry.painted_family);
        for paint in 0..256usize {
            let p = paint as u8;
            table[block_type * 256 + paint] = if p == 0 {
                unpainted
            } else if let Some(over) = entry.paint_colors.get(&p) {
                over.to_numeric()?
            } else if let Some(d) = dyed {
                dyed_block(d, paint_to_mc_color(p))
            } else {
                unpainted
            };
        }
    }
    Ok(table)
}

/// A v1/v2 file (already parsed as JSON) → a v3 [`Mapping`], through [`migrate_v2`].
pub(crate) fn mapping_from_legacy_value(value: Value) -> Result<Mapping, Box<Diagnostic>> {
    let legacy: BlockMapping = serde_json::from_value(value)
        .map_err(|e| rules::not_a_mapping(&format!("not a schema 3 file, and not a v1/v2 per-block table either ({e})")))?;
    let (rule_values, warnings) = migrate_v2(&legacy);
    let mut mapping = rules::parse_v3(&json!({ "schema": rules::SCHEMA, "rules": rule_values }))?;
    mapping.diagnostics.splice(0..0, warnings);
    mapping.migrated_from = Some(legacy.version.max(1));
    Ok(mapping)
}

/// What a v2 slot resolves to: the canonical 1.12 state, or the v3 `legacy` output that
/// flags it (`invalid_legacy_block`) because no 1.12 state matches.
fn v2_slot(b: &BlockRef) -> Result<McBlock, Value> {
    let resolved = match b {
        BlockRef::Numeric(n) => Ok(*n),
        BlockRef::State { name, properties } => to_numeric(name, properties),
    };
    match resolved {
        Ok(n) => match registry_state(n) {
            Some((_, st)) => Ok(McBlock::new(st.legacy[0].0, st.legacy[0].1)),
            None => Err(json!({
                "legacy": { "id": n.id, "meta": n.meta },
                "message": format!("({}, {}) is not a Minecraft 1.12 block state", n.id, n.meta),
            })),
        },
        Err(e) => Err(json!({ "legacy": b, "message": e })),
    }
}

/// A v2 slot's effective painted behaviour, for comparing against the historical defaults:
/// the dyed family, or (family "none") the unpainted block again.
#[derive(Clone, Debug, PartialEq)]
enum Painted {
    Dyed(Dyed),
    Block(Result<McBlock, Value>),
}

/// Paint selector of an imported rule.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Paints {
    List(Vec<u8>),
    Painted,
    Unpainted,
    All,
}

struct Imported {
    blocks: Vec<u8>,
    paints: Paints,
    output: Value,
}

/// Migrate a v1/v2 per-id table to v3 rules (plan §6). Returns the rules (as JSON, for
/// [`rules::parse_v3`]) and file-level warnings.
///
/// 1. Each slot — `unpainted`, the painted behaviour, each `paint_colors[n]` — that equals
///    the same id's slot in **any** shipped default ([`HISTORICAL_DEFAULTS`]) is untouched:
///    no rule, so it follows today's Classic. Old full-table exports pick up later fixes.
///    "The painted behaviour" is the family, or the unpainted block when the family is
///    `none`, so a re-blocked ramp keeps its new block when painted.
/// 2. Every other slot becomes an `imported` rule: per-paint overrides first, then painted,
///    then unpainted — the precedence the v2 compiler applied. A painted family on a door,
///    portal, fluid or plant (shapes a dyed material falls through on) is spelled out as one
///    explicit rule per dye colour, so the v2 output is kept exactly.
/// 3. Rules in one tier never overlap, so identical outputs merge into one rule with a
///    `blocks` list (four re-blocked ramps → one rule) or a `paints` list.
/// 4. Block outputs are flattened names, dropping any property the directional auto-fill
///    would put back, which is what lets the four ramp rows merge.
pub fn migrate_v2(m: &BlockMapping) -> (Vec<Value>, Vec<Diagnostic>) {
    let mut warnings = Vec::new();
    // Tiers: 0 per-paint overrides, 1 per-colour expansions, 2 painted, 3 unpainted / all.
    let mut tiers: [Vec<Imported>; 4] = Default::default();

    let mut ids: Vec<u8> = m.blocks.keys().copied().collect();
    ids.sort();
    for id in ids {
        let entry = &m.blocks[&id];
        let unpainted = v2_slot(&entry.unpainted);
        let family = match entry.painted_family.as_str() {
            "none" => None,
            f => match Dyed::from_v2_name(f) {
                Some(d) => Some(d),
                None => {
                    warnings.push(Diagnostic::file(
                        Severity::Warning,
                        "unknown_key",
                        &format!("blocks.{id}.painted_family"),
                        format!("unknown painted family `{f}` on {}; treated as \"none\", as before", eden_blocks::display_name(id)),
                    ));
                    None
                }
            },
        };
        let painted = match family {
            Some(d) => Painted::Dyed(d),
            None => Painted::Block(unpainted.clone()),
        };

        let history = HISTORICAL_DEFAULTS.iter().filter_map(|(_, table)| {
            table.iter().find(|row| row.0 == id).map(|&(_, bid, meta, fam)| {
                let block = McBlock::new(bid, meta);
                let p = match Dyed::V2.into_iter().find(|d| d.code() == fam) {
                    Some(d) => Painted::Dyed(d),
                    None => Painted::Block(Ok(block)),
                };
                (block, p)
            })
        });
        let (mut unpainted_edited, mut painted_edited) = (true, true);
        for (block, p) in history {
            unpainted_edited &= unpainted != Ok(block);
            painted_edited &= painted != p;
        }

        let mut overrides: Vec<(&u8, &BlockRef)> = entry.paint_colors.iter().collect();
        overrides.sort_by_key(|(n, _)| **n);
        for (&n, b) in overrides {
            if n == 0 {
                warnings.push(Diagnostic::file(
                    Severity::Warning,
                    "unknown_key",
                    &format!("blocks.{id}.paint_colors.0"),
                    "an override for paint 0 was never used (unpainted blocks use `unpainted`); dropped".to_string(),
                ));
                continue;
            }
            let output = block_output(id, v2_slot(b));
            tiers[0].push(Imported { blocks: vec![id], paints: Paints::List(vec![n]), output });
        }

        let mut merged = false;
        if painted_edited {
            match family {
                Some(d) if !matches!(
                    eden_blocks::shape(id),
                    EdenShape::Cube | EdenShape::Ramp | EdenShape::Wedge
                ) =>
                {
                    // One explicit rule per dye colour, then white for every other paint.
                    let mut by_color: BTreeMap<u8, Vec<u8>> = BTreeMap::new();
                    for p in 1..=54u8 {
                        let c = paint_to_mc_color(p);
                        if c != 0 {
                            by_color.entry(c).or_default().push(p);
                        }
                    }
                    for (c, paints) in by_color {
                        let output = block_output(id, Ok(dyed_block(d, c)));
                        tiers[1].push(Imported { blocks: vec![id], paints: Paints::List(paints), output });
                    }
                    let output = block_output(id, Ok(dyed_block(d, 0)));
                    tiers[2].push(Imported { blocks: vec![id], paints: Paints::Painted, output });
                }
                Some(d) => tiers[2].push(Imported {
                    blocks: vec![id],
                    paints: Paints::Painted,
                    output: json!({ "material": d.name() }),
                }),
                None if unpainted_edited => {
                    let output = block_output(id, unpainted.clone());
                    tiers[3].push(Imported { blocks: vec![id], paints: Paints::All, output });
                    merged = true;
                }
                None => {
                    let output = block_output(id, unpainted.clone());
                    tiers[2].push(Imported { blocks: vec![id], paints: Paints::Painted, output });
                }
            }
        }
        if unpainted_edited && !merged {
            let output = block_output(id, unpainted);
            tiers[3].push(Imported { blocks: vec![id], paints: Paints::Unpainted, output });
        }
    }

    let mut rules = Vec::new();
    let mut used_ids = HashSet::new();
    for tier in tiers {
        for r in merge(tier) {
            rules.push(imported_rule_json(r, &mut used_ids));
        }
    }
    (rules, warnings)
}

/// A v3 output for Eden id `id` producing `slot`: a flattened block with every property the
/// auto-fill would restore dropped, or the flagged `legacy` form.
fn block_output(id: u8, slot: Result<McBlock, Value>) -> Value {
    let target = match slot {
        Ok(b) => b,
        Err(legacy) => return legacy,
    };
    let (name, mut props) = mc112::flat_from_numeric_explicit(target).expect("v2_slot returns registry states");
    let keys: Vec<String> = props.keys().cloned().collect();
    for k in keys {
        let v = props.remove(&k).expect("listed above");
        let same = BlockOut::new(&name, props.clone()).is_ok_and(|o| o.resolve(id) == target);
        if !same {
            props.insert(k, v);
        }
    }
    if props.is_empty() {
        json!({ "block": name })
    } else {
        json!({ "block": name, "properties": props })
    }
}

/// Merge rules of one tier (pairwise disjoint, so order inside it is free): same paints and
/// output → one rule over the union of blocks; then same blocks and output with paint lists
/// → one rule over the union of paints. Sorted by first block id.
fn merge(tier: Vec<Imported>) -> Vec<Imported> {
    let mut by_paints: Vec<Imported> = Vec::new();
    for r in tier {
        match by_paints.iter_mut().find(|m| m.paints == r.paints && m.output == r.output) {
            Some(m) => m.blocks.extend(r.blocks),
            None => by_paints.push(r),
        }
    }
    let mut out: Vec<Imported> = Vec::new();
    for mut r in by_paints {
        r.blocks.sort();
        let target = out.iter().position(|m| {
            m.blocks == r.blocks
                && m.output == r.output
                && matches!((&m.paints, &r.paints), (Paints::List(_), Paints::List(_)))
        });
        match (target, &r.paints) {
            (Some(i), Paints::List(more)) => {
                if let Paints::List(ps) = &mut out[i].paints {
                    ps.extend(more);
                    ps.sort();
                }
            }
            _ => out.push(r),
        }
    }
    out.sort_by_key(|r| r.blocks[0]);
    out
}

fn imported_rule_json(r: Imported, used_ids: &mut HashSet<String>) -> Value {
    let first = r.blocks[0];
    let (suffix, paints, paint_label) = match &r.paints {
        Paints::List(ps) => {
            let label = if ps.len() == 1 { format!("paint {}", ps[0]) } else { format!("{} paints", ps.len()) };
            (format!("-p{}", ps[0]), Some(json!(ps)), Some(label))
        }
        Paints::Painted => ("-painted".to_string(), Some(json!("painted")), Some("painted".to_string())),
        Paints::Unpainted => (String::new(), Some(json!("unpainted")), Some("unpainted".to_string())),
        Paints::All => (String::new(), None, None),
    };
    let base = format!("imported-{first}{suffix}");
    let mut id = base.clone();
    let mut n = 2;
    while !used_ids.insert(id.clone()) {
        id = format!("{base}-{n}");
        n += 1;
    }
    let mut names: Vec<String> = r.blocks.iter().take(3).map(|&b| eden_blocks::display_name(b)).collect();
    if r.blocks.len() > 3 {
        names.push(format!("+{} more", r.blocks.len() - 3));
    }
    let mut label = format!("Imported: {}", names.join(", "));
    if let Some(p) = paint_label {
        label.push_str(&format!(" ({p})"));
    }
    let mut matcher = serde_json::Map::new();
    matcher.insert("blocks".into(), json!(r.blocks));
    if let Some(p) = paints {
        matcher.insert("paints".into(), p);
    }
    json!({ "id": id, "label": label, "origin": "imported", "match": matcher, "output": r.output })
}

// ── The compiled table ──────────────────────────────────────────────────────

/// Which layer produced a combo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "layer", content = "rule_index", rename_all = "snake_case")]
pub enum Source {
    /// A user rule, by index into [`Mapping::rules`].
    User(usize),
    /// The Classic defaults.
    Default,
    /// Nothing covered the type: stone, counted into `ConversionReport::unknown_block_types`.
    Fallback,
}

const SOURCE_DEFAULT: u16 = 0xFFFE;
const SOURCE_FALLBACK: u16 = 0xFFFF;
/// Rules past this index can't be recorded in the `u16` source table and are skipped.
const MAX_RULES: usize = SOURCE_DEFAULT as usize;

/// A mapping flattened for the per-voxel hot path: every `(block_type, paint_byte)` resolved
/// ahead of time.
pub struct CompiledMapping {
    /// `table[block_type * 256 + paint_byte]`.
    table: Vec<McBlock>,
    /// Winning layer per combo: a rule index, or `SOURCE_DEFAULT` / `SOURCE_FALLBACK`.
    source: Vec<u16>,
    /// Whether some layer above the fallback produced a combo of this type. `false` types
    /// convert to stone *and are counted*.
    known: [bool; 256],
    /// Shape fallbacks taken, per combo (`block_type * 256 + paint`). Sparse.
    fallbacks: BTreeMap<u16, ShapeFallback>,
    /// The mapping's parse diagnostics plus what compiling found (`shadowed`, …).
    diagnostics: Vec<Diagnostic>,
}

impl CompiledMapping {
    /// Classic alone: what a conversion with no mapping file uses.
    pub fn classic() -> Self {
        Self::compile(&Mapping::classic())
    }

    /// Walk the layers for every combo. Never fails: a broken rule was already flagged and is
    /// skipped here (plan §0, "flag and skip").
    pub fn compile(mapping: &Mapping) -> Self {
        let classic = classic_table();
        let mut table = vec![McBlock::AIR; 256 * 256];
        let mut source = vec![SOURCE_FALLBACK; 256 * 256];
        let mut known = [false; 256];
        let mut fallbacks = BTreeMap::new();
        let mut diagnostics = mapping.diagnostics.clone();

        let active: Vec<(usize, &rules::RuleBody)> = mapping
            .rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.active())
            .filter_map(|(i, r)| r.body.as_ref().map(|b| (i, b)))
            .collect();
        if mapping.rules.len() > MAX_RULES {
            diagnostics.push(Diagnostic::file(
                Severity::Error,
                "too_many_rules",
                "rules",
                format!("only the first {MAX_RULES} rules are used"),
            ));
        }
        // Per active rule: combos matched, reached (not taken above), won; and the shape
        // fallbacks it took, counted.
        let mut stats = vec![[0u32; 3]; active.len()];
        let mut fell_back: Vec<BTreeMap<ShapeFallback, u32>> = vec![BTreeMap::new(); active.len()];

        for t in 1..=255u8 {
            let base = t as usize * 256;
            let mut remaining: Bits = ALL_BITS;
            for (k, (ri, body)) in active.iter().enumerate() {
                if *ri >= MAX_RULES || !has(&body.blocks, t) {
                    continue;
                }
                let mut reached = [0u64; 4];
                for w in 0..4 {
                    reached[w] = body.paints[w] & remaining[w];
                }
                stats[k][0] += rules::count(&body.paints);
                let n = rules::count(&reached);
                if n == 0 {
                    continue;
                }
                stats[k][1] += n;
                let Some((producer, fallback)) = body.output.for_type(t) else { continue };
                for_each_bit(&reached, |p| {
                    table[base + p as usize] = producer.at(p);
                    source[base + p as usize] = *ri as u16;
                    if let Some(fb) = fallback {
                        fallbacks.insert((base + p as usize) as u16, fb);
                    }
                });
                stats[k][2] += n;
                if let Some(fb) = fallback {
                    *fell_back[k].entry(fb).or_default() += n;
                }
                for w in 0..4 {
                    remaining[w] &= !reached[w];
                }
                known[t as usize] = true;
            }
            let fill = |p: u8| match classic[t as usize] {
                Some(_) => (classic_lookup(t, p).expect("Classic has the type"), SOURCE_DEFAULT),
                None => (McBlock::new(1, 0), SOURCE_FALLBACK),
            };
            for_each_bit(&remaining, |p| {
                let (b, s) = fill(p);
                table[base + p as usize] = b;
                source[base + p as usize] = s;
            });
            known[t as usize] |= classic[t as usize].is_some();
        }

        for (k, (ri, _)) in active.iter().enumerate() {
            let rule = &mapping.rules[*ri];
            let [matched, reached, won] = stats[k];
            let diag = |severity, code, message: String| Diagnostic {
                severity,
                code,
                rule_id: rule.id.clone(),
                rule_index: Some(*ri),
                path: "match".into(),
                message,
                hint: None,
            };
            if matched == 0 {
                diagnostics.push(diag(Severity::Warning, "matches_nothing", "this rule's match is empty".into()));
            } else if reached == 0 {
                diagnostics.push(diag(
                    Severity::Warning,
                    "shadowed",
                    "every combination this rule matches is taken by rules above it".into(),
                ));
            } else if won == 0 {
                diagnostics.push(diag(
                    Severity::Warning,
                    "falls_through",
                    "this rule's output has no form for any block it reaches (e.g. a material on portals), so it never applies".into(),
                ));
            }
            if !fell_back[k].is_empty() {
                let parts: Vec<String> = fell_back[k]
                    .iter()
                    .map(|(fb, n)| format!("{} ({n} combinations)", fb.describe()))
                    .collect();
                let mut d = diag(Severity::Info, "shape_fallback", parts.join("; "));
                d.path = "output".into();
                diagnostics.push(d);
            }
        }

        CompiledMapping { table, source, known, fallbacks, diagnostics }
    }

    /// The converted block for one voxel. Eden type 0 is always air.
    #[inline]
    pub fn lookup(&self, block_type: u8, paint_byte: u8) -> McBlock {
        if block_type == 0 {
            return McBlock::AIR;
        }
        self.table[block_type as usize * 256 + paint_byte as usize]
    }

    /// Whether some layer covers this Eden block type. `false` means `lookup` returned the
    /// stone fallback.
    #[inline]
    pub fn is_known(&self, block_type: u8) -> bool {
        self.known[block_type as usize]
    }

    /// Which layer produced a combo. Type 0 (air) reports `Default`.
    pub fn source(&self, block_type: u8, paint_byte: u8) -> Source {
        if block_type == 0 {
            return Source::Default;
        }
        match self.source[block_type as usize * 256 + paint_byte as usize] {
            SOURCE_DEFAULT => Source::Default,
            SOURCE_FALLBACK => Source::Fallback,
            i => Source::User(i as usize),
        }
    }

    /// The shape fallback a combo took, if any.
    pub fn shape_fallback(&self, block_type: u8, paint_byte: u8) -> Option<ShapeFallback> {
        self.fallbacks.get(&((block_type as u16) << 8 | paint_byte as u16)).copied()
    }

    /// Parse and compile diagnostics, file order then rule order.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// The table's size in entries — 65,536, asserted by the tests (the hot path's shape).
    pub fn table_len(&self) -> usize {
        self.table.len()
    }
}
