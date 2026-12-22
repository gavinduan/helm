// 走开与回来（DESIGN §26 / ARCHITECTURE §24）的共享状态。
//
// 卡片与抽屉各画一份回来块，但数据只有一份、倒计时只有一份：
// 两个组件各自起 timer 会在卡片已经收起时抽屉还在倒数。
// 所以加载 / 收起 / 4 秒自动收起都放在这里，组件只负责画。
import { computed, ref } from "vue";
import { invoke, type AwayItem, type AwayState } from "./ipc";
import { refreshNotify } from "./bus";

export const away = ref<AwayState | null>(null);

export const awayReport = computed(() => away.value?.report ?? null);
export const awayDone = computed<AwayItem[]>(() => awayReport.value?.done ?? []);
export const awayNeed = computed<AwayItem[]>(() => awayReport.value?.need ?? []);
export const awayHeld = computed<AwayItem[]>(() => awayReport.value?.held ?? []);
export const awayOpen = computed(() => !!awayReport.value);

export const awayTotal = computed(
  () => awayDone.value.length + awayNeed.value.length + awayHeld.value.length,
);

/** 状态章文案（DESIGN §26.4）：有要你「等你 N 件」，没有「回来了」。 */
export const awayLabel = computed(() =>
  awayNeed.value.length ? "等你 " + awayNeed.value.length + " 件" : "回来了",
);

/** v0.74：从「要你」的一行点进去处理时，抽屉先让位给那一轮任务（审批 / 提问牌），
 *  处理完（awayResolved）或手动返回后，再回到回来块看三段的新数字。它只是抽屉的显示状态。 */
export const awayPeek = ref(false);

/** 自动收起倒计时的剩余秒数。只在「没有要你」时有值，有要你时恒为 0。 */
export const awayLeft = ref(0);
const paused = ref(false);
let timer = 0;

function clearTimer(): void {
  if (timer) {
    clearInterval(timer);
    timer = 0;
  }
  awayLeft.value = 0;
}

/** 悬停暂停（AGENT §20.5）：鼠标停在回来块上时不计时。 */
export function awayHover(on: boolean): void {
  paused.value = on;
}

function armTimer(): void {
  clearTimer();
  const r = awayReport.value;
  if (!r || r.need.length) return;
  awayLeft.value = 4;
  timer = window.setInterval(() => {
    if (paused.value) return;
    awayLeft.value -= 1;
    // 减到 0 的那一下立刻收起：停在「0 秒后自己收起」上多等一秒会让人觉得卡住了。
    if (awayLeft.value <= 0) void dismissAway("auto");
  }, 1000);
}

/** 读一次后端账本。返回是否正在展示回来块。 */
export async function loadAway(): Promise<boolean> {
  try {
    const s = await invoke<AwayState>("away_state", { window_visible: !document.hidden });
    if (!s.report) awayPeek.value = false;
    away.value = s.report ? s : null;
  } catch {
    away.value = null;
  }
  if (awayReport.value) armTimer();
  else clearTimer();
  return !!awayReport.value;
}

/** 上报「人还在」。后端 30 秒节流，前端也节流，免得每次鼠标移动都跨进程。
 *  若距上一次交互已经超过 5 分钟（人走开过），先读一次账本——
 *  回来块不只是启动时才有：程序一直开着，人离开再回来也该看见。 */
let lastTouch = Date.now();
const AWAY_GAP_MS = 5 * 60_000;
export async function awayTouch(): Promise<void> {
  const now = Date.now();
  // 回来块还挂着时不算「人还在」：先让人看完，收起时再推游标。
  if (awayReport.value) return;
  if (now - lastTouch >= AWAY_GAP_MS) {
    lastTouch = now;
    if (await loadAway()) return;
  }
  if (now - lastTouch < 10_000) return;
  lastTouch = now;
  void invoke("away_touch", { at: now }).catch(() => {});
}

/** v0.74（ARCHITECTURE §24.5）：回来块「要你」的一条被处理掉之后——不重新查全量，
 *  把该条从 need 移到 done 头部并重渲染。下一次 loadAway 自然会对上——回来块是快照，不是视图。
 *  传入的是任务 id（agent_approve / agent_answer 用的那个 id）。
 *  - 不做任何写库：业务状态由 approve / answer 自己负责；
 *  - 移完 need 变 0 时按 §26.2 起 4 秒自动收起的倒计时（要你=0 才收）。 */
export function awayResolved(taskId: number): boolean {
  const r = awayReport.value;
  if (!r) return false;
  if (awayPeek.value) awayPeek.value = false;
  const at = r.need.findIndex((n) => n.id === taskId);
  if (at < 0) return false;
  const d = new Date();
  const hh = String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
  // v0.74（DESIGN §26.5）：处理完的那一行只是往「做完」头部挪一下——id / 工具 / 标题原样保留，
  // 只在 meta 里记下处理时刻。v0.74 也把「要你」里被点过的那一行在卡片上淡出（180ms ease），
  // 但快照本身不重新查全量。
  const item = { ...r.need[at], label: "", meta: hh, why: null };
  const need = r.need.filter((n) => n.id !== taskId);
  const done = [item, ...r.done];
  away.value = { ...away.value!, report: { ...r, need, done } };
  if (!need.length) armTimer();
  return true;
}

/** 收起。kind：continue（好，继续）/ mark_all_read（全部标已读）/ auto（自己收起）。
 *  只有前两种写时间线；自动收起不写（ARCHITECTURE §24.4）。 */
export async function dismissAway(kind: "continue" | "mark_all_read" | "auto"): Promise<void> {
  if (!awayReport.value) return;
  const seen = awayTotal.value;
  clearTimer();
  away.value = null;
  awayPeek.value = false;
  paused.value = false;
  try {
    await invoke("away_dismiss", { kind, seen });
  } catch {
    /* 收起失败用户看不到回来块了；下一次轮询会再给一次 */
  }
  lastTouch = Date.now();
  if (kind === "auto") showToast("收起 —— 什么都没有要你处理的");
  else if (kind === "mark_all_read") {
    showToast("全部标已读 · 记录还在时间线里");
    void refreshNotify();
  } else showToast("好，接着用");
}

/** 全局面包屑（DESIGN §26.6）：收起提示要写在屏幕上，不能只写在已经消失的卡片里。 */
export const toastMsg = ref("");
let toastTimer = 0;
export function showToast(msg: string): void {
  toastMsg.value = msg;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toastMsg.value = ""), 2400);
}
