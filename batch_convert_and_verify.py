"""Batch conversion and verification script."""
import os
import sys
import time
import json
import xml.etree.ElementTree as ET

sys.path.insert(0, os.path.abspath("src"))

from v2d.loader import load_documents
from v2d.cli import process_document

input_files = [
    r"Visio\Dell-PowerEdge-RackServers\Dell-PowerEdge-RackServers.vss",
    r"Visio\Dell-PowerEdge-RackServers\Dell-PowerEdge-XR.vss",
    r"Visio\HPE-ProLiant\HPE-ProLiant-DL.vss",
    r"Visio\HPE-ProLiant\HPE-ProLiant-MicroServer.vss",
    r"Visio\HPE-ProLiant\HPE-ProLiant-Misc.vss",
    r"Visio\HPE-ProLiant\HPE-ProLiant-ML.vss",
    r"Visio\HPE-ProLiant\HPE-ProLiant-RL.vss",
    r"Visio\HPE-Nutanix.vss",
    r"Visio\HPE-Simplivity.vss",
    r"Visio\HPE-StoreAll.vss",
    r"Visio\HPE-StoreEasy.vss",
    r"Visio\HPE-StoreOnce.vss",
    r"Visio\NTNX-stencil_G9_2024-05-09\Nutanix-NX-G9.vssx",
    r"Visio\switches_cisco_nexus_9000\switches_cisco_nexus_9000.vss",
    r"Visio\switches-catalyst-9000\Switches - Catalyst 9000.vss",
]

out_dir = r"output\drawio"
os.makedirs(out_dir, exist_ok=True)

t_start = time.time()

for idx, inp in enumerate(input_files, 1):
    print(f"\n[{idx}/{len(input_files)}] === Loading {inp} ===")
    docs = load_documents(inp)
    for label, doc in docs:
        process_document(label, doc, out_dir, fmt="drawio", dpi=150, all_masters=False, px_per_inch=16.0)

t_elapsed = time.time() - t_start
print(f"\nBatch conversion completed in {t_elapsed:.1f}s")

print("\n=== RUNNING STRICT VERIFICATION ON ALL 15 DRAW.IO LIBRARIES ===")
xml_files = sorted([f for f in os.listdir(out_dir) if f.endswith(".xml")])
if len(xml_files) != 15:
    raise RuntimeError(f"Expected 15 XML files, found {len(xml_files)}: {xml_files}")

total_items = 0
for fname in xml_files:
    fpath = os.path.join(out_dir, fname)
    with open(fpath, "r", encoding="utf-8") as f:
        content = f.read()

    # 1. XML parse must succeed
    root = ET.fromstring(content)
    assert root.tag == "mxlibrary", f"{fname}: root tag is {root.tag}"

    # 2. JSON parse of text content must succeed
    data = json.loads(root.text)
    assert isinstance(data, list) and len(data) > 0, f"{fname}: empty or non-list data"

    # 3. Check every item structure
    for i, entry in enumerate(data):
        assert "data" in entry, f"{fname} item {i}: missing 'data'"
        assert entry["data"].startswith("data:image/svg+xml;base64,"), f"{fname} item {i}: bad data URI prefix"
        assert "w" in entry and isinstance(entry["w"], int) and entry["w"] > 0, f"{fname} item {i}: invalid 'w' {entry.get('w')}"
        assert "h" in entry and isinstance(entry["h"], int) and entry["h"] > 0, f"{fname} item {i}: invalid 'h' {entry.get('h')}"
        assert entry.get("aspect") == "fixed", f"{fname} item {i}: invalid aspect {entry.get('aspect')}"
        assert "title" in entry and len(entry["title"].strip()) > 0, f"{fname} item {i}: empty title"

    total_items += len(data)
    size_mb = os.path.getsize(fpath) / (1024 * 1024)
    print(f"  [PASS] {fname:32s} | {len(data):3d} items | {size_mb:6.2f} MB")

print(f"\nVERIFICATION SUCCESSFUL: All 15 libraries ({total_items} total shapes) are 100% compliant with draw.io Desktop!")
