//! Pure-Rust StarDict (`.ifo` + `.idx`/`.idx.gz` + `.dict`/`.dict.dz`) dictionary backend.
//!
//! Supports:
//! - StarDict v2.4.2 and v3.0.0 (`idxoffsetbits=32` or `64`)
//! - Uncompressed `.dict` and DictZip random-access `.dict.dz` (RFC 1952 `FEXTRA` `RA` chunk table,
//!   decompressing only needed chunks via `flate2::read::DeflateDecoder`, with fallback to plain gzip)
//! - `sametypesequence` (`m`, `h`, `x`, `g`, `t`, `y`, `l`, etc.) and per-field typed records

use crate::{DictionarySource, Hit, LookupError, MatchKind, RedirectStatus};
use flate2::read::{DeflateDecoder, GzDecoder};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_IDX_BYTES: usize = 128 * 1024 * 1024;
const MAX_PLAIN_GZ_DICT_BYTES: usize = 128 * 1024 * 1024;
const MAX_ENTRY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct StarDictInfo {
    pub version: String,
    pub bookname: String,
    pub wordcount: u64,
    pub idxfilesize: u64,
    pub idxoffsetbits: u8,
    pub sametypesequence: String,
}

#[derive(Debug, Clone)]
struct IdxEntry {
    headword: String,
    offset: u64,
    size: u32,
}

struct DictZipMeta {
    chunk_len: u32,
    /// Cumulative compressed start offset in the `.dict.dz` file for each chunk, plus compressed size.
    chunks: Vec<(u64, u32)>,
}

enum DictStorage {
    PlainFile {
        file: Mutex<File>,
        file_len: u64,
    },
    DictZip {
        file: Mutex<File>,
        meta: DictZipMeta,
    },
    InMemory(Vec<u8>),
}

impl DictStorage {
    fn read_slice(&self, offset: u64, size: u32) -> Result<Vec<u8>, String> {
        let size_usize = size as usize;
        if size_usize > MAX_ENTRY_BYTES {
            return Err("StarDict entry exceeds size limit".to_owned());
        }
        if size_usize == 0 {
            return Ok(Vec::new());
        }
        match self {
            Self::PlainFile { file, file_len } => {
                let end = offset
                    .checked_add(u64::from(size))
                    .ok_or_else(|| "offset overflow".to_owned())?;
                if end > *file_len {
                    return Err("StarDict entry offset out of bounds".to_owned());
                }
                let mut f = file.lock().map_err(|_| "dict file lock poisoned".to_owned())?;
                f.seek(SeekFrom::Start(offset))
                    .map_err(|e| format!("dict seek failed: {e}"))?;
                let mut buf = vec![0u8; size_usize];
                f.read_exact(&mut buf)
                    .map_err(|e| format!("dict read failed: {e}"))?;
                Ok(buf)
            }
            Self::DictZip { file, meta } => {
                let chlen = u64::from(meta.chunk_len);
                let first_chunk = (offset / chlen) as usize;
                let end_byte = offset
                    .checked_add(u64::from(size))
                    .ok_or_else(|| "offset overflow".to_owned())?;
                let last_chunk = ((end_byte - 1) / chlen) as usize;
                if last_chunk >= meta.chunks.len() {
                    return Err("DictZip chunk index out of bounds".to_owned());
                }

                let mut f = file.lock().map_err(|_| "dictzip lock poisoned".to_owned())?;
                let mut decompressed = Vec::with_capacity((last_chunk - first_chunk + 1) * meta.chunk_len as usize);
                for ci in first_chunk..=last_chunk {
                    let (comp_off, comp_len) = meta.chunks[ci];
                    f.seek(SeekFrom::Start(comp_off))
                        .map_err(|e| format!("dictzip seek failed: {e}"))?;
                    let mut comp_buf = vec![0u8; comp_len as usize];
                    f.read_exact(&mut comp_buf)
                        .map_err(|e| format!("dictzip read chunk failed: {e}"))?;
                    let mut dec = DeflateDecoder::new(comp_buf.as_slice());
                    let before = decompressed.len();
                    dec.read_to_end(&mut decompressed)
                        .map_err(|e| format!("corrupt dictzip deflate chunk {ci}: {e}"))?;
                    if decompressed.len() == before {
                        return Err(format!("empty dictzip chunk {ci}"));
                    }
                }
                let rel_start = (offset - (first_chunk as u64) * chlen) as usize;
                let rel_end = rel_start + size_usize;
                if rel_end > decompressed.len() {
                    return Err("DictZip decompressed slice out of bounds".to_owned());
                }
                Ok(decompressed[rel_start..rel_end].to_vec())
            }
            Self::InMemory(data) => {
                let start = usize::try_from(offset).map_err(|_| "offset overflow".to_owned())?;
                let end = start
                    .checked_add(size_usize)
                    .ok_or_else(|| "offset overflow".to_owned())?;
                if end > data.len() {
                    return Err("StarDict entry offset out of bounds".to_owned());
                }
                Ok(data[start..end].to_vec())
            }
        }
    }
}

pub struct StarDictDictionary {
    info: StarDictInfo,
    entries: Vec<IdxEntry>,
    index: HashMap<String, Vec<usize>>,
    storage: DictStorage,
}

impl StarDictDictionary {
    pub fn open(ifo_path: &Path) -> Result<Self, String> {
        let info = parse_ifo(ifo_path)?;
        let idx_path = find_sibling(ifo_path, &["idx", "idx.gz"])
            .ok_or_else(|| "missing StarDict .idx (or .idx.gz) file".to_owned())?;
        let dict_path = find_sibling(ifo_path, &["dict.dz", "dict"])
            .ok_or_else(|| "missing StarDict .dict (or .dict.dz) file".to_owned())?;

        let idx_bytes = read_idx_bytes(&idx_path)?;
        if info.idxfilesize > 0 && idx_bytes.len() as u64 != info.idxfilesize {
            return Err(format!(
                "StarDict .idx size mismatch: expected {}, got {}",
                info.idxfilesize,
                idx_bytes.len()
            ));
        }

        let entries = parse_idx(&idx_bytes, info.idxoffsetbits)?;
        if info.wordcount > 0 && entries.len() as u64 != info.wordcount {
            return Err(format!(
                "StarDict wordcount mismatch: expected {}, parsed {}",
                info.wordcount,
                entries.len()
            ));
        }
        if entries.is_empty() {
            return Err("StarDict index contains no entries".to_owned());
        }

        let storage = open_dict_storage(&dict_path)?;

        // Validate first entry is readable so corrupt .dict/.dict.dz fails fast on open/inspect.
        let probe = &entries[0];
        let _ = storage.read_slice(probe.offset, probe.size)?;

        let mut index: HashMap<String, Vec<usize>> = HashMap::with_capacity(entries.len());
        for (i, e) in entries.iter().enumerate() {
            let key = e
                .headword
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .to_lowercase();
            if !key.is_empty() {
                index.entry(key).or_default().push(i);
            }
        }

        Ok(Self {
            info,
            entries,
            index,
            storage,
        })
    }

    pub fn info(&self) -> &StarDictInfo {
        &self.info
    }

    pub fn entry_count(&self) -> u64 {
        self.entries.len() as u64
    }
}

impl DictionarySource for StarDictDictionary {
    fn entry_count(&self) -> u64 {
        self.entries.len() as u64
    }

    fn lookup_exact(&self, headword: &str, match_kind: MatchKind) -> Result<Vec<Hit>, LookupError> {
        let key = headword
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase();
        let Some(indices) = self.index.get(&key) else {
            return Ok(Vec::new());
        };
        let mut exact_case = Vec::new();
        let mut other_case = Vec::new();
        for &idx in indices {
            let e = &self.entries[idx];
            if e.headword == headword {
                exact_case.push(e);
            } else {
                other_case.push(e);
            }
        }
        let mut hits = Vec::with_capacity(indices.len());
        for e in exact_case.into_iter().chain(other_case) {
            let raw_bytes = self
                .storage
                .read_slice(e.offset, e.size)
                .map_err(LookupError::Dictionary)?;
            let raw = decode_entry_payload(&e.headword, &raw_bytes, &self.info.sametypesequence);
            hits.push(Hit {
                headword: e.headword.clone(),
                raw,
                redirect: RedirectStatus::None,
                match_kind: match_kind.clone(),
            });
        }
        Ok(hits)
    }
}

pub fn parse_ifo(path: &Path) -> Result<StarDictInfo, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("cannot read .ifo: {e}"))?;
    let mut lines = text.lines();
    let header = lines
        .next()
        .map(str::trim)
        .unwrap_or("");
    if header != "StarDict's dict ifo file" {
        return Err("invalid StarDict .ifo header".to_owned());
    }
    let mut version = String::new();
    let mut bookname = String::new();
    let mut wordcount: Option<u64> = None;
    let mut idxfilesize: Option<u64> = None;
    let mut idxoffsetbits: u8 = 32;
    let mut sametypesequence = String::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((k, v)) = trimmed.split_once('=') else {
            continue;
        };
        match k.trim() {
            "version" => version = v.trim().to_owned(),
            "bookname" => bookname = v.trim().to_owned(),
            "wordcount" => {
                wordcount = Some(
                    v.trim()
                        .parse::<u64>()
                        .map_err(|_| "invalid wordcount in .ifo".to_owned())?,
                );
            }
            "idxfilesize" => {
                idxfilesize = Some(
                    v.trim()
                        .parse::<u64>()
                        .map_err(|_| "invalid idxfilesize in .ifo".to_owned())?,
                );
            }
            "idxoffsetbits" => {
                let bits = v
                    .trim()
                    .parse::<u8>()
                    .map_err(|_| "invalid idxoffsetbits in .ifo".to_owned())?;
                if bits != 32 && bits != 64 {
                    return Err(format!("unsupported idxoffsetbits: {bits}"));
                }
                idxoffsetbits = bits;
            }
            "sametypesequence" => sametypesequence = v.trim().to_owned(),
            _ => {}
        }
    }

    if version != "2.4.2" && version != "3.0.0" {
        return Err(format!("unsupported StarDict version: '{version}'"));
    }
    let wordcount = wordcount.ok_or_else(|| "missing wordcount in .ifo".to_owned())?;
    let idxfilesize = idxfilesize.ok_or_else(|| "missing idxfilesize in .ifo".to_owned())?;
    if bookname.is_empty() {
        bookname = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "StarDict".to_owned());
    }
    Ok(StarDictInfo {
        version,
        bookname,
        wordcount,
        idxfilesize,
        idxoffsetbits,
        sametypesequence,
    })
}

fn find_sibling(ifo_path: &Path, suffixes: &[&str]) -> Option<PathBuf> {
    let parent = ifo_path.parent()?;
    let stem = ifo_path.file_stem()?.to_string_lossy();
    for suffix in suffixes {
        let direct = parent.join(format!("{stem}.{suffix}"));
        if direct.is_file() {
            return Some(direct);
        }
    }
    // Case-insensitive fallback for Linux filesystems.
    for entry in std::fs::read_dir(parent).ok()?.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let fname = p.file_name()?.to_string_lossy();
        for suffix in suffixes {
            let expected = format!("{stem}.{suffix}");
            if fname.eq_ignore_ascii_case(&expected) {
                return Some(p);
            }
        }
    }
    None
}

fn read_idx_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let is_gz = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("gz"));
    let file = File::open(path).map_err(|e| format!("cannot open .idx: {e}"))?;
    let mut out = Vec::new();
    let limit = (MAX_IDX_BYTES as u64) + 1;
    if is_gz {
        GzDecoder::new(file)
            .take(limit)
            .read_to_end(&mut out)
            .map_err(|e| format!("corrupt .idx.gz: {e}"))?;
    } else {
        file.take(limit)
            .read_to_end(&mut out)
            .map_err(|e| format!("failed reading .idx: {e}"))?;
    }
    if out.len() > MAX_IDX_BYTES {
        return Err("StarDict .idx exceeds size limit".to_owned());
    }
    Ok(out)
}

fn parse_idx(bytes: &[u8], offset_bits: u8) -> Result<Vec<IdxEntry>, String> {
    let off_len = if offset_bits == 64 { 8usize } else { 4usize };
    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(nul_rel) = bytes[pos..].iter().position(|&b| b == 0) else {
            return Err("truncated StarDict .idx: missing NUL terminator".to_owned());
        };
        let word_slice = &bytes[pos..pos + nul_rel];
        let headword = std::str::from_utf8(word_slice)
            .map_err(|_| "invalid UTF-8 headword in StarDict .idx".to_owned())?
            .to_owned();
        pos += nul_rel + 1;
        if pos + off_len + 4 > bytes.len() {
            return Err("truncated StarDict .idx: incomplete offset/size".to_owned());
        }
        let offset = if off_len == 8 {
            u64::from_be_bytes(bytes[pos..pos + 8].try_into().unwrap())
        } else {
            u64::from(u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()))
        };
        pos += off_len;
        let size = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap());
        pos += 4;
        entries.push(IdxEntry {
            headword,
            offset,
            size,
        });
    }
    Ok(entries)
}

fn open_dict_storage(path: &Path) -> Result<DictStorage, String> {
    let is_dz = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("dz") || e.eq_ignore_ascii_case("gz"));
    if !is_dz {
        let file = File::open(path).map_err(|e| format!("cannot open .dict: {e}"))?;
        let file_len = file
            .metadata()
            .map_err(|e| format!("cannot stat .dict: {e}"))?
            .len();
        return Ok(DictStorage::PlainFile {
            file: Mutex::new(file),
            file_len,
        });
    }

    let mut file = File::open(path).map_err(|e| format!("cannot open .dict.dz: {e}"))?;
    if let Some(meta) = parse_dictzip_header(&mut file)? {
        return Ok(DictStorage::DictZip {
            file: Mutex::new(file),
            meta,
        });
    }

    // Fallback: standard non-RA gzip file.
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("seek .dict.dz failed: {e}"))?;
    let mut data = Vec::new();
    let limit = (MAX_PLAIN_GZ_DICT_BYTES as u64) + 1;
    GzDecoder::new(file)
        .take(limit)
        .read_to_end(&mut data)
        .map_err(|e| format!("corrupt .dict.dz gzip stream: {e}"))?;
    if data.len() > MAX_PLAIN_GZ_DICT_BYTES {
        return Err("non-random-access .dict.dz exceeds size limit".to_owned());
    }
    Ok(DictStorage::InMemory(data))
}

/// Parses an RFC 1952 gzip header with DictZip `FEXTRA` (`RA`) random-access chunk table.
/// Returns `Ok(None)` if it is a valid gzip stream without an `RA` subfield.
fn parse_dictzip_header(file: &mut File) -> Result<Option<DictZipMeta>, String> {
    let mut hdr = [0u8; 10];
    file.read_exact(&mut hdr)
        .map_err(|e| format!("truncated .dict.dz header: {e}"))?;
    if hdr[0] != 0x1f || hdr[1] != 0x8b || hdr[2] != 8 {
        return Err("invalid gzip magic in .dict.dz".to_owned());
    }
    let flg = hdr[3];
    const FEXTRA: u8 = 0x04;
    const FNAME: u8 = 0x08;
    const FCOMMENT: u8 = 0x10;
    const FHCRC: u8 = 0x02;

    if (flg & FEXTRA) == 0 {
        return Ok(None);
    }

    let mut xlen_b = [0u8; 2];
    file.read_exact(&mut xlen_b)
        .map_err(|e| format!("truncated dictzip xlen: {e}"))?;
    let xlen = u16::from_le_bytes(xlen_b) as usize;
    let mut extra = vec![0u8; xlen];
    file.read_exact(&mut extra)
        .map_err(|e| format!("truncated dictzip extra field: {e}"))?;

    // Locate `RA` subfield inside FEXTRA.
    let mut ra_chunk_len: Option<u32> = None;
    let mut ra_chunk_sizes: Vec<u32> = Vec::new();
    let mut pos = 0usize;
    while pos + 4 <= extra.len() {
        let si1 = extra[pos];
        let si2 = extra[pos + 1];
        let slen = u16::from_le_bytes([extra[pos + 2], extra[pos + 3]]) as usize;
        pos += 4;
        if pos + slen > extra.len() {
            return Err("corrupt gzip FEXTRA subfield length".to_owned());
        }
        if si1 == b'R' && si2 == b'A' {
            if slen < 6 {
                return Err("truncated DictZip RA header".to_owned());
            }
            let ver = u16::from_le_bytes([extra[pos], extra[pos + 1]]);
            if ver != 1 {
                return Err(format!("unsupported DictZip RA version {ver}"));
            }
            let chlen = u16::from_le_bytes([extra[pos + 2], extra[pos + 3]]) as u32;
            let chcnt = u16::from_le_bytes([extra[pos + 4], extra[pos + 5]]) as usize;
            if chlen == 0 || 6 + chcnt * 2 > slen {
                return Err("invalid DictZip RA chunk table".to_owned());
            }
            ra_chunk_len = Some(chlen);
            ra_chunk_sizes.reserve(chcnt);
            for i in 0..chcnt {
                let off = pos + 6 + i * 2;
                let sz = u16::from_le_bytes([extra[off], extra[off + 1]]) as u32;
                ra_chunk_sizes.push(sz);
            }
            break;
        }
        pos += slen;
    }

    let Some(chunk_len) = ra_chunk_len else {
        return Ok(None);
    };

    // Skip optional FNAME, FCOMMENT, FHCRC to find compressed data start offset.
    if (flg & FNAME) != 0 {
        skip_nul_string(file)?;
    }
    if (flg & FCOMMENT) != 0 {
        skip_nul_string(file)?;
    }
    if (flg & FHCRC) != 0 {
        let mut crc = [0u8; 2];
        file.read_exact(&mut crc)
            .map_err(|e| format!("truncated gzip FHCRC: {e}"))?;
    }

    let data_start = file
        .stream_position()
        .map_err(|e| format!("stream position failed: {e}"))?;
    let mut chunks = Vec::with_capacity(ra_chunk_sizes.len());
    let mut cur = data_start;
    for sz in ra_chunk_sizes {
        chunks.push((cur, sz));
        cur = cur
            .checked_add(u64::from(sz))
            .ok_or_else(|| "DictZip offset overflow".to_owned())?;
    }

    Ok(Some(DictZipMeta { chunk_len, chunks }))
}

fn skip_nul_string(file: &mut File) -> Result<(), String> {
    let mut b = [0u8; 1];
    loop {
        file.read_exact(&mut b)
            .map_err(|e| format!("truncated gzip header string: {e}"))?;
        if b[0] == 0 {
            return Ok(());
        }
    }
}

fn decode_entry_payload(headword: &str, data: &[u8], sametypesequence: &str) -> String {
    let mut fields: Vec<(u8, String)> = Vec::new();
    if !sametypesequence.is_empty() {
        let types = sametypesequence.as_bytes();
        let mut pos = 0usize;
        for (i, &ty) in types.iter().enumerate() {
            let is_last = i + 1 == types.len();
            let slice = if is_last {
                &data[pos..]
            } else if ty.is_ascii_lowercase() {
                let nul = data[pos..]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(data.len() - pos);
                let s = &data[pos..pos + nul];
                pos = (pos + nul + 1).min(data.len());
                s
            } else {
                // Uppercase types have a 4-byte big-endian length prefix.
                if pos + 4 > data.len() {
                    break;
                }
                let len = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let end = (pos + len).min(data.len());
                let s = &data[pos..end];
                pos = end;
                s
            };
            if matches!(ty, b'm' | b'l' | b'g' | b't' | b'x' | b'y' | b'k' | b'h') {
                fields.push((ty, String::from_utf8_lossy(slice).into_owned()));
            }
        }
    } else {
        let mut pos = 0usize;
        while pos < data.len() {
            let ty = data[pos];
            pos += 1;
            let slice = if ty.is_ascii_lowercase() {
                let nul = data[pos..]
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(data.len() - pos);
                let s = &data[pos..pos + nul];
                pos = (pos + nul + 1).min(data.len());
                s
            } else {
                if pos + 4 > data.len() {
                    break;
                }
                let len = u32::from_be_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                pos += 4;
                let end = (pos + len).min(data.len());
                let s = &data[pos..end];
                pos = end;
                s
            };
            if matches!(ty, b'm' | b'l' | b'g' | b't' | b'x' | b'y' | b'k' | b'h') {
                fields.push((ty, String::from_utf8_lossy(slice).into_owned()));
            }
        }
    }

    // If single HTML field ('h'), return it directly so MDX/HTML sanitizer + structured adapter handle it losslessly.
    if fields.len() == 1 && fields[0].0 == b'h' {
        return fields.remove(0).1;
    }

    // Otherwise synthesize a clean `GlossaryEntry` / `hy-fixture-v1` entry from text & phonetic fields.
    let mut phonetic: Option<String> = None;
    let mut def_lines: Vec<String> = Vec::new();
    let mut tr_lines: Vec<String> = Vec::new();
    for (ty, text) in fields {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if ty == b't' || ty == b'y' {
            phonetic.get_or_insert_with(|| trimmed.to_owned());
        } else {
            for line in trimmed.lines().map(str::trim).filter(|l| !l.is_empty()) {
                if contains_cjk(line) {
                    tr_lines.push(line.to_owned());
                } else {
                    def_lines.push(line.to_owned());
                }
            }
        }
    }

    let entry = crate::glossary::GlossaryEntry {
        headword: headword.to_owned(),
        phonetic,
        definition: (!def_lines.is_empty()).then(|| def_lines.join("\n")),
        translation: (!tr_lines.is_empty()).then(|| tr_lines.join("\n")),
        ..Default::default()
    };
    crate::glossary::format_entry_html(&entry)
}

fn contains_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        ('\u{4E00}'..='\u{9FFF}').contains(&c)
            || ('\u{3400}'..='\u{4DBF}').contains(&c)
            || ('\u{3000}'..='\u{303F}').contains(&c)
    })
}

/// Writes a valid StarDict `.ifo` + `.idx` + (`.dict` or DictZip RA `.dict.dz`) set.
/// Useful for tests and pack tooling.
pub fn write_stardict(
    dir: &Path,
    stem: &str,
    bookname: &str,
    sametypesequence: &str,
    entries: &[(&str, &str)],
    use_dictzip: bool,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut dict_raw = Vec::new();
    let mut idx_raw = Vec::new();
    for &(word, body) in entries {
        let offset = dict_raw.len() as u32;
        dict_raw.extend_from_slice(body.as_bytes());
        let size = body.len() as u32;
        idx_raw.extend_from_slice(word.as_bytes());
        idx_raw.push(0);
        idx_raw.extend_from_slice(&offset.to_be_bytes());
        idx_raw.extend_from_slice(&size.to_be_bytes());
    }

    let ifo_path = dir.join(format!("{stem}.ifo"));
    let idx_path = dir.join(format!("{stem}.idx"));
    let ifo_content = format!(
        "StarDict's dict ifo file\nversion=2.4.2\nwordcount={}\nidxfilesize={}\nbookname={bookname}\nsametypesequence={sametypesequence}\n",
        entries.len(),
        idx_raw.len(),
    );
    std::fs::write(&ifo_path, ifo_content).map_err(|e| e.to_string())?;
    std::fs::write(&idx_path, &idx_raw).map_err(|e| e.to_string())?;

    if use_dictzip {
        let dz_bytes = encode_dictzip(&dict_raw, 64)?;
        std::fs::write(dir.join(format!("{stem}.dict.dz")), dz_bytes).map_err(|e| e.to_string())?;
    } else {
        std::fs::write(dir.join(format!("{stem}.dict")), &dict_raw).map_err(|e| e.to_string())?;
    }
    Ok(ifo_path)
}

/// Encodes raw bytes into a valid RFC 1952 DictZip (`.dict.dz`) with `FEXTRA` `RA` chunks.
pub fn encode_dictzip(raw: &[u8], chunk_len: u16) -> Result<Vec<u8>, String> {
    use flate2::write::DeflateEncoder;
    use flate2::Compression;
    use std::io::Write;

    let chlen = (chunk_len as usize).max(16);
    let mut comp_chunks: Vec<Vec<u8>> = Vec::new();
    for slice in raw.chunks(chlen) {
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(slice).map_err(|e| e.to_string())?;
        // Flush with Z_SYNC_FLUSH equivalent by finishing raw deflate block per chunk
        let compressed = enc.finish().map_err(|e| e.to_string())?;
        comp_chunks.push(compressed);
    }

    let chcnt = comp_chunks.len() as u16;
    let ra_len = 6u16 + chcnt * 2;
    let xlen = 4u16 + ra_len;

    let mut out = Vec::new();
    // Standard 10-byte gzip header with FEXTRA (0x04)
    out.extend_from_slice(&[0x1f, 0x8b, 0x08, 0x04, 0, 0, 0, 0, 0, 3]);
    out.extend_from_slice(&xlen.to_le_bytes());
    out.extend_from_slice(b"RA");
    out.extend_from_slice(&ra_len.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // RA version 1
    out.extend_from_slice(&(chlen as u16).to_le_bytes());
    out.extend_from_slice(&chcnt.to_le_bytes());
    for c in &comp_chunks {
        let len = u16::try_from(c.len()).map_err(|_| "dictzip chunk overflow".to_owned())?;
        out.extend_from_slice(&len.to_le_bytes());
    }
    for c in &comp_chunks {
        out.extend_from_slice(c);
    }
    // Trailer placeholder (CRC32 + ISIZE)
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::structured::{self, StructuredStatus};

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hy-stardict-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_plain_and_dictzip_stardict_with_case_and_chunk_boundaries() {
        let d = tmpdir("dz");
        let entries = vec![
            (
                "algorithm",
                "n. a finite sequence of well-defined instructions\nn. 算法；演算法",
            ),
            (
                "ephemeral",
                "adj. lasting for a very short time\nadj. 短暂的；转瞬即逝的",
            ),
            (
                "run",
                "v. move at a speed faster than a walk\nv. 跑；奔跑；运转",
            ),
        ];

        // DictZip RA with 64-byte chunks forces entries to span multiple chunks.
        let ifo_dz = write_stardict(&d, "open_dz", "Open DictZip Test", "m", &entries, true).unwrap();
        let dict = StarDictDictionary::open(&ifo_dz).unwrap();
        assert_eq!(dict.info().bookname, "Open DictZip Test");
        assert_eq!(dict.entry_count(), 3);

        let hits = dict.lookup_exact("EPHEMERAL", MatchKind::Exact).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].headword, "ephemeral");
        let st = structured::extract(&hits[0].raw);
        assert_eq!(st.status, StructuredStatus::Structured);
        assert_eq!(st.groups[0].pos.as_deref(), Some("adjective"));
        assert_eq!(
            st.groups[0].senses[0].definition_zh.as_deref(),
            Some("短暂的；转瞬即逝的")
        );

        // Plain uncompressed .dict
        let ifo_plain = write_stardict(&d, "open_plain", "Plain Test", "m", &entries, false).unwrap();
        let plain = StarDictDictionary::open(&ifo_plain).unwrap();
        assert_eq!(plain.lookup_exact("run", MatchKind::Exact).unwrap().len(), 1);

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rejects_malformed_stardict_files() {
        let d = tmpdir("bad");
        let bad_ifo = d.join("bad.ifo");
        std::fs::write(&bad_ifo, "not a stardict header\n").unwrap();
        assert!(StarDictDictionary::open(&bad_ifo).is_err());

        // Valid .ifo missing .idx
        let missing_idx = d.join("missing.ifo");
        std::fs::write(
            &missing_idx,
            "StarDict's dict ifo file\nversion=2.4.2\nwordcount=1\nidxfilesize=10\nbookname=X\n",
        )
        .unwrap();
        assert!(StarDictDictionary::open(&missing_idx).is_err());

        // Corrupt .dict.dz
        let ifo = write_stardict(&d, "corrupt", "Corrupt", "m", &[("a", "alpha")], true).unwrap();
        std::fs::write(d.join("corrupt.dict.dz"), b"garbage bytes").unwrap();
        assert!(StarDictDictionary::open(&ifo).is_err());

        let _ = std::fs::remove_dir_all(&d);
    }
}
