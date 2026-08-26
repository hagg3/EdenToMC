//! Static-geometry export tests (Phase 9, `export/`). Builds a small synthetic region — a
//! single 16×16×1 slab of stone in one chunk — via the existing `fixtures.rs` builder and
//! `SliceSource`, then runs it through each of the four formats.

#[path = "fixtures.rs"]
mod fixtures;

use eden_converter::export::vmf::{BuildOpts, TextureMode};
use eden_converter::export::{check_export_volume, collect_region, obj, vmf, vox, MAX_EXPORT_VOXELS};
use eden_converter::region::Region;
use eden_converter::source::SliceSource;
use fixtures::{ChunkSize, FixtureWorld};

/// A single chunk, one Z layer (z=0) entirely stone (type 2), the rest of the column air.
fn slab_world() -> Vec<u8> {
    FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .home(0.0, 64.0, 0.0)
        .column(0, 0, |col| {
            // `ColumnData::set_voxel(band, x, y, z, ...)`: `x` = first horizontal, `y` =
            // *vertical* (matches `eden_voxel_idx`'s third positional param), `z` = second
            // horizontal — so a flat slab at vertical 0 varies `x`/`z`, not `x`/`y`.
            for ex in 0..16usize {
                for ez in 0..16usize {
                    col.set_voxel(0, ex, 0, ez, 2, 0); // band 0, vertical-local=0, stone
                }
            }
        })
        .build()
}

/// Region matching `slab_world`'s populated slab exactly: chunk (0,0), z 0..=0.
fn slab_region() -> Region {
    Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 0, z_max: 0 }
}

fn count_obj_lines(obj_text: &str) -> (usize, usize) {
    let v = obj_text.lines().filter(|l| l.starts_with("v ")).count();
    let f = obj_text.lines().filter(|l| l.starts_with("f ")).count();
    (v, f)
}

#[test]
fn obj_export_produces_expected_face_count_for_a_flat_slab() {
    let data = slab_world();
    let mut src = SliceSource::new(&data).unwrap();
    let voxels = collect_region(&mut src, slab_region(), "OBJ").expect("region within cap");
    let files = obj::export(&voxels, "world", 0).expect("obj export succeeds");

    let obj_bytes = &files.iter().find(|(name, _)| name == "world.obj").expect("world.obj present").1;
    let obj_text = String::from_utf8(obj_bytes.clone()).expect("obj is valid utf8 text");
    let (v_count, f_count) = count_obj_lines(&obj_text);

    // 16x16 solid slab, one block tall, isolated (no neighbours outside the region):
    // top face (256) + bottom face (256) + perimeter side faces (4 edges * 16 = 64) = 576
    // quads, each contributing 4 "v" lines and 1 "f" line.
    let expected_quads = 256 + 256 + 64;
    assert_eq!(f_count, expected_quads, "face count for an isolated 16x16x1 slab");
    assert_eq!(v_count, expected_quads * 4, "vertex count (4 per quad, no de-dup)");

    // Sanity: it should also at least look like a valid OBJ (mtllib reference present, a
    // usemtl line present, faces reference the preceding 4 vertices).
    assert!(obj_text.contains("mtllib world.mtl"));
    assert!(obj_text.contains("usemtl m_2_0"));
    assert!(files.iter().any(|(name, _)| name == "world.mtl"));
}

#[test]
fn vmf_export_merges_the_slab_into_one_brush() {
    let data = slab_world();
    let mut src = SliceSource::new(&data).unwrap();
    let voxels = collect_region(&mut src, slab_region(), "VMF").expect("region within cap");

    let opts = BuildOpts::default();
    let (text, brush_count, side_count, materials) = vmf::build_vmf(&voxels, &opts).expect("vmf builds");

    // A single contiguous 16x16x1 slab of one material greedy-merges into exactly one box.
    assert_eq!(brush_count, 1, "one merged cuboid brush");
    assert_eq!(side_count, 6, "a cuboid has 6 sides");
    assert_eq!(materials, vec![(2, 0)]);
    assert!(text.contains("\"classname\" \"func_detail\""));
    assert!(text.contains("dev/dev_measuregeneric01"), "Dev mode (default) uses the dev texture");
}

#[test]
fn vmf_flat_color_mode_writes_a_materials_sidecar() {
    let data = slab_world();
    let mut src = SliceSource::new(&data).unwrap();
    let voxels = collect_region(&mut src, slab_region(), "VMF").expect("region within cap");

    let opts = BuildOpts { texture_mode: TextureMode::FlatColor, ..BuildOpts::default() };
    let files = vmf::export(&voxels, "world", &opts).expect("vmf export succeeds");

    assert!(files.iter().any(|(name, _)| name == "world.vmf"));
    assert!(files.iter().any(|(name, _)| name == "materials/edentomc/m_2.vtf"));
    assert!(files.iter().any(|(name, _)| name == "materials/edentomc/m_2.vmt"));
    assert!(files.iter().any(|(name, _)| name == "materials/README.txt"));
}

#[test]
fn vox_export_round_trips_declared_dimensions() {
    let data = slab_world();
    let mut src = SliceSource::new(&data).unwrap();
    let voxels = collect_region(&mut src, slab_region(), "VOX").expect("region within cap");
    let (files, total_voxels) = vox::export(&voxels, "world", 0).expect("vox export succeeds");
    assert_eq!(total_voxels, 256);

    let bytes = &files.iter().find(|(name, _)| name == "world.vox").unwrap().1;
    assert_eq!(&bytes[0..4], b"VOX ");
    let version = i32::from_le_bytes(bytes[4..8].try_into().unwrap());
    assert_eq!(version, 150);
    assert_eq!(&bytes[8..12], b"MAIN");

    // Walk chunks looking for the first SIZE chunk and check its declared (w, h, d).
    let mut pos = 20usize; // after MAIN's 12-byte header + its own (0-length) content
    let mut found = false;
    while pos + 12 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let content_len = i32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().unwrap()) as usize;
        let children_len = i32::from_le_bytes(bytes[pos + 8..pos + 12].try_into().unwrap()) as usize;
        let content_start = pos + 12;
        if id == b"SIZE" {
            let w = i32::from_le_bytes(bytes[content_start..content_start + 4].try_into().unwrap());
            let h = i32::from_le_bytes(bytes[content_start + 4..content_start + 8].try_into().unwrap());
            let d = i32::from_le_bytes(bytes[content_start + 8..content_start + 12].try_into().unwrap());
            assert_eq!((w, h, d), (16, 16, 1), "declared model size matches the slab's real extents");
            found = true;
            break;
        }
        pos = content_start + content_len + children_len;
    }
    assert!(found, "a SIZE chunk should be present");
}

#[test]
fn json_export_counts_every_nonair_block() {
    let data = slab_world();
    let mut src = SliceSource::new(&data).unwrap();
    let voxels = collect_region(&mut src, slab_region(), "JSON").expect("region within cap");
    let (files, count) = eden_converter::export::json::export(&voxels, "world", "FixtureWorld", 0).expect("json export succeeds");
    assert_eq!(count, 256);
    assert!(files.iter().any(|(name, _)| name == "world.json.gz"));
}

/// All four formats refuse an over-cap region before any buffering — checked directly via
/// `check_export_volume` (what `collect_region` calls first) so the test doesn't need to
/// actually build/hold a many-million-voxel fixture.
#[test]
fn all_formats_refuse_a_region_above_the_voxel_cap() {
    // (4096 chunks wide) * 16 = 65536 blocks per side, * 64 z = far over MAX_EXPORT_VOXELS.
    let huge = Region { cx_min: 0, cx_max: 4095, cz_min: 0, cz_max: 4095, z_min: 0, z_max: 63 };
    for what in ["OBJ", "VMF", "JSON", "VOX"] {
        let err = check_export_volume(&huge, what).expect_err("must refuse an over-cap region");
        assert!(err.contains(what), "error should name the format: {err}");
        assert!(err.contains("limit"), "error should say it's a limit: {err}");
        // fmt_big renders MAX_EXPORT_VOXELS (24_000_000) as "24 million".
        assert!(err.contains("24 million"), "error should spell out the cap: {err}");
    }
}

#[test]
fn collect_region_refuses_over_cap_before_reading_any_column() {
    let data = slab_world();
    let mut src = SliceSource::new(&data).unwrap();
    let huge = Region { cx_min: 0, cx_max: 4095, cz_min: 0, cz_max: 4095, z_min: 0, z_max: 63 };
    let err = collect_region(&mut src, huge, "OBJ").expect_err("oversized region must be refused");
    assert!(err.contains("more than"), "{err}");
    let _ = MAX_EXPORT_VOXELS; // sanity: constant is reachable from tests
}
