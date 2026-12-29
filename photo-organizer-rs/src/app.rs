//! 主界面：布局、交互、状态管理。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Layout, Margin, Rect, RichText,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::core::{
    self, FileEntry, JobOptions, LogKind, LogLine, Mode, Msg, Progress, ScanResult, Summary,
    MAX_THREADS,
};
use crate::screen;
use crate::theme::*;
use crate::theme;
use crate::widgets;

/// 待确认的任务摘要。
#[derive(Clone)]
struct PendingJob {
    source: PathBuf,
    target: PathBuf,
    count: usize,
    bytes: u64,
}

pub struct PhotoArchiverApp {
    source: String,
    target: String,
    mode: Mode,
    use_threads: bool,
    threads: usize,
    clean: bool,

    preview: Vec<FileEntry>,
    preview_bytes: u64,
    preview_source: String,
    preview_loading: bool,
    scan_rx: Option<Receiver<(u64, ScanResult)>>,
    scan_gen: u64,
    pending_scan_at: Option<Instant>,
    pending_auto_start: bool,

    log: Vec<LogLine>,

    job_rx: Option<Receiver<Msg>>,
    cancel: Arc<AtomicBool>,
    prog: Progress,
    started: Option<Instant>,
    elapsed: f32,
    summary: Option<Summary>,

    confirm: Option<PendingJob>,
    notice: Option<(String, Instant, Color32)>,

    /// 外观（皮肤）面板是否展开。
    theme_open: bool,
    /// 本帧刚点了「外观」按钮：用于跳过同帧的「点面板外面就关闭」判定。
    theme_just_toggled: bool,

    /// macOS 等平台建窗前问不到显示器尺寸，需在第一帧按实际显示器再校一次窗口大小。
    fit_pending: bool,
}

impl PhotoArchiverApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::load_saved();
        theme::setup(&cc.egui_ctx);

        let source = default_source_dir();
        let target = source
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| source.clone());

        Self {
            source: source.display().to_string(),
            target: target.display().to_string(),
            mode: Mode::Move,
            use_threads: true,
            threads: recommended_threads(),
            clean: true,

            preview: Vec::new(),
            preview_bytes: 0,
            preview_source: String::new(),
            preview_loading: false,
            scan_rx: None,
            scan_gen: 0,
            pending_scan_at: None,
            pending_auto_start: false,

            log: Vec::new(),

            job_rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            prog: Progress::default(),
            started: None,
            elapsed: 0.0,
            summary: None,

            confirm: None,
            notice: None,

            theme_open: false,
            theme_just_toggled: false,
            fit_pending: screen::runtime_clamp_needed(),
        }
    }

    // ------------------------------------------------------------ 状态轮询

    /// 第一帧按真实显示器尺寸复核窗口大小（macOS 只能这么做）。
    fn apply_runtime_fit(&mut self, ctx: &egui::Context) {
        use egui::ViewportCommand;

        if !self.fit_pending {
            return;
        }
        // monitor_size 在 egui 里是逻辑像素（point），正是 fit_in 要的单位。
        let Some(mon) = ctx.input(|i| i.viewport().monitor_size) else {
            return;
        };
        if mon.x < 200.0 || mon.y < 200.0 {
            return;
        }
        self.fit_pending = false;

        let (size, min) = screen::fit_in(mon);
        let current = ctx.screen_rect().size();
        if size.x >= current.x - 1.0 && size.y >= current.y - 1.0 {
            return; // 已经放得下，不动
        }
        ctx.send_viewport_cmd(ViewportCommand::MinInnerSize(min));
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        let pos = egui::pos2(
            ((mon.x - size.x) * 0.5).max(0.0),
            ((mon.y - size.y - 24.0) * 0.5).max(0.0),
        );
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
        ctx.request_repaint();
    }

    fn poll(&mut self, ctx: &egui::Context) {
        // 扫描结果
        let mut scanned: Option<(u64, ScanResult)> = None;
        if let Some(rx) = &self.scan_rx {
            while let Ok(v) = rx.try_recv() {
                scanned = Some(v);
            }
        }
        if let Some((gen, res)) = scanned {
            self.scan_rx = None;
            self.preview_loading = false;
            if gen == self.scan_gen {
                self.preview_bytes = res.total_bytes;
                self.preview = res.files;
                self.preview_source = self.source.trim().to_string();
                for e in res.errors.iter().take(8) {
                    self.log
                        .push(LogLine::now(LogKind::Warn, format!("无法读取：{e}")));
                }
                self.trim_log();
                if self.pending_auto_start {
                    self.pending_auto_start = false;
                    if self.preview.is_empty() {
                        self.set_notice("源目录里没有找到可归档的图片文件", WARN());
                    } else {
                        self.request_start(ctx);
                    }
                }
            }
        }

        // 归档任务消息
        let mut finished: Option<Summary> = None;
        if let Some(rx) = &self.job_rx {
            while let Ok(msg) = rx.try_recv() {
                match msg {
                    Msg::Log(line) => self.log.push(line),
                    Msg::Progress(p) => self.prog = p,
                    Msg::Done(s) => finished = Some(s),
                }
            }
        }
        if let Some(s) = finished {
            let headline = if s.cancelled { "已停止" } else { "完成" };
            self.log.push(LogLine::now(
                if s.cancelled { LogKind::Info } else { LogKind::Head },
                format!(
                    "{headline} · 成功 {}/{} · 失败 {} · 重命名 {} · {} · 用时 {}",
                    s.ok,
                    s.total,
                    s.fail,
                    s.renamed,
                    core::human_size(s.bytes),
                    core::human_duration(s.elapsed)
                ),
            ));
            self.trim_log();
            self.elapsed = s.elapsed;
            self.summary = Some(s);
            self.job_rx = None;
            self.started = None;
            self.preview_source.clear();
        }
        if let Some(t) = self.started {
            self.elapsed = t.elapsed().as_secs_f32();
        }

        self.trim_log();
    }

    fn trim_log(&mut self) {
        const MAX: usize = 3000;
        if self.log.len() > MAX {
            let drop = self.log.len() - MAX;
            self.log.drain(0..drop);
        }
    }

    fn set_notice(&mut self, text: impl Into<String>, color: Color32) {
        self.notice = Some((text.into(), Instant::now(), color));
    }

    // ------------------------------------------------------------ 扫描

    fn ensure_scan(&mut self, ctx: &egui::Context) {
        if self.job_rx.is_some() || self.scan_rx.is_some() {
            return;
        }
        let src = self.source.trim().to_string();
        if src.is_empty() || src == self.preview_source {
            self.pending_scan_at = None;
            return;
        }
        if !Path::new(&src).is_dir() {
            return;
        }
        match self.pending_scan_at {
            Some(t) if t.elapsed() >= Duration::from_millis(260) => {
                self.pending_scan_at = None;
                self.start_scan(ctx);
            }
            Some(_) => ctx.request_repaint_after(Duration::from_millis(120)),
            None => {
                self.pending_scan_at = Some(Instant::now());
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        let src = PathBuf::from(self.source.trim());

        self.scan_gen += 1;
        let gen = self.scan_gen;
        let (tx, rx) = std::sync::mpsc::channel();
        self.scan_rx = Some(rx);
        self.preview_loading = true;
        self.pending_scan_at = None;

        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = core::scan(&src);
            let _ = tx.send((gen, res));
            ctx.request_repaint();
        });
    }

    fn set_source(&mut self, path: PathBuf) {
        let old_parent = Path::new(&self.source).parent().map(|p| p.to_path_buf());
        let target_now = PathBuf::from(self.target.trim());
        if target_now.as_os_str().is_empty() || Some(&target_now) == old_parent.as_ref() {
            if let Some(parent) = path.parent() {
                self.target = parent.display().to_string();
            }
        }
        self.source = path.display().to_string();
        self.preview_source.clear();
        self.pending_scan_at = None;
        self.notice = None;
    }

    // ------------------------------------------------------------ 启动任务

    fn request_start(&mut self, ctx: &egui::Context) {
        if self.job_rx.is_some() {
            self.set_notice("正在归档中，请等待完成或点击「停止」", WARN());
            return;
        }

        let src = self.source.trim().to_string();
        let tgt = self.target.trim().to_string();
        if src.is_empty() || tgt.is_empty() {
            self.set_notice("请先选择源目录和目标目录", WARN());
            return;
        }

        let src_p = Path::new(&src);
        let tgt_p = Path::new(&tgt);
        if !src_p.is_dir() {
            self.set_notice(format!("源目录不存在：{src}"), ERR());
            return;
        }
        if tgt_p.exists() && !tgt_p.is_dir() {
            self.set_notice("目标路径是一个文件，请选择文件夹", ERR());
            return;
        }
        if core::same_path(src_p, tgt_p) {
            self.set_notice("目标目录不能与源目录相同", ERR());
            return;
        }

        if self.preview_source != src {
            self.pending_auto_start = true;
            self.set_notice("正在读取源目录，稍后自动继续…", INFO());
            self.start_scan(ctx);
            return;
        }
        if self.preview.is_empty() {
            self.set_notice("源目录里没有找到可归档的图片文件", WARN());
            return;
        }

        self.notice = None;
        self.confirm = Some(PendingJob {
            source: PathBuf::from(&src),
            target: PathBuf::from(&tgt),
            count: self.preview.len(),
            bytes: self.preview_bytes,
        });
    }

    fn begin_job(&mut self, ctx: &egui::Context, p: PendingJob) {
        if self.preview_source != self.source.trim() || self.preview.is_empty() {
            self.pending_auto_start = true;
            self.set_notice("源目录内容已变化，正在重新读取…", INFO());
            self.start_scan(ctx);
            return;
        }

        let threads = if self.use_threads {
            self.threads.clamp(1, MAX_THREADS)
        } else {
            1
        };
        let opts = JobOptions {
            target: p.target.clone(),
            mode: self.mode,
            threads,
            clean_prefix: self.clean,
            files: self.preview.clone(),
        };

        self.log.clear();
        self.log.push(LogLine::now(
            LogKind::Head,
            format!(
                "开始归档 · {} 个文件 · {} · 清理前缀 {} · {} 线程",
                opts.files.len(),
                core::human_size(p.bytes),
                if self.clean { "开" } else { "关" },
                threads
            ),
        ));
        self.log.push(LogLine::now(
            LogKind::Muted,
            format!("源目录：{}", p.source.display()),
        ));
        self.log.push(LogLine::now(
            LogKind::Muted,
            format!("目标目录：{}", p.target.display()),
        ));

        self.cancel = Arc::new(AtomicBool::new(false));
        self.prog = Progress {
            total: opts.files.len(),
            ..Default::default()
        };
        self.summary = None;
        self.elapsed = 0.0;
        self.started = Some(Instant::now());
        self.notice = None;
        self.job_rx = Some(core::start_job(ctx.clone(), opts, self.cancel.clone()));
        ctx.request_repaint();
    }

    // ------------------------------------------------------------ 顶部

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(rect, CornerRadius::same(12), ACCENT());
            painter.rect_filled(
                rect.shrink(2.0),
                CornerRadius::same(10),
                Color32::from_white_alpha(10),
            );
            // 第二色小圆点：互补皮肤下能看出「主色 + 补色」的双色关系。
            painter.circle_filled(rect.max - Vec2::new(8.0, 8.0), 2.4, ACCENT2());
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "照",
                FontId::new(19.0, bold()),
                Color32::WHITE,
            );

            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("照片智能归档")
                        .font(FontId::new(20.0, bold()))
                        .color(TEXT()),
                );
                ui.add_space(1.0);
                ui.label(
                    RichText::new("按拍摄日期整理为「年 / 年月日」两级目录")
                        .size(11.5)
                        .color(TEXT_MUTE()),
                );
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // 太窄时优先保住状态与模式两个胶囊，版本号先让位，避免互相挤压。
                if ui.available_width() > 320.0 {
                    let ver = format!("Rust 原生 · v{}", env!("CARGO_PKG_VERSION"));
                    widgets::chip(ui, &ver, TEXT_MUTE());
                }
                if self.job_rx.is_some() {
                    widgets::chip(ui, "归档进行中", OK());
                } else if self.summary.is_some() {
                    widgets::chip(ui, "上次已完成", INFO());
                } else {
                    widgets::chip(ui, "就绪", TEXT_DIM());
                }
                widgets::chip(ui, &format!("{}模式", self.mode.label()), ACCENT());

                // 外观皮肤入口（放在这组胶囊的最左边）
                let shown = format!("外观 · {}", theme::p().name);
                if widgets::ghost_btn(ui, &shown).clicked() {
                    self.theme_open = !self.theme_open;
                    self.theme_just_toggled = true;
                }
            });
        });

        let rect = ui.max_rect();
        ui.painter().hline(
            (rect.left() - 18.0)..=(rect.right() + 18.0),
            rect.bottom() + 12.0,
            Stroke::new(1.0_f32, STROKE()),
        );
    }

    // ------------------------------------------------------------ 外观面板

    fn theme_panel(&mut self, ctx: &egui::Context) {
        if !self.theme_open {
            return;
        }

        let mut picked: Option<usize> = None;

        let win = egui::Window::new("外观")
            .id(Id::new("theme-panel"))
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .anchor(Align2::RIGHT_TOP, Vec2::new(-18.0, 60.0))
            .frame(
                egui::Frame::new()
                    .fill(CARD())
                    .corner_radius(CornerRadius::same(14))
                    .stroke(Stroke::new(1.0_f32, STROKE()))
                    .inner_margin(Margin::same(14)),
            )
            .show(ctx, |ui| {
                ui.set_width(264.0);
                ui.label(
                    RichText::new("外观皮肤")
                        .size(13.0)
                        .family(bold())
                        .color(TEXT()),
                );
                ui.add_space(2.0);
                ui.label(
                    RichText::new("邻近色 3 套 · 互补色 3 套，点一下立即更换")
                        .size(10.5)
                        .color(TEXT_MUTE()),
                );
                ui.add_space(10.0);
                egui::Grid::new("theme-grid")
                    .num_columns(2)
                    .spacing(Vec2::new(8.0, 8.0))
                    .show(ui, |ui| {
                        for i in 0..theme::PALETTES.len() {
                            let selected = i == theme::index();
                            if theme_swatch(ui, i, selected).clicked() {
                                picked = Some(i);
                            }
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            });

        if let Some(i) = picked {
            theme::set_index(i);
            theme::apply(ctx);
            theme::save();
            self.theme_open = false;
            self.theme_just_toggled = false;
            return;
        }

        // 点面板外面就收起（当帧刚点开时先跳过，否则会被自己立刻关掉）。
        let rect = win.map(|w| w.response.rect);
        let clicked_outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && match (i.pointer.interact_pos(), rect) {
                    (Some(pos), Some(r)) => !r.contains(pos),
                    _ => false,
                }
        });
        if clicked_outside && !self.theme_just_toggled {
            self.theme_open = false;
        }
        self.theme_just_toggled = false;
    }

    // ------------------------------------------------------------ 左侧设置

    fn settings_cards(&mut self, ui: &mut Ui) {
        widgets::card(ui, "路  径", |ui| {
            self.path_field(ui, true);
            ui.add_space(8.0);
            self.path_field(ui, false);
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if widgets::link_btn_colored(ui, "互换源与目标", TEXT_MUTE()).clicked() {
                    std::mem::swap(&mut self.source, &mut self.target);
                    self.preview_source.clear();
                    self.pending_scan_at = None;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.preview_loading {
                        ui.label(
                            RichText::new("正在读取…")
                                .size(11.0)
                                .color(TEXT_MUTE()),
                        );
                    } else if !self.preview.is_empty() {
                        ui.label(
                            RichText::new(format!(
                                "{} 个图片 · {}",
                                self.preview.len(),
                                core::human_size(self.preview_bytes)
                            ))
                            .size(11.0)
                            .color(TEXT_MUTE()),
                        );
                    }
                });
            });
        });

        widgets::card(ui, "归 档 方 式", |ui| {
            let labels = [Mode::Move.label(), Mode::Copy.label()];
            let idx = if self.mode.is_move() { 0 } else { 1 };
            if let Some(i) = widgets::segmented(ui, "mode", &labels, idx) {
                self.mode = if i == 0 { Mode::Move } else { Mode::Copy };
            }
            ui.add_space(8.0);
            ui.label(RichText::new(self.mode.desc()).size(11.5).color(TEXT_MUTE()));

            widgets::hr(ui);

            ui.horizontal(|ui| {
                ui.label(RichText::new("去除文件名前缀 “_”").size(13.0).color(TEXT()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::toggle(ui, "clean", &mut self.clean);
                });
            });
            ui.label(
                RichText::new("_IMG_0001.jpg  →  IMG_0001.jpg")
                    .size(11.0)
                    .color(TEXT_MUTE()),
            );

            widgets::hr(ui);

            ui.horizontal(|ui| {
                ui.label(RichText::new("多线程加速").size(13.0).color(TEXT()));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    widgets::toggle(ui, "mt", &mut self.use_threads);
                });
            });

            if self.use_threads {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = ui.available_width() - 96.0;
                    ui.add(
                        egui::Slider::new(&mut self.threads, 1..=MAX_THREADS)
                            .show_value(true)
                            .text(""),
                    );
                    ui.label(
                        RichText::new(format!("推荐 {}", recommended_threads()))
                            .size(11.0)
                            .color(TEXT_MUTE()),
                    );
                });
                ui.label(
                    RichText::new("线程越多，磁盘 IO 争用越明显")
                        .size(11.0)
                        .color(TEXT_MUTE()),
                );
            }
        });
    }

    fn task_card(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut wants_start = false;

        widgets::card(ui, "任  务", |ui| {
            let running = self.job_rx.is_some();
            let label = if running { "归档进行中…" } else { "开始归档" };
            if widgets::primary_button(ui, label, !running).clicked() {
                wants_start = true;
            }

            if !running {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("按拍摄日期建立目录，无拍摄信息时用修改时间；同名自动追加 _1、_2")
                        .size(11.0)
                        .color(TEXT_MUTE()),
                );
            }

            if let Some((msg, at, color)) = self.notice.clone() {
                if at.elapsed() < Duration::from_secs(9) {
                    ui.add_space(9.0);
                    widgets::notice(ui, &msg, color);
                    ctx.request_repaint_after(Duration::from_millis(250));
                }
            }

            ui.add_space(12.0);
            self.progress_block(ui);

            if running {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if widgets::ghost_btn(ui, "停止归档").clicked() {
                        self.cancel.store(true, Ordering::Relaxed);
                        self.set_notice("已请求停止，将在当前文件处理完后中断", WARN());
                    }
                    ui.label(
                        RichText::new("已完成的结果不会被回滚")
                            .size(11.0)
                            .color(TEXT_MUTE()),
                    );
                });
            }
        });

        if wants_start {
            self.request_start(ctx);
        }
    }

    fn path_field(&mut self, ui: &mut Ui, is_source: bool) {
        let title = if is_source { "源目录" } else { "目标目录" };
        let mut browse = false;
        let mut open = false;

        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(12.0).color(TEXT_DIM()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if widgets::link_btn(ui, "打开").clicked() {
                    open = true;
                }
                if widgets::link_btn(ui, "浏览…").clicked() {
                    browse = true;
                }
            });
        });
        ui.add_space(5.0);

        let frame = egui::Frame::new()
            .fill(INPUT())
            .corner_radius(CornerRadius::same(9))
            .stroke(Stroke::new(1.0_f32, STROKE()))
            .inner_margin(Margin::symmetric(10, 5));
        let resp = frame.show(ui, |ui| {
            let value = if is_source {
                &mut self.source
            } else {
                &mut self.target
            };
            ui.add(
                egui::TextEdit::singleline(value)
                    .frame(false)
                    .desired_width(f32::INFINITY)
                    .font(mono_font(12.0))
                    .margin(Margin::ZERO)
                    .text_color(TEXT())
                    .hint_text(
                        RichText::new("拖入文件夹，或点击「浏览…」")
                            .size(12.0)
                            .color(TEXT_MUTE()),
                    ),
            );
        });

        // 窄窗口里路径会被输入框裁掉，悬停给出完整路径。
        let full = if is_source { &self.source } else { &self.target };
        if !full.trim().is_empty() {
            let _ = resp
                .response
                .on_hover_text(RichText::new(full.trim()).size(12.0).monospace());
        }

        if browse {
            let picked = if is_source {
                rfd::FileDialog::new()
                    .set_title("选择待整理的照片文件夹")
                    .pick_folder()
            } else {
                rfd::FileDialog::new()
                    .set_title("选择归档后的目标文件夹")
                    .pick_folder()
            };
            if let Some(p) = picked {
                if is_source {
                    self.set_source(p);
                } else {
                    self.target = p.display().to_string();
                    self.preview_source.clear();
                    self.pending_scan_at = None;
                }
            }
        }
        if open {
            let p = if is_source {
                self.source.clone()
            } else {
                self.target.clone()
            };
            reveal_in_explorer(Path::new(&p));
        }
    }

    fn progress_block(&mut self, ui: &mut Ui) {
        let p = self.prog.clone();
        let frac = if p.total == 0 { 0.0 } else { p.frac() };

        widgets::progress(ui, frac, 10.0);
        ui.add_space(9.0);

        ui.horizontal(|ui| {
            let left = if p.total == 0 {
                "等待开始".to_string()
            } else {
                format!("{} / {} 个文件", p.done, p.total)
            };
            ui.label(RichText::new(left).size(12.0).color(TEXT_DIM()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:.0}%", frac * 100.0))
                        .size(12.5)
                        .color(ACCENT())
                        .family(bold()),
                );
            });
        });

        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            widgets::chip(ui, &format!("成功 {}", p.ok), OK());
            widgets::chip(
                ui,
                &format!("失败 {}", p.fail),
                if p.fail > 0 { ERR() } else { TEXT_MUTE() },
            );
            widgets::chip(ui, &format!("重命名 {}", p.renamed), INFO());
            if p.bytes > 0 {
                widgets::chip(ui, &core::human_size(p.bytes), TEXT_DIM());
            }
            if p.done > 0 || self.summary.is_some() {
                widgets::chip(ui, &core::human_duration(self.elapsed), TEXT_MUTE());
            }
        });
    }

    // ------------------------------------------------------------ 右侧：预览

    fn preview_pane(&mut self, ui: &mut Ui) {
        let mut refresh = false;
        let mut open_target = false;

        let subtitle = if self.preview_loading {
            "正在读取…".to_string()
        } else if self.preview.is_empty() {
            String::new()
        } else {
            format!(
                "{} 个文件 · {}",
                self.preview.len(),
                core::human_size(self.preview_bytes)
            )
        };

        widgets::filled_card(
            ui,
            "文件预览",
            &subtitle,
            |ui| {
                if widgets::link_btn(ui, "打开目标目录").clicked() {
                    open_target = true;
                }
                if widgets::link_btn(ui, "刷新").clicked() {
                    refresh = true;
                }
            },
            |ui, size| {
                preview_table(ui, &self.preview, size, self.preview_loading);
            },
        );

        if refresh {
            self.preview_source.clear();
            self.pending_scan_at = None;
        }
        if open_target {
            reveal_in_explorer(Path::new(self.target.trim()));
        }
    }

    // ------------------------------------------------------------ 右侧：日志

    fn log_pane(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let mut clear = false;
        let running = self.job_rx.is_some();
        let subtitle = format!("{} 条", self.log.len());

        widgets::filled_card(
            ui,
            "运行日志",
            &subtitle,
            |ui| {
                if widgets::link_btn_colored(ui, "清空", TEXT_MUTE()).clicked() {
                    clear = true;
                }
                if running {
                    let t = ctx.input(|i| i.time) as f32;
                    let pulse = 0.35 + 0.65 * ((t * 3.2).sin() * 0.5 + 0.5);
                    widgets::dot(ui, OK().gamma_multiply(pulse), 4.0);
                }
            },
            |ui, size| {
                log_rows(ui, &self.log, size);
            },
        );

        if clear {
            self.log.clear();
        }
    }

    // ------------------------------------------------------------ 确认弹窗

    fn confirm_dialog(&mut self, ctx: &egui::Context) {
        let Some(p) = self.confirm.clone() else {
            return;
        };

        let mut close = false;
        let mut start = false;
        let threads = if self.use_threads {
            self.threads.clamp(1, MAX_THREADS)
        } else {
            1
        };
        let is_move = self.mode.is_move();

        let modal = egui::Modal::new(Id::new("confirm-modal")).frame(
            egui::Frame::new()
                .fill(CARD())
                .corner_radius(CornerRadius::same(16))
                .stroke(Stroke::new(1.0_f32, STROKE()))
                .inner_margin(Margin::same(22)),
        );

        let resp = modal.show(ctx, |ui| {
            ui.set_width(430.0);

            ui.label(
                RichText::new(if is_move {
                    "确认移动这些照片？"
                } else {
                    "确认复制这些照片？"
                })
                .font(FontId::new(18.0, bold()))
                .color(TEXT()),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(if is_move {
                    "整理完成后源文件会被删除，磁盘上只保留归档后的文件"
                } else {
                    "源文件保持不动，在目标目录生成额外副本"
                })
                .size(12.0)
                .color(if is_move { WARN() } else { TEXT_DIM() }),
            );

            ui.add_space(16.0);
            info_row(ui, "源目录", &p.source.display().to_string(), TEXT());
            info_row(ui, "目标目录", &p.target.display().to_string(), TEXT());
            info_row(ui, "文件数量", &format!("{} 个", p.count), TEXT());
            info_row(ui, "合计大小", &core::human_size(p.bytes), TEXT());
            info_row(ui, "目录结构", "年 / 年月日（优先用拍摄日期）", TEXT());
            info_row(ui, "处理线程", &threads.to_string(), TEXT());
            info_row(
                ui,
                "清理前缀",
                if self.clean { "开启" } else { "关闭" },
                TEXT(),
            );

            ui.add_space(20.0);
            ui.horizontal(|ui| {
                if widgets::primary_button_sized(
                    ui,
                    "确认开始",
                    Vec2::new(148.0, 42.0),
                    true,
                )
                .clicked()
                {
                    start = true;
                }
                ui.add_space(4.0);
                if widgets::ghost_btn(ui, "取消").clicked() {
                    close = true;
                }
            });
        });

        if resp.should_close() && !start {
            close = true;
        }
        if start {
            // 先把待执行任务取出来再启动，避免 confirm 被提前清空导致空跑。
            if let Some(pending) = self.confirm.take() {
                self.begin_job(ctx, pending);
            }
        } else if close {
            self.confirm = None;
        }
    }

    fn handle_drops(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if let Some(first) = dropped.first() {
            let dir = if first.is_dir() {
                Some(first.clone())
            } else {
                first.parent().map(|p| p.to_path_buf())
            };
            if let Some(dir) = dir {
                if dir.is_dir() {
                    self.set_source(dir);
                }
            }
        }
    }
}

impl eframe::App for PhotoArchiverApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = BG();
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_runtime_fit(ctx);
        self.poll(ctx);
        self.handle_drops(ctx);
        self.ensure_scan(ctx);

        egui::TopBottomPanel::top("header")
            .frame(
                egui::Frame::new()
                    .fill(PANEL())
                    .inner_margin(Margin {
                        left: 18,
                        right: 18,
                        top: 12,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| self.header(ui));

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG()).inner_margin(Margin {
                left: 16,
                right: 16,
                top: 12,
                bottom: 14,
            }))
            .show(ctx, |ui| {
                // 窄屏时侧栏跟着收窄，保证右侧预览表还有可读宽度。
                let full_w = ui.available_width();
                let side_w = (full_w * 0.365).clamp(336.0, 422.0);
                egui::SidePanel::left("settings")
                    .resizable(false)
                    .exact_width(side_w)
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::TRANSPARENT)
                            .inner_margin(Margin {
                                left: 0,
                                right: 14,
                                top: 0,
                                bottom: 0,
                            }),
                    )
                    .show_inside(ui, |ui| {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                // 窗口够高时按「设置 → 任务」排；变矮时把任务卡提到最前，
                                // 保证「开始归档」不用滚动就能点到。
                                let short = ui.available_height() < 640.0;
                                if short {
                                    self.task_card(ui, ctx);
                                    ui.add_space(2.0);
                                }
                                self.settings_cards(ui);
                                if !short {
                                    self.task_card(ui, ctx);
                                }
                            });
                    });

                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
                    .show_inside(ui, |ui| {
                        // 矮屏时日志区自己收一点，别把预览表挤没。
                        let avail_h = ui.available_height();
                        let log_h = (avail_h * 0.29).clamp(116.0, 232.0);
                        let log_min = (avail_h * 0.18).clamp(78.0, 132.0);
                        egui::TopBottomPanel::bottom("logpanel")
                            .resizable(true)
                            .default_height(log_h)
                            .min_height(log_min)
                            .frame(
                                egui::Frame::new()
                                    .fill(Color32::TRANSPARENT)
                                    .inner_margin(Margin {
                                        left: 0,
                                        right: 0,
                                        top: 12,
                                        bottom: 0,
                                    }),
                            )
                            .show_inside(ui, |ui| self.log_pane(ui, ctx));

                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().fill(Color32::TRANSPARENT))
                            .show_inside(ui, |ui| self.preview_pane(ui));
                    });
            });

        self.confirm_dialog(ctx);
        self.theme_panel(ctx);

        if self.job_rx.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

// ---------------------------------------------------------------- 子视图

/// 皮肤小样：左边主色/补色两条色标，右边名字与色相提示。
fn theme_swatch(ui: &mut Ui, idx: usize, selected: bool) -> egui::Response {
    let pal = &theme::PALETTES[idx];
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(124.0, 56.0), Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();

    painter.rect_filled(rect, CornerRadius::same(10), pal.card);
    let border = if selected {
        pal.accent
    } else if hovered {
        pal.accent.gamma_multiply(0.55)
    } else {
        pal.stroke
    };
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(if selected { 2.0 } else { 1.0_f32 }, border),
        StrokeKind::Inside,
    );

    let top = Rect::from_min_size(rect.min + Vec2::new(9.0, 10.0), Vec2::new(5.0, 17.0));
    painter.rect_filled(top, CornerRadius::same(2), pal.accent);
    let bottom = Rect::from_min_size(top.min + Vec2::new(0.0, 21.0), Vec2::new(5.0, 15.0));
    painter.rect_filled(bottom, CornerRadius::same(2), pal.accent2);

    painter.text(
        rect.min + Vec2::new(22.0, 10.0),
        Align2::LEFT_TOP,
        pal.name,
        body_font(12.5),
        pal.text,
    );
    painter.text(
        rect.min + Vec2::new(22.0, 31.0),
        Align2::LEFT_TOP,
        format!("{} · {}", pal.kind, pal.hint),
        body_font(9.5),
        pal.text_mute,
    );

    if selected {
        painter.circle_filled(rect.max - Vec2::new(12.0, 12.0), 3.2, pal.accent);
    }

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

fn info_row(ui: &mut Ui, key: &str, value: &str, color: Color32) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            Vec2::new(74.0, 20.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new(key).size(11.5).color(TEXT_MUTE()));
            },
        );
        ui.label(RichText::new(value).size(12.0).color(color));
    });
    ui.add_space(6.0);
}

fn log_color(kind: LogKind) -> Color32 {
    match kind {
        LogKind::Head => TEXT(),
        LogKind::Ok => OK(),
        LogKind::Renamed => INFO(),
        LogKind::Err => ERR(),
        LogKind::Warn => WARN(),
        LogKind::Info => TEXT_DIM(),
        LogKind::Muted => TEXT_MUTE(),
    }
}

fn log_rows(ui: &mut Ui, log: &[LogLine], size: Vec2) {
    ui.spacing_mut().item_spacing.y = 0.0;
    let row_h = 19.0;
    let width = size.x;

    if log.is_empty() {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 52.0), Sense::hover());
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            "暂无日志 · 开始归档后会在这里逐条显示",
            body_font(12.0),
            TEXT_MUTE(),
        );
        return;
    }

    ScrollArea::vertical()
        .stick_to_bottom(true)
        .auto_shrink([false, false])
        .max_height(size.y)
        .show_rows(ui, row_h, log.len(), |ui, range| {
            for i in range {
                let line = &log[i];
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::hover());
                let painter = ui.painter();
                let color = log_color(line.kind);

                painter.text(
                    egui::pos2(rect.left(), rect.center().y),
                    Align2::LEFT_CENTER,
                    &line.time,
                    mono_font(10.5),
                    TEXT_MUTE(),
                );
                painter.circle_filled(
                    egui::pos2(rect.left() + 62.0, rect.center().y),
                    2.0,
                    color,
                );

                let font = mono_font(12.0);
                let text = widgets::fit_text(ui, &line.text, &font, width - 74.0);
                painter.text(
                    egui::pos2(rect.left() + 72.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    font,
                    color,
                );
            }
        });
}

fn preview_table(ui: &mut Ui, files: &[FileEntry], size: Vec2, loading: bool) {
    let width = size.x;
    let col_time = 126.0;
    let col_size = 78.0;
    let name_w = (width - col_time - col_size - 12.0).max(60.0);

    // 表头
    let (hrect, _) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::hover());
    {
        let painter = ui.painter();
        let font = body_font(11.0);
        let y = hrect.center().y;
        painter.text(
            egui::pos2(hrect.left(), y),
            Align2::LEFT_CENTER,
            "文件名",
            font.clone(),
            TEXT_MUTE(),
        );
        painter.text(
            egui::pos2(hrect.left() + name_w + 8.0, y),
            Align2::LEFT_CENTER,
            "拍摄日期",
            font.clone(),
            TEXT_MUTE(),
        );
        painter.text(
            egui::pos2(hrect.right(), y),
            Align2::RIGHT_CENTER,
            "大小",
            font,
            TEXT_MUTE(),
        );
        painter.line_segment(
            [
                egui::pos2(hrect.left(), hrect.bottom()),
                egui::pos2(hrect.right(), hrect.bottom()),
            ],
            Stroke::new(1.0_f32, STROKE()),
        );
    }
    ui.add_space(4.0);

    if files.is_empty() {
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(width, (size.y - 40.0).max(40.0)),
            Sense::hover(),
        );
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            if loading {
                "正在读取目录…"
            } else {
                "这里会显示源目录中的图片文件（可拖入文件夹）"
            },
            body_font(12.5),
            TEXT_MUTE(),
        );
        return;
    }

    ui.spacing_mut().item_spacing.y = 0.0;
    let row_h = 25.0;
    let body_h = (size.y - 34.0).max(60.0);

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(body_h)
        .show_rows(ui, row_h, files.len(), |ui, range| {
            for i in range {
                let entry = &files[i];
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, row_h), Sense::click());
                let painter = ui.painter();

                if resp.hovered() {
                    painter.rect_filled(rect, CornerRadius::same(4), CARD_ALT());
                } else if i % 2 == 1 {
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(0),
                        STRIPE(),
                    );
                }

                let font = mono_font(11.5);
                let name = widgets::fit_text(ui, &entry.name, &font, name_w - 6.0);
                painter.text(
                    egui::pos2(rect.left() + 2.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    name,
                    font,
                    TEXT_DIM(),
                );
                // 有 EXIF 用拍摄时间，没有则退回修改时间（用更浅的颜色提示是回退值）。
                let shown_date = entry.date_at().format("%Y-%m-%d %H:%M").to_string();
                painter.text(
                    egui::pos2(rect.left() + name_w + 8.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    shown_date,
                    mono_font(11.0),
                    if entry.has_capture() {
                        TEXT_MUTE()
                    } else {
                        TEXT_MUTE().gamma_multiply(0.72)
                    },
                );
                painter.text(
                    egui::pos2(rect.right() - 2.0, rect.center().y),
                    Align2::RIGHT_CENTER,
                    core::human_size(entry.size),
                    mono_font(11.0),
                    TEXT_MUTE(),
                );

                if resp.double_clicked() {
                    reveal_in_explorer(&entry.path);
                }
                let tip = if entry.has_capture() {
                    format!(
                        "{}\n拍摄：{}\n修改：{}",
                        entry.path.display(),
                        entry.date_at().format("%Y-%m-%d %H:%M:%S"),
                        entry.modified_at().format("%Y-%m-%d %H:%M:%S"),
                    )
                } else {
                    format!(
                        "{}\n无拍摄信息，用修改日期：{}",
                        entry.path.display(),
                        entry.modified_at().format("%Y-%m-%d %H:%M:%S"),
                    )
                };
                resp.on_hover_text(tip);
            }
        });
}

// ---------------------------------------------------------------- 环境工具

fn recommended_threads() -> usize {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    (cores * 2).clamp(2, 32)
}

fn default_source_dir() -> PathBuf {
    // macOS：默认源目录就是「.app 自己所在的文件夹」——用户把 app 拖到照片文件夹里，
    // 打开就能直接归档，不用再手选一次路径。
    #[cfg(target_os = "macos")]
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = dir_containing_app(&exe) {
            return dir;
        }
        // 不是从 .app 里跑起来的（比如 cargo run），退回可执行文件所在目录。
        if let Some(dir) = exe.parent() {
            return dir.to_path_buf();
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let lower = dir.to_string_lossy().to_ascii_lowercase();
            if lower.ends_with("\\target\\release") || lower.ends_with("\\target\\debug") {
                if let Ok(cwd) = std::env::current_dir() {
                    return cwd;
                }
            }
            return dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// 从可执行文件路径往上找 `xxx.app` 包，返回该包所在的文件夹（即 app 被拖到的位置）。
///
/// 例：`/Users/me/照片/照片智能归档.app/Contents/MacOS/photo-organizer`
///  → `/Users/me/照片`
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn dir_containing_app(exe: &Path) -> Option<PathBuf> {
    let mut cur = Some(exe);
    while let Some(p) = cur {
        let is_bundle = p
            .extension()
            .map(|e| e.eq_ignore_ascii_case("app"))
            .unwrap_or(false);
        if is_bundle {
            return p.parent().map(|d| d.to_path_buf());
        }
        cur = p.parent();
    }
    None
}

fn reveal_in_explorer(path: &Path) {
    if path.as_os_str().is_empty() {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("explorer.exe");
        if path.is_dir() {
            cmd.arg(path);
        } else {
            cmd.arg(format!("/select,{}", path.display()));
        }
        let _ = cmd.spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let p = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().map(|p| p.to_path_buf()).unwrap_or_default()
        };
        let _ = std::process::Command::new("xdg-open").arg(p).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_bundle_dir_is_the_folder_holding_the_app() {
        let exe = Path::new("/Users/me/照片/照片智能归档.app/Contents/MacOS/photo-organizer");
        assert_eq!(
            dir_containing_app(exe),
            Some(PathBuf::from("/Users/me/照片"))
        );
    }

    #[test]
    fn bundle_at_volume_root_still_resolves() {
        let exe = Path::new("/照片智能归档.app/Contents/MacOS/photo-organizer");
        assert_eq!(dir_containing_app(exe), Some(PathBuf::from("/")));
    }

    #[test]
    fn plain_binary_outside_a_bundle_has_no_app_folder() {
        let exe = Path::new("/Users/me/photo-organizer-rs/target/release/photo-organizer");
        assert_eq!(dir_containing_app(exe), None);
    }

    #[test]
    fn name_ending_with_app_but_not_a_bundle_is_ignored() {
        // 目录名里带 app 但扩展名不是 .app（例如 "myapp"）不能被误判
        let exe = Path::new("/Users/me/myapp/Contents/MacOS/photo-organizer");
        assert_eq!(dir_containing_app(exe), None);
    }
}
