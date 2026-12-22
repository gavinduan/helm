// 专注历史：按天记账的纯函数，不碰 DOM 也不碰 Tauri。
//
// 存储形状（settings 里的 focus.history）：{ "2026-12-17": { rounds: 2, minutes: 50 }, ... }
// 键沿用 focus.ts 一直用的 "YYYY-M-D"（月、日不补零），保证与旧 focus_day 对得上。

export interface DayStat {
  rounds: number;
  minutes: number;
}

export type History = Record<string, DayStat>;

/** settings 里的键名。focus.ts 负责读写，这里只提供名字与规则。 */
export const HISTORY_KEY = "focus.history";
/** 历史保留天数（含今天）。 */
export const KEEP_DAYS = 90;

/** 本地日期键，形如 "2026-12-17"（月、日不补零）。 */
export function dayKey(d: Date = new Date()): string {
  return `${d.getFullYear()}-${d.getMonth() + 1}-${d.getDate()}`;
}

/** 把 'YYYY-M-D' 解析回当天 00:00 的本地时间；不合法返回 null。 */
export function parseDayKey(key: string): Date | null {
  const m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(key);
  if (!m) return null;
  const y = Number(m[1]);
  const mo = Number(m[2]);
  const d = Number(m[3]);
  if (mo < 1 || mo > 12 || d < 1 || d > 31) return null;
  const dt = new Date(y, mo - 1, d);
  // 2026-2-31 会被 Date 滚到 3 月：滚过的键不是合法日期，直接丢。
  if (dt.getFullYear() !== y || dt.getMonth() !== mo - 1 || dt.getDate() !== d) return null;
  return dt;
}

function cleanCount(n: unknown): number {
  const v = Number(n);
  if (!Number.isFinite(v) || v <= 0) return 0;
  return Math.round(v);
}

/** 保留最近 keep 天（含今天）的条目；未来日期与解析不了的键丢掉。 */
export function pruneHistory(h: History, now: Date = new Date(), keep: number = KEEP_DAYS): History {
  const cutoff = new Date(now.getFullYear(), now.getMonth(), now.getDate() - (keep - 1)).getTime();
  const end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1).getTime();
  const out: History = {};
  for (const key of Object.keys(h)) {
    const dt = parseDayKey(key);
    if (!dt) continue;
    const t = dt.getTime();
    if (t < cutoff || t >= end) continue;
    const e = h[key];
    const rounds = cleanCount(e?.rounds);
    const minutes = cleanCount(e?.minutes);
    if (rounds > 0 || minutes > 0) out[key] = { rounds, minutes };
  }
  return out;
}

/** 解析 settings 里的原值：坏 JSON、旧形状、负数、未来日期都只会得到一份干净的历史。 */
export function parseHistory(raw: string | null | undefined, now: Date = new Date()): History {
  if (!raw) return {};
  try {
    const v: unknown = JSON.parse(raw);
    if (!v || typeof v !== "object" || Array.isArray(v)) return {};
    return pruneHistory(v as History, now);
  } catch {
    return {};
  }
}

export interface RecentDay {
  key: string;
  date: Date;
  /** 几号（1–31）。 */
  day: number;
  /** 周几：'一' … '日'。 */
  weekday: string;
  rounds: number;
  minutes: number;
  isToday: boolean;
}

const WEEK = ["日", "一", "二", "三", "四", "五", "六"];

/** 最近 n 天（含今天），从旧到新。没有记录的日期补 0。按本地日历日逐天回退，不用减 86400000。 */
export function recentDays(history: History, n: number, now: Date = new Date()): RecentDay[] {
  const count = Math.max(1, Math.floor(n));
  const out: RecentDay[] = [];
  for (let k = count - 1; k >= 0; k--) {
    const date = new Date(now.getFullYear(), now.getMonth(), now.getDate() - k);
    const key = dayKey(date);
    const e = history[key];
    out.push({
      key,
      date,
      day: date.getDate(),
      weekday: WEEK[date.getDay()],
      rounds: cleanCount(e?.rounds),
      minutes: cleanCount(e?.minutes),
      isToday: k === 0,
    });
  }
  return out;
}

/** 连续专注天数：今天有就从今天往回数；今天还没有但昨天有，就从昨天往回数（今天还没过完）；否则 0。 */
export function streakOf(history: History, now: Date = new Date()): number {
  const y = now.getFullYear();
  const m = now.getMonth();
  const d = now.getDate();
  const has = (offset: number): boolean => {
    const dt = new Date(y, m, d - offset);
    const e = history[dayKey(dt)];
    return !!e && cleanCount(e.rounds) > 0;
  };
  let offset = has(0) ? 0 : has(1) ? 1 : -1;
  if (offset < 0) return 0;
  let n = 0;
  // 上限 10 年足够挡住任何脏数据造成的死循环。
  while (offset < 3660 && has(offset)) {
    n += 1;
    offset += 1;
  }
  return n;
}

export interface Totals {
  rounds: number;
  minutes: number;
  /** 有至少一轮完成的天数。 */
  activeDays: number;
}

/** 最近 days 天（含今天）的合计。 */
export function totalsOf(history: History, days: number, now: Date = new Date()): Totals {
  const out: Totals = { rounds: 0, minutes: 0, activeDays: 0 };
  for (const d of recentDays(history, days, now)) {
    out.rounds += d.rounds;
    out.minutes += d.minutes;
    if (d.rounds > 0) out.activeDays += 1;
  }
  return out;
}
