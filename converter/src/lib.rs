//! Eden World Builder → Minecraft Java Edition 1.12 converter (WASM entry points).
//!
//! Container detection lives here; everything after it is container-agnostic:
//!
//! ```text
//! .eden bytes (raw | ZIP | gzip)
//!   → source::{SliceSource, StreamSource}   (header, directory, chunk-size detection)
//!   → pipeline::convert_columns             (recentre, block map, sections)
//!   → pipeline::Anvil112                    (chunk NBT, .mca regions, level.dat)
//!   → pipeline::package_zip                 (the download)
//! ```

pub mod anvil;
pub mod block_map;
pub mod eden;
pub mod level_dat;
pub mod mc112;
pub mod nbt;
pub mod pipeline;
pub mod source;

use pipeline::{convert_source, ConversionReport, ConvertOptions};
use source::{GzOpener, SliceSource, StreamSource, ZipOpener};
use wasm_bindgen::prelude::*;

/// Convert a `.eden` world to a Minecraft world ZIP.
///
/// `vanilla_terrain`: fill chunks absent from the Eden world with vanilla overworld
/// terrain instead of leaving them void. Default (`None`/`false`): void.
/// `full_bright`: keep every section fully lit instead of letting Minecraft relight on
/// load. Default (`None`/`true`): fully lit, matching pre-Phase-5 behaviour.
#[wasm_bindgen]
pub fn convert(
    eden_bytes: &[u8],
    mapping_json: Option<String>,
    vanilla_terrain: Option<bool>,
    full_bright: Option<bool>,
) -> Result<Vec<u8>, JsValue> {
    let options = ConvertOptions {
        vanilla_terrain: vanilla_terrain.unwrap_or(false),
        full_bright: full_bright.unwrap_or(true),
    };
    convert_with_report(eden_bytes, mapping_json.as_deref(), options)
        .map(|(zip, _report)| zip)
        .map_err(|e| JsValue::from_str(&e))
}

/// The same conversion, with the report the WASM boundary does not carry yet (Phase 7).
/// This is the entry point the Rust tests drive.
pub fn convert_with_report(
    eden_bytes: &[u8],
    mapping_json: Option<&str>,
    options: ConvertOptions,
) -> Result<(Vec<u8>, ConversionReport), String> {
    let mapping = match mapping_json {
        Some(json) => block_map::mapping_from_json(json)?,
        None => block_map::default_mapping(),
    };

    // gzip-compressed world (1F 8B magic).
    if eden_bytes.len() >= 2 && eden_bytes[0] == 0x1F && eden_bytes[1] == 0x8B {
        let mut src = StreamSource::open(GzOpener { bytes: eden_bytes })?;
        return convert_source(&mut src, mapping, options);
    }

    // ZIP archive. Detected with the zip crate's own parser (reads the EOCD from the end
    // of the file), so ZIP64 and archives not starting with PK\x03\x04 are handled.
    let is_zip = {
        let cursor = std::io::Cursor::new(eden_bytes);
        zip::ZipArchive::new(cursor).map(|a| !a.is_empty()).unwrap_or(false)
    };
    if is_zip {
        let mut src = StreamSource::open(ZipOpener { bytes: eden_bytes })?;
        return convert_source(&mut src, mapping, options);
    }

    let mut src = SliceSource::new(eden_bytes).map_err(|e| {
        // Include the first 8 bytes as hex to help diagnose unknown formats
        // (gzip = 1F 8B, zlib = 78 9C/DA/01, raw Eden = 4-byte LE seed).
        let hex: String = eden_bytes
            .iter()
            .take(8)
            .map(|b| format!("{b:02X}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("{e} [file header: {hex}]")
    })?;
    convert_source(&mut src, mapping, options)
}

/// Return the default block mapping as JSON (for the web UI to display).
#[wasm_bindgen]
pub fn default_mapping_json() -> String {
    let m = block_map::default_mapping();
    serde_json::to_string(&m).unwrap_or_default()
}

/// Migrate a mapping file to the current schema and return it as JSON.
///
/// Accepts either schema: the pre-Phase-6 numeric form (`{"id": 67, "meta": 2}`) or the
/// current named form (`{"name": "minecraft:stone_stairs", "properties": {…}}`). The web
/// app runs every imported file through this rather than migrating in TypeScript, so
/// there is exactly one implementation of the migration.
#[wasm_bindgen]
pub fn migrate_mapping_json(mapping_json: &str) -> Result<String, JsValue> {
    let mapping = block_map::mapping_from_json(mapping_json).map_err(|e| JsValue::from_str(&e))?;
    serde_json::to_string(&mapping).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Every Minecraft 1.12 block this converter can emit, as JSON `[{"name":…,"id":…}]`.
/// The web UI's block picker is built from this, so it cannot offer a block the writer
/// would reject.
#[wasm_bindgen]
pub fn known_block_names_json() -> String {
    let names: Vec<serde_json::Value> = mc112::known_block_names()
        .map(|(name, id)| serde_json::json!({ "name": name, "id": id }))
        .collect();
    serde_json::to_string(&names).unwrap_or_default()
}
