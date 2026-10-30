//! Column sources: the one seam between "where the bytes come from" and "how a world is
//! converted".
//!
//! Two implementations cover all three containers:
//!
//! * [`SliceSource`] — a raw `.eden` file already in memory; columns are sub-slices.
//! * [`StreamSource`] — a compressed container (ZIP or gzip) read in **two passes**:
//!   pass 1 takes the header, skips to `directory_offset` and reads only the directory;
//!   pass 2 re-opens the stream and walks columns in file order through a single
//!   `column_bytes()` buffer. That shape is not an accident — a 32-bit WASM heap cannot
//!   hold `quarry`'s 3.97 GB of inflated column data, so nothing here may materialise
//!   the decompressed stream.

use crate::eden::{ColumnBands, EdenHeader, WorldInfo, DIRECTORY_READ_LIMIT, HEADER_SIZE};
use std::io::Read;

/// Per-column read outcome, folded into the conversion report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ColumnStats {
    pub read: usize,
    /// Columns whose data ran into the directory (or the end of the file) and were
    /// zero-filled to the full band count rather than dropped.
    pub truncated: usize,
}

/// A world whose header and directory have been read, and whose columns can be walked
/// once, in file order.
pub trait ColumnSource {
    fn info(&self) -> &WorldInfo;

    /// Invoke `f` once per accepted column, in ascending file-offset order. The
    /// [`ColumnBands`] slice is exactly `info().column_bytes()` long and is only valid
    /// for the duration of the call.
    fn for_each_column(
        &mut self,
        f: &mut dyn FnMut(&crate::eden::DirEntry, ColumnBands<'_>),
    ) -> Result<ColumnStats, String>;
}

// ── raw, slice-backed ────────────────────────────────────────────────────────

pub struct SliceSource<'a> {
    data: &'a [u8],
    info: WorldInfo,
}

impl<'a> SliceSource<'a> {
    pub fn new(data: &'a [u8]) -> Result<SliceSource<'a>, String> {
        let header = EdenHeader::parse(data)?;
        let dir_off = header.directory_offset;
        if dir_off < HEADER_SIZE as u64 {
            return Err(format!("Invalid directory offset {dir_off} in Eden header"));
        }
        if dir_off >= data.len() as u64 {
            return Err(format!(
                "Directory offset {dir_off} beyond file size {}",
                data.len()
            ));
        }
        let start = dir_off as usize;
        let end = data.len().min(start + DIRECTORY_READ_LIMIT as usize);
        let info = WorldInfo::new(header, &data[start..end])?;
        Ok(SliceSource { data, info })
    }

    /// Band data for the column at `index` in `info().columns`, borrowed straight from
    /// the file. Only the slice-backed source can do this — the stream sources are forward-only — so the
    /// conversion pipeline never uses it; it is for random-access callers and tests.
    pub fn column_bands(&self, index: usize) -> ColumnBands<'a> {
        let start = self.info.columns[index].offset as usize;
        let avail = self
            .info
            .readable_bytes(index)
            .min(self.data.len().saturating_sub(start));
        ColumnBands(&self.data[start..start + avail])
    }
}

impl ColumnSource for SliceSource<'_> {
    fn info(&self) -> &WorldInfo {
        &self.info
    }

    fn for_each_column(
        &mut self,
        f: &mut dyn FnMut(&crate::eden::DirEntry, ColumnBands<'_>),
    ) -> Result<ColumnStats, String> {
        let col_size = self.info.column_bytes();
        let mut stats = ColumnStats::default();
        let mut buf = vec![0u8; col_size];
        for (index, entry) in self.info.columns.iter().enumerate() {
            let avail = self
                .info
                .readable_bytes(index)
                .min(self.data.len().saturating_sub(entry.offset as usize));
            let start = entry.offset as usize;
            buf[..avail].copy_from_slice(&self.data[start..start + avail]);
            buf[avail..].fill(0);
            stats.read += 1;
            if avail < col_size {
                stats.truncated += 1;
            }
            f(entry, ColumnBands(&buf));
        }
        Ok(stats)
    }
}

// ── compressed, stream-backed ────────────────────────────────────────────────

/// Opens a fresh decompressing reader over the same container. Called twice: once for
/// the header/directory pass, once for the column pass.
///
/// The callback shape (rather than returning a reader) exists because a `zip` entry
/// borrows its archive — the archive has to live inside the call.
pub trait StreamOpener {
    /// Container name, used only in error messages ("ZIP", "gzip").
    fn label(&self) -> &'static str;

    fn with_reader<T>(
        &self,
        f: &mut dyn FnMut(&mut dyn Read) -> Result<T, String>,
    ) -> Result<T, String>;
}

pub struct ZipOpener<'a> {
    pub bytes: &'a [u8],
}

impl StreamOpener for ZipOpener<'_> {
    fn label(&self) -> &'static str {
        "ZIP"
    }

    fn with_reader<T>(
        &self,
        f: &mut dyn FnMut(&mut dyn Read) -> Result<T, String>,
    ) -> Result<T, String> {
        let cursor = std::io::Cursor::new(self.bytes);
        let mut archive =
            zip::ZipArchive::new(cursor).map_err(|e| format!("Invalid ZIP archive: {e}"))?;
        if archive.is_empty() {
            return Err("ZIP archive contains no files".into());
        }
        let mut entry = archive
            .by_index(0)
            .map_err(|e| format!("Cannot open ZIP entry: {e}"))?;
        f(&mut entry)
    }
}

pub struct GzOpener<'a> {
    pub bytes: &'a [u8],
}

impl StreamOpener for GzOpener<'_> {
    fn label(&self) -> &'static str {
        "gzip"
    }

    fn with_reader<T>(
        &self,
        f: &mut dyn FnMut(&mut dyn Read) -> Result<T, String>,
    ) -> Result<T, String> {
        let mut decoder = flate2::read::GzDecoder::new(self.bytes);
        f(&mut decoder)
    }
}

pub struct StreamSource<O: StreamOpener> {
    opener: O,
    info: WorldInfo,
}

impl<O: StreamOpener> StreamSource<O> {
    /// Pass 1: header → skip to `directory_offset` → directory only.
    pub fn open(opener: O) -> Result<StreamSource<O>, String> {
        let label = opener.label();
        let info = opener.with_reader(&mut |reader| {
            let mut hdr = [0u8; HEADER_SIZE];
            reader
                .read_exact(&mut hdr)
                .map_err(|e| format!("Failed to read Eden header from {label}: {e}"))?;
            let header = EdenHeader::parse(&hdr)?;

            let dir_off = header.directory_offset;
            if dir_off < HEADER_SIZE as u64 {
                return Err(format!("Invalid directory offset {dir_off} in {label} Eden header"));
            }

            // O(1) memory regardless of how many GB lie between the header and the
            // directory.
            skip_bytes(reader, dir_off - HEADER_SIZE as u64)
                .map_err(|e| format!("Failed to skip to column directory in {label}: {e}"))?;

            // Read *only* the directory: `read_to_end` here would inflate the remainder
            // of the stream (3+ GB for `quarry`) and blow the WASM heap.
            let mut dir_buf = Vec::new();
            reader
                .take(DIRECTORY_READ_LIMIT)
                .read_to_end(&mut dir_buf)
                .map_err(|e| format!("Failed to read column directory from {label}: {e}"))?;

            WorldInfo::new(header, &dir_buf)
        })?;

        Ok(StreamSource { opener, info })
    }

    /// Give the opener back, e.g. to take the seek index an `IndexedOpener` recorded.
    pub fn into_opener(self) -> O {
        self.opener
    }
}

impl<O: StreamOpener> ColumnSource for StreamSource<O> {
    fn info(&self) -> &WorldInfo {
        &self.info
    }

    /// Pass 2: re-open and stream columns in file order, one buffer for all of them.
    fn for_each_column(
        &mut self,
        f: &mut dyn FnMut(&crate::eden::DirEntry, ColumnBands<'_>),
    ) -> Result<ColumnStats, String> {
        let info = &self.info;
        let col_size = info.column_bytes();
        self.opener.with_reader(&mut |reader| {
            let mut stats = ColumnStats::default();
            let mut buf = vec![0u8; col_size];
            let mut pos: u64 = 0;

            for (index, entry) in info.columns.iter().enumerate() {
                if entry.offset > pos {
                    skip_bytes(reader, entry.offset - pos).map_err(|e| {
                        format!("Skip error before column ({}, {}): {e}", entry.cx, entry.cz)
                    })?;
                    pos = entry.offset;
                }
                let avail = info.readable_bytes(index);
                reader.read_exact(&mut buf[..avail]).map_err(|e| {
                    format!("Read error at column ({}, {}): {e}", entry.cx, entry.cz)
                })?;
                buf[avail..].fill(0);
                pos += avail as u64;

                stats.read += 1;
                if avail < col_size {
                    stats.truncated += 1;
                }
                f(entry, ColumnBands(&buf));
            }
            Ok(stats)
        })
    }
}

/// Read and discard `n` bytes using a fixed 64 KB stack buffer, so skipping is O(1) in
/// memory no matter how far it goes.
pub fn skip_bytes<R: Read + ?Sized>(reader: &mut R, mut n: u64) -> std::io::Result<()> {
    let mut buf = [0u8; 65536];
    while n > 0 {
        let to_read = n.min(buf.len() as u64) as usize;
        let read = reader.read(&mut buf[..to_read])?;
        if read == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "truncated stream while skipping",
            ));
        }
        n -= read as u64;
    }
    Ok(())
}
