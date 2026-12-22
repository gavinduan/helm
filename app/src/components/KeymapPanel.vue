<script setup lang="ts">
// 键盘表（DESIGN §22.3）：920px 窗口，搜动作、九组卡片、3 个可改的键。
//
// 为什么它必须存在：一个自称「双手不离键盘」的工作台，如果没有一张能随手打开、
// 能搜、能改的键位表，「不用鼠标」就只是一句愿望。
//
// 两个刻意的取舍：
// 1. 搜索时收成一列——结果通常只有 2–4 条，分两列会让人以为右边还有。
// 2. 只有三个键可改（§22.6）。其余是面板内键和系统键，改了没有意义。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { isTopLayer, openLayer, closeLayer } from "../lib/bus";
import { binds, DEFAULT_BIND, isDirty, kmLabel, resetBinds, setBind, type BindName } from "../lib/keymap";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: []; act: [string] }>();

type Act =
  | "home" | "today" | "note" | "agent" | "clip"
  | "memory" | "skills" | "changes" | "notify" | "tasks" | "stop" | "focus" | "esc";

interface Row {
  keys: string[][];
  label: string;
  sub: string;
  bind?: BindName;
  act?: Act;
  /** 不改键、但要标出「这一条是给你看的，不是按的」。 */
  plain?: boolean;
  system?: boolean;
}
interface Group {
  title: string;
  note: string;
  wide?: boolean;
  system?: boolean;
  rows: Row[];
}

const GROUPS: Group[] = [
  {
    title: "全局",
    note: "任何界面 · 输入框里只留 Esc",
    wide: true,
    rows: [
      { keys: [["Ctrl"], ["K"]], label: "命令面板", sub: "打字找东西 / 找动作", bind: "palette" },
      { keys: [["?"]], label: "这一页", sub: "忘了哪个键就按它", bind: "help" },
      { keys: [["Ctrl"], ["J"]], label: "Agent 抽屉", sub: "给它一个目标", act: "agent" },
      { keys: [["F"]], label: "专注模式", sub: "一屏只剩时间与今天", bind: "focus" },
      { keys: [["Ctrl"], ["."]], label: "停止当前任务", sub: "文件已写的不会回滚", act: "stop" },
      { keys: [["Ctrl"], ["+"]], label: "放大界面", sub: "设置 · 通用 · 界面大小也用这个", plain: true },
      { keys: [["Ctrl"], ["-"]], label: "缩小界面", sub: "最小 75%", plain: true },
      { keys: [["Ctrl"], ["0"]], label: "界面回到 100%", sub: "默认大小", plain: true },
      { keys: [["Esc"]], label: "关闭最上面一层", sub: "先清搜索词，再关面板", act: "esc", plain: true },
    ],
  },
  {
    title: "常用的四个：单键直达",
    note: "按一下就跳，不打断当前工作",
    rows: [
      { keys: [["T"]], label: "今天", sub: "跳到待办，第一项待选", act: "today" },
      { keys: [["N"]], label: "速记", sub: "光标落进输入框", act: "note" },
      { keys: [["A"]], label: "Agent", sub: "同上，把通知也收进来", act: "agent" },
      { keys: [["C"]], label: "剪贴板", sub: "跳到剪贴板卡", act: "clip" },
    ],
  },
  {
    title: "少用的五个：G 起手",
    note: "避免常用字母被占掉",
    rows: [
      { keys: [["G"], ["H"]], label: "首屏", sub: "关掉所有面板", act: "home" },
      { keys: [["G"], ["M"]], label: "记忆", sub: "看它记住了什么", act: "memory" },
      { keys: [["G"], ["S"]], label: "技能", sub: "7 个技能一览", act: "skills" },
      { keys: [["G"], ["K"]], label: "变更", sub: "它写过的每一处", act: "changes" },
      { keys: [["G"], ["B"]], label: "通知", sub: "今天还剩几次", act: "notify" },
      { keys: [["G"], ["T"]], label: "最近任务", sub: "收尾超过 24 小时的那些", act: "tasks" },
    ],
  },
  {
    title: "命令面板里的前缀",
    note: "输入第一个字符就换范围",
    wide: true,
    rows: [
      { keys: [["\u003e"]], label: "只找动作", sub: "「>专注」= 进入专注模式", plain: true },
      { keys: [["@"]], label: "只找应用", sub: "「@fig」= 启动 Figma", plain: true },
      { keys: [["#"]], label: "只找速记", sub: "「#评审」= 打开那条速记", plain: true },
      { keys: [["↑"], ["↓"]], label: "选择", sub: "列表里移动", plain: true },
      { keys: [["↵"]], label: "执行", sub: "回车就是「就它了」", plain: true },
      { keys: [["Ctrl"], ["↵"]], label: "预览全文", sub: "在右侧只读面板看完整内容 · v0.48", plain: true },
      { keys: [["↓"]], label: "加载更多", sub: "每页 20 条 · 选中末行按 ↵ 接着取", plain: true },
      { keys: [["Tab"]], label: "轮换范围", sub: "全部 → 应用 → 速记 → 待办 → Agent → 动作", plain: true },
    ],
  },
  {
    title: "面板里的通用键",
    note: "工具 / 记忆 / 技能 / 变更 / 通知 都一样",
    rows: [
      { keys: [["/"]], label: "聚焦搜索框", sub: "有搜索框的面板才有", plain: true },
      { keys: [["↑"], ["↓"]], label: "移动选择", sub: "不改变已展开的那一项", plain: true },
      { keys: [["↵"]], label: "打开 / 展开", sub: "一次只展开一张卡", plain: true },
      { keys: [["Esc"]], label: "关闭", sub: "搜索框里有字时先清空", plain: true },
    ],
  },
  {
    title: "Agent 抽屉里",
    note: "发送与中断",
    rows: [
      { keys: [["↵"]], label: "发送目标", sub: "Shift+Enter 换行", plain: true },
      { keys: [["↑"]], label: "召回上一条", sub: "输入框为空时按", plain: true },
      { keys: [["Ctrl"], ["."]], label: "中断", sub: "任务转 paused，24h 内可接着做", act: "stop" },
      { keys: [["Ctrl"], ["↵"]], label: "换个做法", sub: "不重跑已完成的步骤", plain: true },
    ],
  },
  {
    title: "速记与待办",
    note: "捕捉不要用鼠标",
    rows: [
      { keys: [["N"]], label: "开始记", sub: "同「速记」", act: "note" },
      { keys: [["Ctrl"], ["↵"]], label: "存下并继续记下一条", sub: "连续捕捉不抬手", plain: true },
      { keys: [["Space"]], label: "勾选待办", sub: "焦点在待办行上时", plain: true },
      { keys: [["⌫"]], label: "删除", sub: "可撤销 8 秒", plain: true },
    ],
  },
  {
    title: "专注模式里",
    note: "减法 · 只有时间与今天",
    rows: [
      { keys: [["F"]], label: "进入 / 退出", sub: "同一键", bind: "focus" },
      { keys: [["Space"]], label: "开始 / 暂停计时", sub: "专注卡会记这一轮", plain: true },
      { keys: [["Esc"]], label: "退出", sub: "和 F 一样", plain: true },
    ],
  },
  {
    title: "系统级 · 窗口不在也生效",
    note: "Tauri 全局快捷键",
    wide: true,
    system: true,
    rows: [
      { keys: [["Ctrl"], ["Shift"], ["Space"]], label: "呼出 / 隐藏 Helm", sub: "任何应用之上", plain: true, system: true },
      { keys: [["Ctrl"], ["Shift"], ["A"]], label: "截图", sub: "框选屏幕 · 复制 / 贴到桌面 / 保存", plain: true, system: true },
      { keys: [["Ctrl"], ["Shift"], ["V"]], label: "快速粘贴", sub: "从剪贴板历史挑一条贴进当前窗口", plain: true, system: true },
      { keys: [["Alt"], ["Tab"]], label: "切回刚才的应用", sub: "Helm 不抢焦点", plain: true, system: true },
      { keys: [["Win"]], label: "交还系统", sub: "任务栏不隐藏，但自动收起", plain: true, system: true },
    ],
  },
];

const q = ref("");
const cap = ref<BindName | null>(null);
const box = ref<HTMLInputElement | null>(null);
const win = ref<HTMLElement | null>(null);

const term = computed(() => q.value.trim().toLowerCase());
const groups = computed(() => {
  if (!term.value) return GROUPS;
  return GROUPS.map((g) => ({
    ...g,
    rows: g.rows.filter((r) =>
      (r.label + " " + r.sub + " " + r.keys.map((k) => k.join(" ")).join(" ")).toLowerCase().includes(term.value),
    ),
  })).filter((g) => g.rows.length > 0);
});
const hits = computed(() => groups.value.reduce((n, g) => n + g.rows.length, 0));

function kbdOf(r: Row): string[] {
  if (!r.bind) return [];
  return kmLabel(binds[r.bind]).split(" ");
}
function changed(r: Row): boolean {
  if (!r.bind) return false;
  return binds[r.bind].ctrl !== DEFAULT_BIND[r.bind].ctrl || binds[r.bind].key !== DEFAULT_BIND[r.bind].key;
}

/** 点键帽 → 行内变「按下新键…」。Esc 取消，改完立刻生效（§22.6）。 */
function startCap(r: Row) {
  if (!r.bind) return;
  cap.value = r.bind;
}
function onCapKey(e: KeyboardEvent) {
  if (!cap.value) return;
  e.preventDefault();
  e.stopPropagation();
  const name = cap.value;
  if (e.key === "Escape") {
    cap.value = null;
    return;
  }
  if (e.key === "Shift" || e.key === "Control" || e.key === "Alt" || e.key === "Meta") return;
  // 命令面板必须带 Ctrl：否则它会和单键打架（§22.6 的约束）。
  if (name === "palette" && !(e.ctrlKey || e.metaKey)) return;
  setBind(name, { ctrl: e.ctrlKey || e.metaKey, key: e.key.toLowerCase() });
  cap.value = null;
}

/** 在键位表里点一行，就等于按了那个键。表不只是查的，得能拿来试。 */
function run(r: Row) {
  if (!r.act || r.act === "esc") return;
  emit("close");
  emit("act", r.act);
}
function reset() {
  resetBinds();
  cap.value = null;
}

function onKey(e: KeyboardEvent) {
  if (!props.open) return;
  if (cap.value) {
    onCapKey(e);
    return;
  }
  if (e.key === "Escape") {
    if (!isTopLayer("keys")) return;
    e.preventDefault();
    if (q.value) {
      q.value = "";
      return;
    }
    emit("close");
  }
}

watch(
  () => props.open,
  (on) => {
    if (on) {
      openLayer("keys");
      q.value = "";
      cap.value = null;
      window.setTimeout(() => box.value?.focus(), 80);
    } else {
      closeLayer("keys");
      cap.value = null;
    }
  },
  { immediate: true },
);
onMounted(() => window.addEventListener("keydown", onKey, true));
onUnmounted(() => window.removeEventListener("keydown", onKey, true));
</script>

<template>
  <div v-if="props.open" class="km-scrim" @click="emit('close')" />
  <aside v-if="props.open" ref="win" class="km-win" :class="{ searching: !!term }">
    <header class="km-head">
      <div>
        <b>键盘</b>
        <span>每个核心动作都有键 · 输入框里不触发单键 · 有 3 个键可以改</span>
      </div>
      <button class="km-close" title="关闭" @click="emit('close')">✕</button>
    </header>

    <div class="km-search">
      <span class="si">⌕</span>
      <input ref="box" v-model="q" placeholder="搜动作，比如「专注」「发送」「序列」…" spellcheck="false" autocomplete="off" />
      <kbd>Esc</kbd>
    </div>

    <p v-if="!term" class="km-tip">
      <b>三个键可以改：</b>命令面板 · 专注 · 这一页 —— 点键帽，按下新键；<code>Esc</code> 取消。
      单键只在光标不在输入框时生效。
    </p>

    <div class="km-body" :class="{ searching: !!term }">
      <div v-for="g in groups" :key="g.title" class="km-group" :class="{ wide: g.wide }">
        <h6>{{ g.title }}<em>{{ g.note }}</em></h6>
        <div class="km-rows">
          <div
            v-for="r in g.rows"
            :key="g.title + r.label"
            class="km-row"
            :class="{ rebind: !!r.bind, sys: r.system }"
            :title="r.bind ? '点键帽改键' : ''"
            @click="run(r)"
          >
            <span class="km-keys">
              <template v-if="r.bind">
                <span v-if="cap === r.bind" class="km-cap">按下新键…</span>
                <template v-else>
                  <kbd v-for="k in kbdOf(r)" :key="k">{{ k }}</kbd>
                </template>
              </template>
              <template v-else>
                <template v-for="(seq, i) in r.keys" :key="i">
                  <span v-if="i" class="then">然后</span>
                  <kbd v-for="k in seq" :key="k + i">{{ k }}</kbd>
                </template>
              </template>
            </span>
            <span class="km-l">{{ r.label }}<small>{{ r.sub }}</small></span>
            <span v-if="r.bind" class="km-scope" :class="changed(r) ? 'a' : 'g'" @click.stop="startCap(r)">
              {{ changed(r) ? "改过" : "可改" }}
            </span>
            <span v-if="r.system" class="km-scope a">系统</span>
          </div>
        </div>
      </div>
      <p v-if="!hits" class="km-empty">没有这个动作。试试「专注」「发送」「前缀」。</p>
    </div>

    <footer class="km-foot">
      <span>9 组 · {{ hits }} 条 · {{ isDirty() ? "3 个键里有改动的" : "全部默认" }} · 存本机</span>
      <b>Esc 关闭 · ? 随时打开</b>
      <button class="kf-btn" :class="{ on: isDirty() }" @click="reset">恢复默认</button>
    </footer>
  </aside>
</template>

<style scoped>
kbd {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--muted);
  background: rgb(var(--tint-rgb) / 0.045);
  border: 1px solid var(--line);
  border-bottom-color: rgb(var(--tint-rgb) / 0.16);
  border-radius: 4px;
  padding: 2px 5px;
  min-width: 17px;
  text-align: center;
  line-height: 1.35;
  display: inline-block;
}
.km-scrim {
  position: fixed;
  inset: 0;
  z-index: 75;
  background: var(--scrim);
  backdrop-filter: blur(7px);
  display: grid;
  place-items: center;
}
.km-win {
  position: fixed;
  left: 50%;
  top: 50%;
  z-index: 76;
  width: 920px;
  max-width: calc(100vw - 60px);
  max-height: calc(100vh - 50px);
  display: flex;
  flex-direction: column;
  background: var(--surface-2);
  border: 1px solid rgb(var(--tint-rgb) / 0.1);
  border-radius: 20px;
  box-shadow: 0 40px 120px var(--shadow-float), inset 0 1px 0 rgb(var(--tint-rgb) / 0.06);
  backdrop-filter: blur(40px);
  overflow: hidden;
  transform: translate(-50%, -50%);
}
.km-head {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  padding: 17px 20px 13px;
  border-bottom: 1px solid var(--line);
}
.km-head > div:first-child {
  flex: 1;
  min-width: 0;
}
.km-head b {
  display: block;
  font-size: 13px;
  font-weight: 600;
}
.km-head span {
  display: block;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  margin-top: 3px;
}
.km-close {
  width: 28px;
  height: 28px;
  border-radius: 7px;
  display: grid;
  place-items: center;
  color: var(--faint);
  flex: 0 0 auto;
  font-size: 11px;
}
.km-close:hover {
  background: rgb(var(--tint-rgb) / 0.06);
  color: var(--text);
}
.km-search {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 20px;
  border-bottom: 1px solid rgb(var(--tint-rgb) / 0.05);
}
.km-search .si {
  font-size: 12px;
  color: var(--faint);
  flex: 0 0 auto;
}
.km-search input {
  flex: 1;
  font-size: 10.5px;
  min-width: 0;
}
.km-search input:focus,
.km-search input:focus-visible {
  outline: 0 !important;
  box-shadow: none;
}
.km-tip {
  padding: 9px 20px 0;
  font-size: 8.5px;
  line-height: 1.75;
  color: var(--faint);
}
.km-tip b {
  color: var(--muted);
  font-weight: 500;
}
.km-tip code {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--cyan-fg);
  background: rgb(var(--cyan-rgb) / 0.07);
  border-radius: 3px;
  padding: 0 3px;
}
.km-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
  padding: 14px 20px 18px;
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px 10px;
  align-content: start;
  scrollbar-width: thin;
}
.km-body::-webkit-scrollbar {
  width: 8px;
}
.km-body::-webkit-scrollbar-thumb {
  background: rgb(var(--tint-rgb) / 0.1);
  border-radius: 4px;
}
.km-group {
  padding: 7px 10px;
  border: 1px solid rgb(var(--tint-rgb) / 0.055);
  border-radius: 11px;
  background: rgb(var(--tint-rgb) / 0.017);
}
.km-group.wide {
  grid-column: 1 / -1;
}
.km-group.wide .km-rows {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 0 22px;
}
.km-group > h6 {
  margin: 0 0 5px;
  font-family: var(--mono);
  font-size: 7.5px;
  letter-spacing: 0.14em;
  color: var(--faint);
  font-weight: 400;
  display: flex;
  align-items: center;
  gap: 7px;
}
.km-group > h6::after {
  content: "";
  flex: 1;
  height: 1px;
  background: rgb(var(--tint-rgb) / 0.06);
}
.km-group > h6 em {
  font-style: normal;
  color: var(--faint);
  letter-spacing: 0.02em;
  font-size: 7px;
}
.km-row {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 2px 7px;
  border-radius: 6px;
  min-height: 20px;
}
.km-row:hover {
  background: rgb(var(--tint-rgb) / 0.035);
}
.km-keys {
  display: flex;
  align-items: center;
  gap: 3px;
  flex: 0 0 118px;
}
.km-keys .then {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
  padding: 0 2px;
}
.km-l {
  flex: 1;
  min-width: 0;
  font-size: 10px;
  color: var(--text);
  line-height: 1.35;
}
.km-l small {
  display: block;
  font-family: var(--mono);
  font-size: 7px;
  color: var(--faint);
}
.km-cap {
  font-family: var(--mono);
  font-size: 7px;
  color: var(--accent-fg);
  border: 1px dashed rgb(var(--lime-rgb) / 0.35);
  border-radius: 4px;
  padding: 2px 5px;
}
.km-scope {
  font-family: var(--mono);
  font-size: 6.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 0 4px;
  border-radius: 3px;
  flex: 0 0 auto;
  line-height: 1.6;
}
.km-scope.g {
  color: rgb(var(--lime-rgb) / 0.8);
  border-color: rgb(var(--lime-rgb) / 0.22);
}
.km-scope.a {
  color: rgb(var(--amber-rgb) / 0.8);
  border-color: rgb(var(--amber-rgb) / 0.22);
}
.km-row.rebind {
  cursor: pointer;
}
.km-body.searching {
  grid-template-columns: 1fr;
}
.km-body.searching .km-group.wide .km-rows {
  grid-template-columns: 1fr;
}
.km-empty {
  grid-column: 1 / -1;
  padding: 30px 8px;
  font-size: 9.5px;
  color: var(--faint);
  text-align: center;
}
.km-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 10px 20px;
  border-top: 1px solid var(--line);
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
}
.km-foot b {
  color: var(--muted);
  font-weight: 400;
}
.kf-btn {
  font-size: 8.5px;
  color: var(--faint);
  border: 1px solid var(--line);
  padding: 3px 8px;
  border-radius: 5px;
}
.kf-btn.on {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.26);
  background: rgb(var(--lime-rgb) / 0.05);
}
</style>
