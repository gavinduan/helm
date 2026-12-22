<script setup lang="ts">
// 最近任务（AGENT §20.7）：收尾超过 24 小时、沉出卡片与抽屉的那一批。
// 它是「记录」，不是「此刻」——所以只读清单 + 一个「接着做」的入口，
// 不改任何任务状态（除非人主动点接着做）。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, onChange, type ArchivedTask } from "../lib/ipc";
import { closeLayer, isTopLayer, openLayer, openAgent, focusTask } from "../lib/bus";
import { triggerLabel } from "../lib/prep";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

type Tab = "all" | "done" | "hand" | "fail";
const TABS: { k: Tab; label: string }[] = [
  { k: "all", label: "全部" },
  { k: "done", label: "完成" },
  { k: "hand", label: "跳过" },
  { k: "fail", label: "失败" },
];

const rows = ref<ArchivedTask[]>([]);
const q = ref("");
const tab = ref<Tab>("all");
const err = ref("");
const flash = ref("");
let flashTimer = 0;

function say(msg: string): void {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}

function day(ms: number): string {
  const d = new Date(ms);
  return String(d.getMonth() + 1).padStart(2, "0") + "." + String(d.getDate()).padStart(2, "0");
}
function clock(ms: number): string {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

function tagOf(r: ArchivedTask): string {
  if (r.tag === "完成" || r.tag === "跳过" || r.tag === "失败" || r.tag === "改过" || r.tag === "已撤") return r.tag;
  return r.status === "failed" ? "失败" : r.status === "handoff" || r.status === "paused" ? "跳过" : "完成";
}
function isTab(r: ArchivedTask, t: Tab): boolean {
  if (t === "all") return true;
  if (t === "done") return r.status === "done";
  if (t === "hand") return r.status === "handoff" || r.status === "paused";
  return r.status === "failed";
}
const counts = computed(() => ({
  all: rows.value.length,
  done: rows.value.filter((r) => r.status === "done").length,
  hand: rows.value.filter((r) => r.status === "handoff" || r.status === "paused").length,
  fail: rows.value.filter((r) => r.status === "failed").length,
}));
const visible = computed(() => {
  const t = q.value.trim().toLowerCase();
  return rows.value.filter((r) => {
    if (!isTab(r, tab.value)) return false;
    if (!t) return true;
    return r.goal.toLowerCase().includes(t) || tagOf(r).includes(t);
  });
});
const stat = computed(() => {
  const n = rows.value.length;
  if (!n) return "还没有沉下来的任务";
  return "沉下来 " + n + " 件 · 收尾超过 24 小时 · 记录不删";
});

async function load(): Promise<void> {
  try {
    rows.value = await invoke<ArchivedTask[]>("agent_archive", { limit: 100 });
    err.value = "";
  } catch (e) {
    err.value = String(e);
  }
}

/** 看这一轮的全貌：关面板，打开 Agent 抽屉并落到那一轮。 */
function openRow(id: number): void {
  focusTask(id);
  emit("close");
  openAgent();
}

/** 接着做：failed / handoff / paused 才能重开（与后端 resume 同一口径）。 */
async function resumeRow(r: ArchivedTask): Promise<void> {
  if (r.status !== "failed" && r.status !== "handoff" && r.status !== "paused") {
    say("这一轮已经做完了，没有可接的");
    return;
  }
  try {
    await invoke("agent_resume", { id: r.id });
    say("接着做 · 前面 " + r.steps + " 步不用重来");
    await load();
  } catch (e) {
    say(String(e));
  }
}

function onKey(e: KeyboardEvent): void {
  if (!props.open) return;
  if (e.key !== "Escape") return;
  e.preventDefault();
  e.stopPropagation();
  if (q.value) {
    q.value = "";
    return;
  }
  if (!isTopLayer("tasks")) return;
  // 焦点在搜索框里时，面板关了单键（G T / 数字）仍会被输入框吃掉——交还焦点。
  const el = document.activeElement as HTMLElement | null;
  if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA")) el.blur();
  emit("close");
}

let off: (() => void) | null = null;
onMounted(async () => {
  window.addEventListener("keydown", onKey, true);
  await load();
  off = await onChange("agent", () => void load());
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey, true);
  off?.();
  clearTimeout(flashTimer);
});
watch(
  () => props.open,
  (v) => {
    if (v) {
      openLayer("tasks");
      void load();
    } else closeLayer("tasks");
  },
  { immediate: true },
);
</script>

<template>
  <div class="tk-scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="tk" :class="{ on: props.open }">
    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>
    <div class="th">
      <div class="th-l">
        <h3>最近任务</h3>
        <span class="sub">{{ stat }}</span>
      </div>
      <button class="x" title="关闭 Esc" @click="emit('close')">×</button>
    </div>

    <div class="tabs">
      <button v-for="t in TABS" :key="t.k" :class="{ on: tab === t.k }" @click="tab = t.k">
        {{ t.label }}<i>{{ counts[t.k] }}</i>
      </button>
    </div>

    <div class="search">
      <input v-model="q" placeholder="搜任务目标或结果标签…" />
    </div>

    <div class="body">
      <p v-if="err" class="err">{{ err }}</p>
      <p v-else-if="!visible.length" class="empty">
        {{ q ? "没有匹配的任务" : tab === "all" ? "还没有沉下来的任务 —— 24 小时内收尾的还在「今天做过」里。" : "这一类还没有任务。" }}
      </p>
      <div v-for="r in visible" :key="r.id" class="row">
        <time>{{ day(r.created_at) }}<br />{{ clock(r.created_at) }}</time>
        <div class="rb">
          <button class="rg" title="在抽屉里看这一轮" @click="openRow(r.id)">{{ r.goal }}</button>
          <div class="rm">
            <span>{{ r.steps }} 步 · {{ (r.tokens / 1000).toFixed(1) }}k token · {{ triggerLabel(r.trigger) }}</span>
            <span v-if="r.changes" class="hc">{{ r.changes }} 处改动<template v-if="r.undoable"> · {{ r.undoable }} 处可撤</template></span>
            <button v-if="r.status === 'failed' || r.status === 'handoff' || r.status === 'paused'" class="resume" @click="resumeRow(r)">接着做</button>
          </div>
        </div>
        <span class="tag" :class="tagOf(r)">{{ tagOf(r) }}</span>
      </div>
    </div>

    <div class="foot">
      <span>只读清单 · 收尾超过 24 小时 · 记录不删</span>
      <span>点目标看时间线</span>
    </div>
  </aside>
</template>

<style scoped>
.tk-scrim {
  position: fixed;
  inset: 0;
  z-index: 68;
  background: var(--scrim);
  backdrop-filter: blur(3px);
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.24s ease;
}
.tk-scrim.on {
  opacity: 1;
  pointer-events: auto;
}
.tk {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 69;
  width: 560px;
  max-width: 94vw;
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border-left: 1px solid rgb(var(--tint-rgb) / 0.1);
  backdrop-filter: blur(34px) saturate(140%);
  transform: translateX(100%);
  transition: transform 0.24s ease;
}
.tk.on {
  transform: none;
  /* 阴影只在拉开时给：收起时 translateX(100%) 把面板推到画面外，但阴影跟着走，
     偏移 -30、模糊 90 的那一圈会从右边框往左漏 120px，压出一条贴着右边缘的暗带。 */
  box-shadow: -30px 0 90px var(--shadow-float);
}
.th {
  flex: none;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 18px 18px 12px;
}
.th-l h3 {
  margin: 0 0 3px;
  font-size: 13px;
  font-weight: 500;
  letter-spacing: 0.2px;
}
.th-l .sub {
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: 0.06em;
  color: var(--faint);
}
.x {
  width: 24px;
  height: 24px;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: 6px;
  color: var(--faint);
}
.x:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.tabs {
  flex: none;
  display: flex;
  gap: 2px;
  padding: 0 14px;
  border-bottom: 1px solid var(--line);
}
.tabs button {
  display: flex;
  align-items: center;
  gap: 5px;
  padding: 7px 10px 9px;
  font-size: 10px;
  color: var(--faint);
  border-bottom: 1px solid transparent;
  margin-bottom: -1px;
}
.tabs button:hover {
  color: var(--muted);
}
.tabs button.on {
  color: var(--text);
  border-bottom-color: var(--accent-line);
}
.tabs i {
  font-family: var(--mono);
  font-style: normal;
  font-size: 7px;
  padding: 0 4px;
  line-height: 13px;
  border-radius: 3px;
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--faint);
}
.tabs button.on i {
  background: rgb(var(--lime-rgb) / 0.14);
  color: var(--accent-fg);
}
.search {
  flex: none;
  padding: 10px 18px;
  border-bottom: 1px solid var(--line);
}
.search input {
  width: 100%;
  height: 26px;
  padding: 0 9px;
  font-size: 10px;
  background: rgb(var(--tint-rgb) / 0.035);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: var(--text);
}
.search input::placeholder {
  color: var(--faint);
}
.search input:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.4);
}
.body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px 18px 14px;
}
.empty {
  margin: 28px 0;
  text-align: center;
  font-size: 10px;
  line-height: 1.7;
  color: var(--faint);
}
.err {
  margin: 18px 0;
  text-align: center;
  font-size: 10px;
  color: var(--red-fg);
}
.row {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 9px 0;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.row time {
  flex: none;
  width: 52px;
  font-family: var(--mono);
  font-size: 7.5px;
  line-height: 1.7;
  color: var(--faint);
}
.rb {
  flex: 1;
  min-width: 0;
}
.rg {
  display: block;
  width: 100%;
  padding: 0;
  text-align: left;
  font-size: 10px;
  line-height: 1.5;
  color: var(--text);
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
.rg:hover {
  color: var(--accent-fg);
}
.rm {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  margin-top: 3px;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}
.rm .hc {
  color: rgb(var(--cyan-rgb) / 0.7);
}
.rm .resume {
  font-size: 8px;
  padding: 1px 6px;
  border-radius: 4px;
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb) / 0.3);
}
.rm .resume:hover {
  background: rgb(var(--amber-rgb) / 0.1);
}
.tag {
  flex: none;
  font-family: var(--mono);
  font-size: 6.5px;
  letter-spacing: 0.08em;
  padding: 1px 5px;
  border-radius: 3px;
  border: 1px solid rgb(var(--tint-rgb) / 0.1);
  color: var(--faint);
}
.tag.完成 { color: rgb(var(--lime-rgb) / 0.8); border-color: rgb(var(--lime-rgb) / 0.25); }
.tag.改过 { color: var(--cyan-fg); border-color: rgb(var(--cyan-rgb) / 0.25); }
.tag.已撤 { color: var(--violet-fg); border-color: rgb(var(--violet-rgb) / 0.25); }
.tag.跳过,
.tag.失败 { color: var(--amber-fg); border-color: rgb(var(--amber-rgb) / 0.25); }
.foot {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  height: 34px;
  padding: 0 18px;
  border-top: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 7px;
  letter-spacing: 0.04em;
  color: var(--faint);
}
.toast {
  position: absolute;
  left: 50%;
  bottom: 46px;
  transform: translateX(-50%);
  padding: 7px 14px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 11px;
  color: var(--accent-fg);
  box-shadow: var(--shadow);
  white-space: nowrap;
  z-index: 2;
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
