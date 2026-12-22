<script setup lang="ts">
// 首屏骨架：先把「真实数据」这条链路打通——时钟 / 系统 / 笔记数都来自运行时，
// 不是写死的假数字。天气与 Agent 卡是 M1 的事，这里留位并标注清楚。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { ago, invoke, type Note } from "../lib/ipc";

const emit = defineEmits<{ open: [key: any] }>();

const now = ref(new Date());
let timer = 0;
onMounted(() => {
  timer = window.setInterval(() => (now.value = new Date()), 1000);
});
onUnmounted(() => clearInterval(timer));

const hh = computed(() => String(now.value.getHours()).padStart(2, "0"));
const mm = computed(() => String(now.value.getMinutes()).padStart(2, "0"));
const ss = computed(() => String(now.value.getSeconds()).padStart(2, "0"));
const dateLine = computed(() => {
  const d = now.value;
  const wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][d.getDay()];
  return `${d.getFullYear()} 年 ${d.getMonth() + 1} 月 ${d.getDate()} 日 · ${wd}`;
});

const info = ref<{ version: string; data_dir: string; arch: string; portable: boolean } | null>(null);
const notes = ref<Note[]>([]);
const loading = ref(true);
const err = ref("");

onMounted(async () => {
  try {
    const [i, n] = await Promise.all([invoke<any>("app_info"), invoke<Note[]>("note_list", { limit: 5 })]);
    info.value = i;
    notes.value = n;
  } catch (e) {
    err.value = String(e);
  } finally {
    loading.value = false;
  }
});

const cards = computed(() => [
  { k: "笔记", v: notes.value.length, u: "条", sub: "已落库" },
  { k: "数据目录", v: info.value?.portable ? "便携" : "标准", u: "", sub: info.value?.data_dir ?? "—" },
  { k: "架构", v: info.value?.arch ?? "—", u: "", sub: `版本 ${info.value?.version ?? "—"}` },
]);
</script>

<template>
  <div class="home">
    <section class="hero">
      <div class="clock">{{ hh }}<span class="c">:</span>{{ mm }}<span class="s">{{ ss }}</span></div>
      <div class="date">{{ dateLine }}</div>
    </section>

    <p v-if="err" class="err">首屏数据加载失败：{{ err }}</p>

    <section class="cards">
      <article v-for="c in cards" :key="c.k" class="card">
        <div class="k">{{ c.k }}</div>
        <div class="v">
          {{ loading ? "…" : c.v }}<span v-if="c.u" class="u">{{ c.u }}</span>
        </div>
        <div class="sub">{{ loading ? "读取中" : c.sub }}</div>
      </article>
    </section>

    <section class="recent">
      <header>
        <h3>最近笔记</h3>
        <button @click="emit('open', 'notes')">全部 →</button>
      </header>
      <ul v-if="notes.length">
        <li v-for="n in notes" :key="n.id" @click="emit('open', 'notes')">
          <span class="t">{{ n.title }}</span>
          <span class="a">{{ ago(n.updated_at) }}</span>
        </li>
      </ul>
      <p v-else class="empty">{{ loading ? "读取中…" : "还没有笔记。按 Ctrl+N 写第一条。" }}</p>
    </section>
  </div>
</template>

<style scoped>
.home {
  /* 4K 全屏下内容不能贴着左上角缩成一团——居中并给上限宽度，
     这是「驾驶舱」而不是「网页」。 */
  max-width: 1280px;
  margin: 0 auto;
  padding-top: 2vh;
}
.hero {
  padding: 14px 0 26px;
}
.clock {
  font-family: var(--display);
  font-size: 76px;
  font-weight: 200;
  letter-spacing: -1.5px;
  line-height: 1;
  color: var(--text);
  font-feature-settings: "tnum" 1;
}
.clock .c {
  color: var(--faint);
  margin: 0 2px;
}
.clock .s {
  font-size: 22px;
  color: var(--muted);
  margin-left: 10px;
  letter-spacing: 1px;
}
.date {
  margin-top: 8px;
  font-family: var(--mono);
  font-size: 11px;
  letter-spacing: 1.2px;
  color: var(--faint);
}
.cards {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.card {
  padding: 14px 16px 15px;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--panel);
}
.k {
  font-family: var(--mono);
  font-size: 9.5px;
  letter-spacing: 1.4px;
  text-transform: uppercase;
  color: var(--faint);
}
.v {
  margin-top: 7px;
  font-family: var(--display);
  font-size: 26px;
  font-weight: 300;
  color: var(--accent-fg);
  line-height: 1.1;
}
.u {
  font-size: 12px;
  color: var(--muted);
  margin-left: 3px;
}
.sub {
  margin-top: 6px;
  font-family: var(--mono);
  font-size: 10px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.recent {
  margin-top: 22px;
}
.recent header {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 8px;
}
.recent h3 {
  margin: 0;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.4px;
}
.recent header button {
  margin-left: auto;
  font-size: 11px;
  color: var(--faint);
}
.recent header button:hover {
  color: var(--accent-fg);
}
ul {
  list-style: none;
  margin: 0;
  padding: 0;
  border: 1px solid var(--line);
  border-radius: 14px;
  overflow: hidden;
}
li {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 11px 14px;
  border-bottom: 1px solid var(--line);
  cursor: pointer;
  transition: background 120ms;
}
li:last-child {
  border-bottom: 0;
}
li:hover {
  background: var(--panel);
}
.t {
  font-size: 12.5px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.a {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
  flex: none;
}
.empty {
  color: var(--faint);
  font-size: 12px;
  padding: 16px;
  border: 1px dashed var(--line-2);
  border-radius: 14px;
  margin: 0;
}
.err {
  color: var(--red-fg);
  font-size: 12px;
}
</style>
