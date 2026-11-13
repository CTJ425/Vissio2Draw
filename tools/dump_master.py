import sys
sys.path.insert(0, r"c:\Users\user\Desktop\Vissio2Draw\src")
from v2d.vsdmodel import load_vsd

doc = load_vsd(sys.argv[1])
print("styles", len(doc.styles), "masters", len(doc.masters))
lim = int(sys.argv[2]) if len(sys.argv) > 2 else 3


def dump(s, ind=1):
    f = s.foreign
    fi = ""
    if f:
        fi = " FOREIGN data=%d off=(%.3f,%.3f) sz=(%.3f,%.3f) %s" % (len(f.get("data", b"")), f.get("offx", 0), f.get("offy", 0), f.get("w", 0), f.get("h", 0), f.get("data", b"")[40:44])
    print("  " * ind + "%s #%d pin=(%.3f,%.3f) wh=(%.3f,%.3f) loc=(%.3f,%.3f) ang=%.2f geoms=%s line=%s fill=%s text=%r%s" % (
        s.type, s.id, s.pinx, s.piny, s.width, s.height, s.locx, s.locy, s.angle,
        [len(g.rows) for g in s.geoms], doc.resolve(s, "line") and doc.resolve(s, "line").get("pattern"),
        doc.resolve(s, "fill") and (doc.resolve(s, "fill").get("pattern"), doc.resolve(s, "fill").get("fg")), s.text[:30], fi))
    for c in s.children:
        dump(c, ind + 1)


for m in doc.masters[:lim]:
    print("MASTER", m.id, repr(m.name), "shapes", len(m.shapes))
    for s in m.top:
        dump(s)
print([m.name for m in doc.masters])
