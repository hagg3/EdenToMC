//! Eden block type + paint byte → a Minecraft block state.
//!
//! Since Phase 6 the mapping users see and export is **symbolic** — `minecraft:stone_stairs`
//! plus a properties map — and the numeric `(id, meta)` pair lives one layer down, in
//! [`crate::mc112`], where the 1.12 writer needs it. Legacy numeric mapping files still
//! load: [`mapping_from_json`] migrates them in place.
//!
//! The per-voxel hot path does not touch either representation. [`CompiledMapping`] flattens
//! the whole mapping into a 256 × 256 table of `McBlock` once, at writer construction, so
//! converting a voxel is two array indexes and no hashing.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub use crate::mc112::McBlock;
use crate::mc112::{dye_color_name, from_numeric, to_numeric};

/// Schema version written into every exported mapping. 1 (or absent) is the pre-Phase-6
/// numeric schema, which [`mapping_from_json`] migrates.
pub const SCHEMA_VERSION: u32 = 2;

/// A block as written in a mapping file: a registry name plus properties, or — only when
/// loading a legacy file, or one hand-edited with an `(id, meta)` this converter's block
/// table does not model — a raw numeric pair.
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
            properties: properties
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    /// Resolve to the numeric pair the 1.12 region encoder writes.
    pub fn to_numeric(&self) -> Result<McBlock, String> {
        match self {
            BlockRef::State { name, properties } => to_numeric(name, properties),
            BlockRef::Numeric(b) => Ok(*b),
        }
    }

    /// Migrate a legacy numeric pair to its named form. A pair no modelled block produces
    /// is left numeric rather than rejected — a hand-edited mapping still converts.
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

/// Per-block mapping entry.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockEntry {
    pub unpainted: BlockRef,
    /// Which coloured family to use when paint_byte > 0.
    /// "concrete", "wool", "stained_glass", "terracotta", or "none".
    #[serde(default = "default_painted_family")]
    pub painted_family: String,
    /// Per-paint-byte overrides (paint byte 1–54 → specific block).
    /// Takes priority over painted_family for the matching paint byte.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub paint_colors: HashMap<u8, BlockRef>,
}

fn default_painted_family() -> String {
    "none".into()
}

/// Top-level mapping config (serialisable for the web UI).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockMapping {
    /// Absent or 1 in files exported before Phase 6; see [`SCHEMA_VERSION`].
    #[serde(default)]
    pub version: u32,
    pub blocks: HashMap<u8, BlockEntry>,
}

/// Minecraft dye color index (0-15) matching MC wool/concrete meta values.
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

/// Resolve paint_byte (0 = unpainted, 1-54 = paint index) to MC dye color (0-15).
fn paint_to_mc_color(paint_byte: u8) -> u8 {
    if paint_byte == 0 || paint_byte as usize >= MC_COLORS.len() {
        0
    } else {
        MC_COLORS[paint_byte as usize]
    }
}

/// The 1.12 block name behind each coloured family.
fn family_block_name(family: &str) -> Option<&'static str> {
    match family {
        "concrete" => Some("minecraft:concrete"),
        "wool" => Some("minecraft:wool"),
        "stained_glass" => Some("minecraft:stained_glass"),
        "terracotta" => Some("minecraft:stained_hardened_clay"),
        _ => None,
    }
}

/// Resolve a coloured block family + MC color index to a numeric block.
fn colored_block(family: &str, mc_color: u8) -> Option<McBlock> {
    let name = family_block_name(family)?;
    let mut props = BTreeMap::new();
    props.insert("color".to_string(), dye_color_name(mc_color).to_string());
    to_numeric(name, &props).ok()
}

/// A [`BlockMapping`] flattened for the per-voxel hot path: every `(block_type, paint_byte)`
/// pair resolved ahead of time. 128 KiB, built once per conversion.
pub struct CompiledMapping {
    /// `table[block_type * 256 + paint_byte]`.
    table: Vec<McBlock>,
    /// Whether the mapping had an entry for this Eden block type at all. Types it did not
    /// are converted to stone *and counted* (`ConversionReport::unknown_block_types`).
    known: [bool; 256],
}

impl CompiledMapping {
    /// Resolve every combination up front. Fails if any block state in the mapping names a
    /// block or property value [`crate::mc112`] does not model — a typo in a mapping file
    /// should be an error, not a silent stone.
    pub fn compile(mapping: &BlockMapping) -> Result<Self, String> {
        let mut table = vec![McBlock::AIR; 256 * 256];
        let mut known = [false; 256];

        for block_type in 1..=255usize {
            let Some(entry) = mapping.blocks.get(&(block_type as u8)) else {
                // Unknown type: stone, and counted by the writer.
                for paint in 0..256usize {
                    table[block_type * 256 + paint] = McBlock::new(1, 0);
                }
                continue;
            };
            known[block_type] = true;
            let unpainted = entry.unpainted.to_numeric()?;
            let family_colored = entry.painted_family != "none";
            for paint in 0..256usize {
                let paint_byte = paint as u8;
                let resolved = if paint_byte == 0 {
                    unpainted
                } else if let Some(over) = entry.paint_colors.get(&paint_byte) {
                    over.to_numeric()?
                } else if family_colored {
                    colored_block(&entry.painted_family, paint_to_mc_color(paint_byte))
                        .unwrap_or(unpainted)
                } else {
                    unpainted
                };
                table[block_type * 256 + paint] = resolved;
            }
        }

        Ok(CompiledMapping { table, known })
    }

    /// The converted block for one voxel. Eden type 0 is always air.
    #[inline]
    pub fn lookup(&self, block_type: u8, paint_byte: u8) -> McBlock {
        if block_type == 0 {
            return McBlock::AIR;
        }
        self.table[block_type as usize * 256 + paint_byte as usize]
    }

    /// Whether the mapping covers this Eden block type. `false` means `lookup` returned the
    /// stone fallback.
    #[inline]
    pub fn is_known(&self, block_type: u8) -> bool {
        self.known[block_type as usize]
    }
}

/// Shorthands for the table below.
fn s(name: &str) -> BlockRef {
    BlockRef::named(name)
}
fn p(name: &str, props: &[(&str, &str)]) -> BlockRef {
    BlockRef::with(name, props)
}

pub fn default_mapping() -> BlockMapping {
    let mut blocks: HashMap<u8, BlockEntry> = HashMap::new();

    let mut add = |id: u8, block: BlockRef, family: &str| {
        blocks.insert(
            id,
            BlockEntry {
                unpainted: block,
                painted_family: family.into(),
                paint_colors: HashMap::new(),
            },
        );
    };

    // ── Core blocks ──────────────────────────────────────────────────────────
    //
    // Painted families on the natural blocks (sand, leaves, trunk, grass, ice) were added
    // in Phase 6: before it, painting any of them dropped the colour entirely. Ramps and
    // wedges deliberately keep `"none"` — 1.12 has no coloured stairs, so honouring paint
    // there would mean replacing a slope with a solid cube, and the shape is worth more
    // than the hue.
    add(1, s("minecraft:bedrock"), "none");
    add(2, s("minecraft:stone"), "concrete");
    add(3, s("minecraft:dirt"), "terracotta");
    add(4, s("minecraft:sand"), "terracotta");
    add(5, s("minecraft:leaves"), "wool");
    add(6, s("minecraft:log"), "terracotta");
    add(7, s("minecraft:planks"), "wool");
    add(8, s("minecraft:grass"), "concrete");
    add(9, s("minecraft:tnt"), "none");
    add(10, s("minecraft:cobblestone"), "concrete"); // Dark Stone
    add(11, s("minecraft:grass"), "concrete");       // Grass2
    add(12, s("minecraft:grass"), "concrete");       // Grass3
    add(13, s("minecraft:brick_block"), "concrete");
    add(14, s("minecraft:stonebrick"), "concrete");  // Cobblestone / Slate
    add(15, s("minecraft:ice"), "stained_glass");
    add(16, p("minecraft:quartz_block", &[("variant", "chiseled")]), "stained_glass"); // Crystal
    add(17, s("minecraft:carpet"), "wool");          // Trampoline
    // Ladder (18) stays jungle planks: 1.12's ladder is an attachment block and pops off
    // without a supporting wall. Deferred by decision in Phase 6, not an oversight.
    add(18, p("minecraft:planks", &[("variant", "jungle")]), "none");
    add(19, s("minecraft:wool"), "wool");            // Cloud
    add(20, s("minecraft:water"), "none");
    add(21, s("minecraft:fence"), "none");           // Weave
    // Vine (22) stays mossy cobblestone, for the same attachment reason as the ladder.
    add(22, s("minecraft:mossy_cobblestone"), "none");
    add(23, s("minecraft:lava"), "none");

    // ── Ramps → stairs ───────────────────────────────────────────────────────
    //
    // Eden's ramp direction is the high-edge direction (S/W/N/E), and 1.12's stair
    // `facing` is the direction the stair ascends toward — the same thing, so the
    // direction carries across literally. Pinned by `parse_tests::ramp_*`; still unverified
    // visually in a running game (Phase 6 gate note).
    let ramp_facings = [("south", 0u8), ("west", 1), ("north", 2), ("east", 3)];
    for (family_base, stair) in [
        (24u8, "minecraft:stone_stairs"),
        (28, "minecraft:oak_stairs"),
        (32, "minecraft:nether_brick_stairs"),
        (36, "minecraft:quartz_stairs"),
    ] {
        for (facing, offset) in ramp_facings {
            add(family_base + offset, p(stair, &[("facing", facing)]), "none");
        }
    }

    // ── Wedges (40–55) ───────────────────────────────────────────────────────
    //
    // Full-height triangular corner prisms (SE/SW/NW/NE). Default (F.3): a full block of the
    // family's material, which keeps the volume of a roof hip or room corner. Paint follows
    // the base material. Stairs-facing-a-ramp is a later option (N.3).
    for i in 40u8..=43 {
        add(i, s("minecraft:stone"), "concrete"); // Stone wedges
    }
    for i in 44u8..=47 {
        add(i, s("minecraft:planks"), "wool"); // Wood wedges
    }
    for i in 48u8..=51 {
        add(i, s("minecraft:nether_brick"), "none"); // Shingle wedges
    }
    for i in 52u8..=55 {
        add(i, s("minecraft:ice"), "stained_glass"); // Ice wedges
    }

    // ── Special blocks ───────────────────────────────────────────────────────
    add(56, s("minecraft:nether_brick"), "none"); // Shingle
    add(57, s("minecraft:concrete"), "concrete"); // Gradient / NeonSquare
    add(58, s("minecraft:glass"), "stained_glass");
    // Fluid levels (Phase 6). 1.12 renders a fluid at height ≈ (8 - level)/8, so Eden's
    // ¾/½/¼ are levels 2/4/6. Before this they were all full water, and partial lava was
    // glowstone. Worlds that use lava as a light source can map any of these back to
    // glowstone in the mapping editor.
    add(59, p("minecraft:water", &[("level", "2")]), "none"); // Water ¾
    add(60, p("minecraft:water", &[("level", "4")]), "none"); // Water ½
    add(61, p("minecraft:water", &[("level", "6")]), "none"); // Water ¼
    add(62, p("minecraft:lava", &[("level", "2")]), "none");  // Lava ¾
    add(63, p("minecraft:lava", &[("level", "4")]), "none");  // Lava ½
    add(64, p("minecraft:lava", &[("level", "6")]), "none");  // Lava ¼
    add(65, s("minecraft:red_flower"), "none"); // Firework
    // Doors (F.4). 66–69 are bottoms whose closed slab sits on the N/E/S/W edge, placed by
    // a player standing on that side looking across; 1.12 names a door by where its placer
    // looked, so they become facing S/W/N/E — the same order as ramps. 70 is the top half;
    // Eden hinges every door on the placer's left, and 1.12 keeps the hinge on the upper
    // half. Verified in Eden against the O.0 world; the 1.12 side is inferred from MC's
    // placement rule (UX-AUDIT §4.1). Halves without a partner become air in the writer.
    for (id, facing) in [(66u8, "south"), (67, "west"), (68, "north"), (69, "east")] {
        add(id, p("minecraft:wooden_door", &[("half", "lower"), ("facing", facing)]), "none");
    }
    add(70, p("minecraft:wooden_door", &[("half", "upper"), ("hinge", "left")]), "none");
    add(71, s("minecraft:gold_block"), "none");
    add(72, s("minecraft:glowstone"), "none"); // Lightbox
    add(73, s("minecraft:red_flower"), "none");
    add(74, s("minecraft:iron_block"), "none"); // Steel
    for i in 75u8..=79 {
        add(i, s("minecraft:end_portal_frame"), "none"); // Portals
    }
    add(80, s("minecraft:stone"), "concrete"); // Custom
    add(81, s("minecraft:tnt"), "none");

    // ── Expansion pack (82–111) — mirrors the base types ─────────────────────
    add(82, s("minecraft:grass"), "concrete");
    add(83, s("minecraft:cobblestone"), "concrete");
    add(84, s("minecraft:stone"), "concrete");
    add(85, s("minecraft:dirt"), "terracotta");
    add(86, s("minecraft:sand"), "terracotta");
    add(87, s("minecraft:tnt"), "none");
    add(88, s("minecraft:planks"), "wool");
    add(89, s("minecraft:nether_brick"), "none");
    add(90, s("minecraft:glass"), "stained_glass");
    add(91, s("minecraft:concrete"), "concrete");
    add(92, s("minecraft:log"), "terracotta");
    add(93, s("minecraft:leaves"), "wool");
    add(94, s("minecraft:brick_block"), "concrete");
    add(95, s("minecraft:stonebrick"), "concrete");
    add(96, s("minecraft:vine"), "none");
    add(97, p("minecraft:planks", &[("variant", "jungle")]), "none");
    add(98, s("minecraft:ice"), "stained_glass");
    add(99, p("minecraft:quartz_block", &[("variant", "chiseled")]), "stained_glass");
    add(100, s("minecraft:carpet"), "wool");
    add(101, s("minecraft:wool"), "wool");
    add(102, s("minecraft:cobblestone_wall"), "none");
    add(103, s("minecraft:fence"), "none");
    add(104, s("minecraft:cobblestone_wall"), "none");
    add(105, s("minecraft:cobblestone_wall"), "none");
    add(106, s("minecraft:fence"), "none");
    add(107, s("minecraft:water"), "none");
    add(108, s("minecraft:lava"), "none");
    add(109, s("minecraft:red_flower"), "none");
    add(110, s("minecraft:glowstone"), "none");
    add(111, s("minecraft:iron_block"), "none");

    // `add` borrows `blocks` mutably; the donor loop below reads it, so end the borrow.
    let _ = add;

    // ── New-format blocks (112–127), added by the 2026-08 game update ─────────
    //
    // Names are from `~/emod/Classes/Constants.h` (TYPE_ORE_SAND … TYPE_ALGAE). Phase 6
    // converted each as a VuencEdit appearance donor, which turned Space Sand into water and
    // Moonrock into lava; F.2 (2026-10-29) maps them to real materials chosen to match each
    // block's colour (`working/UX-AUDIT-2026-10-29.md` §3.2). All are solid, non-gravity,
    // non-fluid. Paint is not honoured (`"none"`): the pick is the material's identity.
    let mut add = |id: u8, block: BlockRef| {
        blocks.insert(
            id,
            BlockEntry {
                unpainted: block,
                painted_family: "none".into(),
                paint_colors: HashMap::new(),
            },
        );
    };
    add(112, s("minecraft:red_sandstone"));                                  // Ore Sand
    add(113, p("minecraft:stained_hardened_clay", &[("color", "gray")]));    // Space Stone
    add(114, p("minecraft:wool", &[("color", "cyan")]));                     // Carpet
    add(115, p("minecraft:stained_hardened_clay", &[("color", "brown")]));   // Snakeskin
    add(116, s("minecraft:obsidian"));                                       // Obsidian
    add(117, s("minecraft:sponge"));                                         // Cheese
    add(118, p("minecraft:dirt", &[("variant", "coarse_dirt")]));            // Space Dirt
    add(119, s("minecraft:grass"));                                          // Space Grass
    add(120, s("minecraft:mossy_cobblestone"));                              // Moss
    add(121, p("minecraft:concrete", &[("color", "purple")]));               // Dark Matter
    add(122, p("minecraft:stained_hardened_clay", &[("color", "orange")]));  // Space Sand
    add(123, s("minecraft:snow"));                                           // Snow
    add(124, s("minecraft:end_stone"));                                      // Moonrock
    add(125, p("minecraft:stone", &[("variant", "andesite")]));              // Basalt
    add(126, s("minecraft:stonebrick"));                                     // Dark Tile
    add(127, s("minecraft:prismarine"));                                     // Algae

    BlockMapping { version: SCHEMA_VERSION, blocks }
}

/// Parse a mapping file, migrating the pre-Phase-6 numeric schema on the way in.
///
/// Migration is here rather than in the web app so there is one implementation of it: the
/// UI imports through [`crate::migrate_mapping_json`], which is this function plus a
/// re-serialise.
pub fn mapping_from_json(json: &str) -> Result<BlockMapping, String> {
    let mut mapping: BlockMapping = serde_json::from_str(json).map_err(|e| e.to_string())?;
    for entry in mapping.blocks.values_mut() {
        entry.unpainted = std::mem::replace(&mut entry.unpainted, BlockRef::Numeric(McBlock::AIR))
            .migrated();
        for over in entry.paint_colors.values_mut() {
            *over = std::mem::replace(over, BlockRef::Numeric(McBlock::AIR)).migrated();
        }
    }
    mapping.version = SCHEMA_VERSION;
    Ok(mapping)
}
