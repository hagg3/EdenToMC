//! The "what does this mapping do?" half of the WASM boundary (R.5, plan §9): per-combo
//! results with provenance, and the full explanation with a rule trace. Pure functions over
//! mapping JSON; every call recompiles (plan §0, "Re-compile per call").

use crate::block_map::{CompiledMapping, Source};
use crate::eden_blocks;
use crate::mc112::{self, McBlock};
use crate::rules::{self, mapping_from_json, Mapping};
use serde_json::{json, Value};

fn load(mapping_json: &str) -> Result<Mapping, Value> {
    if mapping_json.trim().is_empty() {
        return Ok(Mapping::classic());
    }
    mapping_from_json(mapping_json).map_err(|fatal| json!({ "error": fatal }))
}

fn source_json(mapping: &Mapping, src: Source) -> Value {
    match src {
        Source::User(i) => {
            let r = &mapping.rules[i];
            json!({ "layer": "user", "rule_index": i, "rule_id": r.id, "label": r.label })
        }
        Source::Default => json!({ "layer": "default", "rule_index": null, "rule_id": null, "label": null }),
        Source::Fallback => json!({ "layer": "fallback", "rule_index": null, "rule_id": null, "label": null }),
    }
}

fn result_json(b: McBlock) -> Value {
    let named = mc112::flat_from_numeric(b);
    let rgb = named
        .as_ref()
        .and_then(|(n, _)| mc112::find_block(n).ok())
        .and_then(|r| r.rgb());
    json!({
        "block": named.as_ref().map(|(n, _)| n),
        "properties": named.as_ref().map(|(_, p)| p),
        "legacy": { "id": b.id, "meta": b.meta },
        "rgb": rgb,
    })
}

fn fallbacks_json(c: &CompiledMapping, t: u8, p: u8) -> Value {
    json!(c.shape_fallback(t, p).into_iter().map(|f| json!({
        "material": f.material, "wanted": f.wanted, "used": f.used, "message": f.describe(),
    })).collect::<Vec<_>>())
}

/// `[[type, paint], …]` → per combo `{type, paint, result, source, fallbacks}`.
/// Returns `{"error": <diagnostic>}` when the mapping can't be read at all.
pub fn resolve_combos(mapping_json: &str, combos_json: &str) -> Value {
    let mapping = match load(mapping_json) {
        Ok(m) => m,
        Err(e) => return e,
    };
    let combos: Vec<(u8, u8)> = match serde_json::from_str(combos_json) {
        Ok(c) => c,
        Err(e) => {
            return json!({ "error": { "severity": "fatal", "code": "bad_combos", "message": format!("combos must be [[type, paint], …] with values 0–255: {e}") } })
        }
    };
    let c = CompiledMapping::compile(&mapping);
    Value::Array(
        combos
            .into_iter()
            .map(|(t, p)| {
                json!({
                    "type": t, "paint": p,
                    "result": result_json(c.lookup(t, p)),
                    "source": source_json(&mapping, c.source(t, p)),
                    "fallbacks": fallbacks_json(&c, t, p),
                })
            })
            .collect(),
    )
}

/// The plan §9.1 explanation of one combo. `trace` lists rules whose match covers the combo
/// (up to and including the winner, then any shadowed below it), plus every rule skipped for
/// an error, since a broken rule's match can't be known.
pub fn explain(mapping_json: &str, t: u8, p: u8) -> Value {
    let mapping = match load(mapping_json) {
        Ok(m) => m,
        Err(e) => return e,
    };
    let c = CompiledMapping::compile(&mapping);
    let src = c.source(t, p);
    let winner = match src {
        Source::User(i) => Some(i),
        _ => None,
    };
    let mut trace = Vec::new();
    for (i, r) in mapping.rules.iter().enumerate() {
        let outcome = match (&r.body, r.enabled) {
            (_, false) => continue,
            (None, true) => "skipped_error",
            (Some(b), true) if rules::has(&b.blocks, t) && rules::has(&b.paints, p) => {
                if Some(i) == winner {
                    "won"
                } else if winner.is_none_or(|w| i < w) {
                    // Matched, was reached, produced nothing for this type.
                    "falls_through"
                } else {
                    "shadowed"
                }
            }
            _ => continue,
        };
        trace.push(json!({ "rule_id": r.id, "rule_index": i, "outcome": outcome }));
    }
    let direction = eden_blocks::direction(t);
    json!({
        "type": t,
        "paint": p,
        "eden": {
            "name": eden_blocks::name(t),
            "shape": eden_blocks::shape(t),
            "direction": direction,
        },
        "result": result_json(c.lookup(t, p)),
        "source": source_json(&mapping, src),
        "trace": trace,
        "fallbacks": fallbacks_json(&c, t, p),
    })
}

/// Built-in presets: `[{id, label, rules}]`. Classic is the default layer, so it has no rules.
pub fn presets() -> Value {
    Value::Array(
        rules::PRESETS
            .iter()
            .map(|(id, label)| json!({ "id": id, "label": label, "rules": [] }))
            .collect(),
    )
}

/// The built-in materials with their slots.
pub fn materials() -> Value {
    serde_json::to_value(crate::materials::MATERIALS).unwrap_or(Value::Null)
}
