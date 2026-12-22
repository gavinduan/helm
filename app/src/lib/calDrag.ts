// 日历拖拽排期（v0.50）：把「鼠标怎么动」翻译成「时间怎么改」的纯函数。
//
// 不碰 IPC / Vue：CalendarView 的周视图块移动、底边调时长、全天行 / 月视图改期共用这一套口径，
// 也能像 todoSched / todoDate 一样用 node 直接跑断言（node helm/app/src/lib/calDrag.ts）。
//
// 口径：
// - 定时日程整块平移：横向位移按列宽换算成跨几天（保持时:分），纵向位移按每小时像素数折成分钟并
//   吸附到 15 分钟；时长不变，开始时刻夹在目标当天 [00:00, 24:00 - 时长] 内。
// - 拖底边调时长：只动结束时刻，总时长至少 15 分钟；吸附后位移为 0 时原样返回（单击不改时长）。
// - 全天日程 / 月视图改期：只换日期——全天事件保持整天数；定时事件保持原时:分与时长。
// - 待办拖拽 = 改 due_at 的日期：保留原本本地的时:分:秒（和 todoSched.rescheduleDue 同口径），
//   原本没有日期的按当天 23:59 截止。

export const SNAP_MIN = 15;
/** 启动拖拽的位移阈值（px）：小于它按普通点击处理，免得手抖一下就把事件改了期。 */
export const DRAG_THRESHOLD_PX = 4;
/** 定时事件的最短时长（分钟）：底边再往上拖也不会短于这个值。 */
export const MIN_DURATION_MIN = 15;

const DAY_MS = 86400000;

/** 一段日程（与 events.rs 的 Event 同形的最小子集）。 */
export interface DragEvent {
  id: number;
  title: string;
  start_at: number;
  end_at: number;
  all_day: boolean;
}

/** 平移定时块的结果：新的开始 / 结束时刻。 */
export interface TimedDrop {
  start_at: number;
  end_at: number;
}

/** 本地自然日 00:00 的时间戳。 */
export function startOfDay(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** 两个本地自然日相差几天（b - a，可为负）。用 Y/M/D 归一化后再减，夏令时也不漂。 */
export function dayDiff(a: number, b: number): number {
  const da = new Date(a);
  const db = new Date(b);
  return Math.round((Date.UTC(db.getFullYear(), db.getMonth(), db.getDate()) - Date.UTC(da.getFullYear(), da.getMonth(), da.getDate())) / DAY_MS);
}

/** 在本地日历上加减整天（按 Y/M/D 而不是加 86400000）。 */
export function addDays(ts: number, days: number): number {
  const d = new Date(ts);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + days, d.getHours(), d.getMinutes(), d.getSeconds(), d.getMilliseconds()).getTime();
}

/** 把分钟数吸附到最近的 SNAP_MIN 的倍数。 */
export function snapMin(min: number, snap = SNAP_MIN): number {
  if (snap <= 0) return Math.round(min);
  return Math.round(min / snap) * snap;
}

/** 位移是否已经够得上是拖拽（欧氏距离）。 */
export function pastDragThreshold(dx: number, dy: number, threshold = DRAG_THRESHOLD_PX): boolean {
  return dx * dx + dy * dy >= threshold * threshold;
}

/**
 * 定时日程整块平移：dayDelta 是跨了几列（可为负），dy 是相对按下点的纵向位移。
 * hourH = 每小时像素数。结果时长不变；起点的钟点 = 原钟点 + snapMin(dy/hourH*60)，
 * 并夹在目标当天 [00:00, 24:00 - 时长] 内（不越过零点、也不把整天事件挤到次日）。
 */
export function moveTimed(ev: DragEvent, opts: { dayDelta: number; dy: number; hourH: number }): TimedDrop {
  const durMs = ev.end_at - ev.start_at;
  const durMin = Math.max(1, Math.round(durMs / 60000));
  const deltaMin = opts.hourH > 0 ? snapMin((opts.dy / opts.hourH) * 60) : 0;
  const orig = new Date(ev.start_at);
  const lo = 0;
  const hi = Math.max(0, 24 * 60 - durMin);
  const minOfDay = Math.max(lo, Math.min(hi, orig.getHours() * 60 + orig.getMinutes() + deltaMin));
  const start_at = new Date(orig.getFullYear(), orig.getMonth(), orig.getDate() + opts.dayDelta, Math.floor(minOfDay / 60), minOfDay % 60, 0, 0).getTime();
  return { start_at, end_at: start_at + durMs };
}

/**
 * 拖底边调时长：dy 是相对底边的纵向位移（向下为正），只动结束时刻；总时长至少 MIN_DURATION_MIN。
 * 吸附后位移为 0 时原样返回（不因点击 / 手抖而改时长）。
 */
export function resizeEnd(ev: DragEvent, opts: { dy: number; hourH: number }): number {
  const durMs = ev.end_at - ev.start_at;
  const deltaMin = opts.hourH > 0 ? snapMin((opts.dy / opts.hourH) * 60) : 0;
  if (deltaMin === 0) return ev.end_at;
  const durMin = Math.round(durMs / 60000);
  const nextMin = Math.max(MIN_DURATION_MIN, durMin + deltaMin);
  return ev.start_at + nextMin * 60000;
}

/**
 * 把日程改到 targetDay（本地自然日）那天：
 * - 全天事件：起点对齐目标日 00:00，整天数不变（跨多天的仍是同样多个整天）；
 * - 定时事件：保持原本的时:分:秒与时长，只换年月日。
 */
export function moveEventToDay(ev: DragEvent, targetDay: number): TimedDrop {
  const t = new Date(targetDay);
  const y = t.getFullYear(), m = t.getMonth(), d = t.getDate();
  if (ev.all_day) {
    const to = new Date(y, m, d, 0, 0, 0, 0).getTime();
    const span = Math.max(DAY_MS, ev.end_at - ev.start_at);
    return { start_at: to, end_at: to + span };
  }
  const o = new Date(ev.start_at);
  const start = new Date(y, m, d, o.getHours(), o.getMinutes(), o.getSeconds(), o.getMilliseconds()).getTime();
  return { start_at: start, end_at: start + (ev.end_at - ev.start_at) };
}

/**
 * 待办拖到另一天：返回新的 due_at。
 * prevDue=null 的按当天 23:59 截止；否则保留原本本地的时:分:秒（毫秒清零），与 todoSched.rescheduleDue 一致。
 */
export function moveTodoDue(prevDue: number | null, targetDay: number): number {
  const t = new Date(targetDay);
  const y = t.getFullYear(), m = t.getMonth(), d = t.getDate();
  if (prevDue === null) return new Date(y, m, d, 23, 59, 0, 0).getTime();
  const p = new Date(prevDue);
  return new Date(y, m, d, p.getHours(), p.getMinutes(), p.getSeconds(), 0).getTime();
}

// ── 自测（node helm/app/src/lib/calDrag.ts 直接跑；不依赖任何测试框架）───────────────
let checks = 0;
function assert(cond: unknown, msg: string): void {
  checks += 1;
  if (!cond) throw new Error('calDrag 自测失败：' + msg);
}
function eq<T>(got: T, want: T, msg: string): void {
  checks += 1;
  if (got !== want) throw new Error('calDrag 自测失败：' + msg + '（得到 ' + String(got) + '，期望 ' + String(want) + '）');
}

const DAY0 = new Date(2026, 11, 21, 0, 0, 0, 0).getTime(); // 2026-12-21 周一本地零点
const at = (day: number, h: number, m = 0) => day + h * 3600000 + m * 60000;

// 1) 阈值
assert(pastDragThreshold(0, 0) === false, '0 位移不算拖拽');
assert(pastDragThreshold(3, 3) === true, '斜向 4.24px 超过 4px 阈值');
assert(pastDragThreshold(2, 2) === false, '2.8px 不足阈值');

// 2) 吸附
eq(snapMin(0), 0, '0 吸附为 0');
eq(snapMin(7), 0, '7 → 0');
eq(snapMin(8), 15, '8 → 15');
eq(snapMin(-8), -15, '-8 → -15');
eq(snapMin(22), 15, '22 → 15');
eq(snapMin(23), 30, '23 → 30');

// 3) 定时块整块平移
const ev: DragEvent = { id: 1, title: '站会', start_at: at(DAY0, 9), end_at: at(DAY0, 10), all_day: false };
{
  const r = moveTimed(ev, { dayDelta: 0, dy: 0, hourH: 52 });
  eq(r.start_at, at(DAY0, 9), '原位开始不变');
  eq(r.end_at, at(DAY0, 10), '原位结束不变');
}
{
  // 右移一列、下移 2 小时（104px）：9:00–10:00 → 次日 11:00–12:00
  const r = moveTimed(ev, { dayDelta: 1, dy: 104, hourH: 52 });
  eq(r.start_at, at(DAY0 + DAY_MS, 11), '次日 11 点');
  eq(r.end_at - r.start_at, 3600000, '时长不变');
  eq(new Date(r.start_at).getHours(), 11, '本地时区 11 点');
}
{
  // 上移 56px ≈ -65 分钟 → 吸附到 -60：8:00；再往上夹到当天 0 点
  const r = moveTimed(ev, { dayDelta: 0, dy: -56, hourH: 52 });
  eq(r.start_at, at(DAY0, 8), '向上 56px ≈ -65 分 吸附到 8:00');
  const top = moveTimed(ev, { dayDelta: 0, dy: -99999, hourH: 52 });
  eq(top.start_at, DAY0, '不越过零点');
  eq(top.end_at - top.start_at, 3600000, '夹住后时长仍不变');
}
{
  // 向下拖到底：开始不晚于 23:00（时长 1 小时），结束到次日 0 点
  const bot = moveTimed(ev, { dayDelta: 0, dy: 99999, hourH: 52 });
  eq(bot.start_at, at(DAY0, 23), '底部夹到 23:00（保留时长）');
  eq(bot.end_at, at(DAY0 + DAY_MS, 0), '结束跨到次日 0 点');
}
{
  const r2 = moveTimed(ev, { dayDelta: -2, dy: 0, hourH: 52 });
  eq(r2.start_at, at(DAY0 - 2 * DAY_MS, 9), '往前两天同一钟点');
  const r3 = moveTimed(ev, { dayDelta: 3, dy: 0, hourH: 52 });
  eq(r3.start_at, at(DAY0 + 3 * DAY_MS, 9), '往后三天同一钟点');
  // 9:00 下移 30px ≈ +34.6 分 → 吸附 +30 → 9:30
  const half = moveTimed(ev, { dayDelta: 0, dy: 30, hourH: 52 });
  eq(half.start_at, at(DAY0, 9, 30), '+30 分钟吸附');
}

// 4) 底边调时长
{
  eq(resizeEnd(ev, { dy: 0, hourH: 52 }), ev.end_at, '没动时结束时间不变');
  eq(resizeEnd(ev, { dy: -4, hourH: 52 }), ev.end_at, '不足半个吸附格原样返回');
  eq(resizeEnd(ev, { dy: 52, hourH: 52 }), at(DAY0, 11), '向下 52px = +1 小时');
  eq(resizeEnd(ev, { dy: -26, hourH: 52 }), at(DAY0, 9, 30), '向上 26px：1 小时缩到 30 分钟');
  eq(resizeEnd(ev, { dy: -520, hourH: 52 }), at(DAY0, 9, 15), '再往上也至少 15 分钟');
  const odd: DragEvent = { ...ev, end_at: at(DAY0, 9, 10) };
  eq(resizeEnd(odd, { dy: -52, hourH: 52 }), at(DAY0, 9, 15), '原本不足 15 分钟的不缩到更短');
}
{
  // 拖过午夜：start 不动，时长 30 + 120 = 150 分钟 → 次日 1:30
  const late: DragEvent = { ...ev, start_at: at(DAY0, 23), end_at: at(DAY0, 23, 30) };
  eq(resizeEnd(late, { dy: 104, hourH: 52 }), at(DAY0 + DAY_MS, 1, 30), '23:00 起 30 分钟 + 2 小时 = 次日 1:30');
}

// 5) 改到某天
{
  const ad: DragEvent = { id: 2, title: '出差', start_at: DAY0, end_at: DAY0 + DAY_MS, all_day: true };
  const r = moveEventToDay(ad, DAY0 + 2 * DAY_MS);
  eq(r.start_at, DAY0 + 2 * DAY_MS, '全天起点到目标日零点');
  eq(r.end_at - r.start_at, DAY_MS, '仍是一整天');
  const multi: DragEvent = { ...ad, start_at: DAY0, end_at: DAY0 + 3 * DAY_MS };
  const m = moveEventToDay(multi, DAY0 - DAY_MS);
  eq(m.end_at - m.start_at, 3 * DAY_MS, '三天事件平移后仍三天');
  eq(m.start_at, DAY0 - DAY_MS, '三天事件可往前移');
  // 定时事件换日：14:30–16:00 → 目标日 14:30–16:00
  const t: DragEvent = { id: 3, title: '评审', start_at: at(DAY0, 14, 30), end_at: at(DAY0, 16), all_day: false };
  const r2 = moveEventToDay(t, DAY0 + 5 * DAY_MS);
  eq(r2.start_at, at(DAY0 + 5 * DAY_MS, 14, 30), '定时事件保留开始钟点');
  eq(r2.end_at, at(DAY0 + 5 * DAY_MS, 16), '定时事件保留结束钟点');
}
{
  // 跨天定时事件被从中间某天抓起：锚点位移按起点平移（组件用 dayDiff + addDays 算新起点日）
  const multiTimed: DragEvent = { id: 4, title: '上线', start_at: at(DAY0, 22), end_at: at(DAY0 + DAY_MS, 6), all_day: false };
  eq(dayDiff(DAY0, DAY0 + DAY_MS), 1, 'dayDiff 抓到次日 = 1');
  const delta = dayDiff(DAY0 + DAY_MS, DAY0 + 2 * DAY_MS); // 从第 2 天抓到第 3 天
  eq(delta, 1, '锚点位移 1 天');
  const newStartDay = addDays(startOfDay(multiTimed.start_at), delta);
  eq(dayDiff(DAY0, newStartDay), 1, '起点日顺延 1 天');
  const r = moveEventToDay(multiTimed, newStartDay);
  eq(r.start_at, at(DAY0 + DAY_MS, 22), '跨天事件起点变为次日 22:00');
  eq(r.end_at, at(DAY0 + 2 * DAY_MS, 6), '结束同步变到第 3 天 06:00');
}

// 6) 待办改期：保留钟点；无日期按 23:59
{
  const due = at(DAY0, 14, 30);
  eq(moveTodoDue(due, DAY0 + DAY_MS), at(DAY0 + DAY_MS, 14, 30), '保留 14:30');
  eq(moveTodoDue(null, DAY0), at(DAY0, 23, 59), '无日期按 23:59');
  const sec = new Date(2026, 11, 21, 8, 5, 9, 500).getTime();
  eq(moveTodoDue(sec, DAY0 - DAY_MS), new Date(2026, 11, 20, 8, 5, 9, 0).getTime(), '保留秒、毫秒清零');
}

// 7) 日历天数运算与跨年 / 跨月
eq(dayDiff(DAY0, DAY0 + 2 * DAY_MS), 2, 'dayDiff 两天');
eq(dayDiff(DAY0, DAY0 - DAY_MS), -1, 'dayDiff 负数');
eq(dayDiff(DAY0, DAY0), 0, 'dayDiff 同一天 0');
eq(addDays(DAY0, 11), new Date(2027, 0, 1, 0, 0, 0, 0).getTime(), '跨年 12-21 + 11 天 = 1 月 1 日');
eq(addDays(DAY0, -20), new Date(2026, 11, 1, 0, 0, 0, 0).getTime(), '往前跨月 12-21 - 20 天 = 12 月 1 日');

console.log('calDrag: 全部自测通过（' + checks + ' 项断言）');
