"""Format independent model of a Visio stencil (masters made of shapes)."""


class Style:
    def __init__(self, sid):
        self.id = sid
        self.name = ""
        self.line_parent = None
        self.fill_parent = None
        self.text_parent = None
        self.line = None       # dict
        self.fill = None       # dict
        self.textblock = None  # dict
        self.char = None       # dict (first CharIX)
        self.para = None       # dict (first ParaIX)


class Geom:
    def __init__(self):
        self.no_fill = False
        self.no_line = False
        self.no_show = False
        self.rows = []     # list of (id, tuple)
        self.order = None  # explicit element order (binary format)

    def ordered_rows(self):
        if self.order:
            byid = {}
            for rid, row in self.rows:
                byid.setdefault(rid, row)
            out = [byid.pop(i) for i in self.order if i in byid]
            out += [r for _, r in sorted(byid.items(), key=lambda kv: kv[0])] if byid else []
            return out
        return [r for _, r in self.rows]


class Shape:
    def __init__(self, sid):
        self.id = sid
        self.type = "Shape"
        self.name = ""
        self.parent = 0
        self.pinx = self.piny = 0.0
        self.width = self.height = 0.0
        self.locx = self.locy = 0.0
        self.angle = 0.0
        self.flipx = self.flipy = False
        self.xform1d = None
        self.txtxform = None    # dict pinx,piny,width,height,locx,locy,angle
        self.geoms = []
        self.line = None
        self.fill = None
        self.textblock = None
        self.chars = []         # list of dict, each with 'count'
        self.paras = []
        self.text = ""
        self.hide_text = False
        self.foreign = None     # dict: data, offx, offy, w, h
        self.line_style = None
        self.fill_style = None
        self.text_style = None
        self.children = []
        self.child_order = None
        self.shape_data = {}    # binary format: polyline/nurbs data blocks
        self.hidden = False
        self.master_ref = None  # (masterId, masterShapeId) when instance of another master


class Master:
    def __init__(self, mid, name=""):
        self.id = mid
        self.name = name
        self.shapes = {}        # id -> Shape (all levels)
        self.order = None
        self.top = []           # top level shapes in z order
        self.icon = None

    def build_tree(self):
        for s in self.shapes.values():
            s.children = []
        tops = []
        for s in self.shapes.values():
            p = self.shapes.get(s.parent) if s.parent else None
            if p is not None and p is not s:
                p.children.append(s)
            else:
                tops.append(s)

        def order(lst, ids):
            if not ids:
                return lst
            pos = {sid: i for i, sid in enumerate(ids)}
            return sorted(lst, key=lambda s: pos.get(s.id, 1e9))

        for s in self.shapes.values():
            s.children = order(s.children, s.child_order)
        self.top = order(tops, self.order)


class Document:
    def __init__(self):
        self.masters = []
        self.styles = {}
        self.theme = None
        self.source = ""

    def resolve(self, shape, attr):
        """Resolve line/fill/textblock/char/para through style inheritance."""
        own = getattr(shape, attr) if attr not in ("char", "para") else (
            (shape.chars[0] if shape.chars else None) if attr == "char" else (shape.paras[0] if shape.paras else None))
        if own is not None:
            return own
        sid = {"line": shape.line_style, "fill": shape.fill_style}.get(attr, shape.text_style)
        seen = set()
        while sid is not None and sid in self.styles and sid not in seen:
            seen.add(sid)
            st = self.styles[sid]
            v = getattr(st, attr)
            if v is not None:
                return v
            sid = {"line": st.line_parent, "fill": st.fill_parent}.get(attr, st.text_parent)
        return None
