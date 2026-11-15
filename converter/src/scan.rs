//! One streaming pass that builds a [`crate::digest::WorldDigest`] — the world-scan half of
//! Phase 9's region-picker map. No [`crate::pipeline::WorldWriter`] involved; this walks
//! columns the same way `pipeline::convert_columns` does, but samples instead of converts.

use crate::digest::{band_top, WorldDigest};
use crate::pipeline::ConversionReport;
use crate::source::ColumnSource;

/// Walk every column of `src` once, sampling each into a freshly-sized [`WorldDigest`].
///
/// The sample step is chosen up front from `src.info()` alone (column count + chunk bounding
/// box, both known from the directory before any column body is read), so the whole thing is
/// exactly one pass — no re-scan to "fix" the step after the fact.
pub fn scan_source<S: ColumnSource + ?Sized>(src: &mut S) -> Result<WorldDigest, String> {
    let info = src.info();
    let bands = info.chunks_per_column;
    let num_columns = info.columns.len();

    let (mut cx_min, mut cz_min, mut cx_max, mut cz_max) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for e in &info.columns {
        cx_min = cx_min.min(e.cx);
        cx_max = cx_max.max(e.cx);
        cz_min = cz_min.min(e.cz);
        cz_max = cz_max.max(e.cz);
    }
    if num_columns == 0 {
        return Err("No columns to scan".into());
    }
    let chunk_bbox = (cx_min, cz_min, cx_max, cz_max);
    let step = WorldDigest::choose_step(num_columns, bands, chunk_bbox);
    let grid = 16 / step;

    let world_name = info.header.name.clone();
    let version = info.header.version;
    let chunk_size_rule = info.chunk_size_rule.as_str().to_string();
    let directory_rows = info.directory_rows;
    let rejected_rows = info.rejected_rows;
    let (player_chunk_x, player_chunk_z) = info.player_chunk();

    let mut digest = WorldDigest::new(step, bands, chunk_bbox, ConversionReport::default());

    let mut columns_read = 0usize;
    let stats = src.for_each_column(&mut |entry, column_bands| {
        columns_read += 1;
        for sy in 0..grid {
            for sx in 0..grid {
                // Point sampling (not averaging), matching this codebase's LOD convention
                // (see VuencEdit's documented tile-LOD rule) — the sample is exactly the
                // block at the grid cell's origin corner.
                let ex = (sx * step) as usize;
                let ez = (sy * step) as usize;
                for band in 0..column_bands.bands() {
                    let sample = band_top(&column_bands, band, ex, ez);
                    digest.set_sample(entry.cx, entry.cz, sx, sy, band, sample);
                }
            }
        }
    })?;

    digest.report = ConversionReport {
        world_name,
        version,
        chunks_per_column: bands,
        chunk_size_rule,
        directory_rows,
        rejected_rows,
        columns_converted: columns_read,
        columns_truncated: stats.truncated,
        columns_empty: 0,
        sections_written: 0,
        player_chunk_x,
        player_chunk_z,
        unknown_block_types: Vec::new(),
        columns_skipped_by_region: 0,
        orphan_door_halves: 0,
        mapping_diagnostics: Vec::new(),
    };

    Ok(digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SliceSource;

    /// Minimal single-column 64z fixture, mirroring `fixtures.rs`'s helper shape.
    fn make_single_column_world() -> Vec<u8> {
        const HEADER: usize = 192;
        const CHUNK: usize = 32768; // 4 bands * 8192
        const ENTRY: usize = 16;
        let dir_off = (HEADER + CHUNK) as u64;
        let mut b = vec![0u8; HEADER + CHUNK + ENTRY];
        b[32..40].copy_from_slice(&dir_off.to_le_bytes());
        // name at 40..90 stays zero; version=4 (legacy) at 92..96
        b[92..96].copy_from_slice(&4i32.to_le_bytes());
        // one solid stone (type 2) column: band 0, all cells, y (ey) = 0 only, so top_z_local=0
        for ex in 0..16usize {
            for ez in 0..16usize {
                let idx = crate::eden::eden_voxel_idx(ex, ez, 0);
                b[HEADER + idx] = 2; // stone
            }
        }
        // directory: one row (cx=0, cy=0, offset=HEADER)
        let dir_pos = HEADER + CHUNK;
        b[dir_pos..dir_pos + 4].copy_from_slice(&0i32.to_le_bytes());
        b[dir_pos + 4..dir_pos + 8].copy_from_slice(&0i32.to_le_bytes());
        b[dir_pos + 8..dir_pos + 16].copy_from_slice(&(HEADER as u64).to_le_bytes());
        b
    }

    #[test]
    fn scan_single_column_records_expected_top() {
        let data = make_single_column_world();
        let mut src = SliceSource::new(&data).expect("valid fixture");
        let digest = scan_source(&mut src).expect("scan succeeds");
        assert_eq!(digest.bands, 4);
        assert_eq!(digest.chunk_bbox, (0, 0, 0, 0));
        let img = crate::digest::render_map(&digest, 0, 63);
        assert_eq!(img.width, digest.grid_side());
        assert_eq!(img.height, digest.grid_side());
        // Every pixel should be opaque stone-coloured (alpha 255).
        assert!(img.rgba.chunks(4).all(|px| px[3] == 255));
    }

    #[test]
    fn scan_map_transparent_outside_z_range() {
        let data = make_single_column_world();
        let mut src = SliceSource::new(&data).expect("valid fixture");
        let digest = scan_source(&mut src).expect("scan succeeds");
        // The recorded stone top is at z=0; a range starting above it should show nothing.
        let img = crate::digest::render_map(&digest, 10, 63);
        assert!(img.rgba.chunks(4).all(|px| px[3] == 0));
    }
}
