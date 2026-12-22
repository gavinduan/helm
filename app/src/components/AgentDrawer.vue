<script setup lang="ts">
// Agent 抽屉（DESIGN §14.2 · AGENT §9.2）。
//
// 分工只有一句：**卡片管「此刻」，抽屉管「全部」**（DESIGN §23.2）。
// 所以这里不重复画进度条，也不重复审批按钮——它把今天每一轮摊开：
// 目标、计划、每一步调了什么工具、最后说了什么；再给一份工具与记忆的家底。
//
// 事情是异步的（后台线程 + 事件推送），所以这里只有一条刷新路径：
// 有 agent 事件就重新读一遍详情。不做局部 patch，少一条容易错的分支。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import {
  invoke,
  onChange,
  type AgentDetail,
  type AgentEvent,
  type AgentTask,
  type QueueItem,
  type QueueState,
  type SubmitOut,
} from "../lib/ipc";
import type { MemoryItem } from "../lib/ipc";
import { TOOLS, TOOL_GROUPS } from "../lib/toolCatalog";
import { MODULE_LABEL, loadHiddenModules, toolOff, type ModuleId } from "../lib/moduleTools";
import { flushPrefs, prefs, setPref, setTrigger, type Autonomy } from "../lib/prefs";
import { askFirstRun, askSettings, closeLayer, isTopLayer, openChanges, openLayer, openMemory, openSkills, openTasks, pendingTask, markResumeDropped, modelBumpedAt, unmarkResumeDropped, resumeDroppedIds } from "../lib/bus";
import { type ChangeRowLike, type FailWrites, failBadge, failImpact, failLineOf, failUndoLabel, failUndoNote, failUndoToast, failStreak, failViewAfter, failWrites, foldFailLines, keepInfo, modelFixedSince, resumeEcho, retryNote, retryLabel, streamView, WAIT_AFTER_MS, WAIT_MAX_MS, waitElapsed, waitView, type FailLine, type StreamLive } from "../lib/failInfo";
import { dryView as fmtDry } from "../lib/dryRun";
import { RESUME_TTL_MS, resumeCause, resumeLeftMs, resumeLeftText, resumeSubline, type ResumeCause } from "../lib/resume";
import {
  awayDone,
  awayHeld,
  awayNeed,
  awayOpen,
  awayPeek,
  awayReport,
  awayTotal,
  away,
  awayResolved,
  dismissAway,
  showToast,
} from "../lib/away";
import {
  askFor,
  currentQuestion,
  doneMulti,
  guessAll,
  isPicked,
  laterAsk,
  nextUnanswered,
  pick,
  questionNum,
  reopenAsk,
  submitAsk,
  unansweredNum,
} from "../lib/ask";
import type { SkillItem } from "../lib/ipc";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: []; tools: [] }>();

const tasks = ref<AgentTask[]>([]);
const detail = ref<AgentDetail | null>(null);
const memories = ref<MemoryItem[]>([]);
const draft = ref("");
const err = ref("");
const sending = ref(false);

const task = computed<AgentTask | null>(() => detail.value?.task ?? null);
const events = computed<AgentEvent[]>(() => detail.value?.events ?? []);
/** task.spawn 派出的子任务（v0.34）：各有自己的事件流与步数，不混进父任务的时间线。 */
const children = computed<AgentTask[]>(() => detail.value?.children ?? []);
const kidOpen = ref<number | null>(null);
const kidEvents = ref<AgentEvent[]>([]);
/** 子 Agent 的时间线同样按 §20.4 折：同因连败合并成一行。 */
const kidLines = computed(() => foldFailLines(kidEvents.value));
const loadingKid = ref(false);
function kidRole(t: AgentTask): string {
  const tr = t.trigger ?? "";
  return tr.startsWith("task.spawn.") ? tr.slice("task.spawn.".length) : "子 Agent";
}
async function toggleKid(id: number): Promise<void> {
  if (kidOpen.value === id) {
    kidOpen.value = null;
    kidEvents.value = [];
    return;
  }
  kidOpen.value = id;
  kidEvents.value = [];
  loadingKid.value = true;
  try {
    const d = await invoke<AgentDetail>("agent_detail", { id });
    if (kidOpen.value === id) kidEvents.value = d.events;
  } catch (e) {
    err.value = String(e);
  } finally {
    loadingKid.value = false;
  }
}
const status = computed(() => task.value?.status ?? "idle");
const running = computed(() => status.value === "planning" || status.value === "acting");
/** v0.72 等待中：正在等模型回话超过 8 秒 → 琥珀「等待中」+ 秒数 + 再等等 / 中断；它还不是失败。 */
const nowMs = ref(Date.now());
const waitElapsedMs = computed(() => (running.value && task.value ? waitElapsed(task.value.updated_at, nowMs.value) : 0));
/** v0.86 流式回话进度：后端 agent_detail.live 报的已收字数（半句话不进时间线）。 */
const stream = computed(() => (running.value ? streamView(detail.value?.live ?? null) : streamView(null)));
/** 有内容在进来就不再是「等待中」：琥珀等待块让位给流式进度条（v0.86）。 */
const isWaitingRun = computed(() => running.value && waitElapsedMs.value >= WAIT_AFTER_MS && !stream.value.active);
const wait = computed(() => (isWaitingRun.value ? waitView("", Math.max(1, Math.floor(waitElapsedMs.value / 1000))) : null));
const waitMaxed = computed(() => waitElapsedMs.value >= WAIT_MAX_MS);
const waiting = computed(() => status.value === "waiting");

/** v0.75 恢复窗（PRODUCT §19.5 / AGENT §14.3）：被叫停 / 关窗打断的 handoff 与失败的 failed
 *  在 24 小时内是「停住了 · 等你接着做」；满 24 小时沉进「最近任务」。 */
const resumeKind = computed<ResumeCause | null>(() => {
  const t = task.value;
  if (!t) return null;
  return resumeCause(status.value, events.value);
});
const resumeExpiredNow = computed(() => {
  const t = task.value;
  return !!t && isClosed.value && nowMs.value - t.updated_at >= RESUME_TTL_MS;
});
/** 虚线恢复条在抽屉里什么时候出现：handoff（预算交回 / 被叫停 / 关窗打断）、paused（v0.96 暂停态）或 failed 且失败块已收起，且还在 24h 内。 */
const resumeDropped = computed(() => !!task.value && resumeDroppedIds.value.has(task.value.id));
watch(
  () => [task.value?.id, status.value] as const,
  ([id]) => { if (id && !isClosed.value) unmarkResumeDropped(id); },
);
/** 这一轮是不是从「最近任务 / 命令面板」翻出来回看的（已沉出 agent_recent 的 20 条）。 */
const archivedView = computed(() => !!task.value && !tasks.value.some((t) => t.id === task.value!.id));
const resumeBar = computed(() => {
  if (!isClosed.value || resumeDropped.value) return false;
  // 恢复窗过了：只在「最近任务」点进来回看时还给「接着做」（记录不删，从那儿仍可续上）；「此刻」不再挂它。
  if (resumeExpiredNow.value && !archivedView.value) return false;
  return status.value === "handoff" || status.value === "paused" || (status.value === "failed" && failHidden.value);
});
/** 「算了」= 放弃这条任务，恢复条消失（DESIGN §20.5）；不删记录，不写变更面板。 */
function dropResume(): void {
  const t = task.value;
  if (!t) return;
  markResumeDropped(t.id);
  say("好，这次不做 · 记录还在最近任务里");
}
/** 被叫停 / 被打断：不再显示完成牌「交给你了」，只留恢复条 + 一行说明。 */
const interrupted = computed(() => resumeKind.value !== null);
const resumeLine = computed(() => {
  const t = task.value;
  if (!t) return "";
  const total = plan.value.length || MAX_STEPS;
  const left = resumeLeftMs(t.updated_at, nowMs.value);
  const head =
    resumeKind.value === "recover"
      ? "上次关窗打断了"
      : resumeKind.value === "stop"
        ? "你叫停了"
        : status.value === "handoff"
          ? "交回给你"
          : "这一步没成";
  const n = Math.max(0, Math.floor(t.step));
  void total;
  if (left <= 0) return archivedView.value ? "恢复窗已过 · 从最近任务里还能接着做" : "恢复窗已过 · 已沉进「最近任务」";
  return head + " · 已完成 " + n + " 步，不用重来 · 还能接着做 " + resumeLeftText(left);
});

/** 停在 waiting(ask)：第三张牌（DESIGN §25）。抽屉一次列全，与卡片同源。 */
const waitingAsk = computed(() => waiting.value && task.value?.waiting_kind === "ask");
const askState = computed(() => askFor(task.value));
const askingOpen = computed(() => waitingAsk.value && !!askState.value && !askState.value.later);
const askLaterState = computed(() => waitingAsk.value && !!askState.value && askState.value.later);
const askCur = computed(() => (askState.value ? currentQuestion(askState.value) : null));
const askNext = computed(() => (askState.value ? nextUnanswered(askState.value, askCur.value) : null));
const askNum = computed(() => {
  const st = askState.value;
  if (!st) return 0;
  const q = currentQuestion(st);
  return q ? questionNum(st, q) : st.questions.length;
});
const askLeft = computed(() => (askState.value ? unansweredNum(askState.value) : 0));

function askPick(qid: string, label: string): void {
  if (askState.value) pick(askState.value, qid, label);
}
function askDoneMulti(): void {
  if (askState.value) doneMulti(askState.value);
}
function askGuessAll(): void {
  if (askState.value) guessAll(askState.value);
}
function askSubmitNow(): void {
  if (askState.value) void submitAsk(askState.value);
}
function askLaterNow(): void {
  if (askState.value) void laterAsk(askState.value);
}
function askReopenNow(): void {
  if (askState.value) reopenAsk(askState.value);
}
async function askDropNow(): Promise<void> {
  const t = task.value;
  if (!t) return;
  try {
    await invoke("agent_stop", { id: t.id });
    say("好，这次不做");
    await openTask(t.id);
  } catch (e) {
    err.value = String(e);
  }
}

const MAX_STEPS = 12;

const isClosed = computed(
  () => status.value === "done" || status.value === "handoff" || status.value === "failed" || status.value === "paused",
);

const plan = computed<string[]>(() => {
  const raw = task.value?.plan_json;
  if (!raw) return [];
  try {
    const v = JSON.parse(raw);
    const steps = Array.isArray(v) ? v : v?.steps;
    return Array.isArray(steps) ? steps.map((s: unknown) => String(s)) : [];
  } catch {
    return [];
  }
});

/** 计划每一步的状态。
 *
 *  step 是「已经用掉的工具调用数」，计划的步数通常更少（一个计划步可能调两次工具），
 *  所以按比例换算出游标：走到哪儿就标到哪儿，不假装一一对应。
 *  宁可少标一个「已完成」，也不要让第 1 步在跑时第 3 步已经打勾。 */
type StepState = "done" | "run" | "todo" | "hand" | "hold";
function stepState(i: number): StepState {
  const n = plan.value.length;
  if (!n) return "todo";
  // step 是「已经用掉的工具调用数」，其中第一次是 plan.update 自己（写计划不算干活），
  // 所以游标要减一：plan.update 之后第 1 步才刚开始。
  const cur = Math.min(n, Math.max(0, (task.value?.step ?? 0) - 1));
  // 交回给你（§24.6）：做完的照旧打勾，没做完的转琥珀空心——它不是「完成」，
  // 也不是「还在跑」，而是「从这儿接得上」。三态互斥，靠点的形状就能分辨。
  // 停下的两种（交回去 / 卡住）走同一套：做过的打勾，没做到的挂空——它们都能接着做，
  // 标成 done 会让人以为这一轮把计划走完了。
  if (status.value === "handoff" || status.value === "failed" || status.value === "paused") return i < cur ? "done" : "hand";
  if (isClosed.value) return "done";
  if (i < cur) return "done";
  // 停在提问上（§25）：当前步挂空圈——不是「在跑」，也不是「做完了」。
  if (i === cur && waitingAsk.value) return "hold";
  if (i === cur && (running.value || waiting.value)) return "run";
  return "todo";
}

const approval = computed<AgentEvent | null>(() => {
  const list = events.value.filter((e) => e.kind === "approval");
  return list.length ? list[list.length - 1] : null;
});

function payloadOf(e: AgentEvent | null): any {
  if (!e?.payload_json) return {};
  try {
    return JSON.parse(e.payload_json);
  } catch {
    return {};
  }
}

const ask = computed(() => {
  const p = payloadOf(approval.value);
  return {
    callId: p.call_id ?? "",
    impact: p.impact ?? "",
    tool: approval.value?.tool ?? "",
    irreversible: p.irreversible === true,
    confirm: p.confirm ? String(p.confirm) : "",
    rule: p.rule ? String(p.rule) : "",
    dry: fmtDry(p.dry, approval.value?.tool ?? ""),
  };
});

/** 打字确认（TOOLS §4）：不可逆操作要亲手把确认词敲进来，按钮才亮。 */
const confirmInput = ref("");
const confirmOk = computed(
  () => !ask.value.confirm || confirmInput.value.trim() === ask.value.confirm,
);

/** 收尾那句话（result 事件）。完成块与时间线读的是同一份，不另算。 */
const resultText = computed(() => {
  const r = events.value.filter((e) => e.kind === "result");
  return r.length ? r[r.length - 1].summary : "";
});

/** 会改到东西的工具（与卡片同一口径，§24.2）。 */
const WRITE_TOOLS = ["todo.create", "todo.update", "note.create", "note.append", "app.launch", "memory.save", "memory.edit", "file.move", "clipboard.pin", "reminder.create", "skill.run"];

type DRow = { tool: string; text: string; meta: string; skip?: boolean; hand?: boolean; assume?: boolean };

function codeOf(e: AgentEvent): string {
  const code = String(payloadOf(e).result?.error?.code ?? "").trim();
  return code || "没成";
}

/** 同一工具只留最后一次；kind==='error' 的那次才算「没成」。 */
function dedupe(pick: (e: AgentEvent) => boolean): DRow[] {
  const last = new Map<string, AgentEvent>();
  for (const e of events.value) {
    if (e.tool && pick(e)) last.set(e.tool, e);
  }
  return [...last.values()]
    .sort((a, b) => a.id - b.id)
    .map((e) => ({
      tool: e.tool as string,
      text: e.summary,
      meta: e.kind === "error" ? codeOf(e) : "",
      skip: e.kind === "error",
    }));
}

const writeRows = computed<DRow[]>(() => dedupe((e) => WRITE_TOOLS.includes(e.tool as string)));
const readRows = computed<DRow[]>(() =>
  dedupe(
    (e) =>
      e.tool !== "plan.update" &&
      e.kind !== "approval" &&
      e.kind !== "approval.granted" &&
      e.kind !== "approval.skipped" &&
      e.kind !== "answered" &&
      e.kind !== "task.answered" &&
      e.kind !== "guessed" &&
      e.kind !== "assumed",
  ),
);

/** 按假设做的那些题（DESIGN §25.4）：完成块上多一行琥珀。 */
const assumeRows = computed<DRow[]>(() =>
  events.value
    .filter((e) => e.kind === "guessed" || e.kind === "assumed")
    .map((e) => ({ tool: "assume", text: e.summary, meta: "按假设", assume: true })),
);

/** 计划还剩哪几步。交回给你时，它们是「从这儿接得上」的入口。 */
const leftSteps = computed<string[]>(() => {
  if (!plan.value.length) return [];
  const cur = Math.min(plan.value.length, Math.max(0, (task.value?.step ?? 1) - 1));
  return plan.value.slice(cur);
});

const doneKind = computed<"ok" | "part" | "hand">(() => {
  if (status.value === "handoff") return "hand";
  return writeRows.value.some((r) => r.skip) ? "part" : "ok";
});

/** 抽屉里的完成块（§24.5）：标题不复用任务名——任务名在上面那块里已经有了。
 *  这里说的是「状态」：做完了 / 有 1 条没成 / 这些没做完，交回你手里。 */
const done = computed(() => {
  if (status.value !== "done" && status.value !== "handoff") return null;
  if (interrupted.value) return null;
  // v0.75：恢复窗过了的「此刻」不再挂完成块；从「最近任务」翻出来回看的照常给。
  if (resumeExpiredNow.value && !archivedView.value) return null;
  const okRows = writeRows.value.filter((r) => !r.skip);
  const badRows = writeRows.value.filter((r) => r.skip);
  let rows: DRow[] = [];
  if (doneKind.value === "hand") {
    rows = [
      ...okRows,
      ...leftSteps.value.map((s) => ({ tool: "", text: s, meta: "交给你", hand: true })),
    ];
    if (!rows.length) rows = readRows.value;
  } else if (doneKind.value === "part") {
    rows = [...okRows, ...badRows];
  } else {
    rows = okRows.length ? okRows : readRows.value;
  }
  rows = [...rows, ...assumeRows.value];
  const okN = rows.filter((r) => !r.skip && !r.hand && !r.assume).length;
  return {
    kind: doneKind.value,
    title:
      doneKind.value === "hand"
        ? "这些没做完，交回你手里"
        : doneKind.value === "part"
          ? "做完了 · 有 1 条没成"
          : "做完了",
    counts:
      doneKind.value === "hand"
        ? `剩 ${leftSteps.value.length || rows.length} 步`
        : `${okN} / ${rows.length} 步`,
    summary: resultText.value,
    rows: rows.slice(-4),
    /* 第一个动作三档各一个（§24.3）：重来 / 补上没成的那步 / 看计划。 */
    acts: [
      doneKind.value === "ok" ? "再来一次" : doneKind.value === "part" ? "补上这步" : "看完整计划",
      doneKind.value === "hand" ? "我自己来" : "还差一点",
    ] as string[],
  };
});

/** 「正在处理」那一块在任务收尾后说的话（§24.6）：同一屏两处说法不能打架。
 *  段落不复述结果——结果就在下面那张牌里，两段一模一样的话挨着放只是噪声。
 *  这里说「停在哪儿」，牌里说「做了什么」。 */
const closedHead = computed(() => {
  const step = Math.min(task.value?.step ?? 0, MAX_STEPS);
  // 分母用计划步数（§24.6 的 3 / 3），没有计划才退回步数上限——
  // 「4 / 12」是工具调用数，放在「做完了」旁边会让人以为只干了三分之一的活。
  const total = plan.value.length || MAX_STEPS;
  // v0.75：满 24 小时就沉进「最近任务」——抽屉的「此刻」不再挂着它（头部回「没有在跑的」）；
  // 但从「最近任务」点进来回看的（archivedView）照常显示「恢复窗已过」那一块。
  if (resumeExpiredNow.value && !archivedView.value) return null;
  // v0.96：暂停态 paused 与被打断的 handoff 走同一套「停住了」头部——等你接着做 / 恢复窗已过 / 算了。
  if ((status.value === "handoff" || status.value === "paused") && interrupted.value) {
    if (resumeDropped.value) {
      const cur = Math.max(0, (task.value?.step ?? 1) - 1);
      return {
        h: "交回给你 · 不算失败",
        p: plan.value.length && cur < plan.value.length
          ? `停在「${plan.value[cur]}」之前 · 剩下的可以从那儿接着做`
          : "这次先不做 · 记录还在最近任务里",
        n: `停在 ${Math.min(step, total)} / ${total}`,
      };
    }
    if (resumeExpiredNow.value) {
      return {
        h: "停住了 · 恢复窗已过",
        p: "已沉进「最近任务」，从这儿还能接着做。",
        n: `停在 ${Math.min(step, total)} / ${total}`,
      };
    }
    return {
      h: resumeKind.value === "recover" ? "停住了 · 上次关窗打断" : "停住了 · 等你接着做",
      p: "停在这里。做过的步都留着，不用重来。",
      n: `停在 ${Math.min(step, total)} / ${total}`,
    };
  }
  if (status.value === "handoff") {
    const cur = Math.max(0, (task.value?.step ?? 1) - 1);
    return {
      h: "交回给你 · 不算失败",
      p: plan.value.length && cur < plan.value.length
        ? `停在「${plan.value[cur]}」之前 · 剩下的可以从那儿接着做`
        : "预算用完了 · 剩下的可以从上面任一步接着做",
      n: `停在 ${Math.min(step, total)} / ${total}`,
    };
  }
  if (status.value === "done") {
    const bad = writeRows.value.filter((r) => r.skip).length;
    return {
      h: bad ? `做完了 · 有 ${bad} 条没成` : "做完了 · 1 个任务",
      p: bad ? "没成的那条留在下面这张牌里，任务已经结束，它不会自己重试。" : "记录在变更与时间线里。",
      n: bad ? `${Math.min(step, total)} / ${total}` : `${total} / ${total}`,
    };
  }
  // 卡住了（§20.6）：它也是「结束了」，只是不好。头部说清停在哪儿，
  // 细节交给上面的 .ag-fail——同一屏两处说法要能对上，不能一处说「1 个任务」。
  if (status.value === "failed") {
    return {
      h: "卡住了 · 1 个任务",
      p: "停在半路。做过的几步都留着，接着做不用重来。",
      n: `停在 ${Math.min(step, total)} / ${total}`,
    };
  }
  return null;
});

/** 卡住时抽屉顶上那一块（§20.6）。与卡片同一份文案表，字号大一号。 */
/** v0.76：最后一条 failure 事件的时刻——用来判断人是不是在这次停了之后去改过模型配置。 */
const lastFailAt = computed<number | null>(() => {
  for (let i = events.value.length - 1; i >= 0; i--) if (events.value[i].kind === "failure") return events.value[i].created_at ?? null;
  return null;
});
const fail = computed(() => {
  if (status.value !== "failed" || (resumeExpiredNow.value && !archivedView.value)) return null;
  const t = task.value;
  const total = plan.value.length || MAX_STEPS;
  return failViewAfter(t?.error ?? "", {
    steps: t?.step ?? 0,
    total,
    raw: resultText.value,
  }, { sameStreak: failStreak(events.value, t?.error ?? ""), modelFixed: modelFixedSince(modelBumpedAt.value, lastFailAt.value) });
});

const failHidden = ref(false);
/** v0.76 失败三步收口：失败块里「还留着什么」（与卡片同一份纯函数），与续做回执。 */
const kept = computed(() => keepInfo(events.value, task.value?.step ?? 0, task.value?.error ?? ""));
const impact = computed(() => failImpact(kept.value, plan.value.length || MAX_STEPS));
const resumeBack = computed(() => resumeEcho(events.value));
/** 同卡片：事件流里多了一条 failure（又停了一次）就让失败块重新露面，哪怕这一停快到没看见 planning。 */
const failCount = computed(() => events.value.filter((e) => e.kind === "failure").length);
watch(
  () => [task.value?.id, status.value, failCount.value] as const,
  ([id, st, n], old) => {
    if (!old || old[0] !== id || st === "planning" || st === "acting" || (old && n > old[2])) failHidden.value = false;
  },
);

/** v0.93：抽屉失败块的回滚入口（PRODUCT §13.3）。与卡片同一份纯函数、同一张变更表、同一个整组撤销命令。 */
const failWritesNow = ref<FailWrites>({ undoable: 0, total: 0, undone: 0, ids: [] });
const undoBusy = ref(false);
async function loadFailWrites(): Promise<void> {
  const id = task.value?.id;
  if (!id) { failWritesNow.value = { undoable: 0, total: 0, undone: 0, ids: [] }; return; }
  try {
    const rows = await invoke<ChangeRowLike[]>("change_list", { filter: "all", limit: 400 });
    if (task.value?.id === id) failWritesNow.value = failWrites(rows, id);
  } catch {
    failWritesNow.value = { undoable: 0, total: 0, undone: 0, ids: [] };
  }
}
watch(() => [fail.value?.code ?? "", task.value?.id ?? 0, failHidden.value] as const, ([code, id, hidden]) => {
  if (code && id && !hidden) void loadFailWrites();
  else failWritesNow.value = { undoable: 0, total: 0, undone: 0, ids: [] };
});
async function undoFailWrites(): Promise<void> {
  const t = task.value;
  if (!t || undoBusy.value || failWritesNow.value.undoable <= 0) return;
  undoBusy.value = true;
  try {
    const n = await invoke<number>("change_undo_task", { task_id: t.id });
    await loadFailWrites();
    await openTask(t.id);
    say(failUndoToast(n, failWritesNow.value.undoable));
  } catch (e) {
    say("撤回失败：" + String(e).replace(/^Error: /, ""));
  } finally {
    undoBusy.value = false;
  }
}

async function actFail(key: string): Promise<void> {
  const t = task.value;
  if (!t) return;
  if (key === "settings") {
    askSettings("agent");
    emit("close");
    return;
  }
  if (key === "drop" || key === "later") {
    failHidden.value = true;
    say("好，先不弄了 · 记录还在时间线里");
    return;
  }
  try {
    if (key === "retry_alt") {
      const note = draft.value.trim();
      await invoke("agent_resume_alt", { id: t.id, note: note || undefined });
      draft.value = "";
      failHidden.value = true;
      say("换个做法 · 前面 " + t.step + " 步不用重来" + (note ? " · 带上你这句话" : ""));
      await openTask(t.id);
      return;
    }
    await invoke("agent_resume", { id: t.id });
    failHidden.value = true;
    say(retryNote(t.step));
    await openTask(t.id);
  } catch (e) {
    err.value = String(e);
  }
}

/** v0.96：抽屉输入框的 Ctrl/⌘+Enter 走「换个做法」（Keymap 里那条）。没有任务在手时退回普通发送。 */
async function composeAlt(): Promise<void> {
  if (!task.value) {
    await send();
    return;
  }
  await altPath();
}

/** 「换个做法」（v0.70）：不重跑已完成的步，换一条路再试。输入框里正好有草稿时一并带给 Agent。
 *  Ctrl/⌘+Enter 走这里（Keymap 里那条「换个做法」）；只在任务真的停住时可用。 */
async function altPath(): Promise<void> {
  const t = task.value;
  if (!t) return;
  if (t.status !== "failed" && t.status !== "handoff" && t.status !== "paused") {
    say(t.status === "done" ? "这一轮已经做完了，不用换做法" : "这一轮还在跑，等它停下再换做法");
    return;
  }
  const note = draft.value.trim();
  try {
    await invoke("agent_resume_alt", { id: t.id, note: note || undefined });
    draft.value = "";
    failHidden.value = true;
    say("换个做法 · 前面 " + t.step + " 步不用重来" + (note ? " · 带上你这句话" : ""));
    await openTask(t.id);
  } catch (e) {
    err.value = String(e);
  }
}

/** 「接着做」：交回给你 / 卡住时的那个主按钮（§20.5）。 */
async function resume(): Promise<void> {
  const t = task.value;
  if (!t) return;
  try {
    await invoke("agent_resume", { id: t.id });
    say(retryNote(t.step));
    await openTask(t.id);
  } catch (e) {
    err.value = String(e);
  }
}

/** 时间线：全部事件，router 也留着——它标着这一轮什么时候开始。
 *  result 是收尾发言，也留在这里，因为抽屉的职责就是「一字不差地全给」。 */
const timeline = computed(() => events.value);
/** v0.71 时间线行（DESIGN §20.4）：同因连败从第二次起合并成一行（写「第 N 次失败 · 已停」），
 *  「前面 N 次」可点开看每次的时间与原文。普通事件各自成行，原样保留。 */
const failLines = computed(() => foldFailLines(timeline.value));
const openMerged = ref<number | null>(null);
function toggleMerged(id: number): void {
  openMerged.value = openMerged.value === id ? null : id;
}
function lineHint(l: FailLine): string {
  return l.hint;
}
/** 这一行在时间线上说什么：失败串合并行写「第 N 次失败 · 已停」+ 人话标题；单次失败/工具错误写原文；其它行原样。 */
function lineTitle(l: FailLine): string {
  const e = l.event;
  if (e.kind === "failure") {
    const badge = failBadge(l);
    return badge ? badge + " · " + (l.title || e.summary) : e.summary;
  }
  // v0.78（AGENT §14.4）：同一工具连续两次同 code 的工具错误并成一行，标题前加「第 N 次失败 · 已停」。
  if (e.kind === "error") {
    const badge = failBadge(l);
    return badge ? badge + " · " + (l.title || e.summary || "") : (e.summary ?? "");
  }
  return e.summary ?? "";
}
/** 失败行的第二行（§20.4 示例里的「15s 未返回 · 已保留 2 条结果」那一行）：失败原因原文（原文太长就截短）。 */
function lineWhy(l: FailLine): string {
  const e = l.event;
  if (e.kind === "failure") return l.why && l.why !== e.summary ? l.why : "";
  // v0.78：工具错误的失败原因原文；已经拿到的部分结果（partial）接在后面变成「已保留 N 条结果」。
  if (e.kind === "error") return [l.why, l.kept].filter(Boolean).join(" · ");
  return "";
}
/** v0.78（TOOLS §16.1）：工具自己声明的 retryable → 时间线上的短标签。旧事件没有声明就不显示，不猜。 */
function lineRetry(l: FailLine): string {
  return l.event.kind === "error" ? retryLabel(l.retryable) : "";
}

/** 本轮用过的工具（去重）。工具那一段用它回答「它到底动了什么」。 */
const usedTools = computed(() => {
  const set = new Set<string>();
  // v0.74：回来块的「处理结果」行（approval.granted / approval.skipped / task.answered）不是一次新的工具调用，
  // 不计进「本轮用过」。旧的 answered / approval 行照旧不计（它们也带 tool 名）。
  const RECEIPT = ["approval", "answered", "approval.granted", "approval.skipped", "task.answered"];
  for (const e of events.value) if (e.tool && !RECEIPT.includes(e.kind)) set.add(e.tool);
  return [...set];
});

/** v0.77：首屏布局里被关掉的模块 → 它们的工具组不发（与 Rust agent.rs 同一张归属表）。 */
const offMods = ref<Set<ModuleId>>(new Set());
const offCount = computed(() => TOOLS.filter((t) => toolOff(t.name, offMods.value)).length);
const offLabels = computed(() => [...offMods.value].map((m) => MODULE_LABEL[m]).join("、"));

const groups = computed(() =>
  TOOL_GROUPS.map((g) => {
    const list = TOOLS.filter((t) => t.group === g.key);
    const off = list.filter((t) => toolOff(t.name, offMods.value)).length;
    return { ...g, total: list.length, live: list.filter((t) => t.live && !toolOff(t.name, offMods.value)).length, off };
  }).filter((g) => g.total > 0),
);

const liveCount = computed(() => TOOLS.filter((t) => t.live && !toolOff(t.name, offMods.value)).length);

/** 技能：抽屉里只给一句「有几个、跑没跑过」，点进去才是面板。
 *  工具是「有哪几只手」，技能是「几只手怎么配合」——分开两行说。 */
const skills = ref<SkillItem[]>([]);
const skillOn = computed(() => skills.value.filter((s) => s.enabled).length);
const skillRun = computed(() => skills.value.filter((s) => s.recent.length > 0).length);

async function loadSkills(): Promise<void> {
  try {
    skills.value = await invoke<SkillItem[]>("skill_list");
  } catch {
    skills.value = [];
  }
}

/** 还站着的变更处数。抽屉里要能一眼看到「它这一轮写了三处」，
 *  点进去才看细节——所以这里只取一个数。 */
const pending = ref(0);
async function readPending(): Promise<void> {
  try {
    pending.value = await invoke<number>("change_pending");
  } catch {
    pending.value = 0;
  }
}

/** 抽屉里只露核心层的前 6 条：归档靠检索，候选还没转正，
 *  把它们混进这一列会让「它现在记得什么」变得不准确（DESIGN §17.2）。 */
const coreMems = computed(() => memories.value.filter((m) => m.layer === "core"));
const candCount = computed(() => memories.value.filter((m) => m.layer === "cand").length);
const memShown = computed(() => coreMems.value.slice(0, 6));
const memMore = computed(() => Math.max(0, coreMems.value.length - memShown.value.length));

/** 固定日程（AGENT §15.2）：晨间与日终不占打扰预算，是「每天就是要有」的两条。
 *  名字写死在这里，时间从后端读——时间在设置里能改，写死就会说谎。 */
interface SchedInfo {
  key: string;
  at: string;
  enabled: boolean;
  fired_today: boolean;
  next_at: number;
  today: boolean;
}
const sched = ref<SchedInfo[]>([]);

const RITUAL_NAME: Record<string, string> = {
  morning: "晨间简报",
  evening: "日终复盘",
};

/** 会前准备也常被问到「现在开没开」，一并列出来但标成占预算。 */
const extra = [{ key: "meeting", time: "会前 15′", name: "提前备材料" }];

async function toggleSched(t: SchedInfo): Promise<void> {
  setTrigger(t.key, !t.enabled);
  t.enabled = !t.enabled;
  // 先落盘再问后端：库里的开关没写进去之前，sched_info 回来的还是旧值，
  // 界面就会慢一拍（点「关」还显示「开」）。
  await flushPrefs();
  await loadSched();
}

async function loadSched(): Promise<void> {
  try {
    sched.value = await invoke<SchedInfo[]>("sched_info");
  } catch {
    /* 旧版后端没有这条命令时不出这一段 */
  }
}

/** 「今天 18:30」/「明天 08:30」——比裸时间有用：看得出离现在多远。 */
function nextLabel(s: SchedInfo): string {
  if (!s.enabled) return "已关";
  if (s.fired_today) return "今天已跑";
  return s.today ? `今天 ${s.at}` : `明天 ${s.at}`;
}

const AUTO: { k: Autonomy; label: string }[] = [
  { k: "observe", label: "观察" },
  { k: "assist", label: "协助" },
  { k: "auto", label: "主动" },
];

function clock(ms: number): string {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

function dayLabel(ms: number): string {
  const d = new Date(ms);
  const today = new Date();
  if (d.toDateString() === today.toDateString()) return "今天";
  const y = new Date(today.getTime() - 86_400_000);
  if (d.toDateString() === y.toDateString()) return "昨天";
  return `${d.getMonth() + 1}-${String(d.getDate()).padStart(2, "0")}`;
}

const STATUS_LABEL: Record<string, string> = {
  planning: "规划中",
  acting: "进行中",
  waiting: "等你确认",
  done: "做完了",
  handoff: "交给你了",
  failed: "卡住了",
  paused: "停住了",
};
/** 列表里的状态标签：waiting 要分「等你确认」和「等你回答」（§25）。 */
function statusLabel(t: AgentTask): string {
  if (t.status === "waiting" && t.waiting_kind === "ask") return "等你回答";
  return STATUS_LABEL[t.status] ?? t.status;
}

const askHead = computed(() =>
  askLaterState.value ? "停住了 · 等你回来答" : "停止推进 · 等你回答",
);
const ASK_P_ASKING = "它没有在猜，也没有在跑——同一个目标有两种理解会走向不同的工具调用，先问一句比做错重来便宜。";
const ASK_P_LATER = "问题还在，答案还没给。它不会自己往下猜，也不会占着前台——你回来点「接着做」就继续。";
const askStop = computed(() => {
  const st = askState.value;
  if (!st) return "";
  return `停在 ${askNum.value} / ${st.questions.length} 题`;
});

async function loadTasks(): Promise<void> {
  try {
    tasks.value = await invoke<AgentTask[]>("agent_recent", { limit: 20 });
  } catch (e) {
    err.value = String(e);
  }
}

async function openTask(id: number): Promise<void> {
  try {
    detail.value = await invoke<AgentDetail>("agent_detail", { id });
    kidOpen.value = null;
    kidEvents.value = [];
    err.value = "";
  } catch (e) {
    err.value = String(e);
  }
}

/** 队列（DESIGN §23.3）：抽屉里才摊开「1 在跑 · 3 等着 · 上限 3」。
 *  卡片只回答「有几个在等」，这里回答「都是些什么、还要多久」。 */
const queue = ref<QueueState | null>(null);
const qItems = computed(() => (queue.value?.items ?? []).filter((i) => i.state === "waiting"));
const qHeld = computed(() => (queue.value?.items ?? []).filter((i) => i.state === "held"));
/** 前台是不是占着。queue_state.running 已经把「停下等你点头」算进去了。 */
const qRunning = computed(() => queue.value?.running ?? false);
const qLimit = computed(() => queue.value?.limit ?? 3);
const qFull = computed(() => qItems.value.length >= qLimit.value);

async function loadQueue(): Promise<void> {
  try {
    queue.value = await invoke<QueueState>("queue_state");
  } catch {
    queue.value = null;
  }
}

/** 队首那一件（还没开始的）。完成块的倒计时行只说这一件（§24.4）。 */
const qHead = computed<QueueItem | null>(() => qItems.value[0] ?? null);

/** 倒计时：后端在收尾后留了 3 秒让牌站住（agent.rs 的 sleep 2400ms + 收尾写库），
 *  这里按任务更新时间倒数。到 0 就把牌收起来，队首的进度条在同一位置接手。 */
const nextIn = ref(0);
let nextTimer = 0;
function tickNext(): void {
  nowMs.value = Date.now();
  const t = task.value;
  if (!t || !qHead.value) {
    nextIn.value = 0;
    return;
  }
  nextIn.value = Math.max(0, 3 - Math.floor((Date.now() - t.updated_at) / 1000));
}

/** 序号从 2 开始（1 是上面「正在处理」那一块），前台空闲时第一项就是 1。
 *  不让用户看到跳号（§23.3）。 */
function qPos(i: number): number {
  return i + (qRunning.value ? 2 : 1);
}

/** 估时：一轮大概 2 分钟，按位次粗估。
 *  这不是从历史耗时算出来的精确值——所以文案写「约」，而不是「预计 2 分 30 秒」。 */
function qEta(i: number): string {
  return "约 " + (i + 1) * 2 + " 分";
}

async function qCancel(it: QueueItem): Promise<void> {
  try {
    await invoke("queue_cancel", { id: it.id });
    say("已取消排队：" + it.goal);
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

async function qJump(it: QueueItem): Promise<void> {
  try {
    const moved = await invoke<boolean>("queue_jump", { id: it.id });
    say(moved ? "插队：" + it.goal + " · 下一个就是它" : "它已经在最前面了");
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

async function qHandle(it: QueueItem): Promise<void> {
  try {
    await invoke("queue_handle", { id: it.id });
    say("去处理「" + it.goal + "」· 它会接在队尾，不插队");
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

async function qPark(it: QueueItem): Promise<void> {
  try {
    await invoke("queue_park", { id: it.id });
    say("先放着 · 24 小时内还能接着做");
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

/** 抽屉自己也有一个 toast：排队动作的结果不写进时间线（它不是这一轮做的事）。 */
const flash = ref("");
let flashTimer = 0;
function say(msg: string): void {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}
const CLOSED = ["done", "handoff", "failed", "paused"];

/** 优先看正在跑的那轮：抽屉开着的时候人在等结果，切到别处去就等于看不见。
 *  没有在跑的才保留当前选中，否则退到最近一条。 */
async function refresh(preferNewest = false): Promise<void> {
  await loadTasks();
  void loadSkills();
  void loadQueue();
  // 从通知点「打开」进来时，人要看的是通知说的那一轮，不是默认的「没跑完那条」。
  // pendingTask 只消费一次：留着会让下次开抽屉又跳回去。
  const want = pendingTask.value;
  pendingTask.value = null;
  const busyOne = tasks.value.find((t) => !CLOSED.includes(t.status));
  const cur = detail.value?.task.id;
  // 「最近任务」面板点进来的那一轮可能已经沉出最近 20 条，不在列表里也照样打开。
  if (want) {
    if (!tasks.value.some((t) => t.id === want)) {
      try {
        const d = await invoke<AgentDetail>("agent_detail", { id: want });
        detail.value = d;
      } catch (e) {
        err.value = String(e);
      }
      return;
    }
  }
  // v0.75：抽屉关着的时候又跑完了新的一轮——再打开时别停在旧的那条上。
  // 只有「当前这条已经收尾、而且列表里已经有更新的一轮」才跟到最新；回看更早的任务（从最近任务点进来）不受影响。
  const curRow = cur ? tasks.value.find((t) => t.id === cur) : undefined;
  const newest = tasks.value[0]?.id;
  const followNewest = preferNewest && !!curRow && CLOSED.includes(curRow.status) && !!newest && newest !== curRow.id && newest > curRow.id;
  const next =
    want && tasks.value.some((t) => t.id === want)
      ? want
      : busyOne?.id ?? (cur && curRow && !followNewest ? cur : tasks.value[0]?.id);
  if (next) await openTask(next);
  else detail.value = null;
}

async function loadMemories(): Promise<void> {
  try {
    memories.value = await invoke<MemoryItem[]>("memory_list");
  } catch {
    /* 记忆表还没建（老库）时安静跳过 */
  }
}

/** 完成块的两个动作。第一个三档各不同（§24.3）：
 *  重来一轮 / 补上没成的那步 / 看计划（就在上面，不搬家）。 */
async function doneAct(i: number): Promise<void> {
  const d = done.value;
  if (!d) return;
  const focus = () =>
    document.querySelector<HTMLInputElement>(".drawer .compose input")?.focus();
  if (i === 0) {
    if (d.kind === "ok") {
      const g = task.value?.goal ?? "";
      if (g) {
        draft.value = g;
        await send();
        say("再来一轮 · 同一个目标");
      }
      return;
    }
    if (d.kind === "hand") {
      say("计划就在上面 · 点任一步可以自己接手");
      return;
    }
    focus();
    say("接着说补哪条就行 · 前面几步不用重来");
    return;
  }
  if (d.kind === "hand") {
    emit("close");
    say("接到你手里了 · 从上面任一步接着做");
    return;
  }
  focus();
  say("继续说 · 这轮的结论我留着");
}

/** 「先停」：把队首那件降级成 held（§23 的降级块），它就留在队列里等你自己动手。
 *  与 qPark 的区别只在文案——这一句是从完成牌上点的，说的是「先不接着跑」。 */
async function holdNext(): Promise<void> {
  const it = qHead.value;
  if (!it) return;
  try {
    await invoke("queue_park", { id: it.id });
    say("先不接着跑 · 它留在队列里，随时可以开始");
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

async function send(): Promise<void> {
  const g = draft.value.trim();
  if (!g || running.value) return;
  sending.value = true;
  err.value = "";
  try {
    const out = await invoke<SubmitOut>("agent_start", { goal: g, trigger: "manual" });
    draft.value = "";
    await loadTasks();
    await loadQueue();
    // 排队了就没有「这一轮」可看——抽屉该停在队列上，而不是跳去某条旧任务。
    if (out.task) await openTask(out.task.id);
    else say(out.message);
  } catch (e) {
    err.value = String(e);
  } finally {
    sending.value = false;
  }
}

async function decide(action: "allow" | "always" | "forever" | "skip"): Promise<void> {
  const id = task.value?.id;
  if (!id) return;
  try {
    await invoke("agent_approve", {
      id,
      call_id: ask.value.callId,
      action,
      confirm_text: ask.value.confirm ? confirmInput.value.trim() : undefined,
    });
    await openTask(id);
    await loadTasks();
    // v0.74：审批被处理掉 → 回来块里从「要你」移到「做完」头部（若是从回来块点进来的，顺手回到回来块）。
    awayResolved(id);
  } catch (e) {
    err.value = String(e);
  }
}

async function stop(): Promise<void> {
  const id = task.value?.id;
  if (!id) return;
  try {
    await invoke("agent_stop", { id });
    await openTask(id);
    await loadTasks();
  } catch (e) {
    err.value = String(e);
  }
}

/** v0.72 等待中的两个动作：再等等（把截止时刻往后延 15 秒，最多等到开始后 60 秒）与 中断（停止，交回给你）。 */
async function actWait(key: string): Promise<void> {
  const t = task.value;
  if (!t) return;
  nowMs.value = Date.now();
  if (key === "cancel") {
    await stop();
    return;
  }
  try {
    const left = await invoke<number>("agent_wait_more", { id: t.id });
    if (left > 0) say("继续等 · 还能等 " + Math.max(1, Math.round(left / 1000)) + " 秒");
    else say("已经等到上限了——回话就来，或者点「中断」");
    tickNext();
  } catch (e) {
    err.value = String(e);
  }
}

function setAuto(a: Autonomy): void {
  setPref("autonomy", a);
}

/** v0.77：空态里的文字链动作——把光标放回底部输入框（不是直接发，让用户先改一句）。 */
function focusCompose(): void {
  const el = document.querySelector<HTMLInputElement>(".drawer .compose input");
  if (!el) return;
  el.focus();
  say("光标已经在输入框里了 · 写一句就发");
}

/** v0.77：记忆空态的「去补三条」——重开首次引导并直接落到第 3 步。 */
function fillMemory(): void {
  emit("close");
  askFirstRun(2);
}

let off: (() => void) | null = null;

onMounted(async () => {
  await refresh();
  await loadMemories();
  void readPending();
  offMods.value = await loadHiddenModules();
  void loadSched();
  tickNext();
  nextTimer = window.setInterval(tickNext, 500);
  off = await onChange("agent", () => {
    void refresh();
    void loadMemories();
    void readPending();
    tickNext();
    if (fail.value && !failHidden.value) void loadFailWrites();
  });
});

onUnmounted(() => {
  if (off) off();
  clearInterval(nextTimer);
  clearTimeout(flashTimer);
});

// 打开时才刷新：抽屉常年挂在树上（要那 240ms 的滑入），
// 但没人看的时候不该每来一条事件就重建一遍时间线。
watch(
  () => props.open,
  (v) => {
    if (v) {
      void refresh(true);
      void loadMemories();
      void readPending();
      void loadSched();
      void loadHiddenModules().then((s) => (offMods.value = s));
    }
  },
);

function onKey(e: KeyboardEvent): void {
  if (!props.open) return;
  if (e.key !== "Escape") return;
  // 从抽屉里点开了记忆/变更面板时，Esc 先关那一层（见 bus.ts 的 openLayer）。
  if (!isTopLayer("drawer")) return;
  e.stopPropagation();
  emit("close");
}

/** 挡下一行被点开（TOOLS §22.3）：看 ≠ 处理，只投一条记忆候选，不动通知与任务。 */
async function heldRow(id: number): Promise<void> {
  try {
    await invoke("away_held_seen", { id });
    say("记下了 · 这一条没丢，也没动");
  } catch (e) {
    say(String(e));
  }
}
/** v0.74：点「要你」的一行——先把回来块让位给那一轮任务（审批牌 / 提问牌），
 *  处理完（decide 成功或 submitAsk）它自己从要你移到做完头部；没处理就点「回到回来块」。 */
async function openAwayTask(id: number): Promise<void> {
  awayPeek.value = true;
  await openTask(id);
}
onMounted(() => window.addEventListener("keydown", onKey, true));
onUnmounted(() => window.removeEventListener("keydown", onKey, true));

// 打开/关闭时进出叠放栈：抽屉先开，后开的记忆面板会盖在它上面。
watch(
  () => props.open,
  (v) => (v ? openLayer("drawer") : closeLayer("drawer")),
  { immediate: true },
);
</script>

<template>
  <div class="scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="drawer" :class="{ on: props.open }" aria-label="Helm Agent">
    <header class="head">
      <span class="orb" :class="{ live: running }" />
      <div class="who">
        <b>Helm Agent</b>
        <span>PERSONAL AGENT · LOCAL RUNTIME</span>
      </div>
      <button class="x" title="关闭 Esc" @click="emit('close')">
        <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.5" />
        </svg>
      </button>
    </header>

    <div class="auto">
      <span>自主程度</span>
      <div class="seg">
        <button v-for="a in AUTO" :key="a.k" :class="{ on: prefs.autonomy === a.k }" @click="setAuto(a.k)">
          {{ a.label }}
        </button>
      </div>
    </div>

    <div class="body" :class="{ away: awayOpen && !awayPeek }">
      <!-- ---------------- 正在处理 ----------------
           收尾之后这块不能还写着「1 个任务 · 2 / 3」——同一屏里两处说法会对不上（DESIGN §24.6）。
           所以它有三态：在跑 / 收尾了（用 closedHead 的文案）/ 什么都没有。 -->
      <section>
        <div class="h">
          <h4>正在处理</h4>
          <span v-if="closedHead">{{ closedHead.h }}</span>
          <span v-else-if="waitingAsk">{{ askHead }}</span>
          <span v-else-if="stream.active" class="lv-head" data-live-head>{{ stream.short }}</span>
          <span v-else-if="isWaitingRun">等待中 · 已等 {{ wait?.secs ?? 0 }}s</span>
          <span v-else-if="running || waiting">{{ plan.length ? plan.length + " 步计划" : "刚起步" }}</span>
          <span v-else>没有在跑的</span>
        </div>

        <!-- 回来块（DESIGN §26.3）：卡片上那一块的完整版。三段次序固定：
             要你 → 做完 → 挡下。挡下的 why 只给第一条，避免每一行都拖一段解释。 -->
        <!-- v0.74：从「要你」点进去处理时先让位给那一轮任务；处理完（awayResolved）或点「回到回来块」再回来。 -->
        <div v-if="awayOpen && awayPeek" class="away-back" data-away-back>
          <button class="back" @click="awayPeek = false">‹ 回到回来块</button>
          <span>正在处理你要的那一件 · 要你的还剩 <b>{{ awayNeed.length }}</b> 件</span>
        </div>
        <div v-if="awayOpen && awayReport && !awayPeek" class="ag-away">
          <p class="awx-sum">
            离开 <b>{{ away?.span }}</b>（{{ away?.since_at }} 起）· 它没闲着，也没乱动。
          </p>
          <div v-if="awayNeed.length" class="awx-sec need">
            <div class="awx-h">
              要你的 <b class="n">{{ awayNeed.length }}</b> · 只有这几件等你按
            </div>
            <div v-for="n in awayNeed" :key="n.id" class="awx-row need">
              <span class="tool">{{ n.tool }}</span>
              <span>{{ n.text }}</span>
              <button @click="openAwayTask(n.id)">{{ n.label || "处理" }}</button>
            </div>
          </div>
          <div v-if="awayDone.length" class="awx-sec">
            <div class="awx-h">
              做完了 <b class="n">{{ awayDone.length }}</b> · 不用你看，记在时间线里
            </div>
            <div v-for="d in awayDone" :key="d.id" class="awx-row">
              <span class="tool">{{ d.tool }}</span>
              <span>{{ d.text }}</span>
              <time>{{ d.meta }}</time>
            </div>
          </div>
          <div v-if="awayHeld.length" class="awx-sec">
            <div class="awx-h">
              挡下了 <b class="n">{{ awayHeld.length }}</b> · 没丢，等一个更好的时点
            </div>
            <div
              v-for="h in awayHeld"
              :key="h.id"
              class="awx-row held"
              title="看过只记一笔，不会动通知和任务"
              @click="heldRow(h.id)"
            >
              <span class="tool">{{ h.tool }}</span>
              <span>{{ h.text }}</span>
              <time>{{ h.meta }}</time>
            </div>
            <div v-if="awayHeld[0]?.why" class="awx-why">↳ {{ awayHeld[0].why }}</div>
          </div>
          <div class="awx-foot">
            <button class="pri" @click="dismissAway('continue')">好，继续</button>
            <button class="ghost" @click="dismissAway('mark_all_read')">全部标已读</button>
            <span>Esc 关</span>
          </div>
        </div>

        <!-- 卡住卡（§20.6）：插在「正在处理」顶上，比卡片上宽松一点。
             它说「为什么停」；下面那块说「停在哪」。两处说的必须是同一件事。 -->
        <div v-if="fail && !failHidden" class="fail">
          <div class="f-top">
            <span class="f-dot" />
            <b>{{ fail.label }}</b>
            <code class="f-code">{{ fail.code }}</code>
          </div>
          <p>{{ fail.desc }}</p>
          <ul class="fi-keep" data-keep aria-label="还留着什么">
            <li v-for="(line, i) in impact" :key="i">{{ line }}</li>
          </ul>
          <div class="f-acts">
            <button
              v-for="a in fail.acts"
              :key="a.key"
              :class="{ ghost: !a.pri }"
              @click="actFail(a.key)"
            >{{ a.label }}</button>
          </div>
          <!-- v0.93：这一轮动过的东西可以一起撤回；撤完按钮自己消失。 -->
          <div v-if="failWritesNow.undoable > 0" class="f-undo" data-fail-undo :data-undo-count="failWritesNow.undoable">
            <span class="fu-n">{{ failUndoNote(failWritesNow) }}</span>
            <button class="fu-b" :disabled="undoBusy" data-undo-task :title="'只撤掉这一轮做过的写操作，步骤不作废，接着做不用重来'" @click="undoFailWrites">{{ undoBusy ? "正在撤回…" : failUndoLabel(failWritesNow) }}</button>
          </div>
        </div>

        <template v-if="task && (running || waiting || closedHead)">
          <div
            class="task"
            :class="{
              handed: status === 'handoff' || status === 'paused',
              stalled: status === 'failed',
              asking: waitingAsk && !askState?.later,
              askLater: askLaterState,
              waiting: isWaitingRun,
              live: stream.active,
            }"
          >
            <div class="task-top">
              <i class="dot" />
              <b>{{ task.goal }}</b>
              <span>{{ closedHead ? closedHead.n : waitingAsk ? askStop : Math.min(task.step, MAX_STEPS) + " / " + MAX_STEPS }}</span>
            </div>
            <p v-if="closedHead">{{ closedHead.p }}</p>
            <p v-else-if="waitingAsk">{{ askLaterState ? ASK_P_LATER : ASK_P_ASKING }}</p>
            <p v-else-if="waiting && approval">{{ approval.summary }}</p>
            <p v-else>{{ events.length ? events[events.length - 1].summary : "刚开始" }}</p>
            <div v-if="resumeBack && running" class="r-echo" data-echo role="status">
              <i />{{ resumeBack.text }}
            </div>
            <div class="bar" :class="{ still: !!closedHead }"><i :style="{ width: Math.min(96, Math.round(((task.step || 1) / MAX_STEPS) * 100)) + '%' }" /></div>
            <div v-if="stream.active" class="live-note" data-live role="status" aria-live="polite" :data-live-chars="stream.chars">
              <i />
              <div class="lv-t">
                <b>{{ stream.label }}</b>
                <span>{{ stream.text }}</span>
              </div>
            </div>
            <div v-if="wait" class="wait-note" data-wait role="status" aria-live="polite">
              <div class="wn-top">
                <span class="wn-code">{{ wait.code }}</span>
                <b>{{ wait.title }}</b>
                <span class="wn-secs">{{ wait.secs }}s</span>
              </div>
              <p>{{ stream.active ? stream.short + " · 它还在回来，先别点重试" : wait.desc }}</p>
              <div class="wn-acts">
                <button class="wn-more" :disabled="waitMaxed" @click="actWait('waitmore')">{{ waitMaxed ? "已到上限" : "再等等" }}</button>
                <button class="wn-stop" @click="actWait('cancel')">中断</button>
              </div>
            </div>
          </div>

          <div v-if="plan.length" class="plan">
            <div
              v-for="(s, i) in plan"
              :key="i"
              class="pstep"
              :class="{ on: stepState(i) !== 'todo', hand: stepState(i) === 'hand' }"
              @click="stepState(i) === 'hand' && say('接到你手上：' + s)"
            >
              <span class="n">{{ i + 1 }}</span>
              <span class="t">{{ s }}</span>
              <i class="s" :class="stepState(i)" />
            </div>
          </div>

          <!-- 提问块（DESIGN §25.3）：放在「正在处理」之下、队列之上，一次列全。
               与卡片同源（lib/ask.ts），答一处另一处立刻同步。 -->
          <div v-if="askingOpen && askState" class="ag-ask">
            <div class="aq-top">
              <b>{{ askState.title }}</b>
              <span>ASK · {{ askState.questions.length }} 题</span>
            </div>
            <div v-for="(q, qi) in askState.questions" :key="q.id" class="aq-q">
              <div class="aq-qt">
                <i>Q{{ qi + 1 }}</i>{{ q.question }}{{ q.multi ? "（可多选）" : "" }}
              </div>
              <div class="aq-opts">
                <button
                  v-for="(o, oi) in q.options"
                  :key="o.label"
                  class="aq-opt"
                  :class="{ on: isPicked(askState, q.id, o.label) }"
                  @click="askPick(q.id, o.label)"
                >
                  <i>{{ oi + 1 }}</i>{{ o.label }}
                </button>
              </div>
            </div>
            <div v-if="askState.why" class="aq-tip">{{ askState.why }}</div>
            <div class="aq-foot">
              <button class="pri" @click="askSubmitNow()">就这样 · 继续</button>
              <button v-if="askState.allowAssume" @click="askGuessAll()">按最可能的来</button>
              <button @click="askLaterNow()">先放着</button>
              <span v-if="askState.questions.some((q) => q.multi)"><i>多选完后点「就这样 · 继续」</i></span>
            </div>
          </div>

          <!-- 先放着的恢复条（§25）：任务停在第 n 题，回来点「接着做」直接回到这道题。 -->
          <div v-if="askLaterState && askState" class="resume ask-resume">
            <div class="rs-l">
              <b>接着做：{{ askState.goal }}</b>
              <span v-if="askLeft">等你回答第 {{ askNum }} 题 · 还剩 {{ askLeft }} 题没答</span>
              <span v-else>答案都填好了 · 点开确认一下就继续</span>
            </div>
            <div class="rs-a">
              <button @click="askReopenNow()">接着做</button>
            </div>
          </div>


          <!-- 停在半路时审批行收起来：同一时刻只该有一个「等你」。 -->
          <div v-if="waiting && approval && status !== 'failed' && !waitingAsk" class="ap">
            <div class="ap-top">
              <b>待你确认</b>
              <code v-if="ask.tool" class="chip">{{ ask.tool }}</code>
              <span v-if="ask.irreversible" class="irr">不可撤销</span>
            </div>
            <p>{{ ask.impact || approval.summary }}</p>
            <p v-if="ask.rule" class="ap-rule">因为规则 <code>{{ ask.rule }}</code></p>
            <div v-if="ask.dry" class="drybox" :class="ask.dry.ok ? 'ok' : 'bad'" data-dry :data-dry-ok="ask.dry.ok ? '1' : '0'">
              <div class="dry-h"><span>{{ ask.dry.title }}</span><code v-if="!ask.dry.ok" class="dry-code">{{ ask.dry.code }}</code></div>
              <template v-if="ask.dry.ok">
                <ul class="dry-lines"><li v-for="(l, i) in ask.dry.lines" :key="i">{{ l }}</li></ul>
                <span v-if="ask.dry.more > 0" class="dry-more">还有 {{ ask.dry.more }} 条</span>
              </template>
              <template v-else>
                <p class="dry-msg">{{ ask.dry.summary }}</p>
                <p v-if="ask.dry.hint" class="dry-hint">↳ {{ ask.dry.hint }}<span class="dry-ret">{{ ask.dry.retryable ? " · 可再试一次" : " · 换个做法" }}</span></p>
                <span class="dry-note">这是干跑的结果：照样可以点「允许」让它试一次，失败会原样记进时间线。</span>
              </template>
            </div>
            <input
              v-if="ask.confirm"
              v-model="confirmInput"
              class="ap-confirm"
              :placeholder="`删了不回来：输入「${ask.confirm}」才能继续`"
              spellcheck="false"
            />
            <div class="ap-row">
              <button class="go" :disabled="!confirmOk" @click="decide('allow')">允许</button>
              <button class="ghost" @click="decide('skip')">跳过</button>
              <button v-if="!ask.confirm" class="ghost dim" @click="decide('always')">本会话总是允许</button>
            <button v-if="!ask.confirm" class="ghost dim" title="写回设置 · 重启后也有效，可在 设置 → 权限 里删" @click="decide('forever')">始终允许</button>
            </div>
          </div>

          <button v-if="running" class="stop" @click="stop">停下这一步</button>
        </template>

        <!-- v0.77 空态（DESIGN §19.5 ⑥）：一句话 + 一行人话解释 + 文字链动作。 -->
        <div v-else class="empty-blk" data-empty="drawer-run">
          <b>还没有在跑的任务</b>
          <p>输入一句目标，或等 08:30 的晨间简报。</p>
          <button type="button" class="empty-act" @click="focusCompose">说一句</button>
        </div>
      </section>

      <!-- 恢复条（§20.5）：虚线 + lime，因为它是邀请不是错误。放在任务块外面——任务块收起后它仍是「此刻」唯一的主按钮。
           与队列条互斥、恢复条优先（§23.2）——一件停在半路的事比排队更急。 -->
      <div v-if="resumeBar && task" class="resume" data-resume>
        <div class="rs-l">
          <b>接着做：{{ task.goal }}</b>
          <span>{{ resumeLine }}</span>
        </div>
        <div class="rs-a">
          <button @click="resume()">接着做</button>
          <button class="ghost" @click="dropResume">算了</button>
        </div>
      </div>
      <!-- ---------------- 完成块（DESIGN §24.5） ----------------
           和卡片上那张牌同一份内容，但更宽：卡片是摘要，这里是全文 + 每一行都点得开。 -->
      <section v-if="done" class="done">
        <div class="dn-top">
          <span class="dn-dot" />
          <b>{{ done.title }}</b>
          <span class="dn-n">{{ done.counts }}</span>
        </div>
        <p class="dn-say">{{ done.summary }}</p>
        <div class="dn-list">
          <div
            v-for="(r, i) in done.rows"
            :key="i"
            class="dn-row"
            :class="{ skip: r.skip, hand: r.hand, assume: r.assume }"
            :title="r.assume ? '这条是按假设做的' : r.hand ? '这一步接过来自己做了' : r.skip ? '这条试过但没通' : ''"
            @click="r.hand ? say('接到你手上：' + r.text) : r.assume ? say('这条是按假设做的 · 点进去可以改') : undefined"
          >
            <code v-if="r.tool">{{ r.tool }}</code>
            <span>{{ r.text }}</span>
            <b v-if="r.meta">{{ r.meta }}</b>
          </div>
        </div>
        <div class="dn-foot">
          <button class="pri" @click="doneAct(0)">{{ done.acts[0] }}</button>
          <button @click="doneAct(1)">{{ done.acts[1] }}</button>
        </div>
        <!-- 有下一件在等：底部多一条倒计时，抽屉里比卡片多一个「先停」（§24.5）。
             卡片放不下第三个动作，抽屉放得下。 -->
        <div v-if="nextIn > 0 && qHead" class="dn-next">
          <span>接着跑：{{ qHead.goal }}</span>
          <b>{{ nextIn > 0 ? nextIn + " 秒" : "现在" }}</b>
          <button @click="holdNext">先停</button>
        </div>
      </section>

      <!-- ---------------- 队列（DESIGN §23.3） ---------------- -->
      <section v-if="qItems.length || qHeld.length">
        <div class="h">
          <h4>队列</h4>
          <span>
            <b>{{ qRunning ? 1 : 0 }}</b> 在跑 · <b>{{ qItems.length }}</b> 等着 · 上限 {{ qLimit }}
          </span>
        </div>
        <div class="qlist">
          <div v-for="(it, i) in qItems" :key="it.id" class="qrow">
            <span class="qpos">{{ qPos(i) }}</span>
            <b>{{ it.goal }}</b>
            <span class="qtag">{{ it.source }}</span>
            <span class="qeta">{{ qEta(i) }}</span>
            <span class="qact">
              <button class="jump" @click="qJump(it)">插队</button>
              <button @click="qCancel(it)">取消</button>
            </span>
          </div>
          <p v-if="qFull" class="qfull">排满了 · 第 {{ qLimit + 1 }} 个会被挡在外面，得先处理掉一个</p>
          <div v-for="it in qHeld" :key="'h' + it.id" class="qheld">
            <div class="qline">
              <span class="qpos">—</span>
              <b>{{ it.goal }}</b>
              <span class="qact always">
                <button class="pri" @click="qHandle(it)">去处理</button>
                <button @click="qPark(it)">先放着</button>
              </span>
            </div>
            <div class="qwhy">{{ it.why }}</div>
          </div>
        </div>
      </section>
      <!-- ---------------- 今天做过 ---------------- -->
      <section>
        <div class="h">
          <h4>今天做过</h4>
          <span>{{ tasks.length }} 轮</span>
          <button class="more" @click="openTasks()">最近任务 ↗</button>
        </div>
        <div v-if="tasks.length" class="runs">
          <button
            v-for="t in tasks"
            :key="t.id"
            class="run"
            :class="{ on: task?.id === t.id, bad: t.status === 'failed' }"
            @click="openTask(t.id)"
          >
            <time>{{ dayLabel(t.created_at) }} {{ clock(t.created_at) }}</time>
            <b>{{ t.goal }}</b>
            <span class="st" :class="t.status">{{ statusLabel(t) }}</span>
          </button>
        </div>
        <div v-else class="empty-blk" data-empty="drawer-runs">
          <b>还没有跑过任务</b>
          <p>说一句话，或者等 08:30 的简报。</p>
          <button type="button" class="empty-act" @click="focusCompose">说一句</button>
        </div>
      </section>

      <!-- ---------------- 子 Agent ---------------- -->
      <section v-if="children.length">
        <div class="h">
          <h4>子 Agent</h4>
          <span>{{ children.length }} 个 · 独立上下文，只回摘要</span>
        </div>
        <div class="kids">
          <div v-for="c in children" :key="c.id" class="kid-wrap">
            <button
              class="kid"
              :class="{ on: kidOpen === c.id, bad: c.status === 'failed' }"
              @click="toggleKid(c.id)"
            >
              <time>{{ clock(c.created_at) }}</time>
              <b>{{ c.goal }}</b>
              <code class="chip">{{ kidRole(c) }}</code>
              <span class="km">{{ c.step }} 步 · {{ (c.used_tokens / 1000).toFixed(1) }}k/{{ (c.budget_tokens / 1000).toFixed(0) }}k</span>
              <span class="st" :class="c.status">{{ statusLabel(c) }}</span>
            </button>
            <div v-if="kidOpen === c.id" class="kid-events">
              <p v-if="loadingKid" class="empty">正在读…</p>
              <p v-else-if="!kidEvents.length" class="empty">还没有事件。</p>
              <div v-for="l in kidLines" :key="l.event.id" class="ev" :class="[l.event.kind, { merged: l.count >= 2 }]" :data-ev-id="l.event.id" :data-ev-kind="l.event.kind" :data-ev-count="l.count || undefined">
                <time>{{ clock(l.event.created_at) }}</time>
                <div>
                  <b>{{ lineTitle(l) }}</b>
                  <code v-if="l.event.tool" class="chip" :class="{ err: l.event.kind === 'error' }">{{ l.event.tool }}</code>
                  <span v-if="l.event.kind === 'approval.granted'" class="tag ok">已放行</span>
                  <span v-else-if="l.event.kind === 'approval.skipped'" class="tag amber">跳过</span>
                  <span v-else-if="l.event.kind === 'task.answered'" class="tag ok">已答</span>
                  <span v-if="l.event.kind === 'result'" class="tag">收尾</span>
                  <span v-else-if="l.event.kind === 'error'" class="tag red">出错</span>
                  <span v-else-if="l.event.kind === 'router'" class="tag">起手</span>
                  <span v-else-if="l.event.kind === 'alt'" class="tag amber">换做法</span>
                  <span v-else-if="l.event.kind === 'failure' && l.count < 2" class="tag red">失败</span>
                  <span v-else-if="l.event.kind === 'thought'" class="tag">想法</span>
                  <button v-if="l.count >= 2 && l.previous.length" type="button" class="ev-more" :aria-expanded="openMerged === l.event.id" @click="toggleMerged(l.event.id)">{{ openMerged === l.event.id ? "收起" : "前面 " + l.previous.length + " 次" }}</button>
                  <ul v-if="l.count >= 2 && openMerged === l.event.id && l.previous.length" class="ev-prev"><li v-for="p in l.previous" :key="p.event.id"><time>{{ clock(p.event.created_at) }}</time><span>{{ p.event.summary }}</span></li></ul>
                                    <p v-if="lineWhy(l)" class="ev-why">{{ lineWhy(l) }}</p>
                  <p v-if="lineHint(l)" class="ev-hint">↳ {{ lineHint(l) }}</p>
                  <span v-if="lineRetry(l)" class="ev-retry" :class="{ again: l.retryable === true }" data-retry>{{ lineRetry(l) }}</span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </section>
      <!-- ---------------- 时间线 ---------------- -->
      <section>
        <div class="h">
          <h4>时间线</h4>
          <span v-if="usedTools.length">{{ usedTools.length }} 个工具</span>
          <button class="more" @click="openChanges()">变更 {{ pending }} ↗</button>
        </div>
        <div v-if="failLines.length" class="events">
          <div v-for="l in failLines" :key="l.event.id" class="ev" :class="[l.event.kind, { merged: l.count >= 2 }]" :data-ev-id="l.event.id" :data-ev-kind="l.event.kind" :data-ev-count="l.count || undefined">
            <time>{{ clock(l.event.created_at) }}</time>
            <div>
              <b>{{ lineTitle(l) }}</b>
              <code v-if="l.event.tool" class="chip" :class="{ hi: l.event.tool === 'app.launch' || l.event.tool === 'shell.run', err: l.event.kind === 'error' }">{{ l.event.tool }}</code>
              <span v-if="l.event.kind === 'approval.granted'" class="tag ok">已放行</span>
              <span v-else-if="l.event.kind === 'approval.skipped'" class="tag amber">跳过</span>
              <span v-else-if="l.event.kind === 'task.answered'" class="tag ok">已答</span>
              <span v-if="l.event.kind === 'result'" class="tag">收尾</span>
              <span v-else-if="l.event.kind === 'approval'" class="tag amber">等你</span>
              <span v-else-if="l.event.kind === 'error'" class="tag red">出错</span>
              <span v-else-if="l.event.kind === 'failure' && l.count < 2" class="tag red">失败</span>
              <span v-else-if="l.event.kind === 'alt'" class="tag amber">换做法</span>
              <span v-else-if="l.event.kind === 'router'" class="tag">收窄</span>
              <span v-else-if="l.event.kind === 'skill'" class="tag">技能</span>
              <button v-if="l.count >= 2 && l.previous.length" type="button" class="ev-more" :aria-expanded="openMerged === l.event.id" @click="toggleMerged(l.event.id)">{{ openMerged === l.event.id ? '收起' : '前面 ' + l.previous.length + ' 次' }}</button>
              <span v-if="l.count >= 2 && l.ids.length" class="ev-ids" :title="'合并了这一串同因失败的事件 #' + l.ids.join('、#')"></span>
              <p v-if="lineWhy(l)" class="ev-why">{{ lineWhy(l) }}</p>
              <p v-if="lineHint(l)" class="ev-hint">↳ {{ lineHint(l) }}</p>
              <span v-if="lineRetry(l)" class="ev-retry" :class="{ again: l.retryable === true }" :data-cause="l.cause || undefined" data-retry>{{ lineRetry(l) }}</span>
              <ul v-if="l.count >= 2 && openMerged === l.event.id && l.previous.length" class="ev-prev">
                <li v-for="p in l.previous" :key="p.event.id">
                  <time>{{ clock(p.event.created_at) }}</time>
                  <span>{{ p.event.summary }}</span>
                  <em v-if="p.why">{{ p.why }}</em>
                </li>
              </ul>
            </div>
          </div>
        </div>
        <!-- v0.77 空态（DESIGN §19.5 ⑤）。 -->
        <div v-else class="empty-blk" data-empty="drawer-timeline">
          <b>它还没动过</b>
          <p>每次调用都会记一行：用了什么工具、花了多久。</p>
          <button type="button" class="empty-act" @click="emit('tools')">看看它有哪些工具</button>
        </div>
      </section>

      <!-- ---------------- 工具与技能 ---------------- -->
      <section>
        <div class="h">
          <h4>工具与技能</h4>
          <button class="more" @click="emit('tools')">全部 {{ TOOLS.length }} 个 ↗</button>
        </div>
        <div class="sum">
          <span>已接上 <b>{{ liveCount }}</b> / {{ TOOLS.length }}</span>
          <span>本轮用过 {{ usedTools.length }}</span>
        </div>
        <div class="grid">
          <span v-for="g in groups" :key="g.key" :class="{ off: g.off > 0 }" :title="g.off > 0 ? `${g.name} ${g.total} 个里的 ${g.off} 个未启用：对应模块在首屏布局里关着` : `${g.name} ${g.total} 个，已接上 ${g.live} 个`">
            {{ g.name }} <b>{{ g.total }}</b><em v-if="g.live">·{{ g.live }}</em><i v-if="g.off" class="offn"> ·{{ g.off }} 未启用</i>
          </span>
        </div>
        <p class="hint">
          点后面那个数是「真的接到命令了」的；没接上的只存在于目录里，权限位已经生效，接上就不再改这里。
        </p>
        <p v-if="offCount" class="hint offhint" data-mod-off>
          模块关了 {{ offCount }} 个工具未启用：{{ offLabels }} —— 在「编辑布局」里重新打开就会回来。
        </p>
        <div class="skline">
          <button class="all" @click="openSkills()">
            技能 {{ skillOn }} 个启用<span v-if="skillRun"> · {{ skillRun }} 个跑过</span><i>↗</i>
          </button>
          <span>固定工具 + 固定步骤，命中才加载</span>
        </div>
      </section>

      <!-- ---------------- 记忆 ---------------- -->
      <section>
        <div class="h">
          <h4>记忆</h4>
          <button class="all" @click="openMemory(candCount ? 'cand' : 'core')">
            核心 {{ coreMems.length }}<span v-if="candCount"> · 候选 {{ candCount }}</span><i>↗</i>
          </button>
        </div>
        <div v-if="memShown.length" class="mem">
          <span v-for="m in memShown" :key="m.key" class="core">{{ m.value }}</span>
          <span v-if="memMore" class="more-chip">+{{ memMore }}</span>
        </div>
        <!-- v0.77 空态（DESIGN §19.5 ⑦）：去补三条 → 重开引导并直接落到第 3 步。 -->
        <div v-else class="empty-blk" data-empty="drawer-memory">
          <b>还没有记忆</b>
          <p>它还不认识你。可以让它先问你三个问题。</p>
          <button type="button" class="empty-act" @click="fillMemory">去补三条</button>
        </div>
      </section>

      <!-- ---------------- 定时 ---------------- -->
      <section>
        <div class="h">
          <h4>定时</h4>
          <span>每天最多打扰 3 次 · 固定日程不占</span>
        </div>
        <div class="sched">
          <div v-for="t in sched" :key="t.key" class="srow">
            <time>{{ t.at }}</time>
            <i class="pt" :class="{ on: t.enabled && !t.fired_today }" />
            <b>{{ RITUAL_NAME[t.key] ?? t.key }}</b>
            <em :class="{ done: t.fired_today }">{{ nextLabel(t) }}</em>
            <button class="sw" :class="{ on: t.enabled }" @click="toggleSched(t)">{{ t.enabled ? '开' : '关' }}</button>
          </div>
          <div v-for="t in extra" :key="t.key" class="srow">
            <time>{{ t.time }}</time>
            <i class="pt" :class="{ on: prefs.triggers[t.key] }" />
            <b>{{ t.name }}</b>
            <em>占预算</em>
            <button class="sw" :class="{ on: prefs.triggers[t.key] }" @click="setTrigger(t.key, !prefs.triggers[t.key])">{{ prefs.triggers[t.key] ? '开' : '关' }}</button>
          </div>
        </div>
        <p class="hint">
          到点了才跑；关掉的不产生任何东西。迟到 3 小时以内会补，超过就等下一场——
          迟到的晨间简报没有意义。剪贴板堆积 / 空闲 / 专注这三种触发在设置 → Agent 里开关。
        </p>
      </section>

      <p v-if="err" class="err">{{ err }}</p>
    </div>

    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>

    <div class="compose">
      <span class="pm">›</span>
      <input
        v-model="draft"
        :placeholder="running ? '正在做，等它说完…' : '给 Agent 一个目标，比如「把今天收尾」…'"
        spellcheck="false"
        :disabled="running"
        @keydown.enter.exact.prevent="send"
        @keydown.ctrl.enter.prevent="composeAlt"
        @keydown.meta.enter.prevent="composeAlt"
      />
      <button :disabled="!draft.trim() || running" @click="send">发送</button>
    </div>
  </aside>
</template>


<style scoped>
/* v0.76 恢复：样式区由 v0.76 dist 编译产物（index-DqYqyTVp.css）反编译还原，去掉了 scoped 哈希与选择器属性。 */
.qlist {
  display: flex;
  flex-direction: column;
  gap: 4px;
  margin: 2px 0 0;
}

.qrow {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 6px 8px;
  border: 1px dashed rgb(var(--tint-rgb) / .13);
  border-radius: 7px;
  background: rgb(var(--tint-rgb) / .012);
}

.qrow:hover {
  border-color: rgb(var(--tint-rgb) / .22);
}

.qpos {
  flex: 0 0 14px;
  width: 14px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}

.qrow b {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  font-weight: 400;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.qtag {
  flex: 0 0 auto;
  font-family: var(--mono);
  font-size: 6.5px;
  padding: 0 4px;
  border-radius: 3px;
  border: 1px solid rgb(var(--lime-rgb) / .24);
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / .05);
}

.qeta {
  flex: 0 0 auto;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}

.qact {
  flex: 0 0 auto;
  display: flex;
  gap: 2px;
  opacity: 0;
  transition: .12s;
}

.qrow:hover .qact,.qact.always {
  opacity: 1;
}

.qact button {
  font-size: 8px;
  color: var(--faint);
  padding: 2px 5px;
  border: 1px solid var(--line);
  border-radius: 4px;
}

.qact button:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .3);
}

.qact button.jump:hover {
  color: var(--cyan-fg);
  border-color: rgb(var(--cyan-rgb) / .34);
}

.qfull {
  margin: 1px 0 0;
  padding: 1px 2px;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  letter-spacing: .02em;
}

.qheld {
  padding: 6px 8px;
  border: 1px solid rgb(var(--amber-rgb) / .2);
  border-radius: 7px;
  background: rgb(var(--amber-rgb) / .04);
}

.qheld .qline {
  display: flex;
  align-items: center;
  gap: 7px;
}

.qheld .qpos {
  color: var(--amber-fg);
}

.qheld b {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  font-weight: 400;
  color: var(--amber-fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.qheld .qact button {
  font-size: 8px;
  padding: 2px 6px;
  border-radius: 4px;
  border: 1px solid var(--line);
  color: var(--muted);
}

.qheld .qact button.pri {
  background: var(--amber);
  border-color: transparent;
  color: var(--ink);
  font-weight: 600;
}

.qwhy {
  margin: 3px 0 0 21px;
  font-size: 8px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.scrim {
  position: fixed;
  inset: 0;
  z-index: 64;
  background: var(--scrim);
  backdrop-filter: blur(3px);
  opacity: 0;
  pointer-events: none;
  transition: opacity .24s ease;
}

.scrim.on {
  opacity: 1;
  pointer-events: auto;
}

.drawer {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 66;
  width: 460px;
  max-width: 92vw;
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border-left: 1px solid rgb(var(--tint-rgb) / .1);
  backdrop-filter: blur(34px) saturate(140%);
  transform: translate(100%);
  transition: transform .24s ease;
}

.drawer.on {
  transform: none;
  box-shadow: -30px 0 90px var(--shadow-float);
}

.head {
  flex: none;
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 18px 18px 14px;
  border-bottom: 1px solid var(--line);
}

.orb {
  width: 30px;
  height: 30px;
  border-radius: 50%;
  flex: none;
  background: radial-gradient(circle at 34% 30%,rgb(var(--lime-rgb) / .95),rgb(var(--lime-rgb) / .28) 58%,rgb(var(--cyan-rgb) / .18));
  box-shadow: 0 0 22px rgb(var(--lime-rgb) / .24);
}

.orb.live {
  animation: pulse-234dce1b 2.2s ease-in-out infinite;
}

@keyframes pulse {
  0%,to {
    box-shadow: 0 0 16px rgb(var(--lime-rgb) / .2);
  }
  50% {
    box-shadow: 0 0 30px rgb(var(--lime-rgb) / .5);
  }
}

.who {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.who b {
  font-size: 12.5px;
  font-weight: 500;
  letter-spacing: .2px;
}

.who span {
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: .09em;
  color: var(--faint);
}

.x {
  width: 24px;
  height: 24px;
  display: grid;
  place-items: center;
  border-radius: 6px;
  color: var(--faint);
}

.x:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / .06);
}

.ag-away {
  display: flex;
  flex-direction: column;
  gap: 6px;
  border: 1px solid rgb(var(--tint-rgb) / .09);
  background: rgb(var(--tint-rgb) / .022);
  border-radius: 8px;
  padding: 9px 10px;
  margin-bottom: 7px;
}

.awx-sum {
  margin: 0;
  font-size: 10.5px;
  line-height: 1.6;
  color: var(--muted);
}

.awx-sum b {
  color: var(--text);
  font-weight: 600;
}

.awx-sec {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding-top: 6px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .09);
}

.awx-h {
  display: flex;
  align-items: center;
  gap: 6px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  letter-spacing: .06em;
}

.awx-h b {
  font-weight: 400;
  color: var(--muted);
}

.awx-h .n {
  color: var(--text);
}

.awx-sec.need .awx-h .n {
  color: var(--amber-fg);
}

.awx-row {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 10px;
  color: var(--faint);
  min-width: 0;
}

.awx-row .tool {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--cyan-fg);
  flex: 0 0 auto;
}

.awx-row>span:nth-child(2) {
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.awx-row time {
  font-family: var(--mono);
  font-size: 8px;
  color: rgb(var(--tint-rgb) / .2);
  flex: 0 0 auto;
}

.awx-row button {
  font-size: 8.5px;
  padding: 1px 5px;
  border-radius: 4px;
  border: 1px solid var(--line);
  color: var(--muted);
  flex: 0 0 auto;
}

.awx-row.need {
  color: var(--muted);
}

.awx-row.need button {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / .26);
}

.awx-row.need button:hover {
  background: rgb(var(--amber-rgb) / .1);
}

.awx-row.held {
  cursor: pointer;
}

.awx-row.held:hover {
  color: var(--muted);
}

.awx-why {
  font-family: var(--mono);
  font-size: 8px;
  line-height: 1.5;
  color: rgb(var(--tint-rgb) / .26);
}

.awx-foot {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-top: 4px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .09);
}

.awx-foot button {
  font-size: 9px;
  padding: 2px 7px;
  border-radius: 4px;
  border: 1px solid var(--line);
  color: var(--muted);
}

.awx-foot button.pri {
  background: var(--lime);
  border-color: transparent;
  color: var(--ink);
  font-weight: 600;
}

.awx-foot button.ghost {
  border-color: transparent;
  color: var(--faint);
}

.awx-foot span {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}

.body.away .task,.body.away .plan,.body.away .ap,.body.away .ag-ask {
  display: none;
}

.away-back {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-bottom: 7px;
  padding: 5px 8px;
  border: 1px dashed rgb(var(--amber-rgb) / .22);
  border-radius: 8px;
  background: rgb(var(--amber-rgb) / .05);
  font-size: 9.5px;
  color: var(--faint);
}

.away-back b {
  color: var(--amber-fg);
  font-weight: 600;
}

.away-back .back {
  flex: none;
  font-size: 9.5px;
  padding: 2px 7px;
  border-radius: 5px;
  border: 1px solid rgb(var(--amber-rgb) / .28);
  color: var(--amber-fg);
}

.away-back .back:hover {
  background: rgb(var(--amber-rgb) / .1);
}

.auto {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 18px;
  border-bottom: 1px solid var(--line);
}

.auto>span {
  font-size: 9.5px;
  color: var(--faint);
}

.seg {
  display: flex;
  gap: 2px;
  padding: 2px;
  border: 1px solid var(--line);
  border-radius: 7px;
}

.seg button {
  font-size: 9px;
  padding: 3px 11px;
  border-radius: 5px;
  color: var(--faint);
}

.seg button:hover {
  color: var(--muted);
}

.seg button.on {
  background: rgb(var(--lime-rgb) / .11);
  color: var(--accent-fg);
}

.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 4px 18px 18px;
}

section {
  padding: 15px 0;
  border-bottom: 1px solid rgb(var(--tint-rgb) / .05);
}

section:last-of-type {
  border-bottom: 0;
}

.h {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 9px;
}

.h h4 {
  margin: 0;
  font-size: 9.5px;
  font-weight: 500;
  letter-spacing: .06em;
  color: var(--muted);
}

.h>span {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}

.h .more {
  font-size: 8px;
  color: var(--faint);
  border-bottom: 1px dashed rgb(var(--tint-rgb) / .16);
  padding-bottom: 1px;
}

.h .more:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .4);
}

.task {
  border: 1px solid rgb(var(--amber-rgb) / .2);
  background: rgb(var(--amber-rgb) / .05);
  border-radius: 9px;
  padding: 9px 10px 8px;
}

.task-top {
  display: flex;
  align-items: center;
  gap: 7px;
}

.task-top .dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  flex: none;
  background: var(--amber);
  box-shadow: 0 0 8px rgb(var(--amber-rgb) / .7);
}

.task-top b {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  font-weight: 500;
  color: var(--amber-fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.task-top span {
  font-family: var(--mono);
  font-size: 7.5px;
  color: rgb(var(--amber-rgb) / .75);
}

.task p {
  margin: 5px 0 7px;
  font-size: 9px;
  line-height: 1.6;
  color: var(--faint);
}

.bar {
  height: 2px;
  border-radius: 2px;
  background: rgb(var(--tint-rgb) / .07);
  overflow: hidden;
}

.bar i {
  display: block;
  height: 100%;
  background: linear-gradient(90deg,var(--amber),rgb(var(--amber-rgb) / .4));
  transition: width .3s ease;
}

.plan {
  display: flex;
  flex-direction: column;
  gap: 1px;
  margin-top: 9px;
}

.pstep {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 3px 0;
}

.pstep .n {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  width: 10px;
  flex: none;
}

.pstep .t {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.pstep.on .t {
  color: var(--muted);
}

.pstep .s {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  flex: none;
  background: rgb(var(--tint-rgb) / .14);
}

.pstep .s.done {
  background: var(--lime);
}

.pstep .s.run {
  background: var(--lime);
  box-shadow: 0 0 8px rgb(var(--lime-rgb) / .8);
  animation: pulse-234dce1b 2.2s ease-in-out infinite;
}

.pstep .s.hold {
  background: transparent;
  border: 1px solid rgb(var(--tint-rgb) / .2);
}

.pstep.hand {
  cursor: pointer;
}

.pstep.hand .t {
  color: var(--amber-fg);
}

.pstep.hand:hover {
  background: rgb(var(--amber-rgb) / .05);
  border-radius: 5px;
}

.pstep .s.hand {
  background: none;
  border: 1px solid rgb(var(--amber-rgb) / .4);
}

.task.handed {
  border-color: rgb(var(--amber-rgb) / .22);
  background: rgb(var(--amber-rgb) / .045);
}

.task.handed .task-top .dot {
  background: var(--amber);
  box-shadow: 0 0 8px rgb(var(--amber-rgb) / .55);
  animation: none;
}

.task.stalled {
  border-color: rgb(var(--red-rgb) / .18);
  background: rgb(var(--red-rgb) / .035);
}

.task.stalled .task-top .dot {
  background: var(--red);
  box-shadow: 0 0 8px rgb(var(--red-rgb) / .5);
  animation: none;
}

.task.stalled .task-top span {
  color: var(--red-fg);
}

.task.asking {
  border-color: rgb(var(--cyan-rgb) / .22);
  background: rgb(var(--cyan-rgb) / .045);
}

.task.asking .task-top .dot {
  background: var(--cyan);
  box-shadow: 0 0 8px rgb(var(--cyan-rgb) / .55);
  animation: none;
}

.task.asking .task-top b,.task.asking .task-top span {
  color: var(--cyan-fg);
}

.task.askLater {
  border-color: rgb(var(--tint-rgb) / .13);
  background: rgb(var(--tint-rgb) / .025);
}

.task.askLater .task-top .dot {
  background: var(--faint);
  box-shadow: none;
  animation: none;
}

.bar.still i {
  opacity: .5;
}

.task.live {
  border-color: rgb(var(--lime-rgb) / .28);
  background: rgb(var(--lime-rgb) / .05);
}

.task.live .task-top .dot {
  background: var(--lime);
  box-shadow: 0 0 8px rgb(var(--lime-rgb) / .8);
  animation: pulse-234dce1b 1.2s ease-in-out infinite;
}

.task.live .task-top b {
  color: var(--accent-fg);
}

.task.waiting {
  border-color: rgb(var(--amber-rgb) / .34);
  background: rgb(var(--amber-rgb) / .07);
}

.task.waiting .task-top .dot {
  background: var(--amber);
  box-shadow: 0 0 8px rgb(var(--amber-rgb) / .8);
  animation: pulse-234dce1b 2.2s ease-in-out infinite;
}

.wait-note {
  margin-top: 9px;
  padding: 8px 9px;
  border-radius: 8px;
  border: 1px solid rgb(var(--amber-rgb) / .22);
  background: rgb(var(--amber-rgb) / .05);
}

.wn-top {
  display: flex;
  align-items: center;
  gap: 6px;
}

.wn-code {
  font-family: var(--mono);
  font-size: 7px;
  letter-spacing: .04em;
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb) / .3);
  padding: 1px 4px;
  border-radius: 3px;
}

.wn-top b {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  font-weight: 500;
  color: var(--amber-fg);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.wn-secs {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--amber-fg);
}

.wait-note p {
  margin: 4px 0 7px;
  font-size: 9px;
  line-height: 1.6;
  color: var(--faint);
}

.wn-acts {
  display: flex;
  gap: 5px;
}

.wn-acts button {
  font-size: 9px;
  padding: 4px 11px;
  border-radius: 5px;
  border: 1px solid rgb(var(--amber-rgb) / .32);
  background: rgb(var(--amber-rgb) / .1);
  color: var(--amber-fg);
  transition: background .14s;
}

.wn-acts button:hover {
  background: rgb(var(--amber-rgb) / .18);
}

.wn-acts button.wn-stop {
  border-color: var(--line);
  background: transparent;
  color: var(--faint);
}

.wn-acts button.wn-stop:hover {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / .35);
  background: transparent;
}

.wn-acts button:disabled {
  opacity: .45;
  cursor: default;
}

.fail {
  display: flex;
  flex-direction: column;
  gap: 6px;
  border: 1px solid rgb(var(--red-rgb) / .2);
  background: rgb(var(--red-rgb) / .05);
  border-radius: 9px;
  padding: 9px 10px;
}

.f-top {
  display: flex;
  align-items: center;
  gap: 6px;
}

.f-dot {
  flex: none;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--red);
  box-shadow: 0 0 7px rgb(var(--red-rgb) / .7);
}

.f-top b {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  font-weight: 500;
  color: var(--red-fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.f-code {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--red-fg);
  border: 1px solid rgb(var(--red-rgb) / .22);
  padding: 1px 4px;
  border-radius: 3px;
  letter-spacing: .04em;
}

.fail p {
  margin: 0;
  font-size: 9px;
  line-height: 1.6;
  color: var(--faint);
}

.fi-keep {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 9px;
  line-height: 1.55;
  color: var(--text);
}

.fi-keep li {
  position: relative;
  padding-left: 10px;
}

.fi-keep li:before {
  content: "";
  position: absolute;
  left: 1px;
  top: 5px;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: rgb(var(--red-rgb) / .75);
}

.r-echo {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 3px;
  font-size: 9px;
  line-height: 1.5;
  color: var(--accent-fg);
}

.r-echo i {
  flex: none;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: rgb(var(--lime-rgb) / .9);
}

.f-acts {
  display: flex;
  gap: 5px;
  margin-top: 1px;
}

.f-acts button {
  font-size: 8.5px;
  padding: 4px 10px;
  border-radius: 5px;
  border: 1px solid rgb(var(--red-rgb) / .24);
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / .08);
  transition: background .14s;
}

.f-acts button:hover {
  background: rgb(var(--red-rgb) / .16);
}

.f-acts button.ghost {
  border-color: var(--line);
  color: var(--faint);
  background: transparent;
}

/* v0.93：失败块底部的撤回入口（与卡片同一套样子，大一号）。 */
.f-undo {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 7px;
  padding-top: 7px;
  border-top: 1px dashed rgb(var(--red-rgb) / .18);
}

.fu-n {
  flex: 1;
  min-width: 0;
  font-size: 9px;
  line-height: 1.5;
  color: var(--muted);
}

.fu-b {
  flex: none;
  font-size: 8.5px;
  padding: 4px 10px;
  border-radius: 5px;
  border: 1px solid rgb(var(--lime-rgb) / .32);
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / .08);
  transition: background .14s;
}

.fu-b:hover:not(:disabled) {
  background: rgb(var(--lime-rgb) / .16);
}

.fu-b:disabled {
  opacity: .6;
}

.resume {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 9px;
  padding: 8px 10px;
  border: 1px dashed rgb(var(--lime-rgb) / .25);
  border-radius: 9px;
  background: rgb(var(--lime-rgb) / .035);
}

.rs-l {
  flex: 1;
  min-width: 0;
}

.rs-l b {
  display: block;
  font-size: 9.5px;
  font-weight: 500;
  color: var(--accent-fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.rs-l span {
  display: block;
  margin-top: 2px;
  font-size: 8.5px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.rs-a {
  display: flex;
  flex: none;
  gap: 4px;
}

.rs-a button {
  font-size: 8.5px;
  padding: 4px 9px;
  border-radius: 5px;
  border: 1px solid rgb(var(--lime-rgb) / .28);
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / .06);
}

.rs-a button:hover {
  background: rgb(var(--lime-rgb) / .12);
}

.rs-a button.ghost {
  border-color: var(--line);
  color: var(--faint);
  background: transparent;
}

.ag-ask {
  display: flex;
  flex-direction: column;
  gap: 5px;
  border: 1px solid rgb(var(--cyan-rgb) / .2);
  background: rgb(var(--cyan-rgb) / .035);
  border-radius: 8px;
  padding: 9px 10px;
  margin-top: 9px;
}

.aq-top {
  display: flex;
  align-items: center;
  gap: 6px;
}

.aq-top b {
  flex: 1;
  font-size: 10px;
  font-weight: 600;
  color: var(--cyan-fg);
}

.aq-top span {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}

.aq-q {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding-top: 6px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .09);
}

.aq-q:first-of-type {
  border-top: 0;
  padding-top: 0;
}

.aq-qt {
  font-size: 9px;
  color: var(--text);
  line-height: 1.5;
}

.aq-qt i {
  font-family: var(--mono);
  font-style: normal;
  font-size: 7px;
  color: var(--faint);
  margin-right: 5px;
}

.aq-opts {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.aq-opt {
  display: flex;
  align-items: center;
  gap: 4px;
  font-size: 8.5px;
  padding: 3px 7px;
  border-radius: 5px;
  border: 1px solid rgb(var(--tint-rgb) / .09);
  color: var(--muted);
  background: rgb(var(--tint-rgb) / .015);
}

.aq-opt i {
  font-family: var(--mono);
  font-style: normal;
  font-size: 7px;
  color: var(--faint);
}

.aq-opt:hover {
  border-color: rgb(var(--cyan-rgb) / .34);
  color: var(--text);
}

.aq-opt.on {
  border-color: rgb(var(--cyan-rgb) / .45);
  background: rgb(var(--cyan-rgb) / .08);
  color: var(--text);
}

.aq-opt.on i {
  color: var(--cyan-fg);
}

.aq-tip {
  font-size: 8px;
  color: var(--faint);
  line-height: 1.5;
}

.aq-foot {
  display: flex;
  align-items: center;
  gap: 6px;
  padding-top: 2px;
}

.aq-foot button {
  font-size: 8px;
  padding: 3px 8px;
  border-radius: 4px;
  border: 1px solid var(--line);
  color: var(--muted);
}

.aq-foot button.pri {
  background: var(--cyan);
  border-color: transparent;
  color: var(--ink);
  font-weight: 600;
}

.aq-foot span {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  margin-left: auto;
}

.aq-foot span i {
  font-style: normal;
}

.ap {
  margin-top: 10px;
  border: 1px solid rgb(var(--amber-rgb) / .24);
  background: rgb(var(--amber-rgb) / .045);
  border-radius: 9px;
  padding: 9px 10px;
}

.ap-top {
  display: flex;
  align-items: center;
  gap: 6px;
}

.ap-top b {
  font-size: 9.5px;
  font-weight: 500;
  color: var(--amber-fg);
}

.irr {
  font-family: var(--mono);
  font-size: 7.5px;
  padding: 1px 5px;
  border-radius: 3px;
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / .1);
  border: 1px solid rgb(var(--amber-rgb) / .3);
  letter-spacing: .3px;
}

.ap p {
  margin: 5px 0 8px;
  font-size: 9.5px;
  line-height: 1.6;
  color: var(--text);
}

.ap p.ap-rule {
  margin: -4px 0 8px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}

.ap p.ap-rule code {
  color: var(--amber-fg);
  font-size: 8.5px;
}

/* v0.81 干跑「将改什么」：与卡片同一套语言，只是字号随抽屉走。 */
.drybox {
  margin: -2px 0 8px;
  padding: 6px 9px 7px;
  border-radius: 7px;
  border: 1px dashed rgb(var(--lime-rgb) / .25);
  background: rgb(var(--lime-rgb) / .03);
}
.drybox.bad {
  border-color: rgb(var(--amber-rgb) / .3);
  background: rgb(var(--amber-rgb) / .04);
}
.dry-h {
  display: flex;
  align-items: center;
  gap: 6px;
  font-family: var(--mono);
  font-size: 8px;
  letter-spacing: .06em;
  color: var(--faint);
}
.dry-code {
  padding: 0 5px;
  border-radius: 4px;
  border: 1px solid rgb(var(--amber-rgb) / .3);
  color: var(--amber-fg);
  font-size: 8px;
}
.dry-lines {
  list-style: none;
  margin: 4px 0 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.dry-lines li {
  position: relative;
  padding-left: 10px;
  font-size: 9.5px;
  line-height: 1.6;
  color: var(--fg);
  overflow-wrap: anywhere;
}
.dry-lines li::before {
  content: "";
  position: absolute;
  left: 1px;
  top: 5px;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: rgb(var(--lime-rgb) / .8);
}
.dry-more {
  display: block;
  margin-top: 2px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.ap .drybox p.dry-msg {
  margin: 4px 0 0;
  font-size: 10px;
  line-height: 1.6;
  color: var(--amber-fg);
}
.ap .drybox p.dry-hint {
  margin: 3px 0 0;
  font-size: 9px;
  line-height: 1.6;
  color: var(--muted);
}
.dry-ret {
  color: var(--faint);
  font-family: var(--mono);
  font-size: 8px;
}
.dry-note {
  display: block;
  margin-top: 4px;
  font-size: 8.5px;
  line-height: 1.55;
  color: var(--faint);
}

.ap-row {
  display: flex;
  gap: 5px;
}

.ap-row button {
  font-size: 8.5px;
  padding: 4px 11px;
  border-radius: 5px;
}

.ap-row .go {
  background: var(--lime);
  color: var(--ink);
  font-weight: 600;
}

.ap-row .ghost {
  border: 1px solid var(--line);
  color: var(--muted);
}

.ap-row .ghost:hover {
  border-color: rgb(var(--lime-rgb) / .3);
  color: var(--accent-fg);
}

.ap-row .dim {
  color: var(--faint);
}

.ap-confirm {
  width: 100%;
  margin-top: 7px;
  padding: 5px 8px;
  border-radius: 5px;
  border: 1px solid rgb(var(--amber-rgb) / .3);
  background: var(--well);
  color: var(--text);
  font-family: var(--mono);
  font-size: 9px;
  outline: none;
}

.ap-confirm:focus {
  border-color: var(--amber-fg);
}

.ap-row .go:disabled {
  opacity: .35;
  cursor: not-allowed;
}

.stop {
  margin-top: 9px;
  font-size: 8.5px;
  padding: 4px 10px;
  border-radius: 5px;
  border: 1px solid rgb(var(--red-rgb) / .22);
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / .06);
}

.stop:hover {
  background: rgb(var(--red-rgb) / .14);
}

.runs {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.run {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 6px;
  border-radius: 6px;
  text-align: left;
  border: 1px solid transparent;
}

.run:hover {
  background: rgb(var(--tint-rgb) / .035);
}

.run.on {
  background: rgb(var(--lime-rgb) / .05);
  border-color: rgb(var(--lime-rgb) / .14);
}

.run time {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  flex: none;
  width: 62px;
}

.run b {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  font-weight: 400;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.run.on b {
  color: var(--text);
}

.run .st {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  flex: none;
}

.run .st.waiting {
  color: var(--amber-fg);
}

.run .st.done {
  color: var(--accent-fg);
}

.run .st.failed {
  color: var(--red-fg);
}

.kids {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.kid {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  padding: 5px 6px;
  border-radius: 6px;
  text-align: left;
  border: 1px solid transparent;
}

.kid:hover {
  background: rgb(var(--tint-rgb) / .035);
}

.kid.on {
  background: rgb(var(--lime-rgb) / .05);
  border-color: rgb(var(--lime-rgb) / .14);
}

.kid time {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  flex: none;
  width: 30px;
}

.kid b {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  font-weight: 400;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.kid.on b {
  color: var(--text);
}

.kid .km,.kid .st {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  flex: none;
}

.kid .st.done {
  color: var(--accent-fg);
}

.kid .st.failed {
  color: var(--red-fg);
}

.kid .st.acting,.kid .st.planning {
  color: var(--cyan-fg);
}

.kid-events {
  padding: 4px 0 6px 38px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.events {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.ev {
  display: flex;
  gap: 8px;
}

.ev time {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  flex: none;
  width: 30px;
  padding-top: 1px;
}

.ev>div {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 5px;
}

.ev b {
  font-size: 9.5px;
  font-weight: 400;
  color: var(--muted);
  line-height: 1.5;
}

.ev.result b {
  white-space: pre-wrap;
}

.ev.result b {
  color: var(--text);
}

.ev.error b {
  color: var(--red-fg);
}

.ev.router b {
  color: var(--faint);
  font-size: 8.5px;
}

.ev.failure time {
  color: var(--red-fg);
  opacity: .55;
}

.ev.failure>div>b {
  color: #ffb8bf;
}

.ev.failure .chip {
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / .07);
  border-color: rgb(var(--red-rgb) / .2);
}

.ev.failure.merged>div>b {
  color: var(--red-fg);
}

/* v0.78（AGENT §14.4 / DESIGN §20.4）：同一工具连续两次同 code 的 error 合并后，「已停」那一行和 failure 一样转红。 */
.ev.error.merged>div>b {
  color: #ffb8bf;
}

.ev.error.merged>div>.tag.red {
  color: var(--red-fg);
}

.ev-why {
  flex-basis: 100%;
  margin: 0;
  font-size: 9px;
  line-height: 1.5;
  color: var(--faint);
  word-break: break-word;
}

.ev-hint {
  flex-basis: 100%;
  margin: 0;
  font-family: var(--mono);
  font-size: 7.5px;
  line-height: 1.55;
  color: var(--amber-fg);
  word-break: break-word;
}

.ev-retry {
  flex-basis: 100%;
  margin: 1px 0 0;
  font-family: var(--mono);
  font-size: 7px;
  letter-spacing: .02em;
  color: var(--amber-fg);
  opacity: .85;
}

.ev-retry.again {
  color: var(--lime-fg, var(--accent-fg));
}

.ev-more {
  border: 0;
  background: none;
  padding: 0 2px;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  cursor: pointer;
  text-decoration: underline dotted;
  text-underline-offset: 2px;
}

.ev-more:hover {
  color: var(--red-fg);
}

.ev-prev {
  flex-basis: 100%;
  list-style: none;
  margin: 2px 0 0;
  padding: 4px 0 0 6px;
  border-top: 1px dashed var(--line);
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.ev-prev li {
  display: flex;
  gap: 6px;
  align-items: baseline;
  font-size: 8.5px;
  color: var(--faint);
}

.ev-prev time {
  width: 30px;
  font-size: 7px;
}

.ev-prev span {
  color: var(--muted);
}

.ev-prev em {
  font-style: normal;
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.chip {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--cyan-fg);
  background: rgb(var(--cyan-rgb) / .06);
  border: 1px solid rgb(var(--cyan-rgb) / .13);
  border-radius: 3px;
  padding: 0 4px;
}

.chip.hi {
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / .08);
  border-color: rgb(var(--amber-rgb) / .2);
}

.tag {
  font-family: var(--mono);
  font-size: 6.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  border-radius: 3px;
  padding: 0 3px;
}

.tag.amber {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / .22);
}

.tag.red {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / .22);
}

.tag.ok {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .25);
}

.sum {
  display: flex;
  justify-content: space-between;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  margin-bottom: 7px;
}

.sum b {
  color: var(--accent-fg);
  font-weight: 400;
}

.grid {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.grid span {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 2px 6px;
}

.grid span b {
  font-family: var(--mono);
  font-size: 7.5px;
  font-weight: 400;
  color: var(--muted);
}

.grid span em {
  font-family: var(--mono);
  font-size: 6.5px;
  font-style: normal;
  color: var(--cyan-fg);
  border-left: 1px solid var(--line);
  padding-left: 4px;
}

.hint {
  margin: 7px 0 0;
  font-size: 8.5px;
  line-height: 1.6;
  color: var(--faint);
}

/* v0.77：模块关了 → 这个工具组不发（琥珀提示，与权限禁用区分）。 */
.grid span.off {
  border-color: rgb(var(--amber-rgb) / 0.22);
}
.grid span .offn {
  font-style: normal;
  font-size: 7.5px;
  color: var(--amber-fg);
  opacity: 0.85;
}
.offhint {
  color: var(--amber-fg);
  opacity: 0.8;
}

.sched {
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.srow {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 4px 0;
}

.srow time {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--muted);
  flex: none;
  width: 44px;
}

.srow .pt {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  flex: none;
  background: rgb(var(--tint-rgb) / .14);
}

.srow .pt.on {
  background: var(--lime);
  box-shadow: 0 0 7px rgb(var(--lime-rgb) / .55);
}

.srow b {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  font-weight: 400;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.srow em {
  font-family: var(--mono);
  font-size: 6.5px;
  font-style: normal;
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb) / .2);
  border-radius: 3px;
  padding: 0 3px;
  flex: none;
  letter-spacing: .02em;
}

.srow em.done {
  color: var(--faint);
  border-color: var(--line);
}

.srow .sw {
  font-size: 8px;
  flex: none;
  padding: 1px 7px;
  border-radius: 4px;
  border: 1px solid var(--line);
  color: var(--faint);
}

.srow .sw.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .28);
  background: rgb(var(--lime-rgb) / .06);
}

.h .all {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  padding: 1px 5px;
  border-radius: 4px;
}

.h .all:hover {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / .07);
}

.h .all i {
  font-style: normal;
}

.skline {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-top: 7px;
  padding-top: 7px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .06);
}

.skline span {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}

.mem {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.mem span {
  font-size: 8.5px;
  color: var(--muted);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 2px 7px;
}

.mem .core {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .2);
  background: rgb(var(--lime-rgb) / .045);
}

.mem .more-chip {
  color: var(--faint);
}

.empty {
  margin: 0;
  font-size: 9px;
  line-height: 1.7;
  color: var(--faint);
}

/* v0.77 空态（DESIGN §19.5）：标题 11.5px --text、解释 8.5px --faint、文字链动作。 */
.empty-blk {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 3px;
  padding: 9px 0 2px;
}
.empty-blk b {
  font-size: 11.5px;
  font-weight: 500;
  color: var(--text);
}
.empty-blk p {
  margin: 0;
  font-size: 8.5px;
  line-height: 1.65;
  color: var(--faint);
}
.empty-act {
  margin-top: 3px;
  padding: 1px 0 2px;
  border: 0;
  border-bottom: 1px dashed rgb(var(--lime-rgb) / .28);
  background: none;
  font-size: 9px;
  color: var(--accent-fg);
  cursor: pointer;
}
.empty-act:hover {
  border-bottom-color: rgb(var(--lime-rgb) / .55);
}

.err {
  margin: 10px 0 0;
  font-size: 9px;
  color: var(--red-fg);
}

.compose {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  height: 38px;
  margin: 0 18px 16px;
  padding: 0 4px 0 11px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: rgb(var(--tint-rgb) / .03);
}

.compose:focus-within {
  border-color: rgb(var(--lime-rgb) / .26);
  background: rgb(var(--lime-rgb) / .025);
}

.compose .pm {
  color: var(--accent-fg);
  font-size: 12px;
}

.compose input {
  flex: 1;
  min-width: 0;
  font-size: 10px;
}

.compose button {
  font-size: 9px;
  padding: 4px 11px;
  border-radius: 6px;
  background: var(--lime);
  color: var(--ink);
  font-weight: 600;
}

.compose button:disabled {
  background: rgb(var(--tint-rgb) / .06);
  color: var(--faint);
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 62px;
  transform: translate(-50%);
  max-width: 82%;
  padding: 6px 12px;
  border-radius: 7px;
  border: 1px solid rgb(var(--lime-rgb) / .22);
  background: var(--surface);
  color: var(--accent-fg);
  font-size: 9px;
  line-height: 1.5;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  z-index: 2;
}

.fade-enter-active,.fade-leave-active {
  transition: opacity .16s ease;
}

.fade-enter-from,.fade-leave-to {
  opacity: 0;
}

section.done {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0 0 8px;
  padding: 12px 13px;
  border: 1px solid rgb(var(--lime-rgb) / .2);
  border-radius: 10px;
  background: rgb(var(--lime-rgb) / .04);
  animation: fade .18s ease;
}

.done .dn-top {
  display: flex;
  align-items: center;
  gap: 7px;
}

.done .dn-dot {
  flex: none;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--lime);
  box-shadow: 0 0 8px rgb(var(--lime-rgb) / .6);
}

.done .dn-top b {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  font-weight: 600;
  color: var(--text);
}

.done .dn-n {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}

.done .dn-say {
  margin: 0;
  font-size: 9px;
  line-height: 1.6;
  color: var(--muted);
  white-space: pre-wrap;
}

.done .dn-list {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding-top: 6px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .09);
}

.done .dn-row {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: 8.5px;
  color: var(--faint);
}

.done .dn-row code {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--cyan-fg);
}

.done .dn-row span {
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.done .dn-row b {
  flex: none;
  font-family: var(--mono);
  font-size: 7.5px;
  font-weight: 400;
  color: var(--faint);
}

.done .dn-row.skip span {
  text-decoration: line-through;
  opacity: .6;
}

.done .dn-row.skip b {
  color: var(--red-fg);
}

.done .dn-row.hand {
  cursor: pointer;
}

.done .dn-row.hand:hover span {
  color: var(--text);
}

.done .dn-row.hand b {
  color: var(--amber-fg);
}

.done .dn-row.assume {
  cursor: pointer;
}

.done .dn-row.assume code {
  color: var(--amber-fg);
}

.done .dn-row.assume span {
  color: rgb(var(--amber-rgb) / .75);
}

.done .dn-row.assume b {
  color: var(--amber-fg);
}

.done .dn-foot {
  display: flex;
  gap: 6px;
  margin-top: 2px;
}

.done .dn-foot button {
  padding: 4px 10px;
  border: 1px solid var(--line);
  border-radius: 5px;
  font-size: 8.5px;
  color: var(--muted);
}

.done .dn-foot button.pri {
  background: var(--lime);
  border-color: transparent;
  color: var(--ink);
  font-weight: 600;
}

.done .dn-foot button:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .3);
}

section.done.part,section.done.hand {
  border-color: rgb(var(--amber-rgb) / .22);
  background: rgb(var(--amber-rgb) / .04);
}

section.done.hand {
  border-color: rgb(var(--amber-rgb) / .24);
  background: rgb(var(--amber-rgb) / .045);
}

section.done.part .dn-dot,section.done.hand .dn-dot {
  background: var(--amber);
  box-shadow: 0 0 8px rgb(var(--amber-rgb) / .6);
}

.done.part .dn-foot button.pri,.done.hand .dn-foot button.pri {
  background: var(--amber);
  color: var(--ink);
}

.done .dn-next {
  display: flex;
  align-items: center;
  gap: 7px;
  padding-top: 6px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .09);
}

.done .dn-next span {
  flex: 1;
  min-width: 0;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.done .dn-next b {
  flex: none;
  font-family: var(--mono);
  font-size: 7.5px;
  font-weight: 400;
  color: var(--cyan-fg);
}

.done .dn-next button {
  flex: none;
  padding: 2px 7px;
  border: 1px solid var(--line);
  border-radius: 4px;
  font-size: 7.5px;
  color: var(--muted);
}

.done .dn-next button:hover {
  color: var(--text);
  border-color: rgb(var(--tint-rgb) / .2);
}

/* ---- v0.86 流式回话进度：只显示收到多少字，不演打字机 ---- */
.lv-head {
  color: var(--lime-fg, var(--accent-fg));
}

.live-note {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin-top: 9px;
  padding: 8px 9px;
  border-radius: 8px;
  border: 1px solid rgb(var(--lime-rgb) / .24);
  background: rgb(var(--lime-rgb) / .05);
}

.live-note > i {
  flex: none;
  width: 6px;
  height: 6px;
  margin-top: 3px;
  border-radius: 50%;
  background: var(--lime);
  box-shadow: 0 0 7px rgb(var(--lime-rgb) / .7);
  animation: pulse-live 1.2s ease-in-out infinite;
}

.lv-t {
  flex: 1;
  min-width: 0;
}

.lv-t b {
  display: block;
  font-size: 10px;
  font-weight: 500;
  color: var(--lime-fg, var(--accent-fg));
}

.lv-t span {
  display: block;
  margin-top: 2px;
  font-size: 9px;
  line-height: 1.55;
  color: var(--faint);
}

@keyframes pulse-live {
  0%, 100% { opacity: 1; }
  50% { opacity: .35; }
}

@media (prefers-reduced-motion: reduce) {
  .live-note > i { animation: none; }
}
</style>
