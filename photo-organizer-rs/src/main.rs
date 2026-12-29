//! 照片智能归档 —— Rust / egui 原生实现
//! 功能对齐原 Python 脚本：按文件修改日期整理到 `年/年月日` 目录，
//! 支持移动 / 复制、多线程、清理文件名前缀 `_`、同名自动编号。

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod core;
mod screen;
mod theme;
mod widgets;

use egui::ViewportBuilder;

/// 64×64 应用图标（RGBA，由 icon/photo.png 生成）。
const APP_ICON: &[u8] = include_bytes!("app_icon.rgba");

fn main() -> eframe::Result<()> {
    let icon = std::sync::Arc::new(egui::IconData {
        rgba: APP_ICON.to_vec(),
        width: 64,
        height: 64,
    });

    // 按当前显示器工作区 + 系统缩放推一个能完整放下的尺寸（小屏/高 DPI 自动收缩）。
    let (size, min) = screen::window_metrics();

    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size(min)
            .with_icon(icon)
            .with_title("照片智能归档"),
        ..Default::default()
    };

    eframe::run_native(
        "照片智能归档",
        options,
        Box::new(|cc| Ok(Box::new(app::PhotoArchiverApp::new(cc)))),
    )
}
