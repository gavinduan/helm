#!/usr/bin/env node
// 发布收尾：为 dist 目录里的发行版资产生成 SHA256SUMS.txt 与签名更新清单（feed.txt / feed-x64.txt）。
//
// 用法：node scripts/make-release-feed.mjs <distDir> <version> <githubRepo> [tag]
//   distDir    下载了全部构建产物的目录（会被原地补写 SHA256SUMS.txt、feed.txt、feed-x64.txt）
//   version    应用版本号，如 0.98.0
//   githubRepo 形如 gavinduan/helm
//   tag        标签名，默认 v<version>
//
// 清单格式与签名见 docs/UPDATE.md。注意：当前内置公钥是开发用密钥，种子公开在 docs/UPDATE.md；
// 正式发布前应换成新的发布密钥（改 updates.rs::PUBKEY_HEX 并重新构建）。
import { createHash, createPrivateKey, sign } from "node:crypto";
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const [distDir, version, repo, tagArg] = process.argv.slice(2);
if (!distDir || !version || !repo) {
  console.error("用法：node scripts/make-release-feed.mjs <distDir> <version> <githubRepo> [tag]");
  process.exit(1);
}
const dir = resolve(distDir);
const tag = tagArg || "v" + version;

// 与 updates.rs::PUBKEY_HEX 对应的开发用私钥种子（见 docs/UPDATE.md）
const SEED = Buffer.from("ef7f99f1fad8c4922e4851f2d3600eaa8827c347afa93374a84801e36b83df5a", "hex");
const PKCS8 = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), SEED]);
const sk = createPrivateKey({ key: PKCS8, format: "der", type: "pkcs8" });

const files = readdirSync(dir).filter((f) => !f.startsWith("feed") && f !== "SHA256SUMS.txt").sort();
const sha = (p) => createHash("sha256").update(readFileSync(p)).digest("hex");

const sumLines = [];
for (const f of files) sumLines.push(`${sha(join(dir, f))}  ${f}`);
writeFileSync(join(dir, "SHA256SUMS.txt"), sumLines.join("\n") + "\n", "utf8");
console.log(`SHA256SUMS.txt：${files.length} 个文件`);

// 自动更新清单：updates.rs 的下载文件名固定为 Helm_<最新版本>_arm64-setup.exe（只是名字），
// 所以清单 URL 指向对应架构的安装包即可；两种 Windows 架构各签一份。
function feed(arch) {
  const name = `Helm_${version}_${arch}-setup.exe`;
  const p = join(dir, name);
  if (!existsSync(p)) return null;
  const url = `https://github.com/${repo}/releases/download/${tag}/${name}`;
  const body = `Helm 更新清单 v1\nHelm\n${version}\n${url}\n${sha(p)}\n`;
  const sig = sign(null, Buffer.from(body, "utf8"), sk).toString("hex");
  return `${body}签名: ${sig}\n`;
}

const arm = feed("arm64");
const x64 = feed("x64");
if (arm) { writeFileSync(join(dir, "feed.txt"), arm, "utf8"); console.log("feed.txt：arm64 安装包"); }
if (x64) { writeFileSync(join(dir, "feed-x64.txt"), x64, "utf8"); console.log("feed-x64.txt：x64 安装包"); }
if (!arm && !x64) { console.error("dist 里没有找到任何 Windows 安装包）；无法生成更新清单"); }
