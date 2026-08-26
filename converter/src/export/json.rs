//! JSON block dump export (gzip-compressed). Ported from VuencEdit's `export.rs::export_json`
//! — see `working/ported-from-vuencedit/export.rs`. Differences: `get_block_at(world, …)` →
//! `RegionVoxels::get(…)`; no `tauri`/`LongOps`/file writes — returns bytes directly.

use super::RegionVoxels;
use flate2::write::GzEncoder;
use flate2::Compression;
use std::io::Write;

/// Export a [`RegionVoxels`] as one gzip-compressed JSON file (`{stem}.json.gz`). Returns the
/// `(path, bytes)` pair plus the number of non-air blocks written.
#[allow(clippy::type_complexity)]
pub fn export(voxels: &RegionVoxels, stem: &str, world_name: &str, sky: u8) -> Result<(Vec<(String, Vec<u8>)>, u32), String> {
    let r = &voxels.region;
    let (sx1, sy1, sz1) = (r.cx_min * 16, r.cz_min * 16, r.z_min);
    let (sx2, sy2, sz2) = (r.cx_max * 16 + 15, r.cz_max * 16 + 15, r.z_max);

    let mut gz = GzEncoder::new(Vec::new(), Compression::best());
    let format_str = if voxels.d > 64 { "256z" } else { "64z" };
    let header = format!(
        "{{\n\
         \"generator\":\"EdenToMC\",\n\
         \"world_name\":{},\n\
         \"format\":\"{format_str}\",\n\
         \"width_blocks\":{},\n\
         \"height_blocks\":{},\n\
         \"sky\":{sky},\n\
         \"exported_bounds\":{{\"x1\":{sx1},\"y1\":{sy1},\"x2\":{sx2},\"y2\":{sy2},\"z_min\":{sz1},\"z_max\":{sz2}}},\n\
         \"blocks\":[\n",
        serde_json::to_string(world_name).unwrap(),
        voxels.w,
        voxels.h,
    );
    gz.write_all(header.as_bytes()).map_err(|e| e.to_string())?;

    let mut count: u32 = 0;
    let mut first = true;
    for wz in sz1..=sz2 {
        for wy in sy1..=sy2 {
            for wx in sx1..=sx2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if bt == 0 { continue; }
                if !first { gz.write_all(b",\n").map_err(|e| e.to_string())?; }
                first = false;
                let line = format!("{{\"x\":{wx},\"y\":{wy},\"z\":{wz},\"t\":{bt},\"p\":{paint}}}");
                gz.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
                count += 1;
            }
        }
    }
    gz.write_all(b"\n]}\n").map_err(|e| e.to_string())?;
    let bytes = gz.finish().map_err(|e| e.to_string())?;
    Ok((vec![(format!("{stem}.json.gz"), bytes)], count))
}
