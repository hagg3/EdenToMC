//! Stage R.2: schema v3, the Classic layer in flattened names, the compiler, and the v1/v2 →
//! v3 migration (`working/rules-engine-plan-2026-10-30.md` §2, §3, §6, §8, §11).
//!
//! Gates pinned here: Classic compiles to exactly the last shipped v2 default over all 65,536
//! combos; every shipped default migrates to zero rules; a v2 file and its v3 migration
//! convert identically per kind of edit; the table keeps its size; compile is fast.

use eden_converter::block_map::{
    classic_entry, default_mapping, legacy_mapping_from_json, mapping_from_json, migrate_v2, v2_table,
    BlockMapping, CompiledMapping, Dyed, McBlock, Source,
};
use eden_converter::historical_defaults::HISTORICAL_DEFAULTS;
use eden_converter::rules::{Origin, Severity};
use eden_converter::{check_mapping, default_mapping_json, migrate_mapping_json};
use serde_json::{json, Value};

const POST_F: &str = include_str!("data/v2-default-mapping-postF.json");
/// Every shipped default, oldest first, with the commit it came from.
const SHIPPED: [(&str, &str); 5] = [
    ("772eeb9", include_str!("data/default-mapping-772eeb9.json")),
    ("6fd4044", include_str!("data/default-mapping-6fd4044.json")),
    ("3009127", include_str!("data/legacy-default-mapping.json")),
    ("6138ee2", include_str!("data/v2-default-mapping-phase6.json")),
    ("b267403", POST_F),
];

fn compile_json(json: &str) -> CompiledMapping {
    CompiledMapping::compile(&mapping_from_json(json).expect("mapping should parse"))
}

fn assert_same_table(v2: &[McBlock], v3: &CompiledMapping, what: &str) {
    for t in 1..=255u8 {
        for p in 0..=255u8 {
            assert_eq!(
                v3.lookup(t, p),
                v2[t as usize * 256 + p as usize],
                "{what}: type {t} paint {p} differs"
            );
        }
    }
}

fn errors(c: &CompiledMapping) -> Vec<String> {
    c.diagnostics().iter().filter(|d| d.is_error()).map(|d| d.to_string()).collect()
}

// ── Classic ─────────────────────────────────────────────────────────────────

#[test]
fn classic_equals_the_last_shipped_v2_default_over_every_combo() {
    let postf: BlockMapping = legacy_mapping_from_json(POST_F).unwrap();
    let reference = v2_table(&postf).unwrap();
    let classic = CompiledMapping::classic();
    assert_same_table(&reference, &classic, "Classic vs the post-F v2 default");
    for t in 1..=255u8 {
        assert_eq!(classic.is_known(t), t <= 127, "type {t}");
        for p in [0u8, 19, 255] {
            let want = if t <= 127 { Source::Default } else { Source::Fallback };
            assert_eq!(classic.source(t, p), want);
        }
    }
    assert!(classic.diagnostics().is_empty());
}

#[test]
fn the_hot_path_table_keeps_its_shape() {
    let c = CompiledMapping::classic();
    assert_eq!(c.table_len(), 256 * 256);
    assert_eq!(c.lookup(0, 0), McBlock::AIR);
    assert_eq!(c.lookup(0, 200), McBlock::AIR);
    assert_eq!(c.lookup(200, 7), McBlock::new(1, 0), "unknown types are stone");
}

#[test]
fn the_v2_view_of_classic_is_classic() {
    let reference = v2_table(&default_mapping()).unwrap();
    assert_same_table(&reference, &CompiledMapping::classic(), "default_mapping()");
    let m = mapping_from_json(&default_mapping_json()).unwrap();
    assert!(m.rules.is_empty(), "the editor's own default must migrate to no rules");
}

/// The migration recognises untouched slots by comparing with every shipped default, so
/// Classic itself must be the newest of them. If you changed Classic, append it to
/// `src/historical_defaults.rs` (and its JSON to `tests/data/`).
#[test]
fn classic_is_the_newest_historical_default() {
    let (_, newest) = HISTORICAL_DEFAULTS.last().unwrap();
    let mut ids = Vec::new();
    for id in 1..=255u8 {
        let Some((_, _, dyed)) = classic_entry(id) else { continue };
        ids.push(id);
        let b = CompiledMapping::classic().lookup(id, 0);
        let fam = dyed.map_or(0, |d| Dyed::ALL.iter().position(|x| *x == d).unwrap() as u8 + 1);
        let row = newest.iter().find(|r| r.0 == id).unwrap_or_else(|| panic!("id {id} missing"));
        assert_eq!(*row, (id, b.id, b.meta, fam), "id {id}");
    }
    assert_eq!(ids.len(), newest.len());
}

#[test]
fn historical_tables_match_their_fixtures() {
    assert_eq!(HISTORICAL_DEFAULTS.len(), SHIPPED.len());
    for ((commit, table), (fixture_commit, json)) in HISTORICAL_DEFAULTS.iter().zip(SHIPPED) {
        assert_eq!(*commit, fixture_commit);
        let m = legacy_mapping_from_json(json).unwrap();
        assert_eq!(m.blocks.len(), table.len(), "{commit}");
        for &(id, bid, meta, fam) in *table {
            let e = &m.blocks[&id];
            assert_eq!(e.unpainted.to_numeric().unwrap(), McBlock::new(bid, meta), "{commit} id {id}");
            let want = ["none", "concrete", "wool", "stained_glass", "terracotta"][fam as usize];
            assert_eq!(e.painted_family, want, "{commit} id {id}");
            assert!(e.paint_colors.is_empty());
        }
    }
}

// ── Migration ───────────────────────────────────────────────────────────────

#[test]
fn every_shipped_default_migrates_to_zero_rules() {
    for (commit, json) in SHIPPED {
        let m = mapping_from_json(json).unwrap_or_else(|d| panic!("{commit}: {d}"));
        assert!(m.rules.is_empty(), "{commit}: {:#?}", m.rules.iter().map(|r| &r.json).collect::<Vec<_>>());
        assert!(m.diagnostics.is_empty(), "{commit}: {:?}", m.diagnostics);
        assert!(m.migrated_from.is_some());
    }
}

/// The post-F default with `edit` applied to its `blocks`.
fn edited(edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> String {
    let mut v: Value = serde_json::from_str(POST_F).unwrap();
    edit(v["blocks"].as_object_mut().unwrap());
    v.to_string()
}

/// A v2 file and its v3 migration must convert identically, for each kind of edit.
#[test]
fn v2_and_its_v3_migration_convert_identically() {
    let cases: Vec<(&str, String, usize)> = vec![
        (
            "unpainted on a cube",
            edited(|b| b["2"]["unpainted"] = json!({"name": "minecraft:stone", "properties": {"variant": "granite"}})),
            1,
        ),
        ("painted family on a cube", edited(|b| b["3"]["painted_family"] = json!("wool")), 1),
        ("painted family removed", edited(|b| b["2"]["painted_family"] = json!("none")), 1),
        ("unknown family behaves as none", edited(|b| b["2"]["painted_family"] = json!("glass")), 1),
        (
            "per-paint overrides",
            edited(|b| {
                b["58"]["paint_colors"] = json!({
                    "24": {"name": "minecraft:stained_glass", "properties": {"color": "blue"}},
                    "33": {"name": "minecraft:stained_glass", "properties": {"color": "blue"}},
                    "19": {"id": 1, "meta": 0},
                })
            }),
            2,
        ),
        (
            "four re-blocked ramps",
            edited(|b| {
                for (id, facing) in [("28", "south"), ("29", "west"), ("30", "north"), ("31", "east")] {
                    b[id]["unpainted"] =
                        json!({"name": "minecraft:quartz_stairs", "properties": {"facing": facing}});
                }
            }),
            1,
        ),
        (
            "a ramp turned against its direction",
            edited(|b| b["24"]["unpainted"] = json!({"name": "minecraft:stone_stairs", "properties": {"facing": "north"}})),
            1,
        ),
        (
            "family-less block re-blocked (one all-paints rule)",
            edited(|b| b["9"]["unpainted"] = json!({"name": "minecraft:glowstone"})),
            1,
        ),
        (
            "painted doors (spelled out per colour)",
            edited(|b| {
                b["66"]["painted_family"] = json!("concrete");
                b["67"]["painted_family"] = json!("concrete");
            }),
            0, // checked separately below
        ),
        ("painted water", edited(|b| b["20"]["painted_family"] = json!("stained_glass")), 0),
        (
            "a numeric pair for a door",
            edited(|b| b["70"]["unpainted"] = json!({"id": 64, "meta": 9})),
            1,
        ),
        (
            "a type above 127",
            edited(|b| {
                b.insert("200".into(), json!({"unpainted": {"name": "minecraft:glass"}, "painted_family": "wool"}));
            }),
            2,
        ),
    ];
    for (what, json, want_rules) in cases {
        let v2 = v2_table(&legacy_mapping_from_json(&json).unwrap()).unwrap();
        let m = mapping_from_json(&json).unwrap();
        let rules: Vec<&Value> = m.rules.iter().map(|r| &r.json).collect();
        if want_rules > 0 {
            assert_eq!(m.rules.len(), want_rules, "{what}: {rules:#?}");
        }
        assert!(m.rules.iter().all(|r| r.origin == Origin::Imported && r.body.is_some()), "{what}: {rules:#?}");
        let c = CompiledMapping::compile(&m);
        assert!(errors(&c).is_empty(), "{what}: {:?}", errors(&c));
        assert_same_table(&v2, &c, what);
    }
}

#[test]
fn imported_rules_read_well() {
    let json = edited(|b| {
        for (id, facing) in [("28", "south"), ("29", "west"), ("30", "north"), ("31", "east")] {
            b[id]["unpainted"] = json!({"name": "minecraft:quartz_stairs", "properties": {"facing": facing}});
        }
        b["3"]["painted_family"] = json!("wool");
        b["58"]["paint_colors"] = json!({"24": {"name": "minecraft:stained_glass", "properties": {"color": "blue"}}});
    });
    let m = mapping_from_json(&json).unwrap();
    let rules: Vec<Value> = m.rules.iter().map(|r| r.json.clone()).collect();
    assert_eq!(
        rules,
        vec![
            json!({"id": "imported-58-p24", "label": "Imported: Glass (paint 24)", "origin": "imported",
                   "match": {"blocks": [58], "paints": [24]}, "output": {"block": "minecraft:blue_stained_glass"}}),
            json!({"id": "imported-3-painted", "label": "Imported: Dirt (painted)", "origin": "imported",
                   "match": {"blocks": [3], "paints": "painted"}, "output": {"material": "wool"}}),
            // The ramp facings are dropped (auto-filled per id), so the four rows merge.
            json!({"id": "imported-28", "label": "Imported: Wood Ramp S, Wood Ramp W, Wood Ramp N, +1 more",
                   "origin": "imported", "match": {"blocks": [28, 29, 30, 31]},
                   "output": {"block": "minecraft:quartz_stairs"}}),
        ]
    );
}

#[test]
fn painted_doors_spell_out_every_colour() {
    let json = edited(|b| b["66"]["painted_family"] = json!("concrete"));
    let m = mapping_from_json(&json).unwrap();
    // Eden's paints use 14 non-white dye colours (never magenta), plus a white catch-all.
    assert_eq!(m.rules.len(), 15);
    assert_eq!(m.rules[14].json["match"]["paints"], "painted");
    assert_eq!(m.rules[14].json["output"]["block"], "minecraft:white_concrete");
}

#[test]
fn a_file_missing_ids_gets_them_from_classic() {
    // v2 converted a missing id to stone; a v3 migration leaves it to Classic (plan §0, Q6).
    let json = r#"{"version": 2, "blocks": {"2": {"unpainted": {"name": "minecraft:glass"}}}}"#;
    let c = compile_json(json);
    assert_eq!(c.lookup(2, 0), McBlock::new(20, 0));
    assert_eq!(c.lookup(3, 0), McBlock::new(3, 0), "dirt, from Classic");
    assert_eq!(c.lookup(112, 0), McBlock::new(179, 0), "a pre-F file still gets 112–127");
}

#[test]
fn the_v2_editor_import_refuses_v3() {
    // Via the Rust side: `migrate_mapping_json`'s error is a `JsValue`, which only exists on
    // the wasm target. Its success path is the same function.
    assert!(migrate_mapping_json(POST_F).is_ok());
    assert!(legacy_mapping_from_json(r#"{"schema": 3, "rules": []}"#).unwrap_err().contains("schema 3"));
}

#[test]
fn migrate_v2_is_exposed_for_inspection() {
    let (rules, warnings) = migrate_v2(&default_mapping());
    assert!(rules.is_empty() && warnings.is_empty());
}

// ── Rules ───────────────────────────────────────────────────────────────────

#[test]
fn first_match_wins_and_provenance_is_recorded() {
    let c = compile_json(
        &json!({"schema": 3, "rules": [
            {"id": "windows", "match": {"blocks": [58], "paints": [24, 33]},
             "output": {"block": "minecraft:blue_stained_glass_pane"}},
            {"id": "all-glass", "match": {"blocks": [58]}, "output": {"block": "minecraft:white_stained_glass"}},
        ]})
        .to_string(),
    );
    assert_eq!(c.lookup(58, 24), McBlock::new(160, 11));
    assert_eq!(c.source(58, 24), Source::User(0));
    assert_eq!(c.lookup(58, 0), McBlock::new(95, 0));
    assert_eq!(c.source(58, 0), Source::User(1));
    assert_eq!(c.source(2, 0), Source::Default);
    assert!(c.diagnostics().is_empty(), "{:?}", c.diagnostics());
}

#[test]
fn materials_resolve_per_shape_and_fall_through() {
    let c = compile_json(
        &json!({"schema": 3, "rules": [{"id": "wool", "match": {"blocks": ["all"]}, "output": {"material": "wool"}}]})
            .to_string(),
    );
    assert_eq!(c.lookup(2, 19), McBlock::new(35, 14), "red wool");
    assert_eq!(c.lookup(2, 0), McBlock::new(35, 0), "unpainted → white");
    assert_eq!(c.lookup(24, 19), McBlock::new(35, 14), "a ramp: a full block…");
    assert_eq!(c.shape_fallback(24, 19).unwrap().wanted, "stairs", "…and the fallback recorded");
    assert_eq!(c.lookup(66, 0), McBlock::new(64, 1), "doors: wool has none, so the Classic door…");
    assert_eq!(c.shape_fallback(66, 0).unwrap().used, "oak_door", "…flagged (R.3)");
    assert_eq!(c.lookup(20, 0), McBlock::new(9, 0), "so does water");
    assert!(c.is_known(200), "`all` covers type 200");
    let info: Vec<_> = c.diagnostics().iter().filter(|d| d.severity == Severity::Info).collect();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].code, "shape_fallback");
}

#[test]
fn explicit_blocks_auto_fill_direction_and_level() {
    let c = compile_json(
        &json!({"schema": 3, "rules": [
            {"id": "spruce-ramps", "match": {"blocks": ["wood_ramps"]}, "output": {"block": "spruce_stairs"}},
            {"id": "upside-down", "match": {"blocks": ["stone_ramps"]},
             "output": {"block": "stone_brick_stairs", "properties": {"half": "top"}}},
            {"id": "spruce-doors", "match": {"blocks": ["doors"]}, "output": {"block": "spruce_door"}},
            {"id": "lava-water", "match": {"blocks": ["lava"]}, "output": {"block": "water"}},
        ]})
        .to_string(),
    );
    let classic = CompiledMapping::classic();
    for t in 28..=31u8 {
        // Same facing as Classic's oak stairs, on spruce (id 134).
        assert_eq!(c.lookup(t, 0), McBlock::new(134, classic.lookup(t, 0).meta), "ramp {t}");
    }
    assert_eq!(c.lookup(24, 0), McBlock::new(109, 2 | 4), "south, explicit top");
    for t in 66..=70u8 {
        assert_eq!(c.lookup(t, 0), McBlock::new(193, classic.lookup(t, 0).meta), "door {t}");
    }
    assert_eq!(c.lookup(63, 0), McBlock::new(9, 4), "lava ½ → water level 4");
}

#[test]
fn compile_diagnostics() {
    let c = compile_json(
        &json!({"schema": 3, "rules": [
            {"id": "a", "match": {"blocks": [2]}, "output": {"block": "glass"}},
            {"id": "shadowed", "match": {"blocks": [2], "paints": "painted"}, "output": {"block": "dirt"}},
            {"id": "empty", "match": {"blocks": [2], "orientation": ["N"]}, "output": {"block": "dirt"}},
            {"id": "portal-wool", "match": {"blocks": ["portals"]}, "output": {"material": "wool"}},
            {"id": "off", "enabled": false, "match": {"blocks": [3]}, "output": {"block": "glass"}},
            {"id": "broken", "match": {"blocks": [4]}, "output": {"block": "glas"}},
        ]})
        .to_string(),
    );
    let by_rule = |id: &str| -> Vec<&str> {
        c.diagnostics().iter().filter(|d| d.rule_id.as_deref() == Some(id)).map(|d| d.code).collect()
    };
    assert_eq!(by_rule("a"), Vec::<&str>::new());
    assert_eq!(by_rule("shadowed"), vec!["shadowed"]);
    assert_eq!(by_rule("empty"), vec!["matches_nothing"]);
    assert_eq!(by_rule("portal-wool"), vec!["falls_through"]);
    assert_eq!(by_rule("off"), Vec::<&str>::new());
    assert_eq!(by_rule("broken"), vec!["unknown_block"]);
    assert_eq!(c.lookup(3, 0), McBlock::new(3, 0), "a disabled rule is skipped");
    assert_eq!(c.lookup(4, 0), McBlock::new(12, 0), "a broken rule is skipped");
}

#[test]
fn check_mapping_normalises_and_round_trips() {
    let input = json!({"schema": 3, "rules": [
        {"id": "s", "label": "Signs", "match": {"blocks": [2]}, "output": {"block": "grass_path"}},
        {"id": "bad", "match": {"blocks": [2]}, "output": {"block": "nope"}},
    ]});
    let out = check_mapping(&input.to_string());
    let mapping = &out["mapping"];
    assert_eq!(mapping["schema"], 3);
    assert_eq!(mapping["preset"], "classic");
    // Alias resolved, prefix added; the broken rule written back verbatim.
    assert_eq!(mapping["rules"][0]["output"]["block"], "minecraft:dirt_path");
    assert_eq!(mapping["rules"][0]["label"], "Signs");
    assert_eq!(mapping["rules"][1], input["rules"][1]);
    let diags = out["diagnostics"].as_array().unwrap();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0]["code"], "unknown_block");
    assert_eq!(diags[0]["rule_id"], "bad");
    assert_eq!(diags[0]["rule_index"], 1);
    assert_eq!(diags[0]["severity"], "error");
    assert_eq!(diags[0]["path"], "output.block");
    // Idempotent.
    let again = check_mapping(&mapping.to_string());
    assert_eq!(&again["mapping"], mapping);

    let fatal = check_mapping("{nope");
    assert_eq!(fatal["mapping"], Value::Null);
    assert_eq!(fatal["diagnostics"][0]["code"], "json_syntax");
    assert_eq!(fatal["diagnostics"][0]["severity"], "fatal");

    let migrated = check_mapping(&edited(|b| b["9"]["unpainted"] = json!({"name": "minecraft:glowstone"})));
    assert_eq!(migrated["migrated_from"], 2);
    assert_eq!(migrated["mapping"]["rules"].as_array().unwrap().len(), 1);
}

/// Plan §9.3: under 10 ms for 100 rules in release. Debug builds only print.
#[test]
fn compile_is_fast() {
    let mut rules = Vec::new();
    for i in 0..100u32 {
        let rule = match i % 4 {
            0 => json!({"id": format!("r{i}"), "match": {"blocks": ["all"], "paints": [i % 55]}, "output": {"block": "glass"}}),
            1 => json!({"id": format!("r{i}"), "match": {"blocks": ["ramps"]}, "output": {"block": "spruce_stairs"}}),
            2 => json!({"id": format!("r{i}"), "match": {"blocks": ["all"]}, "output": {"material": "wool"}}),
            _ => json!({"id": format!("r{i}"), "match": {"blocks": [(i % 120) + 1], "paints": "col:red"}, "output": {"material": "concrete", "color": "red"}}),
        };
        rules.push(rule);
    }
    let json = json!({"schema": 3, "rules": rules}).to_string();
    let m = mapping_from_json(&json).unwrap();
    let t = std::time::Instant::now();
    let runs = 5;
    for _ in 0..runs {
        std::hint::black_box(CompiledMapping::compile(&m));
    }
    let each = t.elapsed() / runs;
    println!("compile, 100 rules: {each:?}");
    if !cfg!(debug_assertions) {
        assert!(each.as_millis() < 10, "compile took {each:?}");
    }
}
