//! Wavefront OBJ export. Ported near-verbatim from VuencEdit's `export.rs` (`emit_cube`,
//! `emit_ramp`, `emit_wedge`, `greedy_mesh_2d`, `emit_merged_quad`, `export_obj`'s body) — see
//! `working/ported-from-vuencedit/export.rs`. Differences: `get_block_at(world, …)` →
//! `RegionVoxels::get(…)`; no `tauri`/`LongOps`/file writes — returns `(path, bytes)` pairs.

use super::RegionVoxels;
use crate::colors::{block_color, transparent_alpha, BI_NOTSOLID, BI_RAMPORSIDE, BLOCK_INFO};
use std::collections::{HashMap, HashSet};
use std::io::Write;

/// True if this block fully occludes an adjacent face (not air, not notsolid, not ramp/wedge).
/// `pub(crate)` so `vmf.rs`'s solid-cell collectors can share this without duplicating it.
pub(crate) fn obj_occludes(bt: u8) -> bool {
    let idx = bt as usize;
    idx != 0 && idx < BLOCK_INFO.len() && (BLOCK_INFO[idx] & (BI_NOTSOLID | BI_RAMPORSIDE)) == 0
}

/// Eden (X right, Y "second horizontal", Z up) → OBJ (X right, Y up, Z toward viewer).
fn ov(ex: f32, ey: f32, ez: f32) -> (f32, f32, f32) {
    (ex, ez, -ey)
}

fn obj_v(w: &mut impl Write, (x, y, z): (f32, f32, f32)) -> std::io::Result<()> {
    writeln!(w, "v {x} {y} {z}")
}
fn obj_quad(w: &mut impl Write) -> std::io::Result<()> {
    writeln!(w, "f -4 -3 -2 -1")
}
fn obj_tri(w: &mut impl Write) -> std::io::Result<()> {
    writeln!(w, "f -3 -2 -1")
}

/// Emit a cube block with face culling (skips faces adjacent to fully-opaque neighbors).
fn emit_cube(w: &mut impl Write, wx: i32, wy: i32, wz: i32, v: &RegionVoxels) -> std::io::Result<()> {
    let (x0, x1) = (wx as f32, wx as f32 + 1.0);
    let (y0, y1) = (wy as f32, wy as f32 + 1.0);
    let (z0, z1) = (wz as f32, wz as f32 + 1.0);
    if !obj_occludes(v.get(wx, wy, wz + 1).0) {
        obj_v(w, ov(x0, y0, z1))?; obj_v(w, ov(x1, y0, z1))?; obj_v(w, ov(x1, y1, z1))?; obj_v(w, ov(x0, y1, z1))?; obj_quad(w)?;
    }
    if !obj_occludes(v.get(wx, wy, wz - 1).0) {
        obj_v(w, ov(x0, y1, z0))?; obj_v(w, ov(x1, y1, z0))?; obj_v(w, ov(x1, y0, z0))?; obj_v(w, ov(x0, y0, z0))?; obj_quad(w)?;
    }
    if !obj_occludes(v.get(wx, wy + 1, wz).0) {
        obj_v(w, ov(x0, y1, z0))?; obj_v(w, ov(x1, y1, z0))?; obj_v(w, ov(x1, y1, z1))?; obj_v(w, ov(x0, y1, z1))?; obj_quad(w)?;
    }
    if !obj_occludes(v.get(wx, wy - 1, wz).0) {
        obj_v(w, ov(x1, y0, z0))?; obj_v(w, ov(x0, y0, z0))?; obj_v(w, ov(x0, y0, z1))?; obj_v(w, ov(x1, y0, z1))?; obj_quad(w)?;
    }
    if !obj_occludes(v.get(wx + 1, wy, wz).0) {
        obj_v(w, ov(x1, y1, z0))?; obj_v(w, ov(x1, y0, z0))?; obj_v(w, ov(x1, y0, z1))?; obj_v(w, ov(x1, y1, z1))?; obj_quad(w)?;
    }
    if !obj_occludes(v.get(wx - 1, wy, wz).0) {
        obj_v(w, ov(x0, y0, z0))?; obj_v(w, ov(x0, y1, z0))?; obj_v(w, ov(x0, y1, z1))?; obj_v(w, ov(x0, y0, z1))?; obj_quad(w)?;
    }
    Ok(())
}

/// Emit a ramp as a triangular prism. dir: 0=South 1=West 2=North 3=East (high edge direction).
fn emit_ramp(w: &mut impl Write, wx: i32, wy: i32, wz: i32, dir: u8, v: &RegionVoxels) -> std::io::Result<()> {
    let (x0, x1) = (wx as f32, wx as f32 + 1.0);
    let (y0, y1) = (wy as f32, wy as f32 + 1.0);
    let (z0, z1) = (wz as f32, wz as f32 + 1.0);
    let solid_s = obj_occludes(v.get(wx, wy + 1, wz).0);
    let solid_n = obj_occludes(v.get(wx, wy - 1, wz).0);
    let solid_e = obj_occludes(v.get(wx + 1, wy, wz).0);
    let solid_w = obj_occludes(v.get(wx - 1, wy, wz).0);
    if !obj_occludes(v.get(wx, wy, wz - 1).0) {
        obj_v(w, ov(x0, y1, z0))?; obj_v(w, ov(x1, y1, z0))?;
        obj_v(w, ov(x1, y0, z0))?; obj_v(w, ov(x0, y0, z0))?;
        obj_quad(w)?;
    }
    match dir {
        0 => {
            if !solid_s { obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x0,y1,z1))?; obj_quad(w)?; }
            if !solid_w { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_tri(w)?; }
            if !solid_e { obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_tri(w)?; }
            obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x0,y1,z1))?; obj_quad(w)?;
        }
        1 => {
            if !solid_w { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?; }
            if !solid_s { obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_tri(w)?; }
            if !solid_n { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y0,z1))?; obj_tri(w)?; }
            obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?;
        }
        2 => {
            if !solid_n { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y0,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?; }
            if !solid_e { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y0,z1))?; obj_tri(w)?; }
            if !solid_w { obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y0,z1))?; obj_tri(w)?; }
            obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y0,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?;
        }
        _ => {
            if !solid_e { obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y0,z1))?; obj_v(w,ov(x1,y1,z1))?; obj_quad(w)?; }
            if !solid_n { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y0,z1))?; obj_tri(w)?; }
            if !solid_s { obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_tri(w)?; }
            obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y0,z1))?; obj_v(w,ov(x1,y1,z1))?; obj_quad(w)?;
        }
    }
    Ok(())
}

/// Emit a wedge as a pyramid (1 apex, 4 base corners). dir: 0=SE 1=SW 2=NW 3=NE.
fn emit_wedge(w: &mut impl Write, wx: i32, wy: i32, wz: i32, dir: u8, v: &RegionVoxels) -> std::io::Result<()> {
    let (x0, x1) = (wx as f32, wx as f32 + 1.0);
    let (y0, y1) = (wy as f32, wy as f32 + 1.0);
    let (z0, z1) = (wz as f32, wz as f32 + 1.0);
    let solid_s = obj_occludes(v.get(wx, wy + 1, wz).0);
    let solid_n = obj_occludes(v.get(wx, wy - 1, wz).0);
    let solid_e = obj_occludes(v.get(wx + 1, wy, wz).0);
    let solid_w = obj_occludes(v.get(wx - 1, wy, wz).0);
    match dir {
        0 => {
            if !obj_occludes(v.get(wx, wy, wz-1).0) { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_tri(w)?; }
            if !obj_occludes(v.get(wx, wy, wz+1).0) { obj_v(w,ov(x1,y0,z1))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x1,y1,z1))?; obj_tri(w)?; }
            if !solid_e { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?; }
            if !solid_s { obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x1,y1,z1))?; obj_quad(w)?; }
            obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?;
        }
        1 => {
            if !obj_occludes(v.get(wx, wy, wz-1).0) { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_tri(w)?; }
            if !obj_occludes(v.get(wx, wy, wz+1).0) { obj_v(w,ov(x0,y0,z1))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x0,y1,z1))?; obj_tri(w)?; }
            if !solid_w { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?; }
            if !solid_s { obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x0,y1,z1))?; obj_quad(w)?; }
            obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?;
        }
        2 => {
            if !obj_occludes(v.get(wx, wy, wz-1).0) { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_tri(w)?; }
            if !obj_occludes(v.get(wx, wy, wz+1).0) { obj_v(w,ov(x1,y0,z1))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_tri(w)?; }
            if !solid_n { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y0,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?; }
            if !solid_w { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?; }
            obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x0,y1,z0))?; obj_v(w,ov(x0,y1,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?;
        }
        _ => {
            if !obj_occludes(v.get(wx, wy, wz-1).0) { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_tri(w)?; }
            if !obj_occludes(v.get(wx, wy, wz+1).0) { obj_v(w,ov(x0,y0,z1))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_tri(w)?; }
            if !solid_n { obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y0,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?; }
            if !solid_e { obj_v(w,ov(x1,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x1,y0,z1))?; obj_quad(w)?; }
            obj_v(w,ov(x0,y0,z0))?; obj_v(w,ov(x1,y1,z0))?; obj_v(w,ov(x1,y1,z1))?; obj_v(w,ov(x0,y0,z1))?; obj_quad(w)?;
        }
    }
    Ok(())
}

/// Greedy 2-D rectangle merger. Covers every cell in `cells` with non-overlapping axis-aligned
/// rectangles. Returns `(u_min, v_min, u_max, v_max)` in inclusive coordinates.
fn greedy_mesh_2d(cells: &HashSet<(i32, i32)>) -> Vec<(i32, i32, i32, i32)> {
    let mut remaining = cells.clone();
    let mut sorted: Vec<(i32, i32)> = remaining.iter().cloned().collect();
    sorted.sort_unstable();
    let mut rects = Vec::new();
    for (u0, v0) in sorted {
        if !remaining.contains(&(u0, v0)) { continue; }
        let mut u1 = u0;
        while remaining.contains(&(u1 + 1, v0)) { u1 += 1; }
        let mut v1 = v0;
        loop {
            if !(u0..=u1).all(|u| remaining.contains(&(u, v1 + 1))) { break; }
            v1 += 1;
        }
        for u in u0..=u1 { for v in v0..=v1 { remaining.remove(&(u, v)); } }
        rects.push((u0, v0, u1, v1));
    }
    rects
}

/// Emit one merged quad for a greedy-meshed transparent face.
/// dir: 0=+Z(top) 1=-Z(bot) 2=+Y(S) 3=-Y(N) 4=+X(E) 5=-X(W); plane = coordinate perpendicular
/// to the face; u/v = the two in-plane block coordinates (inclusive `u0..=u1`, `v0..=v1`).
fn emit_merged_quad(w: &mut impl Write, dir: u8, plane: i32, u0: i32, v0: i32, u1: i32, v1: i32) -> std::io::Result<()> {
    let (u0f, u1f) = (u0 as f32, (u1 + 1) as f32);
    let (v0f, v1f) = (v0 as f32, (v1 + 1) as f32);
    let pf = plane as f32;
    match dir {
        0 => { obj_v(w,ov(u0f,v0f,pf+1.0))?; obj_v(w,ov(u1f,v0f,pf+1.0))?; obj_v(w,ov(u1f,v1f,pf+1.0))?; obj_v(w,ov(u0f,v1f,pf+1.0))?; obj_quad(w)?; }
        1 => { obj_v(w,ov(u0f,v1f,pf))?; obj_v(w,ov(u1f,v1f,pf))?; obj_v(w,ov(u1f,v0f,pf))?; obj_v(w,ov(u0f,v0f,pf))?; obj_quad(w)?; }
        2 => { obj_v(w,ov(u0f,pf+1.0,v0f))?; obj_v(w,ov(u1f,pf+1.0,v0f))?; obj_v(w,ov(u1f,pf+1.0,v1f))?; obj_v(w,ov(u0f,pf+1.0,v1f))?; obj_quad(w)?; }
        3 => { obj_v(w,ov(u1f,pf,v0f))?; obj_v(w,ov(u0f,pf,v0f))?; obj_v(w,ov(u0f,pf,v1f))?; obj_v(w,ov(u1f,pf,v1f))?; obj_quad(w)?; }
        4 => { obj_v(w,ov(pf+1.0,u1f,v0f))?; obj_v(w,ov(pf+1.0,u0f,v0f))?; obj_v(w,ov(pf+1.0,u0f,v1f))?; obj_v(w,ov(pf+1.0,u1f,v1f))?; obj_quad(w)?; }
        _ => { obj_v(w,ov(pf,u0f,v0f))?; obj_v(w,ov(pf,u1f,v0f))?; obj_v(w,ov(pf,u1f,v1f))?; obj_v(w,ov(pf,u0f,v1f))?; obj_quad(w)?; }
    }
    Ok(())
}

/// Export a [`RegionVoxels`] as an OBJ + MTL pair. `stem` names both files (`{stem}.obj`,
/// `{stem}.mtl`). Scans in absolute Eden block coordinates (the region's own bounds) — matching
/// `RegionVoxels::get`'s own coordinate space directly, so the ported `emit_cube`/`emit_ramp`/
/// `emit_wedge` (which take `&RegionVoxels` and absolute `(wx, wy, wz)`, unchanged from the
/// VuencEdit original beyond the type swap) need no coordinate-shifting wrapper.
pub fn export(voxels: &RegionVoxels, stem: &str, sky: u8) -> Result<Vec<(String, Vec<u8>)>, String> {
    let r = &voxels.region;
    let (sx1, sy1, sz1) = (r.cx_min * 16, r.cz_min * 16, r.z_min);
    let (sx2, sy2, sz2) = (r.cx_max * 16 + 15, r.cz_max * 16 + 15, r.z_max);
    let at = |wx: i32, wy: i32, wz: i32| voxels.get(wx, wy, wz);

    let mut mat_set: HashSet<(u8, u8)> = HashSet::new();
    for wz in sz1..=sz2 {
        for wy in sy1..=sy2 {
            for wx in sx1..=sx2 {
                let (bt, paint) = at(wx, wy, wz);
                if bt != 0 { mat_set.insert((bt, paint)); }
            }
        }
    }
    let mut mat_list: Vec<(u8, u8)> = mat_set.into_iter().collect();
    mat_list.sort();

    let mtl_filename = format!("{stem}.mtl");
    let mut mtl = Vec::new();
    writeln!(mtl, "# EdenToMC — material library").map_err(|e| e.to_string())?;
    for &(bt, paint) in &mat_list {
        let [r, g, b] = block_color(bt, paint, sky);
        writeln!(mtl, "\nnewmtl m_{bt}_{paint}").map_err(|e| e.to_string())?;
        writeln!(mtl, "Kd {:.4} {:.4} {:.4}", r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0).map_err(|e| e.to_string())?;
        writeln!(mtl, "Ka 0.1 0.1 0.1\nKs 0.0 0.0 0.0").map_err(|e| e.to_string())?;
        if let Some(a) = transparent_alpha(bt) {
            writeln!(mtl, "d {a:.2}").map_err(|e| e.to_string())?;
        }
    }

    let mut ow: Vec<u8> = Vec::new();
    writeln!(ow, "# EdenToMC OBJ export").map_err(|e| e.to_string())?;
    writeln!(ow, "# Bounds ({sx1},{sy1},{sz1})-({sx2},{sy2},{sz2})").map_err(|e| e.to_string())?;
    writeln!(ow, "mtllib {mtl_filename}").map_err(|e| e.to_string())?;

    type MatCells = HashMap<(u8, u8), HashSet<(i32, i32)>>;
    let mut trans_faces: [HashMap<i32, MatCells>; 6] = Default::default();

    let trans_visible = |nbt: u8, npaint: u8, self_bt: u8, self_paint: u8| -> bool {
        if nbt == 0 { return true; }
        if obj_occludes(nbt) { return false; }
        nbt != self_bt || npaint != self_paint
    };

    let mut cur_mat = String::new();

    for wz in sz1..=sz2 {
        for wy in sy1..=sy2 {
            for wx in sx1..=sx2 {
                let (bt, paint) = at(wx, wy, wz);
                if bt == 0 { continue; }

                if transparent_alpha(bt).is_some() && !matches!(bt, 24..=55) {
                    let m = (bt, paint);
                    macro_rules! collect {
                        ($dir:expr, $plane:expr, $u:expr, $v:expr, $nbt:expr, $npaint:expr) => {
                            if trans_visible($nbt, $npaint, bt, paint) {
                                trans_faces[$dir].entry($plane).or_default().entry(m).or_default().insert(($u, $v));
                            }
                        };
                    }
                    let (nbt, npaint) = at(wx, wy, wz + 1); collect!(0, wz, wx, wy, nbt, npaint);
                    let (nbt, npaint) = at(wx, wy, wz - 1); collect!(1, wz, wx, wy, nbt, npaint);
                    let (nbt, npaint) = at(wx, wy + 1, wz); collect!(2, wy, wx, wz, nbt, npaint);
                    let (nbt, npaint) = at(wx, wy - 1, wz); collect!(3, wy, wx, wz, nbt, npaint);
                    let (nbt, npaint) = at(wx + 1, wy, wz); collect!(4, wx, wy, wz, nbt, npaint);
                    let (nbt, npaint) = at(wx - 1, wy, wz); collect!(5, wx, wy, wz, nbt, npaint);
                    continue;
                }

                let mat = format!("m_{bt}_{paint}");
                if mat != cur_mat {
                    writeln!(ow, "\nusemtl {mat}").map_err(|e| e.to_string())?;
                    cur_mat = mat;
                }

                if matches!(bt, 24..=39) {
                    let base = 24 + ((bt - 24) / 4) * 4;
                    emit_ramp(&mut ow, wx, wy, wz, bt - base, voxels).map_err(|e| e.to_string())?;
                } else if matches!(bt, 40..=55) {
                    let base = 40 + ((bt - 40) / 4) * 4;
                    emit_wedge(&mut ow, wx, wy, wz, bt - base, voxels).map_err(|e| e.to_string())?;
                } else {
                    emit_cube(&mut ow, wx, wy, wz, voxels).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    for dir in 0u8..6 {
        for (&plane, mat_cells) in &trans_faces[dir as usize] {
            let mut mats: Vec<(u8, u8)> = mat_cells.keys().cloned().collect();
            mats.sort_unstable();
            for &(bt, paint) in &mats {
                let mat = format!("m_{bt}_{paint}");
                if mat != cur_mat {
                    writeln!(ow, "\nusemtl {mat}").map_err(|e| e.to_string())?;
                    cur_mat = mat;
                }
                let rects = greedy_mesh_2d(&mat_cells[&(bt, paint)]);
                for (u0, v0, u1, v1) in rects {
                    emit_merged_quad(&mut ow, dir, plane, u0, v0, u1, v1).map_err(|e| e.to_string())?;
                }
            }
        }
    }

    Ok(vec![(format!("{stem}.obj"), ow), (mtl_filename, mtl)])
}
