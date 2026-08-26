//! Static geometry export: OBJ, Source-Engine VMF, JSON block dump, MagicaVoxel `.vox`.
//!
//! Ported from VuencEdit (`~/eden-world-editor`)'s `export.rs`/`vmf_export.rs` — those four
//! formats don't belong in a desktop *editor*; this converter, which already reads a whole
//! `.eden` world once and writes a new format out, is their natural home. See
//! `working/PLAN-2026-08-22.md` Phase 9 and `AUDIT-2026-08-22.md` §4.
//!
//! ⚠️ **This does NOT touch [`crate::pipeline::WorldWriter`] — `Anvil112` remains its only
//! implementation, unchanged.** `AUDIT-2026-08-22.md` §4's "ship exactly one `WorldWriter`"
//! guardrail was about a *second Minecraft-version writer* (e.g. a 1.18+ Anvil target) —
//! these four formats don't write a Minecraft world at all, so they were never a candidate
//! for that trait in the first place. What *is* superseded is the plan doc's separate,
//! broader "don't add more exporters" framing: this phase adds four, deliberately routed
//! through a seam sized for what they actually need (buffer a bounded region once, then mesh
//! with full neighbour access) rather than forced through a one-column-at-a-time trait that
//! was never going to fit them.
//!
//! **Why not `WorldWriter`:** OBJ and VMF need face culling and greedy meshing across column
//! *boundaries*, but `WorldWriter::write_column` only ever sees one column at a time, with no
//! neighbour access. [`RegionCollector`] instead buffers a whole (bounded) region during one
//! streaming pass, then hands the fully-buffered [`RegionVoxels`] to a format-specific
//! `export()` function that has full neighbour access throughout.

pub mod json;
pub mod obj;
pub mod vmf;
pub mod vox;

use crate::region::Region;
use crate::source::ColumnSource;

/// Ceiling on the voxel volume one export may span, checked from the region's *declared*
/// dimensions before any buffering happens (so an oversized request fails instantly, not
/// after a full read-and-buffer pass).
///
/// Deliberately smaller than VuencEdit's `MAX_EXPORT_VOXELS` (256 million) — that number was
/// sized for desktop RAM. At roughly 2 bytes/voxel (`RegionVoxels`'s block + paint arrays)
/// plus mesh output on top, 256 M voxels is on the order of half a gigabyte before a single
/// triangle is emitted, which a browser tab does not reliably survive. 24 million keeps the
/// buffer (and a plausible worst-case mesh) comfortably inside a WASM heap.
pub const MAX_EXPORT_VOXELS: u64 = 24_000_000;

/// "1.6 trillion" / "24 million" / "12,800" — readable magnitudes for volume-limit messages.
/// Ported from VuencEdit's `export.rs::fmt_big`.
pub fn fmt_big(n: u64) -> String {
    const T: u64 = 1_000_000_000_000;
    const B: u64 = 1_000_000_000;
    const M: u64 = 1_000_000;
    if n >= T {
        format!("{:.1} trillion", n as f64 / T as f64)
    } else if n >= B {
        format!("{:.1} billion", n as f64 / B as f64)
    } else if n >= M {
        format!("{:.0} million", n as f64 / M as f64)
    } else {
        n.to_string()
    }
}

/// Block extents of a region, in Eden block coordinates. `w` tracks the region's X span,
/// `h` its Y span (Eden's *second horizontal* axis — the one `Region::cz_min/cz_max` and
/// `eden::DirEntry::cz` name `cz`, not vertical), `d` its Z span (vertical) — i.e. the
/// letters follow `RegionVoxels::get(x, y, z)`'s parameter order directly, not the
/// w/height-is-vertical/depth convention 3D file formats sometimes use internally (the OBJ
/// writer's own `ov()` axis remap is where that swap actually happens, once, at emission).
fn region_extents(region: &Region) -> Result<(usize, usize, usize), String> {
    if region.is_empty() {
        return Err("Region is empty (min bound above max bound) — nothing to export".into());
    }
    let w = (region.cx_max - region.cx_min + 1) as i64 * 16;
    let h = (region.cz_max - region.cz_min + 1) as i64 * 16;
    let d = (region.z_max - region.z_min + 1) as i64;
    Ok((w as usize, h as usize, d as usize))
}

/// Refuse an over-budget export up front, with the requested size spelled out — ported idiom
/// from VuencEdit's `check_export_volume`, which is what makes the refusal actionable rather
/// than a bare "too big".
pub fn check_export_volume(region: &Region, what: &str) -> Result<u64, String> {
    let (w, h, d) = region_extents(region)?;
    let volume = (w as u64).saturating_mul(h as u64).saturating_mul(d as u64);
    if volume > MAX_EXPORT_VOXELS {
        return Err(format!(
            "This region is {w}×{h}×{d} = {} blocks — more than the {} block {what} export \
             limit. Select a smaller region first.",
            fmt_big(volume),
            fmt_big(MAX_EXPORT_VOXELS),
        ));
    }
    Ok(volume)
}

/// A region's voxels, fully buffered in memory after one streaming pass ([`RegionCollector`]).
/// `get`'s signature deliberately mirrors VuencEdit's `get_block_at(world, x, y, z)` (see
/// `working/ported-from-vuencedit/export.rs`) so the ported meshers (`obj.rs`, `vmf.rs`) change
/// their block-accessor call at one site each rather than being rewritten.
#[derive(Debug)]
pub struct RegionVoxels {
    pub region: Region,
    pub w: usize,
    pub h: usize,
    pub d: usize,
    blocks: Vec<u8>,
    paints: Vec<u8>,
}

impl RegionVoxels {
    fn local_index(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let lx = x - self.region.cx_min * 16;
        let ly = y - self.region.cz_min * 16;
        let lz = z - self.region.z_min;
        if lx < 0 || ly < 0 || lz < 0 {
            return None;
        }
        let (lx, ly, lz) = (lx as usize, ly as usize, lz as usize);
        if lx >= self.w || ly >= self.h || lz >= self.d {
            return None;
        }
        Some((lz * self.h + ly) * self.w + lx)
    }

    /// Absolute Eden block coordinates. Out-of-range → `(0, 0)` air — this is what makes the
    /// mesher's neighbour lookups safe right at the region edge, no bounds-checking needed at
    /// every call site.
    pub fn get(&self, x: i32, y: i32, z: i32) -> (u8, u8) {
        match self.local_index(x, y, z) {
            Some(i) => (self.blocks[i], self.paints[i]),
            None => (0, 0),
        }
    }

    fn set(&mut self, x: i32, y: i32, z: i32, bt: u8, paint: u8) {
        if let Some(i) = self.local_index(x, y, z) {
            self.blocks[i] = bt;
            self.paints[i] = paint;
        }
    }
}

/// Buffers a [`Region`]'s voxels during one normal streaming pass over a [`ColumnSource`],
/// so a format's mesher can then run against the fully-buffered [`RegionVoxels`] with full
/// neighbour access — the whole point being that `ColumnSource::for_each_column` only ever
/// hands one column at a time, with no lookahead/lookbehind, which is fine for
/// `pipeline::WorldWriter` (which never needs a neighbour) but not for a face-culling mesher.
pub struct RegionCollector {
    voxels: RegionVoxels,
}

impl RegionCollector {
    pub fn new(region: Region) -> Result<Self, String> {
        let (w, h, d) = region_extents(&region)?;
        let n = w * h * d;
        Ok(RegionCollector {
            voxels: RegionVoxels { region, w, h, d, blocks: vec![0u8; n], paints: vec![0u8; n] },
        })
    }

    /// One pass over `src`; only columns inside `self.voxels.region` are buffered (mirrors
    /// `pipeline::convert_columns`'s column filter — the source still walks every column, only
    /// out-of-region ones are skipped rather than the loop breaking).
    pub fn collect<S: ColumnSource + ?Sized>(&mut self, src: &mut S) -> Result<(), String> {
        let region = self.voxels.region;
        src.for_each_column(&mut |entry, bands| {
            if !region.contains_column(entry.cx, entry.cz) {
                return;
            }
            for band in 0..bands.bands() {
                for ex in 0..16usize {
                    for ez in 0..16usize {
                        for ey in 0..16usize {
                            let abs_z = (band * 16 + ey) as i32;
                            if !region.contains_z(abs_z) {
                                continue;
                            }
                            let idx = crate::eden::eden_voxel_idx(ex, ez, ey);
                            let bt = bands.block(band, idx);
                            if bt == 0 {
                                continue; // already air in the zeroed buffer
                            }
                            let paint = bands.paint(band, idx);
                            let wx = entry.cx * 16 + ex as i32;
                            let wy = entry.cz * 16 + ez as i32;
                            self.voxels.set(wx, wy, abs_z, bt, paint);
                        }
                    }
                }
            }
        })?;
        Ok(())
    }

    pub fn into_voxels(self) -> RegionVoxels {
        self.voxels
    }
}

/// Build a fully-buffered [`RegionVoxels`] for `region` from `src` in one pass, after
/// checking the volume cap. The one entry point `lib.rs::export_region` and the tests use.
pub fn collect_region<S: ColumnSource + ?Sized>(src: &mut S, region: Region, what: &str) -> Result<RegionVoxels, String> {
    check_export_volume(&region, what)?;
    let mut collector = RegionCollector::new(region)?;
    collector.collect(src)?;
    Ok(collector.into_voxels())
}
