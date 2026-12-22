<script setup lang="ts">
// 速记：输入即存（Ctrl+Enter 或回车），下面列最近几条。
// 不在这里做编辑——完整编辑在「笔记」页，卡片只负责「先记下来」。
import { onMounted, ref, watch } from "vue";
import { invoke, ago, type Note } from "../lib/ipc";
import { focusCapture, pendingCapture } from "../lib/bus";

const emit = defineEmits<{ (e: "open-all"): void }>();

const draft = ref("");
const box = ref<HTMLInputElement | null>(null);
const list = ref<Note[]>([]);
const busy = ref(false);
const flash = ref("");

async function load() {
  try {
    list.value = (await invoke<Note[]>("note_list", { limit: 4 })).slice(0, 4);
  } catch {
    /* 读不到就空着，不打断速记 */
  }
}
onMounted(load);

// 单键「N」的落点：回到首屏之后光标就该在速记框里，不用再点一下。
// 这里监听的是一个计数而不是布尔——连按两次 N 也要能重新聚焦。
function grab() {
  box.value?.focus();
  pendingCapture.value = false;
}
watch(focusCapture, () => grab());

// 从别的页按 N 回来时这张卡是此刻才挂载的，watch 收不到那一次变化。
// 挂载时取一次待兑付的标记（等一帧，让 focus 不被后续渲染顶掉）。
onMounted(() => {
  if (pendingCapture.value) setTimeout(grab, 60);
});

async function save() {
  const text = draft.value.trim();
  if (!text || busy.value) return;
  busy.value = true;
  try {
    const firstLine = text.split("\n")[0].slice(0, 40);
    await invoke("note_create", { title: firstLine, content: text });
    draft.value = "";
    flash.value = "已保存";
    setTimeout(() => (flash.value = ""), 1600);
    await load();
  } catch (e) {
    flash.value = String(e);
  } finally {
    busy.value = false;
  }
}

function snippet(n: Note) {
  const body = n.content.replace(/\s+/g, " ").trim();
  return body.length > 52 ? body.slice(0, 52) + "…" : body || "（空）";
}
</script>

<template>
  <article class="card">
    <header>
      <h3>速记</h3>
      <span class="count">{{ list.length }}</span>
      <button class="more" @click="emit('open-all')">全部 →</button>
    </header>

    <div class="quick">
      <span class="plus">+</span>
      <input
        ref="box"
        v-model="draft"
        placeholder="记点什么，回车保存…"
        spellcheck="false"
        @keydown.enter="save"
      />
      <kbd>↵</kbd>
    </div>

    <ul class="list">
      <li v-for="n in list" :key="n.id">
        <div class="row">
          <b>{{ n.title || "未命名" }}</b>
          <span class="t">{{ ago(n.updated_at) }}</span>
        </div>
        <p>{{ snippet(n) }}</p>
      </li>
      <li v-if="!list.length" class="empty" data-empty="notes">
        <b>还没有速记</b>
        <p>想到什么按 Ctrl N，先记下，之后再说。</p>
        <button class="empty-act" type="button" @click="grab">记一条</button>
      </li>
    </ul>

    <p v-if="flash" class="flash">{{ flash }}</p>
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
  padding-bottom: 9px;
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
.more {
  margin-left: auto;
  font-size: 10px;
  color: var(--faint);
}
.more:hover {
  color: var(--accent-fg);
}
.quick {
  flex: none;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 30px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
}
.quick:focus-within {
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.plus {
  color: var(--faint);
  font-size: 13px;
  line-height: 1;
}
.quick input {
  flex: 1;
  min-width: 0;
  font-size: 11.5px;
}
kbd {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line-2);
  border-radius: 4px;
  padding: 1px 4px;
}
.list {
  list-style: none;
  margin: 8px 0 0;
  padding: 0;
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
li {
  padding: 6px 6px 7px;
  border-radius: 8px;
}
li:hover {
  background: rgb(var(--tint-rgb) / 0.03);
}
.row {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.row b {
  font-size: 11.5px;
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.row .t {
  margin-left: auto;
  flex: none;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
}
li p {
  margin: 2px 0 0;
  font-size: 10.5px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* v0.77 空态：一句话 + 解释 + 一个「记一条」把光标送到上面的输入框。 */
.empty[data-empty] {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 3px;
  padding: 9px 6px 4px;
  border-radius: 0;
  color: var(--faint);
  font-size: 8.5px;
  line-height: 1.6;
}
.empty[data-empty]:hover {
  background: transparent;
}
.empty[data-empty] b {
  font-size: 11.5px;
  font-weight: 500;
  color: var(--text);
}
.empty[data-empty] p {
  margin: 0;
  color: var(--faint);
  font-size: 8.5px;
  line-height: 1.6;
  white-space: normal;
}
.empty-act {
  margin-top: 5px;
  padding: 3px 9px;
  border-radius: 6px;
  border: 1px solid rgb(var(--lime-rgb) / 0.28);
  color: var(--accent-fg);
  font-size: 9px;
  background: rgb(var(--lime-rgb) / 0.06);
  transition: background 130ms, border-color 130ms;
}
.empty-act:hover {
  background: rgb(var(--lime-rgb) / 0.16);
  border-color: rgb(var(--lime-rgb) / 0.45);
}
.flash {
  margin: 6px 0 0;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--accent-fg);
}
</style>
