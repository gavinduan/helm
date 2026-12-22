// 纯函数自测总入口：直接 `node scripts/selftest.mjs`。
// 这些模块不依赖 Vue/Tauri，每个文件末尾内嵌断言，全部通过会打印「xxx: 全部自测通过（N 项断言）」并以 0 退出。
import { spawnSync } from "node:child_process";
import { readdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "src", "lib");
// 逐个运行 src/lib 下的 .ts：带自测的会打印「全部自测通过（N 项断言）」；不依赖其它模块且无输出的安静模块视为通过；
// 依赖 Vue / ipc 等、导入时找不到运行时模块的，不计入自测。任何断言失败（非零退出）都算失败。
const failed = [];
let passed = 0;
let assertions = 0;
for (const name of readdirSync(root).filter((f) => f.endsWith(".ts")).sort()) {
  const r = spawnSync(process.execPath, [join(root, name)], { encoding: "utf8", timeout: 60000 });
  const out = (r.stdout || "") + (r.stderr || "");
  const m = out.match(/全部自测通过[（(](\d+)\s*项断言/);
  if (r.status === 0 && m) {
    passed++;
    assertions += Number(m[1]);
    console.log("ok   " + name + "  " + m[1] + " 断言");
    continue;
  }
  if (r.status !== 0 && /ERR_MODULE_NOT_FOUND|Cannot find module/.test(out)) {
    console.log("skip " + name + "（依赖运行时模块，不裸跑）");
    continue;
  }
  if (r.status !== 0) {
    failed.push(name);
    console.error("FAIL " + name + "\n" + out.trim().split("\n").slice(-8).join("\n"));
    continue;
  }
  console.log("ok   " + name + "  （无内嵌断言）");
}
console.log(`\n自测模块 ${passed} 个通过，共 ${assertions} 项断言；失败 ${failed.length} 个`);
if (failed.length) process.exit(1);
if (passed === 0) { console.error("没有任何自测模块通过"); process.exit(1); }
