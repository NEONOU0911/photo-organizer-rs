# 照片智能归档 · Rust 版

把照片按**拍摄/修改时间**自动整理进 `目标目录\年\年月日\` 的桌面小工具。
原 `照片管理工具py.py`（Tkinter）的 Rust 重写版，界面重做，配色为浅色蓝灰。

## 直接使用

双击 `照片智能归档.exe` 即可，单文件、免安装、不需要 Python 环境（约 3.9 MB）。

1. 选择**源目录**（默认是本程序所在目录）与**目标目录**（默认是源目录的上一级）。
2. 选归档方式：**移动**（源文件归位后删除，磁盘只留一份）或**复制**（源文件保留）。
3. 需要的话打开「去除文件名前缀 `_`」（`_IMG_0001.jpg → IMG_0001.jpg`）。
4. 点「开始归档」，确认弹窗里会列出源/目标、文件数、总大小、目标目录结构、线程数。
5. 执行中可随时「停止归档」；已完成的部分不会回滚。

右侧「文件预览」列出待处理文件（双击可在资源管理器里定位），底部「运行日志」逐条记录每个文件的去向。

## 目录规则

```
源目录\IMG_0001.JPG   EXIF 拍摄时间 2021-03-05 14:22
        ↓
目标目录\2021\20210305\IMG_0001.JPG
```

- **日期以 EXIF 拍摄时间为准**（`DateTimeOriginal`，没有则用 `DateTimeDigitized`）；文件没有拍摄信息时才退回文件修改时间
- 预览表的「拍摄日期」列同一条规则；回退到修改时间的那一行颜色会浅一点，鼠标悬停可看到「拍摄 / 修改」两个时间
- **只看源目录当前层**：不会进入子文件夹，子目录里的照片既不会显示在预览里，也不会被归档
- 同名文件已存在时自动追加序号：`IMG_0001_1.JPG`、`IMG_0001_2.JPG`……（不覆盖任何已有文件）
- 已在正确位置的文件不会产生 `_1` 副本
- 支持 JPEG/PNG/HEIC/WEBP/TIFF/BMP/GIF 以及常见相机 RAW（CR2/CR3/NEF/ARW/DNG/RAF/ORF/RW2 等）

> 相机拍的照片常常放在 `DCIM\100APPLE\` 之类的子目录里，用的时候直接把**源目录**指到那一层即可。

## 与 Python 版对照

| 项目 | Python 版 | Rust 版 |
| --- | --- | --- |
| 运行环境 | 需要 Python + Tkinter | 单个 exe，无依赖，exe 自带图标 |
| 界面 | Tkinter 默认外观 | 自绘卡片式界面，浅色蓝灰主题 |
| 扫描范围 | 预览只看当前层，归档时 `os.walk` 递归整棵树 | 预览与归档都只看源目录当前层 |
| 日期来源 | 文件修改时间 `mtime` | EXIF 拍摄时间，缺失时回退 `mtime` |
| 中断 | 关窗口即中断 | 「停止归档」按钮，收尾后停止 |
| 预览 | 日志区打印文件名 | 表格预览 + 双击定位 + 路径与两个时间悬停提示 |
| 并发 | 线程池 | 线程池（1–64，默认 `min(CPU×2, 32)`） |
| 时间戳 | `os.path.getmtime` | `chrono` 本地时区，复制时保留原始时间戳 |

## 界面快捷键 / 小操作

- 把文件夹**拖进窗口**即可设为源目录
- 「互换源与目标」一键对调两个路径
- 拖动「文件预览」与「运行日志」之间的分隔条调整高度
- 「打开目标目录」直接跳转到归档结果

## 从源码构建

需要 Rust 1.75+（本机验证：cargo 1.101.0）。

```powershell
cd photo-organizer-rs
cargo test --release     # 19 个用例：EXIF 拍摄时间/回退/扫描范围/移动/复制/重名/去前缀 + 分辨率适配 + 皮肤明度与切换
cargo build --release    # 产物：target\release\photo-organizer.exe（已带图标）
```

当前 release profile 已开启 `lto = "thin"`、`codegen-units = 1`、`strip = true`、`panic = "abort"`，冷启动很快。

### 源码结构

```
photo-organizer-rs/
├─ Cargo.toml
├─ build.rs        把 icon/app.ico 写进 exe 资源（资源管理器/任务栏显示图标）
├─ make_ico.ps1    从 icon/photo.png 生成多尺寸 icon/app.ico
├─ make_icon.ps1   从 icon/photo.png 生成 src/app_icon.rgba（64×64 窗口图标）
├─ icon/
│  ├─ photo.png    图标源文件
│  └─ app.ico      16/24/32/48/64/128/256 七种尺寸
└─ src/
   ├─ main.rs      入口、窗口尺寸（按屏幕自适应）、图标、字体初始化
   ├─ screen.rs    工作区 / DPI 查询 + 窗口尺寸自适应计算（含单元测试）
   ├─ core.rs      扫描（仅当前层）/ 归档 / 线程池 / 单元测试
   ├─ theme.rs     6 套皮肤（Palette）+ 颜色访问器 + 字体加载 + 皮肤记忆
   ├─ widgets.rs   自绘控件：卡片、分段控件、开关、进度条、胶囊标签
   ├─ app.rs       界面状态机、左侧设置、右侧预览与日志、确认弹窗
   └─ app_icon.rgba 64×64 RGBA 图标数据（include_bytes! 编译进 exe）
```

换皮肤在界面右上角点「外观」；要加新皮肤，只需在 `theme.rs` 的 `PALETTES` 里追加一条。

## 外观皮肤（6 套）

点右上角「外观 · 当前皮肤」打开皮肤面板，点一下就换，立即生效，并且会记住选择（存到
`%APPDATA%\PhotoOrganizer\theme.txt`），下次启动自动恢复。

**邻近色**（同一色相向两侧延伸，整体安静）

| 皮肤 | 主色 | 第二色 | 底色 |
| --- | --- | --- | --- |
| 蓝灰（默认） | `#2F6FEB` | `#17A3B8` 青 | `#EEF3F9` 冷蓝灰 |
| 雾青 | `#0E7C86` 青 | `#2E9E63` 绿 | `#EAF3F1` 淡薄荷 |
| 藕紫 | `#6C4FD1` 紫 | `#A86BC9` 藕 | `#F2F0F9` 淡丁香 |

**互补色**（色相对撞，界面更活泼；底色改为中性暖调，避免和蓝灰撞脸）

| 皮肤 | 主色 | 第二色 | 底色 |
| --- | --- | --- | --- |
| 蓝橙 | `#2C64D6` 蓝 | `#E0791F` 橙 | `#F3F2EF` 中性暖灰 |
| 紫金 | `#4B3AAE` 深紫 | `#C09520` 金 | `#F5F1E7` 象牙暖白 |
| 松绿 | `#2E7D5B` 绿 | `#7A5AD1` 紫 | `#EFF3EA` 鼠尾草 |

互补色皮肤里，第二色只用在**卡片标题前的小色条**这类点缀上，按钮和进度条保持单一主色，
不会出现一块一块的双色拼接。全部皮肤都是浅色系，正文对比度做过校验（单元测试里会检查
背景亮度 > 225、正文对比 > 130），没有深色或红色主题。

换配色 / 加皮肤只需在 `theme.rs` 的 `PALETTES` 里加一条 `Palette { .. }`，面板会自动多出一个格子。

## 分辨率与缩放

程序启动时会读取**主显示器的工作区**（扣掉任务栏）和**系统缩放**，再决定窗口开多大：

- 屏幕够大（1080p 及以上、100%）：按设计尺寸 1160×810 打开，跟你现在看到的一样
- 屏幕偏小或缩放偏高（如 1366×768、1920×1080 + 150%）：自动把窗口压到工作区内，保证右/下边界不会被挤出屏幕、不会被任务栏挡住
- 最小可拖拽尺寸也会跟着收紧，不会出现「最小尺寸比屏幕还大」的情况
- 窗口变矮时：侧栏顶部优先显示「开始归档」任务卡（设置项往下滚），底部日志区自动缩短，右侧预览表始终保留可用高度
- 窗口变窄时：左侧栏自动收窄（422 → 最小 336），顶部胶囊标签会先隐藏版本号，避免互相挤压
- 文字随系统缩放整体放大缩小（150% 下界面等比变大，不糊）

截图验证过的档位：1016×660（约等于 720p 屏全屏）、820×540（极端小窗口）、1176×849（1080p 默认），三种尺寸下均无控件重叠或缺失，主按钮始终可点。

## macOS 版

同一份源码也能编到 macOS，且是一个 **通用二进制**（Intel x86_64 + Apple Silicon arm64 合在一个可执行文件里），不是两个包。为此做了这些适配：

- **窗口尺寸**：macOS 在创建窗口前问不到显示器工作区，改为建窗后第一帧读显示器尺寸再校正，小屏 / Retina 缩放同样不会超出屏幕
- **字体**：优先 PingFang（`/System/Library/Fonts/PingFang.ttc`），并按字体集合（.ttc）里的序号取字重，中文不会出现方块；粗体走 Hiragino Sans GB W6，缺失时退回 PingFang
- **图标**：`icon/app.icns`（16→1024 七档，已生成），由 `build_app.sh` 放进 `Contents/Resources`
- **默认目录**：源目录默认取 `.app` **所在的文件夹**——把 app 拖进照片文件夹，打开就能直接归档；目标目录默认是它的上一层（和 Windows 版把 exe 放在照片文件夹里时的表现一致）
- **皮肤记忆**：存到 `~/Library/Application Support/PhotoOrganizer/theme.txt`
- **右键定位**：「打开」用 `open -R` 在 Finder 中选中
- **构建脚本**：`winresource` 只在 Windows 编译，macOS 打包不依赖它

在 Mac 上打包（只需一条命令，需 Xcode Command Line Tools + rustup）：

```bash
cd photo-organizer-rs
bash packaging/macos/build_app.sh
```

脚本会依次：装两个 target → 分别编译 → `lipo -create` 合成通用二进制 → 组装 `照片智能归档.app`（带 `Info.plist` 与图标）→ ad-hoc 签名 → 输出 `dist/macos/photo-organizer-v<版本>-macos-universal.zip`（压缩包名是 ASCII，因为 GitHub 发 Release 时会把非 ASCII 文件名吃掉；里面的 `.app` 仍是中文名）。

首次打开若被 Gatekeeper 拦住（未用开发者证书签名），右键 →「打开」，或执行 `xattr -dr com.apple.quarantine "照片智能归档.app"`。要分发给别人并免掉这一步，需要 Apple Developer 证书做正式签名 + 公证。

## 云端编译（GitHub Actions）

没有 Windows 或 Mac 环境也能拿到成品：仓库里带 `.github/workflows/build-release.yml`，推代码就自动编 **Windows exe** 和 **macOS 通用版 `.app`**。

仓库：<https://github.com/NEONOU0911/photo-organizer-rs>　·　构建记录：<https://github.com/NEONOU0911/photo-organizer-rs/actions>

**两个构建任务 + 一个发布任务**

| 任务 | Runner | 产出 |
| --- | --- | --- |
| `Windows x64 编译 exe` | `windows-latest` | `photo-organizer-v<版本>-windows-x64.exe`（单文件，图标已内嵌） |
| `macOS 编译通用版 .app` | `macos-15` | `photo-organizer-v<版本>-macos-universal.zip`（内含 Intel + Apple Silicon 二合一 `.app`） |
| `发布到 Release` | `ubuntu-latest` | 仅在打 `v*` 标签时运行，把上面两个产物一起挂到 Release |

**触发条件**

| 动作 | 结果 |
| --- | --- |
| push 到任意分支 | 两个任务并行跑一次，产物挂在该次运行的 Artifacts 里 |
| 在 Actions 页面点「Run workflow」 | 手动跑一次 |
| 推 `v*` 标签（如 `v1.2.2`） | 除 Artifacts 外，两个产物自动发到 Release 页面 |

**拿产物**（两种方式）：

1. **Release 页（推荐）**：仓库右侧 `Releases` → 最新一版，直接下 `photo-organizer-v<版本>-windows-x64.exe` 和 `photo-organizer-v<版本>-macos-universal.zip`，不用登录 GitHub。
2. **Actions 页**：仓库 → Actions → 左侧「发行版构建」→ 点最新那次运行 → 页面底部 `Artifacts`，分别下 `photo-organizer-windows-x64`、`photo-organizer-macos-universal`。这一份需要登录，而且会被打成一个外层 zip。

macOS 那份解开（外层 + `ditto` 内层共两层）得到 `照片智能归档.app`：用访达双击解压即可；命令行请用 `ditto -x -k <zip>`（中文名按 UTF-8 存，个别系统的 `unzip` 会显示乱码）。

**资产命名为什么是英文**：GitHub 上传 Release 资产时会把非 ASCII 文件名吃掉（实测中文部分会被整段删掉，只剩 `-v1.2.2-macos-universal.zip` 这种残名），所以压缩包和 exe 都用 ASCII 名；程序本身的名称、窗口标题、`.app` 包名仍是中文「照片智能归档」。

**第一次推送**（本仓库已初始化好 `main` 分支和 `.gitignore`，`target/`、`dist/`、根目录的 exe / zip 都不会入库）：

```bash
git remote add origin https://github.com/<你的账号>/<仓库名>.git
git push -u origin main
```

workflow 里做了这些事：

- Windows 任务跑 `windows-latest`：`cargo test --release`（23 个用例）→ `cargo build --release` → 复制成带版本号的 exe，`build.rs` + `icon/app.ico` 负责把图标写进 exe 资源
- macOS 任务跑 `macos-15`（Apple Silicon），同时装 `aarch64-apple-darwin` 与 `x86_64-apple-darwin` 两个目标，Xcode 能交叉链接 x86_64，所以一个 runner 就够
- macOS 侧先跑同一套测试，再复用 `packaging/macos/build_app.sh`，本地和云端只有一套打包逻辑；打包后 `lipo -info` 打印架构做核对
- `publish` 任务用 `needs: [windows, macos]` 等两个构建都成功，再统一下载产物发 Release，避免两个任务同时去改同一个 Release
- 缓存 `target` 目录，第二次之后的构建会快不少
- 同一分支的新推送会取消上一次未完成的运行（`concurrency`）

> 关于 runner 标号：一开始用的是 `macos-14`，会出现「运行刚创建就被取消、0 个步骤、没分配 runner」的现象——那个镜像已经在云端下线了。同一份代码换成 `macos-15` 后一次通过，所以现在固定用 `macos-15`。若以后 `macos-15` 也下线，把 `runs-on` 改成 `macos-latest` 即可。

注意两点：公开仓库的 Actions 免费；私有仓库按分钟计费（macOS runner 倍率较高）。另外是 ad-hoc 签名、没做公证，别人下载后首次打开仍需右键 →「打开」。

## 版本记录

- **v1.2.2**（2026-12-29）macOS 默认源目录改为 `.app` 所在文件夹（不再固定在 `~/Pictures`），把 app 拖进照片文件夹即可直接归档；补 3 个单元测试覆盖 `.app` 包路径解析（含卷根、非 `.app` 目录误判）。云端构建扩成双平台：同一套 workflow 同时产出 Windows exe 与 macOS 通用版 `.app`，打标签时一起发到 Release。
- **v1.2.1**（2026-12-29）加 GitHub Actions 云端构建：推代码即编译 Intel + Apple Silicon 通用版 `.app`，产物挂 Artifacts，打 `v*` 标签自动发 Release；仓库初始化 `main` 分支与 `.gitignore`，压缩包名带上版本号。
- **v1.2.0**（2026-12-29）支持 macOS：窗口尺寸改为运行时按显示器校正、字体按 .ttc 序号取字重（PingFang / Hiragino）、`app.icns` 图标、`packaging/macos/build_app.sh` 一键产出 Intel + Apple Silicon 通用版 `.app`；`windows_subsystem`、`winresource` 等 Windows 专属项改为条件编译。
- **v1.1.1**（2026-12-29）「开始归档」按钮改回单一主色（去掉右侧补色带），进度条头部也统一为主色，不再有双色拼接；第二色只保留在卡片标题的小色条上。
- **v1.1.0**（2026-12-29）新增 6 套外观皮肤（3 套邻近色 + 3 套互补色），右上角「外观」面板一点即换、立即生效并记住选择；配色从写死常量改为 `Palette` 结构 + 运行时读取，新增作者的皮肤只需加一条数据。
- **v1.0.4**（2026-12-28）适配屏幕分辨率与显示缩放：按工作区 + DPI 自动定初始尺寸、自适应最小尺寸，侧栏/日志/预览随窗口宽高联动收缩，矮窗口时「开始归档」自动置顶。
- **v1.0.3**（2026-12-28）修掉「点『确认开始』但文件没动」：原来的弹窗在调用任务入口**之前**就把待执行任务清空了，导致真正启动时取不到参数、静默返回（弹窗正常关闭，看起来像没执行）。现在改为先取出任务再启动，并且当源目录内容已变化时明确提示「正在重新读取…」后自动继续。已用真实鼠标点击端到端验证：移动模式下源目录清空、文件按拍摄日期落到 `年\年月日\`。
- **v1.0.2** 预览与归档统一只看源目录当前层；日期改用 EXIF 拍摄时间（缺失才回退修改时间）；exe 内嵌图标资源。

## 已知说明

- 只扫描源目录当前层的图片，子文件夹里的内容请先把源目录切过去
- 拍摄时间从 EXIF 读取，JPEG / TIFF / 大部分基于 TIFF 的 RAW 可读；PNG、HEIC、GIF 等没有可解析 EXIF 的文件会回退到修改时间
- 「去掉前缀 `_`」只处理文件名**开头连续**的下划线，不会动中间部分
- 移动模式优先用同盘 `rename`（瞬间完成），跨盘时自动退化为「复制 + 删源」
- 图标已写入 exe 资源；若资源管理器仍显示旧图标，按 `F5` 刷新或把 exe 换个位置即可
