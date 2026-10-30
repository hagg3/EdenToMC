//! R.1: the generated 1.12 registry (`mc112_registry.rs`) and the flattened-name side of
//! `mc112` — checked against the vendored `legacy.json` it was generated from, against the
//! frozen v1/v2 vocabulary, and against the Classic default mapping.

use eden_converter::block_map::{default_mapping, CompiledMapping, McBlock};
use eden_converter::mc112::{
    self, find_block, flat_from_numeric, flat_from_numeric_explicit, flat_to_numeric,
    registry, registry_state, Shape, NAME_COLLISIONS, TAG_ATTACHMENT, TAG_DOOR, TAG_GRAVITY,
    TAG_TILE_ENTITY,
};
use std::collections::{BTreeMap, BTreeSet};

fn data_path(file: &str) -> String {
    format!("{}/tools/data/minecraft-data/{file}", env!("CARGO_MANIFEST_DIR"))
}

/// `legacy.json`'s `"id:meta" → "minecraft:name[k=v,…]"` rows, parsed.
fn legacy_rows() -> Vec<(McBlock, String, BTreeMap<String, String>)> {
    let text = std::fs::read_to_string(data_path("legacy.json")).expect("vendored legacy.json");
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["blocks"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, state)| {
            let (id, meta) = key.split_once(':').unwrap();
            let state = state.as_str().unwrap();
            let (name, props) = match state.split_once('[') {
                Some((n, rest)) => (n, rest.trim_end_matches(']')),
                None => (state, ""),
            };
            let props = props
                .split(',')
                .filter(|kv| !kv.is_empty())
                .map(|kv| {
                    let (k, v) = kv.split_once('=').unwrap();
                    (k.to_string(), v.to_string())
                })
                .collect();
            (McBlock::new(id.parse().unwrap(), meta.parse().unwrap()), name.to_string(), props)
        })
        .collect()
}

fn props(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

fn num(name: &str, pairs: &[(&str, &str)]) -> (u8, u8) {
    let b = flat_to_numeric(name, &props(pairs)).unwrap_or_else(|e| panic!("{name}: {e}"));
    (b.id, b.meta)
}

fn err_code(name: &str, pairs: &[(&str, &str)]) -> &'static str {
    flat_to_numeric(name, &props(pairs)).expect_err(name).code
}

/// The 1.13 → 1.21 renames the generator applies; each legacy.json name either survives or
/// appears here.
const RENAMED: &[(&str, &str)] = &[
    ("minecraft:sign", "minecraft:oak_sign"),
    ("minecraft:wall_sign", "minecraft:oak_wall_sign"),
    ("minecraft:grass_path", "minecraft:dirt_path"),
    ("minecraft:grass", "minecraft:short_grass"),
    ("minecraft:stone_slab", "minecraft:smooth_stone_slab"),
    ("minecraft:cauldron", "minecraft:water_cauldron"),
];

// ── the generated table against its input ──────────────────────────────────

#[test]
fn every_legacy_json_key_round_trips() {
    let rows = legacy_rows();
    assert_eq!(rows.len(), 1682, "legacy.json row count moved: regenerate and re-check");
    let mut merged = 0;
    for (block, legacy_name, legacy_props) in &rows {
        let (name, stored) = flat_from_numeric_explicit(*block)
            .unwrap_or_else(|| panic!("{block:?} ({legacy_name}) missing from the registry"));
        assert!(
            name == *legacy_name || RENAMED.contains(&(legacy_name.as_str(), name.as_str())),
            "{block:?}: {legacy_name} became {name}"
        );
        for (k, v) in &stored {
            assert_eq!(legacy_props.get(k), Some(v), "{block:?} {name}: stored {k}={v}");
        }
        // Back: the same state, at the canonical (id, meta) for it.
        let (short, short_props) = flat_from_numeric(*block).unwrap();
        let back = flat_to_numeric(&short, &short_props).unwrap();
        let back_explicit = flat_to_numeric(&name, &stored).unwrap();
        assert_eq!(back, back_explicit, "{block:?}: minimal and explicit forms disagree");
        if back != *block {
            merged += 1;
            assert_eq!(
                flat_from_numeric_explicit(back),
                Some((name.clone(), stored.clone())),
                "{block:?} → {back:?} is not the same stored state"
            );
        }
    }
    // Still/flowing fluids, leaves' check-decay bit, double slabs, … — pinned so a data
    // refresh that changes the merge set is noticed.
    assert_eq!(merged, 74, "number of legacy keys merged into a canonical twin");
}

#[test]
fn pairs_1_12_never_writes_are_absent() {
    let valid: BTreeSet<(u8, u8)> =
        legacy_rows().iter().map(|(b, _, _)| (b.id, b.meta)).collect();
    for id in 0..=255u8 {
        for meta in 0..16u8 {
            assert_eq!(
                registry_state(McBlock::new(id, meta)).is_some(),
                valid.contains(&(id, meta)),
                "({id}, {meta})"
            );
        }
    }
    assert!(registry_state(McBlock::new(1, 16)).is_none());
}

#[test]
fn registry_is_sorted_and_names_are_unique() {
    let names: Vec<&str> = registry().iter().map(|b| b.name).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(names, sorted);
    assert_eq!(names.len(), 449, "448 legacy.json names + water_cauldron");
}

/// Runs a generator script from `converter/`; skips (green) where python3 is unavailable.
fn run_tool(args: &[&str]) {
    let out = std::process::Command::new("python3")
        .arg("-I")
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output();
    match out {
        Ok(o) => assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)),
        Err(e) => eprintln!("skipping: python3 not runnable ({e})"),
    }
}

#[test]
fn generated_file_is_up_to_date() {
    run_tool(&["tools/gen_registry.py", "--check"]);
}

#[test]
fn colour_generator_self_test() {
    run_tool(&["tools/gen_colors.py", "--self-test"]);
}

// ── plan §4.1/§4.3 examples ────────────────────────────────────────────────

#[test]
fn plan_examples() {
    assert_eq!(
        flat_from_numeric(McBlock::new(159, 14)),
        Some(("minecraft:red_terracotta".into(), BTreeMap::new()))
    );
    // 64:8 is the upper half with a left hinge: hinge is stored, facing is not.
    assert_eq!(
        flat_from_numeric_explicit(McBlock::new(64, 8)),
        Some((
            "minecraft:oak_door".into(),
            props(&[("half", "upper"), ("hinge", "left"), ("powered", "false")])
        ))
    );
    // `shape` is render-only: never written back, whatever legacy.json's canonical value.
    let (name, p) = flat_from_numeric_explicit(McBlock::new(53, 0)).unwrap();
    assert_eq!(name, "minecraft:oak_stairs");
    assert_eq!(p, props(&[("facing", "east"), ("half", "bottom")]));
}

#[test]
fn unset_properties_take_the_metadata_0_value() {
    assert_eq!(num("oak_stairs", &[]), (53, 0));
    assert_eq!(num("minecraft:oak_stairs", &[("facing", "south")]), (53, 2));
    assert_eq!(num("oak_stairs", &[("facing", "south"), ("half", "top")]), (53, 6));
    assert_eq!(num("water", &[]), (9, 0), "still water, not flowing (id 8)");
    assert_eq!(num("water", &[("level", "2")]), (9, 2));
    assert_eq!(num("lava", &[("level", "6")]), (11, 6));
    assert_eq!(num("oak_slab", &[]), (126, 0), "a single bottom slab");
    assert_eq!(num("oak_slab", &[("type", "double")]), (125, 0));
    assert_eq!(num("oak_slab", &[("type", "top")]), (126, 8));
    assert_eq!(num("oak_leaves", &[]), (18, 0));
    assert_eq!(num("dead_bush", &[]), (32, 0));
    assert_eq!(num("redstone_torch", &[]), (76, 5), "the lit torch, standing");
}

#[test]
fn render_only_and_other_half_properties_are_ignored() {
    assert_eq!(
        num("oak_stairs", &[("facing", "west"), ("shape", "inner_left"), ("waterlogged", "true")]),
        (53, 1)
    );
    assert_eq!(num("oak_fence", &[("north", "true")]), (85, 0));
    assert_eq!(num("grass_block", &[("snowy", "true")]), (2, 0));
    // Lower half: hinge/powered live on the upper half in 1.12.
    assert_eq!(num("oak_door", &[("half", "lower"), ("facing", "south"), ("hinge", "left")]), (64, 1));
    assert_eq!(num("oak_door", &[("half", "upper"), ("facing", "north"), ("hinge", "right")]), (64, 9));
    // A trapdoor's `powered` mirrors `open`; 1.12 stores open only.
    assert_eq!(num("oak_trapdoor", &[("open", "true"), ("powered", "false")]), (96, 4));
}

#[test]
fn bad_values_and_unencodable_combinations_are_errors() {
    assert_eq!(err_code("oak_stairs", &[("facing", "up")]), "bad_property_value");
    assert_eq!(err_code("water", &[("level", "16")]), "bad_property_value");
    // Floor levers only point north or east in 1.12.
    assert_eq!(err_code("lever", &[("face", "floor"), ("facing", "south")]), "bad_property_value");
    assert_eq!(num("lever", &[("face", "floor"), ("facing", "east")]), (69, 5));
}

#[test]
fn unknown_and_modern_names() {
    let e = find_block("minecraft:stone_slab").unwrap_err();
    assert_eq!(e.code, "not_in_1_12");
    assert!(e.hint.unwrap().contains("smooth_stone_slab"));
    assert_eq!(find_block("stone_stairs").unwrap_err().code, "not_in_1_12");
    assert_eq!(find_block("deepslate").unwrap_err().code, "not_in_1_12");

    // `grass` is not aliased to the short-grass plant (collision): an error with a hint.
    let e = find_block("minecraft:grass").unwrap_err();
    assert_eq!(e.code, "unknown_block");
    assert!(e.hint.unwrap().contains("grass_block"));

    // A 1.12 registry name in a flattened file points at its flattened family.
    let e = find_block("minecraft:stained_hardened_clay").unwrap_err();
    assert_eq!(e.code, "unknown_block");
    assert!(e.hint.unwrap().contains("_terracotta`, … (16 in all)"));

    let e = find_block("minecraft:oak_stair").unwrap_err();
    assert_eq!(e.hint.as_deref(), Some("`minecraft:oak_stairs`"));
    assert!(find_block("minecraft:zzzz_qqqq").unwrap_err().hint.is_none());
}

#[test]
fn aliases_resolve_to_the_same_block() {
    assert_eq!(find_block("minecraft:sign").unwrap().name, "oak_sign");
    assert_eq!(find_block("wall_sign").unwrap().name, "oak_wall_sign");
    assert_eq!(find_block("grass_path").unwrap().name, "dirt_path");
    assert_eq!(num("sign", &[]), num("oak_sign", &[]));
}

#[test]
fn name_collisions_are_pinned() {
    let names: Vec<(&str, u8)> = NAME_COLLISIONS.iter().map(|(n, id, _)| (*n, *id)).collect();
    assert_eq!(
        names,
        [("grass", 2), ("stone_slab", 44), ("stone_stairs", 67), ("snow", 80), ("pumpkin", 86)]
    );
    // And they really are different blocks in the two vocabularies.
    assert_eq!(mc112::to_numeric("minecraft:snow", &BTreeMap::new()).unwrap().id, 80);
    assert_eq!(num("snow", &[]).0, 78, "flattened `snow` is the layer");
    assert_eq!(mc112::to_numeric("minecraft:grass", &BTreeMap::new()).unwrap().id, 2);
    assert_eq!(num("grass_block", &[]).0, 2);
}

// ── tags, shapes ────────────────────────────────────────────────────────────

#[test]
fn door_tag_agrees_with_is_door() {
    let tagged: BTreeSet<u8> = registry()
        .iter()
        .filter(|b| b.has_tag(TAG_DOOR))
        .flat_map(|b| b.states.iter().flat_map(|s| s.legacy.iter().map(|(id, _)| *id)))
        .collect();
    for id in 0..=255u8 {
        assert_eq!(mc112::is_door(id), tagged.contains(&id), "id {id}");
    }
}

#[test]
fn safety_tags() {
    let tag = |n: &str, t: u8| find_block(n).unwrap().has_tag(t);
    for n in ["sand", "red_sand", "gravel", "red_concrete_powder", "anvil", "dragon_egg"] {
        assert!(tag(n, TAG_GRAVITY), "{n}");
    }
    for n in ["torch", "ladder", "vine", "red_carpet", "poppy", "snow", "oak_door", "lever"] {
        assert!(tag(n, TAG_ATTACHMENT), "{n}");
    }
    for n in ["chest", "oak_sign", "red_bed", "white_banner", "furnace"] {
        assert!(tag(n, TAG_TILE_ENTITY), "{n}");
    }
    for n in ["stone", "oak_planks", "red_wool", "glass", "oak_stairs"] {
        let b = find_block(n).unwrap();
        assert_eq!(b.tags & (TAG_GRAVITY | TAG_ATTACHMENT | TAG_TILE_ENTITY), 0, "{n}");
    }
}

#[test]
fn shapes() {
    let shape = |n: &str| find_block(n).unwrap().shape;
    assert_eq!(shape("stone"), Shape::Cube);
    assert_eq!(shape("glass"), Shape::Cube);
    assert_eq!(shape("spruce_stairs"), Shape::Stairs);
    assert_eq!(shape("smooth_stone_slab"), Shape::Slab);
    assert_eq!(shape("nether_brick_fence"), Shape::Fence);
    assert_eq!(shape("cobblestone_wall"), Shape::Wall);
    assert_eq!(shape("iron_door"), Shape::Door);
    assert_eq!(shape("glass_pane"), Shape::Pane);
    assert_eq!(shape("water"), Shape::Fluid);
    assert_eq!(shape("red_carpet"), Shape::Other);
    assert_eq!(shape("oak_wall_sign"), Shape::Other);
}

// ── the frozen v1/v2 vocabulary and Classic against the registry ───────────

#[test]
fn frozen_v2_vocabulary_agrees_with_the_registry() {
    for (name, id) in mc112::known_block_names() {
        let bare = name.strip_prefix("minecraft:").unwrap();
        // The 1.12 name the registry has for this id (any state of it).
        let legacy_names: BTreeSet<&str> = registry()
            .iter()
            .filter(|b| b.states.iter().any(|s| s.legacy.iter().any(|(i, _)| *i == id)))
            .map(|b| b.legacy_name)
            .collect();
        assert!(
            legacy_names.contains(bare) || id == 0,
            "{name} is id {id}, but the registry calls id {id} {legacy_names:?}"
        );
        for meta in 0..16u8 {
            let b = McBlock::new(id, meta);
            if mc112::from_numeric(b).is_some() {
                assert!(registry_state(b).is_some(), "{name} decodes ({id}, {meta}), 1.12 has no such state");
            }
        }
    }
}

#[test]
fn every_classic_output_round_trips_through_flattened_names() {
    let compiled = CompiledMapping::compile(&default_mapping()).unwrap();
    let mut outputs = BTreeSet::new();
    for t in 0..=255u8 {
        for paint in 0..=255u8 {
            let b = compiled.lookup(t, paint);
            outputs.insert((b.id, b.meta));
        }
    }
    for (id, meta) in outputs {
        let b = McBlock::new(id, meta);
        let (name, p) = flat_from_numeric(b)
            .unwrap_or_else(|| panic!("Classic writes ({id}, {meta}), which 1.12 has no state for"));
        assert_eq!(flat_to_numeric(&name, &p).unwrap(), b, "{name} {p:?}");
    }
}

#[test]
fn classic_examples_in_flattened_names() {
    // What R.2's Classic-in-1.21-names table will say, pinned against today's numbers.
    let named = |b: McBlock| flat_from_numeric(b).unwrap();
    let compiled = CompiledMapping::compile(&default_mapping()).unwrap();
    assert_eq!(named(compiled.lookup(24, 0)).0, "minecraft:cobblestone_stairs");
    assert_eq!(named(compiled.lookup(8, 0)).0, "minecraft:grass_block");
    assert_eq!(named(compiled.lookup(123, 0)).0, "minecraft:snow_block");
    assert_eq!(named(compiled.lookup(2, 19)).0, "minecraft:red_concrete");
    assert_eq!(named(compiled.lookup(4, 18)).0, "minecraft:light_gray_terracotta");
    assert_eq!(named(compiled.lookup(16, 0)).0, "minecraft:chiseled_quartz_block");
    assert_eq!(
        named(compiled.lookup(66, 0)),
        ("minecraft:oak_door".into(), props(&[("facing", "south")]))
    );
    assert_eq!(
        named(compiled.lookup(70, 0)),
        ("minecraft:oak_door".into(), props(&[("half", "upper")]))
    );
}

#[test]
fn registry_json_shape() {
    let json: serde_json::Value = serde_json::from_str(&eden_converter::registry_json()).unwrap();
    let records = json.as_array().unwrap();
    assert_eq!(records.len(), registry().len());
    let stairs = records
        .iter()
        .find(|r| r["name"] == "minecraft:spruce_stairs")
        .unwrap();
    assert_eq!(stairs["legacy"]["id"], 134);
    assert_eq!(stairs["legacy"]["name"], "minecraft:spruce_stairs");
    assert_eq!(stairs["category"], "building");
    assert_eq!(stairs["shapes"], serde_json::json!(["stairs"]));
    assert_eq!(stairs["tags"], serde_json::json!([]));
    assert_eq!(stairs["properties"]["facing"], serde_json::json!(["east", "west", "south", "north"]));
    assert!(stairs["properties"].get("shape").is_none(), "render-only props are not offered");
    assert_eq!(stairs["rgb"].as_array().map(|c| c.len()), Some(3), "colours come from gen_colors.py");
}
