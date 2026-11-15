//! Phase 6: block-map fidelity, the named mapping schema, and the legacy migration.
//!
//! The Phase 6 gate is that golden outputs move *deliberately* — so every mapping the
//! phase changed is asserted here by explicit id and metadata, not left to a hash.

#[path = "fixtures.rs"]
mod fixtures;
#[path = "golden.rs"]
mod golden;

use eden_converter::block_map::{
    legacy_mapping_from_json, mapping_from_json, CompiledMapping, McBlock, V2_SCHEMA_VERSION,
};
use eden_converter::mc112;
use eden_converter::pipeline::ConvertOptions;
use eden_converter::{convert, convert_with_report, default_mapping_json, migrate_mapping_json};
use fixtures::{ChunkSize, FixtureWorld};
use golden::read_zip_entry;
use std::collections::BTreeMap;

fn compiled() -> CompiledMapping {
    CompiledMapping::classic()
}

fn compile_json(json: &str) -> CompiledMapping {
    CompiledMapping::compile(&mapping_from_json(json).expect("mapping should parse"))
}

/// `(id, meta)` for one Eden type, unpainted.
fn unpainted(map: &CompiledMapping, block_type: u8) -> (u8, u8) {
    let b = map.lookup(block_type, 0);
    (b.id, b.meta)
}

const LEGACY_MAPPING_JSON: &str = include_str!("data/legacy-default-mapping.json");

// ── schema ───────────────────────────────────────────────────────────────────

#[test]
fn default_mapping_exports_named_block_states() {
    let json = default_mapping_json();
    assert!(
        json.contains("minecraft:stone_stairs"),
        "the exported mapping should name blocks, not number them"
    );
    assert!(
        !json.contains("\"id\":"),
        "no numeric (id, meta) pair should survive into the exported mapping"
    );
    assert!(json.contains("\"facing\":\"south\""), "stair facings should be properties");
    assert!(json.contains(&format!("\"version\":{V2_SCHEMA_VERSION}")));
}

#[test]
fn exported_mapping_round_trips() {
    let json = default_mapping_json();
    let a = compiled();
    let b = compile_json(&json);
    for t in 0..=255u8 {
        for paint in [0u8, 1, 19, 54, 200] {
            assert_eq!(
                a.lookup(t, paint),
                b.lookup(t, paint),
                "export/import changed type {t} paint {paint}"
            );
        }
    }
}

#[test]
fn every_modelled_block_state_round_trips_through_numeric() {
    for (name, id) in mc112::known_block_names() {
        for meta in 0..16u8 {
            let Some((back_name, props)) = mc112::from_numeric(McBlock::new(id, meta)) else {
                continue; // metadata this family does not use
            };
            assert_eq!(back_name, name, "id {id} meta {meta} named the wrong block");
            assert_eq!(
                mc112::to_numeric(&back_name, &props).unwrap(),
                McBlock::new(id, meta),
                "{name} {props:?} did not return to ({id}, {meta})"
            );
        }
    }
}

#[test]
fn an_unknown_block_name_is_flagged_and_skipped_not_silent() {
    // R.2 (plan §0, "broken rules: flag and skip"): before it, a typo failed the whole
    // conversion. Now the entry becomes a flagged rule, skipped, so type 2 keeps its Classic
    // block — and the report says why.
    let json = r#"{"version":2,"blocks":{"2":{"unpainted":{"name":"minecraft:unobtainium"},"painted_family":"none"}}}"#;
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .column(0, 0, |col| col.fill_band(0, 2))
        .build();
    // Via `convert_with_report`, not `convert`: the latter builds a `JsValue`, which only
    // exists on the wasm target.
    let (_zip, report) = convert_with_report(&data, Some(json), ConvertOptions::default())
        .expect("a typo'd block name must not fail the conversion");
    let d = report
        .mapping_diagnostics
        .iter()
        .find(|d| d.code == "invalid_legacy_block")
        .expect("the typo should be reported");
    assert!(d.message.contains("unobtainium"), "the diagnostic should name the block: {d:?}");
    assert_eq!(compile_json(json).lookup(2, 0), McBlock::new(1, 0), "Classic stone");
}

// ── legacy migration ─────────────────────────────────────────────────────────

#[test]
fn legacy_numeric_mapping_migrates_losslessly_for_the_v2_editor() {
    // `tests/data/legacy-default-mapping.json` is the pre-Phase-6 `default_mapping_json()`
    // output, i.e. exactly what a user's exported mapping file looks like. The pre-U editor
    // imports it as a v2 table (`migrate_mapping_json`): numbers become names, nothing else.
    let legacy: serde_json::Value = serde_json::from_str(LEGACY_MAPPING_JSON).unwrap();
    let migrated = legacy_mapping_from_json(LEGACY_MAPPING_JSON).expect("legacy mapping must load");
    let table = eden_converter::block_map::v2_table(&migrated).expect("migrated mapping must compile");
    let unpainted = |table: &[McBlock], t: u8| (table[t as usize * 256].id, table[t as usize * 256].meta);

    let entries = legacy["blocks"].as_object().unwrap();
    assert_eq!(entries.len(), 111, "the legacy fixture covers Eden types 1–111");

    for (key, entry) in entries {
        let t: u8 = key.parse().unwrap();
        let id = entry["unpainted"]["id"].as_u64().unwrap() as u8;
        let meta = entry["unpainted"]["meta"].as_u64().unwrap() as u8;
        assert_eq!(
            unpainted(&table, t),
            (id, meta),
            "type {t} converts differently after migration"
        );
        assert_eq!(
            migrated.blocks[&t].painted_family,
            entry["painted_family"].as_str().unwrap(),
            "type {t} lost its painted family"
        );
    }

    assert_eq!(migrated.version, V2_SCHEMA_VERSION);
}

#[test]
fn an_old_full_table_export_picks_up_todays_defaults() {
    // Phase 6 gave sand a painted family in the default mapping; the pre-Phase-6 file says
    // "none". Since R.2 (plan §0, Q6 — reversing the Phase 6 behaviour this test used to
    // pin) a slot equal to any shipped default is untouched, so the file migrates to no
    // rules at all and follows today's Classic.
    let mapping = mapping_from_json(LEGACY_MAPPING_JSON).unwrap();
    assert!(mapping.rules.is_empty(), "{:?}", mapping.rules.iter().map(|r| &r.json).collect::<Vec<_>>());
    let map = CompiledMapping::compile(&mapping);
    assert_eq!(map.lookup(4, 19), McBlock::new(159, 14), "painted sand is terracotta now");
    assert_eq!(
        compiled().lookup(4, 19),
        McBlock::new(159, 14),
        "the current default paints sand red terracotta"
    );
}

#[test]
fn migrate_mapping_json_rewrites_a_legacy_file_in_named_form() {
    let out = migrate_mapping_json(LEGACY_MAPPING_JSON).expect("migration should succeed");
    assert!(!out.contains("\"id\":"), "migrated output should carry no numeric pairs");
    assert!(out.contains("minecraft:stone_stairs"));
    // Idempotent: migrating an already-migrated file is a no-op.
    let twice = migrate_mapping_json(&out).unwrap();
    assert_eq!(
        legacy_mapping_from_json(&twice).unwrap().blocks.len(),
        legacy_mapping_from_json(&out).unwrap().blocks.len()
    );
}

#[test]
fn a_numeric_pair_1_12_has_no_state_for_is_flagged_and_skipped() {
    // Hand-edited mappings can name an (id, meta) 1.12 has no block state for. Until R.2 the
    // pair was written raw; now (plan §6.5) the rule is kept, flagged `invalid_legacy_block`
    // and skipped, and the type keeps its Classic block.
    // 1.12 assigns no block to id 253.
    let json = r#"{"blocks":{"2":{"unpainted":{"id":253,"meta":0},"painted_family":"none"}}}"#;
    let mapping = mapping_from_json(json).expect("an unmodelled pair must not fail the parse");
    assert_eq!(mapping.rules.len(), 1);
    assert!(mapping.rules[0].body.is_none());
    assert_eq!(mapping.diagnostics[0].code, "invalid_legacy_block");
    assert_eq!(CompiledMapping::compile(&mapping).lookup(2, 0), McBlock::new(1, 0));
    // The v2 editor's import still keeps the pair, so the user can see and fix it there.
    let v2 = legacy_mapping_from_json(json).unwrap();
    assert!(matches!(v2.blocks[&2].unpainted, eden_converter::block_map::BlockRef::Numeric(_)));
}

// ── fidelity: ramps ──────────────────────────────────────────────────────────

#[test]
fn ramp_direction_becomes_stair_facing() {
    let map = compiled();
    // 1.12 stair metadata: 0 = ascending east, 1 = west, 2 = south, 3 = north. Eden's ramp
    // direction is the high edge, which is the same convention — S/W/N/E → 2/1/3/0.
    // Verified against the format docs; still unverified visually in a running game.
    for (base, stair_id) in [(24u8, 67u8), (28, 53), (32, 114), (36, 156)] {
        assert_eq!(unpainted(&map, base), (stair_id, 2), "ramp {base} (S) should face south");
        assert_eq!(unpainted(&map, base + 1), (stair_id, 1), "ramp {} (W)", base + 1);
        assert_eq!(unpainted(&map, base + 2), (stair_id, 3), "ramp {} (N)", base + 2);
        assert_eq!(unpainted(&map, base + 3), (stair_id, 0), "ramp {} (E)", base + 3);
    }
}

#[test]
fn ramps_ignore_paint_to_keep_their_shape() {
    // 1.12 has no coloured stairs; honouring paint here would mean replacing the slope
    // with a solid cube. Deliberate — see `block_map::default_mapping`.
    let map = compiled();
    assert_eq!(map.lookup(24, 19), McBlock::new(67, 2));
}

// ── fidelity: doors ──────────────────────────────────────────────────────────

#[test]
fn doors_get_facing_and_a_real_upper_half() {
    let map = compiled();
    // 1.12 lower-half meta: facing in bits 0–1 (0 east, 1 south, 2 west, 3 north). Eden's
    // 66–69 have their closed slab on the N/E/S/W edge, so they face S/W/N/E (UX-AUDIT §4.1).
    assert_eq!(unpainted(&map, 66), (64, 1), "door 66 (slab N) should face south");
    assert_eq!(unpainted(&map, 67), (64, 2), "door 67 (slab E) should face west");
    assert_eq!(unpainted(&map, 68), (64, 3), "door 68 (slab S) should face north");
    assert_eq!(unpainted(&map, 69), (64, 0), "door 69 (slab W) should face east");
    // Upper half: bit 3 set, hinge=left is bit 0 clear.
    assert_eq!(unpainted(&map, 70), (64, 8), "door top should be an upper half, hinge left");
}

#[test]
fn door_properties_only_count_on_their_own_half() {
    let props = |pairs: &[(&str, &str)]| -> BTreeMap<String, String> {
        pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    };
    // `facing` belongs to the lower half; on an upper half it must not leak into the hinge bit.
    let upper = mc112::to_numeric(
        "minecraft:wooden_door",
        &props(&[("half", "upper"), ("facing", "south"), ("hinge", "right")]),
    )
    .unwrap();
    assert_eq!(upper, McBlock::new(64, 9));
    // And metadata 9 reads back as upper + hinge=right, not upper + facing=south.
    let (_, back) = mc112::from_numeric(McBlock::new(64, 9)).unwrap();
    assert_eq!(back, props(&[("half", "upper"), ("hinge", "right")]));
    let (_, back) = mc112::from_numeric(McBlock::new(64, 7)).unwrap();
    assert_eq!(back, props(&[("facing", "north"), ("open", "true")]));
}

#[test]
fn whole_doors_convert_and_orphan_halves_become_air() {
    use eden_converter::eden::anvil_voxel_idx;
    // Column (x, z): a whole door at x=0, a lone bottom at x=1, a lone top at x=2, and two
    // stacked bottoms at x=3 (the pre-F.4 output shape — the upper one is still an orphan).
    let data = FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .column(0, 0, |col| {
            col.set_voxel(0, 0, 0, 0, 66, 0);
            col.set_voxel(0, 0, 1, 0, 70, 0);
            col.set_voxel(0, 1, 0, 0, 67, 0);
            col.set_voxel(0, 2, 1, 0, 70, 0);
            col.set_voxel(0, 3, 0, 0, 68, 0);
            col.set_voxel(0, 3, 1, 0, 68, 0);
            col.set_voxel(0, 4, 0, 0, 2, 0); // keep the section non-empty either way
        })
        .build();

    let (zip, report) = convert_with_report(&data, None, ConvertOptions::default()).unwrap();
    let mca = read_zip_entry(&zip, "region/r.0.0.mca");
    let ids = section_block_ids(&mca);
    let at = |x: usize, y: usize| anvil_voxel_idx(x, 0, y);

    assert_eq!((ids[at(0, 0)], section_meta(&mca, at(0, 0))), (64, 1), "whole door, lower");
    assert_eq!((ids[at(0, 1)], section_meta(&mca, at(0, 1))), (64, 8), "whole door, upper");
    assert_eq!(ids[at(1, 0)], 0, "lone bottom → air");
    assert_eq!(ids[at(2, 1)], 0, "lone top → air");
    assert_eq!(ids[at(3, 0)], 0, "bottom under a bottom → air");
    assert_eq!(ids[at(3, 1)], 0, "bottom over a bottom → air");
    assert_eq!(report.orphan_door_halves, 4);
}

#[test]
fn a_door_split_by_the_region_floor_is_an_orphan() {
    use eden_converter::region::Region;
    let data = FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .column(0, 0, |col| {
            col.set_voxel(0, 0, 0, 0, 66, 0);
            col.set_voxel(0, 0, 1, 0, 70, 0);
        })
        .build();
    let options = ConvertOptions {
        region: Some(Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 1, z_max: 255 }),
        ..ConvertOptions::default()
    };
    let (_zip, report) = convert_with_report(&data, None, options).unwrap();
    assert_eq!(report.orphan_door_halves, 1, "the top's bottom half is outside the region");
}

// ── fidelity: fluids ─────────────────────────────────────────────────────────

#[test]
fn fractional_fluids_use_real_fluid_levels() {
    let map = compiled();
    // 1.12 renders a fluid at height ≈ (8 - level)/8, so ¾/½/¼ are levels 2/4/6.
    assert_eq!(unpainted(&map, 20), (9, 0), "full water");
    assert_eq!(unpainted(&map, 59), (9, 2), "water ¾");
    assert_eq!(unpainted(&map, 60), (9, 4), "water ½");
    assert_eq!(unpainted(&map, 61), (9, 6), "water ¼");
    // Before Phase 6, 62 and 63 were glowstone and only 64 was lava — so partial lava was
    // both the wrong material and the wrong one of the three.
    assert_eq!(unpainted(&map, 23), (11, 0), "full lava");
    assert_eq!(unpainted(&map, 62), (11, 2), "lava ¾");
    assert_eq!(unpainted(&map, 63), (11, 4), "lava ½");
    assert_eq!(unpainted(&map, 64), (11, 6), "lava ¼");
}

#[test]
fn lava_can_still_be_mapped_back_to_glowstone() {
    // Worlds that use lava as a light source (neon signs) want the old behaviour; the
    // mapping editor has to be able to express it.
    let json = r#"{"version":2,"blocks":{"23":{"unpainted":{"name":"minecraft:glowstone"},"painted_family":"none"}}}"#;
    let map = compile_json(json);
    assert_eq!(map.lookup(23, 0), McBlock::new(89, 0));
}

// ── fidelity: paint on natural blocks ───────────────────────────────────────

#[test]
fn painted_natural_blocks_keep_their_colour() {
    let map = compiled();
    // Paint byte 19 is Eden's pure Red → MC dye 14.
    assert_eq!(map.lookup(4, 19), McBlock::new(159, 14), "painted sand → red terracotta");
    assert_eq!(map.lookup(8, 19), McBlock::new(251, 14), "painted grass → red concrete");
    assert_eq!(map.lookup(5, 19), McBlock::new(35, 14), "painted leaves → red wool");
    assert_eq!(map.lookup(6, 19), McBlock::new(159, 14), "painted trunk → red terracotta");
    assert_eq!(map.lookup(15, 19), McBlock::new(95, 14), "painted ice → red stained glass");
    // …and unpainted ones are untouched.
    assert_eq!(unpainted(&map, 4), (12, 0));
    assert_eq!(unpainted(&map, 8), (2, 0));
    assert_eq!(unpainted(&map, 5), (18, 0));
    assert_eq!(unpainted(&map, 6), (17, 0));
    assert_eq!(unpainted(&map, 15), (79, 0));
}

// ── fidelity: the 2026-08 game update's blocks ──────────────────────────────

#[test]
fn new_format_blocks_convert_to_real_materials() {
    let map = compiled();
    // F.2: (type, 1.12 id, meta). No fluids, no gravity blocks.
    const EXPECTED: [(u8, u8, u8); 16] = [
        (112, 179, 0), (113, 159, 7), (114, 35, 9), (115, 159, 12),
        (116, 49, 0), (117, 19, 0), (118, 3, 1), (119, 2, 0),
        (120, 48, 0), (121, 251, 10), (122, 159, 1), (123, 80, 0),
        (124, 121, 0), (125, 1, 5), (126, 98, 0), (127, 168, 0),
    ];
    for (new_type, id, meta) in EXPECTED {
        assert!(map.is_known(new_type), "type {new_type} should be mapped, not unknown");
        for paint in [0u8, 19, 54] {
            assert_eq!(
                (map.lookup(new_type, paint).id, map.lookup(new_type, paint).meta),
                (id, meta),
                "type {new_type} paint {paint}"
            );
        }
    }
}

#[test]
fn a_new_format_world_produces_non_stone_blocks() {
    // Phase 6 gate: "a 112–127 fixture produces non-stone output", end to end.
    let data = FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .column(0, 0, |col| {
            for (i, block_type) in (112u8..=127).enumerate() {
                col.set_voxel(0, i, 0, 0, block_type, 0);
            }
        })
        .build();

    let zip = convert(&data, None, None).expect("conversion should succeed");
    let mca = read_zip_entry(&zip, "region/r.0.0.mca");
    let ids = section_block_ids(&mca);
    for (i, block_type) in (112u8..=127).enumerate() {
        let expected = compiled().lookup(block_type, 0).id;
        assert_eq!(
            ids[eden_converter::eden::anvil_voxel_idx(i, 0, 0)],
            expected,
            "type {block_type} should convert to {expected}"
        );
    }
    assert!(
        ids.iter().filter(|&&id| id == 1).count() < 16,
        "the new-format blocks must not all be stone any more"
    );
}

/// The first `Blocks` byte array in the first chunk of a region file.
fn section_block_ids(mca: &[u8]) -> Vec<u8> {
    section_byte_array(mca, "Blocks", 4096)
}

/// The first section's metadata nibble for `anvil_idx` in the first chunk of a region file.
fn section_meta(mca: &[u8], anvil_idx: usize) -> u8 {
    let data = section_byte_array(mca, "Data", 2048);
    (data[anvil_idx / 2] >> (4 * (anvil_idx % 2))) & 0x0F
}

/// The first byte array named `name` in the first chunk of a region file.
fn section_byte_array(mca: &[u8], name: &str, len: usize) -> Vec<u8> {
    use std::io::Read;
    let loc = u32::from_be_bytes(mca[0..4].try_into().unwrap());
    let start = (loc >> 8) as usize * 4096;
    let length = u32::from_be_bytes(mca[start..start + 4].try_into().unwrap()) as usize;
    let mut nbt = Vec::new();
    flate2::read::ZlibDecoder::new(&mca[start + 5..start + 4 + length])
        .read_to_end(&mut nbt)
        .expect("chunk payload should be zlib");
    // TAG_Byte_Array(7) + name + 4-byte length.
    let mut needle = vec![7u8];
    needle.extend_from_slice(&(name.len() as u16).to_be_bytes());
    needle.extend_from_slice(name.as_bytes());
    let pos = nbt.windows(needle.len()).position(|w| w == needle).expect("byte array");
    let data = pos + needle.len() + 4;
    nbt[data..data + len].to_vec()
}

// ── diagnostics ──────────────────────────────────────────────────────────────

#[test]
fn unmapped_types_fall_back_to_stone_and_are_counted() {
    // 0–127 are all mapped now, so an unmapped type means a world from a game version
    // newer than this converter. It still converts (to stone) — but says so.
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .column(0, 0, |col| {
            col.set_voxel(0, 0, 0, 0, 200, 0);
            col.set_voxel(0, 1, 0, 0, 200, 0);
            col.set_voxel(0, 2, 0, 0, 201, 0);
            col.set_voxel(0, 3, 0, 0, 2, 0);
        })
        .build();

    let (_zip, report) = convert_with_report(&data, None, ConvertOptions::default())
        .expect("an unmapped type must not fail the conversion");
    assert_eq!(
        report.unknown_block_types,
        vec![(200, 2), (201, 1)],
        "unknown types should be counted, most frequent first"
    );
}

#[test]
fn a_fully_mapped_world_reports_no_unknown_types() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .column(0, 0, |col| col.fill_band(0, 2))
        .build();
    let (_zip, report) = convert_with_report(&data, None, ConvertOptions::default()).unwrap();
    assert!(report.unknown_block_types.is_empty());
}

// ── properties ───────────────────────────────────────────────────────────────

#[test]
fn unknown_properties_are_ignored_but_unknown_values_are_not() {
    let mut props = BTreeMap::new();
    props.insert("waterlogged".to_string(), "true".to_string());
    assert_eq!(
        mc112::to_numeric("minecraft:stone", &props).unwrap(),
        McBlock::new(1, 0),
        "a property 1.12 does not have should be ignored, not fatal"
    );

    let mut bad = BTreeMap::new();
    bad.insert("facing".to_string(), "up".to_string());
    assert!(
        mc112::to_numeric("minecraft:stone_stairs", &bad).is_err(),
        "a facing that does not exist should be reported"
    );
}
