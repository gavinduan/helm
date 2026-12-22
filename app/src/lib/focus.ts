// 专注：25 分钟一轮。
//
// 状态放在模块级，而不是各组件内部——卡片上按「开始」，全屏模式里看到的
// 必须是同一个倒计时。两个组件各持一个 int，就会变成两个闹钟。
//
// 统计落在 settings 表，不写 localStorage：便携模式拷走 exe + data 之后，专注记录也得跟着走。
//   · focus_day      {"day":"YYYY-M-D","rounds":N,"minutes":M} —— 今日快照，v0.42 及以前只有它，跨天清零；
//   · focus.history  {"YYYY-M-D":{"rounds":N,"minutes":M}, ...} —— v0.43 起按天累计、保留 90 天，读旧库时把
//                    focus_day 的当天数据并进来（同一天取较大值）。规则都在 ./focusStats.ts 的纯函数里。
// v0.89 专注模式收口：
//   · 打断记账（settings.focus.breaks，规则在 ./focusBreaks.ts）：跑着的一轮被暂停记 1 次「打断」，同一轮只记一次；
//     放弃这一轮记 1 次「放弃」，不计入完成轮次；退出全屏只是收起界面、计时照跑，不算打断。
//   · 放弃这一轮（giveUp）：卡片与全屏在跑着或暂停在半途时都有入口，回到 25:00。
//   · 「开始专注」触发开关（prefs.triggers.focus，默认关）：打开全屏专注即开始/继续这一轮；
//     这一轮跑着时后端 notify.rs 把全部通知（含晨间/日终固定日程）都按「专注中 · HH:MM 后再问」挡下——
//     暂停、放弃、跑完即解除。开关在 设置 → 通用 → 主动触发 里。
import { computed, ref } from "vue";
import { invoke } from "./ipc";
import { HISTORY_KEY, dayKey as keyOf, parseHistory, pruneHistory, type History } from "./focusStats";
import { BREAKS_KEY, breakOf, bumpBreak, parseBreaks, pruneBreaks, type BreakHistory, type BreakStat } from "./focusBreaks";
import { prefs } from "./prefs";

/** 一轮的秒数（DESIGN §7.8：25 分钟）。 */
export const DURATION = 25 * 60;

export const left = ref(DURATION);
export const running = ref(false);
/** 全屏专注模式是否打开。 */
export const overlay = ref(false);
export const rounds = ref(0);
export const minutes = ref(0);
/** 按天累计的专注历史（比左上的今日快照多出过去的日子，统计面板读它）。 */
export const history = ref<History>({});
/** v0.89：按天累计的打断 / 放弃账（settings.focus.breaks）。 */
export const breaks = ref<BreakHistory>({});

const KEY = "focus_day";
let timer = 0;
let loading: Promise<void> | null = null;
/** rounds / minutes 这两个当日数字属于哪一天；跨过零点后 finish() 会先把它翻到新的一天。 */
let curDay = dayKey();
/** 打断 / 放弃账里「今天」的键。computed 读它来重算今日数字；跨零点或 finish 时推进。 */
const todayKey = ref(curDay);
/** 这一轮是否已经记过一次打断（每轮至多一次）；开始新的一轮或放弃时清掉。 */
let pauseMarked = false;

function dayKey(d = new Date()): string {
  return keyOf(d);
}

/** 专注状态落库（settings.focus.state），notify.rs 的 focusing() 读它：
 *  专注中一切非固定日程的通知都进「被挡下」折叠区——这就是「开始专注」触发要的无打扰。
 *  时间到、暂停、放弃都写回 false；写失败不打断专注本身。 */
async function saveFocusState() {
  try {
    const state = running.value ? { running: true, until: Date.now() + left.value * 1000 } : { running: false, until: 0 };
    await invoke("setting_set", { key: "focus.state", value: JSON.stringify(state) });
  } catch {
    // 写不进去也只是挡不住通知，专注照常跑。
  }
}

async function save() {
  const day = dayKey();
  // 只落最近 90 天（含今天）；内存里的 history 也同步裁一遍，和库里的保持同一份。
  history.value = pruneHistory(history.value);
  try {
    await invoke("setting_set", {
      key: KEY,
      value: JSON.stringify({ day, rounds: rounds.value, minutes: minutes.value }),
    });
  } catch {
    // 存不下就算了：专注本身不该因为一次写库失败而中断。
  }
  try {
    await invoke("setting_set", { key: HISTORY_KEY, value: JSON.stringify(history.value) });
  } catch {
    // 同上：历史写失败不打断计时。
  }
}

/** v0.89：打断 / 放弃账落库（settings.focus.breaks）；写失败不打断计时。 */
async function saveBreaks() {
  breaks.value = pruneBreaks(breaks.value);
  try {
    await invoke("setting_set", { key: BREAKS_KEY, value: JSON.stringify(breaks.value) });
  } catch {
    // 同上：账写失败不影响计时与手头的这一轮。
  }
}

function countOf(n: unknown): number {
  const v = Number(n);
  return Number.isFinite(v) && v > 0 ? Math.round(v) : 0;
}

/** 读历史、今日快照与打断账。只真读一次（多次调用共享同一个 Promise）；跨天时当天数字清零，
 *  但过去的日子留在 history 里不再丢——v0.42 之前存下的旧 focus_day 会在这里并进历史。 */
export function loadFocus(): Promise<void> {
  if (!loading) loading = loadOnce();
  return loading;
}

async function loadOnce(): Promise<void> {
  curDay = dayKey();
  todayKey.value = curDay;
  let hist: History = {};
  let today = { rounds: 0, minutes: 0 };
  try {
    const rawHist = await invoke<string | null>("setting_get", { key: HISTORY_KEY });
    hist = parseHistory(rawHist);
  } catch {
    // 历史读不到不影响今日计时。
  }
  try {
    const rawBreaks = await invoke<string | null>("setting_get", { key: BREAKS_KEY });
    breaks.value = parseBreaks(rawBreaks);
  } catch {
    // 打断账读不到就当还没被打断过。
  }
  try {
    const raw = await invoke<string | null>("setting_get", { key: KEY });
    if (raw) {
      const v = JSON.parse(raw) as { day?: string; rounds?: number; minutes?: number };
      if (v.day === curDay) today = { rounds: countOf(v.rounds), minutes: countOf(v.minutes) };
      // 旧库只有 focus_day、没有 history：那天的数据照样保留，不能因为升级就丢记录。
      if (typeof v.day === "string" && /^\d{4}-\d{1,2}-\d{1,2}$/.test(v.day)) {
        const old = { rounds: countOf(v.rounds), minutes: countOf(v.minutes) };
        if (old.rounds > 0 || old.minutes > 0) {
          const prev = hist[v.day] ?? { rounds: 0, minutes: 0 };
          hist[v.day] = { rounds: Math.max(prev.rounds, old.rounds), minutes: Math.max(prev.minutes, old.minutes) };
        }
      }
    }
  } catch {
    // 读不到就当今天还没开始。
  }
  hist = pruneHistory(hist);
  // 今日数字与历史里的今天取较大值合并（两份都可能是旧的，谁大听谁的）。
  const h = hist[curDay] ?? { rounds: 0, minutes: 0 };
  rounds.value = Math.max(today.rounds, h.rounds);
  minutes.value = Math.max(today.minutes, h.minutes);
  if (rounds.value > 0 || minutes.value > 0) hist[curDay] = { rounds: rounds.value, minutes: minutes.value };
  history.value = hist;
}

function tick() {
  // 页面开着过了零点：今日数字翻篇，但历史保留。在扣下一秒之前翻，避免把新一天的第一秒算进昨天。
  const today = dayKey();
  if (today !== curDay) {
    curDay = today;
    todayKey.value = today;
    rounds.value = 0;
    minutes.value = 0;
  }
  if (left.value > 0) left.value -= 1;
  if (left.value === 0) finish();
}

/** 刚跑完一轮的那个瞬间。卡片和全屏模式都靠它闪一下「完成」。 */
export const justFinished = ref(0);

function finish() {
  stopTimer();
  // 计时跨过零点：这一轮算在完成的那一天，昨天的留在历史里。
  const today = dayKey();
  if (today !== curDay) {
    curDay = today;
    rounds.value = 0;
    minutes.value = 0;
  }
  todayKey.value = today;
  pauseMarked = false;
  rounds.value += 1;
  minutes.value += Math.round(DURATION / 60);
  // rounds / minutes 在 loadOnce 里已与历史取过较大值、跨零点时也会重置，所以此刻它们就是今天的权威数字。
  history.value = { ...history.value, [today]: { rounds: rounds.value, minutes: minutes.value } };
  justFinished.value = Date.now();
  void save();
}

function stopTimer() {
  if (timer) {
    clearInterval(timer);
    timer = 0;
  }
  const was = running.value;
  running.value = false;
  if (was) void saveFocusState();
}

export function start() {
  if (running.value) return;
  if (left.value <= 0) {
    left.value = DURATION;
    pauseMarked = false;
  }
  running.value = true;
  timer = window.setInterval(tick, 1000);
  void saveFocusState();
}

/** 暂停。v0.89：跑着的时候被暂停 = 被打断一次；同一轮里继续后又暂停不重复记。 */
export function pause() {
  if (!running.value) return;
  stopTimer();
  if (!pauseMarked) {
    pauseMarked = true;
    const d = dayKey();
    todayKey.value = d;
    breaks.value = bumpBreak(breaks.value, "count", d);
    void saveBreaks();
  }
}

/** 卡片上的主按钮：跑着就停，停了就跑。 */
export function toggle() {
  if (running.value) pause();
  else start();
}

/** 放弃这一轮，回到 25:00。不计入统计——没坐满就不算。 */
export function reset() {
  stopTimer();
  left.value = DURATION;
  pauseMarked = false;
}

/** v0.89：这一轮已经开始了（跑着，或暂停在半途），才谈得上放弃；跑完之后、还没开始时不算。 */
export const canGiveUp = computed(() => running.value || (left.value > 0 && left.value < DURATION));

/** v0.89：放弃这一轮——记一次「放弃」（不是打断），回到 25:00，不计完成轮次。 */
export function giveUp() {
  if (!canGiveUp.value) return;
  const d = dayKey();
  todayKey.value = d;
  breaks.value = bumpBreak(breaks.value, "abandoned", d);
  void saveBreaks();
  reset();
}

export function enter() {
  const opening = !overlay.value;
  overlay.value = true;
  // v0.89：开了「开始专注」触发时，进入全屏专注即开始（或继续）这一轮；计时一开始，后端就把通知都挡下。
  if (opening && prefs.triggers.focus) start();
}
export function leave() {
  overlay.value = false;
}
export function toggleOverlay() {
  if (overlay.value) {
    overlay.value = false;
    return;
  }
  enter();
}

// 调试口子：25 分钟一等就是 25 分钟，验收「跑完一轮」得能把时钟拨快。
// v0.89 起生产包也挂（真机 CDP 验收靠它拨表；只暴露专注自己的状态与动作，没有隐私）。
(window as unknown as Record<string, unknown>).__focus = {
  left, running, rounds, minutes, history, breaks, overlay, reset, start, pause, giveUp, enter, leave,
};

export const pct = computed(() => (DURATION - left.value) / DURATION);
export const label = computed(() => {
  const m = Math.floor(left.value / 60);
  const s = left.value % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
});
/** v0.89：今天的打断 / 放弃账（统计面板与卡片 meta 读它）。 */
export const todayBreaks = computed<BreakStat>(() => breakOf(breaks.value, todayKey.value));
export const meta = computed(() => {
  const b = todayBreaks.value;
  const bits: string[] = [];
  if (b.count > 0) bits.push(`打断 ${b.count} 次`);
  if (b.abandoned > 0) bits.push(`放弃 ${b.abandoned} 轮`);
  const tail = bits.length ? ` · ${bits.join(" · ")}` : "";
  if (rounds.value || minutes.value) return `今日 ${rounds.value} 轮 · ${minutes.value} 分钟${tail}`;
  return bits.length ? `今日 0 轮${tail}` : "今天还没有专注";
});
