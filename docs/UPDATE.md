# Helm 自动更新 · 清单格式与发布签名

> 适用版本：v0.85.0 起。对应实现 `helm/app/src-tauri/src/updates.rs`（6 个单测）。

## 它做什么 / 不做什么

- **做**：检查更新（拉签名清单 → 用内置 Ed25519 公钥验签 → 三段数字比较版本号）→ 有新版就把安装包下载到 `<数据目录>/updates/` 并复核 SHA-256。
- **不做**：不替用户运行安装程序，也不自替换正在运行的 exe（NSIS 安装目录里的 exe 锁着）。校验通过后状态里给出 `path`，界面提示「双击安装」，由用户双击 `updates/` 里的安装包完成覆盖安装。
- 没有增量更新（每次是完整安装包）；不静默、不定时自动检查，由用户在 设置 → 通用 → 更新 点「检查更新」。

## 清单格式（v1）

清单是一个 UTF-8 文本文件，正文正好五行，末尾一行签名：

```text
Helm 更新清单 v1
Helm
0.86.0
https://example.com/Helm_0.86.0_arm64-setup.exe
<安装包的 SHA-256，小写 64 位十六进制>
签名: <Ed25519 签名，128 位小写十六进制>
```

- 第 1 行固定为 `Helm 更新清单 v1`；第 2 行是应用名，必须为 `Helm`；第 3 行版本号；第 4 行安装包地址；第 5 行安装包 SHA-256。
- **参与签名的是正文五个行加上最后那个换行符**：`Helm 更新清单 v1\nHelm\n<version>\n<url>\n<sha256>\n`。签名行本身不参与签名。
- 签名行以 `签名:` 开头（冒号可以是半角 `:`，键名两侧空白忽略），后接 128 位十六进制。清单读取时会把末尾的 `\r\n` / `\n` 规整掉，CRLF 写出的清单也能通过（正文重新拼成 `\n` 结尾）。
- 地址 / 清单地址支持三种写法：**本地路径**（`C:\…\feed.txt` 或相对当前工作目录）、**`file://`**（`file:///C:/…`）、**`http(s)://`**（native-tls）。HTTP 响应超过 64 MiB 截断；读清单超时 15 秒，下载安装包超时 180 秒。
- 版本号：允许 `v` 前缀，允许 `-beta` / `+build` 尾巴（比较时忽略尾巴），只按三段数字逐个比较（`0.10.0 > 0.9.9`），两段按第三段 0 补。

## 检查更新做了什么

1. 读 `settings["update.feed"]`；空 → 报「还没配置清单地址——去 设置 → 通用 → 更新 填一个」。
2. `fetch(feed, 15)` 取清单；失败报「取清单失败：…」（HTTP 非 2xx →「服务器回了 HTTP 404」等）。
3. `verify_manifest(raw)`：先拆签名行、hex 解码（长度必须 64 字节）、用内置公钥 `aba915a9…eebf` 做 `verify_strict`；对不上报「清单签名对不上——可能被改过，或者不是用这把钥匙签的」。再解析正文（第一行、应用名、sha256 64 位 hex、正好五行），版本号读不懂报「读不懂版本号「…」」。
4. `is_newer(latest, current)`：不更新 → `note`「已是最新（当前版本）」，不下载；有更新 → `note`「有新版本 x（当前 y）」，然后 `download`。
5. `download`：取 `<数据目录>/updates/Helm_<latest>_arm64-setup.exe` 为目标；`fetch(url, 180)` → 实算 SHA-256（sha2）与清单比；**不符**就删掉同名目标文件并报「安装包校验对不上：清单写 …，下下来的是 …」；符合 → 先写 `…exe.part` 再 rename 成正式名（不留半成品）→ `downloaded = true`、`path`、`bytes`、`note`「已下载并校验 x（N 字节）· 双击安装」。

## 调试与发布：用内置公钥对应的密钥签清单

当前构建内置的是**开发用密钥对**（Ed25519，32 字节种子）：

- 公钥（编译进 exe，`updates.rs::PUBKEY_HEX`）：`aba915a90bed706b6a3c6f4083f6d361ec08c8fea8b3ea83fc39144b740aeebf`
- 私钥种子（**只用于本地验收与开发签名，不是发布级保管**；`updates.rs` 测试与 `docs/UPDATE.md` 里写着）：`ef7f99f1fad8c4922e4851f2d3600eaa8827c347afa93374a84801e36b83df5a`

注意：Ed25519 的 32 字节种子就是私钥本身；公开这个种子等于任何人都能签一份被当前 exe 接受的清单。正式发版前应换一把新钥匙（改 `PUBKEY_HEX` 并重新构建），新公钥生效前的旧版本 exe 只认旧公钥。

用 Node.js（≥ 20）签一份清单：

```js
import crypto from "node:crypto";
import fs from "node:fs";

const SEED = Buffer.from("ef7f99f1fad8c4922e4851f2d3600eaa8827c347afa93374a84801e36b83df5a", "hex");
const PKCS8 = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), SEED]);
const sk = crypto.createPrivateKey({ key: PKCS8, format: "der", type: "pkcs8" });

const pkg = process.argv[2];               // 安装包路径，例如 helm/Helm_0.86.0_arm64-setup.exe
const version = process.argv[3];           // 例如 0.86.0
const url = process.argv[4];               // 安装包地址（http(s)/file:///本地路径）
const out = process.argv[5];               // 清单输出路径，例如 feed.txt
const sha = crypto.createHash("sha256").update(fs.readFileSync(pkg)).digest("hex");
const body = `Helm 更新清单 v1\nHelm\n${version}\n${url}\n${sha}\n`;
const sig = crypto.sign(null, Buffer.from(body, "utf8"), sk).toString("hex");
fs.writeFileSync(out, `${body}签名: ${sig}\n`, "utf8");
```

然后：设置 → 通用 → 更新 → 清单地址填这份清单的路径或 URL → 保存 → 检查更新。


## GitHub Actions 发版自动生成清单（v0.98.0 起）

推送与 `app/package.json` 版本一致的标签（如 `v0.98.0`）或在 Actions 里手动触发 **Release** 工作流，五平台构建完成后 `release.yml` 的 publish 任务会运行 `app/scripts/make-release-feed.mjs`，把以下文件一起放进 GitHub Release：

- `SHA256SUMS.txt`：该版本全部发行版资产的 SHA-256（每行 `<sha256>  <文件名>`）。
- `feed.txt`：指向 **arm64** 安装包 `Helm_<version>_arm64-setup.exe` 的已签名更新清单。
- `feed-x64.txt`：指向 **x64** 安装包 `Helm_<version>_x64-setup.exe` 的已签名更新清单。

两个清单用同一把开发私钥（上面的公开种子）签名；x64 客户端把 设置 → 通用 → 更新 的清单地址填 `feed-x64.txt` 的 Release 下载 URL 即可——程序下载时落盘名固定叫 `Helm_<latest>_arm64-setup.exe` 只是文件名，内容就是清单 URL 指向的 x64 安装包。换成发布级密钥后，同时把种子放进发布环境或改 `make-release-feed.mjs` 读环境变量。

## 换发布密钥

1. 生成新的 32 字节种子（如 `crypto.randomBytes(32)`），写进发布环境（不进仓库）。
2. 用上面的 Node 片段从种子派生出 PKCS8 私钥并算出公钥 hex（`crypto.createPublicKey(sk).export({format:"der",type:"spki"}).subarray(-32).toString("hex")`）。
3. 把新公钥写进 `updates.rs::PUBKEY_HEX`、构建新 exe。此后清单必须用新私钥签。

## 设置页与命令（v0.85）

- 命令：`update_state`（只读不联网：当前版本、已存清单地址）、`update_set_feed(feed)`（trim 后存 `settings["update.feed"]`）、`update_check`（检查 → 有新版则下载校验，返回 `UpdateState`）。
- 设置 → 通用页新增「更新」区块（`section[data-update-settings]`）：当前版本 `v0.85.0`、清单地址输入框 + 保存 + 检查更新、结果区（红字错误 / note / 已存路径与字节数、SHA-256 短码）。
- 验收实测与已知限制见 `helm/README.md` 的 v0.85 章节与 `helm/docs/ARCHITECTURE.md` §7.40。
