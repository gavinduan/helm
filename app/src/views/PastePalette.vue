<script setup lang="ts">
// 快速粘贴面板（v0.46）：独立透明置顶小窗（label paste），URL 带 ?paste=1。
// 全局 Ctrl+Shift+V 由 Rust 注册：它记住当时的前台窗口，把面板摆到鼠标所在显示器上、
// 显示并聚焦，再 emit "paste-open"。这里负责列剪贴板历史（clip_list）、搜索、类型筛选、
// ↑↓ 选择、Enter 调 paste_accept（后端还焦点 → 写回剪贴板 → 注入 Ctrl+V）、Esc 收起。
// 面板本身不碰粘贴：它只知道 id；「贴到哪、怎么贴」全在后端 paste.rs。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { listen } from "@tauri-apps/api/event";
import { invoke, type Clip } from "../lib/ipc";
import { loadPrefs, resolvedTheme, watchSystemTheme } from "../lib/prefs";
import { KIND_LABEL, KIND_TABS, cycleIndex, filterClips, pasteAgo, pastePreview, pasteSub, type PasteKind } from "../lib/pasteList";

const clips = ref<Clip[]>([]);
const query = ref("");
const kind = ref<PasteKind>("");
const sel = ref(0);
const target = ref("");
const supported = ref(true);
const loaded = ref(false);
const busy = ref(false);
const flash = ref("");
const listEl = ref<HTMLElement | null>(null);
const inputEl = ref<HTMLInputElement | null>(null);
const now = ref(Date.now());
let clock = 0;
let flashTimer = 0;
let unlistenOpen: (() => void) | null = null;

const shown = computed(() => filterClips(clips.value, query.value, kind.value));

function say(msg: string) {
  flash.value = msg;
  window.clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2600);
}

/** 选中项滚进视口（只动列表，不动整页）。 */
function keepVisible() {
  const el = listEl.value?.querySelector<HTMLElement>(".row.on");
  el?.scrollIntoView({ block: "nearest" });
}

async function loadClips() {
  try {
    clips.value = await invoke<Clip[]>("clip_list", { limit: 500 });
  } catch (e) {
    say(`读剪贴板历史失败：${String(e)}`);
  } finally {
    loaded.value = true;
  }
}

async function refreshInfo() {
  try {
    const info = await invoke<{ title: string; supported: boolean }>("paste_info");
    target.value = info.title || "";
    supported.value = info.supported;
  } catch {
    /* 拿不到上下文不影响挑条目：顶多标题空着 */
  }
}

/** 每次面板弹出：重拉历史、清掉上一次的搜索与选择、拿到这次的目标窗口标题、聚焦搜索框。 */
async function opened() {
  // 主题可能在主窗里被改过（设置 · 通用）：每次唤出都重读一次偏好，面板跟着换肤。
  try {
    await loadPrefs();
    document.documentElement.dataset.theme = resolvedTheme();
  } catch {
    /* 读不到就沿用启动时那套 */
  }
  now.value = Date.now();
  query.value = "";
  kind.value = "";
  sel.value = 0;
  flash.value = "";
  busy.value = false;
  await Promise.all([loadClips(), refreshInfo()]);
  sel.value = shown.value.length ? 0 : -1;
  await nextTick();
  inputEl.value?.focus();
  if (listEl.value) listEl.value.scrollTop = 0;
}

onMounted(async () => {
  // 先挂监听再报「已就绪」：Rust 建窗时页面可能还没加载完，第一次 paste-open 可能早到；
  // 所以挂完后主动 refreshInfo + 拉一次列表，不依赖第一次事件一定收到。
  try {
    unlistenOpen = await listen("paste-open", () => void opened());
  } catch {
    /* 浏览器预览没有 Tauri 事件，静默 */
  }
  clock = window.setInterval(() => (now.value = Date.now()), 30_000);
  // 跟随主窗当前主题（prefs 存在同一个库的 settings 表）：只挂 data-theme，不反写主窗底色。
  try {
    await loadPrefs();
    document.documentElement.dataset.theme = resolvedTheme();
    watchSystemTheme();
  } catch {
    /* 读不到偏好就用默认深色 */
  }
  await opened();
});

onUnmounted(() => {
  window.clearInterval(clock);
  window.clearTimeout(flashTimer);
  unlistenOpen?.();
});

watch(query, () => {
  sel.value = shown.value.length ? 0 : -1;
  nextTick(keepVisible);
});
watch(kind, () => {
  sel.value = shown.value.length ? 0 : -1;
  nextTick(keepVisible);
});

const hitCount = computed(() => (query.value.trim() || kind.value ? `命中 ${shown.value.length} / ${clips.value.length} 条` : `共 ${clips.value.length} 条`));

function move(delta: number) {
  const len = shown.value.length;
  if (!len) return;
  sel.value = cycleIndex(sel.value, delta, len);
  nextTick(keepVisible);
}

async function accept(c: Clip | undefined) {
  if (!c || busy.value) return;
  busy.value = true;
  try {
    await invoke("paste_accept", { id: c.id });
    // 后端已把面板藏起并在后台还焦点 / 写剪贴板 / Ctrl+V：这里只清掉本次会话的状态。
    query.value = "";
    flash.value = "";
  } catch (e) {
    busy.value = false;
    say(String(e instanceof Error ? e.message : e));
  }
}

async function close() {
  try {
    await invoke("paste_hide", { restore: true });
  } catch {
    /* 关不掉也不影响：失焦 / 再按全局键都能藏 */
  }
}

function onKey(e: KeyboardEvent) {
  if (e.isComposing) return;
  if (e.key === "ArrowDown") {
    e.preventDefault();
    move(1);
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    move(-1);
  } else if (e.key === "Enter") {
    e.preventDefault();
    void accept(shown.value[sel.value]);
  } else if (e.key === "Escape") {
    e.preventDefault();
    void close();
  } else if (e.key === "Tab") {
    // Tab / Shift+Tab 在类型筛选钮之间循环，焦点不跑出面板。
    e.preventDefault();
    const cur = KIND_TABS.findIndex((t) => t.key === kind.value);
    const next = KIND_TABS[(cur + (e.shiftKey ? -1 : 1) + KIND_TABS.length) % KIND_TABS.length];
    kind.value = next.key;
  }
}

function pickKind(k: PasteKind) {
  kind.value = k;
  inputEl.value?.focus();
}

/**
 * 点一下条目：和 Enter 一样直接接受。
 * paste.rs 的 accept_async 在后台线程里先隐藏面板、还给目标窗口焦点、等 90ms 再写剪贴板、
 * 再等 100ms 才发 Ctrl+V——面板自己早已隐藏并失去前台，所以粘贴不会落回自己的搜索框。
 */
function rowClick(c: Clip, i: number) {
  sel.value = i;
  void accept(c);
}
</script>

<template>
  <div class="pal" role="dialog" aria-label="快速粘贴" @keydown="onKey">
    <header class="ph">
      <div class="ph-l">
        <span class="mark">⌘</span>
        <div class="ph-t">
          <b>快速粘贴</b>
          <span v-if="target" class="ph-sub" :title="target">贴到「{{ target }}」</span>
          <span v-else class="ph-sub faint">还没记住目标窗口 · 先点一下要贴的窗口再按 Ctrl+Shift+V</span>
        </div>
      </div>
      <span class="ph-k"><kbd>Ctrl</kbd><kbd>Shift</kbd><kbd>V</kbd></span>
    </header>

    <div class="psearch">
      <svg class="s-ico" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.5 4.5" /></svg>
      <input ref="inputEl" v-model="query" class="s-in" type="text" placeholder="搜剪贴板历史：文字、链接、代码、文件名…" spellcheck="false" autocomplete="off" aria-label="搜索剪贴板历史" />
      <span v-if="query" class="s-clear" role="button" title="清空搜索" @click="query = ''">✕</span>
      <span class="s-count">{{ hitCount }}</span>
    </div>

    <nav class="ptabs" role="tablist" aria-label="类型">
      <button v-for="t in KIND_TABS" :key="t.key" class="ptab" :class="{ on: kind === t.key }" role="tab" :aria-selected="kind === t.key" :data-kind="t.key || 'all'" @click="pickKind(t.key)">{{ t.label }}</button>
    </nav>

    <div ref="listEl" class="plist" role="listbox" aria-label="剪贴板历史">
      <template v-if="loaded && shown.length">
        <button v-for="(c, i) in shown" :key="c.id" class="row" :class="{ on: i === sel, pinned: c.pinned }" role="option" :aria-selected="i === sel" :data-clip="c.id" @mouseenter="sel = i" @click="rowClick(c, i)">
          <span class="r-ico" :class="c.kind" aria-hidden="true">
            <svg v-if="c.kind === 'link'" viewBox="0 0 24 24"><path d="M10 14a4 4 0 0 0 5.7 0l2.6-2.6a4 4 0 0 0-5.7-5.7L11.4 7" /><path d="M14 10a4 4 0 0 0-5.7 0l-2.6 2.6a4 4 0 0 0 5.7 5.7l1.2-1.3" /></svg>
            <svg v-else-if="c.kind === 'code'" viewBox="0 0 24 24"><path d="m9 8-4 4 4 4M15 8l4 4-4 4" /></svg>
            <svg v-else-if="c.kind === 'file'" viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z" /><path d="M14 3v5h5" /></svg>
            <svg v-else-if="c.kind === 'image'" viewBox="0 0 24 24"><rect x="3" y="5" width="18" height="14" rx="2" /><circle cx="9" cy="10" r="1.6" /><path d="m4 18 5-5 4 4 2-2 5 5" /></svg>
            <svg v-else viewBox="0 0 24 24"><path d="M5 6h14M5 12h14M5 18h9" /></svg>
          </span>
          <span class="r-main">
            <b class="r-title">{{ pastePreview(c) }}</b>
            <span v-if="pasteSub(c)" class="r-sub">{{ pasteSub(c) }}</span>
          </span>
          <span class="r-side">
            <span class="r-kind">{{ KIND_LABEL[c.kind] ?? c.kind }}</span>
            <span class="r-ago">{{ pasteAgo(c.created_at, now) }}<template v-if="c.pinned"> · 固定</template></span>
          </span>
          <span class="r-go" aria-hidden="true">↵</span>
        </button>
      </template>
      <div v-else-if="loaded && clips.length" class="pempty">
        <b>没有匹配的条目</b>
        <span>换个关键词，或切回「全部」看看别的类型。</span>
        <button class="pempty-btn" @click="query = ''; kind = ''">清空筛选</button>
      </div>
      <div v-else-if="loaded" class="pempty">
        <b>剪贴板还没有记录</b>
        <span>先在任意应用里复制点什么（Ctrl+C），再按 Ctrl+Shift+V 回到这里。</span>
      </div>
      <div v-else class="pempty"><b>正在读剪贴板历史…</b></div>
    </div>

    <p v-if="flash" class="pflash">{{ flash }}</p>
    <p v-else-if="!supported" class="pflash">快速粘贴目前只在 Windows 上可用；这里可以浏览历史，但不会自动贴进别的应用。</p>

    <footer class="pf">
      <span><kbd>↑</kbd><kbd>↓</kbd> 选择</span>
      <span><kbd>Enter</kbd> 贴到目标窗口</span>
      <span><kbd>Esc</kbd> 收起</span>
      <span class="pf-r">点一下也能贴 · 失焦自动收起</span>
    </footer>
  </div>
</template>

<style scoped>
/* 560×460 的透明窗：页面全透明，只有 .pal 有底。颜色全走 tokens，跟着主窗主题变。 */
:global(html[data-paste]),
:global(html[data-paste] body) {
  background: transparent !important;
  overflow: hidden;
}
:global(html[data-paste] #app) {
  background: transparent;
  height: 100%;
}
.pal {
  width: 100%;
  height: 100%;
  display: flex;
  flex-direction: column;
  border-radius: 16px;
  background: var(--surface-solid);
  border: 1px solid rgb(var(--tint-rgb) / 0.14);
  box-shadow: 0 24px 70px var(--shadow-float);
  overflow: hidden;
  user-select: none;
  outline: none;
}
.ph {
  flex: none;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 13px 14px 10px 16px;
}
.ph-l { display: flex; align-items: center; gap: 10px; min-width: 0; flex: 1; }
.mark {
  width: 28px; height: 28px; border-radius: 8px; flex: none;
  display: grid; place-items: center;
  background: var(--lime-dim); color: var(--accent-fg);
  font-size: 13px;
}
.ph-t { min-width: 0; }
.ph-t b { display: block; font-size: 12.5px; font-weight: 600; color: var(--text); letter-spacing: 0.2px; }
.ph-sub { display: block; margin-top: 2px; font-size: 9.5px; color: var(--muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 360px; }
.ph-sub.faint { color: var(--faint); }
.ph-k { display: flex; gap: 3px; flex: none; }
kbd {
  font-family: var(--mono); font-size: 8.5px; line-height: 1;
  padding: 3px 5px; border-radius: 4px;
  border: 1px solid var(--line); background: rgb(var(--tint-rgb) / 0.04); color: var(--muted);
}
.psearch {
  flex: none; display: flex; align-items: center; gap: 8px;
  margin: 2px 14px 8px; padding: 0 10px; height: 38px;
  border-radius: 10px; border: 1px solid var(--line-2);
  background: rgb(var(--tint-rgb) / 0.03);
}
.psearch:focus-within { border-color: var(--accent-line); box-shadow: 0 0 0 2px rgb(var(--lime-rgb) / 0.14); }
.s-ico { width: 15px; height: 15px; flex: none; fill: none; stroke: var(--faint); stroke-width: 1.8; stroke-linecap: round; }
.s-in { flex: 1; min-width: 0; height: 100%; font-size: 13px; color: var(--text); }
.s-in::placeholder { color: var(--faint); }
/* 焦点环由 .psearch:focus-within 统一画；输入框自身不再叠一圈全局 outline。 */
.s-in:focus-visible, .row:focus-visible, .ptab:focus-visible, .pempty-btn:focus-visible { outline: none; }
.s-clear { width: 20px; height: 20px; border-radius: 5px; display: grid; place-items: center; color: var(--faint); font-size: 10px; cursor: pointer; flex: none; }
.s-clear:hover { color: var(--text); background: rgb(var(--tint-rgb) / 0.06); }
.s-count { flex: none; font-family: var(--mono); font-size: 8.5px; color: var(--faint); white-space: nowrap; }
.ptabs { flex: none; display: flex; align-items: center; gap: 4px; padding: 0 14px 8px; border-bottom: 1px solid var(--line); }
.ptab { font-size: 10px; color: var(--muted); padding: 4px 9px; border-radius: 6px; border: 1px solid transparent; }
.ptab:hover { color: var(--text); background: rgb(var(--tint-rgb) / 0.04); }
.ptab.on { color: var(--accent-fg); background: var(--lime-dim); border-color: rgb(var(--lime-rgb) / 0.2); }
.plist { flex: 1; min-height: 0; overflow-y: auto; padding: 6px; display: flex; flex-direction: column; gap: 1px; }
.row {
  flex: none; display: flex; align-items: center; gap: 10px; width: 100%;
  padding: 7px 9px 7px 8px; border-radius: 9px; text-align: left;
  border: 1px solid transparent;
}
.row:hover { background: rgb(var(--tint-rgb) / 0.035); }
.row.on { background: rgb(var(--lime-rgb) / 0.09); border-color: rgb(var(--lime-rgb) / 0.22); }
.r-ico {
  width: 28px; height: 28px; border-radius: 7px; flex: none; display: grid; place-items: center;
  background: rgb(var(--tint-rgb) / 0.045); color: var(--faint);
}
.r-ico svg { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 1.7; stroke-linecap: round; stroke-linejoin: round; }
.row.on .r-ico { color: var(--accent-fg); background: rgb(var(--lime-rgb) / 0.12); }
.r-main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
.r-title { font-size: 12.5px; font-weight: 500; color: var(--text); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; line-height: 1.45; }
.r-sub { font-size: 10px; color: var(--faint); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; line-height: 1.4; }
.r-side { flex: none; display: flex; flex-direction: column; align-items: flex-end; gap: 2px; }
.r-kind { font-family: var(--mono); font-size: 8px; color: var(--muted); border: 1px solid var(--line); border-radius: 4px; padding: 1px 4px; line-height: 1.3; }
.r-ago { font-family: var(--mono); font-size: 8px; color: var(--faint); white-space: nowrap; }
.r-go { flex: none; width: 16px; text-align: center; font-family: var(--mono); font-size: 10px; color: var(--accent-fg); opacity: 0; }
.row.on .r-go { opacity: 1; }
.pempty { flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 5px; text-align: center; padding: 30px 24px; }
.pempty b { font-size: 12.5px; font-weight: 500; color: var(--muted); }
.pempty span { font-size: 10.5px; color: var(--faint); line-height: 1.7; max-width: 320px; }
.pempty-btn { margin-top: 6px; font-size: 10.5px; color: var(--accent-fg); border: 1px solid rgb(var(--lime-rgb) / 0.26); background: rgb(var(--lime-rgb) / 0.07); padding: 4px 12px; border-radius: 6px; }
.pempty-btn:hover { background: rgb(var(--lime-rgb) / 0.14); }
.pflash { flex: none; margin: 0; padding: 7px 14px; border-top: 1px solid var(--line); background: rgb(var(--amber-rgb) / 0.08); color: var(--amber-fg); font-size: 10.5px; line-height: 1.5; }
.pf { flex: none; display: flex; align-items: center; gap: 12px; padding: 8px 14px; border-top: 1px solid var(--line); background: rgb(var(--tint-rgb) / 0.025); font-family: var(--mono); font-size: 8px; color: var(--faint); white-space: nowrap; }
.pf kbd { font-size: 7.5px; padding: 2px 4px; margin-right: 2px; }
.pf-r { margin-left: auto; font-family: var(--font); opacity: 0.85; }
</style>
