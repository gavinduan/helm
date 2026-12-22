<script setup lang="ts">
// 全屏专注模式（DESIGN §7.8）：一屏只剩时间、今天的三件事、一个输入框。
//
// 刻意不用 <Teleport>：它挂在 App.vue 的最外层、z-index 70，
// 与标题栏/侧栏/卡片同一套堆叠顺序，关掉时不会残留一个空节点。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, type Todo, type TodoToggleOut } from "../lib/ipc";
import { dueLabel } from "../lib/todoDate";
import { label, running, left, rounds, justFinished, toggle, leave, canGiveUp, giveUp, todayBreaks } from "../lib/focus";
import { ask } from "../lib/bus";

const now = ref(new Date());
let clock = 0;
let todoTimer = 0;
const todos = ref<Todo[]>([]);
const draft = ref("");
const input = ref<HTMLInputElement | null>(null);
/** v0.52：刚勾完的重复待办排到了下一次——在一屏只剩时间的专注模式里也轻声说一句。 */
const repeatNote = ref("");
let repeatTimer = 0;

onMounted(async () => {
  clock = window.setInterval(() => (now.value = new Date()), 1000);
  await loadTodos();
  todoTimer = window.setInterval(loadTodos, 30_000);
  requestAnimationFrame(() => input.value?.focus());
});
onUnmounted(() => {
  clearInterval(clock);
  clearInterval(todoTimer);
  clearTimeout(repeatTimer);
});

async function loadTodos() {
  try {
    const all = await invoke<Todo[]>("todo_list", { limit: 100 });
    // 只看未完成、且是今天（含逾期）的三条——全屏模式不是待办清单。
    const today = new Date();
    const end = new Date(today.getFullYear(), today.getMonth(), today.getDate() + 1).getTime();
    todos.value = all.filter((t) => !t.done && (t.due_at === null || t.due_at < end)).slice(0, 3);
  } catch {
    // 读不到就只显示时间——专注模式不该因为一次查询失败而变成错误页。
  }
}

// 跑完的提示要在本组件里自己过期——overlay 一直挂着，没有路由切换能帮它。
const done = computed(() => justFinished.value > 0 && now.value.getTime() - justFinished.value < 8000);

const hh = computed(() => String(now.value.getHours()).padStart(2, "0"));
const mm = computed(() => String(now.value.getMinutes()).padStart(2, "0"));
const ss = computed(() => String(now.value.getSeconds()).padStart(2, "0"));
const date = computed(() => {
  const d = now.value;
  const wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][d.getDay()];
  return `${d.getMonth() + 1} 月 ${d.getDate()} 日 ${wd}`;
});

async function complete(t: Todo) {
  try {
    // v0.52：返回 { done, spawned, retracted }。完成的这条从「今天的三件事」里拿掉，
    // 下一次若也落在今天（工作日待办跳到同一天的情况很少，但逾期补做时每天/每工作日会），由下一轮轮询带回来。
    const res = await invoke<TodoToggleOut>("todo_toggle", { id: t.id, done: true });
    if (!res.done) return;
    todos.value = todos.value.filter((x) => x.id !== t.id);
    if (res.spawned && res.spawned.due_at) {
      const d = new Date(res.spawned.due_at);
      const wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][d.getDay()];
      const p = (n: number) => String(n).padStart(2, "0");
      const yr = d.getFullYear() !== new Date().getFullYear() ? `${d.getFullYear()}年` : "";
      // v0.61：提醒随下一次继承——有提醒就一并说明，免得以为提醒丢了。
      let rm = "";
      if (typeof res.spawned.remind_at === "number") {
        const r = new Date(res.spawned.remind_at);
        const wds = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];
        const ryr = r.getFullYear() !== new Date().getFullYear() ? `${r.getFullYear()}年` : "";
        rm = ` · 提醒 ${ryr}${r.getMonth() + 1}月${r.getDate()}日（${wds[r.getDay()]}）${p(r.getHours())}:${p(r.getMinutes())}`;
      }
      repeatNote.value = `下一次已排到 ${yr}${d.getMonth() + 1}月${d.getDate()}日（${wd}）${p(d.getHours())}:${p(d.getMinutes())}${rm}`;
      clearTimeout(repeatTimer);
      repeatTimer = window.setTimeout(() => (repeatNote.value = ""), 5000);
    }
    // 下一次若仍属于「今天」的视图，立刻重拉，不用等 30 秒。
    if (res.spawned) await loadTodos();
  } catch {
    // 忽略：下一轮轮询会把它拉回来，比弹个错误更好。
  }
}

function send() {
  const t = draft.value.trim();
  if (!t) return;
  ask(t);
  draft.value = "";
  leave();
}

// 专注模式里 F 退出、Esc 退出（DESIGN §7.8）。
// F 在输入框里不生效——那句话里可能带字母 f。
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.preventDefault();
    leave();
    return;
  }
  if (e.key.toLowerCase() !== "f" || e.ctrlKey || e.metaKey || e.altKey) return;
  const el = e.target as HTMLElement | null;
  if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA")) return;
  e.preventDefault();
  leave();
}
onMounted(() => window.addEventListener("keydown", onKey));
onUnmounted(() => window.removeEventListener("keydown", onKey));
</script>

<template>
  <div class="focus">
    <button class="exit" @click="leave">退出专注 · Esc</button>
    <div class="inner">
      <div class="time">
        <span>{{ hh }}:{{ mm }}</span>
        <i>{{ ss }}</i>
      </div>
      <div class="date">{{ date }}</div>

      <div v-if="repeatNote" class="repeat-note" role="status">↻ {{ repeatNote }}</div>
      <div v-if="todos.length" class="tasks">
        <div v-for="t in todos" :key="t.id" class="task">
          <button class="check" @click="complete(t)" />
          <span class="t-title">{{ t.title }}</span>
                    <time v-if="t.due_at">{{ dueLabel(t.due_at) }}</time>
        </div>
      </div>
      <div v-else class="tasks empty">今天没有要做的事。就坐着。</div>

      <div class="ask">
        <span class="pm">›</span>
        <input
          ref="input"
          v-model="draft"
          placeholder="问 Helm，或记一句话…"
          spellcheck="false"
          @keydown.enter="send"
        />
        <kbd>↵</kbd>
      </div>

      <div class="hint">
        <span class="hint-acts">
          <button class="run" data-focus="overlay-toggle" @click="toggle">{{ running ? "暂停这一轮" : left <= 0 ? "再开始一轮" : "开始 25 分钟" }} · {{ label }}</button>
          <button v-if="canGiveUp" class="run ghost" data-focus="overlay-give-up" title="这一轮不要了 · 记一次放弃，回到 25:00" @click="giveUp">放弃这一轮</button>
        </span>
        <span v-if="done" class="ok">这一轮完成 · 今天第 {{ rounds }} 轮</span>
        <span v-if="todayBreaks.count || todayBreaks.abandoned" class="today-breaks" data-focus-breaks>今天被打断 {{ todayBreaks.count }} 次 · 放弃 {{ todayBreaks.abandoned }} 轮</span>
        按 F 进入 / 退出专注 · Ctrl Shift Space 随时呼出
      </div>
    </div>
  </div>
</template>

<style scoped>
.focus {
  position: fixed;
  inset: 0;
  z-index: 70;
  display: flex;
  align-items: center;
  justify-content: center;
  background:
    radial-gradient(1000px 700px at 50% 12%, rgb(var(--lime-rgb) / 0.055), transparent 60%),
    radial-gradient(900px 700px at 80% 90%, rgb(var(--cyan-rgb) / 0.035), transparent 60%),
    var(--bg);
}
.exit {
  position: absolute;
  top: 25px;
  right: 28px;
  height: 27px;
  padding: 0 10px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: rgb(var(--tint-rgb) / 0.02);
  font-size: 10px;
  color: var(--faint);
}
.exit:hover {
  color: var(--text);
  border-color: var(--line-2);
}
.inner {
  width: min(900px, 82vw);
  text-align: center;
}
.time {
  font-family: var(--display);
  font-size: clamp(96px, 14vw, 196px);
  font-weight: 200;
  line-height: 0.86;
  letter-spacing: -10px;
  font-variant-numeric: tabular-nums;
  color: var(--text);
}
.time i {
  font-family: var(--mono);
  font-size: 22px;
  font-style: normal;
  letter-spacing: 0;
  color: var(--accent-fg);
  /* -10px 的字距会咬住最后一个字，秒数得自己让开一点。 */
  margin-left: 26px;
  vertical-align: super;
}
.date {
  font-family: var(--mono);
  font-size: 10.5px;
  letter-spacing: 0.12em;
  color: var(--muted);
  margin-top: 13px;
}
.tasks {
  width: 470px;
  max-width: 82vw;
  margin: 38px auto 0;
  display: flex;
  flex-direction: column;
  gap: 5px;
  text-align: left;
}
.tasks.empty {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
  text-align: center;
  padding: 9px 0;
}
.task {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 12px;
  border-radius: 8px;
  background: rgb(var(--tint-rgb) / 0.028);
  border: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.check {
  width: 13px;
  height: 13px;
  flex: none;
  border-radius: 50%;
  border: 1px solid rgb(var(--tint-rgb) / 0.22);
}
.check:hover {
  border-color: var(--accent-line);
}
.t-title {
  font-size: 12px;
}
.task time {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  margin-left: auto;
}
.ask {
  width: 540px;
  max-width: 82vw;
  margin: 25px auto 0;
  height: 43px;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 13px;
  border: 1px solid rgb(var(--tint-rgb) / 0.1);
  border-radius: 11px;
  background: rgb(var(--tint-rgb) / 0.028);
  backdrop-filter: blur(20px);
}
.ask:focus-within {
  border-color: rgb(var(--lime-rgb) / 0.3);
}
.pm {
  color: var(--accent-fg);
  font-family: var(--mono);
  font-size: 13px;
  opacity: 0.65;
}
.ask input {
  flex: 1;
  min-width: 0;
  font-size: 12px;
}
.ask input:focus-visible {
  outline: 0;
}
.ask kbd {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 1px 5px;
}
.hint {
  margin-top: 15px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  letter-spacing: 0.04em;
}
.hint-acts {
  display: flex;
  justify-content: center;
  gap: 6px;
  margin-bottom: 10px;
}
.run {
  display: block;
  height: 24px;
  padding: 0 11px;
  border: 1px solid var(--line);
  border-radius: 7px;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--muted);
}
.run:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.3);
}
.run.ghost {
  border-style: dashed;
  color: var(--faint);
}
.today-breaks {
  display: block;
  margin-bottom: 8px;
  color: var(--muted);
}
.ok {
  display: block;
  margin-bottom: 8px;
  color: var(--accent-fg);
}
.repeat-note {
  margin: 0 auto 12px;
  width: fit-content;
  padding: 4px 12px;
  border-radius: 7px;
  border: 1px solid rgb(var(--lime-rgb) / 0.25);
  background: rgb(var(--lime-rgb) / 0.07);
  font-family: var(--mono);
  font-size: 10px;
  color: var(--accent-fg);
}
</style>