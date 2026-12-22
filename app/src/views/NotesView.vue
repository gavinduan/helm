<script setup lang="ts">
// 笔记视图（v0.49 速记增强 + v0.51 最近删除 + v0.54 嵌套文件夹 + v0.57 列表分页）：文件夹 / 标签 / 置顶 / 自动保存。
//
// 列表分页（v0.57）：范围（全部 / 未归档 / 文件夹）、标签、搜索词都交给后端 notes_page 在 SQL 里
// 一起筛选并分页（每页 50 条），响应带命中总数 total；左栏「全部速记 / 未归档」两个计数走
// notes_counts，不再受分页影响。列表底部有「加载更多」时按 offset 续接下一页（按 id 去重）。
// 每次保存 / 整理 / 恢复后 refreshList 重新取前 N 条（N = 已加载条数，最多 500），保证列表
// 与刚才的操作一致；改筛选条件或搜索词则从第一页重取。
//
// 嵌套文件夹（v0.54）：左栏按 parent_id 画成可折叠的树（同一父级内按 sort, id 排序；最多 5 层，
// 与 notes.rs 的 MAX_FOLDER_DEPTH 一致）。折叠状态存 setting 键 notes.folders.collapsed；
// 「⋯」菜单里可新建子文件夹、改名、移动到别的父级（folder_move，排除自己与子孙）或删除。
//
// 自动保存：标题或正文改动后 700ms 落盘（note_create / note_update），
// 失焦（窗口失焦、切换速记、新建、离开视图）立刻落盘；保存途中又敲的字会在
// 这一趟结束后自动补一趟。整理类操作（置顶 / 移动 / 贴标签）立即生效、不等自动保存。
//
// 最近删除（v0.51）：左侧「最近删除」切到回收视图——只读展示软删的速记（标题 / 正文 /
// 删除前的文件夹与标签 / 删除时刻），可单条「恢复」（回到原文件夹与标签）或「彻底删除」
// （两次确认），也可「清空」（两次确认）。整理与删除在回收视图里不生效。
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from "vue";
import {
  NOTE_TAG_COLORS,
  ago,
  invoke,
  type Note,
  type NoteCounts,
  type NoteFolder,
  type NotePage,
  type NoteTag,
  type NoteTagCount,
  type NoteTrash,
} from "../lib/ipc";
import { markEscClaimed, pendingNote } from "../lib/bus";
import { parseLinks, resolveLinks, type LinkRef, type ResolvedLink } from "../lib/noteLinks";
import {
  COLLAPSED_KEY,
  MAX_FOLDER_DEPTH,
  allRows,
  buildRows,
  expandAncestors,
  moveTargets,
  parseCollapsed,
  pathLabel,
  pruneCollapsed,
  serializeCollapsed,
  subtreeIds,
  toggleCollapsed,
} from "../lib/folderTree";

const AUTOSAVE_MS = 700;

type Scope = "all" | "unfiled" | number;
type ViewState = "notes" | "trash";
type SaveState = "idle" | "pending" | "saving" | "saved" | "error";
type SaveReason = "auto" | "manual" | "blur" | "switch";

const PAGE_SIZE = 50; // 每页条数（v0.57）
const pageNotes = ref<Note[]>([]); // 当前已加载的速记（后端已按范围 / 标签 / 搜索词筛选、排序；可能是多页）
const noteTotal = ref(0); // 当前筛选条件下的命中总数（后端 total，不受已加载条数影响）
const counts = ref<NoteCounts>({ all: 0, unfiled: 0 }); // 左栏两个准确计数（不受分页 / 筛选影响）
const moreBusy = ref(false); // 「加载更多」请求进行中
let listSeq = 0; // 列表请求代号：筛选 / 搜索 / 刷新换了内容后，旧的「加载更多」结果丢弃
const folders = ref<NoteFolder[]>([]);
const tags = ref<NoteTagCount[]>([]);
const view = ref<ViewState>("notes"); // v0.51："trash" = 正在看最近删除
const trashList = ref<NoteTrash[]>([]); // 最近删除（≤200，最近删的在前）
const trashSel = ref<NoteTrash | null>(null); // 回收视图里选中的那条（只读）
const trashBusy = ref(false); // 恢复 / 彻底删除 / 清空请求进行中，防连点
const purgeAsk = ref<number | null>(null); // 单条彻底删除的第二次确认（armed 的那条 id）
const purgeAllAsk = ref(false); // 清空的第二次确认
let purgeTimer = 0;
let purgeAllTimer = 0;
const rawSearch = ref(""); // 搜索框里已生效（防抖后）的词；空 = 不在搜索
const cur = ref<Note | null>(null);
const draftTitle = ref("");
const draftBody = ref("");
const query = ref("");
const busy = ref(false);
const toast = ref("");
const saveState = ref<SaveState>("idle");
const savedAt = ref(0);
const lastSaveAuto = ref(false);
let toastTimer = 0;
let backTimer = 0;

// ---- 范围与筛选
const scope = ref<Scope>("all");
const tagFilter = ref<number | null>(null);
const searching = computed(() => rawSearch.value.length > 0);
// v0.57：后端已按范围 / 标签 / 搜索词筛选并排好序，这里直接是已加载的那几页。
const list = computed<Note[]>(() => pageNotes.value);
const unfiledCount = computed(() => counts.value.unfiled);
const hasMore = computed(() => list.value.length < noteTotal.value);
/** 当前筛选条件（传给 notes_page / 用于判断「加载更多」该用哪一页）。 */
function pageArgs(limit: number, offset: number): Record<string, unknown> {
  const a: Record<string, unknown> = { limit, offset };
  if (scope.value === "unfiled") a.unfiled = true;
  else if (typeof scope.value === "number") a.folder_id = scope.value;
  if (tagFilter.value != null) a.tag_id = tagFilter.value;
  if (rawSearch.value) a.q = rawSearch.value;
  return a;
}
const tagFilterTag = computed(() => tags.value.find((t) => t.id === tagFilter.value) ?? null);
const scopeLabel = computed(() => {
  if (scope.value === "all") return "全部速记";
  if (scope.value === "unfiled") return "未归档";
  // v0.54：选中嵌套文件夹时显示从顶层到它的路径（工作 › 项目 › 周报）。
  return pathLabel(folders.value, scope.value) || "文件夹";
});

// ---- 嵌套文件夹树（v0.54）
// 左栏显示的是 buildRows(folders, collapsed)：折叠的文件夹不展开孩子，但自己仍然显示；
// 同一个父级里按 (sort, id) 升序。配套的 folderOptions 给编辑器里的文件夹下拉用（全路径）。
const collapsed = ref<number[]>([]);
const visibleRows = computed(() => buildRows(folders.value, collapsed.value));
const folderOptions = computed(() => allRows(folders.value).map((r) => ({ id: r.folder.id, label: pathLabel(folders.value, r.folder.id) })));

// ---- 当前速记上的整理操作：新草稿先记在 pending，首次落库后立刻补上
const pendingFolder = ref<number | null>(null);
const pendingTags = ref<NoteTag[]>([]);
const pendingPin = ref(false);
const currentTags = computed<NoteTag[]>(() => (cur.value ? cur.value.tags ?? [] : pendingTags.value));
const currentFolder = computed<number | null>(() => (cur.value ? cur.value.folder_id ?? null : pendingFolder.value));
const isPinned = computed(() => (cur.value ? cur.value.pinned : pendingPin.value));

// ---- 双链（v0.65）：正文里写 [[标题]] 就连到另一条速记（按标题不区分大小写；被链到的速记自动出现反向链接）
// 草稿从未保存过（没有 cur）或正文读不到时不解析；解析以「草稿」为准，不用库里旧快照
// 库里所有未删速记的 id + 标题（最多 2000 条）：双链按标题解析时用来判「有没有 / 是否同名多条」。
const titlePool = ref<{ id: number; title: string }[]>([]);
const linkRefs = computed<ResolvedLink[]>(() => resolveLinks(parseLinks(draftBody.value), titlePool.value));
const linkTagState = ref<Record<string, boolean>>({}); // 正文里引用的每个标签是否都存在
// 反向链接：当前速记之外、正文里用 [[当前标题]] 引用它的那些速记（后端 notes_links 现查）
const backLinks = ref<{ id: number; title: string }[]>([]);
let linkRid = 0;
/** 按当前草稿里引用的标签名重查是否存在（attachTags 复用既有 tag_list）。 */
async function refreshLinkTags() {
  const rid = ++linkRid;
  const names = [...new Set(parseLinks(draftBody.value).filter((l) => l.tag).map((l) => l.label))];
  if (!names.length) {
    if (rid === linkRid) linkTagState.value = {};
    return;
  }
  try {
    const all = await invoke<NoteTagCount[]>("tag_list");
    if (rid !== linkRid) return;
    const have = new Set(all.map((t) => t.name.toLowerCase()));
    const map: Record<string, boolean> = {};
    for (const n of names) map[n] = have.has(n.toLowerCase());
    linkTagState.value = map;
  } catch {
    if (rid === linkRid) linkTagState.value = {};
  }
}
/** 正文里 [[标题]] 的提示状态：没这条速记 / 同名多条 / 标签不存在 / 正常。 */
function linkStateOf(l: ResolvedLink): "ok" | "missing" | "dup" | "tagmissing" {
  if (l.tag) {
    const known = linkTagState.value[l.label] ?? linkTagState.value[l.label.toLowerCase()];
    if (known === undefined) return "ok";
    return known ? "ok" : "tagmissing";
  }
  if (l.dup > 1) return "dup";
  return l.missing ? "missing" : "ok";
}
function linkTitleOf(l: ResolvedLink): string {
  const st = linkStateOf(l);
  if (st === "ok") return l.tag ? `标签「${l.label}」· 点击筛选` : `打开「${l.label}」`;
  if (st === "dup") return `有 ${l.dup} 条同名速记，不能确定是哪一条`;
  if (st === "tagmissing") return `还没有标签「${l.label}」`;
  return `没有叫「${l.label}」的速记`;
}
// ---- 双链补全：正文里敲 [[ 或 [[# 时，在正文下方列出可选的速记标题 / 标签，点击或 Tab 插入。
const linkSuggest = ref<{ start: number; end: number; q: string; tag: boolean } | null>(null);
interface LinkCand { key: string; label: string; kind: "note" | "tag"; id: number }
const linkCands = computed<LinkCand[]>(() => {
  const s = linkSuggest.value;
  if (!s) return [];
  const q = s.q.toLowerCase();
  if (s.tag) {
    return tags.value
      .filter((t) => !q || t.name.toLowerCase().includes(q))
      .slice(0, 8)
      .map((t) => ({ key: "t" + t.id, label: t.name, kind: "tag" as const, id: t.id }));
  }
  const seen = new Set<string>();
  const out: LinkCand[] = [];
  for (const n of titlePool.value) {
    const t = (n.title || "").trim();
    if (!t || seen.has(t)) continue;
    if (q && !t.toLowerCase().includes(q)) continue;
    seen.add(t);
    out.push({ key: "n" + n.id, label: t, kind: "note", id: n.id });
    if (out.length >= 8) break;
  }
  return out;
});
/** 正文输入后看光标是不是正处在没闭合的 [[… 里，是就更新补全查询。 */
function onBodyInput(e: Event) {
  const el = e.target as HTMLTextAreaElement;
  const pos = el.selectionStart ?? 0;
  const upto = draftBody.value.slice(0, pos);
  const open = upto.lastIndexOf("[[");
  if (open < 0) { linkSuggest.value = null; return; }
  const inner = upto.slice(open + 2);
  if (inner.includes("]]") || inner.includes("\n") || inner.length > 40) { linkSuggest.value = null; return; }
  const tag = inner.startsWith("#");
  const q = (tag ? inner.slice(1) : inner).trim();
  linkSuggest.value = { start: open, end: pos, q, tag };
}
function closeLinkSuggest() {
  linkSuggest.value = null;
}
/** 选中一条补全：把光标前没闭合的 [[… 换成完整的 [[标题]] / [[#标签]]。 */
function pickLinkCandidate(c: LinkCand) {
  const s = linkSuggest.value;
  if (!s) return;
  const insert = "[[" + (c.kind === "tag" ? "#" : "") + c.label + "]]";
  // 光标停在已有 ] ] 前面时（在未闭合的引用里补全），把旧的右括号一起吃掉，免得叠成 ]]]].
  const tail = draftBody.value.slice(s.end);
  const eat = tail.startsWith("]]") ? 2 : 0;
  draftBody.value = draftBody.value.slice(0, s.start) + insert + tail.slice(eat);
  linkSuggest.value = null;
  const pos = s.start + insert.length;
  void nextTick(() => {
    const el = document.querySelector<HTMLTextAreaElement>(".notes textarea.body");
    if (el) { el.focus(); el.setSelectionRange(pos, pos); }
  });
}

/** 重新拉标题池（双链解析 / 补全用）。 */
async function refreshLinkPool() {
  try {
    const all = await invoke<{ id: number; title: string }[]>("notes_list", { limit: 2000 });
    titlePool.value = all.map((n) => ({ id: n.id, title: n.title }));
  } catch {
    /* 标题池读不到就沿用旧的；打开链接时还会再查一次 */
  }
}
/** 正文里补全候选开着时：Enter / Tab 收下第一条（普通输入仍是换行），Esc 收起。 */
function onBodyKeydown(e: KeyboardEvent) {
  if (!linkSuggest.value) return;
  if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeLinkSuggest(); return; }
  if ((e.key === "Enter" && !e.shiftKey) || e.key === "Tab") {
    const first = linkCands.value[0];
    if (first) { e.preventDefault(); pickLinkCandidate(first); }
  }
}
/** 重新查当前速记的反向链接（后端按标题现查未删速记）。 */
async function loadBackLinks() {
  const target = cur.value;
  if (!target || view.value !== "notes") { backLinks.value = []; return; }
  try {
    const rows = await invoke<{ id: number; title: string }[]>("notes_links", { id: target.id });
    if (cur.value && cur.value.id === target.id) backLinks.value = rows;
  } catch {
    /* 查不到反向链接时保留旧值，不打扰编辑 */
  }
}
async function openLink(l: ResolvedLink) {
  if (l.tag) {
    if (linkStateOf(l) !== "ok") { say(`还没有标签「${l.label}」`); return; }
    const k = l.label.toLowerCase();
    if (cur.value && needsSave()) {
      await flush("switch");
      if (saveState.value === "error" && needsSave()) { say("刚才的改动没保存成功，先留在这一条"); return; }
    }
    let t = tags.value.find((x) => x.name.toLowerCase() === k);
    if (!t) {
      try { t = (await invoke<NoteTagCount[]>("tag_list")).find((x) => x.name.toLowerCase() === k); } catch { /* 下面统一提示 */ }
    }
    if (!t) { say(`还没有标签「${l.label}」`); return; }
    if (view.value !== "notes") leaveTrash();
    query.value = "";
    rawSearch.value = "";
    scope.value = "all";
    tagFilter.value = t.id;
    void reloadList();
    return;
  }
  if (l.dup > 1) { say(`有 ${l.dup} 条同名速记，不能确定是哪一条——把标题写得更具体些再试`); return; }
  if (l.missing || l.id == null) { say(`没有叫「${l.label}」的速记`); return; }
  const hit = list.value.find((x) => x.id === l.id);
  if (hit) {
    if (view.value !== "notes") leaveTrash();
    await select(hit);
    return;
  }
  // 不在已加载的几页里：按 id 在后端全量里找出来再打开
  try {
    const all = await invoke<Note[]>("notes_list", { limit: 2000 });
    const one = all.find((x) => x.id === l.id);
    if (!one) { say(`没有叫「${l.label}」的速记`); return; }
    await openLinkedNote(one);
  } catch (e) {
    say("打开链接失败：" + msgOf(e));
  }
}
/** 打开一条不在当前列表 / 筛选里的速记（双链跳转）。 */
async function openLinkedNote(n: Note) {
  if (inFlight) await inFlight;
  if (needsSave()) {
    await flush("switch");
    if (saveState.value === "error" && needsSave()) { say("刚才的改动没保存成功，先留在这一条"); return; }
  }
  if (view.value !== "notes") leaveTrash();
  query.value = "";
  rawSearch.value = "";
  scope.value = "all";
  tagFilter.value = null;
  const loc = await locateNote(n.id);
  ++listSeq;
  if (loc) {
    pageNotes.value = loc.loaded;
    noteTotal.value = loc.total;
    fetched = loc.loaded.length;
  }
  loadDraft(loc ? loc.note : n);
  await nextTick();
  document.querySelector(`.notes li[data-id="${n.id}"]`)?.scrollIntoView({ block: "nearest" });
}
/** 反向链接点击：打开那条来源速记。 */
function openBackLink(n: { id: number; title: string }) {
  void openLinkedNote(n as unknown as Note);
}

// ---- 自动保存的内部状态
let saveTimer = 0;
let inFlight: Promise<void> | null = null;
let trashing = false;
let autoTitle = false; // 新建时没写标题：标题用正文首行兜底，并一直跟随首行直到用户自己改标题
let lastAutoTitle = "";
let suppressEdit = false;

function msgOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function say(msg: string) {
  toast.value = msg;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toast.value = ""), 2400);
}

function deriveTitle(body: string): string {
  const line = body.trim().split(/\r?\n/)[0] ?? "";
  return Array.from(line).slice(0, 40).join("");
}

function needsSave(): boolean {
  if (trashing) return false;
  if (cur.value) return draftTitle.value !== cur.value.title || draftBody.value !== cur.value.content;
  return draftTitle.value.trim().length > 0 || draftBody.value.trim().length > 0;
}
const dirty = computed(() => needsSave());

// ---- 读取
async function loadMeta() {
  try {
    const [fs, ts] = await Promise.all([invoke<NoteFolder[]>("folder_list"), invoke<NoteTagCount[]>("tag_list")]);
    folders.value = fs;
    tags.value = ts;
    collapsed.value = pruneCollapsed(fs, collapsed.value);
    if (tagFilter.value != null && !ts.some((t) => t.id === tagFilter.value)) tagFilter.value = null;
    if (typeof scope.value === "number" && !fs.some((f) => f.id === scope.value)) scope.value = "all";
  } catch (e) {
    say("读取文件夹/标签失败：" + msgOf(e));
  }
}

// v0.57：已从后端取到的行数（offset 游标；一般等于已加载条数）。
let fetched = 0;

/** 取当前筛选下的前 n 条（每趟最多 500，跨多趟拼起来）——保存 / 整理后保持「已加载那么多条」。 */
async function fetchNotePages(n: number): Promise<NotePage> {
  const limit = Math.max(1, Math.min(500, n));
  const first = await invoke<NotePage>("notes_page", pageArgs(limit, 0));
  let items = first.items;
  const total = first.total;
  while (items.length < n && items.length < total) {
    const next = await invoke<NotePage>("notes_page", pageArgs(Math.min(500, n - items.length), items.length));
    if (!next.items.length) break;
    items = items.concat(next.items);
  }
  return { items, total, offset: 0, limit };
}

/** 按当前范围 / 标签 / 搜索词重取第一页（筛选条件变化、搜索词生效时调用）。 */
async function reloadList(what = "读取速记失败"): Promise<void> {
  const seq = ++listSeq;
  fetched = 0;
  try {
    const page = await invoke<NotePage>("notes_page", pageArgs(PAGE_SIZE, 0));
    if (seq !== listSeq) return;
    pageNotes.value = page.items;
    noteTotal.value = page.total;
    fetched = page.items.length;
  } catch (e) {
    if (seq === listSeq) say(what + "：" + msgOf(e));
  }
}

/** 列表底部「加载更多」：按已取行数作 offset 续接下一页，按 id 去重。 */
async function loadMore(): Promise<void> {
  if (moreBusy.value || busy.value || !hasMore.value) return;
  moreBusy.value = true;
  const seq = listSeq;
  const offset = Math.max(fetched, pageNotes.value.length);
  try {
    const page = await invoke<NotePage>("notes_page", pageArgs(PAGE_SIZE, offset));
    if (seq !== listSeq) return;
    const have = new Set(pageNotes.value.map((n) => n.id));
    const fresh = page.items.filter((n) => !have.has(n.id));
    pageNotes.value = [...pageNotes.value, ...fresh];
    fetched = offset + page.items.length;
    // 理论上 offset 已在末尾时给空页：收口 total，按钮随之消失，不会空转。
    noteTotal.value = page.items.length ? page.total : Math.min(page.total, pageNotes.value.length);
  } catch (e) {
    if (seq === listSeq) say("加载更多失败：" + msgOf(e));
  } finally {
    moreBusy.value = false;
  }
}

/** 只重读左栏两个总数（不进列表、不打扰当前加载进度）。 */
async function reloadCounts(): Promise<void> {
  try {
    counts.value = await invoke<NoteCounts>("notes_counts");
  } catch {
    /* 计数读不到时保留旧值，下一次刷新再试 */
  }
}

async function load() {
  busy.value = true;
  const seq = ++listSeq;
  try {
    const [page, cnt, fs, ts, deleted] = await Promise.all([
      invoke<NotePage>("notes_page", pageArgs(PAGE_SIZE, 0)),
      invoke<NoteCounts>("notes_counts"),
      invoke<NoteFolder[]>("folder_list"),
      invoke<NoteTagCount[]>("tag_list"),
      invoke<NoteTrash[]>("notes_deleted_list", { limit: 200 }),
    ]);
    if (!collapsedLoaded.value) await loadCollapsed(fs);
    collapsed.value = pruneCollapsed(fs, collapsed.value);
    if (seq === listSeq) {
      pageNotes.value = page.items;
      noteTotal.value = page.total;
      fetched = page.items.length;
    }
    counts.value = cnt;
    folders.value = fs;
    tags.value = ts;
    trashList.value = deleted;
    if (trashSel.value) trashSel.value = deleted.find((x) => x.id === trashSel.value!.id) ?? null;
    rawSearch.value = "";
    void refreshLinkPool();
  } catch (e) {
    say("读取失败：" + msgOf(e));
  } finally {
    busy.value = false;
  }
}

/** 保存 / 整理之后刷新列表与计数：重新取前「已加载条数」条（至少一页）；当前速记换成列表里的新对象（草稿不动）。 */
async function refreshList() {
  const seq = ++listSeq;
  try {
    const n = Math.max(PAGE_SIZE, pageNotes.value.length);
    let [page, cnt, fs, ts, deleted] = await Promise.all([
      fetchNotePages(n),
      invoke<NoteCounts>("notes_counts"),
      invoke<NoteFolder[]>("folder_list"),
      invoke<NoteTagCount[]>("tag_list"),
      invoke<NoteTrash[]>("notes_deleted_list", { limit: 200 }),
    ]);
    if (!collapsedLoaded.value) await loadCollapsed(fs);
    folders.value = fs;
    collapsed.value = pruneCollapsed(fs, collapsed.value);
    tags.value = ts;
    trashList.value = deleted;
    if (trashSel.value) trashSel.value = deleted.find((x) => x.id === trashSel.value!.id) ?? null;
    // 标签被删掉后筛选自动放开：按放开后的条件重取，免得停在空列表。
    if (tagFilter.value != null && !ts.some((t) => t.id === tagFilter.value)) {
      tagFilter.value = null;
      page = await fetchNotePages(n);
    }
    if (seq !== listSeq) return; // 期间筛选 / 搜索变了：那次重载负责列表
    pageNotes.value = page.items;
    noteTotal.value = page.total;
    fetched = page.items.length;
    counts.value = cnt;
    if (cur.value) {
      const fresh = page.items.find((n2) => n2.id === cur.value!.id);
      if (fresh) cur.value = fresh;
    }
    void refreshLinkPool();
    void refreshLinkTags();
    void loadBackLinks();
  } catch (e) {
    say("刷新列表失败：" + msgOf(e));
  }
}

// ---- 选中 / 新建
function loadDraft(n: Note) {
  suppressEdit = true;
  cur.value = n;
  draftTitle.value = n.title;
  draftBody.value = n.content;
  suppressEdit = false;
  saveState.value = "idle";
  autoTitle = false;
  lastAutoTitle = "";
  tagInput.value = "";
  tagOpen.value = false;
  linkSuggest.value = null;
  backLinks.value = [];
  void loadBackLinks();
  void refreshLinkTags();
}

async function select(n: Note) {
  if (view.value !== "notes") leaveTrash();
  if (inFlight) await inFlight;
  if (needsSave()) {
    await flush("switch");
    if (saveState.value === "error" && needsSave()) {
      say("刚才的改动没保存成功，先留在这一条");
      return;
    }
  }
  loadDraft(n);
}

async function startNew() {
  if (inFlight) await inFlight;
  if (needsSave()) {
    await flush("switch");
    if (saveState.value === "error" && needsSave()) {
      say("刚才的改动没保存成功，先不新建");
      return;
    }
  }
  clearTimeout(saveTimer);
  suppressEdit = true;
  cur.value = null;
  draftTitle.value = "";
  draftBody.value = "";
  suppressEdit = false;
  saveState.value = "idle";
  autoTitle = false;
  lastAutoTitle = "";
  pendingFolder.value = typeof scope.value === "number" ? scope.value : null;
  pendingTags.value = [];
  pendingPin.value = false;
  tagInput.value = "";
  tagOpen.value = false;
  linkSuggest.value = null;
  backLinks.value = [];
}
function blank() {
  leaveTrash();
  void startNew();
}

// ---- 自动保存
function schedule(delay = AUTOSAVE_MS) {
  clearTimeout(saveTimer);
  if (!needsSave()) {
    if (saveState.value === "pending") saveState.value = "idle";
    return;
  }
  if (saveState.value !== "saving") saveState.value = "pending";
  saveTimer = window.setTimeout(() => {
    void flush("auto");
  }, delay);
}

function onEdit() {
  if (suppressEdit || trashing || view.value === "trash") return;
  if (autoTitle && cur.value && draftTitle.value === lastAutoTitle) {
    const derived = deriveTitle(draftBody.value);
    if (derived !== draftTitle.value) {
      draftTitle.value = derived;
      lastAutoTitle = derived;
      return; // 这次赋值会再触发一次 watch，由那次去排保存
    }
  } else if (cur.value && draftTitle.value !== cur.value.title) {
    autoTitle = false; // 用户自己改了标题：不再跟随首行
  } else if (!cur.value && draftTitle.value.trim()) {
    autoTitle = false;
  }
  if (saveState.value !== "saving") saveState.value = "pending";
  schedule();
}

async function saveOnce(reason: SaveReason) {
  saveState.value = "saving";
  const target = cur.value;
  const title = draftTitle.value;
  const body = draftBody.value;
  const explicitTitle = title.trim();
  const run = (async () => {
    try {
      if (target) {
        await invoke("note_update", { id: target.id, title, content: body });
        const ts = Date.now();
        target.title = title;
        target.content = body;
        target.updated_at = ts;
        if (autoTitle) lastAutoTitle = title;
        savedAt.value = ts;
      } else {
        const n = await invoke<Note>("note_create", { title: explicitTitle, content: body });
        if (explicitTitle === "") {
          // 没写标题：后端用正文首行兜底，把兜底结果回填标题框，并继续跟随首行。
          autoTitle = true;
          lastAutoTitle = n.title;
          draftTitle.value = n.title;
          lastAutoTitle = n.title;
        }
        cur.value = n;
        savedAt.value = n.updated_at;
        await applyPendingMeta(n.id);
      }
      await refreshList();
      await refreshLinkPool();
      void loadBackLinks();
      lastSaveAuto.value = reason === "auto";
      saveState.value = "saved";
    } catch (e) {
      saveState.value = "error";
      say("保存失败：" + msgOf(e));
    } finally {
      inFlight = null;
    }
  })();
  inFlight = run;
  await run;
}

/** 把改动落盘；保存途中又敲的字会在这一趟结束后自动补一趟。 */
async function flush(reason: SaveReason = "auto"): Promise<void> {
  clearTimeout(saveTimer);
  saveTimer = 0;
  if (trashing) return;
  for (let guard = 0; guard < 4; guard++) {
    while (inFlight) await inFlight;
    if (!needsSave()) {
      if (saveState.value === "pending") saveState.value = "idle";
      return;
    }
    await saveOnce(reason);
    if (saveState.value === "error") return;
    if (!needsSave()) return;
  }
}

async function save() {
  if (!needsSave()) {
    say(cur.value ? "已保存" : "空笔记不保存");
    return;
  }
  await flush("manual");
}

/** 新草稿在首次落库后，把此前选的置顶 / 文件夹 / 标签补到这条新速记上。 */
async function applyPendingMeta(id: number) {
  if (pendingPin.value) {
    try {
      await invoke("note_pin", { id, pinned: true });
    } catch (e) {
      say("置顶失败：" + msgOf(e));
    }
    pendingPin.value = false;
  }
  if (pendingFolder.value != null) {
    const fid = pendingFolder.value;
    try {
      await invoke("note_move", { id, folder_id: fid });
    } catch (e) {
      say("移动到文件夹失败：" + msgOf(e));
    }
    pendingFolder.value = null;
  }
  if (pendingTags.value.length) {
    const ids = pendingTags.value.map((t) => t.id);
    try {
      await invoke("note_tags_set", { id, tag_ids: ids });
    } catch (e) {
      say("贴标签失败：" + msgOf(e));
    }
    pendingTags.value = [];
  }
}

async function trash() {
  if (!cur.value) return;
  const id = cur.value.id;
  trashing = true;
  clearTimeout(saveTimer);
  try {
    while (inFlight) await inFlight;
    await invoke("note_trash", { id });
    say("已移入最近删除（软删除）");
    trashing = false;
    suppressEdit = true;
    cur.value = null;
    draftTitle.value = "";
    draftBody.value = "";
    suppressEdit = false;
    saveState.value = "idle";
    autoTitle = false;
    lastAutoTitle = "";
    pendingFolder.value = null;
    pendingTags.value = [];
    pendingPin.value = false;
    await refreshList();
    await loadTrash();
  } catch (e) {
    trashing = false;
    say("删除失败：" + msgOf(e));
  }
}

// ---- 最近删除（v0.51）
function clearTrashAsk() {
  clearTimeout(purgeTimer);
  clearTimeout(purgeAllTimer);
  purgeAsk.value = null;
  purgeAllAsk.value = false;
}

function trashFolderName(n: NoteTrash): string {
  if (n.folder_id == null) return "未归档";
  // v0.54：嵌套文件夹显示从顶层到它的完整路径。
  return pathLabel(folders.value, n.folder_id) || "文件夹已删除（恢复后回未归档）";
}

/** 读最近删除列表；尽量保持当前选中的那条（它可能已被恢复 / 彻底删除）。 */
async function loadTrash(): Promise<void> {
  try {
    const list = await invoke<NoteTrash[]>("notes_deleted_list", { limit: 200 });
    trashList.value = list;
    if (trashSel.value) {
      const id = trashSel.value.id;
      trashSel.value = list.find((x) => x.id === id) ?? null;
    }
    if (!trashSel.value && list.length) trashSel.value = list[0];
  } catch (e) {
    say("读取最近删除失败：" + msgOf(e));
  }
}

/** 离开最近删除视图（点侧栏其它范围 / 新建 / 全局搜索定位时）。 */
function leaveTrash() {
  if (view.value !== "trash") return;
  view.value = "notes";
  trashSel.value = null;
  clearTrashAsk();
  // v0.57：进回收站时清过搜索词与旧请求；回到速记列表时按当前范围 / 标签重取第一页，
  // 免得不带搜索词的列表还停在上一次搜索的命中上（调用方随后若改范围 / 标签会再重取一次）。
  void reloadList();
}

async function openTrash() {
  if (view.value === "trash") return;
  closeTagMenu();
  if (inFlight) await inFlight;
  if (needsSave()) {
    await flush("switch");
    if (saveState.value === "error" && needsSave()) {
      say("刚才的改动没保存成功，先留在这一条");
      return;
    }
  }
  clearTimeout(saveTimer);
  clearTrashAsk();
  tagOpen.value = false;
  closeMenu();
  view.value = "trash";
  query.value = "";
  rawSearch.value = "";
  listSeq++; // 让还在路上的「加载更多」作废（回收列表有自己的 trashBusy）
  trashSel.value = null;
  await loadTrash();
}

function selectTrash(n: NoteTrash) {
  trashSel.value = n;
  clearTrashAsk();
}

async function restoreTrash(n: NoteTrash) {
  if (trashBusy.value) return;
  trashBusy.value = true;
  clearTrashAsk();
  const title = titleOf(n);
  try {
    await invoke<Note>("note_restore", { id: n.id });
    say("已恢复「" + title + "」");
    await loadTrash();
    await refreshList();
  } catch (e) {
    say("恢复失败：" + msgOf(e));
    await loadTrash();
  } finally {
    trashBusy.value = false;
  }
}

/** 彻底删除要两次点击确认（4 秒内不确认自动复位）；第二次直接执行。 */
async function askPurge(n: NoteTrash) {
  if (trashBusy.value) return;
  if (purgeAsk.value !== n.id) {
    purgeAsk.value = n.id;
    clearTimeout(purgeTimer);
    purgeTimer = window.setTimeout(() => {
      if (purgeAsk.value === n.id) purgeAsk.value = null;
    }, 4000);
    return;
  }
  clearTimeout(purgeTimer);
  purgeAsk.value = null;
  trashBusy.value = true;
  const title = titleOf(n);
  try {
    await invoke("note_purge", { id: n.id });
    say("已彻底删除「" + title + "」，不可恢复");
    await loadTrash();
    await refreshList();
  } catch (e) {
    say("彻底删除失败：" + msgOf(e));
    await loadTrash();
  } finally {
    trashBusy.value = false;
  }
}

/** 清空同样两次点击确认（4 秒内不确认自动复位）；第二次直接执行。 */
async function askPurgeAll() {
  if (trashBusy.value || !trashList.value.length) return;
  if (!purgeAllAsk.value) {
    purgeAllAsk.value = true;
    clearTimeout(purgeAllTimer);
    purgeAllTimer = window.setTimeout(() => {
      purgeAllAsk.value = false;
    }, 4000);
    return;
  }
  clearTimeout(purgeAllTimer);
  purgeAllAsk.value = false;
  trashBusy.value = true;
  try {
    const n = await invoke<number>("note_purge_all");
    say(n > 0 ? "已清空最近删除（" + n + " 条）" : "最近删除已经是空的");
    await loadTrash();
    await refreshList();
  } catch (e) {
    say("清空失败：" + msgOf(e));
    await loadTrash();
  } finally {
    trashBusy.value = false;
  }
}

const stateText = computed(() => {
  if (saveState.value === "saving") return "正在保存…";
  if (saveState.value === "pending") return "正在输入，稍后自动保存…";
  if (saveState.value === "error") return "保存失败 · Ctrl+S 重试";
  if (saveState.value === "saved") return (lastSaveAuto.value ? "已自动保存" : "已保存") + " · " + ago(savedAt.value);
  return cur.value ? "已保存 · " + ago(cur.value.updated_at) : "新笔记";
});

// ---- 全局搜索点进来
onMounted(async () => {
  await load();
  if (await revealPending()) return;
  if (list.value.length) await select(list.value[0]);
});

/** v0.57：在「全部速记」里按后端顺序逐页找某条（不再受 200 / 2000 条限制）。
 *  返回目标 + 从第一页起到目标所在位置（至少一页）的那段列表 + 后端总数，供跳转后继续「加载更多」。 */
async function locateNote(id: number): Promise<{ note: Note; loaded: Note[]; total: number } | null> {
  const STEP = 500;
  let acc: Note[] = [];
  let total = 0;
  for (;;) {
    const page = await invoke<NotePage>("notes_page", { limit: STEP, offset: acc.length });
    total = page.total;
    acc = acc.concat(page.items);
    const idx = acc.findIndex((x) => x.id === id);
    if (idx >= 0) {
      const cut = Math.min(total, Math.max(PAGE_SIZE, idx + 1));
      return { note: acc[idx], loaded: acc.slice(0, cut), total };
    }
    if (!page.items.length || acc.length >= total) return null;
  }
}

async function revealPending(): Promise<boolean> {
  const id = pendingNote.value;
  if (id == null) return false;
  pendingNote.value = null;
  const fromTrash = view.value === "trash";
  leaveTrash();
  if (fromTrash) await reloadList(); // 等回收站回来那次重取落定，再判断目标在不在当前页
  // v0.57：从别处跳来的目标可能不在第一页、或被范围 / 标签 / 搜索藏着。
  // 有搜索词先把搜索清掉重载；还找不到就放宽到「全部」+ 不限标签，用全量列表兜底，
  // 并把包含目标的那一段直接装进已加载列表（至少一页），保证选中项可见、可继续「加载更多」。
  if (query.value) {
    clearTimeout(searchTimer);
    query.value = "";
    rawSearch.value = "";
    await load();
  }
  let n: Note | undefined = list.value.find((x) => x.id === id);
  if (!n) {
    try {
      const hit = await locateNote(id);
      if (hit) {
        n = hit.note;
        if (query.value) {
          clearTimeout(searchTimer);
          query.value = "";
        }
        rawSearch.value = "";
        scope.value = "all";
        tagFilter.value = null;
        ++listSeq; // 让还在路上的旧列表请求作废
        pageNotes.value = hit.loaded;
        noteTotal.value = hit.total;
        fetched = hit.loaded.length;
      }
    } catch {
      /* 已删除或读取失败就不跳，保持当前列表 */
    }
  }
  if (!n) return false;
  // v0.54：目标速记所在文件夹被折叠时先展开它的祖先链，保证它在左栏也可见。
  if (n.folder_id != null) revealFolders(n.folder_id);
  await select(n);
  await nextTick();
  document.querySelector(".notes li[data-id=\"" + id + "\"]")?.scrollIntoView({ block: "nearest" });
  return true;
}

watch(pendingNote, (v) => {
  if (v != null) void revealPending();
});

// ---- 范围 / 搜索
function pickScope(s: "all" | "unfiled") {
  leaveTrash();
  tagMenuFor.value = null;
  scope.value = s;
  void reloadList(); // v0.57：筛选交给后端，点范围总是从第一页重取（也顺便把回收站期间清掉的旧搜索结果显示正确）
}
async function pickFolder(id: number) {
  leaveTrash();
  tagMenuFor.value = null;
  scope.value = scope.value === id ? "all" : id;
  void reloadList();
}

function toggleTag(t: NoteTagCount) {
  leaveTrash();
  tagMenuFor.value = null;
  tagFilter.value = tagFilter.value === t.id ? null : t.id;
  void reloadList(); // v0.57：标签筛选也在后端做，切换后从第一页重取
}

// 搜索：输入后 180ms 触发（v0.57 起交给 notes_page 的 q：字面子串、多词 AND、与范围 / 标签叠加并可翻页）。
// 旧的 notes_search 命令仍在（其他入口用），这里不再走它——它的 50 条截断不参与列表。
let searchTimer = 0;
watch(query, (q) => {
  clearTimeout(searchTimer);
  if (view.value === "trash") return; // 回收视图不搜索；切回速记时再按当前词查
  if (!q.trim()) {
    rawSearch.value = "";
    void load(); // 清空搜索词：回到未经搜索的第一页并按当前范围 / 标签重取
    return;
  }
  searchTimer = window.setTimeout(async () => {
    const kw = q.trim();
    if (query.value.trim() !== kw) return; // 还在输入：等下一次防抖
    rawSearch.value = kw;
    await reloadList("搜索失败");
  }, 180);
});

// ---- 整理：置顶 / 文件夹 / 标签
async function togglePin() {
  if (!cur.value) {
    pendingPin.value = !pendingPin.value;
    return;
  }
  const id = cur.value.id;
  const want = !cur.value.pinned;
  try {
    await invoke("note_pin", { id, pinned: want });
    cur.value.pinned = want;
    say(want ? "已置顶" : "已取消置顶");
    await refreshList();
  } catch (e) {
    say("置顶失败：" + msgOf(e));
  }
}

async function setFolder(fid: number | null) {
  if (!cur.value) {
    pendingFolder.value = fid;
    return;
  }
  try {
    await invoke("note_move", { id: cur.value.id, folder_id: fid });
    cur.value.folder_id = fid;
    await refreshList();
  } catch (e) {
    say("移动失败：" + msgOf(e));
  }
}

function onFolderChange(e: Event) {
  const v = (e.target as HTMLSelectElement).value;
  void setFolder(v === "" ? null : Number(v));
}

async function removeTag(t: NoteTag) {
  if (!cur.value) {
    pendingTags.value = pendingTags.value.filter((x) => x.id !== t.id);
    return;
  }
  const ids = (cur.value.tags ?? []).filter((x) => x.id !== t.id).map((x) => x.id);
  try {
    const got = await invoke<NoteTag[]>("note_tags_set", { id: cur.value.id, tag_ids: ids });
    cur.value.tags = got;
    await refreshList();
  } catch (e) {
    say("移除标签失败：" + msgOf(e));
  }
}

const tagInput = ref("");
const tagOpen = ref(false);
const tagEl = ref<HTMLInputElement | null>(null);
let tagBlurTimer = 0;

const availableTags = computed(() => {
  const have = new Set(currentTags.value.map((t) => t.id));
  const kw = tagInput.value.trim().toLowerCase();
  return tags.value.filter((t) => !have.has(t.id) && (!kw || t.name.toLowerCase().includes(kw))).slice(0, 8);
});
const canCreateTag = computed(() => {
  const kw = tagInput.value.trim();
  return kw.length > 0 && !tags.value.some((t) => t.name.toLowerCase() === kw.toLowerCase());
});

function closeTagInput() {
  tagInput.value = "";
  tagOpen.value = false;
}
function onTagBlur() {
  clearTimeout(tagBlurTimer);
  tagBlurTimer = window.setTimeout(() => {
    tagOpen.value = false;
  }, 130);
}

async function attachTag(tag: NoteTag) {
  if (currentTags.value.some((t) => t.id === tag.id)) {
    say("已经贴了「" + tag.name + "」");
    tagInput.value = "";
    return;
  }
  if (cur.value) {
    const ids = [...(cur.value.tags ?? []).map((t) => t.id), tag.id];
    try {
      const got = await invoke<NoteTag[]>("note_tags_set", { id: cur.value.id, tag_ids: ids });
      cur.value.tags = got;
      tagInput.value = "";
      tagOpen.value = false;
      await refreshList();
    } catch (e) {
      say("贴标签失败：" + msgOf(e));
    }
  } else {
    pendingTags.value = [...pendingTags.value, { id: tag.id, name: tag.name, color: tag.color }];
    tagInput.value = "";
    tagOpen.value = false;
  }
}

function pickTag(t: NoteTagCount) {
  void attachTag(t);
}

async function commitTagInput() {
  const name = tagInput.value.trim();
  if (!name) {
    tagOpen.value = false;
    return;
  }
  const existing = tags.value.find((t) => t.name.toLowerCase() === name.toLowerCase());
  if (existing) {
    await attachTag(existing);
    return;
  }
  try {
    const color = NOTE_TAG_COLORS[tags.value.length % NOTE_TAG_COLORS.length];
    const t = await invoke<NoteTagCount>("tag_create", { name, color });
    await loadMeta();
    tagInput.value = "";
    tagOpen.value = false;
    await attachTag(t);
  } catch (e) {
    say("新建标签失败：" + msgOf(e));
  }
}

// ---- 文件夹管理（新建 / 重命名 / 删除）
const creatingFolder = ref(false);
const newFolderName = ref("");
const newFolderEl = ref<HTMLInputElement | null>(null);
const menuFor = ref<number | null>(null);
const renameDraft = ref("");
const delFolderAsk = ref<number | null>(null);
let delFolderTimer = 0;

// v0.54：嵌套文件夹的状态
// - collapsed / collapsedLoaded：折叠的文件夹 id，持久化在 setting 键 notes.folders.collapsed；
// - createParent：新建表单挂在哪个父级下（null = 顶层）；
// - newSubFor：在某个文件夹的「⋯」菜单里展开的「新建子文件夹」表单（对应新子文件夹的父级 id）；
// - folderBusy：folder_move / 新建子文件夹请求进行中，防连点。
const collapsedLoaded = { value: false } as { value: boolean };
const createParent = ref<number | null>(null);
const newSubFor = ref<number | null>(null);
const newSubName = ref("");
const newSubEls = ref<HTMLInputElement[] | null>(null);
const folderBusy = ref(false);

async function loadCollapsed(fs: NoteFolder[]) {
  collapsedLoaded.value = true;
  try {
    const raw = await invoke<string | null>("setting_get", { key: COLLAPSED_KEY });
    collapsed.value = pruneCollapsed(fs, parseCollapsed(raw));
  } catch {
    collapsed.value = [];
  }
}
function saveCollapsed() {
  void invoke("setting_set", { key: COLLAPSED_KEY, value: serializeCollapsed(collapsed.value) }).catch(() => {});
}
function toggleCollapse(f: NoteFolder) {
  collapsed.value = toggleCollapsed(collapsed.value, f.id);
  saveCollapsed();
}
function isCollapsed(id: number): boolean {
  return collapsed.value.includes(id);
}
/** 把某文件夹的祖先从折叠集合里去掉（并持久化）：让该文件夹（或其新孩子）立刻可见。 */
function revealFolders(id: number) {
  const next = expandAncestors(folders.value, id, collapsed.value);
  if (next.length !== collapsed.value.length) {
    collapsed.value = next;
    saveCollapsed();
  }
}
/** 「⋯」菜单里删除确认提示：子文件夹数与速记数。 */
function deleteWarn(f: NoteFolder): string {
  const kids = folders.value.filter((x) => x.parent_id === f.id).length;
  const parts: string[] = [];
  if (f.count) parts.push("里面 " + f.count + " 条速记回到未归档");
  else parts.push("空文件夹");
  if (kids) parts.push(kids + " 个子文件夹提到顶层");
  return parts.join("，") + "；速记不会被删除。";
}

function openCreateFolder() {
  menuFor.value = null;
  newSubFor.value = null;
  creatingFolder.value = !creatingFolder.value;
  createParent.value = null;
  newFolderName.value = "";
  if (creatingFolder.value) nextTick(() => newFolderEl.value?.focus());
}
function cancelCreateFolder() {
  creatingFolder.value = false;
  newFolderName.value = "";
  createParent.value = null;
}
async function createFolder(parentOverride?: number | null) {
  const pid = parentOverride !== undefined ? parentOverride : createParent.value;
  const name = newFolderName.value.trim();
  if (!name) {
    say("文件夹名称不能为空");
    return;
  }
  try {
    const args: Record<string, unknown> = { name };
    if (pid != null) args.parent_id = pid;
    const f = await invoke<NoteFolder>("folder_create", args);
    await loadMeta();
    creatingFolder.value = false;
    newFolderName.value = "";
    createParent.value = null;
    if (f.parent_id != null) {
      revealFolders(f.parent_id);
      await loadMeta();
    }
    scope.value = f.id;
    tagFilter.value = null;
    void reloadList(); // v0.57：切到新文件夹并从第一页取列表
    say(pid != null ? "已新建子文件夹「" + f.name + "」" : "已新建文件夹「" + f.name + "」");
  } catch (e) {
    say("新建文件夹失败：" + msgOf(e));
  }
}

/** 「⋯」菜单里展开「新建子文件夹」的小表单。 */
function openNewSub(f: NoteFolder) {
  newSubFor.value = newSubFor.value === f.id ? null : f.id;
  newSubName.value = "";
  if (newSubFor.value !== null) nextTick(() => newSubEls.value?.[0]?.focus());
}
async function createSubFolder(f: NoteFolder) {
  const name = newSubName.value.trim();
  if (!name) {
    say("文件夹名称不能为空");
    return;
  }
  if (folderBusy.value) return;
  folderBusy.value = true;
  try {
    const got = await invoke<NoteFolder>("folder_create", { name, parent_id: f.id });
    newSubFor.value = null;
    newSubName.value = "";
    revealFolders(f.id);
    await loadMeta();
    await loadMeta();
    scope.value = got.id;
    tagFilter.value = null;
    void reloadList(); // v0.57：切到新子文件夹并从第一页取列表
    say("已在「" + f.name + "」里新建「" + got.name + "」");
  } catch (e) {
    say("新建子文件夹失败：" + msgOf(e));
  } finally {
    folderBusy.value = false;
  }
}

function toggleMenu(f: NoteFolder) {
  if (menuFor.value === f.id) {
    closeMenu();
    return;
  }
  if (tagMenuFor.value !== null) closeTagMenu();
  creatingFolder.value = false;
  newSubFor.value = null;
  menuFor.value = f.id;
  renameDraft.value = f.name;
  delFolderAsk.value = null;
  clearTimeout(delFolderTimer);
}
function closeMenu() {
  menuFor.value = null;
  delFolderAsk.value = null;
  newSubFor.value = null;
  clearTimeout(delFolderTimer);
}
async function renameFolder(f: NoteFolder) {
  const name = renameDraft.value.trim();
  if (!name) {
    say("文件夹名称不能为空");
    return;
  }
  if (name === f.name) {
    closeMenu();
    return;
  }
  try {
    await invoke("folder_rename", { id: f.id, name });
    closeMenu();
    say("已重命名为「" + name + "」");
    await loadMeta();
  } catch (e) {
    say("重命名失败：" + msgOf(e));
  }
}
/** v0.54：把文件夹 f 挪到 newParent（null = 顶层）下。成功后展开新父级的祖先链，让 f 立刻可见。 */
async function moveFolder(f: NoteFolder, newParent: string | number | null) {
  if (folderBusy.value) return;
  const pid = newParent === "" || newParent === null || newParent === undefined ? null : Number(newParent);
  if (pid === (f.parent_id ?? null)) return; // 已在该父级下，不写库
  folderBusy.value = true;
  try {
    await invoke<NoteFolder>("folder_move", { id: f.id, parent_id: pid });
    if (pid != null) revealFolders(pid);
    await loadMeta();
    if (pid != null) revealFolders(pid);
    const to = pid == null ? "顶层" : pathLabel(folders.value, pid);
    say("已把「" + f.name + "」移到 " + to);
  } catch (e) {
    say("移动文件夹失败：" + msgOf(e));
  } finally {
    folderBusy.value = false;
  }
}
async function askDeleteFolder(f: NoteFolder) {
  if (delFolderAsk.value !== f.id) {
    delFolderAsk.value = f.id;
    clearTimeout(delFolderTimer);
    delFolderTimer = window.setTimeout(() => {
      if (delFolderAsk.value === f.id) delFolderAsk.value = null;
    }, 4000);
    return;
  }
  clearTimeout(delFolderTimer);
  delFolderAsk.value = null;
  try {
    await invoke<number>("folder_delete", { id: f.id });
    say("已删除文件夹「" + f.name + "」，速记回到未归档");
    if (scope.value === f.id) scope.value = "all";
    closeMenu();
    await refreshList();
  } catch (e) {
    say("删除文件夹失败：" + msgOf(e));
  }
}

// ---- 标签库（新建 / 删除）
const addingTag = ref(false);
const newTagName = ref("");
const newTagColor = ref<string>("lime");
const newTagEl = ref<HTMLInputElement | null>(null);
const delTagAsk = ref<number | null>(null);
let delTagTimer = 0;

function openAddTag() {
  if (tagMenuFor.value !== null) closeTagMenu();
  menuFor.value = null;
  addingTag.value = !addingTag.value;
  newTagName.value = "";
  newTagColor.value = NOTE_TAG_COLORS[tags.value.length % NOTE_TAG_COLORS.length];
  if (addingTag.value) nextTick(() => newTagEl.value?.focus());
}
async function createTag() {
  const name = newTagName.value.trim();
  if (!name) {
    say("标签名称不能为空");
    return;
  }
  try {
    await invoke<NoteTagCount>("tag_create", { name, color: newTagColor.value });
    await loadMeta();
    addingTag.value = false;
    newTagName.value = "";
    say("已新建标签「" + name + "」");
  } catch (e) {
    say("新建标签失败：" + msgOf(e));
  }
}
async function askDeleteTag(t: NoteTagCount) {
  if (delTagAsk.value !== t.id) {
    delTagAsk.value = t.id;
    say("再点一次 × 删除标签「" + t.name + "」· 速记不受影响");
    clearTimeout(delTagTimer);
    delTagTimer = window.setTimeout(() => {
      if (delTagAsk.value === t.id) delTagAsk.value = null;
    }, 4000);
    return;
  }
  clearTimeout(delTagTimer);
  delTagAsk.value = null;
  try {
    const unlinked = await invoke<number>("tag_delete", { id: t.id });
    if (tagFilter.value === t.id) tagFilter.value = null;
    if (tagMenuFor.value === t.id) closeTagMenu();
    say(unlinked > 0 ? "已删除标签「" + t.name + "」，拆掉 " + unlinked + " 条速记的关联" : "已删除标签「" + t.name + "」");
    await refreshList();
  } catch (e) {
    say("删除标签失败：" + msgOf(e));
  }
}

// ---- 标签编辑（v0.53）：重命名 / 换色——只动标签本身，速记内容、关联与 updated_at 都不变
const TAG_COLOR_LABEL: Record<string, string> = { lime: "青柠", cyan: "青蓝", violet: "紫罗兰", amber: "琥珀", red: "红", coral: "珊瑚" };
const tagMenuFor = ref<number | null>(null);
const tagRenameDraft = ref("");
const tagColorDraft = ref("");
const tagRenameEl = ref<HTMLInputElement[] | null>(null); // 在 v-for 里，模板 ref 会收集成数组（同时只渲染一个 .tmenu）
let tagMenuBusy = false;

function closeTagMenu() {
  tagMenuFor.value = null;
  tagRenameDraft.value = "";
  tagColorDraft.value = "";
}
function toggleTagMenu(t: NoteTagCount) {
  if (tagMenuFor.value === t.id) {
    closeTagMenu();
    return;
  }
  menuFor.value = null;
  addingTag.value = false;
  delTagAsk.value = null;
  tagMenuFor.value = t.id;
  tagRenameDraft.value = t.name;
  tagColorDraft.value = t.color || "";
  nextTick(() => {
    const el = tagRenameEl.value?.[0];
    el?.focus();
    el?.select();
  });
}
/** 标签行更新后先就地换掉界面上的旧名字 / 旧颜色（新草稿的待贴标签不在列表结果里，要单独补）。 */
function applyTagLocally(tag: NoteTagCount) {
  for (const x of pendingTags.value) {
    if (x.id === tag.id) {
      x.name = tag.name;
      x.color = tag.color;
    }
  }
  if (cur.value) {
    for (const x of cur.value.tags ?? []) {
      if (x.id === tag.id) {
        x.name = tag.name;
        x.color = tag.color;
      }
    }
  }
}
async function renameTag(t: NoteTagCount) {
  if (tagMenuBusy) return;
  const name = tagRenameDraft.value.trim();
  if (!name) {
    say("标签名称不能为空");
    return;
  }
  if (name === t.name) {
    say("标签名没有变化");
    closeTagMenu();
    return;
  }
  tagMenuBusy = true;
  try {
    const old = t.name;
    const got = await invoke<NoteTagCount>("tag_update", { id: t.id, name });
    applyTagLocally(got);
    await refreshList();
    closeTagMenu();
    say("已把标签「" + old + "」改名为「" + got.name + "」");
  } catch (e) {
    say("重命名标签失败：" + msgOf(e));
  } finally {
    tagMenuBusy = false;
  }
}
async function saveTagColor(t: NoteTagCount, color: string) {
  if (tagMenuBusy) return;
  if ((t.color || "") === color) return;
  tagMenuBusy = true;
  try {
    const got = await invoke<NoteTagCount>("tag_update", { id: t.id, color });
    applyTagLocally(got);
    tagColorDraft.value = got.color || "";
    await refreshList();
    const label = TAG_COLOR_LABEL[got.color || ""];
    say("已把标签「" + got.name + "」改成" + (label ? label + "色" : "无色"));
  } catch (e) {
    say("换标签颜色失败：" + msgOf(e));
  } finally {
    tagMenuBusy = false;
  }
}

// ---- 快捷键：Ctrl+S 立即保存、Ctrl+N 新建（窗口失焦时把没保存的改动落盘）
function onKey(e: KeyboardEvent) {
  const mod = e.ctrlKey || e.metaKey;
  if (e.key === "Escape" && tagMenuFor.value !== null) {
    closeTagMenu();
    markEscClaimed();
    return;
  }
  // v0.54：文件夹菜单打开时 Esc 先关菜单（菜单里的输入框自己也会消费 Esc）。
  if (e.key === "Escape" && menuFor.value !== null) {
    closeMenu();
    markEscClaimed();
    return;
  }
  if (view.value === "trash") {
    if (e.key === "Escape") {
      clearTrashAsk();
      markEscClaimed();
    } else if (mod && e.key.toLowerCase() === "n") {
      e.preventDefault();
      leaveTrash();
      void startNew();
    } else if (mod && e.key.toLowerCase() === "s") {
      e.preventDefault(); // 回收视图只读，不触发保存
    }
    return;
  }
  if (mod && e.key.toLowerCase() === "s") {
    e.preventDefault();
    void save();
  } else if (mod && e.key.toLowerCase() === "n") {
    e.preventDefault();
    void startNew();
  }
}
function onWinBlur() {
  if (needsSave()) void flush("blur");
}
onMounted(() => {
  window.addEventListener("keydown", onKey);
  window.addEventListener("blur", onWinBlur);
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  window.removeEventListener("blur", onWinBlur);
  clearTimeout(saveTimer);
  clearTimeout(searchTimer);
  clearTimeout(toastTimer);
  clearTimeout(delFolderTimer);
  clearTimeout(delTagTimer);
  clearTimeout(tagBlurTimer);
  clearTimeout(purgeTimer);
  clearTimeout(purgeAllTimer);
  clearTimeout(backTimer);
  if (needsSave()) void flush("switch");
});

watch([draftTitle, draftBody], () => {
  onEdit();
});
// 正文里引用的 [[#标签]] 变了才重查 tag_list（不必每次敲键都查）。
watch(
  () => linkRefs.value.filter((l) => l.tag).map((l) => l.label.toLowerCase()).join("\u0001"),
  () => { void refreshLinkTags(); }
);
// 当前速记标题变了：反向链接按新标题重查（只有保存后才落库，这里防抖一点）。
watch(
  () => cur.value?.title,
  () => {
    clearTimeout(backTimer);
    backTimer = window.setTimeout(() => void loadBackLinks(), 400);
  }
);

function titleOf(n: Note): string {
  return n.title || "（无标题）";
}
function previewOf(n: Note): string {
  return (n.content || "").replace(/\s+/g, " ").slice(0, 64);
}
</script>

<template>
  <div class="notes">
    <aside class="panel nav">
      <button class="nitem" :class="{ on: view === 'notes' && scope === 'all' }" @click="pickScope('all')">
        <span>全部速记</span><span class="cnt">{{ counts.all }}</span>
      </button>
      <button class="nitem" :class="{ on: view === 'notes' && scope === 'unfiled' }" @click="pickScope('unfiled')">
        <span>未归档</span><span class="cnt">{{ unfiledCount }}</span>
      </button>

      <div class="nsec">
        <span>文件夹</span><span class="grow"></span>
        <button class="nadd" title="新建文件夹" @click="openCreateFolder">+</button>
      </div>
      <div v-if="creatingFolder" class="inline-form">
        <input
          ref="newFolderEl"
          v-model="newFolderName"
          placeholder="文件夹名，回车创建"
          maxlength="30"
          spellcheck="false"
          @keydown.enter.prevent="createFolder()"
          @keydown.esc.stop.prevent="cancelCreateFolder"
        />
        <button title="创建" @click="createFolder()">创建</button>
      </div>
      <p v-if="!folders.length && !creatingFolder" class="nhint">还没有文件夹，点 + 新建一个。</p>
      <p v-else-if="folders.length" class="fhint">点文件夹名筛选；「⋯」可新建子文件夹、移动或删除（最多 {{ MAX_FOLDER_DEPTH }} 层）。</p>
      <div
        v-for="r in visibleRows"
        :key="r.folder.id"
        class="frowwrap"
        :class="['d-' + Math.min(r.depth, 6), { open: menuFor === r.folder.id }]"
        :data-folder-id="r.folder.id"
        :data-depth="r.depth"
        :data-parent-id="r.folder.parent_id ?? ''"
      >
        <div class="frow" :class="{ on: view === 'notes' && scope === r.folder.id }">
          <button
            v-if="r.hasKids"
            class="fcaret"
            :class="{ closed: isCollapsed(r.folder.id) }"
            :title="isCollapsed(r.folder.id) ? '展开子文件夹' : '折叠子文件夹'"
            :aria-label="isCollapsed(r.folder.id) ? '展开子文件夹' : '折叠子文件夹'"
            :aria-expanded="!isCollapsed(r.folder.id)"
            @click.stop="toggleCollapse(r.folder)"
          ><svg viewBox="0 0 10 10" width="8" height="8" aria-hidden="true"><path d="M2 1.2L8 5l-6 3.8z" fill="currentColor"/></svg></button>
          <span v-else class="fcaret-space"></span>
          <button class="fmain" :title="'只看「' + r.folder.name + '」'" @click="pickFolder(r.folder.id)">
            <span class="fname">{{ r.folder.name }}</span>
            <span v-if="r.hasKids && isCollapsed(r.folder.id) && r.descCount" class="fcntsub" :title="'已折叠 ' + r.descCount + ' 个子文件夹'">+{{ r.descCount }}</span>
            <span class="cnt" :title="'直接在该文件夹里：' + r.folder.count + ' 条'">{{ r.folder.count }}</span>
          </button>
          <button class="more" title="新建子文件夹、移动、重命名或删除" @click.stop="toggleMenu(r.folder)">⋯</button>
        </div>
        <div v-if="menuFor === r.folder.id" class="fmenu">
          <input
            v-model="renameDraft"
            placeholder="文件夹名"
            maxlength="30"
            spellcheck="false"
            aria-label="文件夹名"
            @keydown.enter.prevent="renameFolder(r.folder)"
            @keydown.esc.stop.prevent="closeMenu"
          />
          <div class="fact">
            <button @click="renameFolder(r.folder)">重命名</button>
            <button class="danger" :class="{ armed: delFolderAsk === r.folder.id }" @click="askDeleteFolder(r.folder)">
              {{ delFolderAsk === r.folder.id ? "确认删除？" : "删除" }}
            </button>
          </div>
          <p v-if="delFolderAsk === r.folder.id" class="fwarn">{{ deleteWarn(r.folder) }}</p>
          <div class="fsep"></div>
          <button class="fsubbtn" :class="{ on: newSubFor === r.folder.id }" title="在这个文件夹下面新建子文件夹" @click="openNewSub(r.folder)">＋ 新建子文件夹</button>
          <div v-if="newSubFor === r.folder.id" class="fsubform">
            <input
              ref="newSubEls"
              v-model="newSubName"
              placeholder="子文件夹名，回车创建"
              maxlength="30"
              spellcheck="false"
              aria-label="子文件夹名"
              @keydown.enter.prevent="createSubFolder(r.folder)"
              @keydown.esc.stop.prevent="closeMenu"
            />
            <button title="创建子文件夹" :disabled="folderBusy" @click="createSubFolder(r.folder)">创建</button>
          </div>
          <label class="fmvlabel">移动到
            <select
              class="fmvsel"
              :value="r.folder.parent_id ?? ''"
              :disabled="folderBusy"
              :title="'把「' + r.folder.name + '」挪到另一个文件夹下面'"
              :aria-label="'移动文件夹 ' + r.folder.name + ' 到'"
              @change="moveFolder(r.folder, ($event.target as HTMLSelectElement).value === '' ? null : Number(($event.target as HTMLSelectElement).value))"
            >
              <option v-for="t in moveTargets(folders, r.folder.id)" :key="String(t.value)" :value="t.value ?? ''">{{ t.label }}</option>
            </select>
          </label>
          <p class="thint">子文件夹最多嵌套 {{ MAX_FOLDER_DEPTH }} 层；挪动不会改名，也不会动里面的速记。</p>
        </div>
      </div>

      <div class="nsec">
        <span>标签</span><span class="grow"></span>
        <button class="nadd" title="新建标签" @click="openAddTag">+</button>
      </div>
      <div v-if="addingTag" class="fform">
        <div class="inline-form">
          <input
            ref="newTagEl"
            v-model="newTagName"
            placeholder="标签名，回车创建"
            maxlength="20"
            spellcheck="false"
            @keydown.enter.prevent="createTag"
            @keydown.esc.stop.prevent="addingTag = false"
          />
          <button title="创建" @click="createTag">创建</button>
        </div>
        <div class="swatches">
          <button
            v-for="c in NOTE_TAG_COLORS"
            :key="c"
            class="sw"
            :class="['c-' + c, { on: newTagColor === c }]"
            :title="'颜色：' + c"
            @click="newTagColor = c"
          ></button>
        </div>
      </div>
      <p v-if="!tags.length && !addingTag" class="nhint">还没有标签，点 + 新建；写速记时也能随手新建。</p>
      <div v-for="t in tags" :key="t.id" class="trowwrap" :class="['c-' + (t.color || 'none'), { open: tagMenuFor === t.id }]" :data-tag-id="t.id">
        <div class="trow" :class="{ on: view === 'notes' && tagFilter === t.id }">
          <button class="tmain" :title="'按标签「' + t.name + '」筛选'" @click="toggleTag(t)">
            <i class="dot"></i><span class="tn">{{ t.name }}</span><span class="cnt">{{ t.count }}</span>
          </button>
          <button class="tx" :class="{ armed: delTagAsk === t.id }" :title="delTagAsk === t.id ? '再点一次确认删除' : '删除标签（速记不受影响）'" @click.stop="askDeleteTag(t)">×</button>
          <button class="tmore" :class="{ on: tagMenuFor === t.id }" title="重命名 / 换颜色" aria-label="编辑标签" @click.stop="toggleTagMenu(t)">⋯</button>
        </div>
        <div v-if="tagMenuFor === t.id" class="tmenu">
          <div class="inline-form">
            <input
              ref="tagRenameEl"
              v-model="tagRenameDraft"
              placeholder="标签名"
              maxlength="20"
              spellcheck="false"
              aria-label="标签名"
              @keydown.enter.prevent="renameTag(t)"
              @keydown.esc.stop.prevent="closeTagMenu"
            />
            <button title="保存标签名" @click="renameTag(t)">重命名</button>
          </div>
          <div class="swatches">
            <button
              v-for="c in NOTE_TAG_COLORS"
              :key="c"
              class="sw"
              :class="['c-' + c, { on: tagColorDraft === c }]"
              :title="'换成' + TAG_COLOR_LABEL[c] + '色'"
              :aria-label="'换成' + TAG_COLOR_LABEL[c] + '色'"
              @click="saveTagColor(t, c)"
            ></button>
            <button
              class="sw c-none"
              :class="{ on: tagColorDraft === '' }"
              title="改成无色"
              aria-label="改成无色"
              @click="saveTagColor(t, '')"
            ></button>
          </div>
          <p class="thint">只改标签本身：已贴的速记、正文与保存时间都不动。</p>
        </div>
      </div>
      <p v-if="tagFilterTag" class="nhint">正在按标签筛选，再点一次取消。</p>

      <div class="trash-entry-wrap">
        <button
          class="nitem trash-entry"
          :class="{ on: view === 'trash' }"
          data-trash
          title="最近删除：删掉的速记先放这里，可恢复或彻底删除"
          @click="openTrash"
        >
          <svg viewBox="0 0 16 16" width="11" height="11" aria-hidden="true"><path d="M6 1.5h4l.8 1.2H14v1.2H2V2.7h3.2L6 1.5zM3.4 5.2h9.2l-.7 8.1a1 1 0 0 1-1 .9H5.1a1 1 0 0 1-1-.9l-.7-8.1zm2.9 1.6.3 5.7h1L7.3 6.8h-1zm2.4 0 .1 5.7h1l-.1-5.7h-1z" fill="currentColor"/></svg>
          <span>最近删除</span><span class="cnt" data-trash-count>{{ trashList.length }}</span>
        </button>
      </div>
    </aside>

    <aside class="panel list">
      <div v-if="view === 'notes'" class="bar">
        <input v-model="query" placeholder="搜索笔记…" spellcheck="false" />
        <button title="新建 Ctrl+N" @click="blank">+</button>
      </div>
      <div v-else class="bar trash-bar">
        <span class="tb-ico" aria-hidden="true">
          <svg viewBox="0 0 16 16" width="12" height="12"><path d="M6 1.5h4l.8 1.2H14v1.2H2V2.7h3.2L6 1.5zM3.4 5.2h9.2l-.7 8.1a1 1 0 0 1-1 .9H5.1a1 1 0 0 1-1-.9l-.7-8.1zm2.9 1.6.3 5.7h1L7.3 6.8h-1zm2.4 0 .1 5.7h1l-.1-5.7h-1z" fill="currentColor"/></svg>
        </span>
        <span class="tb-title">最近删除</span>
        <span class="tb-sub">可恢复或彻底删除</span>
      </div>
      <div v-if="view === 'notes'" class="crumb">
        <span class="cname">{{ scopeLabel }}</span>
        <span v-if="tagFilterTag" class="cfilter" :class="'c-' + (tagFilterTag.color || 'none')"><i class="dot"></i>#{{ tagFilterTag.name }}</span>
        <span v-if="searching" class="csearch">命中 {{ noteTotal }} 条</span>
      </div>
      <ul v-if="view === 'notes'">
        <li v-for="n in list" :key="n.id" :class="{ on: cur?.id === n.id, pinned: n.pinned }" :data-id="n.id" @click="select(n)">
          <span class="t">
            <span v-if="n.pinned" class="pinbadge">置顶</span>
            <span class="tt">{{ titleOf(n) }}</span>
          </span>
          <span class="p">{{ previewOf(n) || "（空正文）" }}</span>
          <span class="pmeta">
            <span v-for="t in (n.tags ?? []).slice(0, 3)" :key="t.id" class="chip" :class="'c-' + (t.color || 'none')">#{{ t.name }}</span>
          </span>
          <span class="a">{{ ago(n.updated_at) }}</span>
        </li>
      </ul>
      <!-- v0.57：还有没取回来的（已加载 < 后端 total）才显示；点一下续接下一页 -->
      <button v-if="hasMore && list.length" class="more-btn" :disabled="moreBusy" @click="loadMore">
        {{ moreBusy ? "正在加载…" : `已加载 ${list.length} / 共 ${noteTotal} 条 · 加载更多` }}
      </button>
      <p v-if="view === 'notes' && !list.length && !busy" class="empty">{{ searching ? "没有匹配的笔记。" : scope === "all" && tagFilter == null ? "还没有速记，点 + 新建一条。" : "这里还没有速记。" }}</p>
      <template v-else-if="view === 'trash'">
        <div class="crumb trash-crumb">
        <span class="cname">已删除的速记</span>
        <span class="ccount">{{ trashList.length }} 条</span>
          <button
            class="trash-clear"
            :class="{ armed: purgeAllAsk }"
            :disabled="trashBusy || !trashList.length"
            :title="trashList.length ? '彻底删除最近删除里的全部速记（要再点一次确认）' : '最近删除是空的'"
            @click="askPurgeAll"
          >{{ purgeAllAsk ? "再点一次，全部彻底删除" : "清空" }}</button>
        </div>
        <p v-if="purgeAllAsk" class="trash-warn">清空后这 {{ trashList.length }} 条速记不可恢复。</p>
        <ul class="trash-list">
          <li
            v-for="n in trashList"
            :key="n.id"
            class="trash-row"
            :class="{ on: trashSel?.id === n.id }"
            :data-trash-id="n.id"
            @click="selectTrash(n)"
          >
            <span class="t"><span class="tt">{{ titleOf(n) }}</span></span>
            <span class="p">{{ previewOf(n) || "（空正文）" }}</span>
            <span class="pmeta">
              <span class="tmeta">{{ trashFolderName(n) }}</span>
              <span v-for="t in (n.tags ?? []).slice(0, 3)" :key="t.id" class="chip" :class="'c-' + (t.color || 'none')">#{{ t.name }}</span>
            </span>
            <span class="a">{{ ago(n.deleted_at) }}删</span>
          </li>
        </ul>
        <p v-if="!trashList.length" class="empty trash-empty">最近删除是空的。<br />删掉的速记会先放在这里，可以恢复。</p>
      </template>
    </aside>

    <section v-if="view === 'notes'" class="editor">
      <div class="phead">
        <button class="pinbtn" :class="{ on: isPinned }" :title="isPinned ? '取消置顶' : '置顶这条速记'" @click="togglePin">
          <svg viewBox="0 0 16 16" width="11" height="11" aria-hidden="true"><path d="M9.5 1.5l5 5-2 1-2.2-.4-2.6 2.6.3 2.9-1.2 1.2-2.6-2.6-3 3-.7-.7 3-3L1.7 7l1.2-1.2 2.9.3 2.6-2.6-.4-2.2z" fill="currentColor"/></svg>
          {{ isPinned ? "已置顶" : "置顶" }}
        </button>
        <label class="fselwrap">文件夹
          <select class="fsel" :value="currentFolder ?? ''" @change="onFolderChange">
            <option value="">未归档</option>
            <option v-for="o in folderOptions" :key="o.id" :value="o.id">{{ o.label }}</option>
          </select>
        </label>
        <span class="grow"></span>
        <span class="hint">改动会自动保存</span>
      </div>
      <div class="ptags">
        <span v-for="t in currentTags" :key="t.id" class="ptag" :class="'c-' + (t.color || 'none')">
          <i class="dot"></i>{{ t.name }}<button class="px" title="移除标签" @click="removeTag(t)">×</button>
        </span>
        <div class="tagentry">
          <input
            ref="tagEl"
            v-model="tagInput"
            class="tin"
            placeholder="+ 标签"
            maxlength="24"
            spellcheck="false"
            @focus="tagOpen = true"
            @input="tagOpen = true"
            @keydown.enter.prevent="commitTagInput"
            @keydown.esc.stop.prevent="closeTagInput"
            @blur="onTagBlur"
          />
          <div v-if="tagOpen && (availableTags.length || canCreateTag)" class="tsug">
            <button v-for="t in availableTags" :key="t.id" class="tsi" :class="'c-' + (t.color || 'none')" @mousedown.prevent="pickTag(t)">
              <i class="dot"></i>{{ t.name }}
            </button>
            <button v-if="canCreateTag" class="tsi new" @mousedown.prevent="commitTagInput">+ 新建标签「{{ tagInput.trim() }}」</button>
          </div>
        </div>
      </div>
      <input v-model="draftTitle" class="title" placeholder="标题" spellcheck="false" />
      <textarea
        v-model="draftBody"
        class="body"
        placeholder="正文……边写边自动保存（Ctrl+S 立即保存）；写 [[标题]] 链到别的速记，[[#标签]] 链到标签"
        spellcheck="false"
        @input="onBodyInput"
        @click="onBodyInput"
        @keydown="onBodyKeydown"
        @blur="linkSuggest = null"
      />
      <div v-if="linkSuggest && (linkCands.length || linkSuggest.q)" class="lsugg" role="listbox" aria-label="链接补全">
        <button
          v-for="c in linkCands"
          :key="c.key"
          class="lsi"
          role="option"
          @mousedown.prevent="pickLinkCandidate(c)"
        >
          <span class="lsi-k">{{ c.kind === "tag" ? "#" : "↗" }}</span>
          <span class="lsi-t">{{ c.label }}</span>
          <span class="lsi-h">{{ c.kind === "tag" ? "标签筛选" : "速记" }}</span>
        </button>
        <p v-if="!linkCands.length" class="lsi-empty">{{ linkSuggest.tag ? "没有匹配的标签" : "没有匹配的速记标题" }} · 写完 ]]" 当普通文字也行</p>
        <p v-if="linkCands.length" class="lsi-foot">Enter / Tab 收下第一条 · 或用鼠标点 · Esc 收起</p>
      </div>
      <div v-if="view === 'notes' && (draftBody.includes('[[') || backLinks.length)" class="lbar">
        <div v-if="linkRefs.length" class="lrow" data-link-row>
          <span class="lk">引用</span>
          <button
            v-for="l in linkRefs"
            :key="l.start"
            class="lchip"
            :class="linkStateOf(l)"
            :title="linkTitleOf(l)"
            @click="openLink(l)"
          >{{ l.tag ? "#" + l.label : l.label }}</button>
        </div>
        <div v-if="backLinks.length && cur" class="lrow" data-back-row>
          <span class="lk">被引用</span>
          <button
            v-for="b in backLinks"
            :key="b.id"
            class="lchip back"
            :title="'打开「' + b.title + '」'"
            @click="openBackLink(b)"
          >← {{ b.title || "（无标题）" }}</button>
        </div>
      </div>
      <footer>
        <span class="state" :class="saveState">{{ stateText }}</span>
        <button v-if="cur" class="ghost" @click="trash">删除</button>
        <button class="pri" :disabled="busy || saveState === 'saving'" @click="save">{{ cur ? "保存" : "新建" }}</button>
      </footer>
    </section>

    <section v-else class="editor trash-view" data-trash-view>
      <div class="phead">
        <span class="tv-label">最近删除</span>
        <span class="grow"></span>
        <span class="hint">只读 · 可恢复</span>
      </div>
      <template v-if="trashSel">
        <h2 class="tv-title">{{ titleOf(trashSel) }}</h2>
        <div class="tv-meta">
          <span class="tv-item"><i class="tv-k">删除前文件夹</i>{{ trashFolderName(trashSel) }}</span>
          <span class="tv-item">
            <i class="tv-k">标签</i>
            <template v-if="(trashSel.tags ?? []).length">
              <span v-for="t in trashSel.tags" :key="t.id" class="ptag" :class="'c-' + (t.color || 'none')"><i class="dot"></i>{{ t.name }}</span>
            </template>
            <template v-else>无</template>
          </span>
          <span class="tv-item"><i class="tv-k">删除于</i>{{ ago(trashSel.deleted_at) }}</span>
          <span v-if="trashSel.pinned" class="tv-pin">删除前已置顶</span>
        </div>
        <div class="tv-body">{{ trashSel.content || "（空正文）" }}</div>
        <footer>
          <span class="tv-tip">恢复后回到原来的文件夹与标签</span>
          <button
            class="ghost danger"
            :class="{ armed: purgeAsk === trashSel.id }"
            :disabled="trashBusy"
            title="彻底删除后不可恢复，需要再点一次确认"
            @click="askPurge(trashSel)"
          >{{ purgeAsk === trashSel.id ? "再点一次，彻底删除" : "彻底删除" }}</button>
          <button class="pri" :disabled="trashBusy" title="恢复到原来的文件夹与标签" @click="restoreTrash(trashSel)">恢复</button>
        </footer>
      </template>
      <div v-else class="tv-empty">
        <p>{{ trashList.length ? "在左侧选一条已删除的速记查看。" : "这里没有已删除的速记。" }}</p>
      </div>
    </section>

    <transition name="fade">
      <div v-if="toast" class="toast">{{ toast }}</div>
    </transition>
  </div>
</template>

<style scoped>
.notes {
  display: grid;
  grid-template-columns: 176px 256px minmax(0, 1fr);
  gap: 12px;
  height: 100%;
  position: relative;
}
.panel {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--panel);
  overflow: hidden;
}
.c-lime { --tc: var(--lime-rgb); }
.c-cyan { --tc: var(--cyan-rgb); }
.c-violet { --tc: var(--violet-rgb); }
.c-amber { --tc: var(--amber-rgb); }
.c-red { --tc: var(--red-rgb); }
.c-coral { --tc: 255 143 122; }
.c-none { --tc: var(--tint-rgb); }
.dot {
  display: inline-block;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  flex: none;
  background: rgb(var(--tc) / 0.95);
}

/* ---- 左栏：文件夹与标签 */
.nav {
  padding: 8px 6px 12px;
  overflow: auto;
  gap: 1px;
}
.nitem {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  height: 30px;
  padding: 0 9px;
  border-radius: 8px;
  font-size: 11.5px;
  color: var(--muted);
  text-align: left;
  flex: none;
}
.nitem:hover { background: var(--panel-2); color: var(--text); }
.nitem.on { background: rgb(var(--lime-rgb) / 0.1); color: var(--accent-fg); }
.nitem .cnt { margin-left: auto; font-family: var(--mono); font-size: 9px; color: var(--faint); }
.nitem.on .cnt { color: var(--accent-fg); }
.nsec {
  display: flex;
  align-items: center;
  gap: 6px;
  margin: 13px 0 4px;
  padding: 0 9px;
  font-family: var(--mono);
  font-size: 8.5px;
  letter-spacing: 0.14em;
  color: var(--faint);
  flex: none;
}
.nsec .grow { flex: 1; }
.nsec .nadd {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.1);
  font-size: 13px;
  line-height: 1;
  display: grid;
  place-items: center;
}
.nsec .nadd:hover { background: rgb(var(--lime-rgb) / 0.22); }
.nhint { margin: 2px 0 2px; padding: 2px 9px; font-size: 9.5px; line-height: 1.6; color: var(--faint); }
.inline-form { display: flex; gap: 4px; padding: 3px 3px 5px; flex: none; }
.inline-form input {
  flex: 1;
  min-width: 0;
  height: 26px;
  padding: 0 8px;
  border-radius: 7px;
  background: var(--well);
  border: 1px solid var(--line-2);
  font-size: 11px;
  color: var(--text);
}
.inline-form input:focus { border-color: rgb(var(--lime-rgb) / 0.55); }
.inline-form button {
  height: 26px;
  padding: 0 8px;
  border-radius: 7px;
  font-size: 10.5px;
  background: rgb(var(--lime-rgb) / 0.16);
  color: var(--accent-fg);
  flex: none;
}
.inline-form button:hover { background: rgb(var(--lime-rgb) / 0.28); }
.frowwrap { flex: none; }
.frow {
  display: flex;
  align-items: center;
  height: 30px;
  padding: 0 3px 0 0;
  border-radius: 8px;
  color: var(--muted);
}
.frow:hover { background: var(--panel-2); color: var(--text); }
.frow.on { background: rgb(var(--lime-rgb) / 0.1); color: var(--accent-fg); }
.frow .fmain {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 100%;
  padding: 0 0 0 9px;
  border-radius: 8px;
  font-size: 11.5px;
  text-align: left;
  color: inherit;
}
.frow .fname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.frow .cnt { font-family: var(--mono); font-size: 9px; color: var(--faint); padding-right: 2px; }
.frow.on .cnt { color: var(--accent-fg); }
.frow .more {
  width: 21px;
  height: 21px;
  border-radius: 6px;
  color: var(--faint);
  font-size: 13px;
  line-height: 1;
  flex: none;
  opacity: 0;
}
.frow:hover .more,
.frow:focus-within .more,
.frow.on .more,
.frowwrap.open .more { opacity: 1; }
.frow .more:hover { background: rgb(var(--tint-rgb) / 0.09); color: var(--text); }
.fmenu {
  margin: 2px 3px 8px;
  padding: 7px;
  border-radius: 9px;
  background: var(--well);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.fmenu input {
  width: 100%;
  height: 26px;
  padding: 0 8px;
  border-radius: 7px;
  background: var(--panel-2);
  border: 1px solid var(--line-2);
  font-size: 11px;
  color: var(--text);
}
.fmenu input:focus { border-color: rgb(var(--lime-rgb) / 0.55); }
.fact { display: flex; gap: 5px; }
.fact button {
  flex: 1;
  height: 24px;
  border-radius: 7px;
  font-size: 10.5px;
  color: var(--muted);
  border: 1px solid var(--line-2);
}
.fact button:hover { color: var(--text); background: var(--panel-2); }
.fact button.danger { color: var(--red-fg); border-color: rgb(var(--red-rgb) / 0.35); }
.fact button.danger:hover { background: rgb(var(--red-rgb) / 0.1); }
.fact button.danger.armed { background: rgb(var(--red-rgb) / 0.2); }
.fwarn { margin: 0; font-size: 9.5px; line-height: 1.55; color: var(--muted); }
.fform { display: flex; flex-direction: column; gap: 5px; flex: none; }
.swatches { display: flex; gap: 6px; padding: 0 5px 5px; }
.sw {
  width: 17px;
  height: 17px;
  border-radius: 50%;
  background: rgb(var(--tc) / 0.9);
  border: 2px solid transparent;
  padding: 0;
}
.sw.on { border-color: var(--text); }
.trowwrap { display: flex; align-items: center; gap: 2px; flex: none; }
.trow {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 28px;
  padding: 0 9px;
  border-radius: 8px;
  font-size: 11.5px;
  color: var(--muted);
  text-align: left;
}
.trow:hover { background: var(--panel-2); color: var(--text); }
.trow.on { background: rgb(var(--tc) / 0.13); color: rgb(var(--tc)); }
.trow .tn { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.trow .cnt { font-family: var(--mono); font-size: 9px; color: var(--faint); }
.trow.on .cnt { color: inherit; }
.tx {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  font-size: 12px;
  line-height: 1;
  color: var(--faint);
  flex: none;
  opacity: 0;
}
.trowwrap:hover .tx,
.trowwrap:focus-within .tx,
.trow.on + .tx,
.tx.armed { opacity: 1; }
.tx:hover { color: var(--red-fg); background: rgb(var(--red-rgb) / 0.12); }
.tx.armed { color: var(--red-fg); background: rgb(var(--red-rgb) / 0.22); }

/* ---- v0.53 标签编辑：⋯ 重命名 / 换色（点名字仍是按标签筛选） */
.trowwrap { flex-direction: column; align-items: stretch; gap: 0; }
.trow { padding: 0 4px 0 0; gap: 1px; flex: none; }
.trow .tmain {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 7px;
  height: 100%;
  padding: 0 0 0 9px;
  border-radius: 8px;
  font-size: 11.5px;
  color: inherit;
  text-align: left;
}
.tx { width: 20px; height: 20px; border-radius: 6px; font-size: 12px; line-height: 1; color: var(--faint); flex: none; opacity: 0; }
.trowwrap:hover .tx,
.trowwrap:focus-within .tx,
.trow.on .tx,
.trowwrap.open .tx,
.tx.armed { opacity: 1; }
.tmore {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  font-size: 12px;
  line-height: 1;
  color: var(--faint);
  flex: none;
  opacity: 0;
}
.trowwrap:hover .tmore,
.trowwrap:focus-within .tmore,
.trow.on .tmore,
.trowwrap.open .tmore,
.tmore.on { opacity: 1; }
.tmore:hover { background: rgb(var(--tint-rgb) / 0.09); color: var(--text); }
.tmore.on { background: rgb(var(--tint-rgb) / 0.09); color: var(--text); }
.tmenu {
  margin: 3px 3px 8px;
  padding: 7px;
  border-radius: 9px;
  background: var(--well);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.tmenu .swatches { padding: 0 1px; flex-wrap: wrap; gap: 7px; }
.tmenu .sw { width: 18px; height: 18px; }
.thint { margin: 0; font-size: 9.5px; line-height: 1.55; color: var(--faint); }

/* ---- v0.51 最近删除入口（左栏底部，和上面的文件夹 / 标签分开） */
.trash-entry-wrap {
  margin-top: auto;
  padding-top: 10px;
  border-top: 1px solid var(--line);
  flex: none;
}
.trash-entry { color: var(--muted); }
.trash-entry svg { flex: none; opacity: 0.8; }
.trash-entry.on { color: var(--amber-fg, var(--accent-fg)); background: rgb(var(--amber-rgb) / 0.12); }
.trash-entry.on .cnt { color: inherit; }

/* ---- 中栏：列表 */
.bar {
  display: flex;
  gap: 6px;
  padding: 8px;
  border-bottom: 1px solid var(--line);
  flex: none;
}
.bar input {
  flex: 1;
  min-width: 0;
  height: 28px;
  padding: 0 9px;
  border-radius: 8px;
  background: var(--well);
  font-size: 11.5px;
  color: var(--text);
}
.bar button {
  width: 28px;
  height: 28px;
  border-radius: 8px;
  color: var(--accent-fg);
  background: var(--lime-dim);
  font-size: 16px;
  line-height: 1;
  flex: none;
}
.crumb {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 29px;
  padding: 5px 10px;
  border-bottom: 1px solid var(--line);
  font-size: 10px;
  color: var(--faint);
  flex: none;
}
.crumb .cname { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cfilter {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 9.5px;
  line-height: 16px;
  padding: 0 6px;
  border-radius: 5px;
  color: rgb(var(--tc));
  background: rgb(var(--tc) / 0.11);
  white-space: nowrap;
}
.cfilter .dot { width: 5px; height: 5px; }
.csearch { margin-left: auto; font-family: var(--mono); font-size: 9px; }
ul { list-style: none; margin: 0; padding: 4px; overflow: auto; flex: 1; min-height: 0; }
li {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 8px 10px 7px;
  border-radius: 9px;
  cursor: pointer;
}
li:hover { background: var(--panel-2); }
li.on { background: rgb(var(--lime-rgb) / 0.09); }
.t {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  overflow: hidden;
  white-space: nowrap;
  padding-right: 46px;
}
.t .tt { overflow: hidden; text-overflow: ellipsis; }
.pinbadge {
  flex: none;
  font-family: var(--mono);
  font-size: 8px;
  letter-spacing: 0.04em;
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.14);
  border-radius: 4px;
  padding: 0 4px;
  line-height: 14px;
}
.p {
  font-size: 10.5px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.pmeta { display: flex; align-items: center; gap: 4px; min-height: 15px; flex-wrap: nowrap; overflow: hidden; }
.pmeta .chip {
  font-size: 8.5px;
  line-height: 15px;
  padding: 0 5px;
  border-radius: 4px;
  color: rgb(var(--tc));
  background: rgb(var(--tc) / 0.1);
  max-width: 86px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: none;
}
.a {
  position: absolute;
  top: 9px;
  right: 10px;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.empty { padding: 18px; font-size: 11.5px; color: var(--faint); margin: 0; }

/* ---- v0.51 最近删除：中栏列表 */
.trash-bar {
  align-items: center;
  gap: 7px;
  height: 45px;
  padding: 8px 10px;
  box-sizing: border-box;
}
.trash-bar .tb-ico { display: inline-flex; color: var(--amber-fg, var(--accent-fg)); flex: none; }
.trash-bar .tb-title { font-size: 12px; color: var(--text); flex: none; }
.trash-bar .tb-sub { margin-left: auto; font-family: var(--mono); font-size: 8.5px; letter-spacing: 0.04em; color: var(--faint); white-space: nowrap; }
.trash-crumb { gap: 6px; }
.trash-crumb .ccount { font-family: var(--mono); font-size: 9px; color: var(--faint); }
.trash-clear {
  margin-left: auto;
  height: 21px;
  padding: 0 8px;
  border-radius: 6px;
  border: 1px solid rgb(var(--red-rgb) / 0.3);
  font-size: 10px;
  line-height: 1;
  color: var(--red-fg);
  white-space: nowrap;
  flex: none;
}
.trash-clear:hover { background: rgb(var(--red-rgb) / 0.1); }
.trash-clear.armed { background: rgb(var(--red-rgb) / 0.22); }
.trash-clear:disabled { opacity: 0.38; cursor: default; border-color: var(--line-2); color: var(--faint); background: none; }
.trash-warn { margin: 0; padding: 6px 10px 5px; font-size: 9.5px; line-height: 1.5; color: var(--red-fg); border-bottom: 1px solid var(--line); background: rgb(var(--red-rgb) / 0.06); flex: none; }
.trash-list li.trash-row .t { padding-right: 68px; }
.trash-row .tmeta { font-size: 9px; color: var(--faint); max-width: 86px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; flex: none; }
.trash-row .a { white-space: nowrap; color: var(--faint); }
.trash-row.on { background: rgb(var(--amber-rgb) / 0.1); }
.trash-row.on .tt { color: var(--text); }
.trash-empty { line-height: 1.8; }

/* ---- 右栏：编辑器 */
.editor {
  display: flex;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
  border: 1px solid var(--line);
  border-radius: 14px;
  background: var(--panel);
  padding: 12px 18px 12px;
  overflow: hidden;
}
.phead { display: flex; align-items: center; gap: 8px; padding-bottom: 9px; flex: none; }
.phead .grow { flex: 1; }
.hint { font-family: var(--mono); font-size: 8.5px; letter-spacing: 0.06em; color: var(--faint); white-space: nowrap; }
.pinbtn {
  height: 26px;
  padding: 0 10px;
  border-radius: 8px;
  font-size: 10.5px;
  color: var(--muted);
  border: 1px solid var(--line-2);
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex: none;
}
.pinbtn:hover { color: var(--text); background: var(--panel-2); }
.pinbtn.on { color: var(--accent-fg); border-color: rgb(var(--lime-rgb) / 0.45); background: rgb(var(--lime-rgb) / 0.1); }
.fselwrap { display: inline-flex; align-items: center; gap: 5px; font-size: 10.5px; color: var(--faint); flex: none; }
.fsel {
  height: 26px;
  max-width: 150px;
  padding: 0 6px;
  border-radius: 8px;
  background: var(--well);
  border: 1px solid var(--line-2);
  color: var(--text);
  font: inherit;
  font-size: 11px;
  cursor: pointer;
}
.fsel:focus-visible { outline: 2px solid var(--focus-ring); outline-offset: 1px; }
.ptags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
  padding: 0 0 9px;
  min-height: 30px;
  flex: none;
  position: relative;
}
.ptag {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 21px;
  padding: 0 2px 0 7px;
  border-radius: 6px;
  font-size: 10px;
  color: rgb(var(--tc));
  background: rgb(var(--tc) / 0.11);
  border: 1px solid rgb(var(--tc) / 0.2);
  white-space: nowrap;
}
.ptag .dot { width: 5px; height: 5px; }
.ptag .px { width: 15px; height: 15px; border-radius: 4px; font-size: 11px; line-height: 1; color: inherit; opacity: 0.65; }
.ptag .px:hover { opacity: 1; background: rgb(var(--tc) / 0.2); }
.tagentry { position: relative; }
.tin {
  width: 76px;
  height: 21px;
  padding: 0 7px;
  border-radius: 6px;
  background: transparent;
  border: 1px dashed var(--line-2);
  font-size: 10px;
  color: var(--text);
  transition: width 140ms ease;
}
.tin:focus { width: 118px; border-style: solid; border-color: rgb(var(--lime-rgb) / 0.5); background: var(--well); }
.tsug {
  position: absolute;
  top: 25px;
  left: 0;
  z-index: 6;
  min-width: 156px;
  max-width: 240px;
  padding: 4px;
  border-radius: 10px;
  background: var(--surface-menu);
  border: 1px solid var(--line-2);
  box-shadow: var(--shadow);
  display: flex;
  flex-direction: column;
  gap: 1px;
  max-height: 208px;
  overflow: auto;
}
.tsi {
  display: flex;
  align-items: center;
  gap: 6px;
  height: 26px;
  padding: 0 8px;
  border-radius: 7px;
  font-size: 11px;
  color: var(--text);
  text-align: left;
  white-space: nowrap;
}
.tsi:hover { background: rgb(var(--tint-rgb) / 0.07); }
.tsi.new { color: var(--accent-fg); }
.title {
  font-family: var(--display);
  font-size: 22px;
  font-weight: 300;
  letter-spacing: 0.4px;
  flex: none;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--line);
  color: var(--text);
  background: none;
}
.body {
  flex: 1;
  min-height: 0;
  resize: none;
  background: none;
  border: 0;
  outline: 0;
  color: var(--text);
  font-family: var(--font);
  font-size: 13px;
  line-height: 1.85;
  padding: 12px 0;
}
footer {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding-top: 10px;
  border-top: 1px solid var(--line);
}
.state { font-family: var(--mono); font-size: 9.5px; color: var(--faint); letter-spacing: 0.4px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.state.saved { color: var(--ok-fg); }
.state.saving { color: var(--accent-fg); }
.state.error { color: var(--red-fg); }
footer button { height: 28px; padding: 0 14px; border-radius: 8px; font-size: 11.5px; flex: none; }
footer .pri { margin-left: auto; background: var(--lime); color: var(--ink); font-weight: 600; }
footer .pri:disabled { opacity: 0.5; }
footer .ghost { margin-left: auto; color: var(--muted); border: 1px solid var(--line-2); }
footer .ghost + .pri { margin-left: 0; }
footer .ghost:hover { color: var(--red-fg); border-color: rgb(var(--red-rgb) / 0.4); }

/* ---- v0.51 最近删除：右栏只读面板 */
.trash-view .phead { border-bottom: 1px solid var(--line); padding-bottom: 9px; }
.tv-label { font-size: 10.5px; color: var(--muted); display: inline-flex; align-items: center; gap: 6px; }
.tv-title {
  margin: 14px 0 0;
  font-family: var(--display);
  font-size: 22px;
  font-weight: 300;
  letter-spacing: 0.4px;
  color: var(--text);
  overflow-wrap: anywhere;
  flex: none;
}
.tv-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px 16px;
  padding: 10px 0 12px;
  border-bottom: 1px solid var(--line);
  font-size: 10.5px;
  color: var(--muted);
  flex: none;
}
.tv-item { display: inline-flex; align-items: center; gap: 4px 6px; flex-wrap: wrap; min-width: 0; }
.tv-k { font-style: normal; font-family: var(--mono); font-size: 8.5px; letter-spacing: 0.08em; color: var(--faint); }
.tv-pin { font-family: var(--mono); font-size: 8.5px; color: var(--accent-fg); background: rgb(var(--lime-rgb) / 0.12); border-radius: 4px; padding: 1px 5px; }
.tv-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  color: var(--text);
  font-family: var(--font);
  font-size: 13px;
  line-height: 1.85;
  padding: 12px 0;
}
.tv-tip { font-size: 10px; color: var(--faint); margin-right: auto; line-height: 1.5; }
footer .ghost.danger { margin-left: 0; }
footer .ghost.danger.armed { color: var(--red-fg); background: rgb(var(--red-rgb) / 0.22); border-color: rgb(var(--red-rgb) / 0.55); }
footer button:disabled { opacity: 0.5; cursor: default; }
.tv-empty {
  flex: 1;
  display: grid;
  place-items: center;
  color: var(--faint);
  font-size: 12px;
}
.tv-empty p { margin: 0; }
.toast {
  position: absolute;
  left: 50%;
  bottom: 18px;
  transform: translateX(-50%);
  max-width: 70%;
  padding: 7px 14px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 11.5px;
  color: var(--accent-fg);
  box-shadow: var(--shadow);
  z-index: 8;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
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
/* ---- v0.54 嵌套文件夹：折叠箭头 / 缩进 / 子文件夹表单 / 移动下拉 */
.fhint { margin: 0 0 3px; padding: 0 9px; font-size: 9px; line-height: 1.55; color: var(--faint); }
.frow .fcaret {
  width: 16px;
  height: 22px;
  flex: none;
  display: grid;
  place-items: center;
  border-radius: 5px;
  color: var(--faint);
  margin-left: 1px;
}
.frow .fcaret:hover { color: var(--text); background: rgb(var(--tint-rgb) / 0.09); }
.frow .fcaret svg { transition: transform 120ms ease; transform: rotate(90deg); }
.frow .fcaret.closed svg { transform: rotate(0deg); }
.frow .fcaret-space { width: 16px; flex: none; margin-left: 1px; }
.frow .fmain { padding-left: 2px; gap: 5px; }
.frow .fcntsub {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  padding: 0 3px;
  border-radius: 4px;
  background: rgb(var(--tint-rgb) / 0.08);
  flex: none;
}
.frowwrap.d-1 .fcaret, .frowwrap.d-1 .fcaret-space { margin-left: 11px; }
.frowwrap.d-2 .fcaret, .frowwrap.d-2 .fcaret-space { margin-left: 21px; }
.frowwrap.d-3 .fcaret, .frowwrap.d-3 .fcaret-space { margin-left: 31px; }
.frowwrap.d-4 .fcaret, .frowwrap.d-4 .fcaret-space { margin-left: 41px; }
.frowwrap.d-5 .fcaret, .frowwrap.d-5 .fcaret-space { margin-left: 51px; }
.frowwrap.d-6 .fcaret, .frowwrap.d-6 .fcaret-space { margin-left: 61px; }
.frowwrap.d-1 .frow .fname,
.frowwrap.d-2 .frow .fname,
.frowwrap.d-3 .frow .fname,
.frowwrap.d-4 .frow .fname,
.frowwrap.d-5 .frow .fname,
.frowwrap.d-6 .frow .fname { min-width: 0; }
.frowwrap[data-depth="1"] .frow { background: rgb(var(--tint-rgb) / 0.025); }
.frowwrap[data-depth="2"] .frow { background: rgb(var(--tint-rgb) / 0.045); }
.frowwrap[data-depth="3"] .frow { background: rgb(var(--tint-rgb) / 0.06); }
.frowwrap[data-depth="4"] .frow { background: rgb(var(--tint-rgb) / 0.075); }
.fmenu .fsep { height: 1px; background: var(--line); margin: 1px 0; }
.fmenu .fsubbtn {
  height: 24px;
  border-radius: 7px;
  font-size: 10.5px;
  color: var(--accent-fg);
  border: 1px dashed rgb(var(--lime-rgb) / 0.4);
  text-align: center;
  flex: none;
}
.fmenu .fsubbtn:hover, .fmenu .fsubbtn.on { background: rgb(var(--lime-rgb) / 0.12); }
.fsubform { display: flex; gap: 4px; align-items: center; }
.fsubform input { flex: 1; min-width: 0; height: 24px; font-size: 10.5px; }
.fsubform button {
  height: 24px;
  padding: 0 7px;
  border-radius: 7px;
  font-size: 10.5px;
  background: rgb(var(--lime-rgb) / 0.16);
  color: var(--accent-fg);
  flex: none;
}
.fsubform button:hover { background: rgb(var(--lime-rgb) / 0.28); }
.fmenu .fmvlabel {
  display: flex;
  align-items: center;
  gap: 5px;
  font-size: 10px;
  color: var(--faint);
  flex: none;
}
.fmenu .fmvsel {
  flex: 1;
  min-width: 0;
  height: 24px;
  border-radius: 7px;
  background: var(--panel-2);
  border: 1px solid var(--line-2);
  font-size: 10.5px;
  color: var(--text);
  padding: 0 4px;
}
.fmenu .thint { margin: 0; }

/* ---- v0.57 列表分页：底部「加载更多」 */
.more-btn {
  flex: none;
  margin: 0 4px 6px;
  height: 30px;
  border-radius: 8px;
  border: 1px dashed var(--line-2);
  background: var(--well);
  font-size: 10.5px;
  color: var(--muted);
  letter-spacing: 0.01em;
}
.more-btn:hover:not(:disabled) { color: var(--accent-fg); border-color: rgb(var(--lime-rgb) / 0.4); background: rgb(var(--lime-rgb) / 0.08); }
.more-btn:disabled { opacity: 0.6; cursor: default; }

/* ---- 双链（v0.65）：正文补全、引用 / 被引用条 ---- */
.lsugg {
  flex: none;
  margin: 0 0 8px;
  padding: 5px;
  display: flex;
  flex-direction: column;
  gap: 1px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--well);
  max-height: 220px;
  overflow: auto;
}
.lsi {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 28px;
  padding: 0 8px;
  border-radius: 7px;
  font-size: 11.5px;
  color: var(--text);
  text-align: left;
}
.lsi:hover { background: var(--panel-2); color: var(--accent-fg); }
.lsi-k { font-family: var(--mono); font-size: 10px; color: var(--accent-fg); width: 12px; flex: none; }
.lsi-t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.lsi-h { font-family: var(--mono); font-size: 8.5px; color: var(--faint); flex: none; }
.lsi-empty, .lsi-foot { margin: 0; padding: 5px 8px 3px; font-size: 9.5px; line-height: 1.55; color: var(--faint); }
.lbar { flex: none; display: flex; flex-direction: column; gap: 5px; padding: 0 0 9px; }
.lrow { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 5px; }
.lk { font-family: var(--mono); font-size: 8.5px; letter-spacing: 0.08em; color: var(--faint); margin-right: 3px; flex: none; }
.lchip {
  height: 22px;
  padding: 0 8px;
  border-radius: 7px;
  font-size: 10.5px;
  line-height: 1;
  color: var(--cyan-fg);
  background: rgb(var(--cyan-rgb) / 0.08);
  border: 1px solid rgb(var(--cyan-rgb) / 0.3);
  max-width: 240px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.lchip:hover { background: rgb(var(--cyan-rgb) / 0.16); }
.lchip.missing, .lchip.tagmissing { color: var(--faint); border-style: dashed; border-color: var(--line-2); background: none; }
.lchip.missing:hover, .lchip.tagmissing:hover { color: var(--muted); }
.lchip.dup { color: var(--amber-fg); border-color: rgb(var(--amber-rgb) / 0.4); background: rgb(var(--amber-rgb) / 0.08); }
.lchip.back { color: var(--muted); border-color: var(--line-2); background: var(--well); }
.lchip.back:hover { color: var(--accent-fg); border-color: rgb(var(--lime-rgb) / 0.4); }
</style>
