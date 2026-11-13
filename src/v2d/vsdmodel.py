"""Build a model.Document from binary Visio (.vss/.vsd) records."""
import struct

from .vsdbin import VsdReader
from .model import Document, Master, Shape, Style, Geom

MINUS_ONE = 0xFFFFFFFF


class R:
    def __init__(self, data):
        self.d = data
        self.p = 0

    def skip(self, n):
        self.p += n

    def u8(self):
        v = self.d[self.p]
        self.p += 1
        return v

    def u16(self):
        v = struct.unpack_from("<H", self.d, self.p)[0]
        self.p += 2
        return v

    def u32(self):
        v = struct.unpack_from("<I", self.d, self.p)[0]
        self.p += 4
        return v

    def f64(self):
        v = struct.unpack_from("<d", self.d, self.p)[0]
        self.p += 8
        return v

    def ud(self):
        """unit byte + double"""
        self.p += 1
        return self.f64()

    def left(self):
        return len(self.d) - self.p


def _utf16(b):
    s = b.decode("utf-16-le", "replace")
    i = s.find("\x00")
    return s if i < 0 else s[:i]


def _col(r):
    return (r.u8(), r.u8(), r.u8(), r.u8())


def _order_list(data):
    try:
        if len(data) < 8:
            return None
        sub, cl = struct.unpack_from("<II", data, 0)
        if sub > len(data) or 8 + sub + cl > len(data) + 4:
            return None
        n = min(cl, len(data) - 8 - sub) // 4
        return list(struct.unpack_from("<%dI" % n, data, 8 + sub)) if n > 0 else None
    except struct.error:
        return None


class Builder:
    def __init__(self):
        self.doc = Document()
        self.names = {}
        self.names_by_level = {}
        self.fonts = {}
        self.colours = []
        self.in_styles = False
        self.master = None
        self.obj = None          # current Shape or Style
        self.obj_level = 0
        self.geom = None
        self.page_ids = {}       # element id -> shape id (page level shape list)
        self.page_order = None
        self.stream_shape_id = MINUS_ONE

    def colour(self, idx, c):
        return c

    def from_index(self, idx):
        if idx < len(self.colours):
            return self.colours[idx]
        return (0, 0, 0, 0)

    def level_change(self, level):
        if self.obj is not None and level <= self.obj_level:
            self.close_obj()

    def close_obj(self):
        o = self.obj
        if isinstance(o, Shape):
            if getattr(o, "_ids", None) and getattr(o, "_order", None):
                o.child_order = [o._ids[e] for e in o._order if e in o._ids]
        self.obj = None
        self.geom = None

    def run(self, records):
        for r in records:
            self.level_change(r.level)
            if r.kind == "stream":
                self.on_stream(r)
            elif r.kind == "end":
                self.on_end(r)
            else:
                try:
                    self.on_chunk(r)
                except (struct.error, IndexError):
                    pass
        self.close_obj()
        return self.doc

    def on_stream(self, r):
        if r.type in (0x47, 0x48, 0x4e):
            self.stream_shape_id = r.id
        if r.type == 0x1a:
            self.in_styles = True
        elif r.type == 0x1e:
            name = self.names_by_level.get(r.level + 1, {}).get(r.id, "")
            if not name:
                for d in self.names_by_level.values():
                    if r.id in d:
                        name = d[r.id]
                        break
            self.master = Master(r.id, name)
            self.page_ids = {}
            self.page_order = None

    def on_end(self, r):
        if r.type == 0x1a:
            self.in_styles = False
        elif r.type == 0x1e and self.master is not None:
            m = self.master
            if self.page_order:
                m.order = [self.page_ids[e] for e in self.page_order if e in self.page_ids]
            m.build_tree()
            self.doc.masters.append(m)
            self.master = None

    def on_chunk(self, r):
        t = r.type
        d = r.data
        if t == 0x33:   # NAME2
            self.names[r.id] = _utf16(d[4:])
            return
        if t == 0xc9:   # NAMEIDX
            rd = R(d)
            cnt = rd.u32()
            cnt = min(cnt, rd.left() // 13)
            m = {}
            for _ in range(cnt):
                nid = rd.u32()
                rd.u32()
                eid = rd.u32()
                rd.skip(1)
                if nid in self.names:
                    m[eid] = self.names[nid]
            self.names_by_level[r.level] = m
            return
        if t == 0x34:   # NAMEIDX123
            m = {}
            for i in range(0, len(d) - 7, 8):
                nid, eid = struct.unpack_from("<II", d, i)
                if nid in self.names:
                    m[eid] = self.names[nid]
            self.names_by_level[r.level] = m
            return
        if t == 0xd7:   # FONTFACE
            self.fonts[r.id] = _utf16(d[4:68])
            return
        if t == 0x16:   # colours
            rd = R(d)
            rd.skip(2)
            n = rd.u8()
            rd.skip(1)
            self.colours = [_col(rd) for _ in range(n) if rd.left() >= 4]
            return
        if t in (0x47, 0x48, 0x4e):
            if self.master is None or self.in_styles:
                return
            rd = R(d)
            sid = r.id
            if sid == MINUS_ONE:
                sid = self.stream_shape_id
            self.stream_shape_id = MINUS_ONE
            s = Shape(sid)
            s.type = {0x47: "Group", 0x48: "Shape", 0x4e: "Foreign"}[t]
            try:
                rd.skip(10)
                s.parent = rd.u32()
                rd.skip(4)
                mp = rd.u32()
                rd.skip(4)
                ms = rd.u32()
                rd.skip(4)
                fs = rd.u32()
                rd.skip(4)
                ls = rd.u32()
                rd.skip(4)
                ts = rd.u32()
                s.fill_style = None if fs == MINUS_ONE else fs
                s.line_style = None if ls == MINUS_ONE else ls
                s.text_style = None if ts == MINUS_ONE else ts
                if mp != MINUS_ONE:
                    s.master_ref = (mp, ms)
            except struct.error:
                pass
            if s.parent == MINUS_ONE:
                s.parent = 0
            self.master.shapes[s.id] = s
            self.obj = s
            self.obj_level = r.level
            s._ids = {}
            s._order = None
            return
        if t == 0x4a:   # style sheet
            if not self.in_styles:
                return
            rd = R(d)
            st = Style(r.id)
            try:
                rd.skip(0x22)
                lp = rd.u32()
                rd.skip(4)
                fp = rd.u32()
                rd.skip(4)
                tp = rd.u32()
                st.line_parent = None if lp == MINUS_ONE else lp
                st.fill_parent = None if fp == MINUS_ONE else fp
                st.text_parent = None if tp == MINUS_ONE else tp
            except struct.error:
                pass
            self.doc.styles[st.id] = st
            self.obj = st
            self.obj_level = r.level
            return
        if t == 0x46:   # page sheet: acts as an object we ignore
            self.obj = None
            return

        o = self.obj
        if t == 0x65:   # shape list
            order = _order_list(d) if (r.trailer or r.kind == "blob") else None
            if isinstance(o, Shape):
                o._order = order
            elif self.master is not None and o is None:
                self.page_order = order
            return
        if t == 0x83:   # shape id
            sid = struct.unpack_from("<I", d, 0)[0]
            if isinstance(o, Shape):
                o._ids[r.id] = sid
            elif self.master is not None and o is None:
                self.page_ids[r.id] = sid
            return
        if o is None:
            return
        rd = R(d)
        if t == 0x85:   # line
            w = rd.ud()
            rd.skip(1)
            c = _col(rd)
            pat = rd.u8()
            rd.skip(1)
            rounding = rd.f64()
            rd.skip(1)
            sm = rd.u8()
            em = rd.u8()
            cap = rd.u8()
            o.line = dict(width=w, color=c[:3], alpha=1 - c[3] / 255.0, pattern=pat, rounding=rounding,
                          begin=sm, end=em, cap=cap)
        elif t == 0x86:  # fill and shadow
            fgi = rd.u8()
            fg = _col(rd)
            bgi = rd.u8()
            bg = _col(rd)
            if not any(fg) and not any(bg):
                fg = self.from_index(fgi)
                bg = self.from_index(bgi)
            pat = rd.u8()
            shi = rd.u8()
            sh = _col(rd)
            rd.u8()
            rd.skip(4)
            shpat = rd.u8()
            o.fill = dict(fg=fg[:3], fg_alpha=1 - fg[3] / 255.0, bg=bg[:3], bg_alpha=1 - bg[3] / 255.0,
                          pattern=pat, shadow=shpat)
        elif t == 0x87:  # text block
            lm = rd.ud()
            rm = rd.ud()
            tm = rd.ud()
            bm = rd.ud()
            va = rd.u8()
            o.textblock = dict(left=lm, right=rm, top=tm, bottom=bm, valign=va)
        elif t == 0x94:  # char IX
            cnt = rd.u32()
            fid = rd.u16()
            rd.skip(1)
            c = _col(rd)
            m1 = rd.u8()
            m2 = rd.u8()
            m3 = rd.u8()
            rd.u16()
            rd.skip(2)
            size = rd.f64()
            ch = dict(count=cnt, font=self.fonts.get(fid, ""), color=c[:3], alpha=1 - c[3] / 255.0, size=size,
                      bold=bool(m1 & 1), italic=bool(m1 & 2), underline=bool(m1 & 4))
            if isinstance(o, Style):
                if o.char is None:
                    o.char = ch
            else:
                o.chars.append(ch)
        elif t == 0x95:  # para IX
            cnt = rd.u32()
            for _ in range(6):
                rd.ud()
            align = rd.u8()
            p = dict(count=cnt, align=align)
            if isinstance(o, Style):
                if o.para is None:
                    o.para = p
            else:
                o.paras.append(p)
        if not isinstance(o, Shape):
            return
        if t == 0x9b:   # xform
            o.pinx, o.piny, o.width, o.height, o.locx, o.locy, o.angle = [rd.ud() for _ in range(7)]
            o.flipx = bool(rd.u8())
            o.flipy = bool(rd.u8())
        elif t == 0x9d:
            o.xform1d = [rd.ud() for _ in range(4)]
        elif t == 0x9c:
            v = [rd.ud() for _ in range(7)]
            o.txtxform = dict(pinx=v[0], piny=v[1], width=v[2], height=v[3], locx=v[4], locy=v[5], angle=v[6])
        elif t == 0x0e:
            o.text = _utf16(d[8:] + b"\x00\x00") if len(d) > 8 else ""
        elif t == 0xa4:
            o.hide_text = bool(d[0] & 0x20) if d else False
        elif t == 0x98:  # foreign data type
            ox, oy, w, h = rd.ud(), rd.ud(), rd.ud(), rd.ud()
            ftype = rd.u16()
            fmode = rd.u16()
            rd.skip(9)
            ffmt = rd.u32() if rd.left() >= 4 else 0
            f = o.foreign or {}
            f.update(offx=ox, offy=oy, w=w, h=h, ftype=ftype, fformat=ffmt)
            o.foreign = f
        elif t == 0x0c:  # foreign data
            f = o.foreign or {}
            f["data"] = bytes(d)
            o.foreign = f
        elif t == 0x1f:  # OLE data
            f = o.foreign or {}
            f["ole"] = f.get("ole", b"") + bytes(d)
            o.foreign = f
        elif t == 0x6c:  # geometry list -> new section
            g = Geom()
            if r.trailer or r.kind == "blob":
                g.order = _order_list(d)
            o.geoms.append(g)
            self.geom = g
        elif t == 0x89:
            if self.geom is None:
                self.geom = Geom()
                o.geoms.append(self.geom)
            fl = d[0] if d else 0
            self.geom.no_fill = bool(fl & 1)
            self.geom.no_line = bool(fl & 2)
            self.geom.no_show = bool(fl & 4)
        elif t == 0xd1:  # shape data (polyline / nurbs)
            dt = rd.u8()
            rd.skip(15)
            if dt == 0x80:
                xt, yt = rd.u8(), rd.u8()
                n = min(rd.u32(), rd.left() // 16)
                pts = [(rd.f64(), rd.f64()) for _ in range(n)]
                o.shape_data[r.id] = ("poly", xt, yt, pts)
            elif dt == 0x82:
                lk = rd.f64()
                deg = rd.u16()
                xt, yt = rd.u8(), rd.u8()
                n = min(rd.u32(), rd.left() // 32)
                pts, knots, weights = [], [], []
                for _ in range(n):
                    x, y, k, w = rd.f64(), rd.f64(), rd.f64(), rd.f64()
                    pts.append((x, y))
                    knots.append(k)
                    weights.append(w)
                o.shape_data[r.id] = ("nurbs", xt, yt, deg, lk, pts, knots, weights)
        elif t in (0x8a, 0x8b, 0x8c, 0x8f, 0x90, 0xc1, 0xc3, 0xa5, 0xa6):
            g = self.geom
            if g is None:
                g = self.geom = Geom()
                o.geoms.append(g)
            row = self.geom_row(t, rd, r)
            if row:
                g.rows.append((r.id, row))

    def geom_row(self, t, rd, r):
        if t == 0x8a:
            return ("M", rd.ud(), rd.ud())
        if t == 0x8b:
            return ("L", rd.ud(), rd.ud())
        if t == 0x8c:
            return ("A", rd.ud(), rd.ud(), rd.ud())
        if t == 0x8f:
            return ("E",) + tuple(rd.ud() for _ in range(6))
        if t == 0x90:
            return ("EA",) + tuple(rd.ud() for _ in range(6))
        if t == 0xa5:
            x, y = rd.ud(), rd.ud()
            return ("SS", x, y)
        if t == 0xa6:
            x, y = rd.ud(), rd.ud()
            return ("SK", x, y)
        if t == 0xc1:
            return self.polyline(rd, r)
        if t == 0xc3:
            return self.nurbs(rd, r)
        return None

    def polyline(self, rd, r):
        x, y = rd.ud(), rd.ud()
        rd.skip(1)
        use = rd.u8()
        if use == 0x8b:
            rd.skip(3)
            did = rd.u32()
            return ("PREF", x, y, did)
        rd.skip(9)
        consumed = 0x30
        cell = 0
        length = 0
        n = len(rd.d)
        while cell != 2 and rd.p < n and n - consumed > 4:
            start = rd.p
            length = rd.u32()
            if not length:
                break
            rd.skip(1)
            cell = rd.u8()
            if cell < 2:
                rd.skip(length - 6)
            consumed += rd.p - start
        if cell != 2 or rd.p >= n:
            return ("L", x, y)
        start = rd.p - 6
        rd.skip(1)
        xt = rd.u16() & 0xff
        rd.skip(1)
        yt = rd.u16() & 0xff
        flag = rd.u8()
        pts = []
        while flag != 0x81 and rd.p - start < length:
            px = rd.f64() if flag == 0x20 else rd.u16()
            vt = rd.u8()
            py = rd.f64() if vt == 0x20 else rd.u16()
            pts.append((px, py))
            flag = rd.u8()
        return ("P", x, y, xt, yt, pts)

    def nurbs(self, rd, r):
        x, y = rd.ud(), rd.ud()
        knot = rd.f64()
        weight = rd.f64()
        knot_prev = rd.f64()
        weight_prev = rd.f64()
        rd.skip(1)
        use = rd.u8()
        if use == 0x8a:
            rd.skip(3)
            did = rd.u32()
            return ("NREF", x, y, knot, knot_prev, weight, weight_prev, did)
        rd.skip(9)
        consumed = 0x50
        cell = 0
        length = 0
        n = len(rd.d)
        while cell != 6 and rd.p < n and n - consumed > 4:
            start = rd.p
            length = rd.u32()
            rd.skip(1)
            cell = rd.u8()
            if cell < 6:
                rd.skip(length - 6)
            consumed += rd.p - start
        if cell != 6 or rd.p >= n:
            return ("L", x, y)
        start = rd.p
        ptype = rd.u8()
        if ptype == 0x8a:
            last = rd.f64()
            deg = rd.u16()
            xt = rd.u8()
            yt = rd.u8()
            reps = rd.u32()
        else:
            last = rd.f64() if ptype == 0x20 else rd.u16()
            rd.skip(1)
            deg = rd.u16()
            rd.skip(1)
            xt = rd.u16()
            rd.skip(1)
            yt = rd.u16()
            reps = 0
        pts, knots, weights = [], [knot_prev], [weight_prev]
        flag = 0 if ptype == 0x8a else rd.u8()
        while (reps > 0 if ptype == 0x8a else flag != 0x81) and rd.p - start < length:
            if ptype == 0x8a:
                cx, cy, k, w = rd.f64(), rd.f64(), rd.f64(), rd.f64()
                reps -= 1
            else:
                cx = rd.f64() if flag == 0x20 else rd.u16()
                vt = rd.u8()
                cy = rd.f64() if vt == 0x20 else rd.u16()
                vt = rd.u8()
                k = rd.f64() if vt == 0x20 else (rd.u16() if vt == 0x62 else 0)
                vt = rd.u8()
                w = rd.f64() if vt == 0x20 else (rd.u16() if vt == 0x62 else 0)
                flag = rd.u8()
            pts.append((cx, cy))
            knots.append(k)
            weights.append(w)
        knots += [knot, last]
        weights.append(weight)
        return ("N", x, y, xt, yt, deg, pts, knots, weights)


def load_vsd(path):
    reader = VsdReader(path)
    recs = reader.parse()
    doc = Builder().run(recs)
    doc.source = path
    resolve_refs(doc)
    return doc


def resolve_refs(doc):
    """Resolve PolylineTo/NURBSTo rows that reference shape data blocks."""
    for m in doc.masters:
        for s in m.shapes.values():
            for g in s.geoms:
                new = []
                for rid, row in g.rows:
                    if row[0] == "PREF":
                        sd = s.shape_data.get(row[3])
                        if sd and sd[0] == "poly":
                            row = ("P", row[1], row[2], sd[1], sd[2], sd[3])
                        else:
                            row = ("L", row[1], row[2])
                    elif row[0] == "NREF":
                        _, x, y, knot, kprev, w, wprev, did = row
                        sd = s.shape_data.get(did)
                        if sd and sd[0] == "nurbs":
                            _, xt, yt, deg, lk, pts, knots, weights = sd
                            row = ("N", x, y, xt, yt, deg, pts, [kprev] + knots + [knot, lk], [wprev] + weights + [w])
                        else:
                            row = ("L", x, y)
                    new.append((rid, row))
                g.rows = new
