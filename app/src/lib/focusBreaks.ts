declare const process: { argv: string[]; exitCode?: number } | undefined;

// 专注中断记账（v0.89）：专注中的「打断」是值得记一笔的。
// 口径（写进 README / PRODUCT）：
//   · 一轮在「跑着」的时候被暂停（卡片或全屏按暂停），记 1 次「打断」——不是放弃，回来还能接着走；
//   · 同一轮里暂停了又继续、又暂停，只算 1 次（一轮最多记一次打断）；
//   · 放弃这一轮（reset 回到 25:00，不计轮次）不算打断，另有「放弃」计数；
//   · 退出全屏专注模式只是收起界面，计时照跑，不算打断；
//   · 跑满一轮记轮次与分钟，打断 / 放弃不计入完成。
// 存放：settings.focus.breaks = { "YYYY-M-D": { count, abandoned } }，跟 focus.history 同一天键、同样保留 90 天。

export interface BreakStat {
  /** 当天被打断的次数（每轮至多 1 次）。 */
  count: number;
  /** 当天放弃了多少轮（reset 放弃的半途而废）。 */
  abandoned: number;
}

export type BreakHistory = Record<string, BreakStat>;

/** settings 里的键名。focus.ts 负责读写；这里只提供名字与规则。 */
export const BREAKS_KEY = "focus.breaks";
export const KEEP_DAYS = 90;

const clean = (n: unknown): number => {
  const v = Number(n);
  if (!Number.isFinite(v) || v <= 0) return 0;
  return Math.round(v);
};

/** 本地日期键，形如 "2026-12-17"（月、日不补零），与 focusStats.dayKey 同一口径。 */
export function dayKey(d: Date = new Date()): string {
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
}

function parseDayKey(key: string): Date | null {
  const m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(key);
  if (!m) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]);
  const d = Number(m[3]);
  if (mo < 1 || mo > 12 || d < 1 || d > 31) return null;
  const dt = new Date(y, mo - 1, d);
  if (dt.getFullYear() !== y || dt.getMonth() !== mo - 1 || dt.getDate() !== d) return null;
  return dt;
}

/** 只留最近 keep 天（含今天）；解析不了的键与未来日期丢掉，空条目不留。 */
export function pruneBreaks(h: BreakHistory, now: Date = new Date(), keep: number = KEEP_DAYS): BreakHistory {
  const cutoff = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (keep - 1)).getTime();
  const end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();
  const out: BreakHistory = {};
  for (const key of Object.keys(h)) {
    const dt = parseDayKey(key);
    if (!dt) continue;
    const t = dt.getTime();
    if (t < cutoff || t >= end) continue;
    const e = h[key];
    const count = clean(e?.count);
    const abandoned = clean(e?.abandoned);
    if (count > 0 || abandoned > 0) out[key] = { count, abandoned };
  }
  return out;
}

/** 宽容解析 settings 原文：坏 JSON / 旧形状 / 负数 / 未来日期都只得到一份干净的账。 */
export function parseBreaks(raw: string | null | undefined, now: Date = new Date()): BreakHistory {
  if (!raw) return {};
  try {
    const v: unknown = JSON.parse(raw);
    if (!v || typeof v !== "object" || Array.isArray(v)) return {};
    return pruneBreaks(v as BreakHistory, now);
  } catch {
    return {};
  }
}

/** 记一次打断或放弃。返回新对象（不改传入的）。 */
export function bumpBreak(h: BreakHistory, kind: "count" | "abandoned", day: string = dayKey()): BreakHistory {
  const prev = h[day] ?? { count: 0, abandoned: 0 };
  const next = { count: prev.count, abandoned: prev.abandoned };
  next[kind] = clean(next[kind]) + 1;
  return { ...h, [day]: next };
}

/** 某天的账；没有就是两个 0。 */
export function breakOf(h: BreakHistory, day: string): BreakStat {
  const e = h[day];
  return { count: clean(e?.count), abandoned: clean(e?.abandoned) };
}

export interface BreakTotals {
  /** 打断合计。 */
  count: number;
  /** 放弃合计。 */
  abandoned: number;
  /** 被打断过的天数。 */
  days: number;
}

/** 最近 n 天（含今天）的打断 / 放弃合计。 */
export function breakTotals(h: BreakHistory, n: number, now: Date = new Date()): BreakTotals {
  const out: BreakTotals = { count: 0, abandoned: 0, days: 0 };
  const days = Math.max(1, Math.floor(n));
  for (let k = days - 1; k >= 0; k--) {
    const d = new Date(now.getFullYear(), now.getMonth(), now.getDate() - k);
    const e = breakOf(h, dayKey(d));
    out.count += e.count;
    out.abandoned += e.abandoned;
    if (e.count > 0) out.days += 1;
  }
  return out;
}

/** 一句人话：今天打断几次、放弃几次。 */
export function breakLine(today: BreakStat): string {
  const parts: string[] = [];
  if (today.count > 0) parts.push(`打断 ${today.count} 次`);
  if (today.abandoned > 0) parts.push(`放弃 ${today.abandoned} 轮`);
  return parts.length ? parts.join(" · ") : "今天还没被打断过";
}

/** 一轮的「完整程度」：完成轮次 ÷（完成 + 放弃），只作说明用；没有记录时 0。 */
export function finishRate(roundsDone: number, abandoned: number): number {
  const total = clean(roundsDone) + clean(abandoned);
  if (!total) return 0;
  return Math.round((clean(roundsDone) / total) * 100);
}

// ---- 自测：node helm/app/src/lib/focusBreaks.ts ----
let ok = 0;
function eq<T>(got: T, want: T, msg: string): void {
  if (JSON.stringify(got) !== JSON.stringify(want)) throw new Error(`✗ ${msg}: got=${JSON.stringify(got)} want=${JSON.stringify(want)}`);
  ok += 1;
}
function assert(c: boolean, msg: string): void {
  if (!c) throw new Error(`✗ ${msg}`);
  ok += 1;
}

const now = new Date(2026, 11, 20, 23, 0, 0);
const k0 = dayKey(now);
eq(k0, "2026-12-20", "dayKey 不补零");
eq(parseBreaks(null, now), {}, "空原文 → 空账");
eq(parseBreaks("not json", now), {}, "坏 JSON → 空账");
eq(parseBreaks("[1,2]", now), {}, "数组不是账");
eq(parseBreaks("{\"2026-12-20\":{\"count\":2}}", now), { "2026-12-20": { count: 2, abandoned: 0 } }, "缺 abandoned 补 0");
eq(parseBreaks("{\"2026-12-20\":{\"count\":-1,\"abandoned\":1.6}}", now), { "2026-12-20": { count: 0, abandoned: 2 } }, "负数归零、小数四舍五入");
eq(parseBreaks("{\"2026-12-20\":{\"count\":0,\"abandoned\":0}}", now), {}, "全零不留条目");
eq(parseBreaks("{\"2026-12-21\":{\"count\":1}}", now), {}, "未来日期丢掉");
eq(parseBreaks("{\"2026-9-22\":{\"count\":1}}\n", now), { "2026-9-22": { count: 1, abandoned: 0 } }, "保留最近 90 天内的过去日期（90 天窗口第一天）");
eq(parseBreaks("{\"2026-9-21\":{\"count\":1}}", now), {}, "第 91 天丢掉");
eq(parseBreaks("{\"2026-2-31\":{\"count\":1}}", now), {}, "滚月日期不认");

let h: BreakHistory = {};
h = bumpBreak(h, "count", "2026-12-20");
h = bumpBreak(h, "count", "2026-12-20");
h = bumpBreak(h, "abandoned", "2026-12-20");
eq(h["2026-12-20"], { count: 2, abandoned: 1 }, "bump 累加");
eq(breakOf(h, "2026-12-20"), { count: 2, abandoned: 1 }, "breakOf 读当天");
eq(breakOf(h, "2026-12-19"), { count: 0, abandoned: 0 }, "没记录的天归零");
eq(h["2026-12-20"].count, 2, "bump 不改旧对象");

eq(breakTotals(h, 1, now), { count: 2, abandoned: 1, days: 1 }, "最近 1 天");
eq(breakTotals({ "2026-12-19": { count: 1, abandoned: 0 }, "2026-12-20": { count: 2, abandoned: 1 }, "2026-12-13": { count: 5, abandoned: 5 } }, 7, now), { count: 3, abandoned: 1, days: 2 }, "最近 7 天只算窗口内");
eq(breakTotals({}, 7, now), { count: 0, abandoned: 0, days: 0 }, "空账合计 0");
eq(breakTotals({ "2026-12-20": { count: 1, abandoned: 2 } }, 7, now), { count: 1, abandoned: 2, days: 1 }, "只有放弃没有打断不算被打断的日子");
eq(breakLine({ count: 2, abandoned: 1 }), "打断 2 次 · 放弃 1 轮", "breakLine 两者都有");
eq(breakLine({ count: 1, abandoned: 0 }), "打断 1 次", "breakLine 只打断");
eq(breakLine({ count: 0, abandoned: 3 }), "放弃 3 轮", "breakLine 只放弃");
eq(breakLine({ count: 0, abandoned: 0 }), "今天还没被打断过", "breakLine 空");
eq(finishRate(3, 1), 75, "完成率 3/4");
eq(finishRate(0, 0), 0, "没记录完成率 0");
eq(finishRate(2, 0), 100, "全完成 100");
eq(finishRate(0, 3), 0, "全放弃 0");

// 跨天窗口按本地日历日回退，不靠减 86400000（夏令时也稳）。
const spring = new Date(2026, 2, 30, 12, 0, 0);
eq(breakTotals({ [dayKey(new Date(2026, 2, 29))]: { count: 4, abandoned: 0 } }, 2, spring).count, 4, "跨本地日历日窗口");

if (typeof process !== "undefined" && process.argv[1] && process.argv[1].endsWith("focusBreaks.ts")) {
  console.log(`focusBreaks: 全部自测通过（${ok} 项断言）`);
}
