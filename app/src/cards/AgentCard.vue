<script setup lang="ts">
// Agent 卡片：待命 / 处理中 / 等你确认 / 做完了。
// 这一版不再是假动作——每一行都来自 agent_events，进度条读的是真实的 step 与 token。
// 规格：DESIGN §14.1（卡片）、§14.3（工具 chip）、§14.4（审批三动作）、§14.6（文案）。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { askSettings, openAgent, pendingAsk, markResumeDropped, modelBumpedAt, unmarkResumeDropped, resumeDroppedIds } from "../lib/bus";
import { failImpact, failLineOf, failUndoLabel, failUndoNote, failUndoToast, failViewAfter, failStreak, failWrites, keepInfo, modelFixedSince, resumeEcho, retryNote, streamView, WAIT_AFTER_MS, WAIT_MAX_MS, waitElapsed, waitView, type ChangeRowLike, type FailWrites } from "../lib/failInfo";
import { dryView as fmtDry } from "../lib/dryRun";
import { RESUME_TTL_MS, resumeCause, resumeLeftMs, resumeLeftText, resumeSubline, type ResumeCause } from "../lib/resume";
import {
  awayDone,
  awayHeld,
  awayHover,
  awayLabel,
  awayPeek,
  awayResolved,
  awayNeed,
  awayOpen,
  awayLeft,
  awayReport,
  awayTotal,
  away,
  showToast,
} from "../lib/away";
import { focusTask } from "../lib/bus";
import {
  answeredRows,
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
import {
  invoke,
  onChange,
  type AgentDetail,
  type AgentEvent,
  type AskQuestion,
  type AgentTask,
  type QueueState,
  type StreamLive,
  type SubmitOut,
} from "../lib/ipc";

const draft = ref("");
/** v0.77：建议 chip 的落点——点了就把光标交回输入框，同时给一句回声（PRODUCT §18.4）。 */
const cardInput = ref<HTMLInputElement | null>(null);
function suggest(text: string): void {
  draft.value = text;
  if (running.value) {
    say("正在做这一轮 · 留给下一句");
    return;
  }
  say("已填进输入框 · 按回车就发它");
  cardInput.value?.focus();
}
const task = ref<AgentTask | null>(null);
const events = ref<AgentEvent[]>([]);
/** v0.86 流式回话进度：模型正在回来时后端报的已收字数（半句话不是回复，不进时间线）。 */
const live = ref<StreamLive | null>(null);
const err = ref("");
const busy = ref(false);
/** 队列（DESIGN §23.2）：卡片上只回答「有几个在等」，其余去抽屉。 */
const queue = ref<QueueState | null>(null);
const flash = ref("");
let flashTimer = 0;
function say(msg: string): void {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2400);
}

/** 队首那一条，和「还有几个」。卡片只显示队首，因为 473px 塞不下三个标题。 */
const qItems = computed(() => queue.value?.items ?? []);
const qHead = computed(() => qItems.value.find((i) => i.state === "waiting") ?? null);
const qHeld = computed(() => qItems.value.filter((i) => i.state === "held"));
/** 有队列时简报让位（§23.2）：简报是早晨的，队列是此刻的。 */
const hasQueue = computed(() => qItems.value.length > 0);

const MAX_STEPS = 12;

/** v0.72 等待中：这一步开始等模型回话的时刻存在 task.updated_at 里（后端发请求前写下）。
 *  每 500ms 重算一次：超过 8 秒转琥珀「等待中」+ 秒数 + 再等等 / 中断；它还不是失败。 */
const nowMs = ref(Date.now());
const waitElapsedMs = computed(() => (running.value && task.value ? waitElapsed(task.value.updated_at, nowMs.value) : 0));
/** v0.86：已经在收到模型回话（正文 / 思考 / 工具参数的字数）——只显示收了多少，等完整回话落时间线。 */
const stream = computed(() => (running.value ? streamView(live.value) : streamView(null)));
/** 有内容在进来就不再是「等待中」：琥珀等待块让位给流式进度条（v0.86）。 */
const isWaitingRun = computed(() => running.value && waitElapsedMs.value >= WAIT_AFTER_MS && !stream.value.active);
const wait = computed(() => (isWaitingRun.value ? waitView("", Math.max(1, Math.floor(waitElapsedMs.value / 1000))) : null));
const waitMaxed = computed(() => waitElapsedMs.value >= WAIT_MAX_MS);

/** v0.75 恢复窗（PRODUCT §19.5 / AGENT §14.3）：被叫停或关窗打断的 handoff（以及失败的 failed）
 *  在 24 小时内长成一条虚线恢复条，而不是完成牌。超过 24 小时就算「收尾了」——由后端 agent_recent
 *  沉到「最近任务」，卡片启动时也不再往回捞。 */
const resumeKind = computed<ResumeCause | null>(() => {
  const t = task.value;
  if (!t) return null;
  return resumeCause(status.value, events.value);
});
/** 恢复窗已过：收尾后满 24 小时。tickNext 每 500ms 刷 nowMs，到点当场收起来。 */
const resumeExpiredNow = computed(() => {
  const t = task.value;
  return !!t && closed.value && nowMs.value - t.updated_at >= RESUME_TTL_MS;
});
/** 此刻是不是「停住等你接着做」：中断的 handoff，或失败（failHidden 时收成恢复条）——都必须在 24h 窗内。 */
const resumeDropped = computed(() => !!task.value && resumeDroppedIds.value.has(task.value.id));
// 任务重新开跑（离开终态）就清掉「算了」——同一条记录以后又停住时，恢复条该照常出现。
watch(
  () => [task.value?.id, status.value] as const,
  ([id, st]) => { if (id && !closed.value) unmarkResumeDropped(id); void st; },
);
const resumeMode = computed(() => {
  if (!closed.value || resumeExpiredNow.value || resumeDropped.value) return false;
  if (resumeKind.value) return true;
  return status.value === "failed" && failHidden.value;
});
const resumeLine = computed(() => {
  const t = task.value;
  if (!t) return "";
  if (resumeKind.value) return resumeSubline(t.step, t.updated_at, nowMs.value, resumeKind.value);
  // failed 收成恢复条：不是「你叫停了」，只说这一步没成、还来得及接着做。
  const left = resumeLeftMs(t.updated_at, nowMs.value);
  const n = Math.max(0, Math.floor(t.step));
  return "这一步没成 · 已完成 " + n + " 步，不用重来 · 还能接着做 " + resumeLeftText(left);
});
const resumeLeft = computed(() => (task.value ? resumeLeftMs(task.value.updated_at, nowMs.value) : 0));
function actResume(drop: boolean): void {
  const t = task.value;
  if (!t) return;
  if (drop) {
    // 「算了」= 放弃这条任务，恢复条消失，不写进变更面板（DESIGN §20.5）。本地藏起来，不删记录。
    markResumeDropped(t.id);
    doneHidden.value = true;
    say("好，这次不做 · 记录还在最近任务里");
    return;
  }
  if (resumeLeft.value <= 0) {
    say("恢复窗过了 · 已沉进「最近任务」，去那儿还能接着做");
    return;
  }
  void actFail("retry");
}


const status = computed(() => task.value?.status ?? "idle");
const running = computed(() => status.value === "planning" || status.value === "acting");
const waiting = computed(() => status.value === "waiting");
const closed = computed(
  () => status.value === "done" || status.value === "handoff" || status.value === "failed" || status.value === "paused",
);

/** 卡住了（§20.2）。它不是「收尾」的一种——收尾是它做完了，卡住是它停在半路。
 *  分开一个算符，是因为界面上它们占的位置不同：一个长在进度条的位置，一个是牌。 */
const stalled = computed(() => status.value === "failed");

/** 停在 waiting(ask)：第三张牌（DESIGN §25）。它和审批都是 waiting，靠 waiting_kind 区分。 */
const waitingAsk = computed(() => waiting.value && task.value?.waiting_kind === "ask");
const askState = computed(() => askFor(task.value));
/** 先放着之后界面折叠成恢复条；askingOpen 才是「现在正摊着提问牌」。 */
const askingOpen = computed(() => waitingAsk.value && !!askState.value && !askState.value.later);
/** 进度条这一格被提问牌借走时不再显示（三牌互斥，DESIGN §25.1）。 */
const runVisible = computed(() => running.value || (waiting.value && !waitingAsk.value) || (stalled.value && !resumeExpiredNow.value));
/** 「先放着」之后：牌折叠成恢复条，卡片回到待命。 */
const askLaterState = computed(() => waitingAsk.value && !!askState.value && askState.value.later);
/** 卡片当前正摊着的那道题；全答完时是 null（显示「可以了，我按你答的做」）。 */
const askCur = computed(() => (askingOpen.value && askState.value ? currentQuestion(askState.value) : null));
/** 下一道还没答的题（卡片底部预告）。 */
const askNext = computed(() => (askState.value ? nextUnanswered(askState.value, askCur.value) : null));
/** 恢复条上「等你回答第 N 题」。 */
const askNextNum = computed(() => {
  const st = askState.value;
  if (!st) return 0;
  const q = currentQuestion(st);
  return q ? questionNum(st, q) : st.questions.length;
});
/** 恢复条上还剩几题没答。 */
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
    await load(t.id);
  } catch (e) {
    err.value = String(e);
  }
}
/** 「还有 N 个选项 · 在抽屉里选 ↗」：打开抽屉并滚到提问牌。 */
function openAskAll(): void {
  openAgent();
  showToast("这道题还有选项在抽屉里");
  window.setTimeout(() => {
    document.querySelector(".agent-drawer .ag-ask")?.scrollIntoView({ block: "center" });
  }, 220);
}

const stateLabel = computed(() => {
  if (awayOpen.value) return awayLabel.value;
  if (waitingAsk.value) return askingOpen.value ? "等你回答" : "待命";
  if (running.value) return stream.value.active ? stream.value.label : isWaitingRun.value ? "等待中" : "处理中";
  if (waiting.value) return "待确认";
  if (resumeMode.value) return "停住了";
  // v0.75：满 24 小时就沉进「最近任务」——卡片此刻不再挂着它（状态章回到待命）。
  if (closed.value && resumeExpiredNow.value) return "待命";
  if (status.value === "failed") return "卡住了";
  if (status.value === "handoff") return "交给你了";
  // v0.96：暂停态 paused 在「算了 / 恢复窗已过」之后仍说停住了，不冒充「待命」。
  if (status.value === "paused") return "停住了";
  if (status.value === "done") return "做完了";
  return "待命";
});

/** 走了多久：后端算好给的是中文 span（「2 小时 15 分」），前端只在缺省时兜底。 */
const awaySpan = computed(() => away.value?.span || "");

/** 点「要你」的一行：落到抽屉里那一轮任务上（审批/答提问都在那儿）。 */
function awayRow(n: { id: number }): void {
  // v0.74：从「要你」的一行点进去 → 抽屉先让位给那一轮任务（审批 / 提问牌），
  // 处理完（awayResolved）或点「回到回来块」再回来。卡片自己仍留在这块上。
  awayPeek.value = true;
  focusTask(n.id);
  openAgent();
}

const approval = computed<AgentEvent | null>(() => {
  const list = events.value.filter((e) => e.kind === "approval");
  return list.length ? list[list.length - 1] : null;
});

/** 审批事件里的当次参数。payload 是 JSON 字符串，解坏了就当没有。 */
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

/** 计划：模型写的 3–8 步。step 是已经走到第几步，用它标「正在做」。 */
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

/** 最后一句结论。result 事件就是模型对整件事的收尾发言。 */
const answer = computed(() => {
  const r = events.value.filter((e) => e.kind === "result");
  return r.length ? r[r.length - 1].summary : "";
});


/** 极简 markdown：段落、无序/有序列表、粗体、行内代码。
 *
 * 模型很爱用「- 」列清单，而这里展示的是它唯一的收尾发言——一屏反引号和短横线
 * 会把内容读成日志。只做这四种，不做标题/表格/链接：渲染器越短越好维护，
 * 而人在这里要读的是一次结论，不是一份文档。
 */
function mdToHtml(src: string): string {
  const esc = (t: string) =>
    t.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const inline = (t: string) =>
    esc(t)
      .replace(/\*\*(.+?)\*\*/g, "<b>$1</b>")
      .replace(/`([^`]+)`/g, "<code>$1</code>");
  const out: string[] = [];
  let list: "ul" | "ol" | null = null;
  const closeList = () => {
    if (list) {
      out.push(`</${list}>`);
      list = null;
    }
  };
  for (const raw of src.split(/\r?\n/)) {
    const line = raw.trimEnd();
    const ul = /^\s*[-*·]\s+(.*)$/.exec(line);
    const ol = /^\s*\d+[.)]\s+(.*)$/.exec(line);
    if (ul || ol) {
      const want = ul ? "ul" : "ol";
      if (list !== want) {
        closeList();
        out.push(`<${want}>`);
        list = want;
      }
      out.push(`<li>${inline((ul ?? ol)![1])}</li>`);
      continue;
    }
    closeList();
    if (!line.trim()) {
      out.push('<i class="gap"></i>');
      continue;
    }
    out.push(`<p>${inline(line)}</p>`);
  }
  closeList();
  return out.join("");
}

const answerHtml = computed(() => mdToHtml(answer.value));

/** 会改到东西的工具。完成牌只列这些——「翻了一下待办」不是「做了什么」，
 *  它是过程，过程留给时间线（DESIGN §24.2 三行结果说的是「它动了什么」）。 */
const WRITE_TOOLS = ["todo.create", "todo.update", "note.create", "note.append", "app.launch", "memory.save", "memory.edit", "file.move", "clipboard.pin", "reminder.create", "skill.run"];

/** 收起之后还留着的那块：只显示结论。牌是摘要，这里是全文。 */
const doneHidden = ref(false);
watch(
  () => [task.value?.id, status.value] as const,
  ([id, st], old) => {
    // 换了一轮、或者又开始跑了，就把「收起」复位——它只对刚才那张牌有效。
    if (!old || old[0] !== id || st === "planning" || st === "acting") doneHidden.value = false;
  },
);

type Row = { tool: string; text: string; meta: string; skip?: boolean; hand?: boolean; assume?: boolean };

/** 错误码给人认（DESIGN §20.3「码要短，话要长」）。取不到就写「没成」。 */
function codeOf(e: AgentEvent): string {
  const p = payloadOf(e).result?.error;
  const code = String(p?.code ?? "").trim();
  return code || "没成";
}

/** 同一个工具跑了几次只留最后一次：中间那两次失败又重试成功，牌上不该留两行。
 *  但如果最后一次就是失败，那这一行就该是「没做成」——那是结果，不是过程。 */
function dedupe(pick: (e: AgentEvent) => boolean): Row[] {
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

const writeRows = computed<Row[]>(() =>
  dedupe((e) => WRITE_TOOLS.includes(e.tool as string)),
);

/** 一件只读任务（「今天还有什么没做完」）什么都没写，可是它也做了事。
 *  这时候牌上照样要列——列的就不是「动了什么」，而是「查了什么、查到没有」。
 *  空着的牌会让人以为它没干活，而它其实翻了五处。 */
const readRows = computed<Row[]>(() =>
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

/** 按假设做的那些题（DESIGN §25.4）：完成牌上多一行琥珀，紧跟在结果行后面。 */
const assumeRows = computed<Row[]>(() =>
  events.value
    .filter((e) => e.kind === "guessed" || e.kind === "assumed")
    .map((e) => ({ tool: "assume", text: e.summary, meta: "按假设", assume: true })),
);

/** 计划里没走到的步。交回给你的时候，它们是「还能从这儿接」的入口。 */
const leftSteps = computed<string[]>(() => {
  if (!plan.value.length) return [];
  const cur = Math.max(0, (task.value?.step ?? 1) - 1);
  return plan.value.slice(cur);
});

const doneKind = computed<"ok" | "part" | "hand">(() => {
  if (status.value === "handoff") return "hand";
  return writeRows.value.some((r) => r.skip) ? "part" : "ok";
});

const done = computed(() => {
  if (!closed.value || status.value === "failed" || status.value === "paused") return null;
  // v0.75：被叫停（或关窗打断）的 handoff / paused 走虚线恢复条，不再借完成牌「交给你了」——恢复窗过了才回到普通收尾。
  if (resumeKind.value) return null;
  const okRows = writeRows.value.filter((r) => !r.skip);
  const badRows = writeRows.value.filter((r) => r.skip);
  let rows: Row[] = [];
  if (doneKind.value === "hand") {
    rows = [
      ...okRows.slice(-1),
      ...leftSteps.value.map((s) => ({ tool: "", text: s, meta: "交给你", hand: true })),
    ];
    if (rows.length < 2) rows = readRows.value.slice(-3);
  } else if (doneKind.value === "part") {
    rows = [...okRows, ...badRows];
  } else {
    rows = okRows.length ? okRows : readRows.value;
  }
  rows = [...rows, ...assumeRows.value].slice(-3);
  const okN = rows.filter((r) => !r.skip && !r.hand && !r.assume).length;
  return {
    kind: doneKind.value,
    title: task.value?.goal ?? "",
    summary: answer.value,
    rows,
    counts:
      doneKind.value === "hand"
        ? `剩下 ${leftSteps.value.length || rows.length}`
        : okRows.length
          ? `${okN}/${rows.length}`
          : `${task.value?.step ?? 0} 步`,
  };
});

/** 有队列时牌上多一条倒计时（§24.4）：虚线上边，右侧倒数。
 *  3 秒是后端留的让位时间——牌先站住，队首再接手。 */
const nextIn = ref(0);
let nextTimer = 0;
function tickNext(): void {
  nowMs.value = Date.now();
  const t = task.value;
  if (!t || !qHead.value) {
    nextIn.value = 0;
    return;
  }
  const left = 3 - Math.floor((Date.now() - t.updated_at) / 1000);
  nextIn.value = Math.max(0, left);
}

const doneVisible = computed(() => !!done.value && !doneHidden.value && !resumeMode.value && !resumeExpiredNow.value);

/** 卡住时那张卡说什么（§20.3）。
 *
 *  码来自后端 agent_tasks.error（fail() 写的），原文是 result 事件——
 *  认得出码就给标题，认不出就把原文当说明。绝不吞掉原因。
 */
/** v0.76：最后一条 failure 事件的时刻——用来判断人是不是在这次停了之后去改过模型配置。 */
const lastFailAt = computed<number | null>(() => {
  for (let i = events.value.length - 1; i >= 0; i--) if (events.value[i].kind === "failure") return events.value[i].created_at ?? null;
  return null;
});
const fail = computed(() => {
  if (!stalled.value) return null;
  const t = task.value;
  const total = plan.value.length || MAX_STEPS;
  return failViewAfter(t?.error ?? "", {
    steps: t?.step ?? 0,
    total,
    // 原文就是收尾那句（result 事件）——码只用来换标题，不用来藏原因。
    raw: answer.value,
  }, { sameStreak: failStreak(events.value, t?.error ?? ""), modelFixed: modelFixedSince(modelBumpedAt.value, lastFailAt.value) });
});

/** 「不用了 / 稍后 / 算了」：把卡住的那块收起来，但记录还在（§20.3 没有「关掉就没了」）。
 *  换一轮或又开始跑时自动复位——收起只对刚才那张卡有效。 */
const failHidden = ref(false);
/** 已经落进事件流的 failure 条数：每次重试/换做法又停一次，它都会 +1（即使这一停快到
 *  界面没来得及看到 planning 那一刻）——失败块必须重新露面，不能因为「收起过」就一直藏着。 */
const failCount = computed(() => events.value.filter((e) => e.kind === "failure").length);
watch(
  () => [task.value?.id, status.value, failCount.value] as const,
  ([id, st, n], old) => {
    if (!old || old[0] !== id || st === "planning" || st === "acting" || (old && n > old[2])) failHidden.value = false;
  },
);
const failVisible = computed(() => !!fail.value && !failHidden.value && !resumeExpiredNow.value);

/** v0.76 失败三步收口（PRODUCT §19.3）：失败块不只说原因，还要说「还留着什么」——
 *  已完成几步、这一趟做成几件（工具名）、同一个原因停了几次。数字来自事件流，不编造。 */
const kept = computed(() => keepInfo(events.value, task.value?.step ?? 0, task.value?.error ?? ""));
const impact = computed(() => failImpact(kept.value, plan.value.length || MAX_STEPS));
/** 这一趟是「接着做」起来的就留一条回执：已从第 N 步接着做 · 前面 N 步不重跑。 */
const resumeBack = computed(() => resumeEcho(events.value));

/** 卡住卡上的三个动作。retry 走 agent_resume（后端把这一轮从停下的地方点起来），
 *  settings 把设置窗开到 Agent 页，其余是「先不弄了」。 */
/** v0.93：失败块的回滚入口（PRODUCT §13.3）。这一轮真正落进变更表的写操作有几处，由 change_list 说话；
 *  有可撤销的就在失败块底部多一个按钮，按任务整组撤回（与变更面板同一个 change_undo_task）。
 *  没做成任何写操作、或全都撤过了，就什么也不显示——不编数字。 */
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
watch(failVisible, (v) => { if (v) void loadFailWrites(); else failWritesNow.value = { undoable: 0, total: 0, undone: 0, ids: [] }; });
async function undoFailWrites(): Promise<void> {
  const t = task.value;
  if (!t || undoBusy.value || failWritesNow.value.undoable <= 0) return;
  undoBusy.value = true;
  try {
    const n = await invoke<number>("change_undo_task", { task_id: t.id });
    await loadFailWrites();
    await load(t.id);
    say(failUndoToast(n, failWritesNow.value.undoable));
  } catch (e) {
    say("撤回失败：" + String(e).replace(/^Error: /, ""));
  } finally {
    undoBusy.value = false;
  }
}

async function actFail(key: string): Promise<void> {
  const t = task.value;
  if (key === "settings") {
    askSettings("agent");
    say("去设置 · 填 Key 或改地址，回来点「接着做」");
    return;
  }
  if (key === "drop" || key === "later") {
    failHidden.value = true;
    say("好，这次就到这儿 · 记录还在变更里");
    return;
  }
  if (!t) return;
  try {
    if (key === "retry_alt") {
      // v0.70：换一条路再试——已完成的步不重跑；输入框里正好写了话就一并带过去。
      const note = draft.value.trim();
      await invoke("agent_resume_alt", { id: t.id, note: note || undefined });
      draft.value = "";
      failHidden.value = true;
      say("换个做法 · 前面 " + t.step + " 步不用重来" + (note ? " · 带上你这句话" : ""));
      await load(t.id);
      return;
    }
    await invoke("agent_resume", { id: t.id });
    failHidden.value = true;
    say(retryNote(t.step));
    await load(t.id);
  } catch (e) {
    say(String(e));
  }
}

function actDone(k: "again" | "more" | "close" | "fix" | "plan"): void {
  if (k === "plan") {
    openAgent();
    say("计划在抽屉里 · 点任一步可以自己接手");
    return;
  }
  if (k === "again") {
    const g = task.value?.goal ?? "";
    doneHidden.value = true;
    if (g) {
      draft.value = g;
      void send();
    }
    return;
  }
  if (k === "close") {
    doneHidden.value = true;
    say(nextIn.value > 0 ? "收起了 · 马上接着跑" : "收起了 · 记录还在变更与时间线里");
    return;
  }
  // more / fix：牌收起，光标落回输入框——下一句话从这儿接上，不用重开一轮。
  doneHidden.value = true;
  say(k === "fix" ? "从没成的那步接着说就行 · 前面几步不用重来" : "继续说 · 这轮的结论我留着");
  requestAnimationFrame(() => {
    document.querySelector<HTMLInputElement>(".agent-card .input input")?.focus();
  });
}

/** 末三条动作当时间线。router 是内部状态、result 已经在简报里了，都不重复显示。 */
const timeline = computed(() =>
  events.value.filter((e) => e.kind !== "router" && e.kind !== "result").slice(-3).map((e) => failLineOf(e)),
);

const progress = computed(() => {
  const t = task.value;
  if (!t) return 0;
  // 卡住时进度条是墓碑，不是「完成度」（§20.3）：停在 3/4 就该看起来停在四分之三。
  // 前面一律不封顶到 100——满格的红条读起来是「做完了」，和旁边的「卡住了」打架。
  if (stalled.value) {
    const total = plan.value.length || MAX_STEPS;
    return Math.max(4, Math.min(100, Math.round((t.step / total) * 100)));
  }
  if (closed.value) return 100;
  return Math.min(96, Math.round((t.step / MAX_STEPS) * 100));
});

function clockOf(ms: number): string {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

async function load(id: number): Promise<void> {
  try {
    const d = await invoke<AgentDetail>("agent_detail", { id });
    task.value = d.task;
    events.value = d.events;
    live.value = d.live ?? null;
  } catch (e) {
    err.value = String(e);
  }
}

/** 接上「上次说到哪」。
 *
 * 两种情况：后端正等着人点头（刷新后审批不能丢），或者上一轮已经收尾
 * （重开窗口时应该看得见它说了什么，而不是一张全新的待命脸）。
 * 一天以前的旧结论不再往回捞——那时候人已经不在意了。
 */
async function loadQueue(): Promise<void> {
  try {
    queue.value = await invoke<QueueState>("queue_state");
  } catch {
    queue.value = null;
  }
}

/** 队列的三个动作。都要重读一次——位置是算出来的，本地改一半会和真身对不上。 */
async function qStart(): Promise<void> {
  const it = qHead.value;
  if (!it) return;
  try {
    await invoke("queue_handle", { id: it.id });
    say(`接着跑：${it.goal}`);
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

async function qPark(): Promise<void> {
  const it = qHeld.value[0];
  if (!it) return;
  try {
    await invoke("queue_park", { id: it.id });
    say("先放着 · 24 小时内还能接着做");
    await loadQueue();
  } catch (e) {
    say(String(e));
  }
}

async function attach(): Promise<void> {
  try {
    const id = await invoke<number | null>("agent_running");
    if (id) {
      await load(id);
      busy.value = running.value;
      return;
    }
    // v0.75：agent_recent 后端只回「未收尾或 24 小时内收尾」的；这里再按同一个 TTL 兜一次底。
    const recent = await invoke<AgentTask[]>("agent_recent", { limit: 1 });
    const last = recent?.[0];
    if (last && (last.status === "planning" || last.status === "acting" || last.status === "waiting" || Date.now() - last.updated_at < RESUME_TTL_MS)) await load(last.id);
  } catch {
    /* 旧版后端没有这条命令时安静跳过 */
  }
}

async function send(): Promise<void> {
  const t = draft.value.trim();
  if (!t || running.value) return;
  draft.value = "";
  err.value = "";
  busy.value = true;
  try {
    const out = await invoke<SubmitOut>("agent_start", { goal: t, trigger: "manual" });
    if (out.status === "queued") {
      // 排队了：卡片上立刻出现队列条，并说清排在第几位（§23.5 文案表）。
      say(out.message);
      await loadQueue();
      return;
    }
    if (out.task) {
      task.value = out.task;
      events.value = [];
      await load(out.task.id);
    }
    await loadQueue();
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function decide(action: "allow" | "always" | "forever" | "skip"): Promise<void> {
  const t = task.value;
  if (!t || !waiting.value) return;
  try {
    await invoke("agent_approve", {
      id: t.id,
      call_id: ask.value.callId,
      action,
      confirm_text: ask.value.confirm ? confirmInput.value.trim() : undefined,
    });
    // v0.74（ARCHITECTURE §24.5）：回来块「要你」的一条被处理掉 → 就地把它从要你移到做完，
    // 不重新查全量；卡片与抽屉读的是同一份 lib/away 状态，两边同时更新。
    awayResolved(t.id);
    await load(t.id);
  } catch (e) {
    err.value = String(e);
  }
}

async function stop(): Promise<void> {
  const t = task.value;
  if (!t || !running.value) return;
  try {
    await invoke("agent_stop", { id: t.id });
    await load(t.id);
  } catch (e) {
    err.value = String(e);
  }
}

/** v0.72 等待中的两个动作：再等等（把这一步的截止时刻往后延 15 秒，最多等到开始后 60 秒）
 *  与 中断（就是停止：交回给你，可以马上接着做；晚到的回话不再认领）。 */
async function actWait(key: string): Promise<void> {
  const t = task.value;
  if (!t) return;
  nowMs.value = Date.now();
  if (key === "cancel") {
    try {
      await invoke("agent_stop", { id: t.id });
      await load(t.id);
    } catch (e) {
      err.value = String(e);
    }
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

/** 别处起了一轮（抽屉里发的话、到点的晨间简报），卡片要跟上。
 *
 * 只复查自己那一条是不够的：定时任务是后台起的，卡片停在上一轮的结论上，
 * 就会「明明有人在干活，界面写着做完了」。所以先问有没有在跑的，
 * 有且不是当前那条就切过去；没有才刷新自己。
 */
async function follow(): Promise<void> {
  const runningId = await invoke<number | null>("agent_running").catch(() => null);
  if (runningId && runningId !== task.value?.id) {
    await load(runningId);
    busy.value = running.value;
    return;
  }
  if (runningId) {
    await load(runningId);
    return;
  }
  const id = task.value?.id;
  if (id) await load(id);
  else await attach();
}

let off: (() => void) | null = null;

let tickTimer = 0;

onMounted(async () => {
  await attach();
  await loadQueue();
  tickNext();
  tickTimer = window.setInterval(tickNext, 500);
  off = await onChange("agent", () => {
    void follow();
    void loadQueue();
    tickNext();
    if (failVisible.value) void loadFailWrites();
  });
});

onUnmounted(() => {
  if (off) off();
  clearInterval(tickTimer);
  clearTimeout(flashTimer);
});

// 命令面板里按「问 Agent」会走到这里。immediate 是必要的：从别的页跳回总览时
// 卡片是刚挂载的，如果只监听变化，那句话就丢了。
watch(
  pendingAsk,
  (t) => {
    if (!t) return;
    draft.value = t;
    void send();
    pendingAsk.value = null;
  },
  { immediate: true },
);
</script>

<template>
  <article
    class="card agent-card"
    :class="{
      'has-queue': hasQueue,
      resume: resumeMode,
      done: doneVisible,
      stalled: stalled && failVisible,
      approving: waiting && !!approval && !waitingAsk,
      away: awayOpen,
      asking: askingOpen,
      'ask-later': askLaterState,
    }"
  >
    <header>
      <span class="orb" :class="{ live: running }" />
      <h3 title="看全部" class="title" @click="openAgent()">Helm Agent</h3>
      <span
        class="state"
        :class="isWaitingRun ? 'wait' : stream.active ? 'live' : awayOpen ? 'away' : waitingAsk ? (askingOpen ? 'ask' : 'idle') : status"
      ><i />{{ stateLabel }}</span>
    </header>

    <!-- 回来块（DESIGN §26）：用户回到屏幕前的第一次交代。
         它出现时进度条、简报、建议、审批全部让位——这一屏只回答「我走开时发生了什么」。
         没有要你的事就 4 秒自己收起；有要你的事就不倒计时，人得先看见。 -->
    <div
      v-if="awayOpen && awayReport"
      class="agent-away"
      @mouseenter="awayHover(true)"
      @mouseleave="awayHover(false)"
    >
      <div class="aw-top">
        <b>你走开时 · {{ awaySpan }}</b>
        <span @click="openAgent()">看 {{ awayTotal }} 件 ›</span>
      </div>
      <div class="aw-mid">
        <template v-if="awayNeed.length">
          <div v-for="(n, i) in awayNeed.slice(0, 2)" :key="n.id" class="aw-need">
            <span class="tool">{{ n.tool }}</span>
            <span>{{ n.text }}</span>
            <button @click="awayRow(n)">{{ n.label || "处理" }}</button>
          </div>
          <div v-if="awayNeed.length > 2" class="aw-note">
            还有 {{ awayNeed.length - 2 }} 件要你 · 都在抽屉里
          </div>
        </template>
        <div v-else class="aw-need none">
          <span class="ok">✓</span>
          <span>没有要你处理的 —— 它自己收好了</span>
        </div>
      </div>
      <div class="aw-foot">
        <span>做完 <b>{{ awayDone.length }}</b> · 挡下 <b>{{ awayHeld.length }}</b></span>
        <span v-if="!awayNeed.length" class="auto">{{ awayLeft }} 秒后自己收起</span>
      </div>
    </div>

    <!-- 正在跑的那一块：进度 + 停止。它不跟着简报一起让位——
         有队排在后面的时候，更需要知道「现在在跑什么、还要多久」（DESIGN §23.2 只让简报让位）。 -->
    <!-- 跑着 / 等点头 / 停在半路：三种都在这个位置。
         卡住时进度条不消失——它是墓碑，说明停在哪一步（§20.3）。 -->
    <div v-if="runVisible && !resumeMode" class="run" :class="{ stalled, waiting: isWaitingRun, live: stream.active }">
      <div class="task">
        <span class="dot" />
        <span class="goal">{{ task?.goal }}</span>
        <button v-if="running" class="stop" title="停下" @click="stop">停止</button>
      </div>
      <div class="bar" :class="{ still: stalled }"><i :style="{ width: progress + '%' }" /></div>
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
      <div class="meta">
        <span v-if="stalled">停在第 {{ Math.min(task?.step ?? 0, MAX_STEPS) }} 步</span>
        <span v-else>第 {{ Math.min(task?.step ?? 0, MAX_STEPS) }} 步<template v-if="task?.budget_tokens"> · {{ ((task?.used_tokens ?? 0) / 1000).toFixed(1) }}k / {{ Math.round((task?.budget_tokens ?? 0) / 1000) }}k token</template></span>
        <span v-if="plan.length">{{ plan.length }} 步计划</span>
      </div>
      <div v-if="resumeBack && !closed" class="r-echo" data-echo role="status">
        <i />{{ resumeBack.text }}
      </div>
    </div>

    <!-- 提问牌（DESIGN §25）：卡片一题一屏。三牌互斥——它在时进度条、失败、完成牌都让位。
         「先放着」之后折叠成恢复条，状态章回到待命。 -->
    <div v-if="askingOpen && askState" class="ask">
      <div class="as-ctx">目标 · <b>{{ askState.goal }}</b></div>
      <template v-if="askCur">
        <div v-for="a in answeredRows(askState, askCur)" :key="a.id" class="as-ans">
          <i>✓</i><span>Q{{ a.num }}</span><b :title="a.text">{{ a.text }}</b>
        </div>
        <div class="as-top">
          <span class="as-mark">?</span>
          <b :title="askCur.question">{{ askCur.question }}</b>
          <span v-if="askCur.multi" class="as-multi">可多选</span>
          <span class="as-n">{{ questionNum(askState, askCur) }}/{{ askState.questions.length }}</span>
        </div>
        <div class="as-opts">
          <button
            v-for="(o, i) in askCur.options.slice(0, 3)"
            :key="o.label"
            class="as-opt"
            :class="{ on: isPicked(askState, askCur.id, o.label) }"
            @click="askPick(askCur.id, o.label)"
          >
            <i>{{ i + 1 }}</i>
            <span>{{ o.label }}</span>
            <em v-if="o.note">{{ o.note }}</em>
          </button>
          <button
            v-if="askCur.options.length > 3"
            class="as-more"
            @click="openAskAll()"
          >还有 {{ askCur.options.length - 3 }} 个选项 · 在抽屉里选 ↗</button>
        </div>
        <div class="as-foot">
          <button v-if="askCur.multi" @click="askDoneMulti()">选好了</button>
          <button v-else-if="askState.allowAssume" @click="askGuessAll()">按最可能的来</button>
          <button @click="askLaterNow()">先放着</button>
        </div>
        <div v-if="askNext" class="as-next">
          <span><i>还有 {{ askNext.count }} 题</i>{{ askNext.q.question }}</span>
        </div>
      </template>
      <template v-else>
        <div v-for="a in answeredRows(askState, null)" :key="a.id" class="as-ans">
          <i>✓</i><span>Q{{ a.num }}</span><b :title="a.text">{{ a.text }}</b>
        </div>
        <div class="as-top">
          <span class="as-mark">?</span>
          <b>可以了，我按你答的做</b>
          <span class="as-n">{{ askState.questions.length }}/{{ askState.questions.length }}</span>
        </div>
        <div class="as-foot">
          <button @click="askSubmitNow()">就这样 · 继续</button>
          <button @click="askLaterNow()">先放着</button>
        </div>
      </template>
    </div>

    <!-- 先放着的恢复条：任务停在等你的那一步，回来点「接着做」直接回到这道题。 -->
    <div v-if="askLaterState && askState" class="ask-resume">
      <div class="ars-l">
        <b>接着做：{{ askState.goal }}</b>
        <span v-if="askLeft">{{ askState.title }} · 等你回答第 {{ askNextNum }} 题，还剩 {{ askLeft }} 题</span>
        <span v-else>答案都填好了 · 点开确认一下就继续</span>
      </div>
      <div class="ars-a">
        <button @click="askReopenNow()">接着做</button>
        <button class="ghost" @click="askDropNow()">算了</button>
      </div>
    </div>

    <!-- 卡住了（DESIGN §20.3）：说清发生了什么、还剩什么、可以点哪个。
         它只在「结束了但不好」时出现——等到一半不算卡住，那时候不该给重试。 -->
    <!-- v0.75 恢复条（DESIGN §20.5 / PRODUCT §19.5）：中断的 handoff 与失败的 failed（点了「不用了」后）
         在 24 小时恢复窗内长成这条虚线；主标题固定「接着做：<任务名>」，副行写清停在哪、已完成几步、还能恢复多久。 -->
    <div v-if="resumeMode" class="resume-bar" data-resume role="status" aria-live="polite">
      <div class="ars-l">
        <b>接着做：{{ task?.goal }}</b>
        <span>{{ resumeLine }}</span>
      </div>
      <div class="ars-a">
        <button @click="actResume(false)">接着做</button>
        <button class="ghost" @click="actResume(true)">算了</button>
      </div>
    </div>

    <div v-if="failVisible && fail" class="fail">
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

    <!-- 完成牌（DESIGN §24.2）：进度条消失的地方长出结果，视线不重新找。
         三档只差三处——容器色、状态章、第一个动作；它说「做了什么」，不说「完成了」。 -->
    <div v-else-if="doneVisible && done" class="dn" :class="done.kind">
      <div class="dn-top">
        <span class="dn-dot" />
        <b>{{ done.title }}</b>
        <span class="dn-n">{{ done.counts }}</span>
      </div>
      <p v-if="done.summary">{{ done.summary.split("\n")[0].replace(/^[-*#\s]+/, "").replace(/\*\*/g, "") }}</p>
      <div v-if="done.rows.length" class="dn-list">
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
        <button
          v-if="done.kind === 'ok'"
          @click="actDone('again')"
        >再来一次</button>
        <button v-else-if="done.kind === 'part'" @click="actDone('fix')">补上这步</button>
        <button v-else @click="actDone('plan')">看完整计划</button>
        <button class="ghost" @click="actDone('more')">还差一点</button>
        <button class="ghost" @click="actDone('close')">
          {{ done.kind === 'hand' ? '我自己来' : done.kind === 'part' ? '先这样' : '收起' }}
        </button>
      </div>
      <!-- 有下一件在等：摘要让位，底部多一条倒计时（§24.4）。虚线，因为它还没发生。 -->
      <div v-if="nextIn > 0 && qHead" class="dn-next">
        <span>接着跑：{{ qHead.goal }}</span>
        <b>{{ nextIn > 0 ? nextIn + " 秒" : "现在" }}</b>
      </div>
    </div>

    <!-- 简报：没在跑的时候，这里放今天的一句话 / 上一轮的结论 -->
    <div v-else-if="!resumeMode" class="brief">
      <template v-if="closed && !resumeExpiredNow">
        <span class="lbl">{{ clockOf(task!.updated_at) }} · {{ stateLabel }}</span>
        <div class="said" v-html="answerHtml || '做完了'" />
      </template>

      <!-- v0.77 空态（DESIGN §19.5 ④）：今天还没有任务 → 一句话 + 人话解释；动作就是下面三个 chip。 -->
      <template v-else>
        <span class="lbl">{{ clockOf(Date.now()) }} · 待命</span>
        <b class="empty-t">今天还没有任务</b>
        <p class="empty-d">说一句话，或者等 08:30 的简报。</p>
      </template>
    </div>

    <!-- 审批：影响范围要写清楚（AGENT §7「高风险动作带影响范围」） -->
    <div v-if="waiting && approval && !waitingAsk" class="approve">
      <div class="ap-head">
        <span>待你确认</span>
        <code v-if="ask.tool" class="tchip">{{ ask.tool }}</code>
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

    <!-- 队列条（DESIGN §23.2）：一行虚线，只显示队首那一个，点开抽屉。
         虚线而不是实线，因为它表示「还没发生」——正在跑的那条进度是实心的。 -->
    <div
      v-if="hasQueue"
      class="queue"
      :class="{ hold: !qHead && qHeld.length }"
      @click="openAgent()"
    >
      <span class="qn">{{ qHead ? "排队 " + qItems.length : "降级 " + qHeld.length }}</span>
      <b>{{ qHead ? qHead.goal : qHeld[0]?.goal }}</b>
      <span class="qm">
        <template v-if="!qHead && qHeld.length">先放着</template>
        <template v-else-if="qItems.length > 1">+{{ qItems.length - 1 }}</template>
        <template v-else>开始 ›</template>
      </span>
    </div>
    <div v-if="flash" class="qflash">{{ flash }}</div>

    <!-- 时间线：最近三步。文案就是 summary，工具 chip 跟在动作后面 -->
    <ol v-if="timeline.length && (running || waiting) && !askingOpen" class="tl">
      <li v-for="l in timeline" :key="l.event.id" :class="[l.event.kind, { 'has-kept': !!l.kept }]">
        <span class="t">{{ clockOf(l.event.created_at) }}</span>
        <span class="s">{{ l.event.summary }}<em v-if="l.kept" class="tkept" data-kept>· {{ l.kept }}</em></span>
        <code v-if="l.event.tool" class="tchip" :class="{ err: l.event.kind === 'error' }">{{ l.event.tool }}</code>
      </li>
    </ol>

    <p v-if="err" class="err">{{ err }}</p>

    <div class="input">
      <span class="pm">›</span>
      <input
        ref="cardInput"
        v-model="draft"
        :placeholder="running ? '正在做，等它说完…' : (stalled || resumeMode) ? '接着说一句，或者点上面「接着做」' : '让 Helm 做点什么…'"
        spellcheck="false"
        :disabled="running"
        @keydown.enter="send"
      />
      <button :disabled="!draft.trim() || running" @click="send">↑</button>
    </div>
    <!-- 卡住时收起三个 chip（§20.3）：同一时刻只留一组动作，否则人要先分辨哪个是真的。
         收起不是删掉——输入框还在，说不清的目标照样能直接说。 -->
    <div v-if="!stalled && !resumeMode" class="chips">
      <button @click="suggest('帮我把今天的事理一下')">规划今天</button>
      <button @click="suggest('整理一下最近的剪贴板')">整理剪贴板</button>
      <button @click="suggest('这周还有什么没做的')">这周还差什么</button>
    </div>
    <!-- 卡片只放「此刻」，全部摊开在抽屉里（DESIGN §23.2）。
         入口放在底部而不是标题右侧：标题行已经有状态胶囊，再加一个按钮会把
         「它在做什么」挤成次要信息。 -->
    <button class="all" @click="openAgent()">
      看全部<span v-if="events.length > 3">· {{ events.length }} 条</span>
      <i>↗</i>
    </button>
  </article>
</template>

<style scoped>.queue {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 6px;
  padding: 4px 7px;
  border: 1px dashed rgb(var(--tint-rgb) / .14);
  border-radius: 7px;
  background: rgb(var(--tint-rgb) / .012);
  cursor: pointer;
  transition: .12s;
}

.queue:hover {
  border-color: rgb(var(--lime-rgb) / .3);
  background: rgb(var(--lime-rgb) / .03);
}

.queue .qn {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  letter-spacing: .02em;
  color: var(--cyan-fg);
  border: 1px solid rgb(var(--cyan-rgb) / .24);
  background: rgb(var(--cyan-rgb) / .06);
  border-radius: 3px;
  padding: 0 3px;
}

.queue b {
  flex: 1;
  min-width: 0;
  font-weight: 400;
  font-size: 9px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.queue .qm {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}

.queue.hold {
  border-color: rgb(var(--amber-rgb) / .26);
  background: rgb(var(--amber-rgb) / .04);
}

.queue.hold .qn {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / .28);
  background: rgb(var(--amber-rgb) / .07);
}

.queue.hold b {
  color: var(--amber-fg);
}

.card.has-queue .brief,.card.has-queue .chips {
  display: none;
}

.card.done .input,.card.stalled .input {
  margin-top: auto;
}

/* v0.81 干跑：卡片很矮（约 293px），审批 + 干跑清单必须整块留在卡里。
   审批态收起简报与建议 chip（它们不是「此刻」），把位置让给审批块；批准/跳过后自动回来。 */
.card.approving .brief,.card.approving .chips {
  display: none;
}
.card.approving .run {
  padding: 6px 10px;
}
.card.approving .approve {
  margin-top: 6px;
  max-height: 168px;
  overflow-y: auto;
}
.card.approving .approve p {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  margin-top: 3px;
}
.card.approving .drybox {
  margin-top: 4px;
  padding: 4px 7px 5px;
}
.card.approving .dry-lines {
  margin-top: 2px;
  gap: 1px;
}
.card.approving .dry-lines li {
  font-size: 8.5px;
  line-height: 1.45;
}

.card.away .agent-away {
  flex: 1 1 auto;
  justify-content: flex-start;
  margin-bottom: 0;
  gap: 7px;
  padding: 10px 11px;
}

.agent-away {
  flex: 0 0 auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 6px 8px;
  border: 1px solid rgb(var(--tint-rgb) / .09);
  background: rgb(var(--tint-rgb) / .022);
  border-radius: 8px;
  margin-bottom: 6px;
  text-align: left;
  animation: away-in .18s ease-out;
}

@keyframes away-in {
  0% {
    opacity: 0;
    transform: translateY(6px);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

.agent-away:hover {
  border-color: rgb(var(--tint-rgb) / .16);
  background: rgb(var(--tint-rgb) / .04);
}

.aw-top {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.aw-top b {
  flex: 1;
  min-width: 0;
  font-size: 9.5px;
  font-weight: 500;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.aw-top span {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  flex: 0 0 auto;
  cursor: pointer;
}

.aw-top span:hover {
  color: var(--muted);
}

.aw-mid {
  display: flex;
  flex-direction: column;
  gap: 6px;
  justify-content: center;
  flex: 1 1 auto;
  min-height: 0;
}

.aw-foot {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: auto;
  padding-top: 6px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .09);
  font-family: var(--mono);
  font-size: 7.5px;
  color: rgb(var(--tint-rgb) / .22);
}

.aw-foot b {
  font-weight: 400;
  color: rgb(var(--tint-rgb) / .36);
}

.aw-foot .auto {
  margin-left: auto;
  color: rgb(var(--tint-rgb) / .28);
}

.aw-note {
  font-family: var(--mono);
  font-size: 7.5px;
  color: rgb(var(--tint-rgb) / .26);
}

.aw-need {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}

.aw-need .tool {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--cyan-fg);
  flex: 0 0 auto;
}

.aw-need>span:nth-child(2) {
  flex: 1;
  min-width: 0;
  font-size: 10.5px;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.aw-need button {
  font-size: 8.5px;
  padding: 1px 6px;
  border-radius: 4px;
  border: 1px solid rgb(var(--amber-rgb) / .28);
  color: var(--amber-fg);
  flex: 0 0 auto;
}

.aw-need button:hover {
  background: rgb(var(--amber-rgb) / .1);
}

.aw-need.none {
  border-top: 0;
  gap: 7px;
  color: var(--muted);
  font-size: 10px;
}

.aw-need .ok {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--accent-fg);
  opacity: .8;
  flex: 0 0 auto;
}

.qflash {
  flex: none;
  margin-top: 5px;
  font-size: 8.5px;
  color: var(--accent-fg);
  animation: fade .18s ease;
}

.fail {
  flex: none;
  display: flex;
  flex-direction: column;
  margin-bottom: 5px;
  padding: 7px 9px;
  border: 1px solid rgb(var(--red-rgb) / .22);
  border-radius: 8px;
  background: rgb(var(--red-rgb) / .05);
  animation: fade .18s ease;
}

.f-top {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  font-size: 9.5px;
  color: var(--text);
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
  font-weight: 500;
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
  margin: 3px 0 6px;
  font-size: 8.5px;
  line-height: 1.55;
  color: var(--faint);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.f-acts {
  display: flex;
  gap: 4px;
}

.fi-keep {
  list-style: none;
  margin: 0 0 6px;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 8.5px;
  line-height: 1.5;
  color: var(--text);
}

.fi-keep li {
  position: relative;
  padding-left: 9px;
}

.fi-keep li:before {
  content: "";
  position: absolute;
  left: 1px;
  top: 4px;
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: rgb(var(--red-rgb) / .75);
}

.r-echo {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 4px;
  font-size: 8.5px;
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

.f-acts button {
  font-size: 8px;
  padding: 3px 8px;
  border-radius: 4px;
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

.f-acts button.ghost:hover {
  background: rgb(var(--tint-rgb) / .05);
}

/* v0.93：失败块底部的撤回入口——和失败同色系但更安静，像一个可选的退路。 */
.f-undo {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 6px;
  padding-top: 6px;
  border-top: 1px dashed rgb(var(--red-rgb) / .18);
}

.fu-n {
  flex: 1;
  min-width: 0;
  font-size: 8px;
  line-height: 1.5;
  color: var(--muted);
}

.fu-b {
  flex: none;
  font-size: 8px;
  padding: 3px 8px;
  border-radius: 4px;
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

.run.live {
  background: rgb(var(--lime-rgb) / .06);
  border-color: rgb(var(--lime-rgb) / .26);
}

.run.waiting {
  background: rgb(var(--amber-rgb) / .05);
  border-color: rgb(var(--amber-rgb) / .22);
}

.run.waiting .dot {
  background: var(--amber);
  box-shadow: 0 0 7px rgb(var(--amber-rgb) / .7);
}

.run.waiting .goal {
  color: var(--amber-fg);
}

.run.waiting .bar i {
  background: linear-gradient(90deg,var(--amber),rgb(var(--amber-rgb) / .4));
}

.run.waiting .meta {
  color: var(--amber-fg);
}

.wait-note {
  margin-top: 8px;
  padding: 7px 8px;
  border-radius: 8px;
  border: 1px solid rgb(var(--amber-rgb) / .2);
  background: rgb(var(--amber-rgb) / .045);
}

.wn-top {
  display: flex;
  align-items: center;
  gap: 6px;
}

.wn-code {
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: .04em;
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb) / .28);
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
  margin: 4px 0 6px;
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
  padding: 3px 9px;
  border-radius: 5px;
  border: 1px solid rgb(var(--amber-rgb) / .3);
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

.run.stalled {
  background: rgb(var(--red-rgb) / .035);
  border-color: rgb(var(--red-rgb) / .18);
}

.run.stalled .dot {
  background: var(--red);
  box-shadow: 0 0 7px rgb(var(--red-rgb) / .7);
  animation: none;
}

.run.stalled .goal {
  color: var(--red-fg);
}

.run.stalled .bar i {
  background: linear-gradient(90deg,var(--red),rgb(var(--red-rgb) / .35));
}

.run.stalled .meta {
  color: var(--red-fg);
}

.dn {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 3px;
  margin-bottom: 5px;
  padding: 6px 8px;
  border: 1px solid rgb(var(--lime-rgb) / .2);
  border-radius: 8px;
  background: rgb(var(--lime-rgb) / .04);
  animation: fade .18s ease;
}

.dn-dot {
  flex: none;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--lime);
  box-shadow: 0 0 7px rgb(var(--lime-rgb) / .6);
}

.dn-top {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.dn-top b {
  flex: 1;
  min-width: 0;
  font-weight: 500;
  font-size: 10px;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.dn-n {
  flex: none;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}

.dn p {
  margin: 0;
  font-size: 8.5px;
  line-height: 1.5;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.dn-list {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-top: 1px;
}

.dn-row {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  font-size: 8px;
  color: var(--faint);
}

.dn-row code {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--cyan-fg);
}

.dn-row span {
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.dn-row.skip span {
  text-decoration: line-through;
  opacity: .6;
}

.dn-row.skip b {
  color: var(--red-fg);
}

.dn-row.assume {
  cursor: pointer;
}

.dn-row.assume code {
  color: var(--amber-fg);
}

.dn-row.assume span {
  color: rgb(var(--amber-rgb) / .75);
}

.dn-row.assume b {
  color: var(--amber-fg);
}

.dn-row b {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  font-weight: 400;
  color: var(--faint);
}

.dn-row.hand {
  cursor: pointer;
}

.dn-row.hand:hover span {
  color: var(--text);
}

.dn-row.hand b {
  color: var(--amber-fg);
}

.dn-foot {
  display: flex;
  gap: 4px;
  margin-top: 2px;
}

.dn-foot button {
  padding: 2px 6px;
  border: 1px solid var(--line);
  border-radius: 4px;
  font-size: 8px;
  color: var(--muted);
}

.dn-foot button:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .3);
}

.dn-foot button.ghost {
  color: var(--faint);
}

.dn.part,.dn.hand {
  border-color: rgb(var(--amber-rgb) / .22);
  background: rgb(var(--amber-rgb) / .04);
}

.dn.hand {
  border-color: rgb(var(--amber-rgb) / .24);
  background: rgb(var(--amber-rgb) / .045);
}

.dn.part .dn-dot,.dn.hand .dn-dot {
  background: var(--amber);
  box-shadow: 0 0 7px rgb(var(--amber-rgb) / .6);
}

.dn-next {
  display: flex;
  align-items: center;
  gap: 5px;
  margin-top: 2px;
  padding-top: 3px;
  border-top: 1px dashed rgb(var(--tint-rgb) / .08);
}

.dn-next span {
  flex: 1;
  min-width: 0;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.dn-next b {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  font-weight: 400;
  color: var(--cyan-fg);
}

.dn:has(.dn-next) p {
  display: none;
}

.card {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px 12px;
  border: 1px solid var(--line);
  border-radius: 18px;
  background: var(--panel);
  min-height: 0;
}

.all {
  flex: none;
  align-self: flex-start;
  margin-top: 6px;
  font-size: 8px;
  color: var(--faint);
  border-bottom: 1px dashed rgb(var(--tint-rgb) / .14);
  padding: 0 0 1px;
}

.all:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .4);
}

.all i {
  font-style: normal;
  font-size: 7px;
  margin-left: 2px;
}

header .title {
  cursor: pointer;
}

header .title:hover {
  color: var(--accent-fg);
}

header {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 10px;
}

.orb {
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: radial-gradient(circle at 32% 30%,rgb(var(--lime-rgb) / .55),var(--lime) 60%,#7fae15);
  box-shadow: 0 0 10px rgb(var(--lime-rgb) / .55);
  animation: pulse 2.6s ease-in-out infinite;
}

.orb.live {
  background: radial-gradient(circle at 32% 30%,rgb(var(--cyan-rgb) / .55),var(--cyan) 60%,#1d7f95);
  box-shadow: 0 0 10px rgb(var(--cyan-rgb) / .55);
  animation: pulse 2.2s ease-in-out infinite;
}

@keyframes pulse {
  0%,to {
    opacity: .75;
  }
  50% {
    opacity: 1;
  }
}

h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
}

.state {
  margin-left: auto;
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  letter-spacing: .5px;
}

.state i {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--faint);
}

.state.done {
  color: var(--accent-fg);
}

.state.done i {
  background: var(--lime);
}

.state.acting,.state.planning {
  color: var(--cyan-fg);
}

.state.acting i,.state.planning i {
  background: var(--cyan);
  animation: blink 1.6s ease-in-out infinite;
}

.state.waiting {
  color: var(--amber-fg);
}

.state.waiting i {
  background: var(--amber);
}

.state.ask {
  color: var(--cyan-fg);
}

.state.ask i {
  background: var(--cyan);
  box-shadow: 0 0 7px rgb(var(--cyan-rgb) / .8);
  animation: none;
}

.state.live {
  color: var(--accent-fg);
}

.state.live i {
  background: var(--lime);
  animation: blink 1.6s ease-in-out infinite;
}

.state.wait {
  color: var(--amber-fg);
}

.state.wait i {
  background: var(--amber);
  animation: blink 1.6s ease-in-out infinite;
}

.state.failed {
  color: var(--red-fg);
}

.state.failed i {
  background: var(--red-fg);
}

.state.handoff,
.state.paused {
  color: var(--violet-fg);
}

.state.handoff i,
.state.paused i {
  background: var(--violet);
}

.state.away {
  color: var(--muted);
  background: rgb(var(--tint-rgb) / .05);
  border: 1px solid rgb(var(--tint-rgb) / .12);
  border-radius: 20px;
  padding: 2px 7px;
}

.state.away i {
  background: var(--muted);
  box-shadow: none;
  animation: none;
}

@keyframes blink {
  0%,to {
    opacity: .35;
  }
  50% {
    opacity: 1;
  }
}

.brief {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  padding: 9px 11px;
  border-radius: 11px;
  background: rgb(var(--tint-rgb) / .022);
  border: 1px solid var(--line);
}

.run {
  flex: none;
  padding: 9px 11px;
  border-radius: 11px;
  background: rgb(var(--lime-rgb) / .04);
  border: 1px solid rgb(var(--lime-rgb) / .14);
}

.lbl {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  letter-spacing: .6px;
}

.brief p {
  margin: 5px 0 0;
  font-size: 11.5px;
  line-height: 1.62;
  color: var(--muted);
}

/* v0.77 空态（DESIGN §19.5 ④）：主句 11.5px --text，解释 9px --muted；与待命标签留一点层次。 */
.brief .empty-t {
  display: block;
  margin-top: 6px;
  font-size: 11.5px;
  font-weight: 500;
  line-height: 1.5;
  color: var(--text);
}

.brief .empty-d {
  margin-top: 2px;
  font-size: 9px;
  line-height: 1.65;
  color: var(--muted);
}

.brief .said {
  margin-top: 6px;
  font-size: 11.5px;
  line-height: 1.66;
  color: var(--fg);
}

.said p {
  margin: 0 0 6px;
}

.said ul,.said ol {
  margin: 0 0 6px;
  padding-left: 15px;
}

.said li {
  margin: 1px 0;
  color: var(--fg);
}

.said li::marker {
  color: var(--faint);
}

.said code {
  padding: 1px 4px;
  border-radius: 3px;
  background: rgb(var(--cyan-rgb) / .07);
  color: var(--cyan-fg);
  font-family: var(--mono);
  font-size: 10px;
}

.said b {
  color: var(--accent-fg);
  font-weight: 500;
}

.said .gap {
  display: block;
  height: 5px;
}

.task {
  display: flex;
  align-items: center;
  gap: 7px;
}

.task .dot {
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--lime);
  animation: pulse 2.2s ease-in-out infinite;
}

.task .goal {
  flex: 1;
  min-width: 0;
  font-size: 11.5px;
  color: var(--fg);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.stop {
  flex: none;
  height: 18px;
  padding: 0 7px;
  border: 1px solid var(--line);
  border-radius: 5px;
  font-size: 9px;
  color: var(--faint);
}

.stop:hover {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / .35);
}

.bar {
  height: 3px;
  margin-top: 7px;
  border-radius: 2px;
  background: rgb(var(--tint-rgb) / .06);
  overflow: hidden;
}

.bar i {
  display: block;
  height: 100%;
  background: linear-gradient(90deg,var(--lime),var(--cyan));
  transition: width .3s ease;
}

.meta {
  display: flex;
  justify-content: space-between;
  margin-top: 5px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  letter-spacing: .4px;
}

.ask {
  flex: none;
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 6px 8px;
  margin-bottom: 5px;
  border: 1px solid rgb(var(--cyan-rgb) / .22);
  border-radius: 8px;
  background: rgb(var(--cyan-rgb) / .045);
  animation: fade .24s ease;
}

.ask .as-ctx {
  display: flex;
  align-items: center;
  gap: 4px;
  font-family: var(--mono);
  font-size: 6.5px;
  color: var(--faint);
  letter-spacing: .03em;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ask .as-ctx b {
  color: var(--muted);
  font-weight: 400;
}

.ask .as-top {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.ask .as-mark {
  flex: none;
  width: 11px;
  height: 11px;
  display: grid;
  place-items: center;
  border: 1px solid rgb(var(--cyan-rgb) / .45);
  border-radius: 50%;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--cyan-fg);
}

.ask .as-top b {
  flex: 1;
  min-width: 0;
  font-size: 8.5px;
  font-weight: 400;
  color: var(--text);
  line-height: 1.4;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ask .as-multi {
  flex: none;
  font-family: var(--mono);
  font-size: 6.5px;
  color: var(--cyan-fg);
  opacity: .65;
}

.ask .as-n {
  flex: none;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}

.ask .as-opts {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.ask .as-opt {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 6px;
  border: 1px solid rgb(var(--tint-rgb) / .07);
  border-radius: 4px;
  background: rgb(var(--tint-rgb) / .012);
  font-size: 8px;
  color: var(--muted);
  text-align: left;
  transition: .12s;
}

.ask .as-opt i {
  flex: none;
  width: 7px;
  font-family: var(--mono);
  font-size: 7px;
  font-style: normal;
  color: var(--faint);
}

.ask .as-opt span {
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ask .as-opt em {
  flex: none;
  font-family: var(--mono);
  font-size: 6.5px;
  font-style: normal;
  color: var(--cyan-fg);
  opacity: .7;
}

.ask .as-opt:hover {
  border-color: rgb(var(--cyan-rgb) / .35);
  color: var(--text);
  background: rgb(var(--cyan-rgb) / .05);
}

.ask .as-opt.on {
  border-color: rgb(var(--cyan-rgb) / .45);
  background: rgb(var(--cyan-rgb) / .08);
  color: var(--text);
}

.ask .as-opt.on i {
  color: var(--cyan-fg);
}

.ask .as-more {
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 1px 0 0 2px;
  border: 0;
  background: none;
  font-family: var(--mono);
  font-size: 6.5px;
  color: rgb(var(--cyan-rgb) / .5);
  text-align: left;
}

.ask .as-more:hover {
  color: var(--cyan-fg);
}

.ask .as-ans {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  font-size: 7.5px;
  color: rgb(var(--tint-rgb) / .3);
}

.ask .as-ans i {
  flex: none;
  font-style: normal;
  font-size: 6.5px;
  color: var(--accent-fg);
  opacity: .7;
}

.ask .as-ans span {
  flex: none;
}

.ask .as-ans b {
  flex: 1;
  min-width: 0;
  font-weight: 400;
  color: rgb(var(--tint-rgb) / .55);
  text-align: right;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ask .as-foot {
  display: flex;
  align-items: center;
  gap: 6px;
}

.ask .as-foot button {
  padding: 1px 6px;
  border: 1px solid var(--line);
  border-radius: 4px;
  font-size: 8px;
  color: var(--faint);
}

.ask .as-foot button:hover {
  color: var(--cyan-fg);
  border-color: rgb(var(--cyan-rgb) / .3);
}

.ask .as-next {
  display: flex;
  flex-direction: column;
  gap: 1px;
  margin-top: 1px;
}

.ask .as-next span {
  font-size: 7.5px;
  color: rgb(var(--tint-rgb) / .26);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ask .as-next i {
  margin-right: 5px;
  font-family: var(--mono);
  font-style: normal;
  font-size: 6.5px;
  color: rgb(var(--cyan-rgb) / .6);
}

.card.asking .brief,.card.asking .approve,.card.asking .chips {
  display: none;
}

.card.asking .input {
  margin-top: auto;
}

.ask-resume {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  margin-bottom: 5px;
  border: 1px dashed rgb(var(--lime-rgb) / .25);
  border-radius: 8px;
  background: rgb(var(--lime-rgb) / .035);
  text-align: left;
}

.ars-l {
  flex: 1;
  min-width: 0;
}

.ars-l b {
  display: block;
  font-size: 9px;
  font-weight: 500;
  color: var(--accent-fg);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ars-l span {
  display: block;
  margin-top: 1px;
  font-size: 8px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.ars-a {
  display: flex;
  gap: 3px;
  flex: none;
}

.ars-a button {
  padding: 3px 7px;
  border: 1px solid rgb(var(--lime-rgb) / .28);
  border-radius: 4px;
  background: rgb(var(--lime-rgb) / .06);
  font-size: 8px;
  color: var(--accent-fg);
}

.ars-a button.ghost {
  border-color: var(--line);
  background: transparent;
  color: var(--faint);
}

.resume-bar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 9px;
  margin-bottom: 5px;
  border: 1px dashed rgb(var(--lime-rgb) / .28);
  border-radius: 8px;
  background: rgb(var(--lime-rgb) / .04);
  text-align: left;
}

.resume-bar .ars-l b {
  color: var(--accent-fg);
  font-size: 9.5px;
}

.resume-bar .ars-l span {
  font-size: 8px;
  color: var(--faint);
}

.resume-bar .ars-a button {
  padding: 3px 8px;
  font-size: 8px;
}

.approve {
  flex: none;
  margin-top: 8px;
  padding: 9px 11px;
  border-radius: 11px;
  background: rgb(var(--amber-rgb) / .045);
  border: 1px solid rgb(var(--amber-rgb) / .22);
  animation: fade .18s ease;
}

@keyframes fade {
  0% {
    opacity: 0;
    transform: translateY(-3px);
  }
  to {
    opacity: 1;
    transform: none;
  }
}

.ap-head {
  display: flex;
  align-items: center;
  gap: 6px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--amber-fg);
  letter-spacing: .6px;
}

.irr {
  padding: 1px 5px;
  border-radius: 3px;
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / .1);
  border: 1px solid rgb(var(--amber-rgb) / .3);
  font-size: 7.5px;
  letter-spacing: .3px;
}

.approve p {
  margin: 5px 0 0;
  font-size: 11px;
  line-height: 1.55;
  color: var(--fg);
}

.approve p.ap-rule {
  margin-top: 4px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}

.approve p.ap-rule code {
  color: var(--amber-fg);
  font-size: 8.5px;
}

/* v0.81 干跑「将改什么」：成功是「将要发生的事」清单，失败是预告。 */
.drybox {
  margin-top: 6px;
  padding: 6px 8px 7px;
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
  font-size: 7.5px;
  letter-spacing: .06em;
  color: var(--faint);
}
.dry-code {
  padding: 0 5px;
  border-radius: 4px;
  border: 1px solid rgb(var(--amber-rgb) / .3);
  color: var(--amber-fg);
  font-size: 7.5px;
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
  font-size: 9px;
  line-height: 1.55;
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
.drybox p.dry-msg {
  margin: 4px 0 0;
  font-size: 9.5px;
  line-height: 1.55;
  color: var(--amber-fg);
}
.drybox p.dry-hint {
  margin: 3px 0 0;
  font-size: 8.5px;
  line-height: 1.55;
  color: var(--muted);
}
.dry-ret {
  color: var(--faint);
  font-family: var(--mono);
  font-size: 7.5px;
}
.dry-note {
  display: block;
  margin-top: 4px;
  font-size: 8px;
  line-height: 1.55;
  color: var(--faint);
}
.dry-more {
  display: block;
  margin-top: 2px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}

.ap-confirm {
  width: 100%;
  margin-top: 7px;
  padding: 4px 8px;
  border-radius: 6px;
  border: 1px solid rgb(var(--amber-rgb) / .3);
  background: var(--well);
  color: var(--fg);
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

.ap-row {
  display: flex;
  gap: 5px;
  margin-top: 8px;
}

.ap-row button {
  height: 22px;
  padding: 0 10px;
  border-radius: 6px;
  font-size: 10px;
}

.go {
  color: var(--ink);
  background: var(--amber);
}

.ghost {
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb) / .3);
}

.ghost.dim {
  color: var(--faint);
  border-color: var(--line);
}

.ghost:hover {
  background: rgb(var(--amber-rgb) / .08);
}

.tchip {
  flex: none;
  display: inline-block;
  padding: 1px 5px;
  border-radius: 3px;
  background: rgb(var(--cyan-rgb) / .06);
  border: 1px solid rgb(var(--cyan-rgb) / .13);
  color: var(--cyan-fg);
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: .3px;
}

.tl {
  flex: 1 1 auto;
  min-height: 0;
  overflow: auto;
  margin: 8px 0 0;
  padding: 0;
  list-style: none;
}

.tl li {
  display: flex;
  align-items: baseline;
  gap: 7px;
  padding: 3px 0;
  font-size: 10.5px;
  color: var(--muted);
  border-bottom: 1px solid rgb(var(--tint-rgb) / .03);
}

.tl li:last-child {
  border-bottom: 0;
}

.tl .t {
  flex: none;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}

.tl .s {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tl li.error .s {
  color: var(--red-fg);
}

.tl li.approval .s {
  color: var(--amber-fg);
}

.tl li.result .s {
  color: var(--fg);
}

/* v0.78：工具失败时 partial 变成的一句「已保留 N 条结果」：不另起一行，跟在原因后面，用淡一点的字。 */
.tl .tkept {
  margin-left: 5px;
  font-style: normal;
  font-size: 9px;
  color: var(--faint);
}

.tl li.error .tkept {
  color: var(--muted);
}

.tchip.err {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / .2);
  background: rgb(var(--red-rgb) / .07);
}

.err {
  flex: none;
  margin: 6px 0 0;
  font-size: 10px;
  color: var(--red-fg);
}

.input {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  margin-top: 9px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
}

.input:focus-within {
  border-color: rgb(var(--lime-rgb) / .35);
}

.pm {
  color: var(--accent-fg);
  font-family: var(--mono);
  font-size: 12px;
  opacity: .7;
}

.input input {
  flex: 1;
  min-width: 0;
  font-size: 11.5px;
}

.input input:disabled {
  color: var(--faint);
}

.input button {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  color: var(--ink);
  background: var(--lime);
  font-size: 11px;
}

.input button:disabled {
  background: rgb(var(--tint-rgb) / .08);
  color: var(--faint);
}

.chips {
  flex: none;
  display: flex;
  gap: 5px;
  margin-top: 7px;
}

.chips button {
  height: 21px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 6px;
  font-size: 9.5px;
  color: var(--faint);
}

.chips button:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / .3);
}

/* ---- v0.86 流式回话进度：只显示收到多少字，不演打字机 ---- */
.live-note {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  margin-top: 8px;
  padding: 7px 9px;
  border-radius: 8px;
  border: 1px solid rgb(var(--lime-rgb) / .22);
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
  color: var(--accent-fg);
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
