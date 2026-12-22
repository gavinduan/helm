<script setup lang="ts">
// 待办视图。
//
// 三条设计约束（来自 PRODUCT §「待办」与 DESIGN §11）：
// 1. 输入即完成：一行文字回车就多一条待办，日期优先级从文字里认，认不出来也不丢字。
// 2. 日期只做「今天 / 逾期 / 之后」这几档，不做甘特图——它替代的是便利贴，不是项目管理软件。
// 3. 每条只在展开后才出现复选框以外的控件，列表保持能一眼扫完。
import { computed, nextTick, onMounted, onUnmounted, reactive, ref, watch } from "vue";
import { invoke, type Todo, type TodoToggleOut } from "../lib/ipc";
import { markEscClaimed, pendingTodo } from "../lib/bus";
import {
  BUCKET_LABEL,
  BUCKET_ORDER,
  bucketOf,
  dueLabel,
  fromLocalInput,
  parseTodo,
  toLocalInput,
  dayDiff,
  startOfDay,
  type Bucket,
} from "../lib/todoDate";
import { remindLabel, remindTone, snoozeAt, type SnoozeKind } from "../lib/todoRemind";
import { nextRemind } from "../lib/todoRepeat";
import { REPEAT_LABEL, REPEAT_RULES, repeatLabel } from "../lib/todoRepeat";

/** 下拉框选项文案（与 lib/todoRepeat 的 REPEAT_LABEL 同义，只是「工作日」要写成「每个工作日」）。 */
const REPEAT_OPTION: Record<string, string> = {
  daily: "每天",
  weekdays: "每个工作日",
  weekly: "每周",
  monthly: "每月",
  yearly: "每年",
};

const all = ref<Todo[]>([]);
const query = ref("");
const filter = ref<Bucket | "all">("all");
const hideDone = ref(false);
const busy = ref(false);
const toast = ref("");
const draft = ref("");
const expanded = ref<number | null>(null);
const hotId = ref<number | null>(null);
const now = ref(Date.now());
let toastTimer = 0;
let clockTimer = 0;
/** v0.52：哪条待办是勾选完成时自动生成的「下一次」——界面上给它一枚小徽标，父条取消完成时连它一起收走。 */
const spawnFrom = reactive(new Map<number, number>());
/** 宽版日期（带周几），给「下一次」提示用：例如「12月19日（周六）09:00」。 */
function repeatWhen(t: Todo): string {
  if (!t.due_at) return "";
  const d = new Date(t.due_at);
  const wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][d.getDay()];
  const p = (n: number) => String(n).padStart(2, "0");
  // 跨年时带上年份，免得「下一次 1月15日」让人以为是下个月。
  const yr = d.getFullYear() !== new Date().getFullYear() ? `${d.getFullYear()}年` : "";
  return `${yr}${d.getMonth() + 1}月${d.getDate()}日（${wd}）${p(d.getHours())}:${p(d.getMinutes())}`;
}
/** 选中的重复规则：'none' = 不重复；认不出的旧值也按不重复显示。 */
function repeatSel(t: Todo): string {
  const r = repeatLabel(t.repeat_rule ?? "");
  return r ? (t.repeat_rule as string) : "none";
}
/**
 * 切换重复规则。选一个规则时若这条还没有截止日，先记下「想设的规则」并提示选日期——
 * 后端要求重复待办必须有截止日；日期一选好（setDue）就自动把这条规则补上，少一步操作。
 */
const pendingRule = ref<{ id: number; rule: string } | null>(null);
function setRepeat(t: Todo, e: Event) {
  const el = e.target as HTMLSelectElement;
  const v = el.value;
  if (v === "none") {
    pendingRule.value = null;
    void patch(t, { repeat_rule: null });
    return;
  }
  if (!t.due_at) {
    // 规则还没生效（后端要求重复待办必须有截止日）：记下来，等截止日选好再落库。
    // 下拉框的 :value 绑到了 pendingRule，所以这里会显示成已经选了，但行内徽标不会出现。
    pendingRule.value = { id: t.id, rule: v };
    say("先选截止日期——选好后重复会自动生效");
    return;
  }
  if (pendingRule.value?.id === t.id) pendingRule.value = null;
  void patch(t, { repeat_rule: v });
}
/** 选了截止日期时，如果刚才在这条上选过重复规则，顺手把它一起存了。 */
async function flushPendingRule(t: Todo) {
  const pr = pendingRule.value;
  if (!pr || pr.id !== t.id) return;
  pendingRule.value = null;
  // patch() 成功后 all 里换成了后端返回的新对象——手里的 t 可能还是改截止前的旧对象，得重新取。
  const cur = all.value.find((x) => x.id === pr.id);
  if (!cur || !cur.due_at) return;
  await patch(cur, { repeat_rule: pr.rule });
}

function say(msg: string) {
  toast.value = msg;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toast.value = ""), 2400);
}

async function load() {
  busy.value = true;
  try {
    all.value = await invoke<Todo[]>("todo_list", { limit: 1000 });
  } catch (e) {
    say(`读取失败：${e}`);
  } finally {
    busy.value = false;
  }
}

// 全局搜索点进来的那条：清掉筛选把它露出来、展开详情、滚到可见处并闪一下。
// 它可能落在 hideDone / 某个 bucket / 搜索词之外，甚至不在最新的 1000 条里。
async function revealPending() {
  const id = pendingTodo.value;
  if (id == null) return;
  pendingTodo.value = null;
  query.value = "";
  filter.value = "all";
  hideDone.value = false;
  if (!all.value.some((x) => x.id === id)) {
    try {
      const one = await invoke<Todo | null>("todo_get", { id });
      if (one) all.value = [one, ...all.value];
    } catch {
      /* 已删除就什么都不做 */
    }
  }
  if (!all.value.some((x) => x.id === id)) return;
  expanded.value = id;
  hotId.value = id;
  await nextTick();
  document.querySelector(`.todos li[data-id="${id}"]`)?.scrollIntoView({ block: "center" });
  window.setTimeout(() => {
    if (hotId.value === id) hotId.value = null;
  }, 2200);
}
watch(pendingTodo, (v) => {
  if (v != null) void revealPending();
});

// 跨零点时「今天」要重新算，否则页面开着过夜，分组就错了。
onMounted(() => {
  load().then(() => revealPending());
  clockTimer = window.setInterval(() => (now.value = Date.now()), 60_000);
});
onUnmounted(() => {
  clearInterval(clockTimer);
  clearTimeout(toastTimer);
});

const counts = computed(() => {
  const c: Record<string, number> = {};
  for (const t of all.value) {
    const b = bucketOf(t, now.value);
    c[b] = (c[b] ?? 0) + 1;
  }
  return c;
});

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase();
  return all.value.filter((t) => {
    if (hideDone.value && t.done) return false;
    if (filter.value !== "all" && bucketOf(t, now.value) !== filter.value) return false;
    if (!q) return true;
    return t.title.toLowerCase().includes(q) || (t.note ?? "").toLowerCase().includes(q);
  });
});

interface Group {
  key: Bucket;
  label: string;
  rows: Todo[];
}

const groups = computed<Group[]>(() => {
  const map = new Map<Bucket, Todo[]>();
  for (const t of filtered.value) {
    const b = bucketOf(t, now.value);
    const arr = map.get(b) ?? [];
    arr.push(t);
    map.set(b, arr);
  }
  return BUCKET_ORDER.filter((k) => map.has(k)).map((k) => ({
    key: k,
    label: BUCKET_LABEL[k],
    rows: map.get(k)!,
  }));
});

const parsed = computed(() => parseTodo(draft.value, now.value));

async function add() {
  const raw = draft.value.trim();
  if (!raw) return;
  const p = parsed.value;
  // 只剩日期的输入（「明天」）不该造出一条空标题的待办。
  const title = p.title || raw;
  try {
    const t = await invoke<Todo>("todo_create", { title, due_at: p.due, priority: p.priority });
    all.value = [t, ...all.value];
    draft.value = "";
    say(p.due ? `已加「${title}」· ${dueLabel(p.due, true, now.value)}` : `已加「${title}」`);
  } catch (e) {
    say(`保存失败：${e}`);
  }
}

async function toggle(t: Todo) {
  const before = t.done;
  t.done = !before; // 乐观更新：勾选要立刻有反馈
  try {
    // v0.52：返回的是对象 { done, spawned, retracted }——完成后可能自动生成了下一次。
    const res = await invoke<TodoToggleOut>("todo_toggle", { id: t.id, done: !before });
    t.done = res.done;
    if (res.done) {
      const next = res.spawned;
      if (next) {
        const i = all.value.findIndex((x) => x.id === t.id);
        // 下一次排在本条后面（同一分组里看得见「下一条」），并标一下它是怎么来的。
        all.value.splice(i >= 0 ? i + 1 : all.value.length, 0, next);
        spawnFrom.set(next.id, t.id);
        // v0.61：提醒随下一次继承——算出的提醒还来得及就跟在下一次后面说清楚，免得以为提醒丢了。
        const rm = t.due_at != null && next.due_at != null ? nextRemind(t.due_at, t.remind_at ?? null, next.due_at, Date.now()) : null;
        let rmNote = "";
        if (typeof next.remind_at === "number") rmNote = " · 提醒 " + repeatWhen({ ...next, due_at: next.remind_at });
        else if (t.remind_at != null && rm === null) rmNote = " · 提醒已过点，这一期不带";
        say(`完成了「${t.title.slice(0, 24)}」· 下一次 ${repeatWhen(next)}${rmNote}`);
      } else if (repeatLabel(t.repeat_rule ?? "")) {
        // 例如工作日待办在周六点完成：下一次直接跳到周一，不会消失，所以这里不会走到——留作兜底。
        say(`完成了「${t.title.slice(0, 24)}」`);
      } else {
        say(`完成了「${t.title.slice(0, 24)}」`);
      }
    } else if (before && res.retracted != null) {
      // 取消完成：刚才自动生成、还没动过的那条被后端撤回了，界面同步拿掉。
      all.value = all.value.filter((x) => x.id !== res.retracted);
      spawnFrom.delete(res.retracted);
      say(`已撤销完成，下一次也撤回了`);
    } else if (before) {
      // 下一次被动过，后端没有撤回它：它现在是一条独立待办了，不再是「下一次」。
      for (const [cid, pid] of [...spawnFrom]) if (pid === t.id) spawnFrom.delete(cid);
      say(`已撤销完成「${t.title.slice(0, 24)}」`);
    }
  } catch (e) {
    t.done = before;
    say(`改不了：${e}`);
  }
}

async function patch(t: Todo, args: Record<string, unknown>) {
  try {
    // 截止/提醒是双层可空字段：清空要传 clear_due / clear_remind 布尔。
    // 传 null 的话 Tauri 会把它当成「这次不改」，真机后端上「清空截止」会静默无效。
    const wire: Record<string, unknown> = { ...args };
    let clearedDue = false;
    let clearedRemind = false;
    let clearedRepeat = false;
    for (const [k, c] of [
      ["due_at", "clear_due"],
      ["remind_at", "clear_remind"],
      ["repeat_rule", "clear_repeat"],
    ] as const) {
      if (k in wire && wire[k] === null) {
        delete wire[k];
        wire[c] = true;
        if (k === "due_at") clearedDue = true;
        else if (k === "remind_at") clearedRemind = true;
        else clearedRepeat = true;
      }
    }
    const next = await invoke<Todo>("todo_update", { id: t.id, ...wire });
    const i = all.value.findIndex((x) => x.id === t.id);
    if (i >= 0) all.value[i] = next;
    // 改过的「下一次」在后端已经和父条解链（取消父条完成时不会再撤回它），界面上的徽标同步拿掉。
    spawnFrom.delete(t.id);
    // 同一个 patch() 既改截止、提醒也改重复，提示要分清是哪一件——不能让「设提醒」报成「已清空截止」。
    if (clearedDue) say("已清空截止日期");
    else if (clearedRemind) say("已清除提醒");
    else if (clearedRepeat) say("已改为不重复");
    else if (typeof args.remind_at === "number") say(`已设提醒 · ${remindLabel(next.remind_at, Date.now())}`);
    else if (typeof args.repeat_rule === "string" && next.repeat_rule) say(`已设为${repeatLabel(next.repeat_rule)}`);
  } catch (e) {
    // 重复待办必须有截止日：直接清空会被后端拒绝，这里把该怎么做说清楚。
    if ("due_at" in args && args.due_at === null && repeatLabel(t.repeat_rule ?? "")) {
      say("重复待办得先有截止日期——先把重复改成「不重复」再清空");
    } else {
      say(`改不了：${e}`);
    }
  }
}

async function remove(t: Todo) {
  const backup = [...all.value];
  all.value = all.value.filter((x) => x.id !== t.id);
  if (pendingRule.value?.id === t.id) pendingRule.value = null;
  try {
    await invoke("todo_delete", { id: t.id });
    spawnFrom.delete(t.id);
    say("已删除");
  } catch (e) {
    all.value = backup;
    say(`删不掉：${e}`);
  }
}

function bumpPriority(t: Todo) {
  // 点一下在 低 → 中 → 高 → 低 之间转，比弹菜单快。
  const next = (t.priority + 1) % 3;
  t.priority = next;
  patch(t, { priority: next });
}

const PRI_TEXT = ["低", "中", "高"];

const hint = computed(() => parts(parsed.value));
function parts(p: { due: number | null; priority: number }): string {
  const out: string[] = [];
  if (p.due) out.push(dueLabel(p.due, true, now.value));
  if (p.priority !== 1) out.push(`${PRI_TEXT[p.priority]}优先级`);
  return out.join(" · ");
}

// 键盘：/ 聚焦输入，Esc 收展开，j/k 上下移动？——先只做前两个，别抢太多键。
const inputEl = ref<HTMLInputElement | null>(null);
function onKey(e: KeyboardEvent) {
  const el = e.target as HTMLElement | null;
  const typing = !!el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA");
  if (e.key === "/" && !typing) {
    e.preventDefault();
    inputEl.value?.focus();
  } else if (e.key === "Escape") {
    if (typing && el === inputEl.value) {
      draft.value = "";
      query.value = "";
    } else {
      expanded.value = null;
      pendingRule.value = null;
    }
    // v0.82：这一下 Esc 是「收起展开项/清空输入」，不是「退出全屏」。
    markEscClaimed();
  }
}
onMounted(() => window.addEventListener("keydown", onKey));
onUnmounted(() => window.removeEventListener("keydown", onKey));

// 新增后把输入框留住焦点——连续记三件事不该点三次框。
watch(
  () => all.value.length,
  () => nextTick(() => inputEl.value?.focus()),
  { flush: "post" },
);

function dueHint(t: Todo): { text: string; tone: string } {
  if (!t.due_at) return { text: "", tone: "" };
  const d = dayDiff(t.due_at, now.value);
  const label = dueLabel(t.due_at, true, now.value);
  if (t.done) return { text: label, tone: "dim" };
  if (d < 0) return { text: label, tone: "late" };
  if (d === 0) return { text: label, tone: "today" };
  return { text: label, tone: "" };
}

function toggleExpand(t: Todo) {
  expanded.value = expanded.value === t.id ? null : t.id;
}

async function setDue(t: Todo, e: Event) {
  const v = (e.target as HTMLInputElement).value;
  const ms = fromLocalInput(v);
  if (ms === null && pendingRule.value?.id === t.id) {
    // 清空日期等于放弃这次设重复。
    pendingRule.value = null;
    say("已清空截止日期");
  }
  await patch(t, { due_at: ms });
  if (ms !== null) await flushPendingRule(t);
}

/** 设提醒：只接受将来的时刻。填了过去的（或清空输入）当场说清，不落后端、不静默吞掉。 */
function setRemind(t: Todo, e: Event) {
  const el = e.target as HTMLInputElement;
  const v = el.value;
  if (!v) {
    patch(t, { remind_at: null });
    return;
  }
  const ms = fromLocalInput(v);
  if (ms === null) return;
  if (ms <= Date.now()) {
    say("提醒时间已经过去了，换一个将来的时间");
    el.value = toLocalInput(t.remind_at);
    return;
  }
  patch(t, { remind_at: ms });
}

/** 快捷延后：一小时后 / 明早 09:00。不经过 datetime-local，直接写库。 */
function snooze(t: Todo, kind: SnoozeKind) {
  patch(t, { remind_at: snoozeAt(kind) });
}
</script>

<template>
  <div class="todos">
    <aside class="rail">
      <div class="seek">
        <svg viewBox="0 0 24 24" class="ic"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
        <input v-model="query" placeholder="搜索待办…" spellcheck="false" />
        <kbd>/</kbd>
      </div>

      <ul class="filters">
        <li :class="{ on: filter === 'all' }" @click="filter = 'all'">
          <span>全部</span><span class="n">{{ all.length }}</span>
        </li>
        <li
          v-for="k in BUCKET_ORDER"
          :key="k"
          :class="{ on: filter === k, dim: !counts[k] }"
          @click="filter = k"
        >
          <span>{{ BUCKET_LABEL[k] }}</span>
          <span class="n">{{ counts[k] ?? 0 }}</span>
        </li>
      </ul>

      <label class="hide">
        <input v-model="hideDone" type="checkbox" />
        <span>隐藏已完成</span>
      </label>

      <div class="legend">
        <p class="lg">怎么写</p>
        <p>
          直接写「<b>明天 10:00 交设计稿 !3</b>」，日期和优先级会被认出来。
          认不出的词原样留在标题里，不会丢。
        </p>
        <p class="lg">快捷键</p>
        <p><kbd>/</kbd> 聚焦输入 · <kbd>Esc</kbd> 收起 · <kbd>Enter</kbd> 添加</p>
      </div>
    </aside>

    <section class="main">
      <div class="add">
        <input
          ref="inputEl"
          v-model="draft"
          placeholder="接下来要做什么…"
          spellcheck="false"
          @keydown.enter.prevent="add"
        />
        <span v-if="hint" class="hint">{{ hint }}</span>
        <button class="go" :disabled="!draft.trim()" @click="add">+</button>
      </div>

      <div class="scroll">
        <p v-if="!groups.length && !busy" class="empty">
          {{ query || filter !== "all" ? "没有匹配的待办。" : "还没有待办。上面写一条，回车。" }}
        </p>

        <div v-for="g in groups" :key="g.key" class="group" :class="g.key">
          <div class="gh">
            <span class="gl">{{ g.label }}</span>
            <span class="gn">{{ g.rows.length }}</span>
            <i class="line"></i>
          </div>

          <ul class="rows">
            <li
              v-for="t in g.rows"
              :key="t.id"
              :data-id="t.id"
              :class="{ done: t.done, open: expanded === t.id, hot: hotId === t.id }"
            >
              <button class="box" :class="{ on: t.done }" :title="t.done ? '取消完成' : '完成'" @click="toggle(t)">
                <svg v-if="t.done" viewBox="0 0 24 24"><path d="M20 6 9 17l-5-5" /></svg>
              </button>

              <div class="body" @click="toggleExpand(t)">
                <span class="title">
                  <i v-if="t.priority === 2" class="pin" title="高优先级"></i>
                  {{ t.title }}
                </span>
                <span v-if="t.note && expanded !== t.id" class="note">{{ t.note }}</span>
              </div>

              <div class="tags">
                <span
                  v-if="spawnFrom.has(t.id)"
                  class="rep-badge next"
                  title="勾选完成时自动生成的「下一次」，还没改过；父条取消完成会把它一起撤回"
                >↻ 下一次</span>
                <span
                  v-else-if="repeatLabel(t.repeat_rule ?? '')"
                  class="rep-badge"
                  :class="{ paused: t.done }"
                  :title="t.done ? `重复规则：${repeatLabel(t.repeat_rule ?? '')}（已完成，取消完成可继续）` : `重复规则：${repeatLabel(t.repeat_rule ?? '')} · 勾选完成后自动排下一次`"
                >↻ {{ repeatLabel(t.repeat_rule ?? "") }}</span>
                <span
                  v-if="t.remind_at"
                  class="remind-badge"
                  :class="remindTone(t.remind_at, t.done, now)"
                  :title="`提醒：${remindLabel(t.remind_at, now)}`"
                >⏰ {{ remindLabel(t.remind_at, now) }}</span>
                <span v-if="dueHint(t).text" class="due" :class="dueHint(t).tone">{{ dueHint(t).text }}</span>
                <span v-if="t.pinned" class="star" title="已置顶">★</span>
              </div>
              <button class="more" :class="{ on: expanded === t.id }" title="展开" @click="toggleExpand(t)">
                <span></span><span></span><span></span>
              </button>

              <div v-if="expanded === t.id" class="detail">
                <label class="due-label">
                  <span>截止</span>
                  <input type="datetime-local" :value="toLocalInput(t.due_at)" @change="setDue(t, $event)" />
                </label>
                <label class="remind-label">
                  <span>提醒</span>
                  <input
                    class="remind-input"
                    type="datetime-local"
                    :value="toLocalInput(t.remind_at)"
                    title="到点会进通知面板；只接受将来的时间"
                    @change="setRemind(t, $event)"
                  />
                </label>
                <label class="repeat-label">
                  <span>重复</span>
                  <select
                    class="repeat-sel"
                    :value="pendingRule?.id === t.id ? pendingRule.rule : repeatSel(t)"
                    title="勾选完成后按这个规则自动排下一次；下一次会保留标题、备注、提醒（保持同一份提前量，已过点就不带）、优先级与这条规则；每年按锚定日的月-日推进，2 月 29 日在平年落到 2 月 28 日、闰年回到 29 日"
                    @change="setRepeat(t, $event)"
                  >
                    <option value="none">不重复</option>
                    <option v-for="r in REPEAT_RULES" :key="r" :value="r">{{ REPEAT_OPTION[r] }}</option>
                  </select>
                </label>
                <label class="note-label">
                  <span>备注</span>
                  <input
                    :value="t.note ?? ''"
                    placeholder="补充一句说明…"
                    @change="patch(t, { note: ($event.target as HTMLInputElement).value })"
                  />
                </label>
                <div class="acts">
                  <button class="chip pri" :class="'p' + t.priority" @click="bumpPriority(t)">
                    优先级 · {{ PRI_TEXT[t.priority] }}
                  </button>
                  <button class="chip" @click="patch(t, { pinned: !t.pinned })">{{ t.pinned ? "取消置顶" : "置顶" }}</button>
                  <button class="chip rem-snooze" title="一小时后叫我" @click="snooze(t, 'hour')">1 小时后提醒</button>
                  <button class="chip rem-snooze" title="明天早上 09:00 叫我" @click="snooze(t, 'morning')">明早 09:00 提醒</button>
                  <button v-if="t.remind_at" class="chip rem-clear" @click="patch(t, { remind_at: null })">清除提醒</button>
                  <button class="chip" @click="patch(t, { due_at: null })">清空截止</button>
                  <button class="chip del" @click="remove(t)">删除</button>
                </div>
              </div>
            </li>
          </ul>
        </div>
      </div>
    </section>

    <transition name="fade">
      <div v-if="toast" class="toast">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
.todos {
  display: grid;
  grid-template-columns: 232px minmax(0, 1fr);
  gap: 14px;
  height: 100%;
  position: relative;
}

/* 左栏：筛选与说明 */
.rail {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-height: 0;
  padding: 10px;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--panel);
  overflow: auto;
}
.seek {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 8px;
  border-radius: 8px;
  background: var(--well);
}
.seek .ic {
  width: 13px;
  height: 13px;
  fill: none;
  stroke: var(--faint);
  stroke-width: 2;
  flex: none;
}
.seek input {
  flex: 1;
  min-width: 0;
  font-size: 11.5px;
}
.seek kbd {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  padding: 1px 5px;
  border: 1px solid var(--line-2);
  border-radius: 4px;
}

.filters {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.filters li {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 28px;
  padding: 0 8px;
  border-radius: 7px;
  font-size: 11.5px;
  color: var(--muted);
  cursor: pointer;
}
.filters li:hover {
  background: var(--panel-2);
  color: var(--text);
}
.filters li.on {
  background: rgb(var(--lime-rgb) / 0.1);
  color: var(--accent-fg);
}
.filters li.dim {
  opacity: 0.45;
}
.filters .n {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
}
.filters li.on .n {
  color: var(--accent-fg);
}

.hide {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 2px 8px;
  font-size: 10.5px;
  color: var(--faint);
  cursor: pointer;
}
.hide input {
  accent-color: var(--lime);
}

.legend {
  margin-top: auto;
  padding: 9px 9px 3px;
  border-top: 1px solid var(--line);
}
.legend p {
  margin: 0 0 6px;
  font-size: 10px;
  line-height: 1.7;
  color: var(--faint);
}
.legend .lg {
  font-family: var(--mono);
  font-size: 8px;
  letter-spacing: 0.7px;
  color: var(--faint);
  text-transform: uppercase;
}
.legend b {
  color: var(--muted);
  font-weight: 500;
}
.legend kbd {
  font-family: var(--mono);
  font-size: 8.5px;
  padding: 1px 4px;
  border: 1px solid var(--line-2);
  border-radius: 3px;
  color: var(--muted);
}

/* 右栏 */
.main {
  display: flex;
  flex-direction: column;
  min-height: 0;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--panel);
  overflow: hidden;
}
.add {
  flex: none;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 12px 14px;
  border-bottom: 1px solid var(--line);
}
.add input {
  flex: 1;
  min-width: 0;
  font-size: 13.5px;
}
.add input:focus-visible {
  outline: 0;
}
.add:focus-within {
  background: rgb(var(--lime-rgb) / 0.025);
}
.hint {
  flex: none;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--cyan-fg);
  padding: 3px 7px;
  border: 1px solid rgb(var(--cyan-rgb) / 0.28);
  border-radius: 5px;
  background: rgb(var(--cyan-rgb) / 0.06);
}
.go {
  flex: none;
  width: 26px;
  height: 26px;
  border-radius: 8px;
  background: var(--lime);
  color: var(--ink);
  font-size: 16px;
  line-height: 1;
}
.go:disabled {
  background: rgb(var(--tint-rgb) / 0.07);
  color: var(--faint);
}

.scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 6px 8px 20px;
}
/* 限宽：一行横跨两千像素时，标题在最左、截止时间在最右，眼睛要来回跑。 */
.group,
.empty {
  max-width: 880px;
}
.empty {
  padding: 40px 16px;
  margin: 0;
  text-align: center;
  font-size: 11.5px;
  color: var(--faint);
}

.group {
  margin-top: 10px;
}
.gh {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 4px 8px 6px;
}
.gl {
  font-family: var(--mono);
  font-size: 8.5px;
  letter-spacing: 0.8px;
  color: var(--faint);
}
.group.overdue .gl,
.group.overdue .gn {
  color: var(--red-fg);
}
.group.today .gl,
.group.today .gn {
  color: var(--accent-fg);
}
.gn {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
}
.line {
  flex: 1;
  height: 1px;
  background: var(--line);
}

.rows {
  list-style: none;
  margin: 0;
  padding: 0;
}
.rows > li {
  position: relative;
  display: grid;
  grid-template-columns: 18px minmax(0, 1fr) auto auto;
  align-items: center;
  gap: 9px;
  margin: 1px 0;
  padding: 8px 8px;
  border-radius: 9px;
}
.rows > li:hover {
  background: var(--panel-2);
}
.rows > li.open {
  background: rgb(var(--tint-rgb) / 0.045);
}
.rows > li.hot {
  box-shadow: inset 2px 0 0 var(--accent-line);
  background: rgb(var(--lime-rgb) / 0.08);
}
.box {
  width: 17px;
  height: 17px;
  border-radius: 50%;
  border: 1px solid var(--line-2);
  display: grid;
  place-items: center;
  transition: border-color 160ms, background 160ms;
}
.box:hover {
  border-color: var(--accent-line);
}
.box.on {
  background: var(--lime);
  border-color: var(--accent-line);
}
.box svg {
  width: 11px;
  height: 11px;
  fill: none;
  stroke: var(--ink);
  stroke-width: 3;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.body {
  min-width: 0;
  cursor: pointer;
}
.title {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 12.5px;
  line-height: 1.5;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.done .title {
  color: var(--faint);
  text-decoration: line-through;
  text-decoration-color: rgb(var(--tint-rgb) / 0.2);
}
.pin {
  flex: none;
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--red);
}
.note {
  display: block;
  margin-top: 2px;
  font-size: 10.5px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.due {
  flex: none;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  padding: 2px 6px;
  border-radius: 5px;
  background: rgb(var(--tint-rgb) / 0.04);
}
.due.late {
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.1);
}
.due.today {
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / 0.1);
}
.due.dim {
  opacity: 0.5;
}
.tags {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: none;
}
.remind-badge {
  font-family: var(--mono);
  font-size: 9px;
  line-height: 1.5;
  color: var(--cyan-fg);
  padding: 2px 6px;
  border-radius: 5px;
  background: rgb(var(--cyan-rgb) / 0.08);
  border: 1px solid rgb(var(--cyan-rgb) / 0.16);
  white-space: nowrap;
}
.remind-badge.soon {
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / 0.1);
  border-color: rgb(var(--amber-rgb) / 0.25);
}
.remind-badge.dim {
  opacity: 0.45;
}
.rep-badge {
  font-family: var(--mono);
  font-size: 9px;
  line-height: 1.5;
  color: var(--violet-fg);
  padding: 2px 6px;
  border-radius: 5px;
  background: rgb(var(--violet-rgb) / 0.09);
  border: 1px solid rgb(var(--violet-rgb) / 0.2);
  white-space: nowrap;
}
.rep-badge.next {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.08);
  border-color: rgb(var(--lime-rgb) / 0.22);
  border-style: dashed;
}
.rep-badge.paused {
  opacity: 0.45;
}
.star {
  font-size: 9px;
  color: var(--amber-fg);
}
.more {
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  gap: 2px;
  opacity: 0;
  transition: opacity 140ms;
}
.rows > li:hover .more,
.more.on {
  opacity: 1;
}
.more span {
  display: block;
  width: 2px;
  height: 2px;
  border-radius: 50%;
  background: var(--muted);
}

.detail {
  grid-column: 1 / -1;
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  margin-top: 4px;
  padding: 9px 4px 3px 27px;
  border-top: 1px solid var(--line);
}
.detail label {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 10px;
  color: var(--faint);
}
.detail input {
  height: 24px;
  padding: 0 7px;
  border-radius: 6px;
  background: var(--well);
  font-size: 10.5px;
  color: var(--text);
  width: 170px;
}
.detail label.note-label input {
  width: 240px;
}
.detail label.remind-label input {
  width: 176px;
}
.detail label.repeat-label select {
  height: 24px;
  padding: 0 6px;
  border-radius: 6px;
  border: 1px solid var(--line-2);
  background: var(--well);
  color: var(--text);
  font-family: inherit;
  font-size: 10.5px;
  cursor: pointer;
  width: 96px;
}
.detail label.repeat-label select:hover {
  border-color: rgb(var(--violet-rgb) / 0.45);
}
.acts {
  display: flex;
  gap: 5px;
  flex-wrap: wrap;
  width: 100%;
}
.chip {
  height: 22px;
  padding: 0 9px;
  border: 1px solid var(--line-2);
  border-radius: 6px;
  font-size: 10px;
  color: var(--muted);
}
.chip:hover {
  color: var(--text);
  border-color: var(--line-2);
  background: var(--panel-2);
}
.chip.pri.p0 {
  color: var(--faint);
}
.chip.pri.p1 {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / 0.3);
}
.chip.pri.p2 {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / 0.35);
}
.chip.del {
  margin-left: auto;
}
.chip.del:hover {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / 0.4);
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 20px;
  transform: translateX(-50%);
  padding: 7px 14px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 11.5px;
  color: var(--accent-fg);
  box-shadow: var(--shadow);
  white-space: nowrap;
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
</style>