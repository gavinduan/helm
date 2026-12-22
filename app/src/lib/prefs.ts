// 偏好设置：全部落在 settings 表（key 前缀 pref.），不进 localStorage。
//
// 为什么集中成一个 store：设置页里有四个页签共享同一份状态，
// 每页各自 invoke 一遍会让「改一个开关」变成四条写库请求。
// 写库是 fire-and-forget：UI 立刻生效，失败只 toast——设置不该因为
// 一次写盘失败而卡住。
import { reactive } from "vue";
import { invoke, inTauri } from "./ipc";
import { TOOLS, defaultPerm, type Perm } from "./toolCatalog";
import { normalizeLocale, setLocale, type Locale } from "./i18n";

export type Motion = "standard" | "reduce";
export type Autonomy = "observe" | "assist" | "auto";
export type RuleEffect = "allow" | "ask" | "deny";
/** 界面主题（v0.40）：跟随 Windows 的「应用模式」，或固定成深色 / 亮色。 */
export type Theme = "system" | "dark" | "light";

/** 应用内界面缩放（百分比）。Windows 的显示缩放由 WebView2 自动跟随（devicePixelRatio），
 *  这一档是在那之上再整体放大/缩小：设计稿正文 13px、标签 7–10px，在高分屏上偏小。 */
export const ZOOM_MIN = 75;
export const ZOOM_MAX = 200;
/** 设置页里摆出来的几档。 */
export const ZOOM_OPTIONS = [90, 100, 110, 125, 150];
/** Ctrl + / - 走的细梯子（装得下 75–200 之间所有常用档）。 */
const ZOOM_LADDER = [75, 80, 90, 100, 110, 125, 150, 175, 200];

/** 参数级规则（ARCHITECTURE §16.5）：`shell.run(git push:*)` 或整工具的 `window.focus`。 */
export interface Rule {
  pattern: string;
  effect: RuleEffect;
}

/** 规则文本与后端 split_rule 对齐：name 或 name(args)，括号里允许 | 和 glob/前缀。 */
export function validRulePattern(raw: string): boolean {
  const p = raw.trim();
  if (!p) return false;
  const i = p.indexOf("(");
  if (i >= 0) {
    if (!p.endsWith(")")) return false;
    const tool = p.slice(0, i).trim();
    const inner = p.slice(i + 1, -1).trim();
    if (!tool || /\s/.test(tool) || !inner) return false;
    return TOOLS.some((t) => t.name.toLowerCase() === tool.toLowerCase());
  }
  return !/\s/.test(p) && TOOLS.some((t) => t.name.toLowerCase() === p.toLowerCase());
}

export interface Prefs {
  /** 首帧后自动全屏。 */
  autoFullscreen: boolean;
  /** 动效强度（DESIGN §14.5）。 */
  motion: Motion;
  /** Agent 自主程度（AGENT §3）。 */
  autonomy: Autonomy;
  /** 逐工具权限覆盖，只存改过的。 */
  perms: Record<string, Perm>;
  /** 主动触发开关（AGENT §4 六条）。 */
  triggers: Record<string, boolean>;
  /** 参数级规则，按顺序求值：deny → allow → ask → 逐工具 → 默认。 */
  rules: Rule[];
  /** 应用内界面缩放百分比（75–200，默认 100）。 */
  zoom: number;
  /** 界面主题：跟随系统 / 固定深色 / 固定亮色（v0.40）。 */
  theme: Theme;
  /** 界面语言（v0.87）：简体中文 / English。 */
  locale: Locale;
}

export const TRIGGERS = [
  { key: "morning", name: "晨间简报", sub: "08:30 · 待办 + 日历 + 天气 + 昨天的未完成", on: true },
  { key: "meeting", name: "会前 15 分钟", sub: "日程开始前 15 分钟 → 起 pre-meeting 摆好材料", on: true },
  { key: "evening", name: "日终复盘", sub: "18:30 · 完成率 + 未完成 + 明天建议", on: true },
  { key: "clip", name: "剪贴板堆积", sub: "未固定的条目堆到 20 条 → 提一句整理建议", on: true },
  { key: "focus", name: "开始专注", sub: "进入全屏专注即开始计时 · 跑着时挡下全部通知，暂停 / 放弃 / 跑完恢复", on: false },
  { key: "idle", name: "长时间空闲", sub: "40 分钟没输入（08:00–22:00）→ 问一句要不要收尾", on: false },
];

const DEFAULT: Prefs = {
  autoFullscreen: true,
  motion: "standard",
  autonomy: "assist",
  perms: {},
  triggers: Object.fromEntries(TRIGGERS.map((t) => [t.key, t.on])),
  rules: [],
  zoom: 100,
  theme: "system",
  locale: "zh-CN",
};

export const prefs = reactive<Prefs>({
  ...DEFAULT,
  perms: {},
  triggers: { ...DEFAULT.triggers },
  rules: [],
});

/** 读回一次。坏数据（手改过 / 旧版本）逐字段兜底，不让一个字段炸整页。 */
export async function loadPrefs(): Promise<void> {
  try {
    const raw = await invoke<string | null>("setting_get", { key: "pref.v1" });
    if (!raw) return;
    const v = JSON.parse(raw) as Partial<Prefs>;
    if (typeof v.autoFullscreen === "boolean") prefs.autoFullscreen = v.autoFullscreen;
    if (v.motion === "standard" || v.motion === "reduce") prefs.motion = v.motion;
    if (v.autonomy === "observe" || v.autonomy === "assist" || v.autonomy === "auto") prefs.autonomy = v.autonomy;
    if (typeof v.zoom === "number" && Number.isFinite(v.zoom)) {
      prefs.zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(v.zoom)));
    }
    if (v.theme === "system" || v.theme === "dark" || v.theme === "light") prefs.theme = v.theme;
    if (typeof v.locale === "string") {
      prefs.locale = normalizeLocale(v.locale);
      setLocale(prefs.locale);
    }
    if (v.perms && typeof v.perms === "object") {
      // 只收认识的工具名与合法的三档，其余丢掉：目录会变，旧键不该残留。
      const names = new Set(TOOLS.map((t) => t.name));
      const clean: Record<string, Perm> = {};
      for (const [k, val] of Object.entries(v.perms)) {
        if (names.has(k) && (val === "auto" || val === "ask" || val === "deny")) clean[k] = val;
      }
      prefs.perms = clean;
    }
    if (v.triggers && typeof v.triggers === "object") {
      for (const t of TRIGGERS) {
        const val = (v.triggers as Record<string, unknown>)[t.key];
        if (typeof val === "boolean") prefs.triggers[t.key] = val;
      }
    }
    if (Array.isArray(v.rules)) {
      const seen = new Set<string>();
      const clean: Rule[] = [];
      for (const it of v.rules) {
        if (!it || typeof it !== "object") continue;
        const r = it as Partial<Rule>;
        if (typeof r.pattern !== "string" || typeof r.effect !== "string") continue;
        const eff = r.effect;
        if (eff !== "allow" && eff !== "ask" && eff !== "deny") continue;
        if (!validRulePattern(r.pattern)) continue;
        const key = r.pattern.trim().toLowerCase();
        if (seen.has(key)) continue;
        seen.add(key);
        clean.push({ pattern: r.pattern.trim(), effect: eff });
        if (clean.length >= 50) break;
      }
      prefs.rules = clean;
    }
  } catch (e) {
    console.error("读偏好失败，用默认值", e);
  }
}

let saveTimer = 0;
let pending = false;
/** 改完就存，但不为一次点击写一次盘：80ms 内的连续改动合成一次。 */
function scheduleSave() {
  clearTimeout(saveTimer);
  pending = true;
  saveTimer = window.setTimeout(() => void writeNow(), 80);
}

async function writeNow(): Promise<void> {
  pending = false;
  clearTimeout(saveTimer);
  try {
    // v0.79：pref.v1.always（审批卡上点「始终允许」写回的工具名单）由 Rust 维护，
    // 这个 store 不拥有它——写回前先从库里读一遍，免得把刚点的「始终允许」覆盖没了。
    let always: unknown = undefined;
    try {
      const raw = await invoke<string | null>("setting_get", { key: "pref.v1" });
      if (raw) {
        const cur = JSON.parse(raw) as { always?: unknown };
        if (Array.isArray(cur.always)) always = cur.always;
      }
    } catch {
      /* 读不到就按没有处理 */
    }
    const body: Record<string, unknown> = { ...prefs };
    if (always !== undefined) body.always = always;
    await invoke("setting_set", { key: "pref.v1", value: JSON.stringify(body) });
  } catch (e) {
    console.error("存偏好失败", e);
  }
}

/** 立刻落盘。改完马上要读回来的地方用（例如定时日程：让后端重新算下次时间）。
 *  合批写是为了省盘，但「秒读回」的路径不能被 80ms 拖成一步的滞后。 */
export async function flushPrefs(): Promise<void> {
  if (pending) await writeNow();
}

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]): void {
  prefs[key] = value;
  // v0.87：语言切换立刻生效（响应式 i18n.locale），同时照常进 pref.v1 落库。
  if ((key as string) === "locale") setLocale(value);
  scheduleSave();
}

export function permOf(name: string): Perm {
  const over = prefs.perms[name];
  if (over) return over;
  const t = TOOLS.find((x) => x.name === name);
  return t ? defaultPerm(t) : "ask";
}

export function setPerm(name: string, p: Perm, force = false): void {
  const t = TOOLS.find((x) => x.name === name);
  // 改回默认值就把覆盖删掉：否则「几项已改」永远数不清，恢复默认也失去意义。
  // v0.79：force=true 时即使等于默认值也写下覆盖——工具在「始终允许」名单里时，
  // 界面把它显示成「自动」；用户点「询问」是要显式压过「始终允许」，不能因为
  // 它和默认值相同就删掉覆盖（那样后端仍按 always 放行，点了等于没点）。
  if (t && defaultPerm(t) === p && !force) delete prefs.perms[name];
  else prefs.perms[name] = p;
  scheduleSave();
}

export function overrideCount(): number {
  return Object.keys(prefs.perms).length;
}

export function resetPerms(): void {
  prefs.perms = {};
  scheduleSave();
}

/** 加一条参数级规则；同一 pattern 已存在时改效果而不是叠加。返回 false 表示格式不认。 */
export function addRule(pattern: string, effect: RuleEffect): boolean {
  const p = pattern.trim();
  if (!validRulePattern(p) || prefs.rules.length >= 50) return false;
  const hit = prefs.rules.find((r) => r.pattern.toLowerCase() === p.toLowerCase());
  if (hit) hit.effect = effect;
  else prefs.rules.push({ pattern: p, effect });
  scheduleSave();
  return true;
}

export function removeRule(pattern: string): void {
  const key = pattern.trim().toLowerCase();
  prefs.rules = prefs.rules.filter((r) => r.pattern.toLowerCase() !== key);
  scheduleSave();
}

export function resetRules(): void {
  prefs.rules = [];
  scheduleSave();
}

export function ruleCount(): number {
  return prefs.rules.length;
}

export function setTrigger(key: string, on: boolean): void {
  prefs.triggers[key] = on;
  scheduleSave();
}

/** 动效减少时给 <html> 挂一个属性，CSS 里统一降级（而不是每个组件自己判断）。 */
export function applyMotion(): void {
  document.documentElement.dataset.motion = prefs.motion;
}

/** 把界面缩放应用到 WebView。
 *  Windows 自己的显示缩放（125% / 150% / 175%）WebView2 会自动跟随（devicePixelRatio 会变）；
 *  这里是在那之上再整体放大/缩小 Helm 的界面——设计稿正文只有 13px、标签 7–10px，
 *  在 4K 屏上哪怕跟着系统缩放也会偏小。真身走 Rust 的 set_zoom（WebView2 SetZoomFactor），
 *  浏览器预览没有这个 API，用 CSS zoom 近似。 */
export async function applyZoom(): Promise<void> {
  const scale = prefs.zoom / 100;
  if (!inTauri) {
    (document.documentElement.style as CSSStyleDeclaration & { zoom: string }).zoom = String(scale);
    return;
  }
  try {
    await invoke("ui_set_zoom", { scale });
  } catch (e) {
    console.error("应用界面缩放失败", e);
  }
}

export function setZoom(pct: number): void {
  const v = Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Math.round(pct)));
  if (prefs.zoom === v) return;
  prefs.zoom = v;
  scheduleSave();
}

/** Ctrl + / - 沿细梯子走一档（设置页那五档之外也够得着 75–200）。 */
export function zoomStep(dir: 1 | -1): void {
  const cur = prefs.zoom;
  if (dir > 0) {
    setZoom(ZOOM_LADDER.find((z) => z > cur) ?? ZOOM_MAX);
  } else {
    setZoom([...ZOOM_LADDER].reverse().find((z) => z < cur) ?? ZOOM_MIN);
  }
}

export function zoomReset(): void {
  setZoom(100);
}

/** ── 主题（v0.40）────────────────────────────────────────────────────
 *  切换只靠 <html data-theme="dark|light">：tokens.css 的 :root[data-theme="light"]
 *  覆盖颜色 token，组件里不写分支。prefs.theme 是三档，system 时跟着
 *  Windows 的「应用模式」（prefers-color-scheme）走，并监听系统切换。
 *  深色是默认：旧库里没有 theme 字段时按「跟随系统」处理，但系统若是深色
 *  则完全等同旧观感；若系统是浅色，老用户第一次升级会看到亮色——这是
 *  「跟随系统」的应有之义，设置页随时可以改回固定深色。 */
const darkMq = (): MediaQueryList | null =>
  typeof window !== "undefined" && typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)")
    : null;

/** 当前实际生效的主题（不写回 prefs）。 */
export function resolvedTheme(): "dark" | "light" {
  if (prefs.theme === "light" || prefs.theme === "dark") return prefs.theme;
  return darkMq()?.matches === false ? "light" : "dark";
}

/** 把主题挂到 <html> 上，并同步给 Rust：WebView2 的底色（重绘前的闪烁、滚动回弹露出的底）
 *  由 set_background_color 决定，不跟着 CSS 变，所以换主题时要一起改。
 *  follow = prefs.theme === "system"：这时 Rust 必须调 set_theme(None)，让 WebView2
 *  的 preferred color scheme 回到 Auto；否则它会被上一次钉死的值卡住，
 *  matchMedia 永远报旧皮肤，「跟随系统」就再也跟不回来了。 */
export function applyTheme(): void {
  const t = resolvedTheme();
  document.documentElement.dataset.theme = t;
  if (inTauri) {
    void invoke("ui_set_theme", { theme: t, follow: prefs.theme === "system" }).catch((e) =>
      console.error("同步窗口底色失败", e),
    );
  }
}

export function setTheme(t: Theme): void {
  if (prefs.theme === t) return;
  prefs.theme = t;
  scheduleSave();
}

let mqBound = false;
/** 只绑一次：系统在深浅之间切换时，只有「跟随系统」才需要重挂属性。 */
export function watchSystemTheme(): void {
  if (mqBound) return;
  const mq = darkMq();
  if (!mq) return;
  mqBound = true;
  const onChange = () => {
    if (prefs.theme === "system") applyTheme();
  };
  if (typeof mq.addEventListener === "function") mq.addEventListener("change", onChange);
  else (mq as MediaQueryList & { addListener?: (cb: () => void) => void }).addListener?.(onChange);
}
