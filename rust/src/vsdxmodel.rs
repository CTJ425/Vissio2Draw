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

enum ShapeTarget<'a> {
    Master(&'a mut Master),
    Page(&'a mut Page),
}

impl<'a> ShapeTarget<'a> {
    fn insert_shape(&mut self, s: Shape) {
        match self {
            ShapeTarget::Master(m) => m.insert_shape(s),
            ShapeTarget::Page(p) => p.insert_shape(s),
        }
    }
}

fn part_dir_of(part_path: &str) -> String {
    PathBuf::from(part_path)
        .parent()
        .and_then(|p| p.to_str())
        .unwrap_or("")
        .replace('\\', "/")
}

fn find_rel_target(
    node: roxmltree::Node,
    rels: &HashMap<String, String>,
    base_dir: &str,
) -> Option<String> {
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
                    return Some(normalize_zip_path(base_dir, target));
                }
            }
        }
    }
    None
}

fn collect_first_row_cells<'a>(
    sec: roxmltree::Node<'a, 'a>,
) -> HashMap<&'a str, (Option<&'a str>, Option<&'a str>)> {
    let mut best_row: Option<roxmltree::Node<'a, 'a>> = None;
    for child in sec.children() {
        if child.tag_name().name() == "Row" {
            if child.attribute("IX") == Some("0") {
                best_row = Some(child);
                break;
            }
            if best_row.is_none() {
                best_row = Some(child);
            }
        }
    }
    let mut cells = HashMap::new();
    if let Some(row) = best_row {
        for c in row.children() {
            if c.tag_name().name() == "Cell" {
                if let Some(n) = c.attribute("N") {
                    cells.insert(n, (c.attribute("V"), c.attribute("U")));
                }
            }
        }
    }
    cells
}

fn collect_first_row_ccells<'a>(
    sec: roxmltree::Node<'a, 'a>,
) -> HashMap<&'a str, (Option<&'a str>, Option<&'a str>, Option<&'a str>)> {
    let mut best_row: Option<roxmltree::Node<'a, 'a>> = None;
    for child in sec.children() {
        if child.tag_name().name() == "Row" {
            if child.attribute("IX") == Some("0") {
                best_row = Some(child);
                break;
            }
            if best_row.is_none() {
                best_row = Some(child);
            }
        }
    }
    let mut cells = HashMap::new();
    if let Some(row) = best_row {
        for c in row.children() {
            if c.tag_name().name() == "Cell" {
                if let Some(n) = c.attribute("N") {
                    cells.insert(n, (c.attribute("V"), c.attribute("U"), c.attribute("F")));
                }
            }
        }
    }
    cells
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
        self.parse_pages();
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
        None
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
        let has_line = [
            "LineWeight",
            "LineColor",
            "LinePattern",
            "LineColorTrans",
            "Rounding",
            "BeginArrow",
            "EndArrow",
            "LineCap",
        ]
        .iter()
        .any(|k| get_val(&cells, k).is_some());

        if has_line {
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
        }

        // Fill
        let has_fill = [
            "FillForegnd",
            "FillBkgnd",
            "FillPattern",
            "FillForegndTrans",
            "FillBkgndTrans",
            "ShdwPattern",
        ]
        .iter()
        .any(|k| get_val(&cells, k).is_some());

        if has_fill {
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
        }

        // TextBlock
        let has_tb = [
            "LeftMargin",
            "RightMargin",
            "TopMargin",
            "BottomMargin",
            "VerticalAlign",
        ]
        .iter()
        .any(|k| get_val(&cells, k).is_some());

        if has_tb {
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
        }

        // Character & Paragraph sections (read row IX="0" or first Row)
        for sec in node.children() {
            if sec.tag_name().name() != "Section" {
                continue;
            }
            let sec_n = sec.attribute("N").unwrap_or("");
            if sec_n == "Character" {
                let c_cells = collect_first_row_cells(sec);
                if !c_cells.is_empty() {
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
                }
            } else if sec_n == "Paragraph" {
                let p_cells = collect_first_row_cells(sec);
                if !p_cells.is_empty() {
                    let align = get_val(&p_cells, "HorizAlign")
                        .and_then(|v| v.parse::<f64>().ok())
                        .map(|f| f as u8)
                        .unwrap_or(1);
                    st.para = Some(ParaStyle { count: 0, align });
                }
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

        if let Some(tf) = find_rel_target(node, rels, base_dir).or_else(|| {
            let cand = format!("{base_dir}/master{}.xml", mid + 1);
            self.files.contains_key(&cand).then_some(cand)
        }) {
            if let Some(content_bytes) = self.files.get(&tf).cloned() {
                let part_rels = self.read_rels(&tf);
                let part_dir = part_dir_of(&tf);

                if let Ok(xml_str) = std::str::from_utf8(&content_bytes) {
                    if let Ok(tree) = roxmltree::Document::parse(xml_str) {
                        for c in tree.root_element().children() {
                            if c.tag_name().name() == "Shapes" {
                                let mut target = ShapeTarget::Master(&mut master);
                                self.parse_shapes(&mut target, c, 0, &part_dir, &part_rels);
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

    fn parse_pages(&mut self) {
        let pages_bytes = match self.files.get("visio/pages/pages.xml") {
            Some(b) => b.clone(),
            None => return,
        };
        let page_rels = self.read_rels("visio/pages/pages.xml");
        let xml_str = match std::str::from_utf8(&pages_bytes) {
            Ok(s) => s,
            Err(_) => return,
        };
        let tree = match roxmltree::Document::parse(xml_str) {
            Ok(t) => t,
            Err(_) => return,
        };

        for child in tree.descendants() {
            if child.tag_name().name() == "Page" && child.attribute("ID").is_some() {
                self.parse_one_page(child, &page_rels, "visio/pages");
            }
        }
    }

    fn parse_one_page(
        &mut self,
        node: roxmltree::Node,
        rels: &HashMap<String, String>,
        base_dir: &str,
    ) {
        let pid = node
            .attribute("ID")
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(0);
        let name = node
            .attribute("Name")
            .or_else(|| node.attribute("NameU"))
            .unwrap_or("Page")
            .to_string();

        let mut page = Page::new(pid, name);
        page.is_background = node.attribute("Background") == Some("1");

        // Parse PageSheet dimensions and Layer visibility
        let mut layer_visible: HashMap<String, bool> = HashMap::new();
        for ps in node.children() {
            if ps.tag_name().name() != "PageSheet" {
                continue;
            }
            for c in ps.children() {
                if c.tag_name().name() == "Cell" {
                    if let (Some(n), Some(v)) = (c.attribute("N"), c.attribute("V")) {
                        if n == "PageWidth" {
                            if let Ok(w) = v.parse::<f64>() {
                                if w > 0.0 {
                                    page.width_in = w;
                                }
                            }
                        } else if n == "PageHeight" {
                            if let Ok(h) = v.parse::<f64>() {
                                if h > 0.0 {
                                    page.height_in = h;
                                }
                            }
                        }
                    }
                } else if c.tag_name().name() == "Section" && c.attribute("N") == Some("Layer") {
                    for row in c.children() {
                        if row.tag_name().name() == "Row" {
                            if let Some(ix) = row.attribute("IX") {
                                let mut vis = true;
                                for cell in row.children() {
                                    if cell.tag_name().name() == "Cell"
                                        && cell.attribute("N") == Some("Visible")
                                    {
                                        if let Some(v) = cell.attribute("V") {
                                            vis = v.parse::<f64>().map(|n| n != 0.0).unwrap_or(true);
                                        }
                                    }
                                }
                                layer_visible.insert(ix.to_string(), vis);
                            }
                        }
                    }
                }
            }
        }

        if let Some(tf) = find_rel_target(node, rels, base_dir).or_else(|| {
            let cand = format!("{base_dir}/page{}.xml", pid + 1);
            self.files.contains_key(&cand).then_some(cand)
        }) {
            if let Some(content_bytes) = self.files.get(&tf).cloned() {
                let part_rels = self.read_rels(&tf);
                let part_dir = part_dir_of(&tf);

                if let Ok(xml_str) = std::str::from_utf8(&content_bytes) {
                    if let Ok(tree) = roxmltree::Document::parse(xml_str) {
                        for c in tree.root_element().children() {
                            if c.tag_name().name() == "Shapes" {
                                let mut target = ShapeTarget::Page(&mut page);
                                self.parse_shapes(&mut target, c, 0, &part_dir, &part_rels);
                            } else if c.tag_name().name() == "Connects" {
                                for conn in c.children() {
                                    if conn.tag_name().name() == "Connect" {
                                        if let (Some(fs), Some(fc), Some(ts), Some(tc)) = (
                                            conn.attribute("FromSheet").and_then(|s| s.parse::<u32>().ok()),
                                            conn.attribute("FromCell"),
                                            conn.attribute("ToSheet").and_then(|s| s.parse::<u32>().ok()),
                                            conn.attribute("ToCell"),
                                        ) {
                                            page.connects.push(Connect {
                                                from_sheet: fs,
                                                from_cell: fc.to_string(),
                                                to_sheet: ts,
                                                to_cell: tc.to_string(),
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Apply layer visibility
        if !layer_visible.is_empty() {
            for s in page.shapes.values_mut() {
                if let Some(ref lm) = s.layer_member {
                    let members: Vec<&str> = lm
                        .split(';')
                        .map(|t| t.trim())
                        .filter(|t| !t.is_empty())
                        .collect();
                    if !members.is_empty()
                        && members.iter().all(|m| layer_visible.get(*m) == Some(&false))
                    {
                        s.hidden = true;
                    }
                }
            }
        }

        // Inherit missing transforms, styles, and geometry from referenced Masters / StyleSheets
        self.resolve_page_inheritance(&mut page);

        page.build_tree();
        self.doc.pages.push(page);
    }

    fn resolve_page_inheritance(&self, page: &mut Page) {
        let master_map: HashMap<u32, &Master> =
            self.doc.masters.iter().map(|m| (m.id, m)).collect();

        // Map page parent chain so nested sub-shapes inside Master instances can find their Master ID.
        let parent_map: HashMap<u32, u32> = page
            .shapes
            .iter()
            .map(|(&id, s)| (id, s.parent))
            .collect();
        let master_ref_map: HashMap<u32, Option<(u32, u32)>> = page
            .shapes
            .iter()
            .map(|(&id, s)| (id, s.master_ref))
            .collect();

        for s in page.shapes.values_mut() {
            // Find Master + MasterShape for this shape (or walk up parent for Master ID)
            let master_shape: Option<&Shape> = if let Some((mid, msid)) = s.master_ref {
                master_map.get(&mid).and_then(|m| {
                    if msid != 0 {
                        m.shapes.get(&msid)
                    } else if m.top.len() == 1 {
                        Some(&m.top[0])
                    } else {
                        m.top.first()
                    }
                })
            } else {
                None
            };

            let master_shape = master_shape.or_else(|| {
                let (_, msid) = s.master_ref?;
                if msid == 0 {
                    return None;
                }
                let mut cur = s.parent;
                let mut depth = 0;
                while cur != 0 && depth < 16 {
                    if let Some(Some((pmid, _))) = master_ref_map.get(&cur) {
                        return master_map.get(pmid).and_then(|m| m.shapes.get(&msid));
                    }
                    cur = parent_map.get(&cur).copied().unwrap_or(0);
                    depth += 1;
                }
                None
            });

            if let Some(ms) = master_shape {
                if !s.present_cells.contains("Width") {
                    s.width = ms.width;
                }
                if !s.present_cells.contains("Height") {
                    s.height = ms.height;
                }
                if !s.present_cells.contains("LocPinX") {
                    s.locx = ms.locx;
                }
                if !s.present_cells.contains("LocPinY") {
                    s.locy = ms.locy;
                }
                if !s.present_cells.contains("Angle") {
                    s.angle = ms.angle;
                }
                if !s.present_cells.contains("FlipX") {
                    s.flipx = ms.flipx;
                }
                if !s.present_cells.contains("FlipY") {
                    s.flipy = ms.flipy;
                }
                if s.line_style.is_none() {
                    s.line_style = ms.line_style;
                }
                if s.fill_style.is_none() {
                    s.fill_style = ms.fill_style;
                }
                if s.text_style.is_none() {
                    s.text_style = ms.text_style;
                }
                if s.textblock.is_none() {
                    s.textblock = ms.textblock.clone();
                }
                if s.chars.is_empty() && !ms.chars.is_empty() {
                    s.chars = ms.chars.clone();
                }
                if s.paras.is_empty() && !ms.paras.is_empty() {
                    s.paras = ms.paras.clone();
                }
                if s.geoms.is_empty() && !ms.geoms.is_empty() {
                    s.geoms = ms.geoms.clone();
                }
            }

            // Merge partial LineStyle overrides with Master / StyleSheet base
            let base_line = master_shape
                .and_then(|ms| self.doc.resolve_line(ms))
                .or_else(|| self.resolve_style_line(s.line_style));
            if let Some(ref mut sl) = s.line {
                if let Some(bl) = base_line {
                    if !s.present_cells.contains("LineWeight") {
                        sl.width = bl.width;
                    }
                    if !s.present_cells.contains("LineColor") {
                        sl.color = bl.color;
                    }
                    if !s.present_cells.contains("LinePattern") {
                        sl.pattern = bl.pattern;
                    }
                    if !s.present_cells.contains("LineColorTrans") {
                        sl.alpha = bl.alpha;
                    }
                    if !s.present_cells.contains("Rounding") {
                        sl.rounding = bl.rounding;
                    }
                    if !s.present_cells.contains("BeginArrow") {
                        sl.begin = bl.begin;
                    }
                    if !s.present_cells.contains("EndArrow") {
                        sl.end = bl.end;
                    }
                    if !s.present_cells.contains("LineCap") {
                        sl.cap = bl.cap;
                    }
                }
            } else if let Some(ms) = master_shape {
                if let Some(ref ml) = ms.line {
                    s.line = Some(ml.clone());
                }
            }

            // Merge partial FillStyle overrides with Master / StyleSheet base
            let base_fill = master_shape
                .and_then(|ms| self.doc.resolve_fill(ms))
                .or_else(|| self.resolve_style_fill(s.fill_style));
            if let Some(ref mut sf) = s.fill {
                if let Some(bf) = base_fill {
                    if !s.present_cells.contains("FillForegnd") {
                        sf.fg = bf.fg;
                    }
                    if !s.present_cells.contains("FillBkgnd") {
                        sf.bg = bf.bg;
                    }
                    if !s.present_cells.contains("FillPattern") {
                        sf.pattern = bf.pattern;
                    }
                    if !s.present_cells.contains("FillForegndTrans") {
                        sf.fg_alpha = bf.fg_alpha;
                    }
                    if !s.present_cells.contains("FillBkgndTrans") {
                        sf.bg_alpha = bf.bg_alpha;
                    }
                    if !s.present_cells.contains("ShdwPattern") {
                        sf.shadow = bf.shadow;
                    }
                }
            } else if let Some(ms) = master_shape {
                if let Some(ref mf) = ms.fill {
                    s.fill = Some(mf.clone());
                }
            }
        }
    }

    fn resolve_style_line(&self, style_id: Option<u32>) -> Option<LineStyle> {
        let mut sid = style_id;
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.doc.styles.get(&id) {
                if let Some(ref l) = st.line {
                    return Some(l.clone());
                }
                sid = st.line_parent;
            } else {
                break;
            }
        }
        None
    }

    fn resolve_style_fill(&self, style_id: Option<u32>) -> Option<FillStyle> {
        let mut sid = style_id;
        let mut seen = std::collections::HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.doc.styles.get(&id) {
                if let Some(ref f) = st.fill {
                    return Some(f.clone());
                }
                sid = st.fill_parent;
            } else {
                break;
            }
        }
        None
    }

    fn parse_shapes(
        &self,
        target: &mut ShapeTarget<'_>,
        shapes_elem: roxmltree::Node,
        parent_id: u32,
        part_dir: &str,
        part_rels: &HashMap<String, String>,
    ) {
        for child in shapes_elem.children() {
            if child.tag_name().name() == "Shape" {
                self.parse_shape(target, child, parent_id, part_dir, part_rels);
            }
        }
    }

    fn parse_shape(
        &self,
        target: &mut ShapeTarget<'_>,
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

        for &k in cells.keys() {
            if get_cval(&cells, k).is_some() {
                s.present_cells.insert(k.to_string());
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

        // Pre-resolve inherited Width/Height for Geometry Rel* evaluation if omitted on a Master instance
        let (geom_w, geom_h) = if (!s.present_cells.contains("Width") || !s.present_cells.contains("Height"))
            && s.master_ref.is_some()
        {
            if let Some((mid, msid)) = s.master_ref {
                if let Some(m) = self.doc.masters.iter().find(|m| m.id == mid) {
                    let ms = if msid != 0 {
                        m.shapes.get(&msid)
                    } else {
                        m.top.first()
                    };
                    if let Some(ms) = ms {
                        (
                            if s.present_cells.contains("Width") { s.width } else { ms.width },
                            if s.present_cells.contains("Height") { s.height } else { ms.height },
                        )
                    } else {
                        (s.width, s.height)
                    }
                } else {
                    (s.width, s.height)
                }
            } else {
                (s.width, s.height)
            }
        } else {
            (s.width, s.height)
        };

        if cells.contains_key("TxtPinX") {
            s.txtxform = Some(TxtXForm {
                pinx: get_cval(&cells, "TxtPinX").and_then(|v| v.parse().ok()).unwrap_or(geom_w / 2.0),
                piny: get_cval(&cells, "TxtPinY").and_then(|v| v.parse().ok()).unwrap_or(geom_h / 2.0),
                width: get_cval(&cells, "TxtWidth").and_then(|v| v.parse().ok()).unwrap_or(geom_w),
                height: get_cval(&cells, "TxtHeight").and_then(|v| v.parse().ok()).unwrap_or(geom_h),
                locx: get_cval(&cells, "TxtLocPinX").and_then(|v| v.parse().ok()).unwrap_or(geom_w / 2.0),
                locy: get_cval(&cells, "TxtLocPinY").and_then(|v| v.parse().ok()).unwrap_or(geom_h / 2.0),
                angle: get_cval(&cells, "TxtAngle").and_then(|v| v.parse().ok()).unwrap_or(0.0),
            });
        }

        s.hide_text = get_cval(&cells, "HideText").and_then(|v| v.parse::<f64>().ok()).map(|f| f as i32 != 0).unwrap_or(false);
        s.layer_member = get_cval(&cells, "LayerMember").map(|v| v.to_string());

        // Line style (trigger if any line-related cell is set)
        let has_line_cell = [
            "LineWeight",
            "LineColor",
            "LinePattern",
            "LineColorTrans",
            "Rounding",
            "BeginArrow",
            "EndArrow",
            "LineCap",
        ]
        .iter()
        .any(|k| get_cval(&cells, k).is_some());

        if has_line_cell {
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

        // Fill style (trigger if any fill-related cell is set)
        let has_fill_cell = [
            "FillForegnd",
            "FillBkgnd",
            "FillPattern",
            "FillForegndTrans",
            "FillBkgndTrans",
            "ShdwPattern",
        ]
        .iter()
        .any(|k| get_cval(&cells, k).is_some());

        if has_fill_cell {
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

        // TextBlock style
        let has_tb_cell = [
            "LeftMargin",
            "RightMargin",
            "TopMargin",
            "BottomMargin",
            "VerticalAlign",
        ]
        .iter()
        .any(|k| get_cval(&cells, k).is_some());

        if has_tb_cell {
            s.textblock = Some(TextBlock {
                left: get_cdim(&cells, "LeftMargin", 0.0),
                right: get_cdim(&cells, "RightMargin", 0.0),
                top: get_cdim(&cells, "TopMargin", 0.0),
                bottom: get_cdim(&cells, "BottomMargin", 0.0),
                valign: get_cval(&cells, "VerticalAlign")
                    .and_then(|v| v.parse::<f64>().ok())
                    .map(|f| f as u8)
                    .unwrap_or(1),
            });
        }

        // Foreign
        let offx = get_cval(&cells, "ImgOffsetX").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let offy = get_cval(&cells, "ImgOffsetY").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let fw = get_cval(&cells, "ImgWidth").and_then(|v| v.parse().ok()).unwrap_or(geom_w);
        let fh = get_cval(&cells, "ImgHeight").and_then(|v| v.parse().ok()).unwrap_or(geom_h);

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
                    let g = self.parse_geometry(sec, geom_w, geom_h);
                    if !g.rows.is_empty() {
                        s.geoms.push(g);
                    }
                } else if sec_n == "Character" {
                    let c_cells = collect_first_row_ccells(sec);
                    if !c_cells.is_empty() {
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
                    }
                } else if sec_n == "Paragraph" {
                    let p_cells = collect_first_row_ccells(sec);
                    if !p_cells.is_empty() {
                        let align = get_cval(&p_cells, "HorizAlign")
                            .and_then(|v| v.parse::<f64>().ok())
                            .map(|f| f as u8)
                            .unwrap_or(1);
                        s.paras.push(ParaStyle { count: 0, align });
                    }
                }
            }
        }

        // Text (only append text nodes to avoid duplicating <fld> text)
        for child in node.children() {
            if child.tag_name().name() == "Text" {
                let mut text_parts = Vec::new();
                for desc in child.descendants() {
                    if desc.is_text() {
                        if let Some(t) = desc.text() {
                            text_parts.push(t);
                        }
                    }
                }
                let full_text = text_parts.join("").trim().to_string();
                if !full_text.is_empty() {
                    s.text = full_text;
                }
                break;
            }
        }

        target.insert_shape(s);

        // Sub shapes
        for child in node.children() {
            if child.tag_name().name() == "Shapes" {
                self.parse_shapes(target, child, sid, part_dir, part_rels);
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
    if let Some(&(Some(v), _u)) = cells.get(name) {
        if !v.is_empty() && v != "Inh" {
            if let Ok(num) = v.parse::<f64>() {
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
    if let Some(&(Some(v), _u, _)) = cells.get(name) {
        if !v.is_empty() && v != "Inh" {
            if let Ok(num) = v.parse::<f64>() {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn build_test_vsdx(parts: &[(&str, &str)]) -> Cursor<Vec<u8>> {
        let buf = Vec::new();
        let mut zw = ZipWriter::new(Cursor::new(buf));
        let opts = SimpleFileOptions::default();
        for (name, content) in parts {
            zw.start_file(*name, opts).unwrap();
            zw.write_all(content.as_bytes()).unwrap();
        }
        zw.finish().unwrap()
    }

    #[test]
    fn test_pt_unit_not_double_divided_and_fld_text_not_duplicated() {
        let doc_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/office/visio/2012/main">
  <StyleSheets/>
</VisioDocument>"#;
        let pages_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<Pages xmlns="http://schemas.microsoft.com/office/visio/2012/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <Page ID="0" Name="Page-1">
    <PageSheet>
      <Cell N="PageWidth" V="11"/>
      <Cell N="PageHeight" V="8.5"/>
    </PageSheet>
    <Rel r:id="rId1"/>
  </Page>
</Pages>"#;
        let pages_rels = r#"<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/page" Target="page1.xml"/>
</Relationships>"#;
        let page1_xml = r##"<?xml version="1.0" encoding="utf-8"?>
<PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main">
  <Shapes>
    <Shape ID="1" Type="Shape">
      <Cell N="PinX" V="5"/>
      <Cell N="PinY" V="4"/>
      <Cell N="Width" V="2"/>
      <Cell N="Height" V="1"/>
      <Cell N="LineWeight" V="0.01" U="PT"/>
      <Section N="Character">
        <Row IX="0">
          <Cell N="Size" V="0.25" U="PT"/>
          <Cell N="Color" V="#112233"/>
        </Row>
        <Row IX="1">
          <Cell N="Size" V="0.10" U="PT"/>
        </Row>
      </Section>
      <Text>Prefix <fld IX="0">FieldVal</fld> Suffix</Text>
    </Shape>
  </Shapes>
</PageContents>"##;

        let cursor = build_test_vsdx(&[
            ("visio/document.xml", doc_xml),
            ("visio/pages/pages.xml", pages_xml),
            ("visio/pages/_rels/pages.xml.rels", pages_rels),
            ("visio/pages/page1.xml", page1_xml),
        ]);
        let doc = VsdxParser::new(cursor).unwrap().parse();
        assert_eq!(doc.pages.len(), 1);
        let s = doc.pages[0].shapes.get(&1).unwrap();
        assert!((s.line.as_ref().unwrap().width - 0.01).abs() < 1e-6);
        assert!((s.chars[0].size - 0.25).abs() < 1e-6);
        assert_eq!(s.text, "Prefix FieldVal Suffix");
    }

    #[test]
    fn test_page_master_inheritance_and_hidden_layer() {
        let doc_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<VisioDocument xmlns="http://schemas.microsoft.com/office/visio/2012/main">
  <StyleSheets/>
</VisioDocument>"#;
        let masters_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<Masters xmlns="http://schemas.microsoft.com/office/visio/2012/main"
         xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <Master ID="5" NameU="ServerBox">
    <Rel r:id="rId1"/>
  </Master>
</Masters>"#;
        let masters_rels = r#"<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/master" Target="master1.xml"/>
</Relationships>"#;
        let master1_xml = r##"<?xml version="1.0" encoding="utf-8"?>
<MasterContents xmlns="http://schemas.microsoft.com/office/visio/2012/main">
  <Shapes>
    <Shape ID="10" Type="Shape">
      <Cell N="Width" V="4.0"/>
      <Cell N="Height" V="2.0"/>
      <Cell N="LocPinX" V="2.0"/>
      <Cell N="LocPinY" V="1.0"/>
      <Cell N="LineColor" V="#112233"/>
      <Cell N="LineWeight" V="0.03"/>
      <Cell N="EndArrow" V="4"/>
    </Shape>
  </Shapes>
</MasterContents>"##;
        let pages_xml = r#"<?xml version="1.0" encoding="utf-8"?>
<Pages xmlns="http://schemas.microsoft.com/office/visio/2012/main"
       xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <Page ID="0" Name="Arch">
    <PageSheet>
      <Cell N="PageWidth" V="11"/>
      <Cell N="PageHeight" V="8.5"/>
      <Section N="Layer">
        <Row IX="0"><Cell N="Visible" V="1"/></Row>
        <Row IX="1"><Cell N="Visible" V="0"/></Row>
      </Section>
    </PageSheet>
    <Rel r:id="rId1"/>
  </Page>
</Pages>"#;
        let pages_rels = r#"<?xml version="1.0" encoding="utf-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.microsoft.com/visio/2010/relationships/page" Target="page1.xml"/>
</Relationships>"#;
        let page1_xml = r##"<?xml version="1.0" encoding="utf-8"?>
<PageContents xmlns="http://schemas.microsoft.com/office/visio/2012/main">
  <Shapes>
    <Shape ID="1" Type="Shape" Master="5">
      <Cell N="PinX" V="5"/>
      <Cell N="PinY" V="4"/>
      <Cell N="LineColor" V="#ff0000"/>
      <Cell N="LayerMember" V="0"/>
    </Shape>
    <Shape ID="2" Type="Shape">
      <Cell N="PinX" V="2"/>
      <Cell N="PinY" V="2"/>
      <Cell N="Width" V="1"/>
      <Cell N="Height" V="1"/>
      <Cell N="LayerMember" V="1"/>
    </Shape>
  </Shapes>
</PageContents>"##;

        let cursor = build_test_vsdx(&[
            ("visio/document.xml", doc_xml),
            ("visio/masters/masters.xml", masters_xml),
            ("visio/masters/_rels/masters.xml.rels", masters_rels),
            ("visio/masters/master1.xml", master1_xml),
            ("visio/pages/pages.xml", pages_xml),
            ("visio/pages/_rels/pages.xml.rels", pages_rels),
            ("visio/pages/page1.xml", page1_xml),
        ]);
        let doc = VsdxParser::new(cursor).unwrap().parse();
        let page = &doc.pages[0];
        let s1 = page.shapes.get(&1).unwrap();
        assert!(!s1.hidden);
        assert!((s1.width - 4.0).abs() < 1e-6);
        assert!((s1.height - 2.0).abs() < 1e-6);
        assert!((s1.locx - 2.0).abs() < 1e-6);
        let l1 = s1.line.as_ref().unwrap();
        assert_eq!(l1.color, (255, 0, 0));
        assert_eq!(l1.end, 4);
        assert!((l1.width - 0.03).abs() < 1e-6);

        let s2 = page.shapes.get(&2).unwrap();
        assert!(s2.hidden);
    }
}
