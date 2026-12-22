<script setup lang="ts">
// 设置窗口（DESIGN §15）。四个页签：权限 / Agent / 通用 / 数据。
//
// 两条原则贯穿这一页：
// 1. 没有「保存」按钮——改完即时生效并写库（§15.5）。用户不会记得按保存。
// 2. 每一行都要能回答「它到底会不会自己动」。所以权限页是默认页，
//    工具名 + 一句人话 + 三档开关，不折叠、不进二级菜单。
import { computed, onMounted, reactive, ref, watch } from "vue";
import qrcode from "qrcode-generator";
import { invoke, onChange, type ExportInfo, type ImportResult, type McpServerView, type McpToolInfo, type ModelCfgState, type ModelTestResult } from "../lib/ipc";
import {
  TOOLS,
  TOOL_GROUPS,
  DEFAULT_RULES,
  PERM_LABEL,
  LIVE_COUNT,
  type Perm,
} from "../lib/toolCatalog";
import {
  prefs,
  setPref,
  permOf,
  setPerm,
  overrideCount,
  resetPerms,
  setTrigger,
  TRIGGERS,
  addRule,
  removeRule,
  validRulePattern,
  ZOOM_OPTIONS,
  resolvedTheme,
  type RuleEffect,
  type Theme,
} from "../lib/prefs";
import { bumpModel, openKeymap } from "../lib/bus";
import { frameSummary, type WinStateView } from "../lib/winFrame";
import { binds, kmLabel } from "../lib/keymap";
import { i18n, LOCALES, t as tr, isEn, type Locale } from "../lib/i18n";

const emit = defineEmits<{ close: []; rerun: [] }>();

type Tab = "perm" | "agent" | "mcp" | "general" | "data";
/** 从工具面板底部跳进来时直接落在权限页——那边写着「权限改在 设置 · 权限 →」，
 *  点进来却停在别处就是骗人。 */
const props = defineProps<{ start?: Tab }>();
const tab = ref<Tab>(props.start ?? "perm");

const TABS: { key: Tab; name: string; sub: string }[] = [
  { key: "perm", name: "权限", sub: "逐工具决定「自动 / 询问 / 禁用」，规则支持参数级匹配" },
  { key: "agent", name: "Agent", sub: "模型、自主程度、预算、主动触发" },
  { key: "mcp", name: "MCP", sub: "接入外部 MCP 服务器：stdio 子进程或 Streamable HTTP，工具按需加载" },
  { key: "general", name: "通用", sub: "启动、外观、快捷键" },
  { key: "data", name: "数据", sub: "目录、占用、导出、备份" },
];
/** 当前页签名字与副标题：v0.87 起按界面语言即时切（TABS 里的中文只给权限/Agent/MCP/数据等未翻译页兜底）。 */
const meta = computed(() => {
  const tb = TABS.find((x) => x.key === tab.value)!;
  const name = tr("st.tab." + tb.key);
  const sub = tr("st.tab." + tb.key + ".sub");
  return { key: tb.key, name: name === "st.tab." + tb.key ? tb.name : name, sub: sub === "st.tab." + tb.key + ".sub" ? tb.sub : sub };
});

// 版本号只有一个来源：后端 app_info（Cargo.toml 的 CARGO_PKG_VERSION）。
// 写死在模板里的「0.1.0」会随着每次发版变成谎话。
const appVersion = ref("");
async function loadVersion(): Promise<void> {
  try {
    appVersion.value = (await invoke<{ version: string }>("app_info")).version;
  } catch {
    appVersion.value = "";
  }
}

/** 按分组切好，模板里直接两层循环；44 行每次渲染都重新 filter 一遍没必要。 */
const grouped = computed(() =>
  TOOL_GROUPS.map((g) => ({ ...g, tools: TOOLS.filter((t) => t.group === g.key) })).filter((g) => g.tools.length),
);

const seg: { k: Perm; label: string }[] = [
  { k: "auto", label: PERM_LABEL.auto },
  { k: "ask", label: PERM_LABEL.ask },
  { k: "deny", label: PERM_LABEL.deny },
];

// ---- 日程时刻 ----
// 「08:30 可改」得真的能改（AGENT §15.2）。时刻存在后端，改完让后端重算下次时间，
// 而不是前端自己拼一个「明天 08:30」把话说圆。
interface SchedRow {
  key: string;
  at: string;
  enabled: boolean;
  fired_today: boolean;
  next_at: number;
  today: boolean;
}
const sched = ref<SchedRow[]>([]);
const schedSay = ref("");

async function loadSched(): Promise<void> {
  try {
    sched.value = await invoke<SchedRow[]>("sched_info");
  } catch {
    sched.value = [];
  }
}

async function setSchedAt(key: string, at: string): Promise<void> {
  if (!at) return;
  try {
    await invoke("sched_set", { key, at });
    await loadSched();
    schedSay.value = `下次 ${at}`;
    window.setTimeout(() => (schedSay.value = ""), 1800);
  } catch (e) {
    schedSay.value = String(e);
  }
}

function nextOf(r: SchedRow): string {
  if (!r.enabled) return "已关";
  if (r.fired_today) return "今天已跑";
  return r.today ? `今天 ${r.at}` : `明天 ${r.at}`;
}

// ---- 模型页：接哪个接口、用哪个模型（ARCHITECTURE §17.2）----
// 引导第 1 步之后，改配置的唯一入口就在这儿。以前只有引导能填，
// 填错了 / 想换一家，只能「重跑引导」——那会把别的答案也重新问一遍。
const PROVIDERS = [
  { key: "deepseek", name: "DeepSeek", note: "官方 API，国内直连", base: "https://api.deepseek.com", model: "deepseek-chat" },
  { key: "openai", name: "OpenAI", note: "需代理", base: "https://api.openai.com/v1", model: "gpt-4o-mini" },
  { key: "ollama", name: "本地 Ollama", note: "不联网，慢一点", base: "http://127.0.0.1:11434/v1", model: "qwen2.5" },
  { key: "custom", name: "自定义端点", note: "任何 OpenAI 兼容", base: "", model: "" },
];
const modelCfg = ref<ModelCfgState | null>(null);
const mProvider = ref("deepseek");
const mBase = ref("");
const mModel = ref("");
const mKey = ref("");
const mShowKey = ref(false);
const mTesting = ref(false);
const mTest = ref<ModelTestResult | null>(null);
const mSay = ref("");
let mSayTimer = 0;

function modelToast(msg: string) {
  mSay.value = msg;
  clearTimeout(mSayTimer);
  mSayTimer = window.setTimeout(() => (mSay.value = ""), 2400);
}

async function loadModel(): Promise<void> {
  try {
    const c = await invoke<ModelCfgState>("model_get");
    modelCfg.value = c;
    if (c.provider) mProvider.value = c.provider;
    mBase.value = c.base_url;
    mModel.value = c.model;
    mTest.value = null;
  } catch {
    modelCfg.value = null;
  }
}

function pickProvider(p: (typeof PROVIDERS)[number]): void {
  mProvider.value = p.key;
  if (p.base) mBase.value = p.base;
  if (p.model) mModel.value = p.model;
  mTest.value = null;
  void saveModel(true);
}

/** 写配置。mode=true 时是选服务商触发的静默保存，不打 toast。
 *  Key 只在输入框里非空时传；空着 = 不动已有那把（与引导同一口径）。 */
async function saveModel(silent = false): Promise<void> {
  try {
    const c = await invoke<ModelCfgState>("model_set", {
      provider: mProvider.value,
      base_url: mBase.value,
      model: mModel.value,
      api_key: mKey.value ? mKey.value : null,
    });
    modelCfg.value = c;
    if (mKey.value) mKey.value = "";
    bumpModel();
    if (!silent) modelToast("已保存 · 标题栏胶囊会跟着变");
  } catch (e) {
    modelToast(`保存失败：${String(e).replace(/^Error:\s*/, "")}`);
  }
}

async function clearKey(): Promise<void> {
  try {
    const c = await invoke<ModelCfgState>("model_set", {
      provider: mProvider.value,
      base_url: mBase.value,
      model: mModel.value,
      api_key: "",
    });
    modelCfg.value = c;
    mKey.value = "";
    mTest.value = null;
    bumpModel();
    modelToast("已清掉 API Key");
  } catch (e) {
    modelToast(`清除失败：${String(e).replace(/^Error:\s*/, "")}`);
  }
}

/** 能不能看图。auto = 按模型名猜（gpt-4o / claude / gemini / *-vl 等开，其余关）。 */
async function setVision(mode: "auto" | "on" | "off"): Promise<void> {
  try {
    const c = await invoke<ModelCfgState>("model_set_vision", { mode });
    modelCfg.value = c;
    bumpModel();
  } catch (e) {
    modelToast(`保存失败：${String(e).replace(/^Error:\s*/, "")}`);
  }
}

async function testModel(): Promise<void> {
  if (mTesting.value) return;
  mTesting.value = true;
  mTest.value = null;
  try {
    // 先落库再测：model_test 读的是库里那份，不是输入框里的草稿。
    await saveModel(true);
    mTest.value = await invoke<ModelTestResult>("model_test");
    // model_test 返回的是测试结果，不是配置；h5 上的「上次测通 / 没连上」读的是库里那份，得重取。
    try {
      modelCfg.value = await invoke<ModelCfgState>("model_get");
    } catch {
      /* 结果已经在 mTest 里了，重取失败不拦 */
    }
    bumpModel();
  } catch (e) {
    mTest.value = {
      ok: false,
      latency_ms: 0,
      supports_tools: false,
      error_kind: "unknown",
      message: String(e).replace(/^Error:\s*/, ""),
    };
  } finally {
    mTesting.value = false;
  }
}

const modelState = computed(() => {
  const c = modelCfg.value;
  if (!c) return "读取中…";
  if (!c.has_key) return "还没填 API Key";
  if (c.last_ok === true) return `上次测通 · ${c.last_ms ?? 0} ms`;
  if (c.last_ok === false) return "上次没连上";
  return "还没测过";
});

// ---- 数据页 ----
interface Stats {
  data_dir: string;
  db_path: string;
  db_bytes: number;
  icons_bytes: number;
  notes: number;
  todos: number;
  /** v0.55：长期记忆条数（memory 表全部行：核心 + 归档 + 候选）。 */
  memory: number;
  apps: number;
  clips: number;
  portable: boolean;
}
const stats = ref<Stats | null>(null);
/** v0.56：上一次导出的回执（路径 / 大小 / 条数）；null = 还没导出过或文件已不在。 */
const exportInfo = ref<ExportInfo | null>(null);
/** v0.58：导入（从 helm-export JSON 回写）。importAsk 是两段式确认：第一下只变成「确认导入？」，第二下才真的调后端。 */
const importAsk = ref(false);
const importBusy = ref(false);
/** 最近一次成功导入的回执（来源 / 写回条数 / 导入前的自动安全快照）。只在这次打开设置期间显示。 */
const importResult = ref<ImportResult | null>(null);
const busy = ref("");
const say = ref("");
let sayTimer = 0;

// ---- 授权目录 / 回收站（file.* 工具的面） ----
interface RootInfo {
  path: string;
  builtin: boolean;
}
interface TrashItem {
  id: number;
  original_path: string;
  name: string;
  kind: string;
  size: number;
  created_at: number;
}
const roots = ref<RootInfo[]>([]);
const suggestions = ref<string[]>([]);
const trash = ref<TrashItem[]>([]);
const newRoot = ref("");
const rootsBusy = ref(false);

async function loadRoots() {
  try {
    roots.value = await invoke<RootInfo[]>("files_roots");
    suggestions.value = await invoke<string[]>("files_suggest_roots");
  } catch (e) {
    toast(`读取授权目录失败：${e}`);
  }
}

async function addRoot(p: string) {
  const path = p.trim();
  if (!path) return;
  rootsBusy.value = true;
  try {
    roots.value = await invoke<RootInfo[]>("files_add_root", { path });
    newRoot.value = "";
    toast("已加入授权目录");
  } catch (e) {
    toast(`加不进授权目录：${e}`);
  } finally {
    rootsBusy.value = false;
  }
}

async function removeRoot(p: string) {
  rootsBusy.value = true;
  try {
    roots.value = await invoke<RootInfo[]>("files_remove_root", { path: p });
    toast("已取消授权");
  } catch (e) {
    toast(`取消授权失败：${e}`);
  } finally {
    rootsBusy.value = false;
  }
}

async function loadTrash() {
  try {
    trash.value = await invoke<TrashItem[]>("files_trash_list");
  } catch (e) {
    toast(`读取回收站失败：${e}`);
  }
}

async function restoreTrash(t: TrashItem) {
  try {
    const p = await invoke<string>("files_trash_restore", { id: t.id });
    toast(`已还原到 ${p}`);
    await loadTrash();
  } catch (e) {
    toast(`还原失败：${e}`);
  }
}

async function deleteTrash(t: TrashItem) {
  try {
    await invoke("files_trash_delete", { id: t.id });
    await loadTrash();
  } catch (e) {
    toast(`彻底删掉失败：${e}`);
  }
}

async function clearTrash() {
  try {
    const n = await invoke<number>("files_trash_clear");
    toast(n ? `清掉了 ${n} 项` : "回收站本来就是空的");
    await loadTrash();
  } catch (e) {
    toast(`清空回收站失败：${e}`);
  }
}

// ---- shell 允许列表（shell.run / shell.job 的面） ----
interface ShellAllow {
  expr: string;
  builtin: boolean;
}
const shellAllow = ref<ShellAllow[]>([]);
const newAllow = ref("");
const allowBusy = ref(false);

async function loadShellAllow() {
  try {
    shellAllow.value = await invoke<ShellAllow[]>("shell_allow_get");
  } catch (e) {
    toast(`读取 shell 允许列表失败：${e}`);
  }
}

async function addShellAllow() {
  const expr = newAllow.value.trim();
  if (!expr) return;
  allowBusy.value = true;
  try {
    shellAllow.value = await invoke<ShellAllow[]>("shell_allow_add", { expr });
    newAllow.value = "";
    toast("已加入 shell 允许列表");
  } catch (e) {
    toast(`加不进允许列表：${e}`);
  } finally {
    allowBusy.value = false;
  }
}

async function removeShellAllow(expr: string) {
  allowBusy.value = true;
  try {
    shellAllow.value = await invoke<ShellAllow[]>("shell_allow_remove", { expr });
    toast("已从允许列表移除");
  } catch (e) {
    toast(`移除失败：${e}`);
  } finally {
    allowBusy.value = false;
  }
}

// ---- 本会话已放行（v0.69） ----
// 审批卡上点「本会话总是允许」只记在 Rust 进程内存里（Agent.allowed，不落库）；
// 以前这里看不到它，想撤回也没入口。这一段把名单摆出来：撤一个、全清空，
// 撤销后下一次调用会重新问。只列已经接上真实命令的工具，目录里没接线的名字
// 也照列（用工具名本身当说明），不让名单看起来像丢了。
const sessionAllows = ref<string[]>([]);
const sessionBusy = ref(false);
const sessionAsk = ref(false);
let sessionAskTimer = 0;
const TOOL_BY_NAME = new Map(TOOLS.map((t) => [t.name, t]));
function toolLabel(name: string): string {
  return TOOL_BY_NAME.get(name)?.desc ?? "这个工具不在目录里（可能是 MCP 或技能带来的）";
}
async function loadSessionAllows() {
  try {
    sessionAllows.value = await invoke<string[]>("agent_session_allows");
  } catch (e) {
    toast(`读取本会话放行失败：${e}`);
  }
}
async function revokeSessionAllow(name: string) {
  if (sessionBusy.value) return;
  sessionBusy.value = true;
  try {
    const n = await invoke<number>("agent_session_revoke", { name });
    await loadSessionAllows();
    sessionAsk.value = false;
    toast(n ? `已撤销「${name}」的本会话放行 · 下次会重新问` : `「${name}」已经不在放行名单里`);
  } catch (e) {
    toast(`撤销失败：${e}`);
  } finally {
    sessionBusy.value = false;
  }
}
async function doRevokeAllSession() {
  if (sessionBusy.value) return;
  sessionBusy.value = true;
  clearTimeout(sessionAskTimer);
  sessionAsk.value = false;
  try {
    const n = await invoke<number>("agent_session_revoke");
    await loadSessionAllows();
    toast(n ? `已清空本会话放行（${n} 个工具）` : "本会话还没有放行过任何工具");
  } catch (e) {
    toast(`清空失败：${e}`);
  } finally {
    sessionBusy.value = false;
  }
}
function askRevokeAllSession() {
  if (sessionBusy.value || !sessionAllows.value.length) return;
  if (!sessionAsk.value) {
    sessionAsk.value = true;
    clearTimeout(sessionAskTimer);
    sessionAskTimer = window.setTimeout(() => (sessionAsk.value = false), 4000);
    return;
  }
  void doRevokeAllSession();
}

// ---- 始终允许（v0.79，PRODUCT §14.4） ----
// 审批卡上点「始终允许」→ Rust 把工具名写回 pref.v1.always，跨任务、跨重启都有效；
// 这里把名单摆出来，点「撤销」即删（下一次调用重新问）。删光就消失。
const alwaysAllows = ref<string[]>([]);
const alwaysBusy = ref(false);
const alwaysAsk = ref(false);
let alwaysAskTimer = 0;
async function loadAlwaysAllows() {
  try {
    alwaysAllows.value = await invoke<string[]>("agent_always_list");
  } catch (e) {
    toast(`读取始终允许失败：${e}`);
  }
}
/** 逐工具行里显示的权限（v0.79）：在「始终允许」名单里且没写显式覆盖时，
 *  后端按自动放行——这一行也要如实显示「自动」，否则用户会以为它还每次问。
 *  点「询问」时强制写下显式覆盖，逐工具设置优先于始终允许（Rust perm_of）。 */
function permShown(name: string): Perm {
  if (alwaysAllows.value.includes(name)) return prefs.perms[name] ?? "auto";
  return permOf(name);
}
function pickPerm(name: string, p: Perm): void {
  setPerm(name, p, alwaysAllows.value.includes(name) && p !== "auto");
}
async function revokeAlways(name: string) {
  if (alwaysBusy.value) return;
  alwaysBusy.value = true;
  try {
    const n = await invoke<number>("agent_always_revoke", { name });
    await loadAlwaysAllows();
    alwaysAsk.value = false;
    toast(n ? `已撤销「${name}」的始终允许 · 下次会重新问` : `「${name}」已经不在始终允许里`);
  } catch (e) {
    toast(`撤销失败：${e}`);
  } finally {
    alwaysBusy.value = false;
  }
}
async function doClearAlways() {
  if (alwaysBusy.value) return;
  alwaysBusy.value = true;
  clearTimeout(alwaysAskTimer);
  alwaysAsk.value = false;
  try {
    const n = await invoke<number>("agent_always_revoke");
    await loadAlwaysAllows();
    toast(n ? `已清空始终允许（${n} 个工具）` : "还没有始终允许过任何工具");
  } catch (e) {
    toast(`清空失败：${e}`);
  } finally {
    alwaysBusy.value = false;
  }
}
function askClearAlways() {
  if (alwaysBusy.value || !alwaysAllows.value.length) return;
  if (!alwaysAsk.value) {
    alwaysAsk.value = true;
    clearTimeout(alwaysAskTimer);
    alwaysAskTimer = window.setTimeout(() => (alwaysAsk.value = false), 4000);
    return;
  }
  void doClearAlways();
}

// ---- 参数级规则（ARCHITECTURE §16.5） ----
// 规则和逐工具设置一起存进 pref.v1 的 rules 数组，后端 prefs_of 读同一份。
const newRule = ref("");
const newRuleFx = ref<RuleEffect>("ask");
const ruleSeg: { k: RuleEffect; label: string }[] = [
  { k: "allow", label: "允许" },
  { k: "ask", label: "询问" },
  { k: "deny", label: "拒绝" },
];
const ruleHint = computed(() => {
  if (!newRule.value.trim()) return { ok: false, msg: "例：shell.run(git push:*) · file.read(~/.ssh/**) · window.focus" };
  if (!validRulePattern(newRule.value)) return { ok: false, msg: "格式：工具名，或 工具名(参数模式)；括号里可用 | 和 *，工具名要是目录里的" };
  return { ok: true, msg: "格式对，加入后下一条指令就按它判" };
});

function addPrefRule() {
  const p = newRule.value.trim();
  if (!validRulePattern(p)) {
    toast("规则格式不对：工具名 或 工具名(参数模式)");
    return;
  }
  if (!addRule(p, newRuleFx.value)) {
    toast("规则最多 50 条，或者格式不认");
    return;
  }
  newRule.value = "";
  toast("已加入规则：" + p);
}

function ruleLabel(fx: RuleEffect): string {
  return fx === "allow" ? "允许" : fx === "ask" ? "询问" : "拒绝";
}

function when(ms: number): string {
  try {
    return new Date(ms).toLocaleString();
  } catch {
    return "";
  }
}

function toast(msg: string) {
  say.value = msg;
  clearTimeout(sayTimer);
  sayTimer = window.setTimeout(() => (say.value = ""), 2400);
}

function mb(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}

async function loadStats() {
  try {
    stats.value = await invoke<Stats>("settings_stats");
  } catch (e) {
    toast(`读取占用失败：${e}`);
  }
}

// ---- 清空记忆（v0.55，对应原型设置页「清空记忆」） ----
/** 第一下把按钮变成「确认清空？」，5 秒不点自动退回；第二下才真的调后端。
 *  清空是硬删除（不进回收站、不可撤销），所以不适合点一下就执行。 */
const memoryAsk = ref(false);
const memoryBusy = ref(false);
let memoryAskTimer = 0;
function askClearMemory() {
  if (memoryBusy.value) return;
  if (!memoryAsk.value) {
    memoryAsk.value = true;
    clearTimeout(memoryAskTimer);
    memoryAskTimer = window.setTimeout(() => (memoryAsk.value = false), 5000);
    return;
  }
  clearTimeout(memoryAskTimer);
  memoryAsk.value = false;
  void doClearMemory();
}
async function doClearMemory() {
  memoryBusy.value = true;
  try {
    const n = await invoke<number>("memory_clear");
    toast(n ? `已清空 ${n} 条记忆 · 笔记与待办未动` : "记忆本来就是空的");
    await loadStats();
  } catch (e) {
    toast(`清空记忆失败：${e}`);
  } finally {
    memoryBusy.value = false;
  }
}

/** 回执里各类数据的条数，用一行短摘要显示（只列非零项）。 */
function exportBrief(info: ExportInfo): string {
  const c = info.counts;
  const parts: string[] = [];
  if (c.notes) parts.push(`笔记 ${c.notes}`);
  if (c.todos) parts.push(`待办 ${c.todos}`);
  if (c.events) parts.push(`日程 ${c.events}`);
  if (c.memory) parts.push(`记忆 ${c.memory}`);
  if (c.folders) parts.push(`文件夹 ${c.folders}`);
  if (c.tags) parts.push(`标签 ${c.tags}`);
  if (c.apps) parts.push(`速达 ${c.apps}`);
  return parts.length ? parts.join(" · ") : "里面还没有数据";
}

/** 导出时刻：今年只显示月日与时分，跨年带年份。 */
function exportWhen(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  const yr = d.getFullYear() !== new Date().getFullYear() ? `${d.getFullYear()}年` : "";
  return `${yr}${d.getMonth() + 1}月${d.getDate()}日 ${p(d.getHours())}:${p(d.getMinutes())}`;
}

async function loadLastExport() {
  try {
    exportInfo.value = await invoke<ExportInfo | null>("settings_export_last");
  } catch {
    // 读不到回执不影响导出本身；界面就当没有上一次导出。
    exportInfo.value = null;
  }
}

async function doExport() {
  busy.value = "export";
  try {
    const info = await invoke<ExportInfo>("settings_export");
    exportInfo.value = info;
    toast(`已导出 ${exportBrief(info)} · 见下方路径`);
    await loadStats();
  } catch (e) {
    toast(`导出失败：${e}`);
  } finally {
    busy.value = "";
  }
}

async function reveal(p: string) {
  try {
    await invoke("settings_reveal", { path: p });
  } catch (e) {
    toast(`打不开：${e}`);
  }
}

// ---- v0.58：从 helm-export JSON 回写导入 ----
// 选文件：不引入原生对话框插件，用隐藏的 <input type="file" accept=".json,application/json"> 读文字，
// 把内容交给后端（json_text），这样导出的文件放在哪里都行；回执里的 path 是文件名。
const importFileEl = ref<HTMLInputElement | null>(null);
let importAskTimer = 0;
function askImport() {
  if (importBusy.value) return;
  if (!importAsk.value) {
    importAsk.value = true;
    clearTimeout(importAskTimer);
    importAskTimer = window.setTimeout(() => (importAsk.value = false), 6000);
    return;
  }
  clearTimeout(importAskTimer);
  importAsk.value = false;
  importFileEl.value?.click();
}

/** 选好文件后读成文字交给后端；选同一个文件第二次也要能触发 change（清空 value）。 */
async function onImportFile(e: Event) {
  const el = e.target as HTMLInputElement;
  const f = el.files && el.files[0];
  el.value = "";
  if (!f) return;
  if (f.size > 32 * 1024 * 1024) {
    toast("导入失败：文件太大（超过 32 MB）");
    return;
  }
  importBusy.value = true;
  try {
    const text = await f.text();
    const res = await invoke<ImportResult>("settings_import", { json_text: text, path: f.name });
    importResult.value = res;
    toast(`已导入：${importBrief(res.counts)} · 导入前已自动备份`);
    await Promise.all([loadStats(), loadBackups()]);
  } catch (err) {
    toast(`导入失败：${err}`);
  } finally {
    importBusy.value = false;
  }
}

/** 导入回执的条数摘要：只列非零项。 */
function importBrief(c: ImportResult["counts"]): string {
  const parts: string[] = [];
  if (c.notes) parts.push(`笔记 ${c.notes}`);
  if (c.todos) parts.push(`待办 ${c.todos}`);
  if (c.events) parts.push(`日程 ${c.events}`);
  if (c.memory) parts.push(`记忆 ${c.memory}`);
  if (c.folders) parts.push(`文件夹 ${c.folders}`);
  if (c.tags) parts.push(`标签 ${c.tags}`);
  if (c.apps) parts.push(`速达 ${c.apps}`);
  return parts.length ? parts.join(" · ") : "里面没有数据";
}

// ---- 整目录备份与恢复（v0.47） ----
interface BackupItem {
  name: string;
  path: string;
  bytes: number;
  created_at: number;
  kind: string;
  app_version: string;
  counts: { notes: number; todos: number; apps: number; clips: number } | null;
  valid: boolean;
  error: string | null;
}
interface RestoreNote {
  at: number;
  ok: boolean;
  from: string;
  message: string;
  old_kept: string | null;
  safety: string | null;
}
const backups = ref<BackupItem[]>([]);
const backupDir = ref("");
const lastRestore = ref<RestoreNote | null>(null);
/** 哪一份备份正在等第二次点击确认。恢复会覆盖数据，不能一点就干。 */
const restoreAsk = ref("");
/** 正在暂存/重启的那一份（restoreAsk 在第二下点击时已清空，进度文案得另记）。 */
const restoreAsking = ref("");
const restoreBusy = ref(false);
let restoreAskTimer = 0;

async function loadBackups() {
  try {
    const r = await invoke<{ dir: string; items: BackupItem[]; last_restore: RestoreNote | null }>("backup_list");
    backups.value = r.items;
    backupDir.value = r.dir;
    lastRestore.value = r.last_restore;
  } catch (e) {
    toast(`读备份列表失败：${e}`);
  }
}

async function doBackup() {
  if (busy.value) return;
  busy.value = "backup";
  try {
    const item = await invoke<BackupItem>("backup_create");
    toast(`已备份 · ${mb(item.bytes)}`);
    await loadBackups();
  } catch (e) {
    toast(`备份失败：${e}`);
  } finally {
    busy.value = "";
  }
}

/** 第一下只把按钮变成「确认恢复」（6 秒不点自动退回）；第二下才真的调后端。 */
function askRestore(b: BackupItem) {
  if (!b.valid || restoreBusy.value) return;
  if (restoreAsk.value !== b.path) {
    restoreAsk.value = b.path;
    clearTimeout(restoreAskTimer);
    restoreAskTimer = window.setTimeout(() => (restoreAsk.value = ""), 6000);
    return;
  }
  clearTimeout(restoreAskTimer);
  restoreAsk.value = "";
  void doRestore(b);
}

async function doRestore(b: BackupItem) {
  restoreBusy.value = true;
  restoreAsking.value = b.path;
  try {
    await invoke("backup_restore", { path: b.path });
    // 正常情况后端暂存完就重启进程，这个 Promise 不会返回；万一返回了，就告诉用户还差重启。
    restoreBusy.value = false;
    restoreAsking.value = "";
    toast("恢复已准备好，请重新打开 Helm 完成替换");
  } catch (e) {
    restoreBusy.value = false;
    restoreAsking.value = "";
    toast(`恢复失败：${e}`);
    await loadBackups();
  }
}

// ---- 通用页：开机启动是真的写注册表，所以要走命令而不是偏好 ----
const autostart = ref(false);
const autostartBusy = ref(false);

// v0.82：窗口记忆（全屏启动壳）。读后端真实窗口状态，不靠前端猜。
const winState = ref<WinStateView | null>(null);
const winText = computed(() => (winState.value ? frameSummary(winState.value, isEn()) : null));
const winBusy = ref(false);
async function loadWinState() {
  try {
    winState.value = await invoke<WinStateView>("window_state");
  } catch {
    winState.value = null;
  }
}
async function toggleFullscreenNow() {
  if (winBusy.value) return;
  winBusy.value = true;
  try {
    await invoke<boolean>("window_set_fullscreen");
    await loadWinState();
  } catch (e) {
    toast(tr("st.t.fsFail", { err: String(e) }));
  } finally {
    winBusy.value = false;
  }
}

async function loadAutostart() {
  try {
    autostart.value = await invoke<boolean>("autostart_get");
  } catch {
    autostart.value = false;
  }
}

// v0.84：开关同时回写托盘勾选与悬停提示（后端 tray::apply_autostart），所以成功后再读一次托盘确认。
async function toggleAutostart(on: boolean) {
  autostartBusy.value = true;
  try {
    autostart.value = await invoke<boolean>("autostart_set", { on });
    toast(autostart.value ? tr("st.t.autoOn") : tr("st.t.autoOff"));
  } catch (e) {
    toast(tr("st.t.setFail", { err: String(e) }));
    await loadAutostart();
  } finally {
    autostartBusy.value = false;
  }
  void loadTray();
}

// ---- v0.84：托盘与全局呼出（真状态，不靠前端猜） ----
type HotkeyStateView = {
  global_registered: boolean;
  global_enabled: boolean;
  global_error: string | null;
  global_shortcut: string;
  snip_registered: boolean;
  snip_shortcut: string;
  paste_registered: boolean;
  paste_shortcut: string;
  autostart: boolean;
};
type TrayItemView = { id: string; text: string; kind: string; checked: boolean | null };
type TrayInfoView = { present: boolean; tooltip: string; autostart: boolean; items: TrayItemView[] };
const hk = ref<HotkeyStateView | null>(null);
const hkBusy = ref(false);
const tray = ref<TrayInfoView | null>(null);
/** 呼出键这一行的一句话人话说明：注册上了 / 偏好开着但被占用 / 关掉了。 */
const hkText = computed(() => {
  const h = hk.value;
  if (!h) return tr("st.g.reading");
  if (h.global_registered) return tr("st.hk.registered");
  if (h.global_enabled) return h.global_error ? tr("st.hk.notReg", { err: h.global_error }) : tr("st.hk.notRegNoErr");
  return tr("st.hk.off");
});
async function loadHotkey() {
  try {
    hk.value = await invoke<HotkeyStateView>("hotkey_state");
  } catch {
    hk.value = null;
  }
}
async function loadTray() {
  try {
    tray.value = await invoke<TrayInfoView>("tray_state");
    autostart.value = tray.value.autostart;
  } catch {
    tray.value = null;
  }
}
async function toggleHotkey(on: boolean) {
  if (hkBusy.value) return;
  hkBusy.value = true;
  try {
    hk.value = await invoke<HotkeyStateView>("hotkey_set_global", { on });
    if (on) {
      if (hk.value.global_registered) toast(tr("st.t.hkOn"));
      else if (hk.value.global_error) toast(hk.value.global_error);
    } else if (!hk.value.global_enabled) {
      // 关掉后 global_registered 必然是 false，不能用它判断成功；以偏好是否真的写成「关」为准。
      toast(tr("st.t.hkOff"));
    } else if (hk.value.global_error) {
      toast(hk.value.global_error);
    }
  } catch (e) {
    toast(String(e));
    await loadHotkey();
  } finally {
    hkBusy.value = false;
  }
  void loadTray();
}


// ---- v0.85：自动更新（签名清单 + 安装包校验） ----
type UpdateStateView = {
  feed: string;
  current: string;
  latest: string;
  url: string;
  sha256: string;
  available: boolean;
  downloaded: boolean;
  path: string | null;
  bytes: number;
  checked_at: number;
  note: string;
};
const upd = ref<UpdateStateView | null>(null);
const updFeed = ref("");
const updBusy = ref(false);
const updErr = ref("");
const updLoaded = ref(false);
const updFeedDirty = computed(() => updFeed.value.trim() !== (upd.value?.feed || ""));
async function loadUpdate() {
  try {
    const st = await invoke<UpdateStateView>("update_state");
    upd.value = st;
    // 只在第一次读到时回填输入框：别把用户正在打的字冲掉。
    if (!updLoaded.value) {
      updLoaded.value = true;
      updFeed.value = st.feed || "";
    }
  } catch (e) {
    updErr.value = String(e);
  }
}
async function saveUpdateFeed() {
  if (updBusy.value) return;
  updBusy.value = true;
  updErr.value = "";
  try {
    const feed = await invoke<string>("update_set_feed", { feed: updFeed.value });
    updFeed.value = feed;
    if (upd.value) upd.value = { ...upd.value, feed };
    toast(feed ? tr("st.t.updSaved") : tr("st.t.updCleared"));
  } catch (e) {
    updErr.value = String(e);
    toast(tr("st.t.saveFail", { err: String(e) }));
  } finally {
    updBusy.value = false;
  }
}
async function checkUpdate() {
  if (updBusy.value) return;
  updBusy.value = true;
  updErr.value = "";
  try {
    const st = await invoke<UpdateStateView>("update_check");
    upd.value = st;
    toast(st.note || (st.available ? tr("st.t.updNew") : tr("st.t.updLatest")));
  } catch (e) {
    updErr.value = String(e);
    toast(tr("st.t.updCheckFail", { err: String(e) }));
  } finally {
    updBusy.value = false;
  }
}

// ---- v0.88：云同步（E2E 加密快照） ----
type SyncCountsView = { notes: number; todos: number; events: number; memory: number; folders: number; tags: number; apps: number; settings: number };
type SyncRemoteView = { path: string; bytes: number; created_at: number; device: string; app_version: string; modified_at: number; counts: SyncCountsView | null };
type SyncLastView = { action: string; at: number; bytes: number; created_at: number; device: string; counts: SyncCountsView | null; safety?: string | null };
type SyncStateView = { dir: string; resolved: string; remote: SyncRemoteView | null; last: SyncLastView | null; problem?: string | null };
const syncSt = ref<SyncStateView | null>(null);
const syncDir = ref("");
const syncPass = ref("");
const syncBusy = ref<"push" | "pull" | "" | null>(null);
const syncErr = ref("");
const syncLoaded = ref(false);
const syncDirDirty = computed(() => syncDir.value.trim() !== (syncSt.value?.dir || ""));
function syncWhen(ts: number): string {
  if (!ts) return "";
  const d = new Date(ts);
  const p2 = (n: number) => String(n).padStart(2, "0");
  return d.getFullYear() + "-" + p2(d.getMonth() + 1) + "-" + p2(d.getDate()) + " " + p2(d.getHours()) + ":" + p2(d.getMinutes());
}
const syncCountsText = computed(() => {
  const c = syncSt.value?.remote?.counts;
  if (!c) return "";
  return tr("st.g.sync.counts", { notes: c.notes, todos: c.todos, events: c.events, memory: c.memory, folders: c.folders, tags: c.tags, apps: c.apps });
});
async function loadSync() {
  try {
    const st = await invoke<SyncStateView>("sync_state");
    syncSt.value = st;
    if (!syncLoaded.value) {
      syncLoaded.value = true;
      syncDir.value = st.dir || "";
    }
  } catch (e) {
    syncErr.value = String(e);
  }
}
async function saveSyncDir() {
  if (syncBusy.value) return;
  syncBusy.value = "push";
  syncErr.value = "";
  try {
    const st = await invoke<SyncStateView>("sync_set_dir", { dir: syncDir.value });
    syncSt.value = st;
    syncDir.value = st.dir || "";
    toast(st.dir ? tr("st.t.syncDirSet") : tr("st.t.syncDirDefault"));
  } catch (e) {
    syncErr.value = String(e);
    toast(tr("st.t.saveFail", { err: String(e) }));
  } finally {
    syncBusy.value = "";
  }
}
async function syncPush() {
  if (syncBusy.value) return;
  syncBusy.value = "push";
  syncErr.value = "";
  try {
    const st = await invoke<SyncStateView>("sync_push", { pass: syncPass.value });
    syncSt.value = st;
    toast(tr("st.t.syncPushed", { n: st.remote?.bytes ?? st.last?.bytes ?? 0 }));
  } catch (e) {
    syncErr.value = String(e);
    toast(tr("st.t.syncPushFail", { err: String(e) }));
  } finally {
    syncBusy.value = "";
  }
}
async function syncPull() {
  if (syncBusy.value) return;
  syncBusy.value = "pull";
  syncErr.value = "";
  try {
    const st = await invoke<SyncStateView>("sync_pull", { pass: syncPass.value });
    syncSt.value = st;
    window.dispatchEvent(new CustomEvent("helm:data-imported"));
    toast(tr("st.t.syncPulled", { n: st.last?.counts?.notes ?? 0 }));
  } catch (e) {
    syncErr.value = String(e);
    toast(tr("st.t.syncPullFail", { err: String(e) }));
  } finally {
    syncBusy.value = "";
  }
}
// ---- 手机看板（v0.92）：局域网只读快照 ----
type MobileStateView = { on: boolean; running: boolean; port: number; token: string; url: string | null; base: string | null; urls: string[]; error: string | null; started_at: number };
const mob = ref<MobileStateView | null>(null);
const mobBusy = ref(false);
const mobErr = ref("");
const mobPort = ref("");
let mobQrSvg = "";
/** 画二维码：qr 库把 URL（含 #t=口令）编成模块矩阵，生成 SVG 供手机扫。生成失败给空串。 */
function mobileQr(text: string): string {
  if (!text) return "";
  try {
    const qr = qrcode(0, "M");
    qr.addData(text, "Byte");
    qr.make();
    return qr.createSvgTag({ cellSize: 4, margin: 2, scalable: true });
  } catch {
    return "";
  }
}
async function loadMobile() {
  try {
    const st = await invoke<MobileStateView>("mobile_state");
    mob.value = st;
    mobPort.value = String(st.port || "");
    mobErr.value = st.error || "";
    mobQrSvg = st.running && st.url ? mobileQr(st.url) : "";
  } catch (e) {
    mobErr.value = String(e);
  }
}
async function toggleMobile(on: boolean) {
  if (mobBusy.value) return;
  mobBusy.value = true;
  mobErr.value = "";
  try {
    const raw = mobPort.value.trim();
    const cur = mob.value?.port ?? 0;
    let use: number | undefined;
    if (on && raw !== String(cur)) {
      const port = Number(raw);
      if (!/^\d+$/.test(raw) || port < 1024 || port > 65535) {
        const msg = tr("st.g.mobile.badport");
        mobErr.value = msg;
        toast(tr("st.t.setFail", { err: msg }));
        mobPort.value = String(cur);
        return;
      }
      use = port;
    }
    const st = await invoke<MobileStateView>("mobile_set", { on, port: use });
    mob.value = st;
    mobPort.value = String(st.port || "");
    mobQrSvg = st.running && st.url ? mobileQr(st.url) : "";
    toast(on ? tr("st.t.mobOn") : tr("st.t.mobOff"));
  } catch (e) {
    mobErr.value = String(e);
    toast(tr("st.t.setFail", { err: String(e) }));
    await loadMobile();
  } finally {
    mobBusy.value = false;
  }
}
async function rotateMobile() {
  if (mobBusy.value) return;
  mobBusy.value = true;
  mobErr.value = "";
  try {
    const st = await invoke<MobileStateView>("mobile_rotate");
    mob.value = st;
    mobQrSvg = st.running && st.url ? mobileQr(st.url) : "";
    toast(tr("st.t.mobRot"));
  } catch (e) {
    mobErr.value = String(e);
    toast(tr("st.t.saveFail", { err: String(e) }));
  } finally {
    mobBusy.value = false;
  }
}
async function copyMobileUrl() {
  const u = mob.value?.url || "";
  if (!u) return;
  try {
    await navigator.clipboard.writeText(u);
    toast(tr("st.t.mobCopy"));
  } catch (e) {
    toast(tr("st.t.mobCopyFail", { err: String(e) }));
  }
}
// ---- MCP 服务器（v0.39，TOOLS §10）----
// 外部工具不是 Helm 原生的：它们按需加载（tool.search 命中才进 schema）、
// 服务器级权限单独存、调用结果一律标不可信且不进撤销账本。这一页只管「接哪几台、给多大权」。
const mcp = ref<McpServerView[]>([]);
const mcpLoaded = ref(false);
const mcpErr = ref("");
const mcpBusy = ref("");
/** null = 表单关着；"" = 新建；其它 = 正在编辑的那台（名字是主键，编辑时不能改）。 */
const mcpEdit = ref<string | null>(null);
const mcpForm = reactive({
  name: "",
  transport: "stdio" as "stdio" | "http",
  command: "",
  args: "",
  env: "",
  url: "",
  headers: "",
  timeout_ms: 60000,
  enabled: true,
});
const mcpOpen = ref<Record<string, boolean>>({});
const mcpConfirmRemove = ref("");

const MCP_PERMS: { k: string; label: string; title: string }[] = [
  { k: "", label: "默认", title: "全只读 → 自动；只要有一个可能改状态的工具 → 都要询问" },
  { k: "auto", label: "自动", title: "这台服务器的所有工具都放行，包括写工具" },
  { k: "ask", label: "询问", title: "每次调用都等你点头，只读工具也一样" },
  { k: "deny", label: "禁用", title: "工具对 Agent 不可见，也不能被搜到" },
];

async function loadMcp(): Promise<void> {
  mcpBusy.value = "list";
  mcpErr.value = "";
  try {
    mcp.value = await invoke<McpServerView[]>("mcp_list");
  } catch (e) {
    mcpErr.value = String(e);
  } finally {
    mcpLoaded.value = true;
    mcpBusy.value = "";
  }
}

function mcpKeyVal(obj: Record<string, string>): string {
  return Object.entries(obj)
    .map(([k, v]) => k + "=" + v)
    .join("\n");
}

function mcpResetForm(): void {
  mcpForm.name = "";
  mcpForm.transport = "stdio";
  mcpForm.command = "";
  mcpForm.args = "";
  mcpForm.env = "";
  mcpForm.url = "";
  mcpForm.headers = "";
  mcpForm.timeout_ms = 60000;
  mcpForm.enabled = true;
}

function mcpStartNew(): void {
  mcpResetForm();
  mcpEdit.value = "";
  mcpErr.value = "";
}

function mcpStartEdit(s: McpServerView): void {
  mcpForm.name = s.name;
  mcpForm.transport = s.transport === "http" ? "http" : "stdio";
  mcpForm.command = s.command;
  mcpForm.args = s.args.join("\n");
  mcpForm.env = mcpKeyVal(s.env);
  mcpForm.url = s.url;
  mcpForm.headers = mcpKeyVal(s.headers);
  mcpForm.timeout_ms = s.timeout_ms;
  mcpForm.enabled = s.enabled;
  mcpEdit.value = s.name;
}

function mcpCfgFromForm() {
  return {
    name: mcpForm.name.trim(),
    transport: mcpForm.transport,
    command: mcpForm.command.trim(),
    args: mcpForm.args,
    env: mcpForm.env,
    url: mcpForm.url.trim(),
    headers: mcpForm.headers,
    timeout_ms: Number(mcpForm.timeout_ms) || 60000,
    enabled: mcpForm.enabled,
  };
}

function mcpCfgOf(s: McpServerView, patch: Record<string, unknown> = {}) {
  return {
    name: s.name,
    transport: s.transport,
    command: s.command,
    args: s.args,
    env: s.env,
    url: s.url,
    headers: s.headers,
    timeout_ms: s.timeout_ms,
    enabled: s.enabled,
    ...patch,
  };
}

async function mcpSave(): Promise<void> {
  if (mcpBusy.value) return;
  mcpBusy.value = "save";
  mcpErr.value = "";
  try {
    const name = await invoke<string>("mcp_save", { cfg: mcpCfgFromForm() });
    mcpEdit.value = null;
    mcpResetForm();
    toast("已保存「" + name + "」");
    await loadMcp();
  } catch (e) {
    mcpErr.value = String(e);
    toast("保存失败：" + e);
  } finally {
    mcpBusy.value = "";
  }
}

async function mcpToggle(s: McpServerView): Promise<void> {
  if (mcpBusy.value) return;
  mcpBusy.value = "toggle:" + s.name;
  try {
    await invoke<string>("mcp_save", { cfg: mcpCfgOf(s, { enabled: !s.enabled }) });
    toast(s.enabled ? "已停用「" + s.name + "」" : "已启用「" + s.name + "」");
    await loadMcp();
  } catch (e) {
    toast("切换失败：" + e);
  } finally {
    mcpBusy.value = "";
  }
}

async function mcpTest(name: string): Promise<void> {
  if (mcpBusy.value) return;
  mcpBusy.value = "test:" + name;
  try {
    const v = await invoke<McpServerView>("mcp_test", { name });
    const i = mcp.value.findIndex((x) => x.name === name);
    if (i >= 0) mcp.value[i] = v;
    if (v.ok) toast("连通：" + v.tools.length + " 个工具 · " + v.latency_ms + " ms");
    else toast("没连上：" + (v.error ?? "原因不明"));
  } catch (e) {
    toast("测试失败：" + e);
  } finally {
    mcpBusy.value = "";
  }
}

async function mcpSetPerm(s: McpServerView, perm: string): Promise<void> {
  if (mcpBusy.value) return;
  mcpBusy.value = "perm:" + s.name;
  try {
    await invoke("mcp_set_perm", { name: s.name, perm });
    s.perm = perm || (s.tools.length > 0 && s.tools.every((t) => t.read_only) ? "auto" : "ask");
    s.perm_custom = perm !== "";
  } catch (e) {
    toast("改权限失败：" + e);
  } finally {
    mcpBusy.value = "";
  }
}

async function mcpRemove(s: McpServerView): Promise<void> {
  if (mcpBusy.value) return;
  if (mcpConfirmRemove.value !== s.name) {
    // 两步确认：第一次只是把按钮变成红的「再点一次」，5 秒后自动收回。
    mcpConfirmRemove.value = s.name;
    window.setTimeout(() => {
      if (mcpConfirmRemove.value === s.name) mcpConfirmRemove.value = "";
    }, 5000);
    return;
  }
  mcpBusy.value = "remove:" + s.name;
  mcpConfirmRemove.value = "";
  try {
    await invoke("mcp_remove", { name: s.name });
    if (mcpEdit.value === s.name) mcpEdit.value = null;
    toast("已删除「" + s.name + "」");
    await loadMcp();
  } catch (e) {
    toast("删除失败：" + e);
  } finally {
    mcpBusy.value = "";
  }
}

function mcpToolsShown(s: McpServerView): McpToolInfo[] {
  return mcpOpen.value[s.name] ? s.tools : s.tools.slice(0, 6);
}

function mcpStatus(s: McpServerView): { text: string; tone: "ok" | "bad" | "idle" } {
  if (!s.enabled) return { text: "已停用", tone: "idle" };
  if (!s.checked) return { text: "还没测过", tone: "idle" };
  if (s.ok) return { text: "连通 · " + s.latency_ms + " ms · " + s.tools.length + " 个工具", tone: "ok" };
  return { text: "连不上", tone: "bad" };
}

function mcpAllReadOnly(s: McpServerView): boolean {
  return s.tools.length > 0 && s.tools.every((t) => t.read_only);
}

watch(tab, (t) => {
  if (t === "mcp" && !mcpLoaded.value && mcpBusy.value !== "list") void loadMcp();
});

// 主题三档（v0.40）：存的是「偏好」，显示的是「此刻生效的皮肤」。
const THEMES: { k: Theme; p: string }[] = [
  { k: "system", p: "auto" },
  { k: "dark", p: "dark" },
  { k: "light", p: "light" },
];
const themeNow = computed(() => tr(resolvedTheme() === "light" ? "st.theme.now.light" : "st.theme.now.dark"));
/** 语言 row 的「现在 …」：用语言自己的名字写，不随界面翻译。 */
const langNow = computed(() => (i18n.locale === "en-US" ? "English" : "简体中文"));
function setLocalePref(code: Locale) {
  setPref("locale", code);
}

function onKey(e: KeyboardEvent) {
  // v0.82：Esc 分层。设置页是壳里最上面的一层浮层：这里只负责关掉设置本身，
  // 关完留在当前全屏/窗口态；等下一次（没有浮层时）再按 Esc，才由 TitleBar/App 退全屏。
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    emit("close");
  }
}

// ---- 通知（v0.73）：静默时段 / 打扰预算 / 被挡下保留天数（DESIGN §21.7） ----
interface NotifyStateView { quiet_from: string; quiet_to: string; quiet: boolean; budget: number; used: number }
const ntState = ref<NotifyStateView | null>(null);
const quietFrom = ref("22:00");
const quietTo = ref("08:00");
const quietDirty = ref(false);
const quietBusy = ref(false);
const quietRe = /^([01]?\d|2[0-3]):[0-5]\d$/;
function hhmmNorm(v: string): string | null {
  const t = v.trim();
  if (!quietRe.test(t)) return null;
  const [h, m] = t.split(":");
  return h.padStart(2, "0") + ":" + m;
}
async function loadNotify() {
  try {
    const st = await invoke<NotifyStateView>("notify_state");
    ntState.value = st;
    quietFrom.value = st.quiet_from;
    quietTo.value = st.quiet_to;
    quietDirty.value = false;
  } catch (e) {
    toast(tr("st.t.notifyFail", { err: String(e) }));
  }
}
async function saveQuiet() {
  if (quietBusy.value) return;
  const f = hhmmNorm(quietFrom.value);
  const t = hhmmNorm(quietTo.value);
  if (!f || !t) {
    toast(tr("st.t.quietBad"));
    return;
  }
  quietBusy.value = true;
  try {
    const st = await invoke<NotifyStateView>("notify_quiet_set", { from: f, to: t });
    ntState.value = st;
    quietFrom.value = st.quiet_from;
    quietTo.value = st.quiet_to;
    quietDirty.value = false;
    toast(f === t ? tr("st.t.quietOff") : tr("st.t.quietSet", { from: st.quiet_from, to: st.quiet_to, now: st.quiet ? tr("st.t.quietNow") : "" }));
  } catch (e) {
    toast(`保存失败：${e}`);
  } finally {
    quietBusy.value = false;
  }
}

let offAgent: (() => void) | null = null;
let offHotkey: (() => void) | null = null;
let offMobile: (() => void) | null = null;
onMounted(async () => {
  if (tab.value === "mcp") void loadMcp();
  loadVersion();
  loadStats();
  void loadLastExport();
  loadBackups();
  loadRoots();
  loadTrash();
  loadShellAllow();
  loadSessionAllows();
  loadAlwaysAllows();
  void loadNotify();
  loadAutostart();
  loadHotkey();
  loadTray();
  void loadUpdate();
  void loadSync();
  void loadMobile();
  loadWinState();
  loadSched();
  loadModel();
  window.addEventListener("keydown", onKey);
  // 记忆条数跟着后端走：别处（记忆面板 / 抽屉 / Agent 的 memory.forget 工具）删了或记了，
  // 设置页开着时这个数字也要跟着变，不能等下次重新打开设置。
  offAgent = await onChange("agent", () => {
    void loadStats();
    // 审批卡上点了「本会话总是允许」后，名单也要跟着刷新——事件流一变就重读。
    void loadSessionAllows();
    void loadAlwaysAllows();
  });
  // v0.84：托盘勾选 / 唤醒提示变化时（无论来自托盘菜单还是别处调用 autostart_set）同步这一页。
  offHotkey = await onChange("hotkey", () => {
    void loadHotkey();
    void loadTray();
  });
  offMobile = await onChange("agent", () => {
    void loadMobile();
  });
});
import { onUnmounted } from "vue";
onUnmounted(() => {
  window.removeEventListener("keydown", onKey);
  clearTimeout(sayTimer);
  clearTimeout(memoryAskTimer);
  clearTimeout(importAskTimer);
  clearTimeout(sessionAskTimer);
  clearTimeout(alwaysAskTimer);
  offAgent?.();
  offHotkey?.();
  offMobile?.();
});
</script>

<template>
  <div class="scrim" @click.self="emit('close')">
    <div class="win" role="dialog" :aria-label="tr('st.title')">
      <aside class="side">
        <div class="head">
          <div class="logo">H</div>
          <div>
            <b>HELM</b>
            <span>SETTINGS{{ appVersion ? " · " + appVersion : "" }}</span>
          </div>
        </div>
        <button v-for="tb in TABS" :key="tb.key" class="tab" :class="{ on: tab === tb.key }" @click="tab = tb.key">
          {{ tb.key === 'perm' || tb.key === 'agent' || tb.key === 'mcp' || tb.key === 'general' || tb.key === 'data' ? tr('st.tab.' + tb.key) : tb.name }}
          <i v-if="tb.key === 'perm'">{{ TOOLS.length }}</i>
          <i v-else-if="tb.key === 'mcp' && mcp.length">{{ mcp.length }}</i>
        </button>
        <div class="foot">
          <span>{{ tr('st.foot.palette') }}</span>
          <span>{{ tr('st.foot.esc') }}</span>
        </div>
      </aside>

      <div class="main">
        <header class="top">
          <div>
            <b>{{ meta.name }}</b>
            <span>{{ meta.sub }}</span>
          </div>
          <button class="x" :title="tr('st.x')" @click="emit('close')">
            <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
              <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.5" />
            </svg>
          </button>
        </header>

        <div class="body">
          <!-- ---------------- 权限 ---------------- -->
          <template v-if="tab === 'perm'">
            <section>
              <h5>优先级 <em>deny &gt; allow &gt; ask</em></h5>
              <p class="note">
                先看拒绝规则，再看允许规则，再看询问规则，再看这里的逐工具设置，最后用默认。「自动」= 不打断；「询问」= 每次都问，
                「本会话总是允许」只到退出为止，「始终允许」写回设置（下面的「始终允许」段可删）；「禁用」= Agent 看不见这个工具。
              </p>
            </section>

            <section>
              <h5>逐工具 <em>{{ TOOLS.length }}</em></h5>
              <p class="note">
                标记 <i class="dot-live" /> 的 {{ LIVE_COUNT }} 个已经接上真实命令，改了立刻生效；
                其余是 M2 编排器的目录项，权限位先占好，接上就生效。
              </p>
              <div v-for="g in grouped" :key="g.key" class="group">
                <div class="gh">
                  <span>{{ g.name }}</span>
                  <i>{{ g.tools.length }}</i>
                  <span class="gl" />
                </div>
                <div v-for="t in g.tools" :key="t.name" class="row" :class="{ over: !!prefs.perms[t.name] }">
                  <div class="rl">
                    <b>
                      {{ t.name }}
                      <span v-if="t.live" class="live">已接</span>
                      <span v-if="alwaysAllows.includes(t.name)" class="forever" title="在「始终允许」名单里：不再询问。把它改成「询问」可重新每次问">始终</span>
                    </b>
                    <span>{{ t.desc }}</span>
                  </div>
                  <div class="seg">
                    <button
                      v-for="s in seg"
                      :key="s.k"
                      :data-p="s.k"
                      :class="{ on: permShown(t.name) === s.k }"
                      @click="pickPerm(t.name, s.k)"
                    >
                      {{ s.label }}
                    </button>
                  </div>
                </div>
              </div>
            </section>

            <section>
              <h5>参数级规则 <em>{{ prefs.rules.length }}</em></h5>
              <p class="note">
                比逐工具更细：只对匹配参数的调用生效。判定顺序是拒绝 → 允许 → 询问 → 逐工具 → 默认，
                拒绝永远压过允许。删掉自己的规则后，调用回到逐工具设置和默认。
              </p>
              <div class="rule">
                <input
                  v-model="newRule"
                  class="rootin rulein"
                  placeholder="shell.run(git push:*) 或 file.read(~/.ssh/**)"
                  @keydown.enter="addPrefRule"
                />
                <div class="seg">
                  <button
                    v-for="s in ruleSeg"
                    :key="s.k"
                    :data-p="s.k"
                    :class="{ on: newRuleFx === s.k }"
                    @click="newRuleFx = s.k"
                  >
                    {{ s.label }}
                  </button>
                </div>
                <button class="mini pri" :disabled="!ruleHint.ok" @click="addPrefRule">加入</button>
              </div>
              <p class="note dim" :class="{ bad: !ruleHint.ok && newRule.trim() }">{{ ruleHint.msg }}</p>
              <div v-for="r in prefs.rules" :key="r.pattern" class="rule">
                <code>{{ r.pattern }}</code>
                <span class="fx" :class="r.effect">{{ ruleLabel(r.effect) }}</span>
                <span class="src">自定义</span>
                <button class="mini" @click="removeRule(r.pattern)">移除</button>
              </div>
              <p v-if="!prefs.rules.length" class="note dim">还没有自己的规则——下面这几条是内置示例（不生效）。</p>
              <div class="gh">
                <span>内置示例</span>
                <i>{{ DEFAULT_RULES.length }}</i>
                <span class="gl" />
              </div>
              <div v-for="r in DEFAULT_RULES" :key="r.expr" class="rule demo">
                <code>{{ r.expr }}</code>
                <span class="fx" :class="r.fx">{{ r.fx === "allow" ? "允许" : r.fx === "ask" ? "询问" : "拒绝" }}</span>
                <span class="src">{{ r.src }}</span>
                <button class="mini" title="填进上面输入框" @click="newRule = r.expr; newRuleFx = r.fx">照抄</button>
              </div>
            </section>

            <section data-session-allow>
              <h5>本会话已放行 <em>{{ sessionAllows.length }}</em></h5>
              <p class="note">
                审批卡上点「本会话总是允许」的工具会列在这里，只存在内存里，退出 Helm 就没了；
                撤销后下一次调用会重新问。放行只跳过普通审批，不可逆操作（memory.forget 打字确认）
                与外部内容护栏照样会停下来。
              </p>
              <div v-if="sessionAllows.length" class="rule" @keydown.esc.stop>
                <button
                  class="mini"
                  :class="{ danger: sessionAsk }"
                  :disabled="sessionBusy"
                  :title="sessionAsk ? '再点一次清空全部放行' : '把所有本会话放行一次清掉'"
                  @click="askRevokeAllSession"
                >
                  {{ sessionAsk ? "确认清空全部？" : "清空全部" }}
                </button>
                <span class="src">{{ sessionAsk ? "4 秒后自动取消" : "只影响本会话" }}</span>
              </div>
              <div v-for="name in sessionAllows" :key="name" class="rule sard" :data-allow="name">
                <code>{{ name }}</code>
                <span class="fx allow">本会话</span>
                <span class="sdesc">{{ toolLabel(name) }}</span>
                <button class="mini" :disabled="sessionBusy" :title="`撤销 ${name} 的本会话放行`" @click="revokeSessionAllow(name)">撤销</button>
              </div>
              <p v-if="!sessionAllows.length" class="note dim">还没有放行过——在审批卡上点「本会话总是允许」后会出现在这里。</p>
            </section>

            <section data-always-allow>
              <h5>始终允许 <em>{{ alwaysAllows.length }}</em></h5>
              <p class="note">
                审批卡上点「始终允许」的工具会写回设置，跨任务、重启 Helm 后也有效；撤销后下一次调用会重新问。
                逐工具设置里的显式选择和参数级规则仍然优先于这里——把某个工具改回「询问」或「禁用」就会压过始终允许。
              </p>
              <div v-if="alwaysAllows.length" class="rule" @keydown.esc.stop>
                <button
                  class="mini"
                  :class="{ danger: alwaysAsk }"
                  :disabled="alwaysBusy"
                  :title="alwaysAsk ? '再点一次清空全部始终允许' : '把所有始终允许一次清掉'"
                  @click="askClearAlways"
                >
                  {{ alwaysAsk ? "确认清空全部？" : "清空全部" }}
                </button>
                <span class="src">{{ alwaysAsk ? "4 秒后自动取消" : "写回设置 · 重启后还在" }}</span>
              </div>
              <div v-for="name in alwaysAllows" :key="name" class="rule sard" :data-always="name">
                <code>{{ name }}</code>
                <span class="fx allow">始终</span>
                <span class="sdesc">{{ toolLabel(name) }}</span>
                <button class="mini" :disabled="alwaysBusy" :title="`撤销 ${name} 的始终允许`" @click="revokeAlways(name)">撤销</button>
              </div>
              <p v-if="!alwaysAllows.length" class="note dim">还没有始终允许过——在审批卡上点「始终允许」后会出现在这里，重启也在。</p>
            </section>

            <section>
              <h5>shell 允许列表 <em>{{ shellAllow.length }}</em></h5>
              <p class="note">
                shell.run / shell.job 只跑这里列出的命令前缀；删除、关机、注册表、嵌套 shell 与重定向永远拒绝（删除走 file.trash）。
                改动立刻生效，下一次审批就用新列表。
              </p>
              <div class="rule">
                <input
                  v-model="newAllow"
                  class="rootin"
                  placeholder="命令前缀，如 git log 或 npm run"
                  :disabled="allowBusy"
                  @keydown.enter="addShellAllow"
                />
                <button class="mini pri" :disabled="allowBusy || !newAllow.trim()" @click="addShellAllow">加入</button>
              </div>
              <div v-for="a in shellAllow" :key="a.expr" class="rule">
                <code>{{ a.expr }}</code>
                <span class="fx allow">允许</span>
                <span class="src">{{ a.builtin ? "内置" : "自定义" }}</span>
                <button v-if="!a.builtin" class="mini" :disabled="allowBusy" @click="removeShellAllow(a.expr)">移除</button>
              </div>
            </section>
          </template>

          <!-- ---------------- Agent ---------------- -->
          <template v-else-if="tab === 'agent'">
            <section class="model-sec">
              <h5>模型 <em>{{ modelState }}</em></h5>
              <p class="note">
                Helm 不自带模型，走 OpenAI 兼容的 /chat/completions。Base URL 填到域名或 /v1 都行。
                Key 存系统凭据管理器（Windows 凭据管理器 / macOS 钥匙串 / Linux 内核 keyutils），不写进数据库——整个数据目录拷给别人也不泄露。
              </p>
              <div class="provrow">
                <button
                  v-for="p in PROVIDERS"
                  :key="p.key"
                  :class="{ on: mProvider === p.key }"
                  @click="pickProvider(p)"
                >
                  <b>{{ p.name }}</b>
                  <i>{{ p.note }}</i>
                </button>
              </div>
              <div class="mform">
                <label class="full">
                  <span>Base URL</span>
                  <input v-model="mBase" spellcheck="false" placeholder="https://api.deepseek.com" />
                </label>
                <label>
                  <span>模型<em>必填</em></span>
                  <input v-model="mModel" spellcheck="false" placeholder="deepseek-chat" />
                </label>
                <label class="keyf">
                  <span>API Key<em>仅存本机</em></span>
                  <div class="kf">
                    <input
                      v-model="mKey"
                      :type="mShowKey ? 'text' : 'password'"
                      spellcheck="false"
                      :placeholder="modelCfg?.has_key ? '已保存 · 留空则不动它' : 'sk-…'"
                    />
                    <button class="mini" @click="mShowKey = !mShowKey">{{ mShowKey ? "隐藏" : "显示" }}</button>
                  </div>
                </label>
              </div>
              <div class="macts">
                <button class="mini pri" @click="saveModel()">保存</button>
                <button class="mini" :disabled="mTesting" @click="testModel">
                  {{ mTesting ? "测试中…" : "测试连接" }}
                </button>
                <button v-if="modelCfg?.has_key" class="mini danger" @click="clearKey">清掉 Key</button>
                <span v-if="mSay" class="msay">{{ mSay }}</span>
              </div>
              <div class="testbox" :class="{ ok: mTest?.ok, bad: mTest && !mTest.ok }" v-if="mTest">
                <b v-if="mTest.ok">连通 · {{ mTest.latency_ms }} ms · {{ mTest.supports_tools ? "支持工具调用" : "不支持工具调用" }}</b>
                <b v-else>没测通</b>
                <p v-if="!mTest.ok">{{ mTest.message }}</p>
              </div>
              <p v-if="modelCfg?.key_volatile" class="note dim">
                凭据管理器写不进去（可能被企业策略挡住了）。Key 现在只在本进程里有效，重启后要重填。
              </p>
              <div class="row">
                <div class="rl">
                  <b>能不能看图</b>
                  <span>
                    现在{{ modelCfg?.vision_effective ? "会发图" : "不发图" }}：screen.capture / file.read
                    图片的结果以 image_url 数据块附进对话，只保留最近 2 张；关着时模型只看到路径和 OCR 文字
                  </span>
                </div>
                <div class="seg">
                  <button data-p="auto" :class="{ on: modelCfg?.vision !== false && modelCfg?.vision !== true }" @click="setVision('auto')">自动</button>
                  <button data-p="auto" :class="{ on: modelCfg?.vision === true }" @click="setVision('on')">开</button>
                  <button data-p="ask" :class="{ on: modelCfg?.vision === false }" @click="setVision('off')">关</button>
                </div>
              </div>
            </section>

            <section>
              <h5>自主程度</h5>
              <p class="note">决定默认要不要打断你；具体到每个工具还是看「权限」。</p>
              <div class="row">
                <div class="rl"><b>当前档位</b><span>observe / assist / auto</span></div>
                <div class="seg">
                  <button data-p="auto" :class="{ on: prefs.autonomy === 'observe' }" @click="setPref('autonomy', 'observe')">观察</button>
                  <button data-p="auto" :class="{ on: prefs.autonomy === 'assist' }" @click="setPref('autonomy', 'assist')">协助</button>
                  <button data-p="auto" :class="{ on: prefs.autonomy === 'auto' }" @click="setPref('autonomy', 'auto')">主动</button>
                </div>
              </div>
              <p class="note dim">
                {{ prefs.autonomy === "observe"
                  ? "观察：只在你问的时候动，不主动开口。"
                  : prefs.autonomy === "auto"
                    ? "主动：六条触发全开，按下面的开关自己开口，一天最多 3 次。"
                    : "协助：到点会提醒，但动作前先等你点头。" }}
              </p>
            </section>

            <section>
              <h5>预算</h5>
              <div class="row">
                <div class="rl"><b>单任务 token 上限</b><span>超出后收尾并汇报</span></div>
                <code>30,000</code>
              </div>
              <div class="row">
                <div class="rl"><b>单轮工具调用</b><span>超过 12 个就砍 P1 或拆子 Agent</span></div>
                <code>9–13</code>
              </div>
              <div class="row">
                <div class="rl"><b>每天主动打扰</b><span>晨间/会前/日终/剪贴板/专注/空闲</span></div>
                <code>≤ 3 次</code>
              </div>
            </section>

            <section>
              <h5>主动触发 <em>{{ TRIGGERS.length }}</em></h5>
              <p class="note">
                它什么时候自己开口。全部关掉 = 只在叫它时动；一天最多打扰 3 次，超出的降级成卡片上的小圆点。
              </p>
              <div v-for="t in TRIGGERS" :key="t.key" class="row">
                <div class="rl"><b>{{ t.name }}</b><span>{{ t.sub }}</span></div>
                <div class="seg">
                  <button data-p="auto" :class="{ on: prefs.triggers[t.key] }" @click="setTrigger(t.key, true)">开</button>
                  <button data-p="deny" :class="{ on: !prefs.triggers[t.key] }" @click="setTrigger(t.key, false)">关</button>
                </div>
              </div>
            </section>

            <section>
              <h5>日程时刻</h5>
              <p class="note">
                晨间和日终每天都会到点跑。改完立刻生效：今天还没到这个点就按新时刻，
                迟 3 小时以内还会补跑。
              </p>
              <div v-for="r in sched" :key="r.key" class="row">
                <div class="rl">
                  <b>{{ r.key === "morning" ? "晨间简报" : "日终复盘" }}</b>
                  <span>下次：{{ nextOf(r) }}</span>
                </div>
                <input
                  class="tim"
                  type="time"
                  :value="r.at"
                  @change="setSchedAt(r.key, ($event.target as HTMLInputElement).value)"
                />
              </div>
              <p v-if="schedSay" class="note dim">{{ schedSay }}</p>
            </section>
          </template>

          <!-- ---------------- 通用 ---------------- -->
          <template v-else-if="tab === 'general'">
            <section>
              <h5>{{ tr('st.g.startup') }}</h5>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.autoFs') }}</b><span>{{ tr('st.g.autoFs.sub') }}</span></div>
                <div class="seg">
                  <button data-p="auto" :class="{ on: prefs.autoFullscreen }" @click="setPref('autoFullscreen', true)">{{ tr('st.g.on') }}</button>
                  <button data-p="ask" :class="{ on: !prefs.autoFullscreen }" @click="setPref('autoFullscreen', false)">{{ tr('st.g.off') }}</button>
                </div>
              </div>
              <div class="row" data-autostart-row>
                <div class="rl"><b>{{ tr('st.g.autostart') }}</b><span>{{ tr('st.g.autostart.sub') }}</span></div>
                <div class="seg">
                  <button data-p="auto" :disabled="autostartBusy" :class="{ on: autostart }" @click="toggleAutostart(true)">{{ tr('st.g.on') }}</button>
                  <button data-p="ask" :disabled="autostartBusy" :class="{ on: !autostart }" @click="toggleAutostart(false)">{{ tr('st.g.off') }}</button>
                </div>
              </div>
              <div class="row" data-win-row>
                <div class="rl">
                  <b>{{ tr('st.g.fs') }}</b>
                  <span>
                    {{ tr('st.g.fs.sub', { now: winText?.now || tr('st.g.reading') }) }}
                  </span>
                </div>
                <div class="seg">
                  <button data-p="auto" :disabled="winBusy" :class="{ on: !!winState?.fullscreen }" @click="toggleFullscreenNow">{{ tr('st.g.fs.btn') }}</button>
                  <button data-p="ask" :disabled="winBusy" :class="{ on: !!winState && !winState.fullscreen }" @click="toggleFullscreenNow">{{ tr('st.g.fs.win') }}</button>
                </div>
              </div>
              <div class="row" data-win-saved>
                <div class="rl">
                  <b>{{ tr('st.g.winSaved') }}</b>
                  <span>{{ winText?.saved || tr('st.g.reading') }}</span>
                  <span v-if="winText?.next" class="dim">{{ winText.next }}</span>
                </div>
              </div>
              <div class="row" data-hotkey-row>
                <div class="rl">
                  <b>{{ tr('st.g.hotkey') }} <code class="hk-code">{{ hk?.global_shortcut || "Ctrl Shift Space" }}</code></b>
                  <span data-hk-text :class="{ bad: !!hk && !hk.global_registered && hk.global_enabled }">{{ hkText }}</span>
                </div>
                <div class="seg">
                  <button data-p="auto" :disabled="hkBusy || !hk" :class="{ on: !!hk?.global_registered }" @click="toggleHotkey(true)">{{ tr('st.g.on') }}</button>
                  <button data-p="ask" :disabled="hkBusy || !hk" :class="{ on: !!hk && !hk.global_registered && !hk.global_enabled }" @click="toggleHotkey(false)">{{ tr('st.g.off') }}</button>
                </div>
              </div>
              <div class="row" data-tray-row>
                <div class="rl">
                  <b>{{ tr('st.g.tray') }}</b>
                  <span data-tray-text>{{ tray ? (tray.present ? tr('st.g.tray.text', { tooltip: tray.tooltip, n: tray.items.length }) : tr('st.g.tray.gone')) : tr('st.g.reading') }}</span>
                </div>
                <code>{{ tray?.items.find((i) => i.id === "autostart")?.checked ? tr('st.g.tray.autoOn') : tr('st.g.tray.autoOff') }}</code>
              </div>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.others') }}</b>
                  <span data-hk-others>{{ hk ? tr(hk.snip_registered ? 'st.g.others.ok' : 'st.g.others.bad', { name: tr('st.g.snip'), key: hk.snip_shortcut }) + ' · ' + tr(hk.paste_registered ? 'st.g.others.ok' : 'st.g.others.bad', { name: tr('st.g.paste'), key: hk.paste_shortcut }) : tr('st.g.reading') }}</span>
                </div>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.rerun') }}</b><span>{{ tr('st.g.rerun.sub') }}</span></div>
                <button class="mini" @click="emit('rerun')">{{ tr('st.g.rerun.btn') }}</button>
              </div>
            </section>

            <section>
              <h5>{{ tr('st.g.kb') }}</h5>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.table') }}</b><span>{{ tr('st.g.kb.table.sub') }}</span></div>
                <button class="mini" @click="openKeymap()">{{ tr('st.g.kb.open') }}</button>
              </div>
              <!-- 显示的是当前值，不是硬编码的默认值（DESIGN §22.7 规则三：
                   改键之后要认账）。 -->
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.pal') }}</b><span>{{ tr('st.g.kb.pal.sub') }}</span></div>
                <code>{{ kmLabel(binds.palette) }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.focus') }}</b><span>{{ tr('st.g.kb.focus.sub') }}</span></div>
                <code>{{ kmLabel(binds.focus) }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.help') }}</b><span>{{ tr('st.g.kb.help.sub') }}</span></div>
                <code>{{ kmLabel(binds.help) }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.single') }}</b><span>{{ tr('st.g.kb.single.sub') }}</span></div>
                <code>{{ isEn() ? "G then…" : "G 起手" }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.zoom') }}</b><span>{{ tr('st.g.kb.zoom.sub') }}</span></div>
                <code>Ctrl + / - / 0</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.kb.views') }}</b><span>{{ tr('st.g.kb.views.sub') }}</span></div>
                <code>1 – 8</code>
              </div>
            </section>

            <section>
              <h5>{{ tr('st.g.look') }}</h5>
              <div class="row" data-lang-row>
                <div class="rl">
                  <b>{{ tr('st.g.lang') }}</b>
                  <span data-lang-text>{{ tr('st.g.lang.sub', { now: langNow }) }}</span>
                </div>
                <div class="seg">
                  <button v-for="l in LOCALES" :key="l.code" :data-p="l.code" :class="{ on: i18n.locale === l.code }" :title="l.sub" @click="setLocalePref(l.code)">{{ l.label }}</button>
                </div>
              </div>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.zoom') }}</b>
                  <span>{{ tr('st.g.zoom.sub', { zoom: prefs.zoom }) }}</span>
                </div>
                <div class="seg">
                  <button
                    v-for="z in ZOOM_OPTIONS"
                    :key="z"
                    data-p="auto"
                    :class="{ on: prefs.zoom === z }"
                    :title="z === 100 ? tr('st.g.zoom.def') : undefined"
                    @click="setPref('zoom', z)"
                  >
                    {{ z }}%
                  </button>
                </div>
              </div>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.theme') }}</b>
                  <span>{{ tr('st.g.theme.sub', { now: themeNow }) }}</span>
                </div>
                <div class="seg themepick">
                  <button
                    v-for="th in THEMES"
                    :key="th.k"
                    :data-p="th.p"
                    :class="{ on: prefs.theme === th.k }"
                    :title="tr('st.theme.' + th.k + '.sub')"
                    @click="setPref('theme', th.k)"
                  >
                    {{ tr('st.theme.' + th.k) }}
                  </button>
                </div>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.motion') }}</b><span>{{ tr('st.g.motion.sub') }}</span></div>
                <div class="seg">
                  <button data-p="auto" :class="{ on: prefs.motion === 'standard' }" @click="setPref('motion', 'standard')">{{ tr('st.g.motion.std') }}</button>
                  <button data-p="ask" :class="{ on: prefs.motion === 'reduce' }" @click="setPref('motion', 'reduce')">{{ tr('st.g.motion.reduce') }}</button>
                </div>
              </div>
            </section>

            <section data-notify-settings>
              <h5>{{ tr('st.g.notify') }}</h5>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.quiet') }}</b>
                  <span>{{ tr('st.g.quiet.sub', { now: ' ' + tr(ntState?.quiet ? 'st.g.quiet.in' : 'st.g.quiet.out') }) }}</span>
                </div>
                <div class="quietedit">
                  <input class="qtime" data-q="from" v-model="quietFrom" maxlength="5" placeholder="22:00" :aria-label="tr('st.g.quiet.from')" @input="quietDirty = true" @keydown.enter="saveQuiet" />
                  <span class="qdash">–</span>
                  <input class="qtime" data-q="to" v-model="quietTo" maxlength="5" placeholder="08:00" :aria-label="tr('st.g.quiet.to')" @input="quietDirty = true" @keydown.enter="saveQuiet" />
                  <button class="mini" data-q="save" :disabled="quietBusy || !quietDirty" @click="saveQuiet">{{ quietBusy ? tr('st.g.quiet.saving') : tr('st.g.quiet.save') }}</button>
                </div>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.budget') }}</b><span>{{ tr('st.g.budget.sub') }}</span></div>
                <code>{{ tr('st.g.budget.val', { n: ntState?.budget ?? 3 }) }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.held') }}</b><span>{{ tr('st.g.held.sub') }}</span></div>
                <code>{{ tr('st.g.held.val', { n: 7 }) }}</code>
              </div>
            </section>

            <section data-update-settings>
              <h5>{{ tr('st.g.update') }}</h5>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.upd.ver') }} <code class="hk-code">v{{ appVersion || "…" }}</code></b>
                  <span>{{ tr('st.g.upd.ver.sub') }}</span>
                </div>
                <code>{{ upd?.latest ? tr('st.g.upd.latest', { ver: upd.latest }) : tr('st.g.upd.never') }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.upd.feed') }}</b><span>{{ tr('st.g.upd.feed.sub') }}</span></div>
                <div class="updedit">
                  <input class="updin" data-upd="feed" v-model="updFeed" spellcheck="false" placeholder="https://…/helm-feed.txt 或 D:\feed.txt" @keydown.enter="saveUpdateFeed" />
                  <button class="mini" data-upd="save" :disabled="updBusy || !updFeedDirty" @click="saveUpdateFeed">{{ tr('st.g.upd.save') }}</button>
                  <button class="mini" data-upd="check" :disabled="updBusy" @click="checkUpdate">{{ updBusy ? tr('st.g.upd.checking') : tr('st.g.upd.check') }}</button>
                </div>
              </div>
              <div class="row" data-upd-result>
                <div class="rl">
                  <b>{{ tr('st.g.upd.result') }}</b>
                  <span v-if="updErr" class="bad" data-upd="err">{{ updErr }}</span>
                  <span v-else-if="upd?.note" data-upd="note">{{ upd.note }}</span>
                  <span v-else>{{ tr('st.g.upd.result.none') }}</span>
                  <span v-if="upd?.downloaded && upd.path" class="dim" data-upd="path">{{ tr('st.g.upd.result.path', { path: upd.path, bytes: upd.bytes, sha: upd.sha256.slice(0, 12) }) }}</span>
                </div>
              </div>
            </section>

            <section data-sync-settings>
              <h5>{{ tr('st.g.sync') }}</h5>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.sync.title') }}</b>
                  <span>{{ tr('st.g.sync.sub') }}</span>
                  <span class="dim" data-sync="resolved">{{ tr('st.g.sync.resolved', { dir: syncSt?.resolved || '…' }) }}</span>
                </div>
              </div>
              <div class="row">
                <div class="rl"><b>{{ tr('st.g.sync.dir') }}</b><span>{{ tr('st.g.sync.dir.sub') }}</span></div>
                <div class="updedit">
                  <input class="updin" data-sync="dir" v-model="syncDir" spellcheck="false" :placeholder="tr('st.g.sync.dir.ph')" @keydown.enter="saveSyncDir" />
                  <button class="mini" data-sync="save-dir" :disabled="!!syncBusy || !syncDirDirty" @click="saveSyncDir">{{ tr('st.g.upd.save') }}</button>
                </div>
              </div>
              <div class="row" data-sync="remote-row">
                <div class="rl">
                  <b>{{ tr('st.g.sync.remote') }}</b>
                  <span v-if="syncSt?.problem" class="bad" data-sync="problem">{{ syncSt.problem }}</span>
                  <span v-else-if="syncSt?.remote" data-sync="remote">{{ tr('st.g.sync.remote.info', { device: syncSt.remote.device, when: syncWhen(syncSt.remote.created_at), bytes: syncSt.remote.bytes, ver: syncSt.remote.app_version }) }}</span>
                  <span v-else data-sync="remote-empty">{{ tr('st.g.sync.remote.none') }}</span>
                  <span v-if="syncSt?.remote && syncCountsText" class="dim" data-sync="counts">{{ syncCountsText }}</span>
                  <span v-if="syncSt?.remote" class="dim" data-sync="remote-path">{{ syncSt.remote.path }}</span>
                </div>
              </div>
              <div class="row" data-sync="pass-row">
                <div class="rl"><b>{{ tr('st.g.sync.pass') }}</b><span>{{ tr('st.g.sync.pass.sub') }}</span></div>
                <div class="updedit">
                  <input class="updin" data-sync="pass" type="password" v-model="syncPass" spellcheck="false" autocomplete="off" :placeholder="tr('st.g.sync.pass.ph')" @keydown.enter="syncPush" />
                  <button class="mini" data-sync="push" :disabled="!!syncBusy" @click="syncPush">{{ syncBusy === 'push' ? tr('st.g.sync.pushing') : tr('st.g.sync.push') }}</button>
                  <button class="mini" data-sync="pull" :disabled="!!syncBusy" @click="syncPull">{{ syncBusy === 'pull' ? tr('st.g.sync.pulling') : tr('st.g.sync.pull') }}</button>
                </div>
              </div>
              <div class="row" data-sync="result-row">
                <div class="rl">
                  <b>{{ tr('st.g.sync.last') }}</b>
                  <span v-if="syncErr" class="bad" data-sync="err">{{ syncErr }}</span>
                  <span v-else-if="syncSt?.last" data-sync="last">{{ syncSt.last.action === 'push' ? tr('st.g.sync.last.push', { when: syncWhen(syncSt.last.at), bytes: syncSt.last.bytes }) : tr('st.g.sync.last.pull', { when: syncWhen(syncSt.last.at), device: syncSt.last.device, when2: syncWhen(syncSt.last.created_at) }) }}</span>
                  <span v-else data-sync="last">{{ tr('st.g.sync.last.none') }}</span>
                  <span v-if="syncSt?.last?.safety" class="dim" data-sync="safety">{{ tr('st.g.sync.safety', { name: syncSt.last.safety || '' }) }}</span>
                </div>
              </div>
            </section>

            <section data-mobile-settings>
              <h5>{{ tr('st.g.mobile') }}</h5>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.mobile.title') }}</b>
                  <span>{{ tr('st.g.mobile.sub') }}</span>
                  <span class="mob-line" data-mob="state" :class="{ on: !!mob?.running, bad: !!mobErr }">{{ mobErr || (mob ? (mob.running ? tr('st.g.mobile.on') : tr('st.g.mobile.off')) : tr('st.g.reading')) }}</span>
                </div>
                <div class="seg">
                  <button data-p="auto" data-mob="on" :disabled="mobBusy || !mob" :class="{ on: !!mob?.running }" @click="toggleMobile(true)">{{ tr('st.g.on') }}</button>
                  <button data-p="ask" data-mob="off" :disabled="mobBusy || !mob" :class="{ on: !!mob && !mob.running }" @click="toggleMobile(false)">{{ tr('st.g.off') }}</button>
                </div>
              </div>
              <div class="row">
                <div class="rl">
                  <b>{{ tr('st.g.mobile.port') }}</b>
                  <span>{{ tr('st.g.mobile.dir') }}</span>
                </div>
                <div class="updedit">
                  <input class="updin mob-port" data-mob="port" v-model="mobPort" inputmode="numeric" spellcheck="false" :placeholder="tr('st.g.mobile.port')" @keydown.enter="toggleMobile(true)" />
                </div>
              </div>
              <div v-if="mob?.running && mob.url" class="mob-box" data-mob="box">
                <div class="mob-qr" data-mob="qr" :data-qr-ok="mobQrSvg ? 1 : 0" v-html="mobQrSvg"></div>
                <div class="mob-info">
                  <b>{{ tr('st.g.mobile.qr') }}</b>
                  <code class="mob-url" data-mob="url">{{ mob.url }}</code>
                  <span class="mob-hint">{{ tr('st.g.mobile.hint') }}</span>
                  <div class="mob-acts">
                    <button class="mini" data-mob="copy" :disabled="mobBusy" @click="copyMobileUrl">{{ tr('st.g.mobile.copy') }}</button>
                    <button class="mini" data-mob="rotate" :disabled="mobBusy" @click="rotateMobile">{{ tr('st.g.mobile.rotate') }}</button>
                  </div>
                </div>
              </div>
              <div v-else class="row" data-mob="noqr">
                <div class="rl"><span class="mob-hint">{{ tr('st.g.mobile.noqr') }}</span></div>
              </div>
            </section>
          </template>

          <!-- ---------------- MCP ---------------- -->
          <template v-else-if="tab === 'mcp'">
            <section>
              <h5>
                MCP 服务器 <em>{{ mcp.length }}</em>
                <button class="mini mp-add" :disabled="mcpBusy === 'list'" @click="mcpStartNew">加一台</button>
              </h5>
              <p class="note">
                把外部 MCP 服务器（stdio 子进程或 Streamable HTTP）接进来当工具用。它们的工具不常驻：
                Agent 先 tool.search 搜到、命中后在下一轮才有。调用结果一律当外部内容，不会自动触发本机的高风险操作，也进不了撤销账本。
              </p>
              <p v-if="mcpErr && !mcp.length" class="note bad">{{ mcpErr }}</p>
              <p v-if="mcpBusy === 'list' && !mcp.length" class="note">正在连接并列出工具…（连不上的最多等 10 秒）</p>
              <div v-if="mcpLoaded && !mcp.length && mcpBusy !== 'list'" class="row">
                <div class="rl"><b>还没有接任何 MCP 服务器</b><span>点右上角「加一台」，或者去 mcp.so / Smithery 找一台有人维护的</span></div>
              </div>

              <div v-for="s in mcp" :key="s.name" class="mcpcard" :class="{ off: !s.enabled }">
                <div class="mcphead">
                  <div class="mcpname">
                    <b>{{ s.name }}</b>
                    <span class="mcptrans">{{ s.transport }}</span>
                    <span class="mcpstate" :class="mcpStatus(s).tone">{{ mcpStatus(s).text }}</span>
                  </div>
                  <div class="mcpops">
                    <button class="mini" :disabled="!!mcpBusy" @click="mcpTest(s.name)">{{ mcpBusy === 'test:' + s.name ? "测试中…" : "测试" }}</button>
                    <button class="mini" :disabled="!!mcpBusy" @click="mcpStartEdit(s)">编辑</button>
                    <button class="mini" :disabled="!!mcpBusy" @click="mcpToggle(s)">{{ s.enabled ? "停用" : "启用" }}</button>
                    <button class="mini" :class="mcpConfirmRemove === s.name ? 'danger solid' : 'danger'" :disabled="!!mcpBusy" @click="mcpRemove(s)">
                      {{ mcpConfirmRemove === s.name ? "再点一次确认删除" : "删除" }}
                    </button>
                  </div>
                </div>
                <div class="mcpmeta">
                  <code v-if="s.transport === 'stdio'">{{ s.command }} {{ s.args.join(" ") }}</code>
                  <code v-else>{{ s.url }}</code>
                  <span v-if="s.ok && s.server_info">{{ s.server_info }}<template v-if="s.protocol"> · 协议 {{ s.protocol }}</template></span>
                </div>
                <div v-if="s.enabled && s.error" class="mcpbad">{{ s.error }}</div>
                <div class="mcprow">
                  <div class="rl">
                    <b>这台服务器的权限</b>
                    <span>
                      {{ s.perm_custom ? "已手动改过" : (mcpAllReadOnly(s) ? "默认：全是只读工具 → 调用自动放行" : "默认：含可能改状态的工具 → 每次调用都询问") }}
                    </span>
                  </div>
                  <div class="seg mcpperm">
                    <button v-for="o in MCP_PERMS" :key="o.k || 'def'" :data-p="o.k || 'def'" :title="o.title" :class="{ on: (s.perm_custom ? s.perm : '') === o.k }" :disabled="!!mcpBusy" @click="mcpSetPerm(s, o.k)">{{ o.label }}</button>
                  </div>
                </div>
                <div v-if="s.tools.length" class="mcptools">
                  <div v-for="t in mcpToolsShown(s)" :key="t.name" class="mcptool">
                    <div class="mcptl">
                      <b>{{ t.raw }}</b>
                      <span class="mcpkind" :class="t.read_only ? 'ro' : 'rw'">{{ t.read_only ? "只读" : "可能改状态" }}</span>
                      <span class="mcpexp" :title="t.name">{{ t.name }}</span>
                    </div>
                    <p>{{ t.title ? t.title + " — " : "" }}{{ t.desc || "（服务器没给说明）" }}</p>
                  </div>
                  <button v-if="s.tools.length > 6" class="mini mpm" @click="mcpOpen[s.name] = !mcpOpen[s.name]">
                    {{ mcpOpen[s.name] ? "收起" : "展开全部 " + s.tools.length + " 个工具" }}
                  </button>
                </div>
                <div v-else-if="s.ok" class="mcpnone">这台服务器没有声明任何工具。</div>
              </div>
            </section>

            <section v-if="mcpEdit !== null">
              <h5>{{ mcpEdit ? "编辑「" + mcpEdit + "」" : "加一台 MCP 服务器" }} <em>{{ mcpEdit ? "保存后重连" : "保存即连接" }}</em></h5>
              <div class="mcpform">
                <label>
                  <span>名字<em>必填 · 会出现在工具名里</em></span>
                  <input v-model="mcpForm.name" :disabled="!!mcpEdit" spellcheck="false" placeholder="filesystem" />
                </label>
                <label>
                  <span>传输</span>
                  <div class="mcpseg2">
                    <button :class="{ on: mcpForm.transport === 'stdio' }" @click="mcpForm.transport = 'stdio'">stdio · 本地进程</button>
                    <button :class="{ on: mcpForm.transport === 'http' }" @click="mcpForm.transport = 'http'">HTTP · 端口 / 远程</button>
                  </div>
                </label>
                <template v-if="mcpForm.transport === 'stdio'">
                  <label class="full">
                    <span>启动命令<em>必填</em></span>
                    <input v-model="mcpForm.command" spellcheck="false" placeholder="npx 或 node 或一个可执行文件的绝对路径" />
                  </label>
                  <label class="full">
                    <span>参数<em>每行一个</em></span>
                    <textarea v-model="mcpForm.args" rows="3" spellcheck="false" placeholder="-y&#10;@modelcontextprotocol/server-filesystem&#10;C:/Users/me/Documents"></textarea>
                  </label>
                  <label class="full">
                    <span>环境变量<em>KEY=VALUE 每行一个 · 可选</em></span>
                    <textarea v-model="mcpForm.env" rows="2" spellcheck="false" placeholder="GITHUB_TOKEN=..."></textarea>
                  </label>
                </template>
                <template v-else>
                  <label class="full">
                    <span>地址<em>必填 · Streamable HTTP 端点</em></span>
                    <input v-model="mcpForm.url" spellcheck="false" placeholder="http://127.0.0.1:3000/mcp" />
                  </label>
                  <label class="full">
                    <span>请求头<em>KEY=VALUE 每行一个 · 可选，比如 Authorization</em></span>
                    <textarea v-model="mcpForm.headers" rows="2" spellcheck="false" placeholder="Authorization=Bearer ..."></textarea>
                  </label>
                </template>
                <label>
                  <span>单次调用超时<em>毫秒 · 1 秒–5 分钟</em></span>
                  <input v-model.number="mcpForm.timeout_ms" type="number" min="1000" max="300000" step="1000" />
                </label>
                <label class="mcpchk">
                  <span>保存后</span>
                  <div class="mcpcheck"><input id="mcp-enabled" v-model="mcpForm.enabled" type="checkbox" /><label for="mcp-enabled">启用并立刻连接列工具</label></div>
                </label>
              </div>
              <p v-if="mcpErr" class="note bad">{{ mcpErr }}</p>
              <div class="macts">
                <button class="mini pri" :disabled="!!mcpBusy" @click="mcpSave">{{ mcpBusy === 'save' ? "保存并连接中…" : (mcpEdit ? "保存并重连" : "保存并连接") }}</button>
                <button class="mini" :disabled="!!mcpBusy" @click="mcpEdit = null; mcpErr = ''">取消</button>
                <span class="msay">保存后测试连接可能要等几秒（子进程启动 / HTTP 握手，上限 10 秒）</span>
              </div>
              <p class="note dim">
                凭证提示：环境变量和请求头会明文存在本机数据库里（%APPDATA%\Helm\app.db），只建议填只读令牌或本地测试用值。
              </p>
            </section>
            <section v-else>
              <p class="note dim">服务器配置明文存在本机数据库里；没启用的不占进程、不被搜到。加一台或者改一台之后，下一轮对话就能搜到它的工具。</p>
            </section>
          </template>

          <!-- ---------------- 数据 ---------------- -->
          <template v-else-if="tab === 'data'">
            <section>
              <h5>位置</h5>
              <div class="row">
                <div class="rl"><b>数据目录</b><span>SQLite + FTS5（WAL）{{ stats?.portable ? " · 便携模式" : "" }}</span></div>
                <code class="path">{{ stats?.data_dir ?? "…" }}</code>
                <button v-if="stats" class="mini" @click="reveal(stats.data_dir)">打开</button>
              </div>
              <div class="row">
                <div class="rl"><b>数据库</b><span>{{ stats ? mb(stats.db_bytes) : "…" }}</span></div>
                <code class="path">{{ stats?.db_path ?? "…" }}</code>
              </div>
              <div class="row">
                <div class="rl"><b>图标缓存</b><span>速达的真实 .lnk 图标</span></div>
                <code>{{ stats ? mb(stats.icons_bytes) : "…" }}</code>
              </div>
            </section>

            <section>
              <h5>授权目录 <em>file.* 工具只动这里</em></h5>
              <p class="note">Agent 的文件工具（file.glob / grep / read / write / edit / trash）只能碰数据目录和下面这些授权目录里的文件。加进来的目录就等于允许 Agent 读写它。</p>
              <div v-for="r in roots" :key="r.path" class="row">
                <div class="rl"><b>{{ r.builtin ? "数据目录" : "授权目录" }}</b><span>{{ r.builtin ? "内置，不能取消" : "可读写" }}</span></div>
                <code class="path" :title="r.path">{{ r.path }}</code>
                <button v-if="!r.builtin" class="mini danger" :disabled="rootsBusy" @click="removeRoot(r.path)">取消</button>
              </div>
              <div class="row addrow">
                <div class="rl">
                  <b>加一个目录</b>
                  <span>绝对路径，如 C:/Users/me/Documents</span>
                </div>
                <input v-model="newRoot" class="rootin" placeholder="C:/Users/me/Documents" @keydown.enter="addRoot(newRoot)" />
                <button class="mini pri" :disabled="rootsBusy || !newRoot.trim()" @click="addRoot(newRoot)">加入</button>
              </div>
              <div v-if="suggestions.length" class="chips">
                <button v-for="s in suggestions" :key="s" class="chip" :disabled="rootsBusy" @click="addRoot(s)">{{ s }}</button>
              </div>
            </section>

            <section>
              <h5>占用</h5>
              <div class="grid">
                <div class="stat"><b>{{ stats?.notes ?? "–" }}</b><span>笔记</span></div>
                <div class="stat"><b>{{ stats?.todos ?? "–" }}</b><span>待办</span></div>
                <div class="stat"><b>{{ stats?.apps ?? "–" }}</b><span>速达</span></div>
                <div class="stat"><b>{{ stats?.clips ?? "–" }}</b><span>剪贴板</span></div>
                <div class="stat"><b>{{ stats?.memory ?? "–" }}</b><span>记忆</span></div>
              </div>
            </section>

            <section>
              <h5>导出</h5>
              <p class="note">把速记（含文件夹与标签）、待办、日历、记忆、速达、布局和设置写成一份可读 JSON，落在数据目录 exports 里；每次另起一份、不覆盖旧的。不含剪贴板、图标缓存、任务历史与回收站——完整搬家用下面的整目录备份。导出的文件也可以从下面「导入」读回来。</p>
              <div class="row">
                <div class="rl"><b>全部数据</b><span>JSON · 不含剪贴板与任务历史</span></div>
                <button class="mini pri" :disabled="busy === 'export'" @click="doExport">
                  {{ busy === "export" ? "导出中…" : "导出" }}
                </button>
              </div>
              <div v-if="exportInfo" class="row exp-last">
                <div class="rl">
                  <b>上一次导出</b>
                  <span :title="exportInfo.path">{{ exportInfo.path }}</span>
                  <span class="exp-meta">{{ exportWhen(exportInfo.at) }} · {{ mb(exportInfo.bytes) }} · {{ exportBrief(exportInfo) }}</span>
                </div>
                <button class="mini" @click="reveal(exportInfo.path)">打开所在文件夹</button>
              </div>
              <div class="row imp-row">
                <div class="rl">
                  <b>从 JSON 导入</b>
                  <span>选一份 Helm 导出的 helm-export JSON，把内容写回这一台 Helm</span>
                </div>
                <input ref="importFileEl" class="imp-file" type="file" accept=".json,application/json" aria-label="选择要导入的 helm-export JSON" @change="onImportFile" />
                <button class="mini" :class="importAsk ? 'danger' : ''" :disabled="importBusy" :title="importAsk ? '再点一次就会选文件，选中后替换当前导出的那些数据' : '从 Helm 导出的 JSON 导入（会替换当前的速记、待办、日历、记忆、文件夹、标签、速达与设置）'" @click="askImport">
                  {{ importBusy ? "正在导入…" : importAsk ? "确认导入…" : "导入…" }}
                </button>
              </div>
              <p v-if="importAsk" class="note warn">导入会用文件里的内容替换当前的速记、待办、日历、记忆、文件夹、标签、速达和设置；剪贴板、任务历史与回收站不动。开始前会自动留一份整目录安全快照，可在下面的备份里恢复。</p>
              <div v-if="importResult" class="row imp-last">
                <div class="rl">
                  <b>已导入 · {{ importResult.path }}</b>
                  <span class="exp-meta">{{ exportWhen(importResult.at) }} · {{ importBrief(importResult.counts) }}</span>
                  <span class="exp-meta">导入前自动备份：{{ importResult.safety.name }}</span>
                </div>
                <button class="mini" @click="reveal(importResult.safety.path)">打开所在文件夹</button>
              </div>
            </section>
            <section class="mem-sec">
              <h5>清空记忆 <em>只删记忆</em></h5>
              <p class="note">删掉 Agent 记住的全部东西：长期记忆里的核心、归档和候选，以及引导时回答过的三件事。速记、待办、日历、任务历史和设置都不动。删了不进回收站、不能撤销。</p>
              <div class="row">
                <div class="rl">
                  <b>全部记忆</b>
                  <span>{{ stats ? (stats.memory ? `现在有 ${stats.memory} 条 · 还没清空过` : "现在已经是空的") : "…" }}</span>
                </div>
                <button
                  class="mini"
                  :class="memoryAsk ? 'danger solid' : 'danger'"
                  :disabled="memoryBusy || !stats || !stats.memory"
                  :title="!stats || !stats.memory ? '没有可清空的记忆' : '清空之后 Agent 不再记得任何事，不可撤销'"
                  @click="askClearMemory"
                >
                  {{ memoryBusy ? "正在清空…" : memoryAsk ? "确认清空？" : "清空" }}
                </button>
              </div>
              <p v-if="memoryAsk" class="note warn">再点一次就清空；清空后不能撤销，速记和待办不受影响。</p>
            </section>
            <section class="backup-sec">
              <h5>整目录备份 <em>zip · 可恢复</em></h5>
              <p class="note">把数据库、剪贴板图片、速达图标、贴图、技能和后台任务记录打成一个 zip，放在数据目录的 backups 里。不含日志、回收站和导出文件。换电脑或重装时，在新装好的 Helm 里恢复它。</p>
              <div class="row">
                <div class="rl"><b>立刻备份</b><span>{{ backupDir || "数据目录 / backups" }}</span></div>
                <button class="mini pri" :disabled="!!busy" @click="doBackup">
                  {{ busy === "backup" ? "备份中…" : "备份" }}
                </button>
              </div>
              <div v-if="lastRestore" class="row restore-note" :class="{ bad: !lastRestore.ok }">
                <div class="rl">
                  <b>{{ lastRestore.ok ? "上一次恢复成功" : "上一次恢复没有生效" }}</b>
                  <span :title="lastRestore.message">{{ when(lastRestore.at) }} · {{ lastRestore.message }}</span>
                </div>
              </div>
              <div v-if="!backups.length" class="row">
                <div class="rl"><b>还没有备份</b><span>点「备份」生成第一份</span></div>
              </div>
              <div v-for="b in backups" :key="b.path" class="row bk-row" :class="{ invalid: !b.valid }">
                <div class="rl">
                  <b>{{ b.kind === "safety" ? "自动安全备份" : "备份" }} · {{ mb(b.bytes) }} <em class="bk-time">{{ when(b.created_at) }}</em></b>
                  <span :title="b.valid ? b.path : (b.error || b.path)">{{ b.valid && b.counts ? `笔记 ${b.counts.notes} · 待办 ${b.counts.todos} · 速达 ${b.counts.apps} · 剪贴板 ${b.counts.clips}` : `读不出：${b.error ?? "不是有效的备份"}` }}</span>
                </div>
                <button class="mini" @click="reveal(b.path)">打开所在文件夹</button>
                <button class="mini" :class="restoreAsk === b.path ? 'danger' : ''" :disabled="!b.valid || restoreBusy" :title="b.valid ? '用这份备份替换当前的全部数据' : (b.error ?? '这份备份不可用')" @click="askRestore(b)">
                  {{ restoreBusy && restoreAsking === b.path ? "正在准备…" : restoreAsk === b.path ? "再点一次确认恢复" : "恢复" }}
                </button>
              </div>
              <p v-if="restoreAsk" class="note warn">恢复会先把当前数据自动备份一份，然后重启 Helm 并把全部数据换成所选备份的内容。原来的数据目录会改名留作回退。</p>
            </section>            <section>
              <h5>回收站 <em>7 天自动清</em></h5>
              <p class="note">删除先进这里，不算真删：文件类写操作（file.write 覆盖的旧内容、file.trash 挪走的文件）也落在这里。7 天过后自动清掉，也可以现在就还原或彻底删。</p>
              <div v-if="!trash.length" class="row"><div class="rl"><b>回收站是空的</b><span>被删或覆盖的文件会出现在这里</span></div></div>
              <div v-for="t in trash" :key="t.id" class="row">
                <div class="rl">
                  <b>{{ t.name }}</b>
                  <span :title="t.original_path">{{ t.kind === 'backup' ? '覆盖前备份' : (t.kind === 'dir' ? '目录' : '文件') }} · {{ mb(t.size) }} · {{ when(t.created_at) }}</span>
                </div>
                <button v-if="t.kind !== 'backup'" class="mini" @click="restoreTrash(t)">还原</button>
                <button class="mini danger" @click="deleteTrash(t)">彻底删</button>
              </div>
              <div v-if="trash.length" class="row">
                <div class="rl"><b>清空回收站</b><span>直接删掉这 {{ trash.length }} 项，不可恢复</span></div>
                <button class="mini danger" @click="clearTrash">清空</button>
              </div>
            </section>
          </template>
        </div>

        <footer class="bot">
          <span v-if="tab === 'perm'">
            默认：读自动 · 写询问 · 高风险必问 · <b>{{ overrideCount() }} 项已改</b>
          </span>
          <span v-else>{{ isEn() ? "Applies immediately · stored on this PC only" : "设置即时生效，只存本机" }}</span>
          <b class="prio">{{ isEn() ? "deny > allow > ask > default" : "deny > allow > ask > 默认" }}</b>
          <button v-if="tab === 'perm'" class="reset" @click="resetPerms()">恢复默认</button>
        </footer>
      </div>

      <transition name="fade">
        <div v-if="say" class="toast">{{ say }}</div>
      </transition>
    </div>
  </div>
</template>

<style scoped>
.scrim {
  position: fixed;
  inset: 0;
  z-index: 68;
  display: grid;
  place-items: center;
  background: var(--scrim);
  backdrop-filter: blur(6px);
}
.win {
  width: 1040px;
  max-width: calc(100vw - 60px);
  height: 660px;
  max-height: calc(100vh - 70px);
  display: grid;
  grid-template-columns: 196px minmax(0, 1fr);
  background: var(--surface-2);
  border: 1px solid rgb(var(--tint-rgb) / 0.1);
  border-radius: 20px;
  box-shadow: 0 40px 120px var(--shadow-float), inset 0 1px 0 rgb(var(--tint-rgb) / 0.06);
  overflow: hidden;
  position: relative;
  animation: pop 200ms ease;
}
@keyframes pop {
  from { transform: translateY(8px) scale(0.99); opacity: 0.4; }
  to { transform: none; opacity: 1; }
}
:root[data-motion="reduce"] .win { animation: none; }

.side {
  border-right: 1px solid var(--line);
  padding: 16px 10px;
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 2px 8px 14px;
}
.logo {
  width: 24px;
  height: 24px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  font-family: var(--display);
  font-size: 12px;
  color: var(--ink);
  background: var(--lime);
}
.head b {
  font-size: 11px;
  letter-spacing: 0.06em;
}
.head span {
  display: block;
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: 0.06em;
  color: var(--faint);
}
.tab {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  padding: 7px 9px;
  border-radius: 7px;
  font-size: 11.5px;
  color: var(--faint);
  text-align: left;
}
.tab:hover {
  background: rgb(var(--tint-rgb) / 0.045);
  color: var(--muted);
}
.tab.on {
  background: rgb(var(--lime-rgb) / 0.09);
  color: var(--accent-fg);
}
.tab i {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 7.5px;
  font-style: normal;
  color: var(--faint);
  border: 1px solid var(--line);
  border-radius: 3px;
  padding: 0 4px;
}
.foot {
  margin-top: auto;
  padding: 10px 9px 2px;
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}

.main {
  display: flex;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
}
.top {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 16px 20px 13px;
  border-bottom: 1px solid var(--line);
}
.top > div {
  flex: 1;
  min-width: 0;
}
.top b {
  display: block;
  font-size: 15px;
  font-weight: 600;
}
.top span {
  display: block;
  margin-top: 4px;
  font-size: 9.5px;
  color: var(--faint);
}
.x {
  width: 30px;
  height: 30px;
  border-radius: 8px;
  display: grid;
  place-items: center;
  color: var(--faint);
}
.x:hover {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}

.body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  padding: 0 20px 16px;
}
section {
  padding: 14px 0 4px;
}
section + section {
  border-top: 1px solid rgb(var(--tint-rgb) / 0.05);
}
h5 {
  display: flex;
  align-items: center;
  gap: 7px;
  margin: 0 0 4px;
  font-size: 11px;
  font-weight: 600;
  color: var(--muted);
}
h5 em {
  font-family: var(--mono);
  font-size: 8px;
  font-style: normal;
  font-weight: 400;
  color: var(--faint);
  border: 1px solid var(--line);
  border-radius: 3px;
  padding: 0 4px;
}
.note {
  margin: 0 0 10px;
  font-size: 9.5px;
  line-height: 1.75;
  color: var(--faint);
}
.note.dim {
  margin: 8px 0 2px;
  opacity: 0.8;
}
/* 整目录备份（v0.47）：备份行、不可用/失败回执的染色，以及恢复确认的警示文案。 */
.note.warn {
  margin: 10px 0 0;
  color: var(--amber-fg);
}
.backup-sec .bk-time {
  font-family: var(--mono);
  font-size: 8px;
  font-style: normal;
  font-weight: 400;
  color: var(--faint);
  margin-left: 4px;
}
.backup-sec .bk-row.invalid .rl b {
  color: var(--red-fg);
}
.backup-sec .restore-note.bad .rl b {
  color: var(--red-fg);
}
.backup-sec .restore-note .rl span {
  white-space: normal;
}.dot-live {
  display: inline-block;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--lime);
  margin: 0 2px;
  vertical-align: 1px;
}

.group {
  margin-top: 2px;
}
.gh {
  display: flex;
  align-items: center;
  gap: 7px;
  padding: 10px 9px 3px;
  font-size: 9.5px;
  font-weight: 600;
  color: var(--faint);
}
.gh i {
  font-family: var(--mono);
  font-size: 8px;
  font-style: normal;
}
.gl {
  flex: 1;
  height: 1px;
  background: rgb(var(--tint-rgb) / 0.05);
}

.row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 7px 9px;
  border-radius: 8px;
}
.row:hover {
  background: rgb(var(--tint-rgb) / 0.028);
}
.rl {
  flex: 1;
  min-width: 0;
}
.rl b {
  display: block;
  font-size: 11.5px;
  font-weight: 500;
}
.rl span {
  display: block;
  margin-top: 2px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.rl span.live {
  /* 选择器必须写成 .rl span.live：.rl span 的 display:block 是给下面那行
     说明文字用的，「已接」小章同为 span，权重不够就会被它撑成一条 650px 横线。
     inline-block 让它缩回文字宽度。 */
  display: inline-block;
  font-family: var(--mono);
  font-size: 7px;
  font-weight: 400;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.28);
  border-radius: 3px;
  padding: 0 3px;
  margin-left: 4px;
  vertical-align: 1px;
}
.rl span.bad {
  color: var(--amber, #f0b45a);
  white-space: normal;
  overflow: visible;
  line-height: 1.45;
}
.rl b code.hk-code {
  display: inline-block;
  margin-left: 6px;
  padding: 0 4px;
  border: 1px solid var(--line);
  border-radius: 4px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--dim);
  vertical-align: 1px;
}
.rl span.forever {
  /* v0.79：在「始终允许」名单里的工具，逐工具行也标出来，免得以为它还要问。 */
  display: inline-block;
  font-family: var(--mono);
  font-size: 7px;
  font-weight: 400;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.28);
  border-radius: 3px;
  padding: 0 3px;
  margin-left: 4px;
  vertical-align: 1px;
}
.over .rl b {
  color: var(--accent-fg);
}
.over .rl b::after {
  content: "改";
  font-family: var(--mono);
  font-size: 7px;
  color: var(--accent-fg);
  border: 1px solid rgb(var(--lime-rgb) / 0.3);
  border-radius: 2px;
  padding: 0 2px;
  margin-left: 5px;
  vertical-align: 1px;
}

.seg {
  display: flex;
  gap: 1px;
  padding: 1px;
  flex: 0 0 auto;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: var(--well);
}
/* 主题三档：中文两到四字，比百分比标签宽，给个下限别挤成两行。 */
.seg.themepick button {
  min-width: 50px;
  white-space: nowrap;
}
.tim {
  width: 92px;
  padding: 5px 8px;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--text);
  background: rgb(var(--tint-rgb) / 0.03);
  border: 1px solid var(--line);
  border-radius: 5px;
}
.tim:focus-visible {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.5);
}
.seg button {
  min-width: 38px;
  padding: 4px 8px;
  border-radius: 5px;
  font-size: 9.5px;
  color: var(--faint);
}
.seg button:hover {
  color: var(--muted);
}
.seg button.on {
  background: rgb(var(--tint-rgb) / 0.09);
  color: var(--text);
}
.seg button[data-p="auto"].on {
  background: rgb(var(--lime-rgb) / 0.12);
  color: var(--accent-fg);
}
.seg button[data-p="ask"].on {
  background: rgb(var(--amber-rgb) / 0.13);
  color: var(--amber-fg);
}
.seg button[data-p="deny"].on {
  background: rgb(var(--red-rgb) / 0.13);
  color: var(--red-fg);
}
.seg button:disabled {
  opacity: 0.5;
}

/* ── 模型配置 ─────────────────────────────────────────── */
.model-sec h5 em {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8px;
  font-style: normal;
  font-weight: 400;
  color: var(--faint);
  border: 0;
  padding: 0;
}
.provrow {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 8px;
  margin-bottom: 10px;
}
.provrow button {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 7px 9px;
  border: 1px solid var(--line);
  border-radius: 9px;
  text-align: left;
}
.provrow button b {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--muted);
}
.provrow button i {
  font-style: normal;
  font-size: 8px;
  color: var(--faint);
}
.provrow button.on {
  border-color: rgb(var(--lime-rgb) / 0.4);
  background: rgb(var(--lime-rgb) / 0.05);
}
.provrow button.on b {
  color: var(--accent-fg);
}
.mform {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 200px;
  gap: 8px 10px;
}
.mform label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.mform label.full {
  grid-column: 1 / -1;
}
.mform label > span {
  display: flex;
  align-items: center;
  gap: 5px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.mform label em {
  font-style: normal;
  font-size: 7px;
  color: var(--cyan-fg);
  letter-spacing: 0;
  text-transform: none;
}
.mform input {
  height: 29px;
  padding: 0 9px;
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--well);
  font-size: 10.5px;
  min-width: 0;
}
.mform input:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.kf {
  display: flex;
  gap: 5px;
}
.kf input {
  flex: 1;
  min-width: 0;
}
.kf button {
  flex: none;
  height: 29px;
}
.macts {
  display: flex;
  align-items: center;
  gap: 7px;
  margin-top: 10px;
}
.mini.danger {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / 0.3);
}
.mini.danger:hover {
  color: var(--red-fg);
  border-color: rgb(var(--red-rgb) / 0.5);
}
.msay {
  font-size: 9px;
  color: var(--faint);
}
.testbox {
  margin-top: 9px;
  padding: 9px 11px;
  border: 1px dashed var(--line-2);
  border-radius: 10px;
}
.testbox.ok {
  border-style: solid;
  border-color: rgb(var(--lime-rgb) / 0.45);
  background: rgb(var(--lime-rgb) / 0.04);
}
.testbox.bad {
  border-style: solid;
  border-color: rgb(var(--red-rgb) / 0.45);
  background: rgb(var(--red-rgb) / 0.04);
}
.testbox b {
  font-size: 10.5px;
  font-weight: 500;
  color: var(--text);
}
.testbox.ok b {
  color: var(--accent-fg);
}
.testbox.bad b {
  color: var(--red-fg);
}
.testbox p {
  margin: 4px 0 0;
  font-size: 9px;
  line-height: 1.7;
  color: var(--faint);
}

code {
  font-family: var(--mono);
  font-size: 10px;
  color: var(--muted);
}
code.path {
  max-width: 300px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  direction: rtl;
  text-align: left;
  font-size: 8.5px;
  color: var(--faint);
}

.rule {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 9px;
  border-radius: 8px;
  font-family: var(--mono);
  font-size: 9.5px;
}
.rule:hover {
  background: rgb(var(--tint-rgb) / 0.028);
}
.rule code {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--text);
  font-size: 9.5px;
}
.fx {
  flex: 0 0 auto;
  font-size: 8px;
  letter-spacing: 0.04em;
  padding: 1px 5px;
  border-radius: 3px;
}
.fx.allow {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.08);
  border: 1px solid rgb(var(--lime-rgb) / 0.2);
}
.fx.ask {
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / 0.08);
  border: 1px solid rgb(var(--amber-rgb) / 0.2);
}
.fx.deny {
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.08);
  border: 1px solid rgb(var(--red-rgb) / 0.2);
}
.src {
  flex: 0 0 auto;
  width: 44px;
  text-align: right;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.rulein {
  flex: 1;
  min-width: 0;
  height: 28px;
}
.rule.demo {
  opacity: 0.82;
}
.rule.sard {
  gap: 8px;
}
.rule.sard code {
  flex: 0 1 auto;
  max-width: 38%;
}
.sdesc {
  flex: 1 1 auto;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-family: var(--ui);
  font-size: 10px;
  color: var(--faint);
}
.note.bad,
.note.dim.bad {
  color: var(--amber-fg);
}

.grid {
  display: grid;
  grid-template-columns: repeat(5, 1fr);
  gap: 8px;
  margin-top: 4px;
}
.stat {
  padding: 10px 12px;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: rgb(var(--tint-rgb) / 0.02);
}
.stat b {
  display: block;
  font-family: var(--display);
  font-size: 20px;
  font-weight: 300;
}
.stat span {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
}

.mini {
  flex: 0 0 auto;
  padding: 4px 10px;
  border: 1px solid var(--line);
  border-radius: 7px;
  font-size: 9.5px;
  color: var(--muted);
}
.mini:hover {
  color: var(--text);
  border-color: var(--line-2);
}
.mini.pri {
  color: var(--ink);
  background: var(--lime);
  border-color: transparent;
}
.mini:disabled {
  opacity: 0.6;
}

.rootin {
  flex: 1.4;
  min-width: 0;
  height: 26px;
  padding: 0 8px;
  border: 1px solid var(--line);
  border-radius: 7px;
  background: rgb(var(--tint-rgb) / 0.02);
  font-family: var(--mono);
  font-size: 9px;
  color: var(--text);
  outline: none;
}
.rootin:focus {
  border-color: var(--line-2);
}
.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  padding: 4px 9px 8px;
}
.chip {
  padding: 2px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--muted);
}
.chip:hover {
  color: var(--text);
  border-color: var(--line-2);
}
.chip:disabled {
  opacity: 0.6;
}

.bot {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 20px;
  border-top: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.bot b {
  font-weight: 400;
  color: var(--muted);
}
.bot .prio {
  margin-left: auto;
}
.reset {
  font-family: var(--font);
  font-size: 9.5px;
  color: var(--muted);
  border: 1px solid var(--line);
  border-radius: 7px;
  padding: 4px 10px;
}
.reset:hover {
  color: var(--text);
  border-color: var(--line-2);
}

.toast {
  position: absolute;
  left: 50%;
  bottom: 62px;
  transform: translateX(-50%);
  padding: 6px 12px;
  border-radius: 8px;
  background: var(--surface-menu);
  border: 1px solid var(--line-2);
  font-size: 10.5px;
  color: var(--text);
  box-shadow: var(--shadow);
}

/* ── MCP（v0.39）───────────────────────────────────────── */
.mp-add {
  margin-left: auto;
}
.mcpcard {
  margin: 5px 0 10px;
  border: 1px solid var(--line);
  border-radius: 11px;
  background: rgb(var(--tint-rgb) / 0.018);
  overflow: hidden;
}
.mcpcard.off {
  opacity: 0.62;
}
.mcphead {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 9px 11px 7px;
}
.mcpname {
  display: flex;
  align-items: center;
  gap: 7px;
  flex: 1;
  min-width: 0;
}
.mcpname b {
  font-size: 12px;
  font-weight: 500;
  color: var(--text);
}
.mcptrans {
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  color: var(--muted);
  border: 1px solid var(--line-2);
  border-radius: 4px;
  padding: 1px 5px;
}
.mcpstate {
  font-family: var(--mono);
  font-size: 8px;
  padding: 1px 6px;
  border-radius: 4px;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.mcpstate.ok {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.08);
}
.mcpstate.bad {
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.09);
}
.mcpstate.idle {
  color: var(--faint);
  background: rgb(var(--tint-rgb) / 0.04);
}
.mcpops {
  display: flex;
  gap: 4px;
  flex: none;
}
.mcpops .mini {
  padding: 3px 8px;
  font-size: 9px;
}
.mini.danger.solid {
  color: var(--ink);
  background: var(--red);
  border-color: transparent;
}
/* v0.55 清空记忆：区块与列的间距沿用备份区，只多一条确认态的强调。 */
.mem-sec .note {
  margin-bottom: 4px;
}
.mem-sec .row .rl span {
  font-family: var(--mono);
}
/* v0.56 导出回执：路径是等宽小字（可悬停看完整路径），下面再一行时刻 · 大小 · 各类条数。 */
.exp-last .rl span.exp-meta {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--muted);
  margin-top: 3px;
}
/* v0.58：导入（从 helm-export JSON 回写）。隐藏原生文件选择框，由「导入…」按钮两段式确认后触发。 */
.imp-file {
  display: none;
}
.imp-row .mini.danger {
  border-color: rgb(var(--red-rgb) / 0.55);
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.16);
  font-weight: 600;
}
.imp-last .rl span.exp-meta {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--muted);
  margin-top: 3px;
}
.mcpmeta {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 0 11px 8px;
  min-width: 0;
}
.mcpmeta code {
  flex: 1;
  min-width: 0;
  font-size: 8.5px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.mcpmeta span {
  flex: none;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.mcpbad {
  margin: 0 11px 8px;
  padding: 6px 9px;
  border-radius: 7px;
  background: rgb(var(--red-rgb) / 0.06);
  border: 1px solid rgb(var(--red-rgb) / 0.2);
  font-family: var(--mono);
  font-size: 8.5px;
  line-height: 1.6;
  color: var(--red-fg);
  word-break: break-word;
}
.mcprow {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 8px 11px;
  border-top: 1px solid var(--line);
}
.seg.mcpperm button {
  min-width: 44px;
}
.mcpperm button[data-p="def"].on {
  background: rgb(var(--tint-rgb) / 0.09);
  color: var(--text);
}
.mcptools {
  border-top: 1px solid var(--line);
  padding: 4px 11px 8px;
}
.mcptool {
  padding: 6px 0 5px;
  border-bottom: 1px dashed var(--line);
}
.mcptool:last-of-type {
  border-bottom: 0;
}
.mcptl {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
}
.mcptl b {
  font-family: var(--mono);
  font-size: 10px;
  font-weight: 500;
  color: var(--text);
}
.mcpkind {
  flex: none;
  font-family: var(--mono);
  font-size: 7.5px;
  padding: 0 5px;
  border-radius: 3px;
  line-height: 15px;
}
.mcpkind.ro {
  color: var(--accent-fg);
  background: rgb(var(--lime-rgb) / 0.08);
}
.mcpkind.rw {
  color: var(--amber-fg);
  background: rgb(var(--amber-rgb) / 0.1);
}
.mcpexp {
  flex: 1;
  min-width: 0;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  text-align: right;
}
.mcptool p {
  margin: 3px 0 0;
  font-size: 9.5px;
  line-height: 1.6;
  color: var(--muted);
  word-break: break-word;
}
.mpm {
  margin-top: 6px;
  width: 100%;
  text-align: center;
}
.mcpnone {
  border-top: 1px solid var(--line);
  padding: 8px 11px;
  font-size: 9px;
  color: var(--faint);
}
.mcpform {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 200px;
  gap: 8px 10px;
}
.mcpform label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  min-width: 0;
}
.mcpform label.full {
  grid-column: 1 / -1;
}
.mcpform label > span {
  display: flex;
  align-items: center;
  gap: 5px;
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.mcpform label > span em {
  font-style: normal;
  font-size: 7px;
  color: var(--cyan-fg);
  letter-spacing: 0;
}
.mcpform input,
.mcpform textarea,
.mcpseg2 {
  border: 1px solid var(--line);
  border-radius: 8px;
  background: var(--well);
  color: var(--text);
  font-family: var(--mono);
  font-size: 10px;
}
.mcpform input {
  height: 29px;
  padding: 0 9px;
  min-width: 0;
}
.mcpform textarea {
  padding: 7px 9px;
  resize: vertical;
  line-height: 1.55;
  min-height: 40px;
}
.mcpform input:focus,
.mcpform textarea:focus {
  outline: 0;
  border-color: rgb(var(--lime-rgb) / 0.35);
}
.mcpform input:disabled {
  opacity: 0.55;
}
.mcpform input::placeholder,
.mcpform textarea::placeholder {
  color: rgb(var(--tint-rgb) / 0.16);
}
.mcpseg2 {
  display: flex;
  gap: 2px;
  padding: 2px;
  flex: 1;
}
.mcpseg2 button {
  flex: 1;
  padding: 5px 6px;
  border-radius: 6px;
  font-size: 9px;
  color: var(--faint);
  text-align: center;
  white-space: nowrap;
}
.mcpseg2 button:hover {
  color: var(--muted);
}
.mcpseg2 button.on {
  background: rgb(var(--lime-rgb) / 0.12);
  color: var(--accent-fg);
}
.mcpchk {
  grid-column: 1 / -1;
}
.mcpcheck {
  display: flex;
  align-items: center;
  gap: 7px;
  height: 29px;
  font-size: 10.5px;
  color: var(--muted);
}
.mcpcheck input {
  width: 14px;
  height: 14px;
  padding: 0;
  accent-color: var(--lime);
}
.mcpcheck label {
  display: inline;
  cursor: pointer;
}
.mcpform label.mcpchk {
  grid-column: 1 / -1;
}
.mcpform .mcpseg2 {
  flex: none;
  height: 31px;
}
.mcpform .macts .mini {
  padding: 5px 11px;
}
.note.bad {
  color: var(--amber-fg);
  font-family: var(--mono);
  font-size: 9px;
  word-break: break-word;
}

.fade-enter-active,
.fade-leave-active {
  transition: opacity 160ms;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
/* ---- 通知设置（v0.73） ---- */
.quietedit { display: flex; align-items: center; gap: 6px; flex: 0 0 auto; }
.qtime { width: 58px; height: 26px; text-align: center; font-family: var(--mono); font-size: 11px; color: var(--text); background: var(--well); border: 1px solid var(--line); border-radius: 7px; padding: 0 4px; }
.qtime:focus { outline: none; border-color: rgb(var(--lime-rgb) / 0.5); }
.qdash { color: var(--faint); }
.updedit { display: flex; gap: 6px; align-items: center; flex-wrap: wrap; justify-content: flex-end; }
/* 手机看板（v0.92）：二维码 + 扫码地址。 */
.mob-port { width: 76px; text-align: center; }
.mob-line.on { color: var(--accent-fg); }
.mob-box { display: flex; gap: 14px; align-items: flex-start; padding: 10px 9px 4px; border-top: 1px dashed var(--line); margin-top: 6px; }
.mob-qr { flex: none; width: 132px; height: 132px; padding: 6px; background: #fff; border-radius: 10px; display: flex; align-items: center; justify-content: center; }
.mob-qr :deep(svg) { width: 100%; height: 100%; display: block; }
.mob-info { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 5px; }
.mob-info b { font-size: 11.5px; font-weight: 500; }
.mob-url { display: block; font-family: var(--mono); font-size: 10px; color: var(--accent-fg); word-break: break-all; line-height: 1.5; user-select: all; }
.mob-hint { display: block; font-size: 9.5px; line-height: 1.6; color: var(--faint); white-space: normal; overflow: visible; }
.mob-acts { display: flex; gap: 6px; margin-top: 2px; }
.updin { width: 220px; height: 26px; font-family: var(--mono); font-size: 10px; color: var(--text); background: var(--well); border: 1px solid var(--line); border-radius: 7px; padding: 0 8px; }
.updin:focus { outline: none; border-color: rgb(var(--lime-rgb) / 0.5); }
</style>
