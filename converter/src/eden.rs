//! Eden `.eden` format layer: header, column directory, chunk-size detection.
//!
//! Pure parsing over byte slices — no container knowledge, no I/O policy. The three
//! input containers (raw, ZIP, gzip) all funnel their header bytes and directory bytes
//! through here, so there is exactly one implementation of each format rule.

use std::collections::HashMap;

/// `WorldFileHeader` is 192 bytes. Confirmed against four real worlds, whose lowest
/// column offset is exactly 192 (`working/reference/WorldFileHeader.h`).
pub const HEADER_SIZE: usize = 192;

/// One vertical band: 4096 block-type bytes followed by 4096 paint bytes.
pub const BAND_SIZE: usize = 8192;

/// A directory region larger than this is not read. 4 MiB is ~262 K columns; `quarry`,
/// the largest world in the corpus, has 30 311 rows (485 KB). The cap exists because the
/// stream paths would otherwise inflate the entire remainder of a multi-GB world.
pub const DIRECTORY_READ_LIMIT: u64 = 4 * 1024 * 1024;

/// Header layout (`working/reference/WorldFileHeader.h`):
///
/// | Offset | Type | Field |
/// |---:|---|---|
/// | 0 | i32 | `level_seed` |
/// | 4 | 3× f32 | `pos` — (x, height, y) |
/// | 16 | 3× f32 | `home` |
/// | 28 | f32 | `yaw` |
/// | 32 | u64 | `directory_offset` |
/// | 40 | char[50] | `name` |
/// | 92 | i32 | `version` — two pad bytes at 90..92 align it |
/// | 96 | char[36] | `hash` |
/// | 132 | u8[16] | `skycolors` |
/// | 148 | i32 | `goldencubes` |
/// | 152 | char[40] | reserved |
#[derive(Clone)]
pub struct EdenHeader {
    pub seed: i32,
    /// Player position. Eden's middle component is the height, so `player_y` is the
    /// *vertical* axis and `player_z` the second horizontal one (CLAUDE.md "Axis
    /// convention").
    pub player_x: f32,
    pub player_y: f32,
    pub player_z: f32,
    /// Home/spawn position, same `(x, height, z)` layout as `pos`. This — not `pos` — is
    /// the right source for `level.dat`'s spawn point (CLAUDE.md "Known output-side gaps").
    pub home_x: f32,
    pub home_y: f32,
    pub home_z: f32,
    pub name: String,
    pub directory_offset: u64,
    /// File format version: ≤4 = 64-block height (4 bands), 5+ = 256-block height (16).
    pub version: i32,
}

impl EdenHeader {
    /// Parse a header from at least [`HEADER_SIZE`] bytes.
    pub fn parse(hdr: &[u8]) -> Result<EdenHeader, String> {
        if hdr.len() < HEADER_SIZE {
            return Err("File too small to be a valid Eden world".into());
        }
        let name_bytes = &hdr[40..90];
        let name_end = name_bytes.iter().position(|&b| b == 0).unwrap_or(name_bytes.len());
        Ok(EdenHeader {
            seed: i32::from_le_bytes(hdr[0..4].try_into().unwrap()),
            player_x: f32::from_le_bytes(hdr[4..8].try_into().unwrap()),
            player_y: f32::from_le_bytes(hdr[8..12].try_into().unwrap()),
            player_z: f32::from_le_bytes(hdr[12..16].try_into().unwrap()),
            home_x: f32::from_le_bytes(hdr[16..20].try_into().unwrap()),
            home_y: f32::from_le_bytes(hdr[20..24].try_into().unwrap()),
            home_z: f32::from_le_bytes(hdr[24..28].try_into().unwrap()),
            name: String::from_utf8_lossy(&name_bytes[..name_end]).into_owned(),
            // The field really is 64-bit: `quarry`'s directory_offset is 3,971,350,720,
            // above i32::MAX. There is no u32 fallback — it could only mis-fire.
            directory_offset: u64::from_le_bytes(hdr[32..40].try_into().unwrap()),
            // `version` is at byte 92, not 90: the compiler inserts two pad bytes after
            // `char name[50]` to 4-align `int version`. Reading at 90 yields
            // `version << 16`, which compares >= 5 for every non-zero version.
            version: i32::from_le_bytes(hdr[92..96].try_into().unwrap()),
        })
    }

    pub fn player_chunk_x(&self) -> i32 {
        (self.player_x / 16.0).floor() as i32
    }

    pub fn player_chunk_z(&self) -> i32 {
        (self.player_z / 16.0).floor() as i32
    }
}

/// One column directory row: `(i32 cx, i32 cz, u64 offset)`, 16 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub cx: i32,
    pub cz: i32,
    pub offset: u64,
}

/// Which rule decided the band count. Recorded in the conversion report so a
/// mis-detection can be diagnosed from the output rather than guessed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkSizeRule {
    /// `version >= 5` — "New Dawn" and later always write 256z columns.
    VersionField,
    /// The trailing creature block lines up for exactly one candidate size.
    CreatureGap,
    /// Smallest gap between consecutive column offsets (needs ≥ 2 columns).
    MinGap,
    /// Nothing was decisive; fell back on the `version` field's implication.
    Fallback,
}

impl ChunkSizeRule {
    pub fn as_str(self) -> &'static str {
        match self {
            ChunkSizeRule::VersionField => "version-field",
            ChunkSizeRule::CreatureGap => "creature-gap",
            ChunkSizeRule::MinGap => "min-gap",
            ChunkSizeRule::Fallback => "fallback",
        }
    }
}

/// The game hashes column coordinates with `twoToOne`, which constrains both to
/// `0..1<<15`. VuencEdit gates every directory row on this, and it is what lets a reader
/// skip the **signs section the game appends inside the directory region** — every row
/// there is tagged `x = 0xffffffff`.
///
/// The severe case is not the junk chunk it would otherwise emit: it is that one bogus
/// offset landing near a real one poisons chunk-size detection. `quarry`'s 12 sign rows
/// drag its minimum column gap down to 60 bytes.
pub fn is_chunk_coord(c: i32) -> bool {
    (0..1 << 15).contains(&c)
}

/// Everything the converter needs to know about a world before it reads any column data.
/// Shared by every input container — the slice-backed reader and both stream readers
/// build this from the same two byte ranges (header, directory region).
#[derive(Clone)]
pub struct WorldInfo {
    pub header: EdenHeader,
    /// Accepted column rows, deduplicated by `(cx, cz)` and sorted by file offset so
    /// stream readers only ever move forward.
    pub columns: Vec<DirEntry>,
    pub chunks_per_column: usize,
    pub chunk_size_rule: ChunkSizeRule,
    /// Total 16-byte rows seen in the directory region.
    pub directory_rows: usize,
    /// Rows rejected as not describing a column (bad offset, or the signs section the
    /// game appends inside the directory region).
    pub rejected_rows: usize,
}

impl WorldInfo {
    /// Build from a parsed header plus the raw bytes of the directory region (everything
    /// from `directory_offset` onwards, possibly truncated at [`DIRECTORY_READ_LIMIT`]).
    pub fn new(header: EdenHeader, dir_bytes: &[u8]) -> Result<WorldInfo, String> {
        let directory_offset = header.directory_offset;

        // Deduplicate by (cx, cz) in directory order — later rows win, matching the
        // HashMap the three pipelines used before they were collapsed.
        let mut col_map: HashMap<(i32, i32), u64> = HashMap::new();
        let mut directory_rows = 0usize;
        let mut rejected_rows = 0usize;
        let mut pos = 0usize;
        while pos + 16 <= dir_bytes.len() {
            let cx = i32::from_le_bytes(dir_bytes[pos..pos + 4].try_into().unwrap());
            let cz = i32::from_le_bytes(dir_bytes[pos + 4..pos + 8].try_into().unwrap());
            let offset = u64::from_le_bytes(dir_bytes[pos + 8..pos + 16].try_into().unwrap());
            directory_rows += 1;
            // A row describes a column iff its coordinates satisfy the game's own
            // `twoToOne` constraint and its data lies between the header and the
            // directory. (The raw path used to compare the offset against the file length
            // instead — the two agree on every real world, and the directory bound is the
            // stricter, better-founded one.)
            if is_chunk_coord(cx)
                && is_chunk_coord(cz)
                && offset >= HEADER_SIZE as u64
                && offset < directory_offset
            {
                col_map.insert((cx, cz), offset);
            } else {
                rejected_rows += 1;
            }
            pos += 16;
        }

        if col_map.is_empty() {
            return Err("No valid chunk columns found in directory".into());
        }

        let (chunks_per_column, chunk_size_rule) =
            detect_chunks_per_column(&col_map, header.version, directory_offset);

        let mut columns: Vec<DirEntry> = col_map
            .into_iter()
            .map(|((cx, cz), offset)| DirEntry { cx, cz, offset })
            .collect();
        // File order, so the stream readers never seek backwards; also makes the output
        // deterministic, which the HashMap iteration order previously was not.
        columns.sort_unstable_by_key(|e| (e.offset, e.cx, e.cz));

        Ok(WorldInfo {
            header,
            columns,
            chunks_per_column,
            chunk_size_rule,
            directory_rows,
            rejected_rows,
        })
    }

    /// Bytes of band data per column.
    pub fn column_bytes(&self) -> usize {
        self.chunks_per_column * BAND_SIZE
    }

    /// How many of column `index`'s [`column_bytes`](Self::column_bytes) actually belong
    /// to it: a column ends at the next column's offset or at the directory, whichever
    /// comes first. Files in the wild do run their columns short — `quarry`'s are
    /// 107 072 bytes apart despite being 131 072-byte columns — and reading the nominal
    /// size would pull the neighbour's blocks (or directory rows) in as terrain. Short
    /// reads are zero-filled rather than dropping the column.
    pub fn readable_bytes(&self, index: usize) -> usize {
        let entry = &self.columns[index];
        let next = self
            .columns
            .get(index + 1)
            .map(|e| e.offset)
            .unwrap_or(u64::MAX)
            .min(self.header.directory_offset);
        (next.saturating_sub(entry.offset) as usize).min(self.column_bytes())
    }

    pub fn player_chunk(&self) -> (i32, i32) {
        (self.header.player_chunk_x(), self.header.player_chunk_z())
    }
}

/// 4 bands (64-block height) vs 16 (256-block height).
///
/// Precedence, in order:
///
/// 1. **`version >= 5`** — "New Dawn" and later always write 256z columns. Trustworthy
///    only since the byte-92 fix (Phase 2); before that every version read `>= 5`.
/// 2. **[`creature_gap_bands`]** — the space between the last column and the directory
///    must be a whole creature block. Works on single-column worlds and is immune to a
///    poisoned directory.
/// 3. **min-gap** — the smallest distance between consecutive column offsets. Kept as a
///    fallback, but it needs ≥ 2 columns, is fooled by a bogus directory row, and is
///    confirmed *wrong* on a real world: `quarry`'s columns are only 107 072 bytes apart
///    despite being 131 072-byte 256z columns.
/// 4. Otherwise the `version` field's implication.
fn detect_chunks_per_column(
    col_map: &HashMap<(i32, i32), u64>,
    version: i32,
    directory_offset: u64,
) -> (usize, ChunkSizeRule) {
    if version >= 5 {
        return (16, ChunkSizeRule::VersionField);
    }

    let max_offset = col_map.values().copied().max().unwrap_or(0);
    if let Some(bands) = creature_gap_bands(max_offset, directory_offset) {
        return (bands, ChunkSizeRule::CreatureGap);
    }

    if col_map.len() >= 2 {
        let mut offsets: Vec<u64> = col_map.values().copied().collect();
        offsets.sort_unstable();
        let min_gap = offsets
            .windows(2)
            .filter_map(|w| w[1].checked_sub(w[0]).filter(|&g| g > 0))
            .min()
            .unwrap_or(131_072);
        let bands = if min_gap < 131_072 { 4 } else { 16 };
        return (bands, ChunkSizeRule::MinGap);
    }

    (if version >= 5 { 16 } else { 4 }, ChunkSizeRule::Fallback)
}

/// Eden writes an optional creature block — 60 bytes per slot, 200 or 400 slots — between
/// the last column and the directory. So for the *correct* column size the leftover space
/// is either nothing at all or a whole number of creature slots:
///
/// ```text
/// gap = directory_offset - (max_column_offset + candidate_size)
/// valid iff gap == 0 || (gap % 60 == 0 && gap / 60 <= 400)
/// ```
///
/// Ported from VuencEdit's `detect_chunk_size_by_creature_gap`. Only one candidate can
/// ever pass: the two differ by 98 304 bytes, which is not a multiple of 60. Verified
/// against all four `TESTERS/` worlds — the two legacy ones leave 12 000 bytes (200 slots)
/// at 64z, the two 256z ones 24 000 (400 slots) at 256z, and every wrong candidate is
/// negative or 122 304 (122 304 % 60 == 24).
///
/// Returns `None` when neither candidate fits, which is the signal to try the next rule.
fn creature_gap_bands(max_offset: u64, directory_offset: u64) -> Option<usize> {
    const CREATURE_SLOT: u64 = 60;
    const MAX_CREATURE_SLOTS: u64 = 400;

    let fits = |bands: usize| -> bool {
        let end = max_offset + (bands * BAND_SIZE) as u64;
        match directory_offset.checked_sub(end) {
            Some(0) => true,
            Some(gap) => gap % CREATURE_SLOT == 0 && gap / CREATURE_SLOT <= MAX_CREATURE_SLOTS,
            None => false, // the column would run past the directory
        }
    };

    match (fits(4), fits(16)) {
        (true, false) => Some(4),
        (false, true) => Some(16),
        _ => None,
    }
}

/// A column's band data: `[blocks_4096 | paints_4096]` repeated once per band.
#[derive(Clone, Copy)]
pub struct ColumnBands<'a>(pub &'a [u8]);

impl ColumnBands<'_> {
    pub fn bands(&self) -> usize {
        self.0.len() / BAND_SIZE
    }
    /// Block type byte for band `band`, local voxel index `idx`.
    #[inline]
    pub fn block(&self, band: usize, idx: usize) -> u8 {
        self.0[band * BAND_SIZE + idx]
    }
    /// Paint byte for band `band`, local voxel index `idx`.
    #[inline]
    pub fn paint(&self, band: usize, idx: usize) -> u8 {
        self.0[band * BAND_SIZE + 4096 + idx]
    }
}

/// Voxel index within a band. Eden layout: `x * 256 + z * 16 + y`, `y` vertical.
pub fn eden_voxel_idx(x: usize, z: usize, y: usize) -> usize {
    x * 256 + z * 16 + y
}

/// Minecraft Anvil voxel index: `(y * 16 + z) * 16 + x`.
pub fn anvil_voxel_idx(x: usize, z: usize, y: usize) -> usize {
    (y * 16 + z) * 16 + x
}
