//! Column inspector (Stage O.4): the seekable inflater (`seek.rs`) and `WorldScan::inspect`.
//!
//! The inflater is pinned byte-for-byte against the original bytes through ZIP (deflated and
//! stored) and gzip, at offsets on both sides of many checkpoints. The inspector is pinned on
//! the O.0 calibration world (doors, ramps, recentred coordinates), and raw / ZIP / gzip must
//! give identical inspections, as `conversion_tests::all_three_paths_agree_*` demands of
//! conversion.

mod fixtures;
#[path = "golden.rs"]
mod golden;

use eden_converter::block_map::{default_mapping, BlockRef, CompiledMapping};
use eden_converter::inspect::{ColumnInspection, RunNote};
use eden_converter::seek::{gzip_payload, zip_payload, IndexedOpener, Payload};
use eden_converter::source::StreamOpener;
use eden_converter::WorldScan;
use fixtures::{ChunkSize, FixtureWorld};
use golden::{gz_wrap, zip_wrap};
use std::io::Write;

/// Deterministic, poorly compressible-in-places test data: long runs and noise, so the
/// deflate stream has both stored-ish and heavily back-referenced blocks.
fn sample_bytes(len: usize) -> Vec<u8> {
    let mut state = 0x2545_f491_u32;
    (0..len)
        .map(|i| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            if (i / 4096) % 3 == 0 { (i / 4096) as u8 } else { state as u8 }
        })
        .collect()
}

fn zip_stored(bytes: &[u8]) -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Stored);
        zip.start_file("world.eden", opts).unwrap();
        zip.write_all(bytes).unwrap();
        zip.finish().unwrap();
    }
    buf.into_inner()
}

/// Inflate the whole payload once through the opener (recording the index), check it equals
/// `original`, then read back slices at offsets around every checkpoint.
fn assert_seekable(payload: Payload<'_>, original: &[u8], interval: u64) -> usize {
    let opener = IndexedOpener::new("test", payload, interval);
    let whole = opener
        .with_reader(&mut |r| {
            let mut out = Vec::new();
            r.read_to_end(&mut out).map_err(|e| e.to_string())?;
            Ok(out)
        })
        .unwrap();
    assert_eq!(whole.len(), original.len());
    assert!(whole == original, "full inflate differs from the original bytes");

    let index = opener.into_index();
    let mut offsets = vec![0u64, 1, original.len() as u64 - 1, original.len() as u64];
    for k in 0..=(original.len() as u64 / interval) {
        let at = k * interval;
        offsets.extend([at.saturating_sub(1), at, at + 1, at + interval / 2]);
    }
    for off in offsets {
        let off = off.min(original.len() as u64);
        let mut buf = vec![0u8; 10_000];
        let n = index.read_at(payload, off, &mut buf).unwrap();
        let expect = &original[off as usize..(off as usize + 10_000).min(original.len())];
        assert_eq!(n, expect.len(), "short read at {off}");
        assert!(&buf[..n] == expect, "bytes differ at offset {off}");
    }
    index.len()
}

#[test]
fn zip_deflate_payload_seeks_exactly() {
    let original = sample_bytes(600_000);
    let zipped = zip_wrap(&original, "world.eden");
    let payload = zip_payload(&zipped).unwrap();
    assert!(matches!(payload, Payload::Deflate(_)));
    let checkpoints = assert_seekable(payload, &original, 50_000);
    assert!(checkpoints >= 11, "expected 11 checkpoints, got {checkpoints}");
}

#[test]
fn zip_stored_payload_seeks_exactly() {
    let original = sample_bytes(200_000);
    let zipped = zip_stored(&original);
    let payload = zip_payload(&zipped).unwrap();
    assert!(matches!(payload, Payload::Stored(_)));
    assert_eq!(assert_seekable(payload, &original, 50_000), 0);
}

#[test]
fn gzip_payload_seeks_exactly_with_optional_header_fields() {
    let original = sample_bytes(400_000);
    // FNAME + FCOMMENT + FEXTRA exercise the header walk; `gz_wrap` (no fields) the plain one.
    let mut enc = flate2::GzBuilder::new()
        .filename("world.eden")
        .comment("a comment")
        .extra(vec![1, 2, 3, 4])
        .write(Vec::new(), flate2::Compression::default());
    enc.write_all(&original).unwrap();
    let with_fields = enc.finish().unwrap();
    for gz in [with_fields, gz_wrap(&original)] {
        let payload = gzip_payload(&gz).unwrap();
        assert!(assert_seekable(payload, &original, 32_768) >= 12);
    }
}

#[test]
fn truncated_deflate_stream_is_an_error_not_a_short_column() {
    let original = sample_bytes(300_000);
    let gz = gz_wrap(&original);
    let cut = &gz[..gz.len() / 2];
    let payload = gzip_payload(cut).unwrap();
    let index = eden_converter::seek::SeekIndex::default();
    let mut buf = vec![0u8; 1000];
    assert!(index.read_at(payload, 290_000, &mut buf).is_err());
}

// ── the inspector ───────────────────────────────────────────────────────────

const CALIBRATION: &str = "tests/data/calibration-256z.eden";
/// The calibration world's chunk origin (`make_calibration_world.py`: CX0 = CY0 = 4096).
const ORIGIN: i32 = 4096 * 16;

fn default_compiled() -> CompiledMapping {
    CompiledMapping::compile(&default_mapping()).unwrap()
}

fn state(b: &BlockRef) -> (&str, Vec<(String, String)>) {
    match b {
        BlockRef::State { name, properties } => {
            (name.as_str(), properties.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        }
        BlockRef::Numeric(m) => panic!("expected a named block, got {m:?}"),
    }
}

fn props(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v: Vec<_> = pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    v.sort();
    v
}

fn inspect_calibration(x: i32, y: i32) -> ColumnInspection {
    let bytes = std::fs::read(CALIBRATION).unwrap();
    let scan = WorldScan::new(&bytes, 1 << 20).unwrap();
    scan.inspect(&bytes, ORIGIN + x, ORIGIN + y, &default_compiled()).unwrap()
}

#[test]
fn calibration_door_column_reads_top_down_with_both_halves() {
    // Door 66 at local (2, 10): stone pad z=64, lower half z=65, upper half (70) z=66.
    let col = inspect_calibration(2, 10);
    assert!(col.present);
    assert_eq!(col.height, 256);
    assert_eq!((col.cx, col.cz, col.local_x, col.local_y), (4096, 4096, 2, 10));
    // Player chunk is (4096, 4096), so the recentred MC coordinates equal the local ones.
    assert_eq!((col.mc_x, col.mc_z), (2, 10));

    let summary: Vec<_> = col.runs.iter().map(|r| (r.z_top, r.z_bottom, r.block_type, r.note)).collect();
    assert_eq!(summary, vec![(66, 66, 70, None), (65, 65, 66, None), (64, 64, 2, None)]);

    let (name, upper) = state(&col.runs[0].mc);
    assert_eq!(name, "minecraft:wooden_door");
    assert!(upper.contains(&("half".into(), "upper".into())), "{upper:?}");
    let (name, lower) = state(&col.runs[1].mc);
    assert_eq!(name, "minecraft:wooden_door");
    assert!(lower.contains(&("half".into(), "lower".into())), "{lower:?}");
    assert!(lower.iter().any(|(k, _)| k == "facing"), "{lower:?}");
}

#[test]
fn calibration_ramps_name_their_facing_even_when_it_is_the_default() {
    // Ramps 24..27 (stone S/W/N/E) at x = 2, 5, 8, 11, y = 2, z = 65.
    let want = ["south", "west", "north", "east"];
    for (i, facing) in want.iter().enumerate() {
        let col = inspect_calibration(2 + 3 * i as i32, 2);
        let ramp = &col.runs[0];
        assert_eq!((ramp.z_top, ramp.block_type), (65, 24 + i as u8));
        let (name, p) = state(&ramp.mc);
        assert_eq!(name, "minecraft:stone_stairs");
        // `east` is the stair's default facing (meta 0): from_numeric would drop it.
        assert!(p.contains(&("facing".into(), facing.to_string())), "ramp {}: {p:?}", 24 + i);
    }
}

#[test]
fn absent_column_is_reported_not_an_error() {
    let col = inspect_calibration(-20, 5);
    assert!(!col.present);
    assert!(col.runs.is_empty());
    assert_eq!(col.cx, 4094);
}

#[test]
fn a_different_file_is_refused() {
    let bytes = std::fs::read(CALIBRATION).unwrap();
    let scan = WorldScan::new(&bytes, 1 << 20).unwrap();
    let mut other = bytes.clone();
    *other.last_mut().unwrap() ^= 0xFF;
    assert!(scan.inspect(&other, ORIGIN + 2, ORIGIN + 10, &default_compiled()).is_err());
}

#[test]
fn raw_zip_and_gzip_inspect_identically_on_every_calibration_specimen() {
    let raw = std::fs::read(CALIBRATION).unwrap();
    let zipped = zip_wrap(&raw, "calibration.eden");
    let gzipped = gz_wrap(&raw);
    // 64 KiB checkpoints: ~10 across the 655 KB world, so most columns resume mid-stream.
    let scans = [
        WorldScan::new(&raw, 65_536).unwrap(),
        WorldScan::new(&zipped, 65_536).unwrap(),
        WorldScan::new(&gzipped, 65_536).unwrap(),
    ];
    assert_eq!(scans[0].checkpoints(), 0);
    assert!(scans[1].checkpoints() >= 8 && scans[2].checkpoints() >= 8);
    let files = [&raw, &zipped, &gzipped];
    let mapping = default_compiled();
    let mut seen_runs = 0;
    for x in 0..64 {
        for y in [0, 2, 6, 10, 14] {
            let results: Vec<_> = scans
                .iter()
                .zip(files)
                .map(|(s, f)| s.inspect(f, ORIGIN + x, ORIGIN + y, &mapping).unwrap())
                .collect();
            assert_eq!(results[0], results[1], "ZIP differs at ({x}, {y})");
            assert_eq!(results[0], results[2], "gzip differs at ({x}, {y})");
            seen_runs += results[0].runs.len();
        }
    }
    assert!(seen_runs > 250, "the sweep should cross real specimens ({seen_runs} runs)");
}

#[test]
fn orphan_door_and_unknown_type_are_flagged() {
    let world = FixtureWorld::new()
        .chunk_size(ChunkSize::New256z)
        .version(5)
        .column(0, 0, |c| {
            // (x=1, y=1): a lone lower door half on stone.
            c.set_voxel(0, 1, 0, 1, 2, 0);
            c.set_voxel(0, 1, 1, 1, 66, 0);
            // (x=3, y=3): three voxels of an unmapped type over two painted stones.
            for z in 0..2 {
                c.set_voxel(0, 3, z, 3, 2, 5);
            }
            for z in 2..5 {
                c.set_voxel(0, 3, z, 3, 200, 0);
            }
        })
        .build();
    let scan = WorldScan::new(&world, 1 << 20).unwrap();
    let mapping = default_compiled();

    let door = scan.inspect(&world, 1, 1, &mapping).unwrap();
    assert_eq!(door.runs.len(), 2);
    assert_eq!(door.runs[0].note, Some(RunNote::OrphanDoor));
    assert_eq!(state(&door.runs[0].mc).0, "minecraft:air");

    let unknown = scan.inspect(&world, 3, 3, &mapping).unwrap();
    let summary: Vec<_> =
        unknown.runs.iter().map(|r| (r.z_top, r.z_bottom, r.block_type, r.paint, r.note)).collect();
    assert_eq!(summary, vec![(4, 2, 200, 0, Some(RunNote::UnknownType)), (1, 0, 2, 5, None)]);
    assert_eq!(state(&unknown.runs[0].mc), ("minecraft:stone", props(&[("variant", "stone")])));
}
