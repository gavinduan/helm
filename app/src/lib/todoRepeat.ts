// 待办重复（v0.52）：规则名、中文标签，以及浏览器预览（ipc.ts 的 mock）要用的「下一次截止」推算。
//
// 真机上的生成 / 撤回全在 Rust（src-tauri/src/repeat.rs 与 db::todo_toggle_ex）；这个文件只做两件事：
// 1. 给「重复」下拉与行尾徽标提供文案（REPEAT_RULES / REPEAT_LABEL）；
// 2. 让 vite dev 的浏览器预览 mock 与 Rust 同一套口径（normalizeRepeat / nextTodoDue）。
// 纯函数、不碰 IPC / Vue：`node helm/app/src/lib/todoRepeat.ts` 可直接跑断言。
//
// 口径（与 repeat.rs 一致）：
// - daily 每天、weekdays 周一至周五、weekly 与截止日同一个星期几、monthly 与锚定日同一个日号、yearly（v0.63）与锚定日同一个「月-日」；
// - 小月没有锚定日就取当月最后一天，但锚定日号不丢：1/31 → 2/28 → 3/31；
// - yearly 同理：2 月 29 日的锚在平年取 2 月 28 日，闰年回到 2 月 29 日，锚不丢；
// - 「完成后生成下一次」：至少往后走一格；逾期完成则继续沿序列往后，直到严格晚于此刻；
// - 保留原本的钟点（含秒与毫秒）；
// - 提醒随下一次继承（v0.61）：子条提醒 = 下一次截止 - (父条截止 - 父条提醒)，保持同一份提前量；算出的提醒不晚于此刻（now）时这一期不带提醒。

export type RepeatRule = "daily" | "weekdays" | "weekly" | "monthly" | "yearly";

/** 下拉里可选的五种规则（v0.63 加 yearly），顺序即展示顺序。 */
export const REPEAT_RULES: RepeatRule[] = ["daily", "weekdays", "weekly", "monthly", "yearly"];

/** 行尾徽标 / 提示语用的短标签。 */
export const REPEAT_LABEL: Record<RepeatRule, string> = {
  daily: "每天",
  weekdays: "工作日",
  weekly: "每周",
  monthly: "每月",
  yearly: "每年",
};

/** 把用户 / 模型给的规则归一化成存储写法。空串或只有空白 → null（一次性）。认不出 → 抛 string（与 Tauri 命令同文案）。 */
export function normalizeRepeat(raw: string | null | undefined): RepeatRule | null {
  if (raw === null || raw === undefined) return null;
  const r = raw.trim().toLowerCase();
  if (!r) return null;
  if ((REPEAT_RULES as string[]).includes(r)) return r as RepeatRule;
  const shown = raw.trim();
  throw `认不出重复规则「${shown}」，只支持 daily 每天 / weekdays 工作日 / weekly 每周 / monthly 每月 / yearly 每年`;
}

/** 规则的中文短标签；一次性或认不出返回空串。 */
export function repeatLabel(rule: string | null | undefined): string {
  return rule && rule in REPEAT_LABEL ? REPEAT_LABEL[rule as RepeatRule] : "";
}

function daysInMonth(y: number, m0: number): number {
  // new Date(y, m0 + 1, 0) 是 m0 月（0 基）的最后一天；月份溢出由 Date 自己进位。
  return new Date(y, m0 + 1, 0).getDate();
}

function addDay(d: Date, k: number): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + k);
}

/** 序列里严格晚于 from（只看本地日期）的下一格候选日；没有则 null。 */
function nextCandidate(rule: RepeatRule, from: Date, anchorDow: number, anchorDom: number): Date | null {
  switch (rule) {
    case "daily":
      return addDay(from, 1);
    case "weekdays": {
      let c = addDay(from, 1);
      while (c.getDay() === 0 || c.getDay() === 6) c = addDay(c, 1);
      return c;
    }
    case "weekly": {
      let c = addDay(from, 1);
      while (c.getDay() !== anchorDow) c = addDay(c, 1);
      return c;
    }
    case "monthly": {
      const dom = Math.min(31, Math.max(1, anchorDom));
      let y = from.getFullYear();
      let m = from.getMonth();
      for (let i = 0; i < 4; i++) {
        const c = new Date(y, m, Math.min(dom, daysInMonth(y, m)));
        if (c.getTime() > from.getTime()) return c;
        m += 1;
        if (m > 11) {
          m = 0;
          y += 1;
        }
      }
      return null;
    }
    case "yearly": {
      const dom = Math.min(31, Math.max(1, anchorDom));
      const m = from.getMonth();
      for (let add = 0; add < 3; add++) {
        const c = new Date(from.getFullYear() + add, m, Math.min(dom, daysInMonth(from.getFullYear() + add, m)));
        if (c.getTime() > from.getTime()) return c;
      }
      return null;
    }
  }
  return null;
}

/** 锚定日号：从 repeat_due_origin 算它在本地时区的日号 1..=31（monthly / yearly 用）。 */
export function anchorDom(origin: number): number {
  return new Date(origin).getDate();
}

/**
 * 下一次截止时间戳：从 dueAt 的原钟点出发，日期取序列里严格晚于「dueAt 当天」且严格晚于 now 的下一格。
 * originDue 是序列锚（第一次的截止时间戳），monthly 的日号、yearly 的「月-日」取自它；不传按 dueAt 自己算。
 * 认不出规则返回 null。
 */
export function nextTodoDue(dueAt: number, rule: string, now: number, originDue: number | null = null): number | null {
  const r = rule.trim().toLowerCase();
  if (!(REPEAT_RULES as string[]).includes(r)) return null;
  const due = new Date(dueAt);
  const anchor = new Date(originDue ?? dueAt);
  const anchorDow = anchor.getDay();
  const dom = anchorDom(anchor.getTime());
  // 候选日的当天钟点严格照抄 due 的本地时:分:秒.毫秒。
  const stampOn = (d: Date): number =>
    new Date(d.getFullYear(), d.getMonth(), d.getDate(), due.getHours(), due.getMinutes(), due.getSeconds(), due.getMilliseconds()).getTime();
  const start = new Date(due.getFullYear(), due.getMonth(), due.getDate());
  let c = nextCandidate(r as RepeatRule, start, anchorDow, dom);
  if (!c) return null;
  let guard = 0;
  while (stampOn(c) <= now && guard < 4_000_000) {
    c = nextCandidate(r as RepeatRule, c, anchorDow, dom);
    if (!c) return null;
    guard += 1;
  }
  return stampOn(c);
}

/**
 * 下一次的提醒时间戳（v0.61，与 Rust repeat::next_remind 同口径）：
 * 父条带提醒时，子条提醒与下一次截止保持同一份「提前量」（parentDue - parentRemind）——同一天的提前 30 分钟、
 * 提前一晚、甚至设在截止之后的提醒都照原样平移；按偏移而不是按提醒自己的日期号走，monthly（1/31 → 2/28 截止）也落在新截止之前。
 * 父条无提醒（null）或算出的提醒不严格晚于 now → null（这一期不带提醒，免得子条一生成就补响过时的提醒）。
 */
export function nextRemind(parentDue: number, parentRemind: number | null | undefined, nextDue: number, now: number): number | null {
  if (parentRemind === null || parentRemind === undefined) return null;
  const next = nextDue - (parentDue - parentRemind);
  return next > now ? next : null;
}

// ── 自测（node helm/app/src/lib/todoRepeat.ts 直接跑；不依赖任何测试框架）───────────────
let checks = 0;
function eq<T>(got: T, want: T, msg: string): void {
  checks += 1;
  if (got !== want) throw new Error('todoRepeat 自测失败：' + msg + '（得到 ' + String(got) + '，期望 ' + String(want) + '）');
}
function ok(cond: unknown, msg: string): void {
  checks += 1;
  if (!cond) throw new Error('todoRepeat 自测失败：' + msg);
}
const at = (y: number, m: number, d: number, hh: number, mm: number, ss = 0, ms = 0) => new Date(y, m - 1, d, hh, mm, ss, ms).getTime();
const show = (ts: number | null) => {
  if (ts === null) return 'null';
  const d = new Date(ts);
  const p = (n: number, w = 2) => String(n).padStart(w, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}.${p(d.getMilliseconds(), 3)}`;
};
const nextOnTime = (due: number, rule: string) => nextTodoDue(due, rule, due, due);

// 1) 归一化与标签
eq(normalizeRepeat(' daily '), 'daily', '前后空白与大小写');
eq(normalizeRepeat('WeekDays'), 'weekdays', '混合大小写');
eq(normalizeRepeat('WEEKLY'), 'weekly', '大写');
eq(normalizeRepeat('monthly'), 'monthly', 'monthly');
eq(normalizeRepeat('yearly'), 'yearly', 'yearly');
eq(normalizeRepeat(' Yearly '), 'yearly', 'yearly 大小写与空白');
eq(normalizeRepeat(''), null, '空串 = 一次性');
eq(normalizeRepeat('   '), null, '全空白 = 一次性');
eq(normalizeRepeat(null), null, 'null = 一次性');
for (const bad of ['annually', '每年', '每小时', 'weekly,monthly', 'FREQ=DAILY']) {
  let msg = '';
  try {
    normalizeRepeat(bad);
  } catch (e) {
    msg = String(e);
  }
  ok(msg.includes('认不出重复规则'), `乱写的规则要报错：${bad} → ${msg}`);
  ok(msg.includes('yearly 每年'), `错误串要列出 yearly：${msg}`);
}
eq(repeatLabel('daily'), '每天', '每天标签');
eq(repeatLabel('weekdays'), '工作日', '工作日标签');
eq(repeatLabel('weekly'), '每周', '每周标签');
eq(repeatLabel('monthly'), '每月', '每月标签');
eq(repeatLabel('yearly'), '每年', '每年标签');
eq(repeatLabel(null), '', '一次性没有标签');
eq(repeatLabel('junk'), '', '认不出没有标签');
eq(anchorDom(at(2026, 1, 31, 10, 0)), 31, '锚定日号 31');

// 2) daily：保留钟点与毫秒，跨月跨年
eq(show(nextOnTime(at(2026, 12, 31, 23, 59), 'daily')), '2027-01-01 23:59:00.000', '跨年');
eq(nextOnTime(at(2026, 12, 18, 9, 15, 0, 123), 'daily')! - at(2026, 12, 18, 9, 15, 0, 123), 86400000, '毫秒保留、正好 +1 天');
eq(show(nextOnTime(at(2026, 2, 28, 8, 0), 'daily')), '2026-03-01 08:00:00.000', '平年 2 月底');
eq(show(nextOnTime(at(2028, 2, 28, 8, 0), 'daily')), '2028-02-29 08:00:00.000', '闰年 2 月 29');
eq(show(nextOnTime(at(2026, 12, 31, 0, 0), 'daily')), '2027-01-01 00:00:00.000', '午夜钟点');

// 3) weekdays：跳过周六周日（2026-12-18 是周五）
eq(show(nextOnTime(at(2026, 12, 18, 10, 0), 'weekdays')), '2026-12-21 10:00:00.000', '周五 → 下周一');
eq(show(nextOnTime(at(2026, 12, 19, 10, 0), 'weekdays')), '2026-12-21 10:00:00.000', '周六 → 下周一');
eq(show(nextOnTime(at(2026, 12, 20, 10, 0), 'weekdays')), '2026-12-21 10:00:00.000', '周日 → 下周一');
eq(show(nextOnTime(at(2026, 12, 14, 10, 0), 'weekdays')), '2026-12-15 10:00:00.000', '周一 → 周二');
eq(show(nextOnTime(at(2026, 12, 17, 10, 0), 'weekdays')), '2026-12-18 10:00:00.000', '周四 → 周五');
eq(show(nextOnTime(at(2026, 12, 31, 9, 0), 'weekdays')), '2027-01-01 09:00:00.000', '跨年工作日');
eq(show(nextOnTime(at(2027, 1, 1, 9, 0), 'weekdays')), '2027-01-04 09:00:00.000', '元旦周五 → 周一');

// 4) weekly：永远同星期几 +7 天
eq(show(nextOnTime(at(2026, 12, 16, 14, 0), 'weekly')), '2026-12-23 14:00:00.000', '周三 → 下周三');
eq(show(nextOnTime(at(2026, 12, 20, 7, 30), 'weekly')), '2026-12-27 07:30:00.000', '周日早晨');
eq(show(nextOnTime(at(2026, 12, 28, 0, 0), 'weekly')), '2027-01-04 00:00:00.000', '跨年每周');

// 5) monthly：小月取月底，锚定日号不丢
eq(show(nextOnTime(at(2026, 1, 31, 10, 0), 'monthly')), '2026-02-28 10:00:00.000', '1/31 → 2/28');
const jan31 = at(2026, 1, 31, 10, 0);
const feb28 = at(2026, 2, 28, 10, 0);
eq(show(nextTodoDue(feb28, 'monthly', feb28, jan31)), '2026-03-31 10:00:00.000', '锚日 31：2/28 → 3/31');
eq(show(nextOnTime(at(2026, 3, 31, 10, 0), 'monthly')), '2026-04-30 10:00:00.000', '3/31 → 4/30');
eq(show(nextOnTime(at(2028, 1, 31, 10, 0), 'monthly')), '2028-02-29 10:00:00.000', '闰年 1/31 → 2/29');
eq(show(nextOnTime(at(2026, 12, 31, 23, 0), 'monthly')), '2027-01-31 23:00:00.000', '跨年 12/31 → 1/31');
const jan30 = at(2026, 1, 30, 9, 0);
const feb28nine = at(2026, 2, 28, 9, 0);
eq(show(nextTodoDue(feb28nine, 'monthly', feb28nine, jan30)), '2026-03-30 09:00:00.000', '锚日 30：2/28 → 3/30');
eq(show(nextOnTime(jan30, 'monthly')), '2026-02-28 09:00:00.000', '锚日 30：1/30 → 2/28');
const jan29 = at(2026, 1, 29, 9, 0);
eq(show(nextTodoDue(feb28nine, 'monthly', feb28nine, jan29)), '2026-03-29 09:00:00.000', '锚日 29：平年 2/28 → 3/29');
eq(show(nextOnTime(at(2028, 1, 29, 9, 0), 'monthly')), '2028-02-29 09:00:00.000', '锚日 29：闰年 1/29 → 2/29');

// 5b) yearly（v0.63）：保留「月-日」与钟点；2/29 锚在平年落 2/28，闰年回 2/29
eq(show(nextOnTime(at(2026, 12, 19, 9, 30), 'yearly')), '2027-12-19 09:30:00.000', '每年：生日 12/19 → 次年 12/19');
eq(show(nextOnTime(at(2024, 2, 29, 8, 0), 'yearly')), '2025-02-28 08:00:00.000', '每年：2/29 平年落 2/28');
const feb29 = at(2024, 2, 29, 8, 0);
eq(show(nextTodoDue(at(2025, 2, 28, 8, 0), 'yearly', at(2025, 2, 28, 8, 0), feb29)), '2026-02-28 08:00:00.000', '锚 2/29：2025-02-28 → 2026-02-28');
eq(show(nextTodoDue(at(2027, 2, 28, 8, 0), 'yearly', at(2027, 2, 28, 8, 0), feb29)), '2028-02-29 08:00:00.000', '锚 2/29：2027-02-28 → 2028-02-29 回到闰日');
eq(show(nextOnTime(at(2026, 1, 1, 0, 0), 'yearly')), '2027-01-01 00:00:00.000', '每年：元旦午夜');
eq(nextOnTime(at(2026, 3, 1, 10, 0), 'yearly')! - at(2026, 3, 1, 10, 0), 365 * 86400000, '2026-03-01 → 2027-03-01：365 天');
eq(nextOnTime(at(2027, 3, 1, 10, 0), 'yearly')! - at(2027, 3, 1, 10, 0), 366 * 86400000, '2027-03-01 → 2028-03-01：跨闰日 366 天');
const oldY = at(2023, 12, 19, 10, 0);
eq(show(nextTodoDue(oldY, 'yearly', at(2026, 12, 19, 9, 0), oldY)), '2026-12-19 10:00:00.000', '每年：逾期多年前，今天的时刻还没到 → 今天');
eq(show(nextTodoDue(oldY, 'yearly', at(2026, 12, 19, 10, 0), oldY)), '2027-12-19 10:00:00.000', '每年：今天这一格已到 → 明年');
eq(show(nextTodoDue(feb29, 'yearly', at(2026, 12, 19, 9, 0), feb29)), '2027-02-28 08:00:00.000', '每年：2/29 锚逾期到 2026 年底 → 2027-02-28');
const futY = at(2026, 12, 28, 9, 0);
eq(show(nextTodoDue(futY, 'yearly', at(2026, 12, 18, 9, 0), futY)), '2027-12-28 09:00:00.000', '每年：提前完成仍取下一年的锚定日');

// 6) 逾期完成：沿序列往后直到严格晚于此刻
const d14 = at(2026, 12, 14, 9, 0);
eq(show(nextTodoDue(d14, 'daily', at(2026, 12, 18, 10, 0), d14)), '2026-12-19 09:00:00.000', '每天逾期 4 天：明天的 09:00');
eq(show(nextTodoDue(d14, 'daily', at(2026, 12, 18, 8, 0), d14)), '2026-12-18 09:00:00.000', '每天逾期完成但今天的 09:00 还没到 → 今天 09:00');
const fri11 = at(2026, 12, 11, 10, 0);
eq(show(nextTodoDue(fri11, 'weekdays', at(2026, 12, 21, 11, 0), fri11)), '2026-12-22 10:00:00.000', '工作日：周一 11:00 完成上周五的 → 周二');
eq(show(nextTodoDue(fri11, 'weekdays', at(2026, 12, 21, 9, 0), fri11)), '2026-12-21 10:00:00.000', '工作日：周一 09:00 完成 → 今天 10:00 还没到');
const wed02 = at(2026, 12, 2, 14, 0);
eq(show(nextTodoDue(wed02, 'weekly', at(2026, 12, 18, 10, 0), wed02)), '2026-12-23 14:00:00.000', '每周：拖到 12/18 完成 → 12/23 周三');
eq(show(nextTodoDue(jan31, 'monthly', at(2026, 4, 15, 10, 0), jan31)), '2026-04-30 10:00:00.000', '每月 31 号拖到 4/15 完成 → 4/30');
const fut = at(2026, 12, 28, 9, 0);
eq(show(nextTodoDue(fut, 'weekly', at(2026, 12, 18, 9, 0), fut)), '2027-01-04 09:00:00.000', '提前完成：下一次仍严格晚于原截止');

// 7) 认不出的规则返回 null，不抛
eq(nextTodoDue(d14, 'annually', d14, d14), null, '未知规则 → null');
eq(nextTodoDue(d14, '', d14, d14), null, '空规则 → null');

// 8) 提醒随下一次继承（v0.61）
const d18 = at(2026, 12, 18, 9, 0);
const dn = nextTodoDue(d18, 'daily', at(2026, 12, 18, 8, 50), d18)!;
eq(show(nextRemind(d18, at(2026, 12, 18, 8, 30), dn, at(2026, 12, 18, 8, 50))), '2026-12-19 08:30:00.000', '每天提前 30 分钟：随下一次平移');
eq(nextRemind(d18, null, dn, d18), null, '父条没提醒 → 子条也没有');
eq(nextRemind(d18, undefined, dn, d18), null, '提醒缺省 → null');
// 提前一晚：周三 14:00 截止、周二 20:00 提醒 → 下一次周三 14:00、提醒周二 20:00。
const wd18 = at(2026, 12, 23, 14, 0);
const wn = nextTodoDue(wd18, 'weekly', at(2026, 12, 21, 10, 0), wd18)!;
eq(show(nextRemind(wd18, at(2026, 12, 22, 20, 0), wn, at(2026, 12, 21, 10, 0))), '2026-12-29 20:00:00.000', '每周提前一晚：仍在新截止前一晚');
// 工作日：周五 09:00、08:45 提醒 → 下周一 09:00、08:45 提醒（不落到周末）。
const wf = at(2026, 12, 18, 9, 0);
const wn2 = nextTodoDue(wf, 'weekdays', at(2026, 12, 18, 8, 50), wf)!;
eq(show(nextRemind(wf, at(2026, 12, 18, 8, 45), wn2, at(2026, 12, 18, 8, 50))), '2026-12-21 08:45:00.000', '工作日：提醒跟到周一早上');
// 每月：1/31 10:00 截止、1/30 20:00 提醒（提前 14 小时）→ 2/28 10:00 截止、2/27 20:00 提醒。
const mn = nextTodoDue(jan31, 'monthly', at(2026, 1, 31, 9, 0), jan31)!;
eq(show(mn), '2026-02-28 10:00:00.000', '每月：下一次 2/28 10:00');
eq(show(nextRemind(jan31, at(2026, 1, 30, 20, 0), mn, at(2026, 1, 31, 9, 0))), '2026-02-27 20:00:00.000', '每月：提前 14 小时仍在新截止前');
eq(show(nextRemind(jan31, at(2026, 1, 31, 9, 0), mn, at(2026, 1, 31, 9, 0))), '2026-02-28 09:00:00.000', '每月：同一天提前 1 小时');
// 设在截止之后的提醒（负提前量）照原样平移。
eq(show(nextRemind(d18, at(2026, 12, 18, 10, 0), dn, at(2026, 12, 18, 8, 0))), '2026-12-19 10:00:00.000', '截止之后的提醒也平移');
eq(nextRemind(d18, d18, dn, at(2026, 12, 18, 8, 0)), dn, '提醒与截止同刻 → 下一次也同刻');
// 逾期完成：下一次提醒已过去（含恰好等于 now）→ 不带提醒。
const yd = at(2026, 12, 17, 10, 0);
const tn = nextTodoDue(yd, 'daily', at(2026, 12, 18, 8, 40), yd)!;
eq(show(tn), '2026-12-18 10:00:00.000', '逾期每天 → 今天 10:00');
eq(nextRemind(yd, at(2026, 12, 17, 7, 0), tn, at(2026, 12, 18, 8, 40)), null, '提前 3 小时、下一次 07:00 已过 → 不带');
eq(show(nextRemind(yd, at(2026, 12, 17, 9, 0), tn, at(2026, 12, 18, 8, 0))), '2026-12-18 09:00:00.000', '09:00 还没到 → 保留');
eq(nextRemind(yd, at(2026, 12, 17, 9, 0), tn, at(2026, 12, 18, 9, 0)), null, '恰好等于 now → 不带');
eq(nextRemind(yd, at(2026, 12, 17, 9, 0), tn, at(2026, 12, 18, 9, 0) - 1), at(2026, 12, 18, 9, 0), '晚 1 毫秒 → 保留');
eq(nextRemind(yd, at(2026, 12, 16, 7, 0), tn, at(2026, 12, 18, 8, 40)), null, '提前 27 小时 → 算出的提醒早于此刻');

console.log('todoRepeat: 全部自测通过（' + checks + ' 项断言）');
