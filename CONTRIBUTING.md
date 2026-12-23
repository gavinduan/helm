# 跨平台开发约定（Helm）

> 基线：**v0.99.0**。这里的「全平台」指仓库 CI 覆盖的 5 个产物：Windows x64 / arm64、macOS arm64 / x64、Linux x64。

v0.99 把 macOS / Linux 从早期「能编译的桩」补齐为主体系统集成。**从 v0.100 起，所有新功能、修复都要同时兼顾所有平台**——不许再出现「只在 Windows 能用」或「非 Windows 恒返回错误 / 空实现」的代码，除非是平台本身不存在的能力，并且要在代码注释与 [更新日志](./docs/CHANGELOG.md) 里写明原因。

## 每个平台必须这样处理

| 层 | 要求 | 例子 |
| --- | --- | --- |
| Rust `#[cfg(windows)]` 分支 | 非 Windows 必须有**真实实现**（`#[cfg(unix)]`、`#[cfg(target_os = "macos")]`、`#[cfg(target_os = "linux")]`），不能用 `Err("…只实现了 Windows")` 占位 | `apps.rs` 的 `open` / `xdg-open` / `gio launch`、`clips.rs` 的 `pbcopy` / `wl-copy` / `xclip` |
| 外部命令 | 每个平台选本机常见的系统工具，并做优雅降级（首选 → 备选 → 中文提示），说明依赖哪个包 | Linux 截屏 `grim` → `scrot` → `gnome-screenshot` → `import` |
| 路径与大小写 | 不写死 `C:\`、反斜杠、盘符；用 `Path` / `PathBuf` 拼路径；文件名校验考虑大小写敏感文件系统 | 速达扫描按平台分流（`.lnk` / `.app` / `.desktop`） |
| 权限 / 凭据 | 走各平台系统凭据库（Windows 凭据管理器、macOS 钥匙串、Linux keyutils）；新增需要系统授权的能力时写清授权入口 | `docs/UPDATE.md` 的发布密钥与 keyring 无关 |
| 前端 Vue / TS | 不依赖 Windows 专属交互（右键菜单、盘符、路径分隔符、`Ctrl` 与 `⌘`、窗口控制按钮位置）；只读 `ipc.ts` / Tauri `invoke`，不写条件编译 | 快捷键文案区分 `Ctrl` / `⌘`；拖拽改期用 Pointer Events |
| 测试 | 新逻辑优先提成纯函数并带自测（前端 `src/lib/*.ts` 内嵌断言会被 `npm run selftest` 自动收集）；Rust 测试尽量不假设 Windows 路径；只能在某平台跑的测试用 `#[cfg]` 标出并说明 | `node src/lib/foo.ts` 直接跑；`cargo test --lib` 三平台都跑 |

## 提 PR 前的检查清单

```bash
# 前端
cd app
npx vue-tsc --noEmit
npm run selftest                      # 17 个纯函数模块 / 992 项断言（随版本增长，以实际输出为准）

# Rust（本机是哪个平台就跑哪个；CI 会三平台都跑）
cargo test --manifest-path src-tauri/Cargo.toml --lib
```

- 改动的纯函数自测全部通过；`vue-tsc` 无错误。
- 新增 Rust 代码在 Windows 分支之外的 `cfg` 分支也能编过（CI 的 `build` 矩阵会实际编译 macOS / Linux，`rust-tests` 会跑三平台单测）。
- 新增第三方 crate 要确认三平台都可用；带平台特性的依赖（如 `keyring`）用 `[target.'cfg(…)'.dependencies]` 分别声明。
- 新功能同步更新 [更新日志](./docs/CHANGELOG.md)、[架构说明](./docs/ARCHITECTURE.md) 的对应章节与 `app/README.md` 的已知缺口（如有）。
- 如果某项系统集成在某个平台确实做不到，在 PR 描述和文档里写明「平台 + 原因 + 降级行为」，不要静默返回空。

## CI 会替你验证什么

`.github/workflows/ci.yml`（push / PR）：

- **前端**：`vue-tsc --noEmit` + `npm run selftest`（v0.100 起 17 模块 992 断言）。
- **Rust 单测**：Windows `windows-latest`（v0.99.0 为 395 passed，v0.100.0 为 400 passed）、macOS `macos-15-intel`（v0.99.0 386、v0.100.0 391 passed）、Linux `ubuntu-22.04`（v0.99.0 386、v0.100.0 391 passed）。macOS arm64 在 Intel runner 上交叉编译，因为 Arm64 hosted runner 排队不稳定。
- **构建校验（5 平台）**：Windows x64（`windows-latest`）、Windows arm64（`windows-11-arm`）、macOS arm64（`macos-15-intel` 交叉编译）、macOS x64、Linux x64（`ubuntu-22.04`）。

发版：推送与 `app/package.json` 一致的 `v*` 标签或手动触发 `release.yml` → `build.yml` 构建五平台产物，`scripts/make-release-feed.mjs` 生成 `SHA256SUMS.txt` 与签名更新清单，创建 GitHub Release。详见 [app/README.md 的 CI / 发行段](./app/README.md) 与 [docs/UPDATE.md](./docs/UPDATE.md)。

## 运行时依赖（各平台）

| 平台 | 运行时 / 系统工具 | 缺失时的表现 |
| --- | --- | --- |
| Windows | 系统自带（WebView2、PowerShell 等）；无额外命令行依赖 | — |
| macOS | `open`、`sips`、`pbcopy` / `pbpaste`、`osascript`、`screencapture`、`lsappinfo`（系统自带）；快速粘贴 / 窗口聚焦需辅助功能授权 | 图标失败退占位图；权限未授权时中文提示 |
| Linux | `gio` / `xdg-open`、`wl-copy` / `wl-paste` 或 `xclip` / `xsel`、`xdotool` / `wtype`、`grim` / `scrot` / `gnome-screenshot` / `import`、`wmctrl`、`rsvg-convert`、keyutils | 依次尝试备选，缺工具时返回中文提示并降级 |

macOS / Linux 目前只在 CI 上做过单测与构建验证，尚未在真机逐项运行验收；真机发现问题请连带补上相应平台的实现或降级说明。
