//! 自绘控件：卡片、主按钮、分段控件、开关、进度条、标签胶囊等。

use egui::{
    Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Margin, Rect,
    Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::*;

/// 内容自适应高度的卡片。
pub fn card<R>(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    let frame = egui::Frame::new()
        .fill(CARD())
        .corner_radius(CornerRadius::same(14))
        .stroke(Stroke::new(1.0_f32, STROKE()))
        .inner_margin(Margin::symmetric(16, 11));

    let inner = frame
        .show(ui, |ui| {
            ui.set_width((width - 32.0).max(80.0));
            ui.horizontal(|ui| {
                // 标题前的第二色短条：让每套皮肤的第二个色相始终在场。
                let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 11.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar, CornerRadius::same(2), ACCENT2());
                ui.add_space(1.0);
                ui.label(
                    RichText::new(title)
                        .size(11.5)
                        .color(TEXT_MUTE())
                        .strong(),
                );
            });
            ui.add_space(8.0);
            body(ui)
        })
        .inner;

    ui.add_space(10.0);
    inner
}

/// 撑满剩余空间的卡片（右侧预览 / 日志区）。
pub fn filled_card(
    ui: &mut Ui,
    title: &str,
    subtitle: &str,
    header_right: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui, Vec2),
) {
    let size = ui.available_size();
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(14), CARD());
    painter.rect_stroke(
        rect,
        CornerRadius::same(14),
        Stroke::new(1.0_f32, STROKE()),
        StrokeKind::Inside,
    );

    let inner = rect.shrink2(Vec2::new(16.0, 13.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );

    child.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .size(13.0)
                .color(TEXT())
                .family(bold()),
        );
        if !subtitle.is_empty() {
            ui.add_space(2.0);
            ui.label(RichText::new(subtitle).size(11.5).color(TEXT_MUTE()));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), header_right);
    });
    let content = child.available_rect_before_wrap();
    body(&mut child, content.size());
}

/// 分隔线。
pub fn hr(ui: &mut Ui) {
    ui.add_space(8.0);
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::ZERO, STROKE());
    ui.add_space(8.0);
}

/// 小号胶囊标签。
pub fn chip(ui: &mut Ui, text: &str, color: Color32) {
    let font = body_font(11.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color);
    let pad = Vec2::new(9.0, 4.0);
    let size = galley.size() + pad * 2.0;
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same((size.y * 0.5) as u8),
        color.gamma_multiply(0.14),
    );
    painter.text(rect.min + pad, Align2::LEFT_TOP, text, font, color);
}

/// 状态小圆点。
pub fn dot(ui: &mut Ui, color: Color32, radius: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(radius * 2.0 + 2.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), radius, color);
}

/// 纯文字链接式按钮（用于「浏览…」「打开」「清空」）。
pub fn link_btn(ui: &mut Ui, text: &str) -> Response {
    link_btn_colored(ui, text, ACCENT())
}

pub fn link_btn_colored(ui: &mut Ui, text: &str, base: Color32) -> Response {
    let font = body_font(12.0);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), base);
    let size = galley.size() + Vec2::new(10.0, 6.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hover_color = if base == ACCENT() { ACCENT_HOVER() } else { TEXT() };
    let color = if resp.hovered() { hover_color } else { base };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// 带描边的次要按钮。
pub fn ghost_btn(ui: &mut Ui, text: &str) -> Response {
    let font = body_font(12.5);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font.clone(), TEXT());
    let size = galley.size() + Vec2::new(24.0, 14.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hovered = resp.hovered();
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(9),
        if hovered { CARD_ALT() } else { INPUT() },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0_f32, if hovered { STROKE() } else { STROKE() }),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        font,
        if hovered { TEXT() } else { TEXT_DIM() },
    );
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// 主行动按钮。
pub fn primary_button(ui: &mut Ui, label: &str, enabled: bool) -> Response {
    let size = Vec2::new(ui.available_width(), 48.0);
    primary_button_sized(ui, label, size, enabled)
}

pub fn primary_button_sized(ui: &mut Ui, label: &str, size: Vec2, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, resp) = ui.allocate_exact_size(size, sense);
    let resp = resp.on_hover_cursor(if enabled {
        CursorIcon::PointingHand
    } else {
        CursorIcon::NotAllowed
    });
    let hovered = enabled && resp.hovered();
    let fill = if !enabled {
        BTN_DISABLED()
    } else if hovered {
        ACCENT_HOVER()
    } else {
        ACCENT()
    };

    let painter = ui.painter();
    if enabled {
        // 按钮外发光
        painter.rect_filled(
            rect.translate(Vec2::new(0.0, 5.0)).shrink(3.0),
            CornerRadius::same(14),
            ACCENT().gamma_multiply(0.22),
        );
    }
    painter.rect_filled(rect, CornerRadius::same(12), fill);
    painter.rect_stroke(
        rect.shrink(1.0),
        CornerRadius::same(11),
        Stroke::new(
            1.0_f32,
            Color32::from_white_alpha(if hovered { 34 } else { 18 }),
        ),
        StrokeKind::Inside,
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::new(15.5, bold()),
        if enabled { Color32::WHITE } else { TEXT_MUTE() },
    );
    resp
}

/// 二选一分段控件，返回用户点击的索引。
pub fn segmented(ui: &mut Ui, salt: &str, labels: &[&str], selected: usize) -> Option<usize> {
    let height = 36.0;
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        Sense::click(),
    );
    let n = labels.len().max(1);
    let seg_w = rect.width() / n as f32;

    let t = ui
        .ctx()
        .animate_value_with_time(egui::Id::new(("seg", salt)), selected as f32, 0.16);

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), TRACK());
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, STROKE()),
        StrokeKind::Inside,
    );

    let pill = Rect::from_min_size(
        egui::pos2(rect.left() + seg_w * t + 3.0, rect.top() + 3.0),
        Vec2::new(seg_w - 6.0, rect.height() - 6.0),
    );
    painter.rect_filled(pill, CornerRadius::same(8), ACCENT().gamma_multiply(0.9));

    for (i, label) in labels.iter().enumerate() {
        let center = egui::pos2(rect.left() + seg_w * (i as f32 + 0.5), rect.center().y);
        let color = if i == selected {
            Color32::WHITE
        } else if resp.hovered() {
            TEXT()
        } else {
            TEXT_DIM()
        };
        painter.text(
            center,
            Align2::CENTER_CENTER,
            *label,
            FontId::new(13.5, bold()),
            color,
        );
    }

    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let idx = (((pos.x - rect.left()) / seg_w) as usize).min(n - 1);
            return Some(idx);
        }
    }
    None
}

/// 开关（返回的 Response 在切换时 `changed()` 为真）。
pub fn toggle(ui: &mut Ui, salt: &str, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(44.0, 24.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui
        .ctx()
        .animate_bool_with_time(egui::Id::new(("toggle", salt)), *on, 0.15);

    let painter = ui.painter();
    let track = if *on {
        ACCENT().gamma_multiply(0.92)
    } else {
        TRACK_OFF()
    };
    painter.rect_filled(rect, CornerRadius::same(12), track);

    let r = 9.5;
    let x = egui::lerp(
        (rect.left() + r + 2.5)..=(rect.right() - r - 2.5),
        t,
    );
    painter.circle_filled(egui::pos2(x, rect.center().y), r, Color32::WHITE);

    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// 进度条。
pub fn progress(ui: &mut Ui, frac: f32, height: f32) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height),
        Sense::hover(),
    );
    let painter = ui.painter();
    let radius = CornerRadius::same((height * 0.5) as u8);
    painter.rect_filled(rect, radius, TRACK());

    let frac = frac.clamp(0.0, 1.0);
    if frac > 0.0 {
        let w = (rect.width() * frac).max(height);
        let fill = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
        painter.rect_filled(fill, radius, ACCENT());
        let head = Rect::from_min_size(
            egui::pos2(fill.right() - height * 0.5, rect.top()),
            Vec2::new(height * 0.5, rect.height()),
        );
        painter.rect_filled(head, radius, ACCENT_HOVER());
    }
}

/// 按最大宽度截断文字（超出部分用省略号）。
pub fn fit_text(ui: &Ui, text: &str, font: &FontId, max_width: f32) -> String {
    let layout = |s: &str| -> f32 {
        ui.fonts(|f| {
            f.layout_no_wrap(s.to_owned(), font.clone(), TEXT())
                .size()
                .x
        })
    };
    if layout(text) <= max_width {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut lo = 0usize;
    let mut hi = chars.len();
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        let mut probe: String = chars[..mid].iter().collect();
        probe.push('…');
        if layout(&probe) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let mut out: String = chars[..lo].iter().collect();
    out.push('…');
    out
}

/// 提示条（错误 / 警告）。
pub fn notice(ui: &mut Ui, text: &str, color: Color32) {
    let font = body_font(12.0);
    let width = ui.available_width();
    let galley = ui.painter().layout(
        text.to_owned(),
        font.clone(),
        color,
        width - 20.0,
    );
    let size = Vec2::new(width, galley.size().y + 14.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), color.gamma_multiply(0.12));
    painter.text(
        rect.min + Vec2::new(10.0, 7.0),
        Align2::LEFT_TOP,
        text,
        font,
        color,
    );
}
