use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

pub const VSD_TRAILER_STREAM: u32 = 0x14;
pub const VSD_COLORS: u32 = 0x16;
pub const VSD_FONTFACES: u32 = 0xd8;
pub const VSD_NAME_LIST2: u32 = 0x32;
pub const VSD_NAMEIDX: u32 = 0xc9;
pub const VSD_NAMEIDX123: u32 = 0x34;

const TRAILER_CHUNKS: [u32; 14] = [
    0x64, 0x65, 0x66, 0x69, 0x6a, 0x6b, 0x6f, 0x71, 0x92, 0xa9, 0xb4, 0xb6, 0xb9, 0xc7,
];

pub fn decompress(buf: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut off = 0;
    let n = buf.len();

    while off < n {
        let flag = buf[off];
        off += 1;
        if off > n.saturating_sub(1) {
            break;
        }

        for bit in 0..8 {
            if off >= n {
                break;
            }
            if (flag & (1 << bit)) != 0 {
                out.push(buf[off]);
                off += 1;
            } else {
                if off > n.saturating_sub(2) {
                    break;
                }
                let a1 = buf[off] as usize;
                let a2 = buf[off + 1] as usize;
                off += 2;

                let length = (a2 & 15) + 3;
                let mut ptr = ((a2 & 0xf0) << 4) | a1;
                if ptr > 4078 {
                    ptr -= 4078;
                } else {
                    ptr += 18;
                }

                let pos = out.len() as isize;
                let ptr_i = ptr as isize;
                let mut d = (pos - ptr_i) & 4095;
                if d == 0 {
                    d = 4096;
                }
                let src = pos - d;

                if src >= 0 && (length as isize) <= d {
                    let s = src as usize;
                    out.extend_from_within(s..s + length);
                } else {
                    for j in 0..length {
                        let k = src + (j as isize);
                        if k >= 0 && (k as usize) < out.len() {
                            let val = out[k as usize];
                            out.push(val);
                        } else {
                            out.push(0);
                        }
                    }
                }
            }
        }
    }

    out
}

#[derive(Debug, Clone, Copy)]
pub struct Pointer {
    pub ptr_type: u32,
    pub offset: usize,
    pub length: usize,
    pub format: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChunkKind {
    Stream,
    Blob,
    Chunk,
    End,
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub kind: ChunkKind,
    pub chunk_type: u32,
    pub id: u32,
    pub level: usize,
    pub data: Vec<u8>,
    pub list: u32,
    pub trailer: usize,
    pub fmt: u16,
}

pub struct VsdReader {
    doc: Vec<u8>,
    pub version: u8,
    pub records: Vec<Chunk>,
    visited: HashSet<usize>,
}

impl VsdReader {
    pub fn new<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let f = File::open(path)?;
        let mut comp = cfb::CompoundFile::open(f)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        let mut stream = comp
            .open_stream("/VisioDocument")
            .map_err(|e| io::Error::new(io::ErrorKind::NotFound, e))?;
        let mut doc = Vec::new();
        stream.read_to_end(&mut doc)?;

        if doc.len() < 0x20 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "VisioDocument stream too short",
            ));
        }

        let version = doc[0x1a];
        if version < 11 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Unsupported binary Visio version {version} (only v11 Visio 2003-2010 supported)"),
            ));
        }

        Ok(Self {
            doc,
            version,
            records: Vec::new(),
            visited: HashSet::new(),
        })
    }

    fn read_ptr(&self, data: &[u8], pos: usize) -> Option<(Pointer, usize)> {
        if pos + 18 > data.len() {
            return None;
        }
        let t = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
        // skip 4 bytes
        let o = u32::from_le_bytes(data[pos + 8..pos + 12].try_into().unwrap()) as usize;
        let l = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap()) as usize;
        let f = u16::from_le_bytes(data[pos + 16..pos + 18].try_into().unwrap());
        Some((
            Pointer {
                ptr_type: t,
                offset: o,
                length: l,
                format: f,
            },
            pos + 18,
        ))
    }

    fn stream_bytes(&self, ptr: &Pointer) -> Vec<u8> {
        if ptr.offset >= self.doc.len() {
            return Vec::new();
        }
        let end = (ptr.offset + ptr.length).min(self.doc.len());
        let raw = &self.doc[ptr.offset..end];
        if (ptr.format & 2) != 0 {
            decompress(raw)
        } else {
            raw.to_vec()
        }
    }

    pub fn parse(&mut self) -> &[Chunk] {
        if let Some((trailer, _)) = self.read_ptr(&self.doc, 0x24) {
            let data = self.stream_bytes(&trailer);
            let shift = if (trailer.format & 2) != 0 { 4 } else { 0 };
            self.handle_streams(&data, shift, 0);
        }
        &self.records
    }

    fn handle_streams(&mut self, data: &[u8], shift: usize, level: usize) {
        let mut ptrs: BTreeMap<usize, Pointer> = BTreeMap::new();
        let mut order: Vec<usize> = Vec::new();
        let mut names: BTreeMap<usize, Pointer> = BTreeMap::new();
        let mut nameidx: BTreeMap<usize, Pointer> = BTreeMap::new();
        let mut fonts: BTreeMap<usize, Pointer> = BTreeMap::new();

        if shift + 4 <= data.len() {
            let off = u32::from_le_bytes(data[shift..shift + 4].try_into().unwrap()) as usize;
            let mut pos = off + shift;
            if pos >= 4 {
                pos -= 4;
            }
            if pos + 8 <= data.len() {
                let list_size = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                let count = i32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
                pos += 12;

                if count > 0 {
                    for i in 0..(count as usize) {
                        if let Some((p, next_pos)) = self.read_ptr(data, pos) {
                            pos = next_pos;
                            if p.ptr_type == 0 {
                                continue;
                            }
                            match p.ptr_type {
                                VSD_FONTFACES => {
                                    fonts.insert(i, p);
                                }
                                VSD_NAME_LIST2 => {
                                    names.insert(i, p);
                                }
                                VSD_NAMEIDX | VSD_NAMEIDX123 => {
                                    nameidx.insert(i, p);
                                }
                                _ => {
                                    ptrs.insert(i, p);
                                }
                            }
                        } else {
                            break;
                        }
                    }
                }

                if list_size > 1 && pos + list_size * 4 <= data.len() {
                    for _ in 0..list_size {
                        let ord = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()) as usize;
                        pos += 4;
                        order.push(ord);
                    }
                }
            }
        }

        for p in names.values() {
            self.handle_stream(*p, p.ptr_type, level + 1);
        }
        for p in nameidx.values() {
            self.handle_stream(*p, p.ptr_type, level + 1);
        }
        for p in fonts.values() {
            self.handle_stream(*p, p.ptr_type, level + 1);
        }
        for j in order {
            if let Some(p) = ptrs.remove(&j) {
                self.handle_stream(p, j as u32, level + 1);
            }
        }
        for (i, p) in ptrs {
            self.handle_stream(p, i as u32, level + 1);
        }
    }

    fn handle_stream(&mut self, ptr: Pointer, idx: u32, level: usize) {
        let compressed = (ptr.format & 2) != 0;
        let data = self.stream_bytes(&ptr);
        let shift = if compressed { 4 } else { 0 };

        self.records.push(Chunk {
            kind: ChunkKind::Stream,
            chunk_type: ptr.ptr_type,
            id: idx,
            level,
            data: Vec::new(),
            list: 0,
            trailer: 0,
            fmt: ptr.format,
        });

        let hi = ptr.format >> 4;
        if matches!(hi, 0x4 | 0x5 | 0x0) {
            let blob_data = if shift < data.len() {
                data[shift..].to_vec()
            } else {
                Vec::new()
            };
            self.records.push(Chunk {
                kind: ChunkKind::Blob,
                chunk_type: ptr.ptr_type,
                id: idx,
                level: level + 1,
                data: blob_data,
                list: 0,
                trailer: 0,
                fmt: 0,
            });

            if hi == 0x5 && ptr.ptr_type != VSD_COLORS {
                if !self.visited.contains(&ptr.offset) {
                    self.visited.insert(ptr.offset);
                    self.handle_streams(&data, shift, level + 1);
                }
            }
        } else if matches!(hi, 0xd | 0xc | 0x8) {
            self.handle_chunks(&data, level + 1);
        }

        self.records.push(Chunk {
            kind: ChunkKind::End,
            chunk_type: ptr.ptr_type,
            id: idx,
            level,
            data: Vec::new(),
            list: 0,
            trailer: 0,
            fmt: 0,
        });
    }

    fn handle_chunks(&mut self, data: &[u8], level: usize) {
        let mut pos = 0;
        let n = data.len();

        while pos < n {
            while pos < n && data[pos] == 0 {
                pos += 1;
            }
            if pos >= n || pos + 19 > n {
                return;
            }

            let ctype = u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap());
            let cid = u32::from_le_bytes(data[pos + 4..pos + 8].try_into().unwrap());
            let clist = u32::from_le_bytes(data[pos + 8..pos + 12].try_into().unwrap());
            let dlen = u32::from_le_bytes(data[pos + 12..pos + 16].try_into().unwrap()) as usize;
            let clevel = u16::from_le_bytes(data[pos + 16..pos + 18].try_into().unwrap()) as usize;
            let unknown = data[pos + 18];
            pos += 19;

            let mut trailer = 0;
            if clist != 0 || matches!(ctype, 0x71 | 0x70 | 0x6b | 0x6a | 0x69 | 0x66 | 0x65 | 0x2c) {
                trailer += 8;
            }
            if clist != 0
                || (clevel == 2 && unknown == 0x55)
                || (clevel == 2 && unknown == 0x54 && ctype == 0xaa)
                || (clevel == 3 && unknown != 0x50 && unknown != 0x54)
            {
                trailer += 4;
            }
            if TRAILER_CHUNKS.contains(&ctype) && trailer != 12 && trailer != 4 {
                trailer += 4;
            }
            if matches!(ctype, 0x1f | 0xc9 | 0x2d | 0xd1) {
                trailer = 0;
            }

            let body_end = (pos + dlen).min(n);
            let body = data[pos..body_end].to_vec();

            self.records.push(Chunk {
                kind: ChunkKind::Chunk,
                chunk_type: ctype,
                id: cid,
                level: clevel + level,
                data: body,
                list: clist,
                trailer,
                fmt: 0,
            });

            pos += dlen + trailer;
        }
    }
}
