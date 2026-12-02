use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

use base64::Engine;

use crate::model::{Document, Geom, GeomRow, Master, Page, Shape};
use crate::render::{escape_xml, render_master_svg_detailed, RenderedMaster};

/// Standard draw.io canvas scale for architecture diagrams (96 px per inch).
pub const DIAGRAM_PX_PER_INCH: f64 = 96.0;

#[derive(Debug, Clone)]
pub struct Transform2D {
    pinx: f64,
    piny: f64,
    locx: f64,
    locy: f64,
    angle: f64,
    flipx: bool,
    flipy: bool,
}

impl Transform2D {
    fn from_shape(s: &Shape) -> Self {
        Self {
            pinx: s.pinx,
            piny: s.piny,
            locx: s.locx,
            locy: s.locy,
            angle: s.angle,
            flipx: s.flipx,
            flipy: s.flipy,
        }
    }
}

fn apply_transform_chain(chain: &[Transform2D], mut x: f64, mut y: f64) -> (f64, f64) {
    for t in chain {
        x -= t.locx;
        y -= t.locy;
        if t.flipx {
            x = -x;
        }
        if t.flipy {
            y = -y;
        }
        if t.angle != 0.0 {
            let ca = t.angle.cos();
            let sa = t.angle.sin();
            let nx = x * ca - y * sa;
            let ny = x * sa + y * ca;
            x = nx;
            y = ny;
        }
        x += t.pinx;
        y += t.piny;
    }
    (x, y)
}

fn visio_to_drawio(vx: f64, vy: f64, page_h_in: f64, px_per_inch: f64) -> (f64, f64) {
    (vx * px_per_inch, (page_h_in - vy) * px_per_inch)
}

fn rgb_hex(c: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
}

fn escape_drawio_label(text: &str) -> String {
    let escaped = escape_xml(text.trim());
    escaped.replace("\r\n", "\n").replace('\n', "&lt;br&gt;")
}

/// Collect visible text from a shape or its nested children (used for Master instance text overrides).
fn collect_shape_text(s: &Shape) -> String {
    if !s.hide_text && !s.text.trim().is_empty() {
        return s.text.trim().to_string();
    }
    let mut parts = Vec::new();
    for c in &s.children {
        let sub = collect_shape_text(c);
        if !sub.is_empty() {
            parts.push(sub);
        }
    }
    parts.join("\n")
}

/// Register a shape ID and all its descendant sub-shape IDs to the emitted draw.io cell ID.
fn register_descendant_ids(s: &Shape, cell_id: &str, map: &mut HashMap<u32, String>) {
    map.insert(s.id, cell_id.to_string());
    for c in &s.children {
        register_descendant_ids(c, cell_id, map);
    }
}

/// Determine whether a Master represents a simple primitive (single rect or ellipse)
/// that is better emitted as a native editable draw.io shape rather than an embedded SVG image.
fn is_simple_primitive_master(master: &Master) -> bool {
    if master.shapes.len() != 1 || master.top.len() != 1 {
        return false;
    }
    let s = &master.top[0];
    if s.foreign.is_some() || s.geoms.len() > 1 {
        return false;
    }
    if s.geoms.is_empty() {
        return true;
    }
    let g = &s.geoms[0];
    if g.no_show {
        return true;
    }
    let rows = g.ordered_rows();
    if rows.len() == 1 && matches!(rows[0], GeomRow::E(..)) {
        return true;
    }
    // Check if rows form a simple 4-5 vertex MoveTo/LineTo axis-aligned rectangle
    if rows.len() >= 4 && rows.len() <= 5 {
        let all_ml = rows
            .iter()
            .all(|r| matches!(r, GeomRow::M(..) | GeomRow::L(..)));
        if all_ml {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for r in &rows {
                if let GeomRow::M(x, y) | GeomRow::L(x, y) = r {
                    xs.push(*x);
                    ys.push(*y);
                }
            }
            let min_x = xs.iter().copied().fold(f64::INFINITY, f64::min);
            let max_x = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
            let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let tol = 1e-3;
            let axis_aligned = xs.iter().all(|&x| (x - min_x).abs() < tol || (x - max_x).abs() < tol)
                && ys.iter().all(|&y| (y - min_y).abs() < tol || (y - max_y).abs() < tol);
            if axis_aligned && (max_x - min_x) > tol && (max_y - min_y) > tol {
                return true;
            }
        }
    }
    false
}

fn is_ellipse_geom(geoms: &[Geom]) -> bool {
    for g in geoms {
        if g.no_show {
            continue;
        }
        let rows = g.ordered_rows();
        if rows.len() == 1 && matches!(rows[0], GeomRow::E(..)) {
            return true;
        }
    }
    false
}

fn is_open_polyline(geoms: &[Geom]) -> bool {
    for g in geoms {
        if g.no_show {
            continue;
        }
        let rows = g.ordered_rows();
        if rows.len() >= 2 {
            let first = rows.first();
            let last = rows.last();
            if let (Some(GeomRow::M(x0, y0)), Some(GeomRow::L(x1, y1))) = (first, last) {
                if (x0 - x1).hypot(y0 - y1) > 1e-3 {
                    return true;
                }
            } else {
                return true;
            }
        }
    }
    false
}

/// Determine whether a page shape should be exported as a 1D edge/connector instead of a 2D vertex.
fn is_connector_shape(
    s: &Shape,
    connect_from_ids: &HashSet<u32>,
    master_map: &HashMap<u32, &Master>,
) -> bool {
    if s.xform1d.is_none() {
        return false;
    }
    // VisioCafe rack equipment masters often define BeginX/EndX for rack-rail snapping,
    // but they are 2D icon vertices, never connectors.
    if let Some((mid, _)) = s.master_ref {
        if let Some(m) = master_map.get(&mid) {
            if !is_simple_primitive_master(m) {
                return false;
            }
        }
    }
    connect_from_ids.contains(&s.id) || s.height.abs() < 1e-3 || is_open_polyline(&s.geoms)
}

fn map_visio_arrow(code: u8) -> &'static str {
    match code {
        0 => "none",
        1 => "open",
        2 => "block",
        3 => "open",
        4 => "classic",
        5 => "classic",
        9 | 10 => "oval",
        11 | 22 => "diamond",
        13 => "block",
        _ => "classic",
    }
}

/// Compute draw.io top-left (x, y, w, h) in pixels for a complex Master icon instance,
/// using the Master's computed visual bounding box and safe scaling for degenerate dimensions.
pub fn compute_master_icon_box_px(
    s: &Shape,
    master: &Master,
    rm: &RenderedMaster,
    chain_prefix: &[Transform2D],
    page_h_in: f64,
    px_per_inch: f64,
) -> (f64, f64, f64, f64, f64) {
    let (mw, mh, mp_x, mp_y) = if let Some(mtop) = master.top.first() {
        (mtop.width, mtop.height, mtop.pinx, mtop.piny)
    } else {
        (rm.width_in, rm.height_in, rm.min_x + rm.width_in * 0.5, rm.min_y + rm.height_in * 0.5)
    };

    let sx_opt = if mw.abs() > 1e-4 && s.width.abs() > 1e-4 {
        Some(s.width / mw)
    } else {
        None
    };
    let sy_opt = if mh.abs() > 1e-4 && s.height.abs() > 1e-4 {
        Some(s.height / mh)
    } else {
        None
    };

    let (sx, sy) = match (sx_opt, sy_opt) {
        (Some(sx), Some(sy)) => (sx, sy),
        (Some(sx), None) => (sx, sx),
        (None, Some(sy)) => (sy, sy),
        (None, None) => (1.0, 1.0),
    };

    let mut dx0 = (rm.min_x - mp_x) * sx;
    let mut dx1 = (rm.max_x - mp_x) * sx;
    let mut dy0 = (rm.min_y - mp_y) * sy;
    let mut dy1 = (rm.max_y - mp_y) * sy;

    if s.flipx {
        let nx0 = -dx1;
        let nx1 = -dx0;
        dx0 = nx0;
        dx1 = nx1;
    }
    if s.flipy {
        let ny0 = -dy1;
        let ny1 = -dy0;
        dy0 = ny0;
        dy1 = ny1;
    }

    let bw_in = (dx1 - dx0).abs().max(1e-3);
    let bh_in = (dy1 - dy0).abs().max(1e-3);
    let local_cx = (dx0 + dx1) * 0.5;
    let local_cy = (dy0 + dy1) * 0.5;

    // Rotate local center around shape pin by s.angle, then apply any parent group chain
    let mut self_chain = Vec::with_capacity(chain_prefix.len() + 1);
    self_chain.push(Transform2D {
        pinx: s.pinx,
        piny: s.piny,
        locx: 0.0,
        locy: 0.0,
        angle: s.angle,
        flipx: false,
        flipy: false,
    });
    self_chain.extend_from_slice(chain_prefix);

    let (page_cx, page_cy) = apply_transform_chain(&self_chain, local_cx, local_cy);
    let total_angle: f64 = s.angle + chain_prefix.iter().map(|t| t.angle).sum::<f64>();

    let (draw_cx, draw_cy) = visio_to_drawio(page_cx, page_cy, page_h_in, px_per_inch);
    let w_px = (bw_in * px_per_inch).max(1.0);
    let h_px = (bh_in * px_per_inch).max(1.0);
    let x_px = draw_cx - w_px * 0.5;
    let y_px = draw_cy - h_px * 0.5;

    (x_px, y_px, w_px, h_px, total_angle)
}

/// Build the draw.io `style` attribute for an embedded SVG image cell.
/// Important: omits `;base64` inside `data:image/svg+xml,<b64>` so mxGraph does not split on `;`.
pub fn build_svg_image_style(
    svg_bytes: &[u8],
    angle_rad: f64,
    flipx: bool,
    flipy: bool,
) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(svg_bytes);
    let mut style = format!(
        "shape=image;verticalLabelPosition=bottom;labelBackgroundColor=default;verticalAlign=top;aspect=fixed;imageAspect=0;html=1;image=data:image/svg+xml,{};",
        b64
    );
    if angle_rad.abs() > 1e-4 {
        style.push_str(&format!("rotation={:.2};", -angle_rad.to_degrees()));
    }
    if flipx {
        style.push_str("flipH=1;");
    }
    if flipy {
        style.push_str("flipV=1;");
    }
    style
}

fn build_native_vertex_style(doc: &Document, s: &Shape, total_angle: f64, px_per_inch: f64) -> String {
    let mut parts: Vec<String> = Vec::new();

    let is_ellipse = is_ellipse_geom(&s.geoms);
    let line = doc.resolve_line(s);
    let fill = doc.resolve_fill(s);
    let tb = doc.resolve_textblock(s);
    let ch = doc.resolve_char(s);
    let para = doc.resolve_para(s);

    let has_visible_fill = fill
        .as_ref()
        .map(|f| f.pattern != 0 && f.fg_alpha > 0.01)
        .unwrap_or(false);
    let has_visible_line = line
        .as_ref()
        .map(|l| l.pattern != 0 && l.alpha > 0.01 && l.width > 0.0)
        .unwrap_or(false);

    if is_ellipse {
        parts.push("ellipse".to_string());
    } else if !has_visible_fill && !has_visible_line && !s.text.trim().is_empty() {
        parts.push("text".to_string());
    }

    if let Some(ref l) = line {
        if l.rounding > 0.0 && !is_ellipse {
            parts.push("rounded=1".to_string());
        } else {
            parts.push("rounded=0".to_string());
        }
        if l.pattern == 0 || l.alpha <= 0.01 {
            parts.push("strokeColor=none".to_string());
        } else {
            parts.push(format!("strokeColor={}", rgb_hex(l.color)));
            let sw = (l.width * px_per_inch).max(0.5);
            parts.push(format!("strokeWidth={:.2}", sw));
            if l.alpha < 0.99 {
                parts.push(format!("strokeOpacity={}", (l.alpha * 100.0).round() as i32));
            }
            if l.pattern >= 2 {
                parts.push("dashed=1".to_string());
            }
        }
    } else {
        parts.push("rounded=0".to_string());
        parts.push("strokeColor=none".to_string());
    }

    if let Some(ref f) = fill {
        if f.pattern == 0 || f.fg_alpha <= 0.01 {
            parts.push("fillColor=none".to_string());
        } else {
            parts.push(format!("fillColor={}", rgb_hex(f.fg)));
            if f.fg_alpha < 0.99 {
                parts.push(format!("fillOpacity={}", (f.fg_alpha * 100.0).round() as i32));
            }
        }
    } else {
        parts.push("fillColor=none".to_string());
    }

    parts.push("whiteSpace=wrap".to_string());
    parts.push("html=1".to_string());

    if let Some(ref c) = ch {
        let pt_size = (c.size * 72.0).round().clamp(6.0, 144.0) as i32;
        parts.push(format!("fontSize={}", pt_size));
        parts.push(format!("fontColor={}", rgb_hex(c.color)));
        let mut fstyle = 0;
        if c.bold {
            fstyle |= 1;
        }
        if c.italic {
            fstyle |= 2;
        }
        if c.underline {
            fstyle |= 4;
        }
        if fstyle != 0 {
            parts.push(format!("fontStyle={}", fstyle));
        }
        if !c.font.is_empty() && !c.font.chars().all(|ch| ch.is_ascii_digit()) {
            parts.push(format!("fontFamily={}", c.font.replace(';', "")));
        }
    }

    if let Some(ref p) = para {
        let align = match p.align {
            0 => "left",
            2 => "right",
            _ => "center",
        };
        parts.push(format!("align={}", align));
    }

    if let Some(ref tb) = tb {
        let valign = match tb.valign {
            0 => "top",
            2 => "bottom",
            _ => "middle",
        };
        parts.push(format!("verticalAlign={}", valign));
    }

    if total_angle.abs() > 1e-4 {
        parts.push(format!("rotation={:.2}", -total_angle.to_degrees()));
    }
    if s.flipx {
        parts.push("flipH=1".to_string());
    }
    if s.flipy {
        parts.push("flipV=1".to_string());
    }

    let mut joined = parts.join(";");
    joined.push(';');
    joined
}

struct PageExportCtx<'a> {
    doc: &'a Document,
    master_map: &'a HashMap<u32, &'a Master>,
    svg_cache: &'a mut HashMap<(u32, bool), RenderedMaster>,
    dpi: u32,
    px_per_inch: f64,
    page_h_in: f64,
    connect_from_ids: &'a HashSet<u32>,
    emitted_bounds: HashMap<String, (f64, f64, f64, f64)>,
    shape_to_cell: HashMap<u32, String>,
    xml_cells: Vec<String>,
    edge_shapes: Vec<(Shape, Vec<Transform2D>)>,
}

impl<'a> PageExportCtx<'a> {
    fn get_or_render_master(&mut self, mid: u32, suppress_text: bool) -> Option<RenderedMaster> {
        if let Some(rm) = self.svg_cache.get(&(mid, suppress_text)) {
            return Some(rm.clone());
        }
        let m = self.master_map.get(&mid)?;
        let rm = render_master_svg_detailed(self.doc, m, self.dpi, suppress_text);
        self.svg_cache.insert((mid, suppress_text), rm.clone());
        Some(rm)
    }

    fn emit_vertex_shape(&mut self, s: &Shape, chain_prefix: &[Transform2D]) {
        if s.hidden || s.shape_type == "Guide" {
            return;
        }
        if chain_prefix.is_empty() && is_connector_shape(s, self.connect_from_ids, self.master_map) {
            self.edge_shapes.push((s.clone(), chain_prefix.to_vec()));
            return;
        }

        // Non-Master user Group: flatten child shapes into page space
        if s.master_ref.is_none() && s.shape_type == "Group" && !s.children.is_empty() {
            let mut next_chain = Vec::with_capacity(chain_prefix.len() + 1);
            next_chain.push(Transform2D::from_shape(s));
            next_chain.extend_from_slice(chain_prefix);
            for child in &s.children {
                self.emit_vertex_shape(child, &next_chain);
            }
            return;
        }

        let cell_id = format!("v_{}", s.id);

        // Case A: Master-referenced shape
        if let Some((mid, _)) = s.master_ref {
            if let Some(&master) = self.master_map.get(&mid) {
                if !is_simple_primitive_master(master) {
                    let label_text = collect_shape_text(s);
                    let suppress_text = !label_text.is_empty();
                    if let Some(rm) = self.get_or_render_master(mid, suppress_text) {
                        let (x_px, y_px, w_px, h_px, total_angle) = compute_master_icon_box_px(
                            s,
                            master,
                            &rm,
                            chain_prefix,
                            self.page_h_in,
                            self.px_per_inch,
                        );
                        let style = build_svg_image_style(&rm.svg_bytes, total_angle, s.flipx, s.flipy);
                        let label = escape_drawio_label(&label_text);

                        self.emitted_bounds
                            .insert(cell_id.clone(), (x_px, y_px, w_px, h_px));
                        register_descendant_ids(s, &cell_id, &mut self.shape_to_cell);

                        self.xml_cells.push(format!(
                            r#"        <mxCell id="{}" value="{}" style="{}" vertex="1" parent="1"><mxGeometry x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" as="geometry"/></mxCell>"#,
                            cell_id, label, style, x_px, y_px, w_px, h_px
                        ));
                        return;
                    }
                }
            }
        }

        // Case B: Page-level ForeignData shape (no Master)
        if s.foreign.is_some() {
            let mut synth = Master::new(0, s.name.clone());
            let mut local_s = s.clone();
            local_s.parent = 0;
            local_s.pinx = local_s.width * 0.5;
            local_s.piny = local_s.height * 0.5;
            local_s.locx = local_s.width * 0.5;
            local_s.locy = local_s.height * 0.5;
            local_s.angle = 0.0;
            local_s.flipx = false;
            local_s.flipy = false;
            synth.insert_shape(local_s);
            synth.build_tree();

            let label_text = collect_shape_text(s);
            let rm = render_master_svg_detailed(self.doc, &synth, self.dpi, !label_text.is_empty());
            let (x_px, y_px, w_px, h_px, total_angle) = compute_master_icon_box_px(
                s,
                &synth,
                &rm,
                chain_prefix,
                self.page_h_in,
                self.px_per_inch,
            );
            let style = build_svg_image_style(&rm.svg_bytes, total_angle, s.flipx, s.flipy);
            let label = escape_drawio_label(&label_text);

            self.emitted_bounds
                .insert(cell_id.clone(), (x_px, y_px, w_px, h_px));
            register_descendant_ids(s, &cell_id, &mut self.shape_to_cell);

            self.xml_cells.push(format!(
                r#"        <mxCell id="{}" value="{}" style="{}" vertex="1" parent="1"><mxGeometry x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" as="geometry"/></mxCell>"#,
                cell_id, label, style, x_px, y_px, w_px, h_px
            ));
            return;
        }

        // Case C: Native 2D shape (rect / ellipse / text box)
        let mut self_chain = Vec::with_capacity(chain_prefix.len() + 1);
        self_chain.push(Transform2D::from_shape(s));
        self_chain.extend_from_slice(chain_prefix);

        let (page_cx, page_cy) = apply_transform_chain(&self_chain, s.width * 0.5, s.height * 0.5);
        let (draw_cx, draw_cy) = visio_to_drawio(page_cx, page_cy, self.page_h_in, self.px_per_inch);
        let w_px = (s.width.abs() * self.px_per_inch).max(1.0);
        let h_px = (s.height.abs() * self.px_per_inch).max(1.0);
        let x_px = draw_cx - w_px * 0.5;
        let y_px = draw_cy - h_px * 0.5;
        let total_angle = s.angle + chain_prefix.iter().map(|t| t.angle).sum::<f64>();

        let style = build_native_vertex_style(self.doc, s, total_angle, self.px_per_inch);
        let label = escape_drawio_label(&collect_shape_text(s));

        self.emitted_bounds
            .insert(cell_id.clone(), (x_px, y_px, w_px, h_px));
        register_descendant_ids(s, &cell_id, &mut self.shape_to_cell);

        self.xml_cells.push(format!(
            r#"        <mxCell id="{}" value="{}" style="{}" vertex="1" parent="1"><mxGeometry x="{:.2}" y="{:.2}" width="{:.2}" height="{:.2}" as="geometry"/></mxCell>"#,
            cell_id, label, style, x_px, y_px, w_px, h_px
        ));
    }

    fn emit_edges(&mut self, page: &Page) {
        let mut conn_src: HashMap<u32, u32> = HashMap::new();
        let mut conn_dst: HashMap<u32, u32> = HashMap::new();
        for c in &page.connects {
            if c.from_cell == "BeginX" || c.from_cell == "BeginY" {
                conn_src.insert(c.from_sheet, c.to_sheet);
            } else if c.from_cell == "EndX" || c.from_cell == "EndY" {
                conn_dst.insert(c.from_sheet, c.to_sheet);
            }
        }

        let edges = std::mem::take(&mut self.edge_shapes);
        for (s, chain_prefix) in edges {
            let [bx_in, by_in, ex_in, ey_in] = match s.xform1d {
                Some(x) => x,
                None => continue,
            };

            let (bx_page, by_page) = apply_transform_chain(&chain_prefix, bx_in, by_in);
            let (ex_page, ey_page) = apply_transform_chain(&chain_prefix, ex_in, ey_in);
            let (bx_px, by_px) = visio_to_drawio(bx_page, by_page, self.page_h_in, self.px_per_inch);
            let (ex_px, ey_px) = visio_to_drawio(ex_page, ey_page, self.page_h_in, self.px_per_inch);

            let src_cell = conn_src
                .get(&s.id)
                .and_then(|tid| self.shape_to_cell.get(tid))
                .cloned();
            let dst_cell = conn_dst
                .get(&s.id)
                .and_then(|tid| self.shape_to_cell.get(tid))
                .cloned();

            let mut style_parts = vec!["edgeStyle=none".to_string(), "html=1".to_string()];

            if let Some(ref l) = self.doc.resolve_line(&s) {
                if l.rounding > 0.0 {
                    style_parts.push("rounded=1".to_string());
                } else {
                    style_parts.push("rounded=0".to_string());
                }
                if l.pattern == 0 || l.alpha <= 0.01 {
                    style_parts.push("strokeColor=none".to_string());
                } else {
                    style_parts.push(format!("strokeColor={}", rgb_hex(l.color)));
                    let sw = (l.width * self.px_per_inch).max(0.5);
                    style_parts.push(format!("strokeWidth={:.2}", sw));
                    if l.alpha < 0.99 {
                        style_parts.push(format!("strokeOpacity={}", (l.alpha * 100.0).round() as i32));
                    }
                    if l.pattern >= 2 {
                        style_parts.push("dashed=1".to_string());
                    }
                }
                style_parts.push(format!("startArrow={}", map_visio_arrow(l.begin)));
                style_parts.push(format!("endArrow={}", map_visio_arrow(l.end)));
                if l.begin != 0 {
                    style_parts.push(format!("startFill={}", if matches!(l.begin, 1 | 3) { 0 } else { 1 }));
                }
                if l.end != 0 {
                    style_parts.push(format!("endFill={}", if matches!(l.end, 1 | 3) { 0 } else { 1 }));
                }
            } else {
                style_parts.push("rounded=0".to_string());
                style_parts.push("strokeColor=#000000".to_string());
                style_parts.push("endArrow=none".to_string());
            }

            if let Some(ref cid) = src_cell {
                if let Some(&(sx, sy, sw, sh)) = self.emitted_bounds.get(cid) {
                    if sw > 0.0 && sh > 0.0 {
                        let exit_x = ((bx_px - sx) / sw).clamp(0.0, 1.0);
                        let exit_y = ((by_px - sy) / sh).clamp(0.0, 1.0);
                        style_parts.push(format!("exitX={:.4}", exit_x));
                        style_parts.push(format!("exitY={:.4}", exit_y));
                        style_parts.push("exitDx=0;exitDy=0".to_string());
                    }
                }
            }
            if let Some(ref cid) = dst_cell {
                if let Some(&(tx, ty, tw, th)) = self.emitted_bounds.get(cid) {
                    if tw > 0.0 && th > 0.0 {
                        let entry_x = ((ex_px - tx) / tw).clamp(0.0, 1.0);
                        let entry_y = ((ey_px - ty) / th).clamp(0.0, 1.0);
                        style_parts.push(format!("entryX={:.4}", entry_x));
                        style_parts.push(format!("entryY={:.4}", entry_y));
                        style_parts.push("entryDx=0;entryDy=0".to_string());
                    }
                }
            }

            // Collect intermediate waypoints from 1D geometry (skipping MoveTo & final endpoint)
            let mut waypoints_px: Vec<(f64, f64)> = Vec::new();
            let mut self_chain = Vec::with_capacity(chain_prefix.len() + 1);
            self_chain.push(Transform2D::from_shape(&s));
            self_chain.extend_from_slice(&chain_prefix);

            for g in &s.geoms {
                if g.no_show {
                    continue;
                }
                let rows = g.ordered_rows();
                if rows.len() > 2 {
                    for row in &rows[1..rows.len() - 1] {
                        if let GeomRow::L(lx, ly) | GeomRow::M(lx, ly) = row {
                            let (px, py) = apply_transform_chain(&self_chain, *lx, *ly);
                            let (dx, dy) = visio_to_drawio(px, py, self.page_h_in, self.px_per_inch);
                            waypoints_px.push((dx, dy));
                        }
                    }
                    break;
                }
            }

            let points_xml = if waypoints_px.is_empty() {
                String::new()
            } else {
                let mut pts = String::from(r#"<Array as="points">"#);
                for (wx, wy) in waypoints_px {
                    pts.push_str(&format!(r#"<mxPoint x="{:.2}" y="{:.2}"/>"#, wx, wy));
                }
                pts.push_str("</Array>");
                pts
            };

            let mut style = style_parts.join(";");
            style.push(';');

            let cell_id = format!("v_{}", s.id);
            let label = escape_drawio_label(&collect_shape_text(&s));
            let src_attr = src_cell
                .as_ref()
                .map(|c| format!(r#" source="{}""#, c))
                .unwrap_or_default();
            let dst_attr = dst_cell
                .as_ref()
                .map(|c| format!(r#" target="{}""#, c))
                .unwrap_or_default();

            self.xml_cells.push(format!(
                r#"        <mxCell id="{}" value="{}" style="{}" edge="1" parent="1"{}{}><mxGeometry relative="1" as="geometry"><mxPoint x="{:.2}" y="{:.2}" as="sourcePoint"/><mxPoint x="{:.2}" y="{:.2}" as="targetPoint"/>{}</mxGeometry></mxCell>"#,
                cell_id, label, style, src_attr, dst_attr, bx_px, by_px, ex_px, ey_px, points_xml
            ));
        }
    }
}

/// Export all foreground pages of a Visio `Document` into an editable `.drawio` (`<mxfile>`) file.
/// Returns the number of pages exported.
pub fn export_drawio_diagram<P: AsRef<Path>>(
    doc: &Document,
    out_path: P,
    dpi: u32,
    px_per_inch: f64,
    log_fn: &dyn Fn(&str),
) -> io::Result<usize> {
    let mut pages: Vec<&Page> = doc.pages.iter().filter(|p| !p.is_background).collect();
    if pages.is_empty() {
        pages = doc.pages.iter().collect();
    }
    if pages.is_empty() {
        return Ok(0);
    }

    let master_map: HashMap<u32, &Master> = doc.masters.iter().map(|m| (m.id, m)).collect();

    // Collect distinct (master_id, suppress_text) pairs to pre-render with progress logs
    let mut render_jobs: Vec<(u32, bool)> = Vec::new();
    let mut seen_jobs: HashSet<(u32, bool)> = HashSet::new();
    for page in &pages {
        for s in &page.top {
            if s.hidden || s.shape_type == "Guide" {
                continue;
            }
            if let Some((mid, _)) = s.master_ref {
                if let Some(&m) = master_map.get(&mid) {
                    if !is_simple_primitive_master(m) {
                        let suppress = !collect_shape_text(s).is_empty();
                        if seen_jobs.insert((mid, suppress)) {
                            render_jobs.push((mid, suppress));
                        }
                    }
                }
            }
        }
    }

    let mut svg_cache: HashMap<(u32, bool), RenderedMaster> = HashMap::new();
    for (idx, &(mid, suppress)) in render_jobs.iter().enumerate() {
        if let Some(&m) = master_map.get(&mid) {
            let rm = render_master_svg_detailed(doc, m, dpi, suppress);
            svg_cache.insert((mid, suppress), rm);
            log_fn(&format!(
                "  [{}/{}] Rendering diagram icon '{}'...",
                idx + 1,
                render_jobs.len(),
                m.name
            ));
        }
    }

    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    xml.push_str("<mxfile host=\"Visio2Draw\">\n");

    for (p_idx, page) in pages.iter().enumerate() {
        let pw_px = ((page.width_in * px_per_inch).round() as u32).max(100);
        let ph_px = ((page.height_in * px_per_inch).round() as u32).max(100);
        let page_name = if page.name.trim().is_empty() {
            format!("Page-{}", p_idx + 1)
        } else {
            page.name.clone()
        };

        xml.push_str(&format!(
            "  <diagram id=\"page_{}\" name=\"{}\">\n",
            page.id,
            escape_xml(&page_name)
        ));
        xml.push_str(&format!(
            "    <mxGraphModel dx=\"0\" dy=\"0\" grid=\"1\" gridSize=\"10\" guides=\"1\" tooltips=\"1\" connect=\"1\" arrows=\"1\" fold=\"1\" page=\"1\" pageScale=\"1\" pageWidth=\"{}\" pageHeight=\"{}\" math=\"0\" shadow=\"0\">\n",
            pw_px, ph_px
        ));
        xml.push_str("      <root>\n");
        xml.push_str("        <mxCell id=\"0\"/>\n");
        xml.push_str("        <mxCell id=\"1\" parent=\"0\"/>\n");

        let connect_from_ids: HashSet<u32> = page.connects.iter().map(|c| c.from_sheet).collect();
        let mut ctx = PageExportCtx {
            doc,
            master_map: &master_map,
            svg_cache: &mut svg_cache,
            dpi,
            px_per_inch,
            page_h_in: page.height_in,
            connect_from_ids: &connect_from_ids,
            emitted_bounds: HashMap::new(),
            shape_to_cell: HashMap::new(),
            xml_cells: Vec::new(),
            edge_shapes: Vec::new(),
        };

        for s in &page.top {
            ctx.emit_vertex_shape(s, &[]);
        }
        ctx.emit_edges(page);

        for cell_xml in &ctx.xml_cells {
            xml.push_str(cell_xml);
            xml.push('\n');
        }

        xml.push_str("      </root>\n");
        xml.push_str("    </mxGraphModel>\n");
        xml.push_str("  </diagram>\n");
    }

    xml.push_str("</mxfile>\n");

    if let Some(parent) = out_path.as_ref().parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::write(out_path, xml.as_bytes())?;
    Ok(pages.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Connect, Master, Page, Shape};
    use crate::vsdxmodel::load_vsdx;
    use std::path::PathBuf;

    #[test]
    fn test_svg_style_has_no_semicolon_in_data_uri() {
        let style = build_svg_image_style(b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>", 0.0, false, false);
        assert!(style.contains("image=data:image/svg+xml,"));
        assert!(!style.contains("data:image/svg+xml;base64"));
    }

    #[test]
    fn test_id_prefix_no_collision_with_0_and_1() {
        let mut doc = Document::new();
        let mut page = Page::new(0, "Test".to_string());
        let mut s1 = Shape::new(1);
        s1.pinx = 2.0;
        s1.piny = 2.0;
        s1.width = 1.0;
        s1.height = 1.0;
        s1.locx = 0.5;
        s1.locy = 0.5;
        s1.text = "Box1".to_string();
        page.insert_shape(s1);
        page.build_tree();
        doc.pages.push(page);

        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("test_ids.drawio");
        export_drawio_diagram(&doc, &out, 96, DIAGRAM_PX_PER_INCH, &|_| {}).unwrap();

        let xml_str = fs::read_to_string(&out).unwrap();
        let tree = roxmltree::Document::parse(&xml_str).unwrap();
        let mut ids = HashSet::new();
        for n in tree.descendants() {
            if n.tag_name().name() == "mxCell" {
                let id = n.attribute("id").unwrap();
                assert!(ids.insert(id.to_string()), "Duplicate mxCell id: {}", id);
            }
        }
        assert!(ids.contains("0"));
        assert!(ids.contains("1"));
        assert!(ids.contains("v_1"));
    }

    #[test]
    fn test_degenerate_master_bounds_scaling() {
        let mut master = Master::new(36, "Server1U".to_string());
        let mut top = Shape::new(1);
        top.width = 19.0;
        top.height = 0.001; // Degenerate VisioCafe height
        top.pinx = 9.5;
        top.piny = 0.0;
        top.locx = 9.5;
        top.locy = 0.0;
        master.insert_shape(top);
        master.build_tree();

        let mut page_shape = Shape::new(2409);
        page_shape.width = 4.33;
        page_shape.height = 0.000228;
        page_shape.pinx = 10.0;
        page_shape.piny = 5.0;

        let rm = RenderedMaster {
            svg_bytes: Vec::new(),
            min_x: 0.0,
            min_y: 0.0,
            max_x: 19.0,
            max_y: 3.42, // Real visual height of 1U server
            width_in: 19.0,
            height_in: 3.42,
        };

        let (x, y, w, h, _) =
            compute_master_icon_box_px(&page_shape, &master, &rm, &[], 20.0, DIAGRAM_PX_PER_INCH);
        assert!(x.is_finite() && y.is_finite());
        assert!((w - 4.33 * DIAGRAM_PX_PER_INCH).abs() < 1.0);
        // Expected visual height = 3.42 * (4.33 / 19.0) * 96 ≈ 74.8 px (NOT 0.02 px!)
        assert!(h > 70.0 && h < 80.0, "Unexpected height: {}", h);
    }

    #[test]
    fn test_convert_sample_vsdx_to_drawio() {
        let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .join("UTC泰國_PD架構圖v2.vsdx");
        if !sample.exists() {
            return;
        }
        let doc = load_vsdx(&sample).expect("load_vsdx failed");
        assert!(!doc.pages.is_empty(), "Expected pages in sample vsdx");

        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("sample.drawio");
        let page_count =
            export_drawio_diagram(&doc, &out, 150, DIAGRAM_PX_PER_INCH, &|_| {}).unwrap();
        assert!(page_count >= 1);

        let xml_str = fs::read_to_string(&out).unwrap();
        assert!(!xml_str.contains("data:image/svg+xml;base64"));

        let tree = roxmltree::Document::parse(&xml_str).expect("Invalid drawio XML");
        let mut cell_ids = HashSet::new();
        let mut vertex_ids = HashSet::new();
        let mut vertices = 0usize;
        let mut edges = 0usize;

        for n in tree.descendants() {
            if n.tag_name().name() != "mxCell" {
                continue;
            }
            let id = n.attribute("id").unwrap();
            assert!(cell_ids.insert(id.to_string()), "Duplicate id: {}", id);

            if n.attribute("vertex") == Some("1") {
                vertices += 1;
                vertex_ids.insert(id.to_string());
                let geom = n
                    .children()
                    .find(|c| c.tag_name().name() == "mxGeometry")
                    .expect("Vertex missing mxGeometry");
                let w: f64 = geom.attribute("width").unwrap().parse().unwrap();
                let h: f64 = geom.attribute("height").unwrap().parse().unwrap();
                assert!(w > 1.0 && h > 1.0, "Vertex {} too small: {}x{}", id, w, h);
            } else if n.attribute("edge") == Some("1") {
                edges += 1;
            }
        }

        for n in tree.descendants() {
            if n.tag_name().name() == "mxCell" && n.attribute("edge") == Some("1") {
                if let Some(src) = n.attribute("source") {
                    assert!(vertex_ids.contains(src), "Missing source vertex {}", src);
                }
                if let Some(dst) = n.attribute("target") {
                    assert!(vertex_ids.contains(dst), "Missing target vertex {}", dst);
                }
            }
        }

        assert!(vertices >= 20, "Too few vertices: {}", vertices);
        assert!(edges >= 20, "Too few edges: {}", edges);

        // Also keep Connect type referenced cleanly
        let _ = Connect {
            from_sheet: 1,
            from_cell: "BeginX".to_string(),
            to_sheet: 2,
            to_cell: "Connections.X1".to_string(),
        };
    }

    #[test]
    fn test_connector_waypoints_and_port_anchors() {
        let mut doc = Document::new();
        let mut page = Page::new(0, "Edges".to_string());
        page.width_in = 10.0;
        page.height_in = 10.0;

        let mut v1 = Shape::new(10);
        v1.pinx = 2.0;
        v1.piny = 8.0;
        v1.width = 2.0;
        v1.height = 1.0;
        v1.locx = 1.0;
        v1.locy = 0.5;
        page.insert_shape(v1);

        let mut v2 = Shape::new(20);
        v2.pinx = 6.0;
        v2.piny = 4.0;
        v2.width = 2.0;
        v2.height = 1.0;
        v2.locx = 1.0;
        v2.locy = 0.5;
        page.insert_shape(v2);

        let mut edge = Shape::new(30);
        edge.pinx = 3.0;
        edge.piny = 8.0;
        edge.locx = 0.0;
        edge.locy = 0.0;
        edge.width = 2.0;
        edge.height = 0.0;
        edge.xform1d = Some([3.0, 8.0, 5.0, 4.0]);
        let mut g = Geom::default();
        g.rows.push((1, GeomRow::M(0.0, 0.0)));
        g.rows.push((2, GeomRow::L(2.0, 0.0)));
        g.rows.push((3, GeomRow::L(2.0, -4.0)));
        edge.geoms.push(g);
        page.insert_shape(edge);

        page.connects.push(Connect {
            from_sheet: 30,
            from_cell: "BeginX".to_string(),
            to_sheet: 10,
            to_cell: "Connections.X1".to_string(),
        });
        page.connects.push(Connect {
            from_sheet: 30,
            from_cell: "EndX".to_string(),
            to_sheet: 20,
            to_cell: "Connections.X2".to_string(),
        });
        page.build_tree();
        doc.pages.push(page);

        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("edges.drawio");
        export_drawio_diagram(&doc, &out, 96, DIAGRAM_PX_PER_INCH, &|_| {}).unwrap();

        let xml_str = fs::read_to_string(&out).unwrap();
        let tree = roxmltree::Document::parse(&xml_str).unwrap();
        let edge_cell = tree
            .descendants()
            .find(|n| n.tag_name().name() == "mxCell" && n.attribute("id") == Some("v_30"))
            .expect("Missing edge v_30");
        assert_eq!(edge_cell.attribute("edge"), Some("1"));
        assert_eq!(edge_cell.attribute("source"), Some("v_10"));
        assert_eq!(edge_cell.attribute("target"), Some("v_20"));
        let style = edge_cell.attribute("style").unwrap();
        assert!(style.contains("exitX="));
        assert!(style.contains("exitY="));
        assert!(style.contains("entryX="));
        assert!(style.contains("entryY="));

        let points = edge_cell
            .descendants()
            .find(|n| n.tag_name().name() == "Array" && n.attribute("as") == Some("points"))
            .expect("Missing intermediate waypoint Array");
        let pt = points
            .children()
            .find(|n| n.tag_name().name() == "mxPoint")
            .expect("Missing mxPoint waypoint");
        let wx: f64 = pt.attribute("x").unwrap().parse().unwrap();
        let wy: f64 = pt.attribute("y").unwrap().parse().unwrap();
        assert!((wx - 5.0 * DIAGRAM_PX_PER_INCH).abs() < 1.0);
        assert!((wy - 2.0 * DIAGRAM_PX_PER_INCH).abs() < 1.0);
    }

    #[test]
    fn test_non_master_group_flattening_and_rotation() {
        let mut doc = Document::new();
        let mut page = Page::new(0, "GroupPage".to_string());
        page.width_in = 10.0;
        page.height_in = 10.0;

        let mut grp = Shape::new(100);
        grp.shape_type = "Group".to_string();
        grp.pinx = 5.0;
        grp.piny = 5.0;
        grp.width = 4.0;
        grp.height = 4.0;
        grp.locx = 2.0;
        grp.locy = 2.0;
        page.insert_shape(grp);

        let mut child = Shape::new(101);
        child.parent = 100;
        child.pinx = 1.0;
        child.piny = 3.0;
        child.width = 1.0;
        child.height = 0.5;
        child.locx = 0.5;
        child.locy = 0.25;
        child.angle = std::f64::consts::FRAC_PI_2;
        child.text = "Rotated".to_string();
        page.insert_shape(child);

        page.build_tree();
        doc.pages.push(page);

        let tmp = tempfile::tempdir().unwrap();
        let out = tmp.path().join("group.drawio");
        export_drawio_diagram(&doc, &out, 96, DIAGRAM_PX_PER_INCH, &|_| {}).unwrap();

        let xml_str = fs::read_to_string(&out).unwrap();
        let tree = roxmltree::Document::parse(&xml_str).unwrap();
        assert!(tree
            .descendants()
            .all(|n| n.attribute("id") != Some("v_100")));
        let child_cell = tree
            .descendants()
            .find(|n| n.tag_name().name() == "mxCell" && n.attribute("id") == Some("v_101"))
            .expect("Missing flattened child v_101");
        assert!(child_cell
            .attribute("style")
            .unwrap()
            .contains("rotation=-90.00;"));
    }
}
