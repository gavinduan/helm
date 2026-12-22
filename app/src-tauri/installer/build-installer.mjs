#!/usr/bin/env node
// 构建 Helm 的 Windows 安装包（NSIS 3 / Modern UI 2）。
//
// 用法：npm run bundle:nsis          （在 helm/app 下；需先有 release 版 helm.exe）
//       node src-tauri/installer/build-installer.mjs
//
// 为什么不走 `tauri build` 的 NSIS 目标：它要下载 nsis_tauri_utils.dll，而这份
// 第三方插件在本机被 Windows Defender 判为威胁（ThreatID 2147927547）并隔离，
// 打包器拿到 zip 也解不开。installer.nsi 只用 NSIS 自带的插件，产物一样：
// 当前用户安装到 %LOCALAPPDATA%\\Programs\\Helm，带卸载程序、开始菜单快捷方式、
// 「设置 · 应用」里的卸载条目。
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const srcTauri = resolve(here, "..");
const appDir = resolve(srcTauri, "..");
const repoDir = resolve(appDir, "..");

const fail = (msg) => { console.error("[installer] " + msg); process.exit(1); };

// 版本号三处必须一致：前后端各自读自己的那一份，不一致时屏幕上会出现两个版本。
const conf = JSON.parse(readFileSync(join(srcTauri, "tauri.conf.json"), "utf8"));
const version = conf.version;
const cargo = readFileSync(join(srcTauri, "Cargo.toml"), "utf8");
const cargoVer = /^version\s*=\s*"([^"]+)"/m.exec(cargo)?.[1];
const pkg = JSON.parse(readFileSync(join(appDir, "package.json"), "utf8"));
if (!version || cargoVer !== version || pkg.version !== version) {
  fail(`版本号不一致：tauri.conf.json=${version} Cargo.toml=${cargoVer} package.json=${pkg.version}`);
}

// 相对路径按当前目录解析成绝对路径：makensis 会切到 .nsi 所在目录再解析 /DAPP_EXE，
// 相对路径会找不到文件（CI 里用 HELM_RELEASE_EXE=src-tauri/target/<triple>/release/helm.exe 传入）。
const exePath = resolve(process.env.HELM_RELEASE_EXE || join(srcTauri, "target", "release", "helm.exe"));
if (!existsSync(exePath)) fail(`找不到 release 版 helm.exe：${exePath}\n先跑 npm run tauri build -- --no-bundle`);

// 读 PE 头拿架构：NSIS 的 makensis 是 32 位程序，它封装进去的 exe 是什么架构
// 由文件本身决定。这里只给文件名/提示用，不阻止构建。
function peArch(p) {
  const d = readFileSync(p).subarray(0, 0x1000);
  const pe = d.readUInt32LE(0x3c);
  const m = d.readUInt16LE(pe + 4);
  return { 0xaa64: "arm64", 0x8664: "x64", 0x14c: "x86" }[m] || `unknown-${m.toString(16)}`;
}
const arch = peArch(exePath);

const makensis = process.env.NSIS_EXE || [
  join(process.env.LOCALAPPDATA || "", "tauri", "NSIS-3.13", "Bin", "makensis.exe"),
  "C:\\Program Files (x86)\\NSIS\\makensis.exe",
].find((p) => p && existsSync(p)) || null;
if (!makensis) fail("找不到 makensis.exe：装一个 NSIS 3，或设 NSIS_EXE 指向它（Tauri 缓存通常在 %LOCALAPPDATA%\\tauri\\NSIS-3.13\\Bin）");

const outDir = join(srcTauri, "target", "release", "bundle", "nsis");
mkdirSync(outDir, { recursive: true });
const outFile = join(outDir, `Helm_${version}_${arch}-setup.exe`);
const nsi = join(here, "installer.nsi");
const icon = join(srcTauri, "icons", "icon.ico");

console.log(`[installer] Helm ${version} · ${arch} · ${outFile}`);
const r = spawnSync(makensis, [
  "/INPUTCHARSET", "UTF8",
  "/OUTPUTCHARSET", "UTF8",
  "/V3",
  `/DVERSION=${version}`,
  `/DARCH_TAG=${arch}`,
  `/DAPP_EXE=${exePath}`,
  `/DOUT_FILE=${outFile}`,
  `/DICON_FILE=${icon}`,
  `/DART_DIR=${here}`,
  nsi,
], { stdio: "inherit" });
if (r.error) fail("启动 makensis 失败：" + r.error.message);
if (r.status !== 0) fail(`makensis 退出码 ${r.status}`);
if (!existsSync(outFile)) fail("makensis 说成功了但没找到输出文件：" + outFile);

const buf = readFileSync(outFile);
const sha = createHash("sha256").update(buf).digest("hex");
const size = statSync(outFile).size;
console.log(`[installer] 安装包：${outFile}`);
console.log(`[installer] 大小 ${(size / 1048576).toFixed(2)} MB · sha256 ${sha}`);

// 仓库根放一份，和 helm.exe 并列，方便直接双击。
const rootCopy = join(repoDir, `Helm_${version}_${arch}-setup.exe`);
if (resolve(rootCopy) !== resolve(outFile)) {
  copyFileSync(outFile, rootCopy);
  console.log(`[installer] 已复制到 ${rootCopy}`);
}
