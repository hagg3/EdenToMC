//! A user-selected sub-volume of a world, for region-restricted conversion/export (Phase 9).
//!
//! Deliberately **asymmetric** in granularity:
//!
//! * **XZ is chunk-granular.** A column is the atomic unit the `.eden` format stores and
//!   [`crate::pipeline::convert_columns`]/[`crate::source::ColumnSource`] stream — filtering
//!   at any finer grain would mean decoding a column and then throwing part of it away, for
//!   no accuracy gain (see [`Region::contains_column`]'s use in the pipeline: it decides
//!   whether to *emit* a column, after the source has already had to read it in full).
//! - **Z is block-granular.** The band loop already visits every voxel once per column, so
//!   filtering per-voxel there is free — no extra pass, no extra decode. See
//!   `Anvil112::write_column`'s per-voxel z-range check.
//!
//! State this asymmetry in the UI too, not just here: a region box on the 2D map snaps to
//! the 16-block chunk grid, but the Z-range sliders are exact to the block.

use serde::{Deserialize, Serialize};

/// A rectangular sub-volume: chunk-granular in XZ (inclusive), block-granular in Z (inclusive).
///
/// "Z" here is Eden's *vertical* axis (named `z` throughout this converter's Eden-side code,
/// even though it becomes Minecraft Y) — not to be confused with Eden's second horizontal
/// axis, which this struct's `cz`/chunk-Z fields refer to instead. See `eden.rs`'s axis note.
// Field names deliberately match the Rust names verbatim (snake_case) rather than
// camelCasing for JS, consistent with `block_map::BlockMapping`'s existing convention — the
// mapping/options JSON schemas in this crate are snake_case throughout, unlike Tauri's IPC
// (VuencEdit's convention, not this crate's).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Region {
    /// Inclusive, in Eden *chunk* coords (matching `DirEntry::cx`/`cz`, i.e. absolute —
    /// not yet recentred on the player). A column is all-or-nothing: 16×16 blocks.
    pub cx_min: i32,
    pub cx_max: i32,
    pub cz_min: i32,
    pub cz_max: i32,
    /// Inclusive, in Eden *block* coords (vertical). Filtered per voxel, so exact.
    pub z_min: i32,
    pub z_max: i32,
}

impl Region {
    /// A region has no volume — and so must be treated as excluding everything, not
    /// everything's complement — when either axis's bounds are inverted.
    pub fn is_empty(&self) -> bool {
        self.cx_min > self.cx_max || self.cz_min > self.cz_max || self.z_min > self.z_max
    }

    pub fn contains_column(&self, cx: i32, cz: i32) -> bool {
        !self.is_empty()
            && cx >= self.cx_min
            && cx <= self.cx_max
            && cz >= self.cz_min
            && cz <= self.cz_max
    }

    pub fn contains_z(&self, z: i32) -> bool {
        !self.is_empty() && z >= self.z_min && z <= self.z_max
    }

    /// True when this region cannot exclude anything in the world — used to prove the no-op
    /// case (`region: None`, or a region this wide, must byte-for-byte match today's
    /// unfiltered output). `chunk_bbox` is `(cx_min, cz_min, cx_max, cz_max)` over the
    /// world's actual columns, `world_max_z` the top of its tallest band (63 or 255).
    pub fn covers_all(&self, world_max_z: i32, chunk_bbox: (i32, i32, i32, i32)) -> bool {
        let (bx_min, bz_min, bx_max, bz_max) = chunk_bbox;
        !self.is_empty()
            && self.cx_min <= bx_min
            && self.cx_max >= bx_max
            && self.cz_min <= bz_min
            && self.cz_max >= bz_max
            && self.z_min <= 0
            && self.z_max >= world_max_z
    }

    /// A region covering every possible chunk coordinate and the full `[0, world_max_z]`
    /// vertical range — the "whole world" reset button's target, and what an omitted region
    /// (`None`) is logically equivalent to.
    pub fn whole_world(world_max_z: i32) -> Region {
        Region {
            cx_min: i32::MIN,
            cx_max: i32::MAX,
            cz_min: i32::MIN,
            cz_max: i32::MAX,
            z_min: 0,
            z_max: world_max_z,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_column_respects_all_four_edges() {
        let r = Region { cx_min: 2, cx_max: 5, cz_min: -3, cz_max: 1, z_min: 0, z_max: 63 };
        assert!(r.contains_column(2, -3));
        assert!(r.contains_column(5, 1));
        assert!(r.contains_column(3, 0));
        assert!(!r.contains_column(1, 0));
        assert!(!r.contains_column(6, 0));
        assert!(!r.contains_column(3, -4));
        assert!(!r.contains_column(3, 2));
    }

    #[test]
    fn contains_z_is_inclusive() {
        let r = Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 10, z_max: 20 };
        assert!(r.contains_z(10));
        assert!(r.contains_z(20));
        assert!(!r.contains_z(9));
        assert!(!r.contains_z(21));
    }

    #[test]
    fn empty_region_contains_nothing() {
        let r = Region { cx_min: 5, cx_max: 2, cz_min: 0, cz_max: 0, z_min: 0, z_max: 63 };
        assert!(r.is_empty());
        assert!(!r.contains_column(3, 0));
        assert!(!r.contains_z(0));
        assert!(!r.covers_all(63, (0, 0, 0, 0)));
    }

    #[test]
    fn covers_all_true_only_when_no_column_or_z_could_be_excluded() {
        let bbox = (0, 0, 10, 10);
        assert!(Region::whole_world(255).covers_all(255, bbox));
        let tight = Region { cx_min: 0, cx_max: 10, cz_min: 0, cz_max: 10, z_min: 0, z_max: 255 };
        assert!(tight.covers_all(255, bbox));
        let missing_one_chunk = Region { cx_min: 0, cx_max: 9, cz_min: 0, cz_max: 10, z_min: 0, z_max: 255 };
        assert!(!missing_one_chunk.covers_all(255, bbox));
        let missing_z = Region { cx_min: 0, cx_max: 10, cz_min: 0, cz_max: 10, z_min: 0, z_max: 254 };
        assert!(!missing_z.covers_all(255, bbox));
    }
}
