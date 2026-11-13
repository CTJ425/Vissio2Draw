"""Parse modern Visio .vssx / .vsdx XML-based archives into model.Document."""
import io
import math
import posixpath
import re
import struct
import zipfile
import xml.etree.ElementTree as ET

from .model import Document, Master, Shape, Style, Geom

DEFAULT_COLORS = [
    (0, 0, 0, 0),          # 0: Black
    (255, 255, 255, 0),    # 1: White
    (255, 0, 0, 0),        # 2: Red
    (0, 255, 0, 0),        # 3: Green
    (0, 0, 255, 0),        # 4: Blue
    (255, 255, 0, 0),      # 5: Yellow
    (255, 0, 255, 0),      # 6: Magenta
    (0, 255, 255, 0),      # 7: Cyan
    (128, 0, 0, 0),        # 8
    (0, 128, 0, 0),        # 9
    (0, 0, 128, 0),        # 10
    (128, 128, 0, 0),      # 11
    (128, 0, 128, 0),      # 12
    (0, 128, 128, 0),      # 13
    (192, 192, 192, 0),    # 14
    (128, 128, 128, 0),    # 15
    (153, 153, 255, 0),    # 16
    (153, 51, 102, 0),     # 17
    (255, 255, 204, 0),    # 18
    (204, 255, 255, 0),    # 19
    (102, 0, 102, 0),      # 20
    (255, 128, 128, 0),    # 21
    (0, 102, 204, 0),      # 22
    (204, 204, 255, 0),    # 23
]


def _tag(elem):
    """Strip XML namespace."""
    tag = elem.tag
    if "}" in tag:
        return tag.split("}", 1)[1]
    return tag


def _parse_rels(xml_bytes):
    """Parse .rels file content into dict of rId -> Target."""
    rels = {}
    if not xml_bytes:
        return rels
    try:
        root = ET.fromstring(xml_bytes)
        for child in root:
            if _tag(child) == "Relationship":
                rid = child.attrib.get("Id")
                target = child.attrib.get("Target")
                if rid and target:
                    rels[rid] = target
    except ET.ParseError:
        pass
    return rels


class VsdxParser:
    def __init__(self, z):
        self.z = z
        self.doc = Document()
        self.colors = list(DEFAULT_COLORS)
        self.names_in_zip = set(z.namelist())

    def parse(self):
        self._parse_document()
        self._parse_masters()
        return self.doc

    def _read_xml(self, name):
        if name in self.names_in_zip:
            try:
                return ET.fromstring(self.z.read(name))
            except ET.ParseError:
                return None
        return None

    def _read_rels(self, part_path):
        """Read relationships for a given part path."""
        dirname, filename = posixpath.split(part_path)
        rels_path = posixpath.join(dirname, "_rels", filename + ".rels")
        if rels_path in self.names_in_zip:
            return _parse_rels(self.z.read(rels_path))
        return {}

    def _parse_color(self, val):
        if not val or val in ("TheData", "No Formula", "Inh"):
            return None
        val = str(val).strip()
        if val.startswith("#"):
            try:
                r = int(val[1:3], 16)
                g = int(val[3:5], 16)
                b = int(val[5:7], 16)
                a = int(val[7:9], 16) if len(val) >= 9 else 0
                return (r, g, b, a)
            except ValueError:
                return (0, 0, 0, 0)
        try:
            idx = int(float(val))
            if 0 <= idx < len(self.colors):
                return self.colors[idx]
        except (ValueError, TypeError):
            pass
        return (0, 0, 0, 0)

    def _parse_document(self):
        doc_elem = self._read_xml("visio/document.xml")
        if doc_elem is None:
            return

        # 1. Colors
        for c in doc_elem.iter():
            if _tag(c) == "ColorEntry":
                try:
                    idx = int(c.attrib.get("IX", "-1"))
                    rgb = c.attrib.get("RGB", "")
                    if idx >= 0 and rgb.startswith("#"):
                        r = int(rgb[1:3], 16)
                        g = int(rgb[3:5], 16)
                        b = int(rgb[5:7], 16)
                        col = (r, g, b, 0)
                        while len(self.colors) <= idx:
                            self.colors.append((0, 0, 0, 0))
                        self.colors[idx] = col
                except (ValueError, IndexError):
                    pass

        # 2. StyleSheets
        for elem in doc_elem.iter():
            if _tag(elem) == "StyleSheet":
                try:
                    sid = int(elem.attrib.get("ID", "0"))
                    st = Style(sid)
                    st.name = elem.attrib.get("NameU") or elem.attrib.get("Name", "")
                    lp = elem.attrib.get("LineStyle")
                    fp = elem.attrib.get("FillStyle")
                    tp = elem.attrib.get("TextStyle")
                    st.line_parent = int(lp) if lp is not None and lp != "" else None
                    st.fill_parent = int(fp) if fp is not None and fp != "" else None
                    st.text_parent = int(tp) if tp is not None and tp != "" else None
                    self._populate_style(st, elem)
                    self.doc.styles[sid] = st
                except (ValueError, TypeError):
                    pass

    def _populate_style(self, st, elem):
        cells = {}
        for c in elem.findall(".//{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
            n = c.attrib.get("N")
            v = c.attrib.get("V")
            u = c.attrib.get("U")
            if n:
                cells[n] = (v, u)

        # Line
        lw = self._get_dim(cells, "LineWeight", 0.01)
        lc = self._parse_color(self._get_val(cells, "LineColor", "0"))
        lpat = int(float(self._get_val(cells, "LinePattern", "1") or 1))
        ltrans = float(self._get_val(cells, "LineColorTrans", "0") or 0.0)
        rounding = float(self._get_val(cells, "Rounding", "0") or 0.0)
        ba = int(float(self._get_val(cells, "BeginArrow", "0") or 0))
        ea = int(float(self._get_val(cells, "EndArrow", "0") or 0))
        lcap = int(float(self._get_val(cells, "LineCap", "0") or 0))
        st.line = dict(width=lw, color=lc[:3] if lc else (0, 0, 0), alpha=1.0 - ltrans,
                       pattern=lpat, rounding=rounding, begin=ba, end=ea, cap=lcap)

        # Fill
        fg = self._parse_color(self._get_val(cells, "FillForegnd", "1"))
        bg = self._parse_color(self._get_val(cells, "FillBkgnd", "0"))
        fpat = int(float(self._get_val(cells, "FillPattern", "1") or 1))
        fgtrans = float(self._get_val(cells, "FillForegndTrans", "0") or 0.0)
        bgtrans = float(self._get_val(cells, "FillBkgndTrans", "0") or 0.0)
        shpat = int(float(self._get_val(cells, "ShdwPattern", "0") or 0))
        st.fill = dict(fg=fg[:3] if fg else (255, 255, 255), fg_alpha=1.0 - fgtrans,
                       bg=bg[:3] if bg else (0, 0, 0), bg_alpha=1.0 - bgtrans,
                       pattern=fpat, shadow=shpat)

        # TextBlock
        lm = self._get_dim(cells, "LeftMargin", 0.0)
        rm = self._get_dim(cells, "RightMargin", 0.0)
        tm = self._get_dim(cells, "TopMargin", 0.0)
        bm = self._get_dim(cells, "BottomMargin", 0.0)
        va = int(float(self._get_val(cells, "VerticalAlign", "1") or 1))
        st.textblock = dict(left=lm, right=rm, top=tm, bottom=bm, valign=va)

        # Char
        char_sec = None
        for sec in elem.findall(".//{http://schemas.microsoft.com/office/visio/2012/main}Section"):
            if sec.attrib.get("N") == "Character":
                char_sec = sec
                break
        if char_sec is not None:
            c_cells = {}
            for c in char_sec.findall(".//{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
                c_cells[c.attrib.get("N")] = (c.attrib.get("V"), c.attrib.get("U"))
            sz = self._get_dim(c_cells, "Size", 12.0 / 72.0)
            col = self._parse_color(self._get_val(c_cells, "Color", "0"))
            fnt = self._get_val(c_cells, "Font", "Arial")
            sty = int(float(self._get_val(c_cells, "Style", "0") or 0))
            st.char = dict(count=0, font=fnt, color=col[:3] if col else (0, 0, 0),
                           alpha=1.0, size=sz, bold=bool(sty & 1), italic=bool(sty & 2),
                           underline=bool(sty & 4))

    def _get_val(self, cells, name, default=""):
        if name in cells:
            v = cells[name][0]
            if v is not None and v != "" and v != "Inh":
                return v
        return default

    def _get_dim(self, cells, name, default=0.0):
        if name in cells:
            v, u = cells[name]
            if v is not None and v != "" and v != "Inh":
                try:
                    num = float(v)
                    if u == "PT":
                        return num / 72.0
                    return num
                except ValueError:
                    pass
        return default

    def _parse_masters(self):
        masters_elem = self._read_xml("visio/masters/masters.xml")
        rels = self._read_rels("visio/masters/masters.xml")

        if masters_elem is not None:
            for child in masters_elem:
                if _tag(child) == "Master":
                    self._parse_one_master(child, rels, base_dir="visio/masters")

        # Also support drawing pages in .vsdx
        if not self.doc.masters:
            pages_elem = self._read_xml("visio/pages/pages.xml")
            page_rels = self._read_rels("visio/pages/pages.xml")
            if pages_elem is not None:
                for child in pages_elem:
                    if _tag(child) == "Page":
                        self._parse_one_master(child, page_rels, base_dir="visio/pages")

    def _parse_one_master(self, elem, rels, base_dir):
        mid = int(elem.attrib.get("ID", "0"))
        name = elem.attrib.get("NameU") or elem.attrib.get("Name", "")
        master = Master(mid, name)

        target_file = None
        for sub in elem:
            if _tag(sub) == "Rel":
                rid = sub.attrib.get("{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id")
                if rid in rels:
                    target_file = posixpath.normpath(posixpath.join(base_dir, rels[rid]))
                    break

        if not target_file:
            # Fallback guessing
            cand = f"{base_dir}/master{mid + 1}.xml"
            if cand in self.names_in_zip:
                target_file = cand

        if target_file and target_file in self.names_in_zip:
            content_elem = self._read_xml(target_file)
            part_rels = self._read_rels(target_file)
            if content_elem is not None:
                shapes_elem = None
                for c in content_elem:
                    if _tag(c) == "Shapes":
                        shapes_elem = c
                        break
                if shapes_elem is not None:
                    self._parse_shapes(master, shapes_elem, parent_id=0, part_dir=posixpath.dirname(target_file), part_rels=part_rels)

        master.build_tree()
        self.doc.masters.append(master)

    def _parse_shapes(self, master, shapes_elem, parent_id, part_dir, part_rels):
        for child in shapes_elem:
            if _tag(child) == "Shape":
                self._parse_shape(master, child, parent_id, part_dir, part_rels)

    def _parse_shape(self, master, elem, parent_id, part_dir, part_rels):
        sid = int(elem.attrib.get("ID", "0"))
        s = Shape(sid)
        s.parent = parent_id
        s.name = elem.attrib.get("NameU") or elem.attrib.get("Name", "")
        s.type = elem.attrib.get("Type", "Shape")

        ls = elem.attrib.get("LineStyle")
        fs = elem.attrib.get("FillStyle")
        ts = elem.attrib.get("TextStyle")
        s.line_style = int(ls) if ls is not None and ls != "" else None
        s.fill_style = int(fs) if fs is not None and fs != "" else None
        s.text_style = int(ts) if ts is not None and ts != "" else None

        m_ref = elem.attrib.get("Master")
        ms_ref = elem.attrib.get("MasterShape")
        if m_ref is not None:
            s.master_ref = (int(m_ref), int(ms_ref) if ms_ref is not None else 0)

        cells = {}
        for c in elem.findall("{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
            n = c.attrib.get("N")
            v = c.attrib.get("V")
            u = c.attrib.get("U")
            f = c.attrib.get("F")
            if n:
                cells[n] = (v, u, f)

        # Transforms
        s.pinx = float(self._get_cval(cells, "PinX", 0.0))
        s.piny = float(self._get_cval(cells, "PinY", 0.0))
        s.width = float(self._get_cval(cells, "Width", 0.0))
        s.height = float(self._get_cval(cells, "Height", 0.0))
        s.locx = float(self._get_cval(cells, "LocPinX", 0.0))
        s.locy = float(self._get_cval(cells, "LocPinY", 0.0))
        s.angle = float(self._get_cval(cells, "Angle", 0.0))
        s.flipx = bool(int(float(self._get_cval(cells, "FlipX", 0.0) or 0)))
        s.flipy = bool(int(float(self._get_cval(cells, "FlipY", 0.0) or 0)))

        if "BeginX" in cells and "EndX" in cells:
            bx = float(self._get_cval(cells, "BeginX", 0.0))
            by = float(self._get_cval(cells, "BeginY", 0.0))
            ex = float(self._get_cval(cells, "EndX", 0.0))
            ey = float(self._get_cval(cells, "EndY", 0.0))
            s.xform1d = [bx, by, ex, ey]

        if "TxtPinX" in cells:
            s.txtxform = dict(
                pinx=float(self._get_cval(cells, "TxtPinX", s.width / 2.0)),
                piny=float(self._get_cval(cells, "TxtPinY", s.height / 2.0)),
                width=float(self._get_cval(cells, "TxtWidth", s.width)),
                height=float(self._get_cval(cells, "TxtHeight", s.height)),
                locx=float(self._get_cval(cells, "TxtLocPinX", s.width / 2.0)),
                locy=float(self._get_cval(cells, "TxtLocPinY", s.height / 2.0)),
                angle=float(self._get_cval(cells, "TxtAngle", 0.0)),
            )

        s.hide_text = bool(int(float(self._get_cval(cells, "HideText", 0.0) or 0)))

        # Line style
        if any(k in cells for k in ("LineWeight", "LineColor", "LinePattern")):
            lw = self._get_cdim(cells, "LineWeight", 0.01)
            lc = self._parse_color(self._get_cval(cells, "LineColor", "0"))
            lpat = int(float(self._get_cval(cells, "LinePattern", "1") or 1))
            ltrans = float(self._get_cval(cells, "LineColorTrans", "0") or 0.0)
            rounding = float(self._get_cval(cells, "Rounding", "0") or 0.0)
            ba = int(float(self._get_cval(cells, "BeginArrow", "0") or 0))
            ea = int(float(self._get_cval(cells, "EndArrow", "0") or 0))
            lcap = int(float(self._get_cval(cells, "LineCap", "0") or 0))
            s.line = dict(width=lw, color=lc[:3] if lc else (0, 0, 0), alpha=1.0 - ltrans,
                          pattern=lpat, rounding=rounding, begin=ba, end=ea, cap=lcap)

        # Fill style
        if any(k in cells for k in ("FillForegnd", "FillBkgnd", "FillPattern")):
            fg = self._parse_color(self._get_cval(cells, "FillForegnd", "1"))
            bg = self._parse_color(self._get_cval(cells, "FillBkgnd", "0"))
            fpat = int(float(self._get_cval(cells, "FillPattern", "1") or 1))
            fgtrans = float(self._get_cval(cells, "FillForegndTrans", "0") or 0.0)
            bgtrans = float(self._get_cval(cells, "FillBkgndTrans", "0") or 0.0)
            shpat = int(float(self._get_cval(cells, "ShdwPattern", "0") or 0))
            s.fill = dict(fg=fg[:3] if fg else (255, 255, 255), fg_alpha=1.0 - fgtrans,
                          bg=bg[:3] if bg else (0, 0, 0), bg_alpha=1.0 - bgtrans,
                          pattern=fpat, shadow=shpat)

        # Foreign
        offx = float(self._get_cval(cells, "ImgOffsetX", 0.0))
        offy = float(self._get_cval(cells, "ImgOffsetY", 0.0))
        fw = float(self._get_cval(cells, "ImgWidth", s.width))
        fh = float(self._get_cval(cells, "ImgHeight", s.height))

        # Check ForeignData
        for fd in elem.findall("{http://schemas.microsoft.com/office/visio/2012/main}ForeignData"):
            ftype = fd.attrib.get("ForeignType", "")
            raw_bytes = None
            rel_elem = fd.find("{http://schemas.microsoft.com/office/visio/2012/main}Rel")
            if rel_elem is not None:
                rid = rel_elem.attrib.get("{http://schemas.openxmlformats.org/officeDocument/2006/relationships}id")
                if rid and rid in part_rels:
                    media_path = posixpath.normpath(posixpath.join(part_dir, part_rels[rid]))
                    if media_path in self.names_in_zip:
                        raw_bytes = self.z.read(media_path)
            if raw_bytes is None and fd.text:
                import base64
                try:
                    raw_bytes = base64.b64decode(fd.text.strip())
                except Exception:
                    pass
            if raw_bytes is not None:
                s.type = "Foreign"
                s.foreign = dict(data=raw_bytes, offx=offx, offy=offy, w=fw, h=fh, ftype=ftype)

        # Geometry sections
        for sec in elem.findall("{http://schemas.microsoft.com/office/visio/2012/main}Section"):
            sec_n = sec.attrib.get("N")
            if sec_n == "Geometry":
                g = self._parse_geometry(sec, s)
                if g.rows:
                    s.geoms.append(g)
            elif sec_n == "Character":
                c_cells = {}
                for c in sec.findall(".//{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
                    c_cells[c.attrib.get("N")] = (c.attrib.get("V"), c.attrib.get("U"), c.attrib.get("F"))
                sz = self._get_cdim(c_cells, "Size", 12.0 / 72.0)
                col = self._parse_color(self._get_cval(c_cells, "Color", "0"))
                fnt = self._get_cval(c_cells, "Font", "Arial")
                sty = int(float(self._get_cval(c_cells, "Style", "0") or 0))
                s.chars.append(dict(count=0, font=fnt, color=col[:3] if col else (0, 0, 0),
                                    alpha=1.0, size=sz, bold=bool(sty & 1), italic=bool(sty & 2),
                                    underline=bool(sty & 4)))
            elif sec_n == "Paragraph":
                p_cells = {}
                for c in sec.findall(".//{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
                    p_cells[c.attrib.get("N")] = (c.attrib.get("V"), c.attrib.get("U"), c.attrib.get("F"))
                align = int(float(self._get_cval(p_cells, "HorizAlign", "1") or 1))
                s.paras.append(dict(count=0, align=align))

        # Text
        text_elem = elem.find("{http://schemas.microsoft.com/office/visio/2012/main}Text")
        if text_elem is not None:
            txt = "".join(text_elem.itertext()).strip()
            if txt:
                s.text = txt

        master.shapes[s.id] = s

        # Nested Shapes
        sub_shapes = elem.find("{http://schemas.microsoft.com/office/visio/2012/main}Shapes")
        if sub_shapes is not None:
            self._parse_shapes(master, sub_shapes, parent_id=s.id, part_dir=part_dir, part_rels=part_rels)

    def _parse_geometry(self, sec, s):
        g = Geom()
        sec_cells = {}
        for c in sec.findall("{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
            sec_cells[c.attrib.get("N")] = c.attrib.get("V")

        g.no_fill = sec_cells.get("NoFill") == "1"
        g.no_line = sec_cells.get("NoLine") == "1"
        g.no_show = sec_cells.get("NoShow") == "1"

        sw = s.width
        sh = s.height

        for row in sec.findall("{http://schemas.microsoft.com/office/visio/2012/main}Row"):
            t = row.attrib.get("T") or row.attrib.get("N")
            rcells = {}
            for c in row.findall("{http://schemas.microsoft.com/office/visio/2012/main}Cell"):
                rcells[c.attrib.get("N")] = (c.attrib.get("V"), c.attrib.get("F"))

            def rv(n, d=0.0):
                if n in rcells and rcells[n][0] is not None and rcells[n][0] != "":
                    try:
                        return float(rcells[n][0])
                    except ValueError:
                        pass
                return d

            def rf(n):
                return rcells.get(n, (None, None))[1] or ""

            rid = int(row.attrib.get("IX", "0"))
            parsed = None

            if t == "MoveTo":
                parsed = ("M", rv("X"), rv("Y"))
            elif t == "LineTo":
                parsed = ("L", rv("X"), rv("Y"))
            elif t == "ArcTo":
                parsed = ("A", rv("X"), rv("Y"), rv("A"))
            elif t == "EllipticalArcTo":
                parsed = ("EA", rv("X"), rv("Y"), rv("A"), rv("B"), rv("C"), rv("D"))
            elif t == "Ellipse":
                parsed = ("E", rv("X"), rv("Y"), rv("A"), rv("B"), rv("C"), rv("D"))
            elif t == "SplineStart":
                parsed = ("SS", rv("X"), rv("Y"))
            elif t == "SplineKnot":
                parsed = ("SK", rv("X"), rv("Y"))
            elif t == "RelMoveTo":
                parsed = ("M", rv("X") * sw, rv("Y") * sh)
            elif t == "RelLineTo":
                parsed = ("L", rv("X") * sw, rv("Y") * sh)
            elif t == "RelCubBezTo":
                parsed = ("BZ", rv("X") * sw, rv("Y") * sh, rv("A") * sw, rv("B") * sh, rv("C") * sw, rv("D") * sh)
            elif t == "RelQuadBezTo":
                parsed = ("QB", rv("X") * sw, rv("Y") * sh, rv("A") * sw, rv("B") * sh)
            elif t == "RelEllipticalArcTo":
                parsed = ("EA", rv("X") * sw, rv("Y") * sh, rv("A") * sw, rv("B") * sh, rv("C"), rv("D"))
            elif t == "PolylineTo":
                # Check formula in A
                f = rf("A")
                pts = self._parse_polyline_formula(f, sw, sh)
                if pts:
                    parsed = ("P", rv("X"), rv("Y"), 1, 1, pts)
                else:
                    parsed = ("L", rv("X"), rv("Y"))
            elif t == "NURBSTo":
                f = rf("E") or rf("A")
                nurbs_data = self._parse_nurbs_formula(f, sw, sh)
                if nurbs_data:
                    xt, yt, deg, pts, knots, weights = nurbs_data
                    parsed = ("N", rv("X"), rv("Y"), xt, yt, deg, pts, knots, weights)
                else:
                    parsed = ("L", rv("X"), rv("Y"))

            if parsed:
                g.rows.append((rid, parsed))

        return g

    def _parse_polyline_formula(self, formula, sw, sh):
        m = re.search(r"POLYLINE\s*\((.*)\)", formula, re.IGNORECASE)
        if not m:
            return None
        parts = [p.strip() for p in m.group(1).split(",")]
        if len(parts) < 4:
            return None
        try:
            xt = int(float(parts[0]))
            yt = int(float(parts[1]))
            coords = [float(p) for p in parts[2:]]
            pts = []
            for i in range(0, len(coords) - 1, 2):
                x = coords[i] * sw if xt == 0 else coords[i]
                y = coords[i + 1] * sh if yt == 0 else coords[i + 1]
                pts.append((x, y))
            return pts
        except Exception:
            return None

    def _parse_nurbs_formula(self, formula, sw, sh):
        m = re.search(r"NURBS\s*\((.*)\)", formula, re.IGNORECASE)
        if not m:
            return None
        parts = [p.strip() for p in m.group(1).split(",")]
        if len(parts) < 8:
            return None
        try:
            last_knot = float(parts[0])
            deg = int(float(parts[1]))
            xt = int(float(parts[2]))
            yt = int(float(parts[3]))
            rest = [float(p) for p in parts[4:]]
            pts = []
            knots = []
            weights = []
            for i in range(0, len(rest) - 3, 4):
                x = rest[i] * sw if xt == 0 else rest[i]
                y = rest[i + 1] * sh if yt == 0 else rest[i + 1]
                k = rest[i + 2]
                w = rest[i + 3]
                pts.append((x, y))
                knots.append(k)
                weights.append(w)
            knots.append(last_knot)
            return xt, yt, deg, pts, knots, weights
        except Exception:
            return None

    def _get_cval(self, cells, name, default=""):
        if name in cells:
            v = cells[name][0]
            if v is not None and v != "" and v != "Inh":
                return v
        return default

    def _get_cdim(self, cells, name, default=0.0):
        if name in cells:
            v, u, _ = cells[name]
            if v is not None and v != "" and v != "Inh":
                try:
                    num = float(v)
                    if u == "PT":
                        return num / 72.0
                    return num
                except ValueError:
                    pass
        return default


def load_vsdx(path):
    """Load a .vssx or .vsdx file and return a model.Document."""
    with zipfile.ZipFile(path, "r") as z:
        parser = VsdxParser(z)
        doc = parser.parse()
        doc.source = path
        return doc
