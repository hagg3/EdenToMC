//! The single conversion pipeline.
//!
//! `.eden` bytes reach here as a [`ColumnSource`]; Minecraft bytes leave through a
//! [`WorldWriter`]. Everything between — recentring, the voxel loop, the block map, the
//! report — exists exactly once, so a fix costs one edit rather than three.
//!
//! [`Anvil112`] is deliberately the *only* writer. The trait is a seam for a future
//! exporter, not an invitation to write one now (see `AUDIT-2026-08-22.md` §4).

use crate::anvil::AnvilArchive;
use crate::block_map::{BlockMapping, CompiledMapping};
use crate::eden::{anvil_voxel_idx, eden_voxel_idx, ColumnBands, WorldInfo};
use crate::source::ColumnSource;
use serde::Serialize;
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
}

/// User-facing conversion choices, both already judged in `AUDIT-2026-08-22.md` §2.4/§2.6:
/// defaults match what a converted-and-loaded world should look like, with the pre-Phase-5
/// behaviour kept as an opt-in.
#[derive(Clone, Copy, Debug)]
pub struct ConvertOptions {
    /// `false` (default): void/superflat, so absent Eden chunks stay empty instead of
    /// vanilla overworld terrain. `true`: the old `generatorName: "default"` behaviour.
    pub vanilla_terrain: bool,
    /// `true` (default, pre-Phase-5 behaviour): every section is hard-lit (`SkyLight`
    /// 0xFF), so caves need no relight but are unrealistically bright. `false`: no light
    /// arrays, `LightPopulated: 0` — Minecraft relights on load.
    pub full_bright: bool,
}

impl Default for ConvertOptions {
    fn default() -> Self {
        ConvertOptions { vanilla_terrain: false, full_bright: true }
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
}

impl Anvil112 {
    /// Fails if the mapping names a Minecraft block or property value [`crate::mc112`]
    /// does not model — a typo in an imported mapping surfaces here, before any voxel is
    /// written, rather than as silent stone.
    pub fn new(mapping: &BlockMapping, options: ConvertOptions) -> Result<Self, String> {
        Ok(Anvil112 {
            archive: AnvilArchive::new(options.full_bright),
            mapping: CompiledMapping::compile(mapping)?,
            options,
            unknown_seen: [0; 256],
        })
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
                        let local_idx = eden_voxel_idx(ex, ez, ey);
                        let block_type = bands.block(band, local_idx);
                        let paint_byte = bands.paint(band, local_idx);
                        if block_type != 0 && !self.mapping.is_known(block_type) {
                            self.unknown_seen[block_type as usize] += 1;
                        }
                        let mc = self.mapping.lookup(block_type, paint_byte);
                        if mc.id == 0 {
                            continue;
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

    fn into_files(self, info: &WorldInfo) -> Result<Vec<(String, Vec<u8>)>, String> {
        // `home`, not `pos` — `pos` is the player's last position, `home` is spawn
        // (CLAUDE.md "Known output-side gaps"). Middle component is height, which is not
        // recentred (only chunk X/Z are); X/Z go through the same recentre as every block
        // in the world, or spawn would land outside the converted terrain.
        let (player_chunk_x, player_chunk_z) = info.player_chunk();
        let spawn_x = info.header.home_x as i32 - player_chunk_x * 16;
        let spawn_z = info.header.home_z as i32 - player_chunk_z * 16;
        let level_dat = crate::level_dat::build_level_dat(
            &info.header.name,
            info.header.seed,
            spawn_x,
            info.header.home_y as i32,
            spawn_z,
            self.options.vanilla_terrain,
        );
        let mut files = vec![("level.dat".to_string(), level_dat)];
        files.extend(self.archive.into_files());
        Ok(files)
    }
}

/// Walk every column of `src` through `writer`, recentring on the player's column.
pub fn convert_columns<S: ColumnSource + ?Sized, W: WorldWriter>(
    src: &mut S,
    writer: &mut W,
) -> Result<ConversionReport, String> {
    let (player_chunk_x, player_chunk_z) = src.info().player_chunk();

    let mut sections_written = 0usize;
    let mut columns_empty = 0usize;
    let stats = src.for_each_column(&mut |entry, bands| {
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
    })
}

/// Read a source to completion with the 1.12 writer and package the result.
pub fn convert_source<S: ColumnSource + ?Sized>(
    src: &mut S,
    mapping: BlockMapping,
    options: ConvertOptions,
) -> Result<(Vec<u8>, ConversionReport), String> {
    let mut writer = Anvil112::new(&mapping, options)?;
    let report = convert_columns(src, &mut writer)?;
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
