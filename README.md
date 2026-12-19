# WeClean / 微信桌面端智能清理工具

WeClean 是面向 **macOS 与 Windows** 的微信桌面端缓存清理工具。它使用共享的 Rust 核心库完成路径发现、安全分类、保留策略与清理执行，并提供：

- 轻量 **Tauri v2** 桌面托盘应用（默认中文界面）
- 可独立运行的命令行工具 `weclean`，便于无界面自动化

本仓库是原生桌面应用代码，不包含 Web 站点发布。

## 架构

```
WeClean
├── crates/core          共享核心：发现 / 防护 / 扫描 / 清理 / 历史 / 计划任务导出
├── crates/cli           独立 CLI：scan、clean、schedule-export
└── apps/desktop         Tauri v2 + React + TypeScript + Vite 托盘 GUI
```

核心库不依赖 GUI。CLI 与桌面端都通过同一套 API 调用：

1. 发现微信 3.x / 4.x 数据目录
2. 仅收集小程序缓存、系统缓存、日志、临时文件与用户自定义路径
3. 应用硬编码保护名单、保留天数、白名单与体积阈值
4. 默认 dry-run 预览；真正清理时默认移入系统回收站
5. 将结果写入 JSON 清理历史

## 安全设计（零聊天丢失）

以下规则写死在 `crates/core` 中，**不能通过配置关闭**：

- 永不删除聊天数据库与目录：`Msg/`、`msg/`、`MSG*.db`、`*.db`、`*.sqlite`、`db_storage/`
- 永不删除账号凭据与配置：`login/`、`config/`、`all_users/`、`sqlite/`
- 永不删除用户保存文件：`FileStorage/` 以及账号目录中的用户文档
- 永不删除可执行文件与动态库：`.exe`、`.dll`、`.dylib`、`.so`
- 不跟随符号链接，删除前再次校验路径必须落在已发现的微信根目录内
- 即使用户把自定义路径误指向账号目录或 `Msg/`，保护检查仍会拦截

智能保留策略：

- 保留最近 N 天访问过的小程序（默认 7 天，可改为 14 天等）
- 可设置“缓存超过 X MB”或“磁盘剩余低于 Y GB”才触发清理
- 可按小程序 AppID 加入白名单
- 默认 **先预览再清理**，默认 **移入回收站 / 废纸篓**，永久删除需显式开启

## 支持的路径

### macOS

- `~/Library/Containers/com.tencent.xinWeChat/Data/Library/Application Support/com.tencent.xinWeChat/`
- `~/Library/Containers/com.tencent.xinWeChat/Data/Library/Caches/`
- `~/Library/Containers/com.tencent.xinWeChat/Data/Caches/`
- 微信 4.x 小程序运行时：`Data/.wxapplet/`（`Applet`、`WMPF`、`packages`、`xlog` 等）
- 日志与临时目录：`Library/Logs`、`tmp`
- 用户自定义路径

### Windows

- `%USERPROFILE%\Documents\WeChat Files\`（含 `Applet`、账号下 `Applet`）
- `%APPDATA%\Tencent\WeChat\`（`XPlugin` 中的 cache/log/temp、日志目录）
- 微信 4.x：`%APPDATA%\Tencent\xwechat\`、`%USERPROFILE%\xwechat_files\<account>\temp|cache`
- `%LOCALAPPDATA%\Temp\WeChat Files`
- 用户自定义路径

`XPlugin` 只清理其中的缓存、日志和临时目录，不会删除插件运行时本身。

## CLI 用法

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

# 导出每周计划：默认周三 10:00
weclean schedule-export --platform macos --weekday 3 --hour 10 --minute 0 --output ~/Library/LaunchAgents/app.weclean.desktop.plist
weclean schedule-export --platform windows --weekday 3 --hour 10 --minute 0 --output WeClean.xml --powershell

# 查看历史
weclean history
```

配置与历史默认写在：

- macOS：`~/Library/Application Support/WeClean/`
- Windows：`%APPDATA%\WeClean\`

## 桌面端功能

- 系统托盘：打开窗口、扫描、退出；关闭窗口时隐藏到托盘
- 按分类展示磁盘占用
- 一键 dry-run 预览与清理
- 保留策略编辑：天数、阈值、白名单、自定义路径、永久删除开关
- 每周计划：例如每周三 10:00，可导出 launchd plist 或 Windows 任务计划
- 清理历史查看

## 构建说明

### 依赖

- Rust stable
- Node.js 20+
- macOS：Xcode Command Line Tools
- Windows：Microsoft C++ Build Tools 与 WebView2
- Linux 仅用于开发核心库 / CLI；桌面端正式目标是 macOS 与 Windows

### 测试与编译

```bash
cargo test
cd apps/desktop
npm install
npm run build
```

### 运行 CLI

```bash
cargo run -p weclean -- scan
cargo run -p weclean -- clean --dry-run
```

### 运行桌面端

```bash
cd apps/desktop
npm install
npm run tauri dev
```

### 打包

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

GitHub Actions 工作流见 [`.github/workflows/release.yml`](.github/workflows/release.yml)，会构建：

- macOS arm64 / x64
- Windows x64

的 CLI 与桌面安装包。

## 开发注意

- 清理前请先退出微信，避免文件占用导致部分失败
- 首次在真实环境使用时，请先执行 `clean --dry-run` 核对预览列表
- 回收站模式依赖系统废纸篓 / Recycle Bin；失败时不会自动改成永久删除
