"""Draw.io library exporter."""
import base64
import html
import json
import os
from typing import List, Dict, Any, Union, Tuple

from .model import Master


def is_banner_master(master: Master) -> bool:
    """Check if a master is just a readme, banner, or copyright notice."""
    name = (master.name or "").strip().lower()
    if name.endswith(".zip") or name.startswith("readme") or "revision history" in name:
        return True

    has_foreign = False
    has_geom = False
    for s in master.shapes.values():
        if s.foreign and s.foreign.get("data"):
            has_foreign = True
            break
        for g in s.geoms:
            if not g.no_show and len(g.rows) > 0:
                has_geom = True
                break

    if not has_foreign:
        if not has_geom:
            return True
        all_text = " ".join((s.text or "").lower() for s in master.shapes.values())
        if any(kw in all_text for kw in ("copyright", "visiocafe", "vsd grafx", "all rights reserved")):
            return True

    return False


def create_drawio_entry(title: str, img_data: bytes, width_in: float, height_in: float,
                        mime: str = "image/svg+xml", px_per_inch: float = 16.0) -> Dict[str, Any]:
    """Create a single draw.io library item dict."""
    w_px = max(1, int(round(width_in * px_per_inch)))
    h_px = max(1, int(round(height_in * px_per_inch)))
    b64_str = base64.b64encode(img_data).decode("ascii")

    return {
        "data": f"data:{mime};base64,{b64_str}",
        "w": w_px,
        "h": h_px,
        "aspect": "fixed",
        "title": title
    }


def export_drawio_library(items: List[Union[Dict[str, Any], Tuple]], out_path: str, px_per_inch: float = 16.0):
    """Export items into a draw.io .xml library file.
    
    Each item can be a dict produced by create_drawio_entry, or a tuple:
    (title, data_bytes, width_in, height_in, [optional mime])
    """
    entries = []
    for item in items:
        if isinstance(item, dict) and ("data" in item or "xml" in item) and "title" in item:
            entries.append(item)
        elif isinstance(item, (list, tuple)):
            title = item[0]
            data = item[1]
            w_in = item[2]
            h_in = item[3]
            mime = item[4] if len(item) > 4 else "image/svg+xml"
            entry = create_drawio_entry(title, data, w_in, h_in, mime=mime, px_per_inch=px_per_inch)
            entries.append(entry)

    json_str = json.dumps(entries, ensure_ascii=False)
    escaped_json = html.escape(json_str, quote=False)
    xml_content = f"<mxlibrary>{escaped_json}</mxlibrary>"

    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
    with open(out_path, "w", encoding="utf-8") as f:
        f.write(xml_content)
