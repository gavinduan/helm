<script setup lang="ts">
// 「今天」：待办。勾选即时落库（不是先写内存再批量同步——
// 桌面第一屏随时可能被关掉，丢一条待办比多一次写库讨厌得多）。
import { computed, onMounted, ref } from "vue";
import { invoke, type Todo, type TodoToggleOut } from "../lib/ipc";

const list = ref<Todo[]>([]);
const draft = ref("");
const busy = ref(false);
const err = ref("");
/** v0.77 空状态「添加第一条」：把光标放进下面那个输入框——空态的动作不该只是装饰。 */
const addBox = ref<HTMLInputElement | null>(null);
function focusAdd() {
  addBox.value?.focus();
}

async function load() {
  try {
    list.value = await invoke<Todo[]>("todo_list", { limit: 60 });
  } catch (e) {
    err.value = String(e);
  }
}
onMounted(load);

async function add() {
  const t = draft.value.trim();
  if (!t || busy.value) return;
  busy.value = true;
  try {
    await invoke("todo_create", { title: t });
    draft.value = "";
    await load();
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function toggle(td: Todo) {
  // 乐观更新：先翻 UI，失败再回滚。点击延迟比「一次写库」更影响手感。
  const before = td.done;
  td.done = !before;
  try {
    // v0.52：todo_toggle 返回 { done, spawned, retracted }。重复待办勾完成后后端生成了下一次，
    // 这里重新读一遍列表把它带出来；取消完成时若下一次被撤回，也从本地拿掉。
    const next = await invoke<TodoToggleOut>("todo_toggle", { id: td.id, done: !before });
    td.done = next.done;
    if (next.retracted != null) list.value = list.value.filter((x) => x.id !== next.retracted);
    if (next.spawned) await load();
    err.value = "";
  } catch (e) {
    td.done = before;
    err.value = String(e);
  }
}

const open = computed(() => list.value.filter((t) => !t.done));
const done = computed(() => list.value.filter((t) => t.done));
const pct = computed(() => (list.value.length ? Math.round((done.value.length / list.value.length) * 100) : 0));
</script>

<template>
  <article class="card">
    <header>
      <h3>今天</h3>
      <span class="count">{{ open.length }} 件待办</span>
      <div class="ring" :title="`完成 ${pct}%`">
        <svg viewBox="0 0 32 32" width="22" height="22">
          <circle cx="16" cy="16" r="13" fill="none" stroke="rgb(var(--tint-rgb) / 0.1)" stroke-width="3" />
          <circle
            cx="16"
            cy="16"
            r="13"
            fill="none"
            stroke="var(--accent-line)"
            stroke-width="3"
            stroke-linecap="round"
            :stroke-dasharray="`${(pct / 100) * 81.7} 81.7`"
            transform="rotate(-90 16 16)"
          />
        </svg>
      </div>
    </header>

    <ul class="list">
      <li v-for="t in open" :key="t.id">
        <button class="box" @click="toggle(t)" aria-label="完成" />
        <span class="t">{{ t.title }}</span>
      </li>
      <li v-for="t in done" :key="t.id" class="is-done">
        <button class="box on" @click="toggle(t)" aria-label="取消完成">
          <svg viewBox="0 0 12 12" width="8" height="8"><path d="M2 6.4L4.7 9 10 3.2" fill="none" stroke="currentColor" stroke-width="1.8" /></svg>
        </button>
        <span class="t">{{ t.title }}</span>
      </li>
      <li v-if="!list.length" class="empty" data-empty="today">
        <b>今天还没有待办</b>
        <p>把脑子里的第一件事写下来，剩下的它帮你拆。</p>
        <button class="empty-act" @click="focusAdd">添加第一条</button>
      </li>
    </ul>

    <div class="add">
      <input ref="addBox" v-model="draft" placeholder="加一件…" spellcheck="false" @keydown.enter="add" />
      <button :disabled="busy || !draft.trim()" @click="add">↵</button>
    </div>
    <p v-if="err" class="err">{{ err }}</p>
  </article>
</template>

<style scoped>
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
header {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 10px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.5px;
}
.count {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.ring {
  margin-left: auto;
}
.list {
  list-style: none;
  margin: 0;
  padding: 0;
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
li {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 5px 4px;
  border-radius: 7px;
}
li:hover {
  background: rgb(var(--tint-rgb) / 0.03);
}
.box {
  width: 13px;
  height: 13px;
  flex: none;
  border: 1px solid var(--line-2);
  border-radius: 4px;
  display: grid;
  place-items: center;
  color: var(--ink);
}
.box:hover {
  border-color: var(--accent-line);
}
.box.on {
  background: var(--lime);
  border-color: var(--accent-line);
}
.t {
  font-size: 11.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.is-done .t {
  color: var(--faint);
  text-decoration: line-through;
  text-decoration-color: rgb(var(--tint-rgb) / 0.22);
}
/* v0.77 空态（DESIGN §19.5）：一句话 + 一行人话 + 一个真动作。
   不占满整块高度，偏上（padding-top≈18% 卡片高度约 18px）；只有这一处给实心按钮。 */
.empty[data-empty] {
  flex-direction: column;
  align-items: flex-start;
  gap: 3px;
  padding: 14px 4px 4px;
  color: var(--faint);
  font-size: 8.5px;
  line-height: 1.6;
  white-space: normal;
}
.empty[data-empty] b {
  font-size: 11.5px;
  font-weight: 500;
  color: var(--text);
}
.empty[data-empty] p {
  margin: 0;
}
.empty-act {
  margin-top: 6px;
  padding: 4px 10px;
  border-radius: 6px;
  background: rgb(var(--lime-rgb) / 0.16);
  border: 1px solid rgb(var(--lime-rgb) / 0.32);
  color: var(--accent-fg);
  font-size: 9.5px;
  font-weight: 500;
  transition: background 130ms, border-color 130ms;
}
.empty-act:hover {
  background: rgb(var(--lime-rgb) / 0.24);
  border-color: rgb(var(--lime-rgb) / 0.5);
}
.add {
  flex: none;
  display: flex;
  gap: 5px;
  margin-top: 8px;
  padding-top: 8px;
  border-top: 1px solid var(--line);
}
.add input {
  flex: 1;
  height: 26px;
  font-size: 11.5px;
  padding: 0 2px;
}
.add button {
  width: 26px;
  height: 26px;
  border-radius: 7px;
  border: 1px solid var(--line-2);
  color: var(--muted);
  font-size: 12px;
}
.add button:disabled {
  opacity: 0.35;
}
.add button:not(:disabled):hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.4);
}
.err {
  margin: 6px 0 0;
  font-size: 10px;
  color: var(--red-fg);
}
</style>