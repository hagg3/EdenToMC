//! End-to-end conversion tests: `.eden` fixture bytes → output ZIP, via the same
//! `convert()` entry point the web app calls. Establishes the golden-output net that
//! Phase 3 (collapsing the three pipelines) must not disturb.

#[path = "fixtures.rs"]
mod fixtures;
#[path = "golden.rs"]
mod golden;

use eden_converter::convert;
use fixtures::{ChunkSize, FixtureWorld};
use golden::{gz_wrap, hash_output_zip, read_zip_entry, region_files, zip_wrap};
use std::io::Read;

fn flat_column(block_type: u8) -> impl FnOnce(&mut fixtures::ColumnData) {
    move |col| {
        for band in 0..col.bytes.len() / fixtures::BAND_SIZE {
            col.fill_band(band, block_type);
        }
    }
}

/// Find a top-level NBT scalar tag by name and read the big-endian value that follows
/// its header. Good enough for regression pins without writing a full NBT reader.
fn find_be_i32(haystack: &[u8], tag: u8, name: &str) -> Option<i32> {
    let mut needle = vec![tag];
    needle.extend_from_slice(&(name.len() as u16).to_be_bytes());
    needle.extend_from_slice(name.as_bytes());
    let pos = haystack.windows(needle.len()).position(|w| w == needle)?;
    let start = pos + needle.len();
    Some(i32::from_be_bytes(haystack[start..start + 4].try_into().ok()?))
}

// ── level.dat ────────────────────────────────────────────────────────────────

#[test]
fn level_dat_decodes_and_has_expected_fields() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 70.0, 0.0)
        .home(5.0, 80.0, -3.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(3))
        .build();

    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    let level_dat_gz = read_zip_entry(&zip, "level.dat");

    let mut decoder = flate2::read::GzDecoder::new(&level_dat_gz[..]);
    let mut nbt = Vec::new();
    decoder.read_to_end(&mut nbt).expect("level.dat should be valid gzip");

    assert_eq!(find_be_i32(&nbt, 3, "DataVersion"), Some(1343));
    // Spawn comes from `home`, not `pos` (CLAUDE.md "Known output-side gaps"). X/Z are
    // recentred the same way every block in the world is — player is at chunk (0, 0)
    // here, so the recentre is a no-op and spawn X/Z equal home X/Z, truncated to blocks.
    assert_eq!(find_be_i32(&nbt, 3, "SpawnX"), Some(5));
    assert_eq!(find_be_i32(&nbt, 3, "SpawnY"), Some(80));
    assert_eq!(find_be_i32(&nbt, 3, "SpawnZ"), Some(-3));
}

// ── region output ────────────────────────────────────────────────────────────

#[test]
fn legacy_64z_multi_produces_expected_regions() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(3))
        .column(0, 1, flat_column(8))
        .creature_block(200)
        .build();

    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    let regions = region_files(&zip);

    // All three columns are within chunk (0,0)'s region after recentring on the
    // player chunk (player at pos (0,64,0) → chunk (0,0), so out_cx/out_cz == cx/cz).
    assert_eq!(regions, vec!["region/r.0.0.mca".to_string()]);
}

#[test]
fn new_dawn_256z_produces_regions() {
    let data = FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .pos(0.0, 128.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(4))
        .build();

    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    assert_eq!(region_files(&zip), vec!["region/r.0.0.mca".to_string()]);
}

#[test]
fn legacy_single_chunk_produces_a_region() {
    // Phase 2 regression: before the version@92 fix a single-column legacy world silently
    // converted to a ZIP containing only level.dat. Mirrors
    // parse_tests::legacy_single_chunk_keeps_its_only_column.
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .build();

    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    assert_eq!(
        region_files(&zip),
        vec!["region/r.0.0.mca".to_string()],
        "a single-column legacy world must not lose its only column (Phase 2)"
    );
}

// ── golden output ────────────────────────────────────────────────────────────
//
// These pin the exact converted contents of each fixture. A change here after Phase 1
// means the conversion output changed — expected in Phase 2 (for the single-chunk case)
// and Phase 6 (block mapping), a red flag anywhere else, especially Phase 3.

#[test]
fn golden_legacy_64z_multi() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(3))
        .column(0, 1, flat_column(8))
        .creature_block(200)
        .build();
    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    // Golden hash moved in Phase 5: chunk-level DataVersion, spawn from `home`, void
    // generator by default, hoisted region/ directory entry (CLAUDE.md Phase 5).
    assert_eq!(hash_output_zip(&zip), 0xc6873aaa591fcc7, "golden output changed for legacy_64z_multi");
}

#[test]
fn golden_new_dawn_256z() {
    let data = FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .pos(0.0, 128.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(4))
        .build();
    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    // Golden hash moved in Phase 5 — see golden_legacy_64z_multi.
    assert_eq!(hash_output_zip(&zip), 0xfafd39b6f4da34a4, "golden output changed for new_dawn_256z");
}

#[test]
fn golden_broken_terrain() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../broken-terrain-535608.eden");
    let data = std::fs::read(path).expect("broken-terrain-535608.eden should be present in repo root");
    let zip = convert(&data, None, None, None).expect("conversion should succeed");
    // Golden hash moved in Phase 5 — see golden_legacy_64z_multi.
    assert_eq!(hash_output_zip(&zip), 0xcd930e29ea338827, "golden output changed for broken-terrain-535608.eden");
}

// ── cross-path drift ─────────────────────────────────────────────────────────
//
// Phase 3's regression net. `convert()` dispatches on container magic to three code
// paths that were near-verbatim copies and had already drifted apart (different
// offset-validity checks, different error behaviour on a bad `directory_offset`).
// Feeding the *same* world through all three and demanding identical output is the
// test that should have existed before they were ever copied.

fn assert_all_paths_agree(eden_bytes: &[u8], label: &str) {
    let raw = convert(eden_bytes, None, None, None).unwrap_or_else(|e| panic!("{label}: raw path failed: {e:?}"));
    let zipped = zip_wrap(eden_bytes, "world.eden");
    let zip_out = convert(&zipped, None, None, None).unwrap_or_else(|e| panic!("{label}: ZIP path failed: {e:?}"));
    let gzipped = gz_wrap(eden_bytes);
    let gz_out = convert(&gzipped, None, None, None).unwrap_or_else(|e| panic!("{label}: gzip path failed: {e:?}"));

    let (h_raw, h_zip, h_gz) = (
        hash_output_zip(&raw),
        hash_output_zip(&zip_out),
        hash_output_zip(&gz_out),
    );
    assert_eq!(h_raw, h_zip, "{label}: ZIP path output differs from the raw path");
    assert_eq!(h_raw, h_gz, "{label}: gzip path output differs from the raw path");
}

#[test]
fn all_three_paths_agree_on_legacy_64z() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(3))
        .column(0, 1, flat_column(8))
        .creature_block(200)
        .build();
    assert_all_paths_agree(&data, "legacy_64z_multi");
}

#[test]
fn all_three_paths_agree_on_256z() {
    let data = FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .pos(0.0, 128.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(4))
        .build();
    assert_all_paths_agree(&data, "new_dawn_256z");
}

#[test]
fn all_three_paths_agree_on_single_chunk() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .build();
    assert_all_paths_agree(&data, "legacy_single_chunk");
}

#[test]
fn all_three_paths_agree_on_a_real_world() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../broken-terrain-535608.eden");
    let data = std::fs::read(path).expect("broken-terrain-535608.eden should be present in repo root");
    assert_all_paths_agree(&data, "broken-terrain-535608.eden");
}

#[test]
fn all_three_paths_agree_on_a_sign_trailer_world() {
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(2, 0, flat_column(3))
        .sign_trailer(3)
        .build();
    assert_all_paths_agree(&data, "sign_trailer");
}
