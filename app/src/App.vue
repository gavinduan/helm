<script setup lang="ts">
// 应用外壳：标题栏 + 侧栏 + 工作区。
// 首帧绘制完成后调用 app_ready()，Rust 侧才 set_fullscreen/show（ARCHITECTURE §3.2）。
import { onMounted, onUnmounted, ref, watch } from "vue";
import TitleBar from "./components/TitleBar.vue";
import Sidebar from "./components/Sidebar.vue";
import CommandPalette from "./components/CommandPalette.vue";
import BoardView from "./views/BoardView.vue";
import NotesView from "./views/NotesView.vue";
import AppsView from "./views/AppsView.vue";
import ClipsView from "./views/ClipsView.vue";
import TodosView from "./views/TodosView.vue";
import CalendarView from "./views/CalendarView.vue";
import FocusOverlay from "./components/FocusOverlay.vue";
import SettingsView from "./views/SettingsView.vue";
import Dock from "./components/Dock.vue";
import FirstRun from "./components/FirstRun.vue";
import AgentDrawer from "./components/AgentDrawer.vue";
import ToolPanel from "./components/ToolPanel.vue";
import ChangePanel from "./components/ChangePanel.vue";
import MemoryPanel from "./components/MemoryPanel.vue";
import SkillPanel from "./components/SkillPanel.vue";
import ExtensionPanel from "./components/ExtensionPanel.vue";
import NotifyPanel from "./components/NotifyPanel.vue";
import TasksPanel from "./components/TasksPanel.vue";
import KeymapPanel from "./components/KeymapPanel.vue";
import SnipOverlay from "./components/SnipOverlay.vue";
import {
  agentDrawer,
  ask,
  changePanel,
  jumpToCapture,
  keymapPanel,
  memoryPanel,
  notifyPanel,
  openChanges,
  openKeymap,
  openMemory,
  openNotify,
  openSkills,
  openTasks,
  openTools,
  skillsPanel,
  tasksPanel,
  toggleAgent,
  toggleChanges,
  toggleMemory,
  toggleSkills,
  extensionsPanel,
  openExtensions,
  toggleExtensions,
  toggleTasks,
  toolPanel,
  toggleTools,
  refreshNotify,
  toggleKeymap,
  settingsAsk,
  settingsAt,
  firstRunAsk,
  firstRunStep,
  clearFirstRunAsk,
  bumpLayout,
  anyLayerOpen,
  escWasClaimed,
} from "./lib/bus";
import { binds, loadKeymap, matchBind, seqEnd, seqOn, seqStart, SEQ_MAP } from "./lib/keymap";
import { onChange } from "./lib/ipc";
import { invoke } from "./lib/ipc";
import { overlay as focusing, toggleOverlay } from "./lib/focus";
import { prefs, loadPrefs, applyMotion, applyZoom, applyTheme, watchSystemTheme, zoomStep, zoomReset } from "./lib/prefs";
import { awayOpen, awayTouch, dismissAway, loadAway, toastMsg } from "./lib/away";
import { loadSnipFrame, snipFrame, snipping } from "./lib/snip";
// v0.82 全屏启动壳：根属性（data-workbench-max）与 Esc/F11 的统一裁决。
import { WIN_EVENT, syncWorkbenchMax, escExitsFullscreen, f11Toggles } from "./lib/winFrame";
import { t } from "./lib/i18n";

type ViewKey = "home" | "notes" | "todos" | "apps" | "clips" | "calendar" | "focus" | "settings";
const view = ref<ViewKey>("home");
const palette = ref(false);
// 设置是盖在首屏上的一层窗口（DESIGN §15），不是一页：
// 关掉之后要回到原来的视图，而不是「首页」。
const settings = ref(false);
// 设置从哪儿进来的：工具面板底部要落到权限页，左侧导航进来停在默认页。
const settingsTab = ref<"perm" | "agent" | "general" | "data">("perm");
// 首次引导（ARCHITECTURE §17）：onboarded_at 非空就直接首屏。
// 放在 App 而不是 FirstRun 里判断，是因为「要不要挂这一层」是外壳的事。
const firstRun = ref(false);
// v0.77：重开引导时直接落到的步骤（0 = 从第 1 步开始；抽屉「去补三条」传 2）。
const firstRunStart = ref(0);

// 数字键切视图（1..6）——键盘优先，不想让用户为了换页去摸鼠标。
// 输入框里不抢键，否则在笔记正文里打不出数字。
const ORDER: ViewKey[] = ["home", "notes", "todos", "apps", "clips", "calendar", "focus", "settings"];
function onKey(e: KeyboardEvent) {
  // 截图覆盖层（v0.42）开着时，键盘全归它（Esc 取消 / Enter 复制）：别让后面的单键或 Ctrl 组合穿透。
  if (snipping.value) return;
  // 键盘表开着时它自己吃键（改键要读原始按键，不能被外面的单键抢走）。
  if (keymapPanel.value) return;
  // 命令面板键不写死：它在设置里可以改（DESIGN §22.6）。不受输入框限制——
  // 正在写笔记时最需要它去查别的东西。
  if (matchBind(e, binds.palette)) {
    e.preventDefault();
    palette.value = !palette.value;
    return;
  }
  // Ctrl J 开 Agent 抽屉（AGENT §16.2）。不受输入框限制：写笔记时也要能叫它。
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "j") {
    e.preventDefault();
    toggleAgent();
    return;
  }
  // Ctrl . 停止当前任务（DESIGN §22.2 全局键）。按在输入框里也认——
  // 「停」是唯一的紧急键，不该因为在写字就失灵。
  if ((e.ctrlKey || e.metaKey) && e.key === ".") {
    e.preventDefault();
    void stopTask();
    return;
  }
  // Ctrl Shift T 开工具面板（DESIGN §14.7）。不受输入框限制：正在写东西时
  // 也常要确认「它到底能不能碰文件」。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "t") {
    e.preventDefault();
    toggleTools();
    return;
  }
  // Ctrl Shift H 开变更面板（DESIGN §16.2）。H = history。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "h") {
    e.preventDefault();
    toggleChanges();
    return;
  }
  // Ctrl Shift M 开记忆面板（DESIGN §17）。M = memory。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "m") {
    e.preventDefault();
    toggleMemory();
    return;
  }
  // Ctrl Shift S 开技能面板（DESIGN §18）。S = skills。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "s") {
    e.preventDefault();
    toggleSkills();
    return;
  }
  // Ctrl Shift E 开扩展面板（v0.91）。E = extensions。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "e") {
    e.preventDefault();
    toggleExtensions();
    return;
  }
  // Ctrl Shift N 开通知（DESIGN §21）。N = notifications。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "n") {
    e.preventDefault();
    notifyPanel.value = !notifyPanel.value;
    return;
  }
  // Ctrl Shift G 开最近任务（AGENT §20.7）。G = gone / 归档。
  if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === "g") {
    e.preventDefault();
    toggleTasks();
    return;
  }
  // Ctrl + / - / 0 调界面缩放（DESIGN §15 通用 · 界面大小）。不受输入框限制，
  // 正在写字时也常觉得字小；跟浏览器一样，Ctrl 0 回到 100%。
  if ((e.ctrlKey || e.metaKey) && !e.altKey) {
    if (e.key === "=" || e.key === "+") {
      e.preventDefault();
      zoomStep(1);
      return;
    }
    if (e.key === "-" || e.key === "_") {
      e.preventDefault();
      zoomStep(-1);
      return;
    }
    if (e.key === "0") {
      e.preventDefault();
      zoomReset();
      return;
    }
  }
  if (palette.value) return; // 面板开着时，键盘交给面板
  if (settings.value) return; // 设置窗口开着时同理（它自己处理 Esc）
  if (agentDrawer.value) return; // 抽屉开着时也交出键盘（它自己处理 Esc）
  if (toolPanel.value) return; // 工具面板同理
  if (changePanel.value) return; // 变更面板同理
  if (memoryPanel.value) return; // 记忆面板同理
  if (skillsPanel.value) return; // 技能面板同理
  if (extensionsPanel.value) return; // 扩展面板同理
  if (notifyPanel.value) return; // 通知面板同理
  if (tasksPanel.value) return; // 最近任务面板同理
  if (keymapPanel.value) return; // 键盘表同理
  // Esc 关回来块（AGENT §20.9）：与其他浮层一致，但排在它们之后——
  // 有画板开着时 Esc 先关画板，回来块还在那儿。
  if (e.key === "Escape" && awayOpen.value) {
    e.preventDefault();
    void dismissAway("continue");
    return;
  }
  if (firstRun.value) return; // 引导开着时，别让数字键把背后的视图翻走
  // 专注模式自己吃键（Esc/F 都是退出），外面别再抢。
  if (focusing.value) return;
  const el = e.target as HTMLElement | null;
  if (el && (el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.isContentEditable)) return;
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  // 「?」是单键，所以要排在「输入框里不抢单键」之后（DESIGN §22.2 边界一）：
  // 否则在笔记正文里打不出问号。它自己也是三个可改的键之一。
  if (matchBind(e, binds.help)) {
    e.preventDefault();
    toggleKeymap();
    return;
  }
  const k = e.key.toLowerCase();
  // G 是一个命名空间（DESIGN §22.4）：低频的五个不占字母，按 G 再按一个。
  // 任何非序列键都算取消——不做「按错就卡住」的状态。
  if (seqOn.value) {
    const hit = SEQ_MAP[k];
    seqEnd();
    if (hit) {
      e.preventDefault();
      runSeq(hit.go);
      return;
    }
    // 没命中就落下去，让这个键照常工作（G 白按了一下，不该吞掉后面的输入）。
  }
  if (k === "g") {
    e.preventDefault();
    seqStart();
    return;
  }
  // 四个单键（DESIGN §22.4）：每天至少用 20 次、注意力本来就在屏幕上的那些。
  if (k === "t") {
    e.preventDefault();
    go("todos");
    return;
  }
  if (k === "n") {
    e.preventDefault();
    view.value = "home";
    jumpToCapture();
    return;
  }
  if (k === "a") {
    e.preventDefault();
    toggleAgent();
    return;
  }
  if (k === "c") {
    e.preventDefault();
    go("clips");
    return;
  }
  // 专注是三个可改的键之一（DESIGN §22.6）。
  if (matchBind(e, binds.focus)) {
    e.preventDefault();
    toggleOverlay();
    return;
  }
  const n = Number(e.key);
  if (n >= 1 && n <= ORDER.length) {
    e.preventDefault();
    go(ORDER[n - 1]);
  }
}

/** G 序列的落点。走总线而不是直接改 view —— 记忆 / 技能 / 变更 / 通知
 *  都是覆盖层，不是 <main> 里的页。 */
function runSeq(to: string) {
  if (to === "home") {
    palette.value = false;
    settings.value = false;
    agentDrawer.value = false;
    toolPanel.value = false;
    changePanel.value = false;
    memoryPanel.value = false;
    skillsPanel.value = false;
    extensionsPanel.value = false;
    notifyPanel.value = false;
    tasksPanel.value = false;
    view.value = "home";
    return;
  }
  if (to === "memory") openMemory();
  else if (to === "skills") openSkills();
  else if (to === "extensions") openExtensions();
  else if (to === "changes") openChanges();
  else if (to === "notify") openNotify();
  else if (to === "tasks") openTasks();
}

/** 停止当前任务（DESIGN §22：Ctrl .）。agent_stop 要一个 id，
 *  而「当前那个」只有后端知道——先问再停。已经停了就当成功，不必报错。 */
async function stopTask() {
  try {
    // 后端 agent_running 回的是任务 id（number | null），不是整行任务对象（v0.96 修正：原来写成 t?.id 永远取不到）。
    const id = await invoke<number | null>("agent_running");
    if (id) await invoke("agent_stop", { id });
  } catch {
    /* 没在跑就没有可停的 */
  }
}

/** 键位表里点一行 = 按了那个键（表不只是查的，得能拿来试）。 */
function onKeyAct(act: string) {
  if (act === "home") runSeq("home");
  else if (act === "today") go("todos");
  else if (act === "note") {
    view.value = "home";
    jumpToCapture();
  } else if (act === "agent") toggleAgent();
  else if (act === "clip") go("clips");
  else if (act === "stop") void stopTask();
  else if (act === "focus") toggleOverlay();
  else if (act === "memory") openMemory();
  else if (act === "skills") openSkills();
  else if (act === "extensions") openExtensions();
  else if (act === "changes") openChanges();
  else if (act === "notify") openNotify();
  else if (act === "tasks") openTasks();
}

// 换页。专注不是一页——它是盖在上面的一层（DESIGN §7.8），
// 所以走这里而不是塞进 <main> 的 v-if 链里。
function go(v: ViewKey) {
  if (v === "focus") {
    toggleOverlay();
    return;
  }
  if (v === "settings") {
    settingsTab.value = "perm";
    settings.value = true;
    return;
  }
  // v0.68：离开总览时若布局还有没写完的改动，立刻写掉——不能等组件卸载才落库。
  if (view.value === "home" && v !== "home") {
    const leave = (window as any).__boardLeave as undefined | (() => Promise<void>);
    if (leave) void leave();
  }
  view.value = v;
}
onMounted(() => window.addEventListener("keydown", onKey));

// ---- v0.82 全屏启动壳（ARCHITECTURE §3.2）----
// 真全屏、圆角、窗口位置/显示器记忆都在后端（screen.rs）。
// 前端两件事：
// 1) 读回真实全屏态 → 给 <html> 挂/摘 data-workbench-max（全屏去圆角）；后端每次全屏边沿 emit "win"。
// 2) Esc / F11：Esc 只在「没有别的层要吃这一下」时退全屏（一次按键只做一件事）；
//    F11 随时切换。标题栏的全屏按钮走同一个后端命令。
let offWin: (() => void) | null = null;
let winResizeTimer = 0;
async function refreshFullscreen(): Promise<void> {
  try {
    const s = await invoke<{ fullscreen: boolean }>("window_state");
    syncWorkbenchMax(!!s.fullscreen);
  } catch {
    /* 浏览器预览 / 窗口还没建好：忽略 */
  }
}
async function toggleFullscreen(): Promise<void> {
  try {
    const on = await invoke<boolean>("window_set_fullscreen");
    syncWorkbenchMax(on);
  } catch (e) {
    console.error("切换全屏失败", e);
  }
}
function onWinKey(e: KeyboardEvent): void {
  if (e.defaultPrevented || e.isComposing) return;
  if (f11Toggles(e.key, { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, meta: e.metaKey })) {
    e.preventDefault();
    void toggleFullscreen();
    return;
  }
  if (e.key !== "Escape") return;
  // 先按「按下那一刻」的浮层状态判断：只要有东西盖在上面，Esc 归它（由它自己关），不顺手退全屏。
  const ctx = {
    focusing: focusing.value,
    snipping: snipping.value,
    awayOpen: awayOpen.value,
    modalOpen: palette.value || settings.value || firstRun.value || !!snipFrame.value,
    layerOpen: anyLayerOpen(),
    composing: e.isComposing,
  };
  if (!escExitsFullscreen(e.key, ctx)) return;
  // 视图内部的菜单/抽屉（笔记文件夹菜单、日历排期抽屉、待办展开项…）在冒泡的后半段才处理 Esc，
  // 所以延后一拍再决定：它们用 preventDefault 或 markEscClaimed() 认领了这一下，就不再退全屏。
  window.setTimeout(() => {
    if (e.defaultPrevented || escWasClaimed()) return;
    const w = window as unknown as { __helmFs?: boolean };
    if (w.__helmFs === false) return;
    void toggleFullscreen();
  }, 0);
}
onMounted(async () => {
  window.addEventListener("keydown", onWinKey);
  window.addEventListener("resize", () => {
    clearTimeout(winResizeTimer);
    winResizeTimer = window.setTimeout(() => void refreshFullscreen(), 120);
  });
  offWin = await onChange(WIN_EVENT, () => void refreshFullscreen());
  void refreshFullscreen();
});
onUnmounted(() => {
  window.removeEventListener("keydown", onWinKey);
  clearTimeout(winResizeTimer);
  offWin?.();
});

// 「人还在」的节流上报（ARCHITECTURE §24.3）：键鼠、输入、滚动都算交互。
// 同一个函数还负责「离开很久之后回来」——距上次交互超过 5 分钟时先读一次账本。
function onActivity() {
  void awayTouch();
}
// 窗口从收起来到再出现，也是一次「回来」；可见时要重新读一遍账本。
function onVisible() {
  if (!document.hidden) void loadAway();
}
onMounted(() => {
  window.addEventListener("pointerdown", onActivity);
  window.addEventListener("keydown", onActivity);
  window.addEventListener("mousemove", onActivity);
  window.addEventListener("wheel", onActivity, { passive: true });
  document.addEventListener("visibilitychange", onVisible);
});
onUnmounted(() => {
  window.removeEventListener("pointerdown", onActivity);
  window.removeEventListener("keydown", onActivity);
  window.removeEventListener("mousemove", onActivity);
  window.removeEventListener("wheel", onActivity);
  document.removeEventListener("visibilitychange", onVisible);
});

// 卡片 / 抽屉里的「去设置」（DESIGN §20.3）：它们离 App 隔了两层，
// 用一个计数信号递上来。跟着信号走而不是直接改 settings，是为了让
// 「落点页签」也跟着走——模型没连上时要停在 Agent 页，不是权限页。
watch(settingsAsk, () => {
  settingsTab.value = settingsAt.value;
  settings.value = true;
});
// 铃铛上的数字只跟着后端走。Agent 每结束一步都会 ping，那时候顺带重读一次未读；
// 不轮询是因为「有通知」这件事只可能由后端那次写表带来。
onMounted(async () => {
  await onChange("agent", () => void refreshNotify());
});
// 后端 snip_start 抓完冻结帧、把主窗切到全屏后 emit "snip"（Ctrl+Shift+A 全局键 / 任何入口都走这里）。
onMounted(async () => {
  await onChange("snip", () => void loadSnipFrame());
});
onUnmounted(() => window.removeEventListener("keydown", onKey));

/** 工具面板底部「权限改在 设置」：关掉面板、开设置、落到权限页。
 *  不这么做的话人会以为这两处是两份数据（其实是同一份 prefs.perms）。 */
function openPerms() {
  toolPanel.value = false;
  settingsTab.value = "perm";
  settings.value = true;
}

/** 点标题栏的模型胶囊：落到「设置 · Agent」的模型段——那儿才有 Base URL / Key / 测试。
 *  之前走 go('settings') 会停在权限页，等于点了个「模型没连上」却看到一堆权限开关。 */
function openModelSettings() {
  settingsTab.value = "agent";
  settings.value = true;
}

// 面板里「问 Agent」：先回总览（Agent 卡在那儿），再把话递过去。
function onAsk(text: string) {
  view.value = "home";
  ask(text);
}

/** 引导是否已经走过。读不到（数据库刚建、命令挂了）都当「没走过」——
 *  宁可多问一次，也不要让新用户一进来对着空首屏发呆。 */
async function needOnboarding(): Promise<boolean> {
  try {
    const v = await invoke<string | null>("setting_get", { key: "onboarded_at" });
    return !v;
  } catch {
    return false; // 命令本身出错时别硬弹，浏览器预览走这条
  }
}

/** 设置 · 通用 里的「重新跑一遍引导」：把 onboarded_at 清掉，直接挂上这一层。
 *  不清库里的其它答案——重跑是为了改，不是为了重置。 */
async function rerunOnboarding(start = 0) {
  settings.value = false;
  try {
    await invoke("setting_set", { key: "onboarded_at", value: "" });
  } catch {
    /* 浏览器预览里 mock 也有这条，失败不必拦 */
  }
  firstRunStart.value = start;
  firstRun.value = true;
}

/** v0.77：引导重跑期间布局可能变了（第 2 步），回来的总览要重新读。
 *  首次引导时 BoardView 也在背后挂着（onMounted 已读过 layout）；统一在关闭时通知一次。 */
function onFirstRunDone(action: string) {
  firstRun.value = false;
  clearFirstRunAsk();
  bumpLayout();
  if (action === "plan") {
    view.value = "home";
    ask("帮我把今天的事理一下，最多三件");
  } else if (action === "clips") {
    go("clips");
  }
  // 'none' 与 'skip'：什么都不做，用户自己看。
}

onMounted(async () => {
  // 偏好要在 app_ready 之前读：Rust 侧靠它决定要不要一进来就全屏。
  await loadPrefs();
  await loadKeymap();
  // 主题也要在首帧之前挂上：窗口底色建窗时是深色，读回「亮色」后先换 <html>，
  // 再等 app_ready 显示窗口，就不会先闪一帧黑再变白。
  applyTheme();
  watchSystemTheme();
  applyMotion();
  await applyZoom();
  firstRun.value = await needOnboarding();
  // 回来块要在首帧之前拿定（ARCHITECTURE §24.6）：先读账本，再报到全屏，
  // 否则人会看见首屏闪一下才弹出回来块。
  await loadAway();
  // 两帧之后再报到：确保第一屏是真的画出来了，而不是刚要画。
  await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
  try {
    await invoke("app_ready", { fullscreen: prefs.autoFullscreen });
    await refreshFullscreen();
  } catch (e) {
    console.error("app_ready 失败（浏览器预览时正常）", e);
  }
});

// v0.77：抽屉记忆空态的「去补三条」——重开引导并直接落到第 3 步（让它认识你）。
watch(firstRunAsk, () => {
  void rerunOnboarding(firstRunStep.value);
});

// 动效档位改了立刻生效，不必等设置窗口关掉。
watch(
  () => prefs.motion,
  () => applyMotion(),
);

// 界面缩放改了立刻生效（WebView2 SetZoomFactor），不必等设置窗口关掉。
watch(
  () => prefs.zoom,
  () => void applyZoom(),
);

// 主题改了立刻生效（v0.40）：换 <html data-theme> 上的属性，并同步窗口底色。
watch(
  () => prefs.theme,
  () => applyTheme(),
);
</script>

<template>
  <div class="shell">
    <TitleBar @settings="openModelSettings" />
    <div class="body">
      <Sidebar :active="settings ? 'settings' : focusing ? 'focus' : view" @go="go" />
      <main class="stage">
        <BoardView v-if="view === 'home'" @open="go" />
        <NotesView v-else-if="view === 'notes'" />
        <AppsView v-else-if="view === 'apps'" />
        <ClipsView v-else-if="view === 'clips'" />
        <TodosView v-else-if="view === 'todos'" />
        <CalendarView v-else-if="view === 'calendar'" />
        <section v-else class="placeholder">
          <h2>{{ view }}</h2>
          <p>{{ t("app.empty") }}</p>
        </section>
      </main>
    </div>
    <Dock @open-all="go('apps')" @open-settings="go('settings')" />
    <CommandPalette :open="palette" @close="palette = false" @go="go" @ask="onAsk" />
    <AgentDrawer :open="agentDrawer" @close="agentDrawer = false" @tools="openTools()" />
    <ToolPanel :open="toolPanel" @close="toolPanel = false" @perms="openPerms" />
    <ChangePanel :open="changePanel" @close="changePanel = false" />
    <MemoryPanel :open="memoryPanel" @close="memoryPanel = false" />
    <SkillPanel :open="skillsPanel" @close="skillsPanel = false" />
    <ExtensionPanel :open="extensionsPanel" @close="extensionsPanel = false" />
    <NotifyPanel :open="notifyPanel" @close="notifyPanel = false" @go="go" />
    <TasksPanel :open="tasksPanel" @close="tasksPanel = false" />
    <KeymapPanel :open="keymapPanel" @close="keymapPanel = false" @act="onKeyAct" />
    <SettingsView v-if="settings" :start="settingsTab" @close="settings = false" @rerun="rerunOnboarding" />
    <FirstRun v-if="firstRun" :start="firstRunStart" @done="onFirstRunDone" />
    <FocusOverlay v-if="focusing" />
    <SnipOverlay v-if="snipFrame" :frame="snipFrame" />
    <div v-if="seqOn" class="seq-bar">
      <span class="seq-k">G</span>
      <span class="dot" />
      <span class="seq-hint">{{ t("app.seq.more", { seq: "" }) }}<b>H</b> 首屏 · <b>M</b> 记忆 · <b>S</b> 技能 · <b>K</b> 变更 · <b>B</b> 通知 · <b>T</b> 最近任务</span>
      <span class="seq-esc">{{ t("app.seq.cancel") }}</span>
    </div>
    <transition name="toast">
      <div v-if="toastMsg" class="toast">{{ toastMsg }}</div>
    </transition>
  </div>
</template>

<style scoped>
/* 全局面包屑（DESIGN §26.6）：回来块收起时卡片已经没了，提示得留在屏幕上。
   位置在 dock 上方，和 G 序列条同一个水平中心、错开几像素。 */
.toast {
  position: fixed;
  left: 50%;
  bottom: 88px;
  transform: translateX(-50%);
  z-index: 90;
  padding: 8px 15px;
  border-radius: 9px;
  background: var(--surface);
  border: 1px solid var(--line-2);
  font-size: 10.5px;
  color: var(--muted);
  pointer-events: none;
  backdrop-filter: blur(22px);
}
.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.18s ease, transform 0.18s ease;
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateX(-50%) translateY(9px);
}
.seq-bar {
  position: fixed;
  left: 50%;
  bottom: 86px;
  transform: translateX(-50%);
  z-index: 74;
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 7px 12px;
  border-radius: 11px;
  background: var(--surface);
  border: 1px solid rgb(var(--lime-rgb) / 0.24);
  box-shadow: 0 16px 50px var(--shadow-float), 0 0 0 1px rgb(var(--lime-rgb) / 0.05);
  backdrop-filter: blur(22px);
}
.seq-k {
  display: grid;
  place-items: center;
  width: 23px;
  height: 23px;
  border-radius: 6px;
  background: rgb(var(--lime-rgb) / 0.14);
  border: 1px solid rgb(var(--lime-rgb) / 0.4);
  color: var(--accent-fg);
  font-family: var(--mono);
  font-size: 10px;
}
.seq-bar .dot {
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: var(--faint);
}
.seq-hint {
  font-size: 10px;
  color: var(--muted);
  white-space: nowrap;
}
.seq-hint b {
  color: var(--text);
  font-weight: 500;
  font-family: var(--mono);
  font-size: 9.5px;
  padding: 0 1px;
}
.seq-esc {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  margin-left: 4px;
  border-left: 1px solid var(--line);
  padding-left: 9px;
}
.shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  background:
    radial-gradient(1200px 700px at 18% -10%, var(--shell-glow-a), transparent 60%),
    radial-gradient(900px 600px at 92% 8%, var(--shell-glow-b), transparent 62%),
    var(--bg);
}
.body {
  flex: 1;
  display: flex;
  min-height: 0;
}
.stage {
  flex: 1;
  min-width: 0;
  /* min-height:0 是必须的：没有它，flex 子项的高度会被内容撑开，
     里面的 100% 高度栅格就退化成"按内容排"，首屏会滚起来。 */
  min-height: 0;
  /* 底部 78px 是留给 dock 的（DESIGN §4：主区底部留 96，dock 本身 52 高 + 13 边距）。
     不留这一条，最下面一排卡片的下半截会被 dock 压住。 */
  padding: 24px 40px 78px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}
.placeholder h2 {
  font-family: var(--display);
  font-weight: 300;
  font-size: 26px;
  letter-spacing: 0.5px;
  text-transform: uppercase;
  margin: 0 0 6px;
}
.placeholder p {
  color: var(--faint);
  margin: 0;
}
</style>
