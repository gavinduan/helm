// v0.82 全屏启动壳：前端的纯规则（自测：node helm/app/src/lib/winFrame.ts）。
//
// 分工：
// - 真正的全屏切换、圆角（DWM）、窗口位置/尺寸记忆都在 Rust（screen.rs），
//   因为 Fullscreen 不是 Tauri 的前端事件，而且 WebView2 把窗口圆角画在原生层。
// - 前端只做两件「壳」的事：
//   1) 全屏时给 <html> 挂 data-workbench-max（CSS 去掉屏幕四角的圆角/描边泄漏），
//      退出全屏时摘掉——无论是 Esc、F11、标题栏按钮还是别的途径切的。
//   2) Esc 的「一次只做一件事」：有浮层/弹窗开着、正在输入框里打字、专注模式或
//      截图遮罩开着时，Esc 归那一层，不顺手把窗口退出全屏。

/** 后端全屏状态变化时 emit 的事件名（payload: boolean）。 */
export const WIN_EVENT = "win";
/** 挂在 documentElement 上的属性。 */
export const MAX_ATTR = "data-workbench-max";

/** 全屏时给根元素挂属性、退出时摘。返回现在是不是全屏态。 */
export function syncWorkbenchMax(on: boolean, root: HTMLElement | null = typeof document !== "undefined" ? document.documentElement : null): boolean {
  if (!root) return on;
  if (on) root.setAttribute(MAX_ATTR, "1");
  else root.removeAttribute(MAX_ATTR);
  return on;
}

export interface EscContext {
  /** 专注模式（全屏专注覆盖层）开着：Esc 是「退出专注」。 */
  focusing: boolean;
  /** 截图框选遮罩开着。 */
  snipping: boolean;
  /** 回来块（away）开着：Esc 是「继续」。 */
  awayOpen: boolean;
  /** 设置 / 命令面板 / 首次引导等模态开着。 */
  modalOpen: boolean;
  /** 抽屉 / 工具 / 记忆 / 任务等「层」开着（bus.ts 的 layers 栈非空）。 */
  layerOpen: boolean;
  /** 正在输入法组字（Esc 先取消组字）。 */
  composing?: boolean;
}

/**
 * 这一下 Esc 该不该把全屏窗口退回窗口态。
 * 只有「没有任何东西要吃这个 Esc」时才退全屏；且一次按下一件事。
 */
export function escExitsFullscreen(key: string, c: EscContext): boolean {
  if (key !== "Escape") return false;
  if (c.focusing || c.snipping || c.awayOpen || c.modalOpen || c.layerOpen) return false;
  if (c.composing) return false;
  return true;
}

/** F11 不受浮层影响：随时切换全屏（浏览器惯例），带修饰键的 F11 让给系统。 */
export function f11Toggles(key: string, mods: { ctrl?: boolean; alt?: boolean; shift?: boolean; meta?: boolean } = {}): boolean {
  if (key !== "F11") return false;
  return !(mods.ctrl || mods.alt || mods.shift || mods.meta);
}

/** 事件焦点是否在可输入控件里。 */
export function isTypingTarget(el: EventTarget | null): boolean {
  const t = el as HTMLElement | null;
  if (!t || !t.tagName) return false;
  const tag = t.tagName.toUpperCase();
  if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return true;
  return !!t.isContentEditable;
}

/** 与后端 screen.rs 的 clamp_to_work 同口径：窗口至少留 80×48 在工作区里，宽高不超过工作区。 */
export interface WinRect { x: number; y: number; w: number; h: number }
export function clampRect(r: WinRect, work: WinRect): WinRect {
  if (work.w <= 0 || work.h <= 0) return r;
  const w = Math.max(1, Math.min(r.w, work.w));
  const h = Math.max(1, Math.min(r.h, work.h));
  const minX = work.x + 80 - w;
  const maxX = work.x + work.w - 80;
  const x = w === work.w || minX > maxX ? work.x : Math.min(maxX, Math.max(minX, r.x));
  const minY = work.y;
  const maxY = work.y + work.h - 48;
  const y = h === work.h || minY > maxY ? work.y : Math.min(maxY, Math.max(minY, r.y));
  return { x, y, w, h };
}

/** 显示器名去掉 Win32 前缀：\\.\DISPLAY1 → DISPLAY1。 */
export function shortMonitor(name: string | null | undefined, en = false): string {
  if (!name) return en ? "Unknown display" : "未知显示器";
  const s = name.replace(/^\\\\\.\\/, "");
  return s || (en ? "Unknown display" : "未知显示器");
}

export interface WinStateView {
  fullscreen: boolean;
  minimized: boolean;
  scale: number;
  x: number; y: number; w: number; h: number;
  monitor: string | null;
  saved: { monitor?: string | null; work?: WinRect | null; bounds?: WinRect | null; normal?: WinRect | null; fullscreen?: boolean; updated_at?: number } | null;
  monitors: { name: string | null; primary: boolean; x: number; y: number; w: number; h: number; work: WinRect }[];
}

/** 设置 · 通用「窗口」段的说明：当前屏/窗口，上次记住的显示器与窗口矩形。v0.87：en=true 时整段英文。 */
export function frameSummary(s: WinStateView, en = false): { now: string; saved: string; next: string } {
  const cur = shortMonitor(s.monitor, en);
  const now = s.minimized
    ? s.fullscreen
      ? (en ? "Minimized · fullscreen" : "已最小化 · 全屏")
      : (en ? "Minimized" : "已最小化")
    : s.fullscreen
      ? (en ? "Fullscreen · " : "全屏 · ") + cur
      : (en ? "Window " : "窗口 ") + s.w + "×" + s.h + " · " + cur;
  const sv = s.saved;
  if (!sv || (!sv.normal && !sv.monitor)) {
    return {
      now,
      saved: en
        ? "No window position remembered yet — it is recorded after leaving fullscreen or moving the window"
        : "还没记住窗口位置——退出全屏或挪动窗口后才会记下",
      next: "",
    };
  }
  const mon = shortMonitor(sv.monitor, en);
  const where = sv.work
    ? (en ? "work area " : "工作区 ") + sv.work.w + "×" + sv.work.h + " @ (" + sv.work.x + "," + sv.work.y + ")"
    : (en ? "work area unknown" : "工作区未知");
  const normal = sv.normal
    ? (en ? "window " : "窗口 ") + sv.normal.w + "×" + sv.normal.h + " @ (" + sv.normal.x + "," + sv.normal.y + ")"
    : (en ? "no window rect remembered yet" : "还没记过窗口矩形");
  return {
    now,
    saved: (en ? "Last on " : "上次在 ") + mon + " · " + where + " · " + normal,
    next: en
      ? "Next launch still starts fullscreen on that display; Esc returns to the window position and size remembered here."
      : "下次启动仍全屏到这块屏；按 Esc 回到这里记住的窗口位置尺寸。",
  };
}

// ---- 自测（v0.82）——node helm/app/src/lib/winFrame.ts ----
declare const process: { argv: string[] } | undefined;
const winArgv = typeof process !== "undefined" && process.argv ? process.argv[1] : "";
if (winArgv && /winFrame\.(ts|js|mjs)$/.test(winArgv.replace(/\\/g, "/"))) {
  let ok = 0;
  const eq = (a: unknown, b: unknown, name: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error("FAIL " + name + " → got " + JSON.stringify(a) + " want " + JSON.stringify(b));
    ok++;
  };
  // 根属性：挂/摘
  const attrs: Record<string, string> = {};
  const fakeRoot = { setAttribute: (k: string, v: string) => (attrs[k] = v), removeAttribute: (k: string) => delete attrs[k] } as unknown as HTMLElement;
  eq(syncWorkbenchMax(true, fakeRoot), true, "全屏挂属性");
  eq(attrs["data-workbench-max"], "1", "属性值");
  eq(syncWorkbenchMax(false, fakeRoot), false, "退全屏摘属性");
  eq(Object.keys(attrs).length, 0, "属性已移除");
  eq(syncWorkbenchMax(true, null), true, "无根元素不崩");

  // Esc：没有任何浮层才退全屏
  const none: EscContext = { focusing: false, snipping: false, awayOpen: false, modalOpen: false, layerOpen: false };
  eq(escExitsFullscreen("Escape", none), true, "干净状态 Esc 退全屏");
  eq(escExitsFullscreen("e", none), false, "非 Esc 不管");
  eq(escExitsFullscreen("Escape", { ...none, focusing: true }), false, "专注模式 Esc 归专注");
  eq(escExitsFullscreen("Escape", { ...none, snipping: true }), false, "截图遮罩");
  eq(escExitsFullscreen("Escape", { ...none, awayOpen: true }), false, "回来块");
  eq(escExitsFullscreen("Escape", { ...none, modalOpen: true }), false, "设置/命令面板/引导");
  eq(escExitsFullscreen("Escape", { ...none, layerOpen: true }), false, "抽屉/工具/记忆等层");
  eq(escExitsFullscreen("Escape", { ...none, composing: true }), false, "输入法组字中 Esc 先取消组字");
  eq(escExitsFullscreen("Escape", { ...none, modalOpen: true, composing: true }), false, "叠加仍不退");
  eq(escExitsFullscreen("Escape", { ...none, focusing: true, modalOpen: true }), false, "多层叠加也不退");

  // F11
  eq(f11Toggles("F11"), true, "F11 切换");
  eq(f11Toggles("F10"), false, "F10 不管");
  eq(f11Toggles("F11", { ctrl: true }), false, "Ctrl+F11 让给系统");
  eq(f11Toggles("F11", { alt: true }), false, "Alt+F11 让给系统");
  eq(f11Toggles("F12"), false, "F12 不管");

  // 焦点
  eq(isTypingTarget({ tagName: "INPUT" } as unknown as EventTarget), true, "INPUT 算输入");
  eq(isTypingTarget({ tagName: "textarea" } as unknown as EventTarget), true, "textarea 不算大小写");
  eq(isTypingTarget({ tagName: "SELECT" } as unknown as EventTarget), true, "SELECT 算输入");
  eq(isTypingTarget({ tagName: "DIV", isContentEditable: true } as unknown as EventTarget), true, "contentEditable");
  eq(isTypingTarget({ tagName: "BUTTON" } as unknown as EventTarget), false, "按钮不算");
  eq(isTypingTarget(null), false, "null 不算");

  // 矩形夹取口径与后端 screen.rs 测试同值
  const work = { x: 0, y: 0, w: 1920, h: 1040 };
  eq(clampRect({ x: 200, y: 100, w: 1200, h: 800 }, work), { x: 200, y: 100, w: 1200, h: 800 }, "常规窗口不动");
  eq(clampRect({ x: 3000, y: 0, w: 1200, h: 800 }, work), { x: 1840, y: 0, w: 1200, h: 800 }, "右出界留 80");
  eq(clampRect({ x: -3000, y: 5000, w: 1200, h: 800 }, work), { x: -1120, y: 992, w: 1200, h: 800 }, "左/下出界");
  eq(clampRect({ x: 0, y: 0, w: 4000, h: 3000 }, work), { x: 0, y: 0, w: 1920, h: 1040 }, "过大缩到工作区");
  eq(clampRect({ x: -5000, y: 30, w: 1200, h: 800 }, { x: -1920, y: 0, w: 1920, h: 1040 }), { x: -1920 + 80 - 1200, y: 30, w: 1200, h: 800 }, "负坐标副屏");
  eq(clampRect({ x: 1, y: 2, w: 3, h: 4 }, { x: 0, y: 0, w: 0, h: 0 }), { x: 1, y: 2, w: 3, h: 4 }, "工作区未知不动");

  // 显示器名
  eq(shortMonitor("\\\\.\\DISPLAY1"), "DISPLAY1", "去 Win32 前缀");
  eq(shortMonitor("\\\\.\\DISPLAY2"), "DISPLAY2", "第二块屏");
  eq(shortMonitor(null), "未知显示器", "空名");

  // 设置页说明
  const st: WinStateView = { fullscreen: true, minimized: false, scale: 1.6, x: 0, y: 0, w: 2194, h: 1371, monitor: "\\\\.\\DISPLAY1", saved: null, monitors: [] };
  const a = frameSummary(st);
  eq(a.now, "全屏 · DISPLAY1", "当前全屏");
  eq(a.saved.includes("还没记住"), true, "没记忆提示");
  const b = frameSummary({ ...st, fullscreen: false, minimized: false, w: 1536, h: 973, saved: { monitor: "\\\\.\\DISPLAY1", work: { x: 0, y: 0, w: 2194, h: 1323 }, normal: { x: 120, y: 80, w: 1536, h: 973 } } });
  eq(b.now, "窗口 1536×973 · DISPLAY1", "当前窗口态");
  eq(b.saved, "上次在 DISPLAY1 · 工作区 2194×1323 @ (0,0) · 窗口 1536×973 @ (120,80)", "记住的位置");
  eq(b.next.includes("Esc"), true, "说明 Esc 回到记住的位置");
  eq(frameSummary({ ...st, minimized: true }).now, "已最小化 · 全屏", "最小化");
  eq(frameSummary({ ...st, saved: { monitor: "\\\\.\\DISPLAY2", work: { x: 1920, y: 0, w: 2560, h: 1400 }, normal: null } }).saved.includes("DISPLAY2"), true, "只记过显示器");
  console.log("winFrame: 全部自测通过（" + ok + " 项断言）");
}
