use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::model::*;

const DEFAULT_COLORS: &[(u8, u8, u8, u8)] = &[
    (0, 0, 0, 0),        // 0: Black
    (255, 255, 255, 0),  // 1: White
    (255, 0, 0, 0),      // 2: Red
    (0, 255, 0, 0),      // 3: Green
    (0, 0, 255, 0),      // 4: Blue
    (255, 255, 0, 0),    // 5: Yellow
    (255, 0, 255, 0),    // 6: Magenta
    (0, 255, 255, 0),    // 7: Cyan
    (128, 0, 0, 0),      // 8
    (0, 128, 0, 0),      // 9
    (0, 0, 128, 0),      // 10
    (128, 128, 0, 0),    // 11
    (128, 0, 128, 0),    // 12
    (0, 128, 128, 0),    // 13
    (192, 192, 192, 0),  // 14
    (128, 128, 128, 0),  // 15
    (153, 153, 255, 0),  // 16
    (153, 51, 102, 0),   // 17
    (255, 255, 204, 0),  // 18
    (204, 255, 255, 0),  // 19
    (102, 0, 102, 0),    // 20
    (255, 128, 128, 0),  // 21
    (0, 102, 204, 0),    // 22
    (204, 204, 255, 0),  // 23
];

fn normalize_zip_path(base_dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if base_dir.is_empty() {
        Vec::new()
    } else {
        base_dir.split('/').filter(|s| !s.is_empty()).collect()
    };
    for segment in target.split('/') {
        if segment.is_empty() || segment == "." {
            continue;
        }
        if segment == ".." {
            parts.pop();
        } else {
            parts.push(segment);
        }
    }
    parts.join("/")
}

fn parse_rels(xml_bytes: &[u8]) -> HashMap<String, String> {
    let mut rels = HashMap::new();
    if let Ok(doc) = roxmltree::Document::parse(std::str::from_utf8(xml_bytes).unwrap_or("")) {
        for node in doc.descendants() {
            if node.tag_name().name() == "Relationship" {
                if let (Some(id), Some(target)) = (node.attribute("Id"), node.attribute("Target")) {
                    rels.insert(id.to_string(), target.replace('\\', "/"));
                }
            }
        }
    }
    rels
}

pub struct VsdxParser {
    files: HashMap<String, Vec<u8>>,
    doc: Document,
    colors: Vec<(u8, u8, u8, u8)>,
}

impl VsdxParser {
    pub fn new<R: io::Read + io::Seek>(reader: R) -> io::Result<Self> {
        let mut zip = zip::ZipArchive::new(reader)?;
        let mut files = HashMap::new();

        for i in 0..zip.len() {
            let mut file = zip.by_index(i)?;
            if file.is_file() {
                let name = file.name().replace('\\', "/");
                let mut buf = Vec::with_capacity(file.size() as usize);
                file.read_to_end(&mut buf)?;
                files.insert(name, buf);
            }
        }

        Ok(Self {
            files,
            doc: Document::new(),
            colors: DEFAULT_COLORS.to_vec(),
        })
    }

    pub fn parse(mut self) -> Document {
        self.parse_document();
        self.parse_masters();
        self.doc
    }

    fn read_rels(&self, part_path: &str) -> HashMap<String, String> {
        let path = PathBuf::from(part_path);
        let parent = path.parent().and_then(|p| p.to_str()).unwrap_or("");
        let file_name = path.file_name().and_then(|f| f.to_str()).unwrap_or("");
        let parent_norm = parent.replace('\\', "/");

        let rels_path = if parent_norm.is_empty() {
            format!("_rels/{file_name}.rels")
        } else {
            format!("{parent_norm}/_rels/{file_name}.rels")
        };

        if let Some(data) = self.files.get(&rels_path) {
            parse_rels(data)
        } else {
            HashMap::new()
        }
    }

    fn parse_color(&self, val: Option<&str>) -> Option<(u8, u8, u8, u8)> {
        let s = val?.trim();
        if s.is_empty() || s == "TheData" || s == "No Formula" || s == "Inh" {
            return None;
        }
        if s.starts_with('#') {
            let hex = &s[1..];
            if hex.len() >= 6 {
                let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0);
                let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0);
                let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0);
                let a = if hex.len() >= 8 {
                    u8::from_str_radix(&hex[6..8], 16).unwrap_or(0)
                } else {
                    0
                };
                return Some((r, g, b, a));
            }
        }
        if let Ok(idx_f) = s.parse::<f64>() {
            let idx = idx_f as usize;
            if idx < self.colors.len() {
                return Some(self.colors[idx]);
            }
        }
        Some((0, 0, 0, 0))
    }

    fn parse_document(&mut self) {
        let doc_bytes = match self.files.get("visio/document.xml") {
            Some(b) => b,
            None => return,
        };
        let xml_str = match std::str::from_utf8(doc_bytes) {
            Ok(s) => s,
            Err(_) => return,
        };
        let tree = match roxmltree::Document::parse(xml_str) {
            Ok(t) => t,
            Err(_) => return,
        };

        // 1. Colors
        for node in tree.descendants() {
            if node.tag_name().name() == "ColorEntry" {
                if let (Some(ix_str), Some(rgb)) = (node.attribute("IX"), node.attribute("RGB")) {
                    if let Ok(idx) = ix_str.parse::<usize>() {
                        if rgb.starts_with('#') && rgb.len() >= 7 {
                            let r = u8::from_str_radix(&rgb[1..3], 16).unwrap_or(0);
                            let g = u8::from_str_radix(&rgb[3..5], 16).unwrap_or(0);
                            let b = u8::from_str_radix(&rgb[5..7], 16).unwrap_or(0);
                            if idx >= self.colors.len() {
                                self.colors.resize(idx + 1, (0, 0, 0, 0));
                            }
                            self.colors[idx] = (r, g, b, 0);
                        }
                    }
                }
            }
        }

        // 2. StyleSheets
        for node in tree.descendants() {
            if node.tag_name().name() == "StyleSheet" {
                if let Some(id_str) = node.attribute("ID") {
                    if let Ok(sid) = id_str.parse::<u32>() {
                        let mut st = Style::new(sid);
                        st.name = node
                            .attribute("NameU")
                            .or_else(|| node.attribute("Name"))
                            .unwrap_or("")
                            .to_string();

                        st.line_parent = node.attribute("LineStyle").and_then(|s| s.parse().ok());
                        st.fill_parent = node.attribute("FillStyle").and_then(|s| s.parse().ok());
                        st.text_parent = node.attribute("TextStyle").and_then(|s| s.parse().ok());

                        self.populate_style(&mut st, node);
                        self.doc.styles.insert(sid, st);
                    }
                }
            }
        }
    }

    fn populate_style(&self, st: &mut Style, node: roxmltree::Node) {
        let mut cells = HashMap::new();
        for child in node.descendants() {
            if child.tag_name().name() == "Cell" {
                if let Some(n) = child.attribute("N") {
                    cells.insert(n, (child.attribute("V"), child.attribute("U")));
                }
            }
        }

        // Line
        let lw = get_dim(&cells, "LineWeight", 0.01);
        let lc = self.parse_color(get_val(&cells, "LineColor")).unwrap_or((0, 0, 0, 0));
        let lpat = get_val(&cells, "LinePattern")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u32)
            .unwrap_or(1);
        let ltrans = get_val(&cells, "LineColorTrans")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let rounding = get_val(&cells, "Rounding")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let ba = get_val(&cells, "BeginArrow")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u8)
            .unwrap_or(0);
        let ea = get_val(&cells, "EndArrow")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u8)
            .unwrap_or(0);
        let lcap = get_val(&cells, "LineCap")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u8)
            .unwrap_or(0);

        st.line = Some(LineStyle {
            width: lw,
            color: (lc.0, lc.1, lc.2),
            alpha: (1.0 - ltrans).clamp(0.0, 1.0),
            pattern: lpat,
            rounding,
            begin: ba,
            end: ea,
            cap: lcap,
        });

        // Fill
        let fg = self.parse_color(get_val(&cells, "FillForegnd")).unwrap_or((255, 255, 255, 0));
        let bg = self.parse_color(get_val(&cells, "FillBkgnd")).unwrap_or((0, 0, 0, 0));
        let fpat = get_val(&cells, "FillPattern")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u32)
            .unwrap_or(1);
        let fgtrans = get_val(&cells, "FillForegndTrans")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let bgtrans = get_val(&cells, "FillBkgndTrans")
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let shpat = get_val(&cells, "ShdwPattern")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u8)
            .unwrap_or(0);

        st.fill = Some(FillStyle {
            fg: (fg.0, fg.1, fg.2),
            fg_alpha: (1.0 - fgtrans).clamp(0.0, 1.0),
            bg: (bg.0, bg.1, bg.2),
            bg_alpha: (1.0 - bgtrans).clamp(0.0, 1.0),
            pattern: fpat,
            shadow: shpat,
        });

        // TextBlock
        let lm = get_dim(&cells, "LeftMargin", 0.0);
        let rm = get_dim(&cells, "RightMargin", 0.0);
        let tm = get_dim(&cells, "TopMargin", 0.0);
        let bm = get_dim(&cells, "BottomMargin", 0.0);
        let va = get_val(&cells, "VerticalAlign")
            .and_then(|v| v.parse::<f64>().ok())
            .map(|f| f as u8)
            .unwrap_or(1);

        st.textblock = Some(TextBlock {
            left: lm,
            right: rm,
            top: tm,
            bottom: bm,
            valign: va,
        });

        // Character section
        for sec in node.descendants() {
            if sec.tag_name().name() == "Section" && sec.attribute("N") == Some("Character") {
                let mut c_cells = HashMap::new();
                for c in sec.descendants() {
                    if c.tag_name().name() == "Cell" {
                        if let Some(n) = c.attribute("N") {
                            c_cells.insert(n, (c.attribute("V"), c.attribute("U")));
                        }
                    }
                }
                let sz = get_dim(&c_cells, "Size", 12.0 / 72.0);
                let col = self.parse_color(get_val(&c_cells, "Color")).unwrap_or((0, 0, 0, 0));
                let fnt = get_val(&c_cells, "Font").unwrap_or("Arial").to_string();
                let sty = get_val(&c_cells, "Style")
                    .and_then(|v| v.parse::<f64>().ok())
                    .map(|f| f as u8)
                    .unwrap_or(0);

                st.char = Some(CharStyle {
                    count: 0,
                    font: fnt,
                    color: (col.0, col.1, col.2),
                    alpha: 1.0,
                    size: sz,
                    bold: (sty & 1) != 0,
                    italic: (sty & 2) != 0,
                    underline: (sty & 4) != 0,
                });
                break;
            }
        }
    }

    fn parse_masters(&mut self) {
        let masters_bytes = self.files.get("visio/masters/masters.xml").cloned();
        let rels = self.read_rels("visio/masters/masters.xml");

        if let Some(ref mb) = masters_bytes {
            if let Ok(xml_str) = std::str::from_utf8(mb) {
                if let Ok(tree) = roxmltree::Document::parse(xml_str) {
                    for child in tree.descendants() {
                        if child.tag_name().name() == "Master" && child.attribute("ID").is_some() {
                            self.parse_one_master(child, &rels, "visio/masters");
                        }
                    }
                }
            }
        }

        // Support drawing pages in vsdx if masters were empty
        if self.doc.masters.is_empty() {
            let pages_bytes = self.files.get("visio/pages/pages.xml").cloned();
            let page_rels = self.read_rels("visio/pages/pages.xml");
            if let Some(ref pb) = pages_bytes {
                if let Ok(xml_str) = std::str::from_utf8(pb) {
                    if let Ok(tree) = roxmltree::Document::parse(xml_str) {
                        for child in tree.descendants() {
                            if child.tag_name().name() == "Page" && child.attribute("ID").is_some() {
                                self.parse_one_master(child, &page_rels, "visio/pages");
                            }
                        }
                    }
                }
            }
        }
    }

    fn parse_one_master(
        &mut self,
        node: roxmltree::Node,
        rels: &HashMap<String, String>,
        base_dir: &str,
    ) {
        let mid = node
            .attribute("ID")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let name = node
            .attribute("NameU")
            .or_else(|| node.attribute("Name"))
            .unwrap_or("")
            .to_string();

        let mut master = Master::new(mid, name);

        let mut target_file = None;
        for sub in node.children() {
            if sub.tag_name().name() == "Rel" {
                if let Some(rid) = sub
                    .attribute((
                        "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
                        "id",
                    ))
                    .or_else(|| sub.attribute("r:id"))
                    .or_else(|| sub.attribute("id"))
                {
                    if let Some(target) = rels.get(rid) {
                        target_file = Some(normalize_zip_path(base_dir, target));
                        break;
                    }
                }
            }
        }

        if target_file.is_none() {
            let cand = format!("{base_dir}/master{}.xml", mid + 1);
            if self.files.contains_key(&cand) {
                target_file = Some(cand);
            }
        }

        if let Some(tf) = target_file {
            if let Some(content_bytes) = self.files.get(&tf).cloned() {
                let part_rels = self.read_rels(&tf);
                let part_dir = PathBuf::from(&tf)
                    .parent()
                    .and_then(|p| p.to_str())
                    .unwrap_or("")
                    .replace('\\', "/");

                if let Ok(xml_str) = std::str::from_utf8(&content_bytes) {
                    if let Ok(tree) = roxmltree::Document::parse(xml_str) {
                        for c in tree.root_element().children() {
                            if c.tag_name().name() == "Shapes" {
                                self.parse_shapes(&mut master, c, 0, &part_dir, &part_rels);
                                break;
                            }
                        }
                    }
                }
            }
        }

        master.build_tree();
        self.doc.masters.push(master);
    }

    fn parse_shapes(
        &self,
        master: &mut Master,
        shapes_elem: roxmltree::Node,
        parent_id: u32,
        part_dir: &str,
        part_rels: &HashMap<String, String>,
    ) {
        for child in shapes_elem.children() {
            if child.tag_name().name() == "Shape" {
                self.parse_shape(master, child, parent_id, part_dir, part_rels);
            }
        }
    }

    fn parse_shape(
        &self,
        master: &mut Master,
        node: roxmltree::Node,
        parent_id: u32,
        part_dir: &str,
        part_rels: &HashMap<String, String>,
    ) {
        let sid = node
            .attribute("ID")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let mut s = Shape::new(sid);
        s.parent = parent_id;
        s.name = node
            .attribute("NameU")
            .or_else(|| node.attribute("Name"))
            .unwrap_or("")
            .to_string();
        s.shape_type = node.attribute("Type").unwrap_or("Shape").to_string();

        s.line_style = node.attribute("LineStyle").and_then(|s| s.parse().ok());
        s.fill_style = node.attribute("FillStyle").and_then(|s| s.parse().ok());
        s.text_style = node.attribute("TextStyle").and_then(|s| s.parse().ok());

        if let Some(m_ref) = node.attribute("Master").and_then(|s| s.parse::<u32>().ok()) {
            let ms_ref = node.attribute("MasterShape").and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            s.master_ref = Some((m_ref, ms_ref));
        }

        let mut cells = HashMap::new();
        for c in node.children() {
            if c.tag_name().name() == "Cell" {
                if let Some(n) = c.attribute("N") {
                    cells.insert(n, (c.attribute("V"), c.attribute("U"), c.attribute("F")));
                }
            }
        }

        // Transforms
        s.pinx = get_cval(&cells, "PinX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.piny = get_cval(&cells, "PinY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.width = get_cval(&cells, "Width").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.height = get_cval(&cells, "Height").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.locx = get_cval(&cells, "LocPinX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.locy = get_cval(&cells, "LocPinY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.angle = get_cval(&cells, "Angle").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        s.flipx = get_cval(&cells, "FlipX").and_then(|v| v.parse::<f64>().ok()).map(|f| f as i32 != 0).unwrap_or(false);
        s.flipy = get_cval(&cells, "FlipY").and_then(|v| v.parse::<f64>().ok()).map(|f| f as i32 != 0).unwrap_or(false);

        if cells.contains_key("BeginX") && cells.contains_key("EndX") {
            let bx = get_cval(&cells, "BeginX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let by = get_cval(&cells, "BeginY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let ex = get_cval(&cells, "EndX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let ey = get_cval(&cells, "EndY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
            s.xform1d = Some([bx, by, ex, ey]);
        }

        if cells.contains_key("TxtPinX") {
            s.txtxform = Some(TxtXForm {
                pinx: get_cval(&cells, "TxtPinX").and_then(|v| v.parse().ok()).unwrap_or(s.width / 2.0),
                piny: get_cval(&cells, "TxtPinY").and_then(|v| v.parse().ok()).unwrap_or(s.height / 2.0),
                width: get_cval(&cells, "TxtWidth").and_then(|v| v.parse().ok()).unwrap_or(s.width),
                height: get_cval(&cells, "TxtHeight").and_then(|v| v.parse().ok()).unwrap_or(s.height),
                locx: get_cval(&cells, "TxtLocPinX").and_then(|v| v.parse().ok()).unwrap_or(s.width / 2.0),
                locy: get_cval(&cells, "TxtLocPinY").and_then(|v| v.parse().ok()).unwrap_or(s.height / 2.0),
                angle: get_cval(&cells, "TxtAngle").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            });
        }

        s.hide_text = get_cval(&cells, "HideText").and_then(|v| v.parse::<f64>().ok()).map(|f| f as i32 != 0).unwrap_or(false);

        // Line style
        if cells.contains_key("LineWeight") || cells.contains_key("LineColor") || cells.contains_key("LinePattern") {
            let lw = get_cdim(&cells, "LineWeight", 0.01);
            let lc = self.parse_color(get_cval(&cells, "LineColor")).unwrap_or((0, 0, 0, 0));
            let lpat = get_cval(&cells, "LinePattern").and_then(|v| v.parse::<f64>().ok()).map(|f| f as u32).unwrap_or(1);
            let ltrans = get_cval(&cells, "LineColorTrans").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let rounding = get_cval(&cells, "Rounding").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let ba = get_cval(&cells, "BeginArrow").and_then(|v| v.parse::<f64>().ok()).map(|f| f as u8).unwrap_or(0);
            let ea = get_cval(&cells, "EndArrow").and_then(|v| v.parse::<f64>().ok()).map(|f| f as u8).unwrap_or(0);
            let lcap = get_cval(&cells, "LineCap").and_then(|v| v.parse::<f64>().ok()).map(|f| f as u8).unwrap_or(0);

            s.line = Some(LineStyle {
                width: lw,
                color: (lc.0, lc.1, lc.2),
                alpha: (1.0 - ltrans).clamp(0.0, 1.0),
                pattern: lpat,
                rounding,
                begin: ba,
                end: ea,
                cap: lcap,
            });
        }

        // Fill style
        if cells.contains_key("FillForegnd") || cells.contains_key("FillBkgnd") || cells.contains_key("FillPattern") {
            let fg = self.parse_color(get_cval(&cells, "FillForegnd")).unwrap_or((255, 255, 255, 0));
            let bg = self.parse_color(get_cval(&cells, "FillBkgnd")).unwrap_or((0, 0, 0, 0));
            let fpat = get_cval(&cells, "FillPattern").and_then(|v| v.parse::<f64>().ok()).map(|f| f as u32).unwrap_or(1);
            let fgtrans = get_cval(&cells, "FillForegndTrans").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let bgtrans = get_cval(&cells, "FillBkgndTrans").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
            let shpat = get_cval(&cells, "ShdwPattern").and_then(|v| v.parse::<f64>().ok()).map(|f| f as u8).unwrap_or(0);

            s.fill = Some(FillStyle {
                fg: (fg.0, fg.1, fg.2),
                fg_alpha: (1.0 - fgtrans).clamp(0.0, 1.0),
                bg: (bg.0, bg.1, bg.2),
                bg_alpha: (1.0 - bgtrans).clamp(0.0, 1.0),
                pattern: fpat,
                shadow: shpat,
            });
        }

        // Foreign
        let offx = get_cval(&cells, "ImgOffsetX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let offy = get_cval(&cells, "ImgOffsetY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let fw = get_cval(&cells, "ImgWidth").and_then(|v| v.parse().ok()).unwrap_or(s.width);
        let fh = get_cval(&cells, "ImgHeight").and_then(|v| v.parse().ok()).unwrap_or(s.height);

        // Check ForeignData
        for fd in node.children() {
            if fd.tag_name().name() == "ForeignData" {
                let ftype_str = fd.attribute("ForeignType").unwrap_or("");
                let ftype = if ftype_str == "Bitmap" { 1 } else { 0 };
                let mut raw_bytes = None;

                for sub in fd.children() {
                    if sub.tag_name().name() == "Rel" {
                        if let Some(rid) = sub
                            .attribute((
                                "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
                                "id",
                            ))
                            .or_else(|| sub.attribute("r:id"))
                            .or_else(|| sub.attribute("id"))
                        {
                            if let Some(target) = part_rels.get(rid) {
                                let media_path = normalize_zip_path(part_dir, target);
                                if let Some(data) = self.files.get(&media_path) {
                                    raw_bytes = Some(data.clone());
                                }
                            }
                        }
                    }
                }

                if raw_bytes.is_none() {
                    if let Some(txt) = fd.text() {
                        use base64::Engine;
                        if let Ok(b64) = base64::engine::general_purpose::STANDARD.decode(txt.trim()) {
                            raw_bytes = Some(b64);
                        }
                    }
                }

                if let Some(bytes) = raw_bytes {
                    s.shape_type = "Foreign".to_string();
                    s.foreign = Some(Foreign {
                        data: bytes,
                        offx,
                        offy,
                        w: fw,
                        h: fh,
                        ftype,
                        fformat: 0,
                        ole: Vec::new(),
                    });
                }
            }
        }

        // Sections
        for sec in node.children() {
            if sec.tag_name().name() == "Section" {
                let sec_n = sec.attribute("N").unwrap_or("");
                if sec_n == "Geometry" {
                    let g = self.parse_geometry(sec, s.width, s.height);
                    if !g.rows.is_empty() {
                        s.geoms.push(g);
                    }
                } else if sec_n == "Character" {
                    let mut c_cells = HashMap::new();
                    for c in sec.descendants() {
                        if c.tag_name().name() == "Cell" {
                            if let Some(n) = c.attribute("N") {
                                c_cells.insert(n, (c.attribute("V"), c.attribute("U"), c.attribute("F")));
                            }
                        }
                    }
                    let sz = get_cdim(&c_cells, "Size", 12.0 / 72.0);
                    let col = self.parse_color(get_cval(&c_cells, "Color")).unwrap_or((0, 0, 0, 0));
                    let fnt = get_cval(&c_cells, "Font").unwrap_or("Arial").to_string();
                    let sty = get_cval(&c_cells, "Style")
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(|f| f as u8)
                        .unwrap_or(0);

                    s.chars.push(CharStyle {
                        count: 0,
                        font: fnt,
                        color: (col.0, col.1, col.2),
                        alpha: 1.0,
                        size: sz,
                        bold: (sty & 1) != 0,
                        italic: (sty & 2) != 0,
                        underline: (sty & 4) != 0,
                    });
                } else if sec_n == "Paragraph" {
                    let mut p_cells = HashMap::new();
                    for c in sec.descendants() {
                        if c.tag_name().name() == "Cell" {
                            if let Some(n) = c.attribute("N") {
                                p_cells.insert(n, (c.attribute("V"), c.attribute("U"), c.attribute("F")));
                            }
                        }
                    }
                    let align = get_cval(&p_cells, "HorizAlign")
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(|f| f as u8)
                        .unwrap_or(1);
                    s.paras.push(ParaStyle { count: 0, align });
                }
            }
        }

        // Text
        for child in node.children() {
            if child.tag_name().name() == "Text" {
                let mut text_parts = Vec::new();
                for desc in child.descendants() {
                    if let Some(t) = desc.text() {
                        text_parts.push(t);
                    }
                }
                let full_text = text_parts.join("").trim().to_string();
                if !full_text.is_empty() {
                    s.text = full_text;
                }
                break;
            }
        }

        master.insert_shape(s);

        // Sub shapes
        for child in node.children() {
            if child.tag_name().name() == "Shapes" {
                self.parse_shapes(master, child, sid, part_dir, part_rels);
            }
        }
    }

    fn parse_geometry(&self, sec: roxmltree::Node, sw: f64, sh: f64) -> Geom {
        let mut g = Geom::default();
        let mut sec_cells = HashMap::new();
        for c in sec.children() {
            if c.tag_name().name() == "Cell" {
                if let (Some(n), Some(v)) = (c.attribute("N"), c.attribute("V")) {
                    sec_cells.insert(n, v);
                }
            }
        }

        g.no_fill = sec_cells.get("NoFill") == Some(&"1");
        g.no_line = sec_cells.get("NoLine") == Some(&"1");
        g.no_show = sec_cells.get("NoShow") == Some(&"1");

        for row in sec.children() {
            if row.tag_name().name() == "Row" {
                let t = row
                    .attribute("T")
                    .or_else(|| row.attribute("N"))
                    .unwrap_or("");
                let mut rcells = HashMap::new();
                for c in row.children() {
                    if c.tag_name().name() == "Cell" {
                        if let Some(n) = c.attribute("N") {
                            rcells.insert(n, (c.attribute("V"), c.attribute("F")));
                        }
                    }
                }

                let rv = |n: &str| -> f64 {
                    rcells
                        .get(n)
                        .and_then(|(v, _)| *v)
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0.0)
                };

                let rf = |n: &str| -> &str {
                    rcells
                        .get(n)
                        .and_then(|(_, f)| *f)
                        .unwrap_or("")
                };

                let rid = row
                    .attribute("IX")
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(0);

                let parsed = match t {
                    "MoveTo" => Some(GeomRow::M(rv("X"), rv("Y"))),
                    "LineTo" => Some(GeomRow::L(rv("X"), rv("Y"))),
                    "ArcTo" => Some(GeomRow::A(rv("X"), rv("Y"), rv("A"))),
                    "EllipticalArcTo" => Some(GeomRow::EA(
                        rv("X"),
                        rv("Y"),
                        rv("A"),
                        rv("B"),
                        rv("C"),
                        rv("D"),
                    )),
                    "Ellipse" => Some(GeomRow::E(
                        rv("X"),
                        rv("Y"),
                        rv("A"),
                        rv("B"),
                        rv("C"),
                        rv("D"),
                    )),
                    "SplineStart" => Some(GeomRow::SS(rv("X"), rv("Y"))),
                    "SplineKnot" => Some(GeomRow::SK(rv("X"), rv("Y"))),
                    "RelMoveTo" => Some(GeomRow::M(rv("X") * sw, rv("Y") * sh)),
                    "RelLineTo" => Some(GeomRow::L(rv("X") * sw, rv("Y") * sh)),
                    "RelCubBezTo" => Some(GeomRow::BZ(
                        rv("X") * sw,
                        rv("Y") * sh,
                        rv("A") * sw,
                        rv("B") * sh,
                        rv("C") * sw,
                        rv("D") * sh,
                    )),
                    "RelQuadBezTo" => Some(GeomRow::QB(
                        rv("X") * sw,
                        rv("Y") * sh,
                        rv("A") * sw,
                        rv("B") * sh,
                    )),
                    "RelEllipticalArcTo" => Some(GeomRow::EA(
                        rv("X") * sw,
                        rv("Y") * sh,
                        rv("A") * sw,
                        rv("B") * sh,
                        rv("C"),
                        rv("D"),
                    )),
                    "PolylineTo" => {
                        let f = rf("A");
                        if let Some(pts) = parse_polyline_formula(f, sw, sh) {
                            Some(GeomRow::P(rv("X"), rv("Y"), 1, 1, pts))
                        } else {
                            Some(GeomRow::L(rv("X"), rv("Y")))
                        }
                    }
                    "NURBSTo" => {
                        let f = if !rf("E").is_empty() { rf("E") } else { rf("A") };
                        if let Some((xt, yt, deg, pts, knots, weights)) = parse_nurbs_formula(f, sw, sh) {
                            Some(GeomRow::N(rv("X"), rv("Y"), xt, yt, deg, pts, knots, weights))
                        } else {
                            Some(GeomRow::L(rv("X"), rv("Y")))
                        }
                    }
                    _ => None,
                };

                if let Some(p) = parsed {
                    g.rows.push((rid, p));
                }
            }
        }

        g
    }
}

fn parse_polyline_formula(formula: &str, sw: f64, sh: f64) -> Option<Vec<(f64, f64)>> {
    let lower = formula.to_lowercase();
    let start_idx = lower.find("polyline(")? + 9;
    let end_idx = lower[start_idx..].rfind(')')? + start_idx;
    let content = &formula[start_idx..end_idx];
    let parts: Vec<&str> = content.split(',').map(|s| s.trim()).collect();
    if parts.len() < 4 {
        return None;
    }

    let xt = parts[0].parse::<f64>().ok()? as u8;
    let yt = parts[1].parse::<f64>().ok()? as u8;

    let mut coords = Vec::new();
    for p in &parts[2..] {
        coords.push(p.parse::<f64>().ok()?);
    }

    let mut pts = Vec::new();
    let mut i = 0;
    while i + 1 < coords.len() {
        let x = if xt == 0 { coords[i] * sw } else { coords[i] };
        let y = if yt == 0 { coords[i + 1] * sh } else { coords[i + 1] };
        pts.push((x, y));
        i += 2;
    }
    Some(pts)
}

fn parse_nurbs_formula(
    formula: &str,
    sw: f64,
    sh: f64,
) -> Option<(u8, u8, u16, Vec<(f64, f64)>, Vec<f64>, Vec<f64>)> {
    let lower = formula.to_lowercase();
    let start_idx = lower.find("nurbs(")? + 6;
    let end_idx = lower[start_idx..].rfind(')')? + start_idx;
    let content = &formula[start_idx..end_idx];
    let parts: Vec<&str> = content.split(',').map(|s| s.trim()).collect();
    if parts.len() < 8 {
        return None;
    }

    let last_knot = parts[0].parse::<f64>().ok()?;
    let deg = parts[1].parse::<f64>().ok()? as u16;
    let xt = parts[2].parse::<f64>().ok()? as u8;
    let yt = parts[3].parse::<f64>().ok()? as u8;

    let mut rest = Vec::new();
    for p in &parts[4..] {
        rest.push(p.parse::<f64>().ok()?);
    }

    let mut pts = Vec::new();
    let mut knots = Vec::new();
    let mut weights = Vec::new();

    let mut i = 0;
    while i + 3 < rest.len() {
        let x = if xt == 0 { rest[i] * sw } else { rest[i] };
        let y = if yt == 0 { rest[i + 1] * sh } else { rest[i + 1] };
        let k = rest[i + 2];
        let w = rest[i + 3];
        pts.push((x, y));
        knots.push(k);
        weights.push(w);
        i += 4;
    }
    knots.push(last_knot);

    Some((xt, yt, deg, pts, knots, weights))
}

fn get_val<'a>(cells: &'a HashMap<&str, (Option<&'a str>, Option<&'a str>)>, name: &str) -> Option<&'a str> {
    if let Some(&(Some(v), _)) = cells.get(name) {
        if !v.is_empty() && v != "Inh" {
            return Some(v);
        }
    }
    None
}

fn get_dim(cells: &HashMap<&str, (Option<&str>, Option<&str>)>, name: &str, default: f64) -> f64 {
    if let Some(&(Some(v), u)) = cells.get(name) {
        if !v.is_empty() && v != "Inh" {
            if let Ok(num) = v.parse::<f64>() {
                if u == Some("PT") {
                    return num / 72.0;
                }
                return num;
            }
        }
    }
    default
}

fn get_cval<'a>(cells: &'a HashMap<&str, (Option<&'a str>, Option<&'a str>, Option<&'a str>)>, name: &str) -> Option<&'a str> {
    if let Some(&(Some(v), _, _)) = cells.get(name) {
        if !v.is_empty() && v != "Inh" {
            return Some(v);
        }
    }
    None
}

fn get_cdim(cells: &HashMap<&str, (Option<&str>, Option<&str>, Option<&str>)>, name: &str, default: f64) -> f64 {
    if let Some(&(Some(v), u, _)) = cells.get(name) {
        if !v.is_empty() && v != "Inh" {
            if let Ok(num) = v.parse::<f64>() {
                if u == Some("PT") {
                    return num / 72.0;
                }
                return num;
            }
        }
    }
    default
}

pub fn load_vsdx<P: AsRef<Path>>(path: P) -> io::Result<Document> {
    let file = File::open(&path)?;
    let parser = VsdxParser::new(file)?;
    let mut doc = parser.parse();
    doc.source = path.as_ref().to_string_lossy().to_string();
    Ok(doc)
}
