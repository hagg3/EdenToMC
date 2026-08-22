//! Shared golden-output helpers for the end-to-end tests.
//!
//! Split out of `conversion_tests.rs` in Phase 3 so the cross-path drift test and the
//! real-world `TESTERS/` suite hash converted worlds exactly the same way.

#![allow(dead_code)]

use std::io::Read;

/// FNV-1a 64-bit — deterministic across toolchains, unlike `DefaultHasher`. Used only to
/// pin golden output; a mismatch means *some* file's bytes changed, not which.
pub fn fnv1a(bytes: &[u8], mut hash: u64) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Region files store chunks at whatever sector each landed in, and sector assignment
/// order follows `HashMap<(i32,i32), u64>` iteration order back in the column directory —
/// randomized per process, not per content. Hashing the raw `.mca` bytes would make the
/// golden tests flake on the *placement* of logically-identical data. Canonicalize by
/// reading the fixed 1024-slot location table in slot order and decompressing each
/// chunk's NBT payload, so the hash reflects only which chunk lives where, not which
/// sector it happens to occupy.
pub fn canonicalize_region(mca: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for slot in 0..1024usize {
        let loc = u32::from_be_bytes(mca[slot * 4..slot * 4 + 4].try_into().unwrap());
        let sector_offset = (loc >> 8) as usize;
        let sector_count = (loc & 0xFF) as usize;
        if sector_offset == 0 || sector_count == 0 {
            continue;
        }
        let start = sector_offset * 4096;
        let length = u32::from_be_bytes(mca[start..start + 4].try_into().unwrap()) as usize;
        let compression = mca[start + 4];
        assert_eq!(compression, 2, "expected zlib compression");
        let compressed = &mca[start + 5..start + 4 + length];
        let mut decoder = flate2::read::ZlibDecoder::new(compressed);
        let mut nbt = Vec::new();
        decoder.read_to_end(&mut nbt).expect("chunk payload should be valid zlib");

        out.extend_from_slice(&(slot as u32).to_be_bytes());
        out.extend_from_slice(&(nbt.len() as u32).to_be_bytes());
        out.extend_from_slice(&nbt);
    }
    out
}

/// Hash of the output ZIP's *contents* (name + canonicalized bytes per entry, sorted by
/// name) — not the ZIP container, which embeds timestamps, nor `.mca` sector placement,
/// which is order-dependent (see `canonicalize_region`).
pub fn hash_output_zip(zip_bytes: &[u8]) -> u64 {
    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).expect("output must be a valid ZIP");
    let mut names: Vec<String> = (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_string())
        .collect();
    names.sort();

    let mut hash = 0xcbf29ce484222325u64; // FNV offset basis
    for name in &names {
        hash = fnv1a(name.as_bytes(), hash);
        let mut entry = archive.by_name(name).unwrap();
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).unwrap();
        if name.ends_with(".mca") {
            buf = canonicalize_region(&buf);
        }
        hash = fnv1a(&buf, hash);
    }
    hash
}

pub fn region_files(zip_bytes: &[u8]) -> Vec<String> {
    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).expect("output must be a valid ZIP");
    (0..archive.len())
        .map(|i| archive.by_index(i).unwrap().name().to_string())
        .filter(|n| n.starts_with("region/") && n.ends_with(".mca"))
        .collect()
}

pub fn read_zip_entry(zip_bytes: &[u8], name: &str) -> Vec<u8> {
    let cursor = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(cursor).expect("output must be a valid ZIP");
    let mut entry = archive.by_name(name).expect("entry should exist");
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).unwrap();
    buf
}

/// Wrap raw `.eden` bytes in a single-entry ZIP, the way the game's share export does.
pub fn zip_wrap(eden_bytes: &[u8], entry_name: &str) -> Vec<u8> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        zip.start_file(
            entry_name,
            zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        zip.write_all(eden_bytes).unwrap();
        zip.finish().unwrap();
    }
    buf.into_inner()
}

/// Gzip raw `.eden` bytes.
pub fn gz_wrap(eden_bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    enc.write_all(eden_bytes).unwrap();
    enc.finish().unwrap()
}
