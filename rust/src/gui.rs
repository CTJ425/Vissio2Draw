use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread;

use eframe::egui;

use crate::cli::{process_document, ConvertOptions, FormatSelection};
use crate::diagram::DIAGRAM_PX_PER_INCH;
use crate::drawio::DEFAULT_PX_PER_INCH;
use crate::icons::UiIcons;
use crate::loader::load_documents;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

#[derive(Clone, Copy)]
struct ThemePalette {
    is_dark: bool,
    window_bg: egui::Color32,
    card_bg: egui::Color32,
    card_border: egui::Color32,
    sub_bg: egui::Color32,
    sub_border: egui::Color32,
    text_primary: egui::Color32,
    text_secondary: egui::Color32,
    text_muted: egui::Color32,
    btn_neutral_bg: egui::Color32,
    btn_neutral_hover: egui::Color32,
    btn_neutral_fg: egui::Color32,
    pill_neutral_bg: egui::Color32,
    pill_neutral_fg: egui::Color32,
}

impl ThemePalette {
    fn dark() -> Self {
        Self {
            is_dark: true,
            window_bg: egui::Color32::from_rgb(20, 24, 32),      // #141820
            card_bg: egui::Color32::from_rgb(30, 36, 48),        // #1E2430
            card_border: egui::Color32::from_rgb(46, 56, 72),    // #2E3848
            sub_bg: egui::Color32::from_rgb(17, 21, 28),         // #11151C
            sub_border: egui::Color32::from_rgb(38, 47, 63),     // #262F3F
            text_primary: egui::Color32::from_rgb(241, 245, 249),// #F1F5F9
            text_secondary: egui::Color32::from_rgb(148, 163, 184), // #94A3B8
            text_muted: egui::Color32::from_rgb(100, 116, 139),  // #64748B
            btn_neutral_bg: egui::Color32::from_rgb(45, 55, 72),
            btn_neutral_hover: egui::Color32::from_rgb(62, 75, 96),
            btn_neutral_fg: egui::Color32::WHITE,
            pill_neutral_bg: egui::Color32::from_rgb(45, 55, 72),
            pill_neutral_fg: egui::Color32::from_rgb(226, 232, 240),
        }
    }

    fn light() -> Self {
        Self {
            is_dark: false,
            window_bg: egui::Color32::from_rgb(241, 245, 249),   // #F1F5F9
            card_bg: egui::Color32::from_rgb(255, 255, 255),     // #FFFFFF
            card_border: egui::Color32::from_rgb(203, 213, 225), // #CBD5E1
            sub_bg: egui::Color32::from_rgb(248, 250, 252),      // #F8FAFC
            sub_border: egui::Color32::from_rgb(226, 232, 240),  // #E2E8F0
            text_primary: egui::Color32::from_rgb(15, 23, 42),   // #0F172A
            text_secondary: egui::Color32::from_rgb(71, 85, 105),// #475569
            text_muted: egui::Color32::from_rgb(100, 116, 139),  // #64748B
            btn_neutral_bg: egui::Color32::from_rgb(226, 232, 240),
            btn_neutral_hover: egui::Color32::from_rgb(203, 213, 225),
            btn_neutral_fg: egui::Color32::from_rgb(15, 23, 42),
            pill_neutral_bg: egui::Color32::from_rgb(226, 232, 240),
            pill_neutral_fg: egui::Color32::from_rgb(30, 41, 59),
        }
    }
}

enum GuiMessage {
    Log(String),
    Progress { fraction: f32, status: String },
    Finished { total_docs: usize },
    Error(String),
}

pub struct Visio2DrawApp {
    input_paths: Vec<PathBuf>,
    output_dir: String,
    custom_name: String,
    fmt_drawio: bool,
    fmt_diagram: bool,
    fmt_svg: bool,
    fmt_png: bool,
    dpi_str: String,
    all_masters: bool,
    is_converting: bool,
    progress_fraction: f32,
    status_text: String,
    show_logs: bool,
    logs: Vec<String>,
    log_rx: Option<Receiver<GuiMessage>>,
    icons: Option<UiIcons>,
    theme_mode: ThemeMode,
    system_prefers_dark: bool,
}

impl Default for Visio2DrawApp {
    fn default() -> Self {
        Self {
            input_paths: Vec::new(),
            output_dir: "output".to_string(),
            custom_name: String::new(),
            fmt_drawio: true,
            fmt_diagram: true,
            fmt_svg: false,
            fmt_png: false,
            dpi_str: "150".to_string(),
            all_masters: false,
            is_converting: false,
            progress_fraction: 0.0,
            status_text: "就緒 — 請拖入 Visio 圖件或資料夾後點擊「開始轉換」".to_string(),
            show_logs: false,
            logs: vec![
                "[系統] 就緒。支援 .vss, .vssx, .vsd, .vsdx, .zip 檔案或資料夾拖放。".to_string(),
            ],
            log_rx: None,
            icons: None,
            theme_mode: ThemeMode::System,
            system_prefers_dark: detect_windows_dark_mode(),
        }
    }
}

fn detect_windows_dark_mode() -> bool {
    #[cfg(windows)]
    {
        if let Ok(output) = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
                "/v",
                "AppsUseLightTheme",
            ])
            .output()
        {
            let s = String::from_utf8_lossy(&output.stdout);
            if s.contains("0x1") {
                return false;
            }
            if s.contains("0x0") {
                return true;
            }
        }
    }
    true
}

impl Visio2DrawApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial_inputs: Vec<PathBuf>) -> Self {
        setup_custom_fonts(&cc.egui_ctx);
        let sys_dark = cc
            .egui_ctx
            .system_theme()
            .map(|t| t == egui::Theme::Dark)
            .unwrap_or_else(detect_windows_dark_mode);
        let pal = if sys_dark {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        };
        apply_flat_visuals(&cc.egui_ctx, &pal);

        let icons = UiIcons::new(&cc.egui_ctx);

        Self {
            input_paths: initial_inputs,
            icons: Some(icons),
            system_prefers_dark: sys_dark,
            ..Default::default()
        }
    }

    fn current_palette(&self, ctx: &egui::Context) -> ThemePalette {
        let is_dark = match self.theme_mode {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => ctx
                .system_theme()
                .map(|t| t == egui::Theme::Dark)
                .unwrap_or(self.system_prefers_dark),
        };
        if is_dark {
            ThemePalette::dark()
        } else {
            ThemePalette::light()
        }
    }

    fn start_conversion(&mut self, ctx: &egui::Context) {
        if self.input_paths.is_empty() {
            self.logs
                .push("[錯誤] 請至少加入一個輸入檔案或資料夾。".to_string());
            self.status_text = "錯誤：請先加入至少一個 Visio 檔案或資料夾".to_string();
            return;
        }

        let out_dir = PathBuf::from(&self.output_dir);
        let custom_name = self.custom_name.trim().to_string();
        let dpi: u32 = self.dpi_str.trim().parse().unwrap_or(150);
        let all_masters = self.all_masters;
        let px_per_inch = DEFAULT_PX_PER_INCH;

        let formats = FormatSelection {
            drawio: self.fmt_drawio,
            diagram: self.fmt_diagram,
            svg: self.fmt_svg,
            png: self.fmt_png,
        };

        if !formats.drawio && !formats.diagram && !formats.svg && !formats.png {
            self.logs
                .push("[錯誤] 請至少勾選一種輸出格式 (draw.io, SVG 或 PNG)。".to_string());
            self.status_text = "錯誤：請至少勾選一種輸出格式".to_string();
            return;
        }

        let (tx, rx): (Sender<GuiMessage>, Receiver<GuiMessage>) = channel();
        self.log_rx = Some(rx);
        self.is_converting = true;
        self.progress_fraction = 0.02;
        self.status_text = format!("正在載入並解析檔案，準備輸出至 {}...", out_dir.display());
        self.logs.push(format!(
            "\n[開始] 開始批次轉換至目錄: {}...",
            out_dir.display()
        ));

        let inputs = self.input_paths.clone();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let mut all_docs = Vec::new();
            for inp in &inputs {
                let _ = tx.send(GuiMessage::Progress {
                    fraction: 0.05,
                    status: format!("正在讀取 {}...", inp.display()),
                });
                ctx_clone.request_repaint();

                match load_documents(inp) {
                    Ok(docs) => {
                        all_docs.extend(docs);
                    }
                    Err(e) => {
                        let _ = tx.send(GuiMessage::Error(format!(
                            "載入檔案失敗 {}: {}",
                            inp.display(),
                            e
                        )));
                        ctx_clone.request_repaint();
                    }
                }
            }

            let total_docs = all_docs.len();
            if total_docs == 0 {
                let _ = tx.send(GuiMessage::Finished { total_docs: 0 });
                ctx_clone.request_repaint();
                return;
            }

            let is_multi_doc = total_docs > 1;
            let custom_opt = if custom_name.is_empty() {
                None
            } else {
                Some(custom_name.as_str())
            };

            let opts = ConvertOptions {
                out_dir: &out_dir,
                formats,
                dpi,
                all_masters,
                px_per_inch,
                diagram_px_per_inch: DIAGRAM_PX_PER_INCH,
                custom_name: custom_opt,
                is_multi_doc,
            };

            for (doc_idx, (label, doc)) in all_docs.iter().enumerate() {
                let tx_log = tx.clone();
                let ctx_log = ctx_clone.clone();
                let label_short = Path::new(label)
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| label.clone());

                let log_fn = move |msg: &str| {
                    let _ = tx_log.send(GuiMessage::Log(msg.to_string()));
                    // Parse "  [cur/total] Rendering 'name'..." for progress bar
                    let trimmed = msg.trim();
                    if let Some(rest) = trimmed.strip_prefix('[') {
                        if let Some(bracket_end) = rest.find(']') {
                            let nums = &rest[..bracket_end];
                            if let Some((cur_s, tot_s)) = nums.split_once('/') {
                                if let (Ok(cur), Ok(tot)) =
                                    (cur_s.parse::<usize>(), tot_s.parse::<usize>())
                                {
                                    let doc_base = (doc_idx as f32) / (total_docs as f32);
                                    let doc_span = 1.0 / (total_docs as f32);
                                    let item_frac = if tot > 0 {
                                        (cur as f32) / (tot as f32)
                                    } else {
                                        1.0
                                    };
                                    let frac = (doc_base + doc_span * item_frac).clamp(0.05, 0.99);
                                    let status = format!(
                                        "[{}/{}] {} — ({}/{})",
                                        doc_idx + 1,
                                        total_docs,
                                        label_short,
                                        cur,
                                        tot
                                    );
                                    let _ = tx_log.send(GuiMessage::Progress {
                                        fraction: frac,
                                        status,
                                    });
                                }
                            }
                        }
                    }
                    ctx_log.request_repaint();
                };

                process_document(label, doc, &opts, &log_fn);
            }

            let _ = tx.send(GuiMessage::Finished { total_docs });
            ctx_clone.request_repaint();
        });
    }
}

fn setup_custom_fonts(ctx: &egui::Context) {
    let font_candidates = [
        "C:\\Windows\\Fonts\\msjh.ttc",
        "C:\\Windows\\Fonts\\msjhbd.ttc",
        "C:\\Windows\\Fonts\\mingliu.ttc",
        "C:\\Windows\\Fonts\\simsun.ttc",
    ];

    for path in font_candidates {
        if let Ok(font_bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "cjk_font".to_owned(),
                std::sync::Arc::new(egui::FontData::from_owned(font_bytes)),
            );
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "cjk_font".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "cjk_font".to_owned());
            ctx.set_fonts(fonts);
            break;
        }
    }
}

fn apply_flat_visuals(ctx: &egui::Context, pal: &ThemePalette) {
    let mut visuals = if pal.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.dark_mode = pal.is_dark;
    visuals.override_text_color = Some(pal.text_primary);

    visuals.window_fill = pal.window_bg;
    visuals.panel_fill = pal.window_bg;
    visuals.faint_bg_color = pal.sub_bg;
    visuals.extreme_bg_color = pal.sub_bg;
    visuals.code_bg_color = pal.sub_bg;

    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    visuals.window_stroke = egui::Stroke::new(1.0_f32, pal.card_border);

    visuals.widgets.noninteractive.bg_fill = pal.card_bg;
    visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0_f32, pal.card_border);
    visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.noninteractive.rounding = egui::Rounding::same(4.0_f32);

    visuals.widgets.inactive.bg_fill = pal.sub_bg;
    visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0_f32, pal.card_border);
    visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.inactive.rounding = egui::Rounding::same(4.0_f32);

    visuals.widgets.hovered.bg_fill = pal.btn_neutral_hover;
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(59, 130, 246));
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0_f32, pal.text_primary);
    visuals.widgets.hovered.rounding = egui::Rounding::same(4.0_f32);

    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(37, 99, 235);
    visuals.widgets.active.bg_stroke =
        egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(59, 130, 246));
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);
    visuals.widgets.active.rounding = egui::Rounding::same(4.0_f32);

    visuals.selection.bg_fill = egui::Color32::from_rgb(37, 99, 235);
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, egui::Color32::WHITE);

    ctx.set_visuals(visuals);
}

#[allow(clippy::too_many_arguments)]
fn flat_button_styled(
    ui: &mut egui::Ui,
    icon: &egui::TextureHandle,
    icon_size: f32,
    text: &str,
    bg_color: egui::Color32,
    hover_color: egui::Color32,
    fg_color: egui::Color32,
    border_color: egui::Color32,
    min_width: f32,
) -> egui::Response {
    let padding = egui::vec2(10.0, 6.0);
    let font_id = egui::TextStyle::Button.resolve(ui.style());
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_id, fg_color);
    let content_w = icon_size + 8.0 + galley.rect.width() + padding.x * 2.0;
    let desired_size = egui::vec2(
        content_w.max(min_width),
        icon_size.max(galley.rect.height()) + padding.y * 2.0,
    );
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if response.is_pointer_button_down_on() || response.hovered() {
            hover_color
        } else {
            bg_color
        };
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(5.0_f32), fill);
        ui.painter().rect_stroke(
            rect,
            egui::Rounding::same(5.0_f32),
            egui::Stroke::new(1.0_f32, border_color),
        );

        let total_inner_w = icon_size + 8.0 + galley.rect.width();
        let start_x = rect.center().x - total_inner_w * 0.5;

        let icon_rect = egui::Rect::from_center_size(
            egui::pos2(start_x + icon_size * 0.5, rect.center().y),
            egui::vec2(icon_size, icon_size),
        );
        ui.painter().image(
            icon.id(),
            icon_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );

        let text_pos = egui::pos2(
            start_x + icon_size + 8.0,
            rect.center().y - galley.rect.height() * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg_color);
    }
    response
}

fn draw_pixel_icon(ui: &mut egui::Ui, icon: &egui::TextureHandle, size: f32) {
    let rect = ui
        .allocate_exact_size(egui::vec2(size, size), egui::Sense::hover())
        .0;
    if ui.is_rect_visible(rect) {
        ui.painter().image(
            icon.id(),
            rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }
}

fn pixel_checkbox(
    ui: &mut egui::Ui,
    checked: &mut bool,
    label: &str,
    icons: &UiIcons,
    pal: &ThemePalette,
) -> egui::Response {
    let font_id = egui::FontId::proportional(12.5);
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_id, pal.text_primary);
    let box_size = 16.0_f32;
    let total_w = box_size + 7.0 + galley.rect.width();
    let total_h = box_size.max(galley.rect.height()).max(20.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(total_w, total_h), egui::Sense::click());
    if resp.clicked() {
        *checked = !*checked;
    }
    if ui.is_rect_visible(rect) {
        let icon = if *checked {
            &icons.check_box_on
        } else {
            &icons.check_box_off
        };
        let box_rect = egui::Rect::from_center_size(
            egui::pos2(rect.min.x + box_size * 0.5, rect.center().y),
            egui::vec2(box_size, box_size),
        );
        if resp.hovered() {
            ui.painter().rect_stroke(
                box_rect.expand(1.5),
                egui::Rounding::same(2.0_f32),
                egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(59, 130, 246)),
            );
        }
        ui.painter().image(
            icon.id(),
            box_rect,
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        let text_pos = egui::pos2(
            rect.min.x + box_size + 7.0,
            rect.center().y - galley.rect.height() * 0.5,
        );
        ui.painter().galley(text_pos, galley, pal.text_primary);
    }
    resp
}

fn draw_pill(ui: &mut egui::Ui, text: &str, bg: egui::Color32, fg: egui::Color32) {
    let font_id = egui::FontId::monospace(10.5);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font_id, fg);
    let size = egui::vec2(galley.rect.width() + 10.0, 18.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(4.0_f32), bg);
        let text_pos = egui::pos2(
            rect.center().x - galley.rect.width() * 0.5,
            rect.center().y - galley.rect.height() * 0.5,
        );
        ui.painter().galley(text_pos, galley, fg);
    }
}

fn theme_segment_button(
    ui: &mut egui::Ui,
    icon: Option<&egui::TextureHandle>,
    label: &str,
    selected: bool,
    pal: &ThemePalette,
) -> egui::Response {
    let font_id = egui::FontId::proportional(11.5);
    let fg = if selected {
        egui::Color32::WHITE
    } else {
        pal.text_secondary
    };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let icon_w = if icon.is_some() { 16.0 + 5.0 } else { 0.0 };
    let size = egui::vec2(icon_w + galley.rect.width() + 14.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if selected {
            egui::Color32::from_rgb(59, 130, 246) // #3B82F6
        } else if resp.hovered() {
            pal.btn_neutral_hover
        } else {
            pal.sub_bg
        };
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(4.0_f32), bg);
        ui.painter().rect_stroke(
            rect,
            egui::Rounding::same(4.0_f32),
            egui::Stroke::new(1.0_f32, pal.card_border),
        );
        let total_inner = icon_w + galley.rect.width();
        let mut cursor_x = rect.center().x - total_inner * 0.5;
        if let Some(ic) = icon {
            let ic_rect = egui::Rect::from_center_size(
                egui::pos2(cursor_x + 8.0, rect.center().y),
                egui::vec2(16.0, 16.0),
            );
            ui.painter().image(
                ic.id(),
                ic_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
            cursor_x += 21.0;
        }
        let pos = egui::pos2(cursor_x, rect.center().y - galley.rect.height() * 0.5);
        ui.painter().galley(pos, galley, fg);
    }
    resp
}

fn get_path_type(path: &Path) -> (&'static str, egui::Color32) {
    if path.is_dir() {
        ("FOLDER", egui::Color32::from_rgb(245, 158, 11))
    } else {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();
        match ext.as_str() {
            "vss" => ("VSS", egui::Color32::from_rgb(59, 130, 246)),
            "vssx" => ("VSSX", egui::Color32::from_rgb(14, 165, 233)),
            "vsd" => ("VSD", egui::Color32::from_rgb(99, 102, 241)),
            "vsdx" => ("VSDX", egui::Color32::from_rgb(168, 85, 247)),
            "zip" => ("ZIP", egui::Color32::from_rgb(16, 185, 129)),
            _ => ("FILE", egui::Color32::from_rgb(100, 116, 139)),
        }
    }
}

impl eframe::App for Visio2DrawApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let pal = self.current_palette(ctx);
        apply_flat_visuals(ctx, &pal);

        // Poll messages from background conversion thread
        let mut logs_added = false;
        if let Some(ref rx) = self.log_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    GuiMessage::Log(txt) => {
                        self.logs.push(txt);
                        logs_added = true;
                    }
                    GuiMessage::Progress { fraction, status } => {
                        self.progress_fraction = fraction;
                        self.status_text = status;
                    }
                    GuiMessage::Error(err) => {
                        self.logs.push(format!("[錯誤] {}", err));
                        self.status_text = format!("錯誤：{}", err);
                        logs_added = true;
                    }
                    GuiMessage::Finished { total_docs } => {
                        self.logs.push(format!(
                            "\n[完成] 所有指定的 Visio 檔案（共 {} 套圖庫）已全數轉換完成！",
                            total_docs
                        ));
                        self.is_converting = false;
                        self.progress_fraction = 1.0;
                        self.status_text =
                            format!("轉換完成！已成功轉換 {} 套 Visio 圖庫至 {}", total_docs, self.output_dir);
                        logs_added = true;
                    }
                }
            }
        }

        // Handle native drag & drop anywhere in the window
        ctx.input(|i| {
            if !i.raw.dropped_files.is_empty() {
                for file in &i.raw.dropped_files {
                    if let Some(ref path) = file.path {
                        if !self.input_paths.contains(path) {
                            self.input_paths.push(path.clone());
                        }
                    }
                }
            }
        });

        let is_hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());

        if self.is_converting {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        let mut do_start = false;
        let icons = match self.icons {
            Some(ref ic) => ic,
            None => return,
        };

        // ==========================================
        // 1. Top Header Bar (Title + Theme Switcher + Status)
        // ==========================================
        egui::TopBottomPanel::top("header_panel")
            .frame(
                egui::Frame::none()
                    .fill(pal.card_bg)
                    .stroke(egui::Stroke::new(1.0_f32, pal.card_border))
                    .inner_margin(egui::Margin::symmetric(16.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let logo_rect = ui
                        .allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover())
                        .0;
                    ui.painter().image(
                        icons.app_logo.id(),
                        logo_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );

                    ui.add_space(6.0);

                    ui.vertical(|ui| {
                        ui.heading(
                            egui::RichText::new("Visio2Draw")
                                .color(pal.text_primary)
                                .strong(),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Visio 圖件 (.vss / .vssx / .zip) 轉 draw.io 圖庫 / SVG / PNG",
                            )
                            .color(pal.text_secondary)
                            .size(11.5),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Status Badge with pixel icon
                        if self.is_converting {
                            draw_pill(
                                ui,
                                " 轉換中 CONVERTING ",
                                egui::Color32::from_rgb(245, 158, 11),
                                egui::Color32::BLACK,
                            );
                            draw_pixel_icon(ui, &icons.status_busy, 16.0);
                            ui.spinner();
                        } else {
                            draw_pill(
                                ui,
                                " 就緒 READY ",
                                egui::Color32::from_rgb(16, 185, 129),
                                egui::Color32::WHITE,
                            );
                            draw_pixel_icon(ui, &icons.check_ok, 16.0);
                        }

                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);

                        // Theme Segmented Switcher (System / Dark / Light) with pixel-art icons
                        if theme_segment_button(
                            ui,
                            Some(&icons.theme_system),
                            "系統 System",
                            self.theme_mode == ThemeMode::System,
                            &pal,
                        )
                        .clicked()
                        {
                            self.theme_mode = ThemeMode::System;
                        }
                        if theme_segment_button(
                            ui,
                            Some(&icons.theme_moon),
                            "深色 Dark",
                            self.theme_mode == ThemeMode::Dark,
                            &pal,
                        )
                        .clicked()
                        {
                            self.theme_mode = ThemeMode::Dark;
                        }
                        if theme_segment_button(
                            ui,
                            Some(&icons.theme_sun),
                            "淺色 Light",
                            self.theme_mode == ThemeMode::Light,
                            &pal,
                        )
                        .clicked()
                        {
                            self.theme_mode = ThemeMode::Light;
                        }

                        ui.label(
                            egui::RichText::new("主題:")
                                .color(pal.text_secondary)
                                .size(11.5),
                        );
                    });
                });
            });

        // ==========================================
        // 2. Bottom Bar (Visual Progress Bar + Collapsible Log Drawer + Version/Author Footer)
        // ==========================================
        egui::TopBottomPanel::bottom("bottom_status_panel")
            .frame(
                egui::Frame::none()
                    .fill(pal.card_bg)
                    .stroke(egui::Stroke::new(1.0_f32, pal.card_border))
                    .inner_margin(egui::Margin {
                        left: 16.0,
                        right: 16.0,
                        top: 9.0,
                        bottom: 7.0,
                    }),
            )
            .show(ctx, |ui| {
                // Status text + Collapsible Log Toggle Row
                ui.horizontal(|ui| {
                    let status_ic = if self.is_converting {
                        &icons.status_busy
                    } else {
                        &icons.check_ok
                    };
                    draw_pixel_icon(ui, status_ic, 16.0);
                    ui.label(
                        egui::RichText::new(&self.status_text)
                            .color(pal.text_primary)
                            .strong()
                            .size(12.0),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let toggle_label = if self.show_logs {
                            format!("收起詳細紀錄 ({})", self.logs.len())
                        } else {
                            format!("展開詳細紀錄 ({})", self.logs.len())
                        };
                        if theme_segment_button(
                            ui,
                            Some(&icons.log_console),
                            &toggle_label,
                            self.show_logs,
                            &pal,
                        )
                        .clicked()
                        {
                            self.show_logs = !self.show_logs;
                        }

                        if self.show_logs
                            && flat_button_styled(
                                ui,
                                &icons.clear_log,
                                16.0,
                                "清除紀錄",
                                pal.btn_neutral_bg,
                                pal.btn_neutral_hover,
                                pal.btn_neutral_fg,
                                pal.card_border,
                                0.0,
                            )
                            .clicked()
                        {
                            self.logs.clear();
                        }
                    });
                });

                ui.add_space(5.0);

                // Visual Progress Bar
                let pct = (self.progress_fraction * 100.0).round() as u32;
                let pb = egui::ProgressBar::new(self.progress_fraction)
                    .text(format!("{}%", pct))
                    .animate(self.is_converting);
                ui.add(pb);

                // Collapsible Log Drawer
                if self.show_logs {
                    ui.add_space(6.0);
                    egui::Frame::none()
                        .fill(pal.sub_bg)
                        .stroke(egui::Stroke::new(1.0_f32, pal.sub_border))
                        .rounding(egui::Rounding::same(5.0_f32))
                        .inner_margin(egui::Margin::same(8.0_f32))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::ScrollArea::vertical()
                                .id_salt("log_console_scroll")
                                .stick_to_bottom(true)
                                .max_height(95.0_f32)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    for log in &self.logs {
                                        let col = if log.contains("[錯誤]") || log.contains("Error") {
                                            egui::Color32::from_rgb(239, 68, 68)
                                        } else if log.contains("[完成]") || log.contains("completed") {
                                            egui::Color32::from_rgb(16, 185, 129)
                                        } else if log.contains("[開始]") || log.contains("Starting") {
                                            egui::Color32::from_rgb(59, 130, 246)
                                        } else {
                                            pal.text_primary
                                        };
                                        ui.monospace(egui::RichText::new(log).color(col).size(11.0_f32));
                                    }
                                    if logs_added {
                                        let (_, bottom_rect) =
                                            ui.allocate_space(egui::vec2(1.0_f32, 1.0_f32));
                                        ui.scroll_to_rect(bottom_rect, Some(egui::Align::BOTTOM));
                                    }
                                });
                        });
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("v{} @ Ivan Chen", env!("CARGO_PKG_VERSION")))
                            .color(pal.text_muted)
                            .size(11.0),
                    );
                });
            });

        // ==========================================
        // 3. Right Workbench Column (~40% width: Output & Conversion Control Card)
        // ==========================================
        egui::SidePanel::right("right_control_panel")
            .resizable(false)
            .exact_width(355.0_f32)
            .frame(
                egui::Frame::none()
                    .fill(pal.window_bg)
                    .inner_margin(egui::Margin {
                        left: 6.0,
                        right: 14.0,
                        top: 10.0,
                        bottom: 10.0,
                    }),
            )
            .show(ctx, |ui| {
                egui::Frame::none()
                    .fill(pal.card_bg)
                    .stroke(egui::Stroke::new(1.0_f32, pal.card_border))
                    .rounding(egui::Rounding::same(6.0_f32))
                    .inner_margin(egui::Margin::same(12.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(ui.available_height());

                        let settings_max_h = (ui.available_height() - 48.0).max(120.0);
                        egui::ScrollArea::vertical()
                            .id_salt("right_settings_scroll")
                            .max_height(settings_max_h)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());

                                ui.horizontal(|ui| {
                                    draw_pixel_icon(ui, &icons.settings_gear, 16.0);
                                    ui.label(
                                        egui::RichText::new("輸出與轉換設定 (Output Settings)")
                                            .color(pal.text_primary)
                                            .strong()
                                            .size(13.5),
                                    );
                                });
                                ui.add_space(6.0);

                                // 1. Output Directory
                                ui.label(
                                    egui::RichText::new("輸出目錄")
                                        .color(pal.text_secondary)
                                        .strong()
                                        .size(12.0),
                                );
                                ui.add_space(2.0);
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.output_dir)
                                        .desired_width(ui.available_width()),
                                );
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    let half_w = (ui.available_width() - 8.0) * 0.5;
                                    if flat_button_styled(
                                        ui,
                                        &icons.folder_search,
                                        16.0,
                                        "瀏覽目錄...",
                                        pal.btn_neutral_bg,
                                        pal.btn_neutral_hover,
                                        pal.btn_neutral_fg,
                                        pal.card_border,
                                        half_w,
                                    )
                                    .clicked()
                                    {
                                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                            self.output_dir = folder.to_string_lossy().to_string();
                                        }
                                    }

                                    if flat_button_styled(
                                        ui,
                                        &icons.folder_open,
                                        16.0,
                                        "開啟資料夾",
                                        pal.btn_neutral_bg,
                                        pal.btn_neutral_hover,
                                        pal.btn_neutral_fg,
                                        pal.card_border,
                                        half_w,
                                    )
                                    .clicked()
                                    {
                                        let out_path = PathBuf::from(&self.output_dir);
                                        let _ = std::fs::create_dir_all(&out_path);
                                        let _ = std::process::Command::new("explorer")
                                            .arg(&self.output_dir)
                                            .spawn();
                                    }
                                });

                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);

                                // 2. Custom Output Filename
                                ui.label(
                                    egui::RichText::new("自訂輸出檔名 (選填)")
                                        .color(pal.text_secondary)
                                        .strong()
                                        .size(12.0),
                                );
                                ui.add_space(2.0);
                                ui.horizontal(|ui| {
                                    let edit_w = (ui.available_width() - 108.0).max(80.0);
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_name)
                                            .desired_width(edit_w)
                                            .hint_text("留空則依原檔名命名"),
                                    );
                                    if flat_button_styled(
                                        ui,
                                        &icons.save_floppy,
                                        16.0,
                                        "另存新檔...",
                                        pal.btn_neutral_bg,
                                        pal.btn_neutral_hover,
                                        pal.btn_neutral_fg,
                                        pal.card_border,
                                        98.0,
                                    )
                                    .clicked()
                                    {
                                        if let Some(save_path) = rfd::FileDialog::new()
                                            .add_filter("draw.io 架構圖", &["drawio"])
                                            .add_filter("draw.io 元件庫", &["xml"])
                                            .save_file()
                                        {
                                            if let Some(parent) = save_path.parent() {
                                                if !parent.as_os_str().is_empty() {
                                                    self.output_dir =
                                                        parent.to_string_lossy().to_string();
                                                }
                                            }
                                            if let Some(stem) = save_path.file_stem() {
                                                self.custom_name =
                                                    stem.to_string_lossy().to_string();
                                            }
                                        }
                                    }
                                });

                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);

                                // 3. Output Formats
                                ui.label(
                                    egui::RichText::new("輸出格式 (可複選)")
                                        .color(pal.text_secondary)
                                        .strong()
                                        .size(12.0),
                                );
                                ui.add_space(3.0);
                                pixel_checkbox(
                                    ui,
                                    &mut self.fmt_diagram,
                                    "draw.io 架構圖 (.drawio)",
                                    icons,
                                    &pal,
                                );
                                pixel_checkbox(
                                    ui,
                                    &mut self.fmt_drawio,
                                    "draw.io 元件庫 (.xml)",
                                    icons,
                                    &pal,
                                );
                                pixel_checkbox(
                                    ui,
                                    &mut self.fmt_svg,
                                    "SVG 獨立向量圖 (.svg)",
                                    icons,
                                    &pal,
                                );
                                pixel_checkbox(
                                    ui,
                                    &mut self.fmt_png,
                                    "PNG 獨立點陣圖 (.png)",
                                    icons,
                                    &pal,
                                );

                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);

                                // 4. DPI & Banner Options
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new("渲染解析度 (DPI):")
                                            .color(pal.text_secondary)
                                            .strong()
                                            .size(12.0),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.dpi_str)
                                            .desired_width(52.0),
                                    );
                                });
                                ui.add_space(3.0);
                                pixel_checkbox(
                                    ui,
                                    &mut self.all_masters,
                                    "包含原廠橫幅與版權聲明頁",
                                    icons,
                                    &pal,
                                );
                            });

                        ui.add_space(6.0);

                        // 5. Primary Convert Button (Always pinned at bottom of right card)
                        let btn_text = if self.is_converting {
                            "批次轉換進行中 (Converting...)"
                        } else {
                            "開始轉換 (Start Conversion)"
                        };
                        let bg_col = if self.is_converting {
                            egui::Color32::from_rgb(5, 150, 105)
                        } else {
                            egui::Color32::from_rgb(16, 185, 129)
                        };
                        let hover_col = egui::Color32::from_rgb(4, 120, 87);

                        let full_w = ui.available_width();
                        let resp = flat_button_styled(
                            ui,
                            &icons.convert_play,
                            16.0,
                            btn_text,
                            bg_col,
                            hover_col,
                            egui::Color32::WHITE,
                            egui::Color32::from_rgb(5, 150, 105),
                            full_w,
                        );
                        if !self.is_converting && resp.clicked() {
                            do_start = true;
                        }
                    });
            });

        // ==========================================
        // 4. Left Workbench Column (~60% width: Drag & Drop + File Queue)
        // ==========================================
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(pal.window_bg)
                    .inner_margin(egui::Margin {
                        left: 14.0,
                        right: 6.0,
                        top: 12.0,
                        bottom: 12.0,
                    }),
            )
            .show(ctx, |ui| {
                let card_stroke = if is_hovering {
                    egui::Stroke::new(2.0_f32, egui::Color32::from_rgb(59, 130, 246))
                } else {
                    egui::Stroke::new(1.0_f32, pal.card_border)
                };

                egui::Frame::none()
                    .fill(pal.card_bg)
                    .stroke(card_stroke)
                    .rounding(egui::Rounding::same(6.0_f32))
                    .inner_margin(egui::Margin::same(14.0_f32))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(ui.available_height());

                        // Queue Toolbar Header
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, &icons.queue_list, 16.0);
                            ui.label(
                                egui::RichText::new("待轉換檔案與資料夾清單")
                                    .strong()
                                    .color(pal.text_primary)
                                    .size(13.5),
                            );

                            let count_text = format!("已選 {} 項", self.input_paths.len());
                            draw_pill(ui, &count_text, pal.pill_neutral_bg, pal.pill_neutral_fg);

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if flat_button_styled(
                                    ui,
                                    &icons.trash,
                                    16.0,
                                    "清空",
                                    egui::Color32::from_rgb(239, 68, 68),
                                    egui::Color32::from_rgb(220, 38, 38),
                                    egui::Color32::WHITE,
                                    egui::Color32::from_rgb(185, 28, 28),
                                    0.0,
                                )
                                .clicked()
                                    && !self.is_converting
                                {
                                    self.input_paths.clear();
                                }

                                if flat_button_styled(
                                    ui,
                                    &icons.add_folder,
                                    16.0,
                                    "新增資料夾...",
                                    egui::Color32::from_rgb(245, 158, 11),
                                    egui::Color32::from_rgb(217, 119, 6),
                                    egui::Color32::WHITE,
                                    egui::Color32::from_rgb(180, 83, 9),
                                    0.0,
                                )
                                .clicked()
                                {
                                    if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                        if !self.input_paths.contains(&folder) {
                                            self.input_paths.push(folder);
                                        }
                                    }
                                }

                                if flat_button_styled(
                                    ui,
                                    &icons.add_file,
                                    16.0,
                                    "新增檔案...",
                                    egui::Color32::from_rgb(59, 130, 246),
                                    egui::Color32::from_rgb(37, 99, 235),
                                    egui::Color32::WHITE,
                                    egui::Color32::from_rgb(29, 78, 216),
                                    0.0,
                                )
                                .clicked()
                                {
                                    if let Some(files) = rfd::FileDialog::new()
                                        .add_filter(
                                            "Visio 圖件與壓縮檔",
                                            &["vss", "vssx", "vsd", "vsdx", "zip"],
                                        )
                                        .add_filter("所有檔案", &["*"])
                                        .pick_files()
                                    {
                                        for f in files {
                                            if !self.input_paths.contains(&f) {
                                                self.input_paths.push(f);
                                            }
                                        }
                                    }
                                }
                            });
                        });

                        ui.add_space(10.0);

                        if self.input_paths.is_empty() || is_hovering {
                            let drop_bg = if is_hovering {
                                if pal.is_dark {
                                    egui::Color32::from_rgb(24, 38, 60)
                                } else {
                                    egui::Color32::from_rgb(219, 234, 254)
                                }
                            } else {
                                pal.sub_bg
                            };
                            let drop_border = if is_hovering {
                                egui::Color32::from_rgb(59, 130, 246)
                            } else {
                                pal.sub_border
                            };

                            let avail_h = ui.available_height().max(180.0);
                            egui::Frame::none()
                                .fill(drop_bg)
                                .stroke(egui::Stroke::new(1.5_f32, drop_border))
                                .rounding(egui::Rounding::same(6.0_f32))
                                .inner_margin(egui::Margin::same(16.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.set_min_height(avail_h - 32.0);
                                    ui.vertical_centered(|ui| {
                                        let top_pad = ((avail_h - 156.0) * 0.5).max(16.0);
                                        ui.add_space(top_pad);

                                        let dz_rect = ui
                                            .allocate_exact_size(
                                                egui::vec2(64.0, 64.0),
                                                egui::Sense::hover(),
                                            )
                                            .0;
                                        ui.painter().image(
                                            icons.drop_zone.id(),
                                            dz_rect,
                                            egui::Rect::from_min_max(
                                                egui::pos2(0.0, 0.0),
                                                egui::pos2(1.0, 1.0),
                                            ),
                                            egui::Color32::WHITE,
                                        );

                                        ui.add_space(10.0);

                                        ui.label(
                                            egui::RichText::new(
                                                "將 Visio 檔案 (.vss, .vssx, .vsd, .vsdx, .zip) 或資料夾拖放到此處",
                                            )
                                            .color(pal.text_primary)
                                            .strong()
                                            .size(13.5),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(
                                                "支援多檔案批次拖放、巢狀目錄與壓縮檔自動遞迴解包",
                                            )
                                            .color(pal.text_secondary)
                                            .size(11.5),
                                        );
                                    });
                                });
                        } else {
                            let list_h = (ui.available_height() - 32.0).max(100.0);
                            egui::ScrollArea::vertical()
                                .id_salt("file_queue_scroll")
                                .max_height(list_h)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    let mut to_remove = None;
                                    for (idx, path) in self.input_paths.iter().enumerate() {
                                        egui::Frame::none()
                                            .fill(pal.sub_bg)
                                            .stroke(egui::Stroke::new(1.0_f32, pal.sub_border))
                                            .rounding(egui::Rounding::same(5.0_f32))
                                            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
                                            .show(ui, |ui| {
                                                ui.set_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    let (type_label, type_color) =
                                                        get_path_type(path);
                                                    let icon_handle = if path.is_dir() {
                                                        &icons.folder_item
                                                    } else {
                                                        &icons.file_item
                                                    };
                                                    let ic_rect = ui
                                                        .allocate_exact_size(
                                                            egui::vec2(16.0, 16.0),
                                                            egui::Sense::hover(),
                                                        )
                                                        .0;
                                                    ui.painter().image(
                                                        icon_handle.id(),
                                                        ic_rect,
                                                        egui::Rect::from_min_max(
                                                            egui::pos2(0.0, 0.0),
                                                            egui::pos2(1.0, 1.0),
                                                        ),
                                                        egui::Color32::WHITE,
                                                    );

                                                    draw_pill(
                                                        ui,
                                                        type_label,
                                                        type_color,
                                                        egui::Color32::WHITE,
                                                    );

                                                    let file_name = path
                                                        .file_name()
                                                        .and_then(|n| n.to_str())
                                                        .unwrap_or("");
                                                    ui.label(
                                                        egui::RichText::new(file_name)
                                                            .color(pal.text_primary)
                                                            .strong(),
                                                    );

                                                    if let Some(parent) = path.parent() {
                                                        let p_str =
                                                            parent.to_string_lossy().to_string();
                                                        let chars: Vec<char> =
                                                            p_str.chars().collect();
                                                        let short_p = if chars.len() > 26 {
                                                            let tail: String = chars
                                                                [chars.len() - 24..]
                                                                .iter()
                                                                .collect();
                                                            format!("...{}", tail)
                                                        } else {
                                                            p_str
                                                        };
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "({})",
                                                                short_p
                                                            ))
                                                            .color(pal.text_muted)
                                                            .size(11.0),
                                                        );
                                                    }

                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            let btn_size = egui::vec2(20.0, 20.0);
                                                            let (rect, resp) = ui
                                                                .allocate_exact_size(
                                                                    btn_size,
                                                                    egui::Sense::click(),
                                                                );
                                                            if ui.is_rect_visible(rect) {
                                                                let bg = if resp.hovered() {
                                                                    egui::Color32::from_rgb(
                                                                        239, 68, 68,
                                                                    )
                                                                } else {
                                                                    egui::Color32::TRANSPARENT
                                                                };
                                                                ui.painter().rect_filled(
                                                                    rect,
                                                                    egui::Rounding::same(3.0_f32),
                                                                    bg,
                                                                );
                                                                let ic_rect =
                                                                    egui::Rect::from_center_size(
                                                                        rect.center(),
                                                                        egui::vec2(16.0, 16.0),
                                                                    );
                                                                ui.painter().image(
                                                                    icons.remove_cross.id(),
                                                                    ic_rect,
                                                                    egui::Rect::from_min_max(
                                                                        egui::pos2(0.0, 0.0),
                                                                        egui::pos2(1.0, 1.0),
                                                                    ),
                                                                    egui::Color32::WHITE,
                                                                );
                                                            }
                                                            if resp.clicked() && !self.is_converting
                                                            {
                                                                to_remove = Some(idx);
                                                            }
                                                        },
                                                    );
                                                });
                                            });
                                        ui.add_space(4.0);
                                    }
                                    if let Some(idx) = to_remove {
                                        self.input_paths.remove(idx);
                                    }
                                });

                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let dz_rect = ui
                                    .allocate_exact_size(
                                        egui::vec2(16.0, 16.0),
                                        egui::Sense::hover(),
                                    )
                                    .0;
                                ui.painter().image(
                                    icons.drop_zone.id(),
                                    dz_rect,
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    egui::Color32::WHITE,
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "提示：可繼續將更多 Visio 檔案或資料夾直接拖放至此視窗中",
                                    )
                                    .color(pal.text_muted)
                                    .size(11.0_f32),
                                );
                            });
                        }
                    });
            });

        if do_start {
            self.start_conversion(ctx);
        }
    }
}

pub fn run_gui(initial_inputs: Vec<PathBuf>) -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0_f32, 700.0_f32])
            .with_min_inner_size([840.0_f32, 560.0_f32])
            .with_title("Visio2Draw - Stencil Converter to draw.io / SVG / PNG")
            .with_icon(crate::icons::app_icon_data()),
        ..Default::default()
    };

    eframe::run_native(
        "Visio2Draw",
        options,
        Box::new(move |cc| Ok(Box::new(Visio2DrawApp::new(cc, initial_inputs)))),
    )
}
