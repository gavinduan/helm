// Tauri IPC 的唯一入口。
//
// 为什么要有这一层：
// 1. 浏览器里跑 `vite dev`（做样式、跑 Playwright）时没有 window.__TAURI__，
//    这里自动降级成内存 mock，页面不会白屏。
// 2. 错误统一成 Error 抛给调用方，前端只写 try/catch + toast，
//    不散落 `if (!res.ok)` 之类的判断。

import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { nextRemind, nextTodoDue, normalizeRepeat } from "./todoRepeat";

export interface Note {
  id: number;
  title: string;
  content: string;
  pinned: boolean;
  created_at: number;
  updated_at: number;
  /** 所在文件夹（v0.49）；null = 未归档。旧命令 note_list 等可能不带这个字段，读的时候用 ?? null。 */
  folder_id?: number | null;
  /** 标签（v0.49）：只有 notes_list / notes_search / note_tags_set 会填。 */
  tags?: NoteTag[];
}

/** 速记标签（v0.49）。color 是语义色名：lime / cyan / violet / amber / red / coral，null 用中性色。 */
export interface NoteTag {
  id: number;
  name: string;
  color: string | null;
}

/** 速记文件夹（v0.54）。parent_id 组树（最多 5 层）；count 是直接挂在该文件夹、未删除的速记数。 */
export interface NoteFolder {
  id: number;
  name: string;
  parent_id: number | null;
  sort: number;
  count: number;
}

/** 速记列表的筛选条件（v0.57）：范围、标签、子串搜索词同时生效（AND）。 */
export interface NoteFilter {
  folder_id?: number | null;
  unfiled?: boolean;
  tag_id?: number | null;
  q?: string | null;
}

/** 速记列表的一页（v0.57）。total 是当前筛选条件下的命中总数（与 offset / limit 无关）。 */
export interface NotePage {
  items: Note[];
  total: number;
  offset: number;
  limit: number;
}

/** 左栏两个总数（v0.57）：只算未删除的速记。 */
export interface NoteCounts {
  all: number;
  unfiled: number;
}

/** 带计数的标签（标签库列表用）。 */
export interface NoteTagCount extends NoteTag {
  count: number;
}

export const NOTE_TAG_COLORS = ["lime", "cyan", "violet", "amber", "red", "coral"] as const;

/** 最近删除里的一条速记（v0.51）。deleted_at 是删除时刻（毫秒）；folder_id / tags 是删除前所属的文件夹与标签。 */
export interface NoteTrash extends Note {
  deleted_at: number;
}

/** 拖拽导入里没加上的一个文件（v0.59）。 */
export interface AppAddSkip {
  path: string;
  reason: string;
}

/** 一次拖拽导入的结果（v0.59）：加上的与跳过的（带原因）分开返回。 */
export interface AppImportOutcome {
  added: AppItem[];
  skipped: AppAddSkip[];
}

/** 速达里的一行。kind 是 'lnk'（开始菜单扫描）/ 'system'（系统工具）/ 'manual'（v0.59 手动添加）。 */
/** app_launch 的回执（v0.60）：已经在运行就切到前台，不算一次启动。 */
export interface AppLaunch {
  switched: boolean;
  window_title: string | null;
}

export interface AppItem {
  id: number;
  name: string;
  kind: string;
  target: string;
  category: string | null;
  launch_count: number;
  last_launched_at: number | null;
  /** v0.97 自定义显示名；null / 空串表示沿用原名。原名仍在 name 里。 */
  alias?: string | null;
  /** v0.97 置顶：排在最前，保留使用次数。 */
  pinned?: boolean;
  /** v0.97 隐藏：不在全部 / 常用 / 停靠栏里露面，可在「已隐藏」里恢复。 */
  hidden?: boolean;
  /** v0.100 启动参数：原样追加在命令 / 快捷方式自带参数之后。null = 没填。 */
  launch_args?: string | null;
  /** v0.100 工作目录：启动时的工作目录；null = 用程序自己的目录。 */
  launch_dir?: string | null;
}

export interface AppInfo {
  version: string;
  data_dir: string;
  db_path: string;
  portable: boolean;
  os: string;
  arch: string;
}

/** 剪贴板一条。content 与 image_path 互斥：图片只存路径，卡片按需取 data URL。 */
export interface Clip {
  id: number;
  kind: string;
  content: string | null;
  image_path: string | null;
  pinned: boolean;
  created_at: number;
}


/** 日历事件。时间都是毫秒时间戳，all_day 的 start/end 仍然落在当天 00:00 到次日 00:00。 */
export interface CalEvent {
  id: number;
  title: string;
  start_at: number;
  end_at: number;
  all_day: boolean;
  category: string;
  note: string | null;
  /** 提前提醒的时刻（v0.64）。null = 不提醒。 */
  remind_at: number | null;
  created_at: number;
  updated_at: number;
}
/** 待办。priority 0 低 / 1 中 / 2 高（ARCHITECTURE §4）。 */
export interface ModelCfgState {
  provider: string;
  base_url: string;
  model: string;
  last_ok: boolean | null;
  last_ms: number | null;
  last_at: number | null;
  /** 能不能看图：null = 按模型名自动判断，true/false = 手动指定。 */
  vision: boolean | null;
  /** 按上面的设置算出来的结果：这一轮到底发不发图。 */
  vision_effective: boolean;
  has_key: boolean;
  key_volatile: boolean;
}

export interface ModelTestResult {
  ok: boolean;
  latency_ms: number;
  supports_tools: boolean;
  error_kind: "auth" | "not_found" | "rate" | "server" | "unreachable" | "tls" | "timeout" | "unknown" | null;
  message: string;
}

/** 一个 MCP 服务器里暴露的工具（v0.39）。name 是合成名 mcp__<server>__<tool>。 */
export interface McpToolInfo {
  name: string;
  /** 服务器里的原始名字，审计和界面上给人看的是它。 */
  raw: string;
  title: string;
  desc: string;
  read_only: boolean;
  kind: string;
  risk: number;
}

/** 设置 · MCP 页里的一台服务器。字段与 src-tauri/src/mcp.rs 的 ServerView 一一对应。 */
export interface McpServerView {
  name: string;
  transport: string;
  command: string;
  args: string[];
  env: Record<string, string>;
  url: string;
  headers: Record<string, string>;
  enabled: boolean;
  timeout_ms: number;
  tools: McpToolInfo[];
  /** 最近一次连接/列工具是否成功。 */
  ok: boolean;
  /** 是否已经尝试过连接（false = 还没测过）。 */
  checked: boolean;
  error: string | null;
  latency_ms: number;
  server_info: string;
  protocol: string;
  /** 生效的服务器级权限：auto / ask / deny。 */
  perm: string;
  /** 用户是否手动覆盖过这台服务器的权限。 */
  perm_custom: boolean;
}

export interface MemoryItem {
  key: string;
  value: string;
  source: string;
  /** pref / project / person / event / routine / fact（DESIGN §17.3 的六色）。 */
  kind: string;
  /** core / archival / cand。cand 不进上下文，等用户转正或第二次命中。 */
  layer: string;
  /** 置信。推断类 < 0.6 进候选，界面上标琥珀；用户改过一律 1。 */
  conf: number;
  pinned: boolean;
  /** 被再次命中的次数。推断类到 2 次自动转正。 */
  hits: number;
  updated_at: number;
}

/** 一个技能（DESIGN §18）。技能就是磁盘上的 <data>/skills/<name>/SKILL.md，
 *  这里是把 front matter + 正文 + 最近几次执行拼成一张卡要的形状。 */
export interface SkillItem {
  name: string;
  title: string;
  when: string;
  /** 工具白名单。起跑时它是硬约束：不在里面的工具模型看不到。 */
  tools: string[];
  steps: string[];
  output: string;
  budget_tokens: number;
  /** SKILL.md 里写的原值；与 budget_tokens 不同说明按了下限跑。 */
  budget_stated: number;
  budget_time: number;
  builtin: boolean;
  enabled: boolean;
  /** 解析失败时的原因。有它的卡仍然显示，否则改坏一行就找不到是哪张。 */
  error: string | null;
  source: string;
  recent: SkillRecent[];
}

/** 一个扩展（v0.91）：用户写在 <data>/extensions/<name>/EXTENSION.md 的常驻模块指令。 */
export interface ExtensionItem {
  name: string;
  title: string;
  when: string;
  body: string;
  enabled: boolean;
  chars: number;
  /** 解析失败时的原因；有它的条目不能启用也不会注入系统提示。 */
  error: string | null;
  source: string;
}

/** 技能最近一次执行。「最近几次」与抽屉时间线同源（agent_tasks.trigger）。 */
export interface SkillRecent {
  at: number;
  /** ok / fail / skip */
  status: string;
  summary: string;
  steps: number;
}

/** memory_history 的一行（DESIGN §17.5）。 */
export interface MemoryHist {
  id: number;
  goal: string;
  status: string;
  trigger: string | null;
  steps: number;
  tokens: number;
  created_at: number;
  ms: number;
  changes: number;
  undoable: number;
  tag: string;
}

export interface NtItem {
  id: number;
  /** 触发它的技能 id（与技能面板同名）。 */
  skill: string | null;
  /** 一句话结论，不是分类名。 */
  title: string;
  body: string | null;
  /** 固定日程：带绿章，不占预算。 */
  ritual: boolean;
  /** 被挡下：折叠区里，带 why，没有动作按钮。 */
  held: boolean;
  why: string | null;
  read: boolean;
  created_at: number;
  /** 对应的 agent 任务，点「打开」时可以直接接上那一轮。 */
  task_id: number | null;
  /** 由待办到点提醒触发时是那条待办的 id（v0.45）：点「打开」跳回待办列表。 */
  todo_id: number | null;
  /** 由日程到点提醒触发时是那条日程的 id（v0.64）：点「打开」跳回日历里那条日程。 */
  event_id: number | null;
}

export interface NtState {
  used: number;
  budget: number;
  unread: number;
  /** 静音到什么时候（毫秒）。null = 没静音。 */
  muted_until: number | null;
  next_at: number | null;
  next_name: string | null;
  today: string;
  /** 静默时段（v0.73）：HH:MM–HH:MM；quiet=true 表示此刻正在静默中。 */
  quiet_from: string;
  quiet_to: string;
  quiet: boolean;
}

export interface QueueItem {
  id: number;
  goal: string;
  trigger: string | null;
  skill: string | null;
  /** [手动] / [技能] / [日程]。
   */
  source: string;
  /** waiting = 正常排队；held = 降级，等人动手（DESIGN §23.4）。
   */
  state: string;
  why: string | null;
  created_at: number;
}

export interface QueueState {
  items: QueueItem[];
  running: boolean;
  running_id: number | null;
  limit: number;
}

/** agent_start / skill_run 的返回（DESIGN §23.1）。
 *  前台空着就是 ran，占着就是 queued——两种情况界面说的话不一样。
 */
export interface SubmitOut {
  status: "ran" | "queued";
  message: string;
  position: number;
  task: AgentTask | null;
  item: QueueItem | null;
}
export interface Todo {
  id: number;
  title: string;
  note: string | null;
  done: boolean;
  due_at: number | null;
  remind_at: number | null;
  priority: number;
  pinned: boolean;
  created_at: number;
  updated_at: number;
  /** 重复规则（v0.52，v0.63 加 yearly）：daily / weekdays / weekly / monthly / yearly；null = 一次性。旧命令/旧数据可能不带，读的时候用 ?? null。 */
  repeat_rule?: string | null;
}

/** todo_toggle 的返回（v0.52）：勾完成时若生成了下一次则带 spawned；取消完成时若撤回了那条则带 retracted（它的 id）。 */
export interface TodoToggleOut {
  done: boolean;
  spawned: Todo | null;
  retracted: number | null;
}

/** 一份 JSON 导出里各类数据的条数（v0.56）。 */
export interface ExportCounts {
  notes: number;
  todos: number;
  events: number;
  memory: number;
  folders: number;
  tags: number;
  apps: number;
  settings: number;
}

/** 一次 JSON 导出的回执（v0.56）：settings_export 的返回，也是 settings_export_last 恢复「上一次导出」用的。 */
export interface ExportInfo {
  path: string;
  at: number;
  bytes: number;
  counts: ExportCounts;
}

/** v0.58：从 helm-export JSON 导入后，各类数据实际写回的条数。 */
export interface ImportCounts {
  notes: number;
  todos: number;
  events: number;
  memory: number;
  folders: number;
  tags: number;
  apps: number;
  settings: number;
}

/** 一次 JSON 导入的回执（v0.58）：settings_import 的返回；safety 是导入前自动留的整目录安全快照。 */
export interface ImportResult {
  path: string;
  at: number;
  source_version: string;
  exported_at: number;
  safety: { name: string; path: string; bytes: number; kind: string; created_at: number };
  counts: ImportCounts;
}


/** 全局搜索返回的一段文字：hit=true 表示这一段命中了查询词（前端包成 <mark>）。 */
export interface SearchSeg {
  text: string;
  hit: boolean;
}

/** search_all 的一条结果（v0.41）。六种来源共用这一个形状。 */
export interface SearchHit {
  /** note / todo / clip / app / event / memory */
  kind: "note" | "todo" | "clip" | "app" | "event" | "memory";
  id: number;
  key: string;
  title: string;
  snippet: string;
  title_parts: SearchSeg[];
  snippet_parts: SearchSeg[];
  score: number;
  ts: number;
  memory_layer: string | null;
  clip_kind: string | null;
  category: string | null;
  done: boolean | null;
}

// ---------------------------------------------------------------- Agent

/** agent_events 的一行。时间线就是按顺序读它。 */
export interface AgentEvent {
  id: number;
  task_id: number;
  kind: "router" | "thought" | "tool" | "approval" | "ask" | "answered" | "guessed" | "assumed" | "skill" | "result" | "error" | "failure" | "alt" | "approval.granted" | "approval.skipped" | "task.answered";
  tool: string | null;
  summary: string;
  payload_json: string | null;
  undo_token: string | null;
  created_at: number;
}

export interface AgentTask {
  id: number;
  goal: string;
  status: "planning" | "acting" | "waiting" | "done" | "handoff" | "failed" | "paused";
  waiting_kind: string | null;
  waiting_id: string | null;
  trigger: string | null;
  /** 按哪个技能起跑（DESIGN §18）。null = 用户手打的一句话，没有固定步骤。 */
  skill: string | null;
  plan_json: string | null;
  /** 提问快照（TOOLS §21）：{ call_id, args, goal, title, why, allow_assume, questions } */
  ask_json: string | null;
  /** 已答的题：{ "q1": ["选项文字"] } */
  ask_answers: string | null;
  /** 被猜过的题号，逗号分隔 */
  ask_assumed: string | null;
  ask_count: number;
  /** 父任务 id（v0.34）：非 null 说明这是 task.spawn 派出的子任务（不进最近任务/历史）。 */
  parent_id: number | null;
  step: number;
  step_base: number;
  token_base: number;
  budget_tokens: number;
  used_tokens: number;
  error: string | null;
  created_at: number;
  updated_at: number;
}

/** 提问里的一个选项（TOOLS §21.1）。 */
export interface AskOption {
  label: string;
  note?: string;
  likely?: boolean;
}

/** 提问里的一题。 */
export interface AskQuestion {
  id: string;
  question: string;
  why?: string;
  multi: boolean;
  options: AskOption[];
}

/** ask_json 解析后的题目快照。 */
export interface AskSnapshot {
  call_id: string;
  args: unknown;
  goal: string;
  title: string;
  why: string;
  allow_assume: boolean;
  questions: AskQuestion[];
}

/** 流式回话进度（v0.86）：模型正在回来时报已收到多少字；没在流式等 / 已完整回来为 null。 */
export interface StreamLive {
  elapsed_ms: number;
  content_chars: number;
  reasoning_chars: number;
  tool_chars: number;
  streamed: boolean;
  started_at: number;
}

export interface AgentDetail {
  task: AgentTask;
  events: AgentEvent[];
  /** task.spawn 派出的子任务（v0.34）：有自己的事件流、步数与 token 记账。 */
  children: AgentTask[];
  /** v0.86 正在流式回话的进度；没有在等模型回话时为 null（旧后端可能不传）。 */
  live?: StreamLive | null;
}

/** 最近任务的一行（AGENT §20.7）：收尾超过 24 小时的任务沉到这里。 */
export interface ArchivedTask {
  id: number;
  goal: string;
  status: "done" | "handoff" | "failed" | "paused";
  trigger: string | null;
  skill: string | null;
  steps: number;
  tokens: number;
  created_at: number;
  updated_at: number;
  ms: number;
  changes: number;
  undoable: number;
  tag: string;
  error: string | null;
}

/** 回来块（DESIGN §26 / ARCHITECTURE §24）。三组共用一种行。 */
export interface AwayItem {
  tool: string;
  text: string;
  /** 要你 那组的按钮文案（「答一句」/「看一眼」） */
  label: string;
  meta: string;
  why: string | null;
  id: number;
}

export interface AwayReport {
  since: number;
  now: number;
  done: AwayItem[];
  need: AwayItem[];
  held: AwayItem[];
}

export interface AwayState {
  report: AwayReport | null;
  span: string;
  since_at: string;
  last_active: number;
  seen_at: number;
}

/** 是否跑在 Tauri 壳里（而不是浏览器预览）。 */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type MemTodo = Todo;


/** 浏览器预览用的假日历：本周一到今天各来一条，好调排版与冲突并排。 */
function seedEvents(): CalEvent[] {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  const mon = d.getTime() - ((d.getDay() + 6) % 7) * 86400000;
  const H = 3600000;
  const mk = (id: number, title: string, day: number, h: number, len: number, category: string, allDay = false): CalEvent => ({
    id,
    title,
    start_at: mon + day * 86400000 + (allDay ? 0 : h * H),
    end_at: mon + day * 86400000 + (allDay ? 86400000 : (h + len) * H),
    all_day: allDay,
    category,
    note: null,
    remind_at: null,
    created_at: Date.now(),
    updated_at: Date.now(),
  });
  return [
    mk(1, "设计评审", 0, 10.5, 1, "work"),
    mk(2, "用户访谈 · 3 位", 0, 14, 2, "work"),
    mk(3, "版本冻结", 1, 0, 0, "reminder", true),
    mk(4, "v0.1 发布", 2, 11, 1, "work"),
    mk(5, "复盘", 2, 16, 1, "personal"),
    mk(6, "写稿", 3, 9, 3, "personal"),
    mk(7, "周会", 4, 15, 1, "work"),
    mk(8, "朋友生日", 5, 0, 0, "reminder", true),
  ];
}
/** 浏览器预览用的一轮假任务：只为看清时间线长什么样，不做任何真事。 */
const agentMock = {
  seq: 0,
  /** 浏览器预览里「前台占着没有」。真身读 queue_state.running，这里只为了让形状一致。 */
  running: false,
  tasks: [] as AgentTask[],
  events: [] as AgentEvent[],
  /** v0.69：本会话总是允许过的工具（只存内存，和真身一样退出即清）。 */
  sessionAllows: [] as string[],
  /** v0.79：始终允许（写回 pref.v1.always，跨重启）。 */
  alwaysAllows: [] as string[],
  add(task_id: number, kind: AgentEvent["kind"], summary: string, tool: string | null = null, payload: unknown = null) {
    agentMock.events.push({
      id: agentMock.events.length + 1,
      task_id,
      kind,
      tool,
      summary,
      payload_json: payload ? JSON.stringify(payload) : null,
      undo_token: null,
      created_at: Date.now(),
    });
  },
  set(task: AgentTask, patch: Partial<AgentTask>) {
    Object.assign(task, patch, { updated_at: Date.now() });
  },
};

/** 浏览器预览用的假记忆：六类各一条，外加一条候选。
 *  真机里这些来自引导第 3 步和 Agent 的 memory.save。 */
function seedMemory(): MemoryItem[] {
  const now = Date.now();
  const mk = (
    key: string, value: string, kind: string, layer: string,
    conf: number, pinned: boolean, src: string, daysAgo: number,
  ): MemoryItem => ({
    key, value, source: src, kind, layer, conf, pinned, hits: 0,
    updated_at: now - daysAgo * 86400000,
  });
  return [
    mk("deep_hours", "上午九点到十一点做深度工作，这个时段别排会", "pref", "core", 1, true, "引导", 12),
    mk("project", "Helm：桌面工作台，目标是「一天十秒看完」", "project", "core", 1, true, "引导", 12),
    mk("proactive_limit", "主动打扰一天最多 3 次，静默 22:00–08:00", "pref", "core", 1, false, "引导", 12),
    mk("routine:3f2a9c11d4b8e7a6", "周会前 15 分钟要一份上周的原型对比", "routine", "core", 0.82, false, "推断 2 次", 4),
    mk("person:8b7c1d20aa93f5e1", "林哲是设计评审的对接人，改稿直接找他", "person", "core", 0.9, false, "note:评审要点", 3),
    mk("fact:5c9e77aa10b4d3c2", "导出 PDF 时喜欢 A4 横向、百叶窗装订", "fact", "archival", 1, false, "你改的", 9),
    mk("event:1a4f88c07e2b9d35", "10.29 那次发布回滚过一次，原因是图标缓存没清", "event", "archival", 0.88, false, "推断", 16),
    mk("pref:9d2cbb4071ee83fa", "看结论之前不想看过程，先给一句话", "pref", "archival", 0.75, false, "推断 2 次", 6),
    mk("project:44aa10de9f77c2b0", "下个版本要做技能面板，先做晨间简报那一个", "project", "cand", 0.55, false, "推断 1 次", 2),
    mk("routine:77c1ab30de920f84", "下午三点后效率明显下降，别在那时排硬活", "routine", "cand", 0.5, false, "推断 1 次", 1),
  ];
}

const mem = {
  memory: seedMemory() as MemoryItem[],
  seq: 3,
  events: seedEvents(),
  eventSeq: 9,
  // 布局也放内存：浏览器里刷新一下还在，方便调样式。
  settings: {} as Record<string, string>,
  backups: [] as { name: string; path: string; bytes: number; created_at: number; kind: string; app_version: string; counts: { notes: number; todos: number; apps: number; clips: number } | null; valid: boolean; error: string | null }[],
  lastRestore: null as { at: number; ok: boolean; from: string; message: string; old_kept: string | null; safety: string | null } | null,
  // 浏览器预览用的假云同步回执（v0.88）。
  syncLast: null as { action: string; at: number; bytes: number; created_at: number; device: string; counts: Record<string, number> | null; safety?: string | null } | null,
  // 浏览器预览用的假回收站：一条可还原的文件，方便调数据页那种列表样式。
  trash: [
    { id: 1, original_path: "C:/Users/me/Documents/old-draft.md", name: "old-draft.md", kind: "file", size: 2048, created_at: Date.now() - 3_600_000 },
  ] as { id: number; original_path: string; name: string; kind: string; size: number; created_at: number }[],
  trashSeq: 2,
  todos: [] as MemTodo[],
  // 浏览器预览里模拟 Rust 的重复元数据（todos 的 repeat_due_origin / done_spawned_todo_id 两列）：id → { origin, spawn }。
  todoRepeat: new Map<number, { origin: number | null; spawn: number | null }>(),
  // 浏览器预览用的假剪贴板：三种类型各来一条，好调样式与标签。
  clips: [
    { id: 1, kind: "link", content: "https://linear.app/design/helm", image_path: null, pinned: false, created_at: Date.now() - 120_000 },
    { id: 2, kind: "code", content: "const theme = createTheme({ mode: 'dark' })", image_path: null, pinned: false, created_at: Date.now() - 1_080_000 },
    { id: 3, kind: "image", content: null, image_path: "C:/x/shot.png", pinned: true, created_at: Date.now() - 3_600_000 },
    { id: 4, kind: "text", content: "明天上午十点跟设计对齐一下导航层级", image_path: null, pinned: false, created_at: Date.now() - 5_400_000 },
  ] as Clip[],
  notes: [
    {
      id: 1,
      title: "周会记录 · 11/11",
      content: "① Helm 首屏要能在 3 秒内看懂\n② 天气 API 换 open-meteo\n③ 全局键先做 Ctrl+Shift+Space",
      pinned: false,
      created_at: Date.now() - 7200_000,
      updated_at: Date.now() - 1800_000,
      folder_id: 1,
      tags: [{ id: 1, name: "会议", color: "cyan" }],
    },
    {
      id: 2,
      title: "Tauri 2 的坑",
      content: "visible:false 建窗之后必须自己 show；否则一台黑屏。\n全屏要在首帧后设，否则会闪。",
      pinned: true,
      created_at: Date.now() - 86400_000,
      updated_at: Date.now() - 3600_000,
      folder_id: 1,
      tags: [{ id: 2, name: "开发", color: "lime" }],
    },
  ] as Note[],
  // 速记增强（v0.49）在浏览器预览里的一份内存数据：一个文件夹、两个标签。
  noteFolders: [
    { id: 1, name: "工作", parent_id: null, sort: 1, count: 2 },
  ] as NoteFolder[],
  noteTrash: [] as NoteTrash[],
  noteTrashSeq: 1,
  noteTags: [
    { id: 1, name: "会议", color: "cyan", count: 1 },
    { id: 2, name: "开发", color: "lime", count: 1 },
  ] as NoteTagCount[],
  noteFolderSeq: 2,
  noteTagSeq: 3,
  // 浏览器预览用的假应用表：名字取得像真的开始菜单，免得调样式时对不上字号。
  apps: [
    { id: 1, name: "Visual Studio Code", kind: "lnk", target: "C:/x/Code.lnk", category: "开发", launch_count: 128, last_launched_at: Date.now() - 300_000 },
    { id: 2, name: "Chrome", kind: "lnk", target: "C:/x/chrome.lnk", category: null, launch_count: 96, last_launched_at: Date.now() - 900_000 },
    { id: 3, name: "微信", kind: "lnk", target: "C:/x/wechat.lnk", category: null, launch_count: 74, last_launched_at: Date.now() - 1800_000 },
    { id: 4, name: "Figma", kind: "lnk", target: "C:/x/figma.lnk", category: "设计", launch_count: 51, last_launched_at: Date.now() - 5400_000 },
    { id: 5, name: "Windows Terminal", kind: "lnk", target: "C:/x/wt.lnk", category: "开发", launch_count: 43, last_launched_at: Date.now() - 7200_000 },
    { id: 6, name: "Notion", kind: "lnk", target: "C:/x/notion.lnk", category: null, launch_count: 30, last_launched_at: Date.now() - 86400_000 },
    { id: 7, name: "企业微信", kind: "lnk", target: "C:/x/wxwork.lnk", category: null, launch_count: 22, last_launched_at: Date.now() - 90000_000 },
    { id: 8, name: "Fiddler", kind: "lnk", target: "C:/x/fiddler.lnk", category: "开发", launch_count: 9, last_launched_at: Date.now() - 172800_000 },
    { id: 9, name: "Spotify", kind: "lnk", target: "C:/x/spotify.lnk", category: null, launch_count: 6, last_launched_at: Date.now() - 200000_000 },
    { id: 10, name: "计算器", kind: "lnk", target: "C:/x/calc.lnk", category: null, launch_count: 2, last_launched_at: null },
    { id: 11, name: "画图", kind: "lnk", target: "C:/x/mspaint.lnk", category: null, launch_count: 0, last_launched_at: null },
    { id: 12, name: "PowerShell 7", kind: "lnk", target: "C:/x/pwsh.lnk", category: "开发", launch_count: 0, last_launched_at: null },
  ] as AppItem[],
};

/** 浏览器的内存预览：速记的增删改标签/文件夹后把计数与标签数重新算一遍。 */
function refreshNoteCounts() {
  for (const f of mem.noteFolders) f.count = mem.notes.filter((n) => n.folder_id === f.id).length;
  for (const t of mem.noteTags) t.count = mem.notes.filter((n) => (n.tags ?? []).some((x) => x.id === t.id)).length;
}

/** 浏览器预览用的日程。真实时间由后端算，这里只求形状对。 */
const schedMock = [
  { key: "morning", at: "08:30", enabled: true, fired_today: true, next_at: Date.now() + 3 * 3600_000, today: false },
  { key: "evening", at: "18:30", enabled: true, fired_today: false, next_at: Date.now() + 5 * 3600_000, today: true },
];

/** 浏览器预览用的技能。形状与 skills::list 一致：七份内置 SKILL.md。 */
function seedSkills(): SkillItem[] {
  const mk = (
    name: string, title: string, when: string, tools: string[], steps: string[],
    output: string, budget: number, builtin: boolean, enabled = true, recent: SkillRecent[] = [],
  ): SkillItem => ({
    name, title, when, tools, steps, output, budget_tokens: budget, budget_stated: budget, budget_time: 20,
    builtin, enabled, error: null, source: "", recent,
  });
  return [
    mk("day-review", "日终复盘", "每天 18:30，或你说「把今天收尾」",
      ["today.get", "todo.list", "note.search", "memory.save", "plan.update"],
      ["统计今天完成率与专注轮次", "列出未完成项，判断顺延还是放弃", "把值得记住的偏好写进记忆（候选）", "给明天的第一条建议"],
      "完成率 + 未完成 + 明日建议；≤ 120 字", 8000, true),
    mk("inbox-zero", "收件箱清空", "剪贴板超过 20 条，或你说「清一下剪贴板」",
      ["clipboard.list", "note.create", "memory.search"],
      ["按类型给剪贴板分组：链接 / 代码 / 图片 / 文本", "链接按域名归档到「参考 / 设计」等目录", "删除重复项与 7 天前的临时内容", "不确定的先留在原地，不猜"],
      "归档 N 条 / 删除 M 条 / 留下 K 条待确认", 5000, true),
    mk("morning-brief", "晨间简报", "每天 08:30，或你说「今天怎么样」",
      ["today.get", "todo.list", "note.search", "memory.search", "plan.update"],
      ["读今天待办与日程，找出 3 件最重要的事", "读昨天未完成项，判断是否顺延", "检索相关记忆（上午不开会 / 项目节点）", "需要时补 1 条外部信息（只 1 条，不铺开）"],
      "3 件事 + 下一项 + 1 条建议；≤ 120 字", 8000, true, true,
      [{ at: Date.now() - 3600_000, status: "ok", summary: "3 件事 · 下一项 09:00 吃药", steps: 6 }]),
    mk("paper-digest", "论文速读", "你拖进一个 PDF，或说「这篇讲了什么」",
      ["note.search", "note.create", "memory.search"],
      ["先读摘要、结论、图表标题", "用 grep 找方法名与数据集", "提炼 3 条结论 + 1 条局限", "写成一条速记，带原文页码"],
      "3 条结论 + 局限 + 速记链接", 20000, false, true,
      [{ at: Date.now() - 86400_000, status: "ok", summary: "3 篇 arXiv 论文 · 1 篇进了速记", steps: 4 }]),
    mk("pre-meeting", "会前准备", "日历事件前 15 分钟，或你说「准备一下评审」",
      ["today.get", "todo.list", "note.search", "memory.search"],
      ["读这场会的参会人、时间、地点", "检索与会议主题相关的速记与历史任务", "列出 3 个待确认点，标出来源", "把材料链接放到手边，不展开阅读"],
      "3 条待确认点 + 材料路径；≤ 100 字", 6000, true),
    mk("rename-batch", "批量重命名", "你说「把这些截图按日期重命名」",
      ["today.get", "note.create"],
      ["glob 出目标文件，先打印将改成的名字", "遇到重名加序号，不覆盖", "移动而不是复制，进 checkpoint", "失败一条就整体回滚"],
      "改名 N 个 / 跳过 M 个（重名）+ 撤销入口", 4000, false, false,
      [{ at: Date.now() - 3 * 86400_000, status: "skip", summary: "你点了跳过", steps: 1 }]),
    mk("weekly-review", "每周复盘", "每周五 17:30",
      ["todo.list", "today.get", "note.search", "memory.search"],
      ["汇总本周完成的任务与专注时长", "找出被反复推迟的 2 件事", "回顾本周新增/改过的记忆", "给下周 3 个重点"],
      "本周数字 + 2 个卡点 + 下周 3 件事", 10000, true, true,
      [{ at: Date.now() - 2 * 86400_000, status: "ok", summary: "专注 6h20m · 比上周多 1h", steps: 5 }]),
  ];
}
const skillMock = seedSkills();

/** 扩展（v0.91）的浏览器预览数据：初始为空，新建/编辑都只留在内存里。 */
const extMock: ExtensionItem[] = [];

/** 浏览器预览用的变更。真实数据来自 change_log（Rust），这里只求形状对：
 *  一次任务写三处、单处可撤销/不可撤销都有、昨天一条。 */
const changeMock: any[] = [
  {
    id: 9, task_id: 12, task_goal: "把今天的事理一下", tool: "todo.update", op: "update",
    path: "todos/ 吃药", added: 1, removed: 1, undoable: true, undone_at: null,
    summary: "改了「吃药」",
    diff: [
      { kind: "del", text: "- 截止：2026-12-14 08:30" },
      { kind: "add", text: "+ 截止：2026-12-14 09:00" },
    ],
    created_at: Date.now() - 2400_000,
  },
  {
    id: 8, task_id: 12, task_goal: "把今天的事理一下", tool: "todo.create", op: "create",
    path: "todos/ 交设计稿", added: 1, removed: 0, undoable: true, undone_at: null,
    summary: "加了「交设计稿」",
    diff: [
      { kind: "add", text: "+ 交设计稿" },
      { kind: "add", text: "+ 截止 2026-12-14 10:00" },
    ],
    created_at: Date.now() - 3000_000,
  },
  {
    id: 7, task_id: 12, task_goal: "把今天的事理一下", tool: "app.launch", op: "run",
    path: "app/ Visual Studio Code", added: 0, removed: 0, undoable: false, undone_at: null,
    summary: "打开了「Visual Studio Code」",
    diff: [{ kind: "ctx", text: "启动 Visual Studio Code，已在前台或已还原" }],
    created_at: Date.now() - 3300_000,
  },
  {
    id: 6, task_id: 9, task_goal: "写一份评审要点", tool: "note.create", op: "create",
    path: "notes/ 评审要点", added: 1, removed: 0, undoable: true, undone_at: null,
    summary: "写了「评审要点」",
    diff: [{ kind: "add", text: "+ 评审要点" }],
    created_at: Date.now() - 86400_000 - 3600_000,
  },
];

/** 浏览器预览用的通知：一条固定日程、一条普通、三条被挡下。
 *  造这几条不是为了好看，是为了让「三个数字要对得上」在预览里也能被验到。 */
function seedNotify(): { items: NtItem[]; state: NtState } {
  const now = Date.now();
  const t = (h: number, m: number) => {
    const d = new Date();
    d.setHours(h, m, 0, 0);
    return d.getTime();
  };
  const items: NtItem[] = [
    {
      id: 1, skill: "morning-brief", title: "今天三件事：评审材料、周报、面试",
      body: "评审 10:30 开始，材料还差 1 页对比图。", ritual: true, held: false, why: null,
      read: false, created_at: t(8, 30), task_id: null, todo_id: null, event_id: null,
    },
    {
      id: 2, skill: "pre-meeting", title: "设计评审 15 分钟后开始",
      body: "3 个待确认点已整理，2 份旧纪要放在手边。", ritual: false, held: false, why: null,
      read: false, created_at: t(10, 15), task_id: null, todo_id: null, event_id: null,
    },
    {
      id: 3, skill: "inbox-zero", title: "剪贴板堆了 23 条",
      body: null, ritual: false, held: true, why: "专注中 · 12:00 后再问",
      read: false, created_at: t(11, 2), task_id: null, todo_id: null, event_id: null,
    },
    {
      id: 4, skill: "day-review", title: "中午要不要收个尾",
      body: null, ritual: false, held: true, why: "18:30 还有一次 · 别重复",
      read: false, created_at: t(13, 20), task_id: null, todo_id: null, event_id: null,
    },
    {
      id: 5, skill: "weekly-review", title: "本周复盘可以提前",
      body: null, ritual: false, held: true, why: "和记忆「周五别排评审」冲突",
      read: false, created_at: t(16, 40), task_id: null, todo_id: null, event_id: null,
    },
  ];
  return {
    items,
    state: {
      used: 1, budget: 3, unread: 2, muted_until: null,
      next_at: now + 3600_000, next_name: "晨间简报", today: "",
      quiet_from: "22:00", quiet_to: "08:00", quiet: false,
    },
  };
}

const ntMock = seedNotify();

/** 浏览器预览用的「回来这一趟」账本：做完 3、要你 2、挡下 1（共 6 件），
 *  正好覆盖卡片的「最多露 2 条要你」、抽屉三段与 ↳why。 */
const awayMock = {
  dismissed: false,
  seen: 0,
  span: "2 小时 15 分",
  since_at: "09:12",
  report: {
    since: Date.now() - 2 * 3600_000 - 15 * 60_000,
    done: [
      { tool: "note.create", text: "把 3 条语音记成了待办", label: "", meta: "09:58", why: null, id: 1 },
      { tool: "clipboard.pin", text: "归档 7 条剪贴板链接", label: "", meta: "10:41", why: null, id: 2 },
      { tool: "file.trash", text: "下载文件夹清出 214MB", label: "", meta: "11:03", why: null, id: 3 },
    ],
    need: [
      { tool: "ask_user", text: "「陈工」是陈敬还是陈屿？两条都像", label: "答一句", meta: "10:16", why: null, id: 4 },
      { tool: "shell.run", text: "scripts/clean.sh 要删 3 个目录", label: "看一眼", meta: "10:32", why: null, id: 5 },
    ],
    held: [
      { tool: "weekly-review", text: "本周复盘可以提前", label: "", meta: "11:20", why: "12:30 还有一次 · 别重复", id: 6 },
    ],
  } as AwayReport,
};

function agentMockStart(a: any): AgentTask {
  const id = ++agentMock.seq;
  const task: AgentTask = {
    id,
    goal: a.goal,
    status: "planning",
    waiting_kind: null,
    waiting_id: null,
    trigger: a.trigger ?? "manual",
    skill: null,
    plan_json: null,
    ask_json: null,
    ask_answers: null,
    ask_assumed: null,
    ask_count: 0,
    parent_id: null,
    step: 0,
    step_base: 0,
    token_base: 0,
    budget_tokens: 30000,
    used_tokens: 0,
    error: null,
    created_at: Date.now(),
    updated_at: Date.now(),
  };
  agentMock.tasks.push(task);
  agentMock.add(id, "router", "收到，开始规划");
  const plan = { steps: ["看今天有什么", "把三件最要紧的挑出来", "排到时间轴上"] };
  setTimeout(() => {
    agentMock.add(id, "thought", "先看一眼今天。");
    agentMock.add(id, "tool", "今天 3 条待办、1 个日程", "today.get", {
      call_id: "c1",
      args: {},
      result: { ok: true, summary: "今天 3 条待办、1 个日程", data: {} },
    });
    agentMock.set(task, { step: 2, plan_json: JSON.stringify(plan) });
    agentMock.add(id, "tool", "计划 3 步", "plan.update", {
      call_id: "c2",
      args: plan,
      result: { ok: true, summary: "计划 3 步", data: plan },
    });
    agentMock.add(id, "approval", "要加一条待办「整理评审意见」，等你点头", "todo.create", {
      call_id: "c3",
      args: { title: "整理评审意见", due: "2026-11-11 18:00" },
      perm: "ask",
      impact: "新建待办「整理评审意见」，截止 2026-11-11 18:00",
      // v0.81：审批前先干跑「将改什么」（与 Rust agent::dry_run 同形）。
      dry: {
        ok: true,
        summary: "将新建待办「整理评审意见」",
        data: { dry: true, lines: ["新建待办「整理评审意见」", "截止 2026-11-11 18:00", "不设提醒", "优先级：高"] },
      },
    });
    agentMock.set(task, { status: "waiting", waiting_kind: "approval", waiting_id: "c3", step: 3 });
  }, 500);
  return task;
}

/** 浏览器预览里的队列。真身在 SQLite 的 agent_queue 表（DESIGN §23）。 */
const queueMock: QueueItem[] = [
  {
    id: 1, goal: "把这周的会议纪要合并成一份", trigger: "manual", skill: null,
    source: "手动", state: "waiting", why: null, created_at: Date.now() - 120000,
  },
  {
    id: 2, goal: "整理下载文件夹，按类型归档", trigger: "skill.inbox-zero", skill: "inbox-zero",
    source: "技能", state: "held", why: "模型还没配 Key · 去设置里填上就能接着跑", created_at: Date.now() - 60000,
  },
];

// 浏览器预览里的 MCP 目录（真身在 mcp::list_servers，会真去连）。给一台示例服务器，
// 让设置 · MCP 页的三种状态（连通有工具 / 连不上 / 未测）都能看到。
const mcpMock: McpServerView[] = [
  {
    name: "demo-files", transport: "stdio", command: "npx", args: ["-y", "@modelcontextprotocol/server-filesystem", "C:/Users/me/Documents"],
    env: {}, url: "", headers: {}, enabled: true, timeout_ms: 60000,
    tools: [
      { name: "mcp__demo-files__list_dir", raw: "list_dir", title: "列出目录", desc: "列出某个目录下的文件与子目录。", read_only: true, kind: "read", risk: 0 },
      { name: "mcp__demo-files__read_file", raw: "read_file", title: "读文件", desc: "读取一个文本文件的内容。", read_only: true, kind: "read", risk: 0 },
      { name: "mcp__demo-files__write_file", raw: "write_file", title: "写文件", desc: "创建或覆盖一个文件。", read_only: false, kind: "act", risk: 1 },
    ],
    ok: true, checked: true, error: null, latency_ms: 42, server_info: "helm-mock 0.81.0", protocol: "2025-06-18", perm: "ask", perm_custom: false,
  },
];

/** 命令面板预览（v0.48，与 Rust peek.rs 的 Peek 同形状）：Ctrl+Enter 取一条结果的完整内容。 */
export interface PeekField {
  label: string;
  value: string;
}

export interface PeekItem {
  kind: string;
  id: number;
  key: string;
  kind_label: string;
  title: string;
  body: string;
  fields: PeekField[];
  image: string | null;
}

/** v0.100：浏览器预览版里的启动参数 / 工作目录清洗，与 Rust apps::clean_launch_args / clean_launch_dir 同一口径。 */
function appArgsClean(raw: unknown): string | null {
  if (raw === undefined || raw === null) return null;
  const t = String(raw).trim();
  if (!t) return null;
  if (/[\u0000-\u001f\u007f]/.test(t)) throw "启动参数不能包含换行或控制字符";
  if ([...t].length > 1000) throw "启动参数最多 1000 个字";
  return t;
}
function appDirClean(raw: unknown): string | null {
  if (raw === undefined || raw === null) return null;
  const t = String(raw).trim().replace(/^"+|"+$/g, "").trim();
  if (!t) return null;
  if (/[\u0000-\u001f\u007f]/.test(t)) throw "工作目录不能包含换行或控制字符";
  if ([...t].length > 500) throw "工作目录最多 500 个字";
  return t;
}
const mock: Record<string, (a: any) => unknown> = {
  app_ready: () => null,
  // 浏览器预览里没有 WinRT 定位：给一个固定的杭州坐标，让天气那条路能走通。
  geo_locate: () => ({ lat: 30.2937, lon: 120.1614, accuracy: 1200 }),
  app_info: () => ({
    version: "0.100.0",
    data_dir: "%APPDATA%\\Helm",
    db_path: "%APPDATA%\\Helm\\app.db",
    portable: false,
    os: "windows",
    arch: "aarch64",
  }),
  note_list: () =>
    [...mem.notes]
      .sort((a, b) => Number(b.pinned) - Number(a.pinned) || b.updated_at - a.updated_at)
      .map((n) => ({ ...n, tags: (n.tags ?? []).map((t) => ({ ...t })) })),
  note_create: (a) => {
    const now = Date.now();
    const n: Note = {
      id: mem.seq++,
      title: a.title || a.content.split("\n")[0].slice(0, 40),
      content: a.content,
      pinned: false,
      created_at: now,
      updated_at: now,
      folder_id: null,
      tags: [],
    };
    mem.notes.unshift(n);
    return n;
  },
  note_update: (a) => {
    const n = mem.notes.find((x) => x.id === a.id);
    if (!n) throw "没有这条笔记";
    n.title = a.title;
    n.content = a.content;
    n.updated_at = Date.now();
    return null;
  },
  note_trash: (a) => {
    const n = mem.notes.find((x) => x.id === a.id);
    if (!n) throw `没有 id=${a.id} 的笔记`;
    mem.notes = mem.notes.filter((x) => x.id !== a.id);
    const ts = Date.now();
    mem.noteTrash.unshift({ ...n, updated_at: ts, deleted_at: ts, tags: (n.tags ?? []).map((t) => ({ ...t })) });
    refreshNoteCounts();
    return null;
  },
  // ---- 最近删除（v0.51）：与 notes.rs 的 deleted_list / note_restore / note_purge / note_purge_all 同口径。
  notes_deleted_list: (a) => {
    const limit = Number(a.limit) || 100;
    return [...mem.noteTrash]
      .sort((x, y) => y.deleted_at - x.deleted_at || y.id - x.id)
      .slice(0, Math.max(1, Math.min(500, limit)))
      .map((n) => ({ ...n, tags: (n.tags ?? []).map((t) => ({ ...t })) }));
  },
  note_restore: (a) => {
    const i = mem.noteTrash.findIndex((x) => x.id === a.id);
    if (i < 0) throw `没有 id=${a.id} 的已删除笔记`;
    const t = mem.noteTrash[i];
    const now = Date.now();
    const n: Note = {
      ...t,
      updated_at: now,
      folder_id: t.folder_id != null && mem.noteFolders.some((f) => f.id === t.folder_id) ? t.folder_id : null,
      tags: (t.tags ?? []).map((x) => ({ ...x })),
    } as Note;
    mem.noteTrash.splice(i, 1);
    mem.notes.unshift(n);
    refreshNoteCounts();
    return { ...n, tags: (n.tags ?? []).map((x) => ({ ...x })) };
  },
  note_purge: (a) => {
    const i = mem.noteTrash.findIndex((x) => x.id === a.id);
    if (i < 0) throw `没有 id=${a.id} 的已删除笔记`;
    mem.noteTrash.splice(i, 1);
    return null;
  },
  note_purge_all: () => {
    const n = mem.noteTrash.length;
    mem.noteTrash = [];
    return n;
  },
  note_search: (a) => {
    const q = String(a.q).toLowerCase();
    return mem.notes.filter((n) => n.title.toLowerCase().includes(q) || n.content.toLowerCase().includes(q));
  },
  // ---- 速记增强（v0.49）：浏览器预览里的内存实现，口径与 Rust notes.rs 对齐。
  // v0.57：与 notes::page / notes::counts 同口径的 SQL 级筛选分页。
  notes_page: (a) => {
    const limit = Math.max(0, Math.floor(Number(a.limit) || 50));
    const offset = Math.max(0, Math.floor(Number(a.offset) || 0));
    const terms = String(a.q ?? "").toLowerCase().split(/\s+/).filter(Boolean);
    const all = [...mem.notes]
      .filter((n) => {
        const fid = n.folder_id ?? null;
        const byScope = a.unfiled ? fid === null : a.folder_id != null ? fid === Number(a.folder_id) : true;
        const byTag = a.tag_id == null ? true : (n.tags ?? []).some((t) => t.id === Number(a.tag_id));
        const byQ = terms.every((t) => (n.title ?? "").toLowerCase().includes(t) || (n.content ?? "").toLowerCase().includes(t));
        return byScope && byTag && byQ;
      })
      .sort((x, y) => Number(y.pinned) - Number(x.pinned) || y.updated_at - x.updated_at || x.id - y.id);
    return {
      items: all.slice(offset, offset + limit).map((n) => ({ ...n, tags: (n.tags ?? []).map((t) => ({ ...t })) })),
      total: all.length,
      offset,
      limit,
    };
  },
  notes_counts: () => ({ all: mem.notes.length, unfiled: mem.notes.filter((n) => (n.folder_id ?? null) === null).length }),
  // v0.65 双链：正文里 [[当前标题]] 指向它的未删速记（与 Rust notes::links 同口径）。
  notes_links: (a) => {
    const id = Number(a.id);
    const t = mem.notes.find((n) => n.id === id);
    if (!t) throw `没有 id=${id} 的笔记`;
    const key = String(t.title ?? "").trim().toLowerCase();
    if (!key) return [];
    return mem.notes
      .filter((n) => n.id !== id && mem.noteTrash.every((x) => x.id !== n.id))
      .filter((n) => {
        const src = String(n.content ?? "");
        let i = 0;
        while (i < src.length) {
          const a0 = src.indexOf("[[", i);
          if (a0 < 0) break;
          const b0 = src.indexOf("]]", a0 + 2);
          if (b0 < 0) break;
          const nest = src.indexOf("[[", a0 + 2);
          if (nest >= 0 && nest < b0) { i = nest; continue; }
          const inner = src.slice(a0 + 2, b0);
          i = b0 + 2;
          if (inner.includes("\n") || inner.includes("\r")) continue;
          const tr = inner.replace(/\u0000/g, "").trim();
          if (!tr || Array.from(tr).length > 60 || tr.startsWith("#")) continue;
          if (tr.toLowerCase() === key) return true;
        }
        return false;
      })
      .sort((x, y) => x.id - y.id)
      .map((n) => ({ id: n.id, title: n.title }));
  },
  notes_list: (a) => {
    const limit = Number(a.limit) || 200;
    return [...mem.notes]
      .sort((x, y) => Number(y.pinned) - Number(x.pinned) || y.updated_at - x.updated_at)
      .slice(0, limit)
      .map((n) => ({ ...n, tags: (n.tags ?? []).map((t) => ({ ...t })) }));
  },
    notes_search: (a) => {
    // v0.49：与 Rust db::note_search_like 同口径——每个空白分隔的词都要在标题或正文里出现（不区分大小写），置顶优先、再按更新时间。
    const terms = String(a.q).toLowerCase().split(/\s+/).filter(Boolean);
    const limit = Number(a.limit) || 50;
    if (!terms.length || limit <= 0) return [];
    return [...mem.notes]
      .filter((n) => terms.every((t) => (n.title ?? '').toLowerCase().includes(t) || (n.content ?? '').toLowerCase().includes(t)))
      .sort((x, y) => Number(y.pinned) - Number(x.pinned) || y.updated_at - x.updated_at)
      .slice(0, limit)
      .map((n) => ({ ...n, tags: (n.tags ?? []).map((t) => ({ ...t })) }));
  },
  
  note_move: (a) => {
    const n = mem.notes.find((x) => x.id === a.id);
    if (!n) throw `没有 id=${a.id} 的笔记`;
    const fid = a.folder_id ?? null;
    if (fid != null && !mem.noteFolders.some((f) => f.id === fid)) throw `没有 id=${fid} 的文件夹`;
    n.folder_id = fid;
    refreshNoteCounts();
    return null;
  },
  note_pin: (a) => {
    const n = mem.notes.find((x) => x.id === a.id);
    if (!n) throw `没有 id=${a.id} 的笔记`;
    n.pinned = Boolean(a.pinned);
    return null;
  },
  note_tags_set: (a) => {
    const n = mem.notes.find((x) => x.id === a.id);
    if (!n) throw `没有 id=${a.id} 的笔记`;
    const ids = Array.from(new Set<number>((a.tag_ids as number[]) ?? []));
    for (const id of ids) if (!mem.noteTags.some((t) => t.id === id)) throw `没有 id=${id} 的标签`;
    n.tags = mem.noteTags
      .filter((t) => ids.includes(t.id))
      .sort((x, y) => x.name.localeCompare(y.name))
      .map((t) => ({ id: t.id, name: t.name, color: t.color }));
    refreshNoteCounts();
    return n.tags.map((t) => ({ ...t }));
  },
  folder_list: () =>
    [...mem.noteFolders]
      .sort((x, y) => x.sort - y.sort || x.id - y.id)
      .map((f) => ({ ...f, count: mem.notes.filter((n) => n.folder_id === f.id).length })),
  folder_create: (a) => {
    const name = String(a.name ?? "").trim();
    if (!name) throw "文件夹名称不能为空";
    if (name.length > 30) throw "文件夹名称最多 30 个字";
    if (/[\u0000-\u001f]/.test(name)) throw "文件夹名称不能包含换行或控制字符";
    const pid = a.parent_id ?? null;
    if (pid !== null) {
      if (!mem.noteFolders.some((x) => x.id === pid)) throw `没有 id=${pid} 的文件夹`;
      // v0.54：父级已在第 5 层则不能再挂子文件夹。
      let d = 0;
      let cur: number | null = pid;
      while (cur !== null && d < 999) { d++; cur = mem.noteFolders.find((x) => x.id === cur)?.parent_id ?? null; }
      if (d >= 5) throw "文件夹最多嵌套 5 层";
    }
    // v0.54：重名只在同一父级下比较（不区分大小写）。
    if (mem.noteFolders.some((f) => f.name.toLowerCase() === name.toLowerCase() && (f.parent_id ?? null) === pid)) throw `已有同名文件夹「${name}」`;
    const sib = mem.noteFolders.filter((f) => (f.parent_id ?? null) === pid);
    const f: NoteFolder = { id: mem.noteFolderSeq++, name, parent_id: pid, sort: Math.max(0, ...sib.map((x) => x.sort)) + 1, count: 0 };
    mem.noteFolders.push(f);
    return { ...f };
  },
  folder_rename: (a) => {
    const f = mem.noteFolders.find((x) => x.id === a.id);
    if (!f) throw `没有 id=${a.id} 的文件夹`;
    const name = String(a.name ?? "").trim();
    if (!name) throw "文件夹名称不能为空";
    if (name.length > 30) throw "文件夹名称最多 30 个字";
    if (/[\u0000-\u001f]/.test(name)) throw "文件夹名称不能包含换行或控制字符";
    if (mem.noteFolders.some((x) => x.id !== f.id && x.parent_id === f.parent_id && x.name.toLowerCase() === name.toLowerCase())) throw `已有同名文件夹「${name}」`;
    f.name = name;
    return null;
  },
  // v0.54：把文件夹挪到别的父级下（parent_id=null 即顶层）；防环、同父级重名、最多 5 层。
  folder_move: (a) => {
    const f = mem.noteFolders.find((x) => x.id === a.id);
    if (!f) throw `没有 id=${a.id} 的文件夹`;
    const pid = a.parent_id ?? null;
    const countOf = (id: number) => mem.notes.filter((n) => n.folder_id === id).length;
    if (pid !== null) {
      if (!mem.noteFolders.some((x) => x.id === pid)) throw `没有 id=${pid} 的文件夹`;
      if (pid === f.id) throw "不能把文件夹挪到它自己或子文件夹下面";
      // 防环：目标父级的祖先链里不能有自己。
      let cur: number | null = pid;
      let guard = 0;
      while (cur !== null && guard++ < 999) {
        if (cur === f.id) throw "不能把文件夹挪到它自己或子文件夹下面";
        cur = mem.noteFolders.find((x) => x.id === cur)?.parent_id ?? null;
      }
    }
    if ((f.parent_id ?? null) === pid) return { ...f, count: countOf(f.id) };
    if (mem.noteFolders.some((x) => x.id !== f.id && (x.parent_id ?? null) === pid && x.name.toLowerCase() === f.name.toLowerCase())) throw `已有同名文件夹「${f.name}」`;
    // 深度：自己整棵子树的高度 + 新父级的深度（其自身层数）≤ 5。
    const height = (id: number): number => {
      const kids = mem.noteFolders.filter((x) => x.parent_id === id);
      return 1 + (kids.length ? Math.max(...kids.map((k) => height(k.id))) : 0);
    };
    let parentDepth = 0;
    if (pid !== null) {
      let cur: number | null = pid;
      while (cur !== null && parentDepth < 999) { parentDepth++; cur = mem.noteFolders.find((x) => x.id === cur)?.parent_id ?? null; }
    }
    if (parentDepth + height(f.id) > 5) throw "文件夹最多嵌套 5 层";
    const sib = mem.noteFolders.filter((x) => (x.parent_id ?? null) === pid);
    f.parent_id = pid;
    f.sort = Math.max(0, ...sib.map((x) => x.sort)) + 1;
    return { ...f, count: countOf(f.id) };
  },
  folder_delete: (a) => {
    const i = mem.noteFolders.findIndex((x) => x.id === a.id);
    if (i < 0) throw `没有 id=${a.id} 的文件夹`;
    const moved = mem.notes.filter((n) => n.folder_id === a.id).length;
    for (const n of mem.notes) if (n.folder_id === a.id) n.folder_id = null;
    for (const f of mem.noteFolders) if (f.parent_id === a.id) f.parent_id = null;
    mem.noteFolders.splice(i, 1);
    refreshNoteCounts();
    return moved;
  },
  tag_list: () =>
    [...mem.noteTags]
      .sort((x, y) => x.name.localeCompare(y.name) || x.id - y.id)
      .map((t) => ({ ...t, count: mem.notes.filter((n) => (n.tags ?? []).some((x) => x.id === t.id)).length })),
  tag_create: (a) => {
    const name = String(a.name ?? "").trim();
    if (!name) throw "标签名称不能为空";
    if (name.length > 20) throw "标签名称最多 20 个字";
    if (mem.noteTags.some((t) => t.name.toLowerCase() === name.toLowerCase())) throw `已有同名标签「${name}」`;
    const color = a.color ? String(a.color) : null;
    if (color && !(NOTE_TAG_COLORS as readonly string[]).includes(color)) throw `不支持的标签颜色：${color}`;
    const t: NoteTagCount = { id: mem.noteTagSeq++, name, color, count: 0 };
    mem.noteTags.push(t);
    return { ...t };
  },
  // v0.53：改名 / 换色（name 缺省不改名，color 缺省不改色，空串清无色）；只动标签行，速记关联与内容不变。
  tag_update: (a) => {
    const t = mem.noteTags.find((x) => x.id === a.id);
    if (!t) throw `没有 id=${a.id} 的标签`;
    if (a.name !== undefined && a.name !== null) {
      const name = String(a.name).trim();
      if (!name) throw "标签名称不能为空";
      if (/[\u0000-\u001f]/.test(name)) throw "标签名称不能包含换行或控制字符";
      if (name.length > 20) throw "标签名称最多 20 个字";
      if (mem.noteTags.some((x) => x.id !== t.id && x.name.toLowerCase() === name.toLowerCase())) throw `已有同名标签「${name}」`;
      t.name = name;
    }
    if (a.color !== undefined && a.color !== null) {
      const raw = String(a.color).trim();
      if (raw && !(NOTE_TAG_COLORS as readonly string[]).includes(raw)) throw `不支持的标签颜色：${raw}`;
      t.color = raw || null;
    }
    for (const n of mem.notes) for (const nt of n.tags ?? []) if (nt.id === t.id) { nt.name = t.name; nt.color = t.color; }
    for (const n of mem.noteTrash ?? []) for (const nt of n.tags ?? []) if (nt.id === t.id) { nt.name = t.name; nt.color = t.color; }
    return { ...t, count: mem.notes.filter((n) => (n.tags ?? []).some((x) => x.id === t.id)).length };
  },
  tag_delete: (a) => {
    const i = mem.noteTags.findIndex((x) => x.id === a.id);
    if (i < 0) throw `没有 id=${a.id} 的标签`;
    let unlinked = 0;
    for (const n of mem.notes) {
      const before = (n.tags ?? []).length;
      n.tags = (n.tags ?? []).filter((t) => t.id !== a.id);
      unlinked += before - (n.tags ?? []).length;
    }
    mem.noteTags.splice(i, 1);
    refreshNoteCounts();
    return unlinked;
  },
  todo_list: (a) => {
    const limit = Number(a.limit) || 200;
    return [...mem.todos]
      .sort(
        (x, y) =>
          Number(x.done) - Number(y.done) ||
          Number(y.pinned) - Number(x.pinned) ||
          (x.due_at ?? Infinity) - (y.due_at ?? Infinity) ||
          x.created_at - y.created_at,
      )
      .slice(0, limit);
  },
  todo_create: (a) => {
    const now = Date.now();
    // v0.52：重复规则先校验——认不出或没有截止日就报错，不留下半条待办。
    const rawRule = typeof a.repeat_rule === "string" ? a.repeat_rule : null;
    const rule = normalizeRepeat(rawRule);
    const due = a.due_at ?? null;
    if (rule && due === null) throw "重复待办得先有截止日期";
    const t: MemTodo = {
      id: mem.seq++,
      title: String(a.title).trim(),
      note: null,
      done: false,
      due_at: due,
      remind_at: null,
      priority: Math.min(2, Math.max(0, Number(a.priority ?? 1))),
      pinned: false,
      repeat_rule: rule,
      created_at: now,
      updated_at: now,
    };
    mem.todos.push(t);
    mem.todoRepeat.set(t.id, { origin: rule ? due : null, spawn: null });
    return t;
  },
  // 全局搜索（v0.41）：真机里这是 Rust 的 search_all；浏览器预览用一个形状一致的简化版，
  // 好让面板的高亮 / 分组 / 跳转在 vite dev 里也能调。真机是唯一验收口径。
  // v0.48：offset 翻页（默认 0）、kind 只取一类（空 / all = 六类）；与 Rust 一样先全局排序再切页。
  search_all: (a) => {
    const q = String(a.q ?? "").trim();
    const limit = Math.max(1, Math.min(200, Number(a.limit) || 40));
    const offset = Math.max(0, Math.floor(Number(a.offset) || 0));
    const only = String(a.kind ?? "").trim();
    if (only && only !== "all" && !["note", "todo", "clip", "app", "event", "memory"].includes(only)) {
      throw new Error("不支持的搜索来源：" + only);
    }
    const terms = q.split(/\s+/).filter(Boolean);
    if (!terms.length) return [] as SearchHit[];
    const flat = (s: string) => s.split(/\s+/).filter(Boolean).join(" ");
    const fold = (s: string) => s.toLowerCase();
    // 命中区间（原文的字符索引，与 Rust 侧同口径）。预览里只处理逐字符 1:1 的小写折叠。
    const spans = (text: string): [number, number][] => {
      const chars = Array.from(text);
      const out: [number, number][] = [];
      for (const t of terms) {
        const needle = fold(t);
        const folded = chars.map((c) => c.toLowerCase());
        let from = 0;
        while (from + needle.length <= folded.length) {
          if (folded.slice(from, from + needle.length).join("") === needle) {
            out.push([from, from + needle.length]);
            from += needle.length;
          } else from += 1;
        }
      }
      out.sort((x, y) => x[0] - y[0] || x[1] - y[1]);
      const merged: [number, number][] = [];
      for (const [s, e] of out) {
        const last = merged[merged.length - 1];
        if (last && s <= last[1]) last[1] = Math.max(last[1], e);
        else merged.push([s, e]);
      }
      return merged;
    };
    const parts = (text: string): SearchSeg[] => {
      const chars = Array.from(text);
      const out: SearchSeg[] = [];
      let pos = 0;
      for (const [s, e] of spans(text)) {
        if (s > pos) out.push({ text: chars.slice(pos, s).join(""), hit: false });
        out.push({ text: chars.slice(s, e).join(""), hit: true });
        pos = e;
      }
      if (pos < chars.length) out.push({ text: chars.slice(pos).join(""), hit: false });
      return out;
    };
    const excerpt = (text: string, before: number, after: number): string => {
      const chars = Array.from(text);
      const win = before + after;
      if (chars.length <= win) return text;
      const sp = spans(text)[0];
      if (!sp) return chars.slice(0, win).join("") + "…";
      let s = Math.max(0, sp[0] - before);
      const e = Math.min(chars.length, sp[1] + after);
      if (e - s < win) s = Math.max(0, e - win);
      return (s > 0 ? "…" : "") + chars.slice(s, e).join("") + (e < chars.length ? "…" : "");
    };
    const quality = (title: string, body: string, fts: boolean): number => {
      const t = fold(title);
      const b = fold(body);
      const f = fold(q);
      let s = 0;
      if (t === f) s += 46;
      else if (t.startsWith(f)) s += 38;
      else if (t.includes(f)) s += 30;
      else if (terms.every((x) => t.includes(fold(x)))) s += 24;
      if (b.includes(f)) s += 12;
      else if (terms.every((x) => b.includes(fold(x)))) s += 8;
      if (fts) s += 8;
      return s;
    };
    const make = (
      kind: SearchHit["kind"],
      id: number,
      title: string,
      snippet: string,
      score: number,
      ts: number,
      extra: Partial<SearchHit> = {},
    ): SearchHit => ({
      kind,
      id,
      key: kind + "-" + id,
      title,
      snippet,
      title_parts: parts(title),
      snippet_parts: snippet ? parts(snippet) : [],
      score: Math.round(score * 100) / 100,
      ts,
      memory_layer: null,
      clip_kind: null,
      category: null,
      done: null,
      ...extra,
    });
    const out: SearchHit[] = [];
    for (const n of mem.notes) {
      const title = flat(n.title);
      const body = flat(n.content);
      if (!terms.every((x) => fold(title).includes(fold(x)) || fold(body).includes(fold(x)))) continue;
      const fts = terms.some((x) => fold(title).split(/[^a-z0-9\u4e00-\u9fff]+/).includes(fold(x)) || fold(body).split(/[^a-z0-9\u4e00-\u9fff]+/).includes(fold(x)));
      const shownTitle = title || excerpt(body, 16, 52);
      const shownBody = title ? (body ? excerpt(body, 14, 46) : "") : "";
      out.push(make("note", n.id, shownTitle, shownBody, 6 + quality(title || shownTitle, body, fts), n.updated_at));
    }
    for (const t of mem.todos) {
      const title = flat(t.title);
      const body = flat(t.note ?? "");
      if (!terms.every((x) => fold(title).includes(fold(x)) || fold(body).includes(fold(x)))) continue;
      out.push(
        make("todo", t.id, title, body ? excerpt(body, 14, 46) : "", 5 + quality(title, body, false), t.updated_at, {
          done: Boolean(t.done),
        }),
      );
    }
    for (const c of mem.clips) {
      if (!c.content) continue;
      const text = flat(c.content);
      if (!terms.every((x) => fold(text).includes(fold(x)))) continue;
      out.push(make("clip", c.id, excerpt(text, 16, 52), "", 2 + quality(text, "", false), c.created_at, { clip_kind: c.kind }));
    }
    for (const p of mem.apps) {
      const name = flat(p.name);
      if (!terms.every((x) => fold(name).includes(fold(x)))) continue;
      out.push(
        make("app", p.id, name, "", 4 + Math.min(20, Math.max(0, p.launch_count)) * 0.15 + quality(name, "", false), p.last_launched_at ?? 0, {
          category: p.category ?? null,
        }),
      );
    }
    for (const ev of mem.events) {
      const title = flat(ev.title);
      const body = flat(ev.note ?? "");
      if (!terms.every((x) => fold(title).includes(fold(x)) || fold(body).includes(fold(x)))) continue;
      out.push(make("event", ev.id, title, body ? excerpt(body, 14, 46) : "", 3.5 + quality(title, body, false), ev.start_at, { category: ev.category }));
    }
    for (const m of mem.memory) {
      const text = flat(m.value);
      if (!terms.every((x) => fold(text).includes(fold(x)))) continue;
      out.push(make("memory", 0, excerpt(text, 16, 52), "", 4 + quality(text, "", false), m.updated_at, { key: "memory-" + m.key, memory_layer: m.layer }));
    }
    out.sort((x, y) => y.score - x.score || y.ts - x.ts || (x.key < y.key ? -1 : x.key > y.key ? 1 : 0));
    const picked = out.filter((h) => !only || only === "all" || h.kind === only);
    return picked.slice(offset, offset + limit);
  },
  // 命令面板预览（v0.48）：浏览器预览的简化版，与 Rust peek.rs 同口径；真机是唯一验收口径。
  search_peek: (a): PeekItem => {
    const kind = String(a.kind ?? "");
    const id = Number(a.id) || 0;
    const key = String(a.key ?? "").trim();
    const pad = (n: number) => String(n).padStart(2, "0");
    const when = (ms: number | null | undefined) => {
      if (!ms || ms <= 0) return "";
      const d = new Date(ms);
      return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`;
    };
    const fields: PeekField[] = [];
    const field = (label: string, value: string) => {
      if (value && value.trim()) fields.push({ label, value });
    };
    const gone = (what: string): never => {
      throw new Error(what);
    };
    if (kind === "note") {
      const n = mem.notes.find((x) => x.id === id) ?? gone("这条速记已经不在了（可能被删除或清空）");
      if (n.pinned) field("置顶", "已置顶");
      field("字数", `${Array.from(n.content || "").length} 字`);
      field("创建", when(n.created_at));
      field("更新", when(n.updated_at));
      return { kind, id: n.id, key: `note-${n.id}`, kind_label: "速记", title: (n.title || "").trim() || "（无标题速记）", body: n.content || "", fields, image: null };
    }
    if (kind === "todo") {
      const t = mem.todos.find((x) => x.id === id) ?? gone("这条待办已经不在了");
      field("状态", t.done ? "已完成" : "未完成");
      field("优先级", t.priority === 0 ? "低" : t.priority === 2 ? "高" : "中");
      if (t.pinned) field("置顶", "已置顶");
      if (t.due_at) field("截止", when(t.due_at));
      if (t.remind_at) field("提醒", when(t.remind_at));
      field("创建", when(t.created_at));
      field("更新", when(t.updated_at));
      return { kind, id: t.id, key: `todo-${t.id}`, kind_label: t.done ? "待办 · 已完成" : "待办", title: (t.title || "").trim() || "（无标题待办）", body: t.note || "", fields, image: null };
    }
    if (kind === "clip") {
      const c = mem.clips.find((x) => x.id === id) ?? gone("这条剪贴板记录已经不在了");
      const label = ({ link: "链接", code: "代码", image: "图片", file: "文件" } as Record<string, string>)[c.kind] || "文本";
      field("类型", label);
      if (c.pinned) field("置顶", "已置顶");
      field("时间", when(c.created_at));
      const raw = c.content || "";
      const oneLine = raw.split(/\s+/).filter(Boolean).join(" ");
      const title = c.kind === "image" && !oneLine ? "（图片）" : Array.from(oneLine).length > 48 ? Array.from(oneLine).slice(0, 48).join("") + "…" : oneLine;
      let image: string | null = null;
      if (c.kind === "image") {
        if (c.image_path) field("原图", c.image_path);
        field("图片", "（浏览器预览里不显示真实图片）");
      } else if (c.image_path) field("文件", c.image_path);
      return { kind, id: c.id, key: `clip-${c.id}`, kind_label: `剪贴板 · ${label}`, title, body: raw, fields, image };
    }
    if (kind === "app") {
      const p = mem.apps.find((x) => x.id === id) ?? gone("这个应用已经不在了（可能重新扫描后移除了）");
      field("类型", p.kind === "system" ? "系统工具" : "应用");
      if (p.category) field("分类", p.category);
      field("启动次数", `${p.launch_count} 次`);
      field("上次启动", p.last_launched_at ? when(p.last_launched_at) : "还没有用过");
      field("路径", p.target);
      return { kind, id: p.id, key: `app-${p.id}`, kind_label: "应用", title: p.name, body: "", fields, image: null };
    }
    if (kind === "event") {
      const e = mem.events.find((x) => x.id === id) ?? gone("这条日程已经不在了");
      const cat = ({ work: "工作", personal: "个人", reminder: "提醒" } as Record<string, string>)[e.category] || "日程";
      field("分类", cat);
      field("开始", when(e.start_at));
      field("结束", when(e.end_at));
      if (e.all_day) field("全天", "是");
      return { kind, id: e.id, key: `event-${e.id}`, kind_label: `日历 · ${cat}`, title: (e.title || "").trim() || "（无标题日程）", body: e.note || "", fields, image: null };
    }
    if (kind === "memory") {
      if (!key) return gone("缺少记忆的 key");
      const m = mem.memory.find((x) => x.key === key) ?? gone("这条记忆已经不在了（可能被移除或合并）");
      const layer = ({ core: "核心", archival: "归档", cand: "候选" } as Record<string, string>)[m.layer] || "归档";
      field("层", layer);
      field("类型", m.kind);
      field("来源", m.source);
      field("置信度", Number(m.conf).toFixed(2));
      if (m.pinned) field("常驻", "是");
      field("被命中", `${m.hits} 次`);
      field("更新", when(m.updated_at));
      return { kind, id: 0, key: `memory-${m.key}`, kind_label: `记忆 · ${layer}`, title: m.key, body: m.value, fields, image: null };
    }
    return gone("不支持的预览来源：" + kind);
  },
  todo_get: (a) => mem.todos.find((x) => x.id === a.id) ?? null,
  todo_update: (a) => {
    const t = mem.todos.find((x) => x.id === a.id);
    if (!t) throw `没有 id=${a.id} 的待办`;
    const meta = mem.todoRepeat.get(t.id) ?? { origin: null, spawn: null };
    const prevTitle = t.title;
    const prevNote = t.note;
    const prevDue = t.due_at ?? null;
    const prevRemind = t.remind_at ?? null;
    const prevPri = t.priority;
    const prevPin = t.pinned;
    const prevRule = t.repeat_rule ?? null;
    // 与真机一样先算后写：校验失败时原条目一个字段都不动。
    const title = typeof a.title === "string" && a.title.trim() ? a.title.trim() : prevTitle;
    const note = typeof a.note === "string" ? a.note : prevNote;
    // 与真机 commands.rs 的 todo_update 保持同一套协议：清空走 clear_due / clear_remind / clear_repeat 布尔
    // （Tauri 会把显式的 due_at:null 当成「这次不改」，所以前端不再传 null）。
    let due = prevDue;
    if (a.clear_due === true) due = null;
    else if (typeof a.due_at === "number") due = a.due_at;
    let remind = prevRemind;
    if (a.clear_remind === true) remind = null;
    else if (typeof a.remind_at === "number") remind = a.remind_at;
    const pri = typeof a.priority === "number" ? a.priority : prevPri;
    const pin = typeof a.pinned === "boolean" ? a.pinned : prevPin;
    // 重复规则三态（v0.52）：clear_repeat → 清成一次性；repeat_rule 给值（空串按清空）→ 校验并设置；都不给 → 不动。
    let rule: string | null = prevRule;
    if (a.clear_repeat === true) {
      rule = null;
    } else if (typeof a.repeat_rule === "string") {
      rule = normalizeRepeat(a.repeat_rule);
    }
    if (rule && due === null) throw "重复待办得先有截止日期";
    const ruleChanged = rule !== prevRule;
    const dueChanged = due !== prevDue;
    // 锚：规则刚设上/换过、或截止日改了 → 用新的 due；否则保留原来的锚（monthly 的日号不丢）。
    const origin = rule === null ? null : ruleChanged || dueChanged || meta.origin === null ? due : meta.origin;
    const changed =
      title !== prevTitle ||
      note !== prevNote ||
      due !== prevDue ||
      remind !== prevRemind ||
      pri !== prevPri ||
      pin !== prevPin ||
      ruleChanged;
    t.title = title;
    t.note = note;
    t.due_at = due;
    t.remind_at = remind;
    t.priority = pri;
    t.pinned = pin;
    t.repeat_rule = rule;
    mem.todoRepeat.set(t.id, { origin, spawn: ruleChanged ? null : meta.spawn });
    // 这条若是某条重复待办生成的下一次、而这次真改了它：解除归属，撤销完成时不再撤回它。
    if (changed) {
      for (const [, m] of mem.todoRepeat) if (m.spawn === t.id) m.spawn = null;
    }
    t.updated_at = Date.now();
    return t;
  },
  todo_delete: (a) => {
    const i = mem.todos.findIndex((x) => x.id === a.id);
    if (i < 0) throw `没有 id=${a.id} 的待办`;
    mem.todos.splice(i, 1);
    mem.todoRepeat.delete(a.id);
    return null;
  },
  todo_search: (a) => {
    const q = String(a.q).toLowerCase();
    return mem.todos.filter(
      (t) => t.title.toLowerCase().includes(q) || (t.note ?? "").toLowerCase().includes(q),
    );
  },
  // v0.52：返回 { done, spawned, retracted }，与 Rust 的 TodoToggleOut 同口径（预览 mock 只为浏览器调样式）。
  todo_toggle: (a) => {
    const t = mem.todos.find((x) => x.id === a.id);
    if (!t) throw `没有 id=${a.id} 的待办`;
    const cur = t.done;
    const next = typeof a.done === "boolean" ? a.done : !cur;
    if (next === cur) return { done: next, spawned: null, retracted: null } as TodoToggleOut;
    const ts = Date.now();
    const meta = mem.todoRepeat.get(t.id) ?? { origin: null, spawn: null };
    if (next) {
      t.done = true;
      t.updated_at = ts;
      let spawned: MemTodo | null = null;
      const rule = normalizeRepeat(t.repeat_rule ?? null);
      if (rule && meta.origin !== null && t.due_at !== null) {
        const nextDue = nextTodoDue(t.due_at, rule, ts, meta.origin);
        if (nextDue !== null) {
          spawned = {
            id: mem.seq++,
            title: t.title,
            note: t.note ?? null,
            done: false,
            due_at: nextDue,
            // v0.61：提醒随下一次继承——与下一次截止保持父条同一份提前量；算出的提醒已过去就不带。
            remind_at: nextRemind(t.due_at, t.remind_at ?? null, nextDue, ts),
            priority: t.priority,
            pinned: t.pinned,
            repeat_rule: rule,
            created_at: ts,
            updated_at: ts,
          };
          mem.todos.push(spawned);
          mem.todoRepeat.set(spawned.id, { origin: meta.origin, spawn: null });
        }
      }
      mem.todoRepeat.set(t.id, { origin: meta.origin, spawn: spawned ? spawned.id : null });
      return { done: true, spawned, retracted: null } as TodoToggleOut;
    }
    let retracted: number | null = null;
    if (meta.spawn !== null) {
      const si = mem.todos.findIndex((x) => x.id === meta.spawn);
      if (si >= 0) {
        const s = mem.todos[si];
        if (!s.done && s.updated_at === s.created_at) {
          retracted = s.id;
          mem.todos.splice(si, 1);
          mem.todoRepeat.delete(s.id);
        }
      }
    }
    t.done = false;
    t.updated_at = ts;
    mem.todoRepeat.set(t.id, { origin: meta.origin, spawn: null });
    return { done: false, spawned: null, retracted } as TodoToggleOut;
  },
  app_scan: () => [37, 37] as [number, number],
  app_list: (a) => {
    const limit = Number(a.limit) || 200;
    return mem.apps
      .filter((x) => !x.hidden)
      .sort(
        (x, y) =>
          Number(!!y.pinned) - Number(!!x.pinned) ||
          y.launch_count - x.launch_count ||
          (y.last_launched_at ?? 0) - (x.last_launched_at ?? 0) ||
          x.name.localeCompare(y.name),
      )
      .slice(0, limit);
  },
  app_search: (a) => {
    const q = String(a.q).toLowerCase();
    const shown = (x: AppItem) => ((x.alias ?? "").trim() || x.name).toLowerCase();
    return mem.apps
      .filter((x) => !x.hidden && (x.name.toLowerCase().includes(q) || shown(x).includes(q)))
      .slice(0, 30);
  },
  app_hidden_list: () =>
    mem.apps
      .filter((x) => x.hidden)
      .sort(
        (x, y) =>
          Number(!!y.pinned) - Number(!!x.pinned) ||
          y.launch_count - x.launch_count ||
          (y.last_launched_at ?? 0) - (x.last_launched_at ?? 0) ||
          x.name.localeCompare(y.name),
      ),
  // 浏览器里没有 shell，拿不到真图标——返回 null，前端退回首字母色块。
  app_icons: (a) => (a.ids as number[]).map(() => null),
  app_launch: (a) => {
    const x = mem.apps.find((i) => i.id === a.id);
    if (!x) throw "没有这个应用";
    x.launch_count += 1;
    x.last_launched_at = Date.now();
    return { switched: false, window_title: null } as AppLaunch;
  },
  // v0.59 手动添加 / 移除 / 拖拽导入的浏览器预览版：与 Rust 同一口径。
  app_add: (a) => {
    const target = String(a.target ?? "").trim().replace(/^"+|"+$/g, "").trim().split("/").join("\\");
    if (!target) throw "还没有填程序路径";
    if (!/^[a-zA-Z]:[\\/]/.test(target)) throw "要给完整路径，比如 C:\\Tools\\app.exe（现在是「" + target + "」）";
    const ext = target.slice(target.lastIndexOf(".") + 1).toLowerCase();
    if (!target.includes(".") || !["exe", "lnk", "bat", "cmd"].includes(ext)) throw "只收 .exe / .lnk / .bat / .cmd 这类程序文件（现在是「" + target + "」）";
    const old = mem.apps.find((i) => i.target.toLowerCase() === target.toLowerCase());
    if (old) throw "已经在速达里了：「" + old.name + "」";
    const rawName = String(a.name ?? "").trim() || target.slice(target.lastIndexOf("\\") + 1).replace(/\.[^.]+$/, "").trim();
    if (rawName.length > 40) throw "应用名字最多 40 个字";
    // v0.100：可选启动参数 / 工作目录，先校验再建行（失败不留半条）。
    const args = appArgsClean(a.args);
    const dir = appDirClean(a.work_dir);
    const item: AppItem = { id: Math.max(0, ...mem.apps.map((i) => i.id)) + 1, name: rawName, kind: "manual", target, category: null, launch_count: 0, last_launched_at: null, alias: null, pinned: false, hidden: false, launch_args: args, launch_dir: dir };
    mem.apps.push(item);
    return item;
  },
  // v0.97 速达自定义的浏览器预览版：与 Rust apps::customize 同一口径（对扫描 / 手动词条都生效）。
  app_customize: (a) => {
    const x = mem.apps.find((i) => i.id === a.id);
    if (!x) throw "没有 id=" + a.id + " 的应用";
    let alias = x.alias ?? null;
    if (a.alias !== undefined && a.alias !== null) {
      const raw = String(a.alias).trim();
      if (/[\u0000-\u001f\u007f]/.test(raw)) throw "应用名字不能包含换行或控制字符";
      if (raw.length > 40) throw "应用名字最多 40 个字";
      alias = raw && raw !== x.name ? raw : null;
    }
    const pinned = a.pinned !== undefined && a.pinned !== null ? !!a.pinned : !!x.pinned;
    const hidden = a.hidden !== undefined && a.hidden !== null ? !!a.hidden : !!x.hidden;
    // v0.100：args（启动参数）与 work_dir（工作目录）：没传保持原样；空串 = 清掉。
    const args = a.args !== undefined && a.args !== null ? appArgsClean(a.args) : (x.launch_args ?? null);
    const dir = a.work_dir !== undefined && a.work_dir !== null ? appDirClean(a.work_dir) : (x.launch_dir ?? null);
    x.alias = alias;
    x.pinned = pinned;
    x.hidden = hidden;
    x.launch_args = args;
    x.launch_dir = dir;
    return x;
  },
  app_remove: (a) => {
    const i = mem.apps.findIndex((x) => x.id === a.id);
    if (i < 0) throw "没有 id=" + a.id + " 的应用";
    const x = mem.apps[i];
    if (x.kind !== "manual") throw "「" + x.name + "」是扫描出来的，不是手动添加的——不能从这里移除";
    mem.apps.splice(i, 1);
    return x;
  },
  app_import_paths: (a) => {
    const paths = (a.paths as string[]) ?? [];
    if (!paths.length) throw "没有收到文件";
    const out: AppImportOutcome = { added: [], skipped: [] };
    for (const p of paths) {
      try {
        out.added.push(mock.app_add({ target: p }) as AppItem);
      } catch (e) {
        out.skipped.push({ path: p, reason: String(e) });
      }
    }
    return out;
  },
  // v0.62 手动条目编辑（改名 / 换路径）的浏览器预览版：与 Rust update_manual 同一口径。
  app_update: (a) => {
    const x = mem.apps.find((i) => i.id === a.id);
    if (!x) throw "没有 id=" + a.id + " 的应用";
    if (x.kind !== "manual") throw "「" + x.name + "」是扫描出来的，不是手动添加的——不能在这里改名或换路径";
    let name = x.name;
    if (a.name !== undefined && a.name !== null) {
      name = String(a.name).trim();
      if (/[\u0000-\u001f\u007f]/.test(name)) throw "应用名字不能包含换行或控制字符";
      if (name.length > 40) throw "应用名字最多 40 个字";
      if (!name) throw "应用名字不能为空";
    }
    // v0.100：args / work_dir 没传保持原样，空串清掉（清成 null）。
    const args = a.args !== undefined && a.args !== null ? appArgsClean(a.args) : (x.launch_args ?? null);
    const dir = a.work_dir !== undefined && a.work_dir !== null ? appDirClean(a.work_dir) : (x.launch_dir ?? null);
    let target = x.target;
    if (a.target !== undefined && a.target !== null) {
      target = String(a.target).trim().replace(/^"+|"+$/g, "").trim().split("/").join("\\");
      if (!target) throw "还没有填程序路径";
      if (!/^[a-zA-Z]:[\\/]/.test(target)) throw "要给完整路径，比如 C:\\Tools\\app.exe（现在是「" + target + "」）";
      const ext = target.slice(target.lastIndexOf(".") + 1).toLowerCase();
      if (!target.includes(".") || !["exe", "lnk", "bat", "cmd"].includes(ext)) throw "只收 .exe / .lnk / .bat / .cmd 这类程序文件（现在是「" + target + "」）";
      if (target.toLowerCase() !== x.target.toLowerCase()) {
        const old = mem.apps.find((i) => i.id !== x.id && i.target.toLowerCase() === target.toLowerCase());
        if (old) throw "这个路径已经在速达里了：「" + old.name + "」";
      }
    }
    x.name = name;
    x.target = target;
    x.launch_args = args;
    x.launch_dir = dir;
    return { ...x };
  },
  settings_stats: () => ({
    data_dir: "%APPDATA%\\Helm",
    db_path: "%APPDATA%\\Helm\\app.db",
    db_bytes: 348_160,
    icons_bytes: 61_440,
    notes: mem.notes.length,
    todos: mem.todos.length,
    memory: mem.memory.length,
    apps: mem.apps.length,
    clips: 0,
    portable: false,
  }),
  settings_export: () => {
    // v0.56：mock 也返回回执形状；文件名按毫秒递增，绝不覆盖上一份。
    const ts = Date.now();
    const p = `%APPDATA%\\Helm\\exports\\helm-${ts}.json`;
    const info: ExportInfo = {
      path: p,
      at: ts,
      bytes: 2048,
      counts: {
        notes: mem.notes.length,
        todos: mem.todos.length,
        events: mem.events.length,
        memory: mem.memory.length,
        folders: mem.noteFolders.length,
        tags: mem.noteTags.length,
        apps: mem.apps.length,
        settings: Object.keys(mem.settings).length,
      },
    };
    mem.settings["export.last"] = JSON.stringify(info);
    return info;
  },
  settings_export_last: () => {
    const raw = mem.settings["export.last"];
    if (!raw) return null;
    try { return JSON.parse(raw) as ExportInfo; } catch { return null; }
  },
  // v0.58：从 helm-export JSON 回写导入（浏览器预览用简化版：只核对格式，返回回执）。
  settings_import: (a) => {
    const raw = a && a.json_text != null ? String(a.json_text) : String(mem.settings["mock.import"] ?? "");
    if (!raw.trim()) throw new Error("没给要导入的文件路径或 JSON 内容");
    let doc: any;
    try { doc = JSON.parse(raw); } catch (e) { throw new Error("不是合法的 JSON：" + String(e)); }
    if (!doc || typeof doc !== "object" || Array.isArray(doc)) throw new Error("导出文件的最外层不是一个对象");
    if (doc.format === undefined || doc.format === null) throw new Error("这不是 Helm 导出的文件（缺少 format）");
    if (doc.format !== "helm-export") throw new Error("这不是 Helm 导出的文件（format 是「" + String(doc.format) + "」）");
    if (doc.format_version !== 1) throw new Error("不支持的导出格式版本 " + String(doc.format_version) + "——这一版只认 1");
    const counts: ImportCounts = { notes: 0, todos: 0, events: 0, memory: 0, folders: 0, tags: 0, apps: 0, settings: 0 };
    for (const k of ["notes", "todos", "events", "memory", "folders", "tags", "apps"] as const) {
      if (!Array.isArray(doc[k])) throw new Error("导出文件缺少 " + k + " 数组（不是完整导出？）");
      counts[k] = doc[k].length;
    }
    if (!doc.settings || typeof doc.settings !== "object" || Array.isArray(doc.settings)) throw new Error("导出文件缺少 settings 对象（不是完整导出？）");
    counts.settings = Object.keys(doc.settings).length;
    const ts = Date.now();
    const res: ImportResult = { path: a.path ? String(a.path) : "导入的 JSON", at: ts, source_version: "helm-mock 0.81.0", exported_at: Number(doc.exported_at) || ts, safety: { name: "helm-safety-mock.zip", path: "%APPDATA%\\Helm\\backups\\helm-safety-mock.zip", bytes: 4096, kind: "safety", created_at: ts }, counts };
    return res;
  },
  settings_reveal: () => null,
  settings_prefs: () => Object.entries(mem.settings)
    .filter(([k]) => k.startsWith("pref."))
    .map(([k, v]) => [k, v]),
  autostart_get: () => mem.settings["mock.autostart"] === "1",
  autostart_set: (a) => {
    mem.settings["mock.autostart"] = a.on ? "1" : "0";
    return Boolean(a.on);
  },
  // v0.84：托盘与全局快捷键（浏览器预览里用 mem.settings 模拟，形状与 Rust 侧一致）。
  tray_state: () => ({
    present: true,
    tooltip: mem.settings["mock.autostart"] === "1" ? "Helm · 开机启动已开" : "Helm",
    autostart: mem.settings["mock.autostart"] === "1",
    items: [
      { id: "show", text: "显示 Helm", kind: "item", checked: null },
      { id: "hide", text: "隐藏", kind: "item", checked: null },
      { id: "", text: "—", kind: "separator", checked: null },
      { id: "autostart", text: "开机启动", kind: "check", checked: mem.settings["mock.autostart"] === "1" },
      { id: "quit", text: "退出", kind: "item", checked: null },
    ],
  }),
  tray_menu: (a) => {
    if (a.id === "autostart") mem.settings["mock.autostart"] = mem.settings["mock.autostart"] === "1" ? "0" : "1";
    return null;
  },
  hotkey_state: () => ({
    global_registered: mem.settings["mock.hotkey.global"] !== "0",
    global_enabled: mem.settings["mock.hotkey.global"] !== "0",
    global_error: null,
    global_shortcut: "Ctrl Shift Space",
    snip_registered: true,
    snip_shortcut: "Ctrl Shift A",
    paste_registered: true,
    paste_shortcut: "Ctrl Shift V",
    autostart: mem.settings["mock.autostart"] === "1",
  }),
  hotkey_set_global: (a) => {
    mem.settings["mock.hotkey.global"] = a.on ? "1" : "0";
    return mock.hotkey_state({});
  },
  files_roots: () => [
    { path: "%APPDATA%\\Helm", builtin: true },
    ...(JSON.parse(mem.settings["mock.files.roots"] || "[]") as string[]).map((r) => ({ path: r, builtin: false })),
  ],
  files_add_root: (a) => {
    const list = JSON.parse(mem.settings["mock.files.roots"] || "[]") as string[];
    const p = String(a.path || "").trim();
    if (!p) throw "路径不能为空";
    if (!list.includes(p)) list.push(p);
    mem.settings["mock.files.roots"] = JSON.stringify(list);
    return [{ path: "%APPDATA%\\Helm", builtin: true }, ...list.map((r) => ({ path: r, builtin: false }))];
  },
  files_remove_root: (a) => {
    const list = (JSON.parse(mem.settings["mock.files.roots"] || "[]") as string[]).filter((r) => r !== String(a.path || ""));
    mem.settings["mock.files.roots"] = JSON.stringify(list);
    return [{ path: "%APPDATA%\\Helm", builtin: true }, ...list.map((r) => ({ path: r, builtin: false }))];
  },
  files_suggest_roots: () => ["C:/Users/me/Documents", "C:/Users/me/Desktop", "C:/Users/me/Downloads"],
  shell_allow_get: () => {
    const builtin = ["git status", "git diff", "git log", "npm run", "cargo test", "dir", "echo"];
    const custom = JSON.parse(mem.settings["mock.shell.allow"] || "[]") as string[];
    return [...builtin.map((e) => ({ expr: e, builtin: true })), ...custom.map((e) => ({ expr: e, builtin: false }))];
  },
  shell_allow_add: (a) => {
    const custom = JSON.parse(mem.settings["mock.shell.allow"] || "[]") as string[];
    const t = String(a.expr || "").trim();
    if (!t) throw "要填命令前缀";
    if (!custom.includes(t)) custom.push(t);
    mem.settings["mock.shell.allow"] = JSON.stringify(custom);
    const builtin = ["git status", "git diff", "git log", "npm run", "cargo test", "dir", "echo"];
    return [...builtin.map((e) => ({ expr: e, builtin: true })), ...custom.map((e) => ({ expr: e, builtin: false }))];
  },
  shell_allow_remove: (a) => {
    const custom = (JSON.parse(mem.settings["mock.shell.allow"] || "[]") as string[]).filter((e) => e !== String(a.expr || ""));
    mem.settings["mock.shell.allow"] = JSON.stringify(custom);
    const builtin = ["git status", "git diff", "git log", "npm run", "cargo test", "dir", "echo"];
    return [...builtin.map((e) => ({ expr: e, builtin: true })), ...custom.map((e) => ({ expr: e, builtin: false }))];
  },
  files_trash_list: () => mem.trash,
  files_trash_restore: (a) => {
    const it = mem.trash.find((x) => x.id === a.id);
    if (!it) throw "回收站里没有这一条";
    mem.trash = mem.trash.filter((x) => x.id !== a.id);
    return it.original_path;
  },
  files_trash_delete: (a) => {
    mem.trash = mem.trash.filter((x) => x.id !== a.id);
    return null;
  },
  files_trash_clear: () => {
    const n = mem.trash.length;
    mem.trash = [];
    return n;
  },
  clip_list: (a) => {
    const limit = Number(a.limit) || 200;
    const kind = String(a.kind ?? "");
    return [...mem.clips]
      .filter((c) => !kind || c.kind === kind)
      .sort((x, y) => Number(y.pinned) - Number(x.pinned) || y.created_at - x.created_at)
      .slice(0, limit);
  },
  clip_search: (a) => {
    const q = String(a.q).toLowerCase();
    return mem.clips.filter((c) => (c.content ?? "").toLowerCase().includes(q)).slice(0, 50);
  },
  clip_pin: (a) => {
    const c = mem.clips.find((x) => x.id === a.id);
    if (!c) throw "没有这条剪贴板记录";
    c.pinned = typeof a.on === "boolean" ? a.on : !c.pinned;
    return c.pinned;
  },
  clip_delete: (a) => {
    const i = mem.clips.findIndex((x) => x.id === a.id);
    if (i < 0) throw "没有这条剪贴板记录";
    mem.clips.splice(i, 1);
    return null;
  },
  clip_clear: () => {
    const before = mem.clips.length;
    mem.clips = mem.clips.filter((c) => c.pinned);
    return before - mem.clips.length;
  },
  // v0.67 清理建议：一次删选中的几条，返回实际删掉的条数。
  clip_delete_many: (a) => {
    const ids: number[] = Array.isArray(a.ids) ? a.ids.map(Number) : [];
    const before = mem.clips.length;
    mem.clips = mem.clips.filter((c) => !ids.includes(c.id));
    return before - mem.clips.length;
  },
  clip_copy: () => null,
  clip_image: () => null,
  // 截图与贴图（v0.42）：浏览器预览里没有原生抓屏，给一句明说的失败。
  snip_start: () => {
    throw "截图只在 Helm 桌面端可用（浏览器预览拿不到屏幕画面）";
  },
  snip_frame: () => {
    throw "当前没有进行中的截图";
  },
  snip_finish: () => {
    throw "当前没有进行中的截图";
  },
  sticker_view: (a) => {
    throw "没有 id=" + a.id + " 的贴图（浏览器预览）";
  },
  sticker_ready: () => null,
  sticker_move: () => null,
  sticker_copy: () => {
    throw "贴图只在 Helm 桌面端可用";
  },
  sticker_close: () => null,
  model_get: () => {
    const cfg = JSON.parse(mem.settings["mock.model"] || "null") || {
      provider: "deepseek",
      base_url: "https://api.deepseek.com",
      model: "deepseek-chat",
      last_ok: null,
      last_ms: null,
      last_at: null,
      vision: null,
    };
    const ve = cfg.vision == null ? /gpt-4o|gpt-4\.1|gpt-5|claude|gemini|vision|-vl\b|qwen.*vl/i.test(cfg.model || "") : cfg.vision;
    return { ...cfg, vision_effective: ve, has_key: mem.settings["mock.model.key"] === "1", key_volatile: false };
  },
  model_set: (a) => {
    const prev = JSON.parse(mem.settings["mock.model"] || "null") || {};
    mem.settings["mock.model"] = JSON.stringify({
      provider: a.provider,
      base_url: a.base_url,
      model: a.model,
      last_ok: null,
      last_ms: null,
      last_at: null,
      vision: prev.vision ?? null,
    });
    if (a.api_key != null) mem.settings["mock.model.key"] = a.api_key ? "1" : "0";
    return mock.model_get(a);
  },
  model_set_vision: (a) => {
    const prev = JSON.parse(mem.settings["mock.model"] || "null") || { provider: "deepseek", base_url: "https://api.deepseek.com", model: "deepseek-chat" };
    prev.vision = a.mode === "auto" ? null : a.mode === "on";
    mem.settings["mock.model"] = JSON.stringify(prev);
    return mock.model_get(a);
  },
  model_record_test: () => mock.model_get({}),
  model_key: () => (mem.settings["mock.model.key"] === "1" ? "sk-mock" : ""),
  model_test: () => ({
    ok: false,
    latency_ms: 0,
    supports_tools: false,
    error_kind: "unreachable",
    message: "浏览器预览里不发请求。真机里点这里会真的测一次。",
  }),
  memory_list: () => mem.memory,
  // v0.80：mock 与 Rust memory::remember 对齐——推断类第一次进候选，第二次只升进归档，不直接进核心。
  memory_save: (a) => {
    const text = String(a.text ?? "").trim();
    const kind = a.kind || "fact";
    const conf = typeof a.conf === "number" ? a.conf : 1;
    const k = kind + ":" + text.slice(0, 8);
    const prev = mem.memory.find((x) => x.key === k || (x.kind === kind && x.value === text));
    const hits = (prev?.hits ?? 0) + 1;
    let layer = "core";
    let outConf = conf;
    if (conf < 0.6) {
      if (hits < 2) {
        layer = "cand";
      } else if (prev?.layer === "core") {
        layer = "core";
        outConf = Math.max(prev.conf, conf);
      } else {
        layer = "archival";
        outConf = Math.max(conf, 0.7);
      }
    }
    const row: MemoryItem = {
      key: prev?.key ?? k,
      value: text,
      source: a.source || "你说",
      kind,
      layer,
      conf: outConf,
      pinned: prev?.pinned ?? false,
      hits,
      updated_at: Date.now(),
    };
    if (prev) Object.assign(prev, row);
    else mem.memory.push(row);
    return mem.memory;
  },
  memory_update: (a) => {
    const m = mem.memory.find((x) => x.key === a.key);
    if (!m) throw new Error("没有 key=" + a.key + " 的记忆——可能已经被删掉了");
    m.value = a.value;
    m.source = a.by_user === false ? "agent" : "你改的";
    m.conf = a.by_user === false ? 0.8 : 1;
    m.updated_at = Date.now();
    return mem.memory;
  },
  memory_layer: (a) => {
    const m = mem.memory.find((x) => x.key === a.key);
    if (!m) throw new Error("没有 key=" + a.key + " 的记忆——可能已经被删掉了");
    m.layer = a.layer;
    if (a.layer === "archival") m.conf = 0.7;
    m.updated_at = Date.now();
    return mem.memory;
  },
  memory_pin: (a) => {
    const m = mem.memory.find((x) => x.key === a.key);
    if (m) m.pinned = a.pinned;
    return mem.memory;
  },
  memory_usage: () => {
    const core = mem.memory.filter((m) => m.layer === "core");
    return [core.length, core.reduce((n, m) => n + m.value.length + 8, 0)];
  },
  memory_history: () => agentMock.tasks.map((t) => ({
    id: t.id,
    goal: t.goal,
    status: t.status,
    trigger: t.trigger,
    steps: t.step,
    tokens: t.used_tokens,
    created_at: t.created_at,
    ms: t.updated_at - t.created_at,
    changes: 0,
    undoable: 0,
    tag: t.status === "done" ? "完成" : t.status === "failed" ? "失败" : "跳过",
  })),
  memory_put: (a) => {
    const i = mem.memory.findIndex((m) => m.key === a.key);
    // 引导写的是那三个固定 key：一律核心层、置信 1（用户亲口说的）。
    const row: MemoryItem = {
      key: a.key,
      value: a.value,
      source: a.source || "user",
      kind: a.key === "project" ? "project" : "pref",
      layer: "core",
      conf: 1,
      pinned: false,
      hits: 0,
      updated_at: Date.now(),
    };
    if (i >= 0) mem.memory[i] = row;
    else mem.memory.push(row);
    return mem.memory;
  },
  memory_put_core: (a) => {
    for (const [k, v] of a.pairs || []) {
      const i = mem.memory.findIndex((m) => m.key === k);
      if (!String(v).trim()) {
        if (i >= 0) mem.memory.splice(i, 1);
        continue;
      }
      const row: MemoryItem = {
        key: k,
        value: String(v).trim(),
        source: a.source || "onboarding",
        kind: k === "project" ? "project" : "pref",
        layer: "core",
        conf: 1,
        pinned: false,
        hits: 0,
        updated_at: Date.now(),
      };
      if (i >= 0) mem.memory[i] = row;
      else mem.memory.push(row);
    }
    return mem.memory;
  },
  memory_delete: (a) => {
    const i = mem.memory.findIndex((m) => m.key === a.key);
    if (i >= 0) mem.memory.splice(i, 1);
    return mem.memory;
  },
  /** v0.55：清空全部长期记忆，返回删掉的条数（与 Rust memory::clear 同约定）。 */
  memory_clear: () => {
    const n = mem.memory.length;
    mem.memory.splice(0);
    return n;
  },
  clip_paused: () => mem.settings["mock.clip.paused"] === "1",
  clip_set_paused: (a) => {
    mem.settings["mock.clip.paused"] = a.paused ? "1" : "0";
    return Boolean(a.paused);
  },
  event_list: (a) => mem.events.filter((e) => e.start_at < a.to && e.end_at > a.from).sort((x, y) => x.start_at - y.start_at),
  event_week: (a) => {
    const d = new Date(a.base ?? Date.now());
    d.setHours(0, 0, 0, 0);
    const from = d.getTime() - ((d.getDay() + 6) % 7) * 86400000;
    return mem.events.filter((e) => e.start_at < from + 7 * 86400000 && e.end_at > from).sort((x, y) => x.start_at - y.start_at);
  },
  event_create: (a) => {
    const e: CalEvent = {
      id: mem.eventSeq++,
      title: a.title,
      start_at: a.start_at,
      end_at: a.end_at,
      all_day: Boolean(a.all_day),
      category: a.category ?? "work",
      note: a.note ?? null,
      remind_at: (a.remind_at as number) ?? null,
      created_at: Date.now(),
      updated_at: Date.now(),
    };
    mem.events.push(e);
    return e;
  },
  event_update: (a) => {
    const e = mem.events.find((x) => x.id === a.id);
    if (!e) throw "没有这条事件";
    const prevStart = e.start_at;
    const prevRemind = e.remind_at ?? null;
    for (const k of ["title", "start_at", "end_at", "all_day", "category", "note"] as const) {
      if (a[k] !== undefined && a[k] !== null) (e as any)[k] = a[k];
    }
    // v0.64：提醒三态与真身同口径。没明说起止变了→按原提前量平移；clear_remind→清掉。
    const moved = a.start_at !== undefined && a.start_at !== null && a.start_at !== prevStart;
    if (a.clear_remind) e.remind_at = null;
    else if (a.remind_at !== undefined && a.remind_at !== null) e.remind_at = a.remind_at;
    else if (moved && prevRemind !== null) e.remind_at = e.start_at - (prevStart - prevRemind);
    if (e.remind_at !== null && e.remind_at !== undefined && e.remind_at >= e.end_at) throw "提醒得在日程结束之前";
    e.updated_at = Date.now();
    return e;
  },
  event_delete: (a) => {
    const i = mem.events.findIndex((x) => x.id === a.id);
    if (i < 0) throw "没有这条事件";
    mem.events.splice(i, 1);
    return null;
  },
  agent_start: (a) => {
    // 浏览器预览没有队列：直接起跑，形状和真身一致（DESIGN §23.1）。
    return { status: "ran", message: "开始规划", position: 1, task: agentMockStart(a), item: null };
  },
  queue_state: () => ({ items: queueMock, running: agentMock.running, running_id: null, limit: 3 }),
  queue_cancel: (a) => {
    const i = queueMock.findIndex((x) => x.id === a.id);
    if (i < 0) throw new Error("这条不在队列里了");
    return queueMock.splice(i, 1)[0];
  },
  queue_jump: (a) => {
    const i = queueMock.findIndex((x) => x.id === a.id);
    if (i < 0) throw new Error("这条不在队列里了");
    if (i === 0) return false;
    const [it] = queueMock.splice(i, 1);
    queueMock.unshift(it);
    return true;
  },
  queue_handle: (a) => {
    const it = queueMock.find((x) => x.id === a.id);
    if (it) {
      it.state = "waiting";
      it.why = null;
    }
    return null;
  },
  queue_park: (a) => {
    const it = queueMock.find((x) => x.id === a.id);
    if (it) {
      it.state = "held";
      it.why = "先放着 · 24 小时内可继续";
    }
    return null;
  },

  agent_detail: (a) => {
    const task = agentMock.tasks.find((t) => t.id === a.id);
    if (!task) throw new Error("没有这个任务");
    return { task, events: agentMock.events.filter((e) => e.task_id === a.id), children: [], live: null };
  },
  // 扩展（v0.91）：浏览器预览里用内存列表模拟，刷新即回到种子。
  ext_list: () => extMock, 
  ext_toggle: (a) => {
    const e = extMock.find((x) => x.name === a.name);
    if (!e) throw new Error("没有叫「" + a.name + "」的扩展");
    e.enabled = !!a.on;
    return e;
  },
  ext_save: (a) => {
    const e = extMock.find((x) => x.name === a.name);
    if (!e) throw new Error("没有叫「" + a.name + "」的扩展");
    e.source = String(a.source);
    e.chars = e.source.length;
    return e;
  },
  ext_create: (a) => {
    const name = String(a.name || "").toLowerCase().replace(/[^a-z0-9_-]+/g, "-").replace(/^-+|-+$/g, "");
    if (!name) throw new Error("给扩展起个名字（字母、数字、短横线）");
    if (extMock.some((x) => x.name === name)) throw new Error("已经有叫「" + name + "」的扩展了");
    const title = String(a.title || name);
    const when = String(a.when || "一直生效");
    const body = String(a.body || "").trim();
    if (!body) throw new Error("至少写一句它要帮你做什么");
    extMock.push({ name, title, when, body, enabled: true, chars: body.length, error: null, source: "---\nname: " + name + "\ntitle: " + title + "\nwhen: " + when + "\n---\n" + body + "\n" });
    return name;
  },
  ext_remove: (a) => {
    const i = extMock.findIndex((x) => x.name === a.name);
    if (i < 0) throw new Error("没有叫「" + a.name + "」的扩展");
    extMock.splice(i, 1);
    return null;
  },
  ext_dir: () => "%APPDATA%\\Helm\\extensions",
  skill_list: () => skillMock,
  skill_toggle: (a) => {
    const sk = skillMock.find((x) => x.name === a.name);
    if (sk) sk.enabled = !!a.on;
    return null;
  },
  skill_save: (a) => {
    const sk = skillMock.find((x) => x.name === a.name);
    if (sk) sk.source = String(a.source);
    return null;
  },
  skill_create: (a) => {
    skillMock.unshift({
      name: String(a.name), title: String(a.title ?? a.name), when: String(a.when ?? "你说一声就跑"),
      tools: (a.tools as string[]) ?? [], steps: (a.steps as string[]) ?? [], output: "",
      budget_tokens: 20000, budget_stated: 8000, budget_time: 20, builtin: false, enabled: true, error: null,
      source: "", recent: [],
    });
    return null;
  },
  skill_run: (a) => {
    const sk = skillMock.find((x) => x.name === a.name);
    if (!sk) throw new Error("没有这个技能");
    const id = ++agentMock.seq;
    const task: AgentTask = {
      id, goal: String(a.input ?? sk.title), status: "planning",
      waiting_kind: null, waiting_id: null, trigger: "skill." + sk.name, skill: sk.name,
      plan_json: null, ask_json: null, ask_answers: null, ask_assumed: null, ask_count: 0,
      parent_id: null,
      step: 0, step_base: 0, token_base: 0, budget_tokens: sk.budget_tokens, used_tokens: 0,
      error: null, created_at: Date.now(), updated_at: Date.now(),
    };
    agentMock.tasks.push(task);
    agentMock.add(id, "router", "按技能「" + sk.title + "」起跑 · " + sk.steps.length + " 步");
    return { status: "ran", message: "开始规划", position: 1, task, item: null };
  },
  notify_list: () => ntMock.items,
  notify_state: () => {
    const s = ntMock.state;
    s.unread = ntMock.items.filter((n) => !n.held && !n.read).length;
    return s;
  },
  notify_read: (a) => {
    const n = ntMock.items.find((x) => x.id === a.id);
    if (n) n.read = true;
    return null;
  },
  notify_read_all: () => {
    ntMock.items.forEach((n) => {
      if (!n.held) n.read = true;
    });
    return null;
  },
  notify_mute: (a) => {
    const d = new Date();
    d.setHours(18, 0, 0, 0);
    ntMock.state.muted_until = a.until ? d.getTime() : d.getTime();
    return ntMock.state.muted_until;
  },
  notify_unmute: () => {
    ntMock.state.muted_until = null;
    return null;
  },
  notify_quiet_set: (a) => {
    const ok = (t: unknown) => /^([01]?\d|2[0-3]):[0-5]\d$/.test(String(t ?? "").trim());
    if (!ok(a.from) || !ok(a.to)) throw new Error("时间写成 HH:MM，比如 22:00");
    const pad = (t: string) => { const [h, m] = t.trim().split(":"); return String(h).padStart(2, "0") + ":" + m; };
    ntMock.state.quiet_from = pad(String(a.from));
    ntMock.state.quiet_to = pad(String(a.to));
    ntMock.state.quiet = ntMock.state.quiet_from !== ntMock.state.quiet_to;
    return ntMock.state;
  },
  notify_push: (a) => {
    const n: NtItem = {
      id: ntMock.items.length + 1,
      skill: (a.skill as string) ?? null,
      title: String(a.title),
      body: (a.body as string) ?? null,
      ritual: !!a.ritual, held: false, why: null, read: false,
      created_at: Date.now(), task_id: (a.task_id as number) ?? null,
      todo_id: (a.todo_id as number) ?? null,
      event_id: (a.event_id as number) ?? null,
    };
    ntMock.items.push(n);
    return n;
  },
  skill_dir: () => "%APPDATA%\\Helm\\skills",
  sched_info: () => schedMock,
  sched_set: (a) => {
    const row = schedMock.find((r) => r.key === a.key);
    if (row) row.at = String(a.at);
    return null;
  },
  // v0.75：与后端 agent::list 同一口径——未收尾的（在跑 / 等人）多久都回；收尾的只回 24 小时内，超过的沉到 agent_archive。
  agent_recent: (a) => agentMock.tasks.filter((x) => !["done", "handoff", "failed", "paused"].includes(x.status) || Date.now() - x.updated_at < 24 * 3600_000).slice(-(a.limit ?? 8)).reverse(),
  agent_archive: (a) => {
    const cutoff = Date.now() - 24 * 3600 * 1000;
    return agentMock.tasks
      .filter((t) => t.updated_at < cutoff && ["done", "handoff", "failed", "paused"].includes(t.status))
      .slice(-(a.limit ?? 60))
      .reverse()
      .map((t) => ({
        id: t.id,
        goal: t.goal,
        status: t.status,
        trigger: t.trigger,
        skill: t.skill,
        steps: t.step,
        tokens: t.used_tokens,
        created_at: t.created_at,
        updated_at: t.updated_at,
        ms: t.updated_at - t.created_at,
        changes: 0,
        undoable: 0,
        tag: t.status === "done" ? "完成" : t.status === "failed" ? "失败" : "跳过",
        error: t.error,
      }));
  },
  agent_running: () => {
    const t = [...agentMock.tasks].reverse().find((x) => x.status === "planning" || x.status === "acting" || x.status === "waiting");
    return t ? t.id : null;
  },
  agent_approve: (a) => {
    const task = agentMock.tasks.find((t) => t.id === a.id);
    if (!task) return null;
    if (a.action === "always") {
      const last = [...agentMock.events].reverse().find((e) => e.task_id === a.id && e.kind === "approval" && e.tool);
      if (last?.tool && !agentMock.sessionAllows.includes(last.tool)) agentMock.sessionAllows.push(last.tool);
    }
    if (a.action === "forever") {
      const last = [...agentMock.events].reverse().find((e) => e.task_id === a.id && e.kind === "approval" && e.tool);
      if (last?.tool && !agentMock.alwaysAllows.includes(last.tool)) agentMock.alwaysAllows.push(last.tool);
    }
    const lastAp = [...agentMock.events].reverse().find((e) => e.task_id === a.id && e.kind === "approval");
    const toolName = lastAp?.tool || "todo.create";
    // v0.81：干跑失败的审批，允许后真的照原参数试一次时也失败（原样记一行 error）。
    let dryBad: { code: string; message: string; hint: string } | null = null;
    try {
      const pl = JSON.parse(lastAp?.payload_json || "{}");
      if (pl.dry && pl.dry.ok === false) dryBad = pl.dry.error ?? { code: "ERROR", message: "干跑没过", hint: "" };
    } catch { dryBad = null; }
    if (dryBad) {
      agentMock.add(a.id, "error", dryBad.message, toolName, {
        call_id: a.call_id,
        args: {},
        result: { ok: false, summary: dryBad.message, error: { code: dryBad.code, message: dryBad.message, hint: dryBad.hint, retryable: false, cause: "notfound" } },
      });
      agentMock.add(a.id, "result", "这一处确实没成：" + dryBad.message);
      agentMock.set(task, { status: "done", waiting_kind: null, waiting_id: null });
      return null;
    }
    agentMock.add(a.id, "tool", "加了「整理评审意见」", "todo.create", {
      call_id: a.call_id,
      args: {},
      result: { ok: true, summary: "加了「整理评审意见」" },
    });
    // v0.74：审批被处理掉时记「谁被怎么处理了」，与「已读」分开（ARCHITECTURE §24.5）。
    if (a.action === "skip") {
      agentMock.add(a.id, "approval.skipped", "你跳过了「" + toolName + "」", toolName, { call_id: a.call_id, tool: toolName, action: a.action });
    } else {
      agentMock.add(a.id, "approval.granted", "你放行了「" + toolName + "」" + (a.action === "always" ? " · 本会话不再问" : a.action === "forever" ? " · 以后不再问" : ""), toolName, { call_id: a.call_id, tool: toolName, action: a.action });
    }
    agentMock.set(task, { status: "done", waiting_kind: null, waiting_id: null });
    agentMock.add(a.id, "result", "排好了，最要紧的三件事已经在你眼前。");
    return null;
  },
  agent_answer: (a) => {
    const task = agentMock.tasks.find((t) => t.id === a.id);
    if (!task) throw new Error("任务不在了");
    if (task.status !== "waiting" || task.waiting_kind !== "ask") throw new Error("这一轮没在等回答");
    const answers = (a.answers as { qid: string; choices: string[]; assumed?: boolean }[] | null) ?? [];
    let snap: AskSnapshot | null = null;
    try { snap = task.ask_json ? JSON.parse(task.ask_json) : null; } catch { snap = null; }
    const qs = snap?.questions ?? [];
    const picked: Record<string, string[]> = {};
    const assumedSet = new Set<string>();
    for (const ans of answers) {
      if (ans.choices?.length) picked[ans.qid] = ans.choices;
      if (ans.assumed) assumedSet.add(ans.qid);
    }
    if (a.action === "later") return null;
    if (a.action === "guess" && snap?.allow_assume === false) throw new Error("这几题不能替你猜，选一下再继续");
    if (a.action === "guess") {
      for (const q of qs) {
        if (!picked[q.id]) {
          const likely = q.options.find((o) => o.likely) ?? q.options[0];
          picked[q.id] = [likely.label];
          assumedSet.add(q.id);
        }
      }
    }
    for (const q of qs) {
      if (!picked[q.id]) throw new Error("还有一题没答：" + q.question);
    }
    const rows = qs.map((q) => ({
      qid: q.id, question: q.question,
      choices: picked[q.id], assumed: assumedSet.has(q.id),
    }));
    for (const r of rows) {
      if (r.assumed) {
        agentMock.add(a.id, "guessed", "「" + r.question + "」按「" + r.choices.join("、") + "」理解", "ask_user", r);
      }
    }
    task.ask_answers = JSON.stringify(picked);
    task.ask_assumed = assumedSet.size ? [...assumedSet].join(",") : null;
    const say = assumedSet.size > 0
      ? "收到 · 有 " + assumedSet.size + " 处按假设做的，等下会标在结果里"
      : "收到 · 按你答的继续";
    agentMock.add(a.id, "answered", say, "ask_user", { answers: rows });
    // v0.74：提问被回答掉时记一笔 task.answered（「先放着」在上面已经提前返回）。
    agentMock.add(a.id, "task.answered", say, "ask_user", { call_id: snap?.call_id ?? task.waiting_id ?? "", action: a.action });
    agentMock.add(a.id, "tool", say, "ask_user", {
      call_id: snap?.call_id ?? task.waiting_id ?? "",
      args: snap?.args ?? {},
      result: { ok: true, summary: say, data: { answers: rows } },
    });
    agentMock.set(task, { status: "done", waiting_kind: null, waiting_id: null, step: task.step + 1 });
    agentMock.add(a.id, "result", "做完了，按你答的来。");
    return null;
  },
  agent_stop: (a) => {
    const task = agentMock.tasks.find((t) => t.id === a.id);
    if (task) {
      agentMock.set(task, { status: "paused" });
      agentMock.add(a.id, "result", "你叫停了，就这样");
    }
    return null;
  },
  agent_resume: (a) => {
    const task = agentMock.tasks.find((t) => t.id === a.id);
    if (!task) throw new Error("任务不在了");
    // 与后端同一套语义：步数不归零（界面要显示「已完成 N 步」），状态回到跑起来。
    agentMock.set(task, { status: "planning", waiting_kind: null, waiting_id: null, error: null });
    agentMock.add(a.id, "router", "从第 " + (task.step + 1) + " 步接着做 · 前面 " + task.step + " 步不重跑");
    return null;
  },
  agent_session_allows: () => [...agentMock.sessionAllows].sort(),
  agent_session_revoke: (a) => {
    if (typeof a.name === "string") {
      const i = agentMock.sessionAllows.indexOf(a.name);
      if (i < 0) return 0;
      agentMock.sessionAllows.splice(i, 1);
      return 1;
    }
    const n = agentMock.sessionAllows.length;
    agentMock.sessionAllows.length = 0;
    return n;
  },
  agent_always_list: () => [...agentMock.alwaysAllows],
  agent_always_revoke: (a) => {
    if (typeof a.name === "string") {
      const n = agentMock.alwaysAllows.length;
      agentMock.alwaysAllows = agentMock.alwaysAllows.filter((x) => x.toLowerCase() !== a.name.toLowerCase());
      return n - agentMock.alwaysAllows.length;
    }
    const n = agentMock.alwaysAllows.length;
    agentMock.alwaysAllows.length = 0;
    return n;
  },

  agent_wait_more: () => 0,
  agent_resume_alt: (a) => {
    const task = agentMock.tasks.find((t) => t.id === a.id);
    if (!task) throw new Error("任务不在了");
    agentMock.set(task, { status: "planning", waiting_kind: null, waiting_id: null, error: null });
    agentMock.add(a.id, "alt", "换个做法" + (a.note ? "：" + String(a.note) : ""));
    agentMock.add(a.id, "router", "换个做法 · 从第 " + (task.step + 1) + " 步接着做 · 前面 " + task.step + " 步不重跑");
    return null;
  },
  change_list: (a) => {
    const today0 = new Date();
    today0.setHours(0, 0, 0, 0);
    const f = a.filter ?? "all";
    return changeMock.filter((c) => {
      if (f === "today") return c.created_at >= today0.getTime();
      if (f === "undo") return c.undoable && c.undone_at == null;
      if (f === "no") return !c.undoable;
      return true;
    });
  },
  change_undo: (a) => {
    const c = changeMock.find((x) => x.id === a.id);
    if (!c) throw new Error("没有这一处变更");
    if (!c.undoable) throw new Error("这一处撤不回来");
    c.undone_at = c.undone_at ?? Date.now();
    return { ...c };
  },
  change_undo_task: (a) => {
    let n = 0;
    for (const c of changeMock) {
      if (c.task_id === a.task_id && c.undoable && c.undone_at == null) {
        c.undone_at = Date.now();
        n += 1;
      }
    }
    return n;
  },
  change_pending: () => changeMock.filter((c) => c.undoable && c.undone_at == null).length,
  // 走开与回来（DESIGN §26 / ARCHITECTURE §24）。浏览器预览里给一份固定的账本，
  // 收起过就不再弹；真身的数据来自 agent_tasks + notifications。
  away_state: () => {
    const now = Date.now();
    if (awayMock.dismissed) {
      return { report: null, span: "", since_at: "", last_active: now - 1000, seen_at: awayMock.seen };
    }
    const r = awayMock.report;
    return {
      report: { since: r.since, now, done: r.done, need: r.need, held: r.held },
      span: awayMock.span,
      since_at: awayMock.since_at,
      last_active: r.since,
      seen_at: 0,
    };
  },
  away_touch: (a) => a.at ?? Date.now(),
  away_dismiss: (a) => {
    awayMock.dismissed = true;
    awayMock.seen = a.seen ?? 0;
    if (a.kind === "mark_all_read" || a.kind === "mark_all") {
      for (const n of ntMock.items) if (n.held) n.read = true;
    }
    return null;
  },
  away_held_seen: (a) => {
    const h = awayMock.report.held.find((x) => x.id === a.id);
    if (!h) throw new Error("没有 id=" + a.id + " 的被挡下通知");
    const text = "「" + h.text + "」被挡下：" + (h.why ?? "这个时点它不该开口");
    const item: MemoryItem = {
      key: "routine:away" + h.id, value: text, source: "notify.held", kind: "routine",
      layer: "cand", conf: 0.55, pinned: false, hits: 0, updated_at: Date.now(),
    };
    if (!mem.memory.some((m) => m.key === item.key)) mem.memory.push(item);
    return item;
  },
  ui_set_zoom: () => null,
  ui_set_theme: () => null,
  mcp_list: () => mcpMock.map((s) => ({ ...s, tools: s.tools.map((t) => ({ ...t })) })),
  mcp_save: (a) => {
    const cfg = a.cfg ?? {};
    const name = String(cfg.name ?? "").trim();
    if (!name) throw "给服务器起个名字（会出现在工具名里）";
    const old = mcpMock.find((s) => s.name === name);
    const row: McpServerView = {
      name, transport: cfg.transport === "http" ? "http" : "stdio",
      command: String(cfg.command ?? ""), args: Array.isArray(cfg.args) ? cfg.args : [],
      env: typeof cfg.env === "object" && cfg.env ? { ...cfg.env } : {},
      url: String(cfg.url ?? ""), headers: typeof cfg.headers === "object" && cfg.headers ? { ...cfg.headers } : {},
      enabled: cfg.enabled !== false, timeout_ms: Number(cfg.timeout_ms) || 60000,
      tools: [], ok: false, checked: false, error: null, latency_ms: 0, server_info: "", protocol: "",
      perm: old?.perm ?? "ask",
      perm_custom: old?.perm_custom ?? false,
    };
    if (old) Object.assign(old, row); else mcpMock.push(row);
    return name;
  },
  mcp_remove: (a) => {
    const i = mcpMock.findIndex((s) => s.name === a.name);
    if (i >= 0) mcpMock.splice(i, 1);
    return null;
  },
  mcp_test: (a) => {
    const s = mcpMock.find((x) => x.name === a.name);
    if (!s) throw "没有叫「" + a.name + "」的 MCP 服务器";
    s.checked = true; s.latency_ms = 23;
    const looksBad = (s.transport === "stdio" ? s.command : s.url).includes("missing");
    if (looksBad) {
      s.ok = false; s.error = s.transport === "stdio" ? "启动命令找不到：missing" : "连不上 " + s.url;
    } else {
    s.ok = true; s.error = null; s.server_info = s.server_info || "helm-mock 0.81.0"; s.protocol = s.protocol || "2025-06-18";
    }
    return { ...s, tools: s.tools.map((t) => ({ ...t })) };
  },
  mcp_set_perm: (a) => {
    const s = mcpMock.find((x) => x.name === a.name);
    if (!s) throw "没有叫「" + a.name + "」的 MCP 服务器";
    if (!["", "auto", "ask", "deny"].includes(a.perm)) throw "权限只认 auto / ask / deny";
    s.perm_custom = a.perm !== "";
    s.perm = a.perm || (s.tools.length > 0 && s.tools.every((t) => t.read_only) ? "auto" : "ask");
    return null;
  },
  setting_get: (a) => mem.settings[a.key] ?? null,
  setting_set: (a) => {
    mem.settings[a.key] = a.value;
    return null;
  },
  // 整目录备份（v0.47）：浏览器预览里只有一份内存里的假清单，恢复在预览里做不了。
  backup_list: () => ({ dir: "%APPDATA%\\Helm\\backups", items: mem.backups, last_restore: mem.lastRestore }),
  backup_create: () => {
    const now = Date.now();
    const item = {
      name: `helm-backup-${now}.zip`,
      path: `%APPDATA%\\Helm\\backups\\helm-backup-${now}.zip`,
      bytes: 3_640_000,
      created_at: now,
      kind: "manual",
    app_version: "0.81.0",
      counts: { notes: mem.notes.length, todos: mem.todos.length, apps: mem.apps.length, clips: 0 },
      valid: true,
      error: null as string | null,
    };
    mem.backups.unshift(item);
    return item;
  },
  backup_restore: () => {
    throw new Error("浏览器预览里没有数据目录，恢复请用桌面应用");
  },
  // 快速粘贴面板（v0.46）：浏览器预览里没有全局键、没有别的窗口，只回一份空上下文让页面能渲染。
  paste_info: () => ({ title: "", supported: false }),
  paste_accept: (a) => {
    if (!(Number(a.id) > 0)) throw "没选中任何一条";
    return null;
  },
  paste_hide: () => null,
  window_state: () => ({
    fullscreen: !!document.documentElement.hasAttribute("data-workbench-max"),
    minimized: false,
    scale: window.devicePixelRatio || 1,
    x: 0, y: 0, w: window.outerWidth, h: window.outerHeight,
    monitor: "预览",
    saved: null,
    monitors: [{ name: "预览", primary: true, x: 0, y: 0, w: window.screen.width, h: window.screen.height, work: { x: 0, y: 0, w: window.screen.availWidth, h: window.screen.availHeight } }],
  }),
  // 自动更新（v0.85）：浏览器预览没有签名公钥与文件系统，只回一份「没配置清单」的状态。
  update_state: () => ({
    feed: String(mem.settings["mock.update.feed"] || ""),
    current: "0.100.0",
    latest: "",
    url: "",
    sha256: "",
    available: false,
    downloaded: false,
    path: null,
    bytes: 0,
    checked_at: 0,
    note: "",
  }),
  update_set_feed: (a) => {
    const f = String(a.feed || "").trim();
    mem.settings["mock.update.feed"] = f;
    return f;
  },
  update_check: () => {
    const f = String(mem.settings["mock.update.feed"] || "");
    if (!f) throw "还没配置清单地址——去 设置 → 通用 → 更新 填一个";
    return {
      feed: f, current: "0.100.0", latest: "0.100.0", url: "", sha256: "",
      available: false, downloaded: false, path: null, bytes: 0, checked_at: Date.now(),
      note: "已是最新（0.95.0）",
    };
  },
  // 云同步（v0.88）：浏览器预览没有文件系统，只维持一份内存状态。
  sync_state: () => ({
    dir: String(mem.settings["mock.sync.dir"] || ""),
    resolved: "（预览：没有真实目录）",
    remote: null,
    last: mem.syncLast || null,
    problem: null,
  }),
  sync_set_dir: (a) => {
    const d = String(a.dir || "").trim();
    mem.settings["mock.sync.dir"] = d;
    return { dir: d, resolved: "（预览：没有真实目录）", remote: null, last: mem.syncLast || null, problem: null };
  },
  sync_push: (a) => {
    const pass = String(a.pass || "");
    if (!pass) throw "先填同步口令——它只用来加解密，不会上传，也不会存进本机";
    if (pass.length < 4) throw "同步口令至少 4 个字符";
    const at = Date.now();
    mem.syncLast = { action: "push", at, bytes: 4096, created_at: at, device: "预览", counts: { notes: 13, todos: 11, events: 9, memory: 0, folders: 0, tags: 0, apps: 0, settings: 40 } };
    return { dir: String(mem.settings["mock.sync.dir"] || ""), resolved: "（预览：没有真实目录）", remote: { path: "（预览）helm-sync.helm", bytes: 4096, created_at: at, device: "预览", app_version: "0.100.0", modified_at: at, counts: mem.syncLast.counts }, last: mem.syncLast, problem: null };
  },
  sync_pull: (a) => {
    const pass = String(a.pass || "");
    if (!pass) throw "先填同步口令——它只用来加解密，不会上传，也不会存进本机";
    if (!mem.syncLast) throw "同步目录里还没有云端快照——先在有一份数据的机器上点「上传」";
    const at = Date.now();
    mem.syncLast = { ...mem.syncLast, action: "pull", at, safety: "安全快照（预览）" };
    return { dir: String(mem.settings["mock.sync.dir"] || ""), resolved: "（预览：没有真实目录）", remote: { path: "（预览）helm-sync.helm", bytes: 4096, created_at: mem.syncLast.created_at, device: "预览", app_version: "0.100.0", modified_at: mem.syncLast.created_at, counts: mem.syncLast.counts }, last: mem.syncLast, problem: null };
  },
  mobile_state: () => {
    const on = mem.settings["mock.mobile.on"] === "1";
    const port = Number(mem.settings["mock.mobile.port"] || "47321");
    const token = String(mem.settings["mock.mobile.token"] || "");
    const base = `http://127.0.0.1:${port}/`;
    return { on, running: on, port, token, url: on ? base + "#t=" + token : null, base: on ? base : null, urls: on ? [base + "#t=" + token] : [], error: null, started_at: on ? Date.now() : 0 };
  },
  mobile_set: (a) => {
    if (a.port !== undefined && a.port !== null) mem.settings["mock.mobile.port"] = String(a.port);
    if (a.on) {
      if (!mem.settings["mock.mobile.token"]) mem.settings["mock.mobile.token"] = "0123456789abcdef01234567";
      mem.settings["mock.mobile.on"] = "1";
    } else {
      mem.settings["mock.mobile.on"] = "0";
    }
    return mock.mobile_state({});
  },
  mobile_rotate: () => {
    mem.settings["mock.mobile.token"] = Math.random().toString(16).slice(2).padEnd(24, "0").slice(0, 24);
    return mock.mobile_state({});
  },
  window_set_fullscreen: (a) => {
    const on = a.on === undefined || a.on === null ? !document.documentElement.hasAttribute("data-workbench-max") : !!a.on;
    if (on) document.documentElement.setAttribute("data-workbench-max", "1");
    else document.documentElement.removeAttribute("data-workbench-max");
    return on;
  },
};

export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!inTauri) {
    const fn = mock[cmd];
    if (!fn) throw new Error(`mock 里没有命令 ${cmd}`);
    // 故意留 30ms：让 v-for / loading 态在浏览器里也能被看见。
    await new Promise((r) => setTimeout(r, 30));
    const out = fn(args);
    return out as T;
  }
  try {
    return await tauriInvoke<T>(cmd, args);
  } catch (e) {
    // Rust 侧返回的是 String，正常；其它情况统一转成可读文案。
    throw new Error(typeof e === "string" ? e : String(e));
  }
}

/**
 * 订阅 Rust 侧推来的事件。
 *
 * 只给「有变化就刷新」这一种用法：剪贴板采到新条目时会 emit("clip")。
 * 浏览器预览里没有事件系统，返回一个空退订函数而不是抛错——
 * 预览本来也不会产生新条目。
 */
export async function onChange(name: string, cb: () => void): Promise<() => void> {
  if (!inTauri) return () => {};
  try {
    const { listen } = await import("@tauri-apps/api/event");
    return await listen(name, () => cb());
  } catch {
    return () => {};
  }
}

/** 时间戳 → 「刚刚 / 12 分钟前 / 昨天 / 11-09」。列表右侧用它。 */
export function ago(ts: number): string {
  const d = Date.now() - ts;
  if (d < 60_000) return "刚刚";
  if (d < 3600_000) return `${Math.floor(d / 60_000)} 分钟前`;
  if (d < 86400_000) return `${Math.floor(d / 3600_000)} 小时前`;
  if (d < 172800_000) return "昨天";
  const dt = new Date(ts);
  return `${dt.getMonth() + 1}-${String(dt.getDate()).padStart(2, "0")}`;
}