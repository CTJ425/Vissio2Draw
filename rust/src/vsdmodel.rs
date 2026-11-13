use std::collections::HashMap;
use std::path::Path;

use crate::model::*;
use crate::vsdbin::{Chunk, ChunkKind, VsdReader};

pub const MINUS_ONE: u32 = 0xffffffff;

pub struct BufferReader<'a> {
    d: &'a [u8],
    p: usize,
}

impl<'a> BufferReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { d: data, p: 0 }
    }

    pub fn skip(&mut self, n: usize) {
        self.p = (self.p + n).min(self.d.len());
    }

    pub fn left(&self) -> usize {
        self.d.len().saturating_sub(self.p)
    }

    pub fn u8(&mut self) -> u8 {
        if self.p < self.d.len() {
            let v = self.d[self.p];
            self.p += 1;
            v
        } else {
            0
        }
    }

    pub fn u16(&mut self) -> u16 {
        if self.p + 2 <= self.d.len() {
            let v = u16::from_le_bytes(self.d[self.p..self.p + 2].try_into().unwrap());
            self.p += 2;
            v
        } else {
            self.p = self.d.len();
            0
        }
    }

    pub fn u32(&mut self) -> u32 {
        if self.p + 4 <= self.d.len() {
            let v = u32::from_le_bytes(self.d[self.p..self.p + 4].try_into().unwrap());
            self.p += 4;
            v
        } else {
            self.p = self.d.len();
            0
        }
    }

    pub fn f64(&mut self) -> f64 {
        if self.p + 8 <= self.d.len() {
            let v = f64::from_le_bytes(self.d[self.p..self.p + 8].try_into().unwrap());
            self.p += 8;
            v
        } else {
            self.p = self.d.len();
            0.0
        }
    }

    pub fn ud(&mut self) -> f64 {
        self.skip(1);
        self.f64()
    }
}

fn decode_utf16(b: &[u8]) -> String {
    let mut u16_buf = Vec::new();
    for i in (0..b.len().saturating_sub(1)).step_by(2) {
        let val = u16::from_le_bytes([b[i], b[i + 1]]);
        if val == 0 {
            break;
        }
        u16_buf.push(val);
    }
    String::from_utf16_lossy(&u16_buf)
}

fn read_color(rd: &mut BufferReader) -> (u8, u8, u8, u8) {
    (rd.u8(), rd.u8(), rd.u8(), rd.u8())
}

fn parse_order_list(data: &[u8]) -> Option<Vec<u32>> {
    if data.len() < 8 {
        return None;
    }
    let sub = u32::from_le_bytes(data[0..4].try_into().unwrap()) as usize;
    let cl = u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize;

    if sub > data.len() || 8 + sub + cl > data.len() + 4 {
        return None;
    }

    let n = cl.min(data.len().saturating_sub(8 + sub)) / 4;
    if n == 0 {
        return None;
    }

    let mut out = Vec::with_capacity(n);
    let start = 8 + sub;
    for i in 0..n {
        let pos = start + i * 4;
        if pos + 4 <= data.len() {
            out.push(u32::from_le_bytes(data[pos..pos + 4].try_into().unwrap()));
        }
    }
    Some(out)
}

pub struct Builder {
    pub doc: Document,
    names: HashMap<u32, String>,
    names_by_level: HashMap<usize, HashMap<u32, String>>,
    fonts: HashMap<u32, String>,
    colours: Vec<(u8, u8, u8, u8)>,
    in_styles: bool,
    master: Option<Master>,
    shape: Option<Shape>,
    style: Option<Style>,
    obj_level: usize,
    geom: Option<Geom>,
    page_ids: HashMap<u32, u32>,
    page_order: Option<Vec<u32>>,
    stream_shape_id: u32,
}

impl Default for Builder {
    fn default() -> Self {
        Self::new()
    }
}

impl Builder {
    pub fn new() -> Self {
        Self {
            doc: Document::new(),
            names: HashMap::new(),
            names_by_level: HashMap::new(),
            fonts: HashMap::new(),
            colours: Vec::new(),
            in_styles: false,
            master: None,
            shape: None,
            style: None,
            obj_level: 0,
            geom: None,
            page_ids: HashMap::new(),
            page_order: None,
            stream_shape_id: MINUS_ONE,
        }
    }

    fn from_index(&self, idx: usize) -> (u8, u8, u8, u8) {
        if idx < self.colours.len() {
            self.colours[idx]
        } else {
            (0, 0, 0, 0)
        }
    }

    fn level_change(&mut self, level: usize) {
        if (self.shape.is_some() || self.style.is_some()) && level <= self.obj_level {
            self.close_obj();
        }
    }

    fn close_obj(&mut self) {
        if let Some(mut s) = self.shape.take() {
            if let Some(geom) = self.geom.take() {
                s.geoms.push(geom);
            }
            if let Some(ref ord) = s.internal_order {
                let mut child_order = Vec::new();
                for e in ord {
                    if let Some(&sid) = s.internal_ids.get(e) {
                        child_order.push(sid);
                    }
                }
                s.child_order = Some(child_order);
            }
            if let Some(ref mut m) = self.master {
                m.insert_shape(s);
            }
        } else if let Some(st) = self.style.take() {
            self.doc.styles.insert(st.id, st);
        }
        self.geom = None;
    }

    pub fn run(mut self, records: &[Chunk]) -> Document {
        for r in records {
            self.level_change(r.level);
            match r.kind {
                ChunkKind::Stream => self.on_stream(r),
                ChunkKind::End => self.on_end(r),
                ChunkKind::Chunk | ChunkKind::Blob => self.on_chunk(r),
            }
        }
        self.close_obj();
        self.doc
    }

    fn on_stream(&mut self, r: &Chunk) {
        if matches!(r.chunk_type, 0x47 | 0x48 | 0x4e) {
            self.stream_shape_id = r.id;
        }
        if r.chunk_type == 0x1a {
            self.in_styles = true;
        } else if r.chunk_type == 0x1e {
            let mut name = self
                .names_by_level
                .get(&(r.level + 1))
                .and_then(|d| d.get(&r.id))
                .cloned()
                .unwrap_or_default();

            if name.is_empty() {
                for d in self.names_by_level.values() {
                    if let Some(n) = d.get(&r.id) {
                        name = n.clone();
                        break;
                    }
                }
            }

            self.master = Some(Master::new(r.id, name));
            self.page_ids.clear();
            self.page_order = None;
        }
    }

    fn on_end(&mut self, r: &Chunk) {
        if r.chunk_type == 0x1a {
            self.in_styles = false;
        } else if r.chunk_type == 0x1e {
            self.close_obj();
            if let Some(mut m) = self.master.take() {
                if let Some(ref po) = self.page_order {
                    let mut order = Vec::new();
                    for e in po {
                        if let Some(&sid) = self.page_ids.get(e) {
                            order.push(sid);
                        }
                    }
                    m.order = Some(order);
                }
                m.build_tree();
                self.doc.masters.push(m);
            }
        }
    }

    fn on_chunk(&mut self, r: &Chunk) {
        let t = r.chunk_type;
        let d = &r.data;

        if t == 0x33 {
            // NAME2
            if d.len() > 4 {
                self.names.insert(r.id, decode_utf16(&d[4..]));
            }
            return;
        }

        if t == 0xc9 {
            // NAMEIDX
            let mut rd = BufferReader::new(d);
            let mut cnt = rd.u32() as usize;
            cnt = cnt.min(rd.left() / 13);
            let mut m = HashMap::new();
            for _ in 0..cnt {
                let nid = rd.u32();
                rd.u32();
                let eid = rd.u32();
                rd.skip(1);
                if let Some(name) = self.names.get(&nid) {
                    m.insert(eid, name.clone());
                }
            }
            self.names_by_level.insert(r.level, m);
            return;
        }

        if t == 0x34 {
            // NAMEIDX123
            let mut m = HashMap::new();
            let mut i = 0;
            while i + 8 <= d.len() {
                let nid = u32::from_le_bytes(d[i..i + 4].try_into().unwrap());
                let eid = u32::from_le_bytes(d[i + 4..i + 8].try_into().unwrap());
                if let Some(name) = self.names.get(&nid) {
                    m.insert(eid, name.clone());
                }
                i += 8;
            }
            self.names_by_level.insert(r.level, m);
            return;
        }

        if t == 0xd7 {
            // FONTFACE
            if d.len() >= 68 {
                self.fonts.insert(r.id, decode_utf16(&d[4..68]));
            }
            return;
        }

        if t == 0x16 {
            // Colours
            let mut rd = BufferReader::new(d);
            rd.skip(2);
            let n = rd.u8() as usize;
            rd.skip(1);
            let mut cols = Vec::with_capacity(n);
            for _ in 0..n {
                if rd.left() >= 4 {
                    cols.push(read_color(&mut rd));
                }
            }
            self.colours = cols;
            return;
        }

        if matches!(t, 0x47 | 0x48 | 0x4e) {
            if self.master.is_none() || self.in_styles {
                return;
            }
            self.close_obj();

            let mut rd = BufferReader::new(d);
            let mut sid = r.id;
            if sid == MINUS_ONE {
                sid = self.stream_shape_id;
            }
            self.stream_shape_id = MINUS_ONE;

            let mut s = Shape::new(sid);
            s.shape_type = match t {
                0x47 => "Group".to_string(),
                0x48 => "Shape".to_string(),
                _ => "Foreign".to_string(),
            };

            if rd.left() >= 46 {
                rd.skip(10);
                s.parent = rd.u32();
                rd.skip(4);
                let mp = rd.u32();
                rd.skip(4);
                let ms = rd.u32();
                rd.skip(4);
                let fs = rd.u32();
                rd.skip(4);
                let ls = rd.u32();
                rd.skip(4);
                let ts = rd.u32();

                s.fill_style = if fs == MINUS_ONE { None } else { Some(fs) };
                s.line_style = if ls == MINUS_ONE { None } else { Some(ls) };
                s.text_style = if ts == MINUS_ONE { None } else { Some(ts) };
                if mp != MINUS_ONE {
                    s.master_ref = Some((mp, ms));
                }
            }

            if s.parent == MINUS_ONE {
                s.parent = 0;
            }

            self.shape = Some(s);
            self.obj_level = r.level;
            return;
        }

        if t == 0x4a {
            // Style Sheet
            if !self.in_styles {
                return;
            }
            self.close_obj();

            let mut rd = BufferReader::new(d);
            let mut st = Style::new(r.id);
            if rd.left() >= 0x22 + 20 {
                rd.skip(0x22);
                let lp = rd.u32();
                rd.skip(4);
                let fp = rd.u32();
                rd.skip(4);
                let tp = rd.u32();
                st.line_parent = if lp == MINUS_ONE { None } else { Some(lp) };
                st.fill_parent = if fp == MINUS_ONE { None } else { Some(fp) };
                st.text_parent = if tp == MINUS_ONE { None } else { Some(tp) };
            }

            self.style = Some(st);
            self.obj_level = r.level;
            return;
        }

        if t == 0x46 {
            // Page sheet
            self.close_obj();
            return;
        }

        // Handle shape list & shape id
        if t == 0x65 {
            let order = if r.trailer > 0 || r.kind == ChunkKind::Blob {
                parse_order_list(d)
            } else {
                None
            };
            if let Some(ref mut s) = self.shape {
                s.internal_order = order;
            } else if self.master.is_some() && self.shape.is_none() && self.style.is_none() {
                self.page_order = order;
            }
            return;
        }

        if t == 0x83 {
            if d.len() >= 4 {
                let sid = u32::from_le_bytes(d[0..4].try_into().unwrap());
                if let Some(ref mut s) = self.shape {
                    s.internal_ids.insert(r.id, sid);
                } else if self.master.is_some() && self.shape.is_none() && self.style.is_none() {
                    self.page_ids.insert(r.id, sid);
                }
            }
            return;
        }

        // If no current object, nothing more to do
        if self.shape.is_none() && self.style.is_none() {
            return;
        }

        let mut rd = BufferReader::new(d);

        if t == 0x85 {
            // Line
            if rd.left() >= 24 {
                let w = rd.ud();
                rd.skip(1);
                let c = read_color(&mut rd);
                let pat = rd.u8() as u32;
                rd.skip(1);
                let rounding = rd.f64();
                rd.skip(1);
                let sm = rd.u8();
                let em = rd.u8();
                let cap = rd.u8();

                let ls = LineStyle {
                    width: w,
                    color: (c.0, c.1, c.2),
                    alpha: 1.0 - (c.3 as f64) / 255.0,
                    pattern: pat,
                    rounding,
                    begin: sm,
                    end: em,
                    cap,
                };
                if let Some(ref mut s) = self.shape {
                    s.line = Some(ls);
                } else if let Some(ref mut st) = self.style {
                    st.line = Some(ls);
                }
            }
            return;
        }

        if t == 0x86 {
            // Fill & shadow
            let fgi = rd.u8() as usize;
            let mut fg = read_color(&mut rd);
            let bgi = rd.u8() as usize;
            let mut bg = read_color(&mut rd);
            if fg == (0, 0, 0, 0) && bg == (0, 0, 0, 0) {
                fg = self.from_index(fgi);
                bg = self.from_index(bgi);
            }
            let pat = rd.u8() as u32;
            let _shi = rd.u8();
            let _sh = read_color(&mut rd);
            rd.u8();
            rd.skip(4);
            let shpat = rd.u8();

            let fs = FillStyle {
                fg: (fg.0, fg.1, fg.2),
                fg_alpha: 1.0 - (fg.3 as f64) / 255.0,
                bg: (bg.0, bg.1, bg.2),
                bg_alpha: 1.0 - (bg.3 as f64) / 255.0,
                pattern: pat,
                shadow: shpat,
            };
            if let Some(ref mut s) = self.shape {
                s.fill = Some(fs);
            } else if let Some(ref mut st) = self.style {
                st.fill = Some(fs);
            }
            return;
        }

        if t == 0x87 {
            // Text block
            let lm = rd.ud();
            let rm = rd.ud();
            let tm = rd.ud();
            let bm = rd.ud();
            let va = rd.u8();

            let tb = TextBlock {
                left: lm,
                right: rm,
                top: tm,
                bottom: bm,
                valign: va,
            };
            if let Some(ref mut s) = self.shape {
                s.textblock = Some(tb);
            } else if let Some(ref mut st) = self.style {
                st.textblock = Some(tb);
            }
            return;
        }

        if t == 0x94 {
            // Char IX
            if rd.left() >= 22 {
                let cnt = rd.u32();
                let fid = rd.u16() as u32;
                rd.skip(1);
                let c = read_color(&mut rd);
                let m1 = rd.u8();
                let _m2 = rd.u8();
                let _m3 = rd.u8();
                rd.u16();
                rd.skip(2);
                let size = rd.f64();

                let ch = CharStyle {
                    count: cnt,
                    font: self.fonts.get(&fid).cloned().unwrap_or_default(),
                    color: (c.0, c.1, c.2),
                    alpha: 1.0 - (c.3 as f64) / 255.0,
                    size,
                    bold: (m1 & 1) != 0,
                    italic: (m1 & 2) != 0,
                    underline: (m1 & 4) != 0,
                };
                if let Some(ref mut st) = self.style {
                    if st.char.is_none() {
                        st.char = Some(ch);
                    }
                } else if let Some(ref mut s) = self.shape {
                    s.chars.push(ch);
                }
            }
            return;
        }

        if t == 0x95 {
            // Para IX
            let cnt = rd.u32();
            for _ in 0..6 {
                rd.ud();
            }
            let align = rd.u8();

            let p = ParaStyle { count: cnt, align };
            if let Some(ref mut st) = self.style {
                if st.para.is_none() {
                    st.para = Some(p);
                }
            } else if let Some(ref mut s) = self.shape {
                s.paras.push(p);
            }
            return;
        }

        // Shape specific chunks below
        if self.shape.is_none() {
            return;
        }

        let s = self.shape.as_mut().unwrap();

        if t == 0x9b {
            // XForm
            s.pinx = rd.ud();
            s.piny = rd.ud();
            s.width = rd.ud();
            s.height = rd.ud();
            s.locx = rd.ud();
            s.locy = rd.ud();
            s.angle = rd.ud();
            s.flipx = rd.u8() != 0;
            s.flipy = rd.u8() != 0;
        } else if t == 0x9d {
            // XForm1D
            s.xform1d = Some([rd.ud(), rd.ud(), rd.ud(), rd.ud()]);
        } else if t == 0x9c {
            // TxtXForm
            let v = [rd.ud(), rd.ud(), rd.ud(), rd.ud(), rd.ud(), rd.ud(), rd.ud()];
            s.txtxform = Some(TxtXForm {
                pinx: v[0],
                piny: v[1],
                width: v[2],
                height: v[3],
                locx: v[4],
                locy: v[5],
                angle: v[6],
            });
        } else if t == 0x0e {
            // Text
            if d.len() > 8 {
                s.text = decode_utf16(&d[8..]);
            }
        } else if t == 0xa4 {
            // HideText
            if !d.is_empty() {
                s.hide_text = (d[0] & 0x20) != 0;
            }
        } else if t == 0x98 {
            // Foreign data properties
            let ox = rd.ud();
            let oy = rd.ud();
            let w = rd.ud();
            let h = rd.ud();
            let ftype = rd.u16();
            let _fmode = rd.u16();
            rd.skip(9);
            let fformat = if rd.left() >= 4 { rd.u32() } else { 0 };

            if let Some(ref mut f) = s.foreign {
                f.offx = ox;
                f.offy = oy;
                f.w = w;
                f.h = h;
                f.ftype = ftype;
                f.fformat = fformat;
            } else {
                s.foreign = Some(Foreign {
                    data: Vec::new(),
                    offx: ox,
                    offy: oy,
                    w,
                    h,
                    ftype,
                    fformat,
                    ole: Vec::new(),
                });
            }
        } else if t == 0x0c {
            // Foreign raw data
            if let Some(ref mut f) = s.foreign {
                f.data = d.to_vec();
            } else {
                s.foreign = Some(Foreign {
                    data: d.to_vec(),
                    offx: 0.0,
                    offy: 0.0,
                    w: s.width,
                    h: s.height,
                    ftype: 0,
                    fformat: 0,
                    ole: Vec::new(),
                });
            }
        } else if t == 0x1f {
            // OLE data
            if let Some(ref mut f) = s.foreign {
                f.ole.extend_from_slice(d);
            }
        } else if t == 0x6c {
            // Geometry list
            if let Some(geom) = self.geom.take() {
                s.geoms.push(geom);
            }
            let mut g = Geom::default();
            if r.trailer > 0 || r.kind == ChunkKind::Blob {
                g.order = parse_order_list(d);
            }
            self.geom = Some(g);
        } else if t == 0x89 {
            // Geometry flags
            if self.geom.is_none() {
                self.geom = Some(Geom::default());
            }
            let fl = if !d.is_empty() { d[0] } else { 0 };
            if let Some(ref mut g) = self.geom {
                g.no_fill = (fl & 1) != 0;
                g.no_line = (fl & 2) != 0;
                g.no_show = (fl & 4) != 0;
            }
        } else if t == 0xd1 {
            // Shape data (Polyline / NURBS)
            let dt = rd.u8();
            rd.skip(15);
            if dt == 0x80 {
                let xt = rd.u8();
                let yt = rd.u8();
                let n = (rd.u32() as usize).min(rd.left() / 16);
                let mut pts = Vec::with_capacity(n);
                for _ in 0..n {
                    pts.push((rd.f64(), rd.f64()));
                }
                s.shape_data.insert(r.id, ShapeData::Poly { xt, yt, pts });
            } else if dt == 0x82 {
                let lk = rd.f64();
                let deg = rd.u16();
                let xt = rd.u8();
                let yt = rd.u8();
                let n = (rd.u32() as usize).min(rd.left() / 32);
                let mut pts = Vec::with_capacity(n);
                let mut knots = Vec::with_capacity(n);
                let mut weights = Vec::with_capacity(n);
                for _ in 0..n {
                    pts.push((rd.f64(), rd.f64()));
                    knots.push(rd.f64());
                    weights.push(rd.f64());
                }
                s.shape_data.insert(
                    r.id,
                    ShapeData::Nurbs {
                        xt,
                        yt,
                        deg,
                        last_knot: lk,
                        pts,
                        knots,
                        weights,
                    },
                );
            }
        } else if matches!(
            t,
            0x8a | 0x8b | 0x8c | 0x8f | 0x90 | 0xc1 | 0xc3 | 0xa5 | 0xa6
        ) {
            if self.geom.is_none() {
                self.geom = Some(Geom::default());
            }
            if let Some(row) = self.geom_row(t, &mut rd) {
                if let Some(ref mut g) = self.geom {
                    g.rows.push((r.id, row));
                }
            }
        }
    }

    fn geom_row(&mut self, t: u32, rd: &mut BufferReader) -> Option<GeomRow> {
        match t {
            0x8a => Some(GeomRow::M(rd.ud(), rd.ud())),
            0x8b => Some(GeomRow::L(rd.ud(), rd.ud())),
            0x8c => Some(GeomRow::A(rd.ud(), rd.ud(), rd.ud())),
            0x8f => Some(GeomRow::E(
                rd.ud(),
                rd.ud(),
                rd.ud(),
                rd.ud(),
                rd.ud(),
                rd.ud(),
            )),
            0x90 => Some(GeomRow::EA(
                rd.ud(),
                rd.ud(),
                rd.ud(),
                rd.ud(),
                rd.ud(),
                rd.ud(),
            )),
            0xa5 => Some(GeomRow::SS(rd.ud(), rd.ud())),
            0xa6 => Some(GeomRow::SK(rd.ud(), rd.ud())),
            0xc1 => self.parse_polyline(rd),
            0xc3 => self.parse_nurbs(rd),
            _ => None,
        }
    }

    fn parse_polyline(&mut self, rd: &mut BufferReader) -> Option<GeomRow> {
        let x = rd.ud();
        let y = rd.ud();
        rd.skip(1);
        let use_type = rd.u8();
        if use_type == 0x8b {
            rd.skip(3);
            let did = rd.u32();
            return Some(GeomRow::PREF(x, y, did));
        }

        rd.skip(9);
        let mut consumed = 0x30;
        let mut cell = 0;
        let mut length = 0;
        let n = rd.d.len();

        while cell != 2 && rd.p < n && n.saturating_sub(consumed) > 4 {
            let start = rd.p;
            length = rd.u32() as usize;
            if length == 0 {
                break;
            }
            rd.skip(1);
            cell = rd.u8();
            if cell < 2 {
                rd.skip(length.saturating_sub(6));
            }
            consumed += rd.p.saturating_sub(start);
        }

        if cell != 2 || rd.p >= n {
            return Some(GeomRow::L(x, y));
        }

        let start = rd.p.saturating_sub(6);
        rd.skip(1);
        let xt = (rd.u16() & 0xff) as u8;
        rd.skip(1);
        let yt = (rd.u16() & 0xff) as u8;
        let mut flag = rd.u8();
        let mut pts = Vec::new();

        while flag != 0x81 && rd.p.saturating_sub(start) < length {
            let px = if flag == 0x20 {
                rd.f64()
            } else {
                rd.u16() as f64
            };
            let vt = rd.u8();
            let py = if vt == 0x20 {
                rd.f64()
            } else {
                rd.u16() as f64
            };
            pts.push((px, py));
            flag = rd.u8();
        }

        Some(GeomRow::P(x, y, xt, yt, pts))
    }

    fn parse_nurbs(&mut self, rd: &mut BufferReader) -> Option<GeomRow> {
        let x = rd.ud();
        let y = rd.ud();
        let knot = rd.f64();
        let weight = rd.f64();
        let knot_prev = rd.f64();
        let weight_prev = rd.f64();
        rd.skip(1);
        let use_type = rd.u8();

        if use_type == 0x8a {
            rd.skip(3);
            let did = rd.u32();
            return Some(GeomRow::NREF(x, y, knot, knot_prev, weight, weight_prev, did));
        }

        rd.skip(9);
        let mut consumed = 0x50;
        let mut cell = 0;
        let mut length = 0;
        let n = rd.d.len();

        while cell != 6 && rd.p < n && n.saturating_sub(consumed) > 4 {
            let start = rd.p;
            length = rd.u32() as usize;
            rd.skip(1);
            cell = rd.u8();
            if cell < 6 {
                rd.skip(length.saturating_sub(6));
            }
            consumed += rd.p.saturating_sub(start);
        }

        if cell != 6 || rd.p >= n {
            return Some(GeomRow::L(x, y));
        }

        let start = rd.p;
        let ptype = rd.u8();
        let (last, deg, xt, yt, mut reps);

        if ptype == 0x8a {
            last = rd.f64();
            deg = rd.u16();
            xt = rd.u8();
            yt = rd.u8();
            reps = rd.u32() as usize;
        } else {
            last = if ptype == 0x20 {
                rd.f64()
            } else {
                rd.u16() as f64
            };
            rd.skip(1);
            deg = rd.u16();
            rd.skip(1);
            xt = (rd.u16() & 0xff) as u8;
            rd.skip(1);
            yt = (rd.u16() & 0xff) as u8;
            reps = 0;
        }

        let mut pts = Vec::new();
        let mut knots = vec![knot_prev];
        let mut weights = vec![weight_prev];
        let mut flag = if ptype == 0x8a { 0 } else { rd.u8() };

        while (if ptype == 0x8a { reps > 0 } else { flag != 0x81 })
            && rd.p.saturating_sub(start) < length
        {
            if ptype == 0x8a {
                let cx = rd.f64();
                let cy = rd.f64();
                let k = rd.f64();
                let w = rd.f64();
                pts.push((cx, cy));
                knots.push(k);
                weights.push(w);
                reps = reps.saturating_sub(1);
            } else {
                let cx = if flag == 0x20 {
                    rd.f64()
                } else {
                    rd.u16() as f64
                };
                let vt1 = rd.u8();
                let cy = if vt1 == 0x20 {
                    rd.f64()
                } else {
                    rd.u16() as f64
                };
                let vt2 = rd.u8();
                let k = if vt2 == 0x20 {
                    rd.f64()
                } else if vt2 == 0x62 {
                    rd.u16() as f64
                } else {
                    0.0
                };
                let vt3 = rd.u8();
                let w = if vt3 == 0x20 {
                    rd.f64()
                } else if vt3 == 0x62 {
                    rd.u16() as f64
                } else {
                    0.0
                };
                pts.push((cx, cy));
                knots.push(k);
                weights.push(w);
                flag = rd.u8();
            }
        }

        knots.push(knot);
        knots.push(last);
        weights.push(weight);

        Some(GeomRow::N(x, y, xt, yt, deg, pts, knots, weights))
    }
}

pub fn load_vsd<P: AsRef<Path>>(path: P) -> std::io::Result<Document> {
    let mut reader = VsdReader::new(&path)?;
    let recs = reader.parse().to_vec();
    let mut doc = Builder::new().run(&recs);
    doc.source = path.as_ref().to_string_lossy().to_string();
    resolve_refs(&mut doc);
    Ok(doc)
}

fn resolve_refs(doc: &mut Document) {
    for m in &mut doc.masters {
        for s in m.shapes.values_mut() {
            for g in &mut s.geoms {
                let mut new_rows = Vec::with_capacity(g.rows.len());
                for (rid, row) in g.rows.drain(..) {
                    let resolved = match row {
                        GeomRow::PREF(x, y, did) => {
                            if let Some(ShapeData::Poly { xt, yt, pts }) = s.shape_data.get(&did) {
                                GeomRow::P(x, y, *xt, *yt, pts.clone())
                            } else {
                                GeomRow::L(x, y)
                            }
                        }
                        GeomRow::NREF(x, y, knot, kprev, w, wprev, did) => {
                            if let Some(ShapeData::Nurbs {
                                xt,
                                yt,
                                deg,
                                last_knot,
                                pts,
                                knots,
                                weights,
                            }) = s.shape_data.get(&did)
                            {
                                let mut all_knots = Vec::with_capacity(knots.len() + 3);
                                all_knots.push(kprev);
                                all_knots.extend_from_slice(knots);
                                all_knots.push(knot);
                                all_knots.push(*last_knot);

                                let mut all_weights = Vec::with_capacity(weights.len() + 2);
                                all_weights.push(wprev);
                                all_weights.extend_from_slice(weights);
                                all_weights.push(w);

                                GeomRow::N(x, y, *xt, *yt, *deg, pts.clone(), all_knots, all_weights)
                            } else {
                                GeomRow::L(x, y)
                            }
                        }
                        other => other,
                    };
                    new_rows.push((rid, resolved));
                }
                g.rows = new_rows;
            }
        }
    }
}
