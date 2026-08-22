//! Header/directory/chunk-size-detection regression tests, driven through the
//! slice-backed [`SliceSource`] — the same reader `convert()` uses for raw `.eden` files.
//!
//! These are the "Assertions to establish now" from Phase 1 of
//! `working/PLAN-2026-08-22.md`. The `version@92` offset bug they originally documented
//! was fixed in Phase 2; these now assert the corrected values. Phase 3 replaced
//! `eden::parse_world` with `SliceSource`, so they read `src.info()` rather than a
//! `World` struct, and band counts come from the world rather than from each column.

#[path = "fixtures.rs"]
mod fixtures;

use eden_converter::eden;
use eden_converter::source::{ColumnSource, SliceSource};
use fixtures::{ChunkSize, FixtureWorld};
use std::sync::OnceLock;

fn flat_column(block_type: u8) -> impl FnOnce(&mut fixtures::ColumnData) {
    move |col| {
        for band in 0..col.bytes.len() / fixtures::BAND_SIZE {
            col.fill_band(band, block_type);
        }
    }
}

// ── legacy_64z_multi ─────────────────────────────────────────────────────────

fn legacy_64z_multi() -> Vec<u8> {
    FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(8.0, 70.0, 8.0)
        .column(0, 0, flat_column(2)) // stone
        .column(1, 0, flat_column(3)) // dirt
        .column(0, 1, flat_column(8)) // grass
        .creature_block(200)
        .build()
}

#[test]
fn legacy_64z_multi_parses() {
    let data = legacy_64z_multi();
    let src = SliceSource::new(&data).expect("legacy_64z_multi should parse");
    let info = src.info();

    assert_eq!(info.columns.len(), 3);
    assert_eq!(info.header.seed, 12345);

    assert_eq!(info.chunks_per_column, 4, "expected 4 bands (legacy 64z)");
    // Phase 4: the 200-slot creature block leaves exactly 12 000 bytes after the last
    // 32 768-byte column, so the creature-gap rule decides before min-gap is consulted.
    assert_eq!(info.chunk_size_rule, eden::ChunkSizeRule::CreatureGap);

    let col00 = info.columns.iter().position(|c| c.cx == 0 && c.cz == 0).unwrap();
    let bands = src.column_bands(col00);
    assert_eq!(bands.bands(), 4);
    assert_eq!(bands.block(0, eden::eden_voxel_idx(0, 0, 0)), 2);
}

// ── new_dawn_256z ────────────────────────────────────────────────────────────

fn new_dawn_256z() -> Vec<u8> {
    FixtureWorld::new()
        .version(5)
        .chunk_size(ChunkSize::New256z)
        .pos(0.0, 128.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(1, 0, flat_column(4)) // sand
        .build()
}

#[test]
fn new_dawn_256z_parses() {
    let data = new_dawn_256z();
    let src = SliceSource::new(&data).expect("new_dawn_256z should parse");

    assert_eq!(src.info().columns.len(), 2);
    assert_eq!(src.info().chunks_per_column, 16, "expected 16 bands (256z)");
}

// ── legacy_single_chunk — the data-loss reproducer ──────────────────────────

fn legacy_single_chunk() -> Vec<u8> {
    FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .build()
}

#[test]
fn legacy_single_chunk_version_field_reads_correctly() {
    let data = legacy_single_chunk();
    let src = SliceSource::new(&data).expect("header/directory should still parse");
    let world = src.info();

    // Phase 2: `version` is at byte 92, not 90. Reading at 90 gave 4 << 16 == 262144,
    // which compares >= 5 and so selected the 256z path for every legacy world.
    assert_eq!(world.header.version, 4, "version must be read at byte 92 — see AUDIT-2026-08-22.md §5");
}

#[test]
fn legacy_single_chunk_keeps_its_only_column() {
    let data = legacy_single_chunk();
    let src = SliceSource::new(&data).expect("header/directory should still parse");
    let world = src.info();

    // Phase 2: single-column worlds fall back to the version field to pick 4 vs 16 bands.
    // With version misread as >= 5 the parser assumed 16 bands, required a 131072-byte
    // column, and silently dropped the only (32768-byte) column as "truncated".
    assert_eq!(world.columns.len(), 1, "the single legacy column must survive parsing");
    assert_eq!(world.chunks_per_column, 4, "a version-4 world is legacy 64z");
    // Phase 4: with no creature block the single column ends exactly at the directory,
    // so the creature-gap rule resolves it — min-gap never could (it needs two columns).
    assert_eq!(world.chunk_size_rule, eden::ChunkSizeRule::CreatureGap);
}

// ── sign_trailer ─────────────────────────────────────────────────────────────

fn sign_trailer_world() -> Vec<u8> {
    FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(0, 0, flat_column(2))
        .column(2, 0, flat_column(3))
        .sign_trailer(3)
        .build()
}

#[test]
fn sign_trailer_rows_are_rejected_by_the_coordinate_gate() {
    let data = sign_trailer_world();
    let src = SliceSource::new(&data).expect("sign_trailer world should parse");
    let world = src.info();

    // Sign-trailer rows are tagged x = 0xFFFFFFFF (-1 as i32) and carry offsets that look
    // like column offsets. Only the coordinate gate — the game's own `twoToOne` range,
    // 0..1<<15 — rejects them (Phase 4, audit §"Chunk directory").
    assert_eq!(world.columns.len(), 2);
    assert!(world.columns.iter().all(|c| c.cx != -1));
    assert_eq!(world.directory_rows, 5, "2 real columns + 3 sign rows");
    assert_eq!(world.rejected_rows, 3, "the 3 sign rows must be rejected");
}

#[test]
fn sign_trailer_does_not_poison_256z_detection() {
    // The severe case from the audit: a bogus row whose offset sits within 131 072 bytes
    // of a real one drags min-gap down and silently downgrades a 256z world to 64z,
    // discarding z 64–255. `quarry`'s real trailer does exactly this (min gap 60).
    // `version` is deliberately 4 here so the version rule cannot mask the problem.
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::New256z)
        .pos(0.0, 128.0, 0.0)
        .column(10, 10, flat_column(2))
        .column(11, 10, flat_column(3))
        .creature_block(400)
        .sign_trailer(3)
        .build();
    let src = SliceSource::new(&data).expect("256z world with a trailer should parse");
    let world = src.info();

    assert_eq!(world.columns.len(), 2, "the trailer rows must not become columns");
    assert_eq!(world.rejected_rows, 3);
    assert_eq!(world.chunks_per_column, 16, "z 64–255 must not be discarded");
    assert_eq!(world.chunk_size_rule, eden::ChunkSizeRule::CreatureGap);
}

// ── Phase 4: chunk-size detection ────────────────────────────────────────────

#[test]
fn creature_gap_detects_short_span_256z() {
    // `quarry-NewFormat256z` in miniature: 131 072-byte columns spaced only 107 072 bytes
    // apart, so min-gap concludes "4 bands" for a 16-band world and throws away z 64–255
    // of every column. The creature-gap rule reads the 400-slot block before the
    // directory instead and gets it right. Version 4, so nothing else can rescue it.
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::New256z)
        .pos(0.0, 128.0, 0.0)
        .column(10, 10, flat_column(2))
        .column(11, 10, flat_column(3))
        .column(12, 10, flat_column(4))
        .column_stride(107_072)
        .creature_block(400)
        .build();
    let src = SliceSource::new(&data).expect("short-span 256z world should parse");
    let world = src.info();

    assert_eq!(world.chunks_per_column, 16, "short spans must not be read as 64z");
    assert_eq!(world.chunk_size_rule, eden::ChunkSizeRule::CreatureGap);
    // And the reads are clamped to the next column: the first two columns are 107 072
    // bytes long on disk, not 131 072.
    assert_eq!(world.readable_bytes(0), 107_072);
    assert_eq!(world.readable_bytes(1), 107_072);
    assert_eq!(world.readable_bytes(2), 131_072, "the last column is intact");
}

#[test]
fn creature_gap_stands_alone_without_the_version_field() {
    // The Phase 4 gate: a single-column legacy world with `version` deliberately zeroed
    // still detects as 64z, proving the detector does not lean on the version field.
    let data = FixtureWorld::new()
        .version(0)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(3, 4, flat_column(2))
        .creature_block(200)
        .build();
    let src = SliceSource::new(&data).expect("version-zeroed world should parse");
    let world = src.info();

    assert_eq!(world.header.version, 0);
    assert_eq!(world.chunks_per_column, 4);
    assert_eq!(world.chunk_size_rule, eden::ChunkSizeRule::CreatureGap);
}

#[test]
fn version_5_short_circuits_detection() {
    // Precedence is `version >= 5` first: post-Phase-2 the field is trustworthy, and
    // "New Dawn" and later always write 256z columns.
    let data = new_dawn_256z();
    let src = SliceSource::new(&data).expect("new_dawn_256z should parse");
    assert_eq!(src.info().chunk_size_rule, eden::ChunkSizeRule::VersionField);
}

#[test]
fn min_gap_still_covers_worlds_with_no_creature_block() {
    // A world whose trailing space matches neither candidate falls through to min-gap.
    // 401 slots is one more than the game's largest creature block, so the gap rule
    // declines rather than guessing.
    let data = FixtureWorld::new()
        .version(4)
        .chunk_size(ChunkSize::Legacy64z)
        .pos(0.0, 64.0, 0.0)
        .column(1, 1, flat_column(2))
        .column(2, 1, flat_column(3))
        .creature_block(401)
        .build();
    let src = SliceSource::new(&data).expect("world with an oversized trailer should parse");
    let world = src.info();

    assert_eq!(world.chunks_per_column, 4);
    assert_eq!(world.chunk_size_rule, eden::ChunkSizeRule::MinGap);
}

// ── real-world fixture: broken-terrain-535608.eden ──────────────────────────

fn real_world_bytes() -> &'static [u8] {
    static BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    BYTES.get_or_init(|| {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../broken-terrain-535608.eden");
        std::fs::read(path).expect("broken-terrain-535608.eden should be present in repo root")
    })
}

#[test]
fn broken_terrain_header_fields() {
    let data = real_world_bytes();
    let src = SliceSource::new(data).expect("broken-terrain-535608.eden should parse");
    let world = src.info();

    assert_eq!(world.header.name, "TerrainGen");
    assert_eq!(world.header.version, 4, "version@92 on a real file");
    assert_eq!(world.header.directory_offset, 0x000F_AFA0);
}

#[test]
fn broken_terrain_directory_bounds() {
    let data = real_world_bytes();
    let src = SliceSource::new(data).expect("broken-terrain-535608.eden should parse");
    let world = src.info();

    // Audit: "31 sparse columns of an 8x4 grid". Don't over-assert on content — this
    // file is a poor content fixture (uniform stone/air) — only on structure.
    assert!(!world.columns.is_empty());
    for col in &world.columns {
        assert!((0..8).contains(&col.cx), "cx {} out of the documented 8x4 grid", col.cx);
        assert!((0..4).contains(&col.cz), "cz {} out of the documented 8x4 grid", col.cz);
    }
}

// The gated big-fixture test that used to live here has been replaced by
// `tests/testers.rs`, which runs against the four real worlds in `TESTERS/`.
