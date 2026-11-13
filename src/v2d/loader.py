"""Unified loader for Visio stencils and archives (.vss, .vsd, .vssx, .vsdx, .zip)."""
import os
import shutil
import tempfile
import zipfile
from typing import List, Tuple

from .model import Document
from .vsdmodel import load_vsd
from .vsdxmodel import load_vsdx

VISIO_EXTS = {".vss", ".vsd", ".vssx", ".vsdx"}


def is_zip_archive(path: str) -> bool:
    try:
        with open(path, "rb") as f:
            magic = f.read(4)
        return magic == b"PK\x03\x04"
    except Exception:
        return False


def is_ole_compound(path: str) -> bool:
    try:
        with open(path, "rb") as f:
            magic = f.read(8)
        return magic == b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1"
    except Exception:
        return False


def load_file(path: str) -> Document:
    """Load a single Visio file (.vss, .vsd, .vssx, .vsdx)."""
    ext = os.path.splitext(path)[1].lower()
    if ext in (".vssx", ".vsdx"):
        return load_vsdx(path)
    elif ext in (".vss", ".vsd"):
        if is_ole_compound(path):
            return load_vsd(path)
        elif is_zip_archive(path):
            return load_vsdx(path)
        return load_vsd(path)
    else:
        # Detect by magic bytes
        if is_zip_archive(path):
            return load_vsdx(path)
        return load_vsd(path)


def load_documents(path_or_dir: str) -> List[Tuple[str, Document]]:
    """Load all Visio documents from a file, directory, or zip archive.
    
    Returns list of (label, Document).
    """
    results = []

    if os.path.isdir(path_or_dir):
        for root, _, files in os.walk(path_or_dir):
            for file in files:
                ext = os.path.splitext(file)[1].lower()
                if ext in VISIO_EXTS or ext == ".zip":
                    full_p = os.path.join(root, file)
                    results.extend(load_documents(full_p))
        return results

    ext = os.path.splitext(path_or_dir)[1].lower()

    if ext == ".zip":
        # Check if it's a Visio 2013+ file renamed to zip or an archive with stencils
        temp_dir = tempfile.mkdtemp(prefix="v2d_zip_")
        try:
            with zipfile.ZipFile(path_or_dir, "r") as z:
                # Check if this zip is itself a vsdx/vssx
                if "visio/document.xml" in z.namelist():
                    doc = load_vsdx(path_or_dir)
                    results.append((os.path.basename(path_or_dir), doc))
                    return results

                # Otherwise extract Visio files inside it
                z.extractall(temp_dir)
                for root, _, files in os.walk(temp_dir):
                    for file in files:
                        fext = os.path.splitext(file)[1].lower()
                        if fext in VISIO_EXTS:
                            full_p = os.path.join(root, file)
                            try:
                                doc = load_file(full_p)
                                rel_name = os.path.relpath(full_p, temp_dir)
                                results.append((rel_name, doc))
                            except Exception as e:
                                print(f"Error loading {file} from zip: {e}")
        finally:
            shutil.rmtree(temp_dir, ignore_errors=True)
        return results

    # Single file
    doc = load_file(path_or_dir)
    results.append((os.path.basename(path_or_dir), doc))
    return results
