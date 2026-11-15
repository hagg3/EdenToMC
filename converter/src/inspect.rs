//! Column inspector (Stage O.4): one block column, top-down, with what each run of blocks
//! converts to. `WorldScan::inspect_column` in `lib.rs` reads the column (via
//! [`crate::seek::ColumnAccess`]) and hands it here.
//!
//! The Minecraft result comes from the same [`CompiledMapping::lookup`] and door-partner rule
//! the 1.12 writer uses, so the inspector cannot disagree with a conversion. The writer's
//! region Z filter is not applied: the inspector always shows the whole column.

use crate::block_map::{BlockRef, CompiledMapping, McBlock};
use crate::eden::{eden_voxel_idx, ColumnBands, WorldInfo};
use crate::mc112::{flat_from_numeric_explicit, from_numeric_explicit, is_door};
use crate::pipeline::door_half;
use serde::Serialize;

/// Why a run's Minecraft block isn't simply the mapping's entry for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunNote {
    /// The mapping has no entry for this Eden type; it converts to stone and is counted in
    /// `ConversionReport::unknown_block_types`.
    UnknownType,
    /// A door half without its partner directly above/below; written as air and counted in
    /// `ConversionReport::orphan_door_halves`.
    OrphanDoor,
}

/// Consecutive voxels (top-down) with the same Eden block, paint and conversion.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Run {
    /// Inclusive Eden z range (= Minecraft y), `z_top >= z_bottom`.
    pub z_top: i32,
    pub z_bottom: i32,
    pub block_type: u8,
    pub paint: u8,
    /// What it converts to, by name where the 1.12 table models the `(id, meta)`.
    pub mc: BlockRef,
    pub note: Option<RunNote>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ColumnInspection {
    /// Absolute Eden block coordinates; `y` is the second horizontal axis.
    pub x: i32,
    pub y: i32,
    /// Eden chunk column and the block's position inside it.
    pub cx: i32,
    pub cz: i32,
    pub local_x: u8,
    pub local_y: u8,
    /// Minecraft block X/Z after the player-chunk recentre every conversion applies, so
    /// `/tp mc_x <z> mc_z` lands on this column.
    pub mc_x: i32,
    pub mc_z: i32,
    /// Whether the world saved this chunk column. `false` = never generated or saved; no runs.
    pub present: bool,
    /// Column height in blocks (64 or 256).
    pub height: i32,
    /// Non-air runs, highest first.
    pub runs: Vec<Run>,
}

/// Inspect block column `(x, y)`. `bands` is the column's data, or `None` if the directory
/// has no such chunk column.
pub fn inspect(
    info: &WorldInfo,
    bands: Option<ColumnBands<'_>>,
    x: i32,
    y: i32,
    mapping: &CompiledMapping,
) -> ColumnInspection {
    let (cx, cz) = (x.div_euclid(16), y.div_euclid(16));
    let (ex, ez) = (x.rem_euclid(16) as usize, y.rem_euclid(16) as usize);
    let (pcx, pcz) = info.player_chunk();
    let height = (info.chunks_per_column * 16) as i32;
    let mut runs: Vec<Run> = Vec::new();

    if let Some(bands) = bands {
        let voxel = |z: i32| -> (u8, u8) {
            if z < 0 || z >= (bands.bands() * 16) as i32 {
                return (0, 0);
            }
            let idx = eden_voxel_idx(ex, ez, z as usize % 16);
            let band = z as usize / 16;
            (bands.block(band, idx), bands.paint(band, idx))
        };
        let output = |z: i32| -> McBlock {
            let (t, p) = voxel(z);
            mapping.lookup(t, p)
        };
        for z in (0..height).rev() {
            let (block_type, paint) = voxel(z);
            if block_type == 0 {
                continue;
            }
            let mut mc = mapping.lookup(block_type, paint);
            let mut note = (!mapping.is_known(block_type)).then_some(RunNote::UnknownType);
            if is_door(mc.id) {
                match door_half(mc, output(z - 1), output(z + 1)) {
                    Some(half) => mc = half,
                    None => {
                        mc = McBlock::AIR;
                        note = Some(RunNote::OrphanDoor);
                    }
                }
            }
            let mc = named(mc);
            match runs.last_mut() {
                Some(r) if r.z_bottom == z + 1
                    && r.block_type == block_type
                    && r.paint == paint
                    && r.mc == mc
                    && r.note == note =>
                {
                    r.z_bottom = z;
                }
                _ => runs.push(Run { z_top: z, z_bottom: z, block_type, paint, mc, note }),
            }
        }
    }

    ColumnInspection {
        x,
        y,
        cx,
        cz,
        local_x: ex as u8,
        local_y: ez as u8,
        mc_x: x - pcx * 16,
        mc_z: y - pcz * 16,
        present: bands.is_some(),
        height,
        runs,
    }
}

/// The 1.12 name the inspector has always shown, or — for a state outside that frozen table,
/// which R.3's materials reach easily (`spruce_door`, `granite`) — its flattened name from the
/// registry, rather than a bare number.
fn named(mc: McBlock) -> BlockRef {
    match from_numeric_explicit(mc).or_else(|| flat_from_numeric_explicit(mc)) {
        Some((name, properties)) => BlockRef::State { name, properties },
        None => BlockRef::Numeric(mc),
    }
}
