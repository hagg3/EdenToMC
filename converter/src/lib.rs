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
pub mod eden_blocks;
pub mod explain;
pub mod export;
pub mod historical_defaults;
pub mod inspect;
pub mod level_dat;
pub mod materials;
pub mod mc112;
pub mod nbt;
pub mod orientation;
pub mod pipeline;
pub mod region;
pub mod rules;
pub mod scan;
pub mod seek;
pub mod source;

use eden::{ColumnBands, DirEntry, WorldInfo};
use pipeline::{convert_source, ConversionReport, ConvertOptions};
use seek::{ColumnAccess, IndexedOpener, CHECKPOINT_INTERVAL};
use source::{ColumnSource, ColumnStats, GzOpener, SliceSource, StreamSource, ZipOpener};
use std::collections::HashMap;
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
        Some(json) if !json.is_empty() => block_map::mapping_from_json(json).map_err(|d| d.to_string())?,
        _ => block_map::Mapping::classic(),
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
    /// ZIP or gzip read through [`seek::IndexedOpener`], which records a seek index on its
    /// first pass. Only the scan opens this (`open_indexed_source`).
    Indexed(StreamSource<IndexedOpener<'a>>, bool),
}

impl ColumnSource for AnySource<'_> {
    fn info(&self) -> &WorldInfo {
        match self {
            AnySource::Slice(s) => s.info(),
            AnySource::Zip(s) => s.info(),
            AnySource::Gz(s) => s.info(),
            AnySource::Indexed(s, _) => s.info(),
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
            AnySource::Indexed(s, _) => s.for_each_column(f),
        }
    }
}

/// Which container a world arrived in. Detection order: gzip magic → ZIP EOCD → `.emod`
/// magic (refused) → raw.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Container {
    Gzip,
    Zip,
    Raw,
}

fn detect_container(eden_bytes: &[u8]) -> Result<Container, String> {
    // gzip-compressed world (1F 8B magic).
    if eden_bytes.len() >= 2 && eden_bytes[0] == 0x1F && eden_bytes[1] == 0x8B {
        return Ok(Container::Gzip);
    }
    // ZIP archive. Detected with the zip crate's own parser (reads the EOCD from the end
    // of the file), so ZIP64 and archives not starting with PK\x03\x04 are handled.
    let is_zip = {
        let cursor = std::io::Cursor::new(eden_bytes);
        zip::ZipArchive::new(cursor).map(|a| !a.is_empty()).unwrap_or(false)
    };
    if is_zip {
        return Ok(Container::Zip);
    }
    if eden_bytes.starts_with(b"EMODWLD\0") {
        return Err("This is an Emod world (.emod). Export it as .eden from Emod first.".into());
    }
    Ok(Container::Raw)
}

fn open_raw(eden_bytes: &[u8]) -> Result<AnySource<'_>, String> {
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

/// Container detection, factored out so `convert_with_report`, `export_region` and
/// `scan_world` (via [`open_indexed_source`]) run the *same* ladder rather than each
/// hand-rolling it — two copies of container detection is exactly the "three pipelines"
/// duplication this crate's Phase 3 spent effort undoing (see CLAUDE.md).
pub fn open_source(eden_bytes: &[u8]) -> Result<AnySource<'_>, String> {
    match detect_container(eden_bytes)? {
        Container::Gzip => Ok(AnySource::Gz(StreamSource::open(GzOpener { bytes: eden_bytes })?)),
        Container::Zip => Ok(AnySource::Zip(StreamSource::open(ZipOpener { bytes: eden_bytes })?)),
        Container::Raw => open_raw(eden_bytes),
    }
}

/// [`open_source`] for the scan: a ZIP or gzip world is read through [`IndexedOpener`], so
/// the directory pass also records a seek index (checkpoints every `interval` inflated
/// bytes) for the column inspector. Raw worlds need none.
pub fn open_indexed_source(eden_bytes: &[u8], interval: u64) -> Result<AnySource<'_>, String> {
    let (label, gzip, payload) = match detect_container(eden_bytes)? {
        Container::Gzip => ("gzip", true, seek::gzip_payload(eden_bytes)?),
        Container::Zip => ("ZIP", false, seek::zip_payload(eden_bytes)?),
        Container::Raw => return open_raw(eden_bytes),
    };
    let src = StreamSource::open(IndexedOpener::new(label, payload, interval))?;
    Ok(AnySource::Indexed(src, gzip))
}

/// Classic as a v2 per-id table in 1.12 names, for the pre-Stage-U mapping editor. Delete
/// with U (plan §9.2: `presets_json()` replaces it).
#[wasm_bindgen]
pub fn default_mapping_json() -> String {
    let m = block_map::default_mapping();
    serde_json::to_string(&m).unwrap_or_default()
}

/// Bring an imported v1/v2 mapping file up to the v2 named form the pre-Stage-U editor edits
/// (numeric pairs renamed). Refuses a v3 file, which that editor can't show. Conversions
/// don't need this — `convert()` reads every schema — and new code should use
/// [`check_mapping_json`], which returns v3. Delete with U.
#[wasm_bindgen]
pub fn migrate_mapping_json(mapping_json: &str) -> Result<String, JsValue> {
    let mapping = block_map::legacy_mapping_from_json(mapping_json).map_err(|e| JsValue::from_str(&e))?;
    serde_json::to_string(&mapping).map_err(|e| JsValue::from_str(&e.to_string()))
}

/// Read any mapping file (v1, v2 or v3), validate it, and return
/// `{"mapping": <normalised v3, user layer only>, "diagnostics": […], "migrated_from": 1 | 2 | null}`
/// (`working/rules-engine-plan-2026-10-30.md` §8–9). A file that can't be read at all
/// (`json_syntax`, `unknown_schema`, `not_a_mapping`) gives `"mapping": null` and the one
/// fatal diagnostic; anything else imports, with broken rules flagged and skipped.
#[wasm_bindgen]
pub fn check_mapping_json(mapping_json: &str) -> String {
    check_mapping(mapping_json).to_string()
}

/// [`check_mapping_json`] as a `serde_json::Value`.
pub fn check_mapping(mapping_json: &str) -> serde_json::Value {
    match block_map::mapping_from_json(mapping_json) {
        Ok(m) => {
            let compiled = block_map::CompiledMapping::compile(&m);
            serde_json::json!({
                "mapping": m.to_json(),
                "diagnostics": compiled.diagnostics(),
                "migrated_from": m.migrated_from,
            })
        }
        Err(fatal) => serde_json::json!({ "mapping": null, "diagnostics": [fatal], "migrated_from": null }),
    }
}

/// The built-in materials (R.3) with their slots: `[{id, label, cube, stairs, slab, fence, wall,
/// door, trapdoor, pane, stairs_fallback}]`. Slots are flattened names, or suffixes for the dyed
/// materials; `null` = 1.12 has none.
#[wasm_bindgen]
pub fn materials_json() -> String {
    explain::materials().to_string()
}

/// Built-in presets (plan §9.2): `[{id, label, rules}]`.
#[wasm_bindgen]
pub fn presets_json() -> String {
    explain::presets().to_string()
}

/// Resolve `combos_json` (`[[type, paint], …]`) under a mapping file (any schema; empty =
/// Classic): per combo `{type, paint, result, source, fallbacks}`. An unreadable mapping or
/// combo list gives `{"error": <diagnostic>}`. The palette's per-edit call.
#[wasm_bindgen]
pub fn resolve_combos_json(mapping_json: &str, combos_json: &str) -> String {
    explain::resolve_combos(mapping_json, combos_json).to_string()
}

/// Explain one combo (plan §9.1): the result, the winning layer/rule, the rule trace and any
/// shape fallbacks. `{"error": …}` when the mapping can't be read.
#[wasm_bindgen]
pub fn explain_json(mapping_json: &str, block_type: u8, paint: u8) -> String {
    explain::explain(mapping_json, block_type, paint).to_string()
}

/// The Eden block table (R.4) as JSON: per id 1–127, `{id, name, shape, direction, groups}`.
#[wasm_bindgen]
pub fn eden_blocks_json() -> String {
    eden_blocks::eden_blocks_json()
}

/// The block groups mapping rules can name (R.4): `[{id, label, members}]`.
#[wasm_bindgen]
pub fn groups_json() -> String {
    eden_blocks::groups_json()
}

/// The paint-grid row/column selectors (R.4): `{rows, cols, special}`, each `{id, paints}`.
#[wasm_bindgen]
pub fn paint_selectors_json() -> String {
    eden_blocks::paint_selectors_json()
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
///
/// Since O.4 it also keeps the world's directory and, for ZIP/gzip, a seek index, so
/// `inspect_column` can re-read one column without a full re-stream. It does **not** keep the
/// file: the caller passes the same bytes back in, and a cheap fingerprint check refuses
/// different ones.
#[wasm_bindgen]
pub struct WorldScan {
    digest: digest::WorldDigest,
    info: WorldInfo,
    /// `(cx, cz)` → index into `info.columns`.
    column_index: HashMap<(i32, i32), usize>,
    access: ColumnAccess,
    fingerprint: Fingerprint,
}

/// Enough of the scanned file to tell a different file apart: its length and its first and
/// last 256 bytes.
struct Fingerprint {
    len: usize,
    ends: Vec<u8>,
}

impl Fingerprint {
    const EDGE: usize = 256;

    fn of(bytes: &[u8]) -> Self {
        let head = &bytes[..bytes.len().min(Self::EDGE)];
        let tail = &bytes[bytes.len().saturating_sub(Self::EDGE)..];
        Fingerprint { len: bytes.len(), ends: [head, tail].concat() }
    }

    fn matches(&self, bytes: &[u8]) -> bool {
        let other = Fingerprint::of(bytes);
        self.len == other.len && self.ends == other.ends
    }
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

    /// Eden block type per map pixel (`width * height` bytes, `0` = empty) for the same
    /// range — the map's orientation-arrow overlay reads this (Stage O.3).
    pub fn render_ids(&self, z_min: i32, z_max: i32) -> Vec<u8> {
        digest::render_ids(&self.digest, z_min, z_max)
    }

    /// Column inspector (Stage O.4): block column `(x, y)` in absolute Eden block coordinates
    /// (`y` = the second horizontal axis), top-down, as JSON ([`inspect::ColumnInspection`]).
    /// `eden_bytes` must be the file this scan was built from. `mapping_json` is the mapping
    /// to resolve Minecraft blocks with (absent = the default mapping), so the result tracks
    /// the user's edits.
    ///
    /// Raw worlds: a slice read. ZIP/gzip: resumes from the nearest seek checkpoint, so at
    /// most [`seek::CHECKPOINT_INTERVAL`] bytes are inflated per call.
    pub fn inspect_column(
        &self,
        eden_bytes: &[u8],
        x: i32,
        y: i32,
        mapping_json: Option<String>,
    ) -> Result<String, JsValue> {
        let mapping = match mapping_json.as_deref() {
            Some(json) if !json.is_empty() => block_map::mapping_from_json(json)
                .map(|m| block_map::CompiledMapping::compile(&m))
                .map_err(|d| JsValue::from_str(&d.to_string()))?,
            _ => block_map::CompiledMapping::classic(),
        };
        let result = self.inspect(eden_bytes, x, y, &mapping).map_err(|e| JsValue::from_str(&e))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&e.to_string()))
    }
}

impl WorldScan {
    /// Scan with a chosen checkpoint interval. [`scan_world`] uses
    /// [`seek::CHECKPOINT_INTERVAL`]; tests use a small one to exercise many checkpoints.
    pub fn new(eden_bytes: &[u8], checkpoint_interval: u64) -> Result<WorldScan, String> {
        let mut src = open_indexed_source(eden_bytes, checkpoint_interval)?;
        let digest = scan::scan_source(&mut src)?;
        let info = src.info().clone();
        let access = match src {
            AnySource::Indexed(s, gzip) => ColumnAccess::Indexed { gzip, index: s.into_opener().into_index() },
            _ => ColumnAccess::Raw,
        };
        let column_index = info.columns.iter().enumerate().map(|(i, e)| ((e.cx, e.cz), i)).collect();
        Ok(WorldScan { digest, info, column_index, access, fingerprint: Fingerprint::of(eden_bytes) })
    }

    /// The seek index's checkpoint count (0 for raw worlds and stored ZIP entries).
    pub fn checkpoints(&self) -> usize {
        match &self.access {
            ColumnAccess::Indexed { index, .. } => index.len(),
            ColumnAccess::Raw => 0,
        }
    }

    /// [`WorldScan::inspect_column`] without the JSON and `JsValue` wrapping.
    pub fn inspect(
        &self,
        eden_bytes: &[u8],
        x: i32,
        y: i32,
        mapping: &block_map::CompiledMapping,
    ) -> Result<inspect::ColumnInspection, String> {
        if !self.fingerprint.matches(eden_bytes) {
            return Err("inspect_column was given a different file from the one scanned".into());
        }
        let column = match self.column_index.get(&(x.div_euclid(16), y.div_euclid(16))) {
            Some(&i) => Some(self.access.read_column(eden_bytes, &self.info, i)?),
            None => None,
        };
        Ok(inspect::inspect(&self.info, column.as_deref().map(ColumnBands), x, y, mapping))
    }
}

/// Scan a `.eden` world's surface into a [`WorldScan`] handle, for the region-picker map.
/// Runs the *same* container-detection ladder as `convert()` (via `open_indexed_source`) so
/// raw/ZIP/gzip worlds are all scannable, not just raw ones.
#[wasm_bindgen]
pub fn scan_world(eden_bytes: &[u8]) -> Result<WorldScan, JsValue> {
    WorldScan::new(eden_bytes, CHECKPOINT_INTERVAL).map_err(|e| JsValue::from_str(&e))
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

/// The full Minecraft 1.12 registry (R.1) as JSON: one record per block, by its current
/// flattened name — `{name, legacy: {id, name}, properties, category, shapes, tags, rgb,
/// top_rgb}` (`working/rules-engine-plan-2026-10-30.md` §4.5). `properties` lists only what
/// 1.12 can store; `rgb` is `null` until `tools/gen_colors.py` has been run. Will replace
/// [`known_block_names_json`] once the picker moves over (U.3).
#[wasm_bindgen]
pub fn registry_json() -> String {
    mc112::registry_json()
}

/// The orientation table (Stage O.1) as JSON: per directional Eden id, its shape, family,
/// compass direction (north = map-up) and solid sides. See `orientation.rs`.
#[wasm_bindgen]
pub fn orientation_table_json() -> String {
    orientation::table_json()
}
