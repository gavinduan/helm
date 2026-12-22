// 跨组件的"把这句话交给 Agent"。命令面板里敲一段没匹配到的词，按回车
// 应该落到总览的 Agent 卡上并直接发出去 —— 但两者隔着两层组件，用 props 传
// 会把一条快捷路径变成一串事件。这里用一个模块级 ref 就够了：
// 命令面板往里写，AgentCard 消费一次就清空（不清空会重复发）。
import { ref } from "vue";
import { invoke, type NtState } from "./ipc";

export const pendingAsk = ref<string | null>(null);

export function ask(text: string) {
  const t = text.trim();
  if (t) pendingAsk.value = t;
}

/** 日历卡片点了某一天 → 打开日历视图并定位到那一天。
 *  与 pendingAsk 同一套思路：跨两层组件的「带参数跳转」用模块级状态，
 *  比在 App / BoardView / CalendarView 之间串三个事件干净。 */
export const pendingDay = ref<number | null>(null);

export function openDay(dayStart: number) {
  pendingDay.value = dayStart;
}

/** Agent 抽屉的开关。卡片、命令面板、Ctrl J 三处都能开到它，
 *  但抽屉本身挂在 App 上——开关不是一个视图，是覆盖层。 */
export const agentDrawer = ref(false);

export function openAgent() {
  agentDrawer.value = true;
}

export function toggleAgent() {
  agentDrawer.value = !agentDrawer.value;
}

/** v0.75：恢复条上点了「算了」的任务 id（收在内存里——卡片、抽屉共用一份：一处点了两处都收起）。
 *  任务重新开跑（状态离开终态）时清掉；不写库、不写时间线、不写变更面板（DESIGN §20.5）。 */
export const resumeDroppedIds = ref<Set<number>>(new Set());
export function markResumeDropped(id: number) {
  const s = new Set(resumeDroppedIds.value);
  s.add(id);
  resumeDroppedIds.value = s;
}
export function unmarkResumeDropped(id: number) {
  if (!resumeDroppedIds.value.has(id)) return;
  const s = new Set(resumeDroppedIds.value);
  s.delete(id);
  resumeDroppedIds.value = s;
}

/** 从通知点「打开」要落到具体那一轮任务上。抽屉自己会刷列表并默认选
 *  「没跑完的那条」，但从通知进来时人想看的就是通知说的那一轮，得指给它。 */
export const pendingTask = ref<number | null>(null);

export function focusTask(id: number) {
  pendingTask.value = id;
}

/** 工具面板（DESIGN §14.7）。Ctrl+Shift+T、抽屉「全部工具」、命令面板都能开。 */
export const toolPanel = ref(false);

export function openTools() {
  toolPanel.value = true;
}

export function toggleTools() {
  toolPanel.value = !toolPanel.value;
}

/** 变更面板（DESIGN §16）：侧栏「变更」、抽屉时间线右侧「变更 N ↗」、
 *  命令面板三处都能开到。 */
export const changePanel = ref(false);

export function openChanges() {
  changePanel.value = true;
}

export function toggleChanges() {
  changePanel.value = !changePanel.value;
}

/** 记忆面板（DESIGN §17）：侧栏「记忆」、抽屉「记忆 · 全部 ↗」、Ctrl+Shift+M。
 *  与工具 / 变更面板同级，是覆盖层不是一个视图。 */
export const memoryPanel = ref(false);

/** 打开时停在哪个页签 —— 抽屉里点「候选 2 ↗」进来就该直接看到候选。 */
export type MemoryTab = "core" | "archival" | "cand" | "history";
export const memoryTab = ref<MemoryTab>("core");

export function openMemory(tab: MemoryTab = "core") {
  memoryTab.value = tab;
  memoryPanel.value = true;
}

export function toggleMemory() {
  memoryPanel.value = !memoryPanel.value;
}

/** 技能面板（DESIGN §18）：侧栏「技能」、抽屉「全部 N 个 ↗」、Ctrl+Shift+S。 */
export const skillsPanel = ref(false);

export function openSkills() {
  skillsPanel.value = true;
}

export function toggleSkills() {
  skillsPanel.value = !skillsPanel.value;
}

/** 扩展面板（v0.91）：侧栏「扩展」、Ctrl+Shift+E 共用。 */
export const extensionsPanel = ref(false);

export function openExtensions() {
  extensionsPanel.value = true;
}

export function toggleExtensions() {
  extensionsPanel.value = !extensionsPanel.value;
}

/** 最近任务面板（AGENT §20.7）：收尾超过 24 小时、沉出卡片与抽屉的那一批。
 *  侧栏「最近任务」、抽屉「今天做过」底部、命令面板都能开到。 */
export const tasksPanel = ref(false);

export function openTasks() {
  tasksPanel.value = true;
}

export function toggleTasks() {
  tasksPanel.value = !tasksPanel.value;
}

/** 通知面板（DESIGN §21）。挂在标题栏的铃铛上：它不是视图，是下拉面板。
 *  数字只有一个来源——后端 notify_state，前端不自增，否则刷新一次就飘。 */
export const notifyPanel = ref(false);

/** 铃铛上的未读数。0 时徽标整个不显示（不留空红点）。 */
export const notifyUnread = ref(0);

export function openNotify() {
  notifyPanel.value = true;
  void refreshNotify();
}

export function toggleNotify() {
  notifyPanel.value = !notifyPanel.value;
  if (notifyPanel.value) void refreshNotify();
}

/** 只读数字。面板里做的每一件事（已读 / 静音 / 新增）之后都要再调一次，
 *  免得页脚和铃铛对不上。 */
/** 每次刷新通知数字就 +1：面板开着时不管未读数变没变都要重拉列表（v0.73：
 *  被挡下的那条不改变未读数，只盯 notifyUnread 会看不到新来的）。 */
export const notifyTick = ref(0);

export async function refreshNotify() {
  try {
    const s = await invoke<NtState>("notify_state");
    notifyUnread.value = s.unread;
    notifyTick.value += 1;
  } catch {
    /* 浏览器预览里 mock 也有，真出错就当 0 */
  }
}

/** 键盘表（DESIGN §22.3）：`?`、顶栏、命令面板、设置·通用 四处都能开。 */
export const keymapPanel = ref(false);

export function openKeymap() {
  keymapPanel.value = true;
}

export function toggleKeymap() {
  keymapPanel.value = !keymapPanel.value;
}

/** 单键「N 速记」要做的不是「切到笔记页」——是回到首屏、光标落进速记框。
 *  卡片在 BoardView 里，键处理在 App 里，中间隔两层：跟 pendingAsk 一样用
 *  一个模块级计数当信号，卡片看到数字变了就把焦点拿走。 */
export const focusCapture = ref(0);

/** 有待兑付的「把光标放进速记框」。从别的页按 N 回来时，卡片是这一刻才挂载的，
 *  只监听计数变化会漏掉这一次——所以留一个待兑付的标记，卡片挂载时自取。 */
export const pendingCapture = ref(false);

export function jumpToCapture() {
  focusCapture.value++;
  pendingCapture.value = true;
}

/** 覆盖层的叠放顺序。四个侧面板（抽屉 / 工具 / 变更 / 记忆）都监听 window 的
 *  Escape，而 window 上的多个 capture 监听器会全部收到同一次按键——
 *  stopPropagation 拦不住同一个目标上的其它监听器。于是从抽屉里点「记忆 全部 ↗」
 *  再按 Esc，会把记忆和抽屉一起关掉。这里记一个后进先出的栈，让只有最上面
 *  那一层响应 Esc：Esc 的语义是「退一层」，不是「退到底」。 */
const layers = ref<string[]>([]);

export function openLayer(id: string) {
  if (!layers.value.includes(id)) layers.value = [...layers.value, id];
}

export function closeLayer(id: string) {
  if (layers.value.includes(id)) layers.value = layers.value.filter((x) => x !== id);
}

/** 这一层现在是不是最上面那一层。是，才处理 Esc。 */
export function isTopLayer(id: string): boolean {
  return layers.value[layers.value.length - 1] === id;
}

/** v0.82：现在有没有任何「层」（抽屉 / 工具 / 记忆 / 变更 / 通知 / 技能 / 任务 / 键盘表）开着。 */
export function anyLayerOpen(): boolean {
  return layers.value.length > 0;
}

/**
 * v0.82：这一下 Esc 是不是已经被更具体的控件吃掉了。
 * 窗口和 document 上的监听器都会收到同一个按键：有的处理器 preventDefault / stopPropagation，
 * 有的（笔记列表、待办 / 日历的展开面板、输入框里的 @keydown.esc）既不拦默认也不停冒泡。
 * 所以除了「不看这一下」之外，再让它们留一个记号：
 * - 捕获阶段在 window 上记下 defaultPrevented；
 * - 冒泡阶段在 document 的监听器（比 window 上的晚）里看它有没有被拦、或者有没有被 stopPropagation（到达 document 时仍是 false，
 *   到 window 才变成 true——但 window 上的监听器顺序不保证，于是用下面的 markEscClaimed 主动认领）。
 */
let escClaimedAt = 0;
export function markEscClaimed(): void {
  escClaimedAt = performance.now();
}
export function escWasClaimed(): boolean {
  return performance.now() - escClaimedAt < 30;
}

/** 「去设置」：卡片和抽屉的卡住卡都有这个动作（DESIGN §20.3）。
 *
 *  设置是 App 本地的一个开关，不是总线能直接翻的页；但「从这儿去修模型」
 *  这件事发生在卡片深处。跟 pendingAsk 一样，用一个模块级信号把它递上去，
 *  比给 AgentCard 一路加三个 emit 干净。 */
export const settingsAsk = ref(0);

/** which 是落点页签（perm / agent / general / data），默认落在 Agent 页——
 *  模型没连上时人要去的是那一页。 */
export const settingsAt = ref<"perm" | "agent" | "general" | "data">("agent");

export function askSettings(which: "perm" | "agent" | "general" | "data" = "agent") {
  settingsAt.value = which;
  settingsAsk.value++;
}

/** 模型配置变了（设置页里改了 Key / 地址 / 测了一次）。
 *  标题栏的胶囊自己轮询 model_get，60 秒一次太慢——改完立刻要认账。 */
export const modelAsk = ref(0);
/** v0.76：最近一次改模型配置的本地时刻（毫秒）。失败块据此判断「这次停了之后，人是不是已经去设置里改过」——
 *  改过就把 401 / NO_MODEL 的主按钮从「去设置」换成「接着做」。只活在内存里，重启后回到「去设置」。 */
export const modelBumpedAt = ref(0);
export function bumpModel() {
  modelAsk.value++;
  modelBumpedAt.value = Date.now();
}

/** 「跳到某一条具体内容」：全局搜索（命令面板）选中笔记 / 待办 / 剪贴板 / 记忆 / 日历条目时，
 *  先用这里的函数登记要定位的 id，再由 App 切页 —— 目标视图挂载时消费一次。
 *  和 pendingDay 同一套思路：跨两层组件的带参数跳转走模块级状态。 */
export const pendingNote = ref<number | null>(null);
export const pendingTodo = ref<number | null>(null);
export const pendingClip = ref<number | null>(null);
export const pendingMemory = ref<string | null>(null);
/** 日历命中：start_at 所在那天。日历视图据它翻到那一周，并把该条事件高亮。 */
export const pendingEvent = ref<number | null>(null);
/** v0.64：从通知面板点「打开」时要定位的日程 id（事件可能不在当前周，按 id 找更稳）。 */
export const pendingEventId = ref<number | null>(null);

export function focusNote(id: number) {
  pendingNote.value = id;
}

export function focusTodo(id: number) {
  pendingTodo.value = id;
}

export function focusClip(id: number) {
  pendingClip.value = id;
}

/** 记忆面板打开时定位到某条 key 所在层：核心之外还可能是归档或候选。 */
export function focusMemory(key: string, layer: string) {
  pendingMemory.value = key;
  openMemory(layer === "archival" ? "archival" : layer === "cand" ? "cand" : "core");
}

/** 日历命中：ts 是该事件的 start_at；视图据此翻到那一周并高亮该条。 */
export function focusEvent(startAt: number) {
  pendingEventId.value = null;
  pendingEvent.value = startAt;
}

/** 日历命中：按日程 id 定位（v0.64 通知面板的「打开」用）。 */
export function focusEventById(id: number) {
  pendingEvent.value = null;
  pendingEventId.value = id;
}

/** v0.77：布局在别处被改了（首次引导第 2 步、设置里的预设……）。
 *  总览的 BoardView 是常驻的，只在 onMounted 读一次 layout——不通知它，
 *  引导里刚关掉的卡片要重启才消失。 */
export const layoutAsk = ref(0);
export function bumpLayout() {
  layoutAsk.value++;
}

/** v0.97：速达里改了别名 / 置顶 / 隐藏，或者增删改过应用。
 *  总览的速达卡与底部停靠栏是常驻组件，只在 onMounted 拉一次 app_list——
 *  不在这里通知一声，回到总览看到的还是旧名字、旧顺序、旧计数。 */
export const appsAsk = ref(0);
export function bumpApps() {
  appsAsk.value++;
}

/** v0.77：抽屉记忆空态里的「去补三条」——请 App 重开引导、直接落到第 3 步（让它认识你）。
 *  与设置里的「重跑」共用同一条路：不清已有数据，只把那一层再挂起来。 */
export const firstRunAsk = ref(0);
export function askFirstRun(step = 2) {
  firstRunStep.value = step;
  firstRunAsk.value++;
}
export const firstRunStep = ref(0);
export function clearFirstRunAsk() {
  firstRunStep.value = 0;
}
