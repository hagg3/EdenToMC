//! MagicaVoxel `.vox` export. Ported from VuencEdit's `export.rs::export_vox`/`write_vox_chunk`
//! — see `working/ported-from-vuencedit/export.rs`. Differences: `get_block_at(world, …)` →
//! `RegionVoxels::get(…)`; no `tauri`/`LongOps`/file writes — returns bytes directly. VOX models
//! are capped at 256³ per the format, so a region wider/deeper than that is tiled into multiple
//! `SIZE`/`XYZI` sub-models sharing one palette (unchanged from the original).

use super::RegionVoxels;
use crate::colors::block_color;
use std::collections::{HashMap, HashSet};

fn write_vox_chunk(buf: &mut Vec<u8>, id: &[u8; 4], content: &[u8]) {
    buf.extend_from_slice(id);
    buf.extend_from_slice(&(content.len() as i32).to_le_bytes());
    buf.extend_from_slice(&0i32.to_le_bytes()); // children_size always 0 for leaf chunks
    buf.extend_from_slice(content);
}

/// Export a [`RegionVoxels`] as a `.vox` file (`{stem}.vox`). Returns the `(path, bytes)` pair
/// plus the total voxel count written.
#[allow(clippy::type_complexity)]
pub fn export(voxels: &RegionVoxels, stem: &str, sky: u8) -> Result<(Vec<(String, Vec<u8>)>, u32), String> {
    let r = &voxels.region;
    let (sx1, sy1, sz1) = (r.cx_min * 16, r.cz_min * 16, r.z_min);
    let (sx2, sy2, sz2) = (r.cx_max * 16 + 15, r.cz_max * 16 + 15, r.z_max);

    // Pass 1: collect unique RGB values in encounter order.
    let mut unique_colors: Vec<[u8; 3]> = Vec::new();
    let mut seen: HashSet<[u8; 3]> = HashSet::new();
    for wz in sz1..=sz2 {
        for wy in sy1..=sy2 {
            for wx in sx1..=sx2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if bt == 0 { continue; }
                let rgb = block_color(bt, paint, sky);
                if seen.insert(rgb) { unique_colors.push(rgb); }
            }
        }
    }
    if unique_colors.is_empty() {
        return Err("No non-air blocks in the selected region".into());
    }

    let n_colors = unique_colors.len();
    let palette: Vec<[u8; 3]> = unique_colors.iter().copied().take(255).collect();
    let mut color_to_idx: HashMap<[u8; 3], u8> =
        palette.iter().enumerate().map(|(i, &rgb)| (rgb, (i + 1) as u8)).collect();

    let overflow_count = n_colors.saturating_sub(255);
    if overflow_count > 0 {
        for &rgb in unique_colors.iter().skip(255) {
            let best = palette
                .iter()
                .enumerate()
                .min_by_key(|(_, &p)| {
                    let d = |a: u8, b: u8| (a as i32 - b as i32).pow(2);
                    d(p[0], rgb[0]) + d(p[1], rgb[1]) + d(p[2], rgb[2])
                })
                .map(|(i, _)| (i + 1) as u8)
                .unwrap_or(1);
            color_to_idx.insert(rgb, best);
        }
    }

    let w_blocks = voxels.w;
    let h_blocks = voxels.h;
    let z_depth = voxels.d; // always <= MAX_EXPORT_VOXELS-bounded, but VOX models cap at 256
    let gx_count = w_blocks.div_ceil(256);
    let gy_count = h_blocks.div_ceil(256);
    let gz_count = z_depth.div_ceil(256);

    let mut children_buf: Vec<u8> = Vec::new();
    let mut total_voxels: u32 = 0;

    for gz in 0..gz_count {
        let wz_start = sz1 + (gz * 256) as i32;
        let wz_end = (wz_start + 255).min(sz2);
        for gy in 0..gy_count {
            let wy_start = sy1 + (gy * 256) as i32;
            let wy_end = (wy_start + 255).min(sy2);
            for gx in 0..gx_count {
                let wx_start = sx1 + (gx * 256) as i32;
                let wx_end = (wx_start + 255).min(sx2);
                let model_w = wx_end - wx_start + 1;
                let model_h = wy_end - wy_start + 1;
                let model_z = wz_end - wz_start + 1;

                let mut vxs: Vec<[u8; 4]> = Vec::new();
                for wz in wz_start..=wz_end {
                    for wy in wy_start..=wy_end {
                        for wx in wx_start..=wx_end {
                            let (bt, paint) = voxels.get(wx, wy, wz);
                            if bt == 0 { continue; }
                            let rgb = block_color(bt, paint, sky);
                            let cidx = *color_to_idx.get(&rgb).unwrap_or(&1);
                            let lx = (wx - wx_start) as u8;
                            let ly = (wy - wy_start) as u8;
                            let lz = (wz - wz_start) as u8;
                            vxs.push([lx, ly, lz, cidx]);
                        }
                    }
                }
                if vxs.is_empty() { continue; }
                total_voxels += vxs.len() as u32;

                let mut size_content = Vec::with_capacity(12);
                size_content.extend_from_slice(&model_w.to_le_bytes());
                size_content.extend_from_slice(&model_h.to_le_bytes());
                size_content.extend_from_slice(&model_z.to_le_bytes());
                write_vox_chunk(&mut children_buf, b"SIZE", &size_content);

                let n = vxs.len() as i32;
                let mut xyzi_content = Vec::with_capacity(4 + vxs.len() * 4);
                xyzi_content.extend_from_slice(&n.to_le_bytes());
                for v in &vxs { xyzi_content.extend_from_slice(v); }
                write_vox_chunk(&mut children_buf, b"XYZI", &xyzi_content);
            }
        }
    }

    let mut rgba = vec![0u8; 1024];
    for (i, &[r, g, b]) in palette.iter().enumerate() {
        let s = (i + 1) * 4;
        rgba[s] = r; rgba[s + 1] = g; rgba[s + 2] = b; rgba[s + 3] = 255;
    }
    write_vox_chunk(&mut children_buf, b"RGBA", &rgba);

    let mut w = Vec::with_capacity(children_buf.len() + 32);
    w.extend_from_slice(b"VOX ");
    w.extend_from_slice(&150i32.to_le_bytes());
    w.extend_from_slice(b"MAIN");
    w.extend_from_slice(&0i32.to_le_bytes());
    w.extend_from_slice(&(children_buf.len() as i32).to_le_bytes());
    w.extend_from_slice(&children_buf);

    Ok((vec![(format!("{stem}.vox"), w)], total_voxels))
}
