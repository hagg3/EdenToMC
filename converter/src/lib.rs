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
pub mod colors;
pub mod digest;
pub mod eden;
pub mod export;
pub mod level_dat;
pub mod mc112;
pub mod nbt;
pub mod pipeline;
pub mod region;
pub mod scan;
pub mod source;

use eden::{ColumnBands, DirEntry, WorldInfo};
use pipeline::{convert_source, ConversionReport, ConvertOptions};
use source::{ColumnSource, ColumnStats, GzOpener, SliceSource, StreamSource, ZipOpener};
use wasm_bindgen::prelude::*;

/// Convert a `.eden` world to a Minecraft world ZIP.
///
/// `options_json`, when present, deserializes to [`ConvertOptions`] — one evolving JSON blob
/// rather than a growing list of positional args (Phase 9 added `region` alongside the
/// existing `vanilla_terrain`/`full_bright`; `#[serde(default)]` on `ConvertOptions` means an
/// absent key, an absent object entirely, or an old serialized payload missing `region` all
/// still parse to today's defaults). This mirrors how `mapping_json` already crosses the
/// WASM boundary — the established idiom here, not a new one.
#[wasm_bindgen]
pub fn convert(
    eden_bytes: &[u8],
    mapping_json: Option<String>,
    options_json: Option<String>,
) -> Result<Vec<u8>, JsValue> {
    let options = parse_options_json(options_json.as_deref()).map_err(|e| JsValue::from_str(&e))?;
    convert_with_report(eden_bytes, mapping_json.as_deref(), options)
        .map(|(zip, _report)| zip)
        .map_err(|e| JsValue::from_str(&e))
}

fn parse_options_json(options_json: Option<&str>) -> Result<ConvertOptions, String> {
    match options_json {
        Some(json) if !json.is_empty() => {
            serde_json::from_str(json).map_err(|e| format!("Invalid options JSON: {e}"))
        }
        _ => Ok(ConvertOptions::default()),
    }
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
    let mut src = open_source(eden_bytes)?;
    convert_source(&mut src, mapping, options)
}

/// One of the three [`ColumnSource`] implementations this crate ships, already opened
/// (header + directory parsed). An enum rather than `Box<dyn ColumnSource>` because
/// `ColumnSource::for_each_column` takes `&mut self` with a borrowed callback — trait-object
/// dispatch through that shape is awkward, and there are only ever three concrete types.
pub enum AnySource<'a> {
    Slice(SliceSource<'a>),
    Zip(StreamSource<ZipOpener<'a>>),
    Gz(StreamSource<GzOpener<'a>>),
}

impl ColumnSource for AnySource<'_> {
    fn info(&self) -> &WorldInfo {
        match self {
            AnySource::Slice(s) => s.info(),
            AnySource::Zip(s) => s.info(),
            AnySource::Gz(s) => s.info(),
        }
    }

    fn for_each_column(
        &mut self,
        f: &mut dyn FnMut(&DirEntry, ColumnBands<'_>),
    ) -> Result<ColumnStats, String> {
        match self {
            AnySource::Slice(s) => s.for_each_column(f),
            AnySource::Zip(s) => s.for_each_column(f),
            AnySource::Gz(s) => s.for_each_column(f),
        }
    }
}

/// Container detection (gzip magic → ZIP EOCD → raw), factored out so both `convert_with_report`
/// and `scan::scan_world` (Phase 9) run the *same* ladder rather than each hand-rolling it —
/// two copies of container detection is exactly the "three pipelines" duplication this crate's
/// Phase 3 spent effort undoing (see CLAUDE.md), and this is that lesson applied to the one
/// place it would otherwise have quietly regrown.
pub fn open_source(eden_bytes: &[u8]) -> Result<AnySource<'_>, String> {
    // gzip-compressed world (1F 8B magic).
    if eden_bytes.len() >= 2 && eden_bytes[0] == 0x1F && eden_bytes[1] == 0x8B {
        let src = StreamSource::open(GzOpener { bytes: eden_bytes })?;
        return Ok(AnySource::Gz(src));
    }

    // ZIP archive. Detected with the zip crate's own parser (reads the EOCD from the end
    // of the file), so ZIP64 and archives not starting with PK\x03\x04 are handled.
    let is_zip = {
        let cursor = std::io::Cursor::new(eden_bytes);
        zip::ZipArchive::new(cursor).map(|a| !a.is_empty()).unwrap_or(false)
    };
    if is_zip {
        let src = StreamSource::open(ZipOpener { bytes: eden_bytes })?;
        return Ok(AnySource::Zip(src));
    }

    let src = SliceSource::new(eden_bytes).map_err(|e| {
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
    Ok(AnySource::Slice(src))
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

/// The paint colour palette (`colors::PAINT_RGB`, index 0 = no-paint sentinel, 1–54 = the
/// game's paint colours) as JSON `[[r,g,b], ...]`. Added in Phase 9 (region-picker + export
/// work) so the web app's swatch palette has one home — `colors.rs` — rather than a second,
/// hand-copied `EDEN_PAINT_COLORS` table in `web/src/types.ts` that could drift from it.
#[wasm_bindgen]
pub fn paint_colors_json() -> String {
    serde_json::to_string(&colors::PAINT_RGB.to_vec()).unwrap_or_default()
}

/// A scanned world's sampled surface digest, held on the WASM side across repeated
/// `render_map` calls (one per Z-slider tick) so the `.eden` file is never re-read for that.
///
/// ⚠️ **Documented departure from this crate's free-functions-only WASM boundary
/// convention** (every other `#[wasm_bindgen]` export above is a plain function taking and
/// returning owned data). A digest is tens of MB and cannot cross the boundary re-serialized
/// as JSON on every slider tick — so this is a stateful handle instead. **`wasm-bindgen`
/// does NOT free this for you**: the JS side must call `.free()` on the object before
/// replacing it with a new scan (loading a second world without doing so leaks the first).
/// `web/src/hooks/useWorldScan.ts` is where that obligation is discharged.
#[wasm_bindgen]
pub struct WorldScan {
    digest: digest::WorldDigest,
}

/// JSON shape of [`WorldScan::map_info_json`].
#[derive(serde::Serialize)]
struct MapInfo {
    width: u32,
    height: u32,
    step: u32,
    chunk_bbox: (i32, i32, i32, i32),
    world_max_z: i32,
}

#[wasm_bindgen]
impl WorldScan {
    /// The scan's [`pipeline::ConversionReport`] (world name, version, chunk-size-detection
    /// rule, column counts, etc.) plus the digest's own `step`/`bands`, as JSON.
    pub fn report_json(&self) -> String {
        #[derive(serde::Serialize)]
        struct ReportWithDigestShape<'a> {
            #[serde(flatten)]
            report: &'a ConversionReport,
            digest_step: u32,
            digest_bands: usize,
        }
        serde_json::to_string(&ReportWithDigestShape {
            report: &self.digest.report,
            digest_step: self.digest.step,
            digest_bands: self.digest.bands,
        })
        .unwrap_or_default()
    }

    /// Raster dimensions the map canvas should allocate, plus enough context (`step`,
    /// `chunk_bbox`, `world_max_z`) for the web app to map a click back to Eden chunk
    /// coordinates and size the Z-range sliders.
    pub fn map_info_json(&self) -> String {
        let world_max_z = (self.digest.bands * 16).saturating_sub(1) as i32;
        let (cx_min, cz_min, cx_max, cz_max) = self.digest.chunk_bbox;
        let grid = self.digest.grid_side();
        let width = ((cx_max - cx_min + 1).max(0) as u32) * grid;
        let height = ((cz_max - cz_min + 1).max(0) as u32) * grid;
        serde_json::to_string(&MapInfo {
            width,
            height,
            step: self.digest.step,
            chunk_bbox: self.digest.chunk_bbox,
            world_max_z,
        })
        .unwrap_or_default()
    }

    /// Re-render the map for `[z_min, z_max]` (inclusive), from the cached digest — no
    /// `.eden` re-read. Returns raw RGBA bytes, `width * height * 4` long (see
    /// `map_info_json` for the dimensions).
    pub fn render_map(&self, z_min: i32, z_max: i32) -> Vec<u8> {
        digest::render_map(&self.digest, z_min, z_max).rgba
    }
}

/// Scan a `.eden` world's surface into a [`WorldScan`] handle, for the region-picker map.
/// Runs the *same* container-detection ladder as `convert()` (via `open_source`) so raw/ZIP/
/// gzip worlds are all scannable, not just raw ones.
#[wasm_bindgen]
pub fn scan_world(eden_bytes: &[u8]) -> Result<WorldScan, JsValue> {
    let mut src = open_source(eden_bytes).map_err(|e| JsValue::from_str(&e))?;
    let digest = scan::scan_source(&mut src).map_err(|e| JsValue::from_str(&e))?;
    Ok(WorldScan { digest })
}

/// [`export::MAX_EXPORT_VOXELS`], for the web app's live region-size estimate — so the UI's
/// cap check can't drift from the one the Rust side actually enforces.
#[wasm_bindgen]
pub fn max_export_voxels() -> f64 {
    export::MAX_EXPORT_VOXELS as f64
}

/// `export_region`'s `options_json` shape. `region` is **required** — unlike `convert()`'s
/// `ConvertOptions`, there is no sensible "whole world" default for a static-geometry export
/// (see `export::MAX_EXPORT_VOXELS`'s doc comment for why): an absent region is refused
/// immediately, before any buffering, rather than attempted and failed later.
#[derive(serde::Deserialize, Default)]
#[serde(default)]
struct ExportOptions {
    region: Option<region::Region>,
    /// VMF only. Defaults applied in `parse_export_options`.
    units_per_block: Option<i32>,
    max_brushes: Option<usize>,
    include_shell: Option<bool>,
    /// `"dev"` (default) | `"flat"`.
    texture_mode: Option<String>,
    merge_across_materials: Option<bool>,
}

/// Export a rectangular region of a `.eden` world to a static-geometry format.
///
/// `format`: `"obj" | "vmf" | "json" | "vox"`. `options_json` deserializes to
/// [`ExportOptions`] — `region` is required; the rest are VMF-only tuning knobs (ignored by
/// the other three formats). Runs the same container-detection ladder as `convert()`/
/// `scan_world` via `open_source`.
#[wasm_bindgen]
pub fn export_region(eden_bytes: &[u8], format: &str, options_json: Option<String>) -> Result<Vec<u8>, JsValue> {
    export_region_inner(eden_bytes, format, options_json.as_deref()).map_err(|e| JsValue::from_str(&e))
}

fn export_region_inner(eden_bytes: &[u8], format: &str, options_json: Option<&str>) -> Result<Vec<u8>, String> {
    let opts: ExportOptions = match options_json {
        Some(json) if !json.is_empty() => {
            serde_json::from_str(json).map_err(|e| format!("Invalid export options JSON: {e}"))?
        }
        _ => ExportOptions::default(),
    };
    let region = opts.region.ok_or_else(|| {
        "Export requires a region — select an area on the map first (a whole-world export has \
         no volume cap that would let it finish)."
            .to_string()
    })?;

    let mut src = open_source(eden_bytes)?;
    let world_name = src.info().header.name.clone();

    let files: Vec<(String, Vec<u8>)> = match format {
        "obj" => {
            let voxels = export::collect_region(&mut src, region, "OBJ")?;
            export::obj::export(&voxels, "world", 0)?
        }
        "json" => {
            let voxels = export::collect_region(&mut src, region, "JSON")?;
            let (files, _count) = export::json::export(&voxels, "world", &world_name, 0)?;
            files
        }
        "vox" => {
            let voxels = export::collect_region(&mut src, region, "VOX")?;
            let (files, _count) = export::vox::export(&voxels, "world", 0)?;
            files
        }
        "vmf" => {
            let voxels = export::collect_region(&mut src, region, "VMF")?;
            let build_opts = export::vmf::BuildOpts {
                units_per_block: opts.units_per_block.unwrap_or(export::vmf::DEFAULT_UNITS_PER_BLOCK),
                max_brushes: opts.max_brushes.unwrap_or(export::vmf::DEFAULT_MAX_BRUSHES),
                include_shell: opts.include_shell.unwrap_or(false),
                texture_mode: match opts.texture_mode.as_deref() {
                    Some("flat") => export::vmf::TextureMode::FlatColor,
                    _ => export::vmf::TextureMode::Dev,
                },
                merge_across_materials: opts.merge_across_materials.unwrap_or(false),
            };
            export::vmf::export(&voxels, "world", &build_opts)?
        }
        other => return Err(format!("Unknown export format {other:?} (expected obj, vmf, json, or vox)")),
    };
    pipeline::package_zip(files)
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
