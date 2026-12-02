use std::collections::HashSet;

use base64::Engine;

use crate::gdiplus::to_png;
use crate::model::*;

pub fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn local_to_master(master: &Master, shape: &Shape, mut x: f64, mut y: f64) -> (f64, f64) {
    let mut chain = Vec::new();
    chain.push(shape);
    let mut curr = shape;
    let mut seen = HashSet::new();
    seen.insert(shape.id);

    while curr.parent != 0 && !seen.contains(&curr.parent) {
        if let Some(p) = master.shapes.get(&curr.parent) {
            chain.push(p);
            seen.insert(curr.parent);
            curr = p;
        } else {
            break;
        }
    }

    for s in chain {
        x -= s.locx;
        y -= s.locy;
        if s.flipx {
            x = -x;
        }
        if s.flipy {
            y = -y;
        }
        if s.angle != 0.0 {
            let ca = s.angle.cos();
            let sa = s.angle.sin();
            let nx = x * ca - y * sa;
            let ny = x * sa + y * ca;
            x = nx;
            y = ny;
        }
        x += s.pinx;
        y += s.piny;
    }

    (x, y)
}

pub fn de_boor(
    degree: usize,
    control_points: &[(f64, f64)],
    knots: &[f64],
    weights: &[f64],
    num_samples: usize,
) -> Vec<(f64, f64)> {
    let n = control_points.len().saturating_sub(1);
    let p = degree;

    if knots.len() < n + p + 2 || n < p {
        if let (Some(&first), Some(&last)) = (control_points.first(), control_points.last()) {
            return vec![first, last];
        }
        return Vec::new();
    }

    let mut hom_pts = Vec::with_capacity(control_points.len());
    for (i, &(px, py)) in control_points.iter().enumerate() {
        let w = weights.get(i).copied().unwrap_or(1.0);
        hom_pts.push((px * w, py * w, w));
    }

    let u_min = knots[p];
    let u_max = knots[n + 1];
    if u_max <= u_min {
        if let (Some(&first), Some(&last)) = (control_points.first(), control_points.last()) {
            return vec![first, last];
        }
        return Vec::new();
    }

    let mut curve = Vec::with_capacity(num_samples + 1);
    let step = (u_max - u_min) / (num_samples as f64);

    for s in 0..=num_samples {
        let mut u = u_min + (s as f64) * step;
        if s == num_samples {
            u = u_max - 1e-9;
        }

        let mut k = p;
        while k < n && knots[k + 1] <= u {
            k += 1;
        }

        let mut d = Vec::with_capacity(p + 1);
        for i in (k - p)..=k {
            d.push(hom_pts[i]);
        }

        for r in 1..=p {
            for j in (r..=p).rev() {
                let i = k - p + j;
                let denom = knots[i + p + 1 - r] - knots[i];
                let alpha = if denom.abs() < 1e-12 {
                    0.0
                } else {
                    (u - knots[i]) / denom
                };

                let p0 = d[j - 1];
                let p1 = d[j];
                d[j] = (
                    (1.0 - alpha) * p0.0 + alpha * p1.0,
                    (1.0 - alpha) * p0.1 + alpha * p1.1,
                    (1.0 - alpha) * p0.2 + alpha * p1.2,
                );
            }
        }

        let w = d[p].2;
        if w.abs() > 1e-12 {
            curve.push((d[p].0 / w, d[p].1 / w));
        } else {
            curve.push((d[p].0, d[p].1));
        }
    }

    curve
}

#[derive(Debug, Clone)]
pub struct RenderedMaster {
    pub svg_bytes: Vec<u8>,
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
    pub width_in: f64,
    pub height_in: f64,
}

pub struct MasterRenderer<'a> {
    doc: &'a Document,
    master: &'a Master,
    dpi: u32,
    pub suppress_text: bool,
    defs: Vec<String>,
    grad_count: usize,
    clip_count: usize,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
    pub width_in: f64,
    pub height_in: f64,
}

impl<'a> MasterRenderer<'a> {
    pub fn new(doc: &'a Document, master: &'a Master, dpi: u32) -> Self {
        Self {
            doc,
            master,
            dpi,
            suppress_text: false,
            defs: Vec::new(),
            grad_count: 0,
            clip_count: 0,
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
            width_in: 0.0,
            height_in: 0.0,
        }
    }

    pub fn compute_bounds(&mut self) {
        let mut pts = Vec::new();

        for s in self.master.shapes.values() {
            if let Some(ref f) = s.foreign {
                if !f.data.is_empty() {
                    let ox = f.offx;
                    let oy = f.offy;
                    let fw = if f.w > 0.0 { f.w } else { s.width };
                    let fh = if f.h > 0.0 { f.h } else { s.height };

                    let (x0, y0, x1, y1) = if s.width > 0.0 && s.height > 0.0 {
                        let mut x0 = ox.max(0.0);
                        let mut y0 = oy.max(0.0);
                        let mut x1 = (ox + fw).min(s.width);
                        let mut y1 = (oy + fh).min(s.height);
                        if x1 <= x0 {
                            x0 = 0.0;
                            x1 = s.width;
                        }
                        if y1 <= y0 {
                            y0 = 0.0;
                            y1 = s.height;
                        }
                        (x0, y0, x1, y1)
                    } else {
                        (ox, oy, ox + fw, oy + fh)
                    };

                    for corner in &[(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
                        pts.push(local_to_master(self.master, s, corner.0, corner.1));
                    }
                }
            } else if !s.geoms.is_empty() {
                for g in &s.geoms {
                    if g.no_show {
                        continue;
                    }
                    for row in g.ordered_rows() {
                        match row {
                            GeomRow::M(x, y) | GeomRow::L(x, y) | GeomRow::SS(x, y) | GeomRow::SK(x, y) => {
                                pts.push(local_to_master(self.master, s, x, y));
                            }
                            GeomRow::A(x, y, _) => {
                                pts.push(local_to_master(self.master, s, x, y));
                            }
                            GeomRow::E(x, y, _, _, _, _) | GeomRow::EA(x, y, _, _, _, _) => {
                                pts.push(local_to_master(self.master, s, x, y));
                            }
                            GeomRow::P(x, y, xt, yt, sub_pts) => {
                                pts.push(local_to_master(self.master, s, x, y));
                                for &(px, py) in &sub_pts {
                                    let sx = if xt == 0 { px * s.width } else { px };
                                    let sy = if yt == 0 { py * s.height } else { py };
                                    pts.push(local_to_master(self.master, s, sx, sy));
                                }
                            }
                            GeomRow::N(x, y, _, _, _, _, _, _) => {
                                pts.push(local_to_master(self.master, s, x, y));
                            }
                            GeomRow::BZ(x, y, _, _, _, _) | GeomRow::QB(x, y, _, _) => {
                                pts.push(local_to_master(self.master, s, x, y));
                            }
                            _ => {}
                        }
                    }
                }
            } else if s.width > 0.0 && s.height > 0.0 {
                for corner in &[(0.0, 0.0), (s.width, 0.0), (0.0, s.height), (s.width, s.height)] {
                    pts.push(local_to_master(self.master, s, corner.0, corner.1));
                }
            }
        }

        if pts.is_empty() {
            for s in &self.master.top {
                pts.push((s.pinx - s.locx, s.piny - s.locy));
                pts.push((s.pinx - s.locx + s.width, s.piny - s.locy + s.height));
            }
        }

        if !pts.is_empty() {
            let mut min_x = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_y = f64::NEG_INFINITY;

            for &(x, y) in &pts {
                if x < min_x {
                    min_x = x;
                }
                if x > max_x {
                    max_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if y > max_y {
                    max_y = y;
                }
            }

            self.min_x = min_x;
            self.max_x = max_x;
            self.min_y = min_y;
            self.max_y = max_y;
        } else {
            self.min_x = 0.0;
            self.min_y = 0.0;
            self.max_x = 1.0;
            self.max_y = 1.0;
        }

        self.width_in = (self.max_x - self.min_x).max(0.01);
        self.height_in = (self.max_y - self.min_y).max(0.01);
    }

    pub fn to_svg(&self, x_page: f64, y_page: f64) -> (f64, f64) {
        (x_page - self.min_x, self.max_y - y_page)
    }

    pub fn render(&mut self) -> (Vec<u8>, f64, f64) {
        self.compute_bounds();
        let mut body = Vec::new();

        for s in &self.master.top {
            self.render_shape_tree(s, &mut body);
        }

        let mut svg = Vec::new();
        svg.push(r#"<?xml version="1.0" encoding="UTF-8"?>"#.to_string());
        svg.push(format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="{:.1}" height="{:.1}" viewBox="0 0 {:.6} {:.6}">"#,
            self.width_in * (self.dpi as f64),
            self.height_in * (self.dpi as f64),
            self.width_in,
            self.height_in
        ));

        if !self.defs.is_empty() {
            svg.push("<defs>".to_string());
            svg.extend(self.defs.drain(..));
            svg.push("</defs>".to_string());
        }

        svg.extend(body);
        svg.push("</svg>".to_string());

        let svg_str = svg.join("\n");
        (svg_str.into_bytes(), self.width_in, self.height_in)
    }

    fn render_shape_tree(&mut self, s: &Shape, out: &mut Vec<String>) {
        if s.hidden {
            return;
        }

        self.render_shape_content(s, out);

        for child in &s.children {
            self.render_shape_tree(child, out);
        }
    }

    fn render_shape_content(&mut self, s: &Shape, out: &mut Vec<String>) {
        // 1. Foreign image
        if let Some(ref f) = s.foreign {
            if !f.data.is_empty() {
                self.render_foreign(s, f, out);
            }
        }

        // 2. Geometry
        for g in &s.geoms {
            if !g.no_show {
                self.render_geom(s, g, out);
            }
        }

        // 3. Text
        if !self.suppress_text && !s.text.is_empty() && !s.hide_text {
            self.render_text(s, out);
        }
    }

    fn render_foreign(&mut self, s: &Shape, f: &Foreign, out: &mut Vec<String>) {
        let fw = if f.w > 0.0 { f.w } else { s.width };
        let fh = if f.h > 0.0 { f.h } else { s.height };
        let offx = f.offx;
        let oy = f.offy;

        if fw <= 0.0 || fh <= 0.0 {
            return;
        }

        let mut px_w = ((fw * (self.dpi as f64)).round() as u32).max(1);
        let mut px_h = ((fh * (self.dpi as f64)).round() as u32).max(1);

        let max_dim = px_w.max(px_h);
        if max_dim > 2048 {
            let scale = 2048.0 / (max_dim as f64);
            px_w = (((px_w as f64) * scale).round() as u32).max(1);
            px_h = (((px_h as f64) * scale).round() as u32).max(1);
        }

        let png_bytes = match to_png(&f.data, px_w, px_h) {
            Ok(b) => b,
            Err(_) => return,
        };

        let b64_str = base64::engine::general_purpose::STANDARD.encode(&png_bytes);
        let href = format!("data:image/png;base64,{b64_str}");

        let (tl_x, tl_y) = local_to_master(self.master, s, offx, oy + fh);
        let (tr_x, tr_y) = local_to_master(self.master, s, offx + fw, oy + fh);
        let (bl_x, bl_y) = local_to_master(self.master, s, offx, oy);

        let tl_svg = self.to_svg(tl_x, tl_y);
        let tr_svg = self.to_svg(tr_x, tr_y);
        let bl_svg = self.to_svg(bl_x, bl_y);

        let ux = (tr_svg.0 - tl_svg.0) / fw;
        let uy = (tr_svg.1 - tl_svg.1) / fw;
        let vx = (bl_svg.0 - tl_svg.0) / fh;
        let vy = (bl_svg.1 - tl_svg.1) / fh;

        let mut clip_attr = String::new();
        let needs_clip = offx.abs() > 1e-4
            || oy.abs() > 1e-4
            || (fw - s.width).abs() > 1e-4
            || (fh - s.height).abs() > 1e-4;

        if needs_clip && s.width > 0.0 && s.height > 0.0 {
            self.clip_count += 1;
            let clip_id = format!("clip_{}_{}", s.id, self.clip_count);
            let c_tl = self.to_svg(
                local_to_master(self.master, s, 0.0, s.height).0,
                local_to_master(self.master, s, 0.0, s.height).1,
            );
            let c_tr = self.to_svg(
                local_to_master(self.master, s, s.width, s.height).0,
                local_to_master(self.master, s, s.width, s.height).1,
            );
            let c_br = self.to_svg(
                local_to_master(self.master, s, s.width, 0.0).0,
                local_to_master(self.master, s, s.width, 0.0).1,
            );
            let c_bl = self.to_svg(
                local_to_master(self.master, s, 0.0, 0.0).0,
                local_to_master(self.master, s, 0.0, 0.0).1,
            );

            self.defs.push(format!(
                r#"<clipPath id="{}"><polygon points="{:.6},{:.6} {:.6},{:.6} {:.6},{:.6} {:.6},{:.6}"/></clipPath>"#,
                clip_id, c_tl.0, c_tl.1, c_tr.0, c_tr.1, c_br.0, c_br.1, c_bl.0, c_bl.1
            ));
            clip_attr = format!(r#" clip-path="url(#{})""#, clip_id);
        }

        out.push(format!(
            r#"<g transform="matrix({:.6} {:.6} {:.6} {:.6} {:.6} {:.6})"{}>"#,
            ux, uy, vx, vy, tl_svg.0, tl_svg.1, clip_attr
        ));
        out.push(format!(
            r#"<image x="0" y="0" width="{:.6}" height="{:.6}" xlink:href="{}" preserveAspectRatio="none"/>"#,
            fw, fh, href
        ));
        out.push("</g>".to_string());
    }

    fn render_geom(&mut self, s: &Shape, g: &Geom, out: &mut Vec<String>) {
        let rows = g.ordered_rows();
        if rows.is_empty() {
            return;
        }

        let mut stroke_spec = "none".to_string();
        let mut stroke_w = 0.01;
        let mut stroke_dash = String::new();
        let mut stroke_opacity = 1.0;

        if !g.no_line {
            if let Some(line) = self.doc.resolve_line(s) {
                if line.pattern > 0 {
                    let c = line.color;
                    stroke_spec = format!("rgb({},{},{})", c.0, c.1, c.2);
                    stroke_w = line.width.max(0.005);
                    stroke_opacity = line.alpha;
                    stroke_dash = self.dash_pattern(line.pattern, stroke_w);
                }
            } else {
                stroke_spec = "rgb(0,0,0)".to_string();
            }
        }

        let mut fill_spec = "none".to_string();
        let mut fill_opacity = 1.0;

        if !g.no_fill {
            if let Some(fill) = self.doc.resolve_fill(s) {
                if fill.pattern == 0 {
                    fill_spec = "none".to_string();
                } else if fill.pattern == 1 {
                    let fg = fill.fg;
                    fill_spec = format!("rgb({},{},{})", fg.0, fg.1, fg.2);
                    fill_opacity = fill.fg_alpha;
                } else if (25..=40).contains(&fill.pattern) {
                    self.grad_count += 1;
                    let gid = format!("grad_{}", self.grad_count);
                    let fg = fill.fg;
                    let bg = fill.bg;
                    self.defs.push(format!(
                        r#"<linearGradient id="{}" x1="0%" y1="0%" x2="0%" y2="100%"><stop offset="0%" stop-color="rgb({},{},{})" stop-opacity="{:.2}"/><stop offset="100%" stop-color="rgb({},{},{})" stop-opacity="{:.2}"/></linearGradient>"#,
                        gid, fg.0, fg.1, fg.2, fill.fg_alpha, bg.0, bg.1, bg.2, fill.bg_alpha
                    ));
                    fill_spec = format!("url(#{})", gid);
                } else {
                    let fg = fill.fg;
                    fill_spec = format!("rgb({},{},{})", fg.0, fg.1, fg.2);
                    fill_opacity = fill.fg_alpha;
                }
            }
        }

        let mut d_tokens = Vec::new();
        let mut cur_x = 0.0;
        let mut cur_y = 0.0;

        for row in rows {
            match row {
                GeomRow::M(x, y) => {
                    cur_x = x;
                    cur_y = y;
                    let (px, py) = local_to_master(self.master, s, cur_x, cur_y);
                    let (sx, sy) = self.to_svg(px, py);
                    d_tokens.push(format!("M {:.6} {:.6}", sx, sy));
                }
                GeomRow::L(x, y) => {
                    cur_x = x;
                    cur_y = y;
                    let (px, py) = local_to_master(self.master, s, cur_x, cur_y);
                    let (sx, sy) = self.to_svg(px, py);
                    d_tokens.push(format!("L {:.6} {:.6}", sx, sy));
                }
                GeomRow::A(x2, y2, bow) => {
                    let (x1_pg, y1_pg) = local_to_master(self.master, s, cur_x, cur_y);
                    let (x2_pg, y2_pg) = local_to_master(self.master, s, x2, y2);
                    cur_x = x2;
                    cur_y = y2;
                    let (sx1, sy1) = self.to_svg(x1_pg, y1_pg);
                    let (sx2, sy2) = self.to_svg(x2_pg, y2_pg);
                    let chord = (sx2 - sx1).hypot(sy2 - sy1);

                    if bow.abs() < 1e-6 || chord < 1e-6 {
                        d_tokens.push(format!("L {:.6} {:.6}", sx2, sy2));
                    } else {
                        let radius = (4.0 * bow * bow + chord * chord) / (8.0 * bow.abs());
                        let large_arc = if bow.abs() > radius { 1 } else { 0 };
                        let sweep = if bow > 0.0 { 1 } else { 0 };
                        d_tokens.push(format!(
                            "A {:.6} {:.6} 0 {} {} {:.6} {:.6}",
                            radius, radius, large_arc, sweep, sx2, sy2
                        ));
                    }
                }
                GeomRow::EA(x3, y3, x2, y2, ang, ecc) => {
                    let p3_pg = local_to_master(self.master, s, x3, y3);
                    let p2_pg = local_to_master(self.master, s, x2, y2);
                    let p1_pg = local_to_master(self.master, s, cur_x, cur_y);
                    cur_x = x3;
                    cur_y = y3;
                    let s1 = self.to_svg(p1_pg.0, p1_pg.1);
                    let s2 = self.to_svg(p2_pg.0, p2_pg.1);
                    let s3 = self.to_svg(p3_pg.0, p3_pg.1);
                    let cmd = self.elliptical_arc(s1, s2, s3, ang, ecc);
                    d_tokens.push(cmd);
                }
                GeomRow::E(cx, cy, xl, yl, xt, yt) => {
                    let c_pg = local_to_master(self.master, s, cx, cy);
                    let l_pg = local_to_master(self.master, s, xl, yl);
                    let t_pg = local_to_master(self.master, s, xt, yt);
                    let c_svg = self.to_svg(c_pg.0, c_pg.1);
                    let l_svg = self.to_svg(l_pg.0, l_pg.1);
                    let t_svg = self.to_svg(t_pg.0, t_pg.1);

                    let rx = (l_svg.0 - c_svg.0).hypot(l_svg.1 - c_svg.1);
                    let ry = (t_svg.0 - c_svg.0).hypot(t_svg.1 - c_svg.1);
                    d_tokens.push(format!(
                        "M {:.6} {:.6} A {:.6} {:.6} 0 1 0 {:.6} {:.6} A {:.6} {:.6} 0 1 0 {:.6} {:.6} Z",
                        c_svg.0 - rx, c_svg.1, rx, ry, c_svg.0 + rx, c_svg.1, rx, ry, c_svg.0 - rx, c_svg.1
                    ));
                }
                GeomRow::P(x, y, xt, yt, pts) => {
                    for &(px, py) in &pts {
                        let rx = if xt == 0 { px * s.width } else { px };
                        let ry = if yt == 0 { py * s.height } else { py };
                        let (p_x, p_y) = local_to_master(self.master, s, rx, ry);
                        let (sx, sy) = self.to_svg(p_x, p_y);
                        d_tokens.push(format!("L {:.6} {:.6}", sx, sy));
                    }
                    cur_x = x;
                    cur_y = y;
                    let (p_x, p_y) = local_to_master(self.master, s, x, y);
                    let (sx, sy) = self.to_svg(p_x, p_y);
                    d_tokens.push(format!("L {:.6} {:.6}", sx, sy));
                }
                GeomRow::N(x, y, xt, yt, deg, pts, knots, weights) => {
                    let mut ctrl_pts = vec![(cur_x, cur_y)];
                    for &(px, py) in &pts {
                        let cx = if xt == 0 { px * s.width } else { px };
                        let cy = if yt == 0 { py * s.height } else { py };
                        ctrl_pts.push((cx, cy));
                    }
                    ctrl_pts.push((x, y));
                    cur_x = x;
                    cur_y = y;

                    let samples = de_boor(deg as usize, &ctrl_pts, &knots, &weights, 25);
                    for pt in samples.iter().skip(1) {
                        let (p_x, p_y) = local_to_master(self.master, s, pt.0, pt.1);
                        let (sx, sy) = self.to_svg(p_x, p_y);
                        d_tokens.push(format!("L {:.6} {:.6}", sx, sy));
                    }
                }
                GeomRow::BZ(x, y, x1, y1, x2, y2) => {
                    cur_x = x;
                    cur_y = y;
                    let s1 = self.to_svg(
                        local_to_master(self.master, s, x1, y1).0,
                        local_to_master(self.master, s, x1, y1).1,
                    );
                    let s2 = self.to_svg(
                        local_to_master(self.master, s, x2, y2).0,
                        local_to_master(self.master, s, x2, y2).1,
                    );
                    let s_end = self.to_svg(
                        local_to_master(self.master, s, x, y).0,
                        local_to_master(self.master, s, x, y).1,
                    );
                    d_tokens.push(format!(
                        "C {:.6} {:.6}, {:.6} {:.6}, {:.6} {:.6}",
                        s1.0, s1.1, s2.0, s2.1, s_end.0, s_end.1
                    ));
                }
                GeomRow::QB(x, y, x1, y1) => {
                    cur_x = x;
                    cur_y = y;
                    let s1 = self.to_svg(
                        local_to_master(self.master, s, x1, y1).0,
                        local_to_master(self.master, s, x1, y1).1,
                    );
                    let s_end = self.to_svg(
                        local_to_master(self.master, s, x, y).0,
                        local_to_master(self.master, s, x, y).1,
                    );
                    d_tokens.push(format!("Q {:.6} {:.6}, {:.6} {:.6}", s1.0, s1.1, s_end.0, s_end.1));
                }
                GeomRow::SS(x, y) | GeomRow::SK(x, y) => {
                    cur_x = x;
                    cur_y = y;
                    let (p_x, p_y) = local_to_master(self.master, s, cur_x, cur_y);
                    let (sx, sy) = self.to_svg(p_x, p_y);
                    d_tokens.push(format!("L {:.6} {:.6}", sx, sy));
                }
                _ => {}
            }
        }

        if d_tokens.is_empty() {
            return;
        }

        let d_str = d_tokens.join(" ");
        let dash_attr = if !stroke_dash.is_empty() {
            format!(r#" stroke-dasharray="{}""#, stroke_dash)
        } else {
            String::new()
        };
        let fill_op = if fill_opacity < 0.999 {
            format!(r#" fill-opacity="{:.2}""#, fill_opacity)
        } else {
            String::new()
        };
        let stroke_op = if stroke_opacity < 0.999 {
            format!(r#" stroke-opacity="{:.2}""#, stroke_opacity)
        } else {
            String::new()
        };

        out.push(format!(
            r#"<path d="{}" fill="{}" stroke="{}" stroke-width="{:.6}" stroke-linecap="round" stroke-linejoin="round"{}{}{}/>"#,
            d_str, fill_spec, stroke_spec, stroke_w, fill_op, stroke_op, dash_attr
        ));
    }

    fn elliptical_arc(
        &self,
        s1: (f64, f64),
        s2: (f64, f64),
        s3: (f64, f64),
        angle: f64,
        ecc: f64,
    ) -> String {
        let (x1, y1) = s1;
        let (x2, y2) = s2;
        let (x3, y3) = s3;
        let dx = x3 - x1;
        let dy = y3 - y1;
        let chord = dx.hypot(dy);

        if chord < 1e-6 || ecc <= 0.0 {
            return format!("L {:.6} {:.6}", x3, y3);
        }

        let ca = angle.cos();
        let sa = angle.sin();
        let x1n = x1 * ca + y1 * sa;
        let y1n = ecc * (y1 * ca - x1 * sa);
        let x2n = x2 * ca + y2 * sa;
        let y2n = ecc * (y2 * ca - x2 * sa);
        let x3n = x3 * ca + y3 * sa;
        let y3n = ecc * (y3 * ca - x3 * sa);

        let denom = 2.0 * ((x1n - x2n) * (y2n - y3n) - (x2n - x3n) * (y1n - y2n));
        if denom.abs() < 1e-10 {
            return format!("L {:.6} {:.6}", x3, y3);
        }

        let x0 = ((x1n - x2n) * (x1n + x2n) * (y2n - y3n)
            - (x2n - x3n) * (x2n + x3n) * (y1n - y2n)
            + (y1n - y2n) * (y2n - y3n) * (y1n - y3n))
            / denom;
        let y0 = ((x1n - x2n) * (x2n - x3n) * (x1n - x3n)
            + (x2n - x3n) * (y1n - y2n) * (y1n + y2n)
            - (x1n - x2n) * (y2n - y3n) * (y2n + y3n))
            / -denom;

        let rx = (x1n - x0).hypot(y1n - y0);
        let ry = rx / ecc;

        let centre_side = (x3n - x1n) * (y0 - y1n) - (y3n - y1n) * (x0 - x1n);
        let mid_side = (x3n - x1n) * (y2n - y1n) - (y3n - y1n) * (x2n - x1n);
        let large_arc = if (centre_side > 0.0 && mid_side > 0.0)
            || (centre_side < 0.0 && mid_side < 0.0)
        {
            1
        } else {
            0
        };
        let sweep = if mid_side <= 0.0 { 1 } else { 0 };
        let ang_deg = angle.to_degrees();

        format!(
            "A {:.6} {:.6} {:.2} {} {} {:.6} {:.6}",
            rx, ry, ang_deg, large_arc, sweep, x3, y3
        )
    }

    fn dash_pattern(&self, pat: u32, lw: f64) -> String {
        match pat {
            2 => format!("{:.4},{:.4}", lw * 2.0, lw * 2.0),
            3 => format!("{:.4},{:.4}", lw * 8.0, lw * 4.0),
            4 => format!("{:.4},{:.4},{:.4},{:.4}", lw * 8.0, lw * 3.0, lw * 2.0, lw * 3.0),
            5 => format!(
                "{:.4},{:.4},{:.4},{:.4},{:.4},{:.4}",
                lw * 8.0, lw * 3.0, lw * 2.0, lw * 2.0, lw * 2.0, lw * 3.0
            ),
            6 => format!("{:.4},{:.4}", lw * 15.0, lw * 5.0),
            7 => format!("{:.4},{:.4}", lw * 4.0, lw * 3.0),
            _ => String::new(),
        }
    }

    fn render_text(&mut self, s: &Shape, out: &mut Vec<String>) {
        let (cx, cy) = if let Some(ref txf) = s.txtxform {
            (txf.pinx, txf.piny)
        } else {
            (s.width / 2.0, s.height / 2.0)
        };

        let (p_x, p_y) = local_to_master(self.master, s, cx, cy);
        let (sx, sy) = self.to_svg(p_x, p_y);

        let ch = self.doc.resolve_char(s);
        let font_col = ch.as_ref().map(|c| c.color).unwrap_or((0, 0, 0));
        let font_size = ch.as_ref().map(|c| c.size).unwrap_or(10.0 / 72.0);
        let font_family = ch.as_ref().map(|c| c.font.as_str()).unwrap_or("Arial");
        let bold = ch.as_ref().map(|c| c.bold).unwrap_or(false);
        let italic = ch.as_ref().map(|c| c.italic).unwrap_or(false);

        let para = self.doc.resolve_para(s);
        let align_code = para.as_ref().map(|p| p.align).unwrap_or(1);
        let anchor = match align_code {
            0 => "start",
            1 => "middle",
            2 => "end",
            _ => "middle",
        };

        let weight = if bold { r#" font-weight="bold""# } else { "" };
        let style = if italic { r#" font-style="italic""# } else { "" };

        let lines: Vec<&str> = s.text.split('\n').collect();
        let line_height = font_size * 1.2;
        let start_y = sy - ((lines.len() as f64) - 1.0) * line_height / 2.0;

        let mut tspans = String::new();
        for (i, l) in lines.iter().enumerate() {
            let y_pos = start_y + (i as f64) * line_height;
            tspans.push_str(&format!(
                r#"<tspan x="{:.6}" y="{:.6}">{}</tspan>"#,
                sx, y_pos, escape_xml(l)
            ));
        }

        out.push(format!(
            r#"<text x="{:.6}" y="{:.6}" font-family="{}" font-size="{:.6}" fill="rgb({},{},{})" text-anchor="{}"{}{}>{}"#,
            sx, sy, escape_xml(font_family), font_size, font_col.0, font_col.1, font_col.2, anchor, weight, style, tspans
        ));
        out.push("</text>".to_string());
    }
}

pub fn render_master_svg_detailed(
    doc: &Document,
    master: &Master,
    dpi: u32,
    suppress_text: bool,
) -> RenderedMaster {
    let mut renderer = MasterRenderer::new(doc, master, dpi);
    renderer.suppress_text = suppress_text;
    let (svg_bytes, width_in, height_in) = renderer.render();
    RenderedMaster {
        svg_bytes,
        min_x: renderer.min_x,
        min_y: renderer.min_y,
        max_x: renderer.max_x,
        max_y: renderer.max_y,
        width_in,
        height_in,
    }
}

pub fn render_master_svg(
    doc: &Document,
    master: &Master,
    dpi: u32,
) -> (Vec<u8>, f64, f64) {
    let rm = render_master_svg_detailed(doc, master, dpi, false);
    (rm.svg_bytes, rm.width_in, rm.height_in)
}

pub fn render_master_png(
    doc: &Document,
    master: &Master,
    dpi: u32,
) -> Result<Vec<u8>, String> {
    let (svg_bytes, _, _) = render_master_svg(doc, master, dpi);
    let opt = resvg::usvg::Options::default();
    let rtree = resvg::usvg::Tree::from_data(&svg_bytes, &opt).map_err(|e| e.to_string())?;

    let pixmap_size = rtree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(pixmap_size.width(), pixmap_size.height())
        .ok_or_else(|| "Failed to allocate pixmap".to_string())?;

    resvg::render(&rtree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|e| e.to_string())
}
