<div align="center">

<img src="./app/src-tauri/icons/128x128.png" width="96" alt="Helm 图标" />

# Helm

**个人 PC 控制中心 · 开机即全屏的第一屏**

开机就是你的驾驶舱：今天要做什么、机器什么状态、剪贴板里有什么、日历下一场会是什么——一眼看完。
基础工作在这里完成，复杂任务从这里交给个人 Agent 去跑，每一步都看得见、可审批、能撤回。

[![Release](https://img.shields.io/github/v/release/gavinduan/helm?style=flat-square&label=release)](https://github.com/gavinduan/helm/releases)
[![Platform](https://img.shields.io/badge/platform-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-2ea44f?style=flat-square)](#平台支持)
[![Tauri 2](https://img.shields.io/badge/Tauri-2-24C8DB?style=flat-square)](https://tauri.app)
[![License](https://img.shields.io/badge/license-MIT-blue?style=flat-square)](./LICENSE)

![Helm 首屏](./prototype/shot-final-dashboard.png)

</div>

## 这是什么

Helm 是一个**本地优先**的跨平台桌面应用（Windows / macOS / Linux）：一个全屏的首屏仪表盘 + 一套真能落库的个人效率工具 + 一个带审批、记忆和撤销的个人 Agent。

- **数据全在本地**：SQLite（WAL + FTS5），Windows 存在 `%APPDATA%\Helm\app.db`（macOS / Linux 存在各自的应用数据目录）；API Key 放系统凭据管理器（Windows 凭据管理器 / macOS 钥匙串 / Linux 内核 keyutils），不进数据库。
- **不是聊天窗**：Agent 有状态机、计划、记忆、工具权限与「动手前先告诉你将改什么」的干跑。
- **安静但趁手**：键盘优先，几乎每个动作都有快捷键；界面可深色 / 亮色 / 跟随系统，支持中英双语。

## 功能亮点

| | 能力 | 说明 |
| --- | --- | --- |
| 🧭 | **首屏驾驶舱** | 9 张卡片（时钟、今天、系统与天气、速记、速达、Agent、剪贴板、日历、专注）落在 12 列栅格上：拖拽排序、改宽、移除、卡片库、4 套预设；改一下就自动保存，并能一键「撤销本次」。 |
| 📝 | **速记** | Markdown 编辑器、自动保存；文件夹树（最多 5 层）、六色标签、置顶、分页与中文子串搜索；`[[标题]]` 与 `[[#标签]]` 双链补全、反向链接；「最近删除」回收站可逐条恢复或清空。 |
| ✅ | **待办** | 截止日期、优先级、提醒（1 小时后 / 明早 09:00 / 自定义提前量）；重复规则支持每天 / 工作日 / 每周 / 每月 / 每年，完成自动生成下一次；也可在日历里直接拖拽改期。 |
| 🚀 | **速达（Apps）** | 扫描开始菜单、提取真实图标、模糊搜索、一键启动；已运行则切到前台；支持手动添加绿色软件（可选启动参数与工作目录，不填时默认在程序自己所在目录跑）、拖入导入、改名换路径；任意条目可设别名、置顶、隐藏。 |
| 📋 | **剪贴板** | 文本与图片历史、固定、暂停监听、搜索；「清理建议」按纯本地规则分组（疑似敏感信息 / 手机号 / 过旧 / 超大 / 堆积），勾选后一次批删；`Ctrl+Shift+V` 在任意应用里弹出快速粘贴面板。 |
| 📅 | **日历** | 周视图与月视图、全天行；日程带提前提醒；待办按截止日铺进日历；周视图定时块拖动改时间 / 跨列换日 / 15 分钟吸附 / 拖底边调时长，全天与月视图也能拖着改期。 |
| 🍅 | **专注** | 25 分钟计时与全屏遮罩，专注中挡下全部通知；按天累计的打断 / 放弃 / 完成统计、连续天数与近 14 天柱状图。 |
| 🤖 | **个人 Agent** | 44 个原生工具按需加载、MCP 客户端、计划与分步时间线；审批卡附「将改什么」干跑；失败会解释原因并给下一步、连败可「换个做法」、写工具幂等重放；中断 / 超时 / 等待中各有状态；停住后 24 小时内可「接着做」。 |
| 🔍 | **全局搜索与命令面板** | `Ctrl+K`：FTS5 + LIKE 统一检索六类内容、动作与 Agent 兜底；每页 20 条「加载更多」、`Ctrl+Enter` 只读预览、最近搜索；支持「加一条 …」加待办、「记一条 …」记速记的快捷录入。 |
| 🧠 | **记忆 · 技能 · 扩展** | 核心 / 归档 / 候选三层记忆可搜索、编辑、转正；内置技能可运行；`extensions/<slug>/EXTENSION.md` 写自己的常驻指令注入 Agent。 |
| 🧩 | **截图、贴图与回滚** | `Ctrl+Shift+A` 框选截图，可复制、贴到桌面或保存；Agent 的写操作带撤销账本；变更面板汇总每轮改动，可一键回滚。 |
| ☁️ | **备份、同步与更新** | 整目录备份与恢复、全部数据导出 / 导入 JSON、端到端加密云同步（PBKDF2 + XChaCha20-Poly1305）；手机看板局域网扫码只读查看；自动更新走 Ed25519 签名清单 + SHA-256 校验。 |

## 下载安装

到 [Releases](https://github.com/gavinduan/helm/releases) 下载最新版本：

| 平台 | 架构 | 产物 |
| --- | --- | --- |
| Windows | x64 | `Helm_<版本>_x64-setup.exe` 安装包；`Helm_<版本>_x64.exe` 免安装版 |
| Windows | arm64 | `Helm_<版本>_arm64-setup.exe` 安装包；`Helm_<版本>_arm64.exe` 免安装版 |
| macOS | Apple Silicon / Intel | `.dmg` 磁盘映像（内含 `Helm.app`） |
| Linux | x64 | `.deb` 安装包、`.AppImage` 便携镜像 |

每个 Release 还附带 `SHA256SUMS.txt` 校验和，以及签名更新清单 `feed.txt`（arm64）与 `feed-x64.txt`（x64）：在 **设置 → 通用 → 更新** 填对应清单的 Release 下载地址即可检查更新（清单用开发密钥签名，正式发布前按 [docs/UPDATE.md](./docs/UPDATE.md) 换钥匙）。

**Windows 安装包**是自绘的 NSIS 安装器：装到当前用户目录 `%LOCALAPPDATA%\Programs\Helm`，创建开始菜单快捷方式与卸载项，不需要管理员权限。

> 免安装版（裸 exe）可以直接双击运行；在 exe 同目录放一个名为 `portable` 的空文件即进入便携模式，数据落在 `exe\data`。

## 快速上手

1. 首次启动是全屏的第一屏。首次引导会带你填模型 API Key（默认指向 [DeepSeek 官方 API](https://platform.deepseek.com)，模型 `deepseek-chat`；也可以稍后在 **设置 → Agent** 换成任意 OpenAI 兼容端点）。
2. 首屏右上角点 **编辑布局** 调整卡片；侧栏进入 **速记 / 待办 / 日历 / 速达 / 剪贴板 / 专注**。
3. 按 `Ctrl+K` 打开命令面板，直接输入要用的动作或搜索内容。
4. 在 Agent 卡片里写一句话，剩下交给它——每个需要审批的动作都会先告诉你「将改什么」。
5. 按 `Esc` 退出全屏回到窗口，`F11` 随时切换全屏。

## 快捷键

| 按键 | 作用 |
| --- | --- |
| `Ctrl+Shift+Space` | 全局显示 / 隐藏 Helm（可在设置里开关） |
| `Ctrl+Shift+A` | 框选截图 |
| `Ctrl+Shift+V` | 在任意应用里快速粘贴 |
| `Ctrl+K` | 打开命令面板 / 全局搜索 |
| `Ctrl+.` | 停止当前正在跑的 Agent 任务 |
| `Ctrl+S` / `Ctrl+N` | 速记：保存 / 新建 |
| `Esc` / `F11` | 退出全屏 / 切换全屏 |
| `Ctrl+Shift+G` | 打开最近任务 |
| `G` 序列 | `G H` 首屏 · `G M` 记忆 · `G S` 技能 · `G T` 最近任务（2.6 秒内连按） |
| `Ctrl` `+` / `-` / `0` | 界面缩放 |

键位表在 **命令面板 → 键位表** 里可搜索、可改键。

## 平台支持

| 平台 | 状态 |
| --- | --- |
| **Windows 10 / 11（x64 / arm64）** | 完整支持：全屏启动、速达拉起与图标、剪贴板监听与快速粘贴、截图贴图、定位、开机自启与系统托盘。Release 产物由 CI 在 Windows runner 上构建；同源代码的本地 arm64 构建已在本机做过静默安装 / 卸载验证。 |
| **macOS（Apple Silicon / Intel）** | v0.99 起主体系统集成已补齐：速达扫描 `/Applications`、`/System/Applications`、`~/Applications` 的 `.app`（读 `Info.plist` 找可执行文件），`open` 拉起，`sips` 把 `.icns` 转成 PNG 图标（失败退占位图）；剪贴板 `pbcopy` / `pbpaste` / `osascript` 监听与写入；快速粘贴用 `osascript` 模拟 ⌘V（首次需在「系统设置 → 隐私与安全性 → 辅助功能」授权）；截屏用 `screencapture`；窗口列表用 `lsappinfo`；开机自启写 `~/Library/LaunchAgents` 的 launchd plist；定位走 IP 反查；凭据存钥匙串。CI 在 macOS runner 上跑 `cargo test --lib` 与 `.app` / `.dmg` 打包；**尚未在 macOS 真机上逐项运行验收**。 |
| **Linux（x64）** | v0.99 起主体系统集成已补齐：速达扫描 XDG 数据目录的 `.desktop`（解析 `[Desktop Entry]` 的 `Name` / `Exec` / `Icon` / `Terminal` / `Categories`），`gio launch` / `xdg-open` 拉起，图标按 `Icon=` 在 hicolor 等主题目录查找 PNG / SVG 并用 `rsvg-convert` 渲染；剪贴板 Wayland 用 `wl-copy` / `wl-paste`，X11 用 `xclip` / `xsel`；快速粘贴 X11 用 `xdotool`、Wayland 用 `wtype`；截屏按 `grim` / `scrot` / `gnome-screenshot` / `import` / `xfce4-screenshooter` / `spectacle` 依次尝试（Wayland 原生窗口下 xdotool 受限）；窗口列表用 `wmctrl`；开机自启写 `~/.config/autostart/helm.desktop`（XDG）；凭据存内核 keyutils。CI 在 Linux runner 上跑 `cargo test --lib` 与 `.deb` / `.AppImage` 打包；**尚未在 Linux 真机上逐项运行验收**，缺少相应命令行工具时会返回中文提示并优雅降级。 |

## 技术栈

- **壳与运行时**：Tauri 2 · Rust 2021（`rusqlite` bundled、`sysinfo`、`ureq`、`ed25519-dalek`、`chacha20poly1305` 等）
- **界面**：Vue 3 · TypeScript · Vite 6，无 UI 框架，全部设计 token 自绘
- **存储**：SQLite WAL + FTS5，迁移 `M0001`–`M0024`（自动升级）；API Key 走系统凭据管理器
- **测试与校验**：Rust 单元测试本地 Windows 400 项通过（v0.99.0 时三平台 CI 为 Windows 395 / macOS 386 / Linux 386，差异来自 Windows 专属的 `.lnk` / PE 图标等单测）；前端 `vue-tsc --noEmit` + 17 个纯函数自测模块（992 项断言）；`cargo test --lib` 在三平台 CI 上跑，`vue-tsc` 与五平台构建校验也都在 CI 里跑

## 从源码运行

**前置**：Node.js 20+、Rust 稳定版（≥ 1.77）；Windows 需 MSVC 工具链与 WebView2，Linux 需 WebKit2GTK 4.1 开发包（见下方 CI 工作流里的 apt 列表），macOS 需 Xcode Command Line Tools。

```bash
git clone https://github.com/gavinduan/helm.git
cd helm/app
npm ci            # 安装前端依赖
npm run tauri dev # 以开发模式启动桌面应用（Vite + Tauri）
```

### 构建安装包

```bash
cd helm/app
npm run tauri build -- --no-bundle   # 只编译 release 可执行文件
node src-tauri/installer/build-installer.mjs   # Windows：用自绘 NSIS 脚本打安装包（需要 makensis）
# 或直接走 Tauri 默认打包（deb / appimage / dmg 等）：
npm run tauri build
```

> CI 发布流程在 [`.github/workflows/release.yml`](./.github/workflows/release.yml)：推送 `v*` 标签（或手动触发）会为 Windows x64 / arm64、macOS arm64 / x64、Linux x64 构建发行版，并自动创建 GitHub Release。

### 测试

```bash
cd helm/app
npx vue-tsc --noEmit                 # 前端类型检查
node src/lib/failInfo.ts              # 任一纯函数自测模块，直接 node 运行
cargo test --manifest-path src-tauri/Cargo.toml --lib   # Rust 单元测试
```

## 目录结构

```text
helm/
├── app/                         # Tauri 2 真身
│   ├── src/                     # Vue 3 前端
│   │   ├── views/               # 页面：总览 / 速记 / 待办 / 速达 / 剪贴板 / 日历 / 专注 / 设置 / 快速粘贴 / 贴图
│   │   ├── cards/               # 首屏 9 张卡片
│   │   ├── components/          # 抽屉、命令面板、通知、记忆、技能、变更、托盘停靠栏等
│   │   ├── lib/                 # 纯函数模块（自测）与 IPC 封装
│   │   └── styles/              # 设计 token（深色 / 亮色两套皮肤）
│   └── src-tauri/
│       ├── src/                 # Rust：db / commands / agent / llm / mcp / notes / todos / events / sync / updates …
│       ├── installer/           # 自绘 NSIS 安装脚本与打包脚本
│       └── tauri.conf.json      # 窗口、打包与图标配置
├── docs/                        # 产品、设计、Agent、工具与架构文档
│   ├── PRODUCT.md
│   ├── DESIGN.md
│   ├── AGENT.md
│   ├── TOOLS.md
│   ├── ARCHITECTURE.md
│   ├── UPDATE.md                # 自动更新清单格式与签名说明
│   └── CHANGELOG.md             # 逐版本更新日志（v0.3 → 当前）
├── prototype/                   # 单文件可点击原型（index.html）与设计截图
├── .github/workflows/           # CI 与多平台发行工作流
├── LICENSE                      # MIT
└── README.md
```

## 文档

| 文档 | 内容 |
| --- | --- |
| [更新日志](./docs/CHANGELOG.md) | 每个版本做了什么、验证了什么、已知限制 |
| [架构说明](./docs/ARCHITECTURE.md) | 模块划分、数据模型、Agent 运行时、各版本落地记录 |
| [产品定义](./docs/PRODUCT.md) | 用户、核心循环、范围、指标与验收 |
| [设计系统](./docs/DESIGN.md) | token、组件、布局编辑器、Agent 组件规范 |
| [Agent 规范](./docs/AGENT.md) | 状态机、记忆、工具契约、审批与触发器 |
| [工具目录](./docs/TOOLS.md) | 44 个原生工具：分组、契约、权限 |
| [自动更新](./docs/UPDATE.md) | 签名更新清单格式与校验流程 |
| [应用说明](./app/README.md) | 真身功能表、源码结构、已知缺口 |
| [贡献指南](./CONTRIBUTING.md) | 跨平台开发约定（v0.99.0 起所有改动兼顾 Windows / macOS / Linux）与提 PR 检查清单 |

`prototype/index.html` 是早期用浏览器打开即可点的设计原型，保留了完整交互演示；真身在 `app/`。

## 参与贡献

欢迎 Issue 与 Pull Request。提交前请确保：

- `npx vue-tsc --noEmit` 通过；改动纯函数时同步更新它内嵌的自测断言；
- `cargo test --manifest-path src-tauri/Cargo.toml --lib` 通过；
- 新功能在 [更新日志](./docs/CHANGELOG.md) 或相关文档里写明行为与已知限制。

贡献代码前请先读 [跨平台开发约定](./CONTRIBUTING.md)：**以 v0.99.0 为基准，之后每个改动都要同时兼顾 Windows / macOS / Linux**，不能只在其中一个平台可用。

## 致谢与许可

- 灵感来自 x-hub 等个人效率面板的探索，Helm 想做的是一块更聚焦、更像「第一屏」的驾驶舱。
- 以 [MIT License](./LICENSE) 开源，© 2026 GavinDuan。可自由使用、修改、分发与商用，保留版权与许可声明即可。
