//! Real-world fixture suite over the `TESTERS/` directory.
//!
//! `TESTERS/` holds four real Eden worlds spanning every format and container the
//! converter claims to support. It is **gitignored** (280 MB + a 4 GB-when-inflated
//! world), so every test here *skips* — loudly, but green — when the directory is
//! absent. That keeps CI honest without committing gigabytes.
//!
//! Set `EDENTOMC_TESTERS=/path/to/TESTERS` to point at them elsewhere. Run the heavy
//! ones with `cargo test --release -- --ignored`.
//!
//! Ground truth (probed 2026-08-22, see `working/PLAN-2026-08-22.md` Phase 2):
//!
//! | File | Container | version@92 | i32@90 | dir rows | bands | note |
//! |---|---|---:|---:|---:|---:|---|
//! | `a-BlockmapWIP-Legacy64z.eden`  | raw | 4 | 262144 | 39    | 4  | smallest |
//! | `AJ-Legacy64z.eden.zip`         | zip | 4 | 262144 | 2376  | 4  | 78 MB inflated |
//! | `Diane-NewDawn256z.eden`        | raw | 5 | 327680 | 2128  | 16 | 279 MB |
//! | `quarry-NewFormat256z.zip`      | zip | 5 | 327680 | 30311 | 16 | 3.97 GB inflated; 12 sign rows |

#[path = "golden.rs"]
mod golden;

use eden_converter::source::{ColumnSource, SliceSource};
use eden_converter::{convert, convert_with_report};
use eden_converter::pipeline::ConvertOptions;
use golden::hash_output_zip;
use std::path::PathBuf;

fn testers_dir() -> Option<PathBuf> {
    let dir = match std::env::var("EDENTOMC_TESTERS") {
        Ok(p) => PathBuf::from(p),
        Err(_) => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../TESTERS")),
    };
    dir.is_dir().then_some(dir)
}

/// Reads a `TESTERS/` file, or returns `None` (with an explanatory print) if the
/// directory or the file is missing.
fn tester(name: &str) -> Option<Vec<u8>> {
    let Some(dir) = testers_dir() else {
        println!("SKIP: TESTERS/ not present — set EDENTOMC_TESTERS to run real-world fixtures");
        return None;
    };
    let path = dir.join(name);
    match std::fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            println!("SKIP: {} unreadable: {e}", path.display());
            None
        }
    }
}

/// The two-pad-byte fact this whole suite exists to pin: `version` lives at byte 92,
/// and the old byte-90 read yields exactly `version << 16`.
fn assert_version_layout(hdr: &[u8], expected: i32) {
    let at90 = i32::from_le_bytes(hdr[90..94].try_into().unwrap());
    let at92 = i32::from_le_bytes(hdr[92..96].try_into().unwrap());
    assert_eq!(at92, expected, "version must read {expected} at byte 92");
    assert_eq!(at90, expected << 16, "byte 90 is the low pad half — the old misread");
}

// ── raw worlds, through the slice-backed reader ────────────────────────────────────

#[test]
fn blockmap_wip_is_legacy_64z_version_4() {
    let Some(data) = tester("a-BlockmapWIP-Legacy64z.eden") else { return };
    assert_version_layout(&data, 4);

    let src = SliceSource::new(&data).expect("BlockmapWIP should parse");
    let world = src.info();
    assert_eq!(world.header.name, "BlockmapWIP");
    assert_eq!(world.header.version, 4, "Phase 2: version@92");
    assert_eq!(world.header.directory_offset, 1_290_144);
    assert_eq!(world.columns.len(), 39);
    assert_eq!(world.chunks_per_column, 4, "legacy 64z");
}

#[test]
#[ignore = "279 MB world — run with `cargo test --release -- --ignored`"]
fn diane_is_new_dawn_256z_version_5() {
    let Some(data) = tester("Diane-NewDawn256z.eden") else { return };
    assert_version_layout(&data, 5);

    let src = SliceSource::new(&data).expect("Diane's Beach should parse");
    let world = src.info();
    assert_eq!(world.header.name, "Diane's Beach v4");
    assert_eq!(world.header.version, 5, "Phase 2: version@92");
    assert_eq!(world.columns.len(), 2128);
    assert_eq!(world.chunks_per_column, 16, "New Dawn 256z");
}

// ── zipped worlds, through the streaming ZIP path in convert() ───────────────

/// Pulls the first non-metadata entry's leading `n` bytes out of a ZIP.
fn zip_entry_head(zip_bytes: &[u8], n: usize) -> Vec<u8> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes))
        .expect("TESTERS zip should open");
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).expect("zip entry");
        if f.is_dir() || f.name().starts_with("__MACOSX") {
            continue;
        }
        let mut head = vec![0u8; n];
        f.read_exact(&mut head).expect("zip entry should be at least n bytes");
        return head;
    }
    panic!("no usable entry in zip");
}

#[test]
fn aj_zip_header_is_version_4() {
    let Some(zip_bytes) = tester("AJ-Legacy64z.eden.zip") else { return };
    assert_version_layout(&zip_entry_head(&zip_bytes, 96), 4);
}

#[test]
#[ignore = "78 MB inflated + full conversion — run with `cargo test --release -- --ignored`"]
fn aj_zip_converts_to_a_world() {
    let Some(zip_bytes) = tester("AJ-Legacy64z.eden.zip") else { return };
    let out = convert(&zip_bytes, None, None).expect("AJ.eden should convert via the ZIP path");
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(&out[..])).expect("output zip");
    let names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_string())
        .collect();
    assert!(names.iter().any(|n| n == "level.dat"), "output must contain level.dat");
    assert!(
        names.iter().any(|n| n.starts_with("region/") && n.ends_with(".mca")),
        "output must contain region files, got {names:?}"
    );
}

#[test]
fn quarry_zip_header_is_version_5() {
    let Some(zip_bytes) = tester("quarry-NewFormat256z.zip") else { return };
    assert_version_layout(&zip_entry_head(&zip_bytes, 96), 5);
}

#[test]
#[ignore = "inflates to 3.97 GB — run with `cargo test --release -- --ignored`"]
fn quarry_zip_detects_256z_via_the_creature_gap() {
    // FIXED IN PHASE 4 — this test used to assert the *wrong* answer on purpose.
    //
    // Quarry is the real-world world that breaks min-gap twice over. Its 12 sign rows
    // (tagged `cx = 0xffffffff`) sit 60 bytes apart, and even once the coordinate gate
    // removes them its legitimate columns are only 107 072 bytes apart — still under the
    // 131 072-byte threshold. Min-gap therefore concluded "4 bands" for a 16-band,
    // 30 000-column world and discarded z 64–255 of all of it.
    //
    // The creature-gap rule reads the space before the directory instead:
    // `directory_offset - (max_offset + candidate)` is 24 000 (a 400-slot × 60 B creature
    // block) at 256z and 122 304 at 64z, so only the 256z candidate is a whole number of
    // creature slots.
    let Some(zip_bytes) = tester("quarry-NewFormat256z.zip") else { return };
    let (out, report) = convert_with_report(&zip_bytes, None, ConvertOptions::default()).expect("quarry should convert");

    assert_eq!(report.chunks_per_column, 16, "quarry is a 16-band world");
    assert_eq!(report.chunk_size_rule, "version-field", "version 5 decides first");
    assert_eq!(report.directory_rows, 30_311);
    assert_eq!(report.rejected_rows, 12, "12 sign rows, one of which min-gap swallowed");
    assert_eq!(report.columns_converted, 30_299);

    let max_sections = max_sections_in_any_region(&out);
    assert!(max_sections > 0, "the region decoder itself must find sections");
    assert!(
        max_sections > 4,
        "a 16-band world must be able to emit more than 4 sections per column; saw {max_sections}"
    );
}

/// The same file with the `version` field zeroed, so nothing but the creature-gap rule
/// can classify it. This is the assertion that actually pins the ported detector: with
/// `version = 5` quarry short-circuits on the version rule and never reaches it.
#[test]
#[ignore = "inflates to 3.97 GB — run with `cargo test --release -- --ignored`"]
fn quarry_creature_gap_stands_alone_with_version_zeroed() {
    let Some(zip_bytes) = tester("quarry-NewFormat256z.zip") else { return };
    let patched = rezip_with_version(&zip_bytes, 0);
    let (_out, report) = convert_with_report(&patched, None, ConvertOptions::default()).expect("quarry should convert");

    assert_eq!(report.version, 0);
    assert_eq!(report.chunks_per_column, 16, "creature-gap alone must find 16 bands");
    assert_eq!(report.chunk_size_rule, "creature-gap");
}

/// Re-zip a TESTERS world with `version` (byte 92) overwritten. Streams through the
/// entry so the 3.97 GB payload is never fully resident.
fn rezip_with_version(zip_bytes: &[u8], version: i32) -> Vec<u8> {
    use std::io::{Read, Write};

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).expect("zip");
    let index = (0..archive.len())
        .find(|&i| {
            let f = archive.by_index(i).unwrap();
            !f.is_dir() && !f.name().starts_with("__MACOSX")
        })
        .expect("a usable entry");
    let mut entry = archive.by_index(index).expect("entry");

    let mut out = std::io::Cursor::new(Vec::new());
    let mut writer = zip::ZipWriter::new(&mut out);
    writer
        .start_file(
            "patched.eden",
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();

    let mut hdr = [0u8; 192];
    entry.read_exact(&mut hdr).unwrap();
    hdr[92..96].copy_from_slice(&version.to_le_bytes());
    writer.write_all(&hdr).unwrap();

    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = entry.read(&mut buf).unwrap();
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).unwrap();
    }
    writer.finish().unwrap();
    drop(writer);
    out.into_inner()
}

/// Decompresses every chunk of every region file in the output and returns the largest
/// number of `Sections` entries seen. Counting occurrences of the `Blocks` tag name is
/// enough: `anvil.rs` writes exactly one `Blocks` array per emitted section, and a
/// column can never hold more sections than its band count.
///
/// Scans *all* regions, not just the first: which region file comes first depends on
/// `AnvilArchive`'s HashMap iteration order, randomized per process, so the old
/// first-region-only version failed roughly half the time on quarry (whose first region
/// often holds only sparse edge columns) — a flake that predates Phase 6.
fn max_sections_in_any_region(world_zip: &[u8]) -> usize {
    use std::io::Read;

    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(world_zip)).expect("output zip");
    let region_names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_string())
        .filter(|n| n.starts_with("region/") && n.ends_with(".mca"))
        .collect();
    assert!(!region_names.is_empty(), "output must contain at least one region file");

    let mut max = 0usize;
    for region_name in region_names {
        let mut mca = Vec::new();
        archive.by_name(&region_name).unwrap().read_to_end(&mut mca).unwrap();

        for slot in 0..1024usize {
            let e = &mca[slot * 4..slot * 4 + 4];
            let sector = u32::from_be_bytes([0, e[0], e[1], e[2]]) as usize;
            if sector == 0 || e[3] == 0 {
                continue;
            }
            let off = sector * 4096;
            let len = u32::from_be_bytes(mca[off..off + 4].try_into().unwrap()) as usize;
            // byte at off+4 is the compression scheme (2 = zlib), payload follows
            let payload = &mca[off + 5..off + 4 + len];
            let mut nbt = Vec::new();
            flate2::read::ZlibDecoder::new(payload)
                .read_to_end(&mut nbt)
                .expect("chunk payload should be zlib");
            max = max.max(nbt.windows(6).filter(|w| *w == b"Blocks").count());
        }
    }
    max
}

// ── golden output on real worlds — the Phase 3 gate ─────────────────────────
//
// "Byte-identical output on both real worlds" is Phase 3's stated gate, so these pin the
// converted contents of all four `TESTERS/` worlds as of the pre-collapse implementation
// (measured 2026-08-22, on `main` at 60bd189). Hashing is content-canonical: sector
// placement and ZIP timestamps are excluded (see `golden::canonicalize_region`).
//
// A change here means the conversion *output* moved. Expected in Phase 4 for `quarry`
// (chunk-size detection currently caps it at 4 bands) and in Phase 6 for all of them
// (block mapping). A change in Phase 3 means the collapse was not behaviour-preserving.

#[test]
fn golden_blockmap_wip() {
    let Some(data) = tester("a-BlockmapWIP-Legacy64z.eden") else { return };
    let out = convert(&data, None, None).expect("BlockmapWIP should convert");
    // Golden hash moved in Phase 6: the block mapping changed (painted natural blocks,
    // fluid levels, 112–127). Phase 5 moved it before that, F.3 (wedges) and F.4 (door
    // facing + upper halves) after it.
    assert_eq!(hash_output_zip(&out), 0x67e9ab205497082a, "golden output changed for a-BlockmapWIP-Legacy64z.eden");
}

#[test]
#[ignore = "78 MB inflated — run with `cargo test --release -- --ignored`"]
fn golden_aj_zip() {
    let Some(data) = tester("AJ-Legacy64z.eden.zip") else { return };
    let out = convert(&data, None, None).expect("AJ should convert");
    // Golden hash moved in Phase 6 — see golden_blockmap_wip.
    assert_eq!(hash_output_zip(&out), 0x5c62e8c3404158f9, "golden output changed for AJ-Legacy64z.eden.zip");
}

#[test]
#[ignore = "279 MB world — run with `cargo test --release -- --ignored`"]
fn golden_diane() {
    let Some(data) = tester("Diane-NewDawn256z.eden") else { return };
    let out = convert(&data, None, None).expect("Diane should convert");
    // Golden hash moved in Phase 6 — see golden_blockmap_wip.
    assert_eq!(hash_output_zip(&out), 0xef2dd02cb944de4d, "golden output changed for Diane-NewDawn256z.eden");
}

#[test]
#[ignore = "inflates to 3.97 GB — run with `cargo test --release -- --ignored`"]
fn golden_quarry() {
    // Re-pinned in Phase 4: this world now converts as 16 bands instead of 4, so its
    // hash moved. It is the only one of the four that changed.
    let Some(data) = tester("quarry-NewFormat256z.zip") else { return };
    let (out, report) = convert_with_report(&data, None, ConvertOptions::default())
        .expect("quarry should convert");
    // The one world in the corpus written by the 2026-08 game update, so the one that can
    // exercise the 112–127 donor table ported in Phase 6.
    assert_eq!(report.unknown_block_types, Vec::new(), "unmapped Eden block types");
    // Three door halves in this world have no partner and become air (F.4).
    assert_eq!(report.orphan_door_halves, 3, "orphan door halves");
    // Golden hash moved in Phase 6 — see golden_blockmap_wip.
    assert_eq!(hash_output_zip(&out), 0x48cf0eb99e3e483e, "golden output changed for quarry-NewFormat256z.zip");
}

// ── Phase 6: block-map coverage on real worlds ──────────────────────────────

/// The converter should have a mapping for every block type these worlds actually
/// contain. An entry here means a real, shipping world converts some of its terrain to
/// stone — which is what `ConversionReport::unknown_block_types` exists to surface.
#[test]
fn blockmap_wip_uses_only_mapped_block_types() {
    let Some(data) = tester("a-BlockmapWIP-Legacy64z.eden") else { return };
    let (_zip, report) = convert_with_report(&data, None, ConvertOptions::default()).unwrap();
    assert_eq!(report.unknown_block_types, Vec::new(), "unmapped Eden block types");
}

// quarry's own block-type coverage is asserted inside `golden_quarry`, not in a test of
// its own: a second test would inflate the same 3.97 GB world again, in parallel with the
// first, and the pair is enough to exhaust memory on a laptop.

// ── O.4: column inspector on the 3.97 GB world ──────────────────────────────

/// The seek index on the world it exists for. Inspecting via checkpoints must match a plain
/// sequential stream read of the same column, and each inspection must be quick: at most one
/// `CHECKPOINT_INTERVAL` of inflate, not a re-stream up to the column.
#[test]
#[ignore = "inflates to 3.97 GB three times — run with `cargo test --release -- --ignored`"]
fn quarry_inspect_via_checkpoints_matches_a_sequential_read() {
    use eden_converter::block_map::{default_mapping, CompiledMapping};
    use eden_converter::eden::ColumnBands;
    use eden_converter::seek::CHECKPOINT_INTERVAL;
    use eden_converter::source::{StreamSource, ZipOpener};
    use eden_converter::{inspect, WorldScan};

    let Some(zip_bytes) = tester("quarry-NewFormat256z.zip") else { return };
    let scan = WorldScan::new(&zip_bytes, CHECKPOINT_INTERVAL).expect("quarry should scan");
    println!("quarry: {} checkpoints", scan.checkpoints());
    assert!(scan.checkpoints() >= 110, "3.97 GB / 32 MiB ≈ 118 checkpoints");

    // First, middle and last columns by file offset; the last is the one a re-stream would
    // take longest to reach.
    let mut src = StreamSource::open(ZipOpener { bytes: &zip_bytes }).unwrap();
    let n = src.info().columns.len();
    let wanted: Vec<_> = [0, n / 2, n - 1].iter().map(|&i| src.info().columns[i]).collect();
    let info = src.info().clone();
    let mut reference = Vec::new();
    src.for_each_column(&mut |entry, bands| {
        if wanted.contains(entry) {
            reference.push((*entry, bands.0.to_vec()));
        }
    })
    .unwrap();

    let mapping = CompiledMapping::compile(&default_mapping()).unwrap();
    for (entry, bytes) in &reference {
        // A block column away from the chunk corner, so the local offset is exercised too.
        let (x, y) = (entry.cx * 16 + 7, entry.cz * 16 + 11);
        let expect = inspect::inspect(&info, Some(ColumnBands(bytes)), x, y, &mapping);
        let t = std::time::Instant::now();
        let got = scan.inspect(&zip_bytes, x, y, &mapping).unwrap();
        let took = t.elapsed();
        println!("column ({}, {}) @ {}: {} runs in {took:?}", entry.cx, entry.cz, entry.offset, got.runs.len());
        assert_eq!(got, expect, "column ({}, {})", entry.cx, entry.cz);
        assert!(took.as_secs_f64() < 2.0, "inspect took {took:?}; the index is not being used");
    }
}
