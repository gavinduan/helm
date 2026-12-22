// 模块开关即工具开关（TOOLS §14 / PRODUCT §18.4）：首屏布局里被关掉的卡片，它的工具组在 Router 里不出现。
// 前端只做「显示成未启用」：真正的过滤在 Rust agent.rs（schema_plan / tool_search / run_tool_opt / system_prompt）。
// 两边的归属表必须一致：clipboard→剪贴板，calendar.*/reminder.create→日历，today.get/todo.*→待办，note.*→速记，app.*→速达。

export type ModuleId = "clipboard" | "calendar" | "today" | "notes" | "launcher";

export const MODULE_LABEL: Record<ModuleId, string> = {
  clipboard: "剪贴板",
  calendar: "日历",
  today: "待办",
  notes: "速记",
  launcher: "速达",
};

export function toolModule(name: string): ModuleId | null {
  if (name.startsWith("clipboard.")) return "clipboard";
  if (name.startsWith("calendar.") || name === "reminder.create") return "calendar";
  if (name === "today.get" || name.startsWith("todo.")) return "today";
  if (name.startsWith("note.")) return "notes";
  if (name.startsWith("app.")) return "launcher";
  return null;
}

/** 从 settings.layout 的 cards[].hidden 解析关掉的模块 id。读不到/坏 JSON 当作全开。 */
export function hiddenFromLayout(raw: string | null | undefined): Set<ModuleId> {
  const out = new Set<ModuleId>();
  if (!raw) return out;
  let v: unknown;
  try {
    v = JSON.parse(raw);
  } catch {
    return out;
  }
  const cards = (v as { cards?: unknown }).cards;
  if (!Array.isArray(cards)) return out;
  for (const c of cards) {
    if (!c || typeof c !== "object") continue;
    const id = (c as { id?: unknown }).id;
    const hidden = (c as { hidden?: unknown }).hidden;
    if (hidden === true && typeof id === "string" && id in MODULE_LABEL) out.add(id as ModuleId);
  }
  return out;
}

export function toolOff(name: string, hidden: Set<ModuleId>): boolean {
  const m = toolModule(name);
  return m !== null && hidden.has(m);
}

export async function loadHiddenModules(): Promise<Set<ModuleId>> {
  try {
    const { invoke } = await import("./ipc");
    const raw = await invoke<string | null>("setting_get", { key: "layout" });
    return hiddenFromLayout(raw);
  } catch {
    return new Set<ModuleId>();
  }
}

// ---- 自测：node helm/app/src/lib/moduleTools.ts ----
let checks = 0;
function eq<T>(a: T, b: T, msg: string): void {
  checks++;
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(msg + "：got " + JSON.stringify(a) + " want " + JSON.stringify(b));
}
const lay = (clip: boolean) => JSON.stringify({ version: 1, cards: [{ id: "clock", span: 5, hidden: false }, { id: "clipboard", span: 3, hidden: clip }, { id: "notes", span: 3, hidden: true }] });
eq(toolModule("clipboard.list"), "clipboard", "剪贴板");
eq(toolModule("clipboard.pin"), "clipboard", "剪贴板");
eq(toolModule("reminder.create"), "calendar", "提醒归日历");
eq(toolModule("calendar.list"), "calendar", "日历");
eq(toolModule("today.get"), "today", "今天");
eq(toolModule("todo.create"), "today", "待办");
eq(toolModule("note.append"), "notes", "速记");
eq(toolModule("app.launch"), "launcher", "速达");
eq(toolModule("memory.search"), null, "记忆不归任何卡片");
eq(toolModule("screen.capture"), null, "抓屏不归任何卡片");
eq(hiddenFromLayout(null), new Set(), "没 layout 全开");
eq(hiddenFromLayout("{bad"), new Set(), "坏 JSON 全开");
eq(hiddenFromLayout(JSON.stringify({ cards: [{ id: "focus", hidden: true }, { id: "nope", hidden: true }] })), new Set(), "无关卡片不算");
eq([...hiddenFromLayout(lay(true))].sort(), ["clipboard", "notes"], "读出关掉的模块");
eq(toolOff("clipboard.list", hiddenFromLayout(lay(true))), true, "剪贴板工具未启用");
eq(toolOff("clipboard.list", hiddenFromLayout(lay(false))), false, "剪贴板开着");
eq(toolOff("todo.list", hiddenFromLayout(lay(true))), false, "待办不受影响");
eq(toolOff("screen.capture", hiddenFromLayout(lay(true))), false, "无模块工具不算");
console.log("moduleTools: 全部自测通过（" + checks + " 项断言）");
