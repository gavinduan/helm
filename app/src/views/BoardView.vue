<script setup lang="ts">
// 首屏卡片网格。布局来自 lib/layout.ts（存 settings.layout），
// 拖动排序 / ± 改宽度 / × 移除 / 卡片库加回，都走同一份 Layout 对象。
//
// v0.68：布局编辑改成「改一下就存一下」。以前拖一下位置、调一下宽度、移除或换预设，
// 只要没点「完成」就直接关窗 / 切页，这一轮就白做了。现在：
//   · 每次改动后 260ms 防抖写进 settings.layout（连点 + / − 合并成一次写入）；
//   · 点「完成」、切到别的页、关窗或组件卸载时立刻把还没写的补上；
//   · 保留本轮第一次动之前的快照，「撤销本次改动」一键回到动手前的样子（同样落库）。
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { CARD_META, DEFAULT_LAYOUT, PRESETS, loadLayout, normalize, saveLayout, type Layout } from "../lib/layout";
import { layoutAsk } from "../lib/bus";
import ClockCard from "../cards/ClockCard.vue";
import TodayCard from "../cards/TodayCard.vue";
import SideCard from "../cards/SideCard.vue";
import NotesCard from "../cards/NotesCard.vue";
import LauncherCard from "../cards/LauncherCard.vue";
import AgentCard from "../cards/AgentCard.vue";
import FocusCard from "../cards/FocusCard.vue";
import ClipCard from "../cards/ClipCard.vue";
import CalendarCard from "../cards/CalendarCard.vue";
import PlaceholderCard from "../cards/PlaceholderCard.vue";

const AUTOSAVE_MS = 260;

// 卡片里的「全部 →」得能换页。之前这里是空壳，点了没反应。
const emit = defineEmits<{ (e: "open", view: "home" | "notes" | "todos" | "apps" | "clips" | "calendar" | "focus" | "settings"): void }>();

const layout = ref<Layout>(normalize(null));
const editing = ref(false);
const libOpen = ref(false);
const dragId = ref<string | null>(null);
const saving = ref(false);
const savedAt = ref("");
/** 本轮编辑第一次动手之前的布局；null = 还没动过（撤销不可用）。 */
const undoSnap = ref<Layout | null>(null);
let saveTimer = 0;
let pending = false;
/** 是否已经有一次写库排进队列（还没开始执行）——避免「离开页面」时重复排第二次。 */
let scheduled = false;
let saveChain: Promise<void> = Promise.resolve();

function cloneLayout(l: Layout): Layout {
  return { version: 1, cards: l.cards.map((c) => ({ ...c })) };
}

/** 记下第一次改动之前的快照——之后同一轮里无论再改多少下，撤销都回到这里。 */
function touch() {
  if (!undoSnap.value) undoSnap.value = cloneLayout(layout.value);
}

async function persist() {
  const snap = cloneLayout(layout.value);
  // 从这里起「当前这份改动」已经交给这次写库；写的过程中若又有新改动，
  // queueSave 会把 pending 重新置真，不会丢。
  pending = false;
  saving.value = true;
  try {
    await saveLayout(snap);
    savedAt.value = new Date().toLocaleTimeString("zh-CN", { hour12: false });
  } catch (e) {
    // 保留失败原因让用户看见；下一次改动会再试一次。
    savedAt.value = `保存失败：${e}`;
  } finally {
    saving.value = false;
  }
}

/** 防抖落库：一次改动后等 260ms，期间再改就重新计时。写入按队列串行，不会乱序。 */
function chainPersist(): Promise<void> {
  if (scheduled) return saveChain;
  scheduled = true;
  saveChain = saveChain.then(async () => {
    scheduled = false;
    await persist();
  });
  return saveChain;
}

function queueSave() {
  if (savedAt.value.startsWith("保存失败")) savedAt.value = "";
  pending = true;
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    saveTimer = 0;
    void chainPersist();
  }, AUTOSAVE_MS);
}

/** 立刻把还没写的写掉（不抖动、不等下一拍）。 */
function flushSave(): Promise<void> {
  if (saveTimer) { clearTimeout(saveTimer); saveTimer = 0; }
  if (pending && !scheduled) return chainPersist();
  return saveChain;
}

// 侧栏切页前看这个标记：还有没写的就等写库完成再切（App.vue 的 leaveGuard 只认它）。
watch(editing, (on) => {
  if (on) (window as any).__boardDirty = () => pending || saving.value || saveTimer !== 0;
  else delete (window as any).__boardDirty;
});

onMounted(async () => {
  (window as any).__boardLeave = flushSave;
  layout.value = await loadLayout();
  // 截图/演示入口：?edit=1 直接进编辑态，?preset=dev 直接套预设。
  // 和原型的 ?palette / ?focus 一套思路——状态要能被 URL 唤起，否则没法自动截图。
  const q = new URLSearchParams(location.search);
  const p = q.get("preset");
  if (p) applyPreset(p);
  if (q.has("edit")) editing.value = true;
});

/** v0.77：别处改了布局（首次引导第 2 步、设置里的预设……）→ 重新读一遍。
 *  总览是常驻视图，只在 onMounted 读过一次；不重读的话引导里关掉的卡片还挂在首屏。
 *  编辑中不抢：先把手头还没落库的改动写完，再以库里那份为准。 */
let reloading = false;
watch(layoutAsk, async () => {
  if (reloading) return;
  reloading = true;
  try {
    if (editing.value) await flushSave();
    await saveChain;
    layout.value = await loadLayout();
    undoSnap.value = null;
    pending = false;
  } finally {
    reloading = false;
  }
});

const visible = computed(() => layout.value.cards.filter((c) => !c.hidden));
const canUndo = computed(() => !!undoSnap.value);

function undoAll() {
  if (!undoSnap.value) return;
  layout.value = cloneLayout(undoSnap.value);
  undoSnap.value = null;
  pending = true;
  void flushSave();
}

function metaOf(id: string) {
  return CARD_META[id] ?? { name: id, min: 3, max: 6 };
}

async function toggleEdit() {
  editing.value = !editing.value;
  if (editing.value) {
    // 新一轮编辑：上一轮已经落库的改动不再算「本次」，撤销从这一轮的起点算。
    undoSnap.value = null;
    savedAt.value = "";
  }
  if (!editing.value) {
    libOpen.value = false;
    await flushSave();
  }
}

function bump(id: string, delta: number) {
  const c = layout.value.cards.find((x) => x.id === id);
  if (!c) return;
  const m = metaOf(id);
  const next = Math.max(m.min, Math.min(6, c.span + delta));
  if (next === c.span) return; // 已经到边界了，不算改动
  touch();
  c.span = next;
  queueSave();
}

function remove(id: string) {
  const c = layout.value.cards.find((x) => x.id === id);
  if (!c || c.hidden) return;
  touch();
  c.hidden = true;
  queueSave();
}

function add(id: string) {
  const c = layout.value.cards.find((x) => x.id === id);
  if (!c || !c.hidden) return;
  touch();
  c.hidden = false;
  queueSave();
}

function onDragStart(id: string, e: DragEvent) {
  if (!editing.value) return;
  dragId.value = id;
  e.dataTransfer?.setData("text/plain", id);
  if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
}

function onDrop(targetId: string) {
  if (!editing.value || !dragId.value || dragId.value === targetId) return;
  const cards = layout.value.cards;
  const from = cards.findIndex((c) => c.id === dragId.value);
  const to = cards.findIndex((c) => c.id === targetId);
  if (from < 0 || to < 0) return;
  touch();
  const [moved] = cards.splice(from, 1);
  cards.splice(to, 0, moved);
  dragId.value = null;
  // 拖完就排一次落库，不再等「完成」。
  queueSave();
}

function applyPreset(key: string) {
  const p = PRESETS.find((x) => x.key === key);
  if (!p) return;
  touch();
  layout.value = normalize(JSON.parse(JSON.stringify(p.layout)));
  queueSave();
}

function reset() {
  touch();
  layout.value = normalize(JSON.parse(JSON.stringify(DEFAULT_LAYOUT)));
  queueSave();
}

const hiddenCards = computed(() => layout.value.cards.filter((c) => c.hidden));

async function toggleLib() {
  if (!editing.value) {
    editing.value = true;
    undoSnap.value = null;
    savedAt.value = "";
  }
  libOpen.value = !libOpen.value;
}

onBeforeUnmount(() => {
  delete (window as any).__boardDirty;
  delete (window as any).__boardLeave;
  // 切到别的页或窗口关闭：还没写的立刻写，不等防抖。
  void flushSave();
});

defineExpose({ flushSave });
</script>


<template>
  <div class="board" :class="{ editing }">
    <header class="bar">
      <div class="title">
        <h1>总览</h1>
        <span v-if="savedAt || saving" class="saved" :class="{ bad: savedAt.startsWith('保存失败') }" role="status" aria-live="polite">
          {{ saving ? "保存中…" : savedAt.startsWith("保存失败") ? savedAt : `布局已存 · ${savedAt}` }}
        </span>
      </div>
      <div class="acts">
        <button class="ghost" @click="toggleLib">卡片库</button>
        <button class="ghost" :class="{ on: editing }" @click="toggleEdit">
          {{ editing ? "完成" : "编辑布局" }}
        </button>
      </div>
    </header>

    <transition name="fade">
      <div v-if="editing" class="editbar">
        <span class="lbl">预设</span>
        <button v-for="p in PRESETS" :key="p.key" class="chip" @click="applyPreset(p.key)">{{ p.name }}</button>
        <button class="chip reset" @click="reset">恢复默认</button>
        <button class="chip undo" :disabled="!canUndo" title="回到这一轮动手之前" @click="undoAll">撤销本次</button>
        <span class="tip">改一下就存 · 拖动换位 · − / + 改宽度 · × 移除</span>
      </div>
    </transition>

    <transition name="fade">
      <aside v-if="libOpen" class="library">
        <header>
          <h3>卡片库</h3>
          <button @click="libOpen = false">×</button>
        </header>
        <ul>
          <li v-for="c in layout.cards" :key="c.id">
            <span class="n">{{ metaOf(c.id).name }}</span>
            <span class="st">{{ c.hidden ? "已移除" : `${c.span} 列` }}</span>
            <button class="mini" @click="c.hidden ? add(c.id) : remove(c.id)">
              {{ c.hidden ? "添加" : "移除" }}
            </button>
          </li>
        </ul>
      </aside>
    </transition>

    <div class="grid">
      <section
        v-for="c in visible"
        :key="c.id"
        class="cell"
        :class="{ dragging: dragId === c.id }"
        :data-card="c.id"
        :data-span="c.span"
        :style="{ gridColumn: `span ${c.span}` }"
        :draggable="editing"
        @dragstart="onDragStart(c.id, $event)"
        @dragover.prevent
        @drop.prevent="onDrop(c.id)"
      >
        <ClockCard v-if="c.id === 'clock'" @open="emit('open', $event)" />
        <TodayCard v-else-if="c.id === 'today'" />
        <SideCard v-else-if="c.id === 'side'" />
        <NotesCard v-else-if="c.id === 'notes'" @open-all="emit('open', 'notes')" />
        <LauncherCard v-else-if="c.id === 'launcher'" @open-all="emit('open', 'apps')" />
        <AgentCard v-else-if="c.id === 'ai'" />
        <ClipCard v-else-if="c.id === 'clipboard'" @open-all="emit('open', 'clips')" />
        <CalendarCard v-else-if="c.id === 'calendar'" @open-all="emit('open', 'calendar')" />
        <FocusCard v-else-if="c.id === 'focus'" />
        <PlaceholderCard v-else :name="metaOf(c.id).name" :id="c.id" />

        <div v-if="editing" class="tools">
          <button class="tc grip" title="拖动">⠿</button>
          <button class="tc" title="缩窄" @click.stop="bump(c.id, -1)">−</button>
          <span class="cs">{{ c.span }} 列</span>
          <button class="tc" title="加宽" @click.stop="bump(c.id, 1)">+</button>
          <button class="tc rm" title="移除" @click.stop="remove(c.id)">×</button>
        </div>
      </section>

      <div v-if="editing && hiddenCards.length" class="hidden-note">
        已移除 {{ hiddenCards.length }} 张（{{ hiddenCards.map((c) => metaOf(c.id).name).join(" / ") }}）· 从「卡片库」加回
      </div>
    </div>
  </div>
</template>

<style scoped>
.board {
  flex: 1;
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.bar {
  flex: none;
  display: flex;
  align-items: baseline;
  gap: 12px;
  padding: 2px 2px 14px;
}
.title {
  display: flex;
  align-items: baseline;
  gap: 10px;
}
h1 {
  margin: 0;
  font-family: var(--display);
  font-weight: 300;
  font-size: 15px;
  letter-spacing: 2.4px;
  text-transform: uppercase;
  color: var(--muted);
}
.saved {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  letter-spacing: 0.5px;
}
.saved.bad {
  color: var(--red-fg);
}
.acts {
  margin-left: auto;
  display: flex;
  gap: 6px;
}
.ghost {
  height: 26px;
  padding: 0 11px;
  border: 1px solid var(--line);
  border-radius: 8px;
  font-size: 11px;
  color: var(--muted);
}
.ghost:hover {
  color: var(--text);
  border-color: var(--line-2);
}
.ghost.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.4);
  background: var(--lime-dim);
}
.editbar {
  flex: none;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 2px 12px;
}
.lbl {
  font-family: var(--mono);
  font-size: 9px;
  letter-spacing: 1px;
  color: var(--faint);
  margin-right: 2px;
}
.chip {
  height: 24px;
  padding: 0 10px;
  border-radius: 7px;
  border: 1px solid var(--line);
  font-size: 10.5px;
  color: var(--muted);
}
.chip:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.chip.reset {
  margin-left: 4px;
  color: var(--faint);
}
.chip.undo {
  margin-left: 2px;
  color: var(--muted);
}
.chip.undo:disabled {
  opacity: 0.4;
  cursor: default;
}
.chip.undo:not(:disabled):hover {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / 0.4);
}
.tip {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.library {
  position: absolute;
  top: 44px;
  right: 40px;
  width: 244px;
  z-index: 20;
  background: var(--surface-2);
  border: 1px solid var(--line-2);
  border-radius: 14px;
  box-shadow: var(--shadow);
  backdrop-filter: blur(24px);
  padding: 10px;
}
.library header {
  display: flex;
  align-items: center;
  padding: 0 2px 8px;
  border-bottom: 1px solid var(--line);
  margin-bottom: 6px;
}
.library h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
}
.library header button {
  margin-left: auto;
  color: var(--faint);
  font-size: 15px;
  line-height: 1;
}
.library ul {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.library li {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 5px 4px;
  border-radius: 7px;
}
.library li:hover {
  background: var(--panel);
}
.n {
  font-size: 11.5px;
}
.st {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.mini {
  width: 44px;
  height: 21px;
  border-radius: 6px;
  border: 1px solid var(--line-2);
  font-size: 10px;
  color: var(--muted);
}
.mini:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.4);
}
.board {
  position: relative;
}
.grid {
  flex: 1;
  min-height: 0;
  overflow: auto;
  display: grid;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  /* 行高均分可用高度（1fr），但每行不低于 208px。
     首屏要"一眼扫完三行"，多出来的内容由卡片内部滚动消化，
     不把整页变成一条长列表。 */
  grid-auto-rows: minmax(196px, 1fr);
  gap: 14px;
  align-content: stretch;
}
.cell {
  position: relative;
  min-width: 0;
  min-height: 0;
}
.editing .cell {
  outline: 1px dashed rgb(var(--lime-rgb) / 0.28);
  outline-offset: 3px;
  border-radius: 16px;
  cursor: grab;
}
.editing .cell:hover {
  outline-color: rgb(var(--lime-rgb) / 0.6);
}
.cell.dragging {
  opacity: 0.35;
}
.editing .cell > :deep(*) {
  pointer-events: none;
}
/* 工具条是 .cell 的直接子元素，会被上面那条通配规则一起冻住（v0.68 真机发现：编辑态下 − / + / × 点不动）。
   这里用更高的特异性把它放开。 */
.editing .cell > .tools {
  pointer-events: auto;
}
.tools {
  position: absolute;
  right: 8px;
  bottom: 8px;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 4px 5px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  pointer-events: auto;
  z-index: 5;
}
.tc {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  display: grid;
  place-items: center;
  font-size: 12px;
  color: var(--muted);
}
.tc:hover {
  background: var(--panel-2);
  color: var(--text);
}
.tc.rm:hover {
  color: var(--red-fg);
}
.tc.grip {
  cursor: grab;
  color: var(--faint);
}
.cs {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  padding: 0 2px;
}
.hidden-note {
  grid-column: 1 / -1;
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
  padding: 8px 2px;
}
.fade-enter-active,
.fade-leave-active {
  transition: opacity 160ms;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
