<script setup lang="ts">
// 命令面板（v0.41 起是全局搜索）：Ctrl K 起来，一个输入框找遍六个来源 + 动作 + Agent。
//
// 为什么必须有它：首屏只有 12 个入口，但「打开 Figma」不该先切到速达页再找图标。
// 命令面板是唯一一个「不用先想它在哪」的入口 —— 这正是它存在的理由。
//
// 数据分工：笔记 / 待办 / 剪贴板 / 应用 / 日历 / 记忆统一走 Rust 的 search_all
// （FTS5 + LIKE，多词 AND）；高亮分段与截断由后端算好，这里只负责把 hit 段包 <mark>，
// 并决定选中后打开到哪一条。前缀 > @ # 直接切范围：打字的人不会去点上面那排 chip。
//
// v0.48 补完三件 P1（ARCHITECTURE §7）：
// - 最近搜索：提交过的词存在设置表 search.recent（最多 8 条），空查询时排在最前面；
// - 分页：search_all 带 offset / kind，每页 20 条，列表末尾有「加载更多」行；
// - Ctrl+Enter：在右侧的只读预览面板里看完整内容（search_peek），不切走视图。
//
// v0.66 快捷录入：「加一条 …」直接加待办（时间 / 优先级沿用输入框的 parseTodo），「记一条 …」直接存速记；
// 识别规则在 lib/quickAdd.ts（纯函数，40+ 断言），命中后在列表最前面给一行预告，回车落库并跳到那一条。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import { ensureIcons, iconOf, iconVersion } from "../lib/appIcons";
import { agoText, isEn, t } from "../lib/i18n";
import { invoke, type Note, type PeekItem, type SearchHit, type Todo } from "../lib/ipc";
import { noteTitle, parseQuick, parseQuickEn, quickExcerpt, type QuickIntent } from "../lib/quickAdd";
import { dueLabel, parseTodo } from "../lib/todoDate";
import { showToast } from "../lib/away";
import {
  PAGE_SIZE,
  RECENT_KEY,
  hasMorePage,
  mergePage,
  normalizeQuery,
  parseRecent,
  pushRecent,
  serializeRecent,
  type RecentSearch,
} from "../lib/recentSearch";
import { startSnip } from "../lib/snip";
import {
  focusClip,
  focusEvent,
  focusMemory,
  focusNote,
  focusTodo,
  openChanges,
  openKeymap,
  openMemory,
  openSkills,
  openTasks,
  openTools,
} from "../lib/bus";

type Mode = "all" | "note" | "todo" | "clip" | "event" | "memory" | "app" | "cmd" | "ai";
type ViewKey = "home" | "notes" | "todos" | "apps" | "clips" | "calendar" | "focus" | "settings";
type Kind = "note" | "todo" | "clip" | "app" | "event" | "memory" | "cmd" | "ai" | "recent" | "more";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{
  (e: "close"): void;
  (e: "go", view: ViewKey): void;
  (e: "ask", text: string): void;
}>();

interface Action {
  /** 稳定的动作标识（与界面语言无关；行的 key 与它挂钩）。 */
  key: string;
  title: string;
  sub: string;
  view?: ViewKey;
  scan?: boolean;
  tools?: boolean;
  changes?: boolean;
  tasks?: boolean;
  memory?: boolean;
  skills?: boolean;
  keys?: boolean;
  /** 截图（v0.42）：触发原生全屏框选，不是去某页。 */
  snip?: boolean;
  words: string;
}

interface Row {
  key: string;
  kind: Kind;
  title: string;
  sub: string;
  /** 右侧来源标签：速记 / 待办 · 已完成 / 剪贴板 · 链接 / 日历 · 工作 … */
  tag?: string;
  /** 标题下面的附注：命中片段之外的来源补充（分类名等）；有高亮片段时留空 */
  when?: string;
  icon?: string;
  /** 图标里显示的字符（不填按 kind 取默认）。 */
  ico?: string;
  hit?: SearchHit;
  action?: Action;
  /** 最近搜索行：选中把词填回输入框。 */
  recent?: RecentSearch;
  /** 「清除最近搜索」行。 */
  clearRecent?: boolean;
  /** 「加载更多」行：Enter / 点击取下一页。 */
  more?: boolean;
  /** 快捷录入行（v0.66）：「加一条 …」/「记一条 …」。 */
  quick?: QuickIntent;
}

const q = ref("");
const mode = ref<Mode>("all");
const sel = ref(0);
const box = ref<HTMLInputElement | null>(null);
const listEl = ref<HTMLElement | null>(null);
const hits = ref<SearchHit[]>([]);
const loading = ref(false);
const err = ref("");
/** 后端还有下一页（上一页拿满了 PAGE_SIZE 条）。 */
const more = ref(false);
/** 已经向后端要过多少条（原始条数，不是去重后的显示条数）——下一页的 offset。 */
const fetched = ref(0);
const loadingMore = ref(false);
const moreErr = ref("");
/** 当前 hits 对应的那次输入（原始 q）。防抖 / 等结果的间隙里若已经改了词，旧结果只展示，不能被「提交」记成新词。 */
const answeredFor = ref("");

/** 最近搜索：提交（打开一条结果 / 预览）时记一条，存 settings 表的 search.recent。 */
const recent = ref<RecentSearch[]>([]);
/** 正在预览的那条结果（点 Ctrl+Enter 打开右侧只读预览）；null = 预览没开。 */
const peeking = ref<SearchHit | null>(null);
const peek = ref<PeekItem | null>(null);
const peekLoading = ref(false);
const peekErr = ref("");
let peekSeq = 0;

/** v0.87：范围按钮、动作、来源标签等文案都走 lib/i18n.ts；这里只保留与语言无关的标识。 */
const MODES: { k: Mode }[] = [
  { k: "all" },
  { k: "note" },
  { k: "todo" },
  { k: "clip" },
  { k: "event" },
  { k: "memory" },
  { k: "app" },
  { k: "cmd" },
  { k: "ai" },
];

/** 前缀 → 范围。删掉前缀就回到「全部」，不需要额外状态。 */
const prefix = computed<Mode | null>(() => {
  const c = q.value[0];
  return c === ">" ? "cmd" : c === "@" ? "app" : c === "#" ? "note" : null;
});
const term = computed(() => (prefix.value ? q.value.slice(1) : q.value).trim());
const scope = computed<Mode>(() => prefix.value ?? mode.value);

/** 面板里能做的动作：只放「按了立刻发生」的，不放「去某页看看」。 */
const ACTIONS = computed<Action[]>(() => [
  { key: "snip", title: t("cp.act.snip"), sub: t("cp.act.snip.sub"), snip: true, words: "snip shot screenshot 截图 截屏 抓屏 贴图 贴到桌面 框选 屏幕 capture" },
  { key: "home", title: t("cp.act.home"), sub: t("cp.act.home.sub"), view: "home", words: "home 总览 首屏 首页 今天" },
  { key: "apps", title: t("cp.act.apps"), sub: t("cp.act.apps.sub"), view: "apps", words: "apps 速达 应用 启动 launcher" },
  { key: "notes", title: t("cp.act.notes"), sub: t("cp.act.notes.sub"), view: "notes", words: "notes 笔记 速记 记录" },
  { key: "todos", title: t("cp.act.todos"), sub: t("cp.act.todos.sub"), view: "todos", words: "todos 待办 任务 备忘 todo" },
  { key: "clips", title: t("cp.act.clips"), sub: t("cp.act.clips.sub"), view: "clips", words: "clips 剪贴板 粘贴板 历史 复制 粘贴" },
  { key: "calendar", title: t("cp.act.calendar"), sub: t("cp.act.calendar.sub"), view: "calendar", words: "calendar 日历 日程 事件 排期 会议" },
  { key: "focus", title: t("cp.act.focus"), sub: t("cp.act.focus.sub"), view: "focus", words: "focus 专注 番茄钟 计时" },
  { key: "settings", title: t("cp.act.settings"), sub: t("cp.act.settings.sub"), view: "settings", words: "settings 设置 选项 偏好 数据" },
  { key: "memory", title: t("cp.act.memory"), sub: t("cp.act.memory.sub"), memory: true, words: "memory 记忆 核心 归档 候选 常驻 记住" },
  { key: "tools", title: t("cp.act.tools"), sub: t("cp.act.tools.sub"), tools: true, words: "tools 工具 能力 权限 能做什么 工具面板" },
  { key: "changes", title: t("cp.act.changes"), sub: t("cp.act.changes.sub"), changes: true, words: "changes 变更 改动 回滚 撤销 历史 改过什么" },
  { key: "tasks", title: t("cp.act.tasks"), sub: t("cp.act.tasks.sub"), tasks: true, words: "tasks 最近任务 归档 历史 沉下来 archive 过期的" },
  { key: "skills", title: t("cp.act.skills"), sub: t("cp.act.skills.sub"), skills: true, words: "skills 技能 流程 套路 定时 晨间 复盘 模板" },
  { key: "keys", title: t("cp.act.keys"), sub: t("cp.act.keys.sub"), keys: true, words: "keys 键盘 快捷键 按键 键位 表 km" },
  { key: "scan", title: t("cp.act.scan"), sub: t("cp.act.scan.sub"), scan: true, words: "scan 扫描 开始菜单 刷新 应用" },
]);

/** 快捷录入（v0.66）：在面板里直接加待办 / 记速记，见 lib/quickAdd.ts。 */
function priText(p: number): string {
  return t(p === 0 ? "cp.pri.0" : p === 2 ? "cp.pri.2" : "cp.pri.1");
}
const quickBusy = ref(false);

/** 当前输入是不是一句快捷录入；范围和种类对得上才算（@ 找应用时不会冒出记速记）。 */
const quick = computed<QuickIntent | null>(() => {
  // v0.87：英文界面认英文触发词（Add … / Note …），中文触发词照旧随时可用（两种语言都认中文）。
  const k = parseQuick(term.value) ?? (isEn() ? parseQuickEn(term.value) : null);
  if (!k) return null;
  const sc = scope.value;
  if (sc === "all" || sc === "cmd") return k;
  if (sc === "todo" && k.kind === "todo") return k;
  if (sc === "note" && k.kind === "note") return k;
  return null;
});

/** 快捷录入行的预告：还没写内容时给个例子；写完就把标题 / 截止 / 优先级说清楚。 */
const quickRow = computed<Row | null>(() => {
  const k = quick.value;
  if (!k) return null;
  if (!k.body) {
    return k.kind === "todo"
      ? { key: "qk-todo", kind: "todo", title: t("cp.quick.todoTitle"), sub: t("cp.quick.todoSub"), tag: t("cp.quick.tag"), ico: "＋", quick: k }
      : { key: "qk-note", kind: "note", title: t("cp.quick.noteTitle"), sub: t("cp.quick.noteSub"), tag: t("cp.quick.tag"), ico: "＋", quick: k };
  }
  if (k.kind === "todo") {
    const p = parseTodo(k.body, Date.now());
    const title = p.title || k.body;
    const bits: string[] = [];
    bits.push(p.due !== null ? t("cp.quick.due", { when: dueLabel(p.due, true, Date.now()) }) : t("cp.quick.noDue"));
    if (p.priority !== 1) bits.push(t("cp.quick.pri", { pri: priText(p.priority) }));
    return { key: "qk-todo", kind: "todo", title: t("cp.quick.todoExcerpt", { title: quickExcerpt(title) }), sub: t("cp.quick.todoHint", { bits: bits.join(" · ") }), tag: t("cp.quick.tag"), ico: "＋", quick: k };
  }
  const title = noteTitle(k.body);
  return { key: "qk-note", kind: "note", title: t("cp.quick.noteExcerpt", { title: quickExcerpt(title) }), sub: t("cp.quick.noteHint"), tag: t("cp.quick.tag"), ico: "＋", quick: k };
});

/** 快捷录入时，六类来源照常检索：有关键词就按正文搜（和要记下的内容相关的结果照样列在预告行下面）；
 *  只输了触发词就先不搜（别拿「加一条」三个字去碰运气）。其余输入原样检索。 */
const searchText = computed(() => {
  const k = quick.value;
  if (k) return k.body;
  return term.value;
});

const DEBOUNCE_MS = 140;
let searchTimer = 0;
let seq = 0;

function errText(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

/** 每次查询发一个新序号：回来晚了的旧请求直接丢掉，不让它覆盖新词的结果。 */
function runSearch() {
  clearTimeout(searchTimer);
  const my = ++seq;
  const t = searchText.value;
  const sc = scope.value;
  // 换词 / 换范围：上一轮的翻页状态与预览作废。旧结果先留着，新结果回来再替换——
  // 打字过程中列表不闪成「搜索中…」（沿用 v0.41 的手感）。
  closePeek();
  more.value = false;
  fetched.value = 0;
  loadingMore.value = false;
  moreErr.value = "";
  if (!t || sc === "cmd" || sc === "ai") {
    hits.value = [];
    loading.value = false;
    err.value = "";
    return;
  }
  loading.value = true;
  searchTimer = window.setTimeout(async () => {
    try {
      // v0.48：每页 20 条；后端先全局排序再切页，来源筛选也交给后端（不再多取 200 条在前端过滤）。
      const got = await invoke<SearchHit[]>("search_all", { q: t, limit: PAGE_SIZE, offset: 0, kind: sc });
      if (my !== seq) return;
      hits.value = got;
      answeredFor.value = q.value;
      fetched.value = got.length;
      more.value = hasMorePage(got.length, PAGE_SIZE);
      err.value = "";
      const appIds = got.filter((h) => h.kind === "app").map((h) => h.id);
      if (appIds.length) void ensureIcons(appIds);
    } catch (e) {
      if (my !== seq) return;
      hits.value = [];
      more.value = false;
      err.value = String(e);
    } finally {
      if (my === seq) loading.value = false;
    }
  }, DEBOUNCE_MS);
}

/** 取下一页（列表末尾的「加载更多」行，或点它 / 选中按 Enter）。 */
async function loadMore() {
  if (loadingMore.value || loading.value || !more.value) return;
  const t = searchText.value;
  const sc = scope.value;
  if (!t || sc === "cmd" || sc === "ai") return;
  const my = seq;
  loadingMore.value = true;
  moreErr.value = "";
  try {
    // offset 用「已成功取回的原始条数」：显示的条数可能因去重比它少，拿显示的条数当偏移会原地打转。
    const got = await invoke<SearchHit[]>("search_all", { q: t, limit: PAGE_SIZE, offset: fetched.value, kind: sc });
    if (my !== seq) return;
    fetched.value += got.length;
    hits.value = mergePage(hits.value, got);
    more.value = hasMorePage(got.length, PAGE_SIZE);
    const appIds = got.filter((h) => h.kind === "app").map((h) => h.id);
    if (appIds.length) void ensureIcons(appIds);
  } catch (e) {
    if (my !== seq) return;
    moreErr.value = errText(e);
  } finally {
    if (my === seq) loadingMore.value = false;
  }
}

watch([term, scope], runSearch);

/** 最近搜索存在设置表里（search.recent）。读失败当作空表，不影响搜索。 */
async function loadRecent() {
  try {
    const raw = await invoke<string | null>("setting_get", { key: RECENT_KEY });
    recent.value = parseRecent(raw);
  } catch (e) {
    console.error(e);
  }
}

/** 记一条最近搜索：只在「真的把这次查询用上了」时调（打开结果 / 预览 / 交给 Agent），打字过程中不记。 */
function remember(raw: string) {
  if (!normalizeQuery(raw)) return;
  recent.value = pushRecent(recent.value, raw, Date.now());
  invoke("setting_set", { key: RECENT_KEY, value: serializeRecent(recent.value) }).catch((e) => console.error(e));
}

/** 点一条最近搜索：把词填回输入框（带 @ / # / > 前缀的会重新进入对应范围），等防抖后自然开搜。 */
function useRecent(r: RecentSearch) {
  q.value = r.q;
  sel.value = 0;
  void nextTick(() => box.value?.focus());
}

function clearRecent() {
  if (!recent.value.length) return;
  recent.value = [];
  sel.value = 0;
  invoke("setting_set", { key: RECENT_KEY, value: "[]" }).catch((e) => console.error(e));
}

/**
 * Ctrl+Enter：在右侧只读预览面板里看这一条结果的完整内容，不切走当前视图；列表仍可继续用 ↑↓ 选。
 * 只有结果行能预览——动作、最近搜索、加载更多、问 Agent 都没有「完整内容」可看。
 */
function openPeek(r: Row | undefined) {
  if (!r || !r.hit) return;
  const h = r.hit;
  if (answeredFor.value === q.value) remember(q.value);
  peeking.value = h;
  peek.value = null;
  peekErr.value = "";
  peekLoading.value = true;
  const my = ++peekSeq;
  const key = h.kind === "memory" ? h.key.replace(/^memory-/, "") : "";
  invoke<PeekItem>("search_peek", { kind: h.kind, id: h.id, key })
    .then((got) => {
      if (my !== peekSeq) return;
      peek.value = got;
    })
    .catch((e) => {
      if (my !== peekSeq) return;
      peekErr.value = errText(e);
    })
    .finally(() => {
      if (my === peekSeq) peekLoading.value = false;
    });
}

function closePeek() {
  peekSeq++;
  peeking.value = null;
  peek.value = null;
  peekErr.value = "";
  peekLoading.value = false;
}

watch(
  () => props.open,
  async (v) => {
    closePeek();
    if (!v) return;
    q.value = "";
    mode.value = "all";
    sel.value = 0;
    hits.value = [];
    err.value = "";
    loading.value = false;
    more.value = false;
    fetched.value = 0;
    loadingMore.value = false;
    moreErr.value = "";
    clearTimeout(searchTimer);
    seq++;
    void loadRecent();
    await nextTick();
    box.value?.focus();
  },
);

function pickMode(k: Mode) {
  closePeek();
  mode.value = k;
  q.value = "";
  sel.value = 0;
}

function score(text: string, t: string) {
  if (!t) return 1;
  const s = text.toLowerCase();
  const i = s.indexOf(t);
  if (i < 0) return 0;
  // 前缀命中排在中间命中之前；越短越靠前。
  return (i === 0 ? 30 : 10) + Math.max(0, 20 - s.length / 4);
}

/** 事件开始时间：跨周的日子只给「几月几日 时:分」，一眼能认出是哪条日程。 */
/** 事件开始时间：跨周的日子只给「几月几日 时:分」，一眼能认出是哪条日程（v0.87：日期格式随语言）。 */
function eventWhen(ts: number): string {
  const d = new Date(ts);
  const hm = String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
  return t("cp.date.md", { m: d.getMonth() + 1, d: d.getDate(), hm });
}

const CLIP_KEYS = ["link", "code", "image", "file", "text"];
const CAT_KEYS = ["work", "personal", "reminder"];
const LAYER_KEYS = ["core", "archival", "cand"];
const KIND_KEYS = ["note", "todo", "clip", "app", "event", "memory"];
function clipKindText(k: string | null | undefined): string {
  return k && CLIP_KEYS.includes(k) ? t("cp.clip." + k) : t("cp.clip.text");
}
function catText(c: string | null | undefined): string {
  if (c && CAT_KEYS.includes(c)) return t("cp.cat." + c);
  // 后端只认 work / personal / reminder；别的分类值时英文给一个通用词，中文沿用原文案。
  return isEn() ? "Event" : "日程";
}
function layerText(l: string | null | undefined): string {
  return l && LAYER_KEYS.includes(l) ? t("cp.layer." + l) : t("cp.layer.archival");
}

function hitTag(h: SearchHit): string {
  switch (h.kind) {
    case "todo":
      return h.done ? t("cp.tag.todoDone") : t("cp.tag.todo");
    case "clip":
      return t("cp.tag.clip", { kind: clipKindText(h.clip_kind) });
    case "event":
      return t("cp.tag.event", { cat: catText(h.category) });
    case "memory":
      return t("cp.tag.memory", { layer: layerText(h.memory_layer) });
    default:
      return KIND_KEYS.includes(h.kind) ? t("cp.kind." + h.kind) : h.kind;
  }
}

function hitWhen(h: SearchHit): string {
  if (h.kind === "event") return eventWhen(h.ts);
  if (h.kind === "app") return h.ts > 0 ? t("cp.when.last", { ago: agoText(h.ts) }) : "";
  if (!h.ts) return "";
  return agoText(h.ts);
}

function hitSub(h: SearchHit): string {
  if (h.kind === "app") return h.category ?? "";
  if (h.kind === "event") return h.category ? (CAT_KEYS.includes(h.category) ? t("cp.cat." + h.category) : "") : "";
  return "";
}

function hitRow(h: SearchHit): Row {
  return {
    key: h.key,
    kind: h.kind as Kind,
    title: h.title,
    sub: hitSub(h),
    when: hitWhen(h),
    tag: hitTag(h),
    icon: h.kind === "app" ? iconOf(h.id) ?? undefined : undefined,
    hit: h,
  };
}

/** 最近搜索只在「没有输入」的六类范围里露出来（动作 / Agent 档位不是搜索）。 */
const showRecent = computed(() => !term.value && scope.value !== "cmd" && scope.value !== "ai" && recent.value.length > 0);

const rows = computed<Row[]>(() => {
  void iconVersion.value;
  // v0.87：局部变量改名 needle —— 叫 t 会遮住 i18n 的 t()。
  const needle = term.value.toLowerCase();
  const sc = scope.value;
  const out: Row[] = [];

  // 快捷录入（v0.66）：排在最前——回车就记下；下面照常列搜索命中，方向键可以往下选。
  if (quickRow.value) out.push(quickRow.value);

  // 0) 最近搜索（v0.48）：空查询时排在最前面，最多 8 条；最后一行是「清除」。
  if (showRecent.value) {
    // 循环变量别叫 r / t：会把 i18n 的 t() 和本函数里的排序分数 t 遮住（v0.87）。
    for (const rc of recent.value) {
      out.push({ key: "recent-" + rc.norm, kind: "recent", title: rc.q, sub: rc.at > 0 ? t("cp.recent.last", { ago: agoText(rc.at) }) : "", tag: t("cp.recent.tag"), ico: "↺", recent: rc });
    }
    out.push({ key: "recent-clear", kind: "recent", title: t("cp.recent.clear"), sub: t("cp.recent.clearSub", { n: recent.value.length }), clearRecent: true, ico: "×" });
  }

  // 1) 六类来源的统一结果：全部按后端相关度混排；单类模式已经是那一类。
  //    v0.66：快捷录入按正文检索，命中的旧内容也列在预告行之后。
  if (searchText.value && sc !== "cmd" && sc !== "ai") {
    for (const h of hits.value) out.push(hitRow(h));
  }

  // 2) 动作：空查询时作为开场建议；有词时按标题 / 说明 / 关键词在本地匹配。
  if (sc === "all" || sc === "cmd") {
    const acts = !term.value
      ? ACTIONS.value
      : ACTIONS.value.map((a) => ({ a, s: score(a.title + " " + a.sub + " " + a.words, needle) }))
          .filter((x) => x.s > 0)
          .sort((x, y) => y.s - x.s)
          .map((x) => x.a);
    for (const a of acts) {
      out.push({ key: "cmd-" + a.key, kind: "cmd", title: a.title, sub: a.sub, tag: t("cp.actions.tag"), action: a });
    }
  }

  // 3) 有输入但一条没命中：给一行「交给 Agent」，不让面板显示成「什么都没有」。
  if (term.value && out.length === 0 && (sc === "all" || sc === "ai")) {
    out.push({
      key: "ai-ask",
      kind: "ai",
      title: t("cp.ai.ask", { q: term.value }),
      sub: t("cp.ai.sub"),
    });
  }

  // 4) 翻页（v0.48）：有命中且有下一页时，在结果末尾垫一行「加载更多」。
  //    为什么放成一行而不是普通按钮：↑↓ 能走到它、Enter 就是加载，鼠标点也行。
  if (searchText.value && sc !== "cmd" && sc !== "ai" && more.value && out.length > 0) {
    // 总数未知时不写「共 N 条」；英文沿用 “Load more (N shown)” 的写法。
    const label = loadingMore.value ? t("cp.more.loading") : t("cp.more.label", { shown: hits.value.length, total: "" });
    if (label) out.push({ key: "more-results", kind: "more", title: label, sub: moreErr.value || t("cp.more.sub", { n: PAGE_SIZE }), more: true, ico: "↓" });
  }
  return out;
});

watch(rows, () => {
  if (sel.value >= rows.value.length) sel.value = 0;
});

const emptyText = computed(() => {
  if (loading.value) return t("cp.empty.searching");
  if (err.value) return t("cp.empty.err");
  if (quick.value && !quick.value.body) return t("cp.empty.quick");
  if (scope.value === "ai") return t("cp.empty.ai");
  if (!term.value) return t("cp.empty.idle");
  if (moreErr.value) return t("cp.empty.moreErr", { err: moreErr.value });
  return t("cp.empty.none");
});

/** 把快捷录入落库（v0.66）：待办走 todo_create（时间 / 优先级沿用输入框那套 parseTodo），
 *  速记走 note_create（标题取正文首行前 40 字）；成功后关面板、跳到目标视图并把新条目高亮出来。
 *  没写内容时空回车只给一句提示；失败时面板留着（toast 报错），不留下半条。 */
async function submitQuick(k: QuickIntent) {
  if (quickBusy.value) return;
  const body = k.body.trim();
  if (!body) {
    showToast(k.kind === "todo" ? t("cp.quick.todoEmpty") : t("cp.quick.noteEmpty"));
    return;
  }
  quickBusy.value = true;
  try {
    if (k.kind === "todo") {
      const p = parseTodo(body, Date.now());
      const title = p.title || body;
      const made = await invoke<Todo>("todo_create", { title, due_at: p.due, priority: p.priority });
      emit("close");
      focusTodo(made.id);
      emit("go", "todos");
      // toast 模板自带「已加待办「…」」；有截止 / 高优先级时再接上两段说明（每段自带分隔点）。
      const when = p.due !== null ? " · " + t("cp.quick.due", { when: dueLabel(p.due, true, Date.now()) }) : "";
      const pri = p.priority !== 1 ? " · " + t("cp.quick.pri", { pri: priText(p.priority) }) : "";
      showToast(t("cp.toast.todo", { title: quickExcerpt(title, 24), due: when, pri }));
    } else {
      const title = noteTitle(body);
      const n = await invoke<Note>("note_create", { title, content: body });
      emit("close");
      focusNote(n.id);
      emit("go", "notes");
      showToast(t("cp.toast.note", { title: quickExcerpt(title || body, 24) }));
    }
  } catch (e) {
    showToast(t("cp.toast.fail", { err: errText(e) }));
  } finally {
    quickBusy.value = false;
  }
}

async function scanNow() {
  try {
    const [found, added] = await invoke<[number, number]>("app_scan");
    console.log("扫描完成：" + found + " 个，新增 " + added);
  } catch (e) {
    console.error(e);
  }
}

/** 选中一条搜索结果：先给目标视图留下定位信号（选中 / 展开 / 展开面板并高亮），再切过去。 */
function openHit(h: SearchHit) {
  // 真的打开了才记进最近搜索（v0.48）；预览的提交记在 openPeek 里。
  if (answeredFor.value === q.value) remember(q.value);
  switch (h.kind) {
    case "app":
      invoke("app_launch", { id: h.id }).catch((e) => console.error(e));
      break;
    case "note":
      focusNote(h.id);
      emit("go", "notes");
      break;
    case "todo":
      focusTodo(h.id);
      emit("go", "todos");
      break;
    case "clip":
      focusClip(h.id);
      emit("go", "clips");
      break;
    case "event":
      focusEvent(h.ts);
      emit("go", "calendar");
      break;
    case "memory":
      focusMemory(h.key.replace(/^memory-/, ""), h.memory_layer ?? "core");
      break;
  }
}

function open(r: Row) {
  if (r.hit) {
    openHit(r.hit);
    emit("close");
    return;
  }
  if (r.recent) {
    useRecent(r.recent);
    return;
  }
  if (r.clearRecent) {
    clearRecent();
    return;
  }
  if (r.more) {
    void loadMore();
    return;
  }
  if (r.action) {
    runAction(r.action);
    return;
  }
  if (r.quick) {
    void submitQuick(r.quick);
    return;
  }
  if (r.kind === "ai") {
    remember(q.value);
    emit("ask", term.value);
    emit("close");
  }
}

/** 动作行：view 跳视图、scan 现场扫、tools 开工具面板。
 *  面板与视图都是覆盖层/页面，动作执行后面板要收起来——留着会挡住刚打开的东西。 */
function runAction(a: Action) {
  if (a.snip) {
    // 先关面板再起截图：覆盖层要盖在干净的主界面上。
    emit("close");
    void startSnip();
    return;
  }
  if (a.scan) {
    void scanNow();
    return;
  }
  if (a.tools) {
    openTools();
    emit("close");
    return;
  }
  if (a.changes) {
    openChanges();
    emit("close");
    return;
  }
  if (a.tasks) {
    openTasks();
    emit("close");
    return;
  }
  if (a.memory) {
    openMemory();
    emit("close");
    return;
  }
  if (a.skills) {
    openSkills();
    emit("close");
    return;
  }
  if (a.keys) {
    openKeymap();
    emit("close");
    return;
  }
  if (a.view) emit("go", a.view);
  emit("close");
}

function onKey(e: KeyboardEvent) {
  if (!props.open) return;
  if (e.key === "ArrowDown") {
    e.preventDefault();
    sel.value = Math.min(sel.value + 1, Math.max(0, rows.value.length - 1));
  } else if (e.key === "ArrowUp") {
    e.preventDefault();
    sel.value = Math.max(0, sel.value - 1);
  } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) {
    // Ctrl+Enter（v0.48）：在右侧预览面板看完整内容，面板不关、搜索词不动。
    e.preventDefault();
    openPeek(rows.value[sel.value]);
  } else if (e.key === "Enter") {
    e.preventDefault();
    const r = rows.value[sel.value];
    if (r) open(r);
  } else if (e.key === "Tab") {
    e.preventDefault();
    // Tab 循环范围：全部 / 六类来源 / 动作 / Agent 轮着来。
    const i = MODES.findIndex((m) => m.k === mode.value);
    pickMode(MODES[(i + (e.shiftKey ? MODES.length - 1 : 1)) % MODES.length].k);
  } else if (e.key === "Escape") {
    e.preventDefault();
    // Esc 一层一层退：先关预览，再清词，最后关面板。
    if (peeking.value) {
      closePeek();
    } else if (q.value) {
      q.value = "";
      sel.value = 0;
    } else {
      emit("close");
    }
  }
}

/** 键盘移动时选中行可能已在视口外。 */
watch(sel, async () => {
  await nextTick();
  listEl.value?.querySelector(".row.sel")?.scrollIntoView({ block: "nearest" });
});

onMounted(() => window.addEventListener("keydown", onKey));
onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  clearTimeout(searchTimer);
  seq++;
});
</script>

<template>
  <div v-if="props.open" class="overlay" @mousedown.self="emit('close')">
    <div class="pal-wrap">
      <div class="pal" :class="{ narrow: !!peeking }">
        <div class="pal-input">
          <svg viewBox="0 0 24 24" class="ic"><circle cx="11" cy="11" r="7" /><path d="m20 20-3.5-3.5" /></svg>
          <input
            ref="box"
            v-model="q"
            :placeholder="t('cp.placeholder')"
            autocomplete="off"
            spellcheck="false"
            @input="sel = 0"
          />
          <span v-if="prefix" class="px">{{ isEn() ? "Scope · " : "范围 · " }}{{ prefix === "cmd" ? t("cp.range.cmd") : prefix === "app" ? t("cp.range.app") : t("cp.range.note") }}</span>
          <span v-else-if="loading" class="px searching">{{ t("cp.searching") }}</span>
          <kbd>Esc</kbd>
        </div>

        <div class="modes">
          <button
            v-for="m in MODES"
            :key="m.k"
            class="mode"
            :class="{ on: scope === m.k }"
            @click="pickMode(m.k)"
          >
            {{ t("cp.mode." + m.k) }}
          </button>
        </div>

        <p class="hintline">
          <span><code>&gt;</code> {{ t("cp.hint.cmd") }}</span>
          <span><code>@</code> {{ t("cp.hint.app") }}</span>
          <span><code>#</code> {{ t("cp.hint.note") }}</span>
          <span>{{ t("cp.hint.quick") }}</span>
          <span class="tail">{{ t("cp.hint.tail") }}</span>
        </p>

        <div ref="listEl" class="body">
          <p v-if="loading && !rows.length" class="empty">{{ t("cp.empty.searching") }}</p>
          <template v-for="(r, i) in rows" :key="r.key">
            <p v-if="r.kind === 'recent' && i === 0" class="sect">{{ t("cp.sect.recent", { n: recent.length }) }} <span>{{ t("cp.sect.recentHint") }}</span></p>
            <button
              class="row"
              :class="[{ sel: i === sel }, r.kind]"
              :data-kind="r.kind"
              @mousemove="sel = i"
              @click="open(r)"
            >
              <span class="ico" :class="r.kind">
                <img v-if="r.icon" :src="r.icon" alt="" draggable="false" />
                <template v-else>{{
                  r.ico ?? (r.kind === "note" ? "N" : r.kind === "todo" ? "✓" : r.kind === "clip" ? "⧉" : r.kind === "event" ? (isEn() ? "E" : "日") : r.kind === "memory" ? "M" : r.kind === "app" ? "A" : r.kind === "ai" ? "✦" : "⌘")
                }}</template>
              </span>
              <span class="txt">
                <b v-if="r.hit"
                  ><template v-for="(s, j) in r.hit.title_parts" :key="j"
                    ><mark v-if="s.hit">{{ s.text }}</mark
                    ><template v-else>{{ s.text }}</template></template
                  ></b
                >
                <b v-else>{{ r.title }}</b>
                <span class="sub">
                  <template v-if="r.hit && r.hit.snippet_parts.length"
                    ><template v-for="(s, j) in r.hit.snippet_parts" :key="j"
                      ><mark v-if="s.hit">{{ s.text }}</mark
                      ><template v-else>{{ s.text }}</template></template
                    ></template
                  ><template v-else>{{ r.sub }}</template
                  ><em v-if="r.when" class="when"
                    >{{ (r.hit && r.hit.snippet_parts.length) || r.sub ? " · " : "" }}{{ r.when }}</em
                  >
                </span>
              </span>
              <span v-if="r.tag" class="tag" :class="r.kind">{{ r.tag }}</span>
              <kbd v-if="r.kind === 'more'">↓</kbd>
              <template v-else-if="r.hit">
                <kbd class="pk" :class="{ on: peeking && peeking.key === r.hit.key }">Ctrl ↵</kbd>
                <kbd>↵</kbd>
              </template>
              <kbd v-else>↵</kbd>
            </button>
          </template>
          <p v-if="!loading && !rows.length" class="empty">{{ emptyText }}</p>
        </div>

        <div class="foot">
          <span><kbd>↑</kbd><kbd>↓</kbd> {{ t("cp.foot.pick") }}</span>
          <span><kbd>↵</kbd> {{ t("cp.foot.open") }}</span>
          <span><kbd>Ctrl</kbd><kbd>↵</kbd> {{ t("cp.foot.preview") }}</span>
          <span><kbd>Tab</kbd> {{ t("cp.foot.tab") }}</span>
          <span v-if="!peeking" class="tail">{{ t("cp.foot.brand") }}</span>
        </div>
      </div>

      <!-- 只读预览（v0.48）：Ctrl+Enter 打开，完整内容放在旁边，不切走当前视图 -->
      <aside v-if="peeking" class="peek" :data-kind="peeking.kind" :data-key="peeking.key">
        <div class="peek-head">
          <span class="peek-tag" :class="peeking.kind">{{ peek ? peek.kind_label : hitTag(peeking) }}</span>
          <b class="peek-title">{{ peek ? peek.title : peeking.title }}</b>
          <button class="peek-x" :title="t('cp.peek.close')" @click="closePeek">×</button>
        </div>
        <div class="peek-body">
          <p v-if="peekLoading" class="peek-state">{{ t("cp.peek.loading") }}</p>
          <template v-else-if="peekErr">
            <p class="peek-state bad">{{ t("cp.peek.bad") }}</p>
            <p class="peek-msg">{{ peekErr }}</p>
          </template>
          <template v-else-if="peek">
            <img v-if="peek.image" class="peek-img" :src="peek.image" :alt="t('cp.peek.alt')" />
            <p v-else-if="!peek.body.trim() && !peek.fields.length" class="peek-state">{{ t("cp.peek.empty") }}</p>
            <pre v-if="peek.body" class="peek-text">{{ peek.body }}</pre>
            <dl v-if="peek.fields.length" class="peek-fields">
              <template v-for="f in peek.fields" :key="f.label">
                <dt>{{ f.label }}</dt>
                <dd>{{ f.value }}</dd>
              </template>
            </dl>
          </template>
        </div>
        <div class="peek-foot">
          <span>{{ t("cp.peek.foot") }}</span>
          <span class="tail"><kbd>Esc</kbd> {{ t("cp.peek.footHint") }}</span>
        </div>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 10.5vh 36px 0;
  background: var(--scrim);
  backdrop-filter: blur(7px);
}
/* v0.48：列表 + 右侧预览并排；没开预览时和以前一样是居中的一块 760px 面板。 */
.pal-wrap {
  display: flex;
  align-items: flex-start;
  justify-content: center;
  gap: 14px;
  width: 100%;
  max-width: 100%;
}
.pal {
  width: 760px;
  min-width: 0;
  flex: 0 1 760px;
  background: var(--surface);
  border: 1px solid rgb(var(--tint-rgb) / 0.11);
  border-radius: 19px;
  box-shadow: 0 40px 120px var(--shadow-float), inset 0 1px 0 rgb(var(--tint-rgb) / 0.09);
  backdrop-filter: blur(42px) saturate(145%);
  overflow: hidden;
  animation: pop 160ms ease;
}
.pal.narrow {
  flex: 0 1 520px;
}
/* 只读预览面板（v0.48）：和面板同材质，顶部对齐，最高 70vh 内部滚动。 */
.peek {
  flex: 1 1 400px;
  min-width: 300px;
  max-width: 460px;
  max-height: 70vh;
  display: flex;
  flex-direction: column;
  background: var(--surface);
  border: 1px solid rgb(var(--tint-rgb) / 0.11);
  border-radius: 19px;
  box-shadow: 0 40px 120px var(--shadow-float), inset 0 1px 0 rgb(var(--tint-rgb) / 0.09);
  backdrop-filter: blur(42px) saturate(145%);
  overflow: hidden;
  animation: pop 160ms ease;
}
.peek-head {
  flex: none;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 13px 12px 12px 16px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.06);
}
.peek-tag {
  flex: none;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--cyan-fg);
  border: 1px solid rgb(var(--cyan-rgb) / 0.3);
  padding: 1px 5px;
  border-radius: 4px;
  white-space: nowrap;
}
.peek-tag.todo,
.peek-tag.app {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.32);
}
.peek-tag.clip {
  color: var(--violet-fg);
  border-color: rgb(var(--violet-rgb) / 0.32);
}
.peek-tag.event {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / 0.32);
}
.peek-title {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.peek-x {
  flex: none;
  width: 24px;
  height: 24px;
  border-radius: 6px;
  display: grid;
  place-items: center;
  color: var(--faint);
  font-size: 15px;
  line-height: 1;
  transition: 120ms;
}
.peek-x:hover {
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.06);
}
.peek-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 14px 16px 16px;
}
.peek-state {
  margin: 0;
  padding: 10px 0;
  font-size: 11px;
  color: var(--muted);
  line-height: 1.6;
}
.peek-state.bad {
  color: var(--red-fg);
  padding-bottom: 2px;
}
.peek-msg {
  margin: 0 0 6px;
  font-size: 11px;
  color: var(--faint);
  line-height: 1.65;
}
.peek-img {
  display: block;
  max-width: 100%;
  max-height: 40vh;
  margin: 0 auto 12px;
  border-radius: 10px;
  border: 1px solid var(--line);
  background: rgb(var(--tint-rgb) / 0.03);
  object-fit: contain;
}
.peek-text {
  margin: 0;
  font-family: inherit;
  font-size: 12.5px;
  line-height: 1.75;
  color: var(--text);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  word-break: break-word;
  user-select: text;
}
.peek-fields {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  gap: 5px 12px;
  margin: 12px 0 0;
  padding-top: 10px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.06);
  font-size: 10px;
  line-height: 1.55;
}
.peek-fields dt {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  padding-top: 1px;
  white-space: nowrap;
}
.peek-fields dd {
  margin: 0;
  color: var(--muted);
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  word-break: break-all;
  user-select: text;
}
.peek-foot {
  flex: none;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 4px 12px;
  padding: 8px 15px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.045);
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.peek-foot .tail {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  flex-wrap: wrap;
}
@keyframes pop {
  from {
    opacity: 0;
    transform: translateY(-7px) scale(0.987);
  }
}
.pal-input {
  height: 57px;
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 0 17px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.06);
}
.pal-input .ic {
  width: 17px;
  height: 17px;
  color: var(--faint);
  flex: none;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.7;
  stroke-linecap: round;
}
.pal-input input {
  flex: 1;
  min-width: 0;
  font-size: 15px;
  letter-spacing: 0.01em;
  outline: none;
  background: none;
  border: none;
  color: var(--text);
}
.pal-input input::placeholder {
  color: var(--faint);
}
.px {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.28);
  background: rgb(var(--lime-rgb) / 0.07);
  padding: 3px 7px;
  border-radius: 5px;
  white-space: nowrap;
}
.px.searching {
  color: var(--faint);
  border-color: var(--line);
  background: rgb(var(--tint-rgb) / 0.03);
}
kbd {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  background: rgb(var(--tint-rgb) / 0.03);
  padding: 2px 6px;
  border-radius: 4px;
}
.modes {
  display: flex;
  flex-wrap: wrap;
  gap: 3px;
  padding: 9px 15px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.045);
}
.mode {
  font-size: 10px;
  color: var(--faint);
  padding: 4px 8px;
  border-radius: 5px;
  transition: 130ms;
  white-space: nowrap;
}
.mode:hover {
  color: var(--muted);
}
.mode.on {
  background: rgb(var(--lime-rgb) / 0.09);
  color: var(--accent-fg);
}
.hintline {
  display: flex;
  gap: 14px;
  margin: 0;
  padding: 7px 17px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.03);
  font-size: 9px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
}
.hintline code {
  font-family: var(--mono);
  color: var(--muted);
  background: rgb(var(--tint-rgb) / 0.05);
  padding: 0 4px;
  border-radius: 3px;
}
.tail {
  margin-left: auto;
  opacity: 0.7;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.body {
  max-height: 58vh;
  overflow: auto;
  padding: 5px 8px 8px;
}
.row {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  padding: 8px 10px;
  border-radius: 7px;
  text-align: left;
  transition: 100ms;
}
.row:hover {
  background: rgb(var(--tint-rgb) / 0.055);
}
.row.sel {
  background: rgb(var(--tint-rgb) / 0.075);
  box-shadow: inset 2px 0 0 var(--accent-line);
}
.row .ico {
  width: 29px;
  height: 29px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  background: rgb(var(--tint-rgb) / 0.045);
  color: var(--muted);
  flex: none;
  font-family: var(--mono);
  font-size: 11px;
  overflow: hidden;
}
.row .ico img {
  width: 21px;
  height: 21px;
  object-fit: contain;
}
.row .ico.app,
.row .ico.ai {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.07);
}
.row .ico.note {
  color: var(--cyan-fg);
}
.row .ico.clip {
  color: var(--violet-fg);
}
.row .ico.event {
  color: var(--amber-fg);
}
.row .ico.memory {
  color: var(--cyan-fg);
  background: rgb(var(--cyan-rgb) / 0.08);
}
.row .ico.todo {
  color: var(--accent-fg);
}
.row .ico.cmd {
  color: var(--muted);
}
.row .txt {
  min-width: 0;
  flex: 1;
}
.row b {
  display: block;
  font-size: 12.5px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.row .sub {
  display: block;
  margin-top: 2px;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.row .sub .when {
  font-style: normal;
  opacity: 0.85;
}
.row mark {
  background: rgb(var(--lime-rgb) / 0.22);
  color: var(--text);
  border-radius: 2px;
  padding: 0 1px;
}
.row .sub mark {
  background: rgb(var(--lime-rgb) / 0.16);
  color: var(--text);
}
.row.sel mark {
  background: rgb(var(--lime-rgb) / 0.34);
  color: var(--text);
}
.row .tag {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--cyan-fg);
  border: 1px solid rgb(var(--cyan-rgb) / 0.3);
  padding: 1px 5px;
  border-radius: 4px;
  flex: none;
  white-space: nowrap;
}
.row .tag.cmd {
  color: var(--cyan-fg);
  border-color: rgb(var(--cyan-rgb) / 0.3);
}
.row .tag.todo {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.32);
}
.row .tag.note {
  color: var(--cyan-fg);
  border-color: rgb(var(--cyan-rgb) / 0.3);
}
.row .tag.clip {
  color: var(--violet-fg);
  border-color: rgb(var(--violet-rgb) / 0.32);
}
.row .tag.event {
  color: var(--amber-fg);
  border-color: rgb(var(--amber-rgb) / 0.32);
}
.row .tag.memory {
  color: var(--cyan-fg);
  border-color: rgb(var(--cyan-rgb) / 0.3);
}
.row .tag.app {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.32);
}
.row kbd {
  opacity: 0;
  flex: none;
}
.row.sel kbd,
.row:hover kbd {
  opacity: 1;
}
.empty {
  padding: 34px 10px;
  margin: 0;
  text-align: center;
  font-size: 11px;
  color: var(--faint);
}
.foot {
  display: flex;
  align-items: center;
  gap: 13px;
  padding: 8px 15px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.045);
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.foot span {
  display: flex;
  align-items: center;
  gap: 4px;
}
/* v0.48：最近搜索分组标题、最近 / 加载更多两种行、预览键帽。 */
.sect {
  display: flex;
  align-items: center;
  gap: 8px;
  margin: 0;
  padding: 8px 10px 4px;
  font-family: var(--mono);
  font-size: 8px;
  letter-spacing: 0.04em;
  color: var(--faint);
  text-transform: uppercase;
}
.sect span {
  margin-left: auto;
  font-family: inherit;
  opacity: 0.75;
  letter-spacing: 0;
  text-transform: none;
}
.row.recent .ico {
  color: var(--cyan-fg);
}
.row.more .ico {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.07);
}
.row.more {
  margin-top: 4px;
  border-top: 1px dashed rgb(var(--tint-rgb) / 0.06);
  border-radius: 0 0 7px 7px;
}
.row.more b {
  color: var(--accent-fg);
  font-weight: 500;
}
.row .tag.recent {
  color: var(--faint);
  border-color: var(--line);
}
.row kbd.pk {
  opacity: 0;
  color: var(--faint);
}
.row.sel kbd.pk,
.row:hover kbd.pk {
  opacity: 0.85;
}
.row kbd.pk.on {
  opacity: 1;
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.32);
  background: rgb(var(--lime-rgb) / 0.07);
}
.row.sel kbd.pk.on {
  opacity: 1;
}
.row.sel > kbd:last-child,
.row:hover > kbd:last-child {
  color: var(--muted);
}
@media (max-width: 980px) {
  .pal-wrap {
    flex-direction: column;
    align-items: stretch;
  }
  .pal,
  .pal.narrow,
  .peek {
    flex: none;
    width: 100%;
    max-width: 100%;
    min-width: 0;
  }
  .peek {
    max-height: 34vh;
  }
}
</style>
