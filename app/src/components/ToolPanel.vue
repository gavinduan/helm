<script setup lang="ts">
// 工具面板（DESIGN §14.7）。抽屉「全部工具」与 Ctrl+Shift+T 共用。
//
// 为什么在抽屉之上再叠一层而不是塞进抽屉：抽屉讲「这一轮在做什么」，
// 面板讲「它一共有哪些手」——两件事挤在一列里会互相抢高度；
// 分成两层，关掉面板还在原来的上下文里。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { closeLayer, isTopLayer, openLayer } from "../lib/bus";
import { permOf } from "../lib/prefs";
import { hiddenFromLayout, loadHiddenModules, toolOff, type ModuleId } from "../lib/moduleTools";
import {
  TOOLS,
  TOOL_DETAIL,
  TOOL_GROUPS,
  PERM_LABEL,
  LIVE_COUNT,
  type Perm,
  type Tool,
} from "../lib/toolCatalog";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: []; perms: [] }>();

type Filter = "all" | "p0" | "res" | "write" | "high";

/** P1 = 目录里暂缓实现的那批（14 个）。P0 是剩下 30 个（含常驻 9）——与 TOOLS.md §4 逐行 ✓ 对齐。
 *  目录里没有 p0 字段，是为了不让「优先级」和「有没有接上」混成一个字段；
 *  这里用一张名单推出来，改名单就是改分期。 */
const P1 = new Set([
  "window.list", "window.focus", "app.list",
  "calendar.create", "reminder.create",
  "note.append",
  "file.move", "file.open",
  "shell.job",
  "clipboard.pin",
  "memory.edit", "memory.forget",
  "skill.run", "notify.send",
]);

const FILTERS: { k: Filter; label: string }[] = [
  { k: "all", label: "全部" },
  { k: "p0", label: "P0 30" },
  { k: "res", label: "常驻 9" },
  { k: "write", label: "写入" },
  { k: "high", label: "高风险" },
];

const q = ref("");
const filter = ref<Filter>("all");
/** 首屏布局里被关掉的模块（v0.77）：它们的工具组不发，行里标「未启用」。 */
const offMods = ref<Set<ModuleId>>(new Set());
const offCount = computed(() => TOOLS.filter((t) => toolOff(t.name, offMods.value)).length);
const openName = ref<string | null>(null);
/** 默认只展开「感知 / 任务 / 笔记」，其余折叠：一进来 44 行会把面板撑成一片灰。 */
const collapsed = ref<Set<string>>(new Set(["file", "shell", "web", "clipboard", "memory", "orchestrate"]));

function toggleGroup(key: string): void {
  const s = new Set(collapsed.value);
  if (s.has(key)) s.delete(key);
  else s.add(key);
  collapsed.value = s;
}

/** 搜索时全部展开——搜了还折叠着，等于没搜。 */
const searching = computed(() => !!q.value.trim());
function isOpenGroup(key: string): boolean {
  return searching.value || !collapsed.value.has(key);
}

function hit(t: Tool): boolean {
  const kw = q.value.trim().toLowerCase();
  if (!kw) return true;
  return t.name.includes(kw) || t.desc.toLowerCase().includes(kw);
}

/** 过滤只筛「看得见哪些」，不筛「禁用的」——禁用行要显示成灰删除线，
 *  它是权限页的映射，藏起来反而让人以为工具消失了（§15.5）。 */
function pass(t: Tool): boolean {
  if (!hit(t)) return false;
  if (filter.value === "all") return true;
  if (filter.value === "p0") return !P1.has(t.name);
  if (filter.value === "res") return !!t.resident;
  if (filter.value === "write") return t.kind === "write";
  return t.risk === 2;
}

const groups = computed(() =>
  TOOL_GROUPS.map((g) => {
    const all = TOOLS.filter((t) => t.group === g.key);
    return { ...g, tools: all.filter((t) => pass(t)), total: all.length };
  }).filter((g) => g.tools.length),
);

const shown = computed(() => groups.value.reduce((n, g) => n + g.tools.length, 0));

function riskDot(t: Tool): string {
  return t.risk === 2 ? "high" : t.risk === 1 ? "mid" : "";
}

function permText(name: string): { text: string; cls: Perm } {
  const p = permOf(name);
  const t = TOOLS.find((x) => x.name === name);
  const text = PERM_LABEL[p];
  return { text: p === "ask" && t?.risk === 2 ? "询问 · 高" : text, cls: p };
}

function detailOf(name: string) {
  return TOOL_DETAIL[name];
}

/** 同一时间只展开一行：面板高度有限，展开两行就看不到下一组了。 */
function pick(name: string): void {
  openName.value = openName.value === name ? null : name;
}

function onKey(e: KeyboardEvent): void {
  if (!props.open) return;
  if (e.key !== "Escape") return;
  // 叠在抽屉/记忆面板之上时，Esc 只退这一层（bus.ts 的 openLayer）。
  if (!isTopLayer("tools")) return;
  e.preventDefault();
  e.stopPropagation();
  emit("close");
}

watch(
  () => props.open,
  (v) => (v ? openLayer("tools") : closeLayer("tools")),
  { immediate: true },
);
// 每次打开都重读 layout：引导第 2 步或别处可能刚改过模块开关。
watch(
  () => props.open,
  async (v) => {
    if (v) offMods.value = await loadHiddenModules();
  },
  { immediate: true },
);

onMounted(() => window.addEventListener("keydown", onKey, true));
onUnmounted(() => window.removeEventListener("keydown", onKey, true));
</script>

<template>
  <div class="tp-scrim" :class="{ on: props.open }" @click="emit('close')" />
  <aside class="tp" :class="{ on: props.open }" aria-label="工具">
    <header class="head">
      <div>
        <b>工具</b>
        <span>{{ TOOLS.length }} 个原生 · 已接上 {{ LIVE_COUNT }} · 每轮只加载 9–13 个</span>
      </div>
      <button class="x" title="关闭 Esc" @click="emit('close')">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.5" />
        </svg>
      </button>
    </header>

    <div class="search">
      <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
        <circle cx="7" cy="7" r="4.2" fill="none" stroke="currentColor" stroke-width="1.4" />
        <path d="M10.2 10.2L14 14" fill="none" stroke="currentColor" stroke-width="1.4" />
      </svg>
      <input v-model="q" placeholder="搜工具名或用途…" spellcheck="false" />
      <kbd>Esc</kbd>
    </div>

    <div class="filters">
      <button v-for="f in FILTERS" :key="f.k" :class="{ on: filter === f.k }" @click="filter = f.k">{{ f.label }}</button>
    </div>

    <div class="body">
      <div v-for="g in groups" :key="g.key" class="group" :class="{ collapsed: !isOpenGroup(g.key) }">
        <div class="gh" @click="toggleGroup(g.key)">
          <i class="caret">▼</i>
          <span class="gname">{{ g.name }}</span>
          <span class="gn">{{ g.tools.length }}<template v-if="g.tools.length !== g.total"> / {{ g.total }}</template></span>
          <i class="gline" />
        </div>
        <div v-show="isOpenGroup(g.key)">
          <template v-for="t in g.tools" :key="t.name">
            <div
              class="row"
              :class="[{ p1: P1.has(t.name), 'is-deny': permOf(t.name) === 'deny', 'is-off': toolOff(t.name, offMods), open: openName === t.name }]"
              @click="pick(t.name)"
            >
              <i class="dot" :class="riskDot(t)" />
              <div class="info">
                <div class="name">
                  <code>{{ t.name }}</code>
                  <span v-if="t.resident" class="res">常驻</span>
                  <span v-if="P1.has(t.name)" class="p1tag">P1</span>
                  <span v-if="toolOff(t.name, offMods)" class="offtag" title="这个模块在首屏布局里关着，工具组不发给 Agent">未启用</span>
                </div>
                <span class="desc">{{ t.desc }}</span>
              </div>
              <span class="perm" :class="permText(t.name).cls">{{ permText(t.name).text }}</span>
            </div>
            <div v-if="openName === t.name" class="det">
              <template v-if="detailOf(t.name)">
                <div class="dl"><b>入参</b><code>{{ detailOf(t.name)!.args }}</code></div>
                <div class="dl"><b>返回</b><code>{{ detailOf(t.name)!.ret }}</code></div>
                <div class="dl undo"><b>撤销</b><code>{{ detailOf(t.name)!.undo }}</code></div>
                <div v-if="detailOf(t.name)!.recent" class="dl rec"><b>最近</b><span>{{ detailOf(t.name)!.recent }}</span></div>
              </template>
              <p v-else class="none">这个工具的入参还没写进目录。</p>
            </div>
          </template>
        </div>
      </div>
      <p v-if="!shown" class="empty">没有匹配的工具 · 让 Agent 用 tool.search 自己找</p>
    </div>

    <div class="foot">
      <span>{{ TOOLS.length }} 个 · P0 {{ TOOLS.length - P1.size }} · 常驻 {{ TOOLS.filter((t) => t.resident).length }}<template v-if="offCount"> · 模块关了 {{ offCount }} 个未启用</template></span>
      <b @click="emit('perms')">权限改在 设置 · 权限 →</b>
    </div>
  </aside>
</template>

<style scoped>
.tp-scrim {
  position: fixed;
  inset: 0;
  z-index: 66;
  background: var(--scrim);
  backdrop-filter: blur(3px);
  opacity: 0;
  pointer-events: none;
  transition: opacity 0.2s ease;
}
.tp-scrim.on {
  opacity: 1;
  pointer-events: auto;
}
.tp {
  position: fixed;
  top: 0;
  right: 0;
  bottom: 0;
  width: 420px;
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
.tp.on {
  transform: none;
  box-shadow: -30px 0 90px var(--shadow-float);
}
.head {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 17px 16px 13px;
  border-bottom: 1px solid var(--line);
}
.head > div {
  flex: 1;
  min-width: 0;
}
.head b {
  display: block;
  font-size: 12.5px;
  font-weight: 600;
}
.head span {
  display: block;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  margin-top: 3px;
  letter-spacing: 0.03em;
}
.x {
  width: 28px;
  height: 28px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  color: var(--faint);
}
.x:hover {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}
.search {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 11px 12px 0;
  padding: 0 9px;
  height: 33px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--well);
}
.search svg {
  color: var(--faint);
  flex: none;
}
.search:focus-within {
  border-color: rgb(var(--lime-rgb) / 0.22);
  background: var(--well);
}
.search input {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  background: transparent;
  border: 0;
  outline: none;
}
.search input:focus-visible {
  outline: 0;
}
.search kbd {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 1px 4px;
  border-radius: 3px;
}
.filters {
  display: flex;
  gap: 3px;
  padding: 9px 12px 8px;
  flex-wrap: wrap;
}
.filters button {
  font-size: 8.5px;
  color: var(--faint);
  padding: 3px 7px;
  border-radius: 5px;
  border: 1px solid transparent;
}
.filters button:hover {
  color: var(--muted);
  background: rgb(var(--tint-rgb) / 0.04);
}
.filters button.on {
  background: rgb(var(--lime-rgb) / 0.09);
  color: var(--accent-fg);
}
.body {
  flex: 1;
  overflow: auto;
  padding: 0 12px 14px;
}
.group {
  margin-top: 9px;
}
.gh {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 5px 3px;
  cursor: pointer;
}
.gh:hover .gname {
  color: var(--text);
}
.gname {
  font-size: 9px;
  font-weight: 600;
  color: var(--muted);
  letter-spacing: 0.03em;
}
.gn {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}
.gline {
  flex: 1;
  height: 1px;
  background: rgb(var(--tint-rgb) / 0.05);
}
.caret {
  font-size: 7px;
  color: var(--faint);
  font-style: normal;
  transition: transform 0.15s ease;
}
.group.collapsed .caret {
  transform: rotate(-90deg);
}
.row {
  display: flex;
  align-items: flex-start;
  gap: 7px;
  padding: 6px 8px;
  border-radius: 6px;
  cursor: pointer;
}
.row:hover {
  background: rgb(var(--tint-rgb) / 0.035);
}
.row.p1 {
  opacity: 0.45;
}
.row.open {
  background: rgb(var(--tint-rgb) / 0.04);
  box-shadow: inset 2px 0 0 rgb(var(--lime-rgb) / 0.5);
}
.dot {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  margin-top: 5px;
  flex: 0 0 4px;
  background: var(--faint);
}
.dot.mid {
  background: var(--amber);
}
.dot.high {
  background: var(--red);
}
.info {
  flex: 1;
  min-width: 0;
}
.name {
  display: flex;
  align-items: center;
  gap: 5px;
}
.name code {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--text);
  letter-spacing: -0.01em;
}
.res {
  font-size: 6.5px;
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.08);
  border: 1px solid rgb(var(--lime-rgb) / 0.2);
  padding: 0 3px;
  border-radius: 2px;
  letter-spacing: 0.04em;
}
.p1tag {
  font-size: 6.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 0 3px;
  border-radius: 2px;
  letter-spacing: 0.04em;
}
.desc {
  display: block;
  font-size: 8px;
  color: var(--faint);
  margin-top: 2px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.perm {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  flex: 0 0 auto;
  margin-top: 3px;
}
.perm.ask {
  color: var(--amber-fg);
}
.perm.deny {
  color: var(--red-fg);
}
.row.is-deny .name code {
  color: var(--faint);
  text-decoration: line-through;
  text-decoration-color: rgb(var(--red-fg) / 0.45);
}
.row.is-deny .desc {
  opacity: 0.5;
}
/* v0.77：模块在首屏布局里关着 → 工具组不发，行里标「未启用」（与权限「禁用」是两件事）。 */
.offtag {
  font-size: 6.5px;
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb, 245 190 90) / 0.28);
  padding: 0 3px;
  border-radius: 2px;
  letter-spacing: 0.04em;
}
.row.is-off .name code {
  color: var(--muted);
  text-decoration: none;
  opacity: 0.85;
}
.row.is-off .desc {
  opacity: 0.6;
}
.det {
  margin: -2px 8px 6px 19px;
  padding: 7px 9px;
  border-left: 1px solid rgb(var(--lime-rgb) / 0.22);
  background: rgb(var(--lime-rgb) / 0.03);
  border-radius: 0 6px 6px 0;
}
.dl {
  display: flex;
  gap: 7px;
  font-family: var(--mono);
  font-size: 7.5px;
  line-height: 1.9;
  color: var(--faint);
}
.dl b {
  color: var(--muted);
  font-weight: 500;
  flex: 0 0 26px;
}
.dl code {
  color: var(--cyan-fg);
  word-break: break-all;
  font-family: var(--mono);
}
.dl.undo code {
  color: var(--accent-fg);
}
.dl.rec {
  color: var(--faint);
  margin-top: 2px;
  border-top: 1px dashed rgb(var(--tint-rgb) / 0.07);
  padding-top: 4px;
}
.dl.rec b {
  color: var(--amber-fg);
  opacity: 0.8;
}
.none,
.empty {
  font-size: 9px;
  color: var(--faint);
  padding: 6px 2px;
}
.empty {
  padding: 26px 8px;
  text-align: center;
  font-size: 10px;
}
.foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 9px 14px;
  border-top: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}
.foot b {
  color: var(--muted);
  font-weight: 500;
  cursor: pointer;
}
.foot b:hover {
  color: var(--accent-fg);
}
</style>
