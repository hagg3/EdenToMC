//! Materials (Stage R.3): a material × Eden shape → a 1.12 block state, with fallback chains.
//!
//! A `{"material": "spruce"}` output resolves per Eden shape: a cube or a wedge gets the
//! material's full block, a ramp its stairs with the facing taken from the Eden id, a door
//! its door with the half and facing filled in (`working/rules-engine-plan-2026-10-30.md`
//! §5.2). That is what fixes the "four rows per ramp" trap (audit §2.3): one rule covers the
//! whole wood family, every orientation.
//!
//! **Slot chains** (plan §5.2):
//!
//! | Eden shape | Chain |
//! |---|---|
//! | cube, wedge | `cube` (wedges are full blocks since F.3) |
//! | ramp | `stairs` → the `stairs_fallback` material's stairs → `cube` |
//! | door, door top | `door` → the Classic door (`oak_door`) |
//! | portal, portal top, fluid, plant | none: the rule **falls through** to the next one |
//!
//! Every step past the first is a [`ShapeFallback`], recorded per combo at compile time and
//! summarised per rule as a `shape_fallback` diagnostic (plan §5.3), so the palette (U.2) and
//! the outcome report (U.7) can say "granite has no stairs → cobblestone_stairs" before a
//! conversion runs.
//!
//! **Dyed materials** (`concrete`, `wool`, …) take their colour from the voxel's paint (white
//! when unpainted) unless the rule pins `color`. 1.12 has no coloured stairs or doors, so a
//! dyed ramp is a full block and a dyed door is the Classic door, both flagged.
//!
//! The table is built in: files can't define materials (plan §0); a rule's per-shape override
//! (`"ramp": {"block": …}`) covers custom combinations. Material ids are part of the
//! mapping-file format: add materials, don't rename them. Every slot is checked against the
//! registry by the tests.

use crate::block_map::{dyed_block, Dyed};
use crate::eden_blocks::{self, EdenShape};
use crate::rules::{BlockOut, Producer, ShapeFallback};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The door a material without one falls back to: Classic's.
pub const CLASSIC_DOOR: &str = "oak_door";

/// One built-in material. Slots are flattened (1.21) block names; `None` = 1.12 has no such
/// block for this material. For a dyed material the slots are suffixes, prefixed per voxel by
/// the dye colour (`cube: "wool"` → `red_wool`).
#[derive(Debug, Serialize)]
pub struct Material {
    pub id: &'static str,
    pub label: &'static str,
    /// `Some` for the dyed materials; the cube is then [`dyed_block`].
    #[serde(skip)]
    pub dyed: Option<Dyed>,
    pub cube: &'static str,
    pub stairs: Option<&'static str>,
    pub slab: Option<&'static str>,
    pub fence: Option<&'static str>,
    pub wall: Option<&'static str>,
    pub door: Option<&'static str>,
    pub trapdoor: Option<&'static str>,
    pub pane: Option<&'static str>,
    /// The material whose stairs a ramp borrows when this one has none.
    pub stairs_fallback: Option<&'static str>,
}

const fn plain(id: &'static str, label: &'static str, cube: &'static str) -> Material {
    Material {
        id,
        label,
        dyed: None,
        cube,
        stairs: None,
        slab: None,
        fence: None,
        wall: None,
        door: None,
        trapdoor: None,
        pane: None,
        stairs_fallback: None,
    }
}

/// A plain material whose ramps borrow `fallback`'s stairs.
const fn borrows(id: &'static str, label: &'static str, cube: &'static str, fallback: &'static str) -> Material {
    Material { stairs_fallback: Some(fallback), ..plain(id, label, cube) }
}

/// A material with its own stairs and slab.
const fn stairs(
    id: &'static str,
    label: &'static str,
    cube: &'static str,
    stairs: &'static str,
    slab: &'static str,
) -> Material {
    Material { stairs: Some(stairs), slab: Some(slab), ..plain(id, label, cube) }
}

macro_rules! wood {
    ($id:literal, $label:literal, $trapdoor:expr) => {
        Material {
            fence: Some(concat!($id, "_fence")),
            door: Some(concat!($id, "_door")),
            trapdoor: $trapdoor,
            ..stairs($id, $label, concat!($id, "_planks"), concat!($id, "_stairs"), concat!($id, "_slab"))
        }
    };
}

const fn dyed(id: &'static str, label: &'static str, d: Dyed, pane: Option<&'static str>) -> Material {
    Material { dyed: Some(d), pane, ..plain(id, label, id) }
}

/// The built-in materials, in picker order. Ids are stable once shipped.
pub static MATERIALS: &[Material] = &[
    // Wood. 1.12 has only the oak trapdoor.
    wood!("oak", "Oak", Some("oak_trapdoor")),
    wood!("spruce", "Spruce", None),
    wood!("birch", "Birch", None),
    wood!("jungle", "Jungle", None),
    wood!("acacia", "Acacia", None),
    wood!("dark_oak", "Dark oak", None),
    // Stone. Stone-like materials without stairs borrow cobblestone's, as Classic's stone
    // ramps do.
    Material { wall: Some("cobblestone_wall"), ..stairs("cobblestone", "Cobblestone", "cobblestone", "cobblestone_stairs", "cobblestone_slab") },
    Material { wall: Some("mossy_cobblestone_wall"), ..borrows("mossy_cobblestone", "Mossy cobblestone", "mossy_cobblestone", "cobblestone") },
    Material { slab: Some("smooth_stone_slab"), ..borrows("stone", "Stone", "stone", "cobblestone") },
    Material { slab: Some("smooth_stone_slab"), ..borrows("smooth_stone", "Smooth stone", "smooth_stone", "cobblestone") },
    borrows("granite", "Granite", "granite", "cobblestone"),
    borrows("polished_granite", "Polished granite", "polished_granite", "cobblestone"),
    borrows("diorite", "Diorite", "diorite", "cobblestone"),
    borrows("polished_diorite", "Polished diorite", "polished_diorite", "cobblestone"),
    borrows("andesite", "Andesite", "andesite", "cobblestone"),
    borrows("polished_andesite", "Polished andesite", "polished_andesite", "cobblestone"),
    stairs("stone_brick", "Stone bricks", "stone_bricks", "stone_brick_stairs", "stone_brick_slab"),
    borrows("mossy_stone_brick", "Mossy stone bricks", "mossy_stone_bricks", "stone_brick"),
    borrows("cracked_stone_brick", "Cracked stone bricks", "cracked_stone_bricks", "stone_brick"),
    borrows("chiseled_stone_brick", "Chiseled stone bricks", "chiseled_stone_bricks", "stone_brick"),
    stairs("brick", "Bricks", "bricks", "brick_stairs", "brick_slab"),
    Material { fence: Some("nether_brick_fence"), ..stairs("nether_brick", "Nether bricks", "nether_bricks", "nether_brick_stairs", "nether_brick_slab") },
    borrows("red_nether_brick", "Red nether bricks", "red_nether_bricks", "nether_brick"),
    stairs("sandstone", "Sandstone", "sandstone", "sandstone_stairs", "sandstone_slab"),
    borrows("chiseled_sandstone", "Chiseled sandstone", "chiseled_sandstone", "sandstone"),
    borrows("cut_sandstone", "Cut sandstone", "cut_sandstone", "sandstone"),
    borrows("smooth_sandstone", "Smooth sandstone", "smooth_sandstone", "sandstone"),
    stairs("red_sandstone", "Red sandstone", "red_sandstone", "red_sandstone_stairs", "red_sandstone_slab"),
    borrows("chiseled_red_sandstone", "Chiseled red sandstone", "chiseled_red_sandstone", "red_sandstone"),
    borrows("cut_red_sandstone", "Cut red sandstone", "cut_red_sandstone", "red_sandstone"),
    borrows("smooth_red_sandstone", "Smooth red sandstone", "smooth_red_sandstone", "red_sandstone"),
    stairs("quartz", "Quartz", "quartz_block", "quartz_stairs", "quartz_slab"),
    borrows("chiseled_quartz", "Chiseled quartz", "chiseled_quartz_block", "quartz"),
    borrows("quartz_pillar", "Quartz pillar", "quartz_pillar", "quartz"),
    borrows("smooth_quartz", "Smooth quartz", "smooth_quartz", "quartz"),
    stairs("purpur", "Purpur", "purpur_block", "purpur_stairs", "purpur_slab"),
    borrows("purpur_pillar", "Purpur pillar", "purpur_pillar", "purpur"),
    plain("end_stone", "End stone", "end_stone"),
    plain("end_stone_brick", "End stone bricks", "end_stone_bricks"),
    plain("prismarine", "Prismarine", "prismarine"),
    plain("prismarine_brick", "Prismarine bricks", "prismarine_bricks"),
    plain("dark_prismarine", "Dark prismarine", "dark_prismarine"),
    plain("obsidian", "Obsidian", "obsidian"),
    plain("bedrock", "Bedrock", "bedrock"),
    // Ice and snow borrow quartz stairs, as Classic's ice ramps do.
    borrows("ice", "Ice", "ice", "quartz"),
    borrows("packed_ice", "Packed ice", "packed_ice", "quartz"),
    borrows("snow", "Snow", "snow_block", "quartz"),
    // Earth.
    plain("dirt", "Dirt", "dirt"),
    plain("coarse_dirt", "Coarse dirt", "coarse_dirt"),
    plain("podzol", "Podzol", "podzol"),
    plain("grass_block", "Grass block", "grass_block"),
    plain("mycelium", "Mycelium", "mycelium"),
    plain("sand", "Sand", "sand"),
    plain("red_sand", "Red sand", "red_sand"),
    plain("gravel", "Gravel", "gravel"),
    plain("clay", "Clay", "clay"),
    plain("netherrack", "Netherrack", "netherrack"),
    plain("soul_sand", "Soul sand", "soul_sand"),
    plain("magma", "Magma", "magma_block"),
    // Light and minerals.
    plain("glowstone", "Glowstone", "glowstone"),
    plain("sea_lantern", "Sea lantern", "sea_lantern"),
    plain("gold", "Gold", "gold_block"),
    Material {
        door: Some("iron_door"),
        trapdoor: Some("iron_trapdoor"),
        pane: Some("iron_bars"),
        ..plain("iron", "Iron", "iron_block")
    },
    plain("diamond", "Diamond", "diamond_block"),
    plain("emerald", "Emerald", "emerald_block"),
    plain("lapis", "Lapis lazuli", "lapis_block"),
    plain("redstone", "Redstone", "redstone_block"),
    plain("coal", "Coal", "coal_block"),
    // Odds and ends.
    Material { pane: Some("glass_pane"), ..plain("glass", "Glass", "glass") },
    plain("bone", "Bone", "bone_block"),
    plain("hay", "Hay", "hay_block"),
    plain("sponge", "Sponge", "sponge"),
    plain("nether_wart", "Nether wart block", "nether_wart_block"),
    plain("bookshelf", "Bookshelf", "bookshelf"),
    // Dyed: colour from the voxel's paint.
    dyed("concrete", "Concrete", Dyed::Concrete, None),
    dyed("terracotta", "Terracotta", Dyed::Terracotta, None),
    dyed("wool", "Wool", Dyed::Wool, None),
    dyed("stained_glass", "Stained glass", Dyed::StainedGlass, Some("stained_glass_pane")),
    dyed("carpet", "Carpet", Dyed::Carpet, None),
    dyed("concrete_powder", "Concrete powder", Dyed::ConcretePowder, None),
];

/// A material by id, or by its plain full block's name (`bricks` → `brick`, `spruce_planks`
/// → `spruce`), with or without `minecraft:`.
pub fn find(name: &str) -> Option<&'static Material> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    MATERIALS
        .iter()
        .find(|m| m.id == n)
        .or_else(|| MATERIALS.iter().find(|m| m.dyed.is_none() && m.cube == n))
}

/// The closest material ids to an unknown name, for a hint.
pub fn suggest(name: &str) -> Option<String> {
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    MATERIALS
        .iter()
        .map(|m| (crate::mc112::edit_distance(n, m.id), m.id))
        .filter(|(d, _)| *d <= (n.len() / 3).max(2))
        .min()
        .map(|(_, id)| format!("`{id}`"))
}

/// The slots shapes resolve through, as [`BlockOut`]s (built once).
struct Resolved {
    cube: Option<BlockOut>,
    stairs: Option<BlockOut>,
    door: Option<BlockOut>,
}

fn block(name: &str) -> BlockOut {
    BlockOut::new(name, BTreeMap::new())
        .unwrap_or_else(|e| panic!("material slot `{name}` isn't a 1.12 block: {}", e.message))
}

fn resolved(index: usize) -> &'static Resolved {
    static TABLE: OnceLock<Vec<Resolved>> = OnceLock::new();
    &TABLE.get_or_init(|| {
        MATERIALS
            .iter()
            .map(|m| Resolved {
                cube: m.dyed.is_none().then(|| block(m.cube)),
                stairs: m.stairs.map(block),
                door: m.door.map(block),
            })
            .collect()
    })[index]
}

fn classic_door() -> &'static BlockOut {
    static DOOR: OnceLock<BlockOut> = OnceLock::new();
    DOOR.get_or_init(|| block(CLASSIC_DOOR))
}

impl Material {
    fn index(&'static self) -> usize {
        MATERIALS.iter().position(|m| std::ptr::eq(m, self)).expect("materials come from MATERIALS")
    }

    /// The material's full block for a voxel: the cube slot, or for a dyed material the
    /// paint's colour (`color` pins one).
    fn cube_producer(&'static self, color: Option<u8>) -> Producer {
        match (self.dyed, color) {
            (Some(d), Some(c)) => Producer::Fixed(dyed_block(d, c)),
            (Some(d), None) => Producer::Dyed(d),
            (None, _) => Producer::Fixed(resolved(self.index()).cube.as_ref().expect("plain materials have a cube").base()),
        }
    }

    /// How this material fills Eden id `t`, walking the shape's slot chain; `None` = the
    /// material has no form for the shape and the rule falls through (plan §2.1).
    pub fn produce(&'static self, t: u8, color: Option<u8>) -> Option<(Producer, Option<ShapeFallback>)> {
        let me = resolved(self.index());
        let fallback = |wanted, used| Some(ShapeFallback { material: self.id, wanted, used });
        match eden_blocks::shape(t) {
            EdenShape::Cube | EdenShape::Wedge => Some((self.cube_producer(color), None)),
            EdenShape::Ramp => {
                if let Some(s) = &me.stairs {
                    return Some((Producer::Fixed(s.resolve(t)), None));
                }
                let borrowed = self.stairs_fallback.and_then(find).and_then(|m| {
                    let s = resolved(m.index()).stairs.as_ref()?;
                    Some((s, m.stairs?))
                });
                match borrowed {
                    Some((s, name)) => Some((Producer::Fixed(s.resolve(t)), fallback("stairs", name))),
                    None => Some((self.cube_producer(color), fallback("stairs", "cube"))),
                }
            }
            EdenShape::Door | EdenShape::DoorTop => match &me.door {
                Some(d) => Some((Producer::Fixed(d.resolve(t)), None)),
                None => Some((Producer::Fixed(classic_door().resolve(t)), fallback("door", CLASSIC_DOOR))),
            },
            EdenShape::Portal | EdenShape::PortalTop | EdenShape::Fluid | EdenShape::Plant => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mc112::{self, McBlock};
    use std::collections::HashSet;

    #[test]
    fn every_slot_is_a_1_12_block_and_ids_are_unique() {
        let mut ids = HashSet::new();
        for m in MATERIALS {
            assert!(ids.insert(m.id), "duplicate material id {}", m.id);
            let slots = [Some(m.cube), m.stairs, m.slab, m.fence, m.wall, m.door, m.trapdoor, m.pane];
            for s in slots.into_iter().flatten() {
                match m.dyed {
                    Some(_) => {
                        for c in crate::block_map::FLAT_DYE_COLORS {
                            mc112::find_block(&format!("{c}_{s}")).unwrap_or_else(|e| panic!("{}: {c}_{s}: {}", m.id, e.message));
                        }
                    }
                    None => {
                        mc112::find_block(s).unwrap_or_else(|e| panic!("{}: {s}: {}", m.id, e.message));
                    }
                }
            }
            if let Some(d) = m.dyed {
                assert_eq!(d.name(), m.id);
                assert!(m.stairs.is_none() && m.door.is_none(), "1.12 has no dyed stairs or doors");
            }
            if let Some(fb) = m.stairs_fallback {
                let to = find(fb).unwrap_or_else(|| panic!("{}: fallback {fb} isn't a material", m.id));
                assert!(to.stairs.is_some(), "{}: fallback {fb} has no stairs", m.id);
                assert!(m.stairs.is_none(), "{}: has stairs and a fallback", m.id);
            }
        }
        // Lookup by full-block name must never be ambiguous with an id.
        for m in MATERIALS.iter().filter(|m| m.dyed.is_none()) {
            assert!(std::ptr::eq(find(m.cube).unwrap(), m), "`{}` finds another material", m.cube);
        }
    }

    #[test]
    fn find_accepts_ids_and_full_block_names() {
        assert_eq!(find("spruce").unwrap().id, "spruce");
        assert_eq!(find("minecraft:spruce_planks").unwrap().id, "spruce");
        assert_eq!(find("bricks").unwrap().id, "brick");
        assert_eq!(find("wool").unwrap().id, "wool");
        assert!(find("white_wool").is_none(), "dyed blocks are not material aliases");
        assert!(find("unobtainium").is_none());
        assert_eq!(suggest("spuce").as_deref(), Some("`spruce`"));
    }

    #[test]
    fn spruce_resolves_per_shape_with_facing() {
        let m = find("spruce").unwrap();
        let fixed = |t| match m.produce(t, None) {
            Some((Producer::Fixed(b), None)) => b,
            other => panic!("{t}: {other:?}"),
        };
        assert_eq!(fixed(7), McBlock::new(5, 1), "planks");
        assert_eq!(fixed(44), McBlock::new(5, 1), "a wedge is a full block");
        // Ramps 28–31 (S/W/N/E high edge) → stairs facing south/west/north/east = meta 2/1/3/0.
        let metas: Vec<u8> = (28..=31).map(|t| fixed(t).meta).collect();
        assert_eq!(metas, [2, 1, 3, 0], "Classic's ramp facings");
        assert!((28..=31).all(|t| fixed(t).id == 134));
        assert_eq!(fixed(66), McBlock::new(193, 1), "lower half, facing south");
        assert_eq!(fixed(70), McBlock::new(193, 8), "upper half, hinge left");
        for t in [20, 59, 73, 75, 79] {
            assert!(m.produce(t, None).is_none(), "{t} falls through");
        }
    }

    #[test]
    fn fallbacks_borrow_stairs_or_use_the_cube() {
        let granite = find("granite").unwrap();
        let (p, fb) = granite.produce(26, None).unwrap();
        assert_eq!(p.at(0).id, 67, "cobblestone stairs");
        assert_eq!(fb, Some(ShapeFallback { material: "granite", wanted: "stairs", used: "cobblestone_stairs" }));
        let obsidian = find("obsidian").unwrap();
        let (p, fb) = obsidian.produce(26, None).unwrap();
        assert_eq!(p.at(0), McBlock::new(49, 0));
        assert_eq!(fb.unwrap().used, "cube");
        let (p, fb) = obsidian.produce(67, None).unwrap();
        assert_eq!(p.at(0), McBlock::new(64, 2), "the Classic door, facing west");
        assert_eq!(fb.unwrap().used, CLASSIC_DOOR);
        let iron = find("iron").unwrap();
        assert_eq!(iron.produce(68, None).unwrap(), (Producer::Fixed(McBlock::new(71, 3)), None));
    }

    #[test]
    fn dyed_materials_take_the_paint_or_the_pinned_colour() {
        let wool = find("wool").unwrap();
        assert_eq!(wool.produce(2, None).unwrap().0.at(19), McBlock::new(35, 14));
        assert_eq!(wool.produce(2, None).unwrap().0.at(0), McBlock::new(35, 0));
        assert_eq!(wool.produce(2, Some(11)).unwrap().0.at(19), McBlock::new(35, 11));
        let (_, fb) = wool.produce(24, None).unwrap();
        assert_eq!(fb.unwrap().used, "cube");
        let carpet = find("carpet").unwrap();
        assert_eq!(carpet.produce(2, None).unwrap().0.at(19), McBlock::new(171, 14));
        let powder = find("concrete_powder").unwrap();
        assert_eq!(powder.produce(2, None).unwrap().0.at(54), McBlock::new(252, 15));
    }
}
