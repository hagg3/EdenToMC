//! The single conversion pipeline.
//!
//! `.eden` bytes reach here as a [`ColumnSource`]; Minecraft bytes leave through a
//! [`WorldWriter`]. Everything between — recentring, the voxel loop, the block map, the
//! report — exists exactly once, so a fix costs one edit rather than three.
//!
//! [`Anvil112`] is still the *only* [`WorldWriter`] — that part of `AUDIT-2026-08-22.md` §4
//! is unchanged; nothing added in Phase 9 implements this trait. Phase 9's four new static-
//! geometry exporters (OBJ/VMF/JSON/VOX, `crate::export`) don't write a Minecraft world at
//! all, so `WorldWriter` was never the right seam for them — they go through
//! `export::RegionCollector`/`RegionVoxels` instead, a seam sized for "buffer a bounded
//! region, then mesh with full neighbour access" rather than "stream one column at a time
//! into chunk NBT". See `export/mod.rs`'s module doc for why. What *is* superseded is the
//! older blanket "don't add more exporters" spirit behind that guardrail, not the trait
//! itself — `WorldWriter` did its job as a seam either way: a second thing entirely could be
//! added without touching this one.

use crate::anvil::AnvilArchive;
use crate::block_map::{CompiledMapping, Diagnostic, Mapping, McBlock};
use crate::mc112::{is_door, DOOR_UPPER};
use crate::eden::{anvil_voxel_idx, eden_voxel_idx, ColumnBands, WorldInfo};
use crate::region::Region;
use crate::source::ColumnSource;
use serde::{Deserialize, Serialize};
use std::io::Write;

/// What a conversion did. Returned by [`convert_columns`]; nothing consumes it yet
/// (Phase 7 surfaces it in the UI), but threading it through three separate pipelines
/// later would have cost far more than introducing it here.
#[derive(Clone, Debug, Default, Serialize)]
pub struct ConversionReport {
    pub world_name: String,
    /// `.eden` format version, read at byte 92.
    pub version: i32,
    pub chunks_per_column: usize,
    /// Which rule chose `chunks_per_column` — see [`crate::eden::ChunkSizeRule`].
    pub chunk_size_rule: String,
    pub directory_rows: usize,
    /// Directory rows that did not describe a column (bad offset, or the signs section
    /// the game appends inside the directory region).
    pub rejected_rows: usize,
    pub columns_converted: usize,
    /// Columns whose band data ran into the directory and were zero-filled.
    pub columns_truncated: usize,
    /// Columns that produced no non-air section and so were not written.
    pub columns_empty: usize,
    pub sections_written: usize,
    pub player_chunk_x: i32,
    pub player_chunk_z: i32,
    /// `(eden_block_type, voxel_count)` for types the mapping did not cover — they were
    /// converted to stone. Most frequent first.
    pub unknown_block_types: Vec<(u8, u64)>,
    /// Columns the source read but [`ConvertOptions::region`] excluded from the output
    /// (outside its chunk-granular XZ box). 0 when no region is set.
    pub columns_skipped_by_region: usize,
    /// Door halves written as air because the other half was not directly above/below
    /// (1.12 breaks a lone half on the first block update anyway). Counted on the output
    /// side, so it covers whatever the mapping turned into a door.
    pub orphan_door_halves: u64,
    /// Everything parsing and compiling the mapping found (R.2): rules skipped for errors,
    /// warnings, shadowed rules. Conversion goes ahead regardless (flag + skip).
    pub mapping_diagnostics: Vec<Diagnostic>,
}

/// User-facing conversion choices, both already judged in `AUDIT-2026-08-22.md` §2.4/§2.6:
/// defaults match what a converted-and-loaded world should look like, with the pre-Phase-5
/// behaviour kept as an opt-in.
///
/// `#[serde(default)]` (container-level, so it applies per-field via `Default::default()`
/// for whichever keys are absent) is what lets `convert()`'s `options_json` argument be one
/// evolving JSON blob instead of a growing list of positional WASM args (Phase 9) — an old
/// serialized payload, or one missing the new `region` key entirely, still parses to exactly
/// today's behaviour.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(default)]
pub struct ConvertOptions {
    /// `false` (default): void/superflat, so absent Eden chunks stay empty instead of
    /// vanilla overworld terrain. `true`: the old `generatorName: "default"` behaviour.
    pub vanilla_terrain: bool,
    /// `true` (default, pre-Phase-5 behaviour): every section is hard-lit (`SkyLight`
    /// 0xFF), so caves need no relight but are unrealistically bright. `false`: no light
    /// arrays, `LightPopulated: 0` — Minecraft relights on load.
    pub full_bright: bool,
    /// `None` (default): convert the whole world, byte-for-byte identical to pre-Phase-9
    /// output (`region_tests.rs::region_none_matches_region_covering_everything` pins
    /// this). `Some`: restrict to the region — chunk-granular in XZ, exact per-voxel in Z
    /// (see `region.rs`'s doc comment for why the two axes differ).
    pub region: Option<Region>,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions { vanilla_terrain: false, full_bright: true, region: None }
    }
}

/// Consumes converted columns and produces the files of a playable world.
pub trait WorldWriter {
    /// Write one column at *output* chunk coordinates. Returns the number of sections
    /// actually emitted (0 for an all-air column).
    fn write_column(&mut self, out_cx: i32, out_cz: i32, bands: ColumnBands<'_>) -> usize;

    /// Finish, yielding `(path, bytes)` pairs relative to the world root.
    fn into_files(self, info: &WorldInfo) -> Result<Vec<(String, Vec<u8>)>, String>;

    /// Eden block types the mapping did not cover, with the number of voxels of each,
    /// most frequent first. Reported rather than silently converted to stone.
    fn unknown_block_types(&self) -> Vec<(u8, u64)> {
        Vec::new()
    }

    /// Door halves dropped for want of a partner; see [`ConversionReport::orphan_door_halves`].
    fn orphan_door_halves(&self) -> u64 {
        0
    }

    /// The mapping's diagnostics; see [`ConversionReport::mapping_diagnostics`].
    fn mapping_diagnostics(&self) -> Vec<Diagnostic> {
        Vec::new()
    }
}

/// Minecraft Java Edition 1.12 (`DataVersion` 1343): numeric block IDs, Anvil regions.
/// The only shipped writer — 1.12 is the intended target, not a legacy accident
/// (`AUDIT-2026-08-22.md` §4).
pub struct Anvil112 {
    archive: AnvilArchive,
    mapping: CompiledMapping,
    options: ConvertOptions,
    /// Voxels seen per Eden block type the mapping has no entry for. Those become stone;
    /// counting them is what stops that being silent (`AUDIT-2026-08-22.md` §5.5).
    unknown_seen: [u64; 256],
    orphan_doors: u64,
}

impl Anvil112 {
    /// Compiles the mapping once. A broken rule doesn't stop the conversion: it was flagged
    /// when parsed, is skipped here, and is listed in the report's `mapping_diagnostics`.
    pub fn new(mapping: &Mapping, options: ConvertOptions) -> Self {
        Anvil112 {
            archive: AnvilArchive::new(options.full_bright),
            mapping: CompiledMapping::compile(mapping),
            options,
            unknown_seen: [0; 256],
            orphan_doors: 0,
        }
    }

    /// The block written at a column-local position, for looking at a door's partner.
    /// Outside the column's bands or the region's z range is air, as in the output.
    fn output_at(&self, bands: &ColumnBands<'_>, ex: usize, ez: usize, abs_z: i32) -> McBlock {
        if abs_z < 0 || abs_z >= (bands.bands() * 16) as i32 {
            return McBlock::AIR;
        }
        if let Some(region) = &self.options.region {
            if !region.contains_z(abs_z) {
                return McBlock::AIR;
            }
        }
        let (band, ey) = (abs_z as usize / 16, abs_z as usize % 16);
        let idx = eden_voxel_idx(ex, ez, ey);
        self.mapping.lookup(bands.block(band, idx), bands.paint(band, idx))
    }
}

/// What a door half `mc` is written as, given the mapped blocks directly below and above it;
/// `None` = a lone half, written as air (`orphan_door_halves`).
///
/// 1.12 needs a door's two halves stacked, lower under upper, **same door block**. An upper
/// half over a lower half of *any* door takes the lower half's block (plan §5.4, R.3): a rule
/// that re-blocks only the bottoms (66–69) still makes whole doors, rather than leaving
/// Classic's oak tops over spruce bottoms and orphaning both. Column-local — the partner is
/// always straight up or down, so this needs no neighbour window (Stage N). Classic is
/// unaffected: its doors are all oak.
pub(crate) fn door_half(mc: McBlock, below: McBlock, above: McBlock) -> Option<McBlock> {
    if mc.meta & DOOR_UPPER == 0 {
        (is_door(above.id) && above.meta & DOOR_UPPER != 0).then_some(mc)
    } else {
        (is_door(below.id) && below.meta & DOOR_UPPER == 0).then_some(McBlock::new(below.id, mc.meta))
    }
}

impl WorldWriter for Anvil112 {
    fn write_column(&mut self, out_cx: i32, out_cz: i32, bands: ColumnBands<'_>) -> usize {
        let mut sections: Vec<(u8, Vec<u8>, Vec<u8>)> = Vec::new();

        for band in 0..bands.bands() {
            let mut blks = vec![0u8; 4096];
            let mut data = vec![0u8; 2048];
            let mut has_blocks = false;

            for ex in 0..16usize {
                for ez in 0..16usize {
                    for ey in 0..16usize {
                        // ey is Eden's vertical axis here (see eden_voxel_idx's (x, z, y)
                        // naming, y vertical) — the absolute world z this voxel sits at.
                        let abs_z = (band * 16 + ey) as i32;
                        if let Some(region) = &self.options.region {
                            if !region.contains_z(abs_z) {
                                // Out-of-range z is air: skip before the block-mapping
                                // lookup, so it is not counted into unknown_block_types
                                // either.
                                continue;
                            }
                        }
                        let local_idx = eden_voxel_idx(ex, ez, ey);
                        let block_type = bands.block(band, local_idx);
                        let paint_byte = bands.paint(band, local_idx);
                        if block_type != 0 && !self.mapping.is_known(block_type) {
                            self.unknown_seen[block_type as usize] += 1;
                        }
                        let mut mc = self.mapping.lookup(block_type, paint_byte);
                        if mc.id == 0 {
                            continue;
                        }
                        if is_door(mc.id) {
                            let below = self.output_at(&bands, ex, ez, abs_z - 1);
                            let above = self.output_at(&bands, ex, ez, abs_z + 1);
                            match door_half(mc, below, above) {
                                Some(half) => mc = half,
                                None => {
                                    self.orphan_doors += 1;
                                    continue;
                                }
                            }
                        }
                        has_blocks = true;
                        let anvil_idx = anvil_voxel_idx(ex, ez, ey);
                        blks[anvil_idx] = mc.id;
                        // Metadata is a packed nibble array: low nibble first.
                        let nibble_idx = anvil_idx / 2;
                        if anvil_idx.is_multiple_of(2) {
                            data[nibble_idx] = (data[nibble_idx] & 0xF0) | (mc.meta & 0x0F);
                        } else {
                            data[nibble_idx] = (data[nibble_idx] & 0x0F) | ((mc.meta & 0x0F) << 4);
                        }
                    }
                }
            }

            if has_blocks {
                sections.push((band as u8, blks, data));
            }
        }

        let written = sections.len();
        self.archive.write_chunk(out_cx, out_cz, sections);
        written
    }

    fn unknown_block_types(&self) -> Vec<(u8, u64)> {
        let mut counts: Vec<(u8, u64)> = self
            .unknown_seen
            .iter()
            .enumerate()
            .filter(|(_, &n)| n > 0)
            .map(|(t, &n)| (t as u8, n))
            .collect();
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        counts
    }

    fn orphan_door_halves(&self) -> u64 {
        self.orphan_doors
    }

    fn mapping_diagnostics(&self) -> Vec<Diagnostic> {
        self.mapping.diagnostics().to_vec()
    }

    fn into_files(self, info: &WorldInfo) -> Result<Vec<(String, Vec<u8>)>, String> {
        // `home`, not `pos` — `pos` is the player's last position, `home` is spawn
        // (CLAUDE.md "Known output-side gaps"). Middle component is height, which is not
        // recentred (only chunk X/Z are); X/Z go through the same recentre as every block
        // in the world, or spawn would land outside the converted terrain.
        let (player_chunk_x, player_chunk_z) = info.player_chunk();
        let mut spawn_x = info.header.home_x as i32 - player_chunk_x * 16;
        let mut spawn_y = info.header.home_y as i32;
        let mut spawn_z = info.header.home_z as i32 - player_chunk_z * 16;
        // A region can exclude the player's actual home/spawn position — clamp spawn into
        // the region (in output/recentred block coords) rather than let it land in void.
        if let Some(region) = &self.options.region {
            let out_min_x = (region.cx_min - player_chunk_x) * 16;
            let out_max_x = (region.cx_max - player_chunk_x) * 16 + 15;
            let out_min_z = (region.cz_min - player_chunk_z) * 16;
            let out_max_z = (region.cz_max - player_chunk_z) * 16 + 15;
            spawn_x = spawn_x.clamp(out_min_x, out_max_x);
            spawn_z = spawn_z.clamp(out_min_z, out_max_z);
            // `+ 1`: a spawn *height* legitimately sits one above the topmost block (standing
            // on the surface), so a region whose z range exactly spans every block still must
            // not clip a spawn that was standing on the region's own top block — that would
            // make `region: None` vs. a fully block-covering region diverge (region_tests.rs's
            // `region_none_matches_region_covering_everything`), even though no block was
            // excluded.
            spawn_y = spawn_y.clamp(region.z_min, region.z_max + 1);
        }
        let level_dat = crate::level_dat::build_level_dat(
            &info.header.name,
            info.header.seed,
            spawn_x,
            spawn_y,
            spawn_z,
            self.options.vanilla_terrain,
        );
        let mut files = vec![("level.dat".to_string(), level_dat)];
        files.extend(self.archive.into_files());
        Ok(files)
    }
}

/// Walk every column of `src` through `writer`, recentring on the player's column.
///
/// `region`, when set, restricts *emitted* columns to its chunk-granular XZ box —
/// `Region::contains_column` is checked against the column's *absolute* Eden chunk
/// coordinates (`entry.cx`/`cz`, before recentring). The Z filter lives inside
/// `Anvil112::write_column` instead, since it needs the region on `ConvertOptions`, not
/// here; see `region.rs`'s doc comment for why the two axes are filtered in different
/// places. The source still walks past an excluded column instead of the loop breaking —
/// skipping a `for_each_column` callback does not affect the source's own offset tracking
/// for later columns (see `eden.rs`'s `WorldInfo::readable_bytes`), so this is safe, unlike
/// prefiltering `WorldInfo::columns` would be.
pub fn convert_columns<S: ColumnSource + ?Sized, W: WorldWriter>(
    src: &mut S,
    writer: &mut W,
    region: Option<&Region>,
) -> Result<ConversionReport, String> {
    let (player_chunk_x, player_chunk_z) = src.info().player_chunk();

    let mut sections_written = 0usize;
    let mut columns_empty = 0usize;
    let mut columns_skipped_by_region = 0usize;
    let stats = src.for_each_column(&mut |entry, bands| {
        if let Some(region) = region {
            if !region.contains_column(entry.cx, entry.cz) {
                columns_skipped_by_region += 1;
                return;
            }
        }
        // Chunks are re-centred on the player's column, so output region filenames are
        // a function of `pos` as well as of the Eden chunk coordinates.
        let written = writer.write_column(entry.cx - player_chunk_x, entry.cz - player_chunk_z, bands);
        sections_written += written;
        if written == 0 {
            columns_empty += 1;
        }
    })?;

    let info = src.info();
    Ok(ConversionReport {
        world_name: info.header.name.clone(),
        version: info.header.version,
        chunks_per_column: info.chunks_per_column,
        chunk_size_rule: info.chunk_size_rule.as_str().to_string(),
        directory_rows: info.directory_rows,
        rejected_rows: info.rejected_rows,
        columns_converted: stats.read,
        columns_truncated: stats.truncated,
        columns_empty,
        sections_written,
        player_chunk_x,
        player_chunk_z,
        unknown_block_types: writer.unknown_block_types(),
        columns_skipped_by_region,
        orphan_door_halves: writer.orphan_door_halves(),
        mapping_diagnostics: writer.mapping_diagnostics(),
    })
}

/// Read a source to completion with the 1.12 writer and package the result.
pub fn convert_source<S: ColumnSource + ?Sized>(
    src: &mut S,
    mapping: Mapping,
    options: ConvertOptions,
) -> Result<(Vec<u8>, ConversionReport), String> {
    let region = options.region;
    let mut writer = Anvil112::new(&mapping, options);
    let report = convert_columns(src, &mut writer, region.as_ref())?;
    let files = writer.into_files(src.info())?;
    Ok((package_zip(files)?, report))
}

/// Pack world files into the `.zip` the browser downloads.
pub fn package_zip(files: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, String> {
    let mut zip_buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut zip_buf);
        let options = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        // Hoisted out of the per-file loop (was: one `add_directory` call per region
        // file, so every output ZIP had a duplicate `region/` entry — some strict
        // unzippers reject that).
        let mut dirs_added: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (name, _) in &files {
            if let Some((dir, _)) = name.rsplit_once('/') {
                if dirs_added.insert(dir.to_string()) {
                    zip.add_directory(format!("{dir}/"), options).map_err(|e| e.to_string())?;
                }
            }
        }

        for (name, bytes) in files {
            zip.start_file(&name, options).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }

        zip.finish().map_err(|e| e.to_string())?;
    }
    Ok(zip_buf.into_inner())
}
