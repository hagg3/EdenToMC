//! R.5: the WASM boundary's JSON functions, called through the Rust API.

use eden_converter::{explain_json, materials_json, presets_json, resolve_combos_json};
use serde_json::{json, Value};

fn file() -> String {
    json!({
        "schema": 3, "preset": "classic",
        "rules": [
            { "id": "portal-glass", "match": { "blocks": [75] }, "output": { "material": "spruce" } },
            { "id": "broken", "match": { "blocks": [31] }, "output": { "block": "minecraft:nope" } },
            { "id": "spruce-ramps", "match": { "blocks": [31] }, "output": { "material": "spruce" } },
            { "id": "later", "match": { "blocks": [31] }, "output": { "material": "birch" } },
        ]
    })
    .to_string()
}

fn parse(s: String) -> Value {
    serde_json::from_str(&s).unwrap()
}

#[test]
fn materials_lists_the_builtins_with_slots() {
    let m = parse(materials_json());
    let spruce = m.as_array().unwrap().iter().find(|x| x["id"] == "spruce").unwrap();
    assert_eq!(spruce["stairs"], "spruce_stairs");
    assert!(m.as_array().unwrap().len() >= 80);
}

#[test]
fn presets_lists_classic() {
    let p = parse(presets_json());
    assert_eq!(p[0]["id"], "classic");
    assert_eq!(p[0]["rules"], json!([]));
}

#[test]
fn resolve_combos_gives_result_and_source() {
    let out = parse(resolve_combos_json(&file(), "[[31,0],[2,0]]"));
    assert_eq!(out[0]["result"]["block"], "minecraft:spruce_stairs");
    assert_eq!(out[0]["source"]["layer"], "user");
    assert_eq!(out[0]["source"]["rule_id"], "spruce-ramps");
    assert_eq!(out[1]["source"]["layer"], "default");
    assert!(out[1]["result"]["legacy"]["id"].is_number());
}

#[test]
fn empty_mapping_is_classic_and_errors_are_structured() {
    let out = parse(resolve_combos_json("", "[[2,0]]"));
    assert_eq!(out[0]["source"]["layer"], "default");
    assert_eq!(parse(resolve_combos_json("{nope", "[[2,0]]"))["error"]["code"], "json_syntax");
    assert_eq!(parse(resolve_combos_json("", "oops"))["error"]["code"], "bad_combos");
    assert_eq!(parse(explain_json("{nope", 2, 0))["error"]["code"], "json_syntax");
}

#[test]
fn explain_traces_the_rules() {
    let e = parse(explain_json(&file(), 31, 19));
    assert_eq!(e["eden"]["shape"], "ramp");
    assert_eq!(e["result"]["block"], "minecraft:spruce_stairs");
    assert_eq!(e["source"]["rule_id"], "spruce-ramps");
    let outcomes: Vec<(&str, &str)> = e["trace"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["rule_id"].as_str().unwrap(), t["outcome"].as_str().unwrap()))
        .collect();
    assert_eq!(outcomes, [("broken", "skipped_error"), ("spruce-ramps", "won"), ("later", "shadowed")]);
}
