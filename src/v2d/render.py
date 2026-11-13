"""Render Visio Document/Master into clean SVG and PNG."""
import base64
import html
import io
import math
from typing import Tuple, List, Optional

from .model import Document, Master, Shape, Geom
from .gdiplus import to_png, Metafile

try:
    import pymupdf as fitz
except ImportError:
    try:
        import fitz
    except ImportError:
        fitz = None


def get_ancestors(master: Master, shape: Shape) -> List[Shape]:
    """Return [shape, parent, grandparent, ...] up to top-level."""
    chain = [shape]
    curr = shape
    seen = {shape.id}
    while curr.parent and curr.parent in master.shapes and curr.parent not in seen:
        p = master.shapes[curr.parent]
        chain.append(p)
        seen.add(curr.parent)
        curr = p
    return chain


def local_to_master(master: Master, shape: Shape, x: float, y: float) -> Tuple[float, float]:
    """Transform point (x, y) from shape local coordinates to master page coordinates."""
    chain = get_ancestors(master, shape)
    for s in chain:
        # 1. subtract pin location
        x -= s.locx
        y -= s.locy
        # 2. apply flips
        if s.flipx:
            x = -x
        if s.flipy:
            y = -y
        # 3. rotate counter-clockwise by angle
        if s.angle != 0.0:
            ca = math.cos(s.angle)
            sa = math.sin(s.angle)
            x, y = (x * ca - y * sa), (x * sa + y * ca)
        # 4. translate to pin position in parent
        x += s.pinx
        y += s.piny
    return x, y


def _de_boor(degree: int, control_points: List[Tuple[float, float]], knots: List[float], weights: List[float], num_samples: int = 30) -> List[Tuple[float, float]]:
    """Evaluate rational B-spline / NURBS curve using de Boor's algorithm."""
    n = len(control_points) - 1
    p = degree
    if len(knots) < n + p + 2 or n < p:
        return [control_points[0], control_points[-1]]

    # Work with homogeneous coordinates (wx, wy, w)
    hom_pts = []
    for i, (px, py) in enumerate(control_points):
        w = weights[i] if i < len(weights) else 1.0
        hom_pts.append((px * w, py * w, w))

    u_min = knots[p]
    u_max = knots[n + 1]
    if u_max <= u_min:
        return [control_points[0], control_points[-1]]

    curve = []
    step = (u_max - u_min) / float(num_samples)

    for s in range(num_samples + 1):
        u = u_min + s * step
        if s == num_samples:
            u = u_max - 1e-9

        # Find knot span k such that knots[k] <= u < knots[k+1]
        k = p
        while k < n and knots[k + 1] <= u:
            k += 1

        d = [hom_pts[i] for i in range(k - p, k + 1)]

        for r in range(1, p + 1):
            for j in range(p, r - 1, -1):
                i = k - p + j
                denom = knots[i + p + 1 - r] - knots[i]
                alpha = 0.0 if abs(denom) < 1e-12 else (u - knots[i]) / denom
                d[j] = (
                    (1.0 - alpha) * d[j - 1][0] + alpha * d[j][0],
                    (1.0 - alpha) * d[j - 1][1] + alpha * d[j][1],
                    (1.0 - alpha) * d[j - 1][2] + alpha * d[j][2],
                )

        w = d[p][2]
        if abs(w) > 1e-12:
            curve.append((d[p][0] / w, d[p][1] / w))
        else:
            curve.append((d[p][0], d[p][1]))

    return curve


class MasterRenderer:
    def __init__(self, doc: Document, master: Master, dpi: int = 150):
        self.doc = doc
        self.master = master
        self.dpi = dpi
        self.defs = []
        self.grad_count = 0
        self.clip_count = 0
        self.min_x = 0.0
        self.min_y = 0.0
        self.max_x = 0.0
        self.max_y = 0.0
        self.width_in = 0.0
        self.height_in = 0.0

    def compute_bounds(self):
        pts = []
        for s in self.master.shapes.values():
            if s.foreign and s.foreign.get("data"):
                f = s.foreign
                ox = f.get("offx", 0.0)
                oy = f.get("offy", 0.0)
                fw = f.get("w", s.width)
                fh = f.get("h", s.height)
                if s.width > 0 and s.height > 0:
                    x0 = max(0.0, ox)
                    y0 = max(0.0, oy)
                    x1 = min(s.width, ox + fw)
                    y1 = min(s.height, oy + fh)
                    if x1 <= x0:
                        x0, x1 = 0.0, s.width
                    if y1 <= y0:
                        y0, y1 = 0.0, s.height
                else:
                    x0, y0, x1, y1 = ox, oy, ox + fw, oy + fh
                for corner in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)]:
                    pts.append(local_to_master(self.master, s, *corner))
            elif s.geoms:
                for g in s.geoms:
                    if g.no_show:
                        continue
                    for row in g.ordered_rows():
                        t = row[0]
                        if t in ("M", "L", "SS", "SK"):
                            pts.append(local_to_master(self.master, s, row[1], row[2]))
                        elif t == "A":
                            pts.append(local_to_master(self.master, s, row[1], row[2]))
                        elif t in ("EA", "E"):
                            pts.append(local_to_master(self.master, s, row[1], row[2]))
                        elif t == "P":
                            pts.append(local_to_master(self.master, s, row[1], row[2]))
                            xt, yt, sub_pts = row[3], row[4], row[5]
                            for px, py in sub_pts:
                                sx = px * s.width if xt == 0 else px
                                sy = py * s.height if yt == 0 else py
                                pts.append(local_to_master(self.master, s, sx, sy))
                        elif t == "N":
                            pts.append(local_to_master(self.master, s, row[1], row[2]))
                        elif t in ("BZ", "QB"):
                            pts.append(local_to_master(self.master, s, row[1], row[2]))
            elif s.width > 0 and s.height > 0:
                for corner in [(0, 0), (s.width, 0), (0, s.height), (s.width, s.height)]:
                    pts.append(local_to_master(self.master, s, *corner))

        if not pts:
            for s in self.master.top:
                pts.append((s.pinx - s.locx, s.piny - s.locy))
                pts.append((s.pinx - s.locx + s.width, s.piny - s.locy + s.height))

        if pts:
            self.min_x = min(p[0] for p in pts)
            self.max_x = max(p[0] for p in pts)
            self.min_y = min(p[1] for p in pts)
            self.max_y = max(p[1] for p in pts)
        else:
            self.min_x = self.min_y = 0.0
            self.max_x = self.max_y = 1.0

        self.width_in = max(self.max_x - self.min_x, 0.01)
        self.height_in = max(self.max_y - self.min_y, 0.01)

    def to_svg(self, x_page: float, y_page: float) -> Tuple[float, float]:
        """Convert Visio page coordinates (Y-up) to SVG coordinates (Y-down)."""
        return x_page - self.min_x, self.max_y - y_page

    def render(self) -> Tuple[bytes, float, float]:
        self.compute_bounds()
        body = []

        # Recursively render top shapes in Z-order
        for s in self.master.top:
            self.render_shape_tree(s, body)

        svg_parts = [
            f'<?xml version="1.0" encoding="UTF-8"?>',
            f'<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" '
            f'width="{self.width_in * self.dpi:.1f}" height="{self.height_in * self.dpi:.1f}" '
            f'viewBox="0 0 {self.width_in:.6f} {self.height_in:.6f}">',
        ]
        if self.defs:
            svg_parts.append('<defs>')
            svg_parts.extend(self.defs)
            svg_parts.append('</defs>')

        svg_parts.extend(body)
        svg_parts.append('</svg>')

        svg_str = "\n".join(svg_parts)
        return svg_str.encode("utf-8"), self.width_in, self.height_in

    def render_shape_tree(self, s: Shape, out: List[str]):
        if s.hidden:
            return

        self.render_shape_content(s, out)

        for child in s.children:
            self.render_shape_tree(child, out)

    def render_shape_content(self, s: Shape, out: List[str]):
        # 1. Foreign Image (EMF/WMF/Bitmap)
        if s.foreign and s.foreign.get("data"):
            self.render_foreign(s, out)

        # 2. Geometry
        if s.geoms:
            for g in s.geoms:
                if not g.no_show:
                    self.render_geom(s, g, out)

        # 3. Text
        if s.text and not s.hide_text:
            self.render_text(s, out)

    def render_foreign(self, s: Shape, out: List[str]):
        f = s.foreign
        data = f["data"]
        offx = f.get("offx", 0.0)
        offy = f.get("offy", 0.0)
        fw = f.get("w", s.width)
        fh = f.get("h", s.height)

        if fw <= 0 or fh <= 0:
            return

        px_w = max(1, int(round(fw * self.dpi)))
        px_h = max(1, int(round(fh * self.dpi)))

        # Cap pixel size to 2048 to prevent memory blowups on huge banners
        max_dim = max(px_w, px_h)
        if max_dim > 2048:
            scale = 2048.0 / float(max_dim)
            px_w = max(1, int(round(px_w * scale)))
            px_h = max(1, int(round(px_h * scale)))

        try:
            png_bytes = to_png(data, px_w, px_h)
        except Exception:
            return

        b64_str = base64.b64encode(png_bytes).decode("ascii")
        href = f"data:image/png;base64,{b64_str}"

        # Corners in shape local coordinates:
        # Visio Y-up: (offx, offy + fh) is TOP-LEFT, (offx, offy) is BOTTOM-LEFT
        tl_x, tl_y = local_to_master(self.master, s, offx, offy + fh)
        tr_x, tr_y = local_to_master(self.master, s, offx + fw, offy + fh)
        bl_x, bl_y = local_to_master(self.master, s, offx, offy)

        tl_svg = self.to_svg(tl_x, tl_y)
        tr_svg = self.to_svg(tr_x, tr_y)
        bl_svg = self.to_svg(bl_x, bl_y)

        ux = (tr_svg[0] - tl_svg[0]) / fw
        uy = (tr_svg[1] - tl_svg[1]) / fw
        vx = (bl_svg[0] - tl_svg[0]) / fh
        vy = (bl_svg[1] - tl_svg[1]) / fh

        clip_attr = ""
        # Check if clipping to [0, 0, shape.width, shape.height] is required
        needs_clip = (abs(offx) > 1e-4 or abs(offy) > 1e-4 or
                      abs(fw - s.width) > 1e-4 or abs(fh - s.height) > 1e-4)

        if needs_clip and s.width > 0 and s.height > 0:
            self.clip_count += 1
            clip_id = f"clip_{s.id}_{self.clip_count}"
            c_tl = self.to_svg(*local_to_master(self.master, s, 0, s.height))
            c_tr = self.to_svg(*local_to_master(self.master, s, s.width, s.height))
            c_br = self.to_svg(*local_to_master(self.master, s, s.width, 0))
            c_bl = self.to_svg(*local_to_master(self.master, s, 0, 0))
            self.defs.append(
                f'<clipPath id="{clip_id}">'
                f'<polygon points="{c_tl[0]:.6f},{c_tl[1]:.6f} {c_tr[0]:.6f},{c_tr[1]:.6f} '
                f'{c_br[0]:.6f},{c_br[1]:.6f} {c_bl[0]:.6f},{c_bl[1]:.6f}"/>'
                f'</clipPath>'
            )
            clip_attr = f' clip-path="url(#{clip_id})"'

        # Render image with affine transform
        out.append(
            f'<g transform="matrix({ux:.6f} {uy:.6f} {vx:.6f} {vy:.6f} {tl_svg[0]:.6f} {tl_svg[1]:.6f})"{clip_attr}>'
            f'<image x="0" y="0" width="{fw:.6f}" height="{fh:.6f}" xlink:href="{href}" preserveAspectRatio="none"/>'
            f'</g>'
        )

    def render_geom(self, s: Shape, g: Geom, out: List[str]):
        rows = g.ordered_rows()
        if not rows:
            return

        # Check line style
        stroke_spec = "none"
        stroke_w = 0.01
        stroke_dash = ""
        stroke_opacity = 1.0

        if not g.no_line:
            line = self.doc.resolve(s, "line")
            if line:
                pat = line.get("pattern", 1)
                if pat > 0:
                    c = line.get("color", (0, 0, 0))
                    stroke_spec = f"rgb({c[0]},{c[1]},{c[2]})"
                    stroke_w = max(line.get("width", 0.01), 0.005)
                    stroke_opacity = line.get("alpha", 1.0)
                    stroke_dash = self._dash_pattern(pat, stroke_w)
            else:
                stroke_spec = "rgb(0,0,0)"

        # Check fill style
        fill_spec = "none"
        fill_opacity = 1.0

        if not g.no_fill:
            fill = self.doc.resolve(s, "fill")
            if fill:
                pat = fill.get("pattern", 1)
                fg = fill.get("fg", (255, 255, 255))
                bg = fill.get("bg", (0, 0, 0))
                if pat == 0:
                    fill_spec = "none"
                elif pat == 1:
                    fill_spec = f"rgb({fg[0]},{fg[1]},{fg[2]})"
                    fill_opacity = fill.get("fg_alpha", 1.0)
                elif 25 <= pat <= 40:
                    self.grad_count += 1
                    gid = f"grad_{self.grad_count}"
                    self.defs.append(
                        f'<linearGradient id="{gid}" x1="0%" y1="0%" x2="0%" y2="100%">'
                        f'<stop offset="0%" stop-color="rgb({fg[0]},{fg[1]},{fg[2]})" stop-opacity="{fill.get("fg_alpha", 1.0):.2f}"/>'
                        f'<stop offset="100%" stop-color="rgb({bg[0]},{bg[1]},{bg[2]})" stop-opacity="{fill.get("bg_alpha", 1.0):.2f}"/>'
                        f'</linearGradient>'
                    )
                    fill_spec = f"url(#{gid})"
                else:
                    fill_spec = f"rgb({fg[0]},{fg[1]},{fg[2]})"
                    fill_opacity = fill.get("fg_alpha", 1.0)
            else:
                fill_spec = "none"

        d_tokens = []
        cur_x, cur_y = 0.0, 0.0

        for row in rows:
            t = row[0]
            if t == "M":
                cur_x, cur_y = row[1], row[2]
                sx, sy = self.to_svg(*local_to_master(self.master, s, cur_x, cur_y))
                d_tokens.append(f"M {sx:.6f} {sy:.6f}")
            elif t == "L":
                cur_x, cur_y = row[1], row[2]
                sx, sy = self.to_svg(*local_to_master(self.master, s, cur_x, cur_y))
                d_tokens.append(f"L {sx:.6f} {sy:.6f}")
            elif t == "A":
                x2, y2, bow = row[1], row[2], row[3]
                x1_pg, y1_pg = local_to_master(self.master, s, cur_x, cur_y)
                x2_pg, y2_pg = local_to_master(self.master, s, x2, y2)
                cur_x, cur_y = x2, y2
                sx1, sy1 = self.to_svg(x1_pg, y1_pg)
                sx2, sy2 = self.to_svg(x2_pg, y2_pg)
                chord = math.hypot(sx2 - sx1, sy2 - sy1)
                if abs(bow) < 1e-6 or chord < 1e-6:
                    d_tokens.append(f"L {sx2:.6f} {sy2:.6f}")
                else:
                    radius = (4.0 * bow * bow + chord * chord) / (8.0 * abs(bow))
                    large_arc = 1 if abs(bow) > radius else 0
                    sweep = 1 if bow > 0 else 0
                    d_tokens.append(f"A {radius:.6f} {radius:.6f} 0 {large_arc} {sweep} {sx2:.6f} {sy2:.6f}")
            elif t == "EA":
                x3, y3, x2, y2, ang, ecc = row[1], row[2], row[3], row[4], row[5], row[6]
                p3_pg = local_to_master(self.master, s, x3, y3)
                p2_pg = local_to_master(self.master, s, x2, y2)
                p1_pg = local_to_master(self.master, s, cur_x, cur_y)
                cur_x, cur_y = x3, y3
                s1 = self.to_svg(*p1_pg)
                s2 = self.to_svg(*p2_pg)
                s3 = self.to_svg(*p3_pg)
                arc_cmd = self._elliptical_arc(s1, s2, s3, ang, ecc)
                d_tokens.append(arc_cmd)
            elif t == "E":
                cx, cy, xl, yl, xt, yt = row[1], row[2], row[3], row[4], row[5], row[6]
                c_svg = self.to_svg(*local_to_master(self.master, s, cx, cy))
                l_svg = self.to_svg(*local_to_master(self.master, s, xl, yl))
                t_svg = self.to_svg(*local_to_master(self.master, s, xt, yt))
                rx = math.hypot(l_svg[0] - c_svg[0], l_svg[1] - c_svg[1])
                ry = math.hypot(t_svg[0] - c_svg[0], t_svg[1] - c_svg[1])
                # Render complete ellipse using 2 semicircular arcs
                d_tokens.append(f"M {c_svg[0] - rx:.6f} {c_svg[1]:.6f} "
                                f"A {rx:.6f} {ry:.6f} 0 1 0 {c_svg[0] + rx:.6f} {c_svg[1]:.6f} "
                                f"A {rx:.6f} {ry:.6f} 0 1 0 {c_svg[0] - rx:.6f} {c_svg[1]:.6f} Z")
            elif t == "P":
                x, y, xt, yt, pts = row[1], row[2], row[3], row[4], row[5]
                for px, py in pts:
                    rx = px * s.width if xt == 0 else px
                    ry = py * s.height if yt == 0 else py
                    sx, sy = self.to_svg(*local_to_master(self.master, s, rx, ry))
                    d_tokens.append(f"L {sx:.6f} {sy:.6f}")
                cur_x, cur_y = x, y
                sx, sy = self.to_svg(*local_to_master(self.master, s, x, y))
                d_tokens.append(f"L {sx:.6f} {sy:.6f}")
            elif t == "N":
                x, y, xt, yt, deg, pts, knots, weights = row[1], row[2], row[3], row[4], row[5], row[6], row[7], row[8]
                ctrl_pts = [(cur_x, cur_y)]
                for px, py in pts:
                    cx = px * s.width if xt == 0 else px
                    cy = py * s.height if yt == 0 else py
                    ctrl_pts.append((cx, cy))
                ctrl_pts.append((x, y))
                cur_x, cur_y = x, y
                samples = _de_boor(deg, ctrl_pts, knots, weights, num_samples=25)
                for pt in samples[1:]:
                    sx, sy = self.to_svg(*local_to_master(self.master, s, pt[0], pt[1]))
                    d_tokens.append(f"L {sx:.6f} {sy:.6f}")
            elif t == "BZ":
                x, y, x1, y1, x2, y2 = row[1], row[2], row[3], row[4], row[5], row[6]
                cur_x, cur_y = x, y
                s1 = self.to_svg(*local_to_master(self.master, s, x1, y1))
                s2 = self.to_svg(*local_to_master(self.master, s, x2, y2))
                s_end = self.to_svg(*local_to_master(self.master, s, x, y))
                d_tokens.append(f"C {s1[0]:.6f} {s1[1]:.6f}, {s2[0]:.6f} {s2[1]:.6f}, {s_end[0]:.6f} {s_end[1]:.6f}")
            elif t == "QB":
                x, y, x1, y1 = row[1], row[2], row[3], row[4]
                cur_x, cur_y = x, y
                s1 = self.to_svg(*local_to_master(self.master, s, x1, y1))
                s_end = self.to_svg(*local_to_master(self.master, s, x, y))
                d_tokens.append(f"Q {s1[0]:.6f} {s1[1]:.6f}, {s_end[0]:.6f} {s_end[1]:.6f}")
            elif t in ("SS", "SK"):
                cur_x, cur_y = row[1], row[2]
                sx, sy = self.to_svg(*local_to_master(self.master, s, cur_x, cur_y))
                d_tokens.append(f"L {sx:.6f} {sy:.6f}")

        if not d_tokens:
            return

        d_str = " ".join(d_tokens)
        dash_attr = f' stroke-dasharray="{stroke_dash}"' if stroke_dash else ""
        fill_op = f' fill-opacity="{fill_opacity:.2f}"' if fill_opacity < 0.999 else ""
        stroke_op = f' stroke-opacity="{stroke_opacity:.2f}"' if stroke_opacity < 0.999 else ""

        out.append(
            f'<path d="{d_str}" fill="{fill_spec}" stroke="{stroke_spec}" '
            f'stroke-width="{stroke_w:.6f}" stroke-linecap="round" stroke-linejoin="round"'
            f'{fill_op}{stroke_op}{dash_attr}/>'
        )

    def _elliptical_arc(self, s1, s2, s3, angle, ecc):
        # 3 points: s1 (start), s2 (mid/control), s3 (end)
        x1, y1 = s1
        x2, y2 = s2
        x3, y3 = s3
        dx = x3 - x1
        dy = y3 - y1
        chord = math.hypot(dx, dy)
        if chord < 1e-6 or ecc <= 0:
            return f"L {x3:.6f} {y3:.6f}"

        # Rotate by angle and scale by ecc to find circumcircle
        ca = math.cos(angle)
        sa = math.sin(angle)
        x1n = x1 * ca + y1 * sa
        y1n = ecc * (y1 * ca - x1 * sa)
        x2n = x2 * ca + y2 * sa
        y2n = ecc * (y2 * ca - x2 * sa)
        x3n = x3 * ca + y3 * sa
        y3n = ecc * (y3 * ca - x3 * sa)

        denom = 2.0 * ((x1n - x2n) * (y2n - y3n) - (x2n - x3n) * (y1n - y2n))
        if abs(denom) < 1e-10:
            return f"L {x3:.6f} {y3:.6f}"

        x0 = ((x1n - x2n) * (x1n + x2n) * (y2n - y3n) - (x2n - x3n) * (x2n + x3n) * (y1n - y2n) +
              (y1n - y2n) * (y2n - y3n) * (y1n - y3n)) / denom
        y0 = ((x1n - x2n) * (x2n - x3n) * (x1n - x3n) + (x2n - x3n) * (y1n - y2n) * (y1n + y2n) -
              (x1n - x2n) * (y2n - y3n) * (y2n + y3n)) / -denom

        rx = math.hypot(x1n - x0, y1n - y0)
        ry = rx / ecc

        centre_side = (x3n - x1n) * (y0 - y1n) - (y3n - y1n) * (x0 - x1n)
        mid_side = (x3n - x1n) * (y2n - y1n) - (y3n - y1n) * (x2n - x1n)
        large_arc = 1 if ((centre_side > 0 and mid_side > 0) or (centre_side < 0 and mid_side < 0)) else 0
        sweep = 1 if mid_side <= 0 else 0

        ang_deg = math.degrees(angle)
        return f"A {rx:.6f} {ry:.6f} {ang_deg:.2f} {large_arc} {sweep} {x3:.6f} {y3:.6f}"

    def _dash_pattern(self, pat: int, lw: float) -> str:
        # Stroke dash patterns based on Visio specifications
        patterns = {
            2: f"{lw * 2:.4f},{lw * 2:.4f}",
            3: f"{lw * 8:.4f},{lw * 4:.4f}",
            4: f"{lw * 8:.4f},{lw * 3:.4f},{lw * 2:.4f},{lw * 3:.4f}",
            5: f"{lw * 8:.4f},{lw * 3:.4f},{lw * 2:.4f},{lw * 2:.4f},{lw * 2:.4f},{lw * 3:.4f}",
            6: f"{lw * 15:.4f},{lw * 5:.4f}",
            7: f"{lw * 4:.4f},{lw * 3:.4f}",
        }
        return patterns.get(pat, "")

    def render_text(self, s: Shape, out: List[str]):
        txf = s.txtxform
        if txf:
            cx = txf.get("pinx", s.width / 2.0)
            cy = txf.get("piny", s.height / 2.0)
        else:
            cx = s.width / 2.0
            cy = s.height / 2.0

        sx, sy = self.to_svg(*local_to_master(self.master, s, cx, cy))

        ch = self.doc.resolve(s, "char")
        font_col = ch.get("color", (0, 0, 0)) if ch else (0, 0, 0)
        font_size = ch.get("size", 10.0 / 72.0) if ch else (10.0 / 72.0)
        font_family = ch.get("font", "Arial") if ch else "Arial"
        bold = ch.get("bold", False) if ch else False
        italic = ch.get("italic", False) if ch else False

        para = self.doc.resolve(s, "para")
        align_code = para.get("align", 1) if para else 1
        anchor = {0: "start", 1: "middle", 2: "end"}.get(align_code, "middle")

        weight = ' font-weight="bold"' if bold else ""
        style = ' font-style="italic"' if italic else ""

        lines = s.text.split("\n")
        line_height = font_size * 1.2
        start_y = sy - (len(lines) - 1) * line_height / 2.0

        escaped_lines = [html.escape(l) for l in lines]
        tspan_elems = []
        for i, l in enumerate(escaped_lines):
            y_pos = start_y + i * line_height
            tspan_elems.append(f'<tspan x="{sx:.6f}" y="{y_pos:.6f}">{l}</tspan>')

        out.append(
            f'<text x="{sx:.6f}" y="{sy:.6f}" font-family="{font_family}" font-size="{font_size:.6f}" '
            f'fill="rgb({font_col[0]},{font_col[1]},{font_col[2]})" text-anchor="{anchor}"'
            f'{weight}{style}>'
            + "".join(tspan_elems) +
            '</text>'
        )


def render_master_svg(doc: Document, master: Master, dpi: int = 150) -> Tuple[bytes, float, float]:
    """Render master to clean SVG bytes. Returns (svg_bytes, width_inches, height_inches)."""
    renderer = MasterRenderer(doc, master, dpi=dpi)
    return renderer.render()


def render_master_png(doc: Document, master: Master, dpi: int = 150) -> bytes:
    """Render master to PNG bytes."""
    svg_bytes, w_in, h_in = render_master_svg(doc, master, dpi=dpi)

    if fitz is not None:
        try:
            fdoc = fitz.open(stream=svg_bytes, filetype="svg")
            page = fdoc[0]
            # SVG width/height is already in points (72dpi), so scale by (dpi / 72.0)
            zoom = float(dpi) / 72.0
            pix = page.get_pixmap(matrix=fitz.Matrix(zoom, zoom), alpha=True)
            return pix.tobytes("png")
        except Exception:
            pass

    # Fallback to direct GDI+ / PIL if needed
    try:
        from PIL import Image
        import io
        img = Image.new("RGBA", (max(1, int(w_in * dpi)), max(1, int(h_in * dpi))), (0, 0, 0, 0))
        bio = io.BytesIO()
        img.save(bio, format="PNG")
        return bio.getvalue()
    except Exception:
        return b""
