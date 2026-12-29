# WeClean / 微信桌面端智能清理工具

**中文** · [English](README.en.md)

WeClean 是面向 **macOS 与 Windows** 的微信桌面端智能缓存清理工具。它用共享的 Rust 核心库完成路径发现、安全分类、保留策略与清理执行，并提供：

- 轻量 **Tauri v2** 桌面托盘应用（默认中文界面）
- 可独立运行的命令行工具 `weclean`，便于无界面自动化

本仓库是原生桌面应用代码，正式目标平台是 macOS 与 Windows。Linux 可用于开发核心库与 CLI。

## 项目定位

微信桌面端会在本机积累小程序缓存、系统缓存、日志和临时文件。WeClean 只处理这些可清理分类，并在扫描与删除前反复校验路径，避免误伤聊天记录、账号数据和用户保存文件。

核心库不依赖 GUI。CLI 与桌面端共用同一套流程：

1. 发现微信 3.x / 4.x 数据目录
2. 仅收集小程序缓存、系统缓存、日志、临时文件与用户自定义路径
3. 应用硬编码保护名单、保留天数、白名单与体积 / 剩余空间阈值
4. 默认 dry-run 预览；真正清理时默认移入系统回收站 / 废纸篓
5. 将结果写入 JSON 清理历史

## 核心特性

### 路径发现

扫描时按当前平台探测微信数据目录。Linux 开发机会同时探测 macOS 与 Windows 布局，便于本地测试。

**macOS**

- `~/Library/Containers/com.tencent.xinWeChat/Data/`
- `.../Library/Application Support/com.tencent.xinWeChat/`
- `.../Library/Caches/`、`.../Caches/`
- 微信 4.x 小程序运行时：`Data/.wxapplet/` 下的 `Applet`、`WMPF`、`packages`、`WmpfCache`、`WeAppOld`、`cache`、`web`、`xlog`
- `Documents/app_data/radium/WmpfCache`、`Documents/cacheDir`
- `Documents/xwechat_files/<account>/temp|cache`
- 日志与临时目录：`Library/Logs`、`tmp`

**Windows**

- `%USERPROFILE%\Documents\WeChat Files\`（含 `Applet`、`WMPF`、`WeChatAppEx`，以及各账号下的 `Applet`）
- `%APPDATA%\Tencent\WeChat\`（`log` / `logs` / `temp`，以及 `XPlugin` 中的 cache / log / temp）
- 微信 4.x：`%APPDATA%\Tencent\xwechat\`（日志、`radium` 缓存与小程序目录、网页 profile 缓存、`xplugin`）
- `%USERPROFILE%\xwechat_files\<account>\temp|cache`
- `%LOCALAPPDATA%\Temp\WeChat Files`
- 用户自定义路径

`XPlugin` / `xplugin` 只收集其中的缓存、日志和临时目录，不会把插件运行时本身当作可删目标。自定义路径必须是绝对路径，且会先解析 `..` 与真实路径。相对路径、符号链接、用户主目录、文档、桌面、WeClean 自身配置目录，以及无法识别为微信数据位置的路径，都会被拒绝。

### 零聊天记录丢失的安全保护

以下规则写死在 `crates/core` 中，**不能通过配置关闭**。即使用户把自定义路径误指向这些位置，保护检查仍会拦截。

受保护目录名（大小写不敏感）：

- 聊天数据：`Msg`、`db_storage`
- 用户保存文件：`FileStorage`、`file_storage`
- 账号凭据与配置：`login`、`config`、`all users`、`all_users`、`sqlite`
- 其他敏感目录：`backup`、`head_imgs`、`keyvalue`、`mmappedkv`、`newmmappedkv`、`preferences`

受保护文件：

- 聊天数据库：`MSG*.db`、`*.db`、`*.sqlite`、`*.sqlite3`，以及 `-wal` / `-shm` / `-journal` 附属文件
- 可执行文件与动态库：`.exe`、`.dll`、`.dylib`、`.so`、`.msi`、`.sys`、`.ocx`

额外约束：

- 目录遍历不跟随嵌套符号链接；若缓存根目录本身是符号链接，则整棵目标跳过，避免走出微信目录
- 删除前再次确认路径落在已发现的微信根目录或已校验的自定义路径内，并检查从文件到根目录之间没有符号链接
- 遍历时遇到受保护目录会立即停止向下
- 安全模型与对抗性测试说明见 [SECURITY.md](SECURITY.md)

### 保留策略、阈值与删除方式

- 保留最近 N 天访问过的小程序（默认 7 天）
- 可按小程序 AppID 加入白名单
- 可设置“可清理缓存超过 X MB”或“磁盘剩余低于 Y GB”才触发清理；两个阈值都未设置时允许清理，任一条件满足即可清理
- CLI 可用 `--ignore-thresholds` 忽略阈值
- 默认 **dry-run 预览**，不删除任何文件
- 真正清理时默认 **移入回收站 / 废纸篓**；永久删除需显式开启
- 回收站操作失败时不会自动改成永久删除

配置与历史默认写在：

- macOS：`~/Library/Application Support/WeClean/`（`config.json`、`history.json`）
- Windows：`%APPDATA%\WeClean\`

## 项目结构

```
WeClean
├── crates/core          共享核心：发现 / 防护 / 扫描 / 清理 / 历史 / 计划任务导出
├── crates/cli           独立 CLI：scan、clean、schedule-export、history
├── apps/desktop         Tauri v2 + React + TypeScript + Vite 托盘 GUI
├── .github/workflows    CI 与发布工作流
└── LICENSE              Apache License 2.0
```

桌面端功能包括：系统托盘（打开窗口、扫描、退出；关闭窗口时隐藏到托盘）、按分类展示占用、dry-run 预览与清理、保留策略编辑、每周计划导出，以及清理历史查看。

## 快速上手

### 依赖

- Rust stable
- Node.js 20+（CI 使用 Node.js 22）
- macOS：Xcode Command Line Tools
- Windows：Microsoft C++ Build Tools 与 WebView2

### CLI 常用命令

在仓库根目录可用 `cargo run -p weclean -- ...` 直接调用；安装后把下面的 `weclean` 换成实际可执行文件即可。

```bash
# 扫描占用
weclean scan
weclean scan --json

# 预览（默认行为，不删除文件）
weclean clean --dry-run

# 执行清理（默认移入回收站）
weclean clean --apply

# 永久删除（需明确指定）
weclean clean --apply --permanent

# 忽略体积 / 剩余空间阈值
weclean clean --apply --ignore-thresholds

# 导出每周计划：默认周三 10:00
weclean schedule-export --platform macos --weekday 3 --hour 10 --minute 0 --output ~/Library/LaunchAgents/app.weclean.desktop.plist
weclean schedule-export --platform windows --weekday 3 --hour 10 --minute 0 --output WeClean.xml --powershell

# 查看历史
weclean history
```

`clean` 在未传入 `--apply` 时一律按 dry-run 处理。`--apply` 与 `--dry-run` 不能同时使用。`schedule-export` 仅支持 `macos` 与 `windows`。

本地开发示例：

```bash
cargo run -p weclean -- scan
cargo run -p weclean -- clean --dry-run
```

### 桌面端开发与打包

```bash
cd apps/desktop
npm install
npm run tauri dev
```

```bash
# macOS
cd apps/desktop
npm install
npm run tauri build -- --target aarch64-apple-darwin
npm run tauri build -- --target x86_64-apple-darwin

# Windows
cd apps/desktop
npm install
npm run tauri build -- --target x86_64-pc-windows-msvc
```

GitHub Actions 发布工作流见 [`.github/workflows/release.yml`](.github/workflows/release.yml)，会构建 macOS arm64 / x64 与 Windows x64 的 CLI 和桌面安装包。

## 本地测试

```bash
# 格式、静态检查与 Rust 工作区测试
cargo fmt --all -- --check
cargo clippy --workspace --exclude weclean-desktop --all-targets -- -D warnings
cargo test --workspace --exclude weclean-desktop

# 前端类型检查与构建
cd apps/desktop
npm ci
npm run typecheck
npm run build
```

对抗性安全用例在 `crates/core/tests/adversarial_safety.rs`，覆盖符号链接根目录、嵌套符号链接逃逸、`..` 自定义路径、过宽路径、SQLite 附属文件，以及回收站失败后不得改永久删除。

CI 会执行格式检查、Clippy（warnings as errors）、`cargo audit`、Rust 测试，以及桌面端 TypeScript 类型检查 / 构建 / Clippy。详见 [`.github/workflows/ci.yml`](.github/workflows/ci.yml)。

## 使用注意

- 清理前请先退出微信，避免文件占用导致部分失败
- 首次在真实环境使用时，请先执行 `clean --dry-run` 核对预览列表
- 回收站模式依赖系统废纸篓 / Recycle Bin

## 开源协议

本仓库以 [Apache License 2.0](LICENSE) 发布。
