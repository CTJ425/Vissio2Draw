"""Command line interface for Visio2Draw."""
import argparse
import os
import sys
import time

from .loader import load_documents
from .render import render_master_svg, render_master_png
from .drawio import export_drawio_library, is_banner_master, create_drawio_entry


def sanitize_filename(name: str) -> str:
    clean = "".join(c if (c.isalnum() or c in " ._-$#@!%&()[]+=") else "_" for c in name)
    clean = clean.strip()
    return clean or "unnamed"


def process_document(label: str, doc, out_dir: str, fmt: str = "drawio", dpi: int = 150,
                     all_masters: bool = False, px_per_inch: float = 16.0, log_fn=print):
    base_name = os.path.splitext(os.path.basename(label))[0]
    log_fn(f"\nProcessing '{label}' ({len(doc.masters)} masters)...")

    masters_to_convert = []
    for m in doc.masters:
        if not all_masters and is_banner_master(m):
            log_fn(f"  [Skip Banner] {m.name}")
            continue
        masters_to_convert.append(m)

    if not masters_to_convert:
        log_fn(f"  No convertible masters found in {label}.")
        return

    log_fn(f"  Converting {len(masters_to_convert)} masters...")

    svg_items = []
    svg_dir = os.path.join(out_dir, base_name, "svg") if fmt in ("svg", "all") else None
    png_dir = os.path.join(out_dir, base_name, "png") if fmt in ("png", "all") else None

    if svg_dir:
        os.makedirs(svg_dir, exist_ok=True)
    if png_dir:
        os.makedirs(png_dir, exist_ok=True)

    for i, m in enumerate(masters_to_convert, 1):
        t0 = time.time()
        safe_name = sanitize_filename(m.name)
        log_fn(f"  [{i}/{len(masters_to_convert)}] Rendering '{m.name}'...", end=" ", flush=True)

        try:
            svg_bytes, win, hin = render_master_svg(doc, m, dpi=dpi)
            svg_items.append((m.name, svg_bytes, win, hin, "image/svg+xml"))

            if svg_dir:
                svg_path = os.path.join(svg_dir, f"{safe_name}.svg")
                with open(svg_path, "wb") as f:
                    f.write(svg_bytes)

            if png_dir:
                png_bytes = render_master_png(doc, m, dpi=dpi)
                png_path = os.path.join(png_dir, f"{safe_name}.png")
                with open(png_path, "wb") as f:
                    f.write(png_bytes)

            dt = time.time() - t0
            log_fn(f"Done ({dt:.2f}s)")
        except Exception as e:
            log_fn(f"Failed: {e}")

    # Export draw.io library
    if fmt in ("drawio", "all") and svg_items:
        drawio_path = os.path.join(out_dir, f"{base_name}.xml")
        export_drawio_library(svg_items, drawio_path, px_per_inch=px_per_inch)
        log_fn(f"  -> Exported draw.io library: {drawio_path}")


def main(args=None):
    if args is None:
        args = sys.argv[1:]

    parser = argparse.ArgumentParser(description="Convert Visio stencils (.vss, .vssx, .vsd, .vsdx, .zip) to draw.io, SVG, and PNG.")
    parser.add_argument("inputs", nargs="+", help="Input files (.vss, .vssx, .vsd, .vsdx, .zip) or directories")
    parser.add_argument("-o", "--output", default="output", help="Output directory (default: ./output)")
    parser.add_argument("--format", choices=["drawio", "svg", "png", "all"], default="drawio", help="Output format (default: drawio)")
    parser.add_argument("--dpi", type=int, default=150, help="DPI for raster / metafile rendering (default: 150)")
    parser.add_argument("--px-per-inch", type=float, default=16.0, help="Pixels per inch in draw.io (default: 16.0)")
    parser.add_argument("--all-masters", action="store_true", help="Include banner / copyright notice masters")
    parser.add_argument("--gui", action="store_true", help="Launch graphical user interface")

    parsed = parser.parse_args(args)

    if parsed.gui:
        from .gui import main as gui_main
        gui_main()
        return 0

    out_dir = os.path.abspath(parsed.output)
    os.makedirs(out_dir, exist_ok=True)

    print(f"Visio2Draw conversion started.")
    print(f"Output directory: {out_dir}")
    print(f"Format: {parsed.format.upper()} | DPI: {parsed.dpi}")

    total_docs = 0
    for input_path in parsed.inputs:
        if not os.path.exists(input_path):
            print(f"Warning: '{input_path}' not found, skipping.")
            continue

        try:
            doc_items = load_documents(input_path)
            for label, doc in doc_items:
                process_document(
                    label=label,
                    doc=doc,
                    out_dir=out_dir,
                    fmt=parsed.format,
                    dpi=parsed.dpi,
                    all_masters=parsed.all_masters,
                    px_per_inch=parsed.px_per_inch,
                    log_fn=print
                )
                total_docs += 1
        except Exception as e:
            print(f"Error processing '{input_path}': {e}")

    print(f"\nAll done! Processed {total_docs} Visio documents into {out_dir}.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
