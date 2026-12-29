//! 把图标与版本信息写入 exe 资源，资源管理器 / 任务栏才能显示自己的图标。
//!
//! 只在**目标平台**是 Windows 时才做：交叉编译到 macOS 时宿主仍是 Windows，
//! 直接把 .res 塞进 Mach-O 会报错，所以先看 CARGO_CFG_TARGET_OS。

fn main() {
    println!("cargo:rerun-if-changed=icon/app.ico");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icon/app.ico");
        res.set("ProductName", "Photo Organizer");
        res.set("FileDescription", "Photo Organizer");
        res.set("OriginalFilename", "photo-organizer.exe");
        if let Err(e) = res.compile() {
            println!("cargo:warning=写入 exe 图标失败：{e}");
        }
    }
}
