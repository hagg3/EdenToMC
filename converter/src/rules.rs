//! Mapping schema v3 (Stage R.2): rules, parsing, normalisation and diagnostics.
//!
//! A v3 mapping file is a preset name plus an ordered list of rules. Each `(Eden block type,
//! paint)` combo is resolved at compile time by walking the layers top-down — **user rules →
//! preset → Classic defaults → stone fallback** — and the first rule that matches the combo
//! *and can produce an output for it* wins (`working/rules-engine-plan-2026-10-30.md` §2–3).
//! The walk itself is [`crate::block_map::CompiledMapping::compile`]; this module turns JSON
//! into checked [`Rule`]s and records every problem as a [`Diagnostic`].
//!
//! **Flag and skip** (plan §0): only unreadable JSON and a schema newer than 3 refuse a file.
//! A rule with an error is kept (and written back out unchanged), marked, and skipped, so the
//! rules below it and the defaults still apply.
//!
//! **Namespaces by schema, never by name** (plan §4.2): a v3 file names blocks in flattened
//! (1.21) names only. Files without `"schema": 3` are the v1/v2 per-id tables, read in 1.12
//! names and migrated to v3 by [`crate::block_map::migrate_v2`].

use crate::block_map::{dyed_block, paint_to_mc_color, Dyed, FLAT_DYE_COLORS};
use crate::materials::{self, Material};
use crate::eden_blocks::{self, EdenShape};
use crate::mc112::{self, McBlock, RegBlock, StateError, TAG_TILE_ENTITY};
use crate::orientation::Dir;
use serde::Serialize;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashSet};

/// The schema number v3 files carry in `"schema"`.
pub const SCHEMA: u64 = 3;

/// Built-in presets, `(id, label)`. Classic adds no rules: it *is* the default layer.
/// Natural / Greybox / Colour-matched are U.6 and C.3.
pub const PRESETS: &[(&str, &str)] = &[("classic", "Classic")];

// ── Diagnostics ─────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The file is refused (`json_syntax`, `unknown_schema`, `not_a_mapping`).
    Fatal,
    /// The rule is skipped.
    Error,
    /// Something was ignored or is probably not what the author meant; nothing skipped.
    Warning,
    Info,
}

/// One problem with a mapping (plan §8). The UI keys on `code` and `path`; `message` is
/// English for people.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    /// `None` for file-level problems.
    pub rule_id: Option<String>,
    pub rule_index: Option<usize>,
    /// Where in the rule (or file) the problem is: `output.block`, `match.paints[1]`, `preset`.
    pub path: String,
    pub message: String,
    /// "did you mean …" text, without that prefix.
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn file(severity: Severity, code: &'static str, path: &str, message: impl Into<String>) -> Self {
        Diagnostic {
            severity,
            code,
            rule_id: None,
            rule_index: None,
            path: path.to_string(),
            message: message.into(),
            hint: None,
        }
    }

    pub fn is_error(&self) -> bool {
        matches!(self.severity, Severity::Fatal | Severity::Error)
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(id) = &self.rule_id {
            write!(f, "rule `{id}`: ")?;
        }
        f.write_str(&self.message)?;
        if let Some(h) = &self.hint {
            write!(f, " (did you mean {h}?)")?;
        }
        Ok(())
    }
}

// ── Bit sets over 0–255 (Eden ids, paint bytes) ─────────────────────────────

pub type Bits = [u64; 4];
pub const ALL_BITS: Bits = [u64::MAX; 4];

#[inline]
pub fn has(b: &Bits, i: u8) -> bool {
    b[i as usize / 64] >> (i % 64) & 1 == 1
}

#[inline]
pub fn set_bit(b: &mut Bits, i: u8) {
    b[i as usize / 64] |= 1 << (i % 64);
}

pub fn count(b: &Bits) -> u32 {
    b.iter().map(|w| w.count_ones()).sum()
}

/// Calls `f` for every member, ascending.
pub fn for_each_bit(b: &Bits, mut f: impl FnMut(u8)) {
    for (wi, &word) in b.iter().enumerate() {
        let mut w = word;
        while w != 0 {
            let bit = w.trailing_zeros();
            f((wi as u32 * 64 + bit) as u8);
            w &= w - 1;
        }
    }
}

fn union(a: &mut Bits, b: &Bits) {
    for i in 0..4 {
        a[i] |= b[i];
    }
}

// ── Rules ───────────────────────────────────────────────────────────────────

/// Who made a rule. `Imported` = written by the v1/v2 migration; a UI badge only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    User,
    Imported,
}

/// An explicit block output: a registry block, the properties the rule set, and the state
/// they resolve to with nothing auto-filled.
#[derive(Clone, Debug)]
pub struct BlockOut {
    pub block: &'static RegBlock,
    pub properties: BTreeMap<String, String>,
    base: McBlock,
}

impl BlockOut {
    /// Resolve a flattened name + properties (plan §3.4). An `Err` is the property-level
    /// problem `flat_to_numeric` found; property *warnings* are the caller's business.
    pub fn new(name: &str, properties: BTreeMap<String, String>) -> Result<BlockOut, StateError> {
        let block = mc112::find_block(name)?;
        let base = mc112::flat_to_numeric(block.name, &properties)?;
        Ok(BlockOut { block, properties, base })
    }

    /// The state with only the rule's own properties (nothing auto-filled).
    pub fn base(&self) -> McBlock {
        self.base
    }

    /// The canonical `minecraft:` name.
    pub fn name(&self) -> String {
        format!("minecraft:{}", self.block.name)
    }

    /// The state for Eden id `eden_id`: any `facing`/`half`/`hinge` (directional ids) or
    /// fluid `level` the rule left unset is filled from the Eden shape, where this block can
    /// store that value. Explicit properties always win (plan §0, "Directional auto-fill").
    pub fn resolve(&self, eden_id: u8) -> McBlock {
        let fill = autofill(eden_id, self.block);
        if fill.iter().all(|(k, _)| self.properties.contains_key(*k)) {
            return self.base;
        }
        let mut props = self.properties.clone();
        for (k, v) in fill {
            props.entry(k.to_string()).or_insert_with(|| v.to_string());
        }
        mc112::flat_to_numeric(self.block.name, &props).unwrap_or(self.base)
    }
}

/// The properties an explicit block on Eden id `id` gets filled in (plan §5.1), restricted to
/// those `block` can store with that value. Ramps: stair `facing` = the high edge, `half =
/// bottom`. Doors: `half = lower` and `facing` S/W/N/E (F.4; Classic's door facings); the
/// top: `half = upper`, `hinge = left`. Portals: `facing` N/E/S/W (audit §4.1, inferred, not
/// yet seen in game). Water and lava: `level` 0/2/4/6 from Eden's full/¾/½/¼ fluids.
pub fn autofill(id: u8, block: &RegBlock) -> Vec<(&'static str, &'static str)> {
    const CARDINAL: [&str; 4] = ["south", "west", "north", "east"];
    let mut fill: Vec<(&'static str, &'static str)> = match eden_blocks::shape(id) {
        EdenShape::Ramp => {
            let facing = match eden_blocks::direction(id) {
                Some(Dir::S) => "south",
                Some(Dir::W) => "west",
                Some(Dir::N) => "north",
                Some(Dir::E) => "east",
                _ => return Vec::new(),
            };
            vec![("facing", facing), ("half", "bottom")]
        }
        EdenShape::Door => vec![("half", "lower"), ("facing", CARDINAL[(id - 66) as usize])],
        EdenShape::DoorTop => vec![("half", "upper"), ("hinge", "left")],
        EdenShape::Portal => {
            vec![("facing", ["north", "east", "south", "west"][(id - 75) as usize])]
        }
        EdenShape::Fluid if matches!(block.name, "water" | "lava") => {
            const LEVELS: [&str; 7] = ["0", "1", "2", "3", "4", "5", "6"];
            match eden_blocks::fluid_level(id) {
                Some(l) => vec![("level", LEVELS[l as usize])],
                None => Vec::new(),
            }
        }
        _ => Vec::new(),
    };
    fill.retain(|(k, v)| block.values(k).is_some_and(|vals| vals.contains(v)));
    fill
}

/// What a rule produces.
#[derive(Clone, Debug)]
pub enum Output {
    Block(BlockOut),
    /// A built-in material ([`crate::materials`]), resolved per Eden shape. `color` pins a
    /// dyed material's colour (otherwise it comes from the voxel's paint); `overrides` are
    /// per-Eden-shape explicit blocks, which win over the material's own slots.
    Material { material: &'static Material, color: Option<u8>, overrides: Vec<(EdenShape, BlockOut)> },
}

/// A fallback a material took for a shape it has no slot for (plan §5.3): `granite` wanted
/// `stairs` and used `cobblestone_stairs`. `used` is the flattened block borrowed, or `"cube"`
/// for the material's own full block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct ShapeFallback {
    pub material: &'static str,
    pub wanted: &'static str,
    pub used: &'static str,
}

impl ShapeFallback {
    /// "granite has no stairs → minecraft:cobblestone_stairs".
    pub fn describe(&self) -> String {
        let used = match self.used {
            "cube" => "its full block".to_string(),
            b => format!("`minecraft:{b}`"),
        };
        format!("`{}` has no {} → {used}", self.material, self.wanted)
    }
}

/// How a rule fills the combos of one Eden type it wins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Producer {
    Fixed(McBlock),
    /// Colour from the voxel's paint.
    Dyed(Dyed),
}

impl Producer {
    #[inline]
    pub fn at(self, paint: u8) -> McBlock {
        match self {
            Producer::Fixed(b) => b,
            Producer::Dyed(d) => dyed_block(d, paint_to_mc_color(paint)),
        }
    }
}

impl Output {
    /// The producer for Eden id `t`, or `None` if this output has no shape for it — the rule
    /// then **falls through** to the next one (plan §2.1).
    pub fn for_type(&self, t: u8) -> Option<(Producer, Option<ShapeFallback>)> {
        match self {
            Output::Block(b) => Some((Producer::Fixed(b.resolve(t)), None)),
            Output::Material { material, color, overrides } => {
                let shape = eden_blocks::shape(t);
                if let Some((_, b)) = overrides.iter().find(|(s, _)| *s == shape) {
                    return Some((Producer::Fixed(b.resolve(t)), None));
                }
                material.produce(t, *color)
            }
        }
    }
}

/// The checked part of a rule. Present only when the rule had no errors.
#[derive(Clone, Debug)]
pub struct RuleBody {
    /// Eden ids the rule matches, after `blocks` and `orientation`.
    pub blocks: Bits,
    /// Paint bytes it matches.
    pub paints: Bits,
    pub output: Output,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub id: Option<String>,
    pub label: Option<String>,
    pub enabled: bool,
    pub origin: Origin,
    /// The rule as it should be written back: the input, with block names canonicalised
    /// (`minecraft:` prefix, 1.13 aliases resolved). A rule with errors is kept verbatim.
    pub json: Value,
    /// `None` = the rule has an error and is skipped (flag + skip).
    pub body: Option<RuleBody>,
}

impl Rule {
    /// Whether the compiler uses this rule.
    pub fn active(&self) -> bool {
        self.enabled && self.body.is_some()
    }
}

/// A parsed mapping: the user layer (preset + rules) and what parsing found wrong with it.
#[derive(Clone, Debug)]
pub struct Mapping {
    pub preset: String,
    pub rules: Vec<Rule>,
    pub diagnostics: Vec<Diagnostic>,
    /// `Some(1 | 2)` when the file was a v1/v2 per-id table migrated on load.
    pub migrated_from: Option<u32>,
}

impl Mapping {
    /// Classic with no rules: what every conversion without a mapping file uses.
    pub fn classic() -> Mapping {
        Mapping { preset: "classic".into(), rules: Vec::new(), diagnostics: Vec::new(), migrated_from: None }
    }

    /// The file this mapping exports as: v3, user layer only (plan §0, "Export").
    pub fn to_json(&self) -> Value {
        json!({
            "schema": SCHEMA,
            "preset": self.preset,
            "rules": self.rules.iter().map(|r| r.json.clone()).collect::<Vec<_>>(),
        })
    }
}

// ── Parsing ─────────────────────────────────────────────────────────────────

/// Parse any mapping file: v3 directly, v1/v2 through the migration. `Err` is the one fatal
/// diagnostic that refused the file (boxed: it's rare, and `Mapping` is the hot result).
pub fn mapping_from_json(json: &str) -> Result<Mapping, Box<Diagnostic>> {
    let value: Value = serde_json::from_str(json).map_err(|e| {
        Box::new(Diagnostic::file(
            Severity::Fatal,
            "json_syntax",
            "",
            format!("not valid JSON (line {}, column {}): {e}", e.line(), e.column()),
        ))
    })?;
    if !value.is_object() {
        return Err(not_a_mapping("the file is not a JSON object"));
    }
    match value.get("schema") {
        None => crate::block_map::mapping_from_legacy_value(value),
        Some(s) => match s.as_u64() {
            Some(SCHEMA) => parse_v3(&value),
            Some(1 | 2) => crate::block_map::mapping_from_legacy_value(value),
            Some(n) if n > SCHEMA => Err(Box::new(Diagnostic::file(
                Severity::Fatal,
                "unknown_schema",
                "schema",
                format!("this mapping uses schema {n}, made by a newer EdenToMC; this version reads up to {SCHEMA}"),
            ))),
            _ => Err(not_a_mapping(&format!("`schema` must be 3, not {s}"))),
        },
    }
}

pub(crate) fn not_a_mapping(why: &str) -> Box<Diagnostic> {
    Box::new(Diagnostic::file(Severity::Fatal, "not_a_mapping", "", format!("not an EdenToMC mapping file: {why}")))
}

/// Parse a v3 mapping object.
pub fn parse_v3(value: &Value) -> Result<Mapping, Box<Diagnostic>> {
    let obj = value.as_object().ok_or_else(|| not_a_mapping("the file is not a JSON object"))?;
    let mut diagnostics = Vec::new();
    for key in obj.keys() {
        if !matches!(key.as_str(), "schema" | "preset" | "rules") {
            diagnostics.push(Diagnostic::file(
                Severity::Warning,
                "unknown_key",
                key,
                format!("unknown field `{key}`, ignored"),
            ));
        }
    }
    let preset = match obj.get("preset") {
        None => "classic".to_string(),
        Some(Value::String(p)) if PRESETS.iter().any(|(id, _)| id == p) => p.clone(),
        Some(p) => {
            diagnostics.push(Diagnostic::file(
                Severity::Warning,
                "unknown_preset",
                "preset",
                format!("unknown preset {p}; using Classic"),
            ));
            "classic".to_string()
        }
    };
    let raw_rules: &[Value] = match obj.get("rules") {
        None => &[],
        Some(Value::Array(a)) => a,
        Some(_) => return Err(not_a_mapping("`rules` must be a list")),
    };

    let mut rules = Vec::with_capacity(raw_rules.len());
    let mut seen_ids = HashSet::new();
    for (index, raw) in raw_rules.iter().enumerate() {
        let mut ctx = RuleCtx { index, id: None, diags: Vec::new(), failed: false };
        let mut rule = parse_rule(&mut ctx, raw);
        if let Some(id) = &rule.id {
            if !seen_ids.insert(id.clone()) {
                ctx.error("duplicate_id", "id", format!("another rule above already has the id `{id}`"), None);
            }
        }
        if ctx.failed {
            rule.body = None;
            rule.json = raw.clone();
        }
        diagnostics.extend(ctx.diags);
        rules.push(rule);
    }
    Ok(Mapping { preset, rules, diagnostics, migrated_from: None })
}

struct RuleCtx {
    index: usize,
    id: Option<String>,
    diags: Vec<Diagnostic>,
    /// Set by any error: the rule is skipped.
    failed: bool,
}

impl RuleCtx {
    fn push(&mut self, severity: Severity, code: &'static str, path: &str, message: String, hint: Option<String>) {
        if severity == Severity::Error {
            self.failed = true;
        }
        self.diags.push(Diagnostic {
            severity,
            code,
            rule_id: self.id.clone(),
            rule_index: Some(self.index),
            path: path.to_string(),
            message,
            hint,
        });
    }

    fn error(&mut self, code: &'static str, path: &str, message: String, hint: Option<String>) {
        self.push(Severity::Error, code, path, message, hint);
    }

    fn warn(&mut self, code: &'static str, path: &str, message: String) {
        self.push(Severity::Warning, code, path, message, None);
    }

    fn state_error(&mut self, path: &str, e: StateError) {
        self.error(e.code, path, e.message, e.hint);
    }
}

fn is_valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

fn parse_rule(ctx: &mut RuleCtx, raw: &Value) -> Rule {
    let mut rule = Rule {
        id: None,
        label: None,
        enabled: true,
        origin: Origin::User,
        json: raw.clone(),
        body: None,
    };
    let Some(obj) = raw.as_object() else {
        ctx.error("bad_field", "", format!("a rule must be a JSON object, not {raw}"), None);
        return rule;
    };

    // The id first, so every later diagnostic carries it.
    match obj.get("id") {
        Some(Value::String(id)) if is_valid_id(id) => {
            rule.id = Some(id.clone());
            ctx.id = Some(id.clone());
        }
        Some(other) => ctx.error(
            "bad_field",
            "id",
            format!("a rule id must be 1–40 characters of a–z, 0–9, `_` and `-`, not {other}"),
            None,
        ),
        None => ctx.error("missing_id", "id", "this rule has no `id`".into(), None),
    }
    for (key, v) in obj {
        match key.as_str() {
            "id" | "match" | "output" => {}
            "label" => match v {
                Value::String(s) => rule.label = Some(s.clone()),
                _ => ctx.warn("bad_field", "label", format!("`label` should be a string, not {v}; ignored")),
            },
            "enabled" => match v {
                Value::Bool(b) => rule.enabled = *b,
                _ => ctx.error("bad_field", "enabled", format!("`enabled` must be true or false, not {v}"), None),
            },
            "origin" => match v.as_str() {
                Some("user") => rule.origin = Origin::User,
                Some("imported") => rule.origin = Origin::Imported,
                _ => ctx.warn("bad_field", "origin", format!("`origin` should be \"user\" or \"imported\", not {v}; ignored")),
            },
            _ => ctx.warn("unknown_key", key, format!("unknown field `{key}`, ignored")),
        }
    }

    let blocks_paints = parse_match(ctx, obj.get("match"));
    let output = match obj.get("output") {
        Some(o) => parse_output(ctx, o),
        None => {
            ctx.error("bad_output", "output", "this rule has no `output`".into(), None);
            None
        }
    };
    if let (Some((blocks, paints)), Some((output, normalised))) = (blocks_paints, output) {
        if let Some(o) = rule.json.as_object_mut() {
            o.insert("output".into(), normalised);
        }
        rule.body = Some(RuleBody { blocks, paints, output });
    }
    rule
}

fn parse_match(ctx: &mut RuleCtx, m: Option<&Value>) -> Option<(Bits, Bits)> {
    let empty = Map::new();
    let obj = match m {
        None => &empty,
        Some(Value::Object(o)) => o,
        Some(other) => {
            ctx.error("bad_field", "match", format!("`match` must be an object, not {other}"), None);
            return None;
        }
    };
    let errors_before = ctx.failed;
    ctx.failed = false;

    for key in obj.keys() {
        if !matches!(key.as_str(), "blocks" | "paints" | "orientation") {
            ctx.error(
                "unknown_match_key",
                &format!("match.{key}"),
                format!("`match.{key}` isn't a match field (blocks, paints, orientation); the rule is skipped so it can't match more than meant"),
                None,
            );
        }
    }

    // blocks
    let mut blocks = [0u64; 4];
    match obj.get("blocks") {
        None => {
            blocks = ALL_BITS;
            blocks[0] &= !1; // type 0 is always air
        }
        Some(v) => {
            for (i, item) in list_items(v).iter().enumerate() {
                let path = format!("match.blocks[{i}]");
                match item {
                    Value::Number(n) => match n.as_u64() {
                        Some(id) if (1..=255).contains(&id) => set_bit(&mut blocks, id as u8),
                        _ => ctx.error("bad_block_id", &path, format!("{n} is not an Eden block id (1–255)"), None),
                    },
                    Value::String(g) => match eden_blocks::group(g) {
                        Some(group) => {
                            for id in group.members() {
                                set_bit(&mut blocks, id);
                            }
                        }
                        None => {
                            let hint = eden_blocks::GROUPS
                                .iter()
                                .map(|gr| (mc112::edit_distance(g, gr.id), gr.id))
                                .filter(|(d, _)| *d <= (g.len() / 3).max(2))
                                .min()
                                .map(|(_, id)| format!("`{id}`"));
                            ctx.error("unknown_group", &path, format!("there is no block group `{g}`"), hint);
                        }
                    },
                    other => ctx.error(
                        "bad_block_id",
                        &path,
                        format!("a block must be an Eden id or a group name, not {other}"),
                        None,
                    ),
                }
            }
        }
    }

    // paints
    let paints = match obj.get("paints") {
        None => ALL_BITS,
        Some(v) => {
            let mut paints = [0u64; 4];
            let single = !v.is_array();
            for (i, item) in list_items(v).iter().enumerate() {
                let path = if single { "match.paints".to_string() } else { format!("match.paints[{i}]") };
                match eden_blocks::paint_selector(item) {
                    Ok(s) => union(&mut paints, &s),
                    Err(e) => ctx.error("bad_paint_selector", &path, e, None),
                }
            }
            paints
        }
    };

    // orientation
    if let Some(v) = obj.get("orientation") {
        let mut dirs = Vec::new();
        for (i, item) in list_items(v).iter().enumerate() {
            let d = match item.as_str() {
                Some("N") => Dir::N,
                Some("NE") => Dir::NE,
                Some("E") => Dir::E,
                Some("SE") => Dir::SE,
                Some("S") => Dir::S,
                Some("SW") => Dir::SW,
                Some("W") => Dir::W,
                Some("NW") => Dir::NW,
                _ => {
                    ctx.error(
                        "bad_field",
                        &format!("match.orientation[{i}]"),
                        format!("{item} is not a direction (N, NE, E, SE, S, SW, W, NW)"),
                        None,
                    );
                    continue;
                }
            };
            dirs.push(d);
        }
        for id in 0..=255u8 {
            if has(&blocks, id) && !eden_blocks::direction(id).is_some_and(|d| dirs.contains(&d)) {
                blocks[id as usize / 64] &= !(1 << (id % 64));
            }
        }
    }

    let ok = !ctx.failed;
    ctx.failed |= errors_before;
    ok.then_some((blocks, paints))
}

/// A list field that also accepts a single value.
fn list_items(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        other => vec![other.clone()],
    }
}

/// Parse `{block, properties}` into a [`BlockOut`] plus its normalised JSON.
fn parse_block_out(ctx: &mut RuleCtx, v: &Value, path: &str) -> Option<(BlockOut, Value)> {
    let Some(obj) = v.as_object() else {
        ctx.error("bad_output", path, format!("expected {{\"block\": …}}, not {v}"), None);
        return None;
    };
    let Some(name) = obj.get("block").and_then(Value::as_str) else {
        ctx.error("bad_output", &format!("{path}.block"), "`block` must be a block name string".into(), None);
        return None;
    };
    let block_path = format!("{path}.block");
    let block = match mc112::find_block(name) {
        Ok(b) => b,
        Err(e) => {
            ctx.state_error(&block_path, e);
            return None;
        }
    };
    if block.has_tag(TAG_TILE_ENTITY) {
        ctx.error(
            "tile_entity_block",
            &block_path,
            format!("`minecraft:{}` needs a tile entity in 1.12, which this converter doesn't write yet", block.name),
            None,
        );
        return None;
    }
    for key in obj.keys() {
        if !matches!(key.as_str(), "block" | "properties") {
            ctx.warn("unknown_key", &format!("{path}.{key}"), format!("unknown field `{key}`, ignored"));
        }
    }
    let mut properties = BTreeMap::new();
    match obj.get("properties") {
        None => {}
        Some(Value::Object(props)) => {
            for (k, v) in props {
                let value = match v {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    other => {
                        ctx.error(
                            "bad_property_value",
                            &format!("{path}.properties.{k}"),
                            format!("property `{k}` must be a string, not {other}"),
                            None,
                        );
                        continue;
                    }
                };
                if block.values(k).is_none() && !block.ignored.contains(&k.as_str()) {
                    ctx.warn(
                        "unknown_property",
                        &format!("{path}.properties.{k}"),
                        format!("`minecraft:{}` has no property `{k}` in 1.12; ignored", block.name),
                    );
                }
                properties.insert(k.clone(), value);
            }
        }
        Some(other) => {
            ctx.error("bad_field", &format!("{path}.properties"), format!("`properties` must be an object, not {other}"), None);
        }
    }
    match BlockOut::new(block.name, properties) {
        Ok(out) => {
            let mut n = Map::new();
            n.insert("block".into(), Value::String(out.name()));
            if !out.properties.is_empty() {
                n.insert("properties".into(), json!(out.properties));
            }
            Some((out, Value::Object(n)))
        }
        Err(e) => {
            ctx.state_error(&format!("{path}.properties"), e);
            None
        }
    }
}

fn parse_output(ctx: &mut RuleCtx, v: &Value) -> Option<(Output, Value)> {
    let Some(obj) = v.as_object() else {
        ctx.error("bad_output", "output", format!("`output` must be an object, not {v}"), None);
        return None;
    };
    let forms: Vec<&str> = ["block", "material", "auto_colour", "legacy"]
        .into_iter()
        .filter(|f| obj.contains_key(*f))
        .collect();
    match forms.as_slice() {
        ["block"] => parse_block_out(ctx, v, "output").map(|(b, n)| (Output::Block(b), n)),
        ["material"] => parse_material(ctx, obj),
        ["auto_colour"] => {
            ctx.error(
                "unsupported_output",
                "output.auto_colour",
                "automatic colour matching isn't available yet; the rule is skipped".into(),
                None,
            );
            None
        }
        // Written only by the v1/v2 migration, for an entry whose block it couldn't name.
        ["legacy"] => {
            let message = obj
                .get("message")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} is not a Minecraft 1.12 block state", obj["legacy"]));
            ctx.error("invalid_legacy_block", "output.legacy", message, None);
            None
        }
        [] => {
            ctx.error("bad_output", "output", "`output` needs one of `block` or `material`".into(), None);
            None
        }
        _ => {
            ctx.error("bad_output", "output", format!("`output` has {} — use exactly one", forms.join(" and ")), None);
            None
        }
    }
}

fn parse_material(ctx: &mut RuleCtx, obj: &Map<String, Value>) -> Option<(Output, Value)> {
    let raw = &obj["material"];
    let Some(material) = raw.as_str().and_then(materials::find) else {
        ctx.error(
            "unknown_material",
            "output.material",
            format!("{raw} is not a built-in material"),
            raw.as_str().and_then(materials::suggest),
        );
        return None;
    };
    let mut normalised = Map::new();
    normalised.insert("material".into(), json!(material.id));
    let mut failed = false;

    let color = match obj.get("color") {
        None => None,
        Some(_) if material.dyed.is_none() => {
            ctx.error(
                "color_on_undyed",
                "output.color",
                format!("`{}` isn't a dyed material, so it takes no `color`", material.id),
                None,
            );
            failed = true;
            None
        }
        Some(c) => match c.as_str().and_then(|s| FLAT_DYE_COLORS.iter().position(|x| *x == s)) {
            Some(i) => {
                normalised.insert("color".into(), c.clone());
                Some(i as u8)
            }
            None => {
                ctx.error(
                    "bad_field",
                    "output.color",
                    format!("{c} is not a dye colour"),
                    Some(FLAT_DYE_COLORS.join(", ")),
                );
                failed = true;
                None
            }
        },
    };

    let mut overrides = Vec::new();
    for (key, v) in obj {
        if matches!(key.as_str(), "material" | "color") {
            continue;
        }
        match EdenShape::parse(key) {
            Some(shape) => match parse_block_out(ctx, v, &format!("output.{key}")) {
                Some((b, n)) => {
                    overrides.push((shape, b));
                    normalised.insert(key.clone(), n);
                }
                None => failed = true,
            },
            None => ctx.warn("unknown_key", &format!("output.{key}"), format!("unknown field `{key}`, ignored")),
        }
    }
    (!failed).then_some((Output::Material { material, color, overrides }, Value::Object(normalised)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: Value) -> Mapping {
        parse_v3(&json).unwrap()
    }

    fn codes(m: &Mapping) -> Vec<&'static str> {
        m.diagnostics.iter().map(|d| d.code).collect()
    }

    #[test]
    fn a_minimal_rule_parses_and_normalises_its_block_name() {
        let m = parse(json!({"schema": 3, "rules": [
            {"id": "w", "match": {"blocks": [58], "paints": [24, 33]}, "output": {"block": "blue_stained_glass_pane"}}
        ]}));
        assert!(m.diagnostics.is_empty(), "{:?}", m.diagnostics);
        let body = m.rules[0].body.as_ref().unwrap();
        assert_eq!(count(&body.blocks), 1);
        assert_eq!(count(&body.paints), 2);
        assert_eq!(m.rules[0].json["output"]["block"], "minecraft:blue_stained_glass_pane");
        assert_eq!(m.preset, "classic");
    }

    #[test]
    fn errors_flag_and_skip_but_keep_the_rule() {
        let raw = json!({"id": "bad", "match": {"blocks": ["rampz"]}, "output": {"block": "stone"}});
        let m = parse(json!({"schema": 3, "rules": [raw.clone(), {"id": "ok", "output": {"block": "stone"}}]}));
        assert!(m.rules[0].body.is_none());
        assert_eq!(m.rules[0].json, raw, "a broken rule is written back verbatim");
        assert!(m.rules[1].body.is_some());
        let d = &m.diagnostics[0];
        assert_eq!((d.code, d.rule_id.as_deref(), d.rule_index), ("unknown_group", Some("bad"), Some(0)));
        assert_eq!(d.hint.as_deref(), Some("`ramps`"));
    }

    #[test]
    fn diagnostic_codes() {
        let cases: &[(Value, &str)] = &[
            (json!({"output": {"block": "stone"}}), "missing_id"),
            (json!({"id": "A B", "output": {"block": "stone"}}), "bad_field"),
            (json!({"id": "x", "match": {"region": 1}, "output": {"block": "stone"}}), "unknown_match_key"),
            (json!({"id": "x", "match": {"blocks": [0]}, "output": {"block": "stone"}}), "bad_block_id"),
            (json!({"id": "x", "match": {"paints": ["row:shiny"]}, "output": {"block": "stone"}}), "bad_paint_selector"),
            (json!({"id": "x", "output": {"block": "unobtainium"}}), "unknown_block"),
            (json!({"id": "x", "output": {"block": "deepslate"}}), "not_in_1_12"),
            (json!({"id": "x", "output": {"block": "oak_stairs", "properties": {"facing": "up"}}}), "bad_property_value"),
            (json!({"id": "x", "output": {"block": "chest"}}), "tile_entity_block"),
            (json!({"id": "x", "output": {"material": "unobtainium"}}), "unknown_material"),
            (json!({"id": "x", "output": {"material": "spruce", "color": "red"}}), "color_on_undyed"),
            (json!({"id": "x", "output": {"auto_colour": {}}}), "unsupported_output"),
            (json!({"id": "x", "output": {"block": "stone", "material": "wool"}}), "bad_output"),
            (json!({"id": "x"}), "bad_output"),
        ];
        for (rule, code) in cases {
            let m = parse(json!({"schema": 3, "rules": [rule]}));
            assert!(m.rules[0].body.is_none(), "{rule} should be skipped");
            assert!(codes(&m).contains(code), "{rule}: wanted {code}, got {:?}", m.diagnostics);
        }
    }

    #[test]
    fn warnings_do_not_skip() {
        let m = parse(json!({"schema": 3, "preset": "fancy", "extra": 1, "rules": [
            {"id": "x", "note": "hi", "output": {"block": "oak_stairs", "properties": {"waterlogged": "true", "shape": "outer_left", "colour": "red"}}}
        ]}));
        assert!(m.rules[0].body.is_some());
        let c = codes(&m);
        assert!(c.contains(&"unknown_preset") && c.contains(&"unknown_key") && c.contains(&"unknown_property"), "{c:?}");
        // `waterlogged` and `shape` are 1.21 properties 1.12 doesn't store: silent.
        assert_eq!(c.iter().filter(|&&x| x == "unknown_property").count(), 1);
        assert_eq!(m.preset, "classic");
    }

    #[test]
    fn duplicate_ids_skip_the_later_rule() {
        let m = parse(json!({"schema": 3, "rules": [
            {"id": "x", "output": {"block": "stone"}}, {"id": "x", "output": {"block": "dirt"}}
        ]}));
        assert!(m.rules[0].body.is_some());
        assert!(m.rules[1].body.is_none());
        assert_eq!(codes(&m), vec!["duplicate_id"]);
    }

    #[test]
    fn fatal_files() {
        assert_eq!(mapping_from_json("{").unwrap_err().code, "json_syntax");
        assert_eq!(mapping_from_json(r#"{"schema": 4}"#).unwrap_err().code, "unknown_schema");
        assert_eq!(mapping_from_json("[1]").unwrap_err().code, "not_a_mapping");
        assert_eq!(mapping_from_json(r#"{"schema": 3, "rules": 5}"#).unwrap_err().code, "not_a_mapping");
    }

    #[test]
    fn orientation_narrows_blocks() {
        let m = parse(json!({"schema": 3, "rules": [
            {"id": "x", "match": {"blocks": ["ramps", 2], "orientation": ["N"]}, "output": {"block": "stone"}}
        ]}));
        let b = m.rules[0].body.as_ref().unwrap().blocks;
        let ids: Vec<u8> = (0..=255).filter(|&i| has(&b, i)).collect();
        assert_eq!(ids, vec![26, 30, 34, 38]);
    }

    #[test]
    fn autofill_fills_only_what_the_block_stores() {
        let stairs = mc112::find_block("oak_stairs").unwrap();
        assert_eq!(autofill(24, stairs), vec![("facing", "south"), ("half", "bottom")]);
        assert_eq!(autofill(2, stairs), vec![]);
        let stone = mc112::find_block("stone").unwrap();
        assert!(autofill(24, stone).is_empty());
        let water = mc112::find_block("water").unwrap();
        assert_eq!(autofill(60, water), vec![("level", "4")]);
        let door = mc112::find_block("spruce_door").unwrap();
        assert_eq!(autofill(70, door), vec![("half", "upper"), ("hinge", "left")]);
        let frame = mc112::find_block("end_portal_frame").unwrap();
        assert_eq!(autofill(76, frame), vec![("facing", "east")]);
    }

    #[test]
    fn explicit_properties_beat_autofill() {
        let east = BlockOut::new("oak_stairs", [("facing".to_string(), "east".to_string())].into()).unwrap();
        let free = BlockOut::new("oak_stairs", BTreeMap::new()).unwrap();
        assert_eq!(east.resolve(24), McBlock::new(53, 0), "explicit east on a south ramp");
        assert_eq!(free.resolve(24), McBlock::new(53, 2), "auto-filled south");
        assert_eq!(free.resolve(2), McBlock::new(53, 0), "a cube gets the default");
    }

    #[test]
    fn dyed_materials_by_shape() {
        let m = parse(json!({"schema": 3, "rules": [{"id": "x", "output": {"material": "wool"}}]}));
        let out = &m.rules[0].body.as_ref().unwrap().output;
        let (p, fb) = out.for_type(2).unwrap();
        assert_eq!(p.at(19), McBlock::new(35, 14));
        assert!(fb.is_none());
        let (_, fb) = out.for_type(24).unwrap();
        assert_eq!(fb.unwrap().wanted, "stairs");
        for t in [20, 75, 79, 73] {
            assert!(out.for_type(t).is_none(), "type {t} should fall through");
        }
        let (p, fb) = out.for_type(70).unwrap();
        assert_eq!((p.at(19), fb.unwrap().used), (McBlock::new(64, 8), "oak_door"), "doors: the Classic door");
        let pinned = parse(json!({"schema": 3, "rules": [{"id": "x", "output":
            {"material": "concrete", "color": "red", "door": {"block": "iron_door"}}}]}));
        let out = &pinned.rules[0].body.as_ref().unwrap().output;
        assert_eq!(out.for_type(2).unwrap().0.at(0), McBlock::new(251, 14));
        assert_eq!(out.for_type(66).unwrap().0.at(5), McBlock::new(71, 1), "iron door, auto-filled facing south");
    }
}
