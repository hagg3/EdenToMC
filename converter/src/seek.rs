//! Random access into a compressed `.eden` (Stage O.4, the column inspector).
//!
//! A raw `.eden` is a byte slice, so reading one column is an index. A ZIP or gzip world is a
//! single deflate stream, and deflate cannot seek: reaching column *k* means inflating every
//! byte before it, which is 15 s natively for `quarry`'s 3.97 GB. So the scan, which inflates
//! the whole stream anyway, records a **checkpoint** every [`CHECKPOINT_INTERVAL`] bytes of
//! output: a clone of the inflater's state (its Huffman tables and its 32 KiB window) plus the
//! input and output positions. A later read resumes from the nearest checkpoint at or before
//! the wanted offset and inflates at most one interval. This is zlib's `zran.c` idea; the
//! state clone does the work of its bit-level priming, because `miniz_oxide`'s `InflateState`
//! is `Clone`.
//!
//! The cost is about 43 KiB per checkpoint: ~5 MiB for `quarry`, ~0.4 MiB for a 279 MB world.
//!
//! Only the scan and the inspector go through [`IndexedOpener`]. `convert()` and
//! `export_region()` keep `source::ZipOpener`/`GzOpener`. Both paths inflate with
//! `miniz_oxide` (flate2's `rust_backend` is the same crate), and `tests/inspect_tests.rs`
//! pins this reader's output byte-for-byte against flate2's and the zip crate's.
//!
//! (Emod's `.emod` gets random access a different way: each column is its own compressed
//! record. Doing that here would mean re-compressing every column during the scan. Once the
//! `.emod` reader lands (ROADMAP I.1), its columns are directly addressable and need no index.)

use crate::eden::WorldInfo;
use crate::source::{skip_bytes, StreamOpener};
use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};
use std::cell::RefCell;
use std::io::{self, Read};

/// Bytes of inflated output between checkpoints. A read inflates at most this much before
/// reaching its offset: ~0.1–0.3 s in WASM.
pub const CHECKPOINT_INTERVAL: u64 = 32 * 1024 * 1024;

/// Where a container's `.eden` bytes live inside it.
#[derive(Clone, Copy)]
pub enum Payload<'a> {
    /// A stored (uncompressed) ZIP entry: the bytes themselves.
    Stored(&'a [u8]),
    /// A raw deflate stream (a ZIP entry's data, or a gzip member after its header).
    Deflate(&'a [u8]),
}

/// The first entry of a ZIP archive, matching `source::ZipOpener`, which also reads entry 0.
pub fn zip_payload(bytes: &[u8]) -> Result<Payload<'_>, String> {
    let mut archive = zip::ZipArchive::new(io::Cursor::new(bytes))
        .map_err(|e| format!("Invalid ZIP archive: {e}"))?;
    if archive.is_empty() {
        return Err("ZIP archive contains no files".into());
    }
    // `by_index` reads the local header, which is what fills in `data_start`.
    let entry = archive.by_index(0).map_err(|e| format!("Cannot open ZIP entry: {e}"))?;
    let start = entry.data_start() as usize;
    let len = entry.compressed_size() as usize;
    let data = start
        .checked_add(len)
        .and_then(|end| bytes.get(start..end))
        .ok_or("ZIP entry data runs past the end of the archive")?;
    match entry.compression() {
        zip::CompressionMethod::Stored => Ok(Payload::Stored(data)),
        zip::CompressionMethod::Deflated => Ok(Payload::Deflate(data)),
        other => Err(format!("Unsupported ZIP compression method {other:?}")),
    }
}

/// The deflate stream of a gzip file's first member (RFC 1952 §2.3). flate2's `GzDecoder`,
/// which `convert()` uses, also reads only the first member.
pub fn gzip_payload(bytes: &[u8]) -> Result<Payload<'_>, String> {
    const FHCRC: u8 = 0x02;
    const FEXTRA: u8 = 0x04;
    const FNAME: u8 = 0x08;
    const FCOMMENT: u8 = 0x10;
    let bad = || "Invalid gzip header".to_string();
    if bytes.len() < 10 || bytes[0] != 0x1F || bytes[1] != 0x8B || bytes[2] != 8 {
        return Err(bad());
    }
    let flags = bytes[3];
    let mut pos = 10usize;
    if flags & FEXTRA != 0 {
        let xlen = bytes.get(pos..pos + 2).ok_or_else(bad)?;
        pos += 2 + u16::from_le_bytes([xlen[0], xlen[1]]) as usize;
    }
    for flag in [FNAME, FCOMMENT] {
        if flags & flag != 0 {
            let nul = bytes.get(pos..).and_then(|b| b.iter().position(|&c| c == 0)).ok_or_else(bad)?;
            pos += nul + 1;
        }
    }
    if flags & FHCRC != 0 {
        pos += 2;
    }
    bytes.get(pos..).map(Payload::Deflate).ok_or_else(bad)
}

/// A resumable point in a deflate stream.
pub struct Checkpoint {
    /// Inflated bytes before this point.
    out_pos: u64,
    /// Compressed bytes consumed before this point.
    in_pos: usize,
    state: Box<InflateState>,
}

/// Checkpoints for one deflate stream, ascending by `out_pos`. An empty index is valid: every
/// read then starts from the beginning of the stream.
#[derive(Default)]
pub struct SeekIndex {
    checkpoints: Vec<Checkpoint>,
}

impl SeekIndex {
    pub fn len(&self) -> usize {
        self.checkpoints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.checkpoints.is_empty()
    }

    /// Fill `buf` from inflated offset `offset`. Returns the bytes read, short only at the end
    /// of the stream.
    pub fn read_at(&self, payload: Payload<'_>, offset: u64, buf: &mut [u8]) -> Result<usize, String> {
        let data = match payload {
            Payload::Stored(data) => {
                let start = (offset as usize).min(data.len());
                let n = buf.len().min(data.len() - start);
                buf[..n].copy_from_slice(&data[start..start + n]);
                return Ok(n);
            }
            Payload::Deflate(data) => data,
        };
        let at = self.checkpoints.partition_point(|c| c.out_pos <= offset);
        let mut reader = match at.checked_sub(1).map(|i| &self.checkpoints[i]) {
            Some(c) => Inflater::resume(data, c),
            None => Inflater::new(data),
        };
        let gap = offset - reader.out_pos;
        skip_bytes(&mut reader, gap).map_err(|e| format!("Seek error: {e}"))?;
        let mut filled = 0;
        while filled < buf.len() {
            match reader.read(&mut buf[filled..]).map_err(|e| format!("Read error: {e}"))? {
                0 => break,
                n => filled += n,
            }
        }
        Ok(filled)
    }
}

/// A `Read` over a raw deflate stream that can record checkpoints as it goes.
struct Inflater<'a, 'r> {
    input: &'a [u8],
    in_pos: usize,
    out_pos: u64,
    state: Box<InflateState>,
    done: bool,
    record: Option<(&'r mut Vec<Checkpoint>, u64)>,
}

impl<'a> Inflater<'a, '_> {
    fn new(input: &'a [u8]) -> Self {
        Inflater {
            input,
            in_pos: 0,
            out_pos: 0,
            state: InflateState::new_boxed(DataFormat::Raw),
            done: false,
            record: None,
        }
    }

    fn resume(input: &'a [u8], c: &Checkpoint) -> Self {
        Inflater {
            input,
            in_pos: c.in_pos,
            out_pos: c.out_pos,
            state: c.state.clone(),
            done: false,
            record: None,
        }
    }
}

impl Read for Inflater<'_, '_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.done {
            return Ok(0);
        }
        // Checkpoint between reads, never mid-call: the cloned state is then exactly the state
        // that produced `out_pos` bytes, whatever is still buffered in its window. A read stops
        // short at the next checkpoint, so they land exactly `interval` apart whatever the
        // caller's buffer size.
        let mut buf = buf;
        if let Some((checkpoints, interval)) = &mut self.record {
            let mut due = checkpoints.last().map_or(*interval, |c| c.out_pos + *interval);
            if self.out_pos >= due {
                checkpoints.push(Checkpoint {
                    out_pos: self.out_pos,
                    in_pos: self.in_pos,
                    state: self.state.clone(),
                });
                due = self.out_pos + *interval;
            }
            let room = usize::try_from(due - self.out_pos).unwrap_or(usize::MAX);
            let len = buf.len().min(room);
            buf = &mut buf[..len];
        }
        loop {
            let res = inflate(&mut self.state, &self.input[self.in_pos..], buf, MZFlush::None);
            self.in_pos += res.bytes_consumed;
            self.out_pos += res.bytes_written as u64;
            match res.status {
                Ok(MZStatus::StreamEnd) => {
                    self.done = true;
                    return Ok(res.bytes_written);
                }
                Ok(_) | Err(MZError::Buf) if res.bytes_written > 0 => return Ok(res.bytes_written),
                Ok(_) if res.bytes_consumed > 0 => continue,
                Ok(_) | Err(MZError::Buf) => {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated deflate stream"))
                }
                Err(e) => {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, format!("corrupt deflate stream ({e:?})")))
                }
            }
        }
    }
}

/// A [`StreamOpener`] over a [`Payload`] that records a [`SeekIndex`] on its first pass.
/// `StreamSource::open`'s directory pass inflates up to the directory, past every column, so
/// that one pass indexes them all.
pub struct IndexedOpener<'a> {
    label: &'static str,
    payload: Payload<'a>,
    interval: u64,
    index: RefCell<Option<SeekIndex>>,
}

impl<'a> IndexedOpener<'a> {
    pub fn new(label: &'static str, payload: Payload<'a>, interval: u64) -> Self {
        IndexedOpener { label, payload, interval: interval.max(1), index: RefCell::new(None) }
    }

    /// The index recorded by the first pass (empty for a stored payload, or before any pass).
    pub fn into_index(self) -> SeekIndex {
        self.index.into_inner().unwrap_or_default()
    }
}

impl StreamOpener for IndexedOpener<'_> {
    fn label(&self) -> &'static str {
        self.label
    }

    fn with_reader<T>(&self, f: &mut dyn FnMut(&mut dyn Read) -> Result<T, String>) -> Result<T, String> {
        let data = match self.payload {
            Payload::Stored(data) => return f(&mut &data[..]),
            Payload::Deflate(data) => data,
        };
        if self.index.borrow().is_some() {
            return f(&mut Inflater::new(data));
        }
        let mut checkpoints = Vec::new();
        let result = {
            let mut reader = Inflater::new(data);
            reader.record = Some((&mut checkpoints, self.interval));
            f(&mut reader)
        };
        *self.index.borrow_mut() = Some(SeekIndex { checkpoints });
        result
    }
}

/// How a scanned world's columns are re-read after the scan.
pub enum ColumnAccess {
    /// Raw `.eden`: column bytes are a slice of the file.
    Raw,
    /// ZIP or gzip: resume from the nearest checkpoint.
    Indexed { gzip: bool, index: SeekIndex },
}

impl ColumnAccess {
    /// Column `index` of `info.columns`, `info.column_bytes()` long, zero-filled past its
    /// readable span exactly as `ColumnSource::for_each_column` does.
    pub fn read_column(&self, file: &[u8], info: &WorldInfo, index: usize) -> Result<Vec<u8>, String> {
        let entry = &info.columns[index];
        let avail = info.readable_bytes(index);
        let mut buf = vec![0u8; info.column_bytes()];
        match self {
            ColumnAccess::Raw => {
                let start = (entry.offset as usize).min(file.len());
                let n = avail.min(file.len() - start);
                buf[..n].copy_from_slice(&file[start..start + n]);
            }
            ColumnAccess::Indexed { gzip, index } => {
                let payload = if *gzip { gzip_payload(file)? } else { zip_payload(file)? };
                let n = index.read_at(payload, entry.offset, &mut buf[..avail])?;
                if n < avail {
                    return Err(format!("Stream ended inside column ({}, {})", entry.cx, entry.cz));
                }
            }
        }
        Ok(buf)
    }
}
