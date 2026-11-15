//! Stage R.3: materials resolved per Eden shape, and door tops following their bottoms
//! (`working/rules-engine-plan-2026-10-30.md` §5, §11).
//!
//! Gates pinned here, on the O.0 calibration world: `{"material": "spruce"}` on `wood_family`
//! gives exactly Classic's oak-stair facings on spruce stairs; doors survive a rule that names
//! only the bottoms (66–69). Classic's goldens are pinned by `conversion_tests.rs` and
//! `testers.rs`, which R.3 leaves unchanged.

mod golden;

use eden_converter::block_map::{mapping_from_json, CompiledMapping, McBlock, Severity, Source};
use eden_converter::{convert_with_report, pipeline::ConvertOptions, WorldScan};
use golden::{read_zip_entry, region_files};
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Read;

const CALIBRATION: &str = "tests/data/calibration-256z.eden";

// ── Reading the converted world back ────────────────────────────────────────

/// Just enough NBT to find each section's `Y`, `Blocks` and `Data`.
enum Tag {
    Byte(i8),
    Bytes(Vec<u8>),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    Other,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, n: usize) -> &[u8] {
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        a
    }
    fn u16(&mut self) -> usize {
        u16::from_be_bytes(self.take(2).try_into().unwrap()) as usize
    }
    fn i32(&mut self) -> i32 {
        i32::from_be_bytes(self.take(4).try_into().unwrap())
    }
    fn string(&mut self) -> String {
        let n = self.u16();
        String::from_utf8_lossy(self.take(n)).into_owned()
    }
    fn payload(&mut self, kind: u8) -> Tag {
        match kind {
            1 => Tag::Byte(self.take(1)[0] as i8),
            2 => { self.take(2); Tag::Other }
            3 => { self.take(4); Tag::Other }
            4 => { self.take(8); Tag::Other }
            5 => { self.take(4); Tag::Other }
            6 => { self.take(8); Tag::Other }
            7 => {
                let n = self.i32() as usize;
                Tag::Bytes(self.take(n).to_vec())
            }
            8 => { self.string(); Tag::Other }
            9 => {
                let inner = self.take(1)[0];
                let n = self.i32().max(0) as usize;
                Tag::List((0..n).map(|_| self.payload(inner)).collect())
            }
            10 => {
                let mut fields = Vec::new();
                loop {
                    let k = self.take(1)[0];
                    if k == 0 {
                        break;
                    }
                    let name = self.string();
                    fields.push((name, self.payload(k)));
                }
                Tag::Compound(fields)
            }
            11 => {
                let n = self.i32() as usize;
                self.take(n * 4);
                Tag::Other
            }
            12 => {
                let n = self.i32() as usize;
                self.take(n * 8);
                Tag::Other
            }
            k => panic!("unknown NBT tag {k}"),
        }
    }
}

fn field<'a>(t: &'a Tag, name: &str) -> &'a Tag {
    match t {
        Tag::Compound(f) => &f.iter().find(|(k, _)| k == name).unwrap_or_else(|| panic!("no {name}")).1,
        _ => panic!("not a compound"),
    }
}

/// Every non-air block in the converted world: `(region file, chunk slot, section Y, index)`
/// → `(id, meta)`.
type World = BTreeMap<(String, usize, i8, usize), McBlock>;

fn blocks(zip: &[u8]) -> World {
    let mut out = World::new();
    for name in region_files(zip) {
        let mca = read_zip_entry(zip, &name);
        for slot in 0..1024usize {
            let loc = u32::from_be_bytes(mca[slot * 4..slot * 4 + 4].try_into().unwrap());
            if loc == 0 {
                continue;
            }
            let start = (loc >> 8) as usize * 4096;
            let len = u32::from_be_bytes(mca[start..start + 4].try_into().unwrap()) as usize;
            let mut nbt = Vec::new();
            flate2::read::ZlibDecoder::new(&mca[start + 5..start + 4 + len]).read_to_end(&mut nbt).unwrap();
            let mut r = Reader(&nbt);
            let kind = r.take(1)[0];
            r.string();
            let root = r.payload(kind);
            let Tag::List(sections) = field(field(&root, "Level"), "Sections") else { panic!("Sections") };
            for s in sections {
                let (Tag::Byte(y), Tag::Bytes(ids), Tag::Bytes(data)) =
                    (field(s, "Y"), field(s, "Blocks"), field(s, "Data"))
                else {
                    panic!("section shape")
                };
                for (i, &id) in ids.iter().enumerate() {
                    if id != 0 {
                        let meta = (data[i / 2] >> (4 * (i % 2))) & 0x0F;
                        out.insert((name.clone(), slot, *y, i), McBlock::new(id, meta));
                    }
                }
            }
        }
    }
    out
}

fn convert(mapping: Option<serde_json::Value>) -> (World, u64) {
    let bytes = std::fs::read(CALIBRATION).unwrap();
    let json = mapping.map(|m| m.to_string());
    let (zip, report) = convert_with_report(&bytes, json.as_deref(), ConvertOptions::default()).unwrap();
    let errors: Vec<_> = report.mapping_diagnostics.iter().filter(|d| d.is_error()).collect();
    assert!(errors.is_empty(), "{errors:?}");
    (blocks(&zip), report.orphan_door_halves)
}

// ── Gates ───────────────────────────────────────────────────────────────────

#[test]
fn spruce_on_the_wood_family_keeps_classics_ramp_facings() {
    let (classic, _) = convert(None);
    let (spruce, _) = convert(Some(json!({"schema": 3, "rules": [
        {"id": "spruce", "match": {"blocks": ["wood_family"]}, "output": {"material": "spruce"}}
    ]})));
    assert_eq!(classic.keys().collect::<Vec<_>>(), spruce.keys().collect::<Vec<_>>(), "same voxels filled");

    let mut facings = BTreeMap::new();
    for (pos, c) in &classic {
        let s = spruce[pos];
        if c.id == 53 {
            assert_eq!(s, McBlock::new(134, c.meta), "oak stairs {c:?} at {pos:?}");
            *facings.entry(c.meta).or_insert(0) += 1;
        } else if *c == McBlock::new(5, 0) {
            assert_eq!(s, McBlock::new(5, 1), "oak planks → spruce planks at {pos:?}");
        } else {
            assert_eq!(s, *c, "a non-wood block changed at {pos:?}");
        }
    }
    assert_eq!(facings.len(), 4, "all four ramp facings are in the world: {facings:?}");
    assert!(!spruce.values().any(|b| b.id == 53), "no oak stairs left");
}

#[test]
fn doors_survive_a_rule_on_the_bottoms_only() {
    let (classic, orphans) = convert(None);
    assert_eq!(orphans, 0);
    let classic_doors: Vec<_> = classic.iter().filter(|(_, b)| b.id == 64).collect();
    assert_eq!(classic_doors.len(), 8, "four doors, two halves each");

    for (output, id) in [(json!({"material": "spruce"}), 193u8), (json!({"block": "iron_door"}), 71)] {
        let (world, orphans) = convert(Some(json!({"schema": 3, "rules": [
            {"id": "bottoms", "match": {"blocks": [66, 67, 68, 69]}, "output": output}
        ]})));
        assert_eq!(orphans, 0, "{output}: every door keeps both halves");
        for (pos, c) in &classic_doors {
            assert_eq!(world[pos], McBlock::new(id, c.meta), "{output}: the top follows the bottom at {pos:?}");
        }
        assert!(!world.values().any(|b| b.id == 64), "{output}: no oak door left");
    }
}

#[test]
fn a_top_over_no_door_is_still_an_orphan() {
    // Doors' bottoms become stone: every top loses its partner, as before R.3.
    let (world, orphans) = convert(Some(json!({"schema": 3, "rules": [
        {"id": "no-bottoms", "match": {"blocks": [66, 67, 68, 69]}, "output": {"block": "stone"}}
    ]})));
    assert_eq!(orphans, 4);
    assert!(!world.values().any(|b| matches!(b.id, 64 | 71 | 193..=197)));
}

#[test]
fn the_inspector_shows_the_top_following_the_bottom() {
    let bytes = std::fs::read(CALIBRATION).unwrap();
    let scan = WorldScan::new(&bytes, 1 << 20).unwrap();
    let m = mapping_from_json(
        &json!({"schema": 3, "rules": [
            {"id": "bottoms", "match": {"blocks": [66, 67, 68, 69]}, "output": {"material": "spruce"}}
        ]})
        .to_string(),
    )
    .unwrap();
    // Door 66 at local (2, 10): lower half z=65, upper half (70) z=66 (inspect_tests.rs).
    let col = scan.inspect(&bytes, 4096 * 16 + 2, 4096 * 16 + 10, &CompiledMapping::compile(&m)).unwrap();
    let names: Vec<String> = col.runs[..2].iter().map(|r| format!("{:?}", r.mc)).collect();
    assert!(names.iter().all(|n| n.contains("spruce_door")), "{names:?}");
    assert!(col.runs[..2].iter().all(|r| r.note.is_none()));
}

// ── Compile-time behaviour ──────────────────────────────────────────────────

fn compile(rules: serde_json::Value) -> CompiledMapping {
    CompiledMapping::compile(&mapping_from_json(&json!({"schema": 3, "rules": rules}).to_string()).unwrap())
}

#[test]
fn fallbacks_are_recorded_per_combo_and_summarised_per_rule() {
    let c = compile(json!([
        {"id": "granite", "match": {"blocks": ["stone_family"]}, "output": {"material": "granite"}},
        {"id": "glass-doors", "match": {"blocks": ["doors"]}, "output": {"material": "glass"}},
    ]));
    assert_eq!(c.lookup(2, 0), McBlock::new(1, 1), "granite");
    assert_eq!(c.lookup(24, 0), McBlock::new(67, 2), "stone ramp S → cobblestone stairs facing south");
    let fb = c.shape_fallback(24, 0).unwrap();
    assert_eq!((fb.material, fb.wanted, fb.used), ("granite", "stairs", "cobblestone_stairs"));
    assert_eq!(c.lookup(40, 0), McBlock::new(1, 1), "a wedge is a full block, no fallback");
    assert!(c.shape_fallback(40, 0).is_none());
    assert_eq!(c.lookup(66, 0), McBlock::new(64, 1), "glass has no door → the Classic door");
    assert_eq!(c.source(66, 0), Source::User(1));
    assert_eq!(c.shape_fallback(70, 3).unwrap().used, "oak_door");

    let info: Vec<_> = c.diagnostics().iter().filter(|d| d.severity == Severity::Info).collect();
    assert_eq!(info.len(), 2, "one summary per rule: {info:?}");
    assert_eq!(info[0].code, "shape_fallback");
    assert!(info[0].message.contains("cobblestone_stairs") && info[0].message.contains("1024 combinations"), "{}", info[0].message);
    assert!(info[1].message.contains("oak_door"), "{}", info[1].message);
}

#[test]
fn materials_fall_through_where_they_have_no_shape() {
    let c = compile(json!([
        {"id": "everything-brick", "output": {"material": "bricks"}},
    ]));
    assert_eq!(c.lookup(2, 5), McBlock::new(45, 0));
    assert_eq!(c.lookup(32, 0), McBlock::new(108, 2), "brick stairs, facing south");
    for t in [20, 23, 60, 73, 75, 79] {
        assert_eq!(c.source(t, 0), Source::Default, "type {t} falls through to Classic");
    }
    let m = mapping_from_json(&json!({"schema": 3, "rules": [
        {"id": "b", "output": {"material": "minecraft:bricks"}}
    ]}).to_string()).unwrap();
    assert_eq!(m.to_json()["rules"][0]["output"]["material"], "brick", "written back by id");
}

#[test]
fn per_shape_overrides_beat_the_material() {
    let c = compile(json!([
        {"id": "x", "match": {"blocks": ["ramps", 2]},
         "output": {"material": "obsidian", "ramp": {"block": "stone_brick_stairs"}}},
    ]));
    assert_eq!(c.lookup(2, 0), McBlock::new(49, 0));
    assert_eq!(c.lookup(27, 0), McBlock::new(109, 0), "override, facing east auto-filled");
    assert!(c.shape_fallback(27, 0).is_none());
}

#[test]
fn material_errors_flag_and_skip() {
    for (output, code) in [
        (json!({"material": "spruse"}), "unknown_material"),
        (json!({"material": "spruce", "color": "red"}), "color_on_undyed"),
        (json!({"material": "wool", "color": "teal"}), "bad_field"),
    ] {
        let m = mapping_from_json(&json!({"schema": 3, "rules": [{"id": "x", "output": output}]}).to_string()).unwrap();
        assert!(m.rules[0].body.is_none(), "{output}");
        assert_eq!(m.diagnostics[0].code, code, "{output}");
    }
    let m = mapping_from_json(&json!({"schema": 3, "rules": [{"id": "x", "output": {"material": "spruse"}}]}).to_string()).unwrap();
    assert_eq!(m.diagnostics[0].hint.as_deref(), Some("`spruce`"));
}
