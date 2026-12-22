// 待办的日期小工具：输入「明天 10:00」这种话，解析成截止时间。
//
// 为什么不做成完整的自然语言解析：待办的价值在于「写下来」这一步，
// 用户在输入框里敲的通常是「明天下午三点前交设计稿」这类固定说法。
// 认识十来个词就够覆盖八成，认不出来的部分原样留在标题里，不丢信息。
//
// 全部是纯函数，好测（ARCHITECTURE §8：前端单测只测纯函数）。

const WEEK = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

/** 当天 00:00 的时间戳（本地时区）。 */
export function startOfDay(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** 两个时间戳是否同一天（本地时区）。 */
export function sameDay(a: number, b: number): boolean {
  return startOfDay(a) === startOfDay(b);
}

/** 相差几天：0 今天、1 明天、-1 昨天。按自然日算，不看小时。 */
export function dayDiff(ts: number, base = Date.now()): number {
  return Math.round((startOfDay(ts) - startOfDay(base)) / 86400000);
}

export interface Parsed {
  /** 去掉日期短语后的标题。 */
  title: string;
  /** 解析出的截止时刻；没认出来就是 null。 */
  due: number | null;
  /** 优先级 0/1/2；没写就是 1。 */
  priority: number;
}

const PRI_WORDS: Array<[RegExp, number]> = [
  [/!(3|高)\s*$/, 2],
  [/!(2|中)\s*$/, 1],
  [/!(1|低)\s*$/, 0],
];

/**
 * 解析一行输入。返回的 title 已经剥掉了被识别的部分，
 * 认不出来的内容一概留在标题里——宁可少解析，不要吞字。
 */
export function parseTodo(raw: string, base = Date.now()): Parsed {
  let text = raw.trim();
  let priority = 1;

  // 优先级后缀：!1 / !2 / !3 或 !低 / !中 / !高
  for (const [re, p] of PRI_WORDS) {
    if (re.test(text)) {
      priority = p;
      text = text.replace(re, "").trim();
      break;
    }
  }

  let due: number | null = null;
  let day: number | null = null;
  let hour: number | null = null;
  let minute = 0;

  // 先摘时间：10:00 / 10点 / 10点半 / 下午三点
  const tm = text.match(/(上午|下午|晚上|早上|中午)?\s*(\d{1,2})\s*[:：点]\s*(\d{1,2})?\s*(半|分)?/);
  if (tm) {
    let h = Number(tm[2]);
    const m = tm[3] ? Number(tm[3]) : tm[4] === "半" ? 30 : 0;
    const seg = tm[1] ?? "";
    if ((seg === "下午" || seg === "晚上") && h < 12) h += 12;
    if (seg === "中午" && h < 11) h += 12;
    if (h >= 0 && h <= 23 && m >= 0 && m <= 59) {
      hour = h;
      minute = m;
      text = text.replace(tm[0], "").trim();
    }
  }

  // 再摘日期：今天/明天/后天/大后天/周一…周日/下周X/3月5日/3-5
  const dm = text.match(/(今天|明天|后天|大后天|今晚|明早|\d{1,2}\s*月\s*\d{1,2}\s*[日号]?|\d{1,2}[-/]\d{1,2}|下周[一二三四五六日天]|周[一二三四五六日天]|星期[一二三四五六日天])/);
  if (dm) {
    const token = dm[1].replace(/\s/g, "");
    const today = startOfDay(base);
    if (token === "今天" || token === "今晚") day = today;
    else if (token === "明天" || token === "明早") day = today + 86400000;
    else if (token === "后天") day = today + 2 * 86400000;
    else if (token === "大后天") day = today + 3 * 86400000;
    else if (/^下周[一二三四五六日天]$/.test(token)) {
      // 下周一 = 本周日之后第一个周一
      const target = "一二三四五六日".indexOf(token[2] === "天" ? "日" : token[2]);
      const d = new Date(today);
      const dow = d.getDay(); // 0=周日
      const delta = ((target + 1 - dow + 7) % 7) + 7;
      day = today + delta * 86400000;
    } else if (/^(周|星期)[一二三四五六日天]$/.test(token)) {
      const ch = token[token.length - 1];
      const target = "一二三四五六日".indexOf(ch === "天" ? "日" : ch);
      const dow = new Date(today).getDay();
      let delta = (target + 1 - dow + 7) % 7;
      if (delta === 0) delta = 7; // 说「周五」时如果今天就是周五，指的是下一个
      day = today + delta * 86400000;
    } else if (/月/.test(token)) {
      const [, mo, da] = token.match(/(\d{1,2})月(\d{1,2})/)!;
      const y = new Date(base).getFullYear();
      const d = new Date(y, Number(mo) - 1, Number(da));
      // 已经过去的月份，指的是明年。
      if (d.getTime() < today) d.setFullYear(y + 1);
      day = d.getTime();
    } else if (/[-/]/.test(token)) {
      const [, mo, da] = token.match(/(\d{1,2})[-/](\d{1,2})/)!;
      const y = new Date(base).getFullYear();
      const d = new Date(y, Number(mo) - 1, Number(da));
      if (d.getTime() < today) d.setFullYear(y + 1);
      day = d.getTime();
    }
    if (day !== null) text = text.replace(dm[0], "").trim();
  }

  if (day !== null) {
    const d = new Date(day);
    // 说了日子没说钟点：默认当天 23:59，这样「明天交」不会一过零点就变逾期。
    d.setHours(hour ?? 23, hour === null ? 59 : minute, 0, 0);
    due = d.getTime();
  } else if (hour !== null) {
    // 只有钟点：今天这个时候；已经过了就顺延到明天。
    const d = new Date(base);
    d.setHours(hour, minute, 0, 0);
    if (d.getTime() <= base) d.setDate(d.getDate() + 1);
    due = d.getTime();
  }

  text = text.replace(/\s{2,}/g, " ").replace(/^[，,、\s]+|[，,、\s]+$/g, "");
  return { title: text, due, priority };
}

/** 截止时间的短标签：「今天 18:00」「明天 09:00」「逾期 2 天」「03-15」。 */
export function dueLabel(due: number | null, withTime = true, base = Date.now()): string {
  if (due === null) return "";
  const d = new Date(due);
  const hm = `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
  const diff = dayDiff(due, base);
  const tail = withTime && !(d.getHours() === 23 && d.getMinutes() === 59) ? ` ${hm}` : "";
  if (diff === 0) return `今天${tail}`;
  if (diff === 1) return `明天${tail}`;
  if (diff === 2) return `后天${tail}`;
  if (diff === -1) return `昨天${tail}`;
  if (diff < -1) return `逾期 ${-diff} 天`;
  if (diff < 7) return `${WEEK[d.getDay()]}${tail}`;
  const y = d.getFullYear() === new Date().getFullYear() ? "" : `${d.getFullYear()}-`;
  return `${y}${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}${tail}`;
}

export type Bucket = "overdue" | "today" | "tomorrow" | "later" | "someday" | "done";

/** 一条待办落到哪个分组。已完成单独一组，不参与日期判断。 */
export function bucketOf(t: { done: boolean; due_at: number | null }, base = Date.now()): Bucket {
  if (t.done) return "done";
  if (t.due_at === null) return "someday";
  const diff = dayDiff(t.due_at, base);
  if (diff < 0) return "overdue";
  if (diff === 0) return "today";
  if (diff === 1) return "tomorrow";
  return "later";
}

export const BUCKET_LABEL: Record<Bucket, string> = {
  overdue: "逾期",
  today: "今天",
  tomorrow: "明天",
  later: "之后",
  someday: "没有日期",
  done: "已完成",
};

export const BUCKET_ORDER: Bucket[] = ["overdue", "today", "tomorrow", "later", "someday", "done"];

/** datetime-local 控件要的 'YYYY-MM-DDTHH:mm'（本地时区，不是 UTC）。 */
export function toLocalInput(ts: number | null): string {
  if (ts === null) return "";
  const d = new Date(ts);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}

/** datetime-local 的值转回时间戳；空串是 null。 */
export function fromLocalInput(v: string): number | null {
  if (!v) return null;
  const t = new Date(v).getTime();
  return Number.isNaN(t) ? null : t;
}
