//! O.0 calibration world (`tests/data/calibration-256z.eden`, built by
//! `tests/tools/make_calibration_world.py`). Pins that it parses and converts, and that its
//! four doors come out whole. Door facing *values* are pinned in `block_map_tests.rs`; that
//! they look right still needs a running Minecraft (ROADMAP O.0/F.4, audit §4.1).

use eden_converter::{convert_with_report, pipeline::ConvertOptions};

#[test]
fn calibration_world_converts_as_256z_with_no_unknown_types() {
    let bytes = std::fs::read("tests/data/calibration-256z.eden").unwrap();
    let (zip, report) = convert_with_report(&bytes, None, ConvertOptions::default()).unwrap();
    assert!(!zip.is_empty());
    assert_eq!(report.chunks_per_column, 16);
    assert_eq!(report.columns_converted, 5);
    assert!(report.unknown_block_types.is_empty(), "{:?}", report.unknown_block_types);
    assert_eq!(report.orphan_door_halves, 0, "every calibration door has its top half");
}
