//! 屏幕可用区域 / 系统缩放查询，以及据此推算窗口该用的初始尺寸。
//!
//! 目标：不管用户是 1080p、720p、2K 还是 150% 缩放，窗口打开时都要**完整落在
//! 工作区内**（不被任务栏挡住、不超出右/下边界），并且用户能拖到的最小尺寸也
//! 不会把内容顶出屏幕。界面本身在窄/矮的时候会自动收缩侧栏与日志高度，
//! 左侧设置列可滚动，因此小尺寸下也不会出现「显示不全且无法触达」。

use egui::Vec2;

/// 界面设计时的理想尺寸（逻辑像素）。
pub const DESIRED: Vec2 = Vec2::new(1160.0, 810.0);

/// 用户可拖拽到的最小尺寸（逻辑像素），实际会再按屏幕收紧。
const MIN_CAP: Vec2 = Vec2::new(980.0, 600.0);

/// 极端小屏（例如远程桌面 800×600）下的兜底最小尺寸。
const FLOOR: Vec2 = Vec2::new(560.0, 400.0);

/// 标题栏大致高度（逻辑像素），预留给客户区之外的装饰。
const TITLE_BAR: f32 = 34.0;

/// 窗口与屏幕边缘之间留的呼吸空间（每边）。
const MARGIN: f32 = 10.0;

/// 一块工作区（通常指主显示器去掉任务栏后的区域）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkArea {
    /// 物理像素宽。
    pub phys_w: f32,
    /// 物理像素高。
    pub phys_h: f32,
    /// 系统缩放系数，1.0 表示 100%。
    pub scale: f32,
}

impl WorkArea {
    pub fn new(phys_w: f32, phys_h: f32, scale: f32) -> Self {
        Self {
            phys_w,
            phys_h,
            scale,
        }
    }

    /// 工作区的逻辑像素尺寸（egui 用的就是逻辑像素）。
    pub fn logical(&self) -> Vec2 {
        let s = self.sanitized_scale();
        Vec2::new(self.phys_w / s, self.phys_h / s)
    }

    fn sanitized_scale(&self) -> f32 {
        if self.scale.is_finite() && (0.5..=4.0).contains(&self.scale) {
            self.scale
        } else {
            1.0
        }
    }
}

/// 返回（初始窗口尺寸, 最小窗口尺寸），单位逻辑像素。
pub fn fit(area: WorkArea) -> (Vec2, Vec2) {
    fit_in(area.logical())
}

/// 同上，但入参已经是**逻辑像素**的工作区尺寸（macOS 运行时拿到的就是这个）。
pub fn fit_in(logical_avail: Vec2) -> (Vec2, Vec2) {
    let usable = logical_avail - Vec2::new(MARGIN * 2.0, TITLE_BAR + MARGIN * 2.0);

    let size = Vec2::new(
        clamp_to_screen(DESIRED.x, usable.x, FLOOR.x),
        clamp_to_screen(DESIRED.y, usable.y, FLOOR.y),
    );

    // 最小尺寸不能大于初始尺寸，否则小屏上「最小尺寸」会把窗口顶出屏幕。
    let min = Vec2::new(MIN_CAP.x.min(size.x), MIN_CAP.y.min(size.y));

    let round = |v: Vec2| Vec2::new(v.x.round(), v.y.round());
    (round(size), round(min))
}

/// 是否需要等到窗口创建后、用运行时拿到的显示器信息再校一次尺寸。
///
/// Windows 能在创建窗口前就问出工作区（`query`），macOS 不行——那里只能等
/// eframe 建好窗口后从 `ViewportInfo::monitor_size` 读到显示器的逻辑尺寸。
pub fn runtime_clamp_needed() -> bool {
    !cfg!(windows)
}

/// 希望 `wanted`，但不超过 `avail`；屏幕实在太小（连 `floor` 都放不下）时退回 `avail`。
fn clamp_to_screen(wanted: f32, avail: f32, floor: f32) -> f32 {
    if !avail.is_finite() || avail <= 0.0 {
        return wanted.max(floor);
    }
    wanted.min(avail).max(floor.min(avail))
}

/// 查询主显示器工作区与系统缩放。
#[cfg(windows)]
pub fn query() -> Option<WorkArea> {
    #[repr(C)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn SystemParametersInfoW(action: u32, param: u32, pv: *mut core::ffi::c_void, win_ini: u32) -> i32;
        fn GetDpiForSystem() -> u32;
    }

    const SPI_GETWORKAREA: u32 = 0x0030;

    let mut rect = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: 传入的是本函数栈上的 Rect，API 只会往里写 4 个 i32。
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            &mut rect as *mut Rect as *mut core::ffi::c_void,
            0,
        )
    };
    if ok == 0 {
        return None;
    }

    let w = (rect.right - rect.left) as f32;
    let h = (rect.bottom - rect.top) as f32;
    if w < 200.0 || h < 200.0 {
        return None;
    }

    // SAFETY: 无参数、无副作用的查询接口。Win10 1607+ 才有，失败时按 96dpi 处理。
    let dpi = unsafe { GetDpiForSystem() };
    let scale = if dpi >= 48 { dpi as f32 / 96.0 } else { 1.0 };

    Some(WorkArea::new(w, h, scale))
}

#[cfg(not(windows))]
pub fn query() -> Option<WorkArea> {
    None
}

/// 查询失败时的兜底：维持设计尺寸。
pub fn window_metrics() -> (Vec2, Vec2) {
    fit(query().unwrap_or(WorkArea::new(
        DESIRED.x * 2.0,
        DESIRED.y * 2.0,
        1.0,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typical_1080p_at_100_percent_keeps_design_size() {
        // 1920×1080、100%：可用高度 1080-40(任务栏)=1040
        let (size, min) = fit(WorkArea::new(1920.0, 1040.0, 1.0));
        assert_eq!(size, DESIRED);
        assert_eq!(min, MIN_CAP);
    }

    #[test]
    fn small_screen_shrinks_window_within_work_area() {
        // 1366×768、100%：去掉任务栏后 728
        let (size, min) = fit(WorkArea::new(1366.0, 728.0, 1.0));
        assert!(size.x <= 1366.0 - MARGIN * 2.0);
        assert!(size.y <= 728.0 - TITLE_BAR - MARGIN * 2.0);
        assert!(size.y < DESIRED.y);
        assert!(min.y <= size.y);
    }

    #[test]
    fn high_dpi_scaling_is_accounted_for() {
        // 1920×1080 但 150% 缩放：逻辑工作区只有约 1280×693
        let (size, _min) = fit(WorkArea::new(1920.0, 1040.0, 1.5));
        let logical = WorkArea::new(1920.0, 1040.0, 1.5).logical();
        assert!(size.x <= logical.x);
        assert!(size.y <= logical.y - TITLE_BAR);
        assert!(size.y < DESIRED.y, "150% 缩放时应当压低窗口高度");
    }

    #[test]
    fn min_size_never_exceeds_window_size() {
        for (w, h, s) in [
            (1366.0, 728.0, 1.0),
            (1280.0, 680.0, 1.25),
            (1024.0, 728.0, 1.0),
            (800.0, 560.0, 1.0),
            (3840.0, 2080.0, 2.0),
        ] {
            let (size, min) = fit(WorkArea::new(w, h, s));
            assert!(min.x <= size.x, "min.x 超出 {w}x{h}@{s}");
            assert!(min.y <= size.y, "min.y 超出 {w}x{h}@{s}");
            assert!(size.x >= 1.0 && size.y >= 1.0);
        }
    }

    #[test]
    fn absurd_scale_falls_back_to_one() {
        let (size, _) = fit(WorkArea::new(1920.0, 1040.0, 0.0));
        assert_eq!(size, DESIRED);
    }
}
