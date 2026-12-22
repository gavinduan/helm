<script setup lang="ts">
// 变更面板（DESIGN §16）。回答的是「它这两天到底动过我什么」。
//
// 和抽屉时间线的分工（§16.5）：时间线是过程（读也算、按事件排），
// 这里只有写操作、按天按任务聚合、每一处都能回滚。
// 所以时间线里点一行不会跳到这里——它们不是同一份数据的两种视图。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, onChange } from "../lib/ipc";
import { closeLayer, isTopLayer, openLayer } from "../lib/bus";
import {
  canUndo,
  emptyDiffText,
  foldDiff,
  groupUndoableN,
  isReverted,
  metaAction,
  signOf,
  tagText,
  wholeLabel,
} from "../lib/changeView";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: [] }>();

interface Change {
  id: number;
  task_id: number | null;
  checkpoint_id: number | null;
  task_goal: string | null;
  tool: string;
  op: string;
  path: string | null;
  added: number;
  removed: number;
  undoable: boolean;
  undone_at: number | null;
  summary: string;
  diff: { kind: string; text: string }[];
  created_at: number;
}

const OP_LABEL: Record<string, string> = {
  create: "新建",
  update: "修改",
  move: "移动",
  trash: "删除",
  run: "执行",
};

type Filter = "all" | "today" | "undo" | "no";

const list = ref<Change[]>([]);
const filter = ref<Filter>("all");
const loading = ref(false);
const err = ref("");
/** 折起来的任务。默认全展开：面板一进来就是「给你看清单」，
 *  再点一次才展开那种设计在这儿只会多两次点击。 */
const folded = ref<Set<string>>(new Set());
/** 展开 diff 的那一行（同时只开一行，和工具面板一致）。 */
const openRow = ref<number | null>(null);
const busy = ref(false);

function clock(ms: number): string {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

function dayStartOf(ms: number): number {
  const d = new Date(ms);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

function dayLabel(key: number): { label: string; sub: string } {
  const diff = Math.round((dayStartOf(Date.now()) - key) / 86400000);
  const d = new Date(key);
  const sub = d.getMonth() + 1 + "." + d.getDate();
  if (diff === 0) return { label: "今天", sub };
  if (diff === 1) return { label: "昨天", sub };
  return { label: "周" + "日一二三四五六"[d.getDay()], sub };
}

/** 筛选只影响「看得见哪些」，计数永远按全量算——
 *  否则过滤到「可撤销」之后那个数字会变成「可撤销里还能撤销的」，看着像 bug。 */
const counts = computed(() => {
  const today0 = dayStartOf(Date.now());
  return {
    all: list.value.length,
    today: list.value.filter((c) => c.created_at >= today0).length,
    undo: list.value.filter((c) => canUndo(c)).length,
    no: list.value.filter((c) => !c.undoable).length,
  };
});

const FILTERS: { k: Filter; label: string }[] = [
  { k: "all", label: "全部" },
  { k: "today", label: "今天" },
  { k: "undo", label: "可撤销" },
  { k: "no", label: "不可撤销" },
];

function pass(c: Change): boolean {
  if (filter.value === "all") return true;
  if (filter.value === "today") return c.created_at >= dayStartOf(Date.now());
  if (filter.value === "undo") return canUndo(c);
  return !c.undoable;
}

interface Group {
  key: string;
  title: string;
  at: number;
  taskId: number | null;
  rows: Change[];
  undoableN: number;
}

interface Day {
  key: number;
  label: string;
  sub: string;
  n: number;
  tasks: Group[];
}

/** 按天 → 按任务二级聚合。任务名取 agent_tasks.goal（LEFT JOIN 出来的），
 *  没有任务的就按「那一处」自成一组——手动调命令产生的变更也得看得见。 */
const days = computed<Day[]>(() => {
  const out: Day[] = [];
  const byDay = new Map<number, Day>();
  const byTask = new Map<string, Group>();
  for (const c of list.value) {
    if (!pass(c)) continue;
    const dk = dayStartOf(c.created_at);
    let day = byDay.get(dk);
    if (!day) {
      const l = dayLabel(dk);
      day = { key: dk, label: l.label, sub: l.sub, n: 0, tasks: [] };
      byDay.set(dk, day);
      out.push(day);
    }
    const tk = c.task_id != null ? "t" + c.task_id : "c" + c.id;
    let g = byTask.get(tk);
    if (!g) {
      g = {
        key: tk,
        title: c.task_goal || (c.path ? c.path.replace(/^[a-z]+\/\s*/, "") : "一处变更"),
        at: c.created_at,
        taskId: c.task_id,
        rows: [],
        undoableN: 0,
      };
      byTask.set(tk, g);
      day.tasks.push(g);
    }
    g.rows.push(c);
    day.n += 1;
  }
  for (const g of byTask.values()) g.undoableN = groupUndoableN(g.rows);
  return out.sort((a, b) => b.key - a.key);
});

const shown = computed(() => days.value.reduce((n, d) => n + d.n, 0));

function isOpen(key: string): boolean {
  return !folded.value.has(key);
}

function toggleTask(key: string): void {
  const s = new Set(folded.value);
  if (s.has(key)) s.delete(key);
  else s.add(key);
  folded.value = s;
}

async function load(): Promise<void> {
  loading.value = true;
  err.value = "";
  try {
    list.value = await invoke<Change[]>("change_list", { filter: "all", limit: 400 });
  } catch (e) {
    err.value = String(e);
  } finally {
    loading.value = false;
  }
}

async function undo(c: Change): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  try {
    const after = await invoke<Change>("change_undo", { id: c.id });
    const i = list.value.findIndex((x) => x.id === c.id);
    if (i >= 0) list.value[i] = after;
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}

async function undoWhole(g: Group): Promise<void> {
  if (busy.value || g.taskId == null) return;
  busy.value = true;
  try {
    await invoke<number>("change_undo_task", { task_id: g.taskId });
    await load();
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}

/** 全部撤销：把还站着的每一处都退回去。逐条调而不是加一个新命令——
 *  回滚本来就要留痕，逐条记的时间戳正好说明「一次点了全部」。 */
async function undoAll(): Promise<void> {
  if (busy.value) return;
  const ids = list.value.filter((c) => canUndo(c)).map((c) => c.id);
  if (!ids.length) return;
  busy.value = true;
  try {
    for (const id of ids) {
      const after = await invoke<Change>("change_undo", { id });
      const i = list.value.findIndex((x) => x.id === id);
      if (i >= 0) list.value[i] = after;
    }
  } catch (e) {
    err.value = String(e);
  } finally {
    busy.value = false;
  }
}

function onKey(e: KeyboardEvent): void {
  if (e.key !== "Escape") return;
  if (openRow.value != null) {
    // 展开的 diff 比整层更"上面"：先收它，再退层。
    e.stopPropagation();
    openRow.value = null;
    return;
  }
  if (!props.open) return;
  if (!isTopLayer("changes")) return;
  e.stopPropagation();
  emit("close");
}

watch(
  () => props.open,
  (v) => (v ? openLayer("changes") : closeLayer("changes")),
  { immediate: true },
);

let off: (() => void) | null = null;
onMounted(async () => {
  // 抽屉里也一样：只在打开时读，关着的时候面板还挂在树上（240ms 滑入要用），
  // 但没人看就不必重建列表。
  watch(
    () => props.open,
    (v) => {
      if (v) void load();
    },
    { immediate: true },
  );
  off = await onChange("agent", () => {
    if (props.open) void load();
  });
  window.addEventListener("keydown", onKey, true);
});
onUnmounted(() => {
  off?.();
  window.removeEventListener("keydown", onKey, true);
});
</script>

<template>
  <div class="cp-scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="cp" :class="{ on: props.open }" aria-label="变更">
    <header class="head">
      <div>
        <b>变更</b>
        <span>Agent 写过的每一处 · 一组任务可整组回滚</span>
      </div>
      <button class="x" title="关闭 Esc" @click="emit('close')">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.5" />
        </svg>
      </button>
    </header>

    <div class="filters">
      <button v-for="f in FILTERS" :key="f.k" :class="{ on: filter === f.k }" @click="filter = f.k">
        {{ f.label }}<i v-if="counts[f.k]">{{ counts[f.k] }}</i>
      </button>
    </div>

    <div class="body">
      <section v-for="d in days" :key="d.key" class="day">
        <div class="dhead">
          <i>{{ d.label }}</i>
          <span>{{ d.sub }}</span>
          <em class="gl" />
          <span>{{ d.n }} 处</span>
        </div>

        <div v-for="g in d.tasks" :key="g.key" class="task" :class="{ open: isOpen(g.key) }">
          <button class="th" @click="toggleTask(g.key)">
            <time>{{ clock(g.at) }}</time>
            <b>{{ g.title }}</b>
            <span class="cnt">{{ g.rows.length }} 处</span>
            <i class="chev">›</i>
          </button>

          <div v-show="isOpen(g.key)" class="rows">
            <template v-for="r in g.rows" :key="r.id">
              <button
                class="row"
                :class="{ on: openRow === r.id, reverted: isReverted(r) }"
                :data-change-id="r.id"
                :data-tool="r.tool"
                :data-undone="r.undone_at != null ? '1' : '0'"
                :data-undoable="r.undoable ? '1' : '0'"
                @click="openRow = openRow === r.id ? null : r.id"
              >
                <span class="op" :class="r.op">{{ OP_LABEL[r.op] ?? r.op }}</span>
                <span class="path">{{ r.path }}</span>
                <span class="stat">
                  <b v-if="r.added" class="add">+{{ r.added }}</b>
                  <b v-if="r.removed" class="del">−{{ r.removed }}</b>
                </span>
                <span class="tag" :class="r.undoable ? 'undo' : 'no'">{{ tagText(r) }}</span>
              </button>

              <div v-if="openRow === r.id" class="diff" :data-empty="foldDiff(r.diff).total === 0 ? '1' : '0'">
                <template v-for="(l, i) in foldDiff(r.diff).lines" :key="i">
                  <div class="dl" :class="l.kind">
                    <span class="g">{{ signOf(l.kind) }}</span>
                    <span class="t">{{ l.text }}</span>
                  </div>
                </template>
                <div v-if="foldDiff(r.diff).more" class="dl ctx more">
                  <span class="g"> </span>
                  <span class="t">…还有 {{ foldDiff(r.diff).more }} 行（共 {{ foldDiff(r.diff).total }} 行）</span>
                </div>
                <p v-if="!foldDiff(r.diff).total && emptyDiffText(r)" class="only">{{ emptyDiffText(r) }}</p>
                <div class="meta">
                  <span>checkpoint #{{ r.checkpoint_id ?? r.id }} · {{ clock(r.created_at) }}</span>
                  <button v-if="metaAction(r) === 'undo'" class="undo" @click.stop="undo(r)">回滚这一处</button>
                  <span v-else-if="metaAction(r) === 'did'" class="did">已回滚</span>
                  <span v-else class="keep">不可回滚 · 只留痕</span>
                </div>
              </div>
            </template>

            <div v-if="g.taskId != null && g.undoableN" class="tundo">
              <button :data-task-id="g.taskId" @click="undoWhole(g)">{{ wholeLabel(g.undoableN) }}</button>
            </div>
          </div>
        </div>
      </section>

      <p v-if="!days.length" class="empty">
        {{ loading ? "正在读…" : "这个筛选下没有变更。Agent 写过的待办和速记会自动记在这里。" }}
      </p>
      <p v-if="err" class="err">{{ err }}</p>
    </div>

    <footer class="foot">
      <span>共 {{ shown }} 处 · 回滚走 checkpoint</span>
      <button v-if="counts.undo" class="all" :disabled="busy" @click="undoAll">全部撤销 {{ counts.undo }}</button>
      <b v-else>Esc 关闭</b>
    </footer>
  </aside>
</template>

<style scoped>
.cp-scrim {
  position: fixed;
  inset: 0;
  z-index: 66;
  background: var(--scrim);
  backdrop-filter: blur(4px);
  opacity: 0;
  pointer-events: none;
  transition: 0.2s;
}
.cp-scrim.on {
  opacity: 1;
  pointer-events: auto;
}
.cp {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  width: 540px;
  max-width: 94vw;
  z-index: 67;
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border-left: 1px solid rgb(var(--tint-rgb) / 0.1);
  backdrop-filter: blur(34px) saturate(140%);
  transform: translateX(100%);
  transition: transform 0.24s ease;
}
.cp.on {
  transform: none;
  box-shadow: -30px 0 90px var(--shadow-float);
}
.head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 17px 18px 13px;
  border-bottom: 1px solid var(--line);
}
.head > div:first-child {
  flex: 1;
  min-width: 0;
}
.head b {
  display: block;
  font-size: 13px;
  font-weight: 600;
}
.head span {
  display: block;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  margin-top: 3px;
}
.x {
  width: 28px;
  height: 28px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  color: var(--faint);
  flex: 0 0 auto;
}
.x:hover {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}
.filters {
  display: flex;
  gap: 4px;
  padding: 9px 18px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.filters button {
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 3px 7px;
  border-radius: 5px;
  display: flex;
  align-items: center;
  gap: 4px;
}
.filters button:hover {
  color: var(--muted);
}
.filters button.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.28);
  background: rgb(var(--lime-rgb) / 0.07);
}
.filters i {
  font-style: normal;
  font-family: var(--mono);
  font-size: 7px;
  opacity: 0.65;
}
.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  padding: 2px 18px 18px;
}
.dhead {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 13px 0 6px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  letter-spacing: 0.08em;
}
.dhead i {
  font-style: normal;
  color: var(--muted);
}
.dhead .gl {
  flex: 1;
  height: 1px;
  background: rgb(var(--tint-rgb) / 0.05);
}
.task {
  border: 1px solid var(--line);
  border-radius: 9px;
  background: rgb(var(--tint-rgb) / 0.015);
  margin-bottom: 7px;
  overflow: hidden;
}
.th {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 10px;
  width: 100%;
  text-align: left;
}
.th:hover {
  background: rgb(var(--tint-rgb) / 0.025);
}
.th time {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  flex: 0 0 auto;
}
.th b {
  font-size: 10px;
  font-weight: 500;
  flex: 1;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.th .cnt {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 1px 4px;
  border-radius: 3px;
  flex: 0 0 auto;
}
.th .chev {
  font-style: normal;
  color: var(--faint);
  font-size: 11px;
  flex: 0 0 auto;
  transition: transform 0.16s;
}
.task.open .th {
  background: rgb(var(--lime-rgb) / 0.03);
}
.task.open .th b {
  color: var(--accent-fg);
}
.task.open .th .chev {
  transform: rotate(90deg);
}
.rows {
  border-top: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  width: 100%;
  text-align: left;
}
.row:hover {
  background: rgb(var(--tint-rgb) / 0.03);
}
.row.on {
  background: rgb(var(--tint-rgb) / 0.04);
  box-shadow: inset 2px 0 0 rgb(var(--lime-rgb) / 0.4);
}
.op {
  font-family: var(--mono);
  font-size: 7px;
  padding: 1px 3px;
  border-radius: 3px;
  flex: 0 0 auto;
  width: 38px;
  text-align: center;
  letter-spacing: 0.02em;
}
.op.create {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.07);
  border: 1px solid rgb(var(--lime-rgb) / 0.18);
}
.op.update {
  color: var(--cyan-fg);
  background: rgb(var(--cyan-rgb) / 0.07);
  border: 1px solid rgb(var(--cyan-rgb) / 0.16);
}
.op.move {
  color: var(--violet-fg);
  background: rgb(var(--violet-rgb) / 0.07);
  border: 1px solid rgb(var(--violet-rgb) / 0.18);
}
.op.trash,
.op.run {
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / 0.07);
  border: 1px solid rgb(var(--amber-rgb) / 0.18);
}
.path {
  flex: 1;
  min-width: 0;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.stat {
  font-family: var(--mono);
  font-size: 7.5px;
  flex: 0 0 auto;
  display: flex;
  gap: 4px;
}
.stat b {
  font-weight: 400;
}
.stat .add {
  color: var(--accent-fg);
}
.stat .del {
  color: var(--red-fg);
}
.tag {
  font-family: var(--mono);
  font-size: 6.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 0 3px;
  border-radius: 2px;
  flex: 0 0 auto;
}
.tag.no {
  color: rgb(var(--amber-rgb) / 0.8);
  border-color: rgb(var(--amber-rgb) / 0.2);
}
.tag.undo {
  color: rgb(var(--lime-rgb) / 0.75);
  border-color: rgb(var(--lime-rgb) / 0.2);
}
.diff {
  padding: 6px 10px 9px;
  background: var(--well);
  border-top: 1px dashed rgb(var(--tint-rgb) / 0.06);
}
.dl {
  display: flex;
  gap: 7px;
  font-family: var(--mono);
  font-size: 8px;
  line-height: 1.8;
  white-space: pre-wrap;
  word-break: break-word;
}
.dl .g {
  flex: 0 0 7px;
  text-align: right;
  color: var(--faint);
}
.dl.add {
  color: rgb(var(--lime-rgb) / 0.9);
  background: rgb(var(--lime-rgb) / 0.045);
}
.dl.del {
  color: rgb(var(--red-rgb) / 0.85);
  background: rgb(var(--red-rgb) / 0.045);
}
.dl.ctx {
  color: var(--faint);
}
.dl.more .t {
  font-style: italic;
}
.only {
  margin: 4px 0 0;
  font-size: 9px;
  color: var(--muted);
}
.meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  padding-top: 5px;
  margin-top: 4px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.meta .undo {
  font-family: var(--font);
  font-size: 7.5px;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.24);
  padding: 1px 6px;
  border-radius: 4px;
  background: rgb(var(--lime-rgb) / 0.05);
}
.meta .undo:hover {
  background: rgb(var(--lime-rgb) / 0.12);
}
.meta .did {
  color: var(--faint);
}
.meta .keep {
  color: rgb(var(--amber-rgb) / 0.7);
}
.tundo {
  padding: 4px 10px 7px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.04);
}
.tundo button {
  font-size: 8px;
  color: var(--faint);
  border: 1px dashed var(--line-2);
  padding: 3px 8px;
  border-radius: 5px;
}
.tundo button:hover {
  color: var(--muted);
  border-color: rgb(var(--lime-rgb) / 0.3);
}
.row.reverted .path {
  text-decoration: line-through;
  color: var(--faint);
}
.row.reverted .stat,
.row.reverted .op {
  opacity: 0.4;
}
.row.reverted .tag.undo {
  color: var(--faint);
  border-color: var(--line);
}
.empty {
  padding: 26px 4px;
  font-size: 9px;
  color: var(--faint);
  line-height: 1.9;
}
.err {
  margin: 8px 0 0;
  font-size: 9px;
  color: var(--red-fg);
}
.foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 18px;
  border-top: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}
.foot b {
  color: var(--muted);
  font-weight: 400;
}
.foot .all {
  font-family: var(--font);
  font-size: 8.5px;
  color: var(--muted);
  border: 1px solid var(--line);
  padding: 3px 8px;
  border-radius: 5px;
}
.foot .all:hover:not(:disabled) {
  color: var(--text);
  border-color: var(--line-2);
}
.foot .all:disabled {
  opacity: 0.5;
  cursor: default;
}
</style>
