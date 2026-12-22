<script setup lang="ts">
// 记忆面板（DESIGN §17）。回答的是「它到底记住了我什么」。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, onChange, type MemoryHist, type MemoryItem } from "../lib/ipc";
import { closeLayer, isTopLayer, memoryTab, openLayer, pendingMemory } from "../lib/bus";
import { triggerLabel } from "../lib/prep";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

type Tab = "core" | "archival" | "cand" | "history";
const TABS: { k: Tab; label: string }[] = [
  { k: "core", label: "核心" },
  { k: "archival", label: "归档" },
  { k: "cand", label: "候选" },
  { k: "history", label: "历史" },
];
const KINDS: { k: string; label: string }[] = [
  { k: "pref", label: "偏好" },
  { k: "project", label: "项目" },
  { k: "person", label: "人物" },
  { k: "event", label: "事件" },
  { k: "routine", label: "流程" },
  { k: "fact", label: "事实" },
];
const KIND_LABEL: Record<string, string> = Object.fromEntries(KINDS.map((x) => [x.k, x.label]));
const CORE_MAX = 12;
const CORE_TOKENS = 800;
const PIN_MAX = 6;

const list = ref<MemoryItem[]>([]);
const hist = ref<MemoryHist[]>([]);
const usage = ref<[number, number]>([0, 0]);
const q = ref("");
const editing = ref<string | null>(null);
const draft = ref("");
const adding = ref(false);
const newText = ref("");
const newKind = ref("fact");
const addBox = ref<HTMLInputElement | null>(null);
/** v0.80：Esc 取消就地编辑。置位后这次失焦（blur）不再触发 saveEdit，否则刚按 Esc 又把改动写回去了。 */
let editCancelled = false;
const err = ref("");
const busy = ref(false);
const flash = ref("");
const hotKey = ref<string | null>(null);
let flashTimer = 0;
let hotTimer = 0;

/** 就地反馈。这一页的动作都很小（改一句、提一条），用 toast 比刷一个
 *  状态条轻；三秒后自己消失。 */
function say(msg: string): void {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}
const tab = computed<Tab>(() => memoryTab.value);

function clock(ms: number): string {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}
/** 10.28 这种短日期。跨年的在这里极罕见，所以不带年份。 */
function day(ms: number): string {
  const d = new Date(ms);
  return String(d.getMonth() + 1).padStart(2, "0") + "." + String(d.getDate()).padStart(2, "0");
}

const counts = computed(() => ({
  core: list.value.filter((m) => m.layer === "core").length,
  archival: list.value.filter((m) => m.layer === "archival").length,
  cand: list.value.filter((m) => m.layer === "cand").length,
  history: hist.value.length,
}));
/** 核心层容量：条数是硬上限（12），token 数是软目标（800）。进度条按条数画，
 *  因为 12 条是用户能自己数的那个数。 */
const capPct = computed(() => Math.min(100, Math.round((usage.value[0] / CORE_MAX) * 100)));
const capLabel = computed(() => {
  const [n, tok] = usage.value;
  return "核心 " + n + " / " + CORE_MAX + " 条 · 约 " + tok + " / " + CORE_TOKENS + " tokens";
});

/** v0.80（DESIGN §17.2）：搜索同时匹配正文与来源（你说 / note:12 / 推断 1 次 …）。 */
function hit(m: MemoryItem): boolean {
  const t = q.value.trim().toLowerCase();
  if (!t) return true;
  return m.value.toLowerCase().includes(t) || m.source.toLowerCase().includes(t);
}
/** 当前页签的可见行，按六类分组。搜索时空分组不出现，免得半屏都是空标题。 */
const groups = computed(() => {
  const layer = tab.value === "archival" ? "archival" : "core";
  const rows = list.value.filter((m) => m.layer === layer && hit(m));
  return KINDS.map((k) => ({ ...k, rows: rows.filter((m) => m.kind === k.k) })).filter((g) => g.rows.length);
});
const cands = computed(() => list.value.filter((m) => m.layer === "cand" && hit(m)));
/** 历史行：搜任务目标与结果标签。 */
const histRows = computed(() => {
  const t = q.value.trim().toLowerCase();
  if (!t) return hist.value;
  return hist.value.filter((h) => h.goal.toLowerCase().includes(t) || h.tag.includes(t));
});
const stat = computed(() => {
  if (tab.value === "history") return "最近 " + counts.value.history + " 次任务 · 90 天保留";
  if (tab.value === "cand") return "候选 " + counts.value.cand + " 条 · 转正后才参与检索";
  return "核心 " + counts.value.core + " / " + CORE_MAX + " · 归档 " + counts.value.archival + " · 候选 " + counts.value.cand;
});

/** 从全局搜索点进来的那条记忆：清掉面板内的搜索词，定位到它所在页签并闪一下。
 *  面板还没真正打开时先不消费信号，等 open 变真后的那次 load 再接住。 */
async function revealPending(): Promise<void> {
  if (!props.open) return;
  const key = pendingMemory.value;
  if (key == null) return;
  pendingMemory.value = null;
  if (q.value) q.value = "";
  hotKey.value = key;
  await nextTick();
  const el = document.querySelector(`.mem [data-key="${CSS.escape(key)}"]`);
  el?.scrollIntoView({ block: "center" });
  clearTimeout(hotTimer);
  hotTimer = window.setTimeout(() => {
    if (hotKey.value === key) hotKey.value = null;
  }, 2600);
}

async function load(): Promise<void> {
  try {
    list.value = await invoke<MemoryItem[]>("memory_list");
    usage.value = await invoke<[number, number]>("memory_usage");
    hist.value = await invoke<MemoryHist[]>("memory_history", { limit: 30 });
    err.value = "";
    await revealPending();
  } catch (e) {
    err.value = String(e);
  }
}

/** 每次写操作之后重读一遍。用户在这一页做的是「让它记对」，
 *  列表必须立刻反映真实状态，否则改了看不出改了。 */
async function apply(fn: () => Promise<unknown>, ok?: string): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  try {
    await fn();
    await load();
    if (ok) say(ok);
  } catch (e) {
    say(String(e));
  } finally {
    busy.value = false;
  }
}

function startEdit(m: MemoryItem): void {
  editCancelled = false;
  editing.value = m.key;
  draft.value = m.value;
}
/** Esc：放弃这次改动，不落库（v0.80 修复此前失焦仍会把草稿存进去的问题）。 */
function cancelEdit(): void {
  editCancelled = true;
  editing.value = null;
}
async function saveEdit(m: MemoryItem): Promise<void> {
  if (editCancelled) {
    editCancelled = false;
    return;
  }
  const v = draft.value.trim();
  if (!v || v === m.value) {
    editing.value = null;
    return;
  }
  await apply(() => invoke("memory_update", { key: m.key, value: v, by_user: true }), "改好了 · 来源记作「你改的」");
  editing.value = null;
}
/** v0.80（DESIGN §17.2 底部「＋ 新增」）：打开新增框并把光标放进去。 */
async function openAdd(): Promise<void> {
  adding.value = true;
  await nextTick();
  addBox.value?.focus();
}
async function togglePin(m: MemoryItem): Promise<void> {
  await apply(
    () => invoke("memory_pin", { key: m.key, pinned: !m.pinned }),
    m.pinned ? "已取消常驻" : "已设为常驻 · 每轮都带着",
  );
}
async function remove(m: MemoryItem): Promise<void> {
  await apply(() => invoke("memory_delete", { key: m.key }), "删掉了 · 它不会再提这事");
}
/** 候选转正：进归档（不直接进核心——核心每轮注入，放进去要挑）。 */
async function accept(m: MemoryItem): Promise<void> {
  await apply(() => invoke("memory_layer", { key: m.key, layer: "archival" }), "转正了 · 已进归档");
}
async function ignore(m: MemoryItem): Promise<void> {
  await apply(() => invoke("memory_delete", { key: m.key }), "忽略了 · 这条不再影响它");
}
/** 归档提到核心。超过 12 条时后端会把最老的降级而不是报错，
 *  因为此刻用户表达的是偏好，不该被容量拦住。 */
async function promote(m: MemoryItem): Promise<void> {
  await apply(() => invoke("memory_layer", { key: m.key, layer: "core" }), "已提到核心 · 每轮都带着");
}
async function addNew(): Promise<void> {
  const t = newText.value.trim();
  if (!t) {
    adding.value = false;
    return;
  }
  await apply(() => invoke("memory_save", { text: t, kind: newKind.value, source: "你说" }), "记住了");
  newText.value = "";
  adding.value = false;
}
function onKey(e: KeyboardEvent): void {
  if (!props.open) return;
  if (e.key !== "Escape") return;
  e.preventDefault();
  e.stopPropagation();
  // 搜索框有词先清词，再按一次才关（与命令面板同一套习惯）。
  if (q.value) {
    q.value = "";
    return;
  }
  if (adding.value) {
    adding.value = false;
    return;
  }
  if (editing.value) {
    cancelEdit();
    return;
  }
  // 从抽屉里进来的：Esc 关的是这一层，不是下面那一层（bus.ts openLayer）。
  if (!isTopLayer("memory")) return;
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
  clearTimeout(hotTimer);
  off?.();
});
// 面板已经开着时又从全局搜索跳进来：open 没变，靠这个信号重读并定位。
watch(pendingMemory, (v) => {
  if (v != null) void load();
});
watch(
  () => props.open,
  (v) => {
    if (v) {
      openLayer("memory");
      void load();
    } else closeLayer("memory");
  },
  { immediate: true },
);
// 切页签就重读一次。这一页的四个页签读的是同一张表的四层，
// 而写操作也可能来自抽屉里的 Agent 轮次（候选人从 buzz 到 cand 再到 core），
// 只在挂载时读一次会让计数与实际不一致。
watch(tab, () => void load());
</script>

<template>
  <div class="mem-scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="mem" :class="{ on: props.open }">
    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>
    <div class="mh">
      <div class="mh-l">
        <h3>记忆</h3>
        <span class="sub">{{ stat }}</span>
      </div>
      <button class="x" @click="emit('close')" title="关闭">×</button>
    </div>

    <div class="tabs">
      <button
        v-for="t in TABS"
        :key="t.k"
        :class="{ on: tab === t.k }"
        @click="memoryTab = t.k"
      >
        {{ t.label }}<i>{{ counts[t.k] }}</i>
      </button>
    </div>

    <div class="cap">
      <div class="cap-t">
        <span>{{ capLabel }}</span>
        <em>每轮注入这些</em>
      </div>
      <div class="cap-bar"><i :style="{ width: capPct + '%' }" /></div>
    </div>

    <div class="search">
      <input v-model="q" placeholder="搜内容或来源…" data-mem-q />
      <button v-if="tab !== 'history'" class="add" @click="adding ? (adding = false) : openAdd()">记一条</button>
    </div>

    <div v-if="adding" class="addbox">
      <input
        ref="addBox"
        v-model="newText"
        placeholder="它该记住什么？例如「评审稿先给结论，再给过程」"
        @keydown.enter="addNew"
        @keydown.esc.stop="adding = false"
      />
      <div class="addrow">
        <select v-model="newKind">
          <option v-for="k in KINDS" :key="k.k" :value="k.k">{{ k.label }}</option>
        </select>
        <button class="ok" @click="addNew">记下</button>
        <button class="gh" @click="adding = false">取消</button>
      </div>
    </div>

    <div class="body">
      <!-- 核心 / 归档：按六类分组，每行可改可删可常驻 -->
      <template v-if="tab === 'core' || tab === 'archival'">
        <p v-if="err" class="err">{{ err }}</p>
        <p v-else-if="!groups.length" class="empty">
          {{ q ? '没有匹配的记忆' : tab === 'core' ? '核心还是空的。它会从对话里慢慢攒，也可以现在「记一条」。' : '归档里还没有东西。' }}
        </p>
        <section v-for="g in groups" :key="g.k" class="grp">
          <div class="gh"><span class="kind" :class="g.k">{{ g.label }}</span><i>{{ g.rows.length }}</i></div>
          <div
            v-for="m in g.rows"
            :key="m.key"
            class="row"
            :class="{ pin: m.pinned, low: m.conf < 0.65, hot: hotKey === m.key }"
            :data-key="m.key"
            :data-source="m.source"
            :data-conf="m.conf"
            :data-layer="m.layer"
          >
            <div class="txt">
              <input
                v-if="editing === m.key"
                v-model="draft"
                class="edit"
                data-mem-edit
                @keydown.enter="saveEdit(m)"
                @keydown.esc.stop="cancelEdit()"
                @blur="saveEdit(m)"
              />
              <p v-else class="val" @dblclick="startEdit(m)">{{ m.value }}</p>
              <div class="meta">
                <span class="src">来源 {{ m.source }}</span>
                <span>·</span>
                <span>{{ day(m.updated_at) }}</span>
                <span>·</span>
                <span>置信 {{ m.conf.toFixed(2) }}</span>
                <span v-if="m.pinned" class="tagpin">常驻</span>
                <span v-if="m.hits > 1" class="taghit">命中 {{ m.hits }} 次</span>
              </div>
            </div>
            <div class="acts">
              <button v-if="tab === 'archival'" @click="promote(m)" title="提到核心层">↑</button>
              <button @click="togglePin(m)" :title="m.pinned ? '取消常驻' : '设为常驻'">{{ m.pinned ? '★' : '☆' }}</button>
              <button @click="startEdit(m)" title="编辑">✎</button>
              <button @click="remove(m)" title="删除" class="del">×</button>
            </div>
          </div>
        </section>
      </template>

      <!-- 候选：它想记住但还不确定，等你点头 -->
      <template v-else-if="tab === 'cand'">
        <p v-if="!cands.length" class="empty">
          还没有候选。置信不到 0.6 的判断会先落在这里，你说第二遍它就转正。
        </p>
        <div v-for="m in cands" :key="m.key" class="cand" :class="{ hot: hotKey === m.key }" :data-key="m.key">
          <div class="ct">
            <span class="kind" :class="m.kind">{{ KIND_LABEL[m.kind] ?? m.kind }}</span>
            <span class="csrc">来源 {{ m.source }} · 置信 {{ m.conf.toFixed(2) }} · {{ day(m.updated_at) }} · 命中 {{ m.hits }} 次</span>
          </div>
          <p class="val">{{ m.value }}</p>
          <div class="crow">
            <button class="ok" data-cand-accept @click="accept(m)">转正</button>
            <button class="gh" @click="ignore(m)">忽略</button>
            <em>转正后进归档 · 不点就一直在候选，不进核心</em>
          </div>
        </div>
      </template>

      <!-- 历史：过去做过什么。这一页只读，因为它记录的是事实。 -->
      <template v-else>
        <p v-if="!histRows.length" class="empty">{{ q ? '没有匹配的任务' : '还没有任务记录。' }}</p>
        <div v-for="h in histRows" :key="h.id" class="hist">
          <time>{{ day(h.created_at) }}<br />{{ clock(h.created_at) }}</time>
          <div class="hb">
            <p class="hg">{{ h.goal }}</p>
            <div class="hm">
              <span>{{ h.steps }} 步 · {{ (h.tokens / 1000).toFixed(1) }}k token · {{ triggerLabel(h.trigger) }}</span>
              <span v-if="h.changes" class="hc">{{ h.changes }} 处改动</span>
            </div>
          </div>
          <span class="tag" :class="h.tag">{{ h.tag }}</span>
        </div>
      </template>
    </div>

    <div class="foot">
      <span>六类：偏好 / 项目 / 人物 / 事件 / 流程 / 事实 · 全部在本地 SQLite</span>
      <button v-if="tab !== 'history'" class="foot-add" data-mem-add @click="openAdd">＋ 新增</button>
      <b>常驻 {{ list.filter((m) => m.pinned).length }} / {{ PIN_MAX }}</b>
    </div>
  </aside>
</template>
<style scoped>
.mem-scrim {
  position: fixed;
  inset: 0;
  z-index: 66;
  background: var(--scrim);
  backdrop-filter: blur(3px);
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.24s ease;
}
.mem-scrim.on {
  opacity: 1;
  pointer-events: auto;
}
.mem {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 67;
  width: 600px;
  max-width: 94vw;
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border-left: 1px solid rgb(var(--tint-rgb) / 0.1);
  backdrop-filter: blur(34px) saturate(140%);
  transform: translateX(100%);
  transition: transform 0.24s ease;
}
.mem.on {
  transform: none;
  /* 阴影只在拉开时给：关着的面板被推到画面外，阴影会从右边缘漏进来压出暗带。 */
  box-shadow: -30px 0 90px var(--shadow-float);
}

/* ---------------- 头 ---------------- */
.mh {
  flex: none;
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 18px 18px 12px;
}
.mh-l h3 {
  margin: 0 0 3px;
  font-size: 13px;
  font-weight: 500;
  letter-spacing: 0.2px;
}
.mh-l .sub {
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

/* ---------------- 页签 ---------------- */
.tabs {
  flex: none;
  display: flex;
  gap: 2px;
  padding: 0 14px;
  border-bottom: 1px solid var(--line);
}
.tabs button {
  position: relative;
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

/* ---------------- 容量 ---------------- */
.cap {
  flex: none;
  padding: 11px 18px 10px;
  border-bottom: 1px solid var(--line);
}
.cap-t {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 10px;
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: 0.05em;
  color: var(--faint);
  margin-bottom: 6px;
}
.cap-t em {
  font-style: normal;
  color: rgb(var(--lime-rgb) / 0.6);
}
.cap-bar {
  height: 3px;
  border-radius: 2px;
  background: rgb(var(--tint-rgb) / 0.07);
  overflow: hidden;
}
.cap-bar i {
  display: block;
  height: 100%;
  border-radius: 2px;
  background: linear-gradient(90deg, rgb(var(--lime-rgb) / 0.45), var(--lime));
  transition: width 0.3s ease;
}

/* ---------------- 搜索 ---------------- */
.search {
  flex: none;
  display: flex;
  gap: 8px;
  align-items: center;
  padding: 10px 18px;
  border-bottom: 1px solid var(--line);
}
.search input {
  flex: 1;
  min-width: 0;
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
.search .add {
  flex: none;
  height: 26px;
  padding: 0 11px;
  font-size: 9.5px;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.24);
  border-radius: 6px;
  background: rgb(var(--lime-rgb) / 0.06);
}
.search .add:hover {
  background: rgb(var(--lime-rgb) / 0.12);
}

/* ---------------- 新增 ---------------- */
.addbox {
  flex: none;
  padding: 10px 18px;
  border-bottom: 1px solid var(--line);
  background: rgb(var(--lime-rgb) / 0.02);
}
.addbox > input {
  width: 100%;
  height: 28px;
  padding: 0 9px;
  font-size: 10px;
  background: var(--well);
  border: 1px solid rgb(var(--lime-rgb) / 0.24);
  border-radius: 6px;
  color: var(--text);
}
.addbox > input:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.5);
}
.addrow {
  display: flex;
  gap: 6px;
  align-items: center;
  margin-top: 7px;
}
.addrow select {
  height: 24px;
  padding: 0 6px;
  font-size: 9.5px;
  background: rgb(var(--tint-rgb) / 0.04);
  border: 1px solid var(--line);
  border-radius: 5px;
  color: var(--muted);
}
.addrow .ok,
.addrow .gh {
  height: 24px;
  padding: 0 10px;
  font-size: 9.5px;
  border-radius: 5px;
}
.addrow .ok {
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.3);
  background: rgb(var(--lime-rgb) / 0.09);
}
.addrow .gh {
  color: var(--faint);
}
.addrow .gh:hover {
  color: var(--muted);
}

/* ---------------- 主体 ---------------- */
.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 6px 18px 18px;
}
.empty {
  margin: 18px 2px;
  font-size: 10px;
  line-height: 1.7;
  color: var(--faint);
}
.err {
  margin: 14px 2px;
  font-size: 10px;
  color: var(--red-fg);
}

/* 六类：一行 = 类型标签 + 正文 + 元信息 */
.grp {
  margin-top: 14px;
}
.gh {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-bottom: 5px;
}
.gh i {
  font-family: var(--mono);
  font-style: normal;
  font-size: 7px;
  color: var(--faint);
}
.kind {
  font-family: var(--mono);
  font-size: 6.5px;
  letter-spacing: 0.1em;
  padding: 1px 4px;
  border-radius: 3px;
  border: 1px solid;
}
.kind.pref { color: var(--violet-fg); border-color: rgb(var(--violet-rgb) / 0.3); background: rgb(var(--violet-rgb) / 0.08); }
.kind.project { color: var(--cyan-fg); border-color: rgb(var(--cyan-rgb) / 0.28); background: rgb(var(--cyan-rgb) / 0.07); }
.kind.person { color: var(--amber-fg); border-color: rgb(var(--amber-rgb) / 0.3); background: rgb(var(--amber-rgb) / 0.08); }
.kind.event { color: var(--coral-fg); border-color: color-mix(in srgb, var(--coral-fg) 28%, transparent); background: color-mix(in srgb, var(--coral-fg) 7%, transparent); }
.kind.routine { color: var(--accent-fg); border-color: rgb(var(--lime-rgb) / 0.26); background: rgb(var(--lime-rgb) / 0.06); }
.kind.fact { color: var(--faint); border-color: rgb(var(--tint-rgb) / 0.12); background: rgb(var(--tint-rgb) / 0.03); }

.row {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 7px 8px 7px 10px;
  border-radius: 7px;
  border-left: 2px solid transparent;
}
.row:hover {
  background: rgb(var(--tint-rgb) / 0.03);
}
.row.pin {
  border-left-color: var(--accent-line);
  background: rgb(var(--lime-rgb) / 0.025);
}
.row.hot,
.cand.hot {
  box-shadow: inset 2px 0 0 var(--accent-line);
  background: rgb(var(--lime-rgb) / 0.12);
}
.txt {
  flex: 1;
  min-width: 0;
}
.val {
  margin: 0;
  font-size: 10px;
  line-height: 1.55;
  color: var(--text);
  word-break: break-word;
}
.row.low .val {
  color: var(--muted);
}
.edit {
  width: 100%;
  height: 24px;
  padding: 0 7px;
  font-size: 10px;
  color: var(--text);
  background: var(--well);
  border: 1px solid rgb(var(--lime-rgb) / 0.35);
  border-radius: 5px;
}
.edit:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.6);
}
.meta {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin-top: 3px;
  font-family: var(--mono);
  font-size: 7px;
  letter-spacing: 0.03em;
  color: var(--faint);
}
.row.low .meta {
  color: rgb(var(--amber-rgb) / 0.7);
}
.meta .src {
  color: var(--muted);
}
.tagpin {
  color: var(--accent-fg);
}
/* v0.80：重复命中过的记忆挂一个次数章，和常驻一样好认。 */
.taghit {
  color: rgb(var(--cyan-rgb) / 0.8);
}
.acts {
  flex: none;
  display: flex;
  gap: 1px;
  opacity: 0;
  transition: opacity 0.15s ease;
}
.row:hover .acts {
  opacity: 1;
}
.acts button {
  width: 20px;
  height: 20px;
  display: grid;
  place-items: center;
  font-size: 9px;
  border-radius: 4px;
  color: var(--faint);
}
.acts button:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.07);
}
.acts button.del:hover {
  color: var(--red-fg);
}

/* ---------------- 候选 ---------------- */
.cand {
  margin-top: 10px;
  padding: 10px 11px;
  border: 1px dashed rgb(var(--amber-rgb) / 0.32);
  border-radius: 8px;
  background: rgb(var(--amber-rgb) / 0.03);
}
.ct {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-bottom: 5px;
}
.csrc {
  font-family: var(--mono);
  font-size: 7px;
  color: rgb(var(--amber-rgb) / 0.7);
}
.crow {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-top: 8px;
}
.crow .ok,
.crow .gh {
  height: 23px;
  padding: 0 11px;
  font-size: 9.5px;
  border-radius: 5px;
}
.crow .ok {
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.3);
  background: rgb(var(--lime-rgb) / 0.09);
}
.crow .gh {
  color: var(--faint);
  border: 1px solid var(--line);
}
.crow .gh:hover {
  color: var(--muted);
}
.crow em {
  font-style: normal;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  margin-left: 2px;
}

/* ---------------- 历史 ---------------- */
.hist {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 8px 0;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.hist time {
  flex: none;
  width: 52px;
  font-family: var(--mono);
  font-size: 7.5px;
  line-height: 1.7;
  color: var(--faint);
}
.hb {
  flex: 1;
  min-width: 0;
}
.hg {
  margin: 0;
  font-size: 10px;
  line-height: 1.5;
  color: var(--text);
  overflow: hidden;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
.hm {
  display: flex;
  gap: 7px;
  margin-top: 3px;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}
.hm .hc {
  color: rgb(var(--cyan-rgb) / 0.7);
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

/* ---------------- 底 ---------------- */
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
.foot b {
  font-weight: 400;
  color: rgb(var(--lime-rgb) / 0.65);
}
/* v0.80：底部「＋ 新增」文字链（DESIGN §17.2） */
.foot-add {
  margin-left: auto;
  padding: 3px 6px;
  border-radius: 5px;
  font: inherit;
  letter-spacing: 0.04em;
  color: var(--accent-fg);
  border: 1px solid transparent;
}
.foot-add:hover {
  border-color: rgb(var(--lime-rgb) / 0.28);
  background: rgb(var(--lime-rgb) / 0.06);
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
