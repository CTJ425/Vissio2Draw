use std::fs;
use std::io;
use std::path::Path;

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::model::Master;

pub const DEFAULT_PX_PER_INCH: f64 = 16.0;

pub fn is_banner_master(master: &Master) -> bool {
    let name = master.name.trim().to_lowercase();
    if name.ends_with(".zip") || name.starts_with("readme") || name.contains("revision history") {
        return true;
    }

    let mut has_foreign = false;
    let mut has_geom = false;

    for s in master.shapes.values() {
        if let Some(ref f) = s.foreign {
            if !f.data.is_empty() {
                has_foreign = true;
                break;
            }
        }
        for g in &s.geoms {
            if !g.no_show && !g.rows.is_empty() {
                has_geom = true;
                break;
            }
        }
    }

    if !has_foreign {
        if !has_geom {
            return true;
        }
        let all_text = master
            .shapes
            .values()
            .map(|s| s.text.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");

        for kw in ["copyright", "visiocafe", "vsd grafx", "all rights reserved"] {
            if all_text.contains(kw) {
                return true;
            }
        }
    }

    false
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DrawioEntry {
    pub data: String,
    pub w: u32,
    pub h: u32,
    pub aspect: String,
    pub title: String,
}

pub fn create_drawio_entry(
    title: &str,
    img_data: &[u8],
    width_in: f64,
    height_in: f64,
    mime: &str,
    px_per_inch: f64,
) -> DrawioEntry {
    let w = ((width_in * px_per_inch).round() as u32).max(1);
    let h = ((height_in * px_per_inch).round() as u32).max(1);
    let b64_str = base64::engine::general_purpose::STANDARD.encode(img_data);

    DrawioEntry {
        data: format!("data:{};base64,{}", mime, b64_str),
        w,
        h,
        aspect: "fixed".to_string(),
        title: title.to_string(),
    }
}

pub fn escape_drawio_json(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn export_drawio_library<P: AsRef<Path>>(
    entries: &[DrawioEntry],
    out_path: P,
) -> io::Result<()> {
    let json_str = serde_json::to_string(entries)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let escaped = escape_drawio_json(&json_str);
    let xml_content = format!("<mxlibrary>{}</mxlibrary>", escaped);

    if let Some(parent) = out_path.as_ref().parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(out_path, xml_content)?;
    Ok(())
}
