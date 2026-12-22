<script setup lang="ts">
// 日历完整视图：一周七列 + 时间轴。
//
// 首屏那张卡只要「这周还剩什么」，这里才是排期的地方：点空白处新建，
// 点事件改时间/分类，跨天的事放全天行。v0.50 起还可直接拖拽排期（见 lib/calDrag.ts）。v0.64 起周视图可用横向滚轮（触控板左右滑 / Shift+滚轮）连续切周、编辑面板支持「提前几分钟提醒」（到点由后台 sched 落成一条通知，可在通知面板点「打开」跳回这条日程）。不接 ICS、不碰系统日历——
// 本地事件就是 Helm 里的「日程」，M6 才谈导入。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, type Todo, type TodoToggleOut } from "../lib/ipc";
import { markEscClaimed, pendingDay, pendingEvent, pendingEventId } from "../lib/bus";
import { dueLabel } from "../lib/todoDate";
import {
  groupTodosByDay,
  isOverdue,
  pickOrder,
  prettyDay,
  rescheduleDue,
  scheduledOf,
  todoDayKey,
} from "../lib/todoSched";
import {
  addDays,
  dayDiff,
  moveEventToDay,
  moveTimed,
  moveTodoDue,
  pastDragThreshold,
  resizeEnd,
  snapMin,
} from "../lib/calDrag";

interface Ev {
  id: number;
  title: string;
  start_at: number;
  end_at: number;
  all_day: boolean;
  category: string;
  note: string | null;
  /** v0.64：提前提醒的时刻（毫秒）；null = 不提醒。由本面板的档位换算而来（remind_at = start_at − 提前量）。 */
  remind_at: number | null;
}

/** v0.64：日程的提前提醒档位（分钟）。0 表示不提醒；正数 = 提前 N 分钟到点响一次。 */
const REMIND_LEAD = [
  { min: 0, label: "不提醒" },
  { min: 10, label: "提前 10 分钟" },
  { min: 30, label: "提前 30 分钟" },
  { min: 60, label: "提前 1 小时" },
  { min: 120, label: "提前 2 小时" },
  { min: 1440, label: "提前 1 天" },
] as const;

/** 档位的中文名；不在预设里的自定义提前量也给出一个人话名字（v0.64）。 */
function leadLabel(min: number): string {
  const hit = REMIND_LEAD.find((r) => r.min === min);
  if (hit) return hit.label;
  if (min % 1440 === 0) return "提前 " + min / 1440 + " 天";
  if (min % 60 === 0) return "提前 " + min / 60 + " 小时";
  return "提前 " + min + " 分钟";
}
/** 面板里的下拉选项：预设档位；库里已有的提醒若是自定义提前量，补一项，免得打开编辑就被改成别的档。 */
function remindOptions(lead: number): { min: number; label: string }[] {
  const list: { min: number; label: string }[] = REMIND_LEAD.map((r) => ({ min: r.min, label: r.label }));
  if (lead > 0 && !list.some((r) => r.min === lead)) list.push({ min: lead, label: leadLabel(lead) });
  return list;
}
/** 一条日程的提醒提前量（分钟）；没提醒或提醒不在开始之前时算 0（不提醒）。 */
function leadOf(ev: { start_at: number; remind_at: number | null }): number {
  if (ev.remind_at == null) return 0;
  const min = Math.round((ev.start_at - ev.remind_at) / 60000);
  return min > 0 ? min : 0;
}
/** 提醒时刻的完整说法：M月D日 HH:MM（跨年带年份）。 */
function remindFull(ts: number): string {
  const d = new Date(ts);
  const yr = d.getFullYear() !== new Date().getFullYear() ? d.getFullYear() + "年" : "";
  return yr + (d.getMonth() + 1) + "月" + d.getDate() + "日 " + pad(d.getHours()) + ":" + pad(d.getMinutes());
}
/** 块上的紧凑徽标：与日程同一天只写钟点，跨天带到日期。 */
function remindShort(ev: { start_at: number; remind_at: number | null }): string {
  if (ev.remind_at == null) return "";
  const r = new Date(ev.remind_at);
  if (ymd(ev.remind_at) === ymd(ev.start_at)) return pad(r.getHours()) + ":" + pad(r.getMinutes());
  return (r.getMonth() + 1) + "月" + r.getDate() + "日 " + pad(r.getHours()) + ":" + pad(r.getMinutes());
}
/** 编辑面板里提醒设置的预览：会换算成哪个时刻的提醒；提前量太长时说明原因。 */
function draftRemindAt(d: Draft): number | null {
  if (d.remindLead <= 0) return null;
  const day = ymdToStart(d.date);
  const startAt = d.allDay ? day : day + hhmmToMin(d.start) * 60000;
  return startAt - d.remindLead * 60000;
}
function draftRemindNote(d: Draft): string {
  if (d.remindLead <= 0) return "到点不提醒。提醒只落在 Helm 的通知里，不发系统通知。";
  const at = draftRemindAt(d);
  if (at === null) return "";
  const day = ymdToStart(d.date);
  const startAt = d.allDay ? day : day + hhmmToMin(d.start) * 60000;
  const endAt = d.allDay ? day + D0 : day + hhmmToMin(d.end) * 60000;
  if (at >= endAt) return "提前量太长了：提醒得在日程结束之前。";
  return "将在 " + remindFull(at) + " 提醒一次（落在 Helm 的通知里）。";
}

interface Draft {
  id: number | null;
  title: string;
  date: string;
  start: string;
  end: string;
  allDay: boolean;
  category: string;
  note: string;
  /** v0.64：提前提醒的分钟数（0 = 不提醒）；保存时换算成 remind_at = start_at − lead × 60000。 */
  remindLead: number;
  err: string;
}

const D0 = 86400000;
/** 一小时 52px：再小就放不下两行标题，再大一周就滚得没边。 */
const HOUR = 52;
const H0 = 7;
const H1 = 24;
const DOW = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
const CATL: Record<string, string> = { work: "工作", personal: "个人", reminder: "提醒" };

function startOfDay(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

function mondayOf(ts: number): number {
  const d = new Date(startOfDay(ts));
  return d.getTime() - ((d.getDay() + 6) % 7) * D0;
}

function pad(n: number): string {
  return String(n).padStart(2, "0");
}

function ymd(ts: number): string {
  const d = new Date(ts);
  return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
}

function ymdToStart(s: string): number {
  const [y, m, d] = s.split("-").map(Number);
  return new Date(y, m - 1, d, 0, 0, 0, 0).getTime();
}

function hhmm(ts: number): string {
  const d = new Date(ts);
  return pad(d.getHours()) + ":" + pad(d.getMinutes());
}

function hhmmToMin(s: string): number {
  const [h, m] = s.split(":").map(Number);
  return h * 60 + (m || 0);
}

const today = ref(startOfDay(Date.now()));
const anchor = ref(startOfDay(Date.now()));
const weekStart = computed(() => mondayOf(anchor.value));
/** 视图：周（时间轴）/ 月（整月格子）。v0.43 起两种都在这个组件里，共用一份事件列表与编辑面板。 */
const mode = ref<"week" | "month">("week");
const events = ref<Ev[]>([]);
const loaded = ref(false);
const draft = ref<Draft | null>(null);
const busy = ref(false);
const flash = ref("");
const hotId = ref<number | null>(null);
let flashTimer = 0;

// ── 待办排期（v0.44）───────────────────────────────────────────────
// 排期 = 待办自己的 due_at：日历上只画「未完成 + 有日期」的待办，按下发的本地自然日归格。
// 改期走 todo_update 改 due_at，不建第二张表；勾完成 / 清除日期后它会自动从日历上消失。
const todos = ref<Todo[]>([]);
/** 每分钟跳一次的「现在」：逾期着色、今天/明天快捷档都跟着它走 (模板里的 isOverdue 用 nowTick)。 */
const nowTick = ref(Date.now());
/** 单条待办的排期面板。 */
const todoDraft = ref<{ todo: Todo; date: string; err: string } | null>(null);
/** 「待办排期」抽屉：先选一天，再点一条未完成待办把它排过去。 */
const sched = ref<{ date: string; busy: boolean } | null>(null);
/** 月网格「＋」的小菜单：新建事件，或把某条待办排到这一格。 */
const addMenu = ref<{ start: number; left: number; top: number; pick: boolean } | null>(null);
const menuBusy = ref(false);

// ── 拖拽排期（v0.50）───────────────────────────────────────────────
// 一个统一的鼠标手势：按下记起点，移动超过 4px 才算拖拽（否则松手仍是原来的单击）；
// 松手才落库（失败回滚并提示），拖动中只改预览、不写库、不抖动。
// - timed：周视图定时块整块平移（横跨列换日、纵移按 15 分钟吸附，时长不变）
// - resize：周视图定时块底边调结束时刻（至少 15 分钟）
// - move：全天日程 / 待办（周视图全天行、月视图格子）改到另一天
// 待办不论在哪种视图都走 updateDue（改 due_at），全天与月视图的日程走 event_update。
type DragKind = "timed" | "resize" | "allDay" | "todo";
/** 落点候选格（全天行的一天 / 月网格的一格）：拖动中命中哪一格就改到哪一天。 */
interface DropZone {
  day: number;
  left: number;
  top: number;
  right: number;
  bottom: number;
}
interface DragState {
  kind: DragKind;
  /** 日程或待办的 id（与 events / todos 对应）。 */
  id: number;
  /** 提示条上显示的标题。 */
  title: string;
  pointerId: number;
  /** 相对按下点的位移与当前指针位置（client 坐标，给提示条定位用）。 */
  x0: number;
  y0: number;
  dx: number;
  dy: number;
  cx: number;
  cy: number;
  /** 是否已经越过阈值进入拖拽（之前只是按着）。 */
  moved: boolean;
  /** 定时块：按下时所在的列。 */
  col0: number;
  hourH: number;
  /** 全天行 / 月视图：按下时所在格的日期（多天日程按它算平移量）与落点目标日。 */
  grabDay: number;
  targetDay: number;
  zones: DropZone[];
  /** 拖动前的原始起止（毫秒）：拖动中 events 里那条会被实时改成预览值，落库 / 回滚都以原始值为准。 */
  origStart: number;
  origEnd: number;
  /** 拖动前那条日程的提醒时刻（v0.64）：拖动中按原提前量跟着预览走，回滚时恢复。 */
  origRemind: number | null;
  /** 定时块 / 底边拖动的预览时间（毫秒）；其它类型为 null。 */
  previewStart: number | null;
  previewEnd: number | null;
}
const drag = ref<DragState | null>(null);
/** 落库中：同一时间只允许一个拖拽保存，避免连拖两次竞态。 */
const saving = ref(false);
const colsEl = ref<HTMLElement | null>(null);
/** 松手后浏览器紧跟着派发的那次 click 要吞掉，否则拖完会顺手打开编辑面板。 */
let pendingSwallow: ((ev: MouseEvent) => void) | null = null;
let swallowTimer = 0;
function clearClickSwallow() {
  if (pendingSwallow) window.removeEventListener("click", pendingSwallow, true);
  pendingSwallow = null;
  clearTimeout(swallowTimer);
}
function swallowNextClick() {
  clearClickSwallow();
  const stop = (ev: MouseEvent) => {
    if (ev.detail === 0) return; // 键盘回车触发的 click 不吞
    ev.stopPropagation();
    ev.preventDefault();
    clearClickSwallow();
  };
  pendingSwallow = stop;
  window.addEventListener("click", stop, true);
  swallowTimer = window.setTimeout(clearClickSwallow, 500);
}

/** 是否正在拖（越过阈值之后）：根节点挂 .dragging 禁选文本、显示拖拽提示条。 */
const dragActive = computed(() => !!(drag.value && drag.value.moved));
/** 全天行 / 月视图里高亮的目标格（只有整天级拖动才有）。 */
const dropTargetDay = computed<number | null>(() => {
  const d = drag.value;
  if (!d || !d.moved || (d.kind !== "allDay" && d.kind !== "todo")) return null;
  return d.targetDay;
});
/** 全天 / 月视图的日程被抓起时，原位置那一条变淡（定时块与待办是原地实时预览 / 目标格高亮，不靠这个）。 */
function isDraggingEvent(id: number): boolean {
  const d = drag.value;
  return !!(d && d.moved && d.kind === "allDay" && d.id === id);
}
function isDraggingTodo(id: number): boolean {
  const d = drag.value;
  return !!(d && d.moved && d.kind === "todo" && d.id === id);
}
/** 跟着指针的小提示：写清松手后会落到哪天 / 哪个时段。 */
const dragHint = computed(() => {
  const d = drag.value;
  if (!d || !d.moved) return "";
  if (d.kind === "timed" || d.kind === "resize") {
    if (d.previewStart === null || d.previewEnd === null) return "";
    const s = d.previewStart, e = d.previewEnd;
    const mins = Math.round((e - s) / 60000);
    const nextDay = ymd(e) !== ymd(s);
    return (d.kind === "resize" ? "时长 " + mins + " 分钟 · " : "") + prettyDay(startOfDay(s), nowTick.value) + " " + hhmm(s) + "–" + (nextDay ? "次日 " : "") + hhmm(e);
  }
  return "放到 " + prettyDay(d.targetDay, nowTick.value) + (d.kind === "todo" ? " 截止" : "");
});
/** 提示条贴着指针、夹在窗口内。 */
const dragHintStyle = computed<Record<string, string>>(() => {
  const d = drag.value;
  if (!d) return { left: "0px", top: "0px" };
  const w = 240, h = 46;
  let left = d.cx + 14;
  let top = d.cy + 18;
  if (left + w > window.innerWidth - 8) left = d.cx - w - 10;
  if (top + h > window.innerHeight - 8) top = d.cy - h - 12;
  return { left: Math.max(8, left) + "px", top: Math.max(8, top) + "px" };
});

function collectZones(selector: string): DropZone[] {
  return Array.from(document.querySelectorAll<HTMLElement>(".cal " + selector)).map((el) => {
    const r = el.getBoundingClientRect();
    return { day: Number(el.dataset.day), left: r.left, top: r.top, right: r.right, bottom: r.bottom };
  });
}

/** 指针落在哪一格：命中就返回它；落在格缝 / 格子外（拖出网格一点）取最近的一格。 */
function pickDropDay(zones: DropZone[], x: number, y: number, fallback: number): number {
  if (!zones.length) return fallback;
  let best = zones[0];
  let bestDist = Infinity;
  for (const z of zones) {
    if (x >= z.left && x < z.right && y >= z.top && y < z.bottom) return z.day;
    const dx = Math.max(z.left - x, 0, x - z.right);
    const dy = Math.max(z.top - y, 0, y - z.bottom);
    const dist = dx * dx + dy * dy;
    if (dist < bestDist) {
      bestDist = dist;
      best = z;
    }
  }
  return best.day;
}

function beginDrag(kind: DragKind, id: number, title: string, e: PointerEvent, extra: Partial<DragState>): void {
  if (e.button !== 0 || e.pointerType === "mouse" && e.buttons === 0) return;
  if (drag.value || saving.value || busy.value) return;
  drag.value = {
    kind, id, title,
    pointerId: e.pointerId,
    x0: e.clientX, y0: e.clientY, dx: 0, dy: 0, cx: e.clientX, cy: e.clientY,
    moved: false,
    col0: 0, hourH: HOUR, grabDay: 0, targetDay: 0, zones: [],
    origStart: 0, origEnd: 0, origRemind: null, previewStart: null, previewEnd: null,
    ...extra,
  };
  armDragWindow();
}

function onDragStartTimed(ev: Ev, e: PointerEvent) {
  const col = (e.currentTarget as HTMLElement).closest<HTMLElement>(".col");
  const idx = Number(col?.dataset.col);
  if (!col || !Number.isFinite(idx)) return;
  beginDrag("timed", ev.id, ev.title, e, { col0: idx, hourH: HOUR, origStart: ev.start_at, origEnd: ev.end_at, origRemind: ev.remind_at, previewStart: ev.start_at, previewEnd: ev.end_at });
}

function onDragStartResize(ev: Ev, e: PointerEvent) {
  const col = (e.currentTarget as HTMLElement).closest<HTMLElement>(".col");
  beginDrag("resize", ev.id, ev.title, e, { col0: col ? Number(col.dataset.col) : 0, hourH: HOUR, origStart: ev.start_at, origEnd: ev.end_at, origRemind: ev.remind_at, previewStart: ev.start_at, previewEnd: ev.end_at });
}

/** 周视图全天行里的日程：落点候选是七个 .ad 列。 */
function onDragStartAllDay(ev: Ev, e: PointerEvent) {
  const grabDay = Number((e.currentTarget as HTMLElement).closest<HTMLElement>(".ad")?.dataset.day);
  if (!Number.isFinite(grabDay)) return;
  beginDrag("allDay", ev.id, ev.title, e, { grabDay, targetDay: grabDay, zones: collectZones(".ad[data-day]"), origStart: ev.start_at, origEnd: ev.end_at, origRemind: ev.remind_at });
}

/** 月视图里的日程（全天或定时）：落点候选是整月网格的格子。 */
function onDragStartMonthEvent(ev: Ev, e: PointerEvent) {
  const grabDay = Number((e.currentTarget as HTMLElement).closest<HTMLElement>(".mcell")?.dataset.day);
  if (!Number.isFinite(grabDay)) return;
  beginDrag("allDay", ev.id, ev.title, e, { grabDay, targetDay: grabDay, zones: collectZones(".mcell[data-day]"), origStart: ev.start_at, origEnd: ev.end_at, origRemind: ev.remind_at });
}

/** 待办（周视图全天行 / 月网格）：落点候选与所在视图一致。 */
function onDragStartTodo(t: Todo, e: PointerEvent) {
  const cell = (e.currentTarget as HTMLElement).closest<HTMLElement>(".ad, .mcell");
  const grabDay = Number(cell?.dataset.day);
  if (!cell || !Number.isFinite(grabDay)) return;
  const zones = collectZones(cell.classList.contains("ad") ? ".ad[data-day]" : ".mcell[data-day]");
  beginDrag("todo", t.id, t.title, e, { grabDay, targetDay: grabDay, zones, origStart: t.due_at ?? 0, origEnd: t.due_at ?? 0 });
}

function onDragMove(e: PointerEvent) {
  const d = drag.value;
  if (!d || e.pointerId !== d.pointerId) return;
  // 鼠标键已在窗口外松开：当作取消。
  if (e.pointerType === "mouse" && e.buttons === 0) {
    cancelDrag();
    return;
  }
  d.dx = e.clientX - d.x0;
  d.dy = e.clientY - d.y0;
  d.cx = e.clientX;
  d.cy = e.clientY;
  if (!d.moved) {
    if (!pastDragThreshold(d.dx, d.dy)) return;
    d.moved = true;
    addMenu.value = null;
  }
  if (d.kind === "timed" || d.kind === "resize") {
    // 实时预览：把 events 里那一条的起止改成候选值，周视图的列 / 泳道 / 位置自然跟着重排，不写库。
    const ev = events.value.find((x) => x.id === d.id);
    if (!ev) return;
    const orig = { ...ev, start_at: d.origStart, end_at: d.origEnd };
    if (d.kind === "timed") {
      const cols = colsEl.value;
      if (!cols) return;
      const r = cols.getBoundingClientRect();
      const colW = r.width / 7;
      const idx = Math.max(0, Math.min(6, Math.floor((e.clientX - r.left) / colW)));
      const p = moveTimed(orig, { dayDelta: idx - d.col0, dy: d.dy, hourH: d.hourH });
      d.previewStart = p.start_at;
      d.previewEnd = p.end_at;
    } else {
      d.previewStart = d.origStart;
      d.previewEnd = resizeEnd(orig, { dy: d.dy, hourH: d.hourH });
    }
    ev.start_at = d.previewStart!;
    ev.end_at = d.previewEnd!;
    // v0.64：有提醒的日程在预览里也按原来的提前量跟着走（落库由后端做同一件事）。
    ev.remind_at = d.origRemind == null ? null : d.previewStart! - (d.origStart - d.origRemind);
  } else {
    d.targetDay = pickDropDay(d.zones, e.clientX, e.clientY, d.grabDay);
  }
}

/** 把拖动中实时改过的 events 那一条还原回原始起止。 */
function restoreDragEvent(d: DragState) {
  if (d.kind !== "timed" && d.kind !== "resize") return;
  const ev = events.value.find((x) => x.id === d.id);
  if (ev) {
    ev.start_at = d.origStart;
    ev.end_at = d.origEnd;
    ev.remind_at = d.origRemind;
  }
}
function finishDrag(cancel: boolean) {
  const d = drag.value;
  if (!d) return;
  drag.value = null;
  disarmDragWindow();
  if (!d.moved) return; // 没越过阈值：还是原来的单击
  swallowNextClick();
  if (cancel) {
    restoreDragEvent(d);
    return;
  }
  void commitDrag(d);
}
function cancelDrag() {
  const d = drag.value;
  if (!d) return;
  const moved = d.moved;
  drag.value = null;
  disarmDragWindow();
  if (moved) {
    restoreDragEvent(d);
    swallowNextClick();
  }
}
function onDragEnd(e: PointerEvent) {
  const d = drag.value;
  if (!d || e.pointerId !== d.pointerId) return;
  finishDrag(false);
}
function onDragCancel(e: PointerEvent) {
  const d = drag.value;
  if (!d || e.pointerId !== d.pointerId) return;
  finishDrag(true);
}
function onDragWinBlur() {
  if (drag.value) finishDrag(true);
}
/** 开始一次手势：挂上全局的移动 / 松手 / 失焦监听（指针移出按钮甚至窗口也能接住）。 */
function armDragWindow() {
  window.addEventListener("pointermove", onDragMove);
  window.addEventListener("pointerup", onDragEnd);
  window.addEventListener("pointercancel", onDragCancel);
  window.addEventListener("blur", onDragWinBlur);
}
function disarmDragWindow() {
  window.removeEventListener("pointermove", onDragMove);
  window.removeEventListener("pointerup", onDragEnd);
  window.removeEventListener("pointercancel", onDragCancel);
  window.removeEventListener("blur", onDragWinBlur);
}

/** 落库：先乐观更新界面（立刻看到结果），后端失败就回滚原值并提示。拖动中的预览只读 drag 状态，不碰这里。 */
async function commitDrag(d: DragState) {
  if (saving.value) return;
  if (d.kind === "timed" || d.kind === "resize") {
    if (d.previewStart === null || d.previewEnd === null) return;
    const i = events.value.findIndex((x) => x.id === d.id);
    if (i < 0) return;
    const start_at = d.previewStart;
    let end_at = d.previewEnd;
    if (end_at <= start_at) end_at = start_at + 15 * 60000; // 兜底：后端也会拒绝 end < start
    if (start_at === d.origStart && end_at === d.origEnd) return; // 拖回原位：不写库
    const before = { ...events.value[i], start_at: d.origStart, end_at: d.origEnd, remind_at: d.origRemind };
    // 预览已经写在 events 里了，保证与提交值一致。
    events.value[i] = { ...events.value[i], start_at, end_at };
    saving.value = true;
    try {
      const updated = await invoke<Ev>("event_update", { id: d.id, start_at, end_at });
      const j = events.value.findIndex((x) => x.id === d.id);
      if (j >= 0) events.value[j] = { ...events.value[j], ...updated };
      if (d.kind === "resize") say("已调为 " + hhmm(start_at) + "–" + hhmm(end_at) + "（" + Math.round((end_at - start_at) / 60000) + " 分钟）");
      else say("已改到 " + prettyDay(startOfDay(start_at), nowTick.value) + " " + hhmm(start_at) + "–" + (ymd(end_at) !== ymd(start_at) ? "次日 " : "") + hhmm(end_at));
    } catch (e) {
      const j = events.value.findIndex((x) => x.id === d.id);
      if (j >= 0) events.value[j] = before;
      say("改期失败：" + e);
    } finally {
      saving.value = false;
    }
    return;
  }
  if (d.kind === "allDay") {
    const i = events.value.findIndex((x) => x.id === d.id);
    if (i < 0) return;
    const before = { ...events.value[i], start_at: d.origStart, end_at: d.origEnd };
    // 多天日程按「抓住的那一天 → 落点那天」的差值整体平移：起点日 = 原起点日 + 差值。
    const startDay = addDays(startOfDay(before.start_at), dayDiff(d.grabDay, d.targetDay));
    const p = moveEventToDay(before, startDay);
    if (p.start_at === before.start_at && p.end_at === before.end_at) return;
    events.value[i] = { ...before, start_at: p.start_at, end_at: p.end_at };
    saving.value = true;
    try {
      const updated = await invoke<Ev>("event_update", { id: d.id, start_at: p.start_at, end_at: p.end_at });
      const j = events.value.findIndex((x) => x.id === d.id);
      if (j >= 0) events.value[j] = { ...events.value[j], ...updated };
      say("已改到 " + prettyDay(startOfDay(p.start_at), nowTick.value) + (before.all_day ? "" : " " + hhmm(p.start_at) + "–" + (ymd(p.end_at) !== ymd(p.start_at) ? "次日 " : "") + hhmm(p.end_at)));
    } catch (e) {
      const j = events.value.findIndex((x) => x.id === d.id);
      if (j >= 0) events.value[j] = before;
      say("改期失败：" + e);
    } finally {
      saving.value = false;
    }
    return;
  }
  // 待办：改 due_at 的日期（保留原本钟点 / 没有日期的按 23:59）
  const i = todos.value.findIndex((x) => x.id === d.id);
  if (i < 0) return;
  const before = { ...todos.value[i] };
  if (todoDayKey(d.targetDay) === (before.due_at !== null ? todoDayKey(before.due_at) : "")) return;
  const due = moveTodoDue(before.due_at, d.targetDay);
  todos.value[i] = { ...before, due_at: due };
  saving.value = true;
  try {
    const updated = await updateDue(d.id, due);
    const j = todos.value.findIndex((x) => x.id === d.id);
    if (j >= 0) todos.value[j] = updated;
    say("已把「" + before.title.slice(0, 20) + "」排到 " + prettyDay(startOfDay(due), nowTick.value) + "（" + hhmm(due) + " 截止）");
  } catch (e) {
    const j = todos.value.findIndex((x) => x.id === d.id);
    if (j >= 0) todos.value[j] = before;
    say("改期失败：" + e);
  } finally {
    saving.value = false;
  }
}
/** 当前视图要查的区间：周视图是周一 00:00 起七天；月视图是月网格的 42 个格子（周一起始、前后补相邻月）。 */
const monthAnchor = computed(() => {
  const d = new Date(anchor.value);
  return new Date(d.getFullYear(), d.getMonth(), 1).getTime();
});
const range = computed<[number, number]>(() => {
  if (mode.value === "week") return [weekStart.value, weekStart.value + 7 * D0];
  const first = monthAnchor.value;
  const from = mondayOf(first);
  return [from, from + 42 * D0];
});

function say(msg: string) {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}

async function load() {
  try {
    const [from, to] = range.value;
    // 事件按当前区间取；待办一次取全量（≤1000 条），本地按自然日分组——跨月翻页时不用重查。
    const [evs, tds] = await Promise.all([
      invoke<Ev[]>("event_list", { from, to }),
      invoke<Todo[]>("todo_list", { limit: 1000 }),
    ]);
    events.value = evs;
    todos.value = tds;
  } catch (e) {
    say(String(e));
  } finally {
    loaded.value = true;
  }
}

// 全局搜索点进来的事件：把周切到它所在的那一周，等这一周加载完再定位、滚动并闪一下。
// 定时事件也走同一条路——定位用的是开始时间。
async function revealEvent(): Promise<boolean> {
  const wantId = pendingEventId.value;
  const startAt = pendingEvent.value;
  if (wantId == null && startAt == null) return false;
  pendingEventId.value = null;
  pendingEvent.value = null;
  let at: number | null = startAt;
  if (wantId != null) {
    // v0.64：从通知面板点「打开」来的只带日程 id —— 事件可能在任何一周，先大范围查一次按 id 找。
    try {
      const now = Date.now();
      const wide = await invoke<Ev[]>("event_list", { from: now - 400 * D0, to: now + 800 * D0 });
      const ev = wide.find((e) => e.id === wantId);
      if (!ev) return false;
      at = ev.start_at;
    } catch (e) {
      say(String(e));
      return false;
    }
  }
  if (at == null) return false;
  const day = startOfDay(at);
  // 事件要能滚到眼前、闪出来：在月视图也得先回周视图（月网格没有可滚的时间轴）。
  mode.value = "week";
  if (weekStart.value !== mondayOf(day)) {
    anchor.value = day;
    await nextTick();
    await load();
  } else {
    await load();
  }
  const hit =
    (wantId != null ? events.value.find((e) => e.id === wantId) : undefined) ??
    events.value.find((e) => e.start_at === at) ??
    events.value.find((e) => e.start_at <= at! && e.end_at > at!);
  if (!hit) return false;
  hotId.value = hit.id;
  await nextTick();
  const el = document.querySelector(`.cal .ev[data-id="${hit.id}"], .cal .ad-ev[data-id="${hit.id}"]`);
  el?.scrollIntoView({ block: "center", inline: "center" });
  window.setTimeout(() => {
    if (hotId.value === hit.id) hotId.value = null;
  }, 2600);
  return true;
}

onMounted(async () => {
  // 从首屏卡片点某天进来时，直接定位到那一周。
  if (pendingDay.value !== null) {
    anchor.value = startOfDay(pendingDay.value);
    pendingDay.value = null;
  }
  if (await revealEvent()) return;
  await load();
  scrollToNow();
});

// 已经停在日历视图时从面板再次跳进来：onMounted 不会再跑，靠这个信号接住。
watch([pendingEvent, pendingEventId], ([v, id]) => {
  if (v != null || id != null) void revealEvent();
});

// 周 ⇄ 月切换或翻页：范围变了就重新查。带着锚点的那一天走，翻月停在目标月的 1 号。
watch(range, () => void load());

function shift(n: number) {
  if (mode.value === "week") {
    anchor.value = startOfDay(anchor.value + n * 7 * D0);
  } else {
    const d = new Date(monthAnchor.value);
    anchor.value = new Date(d.getFullYear(), d.getMonth() + n, 1).getTime();
  }
}

function setMode(m: "week" | "month") {
  if (mode.value === m) return;
  // 月 → 周：看的是本月就落到今天所在那一周，否则停在这个月 1 号所在那一周。
  if (m === "week") {
    const now = new Date();
    const cur = new Date(now.getFullYear(), now.getMonth(), 1).getTime();
    anchor.value = monthAnchor.value === cur ? startOfDay(now.getTime()) : startOfDay(anchor.value);
  }
  mode.value = m;
  if (m === "week") nextTick(() => scrollToNow());
}

function goToday() {
  today.value = startOfDay(Date.now());
  anchor.value = today.value;
}

const rangeLabel = computed(() => {
  if (mode.value === "month") {
    const d = new Date(monthAnchor.value);
    return d.getFullYear() + "年" + (d.getMonth() + 1) + "月";
  }
  const a = new Date(weekStart.value);
  const b = new Date(weekStart.value + 6 * D0);
  const y = a.getFullYear() !== new Date().getFullYear() ? " · " + a.getFullYear() : "";
  if (a.getMonth() === b.getMonth()) return a.getMonth() + 1 + "月 " + a.getDate() + "–" + b.getDate() + "日" + y;
  return a.getMonth() + 1 + "月" + a.getDate() + "日–" + (b.getMonth() + 1) + "月" + b.getDate() + "日" + y;
});

const hours = computed(() => {
  const out: number[] = [];
  for (let h = H0; h < H1; h++) out.push(h);
  return out;
});

/** 可上日历的待办（未完成 + 有日期），按本地自然日分好组。nowTick 只负责让「逾期」着色跟着分钟走。 */
const byDay = computed(() => groupTodosByDay(todos.value));
const weekTodoCount = computed(
  () => scheduledOf(todos.value).filter((t) => t.due_at >= weekStart.value && t.due_at < weekStart.value + 7 * D0).length,
);
/** 排期抽屉与月网格「排期待办」里的候选：未完成的里没日期的排前面，再按截止时刻。 */
const pickList = computed(() => pickOrder(todos.value));

/** 一周七列。每列里分「全天」与「按时间」两组，后者算好 top/height。 */
const days = computed(() => {
  const base = weekStart.value;
  return DOW.map((label, i) => {
    const start = base + i * D0;
    const mine = events.value.filter((e) => e.start_at < start + D0 && e.end_at > start);
    const allDay = mine.filter((e) => e.all_day);
    const timed = mine.filter((e) => !e.all_day).sort((a, b) => a.start_at - b.start_at);
    // 当天到期的未完成待办：和周视图全天条 / 月网格共用同一份「按天分组」。
    const dueTodos = byDay.value.get(todoDayKey(start)) ?? [];
    // 重叠的事件并排显示：先按开始时间扫一遍，能复用上一组的列就复用。
    const lanes: { end: number }[] = [];
    const blocks = timed.map((e) => {
      const s = Math.max(e.start_at, start);
      const t = Math.min(e.end_at, start + D0);
      let lane = lanes.findIndex((l) => l.end <= s);
      if (lane < 0) {
        lane = lanes.length;
        lanes.push({ end: t });
      } else {
        lanes[lane].end = t;
      }
      const top = ((s - start) / 3600000 - H0) * HOUR;
      const h = Math.max(18, ((t - s) / 3600000) * HOUR - 2);
      return { ev: e, top, h, lane };
    });
    return { label, date: new Date(start).getDate(), start, isToday: start === today.value, allDay, todos: dueTodos, blocks, laneCount: Math.max(1, lanes.length) };
  });
});

const allDayWidth = computed(() => days.value.some((d) => d.allDay.length || d.todos.length));

const todayCount = computed(
  () =>
    events.value.filter((e) => e.start_at < today.value + D0 && e.end_at > today.value).length +
    scheduledOf(todos.value).filter((t) => t.due_at >= today.value && t.due_at < today.value + D0).length,
);



const monthRows = computed(() => {
  const d = new Date(monthAnchor.value);
  const lead = (d.getDay() + 6) % 7; // 周一起始时 1 号前面的空格数
  const dim = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
  return Math.ceil((lead + dim) / 7); // 5 行或 6 行（2 月从周一开始时 4 行）
});

/** 月网格：周一起始，行数按当月实际需要的周数（4–6 行）。每格挂上当天开始的事件（跨天的每天都会出现），
 *  按分类着色；每格展示几条按实际格高自适应（见 monthFit / visibleItems），其余折成「+N」，今天格加亮。 */
interface CellItem {
  key: string;
  kind: "ev" | "todo";
  /** 排序用的时刻：全天日程用当天 0 点，定时日程用 start_at，待办用 due_at。 */
  when: number;
  allDay: boolean;
  ev: Ev | null;
  todo: Todo | null;
}
/**
 * 每格实际能放下几条（v0.44 验收时真机抓到的问题）：格子高度随窗口与行数变，
 * 125% 缩放下 99px 的格子扣掉日期行只剩约 62px——原来硬写「前 3 条」会把第 3 条
 * 挤到格底之外，同时「+1 更多」被 overflow 截掉，「3 条 + 更多」两头落空。
 * 这里按真实量到的格子高度算出能完整容纳的条数：放得下几条就显示几条（宽窗口能到 4–5 条），
 * 放不下就少显示一条，把最后一行让给「+N 更多」。窗口缩放假或翻到 4/6 行的月份都重新量。
 */
const monthGrid = ref<HTMLElement | null>(null);
const monthCellH = ref(0);
/** 与下面 CSS 一一对应：.mev 高 19px、.mevs gap 2px、「+N 更多」行约 15px。 */
const EV_ROW_H = 19;
const EV_ROW_GAP = 2;
const MORE_ROW_H = 15;
/** 格子固定开销：上下 padding 6+4 + 边框 1 + 头部 min-height 22 + 头部与列表间距 3。 */
const CELL_CHROME_H = 36;
/** 不需要「+N」时能放下的条数（k 条占 19k + 2(k-1) = 21k-2）。 */
const monthFit = computed(() => {
  const cellH = monthCellH.value;
  if (!cellH) return 3; // 首帧还没量到：先按旧上限，ResizeObserver 回调后立即修正
  return Math.max(0, Math.floor((cellH - CELL_CHROME_H + EV_ROW_GAP) / (EV_ROW_H + EV_ROW_GAP)));
});
/** 有余项要折行时：k 条 + 一行「+N 更多」占 19k + 2(k-1) + 2 + 15 = 21k + 15。 */
const monthFitWithMore = computed(() => {
  const cellH = monthCellH.value;
  if (!cellH) return 2;
  return Math.max(0, Math.floor((cellH - CELL_CHROME_H - MORE_ROW_H) / (EV_ROW_H + EV_ROW_GAP)));
});
/** 这一格实际显示哪几条。 */
function visibleItems(c: CellItem[]): CellItem[] {
  return c.length <= monthFit.value ? c : c.slice(0, Math.min(monthFit.value, monthFitWithMore.value));
}

let monthRO: ResizeObserver | null = null;
function measureMonth() {
  const el = monthGrid.value;
  if (!el) return;
  const h = el.clientHeight / monthRows.value;
  if (h > 0) monthCellH.value = h;
}
watch(monthGrid, (el) => {
  monthRO?.disconnect();
  monthRO = null;
  if (el && typeof ResizeObserver !== "undefined") {
    monthRO = new ResizeObserver(measureMonth);
    monthRO.observe(el);
  }
  measureMonth();
});

const monthCells = computed(() => {
  const first = new Date(monthAnchor.value);
  const from = mondayOf(first.getTime());
  const out: { start: number; day: number; inMonth: boolean; isToday: boolean; items: CellItem[] }[] = [];
  for (let i = 0; i < monthRows.value * 7; i++) {
    const start = from + i * D0;
    const d = new Date(start);
    const evs: CellItem[] = events.value
      .filter((e) => e.start_at < start + D0 && e.end_at > start)
      .map((e) => ({ key: "e" + e.id, kind: "ev" as const, when: e.all_day ? start : e.start_at, allDay: e.all_day, ev: e, todo: null }));
    const tds: CellItem[] = (byDay.value.get(todoDayKey(start)) ?? []).map((t) => ({
      key: "t" + t.id,
      kind: "todo" as const,
      when: t.due_at,
      allDay: false,
      ev: null,
      todo: t,
    }));
    // 全天日程排最前；其余按时刻先后混排（定时日程按开始时刻、待办按截止时刻），同一时刻日程在前。
    const items = [...evs, ...tds].sort(
      (a, b) =>
        Number(b.allDay) - Number(a.allDay) ||
        a.when - b.when ||
        Number(a.kind === "todo") - Number(b.kind === "todo") ||
        a.key.localeCompare(b.key),
    );
    out.push({ start, day: d.getDate(), inMonth: d.getMonth() === first.getMonth(), isToday: start === today.value, items });
  }
  return out;
});

/** 月视图的计数只看本月（范围含前后补齐的相邻月）：日程 + 本月到期的待办。 */
const monthEventCount = computed(() => {
  const a = monthAnchor.value;
  const d = new Date(a);
  const b = new Date(d.getFullYear(), d.getMonth() + 1, 1).getTime();
  return events.value.filter((e) => e.start_at < b && e.end_at > a).length;
});
const monthTodoCount = computed(() => {
  const a = monthAnchor.value;
  const d = new Date(a);
  const b = new Date(d.getFullYear(), d.getMonth() + 1, 1).getTime();
  return scheduledOf(todos.value).filter((t) => t.due_at >= a && t.due_at < b).length;
});

const headCount = computed(() =>
  mode.value === "month"
    ? `本月 ${monthEventCount.value} 日程 · ${monthTodoCount.value} 待办 · 今天 ${todayCount.value} 项`
    : `本周 ${events.value.length} 日程 · ${weekTodoCount.value} 待办 · 今天 ${todayCount.value} 项`,
);

/** 点月网格里的一天：切到那一周的周视图，时间轴滚到现在的时刻。 */
function openDayInWeek(dayStart: number) {
  anchor.value = dayStart;
  mode.value = "week";
  nextTick(() => scrollToNow());
}

/** 月视图里点「+N」或空白：直接以这天 9:00 起草一条新建。 */
function newOnDay(dayStart: number) {
  openNew(dayStart);
}

function openNew(dayStart: number, minute = 9 * 60) {
  const s = Math.max(0, Math.min(23 * 60, Math.round(minute / 30) * 30));
  draft.value = {
    id: null,
    title: "",
    date: ymd(dayStart),
    start: pad(Math.floor(s / 60)) + ":" + pad(s % 60),
    end: pad(Math.min(23, Math.floor(s / 60) + 1)) + ":" + pad(s % 60),
    allDay: false,
    category: "work",
    note: "",
    remindLead: 0,
    err: "",
  };
}


// ── 待办排期：交互 ──────────────────────────────────────────────────
function dayStartOfKey(s: string): number {
  return ymdToStart(s);
}

/**
 * 改一条待办的截止/提醒。清空不能传 `due_at: null`：Tauri 命令对最外层 Option 做了特判，
 * 显式 null 会连同外层一起变成 None（= 这次不改），真机后端上「清空」就成了静默空操作。
 * 所以清空走 `clear_due` / `clear_remind` 布尔；两种情况都返回更新后的那条待办。
 */
async function updateDue(id: number, due: number | null): Promise<Todo> {
  return due === null
    ? await invoke<Todo>("todo_update", { id, clear_due: true })
    : await invoke<Todo>("todo_update", { id, due_at: due });
}

function closeAddMenu() {
  addMenu.value = null;
}

const menuEl = ref<HTMLElement | null>(null);

/** 菜单固定定位在视口里：贴着格子的右缘与下缘；底下放不下就翻到格子上方，左右夹在视口内。 */
function placeAddMenu(r: DOMRect) {
  const m = addMenu.value;
  const el = menuEl.value;
  if (!m || !el) return;
  const w = el.offsetWidth || 196;
  const h = el.offsetHeight || 217;
  const pad = 8;
  const left = Math.min(Math.max(pad, r.right - w - 4), window.innerWidth - w - pad);
  let top = r.top + 26;
  if (top + h > window.innerHeight - pad) top = r.top - h - 4;
  top = Math.max(pad, Math.min(top, window.innerHeight - h - pad));
  addMenu.value = { ...m, left, top };
}

/** 月网格「＋」：wantsTodo=false 走原来的新建事件；true 打开同一格上的「把待办排到这天」。 */
function toggleAddMenu(dayStart: number, wantsTodo: boolean, e: MouseEvent) {
  if (!wantsTodo) {
    addMenu.value = null;
    openNew(dayStart);
    return;
  }
  if (addMenu.value && addMenu.value.start === dayStart && addMenu.value.pick) {
    addMenu.value = null;
    return;
  }
  const host = (e.currentTarget as HTMLElement).closest(".mcell") as HTMLElement | null;
  const r = (host ?? (e.currentTarget as HTMLElement)).getBoundingClientRect();
  // 先放在格子下方，渲染后按实际高度夹回视口（底部不压到 Dock、不超出窗口）。
  addMenu.value = { start: dayStart, left: Math.max(8, r.right - 200), top: r.top + 26, pick: true };
  nextTick(() => placeAddMenu(r));
}

/** Esc 收回月网格的待办菜单 / 排期抽屉；只关自己这一层。 */
function onCalKey(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  if (drag.value) {
    // 拖动中按 Esc：放弃这次拖拽，回到原位（不写库）。
    cancelDrag();
  } else if (addMenu.value) {
    addMenu.value = null;
  } else if (sched.value) {
    sched.value = null;
  } else if (todoDraft.value) {
    todoDraft.value = null;
  } else {
    return;
  }
  // v0.82：认领这一下 Esc（App 的整窗监听不看视图内部状态，不能再靠 stopPropagation 区分）。
  markEscClaimed();
  e.stopPropagation();
  e.preventDefault();
}

/** 打开「待办排期」抽屉：已带日期则预填那条的日期，否则默认今天。 */
function openSched(date: string, pick = false) {
  addMenu.value = null;
  const t = pickList.value[0];
  const fallback = t && t.due_at !== null ? todoDayKey(t.due_at) : ymd(today.value);
  sched.value = { date: date || fallback, busy: false };
  nextTick(() => {
    document.querySelector<HTMLInputElement>(".sched-sheet .sched-day")?.focus();
  });
}

/** 打开单条待办的排期面板（点周视图全天条的待办或月网格里的待办）。 */
function openTodo(t: Todo) {
  todoDraft.value = { todo: t, date: t.due_at !== null ? todoDayKey(t.due_at) : ymd(today.value), err: "" };
}

function closeTodo() {
  todoDraft.value = null;
}

/** 把一条待办的截止日改到 date 那天：保留原本的时:分；原本没日期按 23:59 截止。 */
async function reschedule(t: Todo, date: string): Promise<boolean> {
  const day = dayStartOfKey(date);
  if (Number.isNaN(day)) return false;
  const next = rescheduleDue(t.due_at, day);
  const updated = await updateDue(t.id, next);
  // 只换这一条：不用整表重查，日历立刻反应。
  const i = todos.value.findIndex((x) => x.id === t.id);
  if (i >= 0) todos.value[i] = updated;
  return true;
}

async function saveTodoDate() {
  const d = todoDraft.value;
  if (!d || busy.value) return;
  if (!d.date) {
    d.err = "先挑一天";
    return;
  }
  busy.value = true;
  d.err = "";
  try {
    const t = d.todo;
    if (!(await reschedule(t, d.date))) {
      d.err = "这天无效";
      return;
    }
    const moved = todos.value.find((x) => x.id === t.id) ?? t;
    todoDraft.value = null;
    const newDay = new Date(dayStartOfKey(todoDayKey(moved.due_at!)));
    const same = todoDayKey(moved.due_at!) === todoDayKey(Date.now());
    say(same ? `已排到今天（${hhmm(moved.due_at!)} 截止）` : `已排到 ${prettyDay(newDay.getTime())}（${hhmm(moved.due_at!)} 截止）`);
  } catch (e) {
    d.err = String(e);
  } finally {
    busy.value = false;
  }
}

/** 排期面板里的快捷档：今天 / 明天 / 下周一。 */
function quickTodoDate(which: "today" | "tomorrow" | "monday") {
  const d = todoDraft.value;
  if (!d) return;
  const base = new Date();
  if (which === "tomorrow") base.setDate(base.getDate() + 1);
  if (which === "monday") {
    const delta = ((8 - base.getDay()) % 7) || 7;
    base.setDate(base.getDate() + delta);
  }
  d.date = ymd(base.getTime());
}

async function clearTodoDate() {
  const d = todoDraft.value;
  if (!d || busy.value) return;
  busy.value = true;
  d.err = "";
  try {
    const updated = await updateDue(d.todo.id, null);
    const i = todos.value.findIndex((x) => x.id === d.todo.id);
    if (i >= 0) todos.value[i] = updated;
    todoDraft.value = null;
    say("已清空截止日期，待办回到「没有日期」");
  } catch (e) {
    d.err = String(e);
  } finally {
    busy.value = false;
  }
}

/** 在排期面板里直接勾完成：完成后它就不再出现在日历上；重复待办会把下一次带进列表（v0.52）。 */
async function completeTodo() {
  const d = todoDraft.value;
  if (!d || busy.value) return;
  busy.value = true;
  d.err = "";
  try {
    const res = await invoke<TodoToggleOut>("todo_toggle", { id: d.todo.id, done: true });
    const i = todos.value.findIndex((x) => x.id === d.todo.id);
    if (i >= 0) todos.value[i] = { ...todos.value[i], done: res.done };
    // 下一次若落在本日历看得见的范围里，直接补进 todos——不用重新加载页面。
    if (res.spawned) todos.value.push(res.spawned);
    todoDraft.value = null;
    if (res.spawned?.due_at) {
      const wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][new Date(res.spawned.due_at).getDay()];
      const p = (n: number) => String(n).padStart(2, "0");
      const dn = new Date(res.spawned.due_at);
      // 跨年时带上年份，免得「下一次 1月25日」让人以为是下个月。
      const yr = dn.getFullYear() !== new Date().getFullYear() ? `${dn.getFullYear()}年` : "";
      // v0.61：提醒随下一次继承——有提醒就一并说清楚。
      let rm = "";
      if (typeof res.spawned.remind_at === "number") {
        const rn = new Date(res.spawned.remind_at);
        const wds = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
        const ryr = rn.getFullYear() !== new Date().getFullYear() ? `${rn.getFullYear()}年` : "";
        rm = ` · 提醒 ${ryr}${rn.getMonth() + 1}月${rn.getDate()}日（${wds[rn.getDay()]}）${p(rn.getHours())}:${p(rn.getMinutes())}`;
      }
      say(`完成了「${d.todo.title.slice(0, 24)}」· 下一次 ${yr}${dn.getMonth() + 1}月${dn.getDate()}日（${wd}）${p(dn.getHours())}:${p(dn.getMinutes())}${rm}`);
    } else {
      say(`完成了「${d.todo.title.slice(0, 24)}」`);
    }
  } catch (e) {
    d.err = String(e);
  } finally {
    busy.value = false;
  }
}

/** 把一条未完成待办排到某天：来源可以是「待办排期」抽屉（sched），也可以是月网格 ✓ 菜单（addMenu）。 */
async function assignSched(t: Todo) {
  const s = sched.value;
  const m = addMenu.value;
  if (!s && !m) return;
  const fromMenu = !s;
  if (fromMenu ? menuBusy.value : s!.busy) return;
  const date = fromMenu ? ymd(m!.start) : s!.date;
  if (fromMenu) menuBusy.value = true;
  else s!.busy = true;
  const release = () => {
    if (fromMenu) menuBusy.value = false;
    else s!.busy = false;
  };
  try {
    const day = dayStartOfKey(date);
    if (Number.isNaN(day) || !(await reschedule(t, date))) {
      release();
      say("这天无效");
      return;
    }
    const cur = todos.value.find((x) => x.id === t.id) ?? t;
    const next = cur.due_at ?? rescheduleDue(t.due_at, day);
    if (fromMenu) addMenu.value = null;
    else sched.value = null;
    say(`已把「${t.title.slice(0, 20)}」排到 ${prettyDay(day)}（${hhmm(next)} 截止）`);
  } catch (e) {
    release();
    say(String(e));
  }
}

/** 窗口尺寸一变，菜单按新的格子 / 视口重新摆放，免得悬空或出界。 */
function onCalResize() {
  const m = addMenu.value;
  if (!m) return;
  const cell = document.querySelector<HTMLElement>(`.mcell[data-day="${m.start}"]`);
  if (cell) placeAddMenu(cell.getBoundingClientRect());
}

/** 点空白处收起月网格的「＋」菜单。 */
function onCalDocClick(e: MouseEvent) {
  if (!addMenu.value) return;
  const el = e.target as HTMLElement | null;
  if (!el?.closest(".madd, .mmenu")) addMenu.value = null;
}

function openEdit(ev: Ev) {
  draft.value = {
    id: ev.id,
    title: ev.title,
    date: ymd(ev.start_at),
    start: hhmm(ev.start_at),
    end: hhmm(ev.end_at),
    allDay: ev.all_day,
    category: ev.category,
    note: ev.note ?? "",
    remindLead: leadOf(ev),
    err: "",
  };
}

function closeEditor() {
  draft.value = null;
}

async function save() {
  const d = draft.value;
  if (!d || busy.value) return;
  const title = d.title.trim();
  if (!title) {
    d.err = "事件得有个名字";
    return;
  }
  const day = ymdToStart(d.date);
  const startAt = d.allDay ? day : day + hhmmToMin(d.start) * 60000;
  const endAt = d.allDay ? day + D0 : day + hhmmToMin(d.end) * 60000;
  if (endAt <= startAt) {
    d.err = "结束时间得在开始之后";
    return;
  }
  // v0.64：提前提醒换算成绝对时刻（start_at − 提前量）。0 = 不提醒。
  const remindAt = d.remindLead > 0 ? startAt - d.remindLead * 60000 : null;
  if (remindAt !== null && remindAt >= endAt) {
    d.err = "提醒得在日程结束之前";
    return;
  }
  busy.value = true;
  try {
    const body = {
      title,
      start_at: startAt,
      end_at: endAt,
      all_day: d.allDay,
      category: d.category,
      note: d.note.trim() || null,
    };
    if (d.id === null) await invoke("event_create", { ...body, remind_at: remindAt });
    // 改已有日程时提醒三态：有提醒 → 明确给时刻；不提醒 → clear_remind 清掉（传 null 后端会当成「没改」）。
    else await invoke("event_update", remindAt === null ? { id: d.id, ...body, clear_remind: true } : { id: d.id, ...body, remind_at: remindAt });
    draft.value = null;
    await load();
    const base = d.id === null ? "已加入日历" : "已更新";
    say(remindAt === null ? base : base + " · 提醒 " + remindFull(remindAt));
  } catch (e) {
    d.err = String(e);
  } finally {
    busy.value = false;
  }
}

async function remove() {
  const d = draft.value;
  if (!d || d.id === null || busy.value) return;
  busy.value = true;
  try {
    await invoke("event_delete", { id: d.id });
    draft.value = null;
    await load();
    say("已删除");
  } catch (e) {
    d.err = String(e);
  } finally {
    busy.value = false;
  }
}

const scrollEl = ref<HTMLElement | null>(null);
const titleEl = ref<HTMLInputElement | null>(null);

// 打开面板就把光标放进标题：新建一条不该先点一下输入框。
watch(draft, (d) => {
  if (d) requestAnimationFrame(() => titleEl.value?.focus());
});

/** 打开时滚到当前时间附近：默认停在 00:00 等于每次都要手动找。 */
function scrollToNow() {
  const el = scrollEl.value;
  if (!el) return;
  const now = new Date();
  const h = now.getHours() + now.getMinutes() / 60;
  el.scrollTop = Math.max(0, (h - H0 - 1.5) * HOUR);
}

const nowTop = computed(() => {
  const now = new Date();
  return (now.getHours() + now.getMinutes() / 60 - H0) * HOUR;
});

let ticker = 0;
onMounted(() => {
  ticker = window.setInterval(() => {
    nowTick.value = Date.now();
    const t = startOfDay(nowTick.value);
    if (t !== today.value) {
      today.value = t;
      void load();
    }
  }, 60000);
  // 月网格「＋」菜单：点到菜单和按钮以外的地方就收起来（Esc 也收）。
  document.addEventListener("click", onCalDocClick, true);
  window.addEventListener("keydown", onCalKey);
  window.addEventListener("resize", onCalResize);
});
onUnmounted(() => {
  clearInterval(ticker);
  document.removeEventListener("click", onCalDocClick, true);
  window.removeEventListener("keydown", onCalKey);
  window.removeEventListener("resize", onCalResize);
  monthRO?.disconnect();
  monthRO = null;
  disarmDragWindow();
  clearClickSwallow();
});

/** v0.64：周视图里横向滚轮（触控板两指左右滑，或按住 Shift 滚滚轮）连续切周。
 *  只接管横向分量；竖向滚轮仍交给时间轴滚动。每累计 40px 翻一周，停顿 400ms 后重新累计。 */
let wheelAcc = 0;
let wheelAt = 0;
function onCalWheel(e: WheelEvent) {
  if (mode.value !== "week") return;
  if (e.deltaX === 0 || Math.abs(e.deltaX) <= Math.abs(e.deltaY)) return;
  const now = Date.now();
  if (now - wheelAt > 400) wheelAcc = 0;
  wheelAt = now;
  wheelAcc += e.deltaX;
  if (Math.abs(wheelAcc) < 40) return;
  const dir = wheelAcc > 0 ? 1 : -1;
  wheelAcc = 0;
  e.preventDefault();
  shift(dir);
}

/** 点在空白处 = 在那个时间新建。半小时对齐，省得用户自己算。 */
function onSlot(dayStart: number, e: MouseEvent) {
  const el = e.currentTarget as HTMLElement;
  const y = e.clientY - el.getBoundingClientRect().top;
  openNew(dayStart, (y / HOUR + H0) * 60);
}

</script>
<template>
  <div class="cal" :class="{ dragging: dragActive }" @wheel="onCalWheel">
    <header class="top">
      <div class="lhs">
        <h1>日历</h1>
        <span class="cnt">{{ headCount }}</span>
      </div>
      <div class="rhs">
        <div class="modes" role="tablist" aria-label="日历视图">
          <button class="mode" role="tab" :aria-selected="mode === 'week'" :class="{ on: mode === 'week' }" @click="setMode('week')">周</button>
          <button class="mode" role="tab" :aria-selected="mode === 'month'" :class="{ on: mode === 'month' }" @click="setMode('month')">月</button>
        </div>
        <div class="nav">
          <button class="ic" :title="mode === 'week' ? '上一周' : '上一月'" @click="shift(-1)">‹</button>
          <span class="range">{{ rangeLabel }}</span>
          <button class="ic" :title="mode === 'week' ? '下一周' : '下一月'" @click="shift(1)">›</button>
        </div>
        <button class="ghost" @click="goToday">今天</button>
        <button class="primary" @click="openNew(today)">新建事件</button>
      </div>
    </header>

    <div v-if="mode === 'week'" class="grid">
      <div class="head">
        <span class="gutter-h" />
        <div v-for="d in days" :key="d.start" class="dh" :class="{ today: d.isToday }">
          <span class="dw">{{ d.label }}</span>
          <span class="dn">{{ d.date }}</span>
        </div>
      </div>

      <div v-if="allDayWidth" class="allday">
        <span class="gutter-l">全天</span>
        <div v-for="d in days" :key="d.start" class="ad" :data-day="d.start" :class="{ over: dropTargetDay === d.start }">
          <button
            v-for="e in d.allDay"
            :key="e.id"
            class="ad-ev"
            :class="[e.category, { hot: hotId === e.id, grabbed: isDraggingEvent(e.id) }]"
            :data-id="e.id"
            :title="'全天 · ' + e.title + (e.remind_at != null ? ' · 提醒 ' + remindShort(e) : '') + ' · 拖到别的天改期，点开编辑'"
            @pointerdown="onDragStartAllDay(e, $event)"
            @click="openEdit(e)"
          >
            <i v-if="e.remind_at != null" class="ad-remind">⏰</i>{{ e.title }}
          </button>
          <!-- 待办排期（v0.44）：当天截止的未完成待办，与「全天」日程同排；完成或清除日期后自动消失。 -->
          <button
            v-for="t in d.todos"
            :key="'todo' + t.id"
            class="ad-todo"
            :class="{ late: isOverdue(t, nowTick), grabbed: isDraggingTodo(t.id) }"
            :data-todo="t.id"
            :title="'待办 · ' + dueLabel(t.due_at, true, nowTick) + (isOverdue(t, nowTick) ? ' · 已逾期' : '') + ' · 拖到别的天改期，点开编辑'"
            @pointerdown="onDragStartTodo(t, $event)"
            @click="openTodo(t)"
          >
            <i class="tdot" />{{ t.title }}
          </button>
        </div>
      </div>

      <div ref="scrollEl" class="scroll">
        <div class="body" :style="{ minHeight: (H1 - H0) * HOUR + 'px' }">
          <div class="gutter">
            <span v-for="h in hours" :key="h" class="hl" :style="{ top: (h - H0) * HOUR + 'px' }">{{ pad(h) }}:00</span>
          </div>
          <div ref="colsEl" class="cols">
            <div v-for="(d, di) in days" :key="d.start" class="col" :class="{ today: d.isToday, over: dropTargetDay === d.start }" :data-col="di" :data-day="d.start" @click="onSlot(d.start, $event)">
              <div v-for="h in hours" :key="h" class="line" :style="{ top: (h - H0) * HOUR + 'px' }" />
              <button
                v-for="b in d.blocks"
                :key="b.ev.id"
                class="ev"
                :class="[b.ev.category, { hot: hotId === b.ev.id, moving: drag && drag.moved && (drag.kind === 'timed' || drag.kind === 'resize') && drag.id === b.ev.id }]"
                :data-id="b.ev.id"
                :style="{
                  top: b.top + 'px',
                  height: b.h + 'px',
                  left: (b.lane / d.laneCount) * 100 + '%',
                  width: 100 / d.laneCount - 2 + '%',
                }"
                :title="hhmm(b.ev.start_at) + '–' + hhmm(b.ev.end_at) + ' · ' + CATL[b.ev.category] + (b.ev.remind_at != null ? ' · 提醒 ' + remindFull(b.ev.remind_at) : '') + ' · 拖动改时间，拖底边调时长'"
                @pointerdown="onDragStartTimed(b.ev, $event)"
                @click.stop="openEdit(b.ev)"
              >
                <b>{{ b.ev.title }}</b>
                <span>{{ hhmm(b.ev.start_at) }}–{{ hhmm(b.ev.end_at) }}</span>
                <i v-if="b.ev.remind_at != null" class="ev-remind">⏰ {{ remindShort(b.ev) }}</i>
                <i v-if="b.h >= 22" class="ev-resize" title="拖底边调时长" @pointerdown.stop="onDragStartResize(b.ev, $event)" @click.stop />
              </button>
              <div v-if="d.isToday" class="now" :style="{ top: nowTop + 'px' }" />
            </div>
          </div>
        </div>
      </div>
    </div>

    <!-- 月视图：整月格子。列宽用 7 等分、行高按剩余高度自适应；日程与到期待办铺在格子里，超过 3 条折成「+N」。 -->
    <div v-else class="month" @contextmenu.prevent>
      <div class="mhead">
        <span v-for="(w, i) in DOW" :key="w" class="mw" :class="{ we: i >= 5 }">{{ w }}</span>
      </div>
      <div ref="monthGrid" class="mgrid">
        <div
          v-for="(c, ci) in monthCells"
          :key="c.start"
          class="mcell"
          :class="{ out: !c.inMonth, today: c.isToday, we: new Date(c.start).getDay() === 0 || new Date(c.start).getDay() === 6, last: ci >= monthCells.length - 7, over: dropTargetDay === c.start }"
          :data-day="c.start"
          @click="openDayInWeek(c.start)"
        >
          <div class="mcell-h">
            <span class="mday">{{ c.day }}</span>
            <span v-if="c.items.length" class="mcount">{{ c.items.length }}</span>
            <button class="madd mtodo" title="把一条待办排到这天" @click.stop="toggleAddMenu(c.start, true, $event)">✓</button>
            <button class="madd" title="在这天新建事件" @click.stop="toggleAddMenu(c.start, false, $event)">＋</button>
          </div>
          <div class="mevs">
            <template v-for="it in visibleItems(c.items)" :key="it.key">
              <button
                v-if="it.kind === 'ev' && it.ev"
                class="mev"
                :class="[it.ev.category, { hot: hotId === it.ev.id, allday: it.ev.all_day, grabbed: isDraggingEvent(it.ev.id) }]"
                :data-id="it.ev.id"
                :title="(it.ev.all_day ? '全天' : hhmm(it.ev.start_at) + '–' + hhmm(it.ev.end_at)) + ' · ' + CATL[it.ev.category] + ' · ' + it.ev.title + (it.ev.remind_at != null ? ' · 提醒 ' + remindShort(it.ev) : '') + ' · 拖到别的天改期'"
                @pointerdown="onDragStartMonthEvent(it.ev, $event)"
                @click.stop="openEdit(it.ev)"
              >
                <i v-if="!it.ev.all_day" class="mt" />{{ it.ev.title }}<i v-if="it.ev.remind_at != null" class="mev-remind" title="到点会提醒">⏰</i>
              </button>
              <button
                v-else-if="it.todo"
                class="mev todo"
                :class="{ late: isOverdue(it.todo, nowTick), grabbed: isDraggingTodo(it.todo.id) }"
                :data-todo="it.todo.id"
                :title="'待办 · ' + dueLabel(it.todo.due_at, true, nowTick) + (isOverdue(it.todo, nowTick) ? ' · 已逾期' : '') + ' · ' + it.todo.title + ' · 拖到别的天改期'"
                @pointerdown="onDragStartTodo(it.todo, $event)"
                @click.stop="openTodo(it.todo)"
              >
                <i class="tbox" />{{ it.todo.title }}<span class="tm">{{ hhmm(it.todo.due_at || 0) }}</span>
              </button>
            </template>
            <span v-if="visibleItems(c.items).length < c.items.length" class="mmore" title="点开这一周查看全部" @click.stop="openDayInWeek(c.start)">+{{ c.items.length - visibleItems(c.items).length }} 更多</span>
          </div>
        </div>
      </div>

    </div>

    <p v-if="loaded && mode === 'week' && !events.length && !weekTodoCount" class="empty">
      这周还没有安排。点任意时间段新建一条——首屏那张「本周」卡会跟着变。
    </p>
    <p v-if="loaded && mode === 'month' && !events.length && !monthTodoCount" class="empty">
      这个月还没有安排。点某一天右上角的 ＋ 直接新建，或把待办排到某一天。
    </p>

    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>

    <div v-if="draft" class="mask" @click.self="closeEditor">
      <aside class="sheet">
        <header class="sh">
          <b>{{ draft.id === null ? "新建事件" : "编辑事件" }}</b>
          <button class="x" @click="closeEditor">×</button>
        </header>

        <div class="sb">
          <label class="f">
            <span>标题</span>
            <input ref="titleEl" v-model="draft.title" placeholder="做什么" spellcheck="false" @keydown.enter="save" />
          </label>

          <label class="f">
            <span>日期</span>
            <input v-model="draft.date" type="date" />
          </label>

          <label class="f chk">
            <input v-model="draft.allDay" type="checkbox" />
            <span>全天</span>
          </label>

          <div v-if="!draft.allDay" class="two">
            <label class="f">
              <span>开始</span>
              <input v-model="draft.start" type="time" step="600" />
            </label>
            <label class="f">
              <span>结束</span>
              <input v-model="draft.end" type="time" step="600" />
            </label>
          </div>

          <div class="f">
            <span>分类</span>
            <div class="cats">
              <button v-for="(lab, k) in CATL" :key="k" class="cat" :class="[k, { on: draft.category === k }]" @click="draft.category = k">
                <i />{{ lab }}
              </button>
            </div>
          </div>

          <label class="f">
            <span>提前提醒</span>
            <select v-model.number="draft.remindLead" class="remind-sel" aria-label="提前提醒">
              <option v-for="o in remindOptions(draft.remindLead)" :key="o.min" :value="o.min">{{ o.label }}</option>
            </select>
            <em class="remind-note" :class="{ bad: draft.remindLead > 0 && !!draftRemindNote(draft).startsWith('提前量太长') }">{{ draftRemindNote(draft) }}</em>
          </label>

          <label class="f">
            <span>备注</span>
            <textarea v-model="draft.note" rows="3" placeholder="材料在哪、跟谁、要不要提前准备" spellcheck="false" />
          </label>

          <p v-if="draft.err" class="err">{{ draft.err }}</p>
        </div>

        <footer class="sf">
          <button v-if="draft.id !== null" class="del" :disabled="busy" @click="remove">删除</button>
          <span class="gl" />
          <button class="ghost" @click="closeEditor">取消</button>
          <button class="primary" :disabled="busy || !draft.title.trim()" @click="save">
            {{ busy ? "保存中…" : "保存" }}
          </button>
        </footer>
      </aside>
    </div>

    <!-- 单条待办的排期面板（v0.44）：点日历上的待办打开。 -->
    <div v-if="todoDraft" class="mask" @click.self="closeTodo">
      <aside class="sheet todo-sheet">
        <header class="sh">
          <b>待办排期</b>
          <button class="x" @click="closeTodo">×</button>
        </header>
        <div class="sb">
          <div class="tcard">
            <span class="tname">{{ todoDraft.todo.title }}</span>
            <span class="tmeta">{{ todoDraft.todo.due_at === null ? "还没有日期" : dueLabel(todoDraft.todo.due_at, true, nowTick) + (isOverdue(todoDraft.todo, nowTick) ? " · 已逾期" : "") }}</span>
          </div>
          <label class="f">
            <span>改到哪天截止</span>
            <input v-model="todoDraft.date" class="todo-day" type="date" @keydown.enter="saveTodoDate" />
          </label>
          <div class="quick">
            <button class="qbtn" @click="quickTodoDate('today')">今天</button>
            <button class="qbtn" @click="quickTodoDate('tomorrow')">明天</button>
            <button class="qbtn" @click="quickTodoDate('monday')">下周一</button>
          </div>
          <p class="hint">只换日期；原本的时:分保留，原来没有日期的按当天 23:59 截止。改的是待办自己的截止日——待办列表里的分组会跟着变。</p>
          <p v-if="todoDraft.err" class="err">{{ todoDraft.err }}</p>
        </div>
        <footer class="sf">
          <button class="del" :disabled="busy" @click="completeTodo">完成它</button>
          <button class="ghost" :disabled="busy" @click="clearTodoDate">清除日期</button>
          <span class="gl" />
          <button class="ghost" @click="closeTodo">取消</button>
          <button class="primary" :disabled="busy || !todoDraft.date" @click="saveTodoDate">{{ busy ? "保存中…" : "保存" }}</button>
        </footer>
      </aside>
    </div>

    <!-- 「待办排期」抽屉：先选一天，再点一条未完成待办把它排过去。 -->
    <div v-if="sched" class="mask" @click.self="sched = null">
      <aside class="sheet sched-sheet">
        <header class="sh">
          <b>排待办到日历</b>
          <button class="x" @click="sched = null">×</button>
        </header>
        <div class="sb">
          <label class="f">
            <span>排到哪一天</span>
            <input v-model="sched.date" class="sched-day" type="date" />
          </label>
          <p class="hint">点一条未完成的待办：截止日改到 {{ prettyDay(ymdToStart(sched.date) || today, nowTick) }}。原本有时间的保留时:分，没日期的按 23:59 截止；下面没日期的排在最前。</p>
          <ul class="picklist">
            <li v-for="t in pickList" :key="t.id">
              <button class="pickitem" :data-todo="t.id" :disabled="sched.busy" @click="assignSched(t)">
                <span class="ptitle">{{ t.title }}</span>
                <span class="pwhen" :class="{ none: t.due_at === null, late: isOverdue(t, nowTick) }">{{ t.due_at === null ? "没有日期" : dueLabel(t.due_at, true, nowTick) }}</span>
              </button>
            </li>
            <li v-if="!pickList.length" class="pempty">没有未完成的待办。先去「待办」写一条。</li>
          </ul>
        </div>
        <footer class="sf">
          <span class="hint">改的是待办自己的截止日，待办列表会同步。</span>
          <span class="gl" />
          <button class="ghost" @click="sched = null">取消</button>
        </footer>
      </aside>
    </div>

    <!-- 「✓」小菜单：把一条未完成待办排到这一格所在的那天。挂在 .cal 根下（fixed），不受月网格 overflow 裁剪。 -->
    <div v-if="addMenu" ref="menuEl" class="mmenu" :style="{ left: addMenu.left + 'px', top: addMenu.top + 'px' }" @click.stop>
      <header>
        <b>排待办到 {{ prettyDay(addMenu.start, nowTick) }}</b>
        <button class="x" title="关闭" @click="addMenu = null">×</button>
      </header>
      <ul>
        <li v-for="t in pickList.slice(0, 6)" :key="t.id">
          <button class="mitem" :data-todo="t.id" :disabled="menuBusy" @click="assignSched(t)">
            <span class="mtitle">{{ t.title }}</span>
            <span class="mwhen" :class="{ none: t.due_at === null, late: isOverdue(t, nowTick) }">{{ t.due_at === null ? "没有日期" : dueLabel(t.due_at, true, nowTick) }}</span>
          </button>
        </li>
        <li v-if="!pickList.length" class="mempty">没有未完成的待办</li>
      </ul>
      <footer>
        <button class="mlink" @click="openSched(ymd(addMenu.start))">查看全部待办（{{ pickList.length }}）…</button>
      </footer>
    </div>

    <!-- 拖拽中的提示条（v0.50）：跟着指针，写清松手后会落到哪天 / 哪个时段。不接收指针事件。 -->
    <div v-if="dragActive && drag" class="drag-hint" :style="dragHintStyle" role="status" aria-live="polite">
      <span class="dh-t">{{ drag.title }}</span>
      <span class="dh-w">{{ dragHint }}</span>
    </div>
  </div>
</template>
<style scoped>

/* 周 / 月切换：和导航钮同一高度，选中项用 lime 底。 */
.modes {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 30px;
  padding: 2px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
}
.mode {
  height: 24px;
  padding: 0 11px;
  border-radius: 6px;
  font-size: 11px;
  color: var(--faint);
  transition: color 0.12s, background 0.12s;
}
.mode:hover {
  color: var(--text);
}
.mode.on {
  background: var(--lime);
  color: var(--ink);
  font-weight: 600;
}
.month {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--line);
  border-radius: 16px;
  background: rgb(var(--tint-rgb) / 0.012);
  overflow: hidden;
}
.mhead {
  flex: none;
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  border-bottom: 1px solid var(--line);
  background: rgb(var(--tint-rgb) / 0.02);
}
.mw {
  padding: 9px 12px 8px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  letter-spacing: 0.06em;
}
.mw.we {
  color: rgb(var(--tint-rgb) / 0.42);
}
.mgrid {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  grid-auto-rows: minmax(0, 1fr);
}
.mcell {
  position: relative;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 6px 6px 4px;
  border-right: 1px solid var(--line);
  border-bottom: 1px solid var(--line);
  text-align: left;
  cursor: pointer;
  overflow: hidden;
  transition: background 0.12s;
}
.mcell:nth-child(7n) {
  border-right: 0;
}
.mcell.last {
  border-bottom: 0;
}
.mcell:hover {
  background: rgb(var(--tint-rgb) / 0.035);
}
.mcell.we {
  background: rgb(var(--tint-rgb) / 0.014);
}
.mcell.we:hover {
  background: rgb(var(--tint-rgb) / 0.04);
}
.mcell.out {
  opacity: 0.42;
}
.mcell.out:hover {
  opacity: 0.75;
}
.mcell.today {
  background: rgb(var(--lime-rgb) / 0.045);
  box-shadow: inset 0 0 0 1px rgb(var(--lime-rgb) / 0.34);
}
.mcell-h {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 22px;
}
.mday {
  font-family: var(--display);
  font-size: 13px;
  font-weight: 400;
  line-height: 1;
  color: var(--muted);
}
.mcell.today .mday {
  color: var(--accent-fg);
  font-weight: 500;
}
.mcount {
  font-family: var(--mono);
  font-size: 8px;
  padding: 1px 5px;
  border-radius: 99px;
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--faint);
}
.madd {
  margin-left: auto;
  width: 18px;
  height: 18px;
  border-radius: 5px;
  font-size: 11px;
  line-height: 1;
  color: var(--faint);
  opacity: 0;
  transition: opacity 0.12s, background 0.12s, color 0.12s;
}
.mcell:hover .madd,
.mcell:focus-within .madd {
  opacity: 1;
}
.madd:hover {
  background: rgb(var(--lime-rgb) / 0.16);
  color: var(--accent-fg);
}
.mevs {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  overflow: hidden;
}
.mev {
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
  height: 19px;
  padding: 0 5px;
  border-left: 2px solid var(--faint);
  border-radius: 4px;
  background: rgb(var(--tint-rgb) / 0.045);
  font-size: 9.5px;
  line-height: 1;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  text-align: left;
  transition: filter 120ms;
}
.mev:hover {
  filter: brightness(1.25);
}
.mev.work {
  border-left-color: var(--accent-line);
  background: rgb(var(--lime-rgb) / 0.085);
}
.mev.personal {
  border-left-color: var(--violet-fg);
  background: rgb(var(--violet-rgb) / 0.085);
}
.mev.reminder {
  border-left-color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.085);
}
.mev.hot {
  outline: 2px solid var(--accent-line);
  outline-offset: 0;
}
.mt {
  flex: none;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: currentColor;
  opacity: 0.55;
}
.mmore {
  flex: none;
  padding: 2px 6px 1px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  text-align: left;
  border-radius: 4px;
}
.mmore:hover {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.08);
}
.cal {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  position: relative;
}
.top {
  flex: none;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 16px;
  padding-bottom: 14px;
}
.lhs {
  display: flex;
  align-items: baseline;
  gap: 10px;
  min-width: 0;
}
h1 {
  margin: 0;
  font-family: var(--display);
  font-weight: 300;
  font-size: 24px;
  letter-spacing: 0.6px;
  white-space: nowrap;
}
.cnt {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
  white-space: nowrap;
}
.rhs {
  margin-left: auto;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 8px;
}
.nav {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 30px;
  padding: 0 4px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
}
.ic {
  width: 22px;
  height: 22px;
  border-radius: 6px;
  color: var(--faint);
  font-size: 14px;
  line-height: 1;
}
.ic:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.range {
  min-width: 128px;
  text-align: center;
  font-family: var(--mono);
  font-size: 10px;
  color: var(--muted);
}
.ghost {
  height: 30px;
  padding: 0 12px;
  border-radius: 9px;
  border: 1px solid var(--line-2);
  font-size: 11px;
  color: var(--muted);
  white-space: nowrap;
}
.ghost:hover {
  color: var(--text);
  border-color: rgb(var(--tint-rgb) / 0.2);
}
.primary {
  height: 30px;
  padding: 0 14px;
  border-radius: 9px;
  background: var(--lime);
  color: var(--ink);
  font-size: 11.5px;
  font-weight: 600;
  white-space: nowrap;
}
.primary:hover {
  filter: brightness(1.06);
}
.primary:disabled {
  opacity: 0.45;
  filter: none;
}

/* 表头与网格共用同一套列宽：gutter 54 + 7 等分。 */
.grid {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border: 1px solid var(--line);
  border-radius: 16px;
  background: rgb(var(--tint-rgb) / 0.012);
  overflow: hidden;
}
.head {
  flex: none;
  display: grid;
  grid-template-columns: 54px repeat(7, minmax(0, 1fr));
  border-bottom: 1px solid var(--line);
  background: rgb(var(--tint-rgb) / 0.02);
}
.dh {
  display: flex;
  align-items: baseline;
  gap: 5px;
  padding: 8px 8px 7px;
}
.dw {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  letter-spacing: 0.04em;
}
.dn {
  font-family: var(--display);
  font-size: 14px;
  font-weight: 400;
  color: var(--muted);
  line-height: 1;
}
.dh.today .dn {
  color: var(--accent-fg);
}
.dh.today .dw {
  color: rgb(var(--lime-rgb) / 0.72);
}

.allday {
  flex: none;
  display: grid;
  grid-template-columns: 54px repeat(7, minmax(0, 1fr));
  border-bottom: 1px solid var(--line);
  padding: 5px 0;
}
.gutter-l {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  padding: 3px 0 0 8px;
}
.ad {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 0 3px;
  min-width: 0;
}
.ad-ev {
  text-align: left;
  font-size: 8.5px;
  line-height: 1.5;
  padding: 2px 5px;
  border-radius: 4px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--muted);
  background: rgb(var(--tint-rgb) / 0.045);
  border-left: 2px solid var(--faint);
}
.ad-ev.work {
  border-left-color: var(--accent-line);
}
.ad-ev.personal {
  border-left-color: var(--violet-fg);
}
.ad-ev.reminder {
  border-left-color: var(--red-fg);
}
.ad-ev:hover {
  background: rgb(var(--tint-rgb) / 0.09);
  color: var(--text);
}

.scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
}
.body {
  display: flex;
  align-items: stretch;
  padding-top: 9px;
}
.gutter {
  position: relative;
  flex: none;
  width: 54px;
}
.hl {
  position: absolute;
  left: 8px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  transform: translateY(-4px);
}
.cols {
  flex: 1;
  min-width: 0;
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
}
.col {
  position: relative;
  border-left: 1px solid rgb(var(--tint-rgb) / 0.035);
  cursor: crosshair;
}
.col.today {
  background: rgb(var(--lime-rgb) / 0.022);
}
.line {
  position: absolute;
  left: 0;
  right: 0;
  height: 1px;
  background: rgb(var(--tint-rgb) / 0.035);
  pointer-events: none;
}
.ev {
  position: absolute;
  z-index: 2;
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: 3px 5px;
  border-radius: 5px;
  border-left: 2px solid var(--faint);
  background: var(--event);
  text-align: left;
  overflow: hidden;
  transition: filter 130ms;
}
.ev:hover {
  filter: brightness(1.28);
  z-index: 3;
}
.ev.hot,
.ad-ev.hot {
  outline: 2px solid var(--accent-line);
  outline-offset: 1px;
  z-index: 4;
  filter: brightness(1.18);
}
.ev.work {
  border-left-color: var(--accent-line);
  background: rgb(var(--lime-rgb) / 0.085);
}
.ev.personal {
  border-left-color: var(--violet-fg);
  background: rgb(var(--violet-rgb) / 0.085);
}
.ev.reminder {
  border-left-color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.085);
}
.ev b {
  font-size: 9px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.ev span {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}
.now {
  position: absolute;
  left: 0;
  right: 0;
  height: 1px;
  background: var(--amber);
  z-index: 3;
  pointer-events: none;
}
.now::before {
  content: "";
  position: absolute;
  left: -2px;
  top: -2px;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--amber);
}

.empty {
  flex: none;
  margin: 8px 0 0;
  font-size: 11px;
  color: var(--faint);
}
.toast {
  position: absolute;
  left: 50%;
  bottom: 10px;
  transform: translateX(-50%);
  padding: 7px 14px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 11.5px;
  color: var(--accent-fg);
  box-shadow: var(--shadow);
}
.fade-enter-active,
.fade-leave-active {
  transition: opacity 180ms, transform 180ms;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
  transform: translate(-50%, 6px);
}

/* 编辑面板：从右侧滑入，不遮住整周——改时间时还想看见旁边的安排。 */
.mask {
  position: fixed;
  inset: 0;
  z-index: 60;
  /* 只压暗一点，不糊：改时间时要能读旁边那一列写了什么。 */
  background: var(--scrim-soft);
  display: flex;
  justify-content: flex-end;
}
.sheet {
  width: 400px;
  max-width: 92vw;
  height: 100%;
  display: flex;
  flex-direction: column;
  background: var(--surface-solid);
  border-left: 1px solid var(--line-2);
  box-shadow: -30px 0 80px var(--shadow-float);
  animation: slidein 200ms cubic-bezier(0.2, 0.8, 0.2, 1);
}
@keyframes slidein {
  from {
    transform: translateX(24px);
    opacity: 0;
  }
}
.sh {
  flex: none;
  display: flex;
  align-items: center;
  padding: 18px 20px 12px;
}
.sh b {
  font-size: 13px;
  font-weight: 500;
}
.x {
  margin-left: auto;
  width: 24px;
  height: 24px;
  border-radius: 7px;
  color: var(--faint);
  font-size: 16px;
}
.x:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.sb {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 4px 20px 20px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}
.f {
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.f > span {
  font-size: 9.5px;
  color: var(--faint);
  letter-spacing: 0.04em;
}
.f input,
.f textarea {
  height: 32px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
  font-size: 11.5px;
}
.f textarea {
  height: auto;
  padding: 8px 10px;
  resize: vertical;
  line-height: 1.6;
}
.f input:focus,
.f textarea:focus {
  border-color: rgb(var(--lime-rgb) / 0.35);
  outline: 0;
}
.f.chk {
  flex-direction: row;
  align-items: center;
  gap: 8px;
}
.f.chk input {
  width: 14px;
  height: 14px;
  accent-color: var(--lime);
}
.f.chk span {
  font-size: 11px;
  color: var(--muted);
}
.two {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}
.cats {
  display: flex;
  gap: 6px;
}
.cat {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 26px;
  padding: 0 10px;
  border-radius: 8px;
  border: 1px solid var(--line);
  font-size: 10.5px;
  color: var(--faint);
}
.cat i {
  width: 6px;
  height: 6px;
  border-radius: 2px;
  background: var(--faint);
}
.cat.work i {
  background: var(--accent-line);
}
.cat.personal i {
  background: var(--violet-fg);
}
.cat.reminder i {
  background: var(--red-fg);
}
.cat.on {
  color: var(--text);
  border-color: var(--line-2);
  background: rgb(var(--tint-rgb) / 0.06);
}
.err {
  margin: 0;
  font-size: 10.5px;
  color: var(--red-fg);
}
.sf {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 12px 20px 18px;
  border-top: 1px solid var(--line);
}
.gl {
  flex: 1;
}
.del {
  height: 30px;
  padding: 0 12px;
  border-radius: 9px;
  border: 1px solid rgb(var(--red-rgb) / 0.28);
  color: var(--red-fg);
  font-size: 11px;
}
.del:hover {
  background: rgb(var(--red-rgb) / 0.1);
}

/* ── 待办排期（v0.44）─────────────────────────────────────────────── */
/* 全天条里的待办：虚底 + 小方框，和实底左彩条的日程一眼区分。 */
.ad-todo {
  display: flex;
  align-items: center;
  gap: 4px;
  text-align: left;
  font-size: 8.5px;
  line-height: 1.5;
  padding: 2px 5px;
  border-radius: 4px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  color: var(--muted);
  background: transparent;
  border: 1px dashed rgb(var(--amber-rgb) / 0.42);
}
.ad-todo:hover {
  background: rgb(var(--amber-rgb) / 0.1);
  color: var(--text);
}
.ad-todo.late {
  border-color: rgb(var(--red-rgb) / 0.5);
  color: var(--red-fg);
}
.tdot {
  flex: none;
  width: 5px;
  height: 5px;
  border-radius: 1.5px;
  border: 1px solid currentColor;
  opacity: 0.8;
}
/* 月网格里的待办条：样式上避开事件的三类左彩条，用琥珀色虚线边 + 方框图标。 */
.mev.todo {
  border-left: 0;
  border: 1px dashed rgb(var(--amber-rgb) / 0.45);
  background: rgb(var(--amber-rgb) / 0.055);
  color: var(--muted);
  gap: 4px;
}
.mev.todo:hover {
  filter: none;
  background: rgb(var(--amber-rgb) / 0.12);
  color: var(--text);
}
.mev.todo.late {
  border-color: rgb(var(--red-rgb) / 0.5);
  color: var(--red-fg);
}
.tbox {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 1.5px;
  border: 1px solid currentColor;
  opacity: 0.8;
}
.mev.todo .tm {
  flex: none;
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8px;
  opacity: 0.72;
}
/* 月格头部的两枚小钮：✓ 排待办、＋ 新建事件，hover 才出现。 */
.madd.mtodo {
  margin-left: auto;
  font-size: 9px;
}
.madd.mtodo + .madd {
  margin-left: 0;
}
.mcell:hover .madd.mtodo {
  opacity: 1;
}
/* 月网格「✓」下拉：把待办排到这一格。 */
.mmenu {
  position: fixed;
  z-index: 70;
  width: 196px;
  background: var(--surface-menu);
  border: 1px solid var(--line-2);
  border-radius: 12px;
  box-shadow: var(--shadow);
  backdrop-filter: blur(24px);
  padding: 8px;
  text-align: left;
}
.mmenu header {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 2px 6px;
}
.mmenu header b {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--muted);
}
.mmenu .x {
  margin-left: auto;
  width: 18px;
  height: 18px;
  border-radius: 5px;
  color: var(--faint);
  font-size: 12px;
  line-height: 1;
}
.mmenu ul {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.mitem {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 5px 4px;
  border-radius: 6px;
  font-size: 10.5px;
  color: var(--text);
}
.mitem:hover {
  background: rgb(var(--lime-rgb) / 0.1);
}
.mtitle {
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mwhen {
  flex: none;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.mwhen.none {
  color: var(--amber-fg);
}
.mwhen.late {
  color: var(--red-fg);
}
.mempty,
.pempty {
  padding: 8px 4px;
  font-size: 10.5px;
  color: var(--faint);
}
.mmenu footer {
  margin-top: 6px;
  padding-top: 6px;
  border-top: 1px solid var(--line);
}
.mlink {
  width: 100%;
  text-align: left;
  padding: 2px 4px;
  font-size: 10px;
  color: var(--accent-fg);
}
.mlink:hover {
  text-decoration: underline;
}
/* 单条待办排期面板。 */
.tcard {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 10px 12px;
  border: 1px solid var(--line);
  border-radius: 11px;
  background: rgb(var(--amber-rgb) / 0.05);
}
.tname {
  font-size: 12.5px;
  color: var(--text);
}
.tmeta {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--muted);
}
.quick {
  display: flex;
  gap: 6px;
}
.qbtn {
  height: 26px;
  padding: 0 11px;
  border-radius: 8px;
  border: 1px solid var(--line);
  font-size: 10.5px;
  color: var(--muted);
}
.qbtn:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.4);
  background: var(--lime-dim);
}
.hint {
  margin: 0;
  font-size: 10px;
  line-height: 1.65;
  color: var(--faint);
}
/* 「待办排期」抽屉：未完成待办列表。 */
.picklist {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.pickitem {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 9px;
  border: 1px solid var(--line);
  border-radius: 9px;
  text-align: left;
  font-size: 11.5px;
  color: var(--text);
  background: var(--panel);
}
.pickitem:hover {
  border-color: rgb(var(--lime-rgb) / 0.4);
  background: var(--lime-dim);
}
.pickitem:disabled {
  opacity: 0.5;
}
.ptitle {
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.pwhen {
  flex: none;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--muted);
}
.pwhen.none {
  color: var(--amber-fg);
}
.pwhen.late {
  color: var(--red-fg);
}
.sched-sheet .sf .hint {
  flex: 1;
  min-width: 0;
}

/* ---------------------------------------------------------------- 拖拽排期（v0.50） */
/* 拖动中：整页禁选、光标保持抓紧，避免指针划过文字时出现蓝色选区。 */
.cal.dragging {
  user-select: none;
  -webkit-user-select: none;
}
.cal.dragging .ev,
.cal.dragging .ad-ev,
.cal.dragging .ad-todo,
.cal.dragging .mev {
  cursor: grabbing;
}
/* 定时块可拖动；底部一小条是调时长的手柄，只在块够高时出现（见模板 v-if）。 */
.ev {
  cursor: grab;
  touch-action: none;
}
.ev-resize {
  display: block;
  position: absolute;
  left: 0;
  right: 0;
  bottom: 0;
  height: 7px;
  cursor: ns-resize;
  background: linear-gradient(to bottom, transparent, rgb(var(--tint-rgb) / 0.10));
  border-bottom-left-radius: 4px;
  border-bottom-right-radius: 4px;
}
.ev-resize::after {
  content: "";
  position: absolute;
  left: 50%;
  bottom: 2px;
  width: 14px;
  height: 2px;
  margin-left: -7px;
  border-radius: 1px;
  background: var(--faint);
  opacity: 0.65;
}
.ev:hover .ev-resize::after,
.ev.moving .ev-resize::after {
  opacity: 1;
  background: var(--accent-fg);
}
/* 正在被拖动的定时块（预览态）：抬起来一点，浮在其它块之上。 */
.ev.moving {
  z-index: 6;
  cursor: grabbing;
  filter: brightness(1.16);
  box-shadow: 0 6px 16px rgb(0 0 0 / 0.38), 0 0 0 1px var(--accent-line);
  transition: none;
}
/* 原位置变淡：全天日程 / 待办被抓起时（定时块本身在移动，不变淡）。 */
.ad-ev.grabbed,
.ad-todo.grabbed,
.mev.grabbed {
  opacity: 0.38;
  filter: saturate(0.6);
}
.ad-ev,
.ad-todo,
.mev {
  touch-action: none;
  cursor: grab;
}
/* 落点高亮：拖到哪一天，哪一列 / 哪一格 / 哪条全天栏亮起来。 */
.col.over {
  background: rgb(var(--lime-rgb) / 0.075);
  box-shadow: inset 0 0 0 1px rgb(var(--lime-rgb) / 0.42);
}
.ad.over {
  border-radius: 5px;
  background: rgb(var(--lime-rgb) / 0.08);
  box-shadow: inset 0 0 0 1px rgb(var(--lime-rgb) / 0.42);
}
.mcell.over {
  background: rgb(var(--lime-rgb) / 0.085);
  box-shadow: inset 0 0 0 1.5px rgb(var(--lime-rgb) / 0.55);
}
/* 跟随指针的提示条：浮在最上层，不接收指针事件。 */
.drag-hint {
  position: fixed;
  z-index: 1000;
  pointer-events: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  max-width: 280px;
  padding: 7px 10px;
  border-radius: 8px;
  background: var(--surface-menu, var(--surface));
  border: 1px solid var(--line-2);
  box-shadow: var(--shadow);
}
.dh-t {
  font-size: 11px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.dh-w {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--accent-fg);
  white-space: nowrap;
}
/* v0.64：日程提前提醒 —— 块上的小徽标与编辑面板里的档位下拉。 */
.ev-remind,
.ad-remind,
.mev-remind {
  font-style: normal;
  font-family: var(--mono);
  font-size: 7px;
  line-height: 1;
  color: rgb(var(--amber-rgb) / 0.95);
  flex: none;
}
.ev-remind {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}
.ad-remind {
  margin-right: 3px;
  font-size: 8px;
}
.mev-remind {
  margin-left: auto;
  padding-left: 3px;
  font-size: 8px;
}
.remind-sel {
  height: 30px;
  padding: 0 8px;
  border-radius: 8px;
  border: 1px solid var(--line-2);
  background: var(--well);
  color: var(--text);
  font-size: 11px;
  width: 100%;
}
.remind-note {
  display: block;
  margin-top: 4px;
  font-style: normal;
  font-size: 9.5px;
  line-height: 1.5;
  color: var(--faint);
}
.remind-note.bad {
  color: var(--red-fg);
}
</style>