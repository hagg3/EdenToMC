//! Source Engine (Hammer) VMF export. Ported from VuencEdit's `vmf_export.rs` — see
//! `working/ported-from-vuencedit/vmf_export.rs` for the original with its full derivation
//! notes (kept here where the geometry math is unchanged).
//!
//! Differences from the original:
//! - `LoadedWorld` → [`super::RegionVoxels`]; `get_block_at`/`ChunkCache` → `RegionVoxels::get`
//!   (already a plain array index — no memoizing cache needed).
//! - **`SelectionMask` dropped entirely** — EdenToMC regions are always rectangular, so there
//!   is no shaped-selection concept to honour here (VuencEdit's mask machinery doesn't exist
//!   in this crate at all).
//! - `material_name` no longer consults a texture-pack table (this crate has no texture-pack
//!   feature) — every block falls back to the plain `vuencedit/m_{bt}` scheme unconditionally
//!   (renamed `edentomc/m_{bt}` — see below).
//! - No `tauri`/`AppState`/`LongOps` — `export()` returns `(path, bytes)` pairs instead of
//!   writing to disk, and the materials sidecar's bytes go into that same list so a `FlatColor`
//!   export ships its `.vmt`/`.vtf` pair in the **same zip** as the `.vmf` (strictly better
//!   than VuencEdit's loose-files-on-disk behaviour, per the porting brief).

use super::RegionVoxels;
use crate::colors::{block_color, transparent_alpha, PAINT_RGB};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// Hammer units per Eden block. 40 makes a 2-block-tall Eden player ≈ the 72-unit Source hull.
pub const DEFAULT_UNITS_PER_BLOCK: i32 = 40;
/// Source's hard map-wide brush limit (vbsp MAX_MAP_BRUSHES).
const SOURCE_MAX_BRUSHES: usize = 8192;
/// Default brush-count guard: comfortably under `SOURCE_MAX_BRUSHES`, leaving headroom for
/// ramp/wedge brushes (one per cell, no merging) and the optional skybox shell.
pub const DEFAULT_MAX_BRUSHES: usize = 6144;

const SHELL_MARGIN_BLOCKS: i32 = 6;
const SHELL_THICKNESS_UNITS: i32 = 64;
const SHELL_MATERIAL: &str = "tools/toolsskybox";
const DEV_TEXTURE: &str = "dev/dev_measuregeneric01";
/// This crate's material-name prefix (VuencEdit's was `vuencedit/`).
const MATERIAL_PREFIX: &str = "edentomc";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextureMode {
    Dev,
    FlatColor,
}

pub struct BuildOpts {
    pub units_per_block: i32,
    pub max_brushes: usize,
    pub include_shell: bool,
    pub texture_mode: TextureMode,
    pub merge_across_materials: bool,
}

impl Default for BuildOpts {
    fn default() -> Self {
        BuildOpts {
            units_per_block: DEFAULT_UNITS_PER_BLOCK,
            max_brushes: DEFAULT_MAX_BRUSHES,
            include_shell: false,
            texture_mode: TextureMode::Dev,
            merge_across_materials: false,
        }
    }
}

/// One merged axis-aligned box of identical `(block_type, paint)` cells, inclusive cell coords.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MergedBox {
    pub x0: i32, pub y0: i32, pub z0: i32,
    pub x1: i32, pub y1: i32, pub z1: i32,
    pub bt: u8, pub paint: u8,
}

type CellsByMat = HashMap<(u8, u8), Vec<(i32, i32, i32)>>;

fn region_bounds(voxels: &RegionVoxels) -> (i32, i32, i32, i32, i32, i32) {
    let r = &voxels.region;
    (r.cx_min * 16, r.cz_min * 16, r.z_min, r.cx_max * 16 + 15, r.cz_max * 16 + 15, r.z_max)
}

fn collect_solid_cells(voxels: &RegionVoxels) -> CellsByMat {
    let (sx1, sy1, sz1, sx2, sy2, sz2) = region_bounds(voxels);
    let mut by_mat: CellsByMat = HashMap::new();
    for wy in sy1..=sy2 {
        for wx in sx1..=sx2 {
            for wz in sz1..=sz2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if super::obj::obj_occludes(bt) {
                    by_mat.entry((bt, paint)).or_default().push((wx, wy, wz));
                }
            }
        }
    }
    by_mat
}

fn collect_transparent_cells(voxels: &RegionVoxels) -> CellsByMat {
    let (sx1, sy1, sz1, sx2, sy2, sz2) = region_bounds(voxels);
    let mut by_mat: CellsByMat = HashMap::new();
    for wy in sy1..=sy2 {
        for wx in sx1..=sx2 {
            for wz in sz1..=sz2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if transparent_alpha(bt).is_some() {
                    by_mat.entry((bt, paint)).or_default().push((wx, wy, wz));
                }
            }
        }
    }
    by_mat
}

/// `Some((is_wedge, dir))` for ramp/wedge block types — ramps 24–39 dir 0..3 = S/W/N/E (high
/// edge direction), wedges 40–55 dir 0..3 = SE/SW/NW/NE (apex corner).
fn ramp_wedge_kind(bt: u8) -> Option<(bool, u8)> {
    match bt {
        24..=39 => Some((false, (bt - 24) % 4)),
        40..=55 => Some((true, (bt - 40) % 4)),
        _ => None,
    }
}

fn collect_ramp_wedge_cells(voxels: &RegionVoxels) -> Vec<(i32, i32, i32, u8, u8)> {
    let (sx1, sy1, sz1, sx2, sy2, sz2) = region_bounds(voxels);
    let mut out = Vec::new();
    for wz in sz1..=sz2 {
        for wy in sy1..=sy2 {
            for wx in sx1..=sx2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if ramp_wedge_kind(bt).is_some() {
                    out.push((wx, wy, wz, bt, paint));
                }
            }
        }
    }
    out
}

/// Greedy 3D box merger: covers every cell in `cells` with non-overlapping axis-aligned boxes.
pub fn greedy_merge_boxes(cells: &[(i32, i32, i32)]) -> Vec<(i32, i32, i32, i32, i32, i32)> {
    let mut remaining: HashSet<(i32, i32, i32)> = cells.iter().copied().collect();
    let mut sorted: Vec<(i32, i32, i32)> = cells.to_vec();
    sorted.sort_unstable_by_key(|&(x, y, z)| (z, y, x));
    let mut boxes = Vec::new();
    for &(x0, y0, z0) in &sorted {
        if !remaining.contains(&(x0, y0, z0)) { continue; }
        let mut x1 = x0;
        while remaining.contains(&(x1 + 1, y0, z0)) { x1 += 1; }
        let mut y1 = y0;
        while (x0..=x1).all(|x| remaining.contains(&(x, y1 + 1, z0))) { y1 += 1; }
        let mut z1 = z0;
        while (y0..=y1).all(|y| (x0..=x1).all(|x| remaining.contains(&(x, y, z1 + 1)))) { z1 += 1; }
        for z in z0..=z1 {
            for y in y0..=y1 {
                for x in x0..=x1 { remaining.remove(&(x, y, z)); }
            }
        }
        boxes.push((x0, y0, z0, x1, y1, z1));
    }
    boxes
}

fn merge_region(voxels: &RegionVoxels) -> Vec<MergedBox> {
    let by_mat = collect_solid_cells(voxels);
    let mut mats: Vec<(u8, u8)> = by_mat.keys().copied().collect();
    mats.sort_unstable();
    let mut out = Vec::new();
    for (bt, paint) in mats {
        for (x0, y0, z0, x1, y1, z1) in greedy_merge_boxes(&by_mat[&(bt, paint)]) {
            out.push(MergedBox { x0, y0, z0, x1, y1, z1, bt, paint });
        }
    }
    out
}

fn merge_transparent_region(voxels: &RegionVoxels) -> Vec<MergedBox> {
    let by_mat = collect_transparent_cells(voxels);
    let mut mats: Vec<(u8, u8)> = by_mat.keys().copied().collect();
    mats.sort_unstable();
    let mut out = Vec::new();
    for (bt, paint) in mats {
        for (x0, y0, z0, x1, y1, z1) in greedy_merge_boxes(&by_mat[&(bt, paint)]) {
            out.push(MergedBox { x0, y0, z0, x1, y1, z1, bt, paint });
        }
    }
    out
}

type CellMaterials = HashMap<(i32, i32, i32), (u8, u8)>;

fn collect_solid_cells_all(voxels: &RegionVoxels) -> CellMaterials {
    let (sx1, sy1, sz1, sx2, sy2, sz2) = region_bounds(voxels);
    let mut cells = CellMaterials::new();
    for wy in sy1..=sy2 {
        for wx in sx1..=sx2 {
            for wz in sz1..=sz2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if super::obj::obj_occludes(bt) {
                    cells.insert((wx, wy, wz), (bt, paint));
                }
            }
        }
    }
    cells
}

fn collect_transparent_cells_all(voxels: &RegionVoxels) -> CellMaterials {
    let (sx1, sy1, sz1, sx2, sy2, sz2) = region_bounds(voxels);
    let mut cells = CellMaterials::new();
    for wy in sy1..=sy2 {
        for wx in sx1..=sx2 {
            for wz in sz1..=sz2 {
                let (bt, paint) = voxels.get(wx, wy, wz);
                if transparent_alpha(bt).is_some() {
                    cells.insert((wx, wy, wz), (bt, paint));
                }
            }
        }
    }
    cells
}

fn dominant_material(cells: &CellMaterials, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) -> (u8, u8) {
    let mut counts: HashMap<(u8, u8), u32> = HashMap::new();
    for z in z0..=z1 {
        for y in y0..=y1 {
            for x in x0..=x1 {
                let mat = cells[&(x, y, z)];
                *counts.entry(mat).or_insert(0) += 1;
            }
        }
    }
    counts.into_iter()
        .max_by_key(|&(mat, count)| (count, std::cmp::Reverse(mat)))
        .map(|(mat, _)| mat)
        .expect("box always covers at least one collected cell")
}

fn merge_region_unified(voxels: &RegionVoxels) -> Vec<MergedBox> {
    let cells = collect_solid_cells_all(voxels);
    let coords: Vec<(i32, i32, i32)> = cells.keys().copied().collect();
    greedy_merge_boxes(&coords).into_iter()
        .map(|(x0, y0, z0, x1, y1, z1)| {
            let (bt, paint) = dominant_material(&cells, x0, y0, z0, x1, y1, z1);
            MergedBox { x0, y0, z0, x1, y1, z1, bt, paint }
        })
        .collect()
}

fn merge_transparent_region_unified(voxels: &RegionVoxels) -> Vec<MergedBox> {
    let cells = collect_transparent_cells_all(voxels);
    let coords: Vec<(i32, i32, i32)> = cells.keys().copied().collect();
    greedy_merge_boxes(&coords).into_iter()
        .map(|(x0, y0, z0, x1, y1, z1)| {
            let (bt, paint) = dominant_material(&cells, x0, y0, z0, x1, y1, z1);
            MergedBox { x0, y0, z0, x1, y1, z1, bt, paint }
        })
        .collect()
}

/// Inclusive cell box → Source-space min/max corners: `(x, −y, z) * units_per_block`.
pub fn source_bounds(b: &MergedBox, units_per_block: i32) -> ([i32; 3], [i32; 3]) {
    let u = units_per_block;
    ([b.x0 * u, -(b.y1 + 1) * u, b.z0 * u], [(b.x1 + 1) * u, -b.y0 * u, (b.z1 + 1) * u])
}

fn source_vertex(x: i32, y: i32, z: i32, u: i32) -> [i32; 3] { [x * u, -y * u, z * u] }

pub fn box_face_planes(min: [i32; 3], max: [i32; 3]) -> [[[i32; 3]; 3]; 6] {
    let [ax, ay, az] = min;
    let [bx, by, bz] = max;
    [
        [[ax, by, bz], [bx, by, bz], [bx, ay, bz]], // +Z
        [[ax, ay, az], [bx, ay, az], [bx, by, az]], // -Z
        [[bx, ay, az], [bx, ay, bz], [bx, by, bz]], // +X
        [[ax, by, bz], [ax, ay, bz], [ax, ay, az]], // -X
        [[bx, by, az], [bx, by, bz], [ax, by, bz]], // +Y
        [[ax, ay, az], [ax, ay, bz], [bx, ay, bz]], // -Y
    ]
}

type EdenTri = [[i32; 3]; 3];

fn orient_outward<const N: usize>(mut planes: [EdenTri; N]) -> [EdenTri; N] {
    let mut sum = [0i64; 3];
    let mut count = 0i64;
    for p in &planes {
        for v in p {
            sum[0] += v[0] as i64; sum[1] += v[1] as i64; sum[2] += v[2] as i64;
            count += 1;
        }
    }
    let center = [sum[0] as f64 / count as f64, sum[1] as f64 / count as f64, sum[2] as f64 / count as f64];
    for p in planes.iter_mut() {
        let normal = plane_normal(*p);
        let d: f64 = (0..3).map(|i| normal[i] as f64 * (p[0][i] as f64 - center[i])).sum();
        if d < 0.0 { p.swap(1, 2); }
    }
    planes
}

fn ramp_eden_planes(wx: i32, wy: i32, wz: i32, dir: u8) -> [EdenTri; 5] {
    let (x0, x1) = (wx, wx + 1);
    let (y0, y1) = (wy, wy + 1);
    let (z0, z1) = (wz, wz + 1);
    let bottom: EdenTri = [[x0, y1, z0], [x1, y1, z0], [x1, y0, z0]];
    match dir {
        0 => [bottom, [[x0,y1,z0],[x1,y1,z0],[x1,y1,z1]], [[x0,y0,z0],[x0,y1,z0],[x0,y1,z1]], [[x1,y1,z0],[x1,y0,z0],[x1,y1,z1]], [[x0,y0,z0],[x1,y0,z0],[x1,y1,z1]]],
        1 => [bottom, [[x0,y0,z0],[x0,y1,z0],[x0,y1,z1]], [[x0,y1,z0],[x1,y1,z0],[x0,y1,z1]], [[x1,y0,z0],[x0,y0,z0],[x0,y0,z1]], [[x1,y0,z0],[x1,y1,z0],[x0,y1,z1]]],
        2 => [bottom, [[x1,y0,z0],[x0,y0,z0],[x0,y0,z1]], [[x1,y0,z0],[x1,y1,z0],[x1,y0,z1]], [[x0,y1,z0],[x0,y0,z0],[x0,y0,z1]], [[x1,y1,z0],[x0,y1,z0],[x0,y0,z1]]],
        _ => [bottom, [[x1,y1,z0],[x1,y0,z0],[x1,y0,z1]], [[x1,y0,z0],[x0,y0,z0],[x1,y0,z1]], [[x0,y1,z0],[x1,y1,z0],[x1,y1,z1]], [[x0,y1,z0],[x0,y0,z0],[x1,y0,z1]]],
    }
}

fn wedge_eden_planes(wx: i32, wy: i32, wz: i32, dir: u8) -> [EdenTri; 5] {
    let (x0, x1) = (wx, wx + 1);
    let (y0, y1) = (wy, wy + 1);
    let (z0, z1) = (wz, wz + 1);
    match dir {
        0 => [[[x1,y0,z0],[x1,y1,z0],[x0,y1,z0]], [[x1,y0,z1],[x0,y1,z1],[x1,y1,z1]], [[x1,y0,z0],[x1,y1,z0],[x1,y1,z1]], [[x1,y1,z0],[x0,y1,z0],[x0,y1,z1]], [[x1,y0,z0],[x0,y1,z0],[x0,y1,z1]]],
        1 => [[[x0,y0,z0],[x0,y1,z0],[x1,y1,z0]], [[x0,y0,z1],[x1,y1,z1],[x0,y1,z1]], [[x0,y0,z0],[x0,y1,z0],[x0,y1,z1]], [[x0,y1,z0],[x1,y1,z0],[x1,y1,z1]], [[x0,y0,z0],[x1,y1,z0],[x1,y1,z1]]],
        2 => [[[x1,y0,z0],[x0,y0,z0],[x0,y1,z0]], [[x1,y0,z1],[x0,y1,z1],[x0,y0,z1]], [[x1,y0,z0],[x0,y0,z0],[x0,y0,z1]], [[x0,y0,z0],[x0,y1,z0],[x0,y1,z1]], [[x1,y0,z0],[x0,y1,z0],[x0,y1,z1]]],
        _ => [[[x0,y0,z0],[x1,y0,z0],[x1,y1,z0]], [[x0,y0,z1],[x1,y1,z1],[x1,y0,z1]], [[x0,y0,z0],[x1,y0,z0],[x1,y0,z1]], [[x1,y0,z0],[x1,y1,z0],[x1,y1,z1]], [[x0,y0,z0],[x1,y1,z0],[x1,y1,z1]]],
    }
}

pub enum VmfSolid {
    Cuboid(MergedBox),
    RampWedge { x: i32, y: i32, z: i32, bt: u8, paint: u8 },
    RawBox { min: [i32; 3], max: [i32; 3], material: String },
}

impl VmfSolid {
    fn bt_paint(&self) -> Option<(u8, u8)> {
        match self {
            VmfSolid::Cuboid(b) => Some((b.bt, b.paint)),
            VmfSolid::RampWedge { bt, paint, .. } => Some((*bt, *paint)),
            VmfSolid::RawBox { .. } => None,
        }
    }
    fn side_count(&self) -> usize {
        match self {
            VmfSolid::Cuboid(_) | VmfSolid::RawBox { .. } => 6,
            VmfSolid::RampWedge { .. } => 5,
        }
    }
}

fn solid_source_planes(solid: &VmfSolid, units_per_block: i32) -> Vec<[[i32; 3]; 3]> {
    match solid {
        VmfSolid::Cuboid(b) => {
            let (min, max) = source_bounds(b, units_per_block);
            box_face_planes(min, max).to_vec()
        }
        VmfSolid::RampWedge { x, y, z, bt, .. } => {
            let (is_wedge, dir) = ramp_wedge_kind(*bt).expect("VmfSolid::RampWedge always holds a ramp/wedge block type");
            let eden = if is_wedge { wedge_eden_planes(*x, *y, *z, dir) } else { ramp_eden_planes(*x, *y, *z, dir) };
            let source: [[[i32; 3]; 3]; 5] = eden.map(|tri| tri.map(|[ex, ey, ez]| source_vertex(ex, ey, ez, units_per_block)));
            orient_outward(source).to_vec()
        }
        VmfSolid::RawBox { min, max, .. } => box_face_planes(*min, *max).to_vec(),
    }
}

const BASE_AXES: [[f64; 3]; 6] = [
    [0.0, 0.0, 1.0], [0.0, 0.0, -1.0],
    [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0], [0.0, -1.0, 0.0],
];
const FACE_UAXIS: [&str; 6] = ["[1 0 0 0]", "[1 0 0 0]", "[0 1 0 0]", "[0 1 0 0]", "[1 0 0 0]", "[1 0 0 0]"];
const FACE_VAXIS: [&str; 6] = ["[0 -1 0 0]", "[0 -1 0 0]", "[0 0 -1 0]", "[0 0 -1 0]", "[0 0 -1 0]", "[0 0 -1 0]"];

fn dominant_face_index(normal: [f64; 3]) -> usize {
    let mut best = 0;
    let mut best_dot = f64::MIN;
    for (i, axis) in BASE_AXES.iter().enumerate() {
        let dot = normal[0] * axis[0] + normal[1] * axis[1] + normal[2] * axis[2];
        if dot > best_dot { best_dot = dot; best = i; }
    }
    best
}

fn plane_normal(p: [[i32; 3]; 3]) -> [i64; 3] {
    let [p1, p2, p3] = p.map(|q| [q[0] as i64, q[1] as i64, q[2] as i64]);
    let a = [p3[0] - p1[0], p3[1] - p1[1], p3[2] - p1[2]];
    let c = [p2[0] - p1[0], p2[1] - p1[1], p2[2] - p1[2]];
    [a[1]*c[2]-a[2]*c[1], a[2]*c[0]-a[0]*c[2], a[0]*c[1]-a[1]*c[0]]
}

/// Material name for `(bt, paint)`: `{MATERIAL_PREFIX}/m_{bt}` (unconditionally — this crate
/// has no texture-pack table to consult, unlike VuencEdit's `BLOCK_FACE_TEX`-aware original),
/// `_p{paint}` suffix only for paint≠0.
pub fn material_name(bt: u8, paint: u8) -> String {
    if paint == 0 { format!("{MATERIAL_PREFIX}/m_{bt}") } else { format!("{MATERIAL_PREFIX}/m_{bt}_p{paint}") }
}

fn solid_material(solid: &VmfSolid, mode: TextureMode) -> String {
    match solid {
        VmfSolid::RawBox { material, .. } => material.clone(),
        _ => match mode {
            TextureMode::Dev => DEV_TEXTURE.to_string(),
            TextureMode::FlatColor => {
                let (bt, paint) = solid.bt_paint().expect("bt_paint() is None only for RawBox");
                material_name(bt, paint)
            }
        },
    }
}

fn material_stem(name: &str) -> &str {
    name.strip_prefix(&format!("{MATERIAL_PREFIX}/")).unwrap_or(name)
}

const VTF_IMAGE_FORMAT_BGRA8888: u32 = 12;
const VTF_IMAGE_FORMAT_NONE: u32 = 0xFFFF_FFFF;
const VTF_HEADER_SIZE: usize = 68;
const VTF_FLAG_NOMIP: u32 = 0x0100;
const VTF_FLAG_NOLOD: u32 = 0x0200;

pub fn write_vtf(width: u16, height: u16, rgb: [u8; 3]) -> Vec<u8> {
    let mut h = Vec::with_capacity(VTF_HEADER_SIZE + width as usize * height as usize * 4);
    h.extend_from_slice(b"VTF\0");
    h.extend_from_slice(&7u32.to_le_bytes());
    h.extend_from_slice(&1u32.to_le_bytes());
    h.extend_from_slice(&(VTF_HEADER_SIZE as u32).to_le_bytes());
    h.extend_from_slice(&width.to_le_bytes());
    h.extend_from_slice(&height.to_le_bytes());
    h.extend_from_slice(&(VTF_FLAG_NOMIP | VTF_FLAG_NOLOD).to_le_bytes());
    h.extend_from_slice(&1u16.to_le_bytes());
    h.extend_from_slice(&0u16.to_le_bytes());
    h.extend_from_slice(&[0u8; 4]);
    for c in rgb { h.extend_from_slice(&(c as f32 / 255.0).to_le_bytes()); }
    h.extend_from_slice(&[0u8; 4]);
    h.extend_from_slice(&0f32.to_le_bytes());
    h.extend_from_slice(&VTF_IMAGE_FORMAT_BGRA8888.to_le_bytes());
    h.push(1);
    h.extend_from_slice(&[0u8; 3]);
    h.extend_from_slice(&VTF_IMAGE_FORMAT_NONE.to_le_bytes());
    h.push(0);
    h.push(0);
    h.extend_from_slice(&[0u8; 2]);
    debug_assert_eq!(h.len(), VTF_HEADER_SIZE);
    let [r, g, b] = rgb;
    for _ in 0..(width as usize * height as usize) {
        h.extend_from_slice(&[b, g, r, 255]);
    }
    h
}

fn write_vmt(material: &str, translucent: bool) -> String {
    let mut s = format!("\"LightmappedGeneric\"\n{{\n\t\"$basetexture\" \"{material}\"\n\t\"$surfaceprop\" \"default\"\n");
    if translucent { s.push_str("\t\"$translucent\" \"1\"\n"); }
    s.push_str("}\n");
    s
}

const MATERIALS_README: &str = "EdenToMC VMF export - materials sidecar\n\
\n\
This `materials` folder holds placeholder Source materials for the .vmf next to it: one\n\
.vmt+.vtf pair per distinct block/paint combo actually used by the export.\n\
\n\
To use them in Hammer/Source:\n\
  1. Copy this `materials` folder into your mod's content directory, e.g.\n\
     `<game>/<mod>/materials/` or `<game>/custom/edentomc/materials/`.\n\
  2. Open the .vmf in Hammer. The placeholder textures should resolve automatically by name.\n\
\n\
Limitations:\n\
  - Materials are flat-color placeholders (16x16, no mip levels) derived from EdenToMC's own\n\
    block palette, not the game's real textures.\n\
  - Water/glass/fence/flower materials are marked $translucent, but water is decorative, not\n\
    swimmable.\n";

fn distinct_materials(materials: &[(u8, u8)]) -> Vec<(String, u8, u8)> {
    let mut sorted: Vec<(u8, u8)> = materials.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(sorted.len());
    for (bt, paint) in sorted {
        let name = material_name(bt, paint);
        if seen.insert(name.clone()) { out.push((name, bt, paint)); }
    }
    out
}

/// Materials sidecar as in-memory `(path, bytes)` pairs — `materials/edentomc/{stem}.vtf`+
/// `.vmt` per distinct material, plus `materials/README.txt` — rather than files written to
/// disk (the original wrote directly next to the `.vmf` path; here everything ships in one
/// zip via `package_zip`). Returns the pairs plus the full material names, for the caller's
/// summary.
fn build_materials_sidecar(materials: &[(u8, u8)], sky: u8) -> (Vec<(String, Vec<u8>)>, Vec<String>) {
    let mut files = Vec::new();
    let mut names = Vec::new();
    for (full, bt, paint) in distinct_materials(materials) {
        let stem = material_stem(&full);
        let rgb = block_color(bt, paint, sky);
        let translucent = transparent_alpha(bt).is_some();
        files.push((format!("materials/{MATERIAL_PREFIX}/{stem}.vtf"), write_vtf(16, 16, rgb)));
        files.push((format!("materials/{MATERIAL_PREFIX}/{stem}.vmt"), write_vmt(&full, translucent).into_bytes()));
        names.push(full);
    }
    files.push(("materials/README.txt".to_string(), MATERIALS_README.as_bytes().to_vec()));
    (files, names)
}

fn write_side(s: &mut String, next_id: &mut u32, plane: [[i32; 3]; 3], material: &str) {
    *next_id += 1;
    let n = plane_normal(plane);
    let axis_idx = dominant_face_index([n[0] as f64, n[1] as f64, n[2] as f64]);
    let (uaxis, vaxis) = (FACE_UAXIS[axis_idx], FACE_VAXIS[axis_idx]);
    let _ = write!(
        s,
        "\t\tside\n\t\t{{\n\t\t\t\"id\" \"{}\"\n\t\t\t\"plane\" \"({} {} {}) ({} {} {}) ({} {} {})\"\n\t\t\t\"material\" \"{material}\"\n\t\t\t\"uaxis\" \"{uaxis} 0.25\"\n\t\t\t\"vaxis\" \"{vaxis} 0.25\"\n\t\t\t\"rotation\" \"0\"\n\t\t\t\"lightmapscale\" \"16\"\n\t\t\t\"smoothing_groups\" \"0\"\n\t\t}}\n",
        *next_id,
        plane[0][0], plane[0][1], plane[0][2],
        plane[1][0], plane[1][1], plane[1][2],
        plane[2][0], plane[2][1], plane[2][2],
    );
}

pub fn write_vmf(solids: &[VmfSolid], units_per_block: i32, sky: u8, extra_entities: &str, mode: TextureMode) -> String {
    let mut s = String::with_capacity(solids.len() * 1500 + 1024);
    s.push_str("versioninfo\n{\n\t\"editorversion\" \"400\"\n\t\"editorbuild\" \"8864\"\n\t\"mapversion\" \"1\"\n\t\"formatversion\" \"100\"\n\t\"prefab\" \"0\"\n}\n");
    s.push_str("visgroups\n{\n}\n");
    let _ = write!(s, "viewsettings\n{{\n\t\"bSnapToGrid\" \"1\"\n\t\"bShowGrid\" \"1\"\n\t\"bShowLogicalGrid\" \"0\"\n\t\"nGridSpacing\" \"{units_per_block}\"\n\t\"bShow3DGrid\" \"0\"\n}}\n");
    s.push_str("world\n{\n\t\"id\" \"1\"\n\t\"mapversion\" \"1\"\n\t\"classname\" \"worldspawn\"\n\t\"skyname\" \"sky_day01_01\"\n}\n");

    let mut next_id: u32 = 2;
    s.push_str("entity\n{\n\t\"id\" \"2\"\n\t\"classname\" \"func_detail\"\n");
    for solid in solids {
        let planes = solid_source_planes(solid, units_per_block);
        let material = solid_material(solid, mode);
        next_id += 1;
        let _ = write!(s, "\tsolid\n\t{{\n\t\t\"id\" \"{next_id}\"\n");
        for plane in &planes {
            write_side(&mut s, &mut next_id, *plane, &material);
        }
        let [r, g, bch] = solid.bt_paint().map(|(bt, paint)| block_color(bt, paint, sky)).unwrap_or([120, 120, 140]);
        let _ = write!(s, "\t\teditor\n\t\t{{\n\t\t\t\"color\" \"{r} {g} {bch}\"\n\t\t\t\"visgroupshown\" \"1\"\n\t\t\t\"visgroupautoshown\" \"1\"\n\t\t}}\n\t}}\n");
    }
    s.push_str("\teditor\n\t{\n\t\t\"color\" \"0 180 0\"\n\t\t\"visgroupshown\" \"1\"\n\t\t\"visgroupautoshown\" \"1\"\n\t\t\"logicalpos\" \"[0 0]\"\n\t}\n}\n");
    s.push_str(extra_entities);
    s.push_str("cameras\n{\n\t\"activecamera\" \"-1\"\n}\n");
    s.push_str("cordon\n{\n\t\"mins\" \"(-1024 -1024 -1024)\"\n\t\"maxs\" \"(1024 1024 1024)\"\n\t\"active\" \"0\"\n}\n");
    s
}

fn skybox_shell(eden_min: [i32; 3], eden_max: [i32; 3], units_per_block: i32) -> Vec<VmfSolid> {
    let m = SHELL_MARGIN_BLOCKS;
    let u = units_per_block;
    let (ex0, ey0, ez0) = (eden_min[0] - m, eden_min[1] - m, (eden_min[2] - m).max(0));
    let (ex1, ey1, ez1) = (eden_max[0] + m, eden_max[1] + m, eden_max[2] + m);

    let inner_min = [ex0 * u, -(ey1 + 1) * u, ez0 * u];
    let inner_max = [(ex1 + 1) * u, -ey0 * u, (ez1 + 1) * u];
    let t = SHELL_THICKNESS_UNITS;
    let outer_min = [inner_min[0] - t, inner_min[1] - t, inner_min[2] - t];
    let outer_max = [inner_max[0] + t, inner_max[1] + t, inner_max[2] + t];

    let mat = || SHELL_MATERIAL.to_string();
    vec![
        VmfSolid::RawBox { min: outer_min, max: [outer_max[0], outer_max[1], inner_min[2]], material: mat() },
        VmfSolid::RawBox { min: [outer_min[0], outer_min[1], inner_max[2]], max: outer_max, material: mat() },
        VmfSolid::RawBox { min: [outer_min[0], outer_min[1], inner_min[2]], max: [inner_min[0], outer_max[1], inner_max[2]], material: mat() },
        VmfSolid::RawBox { min: [inner_max[0], outer_min[1], inner_min[2]], max: [outer_max[0], outer_max[1], inner_max[2]], material: mat() },
        VmfSolid::RawBox { min: [inner_min[0], outer_min[1], inner_min[2]], max: [inner_max[0], inner_min[1], inner_max[2]], material: mat() },
        VmfSolid::RawBox { min: [inner_min[0], inner_max[1], inner_min[2]], max: [inner_max[0], outer_max[1], inner_max[2]], material: mat() },
    ]
}

fn shell_entities(eden_min: [i32; 3], eden_max: [i32; 3], units_per_block: i32, sky: u8) -> String {
    let u = units_per_block;
    let cx = (eden_min[0] + eden_max[0] + 1) * u / 2;
    let cy = -(eden_min[1] + eden_max[1] + 1) * u / 2;
    let spawn_z = (eden_max[2] + 1) * u + u;
    let [r, g, b] = PAINT_RGB.get(sky as usize).copied().unwrap_or([200, 220, 255]);
    format!(
        "entity\n{{\n\t\"id\" \"900001\"\n\t\"classname\" \"light_environment\"\n\t\"origin\" \"{cx} {cy} {spawn_z}\"\n\t\"angles\" \"0 0 0\"\n\t\"pitch\" \"-60\"\n\t\"_light\" \"{r} {g} {b} 200\"\n\t\"_ambient\" \"{r} {g} {b} 20\"\n\t\"_lightHDR\" \"-1 -1 -1 1\"\n\t\"_lightscaleHDR\" \"1\"\n\t\"_ambientHDR\" \"-1 -1 -1 1\"\n\t\"_AmbientScaleHDR\" \"1\"\n\t\"SunSpreadAngle\" \"0\"\n}}\n\
         entity\n{{\n\t\"id\" \"900002\"\n\t\"classname\" \"info_player_start\"\n\t\"origin\" \"{cx} {cy} {spawn_z}\"\n\t\"angles\" \"0 0 0\"\n}}\n",
    )
}

/// Merge + guard + serialize. Returns the VMF text, brush count, side count, and the distinct
/// `(block_type, paint)` materials referenced.
#[allow(clippy::type_complexity)]
pub fn build_vmf(voxels: &RegionVoxels, opts: &BuildOpts) -> Result<(String, usize, usize, Vec<(u8, u8)>), String> {
    let units_per_block = opts.units_per_block;
    if units_per_block <= 0 {
        return Err(format!("units_per_block must be positive (got {units_per_block})"));
    }
    let mut solids: Vec<VmfSolid> = Vec::new();
    let opaque = if opts.merge_across_materials { merge_region_unified(voxels) } else { merge_region(voxels) };
    for b in opaque { solids.push(VmfSolid::Cuboid(b)); }
    let transparent = if opts.merge_across_materials { merge_transparent_region_unified(voxels) } else { merge_transparent_region(voxels) };
    for b in transparent { solids.push(VmfSolid::Cuboid(b)); }
    for (x, y, z, bt, paint) in collect_ramp_wedge_cells(voxels) {
        solids.push(VmfSolid::RampWedge { x, y, z, bt, paint });
    }
    if solids.is_empty() {
        return Err("No exportable blocks in the selection — nothing to export".into());
    }

    let mut materials: Vec<(u8, u8)> = solids.iter().filter_map(VmfSolid::bt_paint).collect();
    materials.sort_unstable();
    materials.dedup();

    let (sx1, sy1, sz1, sx2, sy2, sz2) = region_bounds(voxels);
    let extra_entities = if opts.include_shell {
        let eden_min = [sx1, sy1, sz1];
        let eden_max = [sx2, sy2, sz2];
        solids.extend(skybox_shell(eden_min, eden_max, units_per_block));
        shell_entities(eden_min, eden_max, units_per_block, 0)
    } else {
        String::new()
    };

    if solids.len() > opts.max_brushes {
        return Err(format!(
            "Export would produce {} brushes, over the limit of {} (Source maps cap at {SOURCE_MAX_BRUSHES} total) — shrink the selection or split the export",
            solids.len(), opts.max_brushes,
        ));
    }
    let side_count: usize = solids.iter().map(VmfSolid::side_count).sum();
    let text = write_vmf(&solids, units_per_block, 0, &extra_entities, opts.texture_mode);
    Ok((text, solids.len(), side_count, materials))
}

/// Export a [`RegionVoxels`] as a `.vmf` (+ optional materials sidecar), all as in-memory
/// `(path, bytes)` pairs ready for `pipeline::package_zip`.
pub fn export(voxels: &RegionVoxels, stem: &str, opts: &BuildOpts) -> Result<Vec<(String, Vec<u8>)>, String> {
    let (text, _brush_count, _side_count, materials) = build_vmf(voxels, opts)?;
    let mut files = vec![(format!("{stem}.vmf"), text.into_bytes())];
    if opts.texture_mode == TextureMode::FlatColor {
        let (sidecar, _names) = build_materials_sidecar(&materials, 0);
        files.extend(sidecar);
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greedy_merge_cube_is_one_box() {
        let mut cells = Vec::new();
        for x in 0..3 { for y in 0..3 { for z in 0..3 { cells.push((x, y, z)); } } }
        let boxes = greedy_merge_boxes(&cells);
        assert_eq!(boxes.len(), 1);
        assert_eq!(boxes[0], (0, 0, 0, 2, 2, 2));
    }

    #[test]
    fn greedy_merge_l_shape_exact_cover() {
        // An L in the XY plane, one layer thick in Z.
        let mut cells: HashSet<(i32, i32, i32)> = HashSet::new();
        for x in 0..4 { cells.insert((x, 0, 0)); }
        for y in 0..4 { cells.insert((0, y, 0)); }
        let list: Vec<_> = cells.iter().copied().collect();
        let boxes = greedy_merge_boxes(&list);
        let mut covered: HashSet<(i32, i32, i32)> = HashSet::new();
        for (x0, y0, z0, x1, y1, z1) in &boxes {
            for x in *x0..=*x1 { for y in *y0..=*y1 { for z in *z0..=*z1 {
                assert!(!covered.contains(&(x, y, z)), "cell covered twice");
                covered.insert((x, y, z));
            }}}
        }
        assert_eq!(covered, cells);
    }

    #[test]
    fn source_bounds_transform_matches_hand_computation() {
        let b = MergedBox { x0: 1, y0: 2, z0: 3, x1: 4, y1: 5, z1: 6, bt: 2, paint: 0 };
        let (min, max) = source_bounds(&b, 10);
        assert_eq!(min, [10, -60, 30]);
        assert_eq!(max, [50, -20, 70]);
    }

    fn assert_faces_outward(planes: &[[[i32; 3]; 3]], center: [f64; 3]) {
        for p in planes {
            let n = plane_normal(*p);
            let d: f64 = (0..3).map(|i| n[i] as f64 * (p[0][i] as f64 - center[i])).sum();
            assert!(d > 0.0, "face {p:?} normal {n:?} does not point outward from {center:?}");
        }
    }

    #[test]
    fn box_face_planes_wind_outward() {
        let min = [0, 0, 0];
        let max = [10, 10, 10];
        let planes = box_face_planes(min, max);
        assert_faces_outward(&planes, [5.0, 5.0, 5.0]);
    }

    #[test]
    fn ramp_prism_five_sides_outward_every_direction() {
        for dir in 0u8..4 {
            let eden = ramp_eden_planes(0, 0, 0, dir);
            let source: [[[i32; 3]; 3]; 5] = eden.map(|tri| tri.map(|[x, y, z]| source_vertex(x, y, z, 1)));
            let oriented = orient_outward(source);
            let mut sum = [0.0; 3];
            let mut n = 0.0;
            for p in &oriented { for v in p { sum[0]+=v[0] as f64; sum[1]+=v[1] as f64; sum[2]+=v[2] as f64; n+=1.0; } }
            let center = [sum[0]/n, sum[1]/n, sum[2]/n];
            assert_faces_outward(&oriented, center);
        }
    }

    #[test]
    fn wedge_prism_five_sides_outward_every_direction() {
        for dir in 0u8..4 {
            let eden = wedge_eden_planes(0, 0, 0, dir);
            let source: [[[i32; 3]; 3]; 5] = eden.map(|tri| tri.map(|[x, y, z]| source_vertex(x, y, z, 1)));
            let oriented = orient_outward(source);
            let mut sum = [0.0; 3];
            let mut n = 0.0;
            for p in &oriented { for v in p { sum[0]+=v[0] as f64; sum[1]+=v[1] as f64; sum[2]+=v[2] as f64; n+=1.0; } }
            let center = [sum[0]/n, sum[1]/n, sum[2]/n];
            assert_faces_outward(&oriented, center);
        }
    }

    #[test]
    fn vtf_header_layout_and_pixel_dump() {
        let bytes = write_vtf(2, 2, [10, 20, 30]);
        assert_eq!(&bytes[0..4], b"VTF\0");
        assert_eq!(bytes.len(), VTF_HEADER_SIZE + 2 * 2 * 4);
        // First pixel is BGRA.
        let px = &bytes[VTF_HEADER_SIZE..VTF_HEADER_SIZE + 4];
        assert_eq!(px, &[30, 20, 10, 255]);
    }

    #[test]
    fn vmt_marks_translucent_only_when_requested() {
        let opaque = write_vmt("edentomc/m_2", false);
        assert!(!opaque.contains("$translucent"));
        let water = write_vmt("edentomc/m_20", true);
        assert!(water.contains("$translucent"));
    }

    #[test]
    fn material_name_splits_on_paint_but_not_shape() {
        assert_eq!(material_name(2, 0), "edentomc/m_2");
        assert_eq!(material_name(2, 5), "edentomc/m_2_p5");
        assert_ne!(material_name(2, 0), material_name(2, 5));
    }

    #[test]
    fn dominant_material_tie_breaks_to_smallest_tuple() {
        let mut cells = CellMaterials::new();
        cells.insert((0, 0, 0), (5, 0));
        cells.insert((1, 0, 0), (2, 0));
        let winner = dominant_material(&cells, 0, 0, 0, 1, 0, 0);
        assert_eq!(winner, (2, 0));
    }
}
