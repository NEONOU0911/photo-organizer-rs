//! 核心逻辑：扫描目录、按日期归档（移动 / 复制）、多线程调度。
//! 与原始 Python 脚本行为保持一致，并补充了几处安全性改进。

use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use chrono::{DateTime, Local};

/// 支持的图片 / 相机 RAW 扩展名（与 Python 版一致）。
pub const PHOTO_EXTS: &[&str] = &[
    ".jpg", ".jpeg", ".png", ".tiff", ".tif", ".bmp", ".heic", ".heif", ".gif", ".webp",
    ".avif", ".svg", ".ico", ".psd", ".xmp", ".cr2", ".cr3", ".nef", ".arw", ".dng", ".orf",
    ".rw2", ".raw", ".raf", ".mrw", ".3fr", ".kdc", ".mos", ".pef", ".srf", ".sr2", ".x3f",
    ".erf", ".dcr", ".k25", ".mef", ".nrw", ".rwl",
];

pub const MAX_THREADS: usize = 64;

// ---------------------------------------------------------------- 基础类型

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Move,
    Copy,
}

impl Mode {
    pub fn is_move(self) -> bool {
        matches!(self, Mode::Move)
    }
    pub fn label(self) -> &'static str {
        if self.is_move() {
            "移动"
        } else {
            "复制"
        }
    }
    pub fn desc(self) -> &'static str {
        if self.is_move() {
            "归档后删除源文件，磁盘只保留一份"
        } else {
            "保留源文件，在目标目录生成副本"
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LogKind {
    Head,
    Ok,
    Renamed,
    Err,
    Warn,
    Info,
    Muted,
}

#[derive(Clone, Debug)]
pub struct LogLine {
    pub time: String,
    pub kind: LogKind,
    pub text: String,
}

impl LogLine {
    pub fn now(kind: LogKind, text: impl Into<String>) -> Self {
        Self {
            time: Local::now().format("%H:%M:%S").to_string(),
            kind,
            text: text.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: SystemTime,
    /// EXIF 拍摄时间；文件没有拍摄信息时为 None。
    pub captured: Option<SystemTime>,
}

impl FileEntry {
    pub fn modified_at(&self) -> DateTime<Local> {
        self.modified.into()
    }

    /// 排序与归档分组用的日期：优先拍摄时间，其次文件修改时间。
    pub fn date(&self) -> SystemTime {
        self.captured.unwrap_or(self.modified)
    }

    pub fn date_at(&self) -> DateTime<Local> {
        self.date().into()
    }

    pub fn has_capture(&self) -> bool {
        self.captured.is_some()
    }
}

pub struct ScanResult {
    pub files: Vec<FileEntry>,
    pub total_bytes: u64,
    pub errors: Vec<String>,
}

#[derive(Default, Clone, Debug)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub ok: usize,
    pub fail: usize,
    pub renamed: usize,
    pub bytes: u64,
}

impl Progress {
    pub fn frac(&self) -> f32 {
        if self.total == 0 {
            0.0
        } else {
            (self.done as f32 / self.total as f32).clamp(0.0, 1.0)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Summary {
    pub ok: usize,
    pub fail: usize,
    pub renamed: usize,
    pub bytes: u64,
    pub total: usize,
    pub elapsed: f32,
    pub cancelled: bool,
}

pub enum Msg {
    Log(LogLine),
    Progress(Progress),
    Done(Summary),
}

pub struct JobOptions {
    pub target: PathBuf,
    pub mode: Mode,
    pub threads: usize,
    pub clean_prefix: bool,
    pub files: Vec<FileEntry>,
}

// ---------------------------------------------------------------- 工具函数

pub fn is_photo(file_name: &str) -> bool {
    match Path::new(file_name).extension().and_then(|e| e.to_str()) {
        Some(ext) => {
            let ext = format!(".{}", ext.to_ascii_lowercase());
            PHOTO_EXTS.contains(&ext.as_str())
        }
        None => false,
    }
}

pub fn human_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

pub fn human_duration(secs: f32) -> String {
    let total = secs.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

/// Windows 下路径大小写不敏感，尽量用规范化路径比较。
pub fn same_path(a: &Path, b: &Path) -> bool {
    if let (Ok(ca), Ok(cb)) = (a.canonicalize(), b.canonicalize()) {
        return ca == cb;
    }
    let sa = a.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    let sb = b.to_string_lossy().replace('/', "\\").to_ascii_lowercase();
    sa.trim_end_matches('\\') == sb.trim_end_matches('\\')
}

/// 去掉文件名开头连续的 `_`（如 `_IMG001.jpg` -> `IMG001.jpg`）。
pub fn strip_prefix_underscores(name: &str) -> String {
    let cleaned = name.trim_start_matches('_');
    if cleaned.is_empty() || cleaned == "." {
        name.to_string()
    } else {
        cleaned.to_string()
    }
}

// ---------------------------------------------------------------- EXIF

/// 可能携带 EXIF 拍摄信息的容器：JPEG、TIFF 以及基于 TIFF 的 RAW。
fn may_have_exif(name: &str) -> bool {
    match Path::new(name).extension().and_then(|e| e.to_str()) {
        Some(ext) => matches!(
            format!(".{}", ext.to_ascii_lowercase()).as_str(),
            ".jpg" | ".jpeg" | ".jpe" | ".tif" | ".tiff" | ".dng" | ".cr2" | ".nef" | ".arw" | ".rw2"
        ),
        None => false,
    }
}

/// EXIF 里的时间字符串（`2021:03:05 14:22:00` 或 `2021-03-05 14:22:00`）转成本地时间。
fn parse_exif_datetime(text: &str) -> Option<chrono::NaiveDateTime> {
    let t = text.trim().trim_end_matches('\0').trim();
    for fmt in [
        "%Y:%m:%d %H:%M:%S",
        "%Y-%m-%d %H:%M:%S",
        "%Y:%m:%d %H:%M",
        "%Y-%m-%dT%H:%M:%S",
    ] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(t, fmt) {
            return Some(dt);
        }
    }
    // 只有日期（如 2021:03:05）时按当天 00:00 处理。
    for fmt in ["%Y:%m:%d", "%Y-%m-%d"] {
        if let Ok(d) = chrono::NaiveDate::parse_from_str(t, fmt) {
            return d.and_hms_opt(0, 0, 0);
        }
    }
    None
}

/// 读取 EXIF 拍摄时间（优先 DateTimeOriginal，其次 DateTimeDigitized）。
/// 读不到（无 EXIF、格式不支持、时间戳非法）时返回 None，由调用方回退到修改时间。
pub fn exif_capture_time(path: &Path) -> Option<SystemTime> {
    let file = File::open(path).ok()?;
    let mut reader = BufReader::new(file);
    let exif = exif::Reader::new().read_from_container(&mut reader).ok()?;
    let field = exif
        .get_field(exif::Tag::DateTimeOriginal, exif::In::PRIMARY)
        .or_else(|| exif.get_field(exif::Tag::DateTimeDigitized, exif::In::PRIMARY))?;

    let text = field.display_value().to_string();
    let naive = parse_exif_datetime(&text)?;
    let local = naive.and_local_timezone(Local).single()?;
    let secs = local.timestamp();
    if secs < 0 {
        return None;
    }
    Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64))
}

// ---------------------------------------------------------------- 扫描

/// 扫描目录**当前层**的图片文件（不进入子目录），按修改时间升序返回。
/// 只处理直接放在源目录里的照片，子文件夹里的内容一律不看。
pub fn scan(root: &Path) -> ScanResult {
    let mut files: Vec<FileEntry> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    let rd = match std::fs::read_dir(root) {
        Ok(rd) => rd,
        Err(e) => {
            errors.push(format!("{} ({})", root.display(), e));
            return ScanResult {
                files,
                total_bytes: 0,
                errors,
            };
        }
    };

    for entry in rd.flatten() {
        let path = entry.path();
        let meta = match entry.metadata() {
            Ok(m) => m,
            Err(e) => {
                errors.push(format!("{} ({})", path.display(), e));
                continue;
            }
        };
        if !meta.is_file() {
            // 子目录直接跳过，不做递归。
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if is_photo(&name) {
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let captured = if may_have_exif(&name) {
                exif_capture_time(&path)
            } else {
                None
            };
            files.push(FileEntry {
                path,
                name,
                size: meta.len(),
                modified,
                captured,
            });
        }
    }

    files.sort_by_key(|f| f.date());
    let total_bytes = files.iter().map(|f| f.size).sum();

    ScanResult {
        files,
        total_bytes,
        errors,
    }
}

// ---------------------------------------------------------------- 归档

struct Outcome {
    renamed: bool,
    bytes: u64,
    dest_rel: String,
    note: Option<String>,
}

fn copy_with_times(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::copy(src, dst)?;
    if let Ok(md) = std::fs::metadata(src) {
        if let (Ok(modified), Ok(accessed)) = (md.modified(), md.accessed()) {
            if let Ok(file) = std::fs::OpenOptions::new().write(true).open(dst) {
                let times = std::fs::FileTimes::new()
                    .set_accessed(accessed)
                    .set_modified(modified);
                let _ = file.set_times(times);
            }
        }
    }
    Ok(())
}

fn move_with_fallback(src: &Path, dst: &Path) -> std::io::Result<()> {
    if std::fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    // 跨磁盘时 rename 会失败，退化为「复制 + 删除源文件」。
    copy_with_times(src, dst)?;
    std::fs::remove_file(src)
}

fn unique_destination(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| name.to_string());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    let mut i = 1u32;
    loop {
        let cand = dir.join(format!("{stem}_{i}{ext}"));
        if !cand.exists() {
            return cand;
        }
        i += 1;
        if i > 99_999 {
            return cand;
        }
    }
}

fn process_one(entry: &FileEntry, opts: &JobOptions) -> Result<Outcome, String> {
    let date: DateTime<Local> = entry.date_at();
    let year = date.format("%Y").to_string();
    let day = date.format("%Y%m%d").to_string();
    let dir = opts.target.join(&year).join(&day);

    let clean_name = if opts.clean_prefix {
        strip_prefix_underscores(&entry.name)
    } else {
        entry.name.clone()
    };
    let renamed = clean_name != entry.name;

    let dest = dir.join(&clean_name);
    if same_path(&entry.path, &dest) {
        return Ok(Outcome {
            renamed,
            bytes: entry.size,
            dest_rel: format!("{year}/{day}"),
            note: Some("已在目标位置".into()),
        });
    }

    std::fs::create_dir_all(&dir).map_err(|e| format!("创建目录失败：{e}"))?;
    let dest = unique_destination(&dir, &clean_name);

    match opts.mode {
        Mode::Move => move_with_fallback(&entry.path, &dest),
        Mode::Copy => copy_with_times(&entry.path, &dest),
    }
    .map_err(|e| format!("{e}"))?;

    Ok(Outcome {
        renamed,
        bytes: entry.size,
        dest_rel: format!("{year}/{day}"),
        note: None,
    })
}

/// 启动归档任务：`threads` 个工作线程共享任务队列，结果通过 channel 回传。
pub fn start_job(
    ctx: egui::Context,
    opts: JobOptions,
    cancel: Arc<AtomicBool>,
) -> Receiver<Msg> {
    let (tx, rx) = mpsc::channel::<Msg>();
    let total = opts.files.len();
    let shared = Arc::new(Shared::default());
    let opts = Arc::new(opts);
    let next = Arc::new(AtomicUsize::new(0));
    let threads = opts.threads.clamp(1, MAX_THREADS);
    let started = Instant::now();

    let mut handles = Vec::with_capacity(threads);
    for _ in 0..threads {
        let tx = tx.clone();
        let ctx = ctx.clone();
        let opts = opts.clone();
        let next = next.clone();
        let shared = shared.clone();
        let cancel = cancel.clone();
        handles.push(std::thread::spawn(move || loop {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= opts.files.len() {
                break;
            }
            let entry = &opts.files[i];
            let result = process_one(entry, &opts);

            let line = match &result {
                Ok(o) => {
                    shared.ok.fetch_add(1, Ordering::Relaxed);
                    if o.renamed {
                        shared.renamed.fetch_add(1, Ordering::Relaxed);
                    }
                    shared.bytes.fetch_add(o.bytes, Ordering::Relaxed);
                    let shown = if opts.clean_prefix {
                        strip_prefix_underscores(&entry.name)
                    } else {
                        entry.name.clone()
                    };
                    if o.renamed {
                        LogLine::now(
                            LogKind::Renamed,
                            format!("{shown}  →  {}/    (原名 {})", o.dest_rel, entry.name),
                        )
                    } else if let Some(note) = &o.note {
                        LogLine::now(LogKind::Muted, format!("{}  ·  {note}", o.dest_rel))
                    } else {
                        LogLine::now(LogKind::Ok, format!("{shown}  →  {}/", o.dest_rel))
                    }
                }
                Err(e) => {
                    shared.fail.fetch_add(1, Ordering::Relaxed);
                    LogLine::now(LogKind::Err, format!("{}：{e}", entry.name))
                }
            };

            let done = shared.done.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = tx.send(Msg::Log(line));
            let _ = tx.send(Msg::Progress(Progress {
                done,
                total,
                ok: shared.ok.load(Ordering::Relaxed),
                fail: shared.fail.load(Ordering::Relaxed),
                renamed: shared.renamed.load(Ordering::Relaxed),
                bytes: shared.bytes.load(Ordering::Relaxed),
            }));
            ctx.request_repaint();
        }));
    }

    let monitor_tx = tx.clone();
    let monitor_ctx = ctx.clone();
    std::thread::spawn(move || {
        for h in handles {
            let _ = h.join();
        }
        let summary = Summary {
            ok: shared.ok.load(Ordering::Relaxed),
            fail: shared.fail.load(Ordering::Relaxed),
            renamed: shared.renamed.load(Ordering::Relaxed),
            bytes: shared.bytes.load(Ordering::Relaxed),
            total,
            elapsed: started.elapsed().as_secs_f32(),
            cancelled: cancel.load(Ordering::Relaxed),
        };
        let _ = monitor_tx.send(Msg::Done(summary));
        monitor_ctx.request_repaint();
    });

    rx
}

#[derive(Default)]
struct Shared {
    done: AtomicUsize,
    ok: AtomicUsize,
    fail: AtomicUsize,
    renamed: AtomicUsize,
    bytes: AtomicU64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, SystemTime};

    fn temp_dir(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("photo-organizer-test-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    fn write_at(path: &Path, bytes: usize, unix: i64) {
        fs::write(path, vec![7u8; bytes]).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_times(
            std::fs::FileTimes::new()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(unix as u64)),
        )
        .unwrap();
    }

    fn run_job(opts: JobOptions) -> Summary {
        let ctx = egui::Context::default();
        let rx = start_job(ctx, opts, Arc::new(AtomicBool::new(false)));
        loop {
            match rx.recv_timeout(Duration::from_secs(20)) {
                Ok(Msg::Done(s)) => return s,
                Ok(_) => {}
                Err(e) => panic!("任务未完成：{e}"),
            }
        }
    }

    #[test]
    fn strips_leading_underscores() {
        assert_eq!(strip_prefix_underscores("__IMG_0001.jpg"), "IMG_0001.jpg");
        assert_eq!(strip_prefix_underscores("IMG.jpg"), "IMG.jpg");
        assert_eq!(strip_prefix_underscores("_"), "_");
    }

    #[test]
    fn scan_only_top_level_photos() {
        let dir = temp_dir("scan");
        fs::write(dir.join("a.JPG"), b"x").unwrap();
        fs::write(dir.join("b.txt"), b"x").unwrap();
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub").join("c.png"), b"xx").unwrap();

        let r = scan(&dir);
        assert_eq!(r.files.len(), 1, "只应收集源目录当前层的图片");
        assert_eq!(r.files[0].name, "a.JPG");
        assert_eq!(r.total_bytes, 1);
    }

    /// 构造一个只带 EXIF DateTimeOriginal 的最小 JPEG，用于验证拍摄时间读取。
    fn exif_jpeg(datetime: &str) -> Vec<u8> {
        let mut tiff: Vec<u8> = Vec::new();
        tiff.extend_from_slice(b"II"); // 小端
        tiff.extend_from_slice(&0x002A_u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes()); // IFD0 偏移

        // IFD0：一项 ExifIFDPointer -> 26
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x8769_u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());

        // Exif IFD：一项 DateTimeOriginal -> 字符串放在 44
        let raw = format!("{datetime}\0");
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x9003_u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        tiff.extend_from_slice(&44u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(raw.as_bytes());

        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&[0xFF, 0xD8]); // SOI
        out.extend_from_slice(&[0xFF, 0xE1]); // APP1
        let seg_len = (2 + 6 + tiff.len()) as u16;
        out.extend_from_slice(&seg_len.to_be_bytes());
        out.extend_from_slice(b"Exif\0\0");
        out.extend_from_slice(&tiff);
        out.extend_from_slice(&[0xFF, 0xD9]); // EOI
        out
    }

    /// 把文件修改时间设成固定值。
    fn set_mtime(path: &Path, unix: i64) {
        let f = fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_times(
            std::fs::FileTimes::new()
                .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(unix as u64)),
        )
        .unwrap();
    }

    #[test]
    fn reads_exif_capture_date() {
        let dir = temp_dir("exif");
        let p = dir.join("shot.jpg");
        fs::write(&p, exif_jpeg("2021:03:05 14:22:00")).unwrap();
        // 修改时间故意设成 2023 年，确认用的是拍摄时间
        set_mtime(&p, 1_700_000_000);

        let r = scan(&dir);
        assert_eq!(r.files.len(), 1);
        let e = &r.files[0];
        assert!(e.has_capture(), "应读到 EXIF 拍摄时间");
        assert_eq!(e.date_at().format("%Y%m%d").to_string(), "20210305");
        let modified: DateTime<Local> = e.modified_at();
        assert_ne!(
            modified.format("%Y%m%d").to_string(),
            "20210305",
            "修改时间应与拍摄时间不同，否则测不出优先级"
        );
    }

    #[test]
    fn falls_back_to_modified_time() {
        let dir = temp_dir("noexif");
        let ts: i64 = 1_700_000_000;
        write_at(&dir.join("plain.jpg"), 4, ts);

        let r = scan(&dir);
        assert_eq!(r.files.len(), 1);
        let e = &r.files[0];
        assert!(!e.has_capture(), "纯字节文件不应被识别出拍摄时间");
        let when: DateTime<Local> = (SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)).into();
        assert_eq!(
            e.date_at().format("%Y%m%d").to_string(),
            when.format("%Y%m%d").to_string()
        );
    }

    #[test]
    fn archive_uses_capture_date_folder() {
        let src = temp_dir("exif-arc-src");
        let tgt = temp_dir("exif-arc-tgt");
        let p = src.join("shot.jpg");
        fs::write(&p, exif_jpeg("2019:07:01 09:00:00")).unwrap();
        set_mtime(&p, 1_700_000_000); // 修改时间 2023 年

        let scanned = scan(&src);
        let summary = run_job(JobOptions {
            target: tgt.clone(),
            mode: Mode::Move,
            threads: 1,
            clean_prefix: false,
            files: scanned.files,
        });
        assert_eq!(summary.ok, 1);
        assert!(
            tgt.join("2019").join("20190701").join("shot.jpg").exists(),
            "应按拍摄日期 2019/20190701 归档"
        );
    }

    #[test]
    fn scan_ignores_subdirectories() {
        let src = temp_dir("no-recurse");
        fs::create_dir_all(src.join("archive").join("2021")).unwrap();
        fs::write(src.join("keep.jpg"), b"xx").unwrap();
        fs::write(src.join("archive").join("2021").join("skip.jpg"), b"xxx").unwrap();

        let r = scan(&src);
        assert_eq!(r.files.len(), 1);
        assert_eq!(r.files[0].name, "keep.jpg");
    }

    #[test]
    fn moves_into_year_day_folder_and_cleans_name() {
        let src = temp_dir("move-src");
        let tgt = temp_dir("move-tgt");
        let ts: i64 = 1_615_512_600; // 2021-03-05 12:10 UTC 附近
        write_at(&src.join("_IMG_0001.jpg"), 10, ts);

        let scanned = scan(&src);
        let summary = run_job(JobOptions {
            target: tgt.clone(),
            mode: Mode::Move,
            threads: 2,
            clean_prefix: true,
            files: scanned.files,
        });

        assert_eq!(summary.ok, 1);
        assert_eq!(summary.fail, 0);
        assert_eq!(summary.renamed, 1);

        let when: DateTime<Local> = (SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)).into();
        let expected = tgt
            .join(when.format("%Y").to_string())
            .join(when.format("%Y%m%d").to_string())
            .join("IMG_0001.jpg");
        assert!(expected.exists(), "目标文件不存在：{}", expected.display());
        assert!(!src.join("_IMG_0001.jpg").exists(), "移动模式应删除源文件");
    }

    #[test]
    fn copy_keeps_source_and_mtime() {
        let src = temp_dir("copy-src");
        let tgt = temp_dir("copy-tgt");
        let ts: i64 = 1_500_000_000;
        write_at(&src.join("photo.png"), 5, ts);

        let scanned = scan(&src);
        let summary = run_job(JobOptions {
            target: tgt.clone(),
            mode: Mode::Copy,
            threads: 1,
            clean_prefix: false,
            files: scanned.files,
        });
        assert_eq!(summary.ok, 1);
        assert!(src.join("photo.png").exists(), "复制模式应保留源文件");

        let when: DateTime<Local> = (SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)).into();
        let copied = tgt
            .join(when.format("%Y").to_string())
            .join(when.format("%Y%m%d").to_string())
            .join("photo.png");
        assert!(copied.exists());
        let md = fs::metadata(&copied).unwrap();
        let mtime = md.modified().unwrap();
        let delta = mtime
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        assert!(
            (delta as i64 - ts).abs() <= 2,
            "复制后修改时间应保持不变：{delta} vs {ts}"
        );
    }

    #[test]
    fn duplicate_names_get_suffix() {
        let src = temp_dir("dup-src");
        let tgt = temp_dir("dup-tgt");
        let ts: i64 = 1_600_000_000;
        write_at(&src.join("same.jpg"), 1, ts);

        // 目标目录里已存在同名文件
        let when: DateTime<Local> = (SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)).into();
        let day_dir = tgt
            .join(when.format("%Y").to_string())
            .join(when.format("%Y%m%d").to_string());
        fs::create_dir_all(&day_dir).unwrap();
        fs::write(day_dir.join("same.jpg"), b"old").unwrap();

        let scanned = scan(&src);
        let summary = run_job(JobOptions {
            target: tgt.clone(),
            mode: Mode::Move,
            threads: 3,
            clean_prefix: true,
            files: scanned.files,
        });
        assert_eq!(summary.ok, 1);
        assert!(day_dir.join("same_1.jpg").exists(), "同名文件应自动加后缀");
        assert_eq!(fs::read(day_dir.join("same.jpg")).unwrap(), b"old");
    }

    #[test]
    fn already_in_place_is_not_duplicated() {
        let dir = temp_dir("inplace");
        let ts: i64 = 1_600_000_000;
        let when: DateTime<Local> = (SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64)).into();
        let day_dir = dir
            .join(when.format("%Y").to_string())
            .join(when.format("%Y%m%d").to_string());
        fs::create_dir_all(&day_dir).unwrap();
        write_at(&day_dir.join("done.jpg"), 3, ts);

        // 非递归扫描不会进入子目录，这里直接构造一条「已在目标位置」的记录来验证守卫逻辑。
        let entry = FileEntry {
            path: day_dir.join("done.jpg"),
            name: "done.jpg".to_string(),
            size: 3,
            modified: SystemTime::UNIX_EPOCH + Duration::from_secs(ts as u64),
            captured: None,
        };
        let opts = JobOptions {
            target: dir.clone(),
            mode: Mode::Move,
            threads: 1,
            clean_prefix: true,
            files: vec![entry.clone()],
        };

        let out = process_one(&entry, &opts).expect("不应报错");
        assert_eq!(out.note.as_deref(), Some("已在目标位置"));
        assert_eq!(out.bytes, 3);
        assert!(day_dir.join("done.jpg").exists());
        assert!(!day_dir.join("done_1.jpg").exists(), "不应重复归档自身");
    }

    #[test]
    fn scan_ignores_target_folder_when_nested() {
        let src = temp_dir("exclude");
        let tgt = src.join("archive");
        fs::create_dir_all(&tgt).unwrap();
        fs::write(src.join("a.jpg"), b"x").unwrap();
        fs::write(tgt.join("b.jpg"), b"x").unwrap();

        let r = scan(&src);
        assert_eq!(r.files.len(), 1, "目标目录在源目录里时不应被扫进来");
        assert_eq!(r.files[0].name, "a.jpg");
    }
}
