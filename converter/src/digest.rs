//! A cached, sampled summary of a world's surface, built by one streaming pass
//! ([`crate::scan::scan_source`]) so the web app's Z-range slider can re-render the 2D map on
//! every tick without re-reading the `.eden` file (Phase 9).
//!
//! Per sampled block-column, per band, we keep only the topmost solid voxel — 3 bytes
//! `(top_z_local, block_type, paint)`. That is deliberately *not* a full per-voxel occupancy
//! record: with 16 bands and up to (16/step)² samples per chunk, a full bitmask would double
//! digest memory for a benefit ([`render_map`] getting an exact rather than approximate cut)
//! that only matters for one band per column, exactly at the cut plane. See `render_map`'s
//! doc comment for the precise, documented shape of that approximation.

use crate::eden::ColumnBands;
use crate::pipeline::ConversionReport;
use std::collections::HashMap;

/// Soft cap on total digest memory. 48 MiB keeps a worst-case dense 256z world's digest well
/// inside a browser tab's comfortable WASM-heap headroom even alongside the rest of the app.
pub const DIGEST_BUDGET_BYTES: usize = 48 * 1024 * 1024;

/// Independent cap on the *raster* the chosen step implies (`chunk_bbox_side * 16 / step` per
/// side). A sparse world can have a tiny digest (few columns) but a huge bounding box — e.g. two
/// isolated builds a thousand chunks apart — and without this second bound the byte budget alone
/// would still pick `step = 1` and imply a ruinous multi-hundred-megapixel bitmap.
pub const MAX_RASTER_SIDE: u32 = 4096;

/// Blocks-per-sample candidates, smallest (most detail) first. Each must divide 16 evenly so a
/// chunk's sample grid tiles exactly — `16/step` is always an integer.
const STEP_CANDIDATES: [u32; 5] = [1, 2, 4, 8, 16];

/// One sampled column's summary, one band: `top_z_local` is `0..16` (the highest solid voxel's
/// local-to-band z) or `255` meaning "no solid voxel in this band at this sample".
type BandSample = (u8, u8, u8); // (top_z_local, block_type, paint)

/// A world's sampled surface, built once and reused across every `render_map` call the Z-range
/// slider triggers. See the module doc comment for the documented accuracy trade-off.
pub struct WorldDigest {
    /// Blocks per sample, one of [`STEP_CANDIDATES`]; `16 / step` samples per chunk side.
    pub step: u32,
    pub bands: usize,
    /// `(cx_min, cz_min, cx_max, cz_max)` over the world's actual columns.
    pub chunk_bbox: (i32, i32, i32, i32),
    /// `(cx, cz) → samples`, row-major `(sy * grid_side + sx) * bands + band`, 3 bytes each
    /// (`BandSample`). `grid_side = 16 / step`. Absent key = unsampled/nonexistent column, which
    /// `render_map` treats as fully transparent (a genuine void in the world reads as a void on
    /// the map).
    columns: HashMap<(i32, i32), Vec<u8>>,
    pub report: ConversionReport,
}

impl WorldDigest {
    /// Empty digest with the given shape, ready for `scan.rs` to fill via `set_sample`.
    pub fn new(step: u32, bands: usize, chunk_bbox: (i32, i32, i32, i32), report: ConversionReport) -> Self {
        WorldDigest { step, bands, chunk_bbox, columns: HashMap::new(), report }
    }

    pub fn grid_side(&self) -> u32 {
        16 / self.step
    }

    /// Picks the smallest step (most detail) satisfying both the byte budget and the raster-side
    /// cap, given the world's actual column count and chunk bounding box. Falls back to the
    /// coarsest candidate (16) if even that overshoots — the raster is still capped, just at
    /// lower fidelity, rather than refusing to scan at all.
    pub fn choose_step(num_columns: usize, bands: usize, chunk_bbox: (i32, i32, i32, i32)) -> u32 {
        let (cx_min, cz_min, cx_max, cz_max) = chunk_bbox;
        let chunks_x = (cx_max - cx_min + 1).max(1) as u64;
        let chunks_z = (cz_max - cz_min + 1).max(1) as u64;
        let bytes_per_sample = 3 * bands as u64;

        let mut chosen = *STEP_CANDIDATES.last().unwrap();
        for &step in &STEP_CANDIDATES {
            let grid_side = (16 / step) as u64;
            let total_bytes = num_columns as u64 * grid_side * grid_side * bytes_per_sample;
            let raster_x = chunks_x * grid_side;
            let raster_z = chunks_z * grid_side;
            if total_bytes <= DIGEST_BUDGET_BYTES as u64
                && raster_x <= MAX_RASTER_SIDE as u64
                && raster_z <= MAX_RASTER_SIDE as u64
            {
                chosen = step;
                break;
            }
        }
        chosen
    }

    fn sample_offset(&self, sx: u32, sy: u32, band: usize) -> usize {
        let grid = self.grid_side() as usize;
        ((sy as usize * grid + sx as usize) * self.bands + band) * 3
    }

    /// Record one sampled column-cell's topmost solid voxel in `band`. `sx`/`sy` are grid
    /// indices `0..grid_side()`.
    pub fn set_sample(&mut self, cx: i32, cz: i32, sx: u32, sy: u32, band: usize, sample: BandSample) {
        let off = self.sample_offset(sx, sy, band);
        // Precompute the buffer length as a plain value (not a `self.field` access) before the
        // closure, so `.entry(..).or_insert_with(..)`'s mutable borrow of `self.columns` doesn't
        // need to coexist with any borrow of `self` inside the closure.
        let buf_len = self.grid_side() as usize * self.grid_side() as usize * self.bands * 3;
        let buf = self.columns.entry((cx, cz)).or_insert_with(|| vec![0u8; buf_len]);
        let (top_local, bt, paint) = sample;
        buf[off] = top_local;
        buf[off + 1] = bt;
        buf[off + 2] = paint;
    }

    fn sample(&self, cx: i32, cz: i32, sx: u32, sy: u32, band: usize) -> Option<BandSample> {
        let buf = self.columns.get(&(cx, cz))?;
        let off = self.sample_offset(sx, sy, band);
        Some((buf[off], buf[off + 1], buf[off + 2]))
    }

    /// Whichever band, scanning from the top down, has a recorded top that lands inside
    /// `[z_min, z_max]` — see `render_map`'s doc comment for why "inside" (not "at or below")
    /// is the right test and what it costs in accuracy.
    fn visible_at(&self, cx: i32, cz: i32, sx: u32, sy: u32, z_min: i32, z_max: i32) -> Option<(u8, u8, i32)> {
        for band in (0..self.bands).rev() {
            if let Some((top_local, bt, paint)) = self.sample(cx, cz, sx, sy, band) {
                if top_local == 255 {
                    continue;
                }
                let abs_z = band as i32 * 16 + top_local as i32;
                if abs_z >= z_min && abs_z <= z_max {
                    return Some((bt, paint, abs_z));
                }
            }
        }
        None
    }
}

/// An in-memory RGBA raster, row-major, top row first.
pub struct MapImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Render the map for a given inclusive Z range, `[z_min, z_max]`.
///
/// Per raster pixel: find the highest band whose recorded top lands *inside* the range (see
/// [`WorldDigest::visible_at`]); colour via [`crate::colors::block_color`]; apply a cheap relief
/// shade from the height difference against the north and west neighbour pixels (±~18%
/// luminance) so terrain reads as terrain rather than a flat colour field. A column with no
/// sample in range — including one absent from the digest entirely — is fully transparent, so
/// voids in the world read as voids on the map.
///
/// ⚠️ **Known, documented approximation**: because [`WorldDigest`] keeps only each band's
/// topmost solid voxel and not a full occupancy mask, a Z cut landing *inside* a band (rather
/// than exactly at its recorded top) makes that band's content invisible even where part of it
/// really does sit inside `[z_min, z_max]` — the pixel falls through to whatever the next band
/// down shows, or transparency. This under-reports a column's visible height by at most 15
/// blocks, and only in the one band the cut actually lands in; every other band is exact. This
/// is a *preview* artefact only — the real per-voxel `region_z_range` filter used by the actual
/// conversion/export path (`pipeline::Anvil112::write_column`, `export::RegionCollector`) has no
/// such approximation. A 32-byte occupancy mask per sample (one bit per voxel in a band) would
/// close this gap and roughly double digest memory; not worth it for a preview map.
pub fn render_map(d: &WorldDigest, z_min: i32, z_max: i32) -> MapImage {
    let (cx_min, cz_min, cx_max, cz_max) = d.chunk_bbox;
    let grid = d.grid_side();
    let chunks_x = (cx_max - cx_min + 1).max(0) as u32;
    let chunks_z = (cz_max - cz_min + 1).max(0) as u32;
    let width = chunks_x * grid;
    let height = chunks_z * grid;

    if width == 0 || height == 0 {
        return MapImage { width: 0, height: 0, rgba: Vec::new() };
    }

    // Per-pixel absolute height (for shading) and colour, computed once so the north/west
    // shading pass can look up already-resolved neighbours without recomputing them.
    let mut heights: Vec<i32> = vec![i32::MIN; (width * height) as usize];
    let mut colors: Vec<[u8; 3]> = vec![[0, 0, 0]; (width * height) as usize];
    let mut opaque: Vec<bool> = vec![false; (width * height) as usize];

    let sky = 0u8; // digest doesn't carry sky colour context; grass falls back to the default.

    for cz_off in 0..chunks_z {
        let cz = cz_min + cz_off as i32;
        for cx_off in 0..chunks_x {
            let cx = cx_min + cx_off as i32;
            for sy in 0..grid {
                for sx in 0..grid {
                    let px = cx_off * grid + sx;
                    let py = cz_off * grid + sy;
                    let idx = (py * width + px) as usize;
                    if let Some((bt, paint, abs_z)) = d.visible_at(cx, cz, sx, sy, z_min, z_max) {
                        heights[idx] = abs_z;
                        colors[idx] = crate::colors::block_color(bt, paint, sky);
                        opaque[idx] = true;
                    }
                }
            }
        }
    }

    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for py in 0..height {
        for px in 0..width {
            let idx = (py * width + px) as usize;
            let out = idx * 4;
            if !opaque[idx] {
                continue; // stays [0,0,0,0] — transparent
            }
            let h = heights[idx];
            let north = if py > 0 { let i = ((py - 1) * width + px) as usize; if opaque[i] { Some(heights[i]) } else { None } } else { None };
            let west = if px > 0 { let i = (py * width + px - 1) as usize; if opaque[i] { Some(heights[i]) } else { None } } else { None };
            let dz_n = (h - north.unwrap_or(h)) as f32;
            let dz_w = (h - west.unwrap_or(h)) as f32;
            let slope = (dz_n + dz_w).clamp(-8.0, 8.0) / 8.0; // -1..1
            let factor = 1.0 + slope * 0.18;
            let [r, g, b] = colors[idx];
            rgba[out] = (r as f32 * factor).clamp(0.0, 255.0) as u8;
            rgba[out + 1] = (g as f32 * factor).clamp(0.0, 255.0) as u8;
            rgba[out + 2] = (b as f32 * factor).clamp(0.0, 255.0) as u8;
            rgba[out + 3] = 255;
        }
    }

    MapImage { width, height, rgba }
}

/// The Eden block type shown at each map pixel for `[z_min, z_max]` — same raster and same
/// visibility rule as [`render_map`], one byte per pixel, `0` where the pixel is transparent.
/// Lets the web map overlay orientation arrows on directional tops (Stage O.3) without
/// re-deriving which band is visible.
pub fn render_ids(d: &WorldDigest, z_min: i32, z_max: i32) -> Vec<u8> {
    let (cx_min, cz_min, cx_max, cz_max) = d.chunk_bbox;
    let grid = d.grid_side();
    let chunks_x = (cx_max - cx_min + 1).max(0) as u32;
    let chunks_z = (cz_max - cz_min + 1).max(0) as u32;
    let width = chunks_x * grid;
    let mut ids = vec![0u8; (width * chunks_z * grid) as usize];
    for cz_off in 0..chunks_z {
        for cx_off in 0..chunks_x {
            let (cx, cz) = (cx_min + cx_off as i32, cz_min + cz_off as i32);
            for sy in 0..grid {
                for sx in 0..grid {
                    if let Some((bt, _, _)) = d.visible_at(cx, cz, sx, sy, z_min, z_max) {
                        ids[((cz_off * grid + sy) * width + cx_off * grid + sx) as usize] = bt;
                    }
                }
            }
        }
    }
    ids
}

/// Topmost solid voxel's local-to-band z (`0..16`) in `bands`' band `band`, or `255` if the
/// band has no solid voxel at this in-band `(ex, ez)` column. Shared by `scan.rs`'s per-column
/// loop.
pub fn band_top(bands: &ColumnBands<'_>, band: usize, ex: usize, ez: usize) -> BandSample {
    for ey in (0..16usize).rev() {
        let idx = crate::eden::eden_voxel_idx(ex, ez, ey);
        let bt = bands.block(band, idx);
        if bt != 0 {
            let paint = bands.paint(band, idx);
            return (ey as u8, bt, paint);
        }
    }
    (255, 0, 0)
}

