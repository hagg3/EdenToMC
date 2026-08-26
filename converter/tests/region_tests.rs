//! Region-restricted conversion (Phase 9, `region.rs`/`pipeline::ConvertOptions::region`).
//!
//! The critical property: `region: None` (and a region wide enough to cover everything) must
//! be byte-for-byte identical to the pre-Phase-9 unfiltered output. If a golden here moved,
//! the region filter is not a true no-op on the default path — see `CLAUDE.md`'s gate-priority
//! note.

#[path = "fixtures.rs"]
mod fixtures;
#[path = "golden.rs"]
mod golden;

use eden_converter::convert_with_report;
use eden_converter::pipeline::ConvertOptions;
use eden_converter::region::Region;
use fixtures::{ChunkSize, FixtureWorld};
use golden::hash_output_zip;

fn flat_column(block_type: u8) -> impl FnOnce(&mut fixtures::ColumnData) {
    move |col| {
        for band in 0..col.bytes.len() / fixtures::BAND_SIZE {
            col.fill_band(band, block_type);
        }
    }
}

/// A 2×2-chunk world (four columns), each a distinct solid block type, so a region test can
/// tell columns apart by their converted contents.
fn four_chunk_world() -> Vec<u8> {
    FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .home(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2)) // stone
        .column(1, 0, flat_column(3)) // dirt
        .column(0, 1, flat_column(4)) // sand
        .column(1, 1, flat_column(13)) // brick
        .build()
}

#[test]
fn region_none_matches_region_covering_everything() {
    let data = four_chunk_world();

    let (zip_none, report_none) =
        convert_with_report(&data, None, ConvertOptions::default()).expect("region: None converts");

    let covering = Region { cx_min: -1000, cx_max: 1000, cz_min: -1000, cz_max: 1000, z_min: 0, z_max: 63 };
    let (zip_region, report_region) = convert_with_report(
        &data,
        None,
        ConvertOptions { region: Some(covering), ..ConvertOptions::default() },
    )
    .expect("a fully-covering region converts");

    assert_eq!(hash_output_zip(&zip_none), hash_output_zip(&zip_region));
    assert_eq!(report_none.columns_converted, report_region.columns_converted);
    assert_eq!(report_region.columns_skipped_by_region, 0);
    assert_eq!(report_none.columns_skipped_by_region, 0);
}

#[test]
fn region_excludes_columns_outside_box() {
    let data = four_chunk_world();

    // Restrict to exactly the (0,0) chunk.
    let one_chunk = Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 0, z_max: 63 };
    let (_zip, report) = convert_with_report(
        &data,
        None,
        ConvertOptions { region: Some(one_chunk), ..ConvertOptions::default() },
    )
    .expect("single-chunk region converts");

    // The source still reads all 4 columns; only 1 is emitted, 3 skipped.
    assert_eq!(report.columns_converted, 4);
    assert_eq!(report.columns_skipped_by_region, 3);
    // flat_column fills every band (4, for Legacy64z) with a solid block, so the one emitted
    // column contributes 4 sections.
    assert_eq!(report.sections_written, 4);

    // Compare against a hand-built single-column world covering just that chunk: the
    // converted region output must match converting that column alone (mod recentre, which
    // is identical since the player position — chunk (0,0) — doesn't change).
    let single = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .home(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .build();
    let (zip_single, _r) = convert_with_report(&single, None, ConvertOptions::default()).unwrap();
    let (zip_region, _r2) = convert_with_report(
        &data,
        None,
        ConvertOptions { region: Some(one_chunk), ..ConvertOptions::default() },
    )
    .unwrap();
    assert_eq!(hash_output_zip(&zip_single), hash_output_zip(&zip_region));
}

#[test]
fn region_z_range_clips_exactly() {
    // A single column, two bands: band 0 all stone (z 0..16), band 1 all dirt (z 16..32).
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .home(0.0, 64.0, 0.0)
        .column(0, 0, |col| {
            col.fill_band(0, 2);
            col.fill_band(1, 3);
        })
        .build();

    // z_max = 15 (last block of band 0): band 1 must be entirely excluded.
    let clipped = Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 0, z_max: 15 };
    let (_zip, report) = convert_with_report(
        &data,
        None,
        ConvertOptions { region: Some(clipped), ..ConvertOptions::default() },
    )
    .unwrap();
    // Only band 0 (one section) should have been written.
    assert_eq!(report.sections_written, 1);

    // z_max = 16 (first block of band 1): both bands now contribute at least one voxel.
    let just_over = Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 0, z_max: 16 };
    let (_zip2, report2) = convert_with_report(
        &data,
        None,
        ConvertOptions { region: Some(just_over), ..ConvertOptions::default() },
    )
    .unwrap();
    assert_eq!(report2.sections_written, 2);
}

#[test]
fn region_clamps_spawn_into_bounds() {
    // Home sits in chunk (5, 5), well outside a region restricted to chunk (0,0) — the
    // exported spawn must not land in the void.
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .home(85.0, 64.0, 85.0) // chunk (5,5)
        .column(0, 0, flat_column(2))
        .build();

    let region = Region { cx_min: 0, cx_max: 0, cz_min: 0, cz_max: 0, z_min: 0, z_max: 63 };
    let (zip, _report) = convert_with_report(
        &data,
        None,
        ConvertOptions { region: Some(region), ..ConvertOptions::default() },
    )
    .unwrap();

    // Decode level.dat and check the spawn X/Z fall inside the region's output-space box
    // (chunk (0,0) recentred on itself is blocks 0..16).
    let cursor = std::io::Cursor::new(&zip);
    let mut archive = zip::ZipArchive::new(cursor).unwrap();
    let mut level_dat_gz = Vec::new();
    {
        use std::io::Read;
        archive.by_name("level.dat").unwrap().read_to_end(&mut level_dat_gz).unwrap();
    }
    let mut nbt = Vec::new();
    {
        use std::io::Read;
        flate2::read::GzDecoder::new(&level_dat_gz[..]).read_to_end(&mut nbt).unwrap();
    }
    let spawn_x = find_be_i32(&nbt, 3, "SpawnX").expect("SpawnX present");
    let spawn_z = find_be_i32(&nbt, 3, "SpawnZ").expect("SpawnZ present");
    assert!((0..16).contains(&spawn_x), "SpawnX {spawn_x} should be clamped into chunk (0,0)");
    assert!((0..16).contains(&spawn_z), "SpawnZ {spawn_z} should be clamped into chunk (0,0)");
}

fn find_be_i32(haystack: &[u8], tag: u8, name: &str) -> Option<i32> {
    let mut needle = vec![tag];
    needle.extend_from_slice(&(name.len() as u16).to_be_bytes());
    needle.extend_from_slice(name.as_bytes());
    let pos = haystack.windows(needle.len()).position(|w| w == needle)?;
    let start = pos + needle.len();
    Some(i32::from_be_bytes(haystack[start..start + 4].try_into().ok()?))
}
