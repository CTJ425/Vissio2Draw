use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
pub struct LineStyle {
    pub width: f64,
    pub color: (u8, u8, u8),
    pub alpha: f64,
    pub pattern: u32,
    pub rounding: f64,
    pub begin: u8,
    pub end: u8,
    pub cap: u8,
}

#[derive(Debug, Clone)]
pub struct FillStyle {
    pub fg: (u8, u8, u8),
    pub fg_alpha: f64,
    pub bg: (u8, u8, u8),
    pub bg_alpha: f64,
    pub pattern: u32,
    pub shadow: u8,
}

#[derive(Debug, Clone)]
pub struct TextBlock {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
    pub valign: u8,
}

#[derive(Debug, Clone)]
pub struct CharStyle {
    pub count: u32,
    pub font: String,
    pub color: (u8, u8, u8),
    pub alpha: f64,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone)]
pub struct ParaStyle {
    pub count: u32,
    pub align: u8,
}

#[derive(Debug, Clone)]
pub struct TxtXForm {
    pub pinx: f64,
    pub piny: f64,
    pub width: f64,
    pub height: f64,
    pub locx: f64,
    pub locy: f64,
    pub angle: f64,
}

#[derive(Debug, Clone)]
pub struct Foreign {
    pub data: Vec<u8>,
    pub offx: f64,
    pub offy: f64,
    pub w: f64,
    pub h: f64,
    pub ftype: u16,
    pub fformat: u32,
    pub ole: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum ShapeData {
    Poly {
        xt: u8,
        yt: u8,
        pts: Vec<(f64, f64)>,
    },
    Nurbs {
        xt: u8,
        yt: u8,
        deg: u16,
        last_knot: f64,
        pts: Vec<(f64, f64)>,
        knots: Vec<f64>,
        weights: Vec<f64>,
    },
}

#[derive(Debug, Clone)]
pub enum GeomRow {
    M(f64, f64),
    L(f64, f64),
    A(f64, f64, f64),
    E(f64, f64, f64, f64, f64, f64),
    EA(f64, f64, f64, f64, f64, f64),
    SS(f64, f64),
    SK(f64, f64),
    P(f64, f64, u8, u8, Vec<(f64, f64)>),
    N(f64, f64, u8, u8, u16, Vec<(f64, f64)>, Vec<f64>, Vec<f64>),
    BZ(f64, f64, f64, f64, f64, f64),
    QB(f64, f64, f64, f64),
    PREF(f64, f64, u32),
    NREF(f64, f64, f64, f64, f64, f64, u32),
}

#[derive(Debug, Clone, Default)]
pub struct Geom {
    pub no_fill: bool,
    pub no_line: bool,
    pub no_show: bool,
    pub rows: Vec<(u32, GeomRow)>,
    pub order: Option<Vec<u32>>,
}

impl Geom {
    pub fn ordered_rows(&self) -> Vec<GeomRow> {
        if let Some(ref order) = self.order {
            let mut by_id: HashMap<u32, GeomRow> = HashMap::new();
            for (rid, row) in &self.rows {
                by_id.entry(*rid).or_insert_with(|| row.clone());
            }
            let mut out = Vec::new();
            for id in order {
                if let Some(r) = by_id.remove(id) {
                    out.push(r);
                }
            }
            let mut remaining: Vec<(u32, GeomRow)> = by_id.into_iter().collect();
            remaining.sort_by_key(|kv| kv.0);
            for (_, r) in remaining {
                out.push(r);
            }
            out
        } else {
            self.rows.iter().map(|(_, r)| r.clone()).collect()
        }
    }
}

#[derive(Debug, Clone)]
pub struct Style {
    pub id: u32,
    pub name: String,
    pub line_parent: Option<u32>,
    pub fill_parent: Option<u32>,
    pub text_parent: Option<u32>,
    pub line: Option<LineStyle>,
    pub fill: Option<FillStyle>,
    pub textblock: Option<TextBlock>,
    pub char: Option<CharStyle>,
    pub para: Option<ParaStyle>,
}

impl Style {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            name: String::new(),
            line_parent: None,
            fill_parent: None,
            text_parent: None,
            line: None,
            fill: None,
            textblock: None,
            char: None,
            para: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Shape {
    pub id: u32,
    pub shape_type: String,
    pub name: String,
    pub parent: u32,
    pub pinx: f64,
    pub piny: f64,
    pub width: f64,
    pub height: f64,
    pub locx: f64,
    pub locy: f64,
    pub angle: f64,
    pub flipx: bool,
    pub flipy: bool,
    pub xform1d: Option<[f64; 4]>,
    pub txtxform: Option<TxtXForm>,
    pub geoms: Vec<Geom>,
    pub line: Option<LineStyle>,
    pub fill: Option<FillStyle>,
    pub textblock: Option<TextBlock>,
    pub chars: Vec<CharStyle>,
    pub paras: Vec<ParaStyle>,
    pub text: String,
    pub hide_text: bool,
    pub foreign: Option<Foreign>,
    pub line_style: Option<u32>,
    pub fill_style: Option<u32>,
    pub text_style: Option<u32>,
    pub children: Vec<Shape>,
    pub child_order: Option<Vec<u32>>,
    pub shape_data: HashMap<u32, ShapeData>,
    pub hidden: bool,
    pub master_ref: Option<(u32, u32)>,
    pub internal_ids: HashMap<u32, u32>,
    pub internal_order: Option<Vec<u32>>,
    pub seq: usize,
    pub present_cells: HashSet<String>,
    pub layer_member: Option<String>,
}

impl Shape {
    pub fn new(id: u32) -> Self {
        Self {
            id,
            shape_type: "Shape".to_string(),
            name: String::new(),
            parent: 0,
            pinx: 0.0,
            piny: 0.0,
            width: 0.0,
            height: 0.0,
            locx: 0.0,
            locy: 0.0,
            angle: 0.0,
            flipx: false,
            flipy: false,
            xform1d: None,
            txtxform: None,
            geoms: Vec::new(),
            line: None,
            fill: None,
            textblock: None,
            chars: Vec::new(),
            paras: Vec::new(),
            text: String::new(),
            hide_text: false,
            foreign: None,
            line_style: None,
            fill_style: None,
            text_style: None,
            children: Vec::new(),
            child_order: None,
            shape_data: HashMap::new(),
            hidden: false,
            master_ref: None,
            internal_ids: HashMap::new(),
            internal_order: None,
            seq: 0,
            present_cells: HashSet::new(),
            layer_member: None,
        }
    }
}

/// Build a hierarchical shape tree from flat shape map while preserving document Z-order.
pub fn build_shape_tree(shapes: &HashMap<u32, Shape>, order: Option<&[u32]>) -> Vec<Shape> {
    let mut parent_to_children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut tops = Vec::new();

    for s in shapes.values() {
        if s.parent != 0 && s.parent != s.id && shapes.contains_key(&s.parent) {
            parent_to_children.entry(s.parent).or_default().push(s.id);
        } else {
            tops.push(s.id);
        }
    }

    fn order_ids(ids: &mut [u32], order: Option<&[u32]>, shapes: &HashMap<u32, Shape>) {
        let pos: HashMap<u32, usize> = order
            .map(|ord| ord.iter().enumerate().map(|(i, &id)| (id, i)).collect())
            .unwrap_or_default();
        ids.sort_by_key(|id| {
            let ord_idx = pos.get(id).copied().unwrap_or(usize::MAX);
            let seq = shapes.get(id).map(|s| s.seq).unwrap_or(usize::MAX);
            (ord_idx, seq)
        });
    }

    fn assemble(
        sid: u32,
        shapes: &HashMap<u32, Shape>,
        parent_to_children: &HashMap<u32, Vec<u32>>,
    ) -> Option<Shape> {
        let s = shapes.get(&sid)?;
        let mut node = s.clone();
        node.children.clear();
        if let Some(child_ids) = parent_to_children.get(&sid) {
            let mut c_ids = child_ids.clone();
            order_ids(&mut c_ids, s.child_order.as_deref(), shapes);
            for cid in c_ids {
                if let Some(child_node) = assemble(cid, shapes, parent_to_children) {
                    node.children.push(child_node);
                }
            }
        }
        Some(node)
    }

    order_ids(&mut tops, order, shapes);
    let mut top_shapes = Vec::new();
    for tid in tops {
        if let Some(node) = assemble(tid, shapes, &parent_to_children) {
            top_shapes.push(node);
        }
    }
    top_shapes
}

#[derive(Debug, Clone)]
pub struct Connect {
    pub from_sheet: u32,
    pub from_cell: String,
    pub to_sheet: u32,
    pub to_cell: String,
}

#[derive(Debug, Clone)]
pub struct Page {
    pub id: u32,
    pub name: String,
    pub width_in: f64,
    pub height_in: f64,
    pub is_background: bool,
    pub shapes: HashMap<u32, Shape>,
    pub order: Option<Vec<u32>>,
    pub top: Vec<Shape>,
    pub connects: Vec<Connect>,
    next_seq: usize,
}

impl Page {
    pub fn new(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            width_in: 11.0,
            height_in: 8.5,
            is_background: false,
            shapes: HashMap::new(),
            order: None,
            top: Vec::new(),
            connects: Vec::new(),
            next_seq: 0,
        }
    }

    pub fn insert_shape(&mut self, mut s: Shape) {
        s.seq = self.next_seq;
        self.next_seq += 1;
        self.shapes.insert(s.id, s);
    }

    pub fn build_tree(&mut self) {
        self.top = build_shape_tree(&self.shapes, self.order.as_deref());
    }
}

#[derive(Debug, Clone)]
pub struct Master {
    pub id: u32,
    pub name: String,
    pub shapes: HashMap<u32, Shape>,
    pub order: Option<Vec<u32>>,
    pub top: Vec<Shape>,
    pub icon: Option<Vec<u8>>,
    next_seq: usize,
}

impl Master {
    pub fn new(id: u32, name: String) -> Self {
        Self {
            id,
            name,
            shapes: HashMap::new(),
            order: None,
            top: Vec::new(),
            icon: None,
            next_seq: 0,
        }
    }

    pub fn insert_shape(&mut self, mut s: Shape) {
        s.seq = self.next_seq;
        self.next_seq += 1;
        self.shapes.insert(s.id, s);
    }

    pub fn build_tree(&mut self) {
        self.top = build_shape_tree(&self.shapes, self.order.as_deref());
    }
}

#[derive(Debug, Clone, Default)]
pub struct Document {
    pub masters: Vec<Master>,
    pub pages: Vec<Page>,
    pub styles: HashMap<u32, Style>,
    pub theme: Option<String>,
    pub source: String,
}

impl Document {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn resolve_line(&self, shape: &Shape) -> Option<LineStyle> {
        if let Some(ref l) = shape.line {
            return Some(l.clone());
        }
        let mut sid = shape.line_style;
        let mut seen = HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.styles.get(&id) {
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

    pub fn resolve_fill(&self, shape: &Shape) -> Option<FillStyle> {
        if let Some(ref f) = shape.fill {
            return Some(f.clone());
        }
        let mut sid = shape.fill_style;
        let mut seen = HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.styles.get(&id) {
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

    pub fn resolve_textblock(&self, shape: &Shape) -> Option<TextBlock> {
        if let Some(ref tb) = shape.textblock {
            return Some(tb.clone());
        }
        let mut sid = shape.text_style;
        let mut seen = HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.styles.get(&id) {
                if let Some(ref tb) = st.textblock {
                    return Some(tb.clone());
                }
                sid = st.text_parent;
            } else {
                break;
            }
        }
        None
    }

    pub fn resolve_char(&self, shape: &Shape) -> Option<CharStyle> {
        if let Some(c) = shape.chars.first() {
            return Some(c.clone());
        }
        let mut sid = shape.text_style;
        let mut seen = HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.styles.get(&id) {
                if let Some(ref c) = st.char {
                    return Some(c.clone());
                }
                sid = st.text_parent;
            } else {
                break;
            }
        }
        None
    }

    pub fn resolve_para(&self, shape: &Shape) -> Option<ParaStyle> {
        if let Some(p) = shape.paras.first() {
            return Some(p.clone());
        }
        let mut sid = shape.text_style;
        let mut seen = HashSet::new();
        while let Some(id) = sid {
            if !seen.insert(id) {
                break;
            }
            if let Some(st) = self.styles.get(&id) {
                if let Some(ref p) = st.para {
                    return Some(p.clone());
                }
                sid = st.text_parent;
            } else {
                break;
            }
        }
        None
    }
}
