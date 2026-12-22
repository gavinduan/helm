// 工具目录（44 个）。数据源是 docs/TOOLS.md §4 与 prototype/index.html 的 TOOLS 数组，
// 两边必须一致——它是「权限页列什么」和「M2 编排器加载什么」的同一份真相。
//
// 为什么放在前端而不是从 Rust 读：这是一张**产品目录**，不是运行时状态。
// 命令表在编译期就定了；从 IPC 拉一次反而要处理加载态。

export type Perm = "auto" | "ask" | "deny";
export type Kind = "read" | "write" | "act";

export interface Tool {
  name: string;
  desc: string;
  group: string;
  /** 风险 0 低 / 1 中 / 2 高（TOOLS.md 的「风险」列）。 */
  risk: number;
  kind: Kind;
  /** 常驻加载：每轮都在上下文里，不进检索。 */
  resident?: boolean;
  /** M1 已经真的接到命令了。没接的只存在于目录里，接上后权限位立刻生效。 */
  live?: boolean;
}

export const TOOL_GROUPS: { key: string; name: string }[] = [
  { key: "perceive", name: "感知" },
  { key: "time", name: "时间" },
  { key: "task", name: "任务" },
  { key: "note", name: "笔记" },
  { key: "file", name: "文件" },
  { key: "shell", name: "终端" },
  { key: "web", name: "网页" },
  { key: "clipboard", name: "剪贴板" },
  { key: "memory", name: "记忆" },
  { key: "orchestrate", name: "编排" },
];

export const TOOLS: Tool[] = [
  { name: "screen.capture", desc: "截当前窗口/区域/全屏，可选系统 OCR；开看图时原图会附给模型（默认要问）", group: "perceive", risk: 1, kind: "read", live: true },
  { name: "system.status", desc: "CPU/内存/电量/网络/磁盘/前台窗口", group: "perceive", risk: 0, kind: "read", live: true },
  { name: "window.list", desc: "可见顶层窗口：标题/PID/是否全屏/最小化", group: "perceive", risk: 0, kind: "read", live: true },
  { name: "window.focus", desc: "切到窗口；最小化→还原", group: "perceive", risk: 1, kind: "act", live: true },
  { name: "app.list", desc: "已安装 / 常用 / 运行中", group: "perceive", risk: 0, kind: "read", live: true },
  { name: "app.launch", desc: "启动 exe/lnk/URL；已运行则切前台", group: "perceive", risk: 1, kind: "act", resident: true, live: true },

  { name: "today.get", desc: "今天待办 + 日程 + 下一项，一次取全", group: "time", risk: 0, kind: "read", resident: true, live: true },
  { name: "calendar.list", desc: "按天/周/范围列日程，标出时间撞车的", group: "time", risk: 0, kind: "read", live: true },
  { name: "calendar.create", desc: "新建日程，先查冲突并把撞上的带回来", group: "time", risk: 1, kind: "write", live: true },
  { name: "reminder.create", desc: "一次性 / 重复提醒，到点走通知五道闸", group: "time", risk: 1, kind: "write", live: true },

  { name: "todo.list", desc: "范围/标签/优先级/逾期", group: "task", risk: 0, kind: "read", resident: true, live: true },
  { name: "todo.create", desc: "标题/截止/提醒/父任务；幂等", group: "task", risk: 1, kind: "write", live: true },
  { name: "todo.update", desc: "批量完成/改期/改优先级/移动", group: "task", risk: 1, kind: "write", live: true },

  { name: "note.search", desc: "FTS5 全文 + 标签 + 双链", group: "note", risk: 0, kind: "read", resident: true, live: true },
  { name: "note.read", desc: "单篇全文；超长分页", group: "note", risk: 0, kind: "read", live: true },
  { name: "note.create", desc: "标题/正文/文件夹/标签", group: "note", risk: 1, kind: "write", live: true },
  { name: "note.append", desc: "往已有笔记末尾追加，可带小标题；可撤销", group: "note", risk: 1, kind: "write", live: true },

  { name: "file.glob", desc: "按路径模式找文件，按 mtime 排序", group: "file", risk: 0, kind: "read", live: true },
  { name: "file.grep", desc: "目录内按内容/正则搜，返回行号", group: "file", risk: 0, kind: "read", live: true },
  { name: "file.read", desc: "文本/PDF/docx/xlsx/pptx，带行号；图片可附给模型看；标 untrusted，检测注入", group: "file", risk: 0, kind: "read", live: true },
  { name: "file.write", desc: "新建/覆盖，覆盖前快照 + 备份到回收站", group: "file", risk: 1, kind: "write", live: true },
  { name: "file.edit", desc: "唯一匹配替换；不唯一就报相似行", group: "file", risk: 1, kind: "write", live: true },
  { name: "file.move", desc: "移动/重命名，跨盘复制+校验；可撤销", group: "file", risk: 1, kind: "write", live: true },
  { name: "file.trash", desc: "进回收站而非真删，7 天可恢复", group: "file", risk: 2, kind: "write", live: true },
  { name: "file.open", desc: "默认应用打开文件/文件夹", group: "file", risk: 0, kind: "act", live: true },

  { name: "shell.run", desc: "允许列表 + cwd + 15s 超时（不可撤销）", group: "shell", risk: 2, kind: "act", live: true },
  { name: "shell.job", desc: "后台长任务 start/status/log/kill，重启后仍可跟踪（不可撤销）", group: "shell", risk: 1, kind: "act", live: true },

  { name: "web.search", desc: "Bing RSS 搜索：标题/链接/摘要/时间，标 untrusted", group: "web", risk: 0, kind: "read", live: true },
  { name: "web.fetch", desc: "抓公网网页正文（4000 字截断），带引用编号，标 untrusted", group: "web", risk: 0, kind: "read", live: true },

  { name: "clipboard.list", desc: "最近文本/图片/文件，去重可筛", group: "clipboard", risk: 0, kind: "read", resident: true, live: true },
  { name: "clipboard.copy", desc: "写回剪贴板（文本/图/文件列表或按 id）；不可撤销", group: "clipboard", risk: 0, kind: "write", live: true },
  { name: "clipboard.pin", desc: "固定/取消固定/归档成笔记；可撤销", group: "clipboard", risk: 0, kind: "write", live: true },

  { name: "memory.search", desc: "偏好/项目/人物/流程，带来源", group: "memory", risk: 0, kind: "read", resident: true, live: true },
  { name: "memory.save", desc: "显式直写；推断类先入候选", group: "memory", risk: 0, kind: "write", live: true },
  { name: "memory.edit", desc: "改写一条记忆，可带 merge 并掉矛盾的其它条；可撤销", group: "memory", risk: 0, kind: "write", live: true },
  { name: "memory.forget", desc: "按条/主题硬删除，不可逆；审批卡上要亲手输入「忘掉」确认", group: "memory", risk: 2, kind: "write", live: true },
  { name: "history.search", desc: "搜过去做过的任务记录（goals、步数、改动数）", group: "memory", risk: 0, kind: "read", live: true },

  { name: "plan.update", desc: "3–8 步计划，渲染到抽屉", group: "orchestrate", risk: 0, kind: "write", resident: true, live: true },
  { name: "task.spawn", desc: "子 Agent：只读白名单 + 独立上下文，同步跑、建子任务行可看事件流、只回摘要和引用", group: "orchestrate", risk: 1, kind: "act", live: true },
  { name: "tool.search", desc: "按意图找未加载的工具/技能/MCP", group: "orchestrate", risk: 0, kind: "read", resident: true, live: true },
  { name: "skill.run", desc: "按技能跑同步子循环：白名单硬约束，写操作记 checkpoint 可撤", group: "orchestrate", risk: 1, kind: "act", live: true },
  { name: "ask_user", desc: "结构化提问 1–4 题，可多选", group: "orchestrate", risk: 0, kind: "act", resident: true, live: true },
  { name: "notify.send", desc: "声明值得说的事，走五道闸（静音/专注/重复/预算）", group: "orchestrate", risk: 0, kind: "act", live: true },
  { name: "revert", desc: "按 undo_token / checkpoint 回滚", group: "orchestrate", risk: 1, kind: "act", live: true },
];

/** 默认策略：只读与常驻工具不打断，其余一律问（ARCHITECTURE §14.2）。
 * 例外：screen.capture 是隐私边界，默认要问（第一次授权，之后本会话总是允许）。 */
export function defaultPerm(t: Tool): Perm {
  if (t.name === "screen.capture") return "ask";
  if (t.resident) return "auto";
  return t.kind === "read" ? "auto" : "ask";
}

export const PERM_LABEL: Record<Perm, string> = { auto: "自动", ask: "询问", deny: "禁用" };

/** 参数级规则的内置示例：设置页里可「照抄」进自己的规则；
 *  真正生效的是 pref.v1.rules（设置页可增删），这几条默认只是示例。 */
export const DEFAULT_RULES: { expr: string; fx: "allow" | "ask" | "deny"; src: string }[] = [
  { expr: "shell.run(git push:*)", fx: "ask", src: "会话" },
  { expr: "shell.run(npm run *)", fx: "allow", src: "默认" },
  { expr: "file.read(~/.ssh/**)", fx: "deny", src: "默认" },
  { expr: "file.write(~/Documents/**)", fx: "ask", src: "默认" },
  { expr: "clipboard.pin", fx: "allow", src: "会话" },
  { expr: "memory.forget", fx: "ask", src: "默认" },
];

export const LIVE_COUNT = TOOLS.filter((t) => t.live).length;

/** 每个工具的入参 / 返回 / 撤销方式 / 最近调用。
 *  从 prototype 的 TOOL_DETAIL 搬过来：面板点开一行要能回答「它会拿什么、还我什么、撤得回来吗」。
 *  这是文档性数据，不是运行时推断——接上真实现后再补「最近」列（现在只有少数几条有）。 */
export interface ToolDetail {
  /** 入参签名 */
  args: string;
  /** 返回形状 */
  ret: string;
  /** 撤销方式；"只读" 表示没有可撤的副作用 */
  undo: string;
  /** 最近调用摘要，可缺省 */
  recent?: string;
}

export const TOOL_DETAIL: Record<string, ToolDetail> = {
  "screen.capture": { args: "area?: 'screen'|'window'|'region' · title?/hwnd?/x?/y?/width?/height? · ocr?", ret: "{ path, width, height, bytes, app, ocr, untrusted, truncated }", undo: "只读" },
  "system.status": { args: "fields?: string[]", ret: "{ cpu, mem, battery, net, disks, focus, uptime }", undo: "只读" },
  "window.list": { args: "filter?, limit?", ret: "{ windows: Window[], total, truncated }", undo: "只读" },
  "window.focus": { args: "title? | hwnd? | pid?", ret: "{ hwnd, title, pid, app, minimized_before, previous }", undo: "切回上一个窗口" },
  "app.list": { args: "kind?: 'installed'|'frequent'|'running'", ret: "App[] { name, path, icon }", undo: "只读" },
  "app.launch": { args: "path | name · args?: string[]", ret: "{ ok, pid }", undo: "关闭已启动实例", recent: "今天 3 次" },
  "today.get": { args: "—", ret: "{ todos, events, next, weather }", undo: "只读" },
  "calendar.list": { args: "range: 'day'|'week'|'range' · from? · to?", ret: "{ events[], conflicts[], from, to }", undo: "只读" },
  "calendar.create": { args: "title, start, end?, all_day?, category?, note?", ret: "{ id, start, end, conflicts[], undoToken }", undo: "删除该事件" },
  "reminder.create": { args: "title, at, note?, repeat? (daily/weekly/monthly)", ret: "{ id, at, atLocal, repeat, undoToken }", undo: "删除该提醒" },
  "todo.list": { args: "scope?, tags?, overdue?", ret: "Todo[] { id, title, due, done }", undo: "只读" },
  "todo.create": { args: "title, due?, priority?, parentId?", ret: "{ ids[], undoToken }", undo: "删除新建项" },
  "todo.update": { args: "ids[], patch { done?, due?, priority? }", ret: "{ changed, undoToken }", undo: "还原字段" },
  "note.search": { args: "query, tags?, limit?", ret: "Hit[] { id, title, snippet, score }", undo: "只读" },
  "note.read": { args: "id | title, offset?, limit?", ret: "{ title, body, truncated }", undo: "只读" },
  "note.create": { args: "title, body, folder?, tags?", ret: "{ id, undoToken }", undo: "删除该笔记" },
  "note.append": { args: "id, heading?, text", ret: "{ id, title, length, undoToken }", undo: "写回追加前的正文" },
  "file.glob": { args: "pattern, root?, sort?: 'mtime'", ret: "Path[] + 总数", undo: "只读" },
  "file.grep": { args: "pattern, dir, glob?, ignoreCase?", ret: "Match[] { path, line, text }", undo: "只读" },
  "file.read": { args: "path, offset?, limit?, format?: 'text'|'pdf'|'office'", ret: "{ text, lines, offset, truncated, untrusted }", undo: "只读" },
  "file.write": { args: "path, content, overwrite?", ret: "{ path, bytes, undoToken }", undo: "还原旧内容" },
  "file.edit": { args: "path, old, new, all?", ret: "{ replaced, undoToken }", undo: "还原文本" },
  "file.move": { args: "from[] | path, to, overwrite?", ret: "{ moved[], skipped[], snapshot, undoToken }", undo: "移回原位" },
  "file.trash": { args: "paths[]", ret: "{ trashed, undoToken }", undo: "回收站还原（7 天）" },
  "file.open": { args: "path", ret: "{ ok, path }", undo: "无" },
  "shell.run": { args: "cmd, cwd?, timeout?", ret: "{ code, stdout, stderr }", undo: "不可撤销" },
  "shell.job": { args: "cmd, op: 'start'|'status'|'log'|'kill'", ret: "{ jobId, state, log? }", undo: "kill" },
  "web.search": { args: "query, limit?, freshness?", ret: "Result[] + untrusted: true", undo: "只读" },
  "web.fetch": { args: "url, format?: 'markdown' | 'text'", ret: "{ text, citations, truncated, untrusted: true }", undo: "只读" },
  "clipboard.list": { args: "kind?: 'text'|'image'|'file' · limit?", ret: "Clip[] { id, preview, at }", undo: "只读" },
  "clipboard.copy": { args: "text | imagePath | files[] | id", ret: "{ ok }", undo: "不可撤销（覆盖剪贴板，只留痕）" },
  "clipboard.pin": { args: "id | ids[], action: 'pin'|'unpin'|'archive', title?", ret: "{ pinned, noteId?, ids[], undoToken }", undo: "还原固定状态" },
  "memory.search": { args: "query, kind?, limit?", ret: "Memory[] { id, text, source }", undo: "只读" },
  "memory.save": { args: "kind, key, text, pinned?", ret: "{ id, undoToken }", undo: "删除该条" },
  "memory.edit": { args: "id, text, merge?", ret: "{ id, merged, undoToken }", undo: "还原旧文本并恢复被并掉的" },
  "memory.forget": { args: "id | topic", ret: "{ removed, keys }", undo: "不可撤销（审批卡输入「忘掉」确认）" },
  "history.search": { args: "query?, days?, limit?", ret: "{ tasks[] { id, goal, steps, changes, result } }", undo: "只读" },
  "plan.update": { args: "steps[], activeIndex", ret: "{ ok }", undo: "无" },
  "task.spawn": { args: "goal | task, role?, tools[], budget?", ret: "{ taskId, summary, steps, citations, untrusted }", undo: "只读，无需撤销" },
  "tool.search": { args: "intent, limit?", ret: "Tool[] { name, group, score }", undo: "只读" },
  "skill.run": { args: "name, args?", ret: "{ skill, steps, result, undoTokens }", undo: "整链撤回（undoToken 退整条链）/ 整任务撤回" },
  ask_user: { args: "questions[] 1–4", ret: "Answer[] { id, selected, custom }", undo: "无" },
  "notify.send": { args: "text, title?, body?, level?, priority?", ret: "{ ok, queued, held, why?, id, level, priority }", undo: "无（只声明，不直接弹窗）" },
  revert: { args: "undoToken | checkpointId", ret: "{ reverted: n }", undo: "无（本身即撤销）" },
};
