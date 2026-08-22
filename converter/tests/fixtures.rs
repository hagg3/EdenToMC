//! Synthetic `.eden` byte builder used as the test oracle for the converter.
//!
//! Mirrors the real on-disk layout documented in `working/reference/WorldFileHeader.h`
//! and `CLAUDE.md`: a 192-byte `WorldFileHeader`, followed by column data, an optional
//! creature block, an optional sign trailer, and the column directory.
//!
//! Reproduces the *true* header layout (`version` at byte 92, two pad bytes at 90..92) —
//! the point of these fixtures is to exercise the real format, not the parser's idea of
//! it. The first column deliberately starts at byte **228**, not 192: every real world
//! puts it at 192, so the padding here proves the reader takes the column offset from the
//! directory rather than assuming a fixed header size.

#![allow(dead_code)]

pub const HEADER_SIZE: usize = 228;
pub const BAND_SIZE: usize = 8192; // 4096 block-type bytes + 4096 paint bytes

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ChunkSize {
    Legacy64z, // 4 bands, 32 768 B/column
    New256z,   // 16 bands, 131 072 B/column
}

impl ChunkSize {
    pub fn bands(self) -> usize {
        match self {
            ChunkSize::Legacy64z => 4,
            ChunkSize::New256z => 16,
        }
    }
    pub fn column_bytes(self) -> usize {
        self.bands() * BAND_SIZE
    }
}

/// One column's raw band data (blocks + paints), mutated in place by the caller's
/// populate closure before being appended to the fixture.
pub struct ColumnData {
    bands: usize,
    pub bytes: Vec<u8>,
}

impl ColumnData {
    fn new(bands: usize) -> Self {
        Self { bands, bytes: vec![0u8; bands * BAND_SIZE] }
    }

    /// Set one voxel's block type + paint byte. `band` is the sub-chunk index
    /// (0..bands), `x`/`y`/`z` are 0..16 local coordinates using the same
    /// `x*256 + z*16 + y` layout as `eden::eden_voxel_idx`.
    pub fn set_voxel(&mut self, band: usize, x: usize, y: usize, z: usize, block_type: u8, paint: u8) {
        assert!(band < self.bands, "band {band} out of range for {} bands", self.bands);
        let idx = x * 256 + z * 16 + y;
        let base = band * BAND_SIZE;
        self.bytes[base + idx] = block_type;
        self.bytes[base + 4096 + idx] = paint;
    }

    /// Fill an entire band with one block type (paint 0).
    pub fn fill_band(&mut self, band: usize, block_type: u8) {
        assert!(band < self.bands);
        let base = band * BAND_SIZE;
        for i in 0..4096 {
            self.bytes[base + i] = block_type;
        }
    }
}

struct Column {
    cx: i32,
    cz: i32,
    data: ColumnData,
}

pub struct FixtureWorld {
    seed: i32,
    name: String,
    version: i32,
    chunk_size: ChunkSize,
    pos: (f32, f32, f32),  // (x, height, z) per CLAUDE.md axis convention
    home: (f32, f32, f32), // same layout as pos
    columns: Vec<Column>,
    creature_slots: usize,
    sign_rows: usize,
    stride: Option<usize>,
}

impl Default for FixtureWorld {
    fn default() -> Self {
        Self::new()
    }
}

impl FixtureWorld {
    pub fn new() -> Self {
        Self {
            seed: 12345,
            name: "FixtureWorld".into(),
            version: 4,
            chunk_size: ChunkSize::Legacy64z,
            pos: (0.0, 64.0, 0.0),
            home: (0.0, 64.0, 0.0),
            columns: Vec::new(),
            creature_slots: 0,
            sign_rows: 0,
            stride: None,
        }
    }

    pub fn seed(mut self, seed: i32) -> Self {
        self.seed = seed;
        self
    }

    pub fn name(mut self, name: &str) -> Self {
        self.name = name.into();
        self
    }

    pub fn version(mut self, version: i32) -> Self {
        self.version = version;
        self
    }

    pub fn chunk_size(mut self, chunk_size: ChunkSize) -> Self {
        self.chunk_size = chunk_size;
        self
    }

    pub fn pos(mut self, x: f32, height: f32, z: f32) -> Self {
        self.pos = (x, height, z);
        self
    }

    pub fn home(mut self, x: f32, height: f32, z: f32) -> Self {
        self.home = (x, height, z);
        self
    }

    /// Add a column at Eden chunk coords `(cx, cz)`. `populate` receives a mutable
    /// `ColumnData` sized for this fixture's `chunk_size`.
    pub fn column(mut self, cx: i32, cz: i32, populate: impl FnOnce(&mut ColumnData)) -> Self {
        let mut data = ColumnData::new(self.chunk_size.bands());
        populate(&mut data);
        self.columns.push(Column { cx, cz, data });
        self
    }

    /// Append a creature block of `slots` × 60-byte entries immediately before the
    /// directory (audit §"Two chunk formats" — real worlds carry one of these).
    pub fn creature_block(mut self, slots: usize) -> Self {
        self.creature_slots = slots;
        self
    }

    /// Append `rows` sign-trailer entries (16 bytes each, `x = 0xFFFFFFFF`) inside the
    /// directory region, after the real column entries — reproducing the trailer the
    /// game appends and that only a coordinate gate can skip (audit §"Chunk directory").
    ///
    /// Their offsets are deliberately *plausible* — 60 bytes apart, just past the first
    /// column — which is what makes them dangerous: `quarry`'s real trailer drags its
    /// minimum column gap from 107 072 down to 60 and so flips chunk-size detection.
    pub fn sign_trailer(mut self, rows: usize) -> Self {
        self.sign_rows = rows;
        self
    }

    /// Place consecutive columns `stride` bytes apart instead of back-to-back. A stride
    /// below `chunk_size.column_bytes()` reproduces the short-span layout of
    /// `quarry-NewFormat256z` (107 072-byte spacing between 131 072-byte columns), where
    /// the min-gap heuristic concludes 4 bands for a 16-band world.
    pub fn column_stride(mut self, stride: usize) -> Self {
        self.stride = Some(stride);
        self
    }

    pub fn build(self) -> Vec<u8> {
        let mut out = vec![0u8; HEADER_SIZE];

        // -- header (true WorldFileHeader.h layout; see module docs) --
        out[0..4].copy_from_slice(&self.seed.to_le_bytes());
        out[4..8].copy_from_slice(&self.pos.0.to_le_bytes());
        out[8..12].copy_from_slice(&self.pos.1.to_le_bytes());
        out[12..16].copy_from_slice(&self.pos.2.to_le_bytes());
        out[16..20].copy_from_slice(&self.home.0.to_le_bytes());
        out[20..24].copy_from_slice(&self.home.1.to_le_bytes());
        out[24..28].copy_from_slice(&self.home.2.to_le_bytes());
        // yaw (28..32) left as zero.
        // directory_offset (32..40) patched in below once we know the layout.
        let name_bytes = self.name.as_bytes();
        let n = name_bytes.len().min(50);
        out[40..40 + n].copy_from_slice(&name_bytes[..n]);
        // 90..92 is compiler padding (must stay zero — that's the bug under test).
        out[92..96].copy_from_slice(&self.version.to_le_bytes());
        // hash (96..132) and skycolors (132..148) left zero; goldencubes (148..152) zero;
        // reserved (152..192) zero; bytes 192..228 are slack this fixture adds so the
        // first column does not start immediately after the header (see module docs).

        // -- column data --
        let col_size = self.chunk_size.column_bytes();
        let stride = self.stride.unwrap_or(col_size);
        let mut directory_rows: Vec<u8> = Vec::new();
        for (i, col) in self.columns.iter().enumerate() {
            let offset = HEADER_SIZE + i * stride;
            assert_eq!(col.data.bytes.len(), col_size);
            // A stride below `col_size` overlaps columns, exactly as a short-span world
            // does on disk: the later column overwrites the earlier one's tail.
            if out.len() < offset + col_size {
                out.resize(offset + col_size, 0);
            }
            out[offset..offset + col_size].copy_from_slice(&col.data.bytes);
            directory_rows.extend_from_slice(&col.cx.to_le_bytes());
            directory_rows.extend_from_slice(&col.cz.to_le_bytes());
            directory_rows.extend_from_slice(&(offset as u64).to_le_bytes());
        }

        // -- creature block (60 B/slot, immediately before the directory) --
        if self.creature_slots > 0 {
            out.resize(out.len() + self.creature_slots * 60, 0);
        }

        // -- directory --
        let directory_offset = out.len() as u64;
        out.extend_from_slice(&directory_rows);

        // -- sign trailer (inside the directory region, after real entries) --
        for i in 0..self.sign_rows {
            out.extend_from_slice(&0xFFFF_FFFFu32.to_le_bytes()); // x — the game's tag
            out.extend_from_slice(&(i as i32).to_le_bytes()); // z
            // A plausible offset: inside the column region, 60 B apart. Only the
            // coordinate gate rejects these.
            out.extend_from_slice(&((HEADER_SIZE + 60 * (i + 1)) as u64).to_le_bytes());
        }

        out[32..40].copy_from_slice(&directory_offset.to_le_bytes());

        out
    }
}
