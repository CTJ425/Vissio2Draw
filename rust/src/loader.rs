use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::model::Document;
use crate::vsdmodel::load_vsd;
use crate::vsdxmodel::load_vsdx;

pub const VISIO_EXTS: &[&str] = &["vss", "vsd", "vssx", "vsdx"];

pub fn is_zip_archive<P: AsRef<Path>>(path: P) -> bool {
    if let Ok(mut f) = File::open(path) {
        let mut magic = [0u8; 4];
        if f.read_exact(&mut magic).is_ok() {
            return &magic == b"PK\x03\x04";
        }
    }
    false
}

pub fn is_ole_compound<P: AsRef<Path>>(path: P) -> bool {
    if let Ok(mut f) = File::open(path) {
        let mut magic = [0u8; 8];
        if f.read_exact(&mut magic).is_ok() {
            return &magic == b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1";
        }
    }
    false
}

pub fn load_file<P: AsRef<Path>>(path: P) -> io::Result<Document> {
    let p = path.as_ref();
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "vssx" | "vsdx" => load_vsdx(p),
        "vss" | "vsd" => {
            if is_ole_compound(p) {
                load_vsd(p)
            } else if is_zip_archive(p) {
                load_vsdx(p)
            } else {
                load_vsd(p)
            }
        }
        _ => {
            if is_zip_archive(p) {
                load_vsdx(p)
            } else {
                load_vsd(p)
            }
        }
    }
}

pub fn load_documents<P: AsRef<Path>>(path_or_dir: P) -> io::Result<Vec<(String, Document)>> {
    let p = path_or_dir.as_ref();
    let mut results = Vec::new();

    if p.is_dir() {
        let mut seen = std::collections::HashSet::new();
        for entry in walkdir(p)? {
            let ext = entry
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();

            if VISIO_EXTS.contains(&ext.as_str()) || ext == "zip" {
                if let Ok(docs) = load_documents(&entry) {
                    for (label, doc) in docs {
                        let base_key = Path::new(&label)
                            .file_name()
                            .map(|s| s.to_string_lossy().to_lowercase())
                            .unwrap_or_else(|| label.to_lowercase());
                        if seen.insert((base_key, doc.masters.len(), doc.pages.len())) {
                            results.push((label, doc));
                        }
                    }
                }
            }
        }
        return Ok(results);
    }

    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    if ext == "zip" {
        // Check if this zip is itself a vsdx/vssx
        if let Ok(f) = File::open(p) {
            if let Ok(mut archive) = zip::ZipArchive::new(f) {
                let mut is_vsdx = false;
                for i in 0..archive.len() {
                    if let Ok(file) = archive.by_index(i) {
                        if file.name() == "visio/document.xml" {
                            is_vsdx = true;
                            break;
                        }
                    }
                }
                if is_vsdx {
                    let doc = load_vsdx(p)?;
                    let file_name = p
                        .file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| "unnamed".to_string());
                    results.push((file_name, doc));
                    return Ok(results);
                }
            }
        }

        // Extract archive to temp dir and load nested stencils
        let temp_dir = tempfile::tempdir()?;
        if let Ok(f) = File::open(p) {
            if let Ok(mut archive) = zip::ZipArchive::new(f) {
                let _ = archive.extract(temp_dir.path());
                for entry in walkdir(temp_dir.path())? {
                    let fext = entry
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_lowercase())
                        .unwrap_or_default();

                    if VISIO_EXTS.contains(&fext.as_str()) {
                        if let Ok(doc) = load_file(&entry) {
                            let rel_name = entry
                                .strip_prefix(temp_dir.path())
                                .map(|r| r.to_string_lossy().to_string())
                                .unwrap_or_else(|_| {
                                    entry
                                        .file_name()
                                        .map(|s| s.to_string_lossy().to_string())
                                        .unwrap_or_default()
                                });
                            results.push((rel_name, doc));
                        }
                    } else if fext == "zip" {
                        if let Ok(nested) = load_documents(&entry) {
                            results.extend(nested);
                        }
                    }
                }
            }
        }
        return Ok(results);
    }

    let file_name = p
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "unnamed".to_string());
    let doc = load_file(p)?;
    results.push((file_name, doc));
    Ok(results)
}

fn walkdir(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    if dir.is_dir() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                files.extend(walkdir(&path)?);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    Ok(files)
}
