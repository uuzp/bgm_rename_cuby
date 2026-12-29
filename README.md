# BGM Rename Cuby v0.6.0-alpha.1

> 本分支是配对预览试用版，以下说明适用于本分支。GitHub 上的 [v0.5.2 正式版](https://github.com/uuzp/bgm_rename_cuby/releases/tag/v0.5.2) 仍按行配对。

用 Bangumi 的正篇集名整理本地番剧。Cuby 保留源文件和原目录，默认给视频创建硬链接，另行复制同名外挂字幕。适合手动核对一部番剧，再让它在后台整理。需要全自动批量处理可参考 [AAA](https://github.com/uuzp/AAA)。

[下载发布版](https://github.com/uuzp/bgm_rename_cuby/releases/latest) · [Bangumi 番组计划](https://bangumi.tv/)

![Cuby 配对预览：缺少第 2 集、两份第 4 集和一份未编号文件](images/preview.png)

## 使用

1. 在「文件整理」页选择「源目录」和「目标目录」。只扫描源目录本层。
2. 检查自动填入的番名，按回车或点「搜索」。右键搜索结果可打开 Bangumi 页面，双击加载该条目的正篇。
3. 载入后自动显示「配对预览」。核对原文件、集号、目标文件名和状态。**预览不会创建文件。**
4. 如需修正，点选一行或用上下键选中，填写集号后按回车或点击「应用」。也可点击「跳过」或「恢复自动」。将鼠标停在集号输入框上，可核对该行完整文件名。
5. 点「确认整理」才会加入任务队列。队列只包含已配对的文件，重试沿用入队时的对应关系。

拖动左上角的 Cuby 标志或顶栏空白处可移动窗口，双击可最大化或还原。目录路径过长时，将鼠标停在路径上可查看完整内容。

### 配对规则

- **按集号（默认）**：从 `E03`、`EP03`、`S01E03`、`[03]`、`第3话`、`番名 - 03` 等常见格式提取编号，对应所选 Bangumi 条目的正篇集号。只有第 1、3 集时，第 3 集仍对应第 3 集。季号不用于自动选择季度，请自行确认条目。
- **重复集号**：同一集的多个版本都暂不执行。例如上图中，选中第 4 集的 720p 版点「跳过」，1080p 版即可配对。未编号、歧义、超出范围的文件也会留待确认。常见 NCOP、NCED、PV、SP 等附加视频默认跳过。
- **按顺序**：点「返回列表」可先拖动左侧文件，再进入预览，切换为「按顺序」。此时按正篇列表位置配对，识别出的附加视频不占位，**缺集不会自动留空**。手动调整或跳过只作用于本行，不顺移后续集号。
- 手动选择跟随文件名，切换模式或重排后仍保留。换源目录或重新搜索会清空之前的选择。预览只核对配对关系，目标同名冲突仍在执行时检查。

### 示例

假设一部 12 集的番剧在 2026 年开播，输入与输出的前两集如下：

```text
源目录/                      目标根目录/番剧名(2026)/
  EP1.mkv                →    ep01 - 第一集标题.mkv
  EP1.sc.ass             →    ep01 - 第一集标题.sc.ass
  EP1.tc.ass             →    ep01 - 第一集标题.tc.ass
  EP2.mkv                →    ep02 - 第二集标题.mkv
  EP2.srt                →    ep02 - 第二集标题.srt
```

- 标题优先用中文，缺少译名时用原文。集号宽度由该条目最大集号决定。
- 视频：mp4、avi、mkv、mov、wmv、flv、webm。字幕：srt、ass、ssa、vtt、sub、idx、sup。
- 字幕与视频主文件名应一致，或追加一段语言标记（如 `.sc`、`.tc`、`.zh-Hans`）。精确同名优先。

### 启动参数和 Windows 右键菜单

```powershell
.\cuby.exe -b "D:\下载\番剧" -a "D:\番剧库"
```

参数只预填路径并打开界面，不直接写入文件。Windows 用户可用管理员权限启动，选好目标目录后点「菜单 → 注册右键菜单」。之后在文件夹上右键选 **Add To Cuby**。更换程序位置或目标目录后请重新注册，移除时用「菜单 → 注销右键菜单」。

## 文件与任务安全

- 硬链接与原视频共享内容。删除其中一个文件名不会删除另一个，但**修改任一链接中的视频内容都会影响原文件**。做种期间勿直接编辑输出视频。
- 检测到跨卷时先询问是否改为复制。复制占用额外空间；网络盘、挂载点或不支持硬链接的文件系统可能无法正确预判。失败时检查卷、权限和空间。
- 不覆盖同名目标。若视频与既有文件冲突，也不会给该视频添加字幕。复制报错时会尝试清理本次新建的不完整文件。
- 重试沿用入队时的源路径、顺序和集名。仅复用该任务有成功记录、路径与文件元数据仍相符的输出，再补做失败项和字幕。不会根据文件大小单独认定成功，也不做全文件内容比对。
- 队列仅在当前会话有效，按顺序执行。正常退出前请等待任务完成，未开始的任务可移除。进度按已处理的视频文件数统计。

## 平台与开发

Windows x86_64 为主要使用平台。发布流程也构建 Linux x86_64、macOS Intel 和 Apple Silicon；非 Windows 下载后如无执行权限，请给对应文件添加执行权限。系统右键菜单仅支持 Windows。

使用 Rust 2024（1.88+）与 FLTK。Windows 需要 MSVC x64 工具链和 Windows SDK；Linux 构建依赖见[发布流程](.github/workflows/release.yml)。首次构建会下载依赖和预编译 FLTK 库。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
```

默认测试不访问 Bangumi。需要实际检查短篇和长篇接口时，可单独运行 `cargo test --locked live_metadata -- --ignored --nocapture`。在 Windows 桌面可运行 `cargo test --locked preview_to_queue -- --ignored`，用临时样本检查预览和队列。

### Windows x64 精简构建

日常开发仍可用上面的 Cargo 命令。Windows 发布流程使用[精简构建脚本](scripts/build_windows.py)：先从 Cargo 锁定的 `fltk-sys` 源码副本编译静态库，再测试和打包。保留 GDI+、SVG、线程及 Rust 标准库，不修改 Cargo 注册表缓存，也不需要用户安装 Python 或 CMake 才能运行成品。

在 **x64 Native Tools Command Prompt**（或已加载 MSVC x64 环境的终端）进入仓库根目录，确认 Git、Rust 和 Windows SDK 可用。以下命令任选一种：

```powershell
# 使用 uv 自动准备指定版本的 CMake 和 Ninja
uv run --script scripts/build_windows.py --test

# 如果已有 Python 3.10+、CMake 3.28+ 和 Ninja
python scripts/build_windows.py --test
```

输出为 `target/windows-lean/release/cuby.exe`，与普通构建的 `target/release/cuby.exe` 分开。首次需要编译 FLTK，后续可复用缓存；`--jobs 2` 可减少并行占用。省略 `--test` 只构建。Windows 的「打开目录」复用系统 Shell，按系统关联打开文件管理器。

要手动检查打开目录，先在 PowerShell 中将 `$env:CUBY_SMOKE_DIR` 设为一个已有的测试目录，再运行 `cargo test --locked open_directory_smoke -- --ignored`。这会实际打开该目录，默认测试不会打开窗口。

### 代码结构

界面资源随可执行文件分发。更换 Logo 时，只需替换 [8 位 RGBA 原图](images/ice-cubes.png)，[构建脚本](build.rs) 会自动生成无损压缩的像素数据。Windows 的文件图标由 [ICO](images/ice-cubes.ico) 单独提供。

| 代码 | 职责 |
| --- | --- |
| [入口](src/main.rs)、[参数](src/cli.rs)、[平台](src/platform.rs) | 启动、命令行、系统集成 |
| [界面](src/ui/mod.rs) | 布局、搜索状态、任务界面与消息分派 |
| [Bangumi](src/bangumi_api/mod.rs) | 元数据、分页、标题格式与平台 HTTP 实现 |
| [文件](src/files.rs) | 目录扫描、自然排序、字幕索引、文件名清理 |
| [集号识别](src/episode_number.rs)、[配对计划](src/pairing.rs)、[配对预览](src/ui/preview.rs) | 识别集号、标记冲突、手动修改和确认 |
| [队列](src/queue.rs) | 任务状态、按序派发、移除与重试 |
| [任务](src/task.rs)、[写入](src/transfer.rs) | 逐集处理、结果汇总、硬链接和复制、重试记录 |

## 致谢

感谢 [Bangumi](https://bangumi.tv/) 及所有维基贡献者提供番剧资料。冰块图标由 [Freepik - Flaticon](https://www.flaticon.com/free-icons/freeze) 提供。

## 更新日志

### v0.6.0-alpha.1 · 配对预览

- 增加按集号匹配、未配正篇汇总、重复集提示、逐行指定与跳过。
- 将预览确认的文件与目标名一起入队，避免漏集后整体错位。字幕与重试使用同一份配对。
- Windows 发布构建按体积优化原生 FLTK，复用系统 Shell 打开目录。

### v0.5.2 · 界面与体积优化

- 冰蓝色界面，源目录和目标目录并排显示，文件与剧集等行高，新增三幅空状态插画。
- 导航和窗口控制共用一行，支持拖动、双击还原及边缘调整大小。任务页区分完成、失败与进行中的进度颜色。
- 构建时无损打包 Logo，精简图像加载与百分比显示代码；继续使用单文件分发。
- 文件配对、硬链接、跨卷复制和字幕处理规则沿用 v0.5.1。

### v0.5.1 · 0.5 系列收尾版

- 整理异步搜索和后台任务队列，修复切换目录后旧请求覆盖当前列表、长篇剧集只显示前 100 集的问题。
- 修复文件顺序不稳定、快速拖动丢失起点、重试未补字幕等问题；跨卷复制前确认，文件数量不一致时提示核对。
- 保留工具栏和侧栏调整；分离界面、队列、文件操作与网络实现，增加回归测试，区分两种 macOS 架构的下载文件。

### v0.5.0
- ✨ 新增：在搜索结果（番剧列表）右键打开 Bangumi 网页
- 🛠️ 优化：大量代码结构重构（事件/状态收敛、去重复、提示一致性）
- 📦 精简：精简依赖与发布体积（Release 配置与构建流程优化）

### v0.4.0
- ✨ 新增右键菜单快捷启动功能(需管理员权限注册)
- ✨ 支持命令行参数预设路径
- ✨ 智能番剧名提取和自动搜索
- ✨ 文件列表支持拖拽排序功能
- 🎯 改为专注单次任务处理模式
- 🛠️ 改进错误提示和状态反馈
- 🎨 优化用户界面和操作流程
- 🔧 移除环境变量依赖，简化配置过程

## 许可证

Licensed under the [MIT](LICENSE) license.
