//! 视觉主题：多套浅色皮肤，分「邻近色」与「互补色」两组。
//!
//! 所有颜色都通过 `p()` 读取当前皮肤，所以改皮肤立即生效、无需重启。
//! 皮肤索引会存到 `%APPDATA%\PhotoOrganizer\theme.txt`，下次启动自动恢复。

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use egui::{
    style::{Selection, WidgetVisuals},
    Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Visuals,
};

/// 一套皮肤：中性色 + 主色 + 补色（或邻近的第二色）+ 状态色。
pub struct Palette {
    /// 面板里显示的名字。
    pub name: &'static str,
    /// 「邻近色」/「互补色」。
    pub kind: &'static str,
    /// 两个色相的小提示，例如「蓝 · 橙」。
    pub hint: &'static str,

    // 背景与容器
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub input: Color32,
    pub stripe: Color32,
    pub track: Color32,
    pub track_off: Color32,
    pub btn_disabled: Color32,
    pub stroke: Color32,

    // 文字
    pub text: Color32,
    pub text_dim: Color32,
    pub text_mute: Color32,

    // 主色 / 第二色
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent2: Color32,

    // 状态
    pub ok: Color32,
    pub warn: Color32,
    pub err: Color32,
    pub info: Color32,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

/// 全部皮肤。前 3 套是邻近色，后 3 套是互补色。
pub static PALETTES: &[Palette] = &[
    // ---------------------------------------------------------------- 邻近色
    Palette {
        name: "蓝灰",
        kind: "邻近色",
        hint: "蓝 · 青",
        bg: rgb(0xEEF3F9),
        panel: rgb(0xFCFDFF),
        card: rgb(0xFFFFFF),
        card_alt: rgb(0xE9F0F8),
        input: rgb(0xF4F8FC),
        stripe: rgb(0xF7FAFE),
        track: rgb(0xE3EBF5),
        track_off: rgb(0xC5D2E2),
        btn_disabled: rgb(0xDDE5EF),
        stroke: rgb(0xD7E1ED),
        text: rgb(0x1E2835),
        text_dim: rgb(0x4F5E72),
        text_mute: rgb(0x8796A9),
        accent: rgb(0x2F6FEB),
        accent_hover: rgb(0x4A85F5),
        accent2: rgb(0x17A3B8),
        ok: rgb(0x148F5C),
        warn: rgb(0xB4720E),
        err: rgb(0xC44848),
        info: rgb(0x2F6FEB),
    },
    Palette {
        name: "雾青",
        kind: "邻近色",
        hint: "青 · 绿",
        bg: rgb(0xEAF3F1),
        panel: rgb(0xFBFEFD),
        card: rgb(0xFFFFFF),
        card_alt: rgb(0xE3EFEB),
        input: rgb(0xF2F8F6),
        stripe: rgb(0xF6FBFA),
        track: rgb(0xDCE9E5),
        track_off: rgb(0xC0CFCA),
        btn_disabled: rgb(0xD6E2DE),
        stroke: rgb(0xCFDFD9),
        text: rgb(0x172A26),
        text_dim: rgb(0x45605A),
        text_mute: rgb(0x7D9590),
        accent: rgb(0x0E7C86),
        accent_hover: rgb(0x15939E),
        accent2: rgb(0x2E9E63),
        ok: rgb(0x1F8A57),
        warn: rgb(0xA97213),
        err: rgb(0xBF4A48),
        info: rgb(0x0E7C86),
    },
    Palette {
        name: "藕紫",
        kind: "邻近色",
        hint: "紫 · 藕",
        bg: rgb(0xF2F0F9),
        panel: rgb(0xFDFCFF),
        card: rgb(0xFFFFFF),
        card_alt: rgb(0xEAE6F4),
        input: rgb(0xF6F4FC),
        stripe: rgb(0xF9F7FE),
        track: rgb(0xE4DEF1),
        track_off: rgb(0xC9BFE0),
        btn_disabled: rgb(0xDDD6EB),
        stroke: rgb(0xDAD2EA),
        text: rgb(0x221E33),
        text_dim: rgb(0x544C6E),
        text_mute: rgb(0x8B85A3),
        accent: rgb(0x6C4FD1),
        accent_hover: rgb(0x8168E0),
        accent2: rgb(0xA86BC9),
        ok: rgb(0x21835A),
        warn: rgb(0xAD7614),
        err: rgb(0xC14C54),
        info: rgb(0x6C4FD1),
    },
    // ---------------------------------------------------------------- 互补色
    Palette {
        name: "蓝橙",
        kind: "互补色",
        hint: "蓝 · 橙",
        bg: rgb(0xF3F2EF),
        panel: rgb(0xFEFDFB),
        card: rgb(0xFFFFFF),
        card_alt: rgb(0xECE9E3),
        input: rgb(0xF8F6F2),
        stripe: rgb(0xFBF9F6),
        track: rgb(0xEBE6DF),
        track_off: rgb(0xD2CBC0),
        btn_disabled: rgb(0xE5DFD5),
        stroke: rgb(0xE0D9CE),
        text: rgb(0x211D18),
        text_dim: rgb(0x514A40),
        text_mute: rgb(0x8C8478),
        accent: rgb(0x2C64D6),
        accent_hover: rgb(0x4478E4),
        accent2: rgb(0xE0791F),
        ok: rgb(0x178A5A),
        warn: rgb(0xB06E12),
        err: rgb(0xC04848),
        info: rgb(0x2C64D6),
    },
    Palette {
        name: "紫金",
        kind: "互补色",
        hint: "紫 · 金",
        bg: rgb(0xF5F1E7),
        panel: rgb(0xFEFCF7),
        card: rgb(0xFFFFFF),
        card_alt: rgb(0xEFE8DA),
        input: rgb(0xFAF5EC),
        stripe: rgb(0xFCF9F2),
        track: rgb(0xEDE5D6),
        track_off: rgb(0xD6C9B4),
        btn_disabled: rgb(0xE8DFCE),
        stroke: rgb(0xE3D8C4),
        text: rgb(0x241F16),
        text_dim: rgb(0x544A38),
        text_mute: rgb(0x8E8370),
        accent: rgb(0x4B3AAE),
        accent_hover: rgb(0x5F4CC4),
        accent2: rgb(0xC09520),
        ok: rgb(0x1F8558),
        warn: rgb(0xA8710F),
        err: rgb(0xC0464A),
        info: rgb(0x4B3AAE),
    },
    Palette {
        name: "松绿",
        kind: "互补色",
        hint: "绿 · 紫",
        bg: rgb(0xEFF3EA),
        panel: rgb(0xFCFEFA),
        card: rgb(0xFFFFFF),
        card_alt: rgb(0xE6EEDA),
        input: rgb(0xF4F8EE),
        stripe: rgb(0xF8FBF3),
        track: rgb(0xDFE8D5),
        track_off: rgb(0xC6D2B8),
        btn_disabled: rgb(0xDAE4CE),
        stroke: rgb(0xD7E0C9),
        text: rgb(0x1C2618),
        text_dim: rgb(0x47543E),
        text_mute: rgb(0x7F8C73),
        accent: rgb(0x2E7D5B),
        accent_hover: rgb(0x3E8F6B),
        accent2: rgb(0x7A5AD1),
        ok: rgb(0x1E8552),
        warn: rgb(0xA97213),
        err: rgb(0xBE4A48),
        info: rgb(0x2E7D5B),
    },
];

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// 当前皮肤索引。
pub fn index() -> usize {
    CURRENT.load(Ordering::Relaxed).min(PALETTES.len() - 1)
}

/// 切换皮肤（只改状态，界面在下一帧自动按新色重绘）。
pub fn set_index(i: usize) {
    CURRENT.store(i.min(PALETTES.len() - 1), Ordering::Relaxed);
}

/// 当前皮肤。
pub fn p() -> &'static Palette {
    &PALETTES[index()]
}

/// 根据当前皮肤刷新 egui 内置控件的样式（输入框、下拉、提示框等）。
pub fn apply(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = visuals();
    ctx.set_style(style);
    ctx.request_repaint();
}

// 颜色访问器：名字保持大写，调用处直接写 `ACCENT()`，与旧常量写法只差一对括号。
macro_rules! color_accessors {
    ($($fn_name:ident => $field:ident),* $(,)?) => {
        $(
            #[allow(non_snake_case)]
            #[inline]
            pub fn $fn_name() -> Color32 {
                p().$field
            }
        )*
    };
}

color_accessors! {
    BG => bg,
    PANEL => panel,
    CARD => card,
    CARD_ALT => card_alt,
    INPUT => input,
    STRIPE => stripe,
    TRACK => track,
    TRACK_OFF => track_off,
    BTN_DISABLED => btn_disabled,
    STROKE => stroke,
    TEXT => text,
    TEXT_DIM => text_dim,
    TEXT_MUTE => text_mute,
    ACCENT => accent,
    ACCENT_HOVER => accent_hover,
    ACCENT2 => accent2,
    OK => ok,
    WARN => warn,
    ERR => err,
    INFO => info,
}

/// 线性混色（用于从皮肤推出控件状态色）。
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// 加粗字族（加载到粗体字体时生效，否则回退到常规字族）。
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn body_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn mono_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// 加载系统字体并应用整体样式。
pub fn setup(ctx: &egui::Context) {
    ctx.set_fonts(fonts());

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals();
    style.animation_time = 0.16;
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    style.spacing.button_padding = egui::vec2(10.0, 6.0);
    style.spacing.interact_size.y = 26.0;
    style.text_styles = [
        (TextStyle::Heading, FontId::new(20.0, bold())),
        (TextStyle::Body, body_font(14.0)),
        (TextStyle::Button, body_font(14.0)),
        (TextStyle::Small, body_font(12.0)),
        (TextStyle::Monospace, mono_font(12.5)),
    ]
    .into();
    ctx.set_style(style);
}

fn visuals() -> Visuals {
    let pal = p();
    let mut v = Visuals::light();
    v.override_text_color = Some(pal.text);
    v.panel_fill = pal.bg;
    v.window_fill = pal.card;
    v.faint_bg_color = pal.stripe;
    v.extreme_bg_color = pal.input;
    v.window_stroke = Stroke::new(1.0_f32, pal.stroke);
    v.hyperlink_color = pal.accent;
    v.selection = Selection {
        bg_fill: pal.accent.gamma_multiply(0.28),
        stroke: Stroke::new(1.0_f32, pal.accent),
    };
    v.window_corner_radius = CornerRadius::same(14);
    v.menu_corner_radius = CornerRadius::same(10);

    let w = &mut v.widgets;
    let radius = CornerRadius::same(8);

    w.noninteractive = WidgetVisuals {
        bg_fill: pal.card,
        weak_bg_fill: pal.card,
        bg_stroke: Stroke::new(1.0_f32, pal.stroke),
        corner_radius: radius,
        fg_stroke: Stroke::new(1.0_f32, pal.text_dim),
        expansion: 0.0,
    };
    w.inactive = WidgetVisuals {
        bg_fill: mix(pal.bg, pal.accent, 0.10),
        weak_bg_fill: mix(pal.bg, pal.accent, 0.10),
        bg_stroke: Stroke::new(1.0_f32, pal.stroke),
        corner_radius: radius,
        fg_stroke: Stroke::new(1.0_f32, pal.text),
        expansion: 0.0,
    };
    w.hovered = WidgetVisuals {
        bg_fill: mix(pal.bg, pal.accent, 0.18),
        weak_bg_fill: mix(pal.bg, pal.accent, 0.18),
        bg_stroke: Stroke::new(1.0_f32, mix(pal.stroke, pal.accent, 0.35)),
        corner_radius: radius,
        fg_stroke: Stroke::new(1.5_f32, pal.text),
        expansion: 0.0,
    };
    w.active = WidgetVisuals {
        bg_fill: pal.accent,
        weak_bg_fill: pal.accent,
        bg_stroke: Stroke::new(1.0_f32, pal.accent_hover),
        corner_radius: radius,
        fg_stroke: Stroke::new(1.5_f32, Color32::WHITE),
        expansion: 0.0,
    };
    w.open = w.hovered;

    v
}

// ---------------------------------------------------------------- 皮肤记忆

fn config_dir() -> Option<std::path::PathBuf> {
    // macOS 走系统惯例的 Application Support，别把配置塞进 ~/.config
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return Some(
            std::path::PathBuf::from(home)
                .join("Library/Application Support")
                .join("PhotoOrganizer"),
        );
    }

    let base = std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("XDG_CONFIG_HOME"))
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| std::ffi::OsString::from(std::path::PathBuf::from(h).join(".config")))
        })?;
    Some(std::path::PathBuf::from(base).join("PhotoOrganizer"))
}

fn config_file() -> Option<std::path::PathBuf> {
    config_dir().map(|d| d.join("theme.txt"))
}

/// 读取上次用的皮肤，读不到就保持默认。
pub fn load_saved() {
    let Some(path) = config_file() else { return };
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    if let Ok(i) = text.trim().parse::<usize>() {
        set_index(i);
    }
}

/// 记住当前皮肤（失败不打扰用户）。
pub fn save() {
    let Some(path) = config_file() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, index().to_string());
}

fn fonts() -> FontDefinitions {
    let mut def = FontDefinitions::default();

    let sans_candidates = [
        ("C:/Windows/Fonts/msyh.ttc", 0),
        ("C:/Windows/Fonts/Deng.ttf", 0),
        ("C:/Windows/Fonts/simhei.ttf", 0),
        ("C:/Windows/Fonts/msyh.ttf", 0),
        ("/System/Library/Fonts/PingFang.ttc", 0),
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
        ("/System/Library/Fonts/STHeiti Light.ttc", 0),
        ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ];
    let bold_candidates = [
        ("C:/Windows/Fonts/msyhbd.ttc", 0),
        ("C:/Windows/Fonts/Dengb.ttf", 0),
        ("C:/Windows/Fonts/msyhbd.ttf", 0),
        // Hiragino Sans GB.ttc 里 index 1 是 W6（粗），index 0 是 W3
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", 1),
        ("/System/Library/Fonts/PingFang.ttc", 0),
    ];

    let sans = load_usable(&sans_candidates);
    let bold = load_usable(&bold_candidates);

    if let Some(pick) = &sans {
        def.font_data.insert("cjk".to_owned(), Arc::new(font_data(pick)));
        if let Some(family) = def.families.get_mut(&FontFamily::Proportional) {
            family.insert(0, "cjk".to_owned());
        }
        if let Some(family) = def.families.get_mut(&FontFamily::Monospace) {
            family.push("cjk".to_owned());
        }
    }

    let proportional = def
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let mut bold_family_list: Vec<String> = Vec::new();
    if let Some(pick) = bold {
        def.font_data
            .insert("cjk-bold".to_owned(), Arc::new(font_data(&pick)));
        bold_family_list.push("cjk-bold".to_owned());
    }
    bold_family_list.extend(proportional);
    def.families
        .insert(FontFamily::Name("bold".into()), bold_family_list);

    def
}

/// 一份可用的字体：原始字节 + 在字体集合（.ttc）里的序号。
struct FontPick {
    bytes: Vec<u8>,
    index: u32,
}

fn font_data(pick: &FontPick) -> FontData {
    FontData {
        font: std::borrow::Cow::Owned(pick.bytes.clone()),
        index: pick.index,
        tweak: Default::default(),
    }
}

/// 读取字体并校验能否被解析（ttc/ttf 都能验证，坏数据直接跳过）。
fn load_usable(paths: &[(&str, u32)]) -> Option<FontPick> {
    for (path, index) in paths {
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if ab_glyph::FontVec::try_from_vec_and_index(bytes.clone(), *index).is_ok() {
            return Some(FontPick {
                bytes,
                index: *index,
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_palette_is_light_and_readable() {
        for pal in PALETTES {
            let lum = |c: Color32| 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
            // 浅色底：背景亮度足够高
            assert!(lum(pal.bg) > 225.0, "{} 背景过暗", pal.name);
            assert!(lum(pal.card) > 248.0, "{} 卡片不够白", pal.name);
            // 正文与背景要有足够对比
            assert!(
                lum(pal.bg) - lum(pal.text) > 130.0,
                "{} 正文对比不足",
                pal.name
            );
            // 主色要够深，才能在浅底上当按钮底色
            assert!(lum(pal.accent) < 170.0, "{} 主色太浅", pal.name);
            // 主色与其悬停色不能完全相同
            assert_ne!(pal.accent, pal.accent_hover, "{} 缺少悬停色", pal.name);
        }
    }

    #[test]
    fn palettes_cover_both_groups() {
        let analog = PALETTES.iter().filter(|p| p.kind == "邻近色").count();
        let comp = PALETTES.iter().filter(|p| p.kind == "互补色").count();
        assert!(analog >= 3, "邻近色皮肤不足");
        assert!(comp >= 3, "互补色皮肤不足");
    }

    #[test]
    fn switching_index_clamps_and_reads_back() {
        set_index(2);
        assert_eq!(index(), 2);
        assert_eq!(p().name, PALETTES[2].name);
        set_index(999);
        assert_eq!(index(), PALETTES.len() - 1);
        set_index(0);
        assert_eq!(ACCENT(), PALETTES[0].accent);
    }
}
