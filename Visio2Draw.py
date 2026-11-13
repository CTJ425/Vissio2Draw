#!/usr/bin/env python3
"""Visio2Draw - Convert Visio stencils (.vss, .vssx, .vsd, .vsdx, .zip) to draw.io, SVG, and PNG."""
import sys
import os

# Ensure src is on sys.path
SRC_DIR = os.path.join(os.path.dirname(os.path.abspath(__file__)), "src")
if SRC_DIR not in sys.path:
    sys.path.insert(0, SRC_DIR)

from v2d.cli import main as cli_main
from v2d.gui import main as gui_main


def main():
    if len(sys.argv) == 1 or "--gui" in sys.argv:
        try:
            gui_main()
            return 0
        except Exception as e:
            print(f"GUI launch failed ({e}), falling back to CLI help.")
            return cli_main(["--help"])
    else:
        return cli_main()


if __name__ == "__main__":
    sys.exit(main())
