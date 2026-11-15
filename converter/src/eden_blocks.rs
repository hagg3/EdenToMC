//! The Eden block table (Stage R.4): per Eden block id, its display name, its shape (what the
//! rules engine resolves outputs against), and the groups a mapping rule can name it by. Plus
//! the built-in paint selectors (rows and columns of the 6 × 9 paint grid).
//!
//! One table, read by the rules compiler (`crate::rules`) and exported to the UI
//! (`eden_blocks_json()`, `groups_json()`, `paint_selectors_json()` in `lib.rs`), so a group
//! or a name can't mean one thing in a mapping file and another on screen.
//!
//! Names are Emod's `Constants.h` (`~/emod/Classes/Constants.h`, `TYPE_*`) as the web app has
//! shown them since F.1 (`web/src/types.ts`'s `EDEN_BLOCK_NAMES`, which a test keeps in step
//! until Stage U deletes it). Direction comes from [`crate::orientation`], not from here.
//!
//! **Group ids are part of the mapping-file format** (`"blocks": ["wood_family"]`): once
//! shipped, renaming or narrowing one silently changes what users' files match. Add groups;
//! don't rename them.

use crate::orientation::{self, Dir};
use serde::Serialize;

/// The Eden shapes an output resolves against (`working/rules-engine-plan-2026-10-30.md`
/// §5.1). Everything that isn't one of the named shapes is a `Cube`, including the
/// Block-TNT "side" ids 102–105, whose in-game geometry is unconfirmed (plan §12 q1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EdenShape {
    Cube,
    Ramp,
    Wedge,
    Door,
    DoorTop,
    Portal,
    PortalTop,
    Fluid,
    Plant,
}

impl EdenShape {
    pub const ALL: [EdenShape; 9] = [
        EdenShape::Cube,
        EdenShape::Ramp,
        EdenShape::Wedge,
        EdenShape::Door,
        EdenShape::DoorTop,
        EdenShape::Portal,
        EdenShape::PortalTop,
        EdenShape::Fluid,
        EdenShape::Plant,
    ];

    /// The snake_case name used in mapping files (per-shape output overrides) and JSON.
    pub fn as_str(self) -> &'static str {
        match self {
            EdenShape::Cube => "cube",
            EdenShape::Ramp => "ramp",
            EdenShape::Wedge => "wedge",
            EdenShape::Door => "door",
            EdenShape::DoorTop => "door_top",
            EdenShape::Portal => "portal",
            EdenShape::PortalTop => "portal_top",
            EdenShape::Fluid => "fluid",
            EdenShape::Plant => "plant",
        }
    }

    pub fn parse(s: &str) -> Option<EdenShape> {
        EdenShape::ALL.into_iter().find(|sh| sh.as_str() == s)
    }
}

/// Display names for Eden ids 0–127, indexed by id.
const NAMES: [&str; 128] = [
    "Air", "Bedrock", "Stone", "Dirt", "Sand", "Leaves", "Tree Trunk", "Wood Planks", "Grass",
    "TNT", "Dark Stone", "Grass 2", "Grass 3", "Brick", "Cobblestone", "Ice", "Crystal",
    "Trampoline", "Ladder", "Cloud", "Water", "Weave", "Vine", "Lava",
    // 24–39
    "Stone Ramp S", "Stone Ramp W", "Stone Ramp N", "Stone Ramp E",
    "Wood Ramp S", "Wood Ramp W", "Wood Ramp N", "Wood Ramp E",
    "Shingle Ramp S", "Shingle Ramp W", "Shingle Ramp N", "Shingle Ramp E",
    "Ice Ramp S", "Ice Ramp W", "Ice Ramp N", "Ice Ramp E",
    // 40–55
    "Stone Corner SE", "Stone Corner SW", "Stone Corner NW", "Stone Corner NE",
    "Wood Corner SE", "Wood Corner SW", "Wood Corner NW", "Wood Corner NE",
    "Shingle Corner SE", "Shingle Corner SW", "Shingle Corner NW", "Shingle Corner NE",
    "Ice Corner SE", "Ice Corner SW", "Ice Corner NW", "Ice Corner NE",
    // 56–81
    "Shingle", "Gradient / Neon", "Glass",
    "Water (3/4)", "Water (1/2)", "Water (1/4)", "Lava (3/4)", "Lava (1/2)", "Lava (1/4)",
    "Firework", "Door S", "Door W", "Door N", "Door E", "Door Top", "Golden Cube", "Lightbox",
    "Flower", "Steel", "Portal S", "Portal W", "Portal N", "Portal E", "Portal Top", "Custom",
    "Block TNT",
    // 82–111: the Block-TNT twins (`TYPE_BT*`)
    "BT Grass", "BT Dark Stone", "BT Stone", "BT Dirt", "BT Sand", "BT TNT", "BT Wood",
    "BT Shingle", "BT Glass", "BT Gradient", "BT Tree", "BT Leaves", "BT Brick",
    "BT Cobblestone", "BT Vines", "BT Ladder", "BT Ice", "BT Crystal", "BT Trampoline",
    "BT Cloud", "BT Stone Side", "BT Wood Side", "BT Ice Side", "BT Shingle Side", "BT Fence",
    "BT Water", "BT Lava", "BT Firework", "BT Lightbox", "BT Steel",
    // 112–127: the 2026-08 game update (`TYPE_ORE_SAND` … `TYPE_ALGAE`)
    "Ore Sand", "Space Stone", "Carpet", "Snakeskin", "Obsidian", "Cheese", "Space Dirt",
    "Space Grass", "Moss", "Dark Matter", "Space Sand", "Snow", "Moonrock", "Basalt",
    "Dark Tile", "Algae",
];

/// Highest Eden id the game defines. Ids above it never occur in a known world; rules can
/// still name them (`"blocks": [200]`), and unmapped ones convert to stone and are counted.
pub const MAX_KNOWN_ID: u8 = 127;

/// The display name of an Eden block id; `None` above [`MAX_KNOWN_ID`].
pub fn name(id: u8) -> Option<&'static str> {
    NAMES.get(id as usize).copied()
}

/// A name for any id, for messages: the table's, else `Type <id>`.
pub fn display_name(id: u8) -> String {
    name(id).map(str::to_string).unwrap_or_else(|| format!("Type {id}"))
}

/// The shape of an Eden id. Ids with no table entry are cubes.
pub fn shape(id: u8) -> EdenShape {
    match id {
        24..=39 => EdenShape::Ramp,
        40..=55 => EdenShape::Wedge,
        66..=69 => EdenShape::Door,
        70 => EdenShape::DoorTop,
        75..=78 => EdenShape::Portal,
        79 => EdenShape::PortalTop,
        20 | 23 | 59..=64 | 107 | 108 => EdenShape::Fluid,
        65 | 73 | 109 => EdenShape::Plant,
        _ => EdenShape::Cube,
    }
}

/// Eden's fluid fill, as the 1.12 fluid `level` it converts to (1.12 renders a fluid at
/// height ≈ (8 − level)/8): full = 0, ¾ = 2, ½ = 4, ¼ = 6. `None` for non-fluids.
pub fn fluid_level(id: u8) -> Option<u8> {
    match id {
        20 | 23 | 107 | 108 => Some(0),
        59 | 62 => Some(2),
        60 | 63 => Some(4),
        61 | 64 => Some(6),
        _ => None,
    }
}

/// The compass direction of a directional id ([`crate::orientation`]), for `match.orientation`.
pub fn direction(id: u8) -> Option<Dir> {
    orientation::orientation(id).and_then(|o| o.direction)
}

// ── Groups ──────────────────────────────────────────────────────────────────

/// A named set of Eden ids a mapping rule can match (`"blocks": ["ramps"]`).
pub struct Group {
    pub id: &'static str,
    pub label: &'static str,
    /// Inclusive id ranges.
    ranges: &'static [(u8, u8)],
}

impl Group {
    pub fn contains(&self, id: u8) -> bool {
        self.ranges.iter().any(|&(a, b)| (a..=b).contains(&id))
    }

    /// Member ids, ascending.
    pub fn members(&self) -> Vec<u8> {
        (0..=255u8).filter(|&id| self.contains(id)).collect()
    }
}

const fn one(id: u8) -> (u8, u8) {
    (id, id)
}

/// Plan §7, checked against `Constants.h`. Families pair each base block with its ramps,
/// wedges and Block-TNT twins (`TYPE_BTSTONE`, `TYPE_BTSTONESIDE`, …).
pub static GROUPS: &[Group] = &[
    Group { id: "all", label: "All blocks", ranges: &[(1, 255)] },
    Group { id: "ramps", label: "All ramps", ranges: &[(24, 39)] },
    Group { id: "wedges", label: "All corners (wedges)", ranges: &[(40, 55)] },
    Group { id: "stone_ramps", label: "Stone ramps", ranges: &[(24, 27)] },
    Group { id: "wood_ramps", label: "Wood ramps", ranges: &[(28, 31)] },
    Group { id: "shingle_ramps", label: "Shingle ramps", ranges: &[(32, 35)] },
    Group { id: "ice_ramps", label: "Ice ramps", ranges: &[(36, 39)] },
    Group { id: "stone_wedges", label: "Stone corners", ranges: &[(40, 43)] },
    Group { id: "wood_wedges", label: "Wood corners", ranges: &[(44, 47)] },
    Group { id: "shingle_wedges", label: "Shingle corners", ranges: &[(48, 51)] },
    Group { id: "ice_wedges", label: "Ice corners", ranges: &[(52, 55)] },
    Group {
        id: "stone_family",
        label: "Stone family (block, ramps, corners, BT)",
        ranges: &[one(2), (24, 27), (40, 43), one(84), one(102)],
    },
    Group {
        id: "wood_family",
        label: "Wood family (planks, ramps, corners, BT)",
        ranges: &[one(7), (28, 31), (44, 47), one(88), one(103)],
    },
    Group {
        id: "shingle_family",
        label: "Shingle family (block, ramps, corners, BT)",
        ranges: &[(32, 35), (48, 51), one(56), one(89), one(105)],
    },
    Group {
        id: "ice_family",
        label: "Ice family (block, ramps, corners, BT)",
        ranges: &[one(15), (36, 39), (52, 55), one(98), one(104)],
    },
    Group { id: "doors", label: "Doors (incl. the top half)", ranges: &[(66, 70)] },
    Group { id: "portals", label: "Portals (incl. the top half)", ranges: &[(75, 79)] },
    Group { id: "water", label: "Water (all levels)", ranges: &[one(20), (59, 61), one(107)] },
    Group { id: "lava", label: "Lava (all levels)", ranges: &[one(23), (62, 64), one(108)] },
    Group {
        id: "fluids",
        label: "Water and lava",
        ranges: &[one(20), one(23), (59, 64), (107, 108)],
    },
    Group { id: "grass", label: "Grass (all kinds)", ranges: &[one(8), (11, 12), one(82)] },
    Group {
        id: "natural",
        label: "Natural terrain",
        // Bedrock, stone, dirt, sand, leaves, trunk, grass ×3, dark stone, ice, and the
        // Block-TNT twins of those that have one (grass, dark stone, stone, dirt, sand,
        // tree, leaves, ice).
        ranges: &[(1, 6), one(8), (10, 12), one(15), (82, 86), (92, 93), one(98)],
    },
    Group { id: "tnt", label: "TNT", ranges: &[one(9), one(81), one(87)] },
    Group { id: "block_tnt", label: "Block TNT (explosive twins)", ranges: &[(82, 111)] },
    Group { id: "new_2026", label: "2026-08 update blocks", ranges: &[(112, 127)] },
    Group {
        id: "space",
        label: "Space blocks",
        ranges: &[one(113), (118, 119), one(122), one(124)],
    },
];

/// Look a group up by id.
pub fn group(id: &str) -> Option<&'static Group> {
    GROUPS.iter().find(|g| g.id == id)
}

/// The group ids an Eden id belongs to, in table order.
pub fn groups_of(id: u8) -> Vec<&'static str> {
    GROUPS.iter().filter(|g| g.contains(id)).map(|g| g.id).collect()
}

// ── Paint selectors ─────────────────────────────────────────────────────────

/// Paint-grid rows (6 × 9): row *r* is paints `9r + 1 ..= 9r + 9`.
pub const PAINT_ROWS: [&str; 6] = ["pastel", "medium", "pure", "dark", "darker", "darkest"];
/// Paint-grid columns: column *k* is paints *k*+1, *k*+10, … *k*+46. `neutral` is the
/// White … Black column.
pub const PAINT_COLS: [&str; 9] =
    ["red", "orange", "yellow", "cyan_green", "cyan", "blue", "magenta", "pink", "neutral"];

/// The paints a single selector names, as a 256-bit set (`[u64; 4]`, bit *p* = paint byte *p*).
/// Selectors: an integer `0`–`255`, `"unpainted"` (0), `"painted"` (1–255), `"row:<r>"`,
/// `"col:<c>"`. `Err` carries a message for `bad_paint_selector`.
pub fn paint_selector(sel: &serde_json::Value) -> Result<[u64; 4], String> {
    let mut set = [0u64; 4];
    let mut add = |p: usize| set[p / 64] |= 1 << (p % 64);
    match sel {
        serde_json::Value::Number(n) => match n.as_u64() {
            Some(p) if p <= 255 => add(p as usize),
            _ => return Err(format!("paint {n} is out of range (0–255)")),
        },
        serde_json::Value::String(s) => match s.as_str() {
            "unpainted" => add(0),
            "painted" => (1..256).for_each(&mut add),
            _ => {
                if let Some(r) = s.strip_prefix("row:") {
                    let Some(row) = PAINT_ROWS.iter().position(|x| *x == r) else {
                        return Err(format!("unknown paint row `{r}` (rows: {})", PAINT_ROWS.join(", ")));
                    };
                    (row * 9 + 1..=row * 9 + 9).for_each(&mut add);
                } else if let Some(c) = s.strip_prefix("col:") {
                    let Some(col) = PAINT_COLS.iter().position(|x| *x == c) else {
                        return Err(format!(
                            "unknown paint column `{c}` (columns: {})",
                            PAINT_COLS.join(", ")
                        ));
                    };
                    (0..6).for_each(|row| add(row * 9 + col + 1));
                } else {
                    return Err(format!(
                        "unknown paint selector `{s}` (use a paint number, \"unpainted\", \"painted\", \"row:…\" or \"col:…\")"
                    ));
                }
            }
        },
        other => return Err(format!("a paint selector must be a number or a string, not {other}")),
    }
    Ok(set)
}

// ── JSON exports ────────────────────────────────────────────────────────────

/// Per Eden id 1–127: `{id, name, shape, direction, groups}`.
pub fn eden_blocks_json() -> String {
    let rows: Vec<serde_json::Value> = (1..=MAX_KNOWN_ID)
        .map(|id| {
            serde_json::json!({
                "id": id,
                "name": name(id),
                "shape": shape(id),
                "direction": direction(id),
                "groups": groups_of(id),
            })
        })
        .collect();
    serde_json::to_string(&rows).unwrap_or_default()
}

/// `[{id, label, members}]`, in table order.
pub fn groups_json() -> String {
    let rows: Vec<serde_json::Value> = GROUPS
        .iter()
        .map(|g| serde_json::json!({ "id": g.id, "label": g.label, "members": g.members() }))
        .collect();
    serde_json::to_string(&rows).unwrap_or_default()
}

/// `{rows: [{id, paints}], cols: [{id, paints}], special: [...]}`, so the paint grid (U.4)
/// uses the same selector names files do.
pub fn paint_selectors_json() -> String {
    let members = |sel: &str| -> Vec<u16> {
        let set = paint_selector(&serde_json::Value::String(sel.to_string())).unwrap_or_default();
        (0..256u16).filter(|&p| set[p as usize / 64] >> (p % 64) & 1 == 1).collect()
    };
    let named = |prefix: &str, names: &[&str]| -> Vec<serde_json::Value> {
        names
            .iter()
            .map(|n| {
                let id = format!("{prefix}:{n}");
                serde_json::json!({ "paints": members(&id), "id": id })
            })
            .collect()
    };
    serde_json::json!({
        "rows": named("row", &PAINT_ROWS),
        "cols": named("col", &PAINT_COLS),
        "special": [
            { "id": "unpainted", "paints": [0] },
            { "id": "painted", "paints": members("painted") },
        ],
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn set_members(s: [u64; 4]) -> Vec<u16> {
        (0..256u16).filter(|&p| s[p as usize / 64] >> (p % 64) & 1 == 1).collect()
    }

    #[test]
    fn every_known_id_has_a_name_and_shape() {
        for id in 1..=MAX_KNOWN_ID {
            assert!(!name(id).unwrap().is_empty(), "id {id}");
            let _ = shape(id);
        }
        assert_eq!(name(128), None);
        assert_eq!(display_name(200), "Type 200");
    }

    #[test]
    fn shapes_agree_with_the_orientation_table() {
        use crate::orientation::Shape as O;
        for o in orientation::all() {
            let want = match o.shape {
                O::Ramp => EdenShape::Ramp,
                O::Wedge => EdenShape::Wedge,
                O::Door => EdenShape::Door,
                O::DoorTop => EdenShape::DoorTop,
                O::Portal => EdenShape::Portal,
                O::PortalTop => EdenShape::PortalTop,
            };
            assert_eq!(shape(o.id), want, "id {}", o.id);
        }
        for id in (0..=255u8).filter(|&id| orientation::orientation(id).is_none()) {
            assert!(
                matches!(shape(id), EdenShape::Cube | EdenShape::Fluid | EdenShape::Plant),
                "id {id} has a directional shape but no orientation"
            );
        }
    }

    #[test]
    fn fluids_have_levels_and_nothing_else_does() {
        for id in 0..=255u8 {
            assert_eq!(shape(id) == EdenShape::Fluid, fluid_level(id).is_some(), "id {id}");
        }
    }

    #[test]
    fn group_memberships() {
        let m = |g: &str| group(g).unwrap().members();
        assert_eq!(m("all").len(), 255);
        assert_eq!(m("ramps"), (24..=39).collect::<Vec<u8>>());
        assert_eq!(m("wood_family"), vec![7, 28, 29, 30, 31, 44, 45, 46, 47, 88, 103]);
        assert_eq!(m("shingle_family"), vec![32, 33, 34, 35, 48, 49, 50, 51, 56, 89, 105]);
        assert_eq!(m("doors"), vec![66, 67, 68, 69, 70]);
        assert_eq!(m("water"), vec![20, 59, 60, 61, 107]);
        assert_eq!(m("fluids"), vec![20, 23, 59, 60, 61, 62, 63, 64, 107, 108]);
        assert_eq!(m("natural"), vec![1, 2, 3, 4, 5, 6, 8, 10, 11, 12, 15, 82, 83, 84, 85, 86, 92, 93, 98]);
        assert_eq!(m("space"), vec![113, 118, 119, 122, 124]);
        assert!(group("nope").is_none());
        // Every family member is the family's shape-mate: base, 4 ramps, 4 wedges, BT twins.
        for fam in ["stone_family", "wood_family", "shingle_family", "ice_family"] {
            let ids = m(fam);
            assert_eq!(ids.iter().filter(|&&i| shape(i) == EdenShape::Ramp).count(), 4, "{fam}");
            assert_eq!(ids.iter().filter(|&&i| shape(i) == EdenShape::Wedge).count(), 4, "{fam}");
        }
    }

    #[test]
    fn group_ids_are_unique_and_file_safe() {
        let mut ids: Vec<&str> = GROUPS.iter().map(|g| g.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), GROUPS.len());
        for id in ids {
            assert!(id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'), "{id}");
        }
    }

    #[test]
    fn paint_selectors() {
        let s = |v: serde_json::Value| set_members(paint_selector(&v).unwrap());
        assert_eq!(s(json!(0)), vec![0]);
        assert_eq!(s(json!("unpainted")), vec![0]);
        assert_eq!(s(json!("painted")).len(), 255);
        assert_eq!(s(json!("row:pastel")), (1..=9).collect::<Vec<u16>>());
        assert_eq!(s(json!("row:darkest")), (46..=54).collect::<Vec<u16>>());
        assert_eq!(s(json!("col:red")), vec![1, 10, 19, 28, 37, 46]);
        assert_eq!(s(json!("col:neutral")), vec![9, 18, 27, 36, 45, 54]);
        for bad in [json!(256), json!(-1), json!("row:bright"), json!("col:teal"), json!("all"), json!(true)] {
            assert!(paint_selector(&bad).is_err(), "{bad}");
        }
    }

    /// `web/src/types.ts`'s `EDEN_BLOCK_NAMES` is the UI's copy until Stage U moves it to
    /// `eden_blocks_json()`; the two must not drift.
    #[test]
    fn names_match_the_web_app() {
        let ts = include_str!("../../web/src/types.ts");
        let start = ts.find("EDEN_BLOCK_NAMES").expect("EDEN_BLOCK_NAMES in types.ts");
        let body = &ts[start..ts[start..].find("};").unwrap() + start];
        let mut seen = 0;
        for id in 0..=MAX_KNOWN_ID {
            let needle = format!("{id}: \"{}\"", name(id).unwrap());
            assert!(body.contains(&needle), "types.ts has no `{needle}`");
            seen += 1;
        }
        assert_eq!(seen, 128);
    }

    #[test]
    fn json_exports_parse() {
        let blocks: serde_json::Value = serde_json::from_str(&eden_blocks_json()).unwrap();
        assert_eq!(blocks.as_array().unwrap().len(), 127);
        assert_eq!(blocks[23]["shape"], "ramp");
        assert_eq!(blocks[23]["direction"], "S");
        let groups: serde_json::Value = serde_json::from_str(&groups_json()).unwrap();
        assert_eq!(groups[0]["id"], "all");
        let sel: serde_json::Value = serde_json::from_str(&paint_selectors_json()).unwrap();
        assert_eq!(sel["cols"][0]["paints"], json!([1, 10, 19, 28, 37, 46]));
    }
}
