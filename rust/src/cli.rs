use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::{Parser, ValueEnum};

use crate::drawio::{create_drawio_entry, export_drawio_library, is_banner_master, DrawioEntry, DEFAULT_PX_PER_INCH};
use crate::loader::load_documents;
use crate::model::Document;
use crate::render::{render_master_png, render_master_svg};

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutputFormat {
    Drawio,
    Svg,
    Png,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FormatSelection {
    pub drawio: bool,
    pub svg: bool,
    pub png: bool,
}

impl OutputFormat {
    pub fn to_selection(self) -> FormatSelection {
        match self {
            OutputFormat::Drawio => FormatSelection {
                drawio: true,
                svg: false,
                png: false,
            },
            OutputFormat::Svg => FormatSelection {
                drawio: false,
                svg: true,
                png: false,
            },
            OutputFormat::Png => FormatSelection {
                drawio: false,
                svg: false,
                png: true,
            },
            OutputFormat::All => FormatSelection {
                drawio: true,
                svg: true,
                png: true,
            },
        }
    }
}

#[derive(Parser, Debug)]
#[command(name = "Visio2Draw")]
#[command(about = "Convert Visio stencils (.vss, .vssx, .vsd, .vsdx, .zip) to draw.io, SVG, and PNG.")]
pub struct CliArgs {
    #[arg(help = "Input files (.vss, .vssx, .vsd, .vsdx, .zip) or directories")]
    pub inputs: Vec<PathBuf>,

    #[arg(short = 'o', long = "output", default_value = "output", help = "Output directory")]
    pub output: PathBuf,

    #[arg(long = "format", value_enum, default_value_t = OutputFormat::Drawio, help = "Output format")]
    pub format: OutputFormat,

    #[arg(long = "dpi", default_value_t = 150, help = "DPI for raster / metafile rendering")]
    pub dpi: u32,

    #[arg(long = "px-per-inch", default_value_t = DEFAULT_PX_PER_INCH, help = "Pixels per inch in draw.io")]
    pub px_per_inch: f64,

    #[arg(long = "all-masters", default_value_t = false, help = "Include banner / copyright notice masters")]
    pub all_masters: bool,

    #[arg(long = "gui", default_value_t = false, help = "Launch graphical user interface")]
    pub gui: bool,

    #[arg(short = 'n', long = "name", help = "Custom output base filename (optional)")]
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct ConvertOptions<'a> {
    pub out_dir: &'a Path,
    pub formats: FormatSelection,
    pub dpi: u32,
    pub all_masters: bool,
    pub px_per_inch: f64,
    pub custom_name: Option<&'a str>,
    pub is_multi_doc: bool,
}

fn resolve_base_name(label: &str, custom_name: Option<&str>, is_multi_doc: bool) -> String {
    let orig_stem = Path::new(label)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "stencil".to_string());

    if let Some(raw_custom) = custom_name {
        let trimmed = raw_custom.trim();
        if !trimmed.is_empty() {
            let without_ext = trimmed
                .strip_suffix(".xml")
                .or_else(|| trimmed.strip_suffix(".XML"))
                .or_else(|| trimmed.strip_suffix(".svg"))
                .or_else(|| trimmed.strip_suffix(".SVG"))
                .or_else(|| trimmed.strip_suffix(".png"))
                .or_else(|| trimmed.strip_suffix(".PNG"))
                .unwrap_or(trimmed);
            let clean_custom = sanitize_filename(without_ext);
            if !is_multi_doc {
                return clean_custom;
            }
            return format!("{}_{}", clean_custom, orig_stem);
        }
    }

    orig_stem
}

pub fn sanitize_filename(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || " ._-$#@!%&()[]+=".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        "unnamed".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn process_document<F: Fn(&str)>(
    label: &str,
    doc: &Document,
    opts: &ConvertOptions<'_>,
    log_fn: F,
) {
    let base_name = resolve_base_name(label, opts.custom_name, opts.is_multi_doc);
    let out_dir = opts.out_dir;
    let formats = opts.formats;
    let dpi = opts.dpi;
    let all_masters = opts.all_masters;
    let px_per_inch = opts.px_per_inch;

    log_fn(&format!(
        "\nProcessing '{}' ({} masters)...",
        label,
        doc.masters.len()
    ));

    let mut masters_to_convert = Vec::new();
    for m in &doc.masters {
        if !all_masters && is_banner_master(m) {
            log_fn(&format!("  [Skip Banner] {}", m.name));
            continue;
        }
        masters_to_convert.push(m);
    }

    if masters_to_convert.is_empty() {
        log_fn(&format!("  No convertible masters found in {label}."));
        return;
    }

    log_fn(&format!("  Converting {} masters...", masters_to_convert.len()));

    let svg_dir = if formats.svg {
        let p = out_dir.join(&base_name).join("svg");
        let _ = fs::create_dir_all(&p);
        Some(p)
    } else {
        None
    };

    let png_dir = if formats.png {
        let p = out_dir.join(&base_name).join("png");
        let _ = fs::create_dir_all(&p);
        Some(p)
    } else {
        None
    };

    let mut drawio_entries: Vec<DrawioEntry> = Vec::new();
    let mut seen_names: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

    for (i, m) in masters_to_convert.iter().enumerate() {
        let t0 = Instant::now();
        let base_safe = sanitize_filename(&m.name);
        let count = seen_names.entry(base_safe.to_lowercase()).or_insert(0);
        *count += 1;
        let safe_name = if *count == 1 {
            base_safe
        } else {
            format!("{}_{}", base_safe, *count)
        };

        if formats.drawio || formats.svg {
            let (svg_bytes, win, hin) = render_master_svg(doc, m, dpi);

            if formats.drawio {
                let entry = create_drawio_entry(
                    &m.name,
                    &svg_bytes,
                    win,
                    hin,
                    "image/svg+xml",
                    px_per_inch,
                );
                drawio_entries.push(entry);
            }

            if let Some(ref sdir) = svg_dir {
                let spath = sdir.join(format!("{}.svg", safe_name));
                let _ = fs::write(spath, &svg_bytes);
            }
        }

        if let Some(ref pdir) = png_dir {
            if let Ok(png_bytes) = render_master_png(doc, m, dpi) {
                let ppath = pdir.join(format!("{}.png", safe_name));
                let _ = fs::write(ppath, png_bytes);
            }
        }

        let dt = t0.elapsed().as_secs_f64();
        log_fn(&format!(
            "  [{}/{}] Rendering '{}'... Done ({:.2}s)",
            i + 1,
            masters_to_convert.len(),
            m.name,
            dt
        ));
    }

    if formats.drawio && !drawio_entries.is_empty() {
        let drawio_path = out_dir.join(format!("{}.xml", base_name));
        if let Err(e) = export_drawio_library(&drawio_entries, &drawio_path) {
            log_fn(&format!("  Error exporting draw.io library: {}", e));
        } else {
            log_fn(&format!(
                "  -> Exported draw.io library: {}",
                drawio_path.display()
            ));
        }
    }
}

pub fn run_cli(args: CliArgs) -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = args.output;
    fs::create_dir_all(&out_dir)?;

    println!("Visio2Draw (Rust) conversion started.");
    println!("Output directory: {}", out_dir.display());
    println!("Format: {:?} | DPI: {}", args.format, args.dpi);

    let mut total_docs = 0;
    let t_start = Instant::now();
    let multi_input = args.inputs.len() > 1;

    for inp in &args.inputs {
        match load_documents(inp) {
            Ok(docs) => {
                let is_multi_doc = multi_input || docs.len() > 1;
                let opts = ConvertOptions {
                    out_dir: &out_dir,
                    formats: args.format.to_selection(),
                    dpi: args.dpi,
                    all_masters: args.all_masters,
                    px_per_inch: args.px_per_inch,
                    custom_name: args.name.as_deref(),
                    is_multi_doc,
                };
                for (label, doc) in docs {
                    total_docs += 1;
                    process_document(&label, &doc, &opts, |msg| println!("{}", msg));
                }
            }
            Err(e) => {
                eprintln!("Error reading {}: {}", inp.display(), e);
            }
        }
    }

    let elapsed = t_start.elapsed().as_secs_f64();
    println!(
        "\nAll done! Processed {} Visio documents in {:.2}s into {}.",
        total_docs,
        elapsed,
        out_dir.display()
    );
    Ok(())
}
