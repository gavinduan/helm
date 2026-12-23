// v0.100 速达手动添加（绿色软件）的跨平台文案与校验提示：纯函数，AppsView 与自测共用。
// 后端按平台校验（Windows: .exe/.lnk/.bat/.cmd；macOS: .app/.sh/可执行；Linux: .desktop/可执行）；
// 这里只决定界面上给用户看的占位符与提示，不让文案写死成某一个平台。
// 自测：node helm/app/src/lib/appManual.ts

export type ManualOs = "windows" | "macos" | "linux" | "other";

export interface ManualTip {
  /** 程序路径输入框的占位示例 */
  pathPlaceholder: string;
  /** 启动参数输入框的占位示例 */
  argsPlaceholder: string;
  /** 工作目录输入框的占位示例 */
  dirPlaceholder: string;
  /** 显示名字输入框的占位（留空时默认取什么） */
  namePlaceholder: string;
  /** 添加面板的格式说明 */
  hint: string;
  /** 编辑面板的说明 */
  editHint: string;
  /** 一句话的接受格式，用于报错与标题 */
  accept: string;
}

/** 把 app_info 的 os 字段（或 navigator.platform）归一成三类；认不出算 other（与 Linux 同文案）。 */
export function manualOs(raw: string | null | undefined): ManualOs {
  const s = String(raw ?? "").trim().toLowerCase();
  if (!s) return "other";
  if (s === "windows" || s === "win" || s.startsWith("win")) return "windows";
  if (s === "macos" || s === "darwin" || s === "mac" || s.includes("mac")) return "macos";
  if (s === "linux" || s.includes("linux")) return "linux";
  return "other";
}

const COMMON_TAIL = "只记在速达里，不复制文件、不改开始菜单。也可以把程序文件直接拖到这一页。";

/** 按平台给出占位符与说明。Windows 是完整支持；macOS / Linux 的格式与后端 validate_manual_target 对齐。 */
export function manualTip(os: string | null | undefined): ManualTip {
  const k = manualOs(os);
  if (k === "windows") {
    return {
      pathPlaceholder: "C:\\Tools\\某工具.exe",
      argsPlaceholder: "例如 --portable --lang zh",
      dirPlaceholder: "C:\\Tools\\GreenApp",
      namePlaceholder: "默认取文件名",
      hint: "只收 .exe / .lnk / .bat / .cmd 的完整路径；" + COMMON_TAIL,
      editHint: "只改这条在速达里的登记：使用次数保留，不移动、不复制磁盘上的程序文件；打开时用新路径，启动参数与工作目录按这里填的来。按 Esc 取消。",
      accept: ".exe / .lnk / .bat / .cmd",
    };
  }
  if (k === "macos") {
    return {
      pathPlaceholder: "/Applications/某工具.app",
      argsPlaceholder: "例如 --portable 或 \"带空格的 参数\"",
      dirPlaceholder: "/Users/you/Apps/GreenApp",
      namePlaceholder: "默认取文件名（.app 取应用名）",
      hint: "只收 .app / .sh / 有执行权限的可执行文件的完整路径；" + COMMON_TAIL,
      editHint: "只改这条在速达里的登记：使用次数保留，不移动、不复制磁盘上的程序文件；打开时用新路径，启动参数与工作目录按这里填的来。按 Esc 取消。",
      accept: ".app / .sh / 可执行文件",
    };
  }
  return {
    pathPlaceholder: "/home/you/Apps/某工具.AppImage",
    argsPlaceholder: "例如 --portable 或 \"带空格的 参数\"",
    dirPlaceholder: "/home/you/Apps/GreenApp",
    namePlaceholder: "默认取文件名（.desktop / .app 取主名）",
    hint: "只收 .desktop / 有执行权限的可执行文件（AppImage、绿色软件主程序）的完整路径；" + COMMON_TAIL,
    editHint: "只改这条在速达里的登记：使用次数保留，不移动、不复制磁盘上的程序文件；打开时用新路径，启动参数与工作目录按这里填的来。按 Esc 取消。",
    accept: ".desktop / 可执行文件",
  };
}

/** 参数 / 工作目录输入框里的值是否算填了东西（只有空白等于没填）。 */
export function hasLaunchText(raw: string | null | undefined): boolean {
  return !!String(raw ?? "").trim();
}

/** 卡片上的「带参数启动」小标记：只给界面显示用，不参与启动逻辑。 */
export function launchBadge(raw: { launch_args?: string | null; launch_dir?: string | null }): string {
  const bits: string[] = [];
  if (hasLaunchText(raw.launch_args)) bits.push("带参数");
  if (hasLaunchText(raw.launch_dir)) bits.push("指定目录");
  return bits.join(" · ");
}

/** 拼给 title 提示用的启动说明（不含程序路径本身）。 */
export function launchNote(raw: { launch_args?: string | null; launch_dir?: string | null }): string[] {
  const out: string[] = [];
  const a = String(raw.launch_args ?? "").trim();
  const d = String(raw.launch_dir ?? "").trim();
  if (a) out.push("启动参数：" + a);
  if (d) out.push("工作目录：" + d);
  return out;
}

let checks = 0;
function assert(cond: unknown, msg: string) {
  checks++;
  if (!cond) throw new Error("appManual 自测失败：" + msg);
}
function eq<T>(got: T, want: T, msg: string) {
  checks++;
  if (got !== want) throw new Error("appManual 自测失败：" + msg + "（期望 " + JSON.stringify(want) + "，实际 " + JSON.stringify(got) + "）");
}

eq(manualOs("windows"), "windows", "windows");
eq(manualOs("win32"), "windows", "win32 别名");
eq(manualOs("macos"), "macos", "macos");
eq(manualOs("darwin"), "macos", "darwin");
eq(manualOs("linux"), "linux", "linux");
eq(manualOs("freebsd"), "other", "其它系统归 other");
eq(manualOs(null), "other", "空值不崩");
const win = manualTip("windows");
assert(win.pathPlaceholder.includes(".exe") && win.hint.includes(".exe / .lnk / .bat / .cmd"), "Windows 提示写全 .exe/.lnk/.bat/.cmd");
assert(!win.hint.includes("AppImage") && !win.hint.includes(".app"), "Windows 提示不混入 Unix 格式");
assert(win.argsPlaceholder.includes("--portable"), "参数示例跨平台通用");
const mac = manualTip("macos");
assert(mac.pathPlaceholder.endsWith(".app") && mac.hint.includes(".app") && mac.hint.includes("可执行文件"), "macOS 提示讲 .app / .sh / 可执行");
assert(!mac.hint.includes("AppImage") && !mac.hint.includes(".exe"), "macOS 提示不混入别的平台");
const lin = manualTip("linux");
assert(lin.pathPlaceholder.endsWith(".AppImage") && lin.hint.includes(".desktop") && lin.hint.includes("可执行文件"), "Linux 提示讲 .desktop / 可执行文件");
assert(lin.pathPlaceholder.includes("/home/"), "Linux 占位是绝对路径");
assert(manualTip("freebsd").hint === lin.hint, "未知系统按 Linux 文案");
assert(win.editHint.includes("启动参数与工作目录"), "编辑说明提到启动参数与工作目录");
assert(mac.dirPlaceholder.startsWith("/Users/") && lin.dirPlaceholder.startsWith("/home/"), "工作目录占位是绝对路径");
assert(hasLaunchText("--x") && !hasLaunchText("   ") && !hasLaunchText(null), "空白不算填了");
eq(launchBadge({}), "", "没参数没目录不显示标记");
eq(launchBadge({ launch_args: " --a " }), "带参数", "只有参数");
eq(launchBadge({ launch_dir: "/tmp" }), "指定目录", "只有目录");
eq(launchBadge({ launch_args: "--a", launch_dir: "/tmp" }), "带参数 · 指定目录", "两者都有");
assert(launchNote({ launch_args: " --a ", launch_dir: "" }).join("|") === "启动参数：--a", "title 只列填了的");
assert(launchNote({}).length === 0, "空对象不产生行");

console.log("appManual: 全部自测通过（" + checks + " 项断言）");
