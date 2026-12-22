<script setup lang="ts">
// 剪贴板完整视图：搜索、按类型筛选、固定、删除、暂停记录。
//
// 首屏卡片只回答「刚才那条在哪」；这里才是翻历史的地方。
// 每行都先给结论（内容），再给来源（类型 + 时间）——不让人点开才知道是什么。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { ago, invoke, onChange, type Clip as ClipItem } from "../lib/ipc";
import { pendingClip } from "../lib/bus";
import { startSnip } from "../lib/snip";
import { clipPreview, fmtBytes, tidyClips, type TidyItem, type TidyReason } from "../lib/clipTidy";

type Clip = ClipItem;

const all = ref<Clip[]>([]);
const thumbs = ref<Record<number, string>>({});
const query = ref("");
const kind = ref("__all__");
const paused = ref(false);
const loading = ref(true);
const flash = ref("");
const hotId = ref<number | null>(null);
const searchBox = ref<HTMLInputElement | null>(null);
let flashTimer = 0;

function say(msg: string) {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2400);
}

async function load() {
  loading.value = true;
  try {
    const [list, p] = await Promise.all([
      invoke<Clip[]>("clip_list", { limit: 500 }),
      invoke<boolean>("clip_paused"),
    ]);
    all.value = list;
    paused.value = p;
    if (tidyOpen.value) tidyRefresh();
    void thumbnails(list);
  } catch (e) {
    say(String(e));
  } finally {
    loading.value = false;
  }
}

/** 图片缩略图是按需取的：500 条历史里可能只有几张图，全取会白读一堆文件。 */
async function thumbnails(list: Clip[]) {
  for (const c of list) {
    if (c.kind !== "image" || thumbs.value[c.id]) continue;
    try {
      const url = await invoke<string | null>("clip_image", { id: c.id });
      if (url) thumbs.value[c.id] = url;
    } catch {
      /* 文件被删了就保持占位，删行由用户决定 */
    }
  }
}

let unsubscribe: (() => void) | null = null;
/** 全局搜索点进来的那一条：清掉筛选、定位到它所在的分组并闪一下。 */
async function revealHit() {
  const id = pendingClip.value;
  if (id == null) return;
  pendingClip.value = null;
  if (query.value) query.value = "";
  kind.value = "__all__";
  hotId.value = id;
  await nextTick();
  const el = document.querySelector(`.clips .row[data-id="${id}"]`);
  el?.scrollIntoView({ block: "center" });
  window.setTimeout(() => {
    if (hotId.value === id) hotId.value = null;
  }, 2200);
}

onMounted(async () => {
  await load();
  await revealHit();
  searchBox.value?.focus();
  // 复制完切回这个视图就能看见——不必手动刷新。
  unsubscribe = await onChange("clip", () => void load());
});
onUnmounted(() => unsubscribe?.());
// 已经停在剪贴板视图时从面板再次跳进来：onMounted 不会再跑，靠这个信号接住。
watch(pendingClip, (v) => {
  if (v != null) void revealHit();
});
onUnmounted(() => window.removeEventListener("focus", reloadOnFocus));
function reloadOnFocus() {
  void load();
}
onMounted(() => window.addEventListener("focus", reloadOnFocus));

const KINDS: { k: string; label: string }[] = [
  { k: "__all__", label: "全部" },
  { k: "text", label: "文本" },
  { k: "link", label: "链接" },
  { k: "code", label: "代码" },
  { k: "image", label: "图片" },
  { k: "file", label: "文件" },
];

const counts = computed(() => {
  const m: Record<string, number> = { __all__: all.value.length };
  for (const c of all.value) m[c.kind] = (m[c.kind] ?? 0) + 1;
  return m;
});

/** 只在真有这一类的历史时才给它一个页签，否则一排 0 很吵。 */
const tabs = computed(() => KINDS.filter((t) => t.k === "__all__" || (counts.value[t.k] ?? 0) > 0));

const shown = computed(() => {
  const q = query.value.trim().toLowerCase();
  return all.value.filter((c) => {
    if (kind.value !== "__all__" && c.kind !== kind.value) return false;
    if (!q) return true;
    return (c.content ?? "").toLowerCase().includes(q);
  });
});

/** 固定项单独一组：它们是「留着的参考」，不该混在时间流里被刷走。 */
const pinned = computed(() => shown.value.filter((c) => c.pinned));
const rest = computed(() => shown.value.filter((c) => !c.pinned));

// 搜索时把范围切回「全部」：用户输入的一定是内容，不是分类。
watch(query, (q) => {
  if (q.trim()) kind.value = "__all__";
});

async function copy(c: Clip) {
  try {
    await invoke("clip_copy", { id: c.id });
    say("已放回剪贴板");
  } catch (e) {
    say(String(e));
  }
}

async function pin(c: Clip) {
  try {
    const on = await invoke<boolean>("clip_pin", { id: c.id, on: !c.pinned });
    c.pinned = on;
    say(on ? "已固定" : "已取消固定");
    tidyRefresh();
  } catch (e) {
    say(String(e));
  }
}

async function del(c: Clip) {
  try {
    await invoke("clip_delete", { id: c.id });
    all.value = all.value.filter((x) => x.id !== c.id);
    delete thumbs.value[c.id];
    tidyRefresh();
  } catch (e) {
    say(String(e));
  }
}

async function clearAll() {
  if (!all.value.some((c) => !c.pinned)) {
    say("没有可清理的条目");
    return;
  }
  try {
    const n = await invoke<number>("clip_clear");
    say(`已清理 ${n} 条，固定的都留着`);
    await load();
  } catch (e) {
    say(String(e));
  }
}

async function togglePause() {
  try {
    paused.value = await invoke<boolean>("clip_set_paused", { paused: !paused.value });
    say(paused.value ? "已暂停记录" : "已恢复记录");
  } catch (e) {
    say(String(e));
  }
}

function onEnter() {
  if (shown.value.length) copy(shown.value[0]);
}

// ---------------------------------------------------------------- 清理建议（v0.67）
// 规则在 lib/clipTidy.ts（纯函数、自测过）：疑似敏感 / 手机号 / 超 7 天未固定 / 超大文本 / 堆积。
// 这里只管交互：打开时算一次快照，勾选状态改的是本地 picked；真删前让用户确认一次（不可撤销）。
const tidyOpen = ref(false);
const tidyItems = ref<TidyItem[]>([]);
const tidyUnpinned = ref(0);
const tidyAt = ref(0);
/** 用户实际勾掉的：id 集合（默认勾选由 tidyClips 的 selected 给，用户点一下翻转）。 */
const tidyPicked = ref<Set<number>>(new Set());
/** 是否存在用户手动改过的勾选（决定「全选」还是「全不选」）。 */
const tidyBusy = ref(false);
/** 删除前确认：null=还没点；"confirm"=已经点了一次「删除选中的 N 条」，再点才真删。 */
const tidyConfirm = ref<"idle" | "armed">("idle");

const tidySelected = computed(() => tidyItems.value.filter((x) => tidyPicked.value.has(x.id)));
const tidySelectedCount = computed(() => tidySelected.value.length);
const tidySelectedBytes = computed(() => tidySelected.value.reduce((s, x) => s + x.bytes, 0));
const tidyAllPicked = computed(() => tidyItems.value.length > 0 && tidySelectedCount.value === tidyItems.value.length);
const tidyFreed = computed(() => (tidySelectedBytes.value ? fmtBytes(tidySelectedBytes.value) : ""));
/** 顶栏按钮上的数字：当前一共找到几条可清理的。 */
const tidyCount = computed(() => tidyClips(all.value, Date.now()).items.length);
/** 按原因分组小标题，顺序固定（和 clipTidy 的原因顺序一致）。 */
const TIDY_GROUPS: { reason: TidyReason; title: string }[] = [
  { reason: "secret", title: "疑似敏感信息" },
  { reason: "phone", title: "疑似手机号" },
  { reason: "stale", title: "超过 7 天未固定" },
  { reason: "huge", title: "超大文本" },
  { reason: "bulk", title: "堆积" },
];
/** 当前建议按原因分组（只留非空的组）。 */
const tidyGroups = computed(() => {
  const out: { reason: TidyReason; title: string; items: TidyItem[] }[] = [];
  for (const g of TIDY_GROUPS) {
    const items = tidyItems.value.filter((x) => x.reason === g.reason);
    if (items.length) out.push({ ...g, items });
  }
  return out;
});

function tidyOpenPanel() {
  if (tidyOpen.value) {
    tidyOpen.value = false;
    return;
  }
  const rep = tidyClips(all.value, Date.now());
  tidyItems.value = rep.items;
  tidyUnpinned.value = rep.unpinned;
  tidyAt.value = Date.now();
  tidyPicked.value = new Set(rep.items.filter((x) => x.selected).map((x) => x.id));
  tidyConfirm.value = "idle";
  tidyOpen.value = true;
}

/** 面板开着时列表变了（新复制、别处固定/删除）：重算建议，用户已经勾掉/勾上的保留。 */
function tidyRefresh() {
  if (!tidyOpen.value) return;
  const rep = tidyClips(all.value, Date.now());
  const keep = tidyPicked.value;
  tidyItems.value = rep.items;
  tidyUnpinned.value = rep.unpinned;
  // 只保留仍然存在的勾选项；新出现的条目不自动勾上，免得一次确认删掉用户没看过的。
  tidyPicked.value = new Set(rep.items.filter((x) => keep.has(x.id)).map((x) => x.id));
  tidyConfirm.value = "idle";
}

function tidyClose() {
  tidyOpen.value = false;
  tidyConfirm.value = "idle";
}

function tidyToggle(id: number) {
  const next = new Set(tidyPicked.value);
  if (next.has(id)) next.delete(id);
  else next.add(id);
  tidyPicked.value = next;
  tidyConfirm.value = "idle"; // 改了勾选，之前的确认作废
}

function tidyToggleAll() {
  tidyPicked.value = tidyAllPicked.value ? new Set() : new Set(tidyItems.value.map((x) => x.id));
  tidyConfirm.value = "idle";
}

/** 真删：一次 clip_delete_many；成功后清掉本地列表里这些 id，再重算建议（剩下的条目可能依然该清）。 */
async function tidyDelete() {
  if (tidyBusy.value) return;
  const ids = tidySelected.value.map((x) => x.id);
  if (!ids.length) return;
  if (tidyConfirm.value !== "armed") {
    tidyConfirm.value = "armed";
    return;
  }
  tidyBusy.value = true;
  try {
    const n = await invoke<number>("clip_delete_many", { ids });
    const gone = new Set(ids);
    all.value = all.value.filter((c) => !gone.has(c.id));
    for (const id of ids) delete thumbs.value[id];
    say(`已清理 ${n} 条`);
    // 删完刷新建议：按剩余列表重新算，保留面板开着让用户看还剩什么。
    if (tidyOpen.value) {
      const rep = tidyClips(all.value, Date.now());
      tidyItems.value = rep.items;
      tidyUnpinned.value = rep.unpinned;
      tidyPicked.value = new Set(rep.items.filter((x) => x.selected).map((x) => x.id));
      tidyConfirm.value = "idle";
      tidyAt.value = Date.now();
    }
  } catch (e) {
    say(String(e));
    tidyConfirm.value = "idle";
  } finally {
    tidyBusy.value = false;
  }
}

const LABEL: Record<string, string> = { link: "链接", code: "代码", image: "图片", file: "文件", text: "文本" };

function preview(c: Clip): string {
  if (c.kind === "image") return "图片";
  const t = (c.content ?? "").trim();
  if (c.kind === "file") {
    const files = t.split("\n").filter(Boolean);
    const name = files[0]?.split(/[\\/]/).pop() ?? "";
    return files.length > 1 ? `${name} 等 ${files.length} 个文件` : name;
  }
  return t;
}
</script>

<template>
  <div class="clips">
    <header class="top">
      <div class="lhs">
        <h1>剪贴板</h1>
        <span class="cnt">{{ all.length }} 条 · 固定 {{ all.filter((c) => c.pinned).length }}</span>
      </div>
      <div class="rhs">
        <input
          ref="searchBox"
          v-model="query"
          class="q"
          placeholder="搜索剪贴板…（回车复制第一条）"
          spellcheck="false"
          @keydown.enter="onEnter"
          @keydown.esc="query = ''"
        />
        <button class="ghost" title="全屏框选截图（Ctrl+Shift+A）" @click="startSnip">截图</button>
        <button class="ghost" :class="{ warn: paused }" @click="togglePause">
          {{ paused ? "已暂停 · 点此恢复" : "暂停记录" }}
        </button>
        <button
          class="ghost"
          :class="{ warn: tidyOpen }"
          :title="`按本地规则挑出可以清理的条目（疑似敏感信息、手机号、超过 7 天、超大文本、堆积）`"
          @click="tidyOpenPanel"
        >
          清理建议<span v-if="tidyCount" class="tbadge">{{ tidyCount }}</span>
        </button>
        <button class="ghost" @click="clearAll">清理未固定</button>
      </div>
    </header>

    <section v-if="tidyOpen" class="tidy" data-tidy>
      <div class="t-head">
        <b>清理建议</b>
        <span class="t-meta">未固定 {{ tidyUnpinned }} 条 · 找到 {{ tidyItems.length }} 条可清理</span>
        <button class="t-x" title="收起（不删任何东西）" @click="tidyClose">收起</button>
      </div>
      <p v-if="!tidyItems.length" class="hint">
        翻了一遍，没有该清的：没有疑似敏感信息或手机号，未固定的都不超过 7 天、不超过 5000 字，总共也没超过 20 条。
      </p>
      <template v-else>
        <div v-for="g in tidyGroups" :key="g.reason" class="tgroup" :data-reason="g.reason">
          <h3>{{ g.title }}<span class="n">{{ g.items.length }}</span></h3>
          <label v-for="it in g.items" :key="it.id" class="titem" :class="{ pinned: it.pinned }">
            <input
              type="checkbox"
              :checked="tidyPicked.has(it.id)"
              :data-tidy-id="it.id"
              @change="tidyToggle(it.id)"
            />
            <span class="tprev">{{ it.preview }}</span>
            <span class="tlabel">{{ it.label }}</span>
            <span v-if="it.pinned" class="tpin">固定着</span>
            <span v-if="it.bytes" class="tbytes">{{ fmtBytes(it.bytes) }}</span>
          </label>
        </div>
        <div class="t-foot">
          <button class="t-mini" @click="tidyToggleAll">{{ tidyAllPicked ? "全不选" : "全选" }}</button>
          <span class="t-sel">已选 {{ tidySelectedCount }} 条<span v-if="tidyFreed"> · {{ tidyFreed }}</span></span>
          <button
            class="t-del"
            :class="{ armed: tidyConfirm === 'armed' }"
            :disabled="!tidySelectedCount || tidyBusy"
            @click="tidyDelete"
          >
            {{ tidyConfirm === "armed" ? `确认删除这 ${tidySelectedCount} 条？` : `删除选中的 ${tidySelectedCount} 条` }}
          </button>
          <span v-if="tidyConfirm === 'armed'" class="t-warn">删了就找不回来</span>
        </div>
      </template>
    </section>

    <div class="tabs">
      <button v-for="t in tabs" :key="t.k" class="tab" :class="{ on: kind === t.k }" @click="kind = t.k">
        {{ t.label }}<span class="n">{{ counts[t.k] ?? 0 }}</span>
      </button>
    </div>

    <div class="scroll">
      <p v-if="paused" class="paused">记录已暂停：这期间复制的东西不会出现在这里。</p>

      <section v-if="pinned.length" class="block">
        <h2>固定</h2>
        <ul class="rows">
          <li v-for="c in pinned" :key="c.id" class="row" :class="{ hot: hotId === c.id }" :data-id="c.id">
            <span class="ico" :class="c.kind">
              <img v-if="c.kind === 'image' && thumbs[c.id]" :src="thumbs[c.id]" alt="" />
              <svg v-else-if="c.kind === 'link'" viewBox="0 0 24 24"><path d="M10 14a4 4 0 0 0 5.7 0l2.6-2.6a4 4 0 0 0-5.7-5.7L11.4 7" /><path d="M14 10a4 4 0 0 0-5.7 0l-2.6 2.6a4 4 0 0 0 5.7 5.7l1.2-1.3" /></svg>
              <svg v-else-if="c.kind === 'code'" viewBox="0 0 24 24"><path d="m9 8-4 4 4 4M15 8l4 4-4 4" /></svg>
              <svg v-else-if="c.kind === 'file'" viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" /></svg>
              <svg v-else viewBox="0 0 24 24"><path d="M5 6h14M5 12h14M5 18h9" /></svg>
            </span>
            <button class="main" @click="copy(c)">
              <b>{{ preview(c) }}</b>
              <span>{{ ago(c.created_at) }}</span>
            </button>
            <span class="type">{{ LABEL[c.kind] ?? c.kind }}</span>
            <button class="act" :class="{ on: true }" title="取消固定" @click="pin(c)">已固定</button>
            <button class="act" title="删除" @click="del(c)">删除</button>
          </li>
        </ul>
      </section>

      <section class="block">
        <h2 v-if="pinned.length">最近</h2>
        <ul v-if="rest.length" class="rows">
          <li v-for="c in rest" :key="c.id" class="row" :class="{ hot: hotId === c.id }" :data-id="c.id">
            <span class="ico" :class="c.kind">
              <img v-if="c.kind === 'image' && thumbs[c.id]" :src="thumbs[c.id]" alt="" />
              <svg v-else-if="c.kind === 'link'" viewBox="0 0 24 24"><path d="M10 14a4 4 0 0 0 5.7 0l2.6-2.6a4 4 0 0 0-5.7-5.7L11.4 7" /><path d="M14 10a4 4 0 0 0-5.7 0l-2.6 2.6a4 4 0 0 0 5.7 5.7l1.2-1.3" /></svg>
              <svg v-else-if="c.kind === 'code'" viewBox="0 0 24 24"><path d="m9 8-4 4 4 4M15 8l4 4-4 4" /></svg>
              <svg v-else-if="c.kind === 'file'" viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" /></svg>
              <svg v-else viewBox="0 0 24 24"><path d="M5 6h14M5 12h14M5 18h9" /></svg>
            </span>
            <button class="main" @click="copy(c)">
              <b>{{ preview(c) }}</b>
              <span>{{ ago(c.created_at) }}</span>
            </button>
            <span class="type">{{ LABEL[c.kind] ?? c.kind }}</span>
            <button class="act" title="固定" @click="pin(c)">固定</button>
            <button class="act" title="删除" @click="del(c)">删除</button>
          </li>
        </ul>
        <p v-else-if="loading" class="hint">读取中…</p>
        <p v-else-if="!all.length" class="hint">
          剪贴板还是空的。复制点东西（文字、链接、图片、文件都行），它会自己出现在这里——相同的只留一条，不会堆两行。
        </p>
        <p v-else-if="!shown.length" class="hint">没有匹配「{{ query }}」的记录。</p>
        <p v-else class="hint">最近的都是固定项。</p>
      </section>
    </div>

    <transition name="fade">
      <div v-if="flash" class="toast">{{ flash }}</div>
    </transition>
  </div>
</template>

<style scoped>
.clips {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  position: relative;
}
.top {
  flex: none;
  display: flex;
  align-items: center;
  gap: 16px;
  padding-bottom: 14px;
}
.lhs {
  display: flex;
  align-items: baseline;
  gap: 10px;
}
h1 {
  margin: 0;
  font-family: var(--display);
  font-weight: 300;
  font-size: 24px;
  letter-spacing: 0.6px;
}
.cnt {
  font-family: var(--mono);
  font-size: 9.5px;
  color: var(--faint);
}
.rhs {
  margin-left: auto;
  display: flex;
  gap: 8px;
}
.q {
  width: 300px;
  height: 30px;
  padding: 0 11px;
  border: 1px solid var(--line);
  border-radius: 9px;
  background: var(--well);
  font-size: 11.5px;
}
.q:focus {
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.ghost {
  height: 30px;
  padding: 0 12px;
  border-radius: 9px;
  border: 1px solid var(--line-2);
  font-size: 11px;
  color: var(--muted);
}
.ghost:hover {
  color: var(--text);
  border-color: rgb(var(--tint-rgb) / 0.2);
}
.ghost.warn {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / 0.35);
}
.tbadge {
  margin-left: 6px;
  font-family: var(--mono);
  font-size: 9px;
  padding: 1px 5px;
  border-radius: 999px;
  background: rgb(var(--amber-rgb) / 0.18);
  color: var(--amber-fg);
}

/* 清理建议面板（v0.67）：在 tabs 上方展开，节奏和下面的列表一致。 */
.tidy {
  flex: none;
  max-width: 1100px;
  margin-bottom: 12px;
  padding: 12px 14px 12px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--panel-2, var(--surface));
  max-height: 46vh;
  overflow: auto;
}
.t-head {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 8px;
}
.t-head b {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
}
.t-meta {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.t-x {
  margin-left: auto;
  font-size: 10px;
  color: var(--faint);
  padding: 3px 8px;
  border-radius: 6px;
}
.t-x:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.tgroup + .tgroup {
  margin-top: 10px;
}
.tgroup h3 {
  margin: 0 0 3px;
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 400;
  letter-spacing: 1px;
  color: var(--faint);
  display: flex;
  align-items: center;
  gap: 6px;
}
.tgroup h3 .n {
  opacity: 0.7;
}
.titem {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 4px 6px;
  border-radius: 7px;
  cursor: pointer;
  min-width: 0;
}
.titem:hover {
  background: rgb(var(--tint-rgb) / 0.04);
}
.titem input {
  flex: none;
  accent-color: rgb(var(--lime-rgb));
  width: 13px;
  height: 13px;
  margin: 0;
}
.titem .tprev {
  flex: 1;
  min-width: 0;
  font-size: 11.5px;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.titem.pinned .tprev {
  color: var(--faint);
}
.titem .tlabel {
  flex: none;
  font-size: 9.5px;
  color: var(--amber-fg);
  border: 1px solid rgb(var(--amber-rgb) / 0.3);
  padding: 1px 6px;
  border-radius: 5px;
}
.titem .tpin {
  flex: none;
  font-size: 9px;
  color: var(--faint);
}
.titem .tbytes {
  flex: none;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  min-width: 52px;
  text-align: right;
}
.t-foot {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--line);
}
.t-mini {
  height: 26px;
  padding: 0 10px;
  border-radius: 7px;
  border: 1px solid var(--line-2);
  font-size: 10.5px;
  color: var(--muted);
}
.t-mini:hover {
  color: var(--text);
}
.t-sel {
  font-size: 10.5px;
  color: var(--faint);
  font-family: var(--mono);
}
.t-del {
  margin-left: auto;
  height: 28px;
  padding: 0 13px;
  border-radius: 8px;
  border: 1px solid rgb(var(--lime-rgb) / 0.4);
  background: rgb(var(--lime-rgb) / 0.12);
  color: var(--accent-fg);
  font-size: 11px;
}
.t-del:hover:not(:disabled) {
  background: rgb(var(--lime-rgb) / 0.2);
}
.t-del:disabled {
  opacity: 0.45;
  cursor: default;
}
.t-del.armed {
  border-color: rgb(var(--red-rgb) / 0.55);
  background: rgb(var(--red-rgb) / 0.22);
  color: var(--red-fg);
}
.t-warn {
  font-size: 10px;
  color: var(--red-fg);
}

.tabs {
  flex: none;
  display: flex;
  gap: 2px;
  padding-bottom: 10px;
}
.tab {
  display: flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  padding: 0 9px;
  border-radius: 7px;
  font-size: 10.5px;
  color: var(--faint);
}
.tab:hover {
  color: var(--muted);
}
.tab.on {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}
.tab .n {
  font-family: var(--mono);
  font-size: 8.5px;
  opacity: 0.6;
}

.scroll {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding-right: 4px;
  max-width: 1100px;
}
.block + .block {
  margin-top: 16px;
}
h2 {
  margin: 0 0 6px;
  font-family: var(--mono);
  font-size: 9px;
  font-weight: 400;
  letter-spacing: 1.2px;
  text-transform: uppercase;
  color: var(--faint);
}
.paused {
  margin: 0 0 12px;
  font-size: 11px;
  color: var(--amber-fg);
}
.rows {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.row {
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 6px 8px 6px 6px;
  border-radius: 9px;
  min-width: 0;
  transition: background 130ms;
}
.row:hover {
  background: rgb(var(--tint-rgb) / 0.04);
}
.row.hot {
  background: rgb(var(--lime-rgb) / 0.12);
  box-shadow: inset 2px 0 0 var(--accent-line);
}
.ico {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  background: rgb(var(--tint-rgb) / 0.045);
  color: var(--faint);
  flex: none;
  overflow: hidden;
}
.ico svg {
  width: 13px;
  height: 13px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.ico.image {
  background: linear-gradient(135deg, rgb(var(--violet-rgb) / 0.32), rgb(var(--cyan-rgb) / 0.24));
  border: 1px solid rgb(var(--tint-rgb) / 0.08);
}
.ico img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.main {
  flex: 1;
  min-width: 0;
  text-align: left;
}
.main b {
  display: block;
  font-size: 12px;
  font-weight: 400;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.row:hover .main b {
  color: var(--text);
}
.main span {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.type {
  font-size: 9px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 1px 5px;
  border-radius: 4px;
  flex: none;
}
.act {
  flex: none;
  font-size: 9.5px;
  color: var(--faint);
  padding: 3px 7px;
  border-radius: 6px;
  opacity: 0;
  transition: opacity 130ms, color 130ms;
}
.row:hover .act,
.act.on {
  opacity: 1;
}
.act.on {
  color: var(--accent-fg);
}
.act:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.hint {
  margin: 4px 0;
  font-size: 11.5px;
  line-height: 1.8;
  color: var(--faint);
  max-width: 62ch;
}
.toast {
  position: absolute;
  left: 50%;
  bottom: 10px;
  transform: translateX(-50%);
  padding: 7px 14px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 11.5px;
  color: var(--accent-fg);
  box-shadow: var(--shadow);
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
