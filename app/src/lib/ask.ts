// 提问：卡片与抽屉共用同一份状态（DESIGN §25.3「卡片与抽屉的数据同源」）。
//
// 后端 waiting(ask) 时在 agent_tasks.ask_json 存了题目快照；这里按任务 id 缓存一份
// 可响应的本机作答状态（选项、假设标记、是否「先放着」）。卡片、抽屉都通过 askFor() 取，
// 一处点选，另一处立刻同步——不经过后端，回答只在「就这样 · 继续」时一次交回去。
import { reactive } from "vue";
import {
  invoke,
  type AgentTask,
  type AskQuestion,
  type AskSnapshot,
} from "./ipc";
import { awayResolved, showToast } from "./away";

export interface AskState {
  /** 内部键：task_id:call_id，换了 call_id 就重建。 */
  key: string;
  taskId: number;
  callId: string;
  goal: string;
  title: string;
  why: string;
  allowAssume: boolean;
  questions: AskQuestion[];
  /** 已选：题号 -> 选项文字数组（与后端 ask_answers 同一形状）。 */
  answers: Record<string, string[]>;
  /** 哪些题是按「最可能的」猜的（guess 提交时带 assumed: true）。 */
  assumed: Record<string, boolean>;
  /** 「先放着」：界面上的折叠，后端仍是 waiting(ask)。 */
  later: boolean;
  busy: boolean;
  /** 卡片当前停在哪道多选题上（选完了点「选好了」才往下翻）。 */
  focusId: string | null;
}

const store = new Map<number, AskState>();

/** 取这个任务的提问状态；不在等回答就返回 null。同一个 task+call_id 返回同一个响应式对象。 */
export function askFor(task: AgentTask | null | undefined): AskState | null {
  if (!task || task.status !== "waiting" || task.waiting_kind !== "ask" || !task.ask_json) return null;
  let snap: AskSnapshot;
  try {
    snap = JSON.parse(task.ask_json) as AskSnapshot;
  } catch {
    return null;
  }
  if (!snap || !Array.isArray(snap.questions) || !snap.questions.length) return null;
  const callId = String(snap.call_id ?? task.waiting_id ?? "");
  const key = task.id + ":" + callId;
  const old = store.get(task.id);
  if (old && old.key === key) return old;

  const answers: Record<string, string[]> = {};
  if (task.ask_answers) {
    try {
      const saved = JSON.parse(task.ask_answers) as Record<string, unknown>;
      for (const q of snap.questions) {
        const v = saved?.[q.id];
        if (Array.isArray(v) && v.length) answers[q.id] = v.map(String);
      }
    } catch {
      /* 坏掉的旧答案当没答 */
    }
  }
  const assumed: Record<string, boolean> = {};
  if (task.ask_assumed) {
    for (const qid of task.ask_assumed.split(",")) {
      const k = qid.trim();
      if (k) assumed[k] = true;
    }
  }
  const st = reactive<AskState>({
    key,
    taskId: task.id,
    callId,
    goal: snap.goal || task.goal || "",
    title: snap.title || "有两件事得先问你",
    why: snap.why || "",
    allowAssume: snap.allow_assume !== false,
    questions: snap.questions,
    answers,
    assumed,
    later: false,
    busy: false,
    focusId: null,
  });
  store.set(task.id, st);
  return st;
}

export function isPicked(st: AskState, qid: string, label: string): boolean {
  return (st.answers[qid] ?? []).includes(label);
}

/** 当前该回答哪一题：多选题停在 focusId 上，其余取第一道没有答案的题。 */
export function currentQuestion(st: AskState): AskQuestion | null {
  if (st.focusId) {
    const f = st.questions.find((q) => q.id === st.focusId);
    if (f && f.multi) return f;
  }
  return st.questions.find((q) => !(st.answers[q.id]?.length)) ?? null;
}

export function questionNum(st: AskState, q: AskQuestion): number {
  return st.questions.findIndex((x) => x.id === q.id) + 1;
}

/** 点选一个选项。单选立刻落定；多选切换，并让卡片停在这道题上等「选好了」。 */
export function pick(st: AskState, qid: string, label: string): void {
  const q = st.questions.find((x) => x.id === qid);
  if (!q) return;
  if (q.multi) {
    const cur = [...(st.answers[qid] ?? [])];
    const at = cur.indexOf(label);
    if (at >= 0) cur.splice(at, 1);
    else cur.push(label);
    st.answers[qid] = cur;
    st.focusId = qid;
  } else {
    st.answers[qid] = [label];
    if (st.focusId === qid) st.focusId = null;
  }
  if (st.assumed[qid]) delete st.assumed[qid];
}

/** 多选题的「选好了」：至少选一个，然后翻到下一题。 */
export function doneMulti(st: AskState): void {
  const q = currentQuestion(st);
  if (q && q.multi) {
    if (!(st.answers[q.id]?.length)) {
      showToast("这一题至少选一个");
      return;
    }
    if (st.focusId === q.id) st.focusId = null;
  }
}

/** 「按最可能的来」：所有还没答的题按 likely（没有就第一项）填上，并标成假设。 */
export function guessAll(st: AskState): void {
  if (!st.allowAssume) {
    showToast("这几题不能替你猜，选一下再继续");
    return;
  }
  for (const q of st.questions) {
    if (st.answers[q.id]?.length) continue;
    const opt = q.options.find((o) => o.likely) ?? q.options[0];
    if (!opt) continue;
    st.answers[q.id] = [opt.label];
    st.assumed[q.id] = true;
  }
  st.focusId = null;
}

/** 已答题折成的账（不含当前题）：Q编号 + 答案文字。 */
export function answeredRows(st: AskState, cur: AskQuestion | null): { id: string; num: number; text: string }[] {
  const out: { id: string; num: number; text: string }[] = [];
  st.questions.forEach((q, i) => {
    if (cur && q.id === cur.id) return;
    const picked = st.answers[q.id] ?? [];
    if (!picked.length) return;
    out.push({ id: q.id, num: i + 1, text: picked.join("、") });
  });
  return out;
}

/** 下一道还没答的题（不含当前题）与还剩几题。 */
export function nextUnanswered(st: AskState, cur: AskQuestion | null): { q: AskQuestion; count: number } | null {
  const rest = st.questions.filter((q) => (!cur || q.id !== cur.id) && !(st.answers[q.id]?.length));
  if (!rest.length) return null;
  return { q: rest[0], count: rest.length };
}

/** 还有几题没答（给「先放着」的恢复条用）。 */
export function unansweredNum(st: AskState): number {
  return st.questions.filter((q) => !(st.answers[q.id]?.length)).length;
}

/** 就这样 · 继续：把答案连同假设标记一次交回后端（后端写 ask_answers、事件并继续跑）。 */
export async function submitAsk(st: AskState): Promise<void> {
  if (st.busy) return;
  const miss = st.questions.find((q) => !(st.answers[q.id]?.length));
  if (miss) {
    showToast("还有一题没答：" + miss.question);
    return;
  }
  const rows = st.questions.map((q) => ({
    qid: q.id,
    choices: [...(st.answers[q.id] ?? [])],
    assumed: !!st.assumed[q.id],
  }));
  const n = rows.filter((r) => r.assumed).length;
  st.busy = true;
  try {
    // allow_assume=false（TOOLS §21.1）：按最可能的来只填选项不算数，提交时走普通回答。
    await invoke("agent_answer", { id: st.taskId, answers: rows, action: n > 0 && st.allowAssume ? "guess" : "submit" });
    st.focusId = null;
    st.later = false;
    // v0.74：回来块「要你」的一条（答一句）被处理掉 → 从要你移到做完头部（ARCHITECTURE §24.5）。
    // 「先放着」不算处理：任务仍在等回答，要你那一条也还留着。
    awayResolved(st.taskId);
    showToast(n > 0 ? `收到 · 有 ${n} 处按假设做的，等下会标在结果里` : "收到 · 按你答的继续");
  } catch (e) {
    showToast(String(e));
  } finally {
    st.busy = false;
  }
}

/** 先放着：界面折叠成恢复条；后端状态仍是 waiting(ask)，不会自己往下猜。 */
export async function laterAsk(st: AskState): Promise<void> {
  if (st.busy) return;
  st.busy = true;
  try {
    await invoke("agent_answer", { id: st.taskId, answers: [], action: "later" });
    st.later = true;
    showToast("先放着 · 任务停在等你的那一步，不会自己往下猜");
  } catch (e) {
    showToast(String(e));
  } finally {
    st.busy = false;
  }
}

/** 恢复条上的「接着做」：把折叠的提问牌重新展开（题目与已选都还在）。 */
export function reopenAsk(st: AskState): void {
  st.later = false;
}
