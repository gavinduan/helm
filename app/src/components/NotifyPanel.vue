<script setup lang="ts">
// 通知面板（DESIGN §21）。它挂在标题栏的铃铛上，不是视图也不是侧栏面板——
// 更像一个下拉：点外面就收，Esc 也收。三条规则写在这里，因为它们是这个面板的全部存在理由：
//   ① 三个数字必须对得上：铃铛上的未读、预算条亮了几格、折叠区里几条。
//   ② 被挡下的不是丢了，只是没到点——所以它要留在面板里，带一句人话的理由。
//   ③ 固定日程不占预算，但仍在列表里（否则「今天它说过什么」是残缺的）。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, type NtItem, type NtState } from "../lib/ipc";
import { closeLayer, focusEventById, focusTask, focusTodo, isTopLayer, openAgent, openLayer, refreshNotify, notifyUnread, notifyTick } from "../lib/bus";
import { skillBadge } from "../lib/prep";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ close: []; go: [view: "todos" | "calendar"] }>();

// 技能章给人看的名字（v0.90）：统一走 prep.skillBadge —— 待办提醒/日程提醒/会前准备/晨间简报/日终复盘…
// 面板上出现的是人话名字而不是内部 id（pre-meeting → 会前准备）。
function skillLabel(n: NtItem): string {
  return skillBadge(n.skill);
}

const items = ref<NtItem[]>([]);
const state = ref<NtState | null>(null);
const heldOpen = ref(false);
const flash = ref("");
const busy = ref(false);
let flashTimer = 0;

const today = computed(() => items.value.filter((n) => !n.held));
const held = computed(() => items.value.filter((n) => n.held));
const segs = computed(() => {
  const b = state.value?.budget ?? 3;
  const u = state.value?.used ?? 0;
  return Array.from({ length: b }, (_, i) => ({ i, on: i < u }));
});
const used = computed(() => state.value?.used ?? 0);
const budget = computed(() => state.value?.budget ?? 3);
const muted = computed(() => !!state.value?.muted_until);
const quiet = computed(() => !!state.value?.quiet);
const rest = computed(() => Math.max(0, budget.value - used.value));
// v0.73：静默时段 / 静音的文案跟着真实状态走（默认 22:00–08:00，可在 设置 → 通用 → 通知 改）。
const quietFrom = computed(() => state.value?.quiet_from ?? "22:00");
const quietTo = computed(() => state.value?.quiet_to ?? "08:00");
/** 静默时段开着（不是 from==to 的关掉状态）。 */
const quietOn = computed(() => quietFrom.value !== quietTo.value);
/** 被挡下的里有没有不是今天的（7 天历史），有的话给个小标提示。 */
const heldOldCount = computed(() => {
  const t = state.value?.today ?? "";
  if (!t) return 0;
  return held.value.filter((n) => clock(n.created_at).slice(0, 0) === "" && new Date(n.created_at).toLocaleDateString("sv-SE") !== t).length;
});

function say(msg: string) {
  flash.value = msg;
  window.clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2400);
}

function clock(ms: number): string {
  const d = new Date(ms);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

/** 不是今天的时间戳。被挡下的现在能留 7 天（v0.73），往日的那几条要标出日子，不然只看到 HH:MM 会以为是今天的。 */
function isOlderDay(ms: number): boolean {
  const t = state.value?.today ?? "";
  if (!t) return false;
  const d = new Date(ms);
  const ds = d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0");
  return ds !== t;
}
function dayLabel(ms: number): string {
  const d = new Date(ms);
  return String(d.getMonth() + 1) + "月" + String(d.getDate()).padStart(2, "0") + "日";
}

async function load() {
  try {
    const [list, st] = await Promise.all([invoke<NtItem[]>("notify_list"), invoke<NtState>("notify_state")]);
    items.value = list;
    state.value = st;
    notifyUnread.value = st.unread;
  } catch {
    items.value = [];
    state.value = null;
  }
}

async function read(n: NtItem) {
  if (n.read) return;
  await invoke("notify_read", { id: n.id });
  n.read = true;
  await refreshNotify();
}

async function readAll() {
  await invoke("notify_read_all");
  items.value.forEach((n) => { if (!n.held) n.read = true; });
  await refreshNotify();
  say("都看了 · 被挡下的还留着");
}

async function toggleMute() {
  if (busy.value) return;
  busy.value = true;
  try {
    if (muted.value) {
      await invoke("notify_unmute");
      say("恢复了 · 有值得说的就开口");
    } else {
      await invoke("notify_mute", { until: "18:00" });
      say("静音到 18:00 · 到点自动恢复");
    }
    await load();
    await refreshNotify();
  } finally {
    busy.value = false;
  }
}

// 点一行 = 看过了但不跳转；点「打开」才跳。理由是大多数通知只需要知道，
// 不需要被带走——把「已读」和「去做」分成两个动作，人才不会被通知牵着走。
function open(n: NtItem) {
  void read(n);
  emit("close");
  // 待办提醒（v0.45）：落到待办视图那条待办上——展开详情、滚到可见处并闪一下。
  // 它不属于某个 agent 任务，所以不去打开抽屉；打开抽屉只会盖住要去的那一行。
  if (n.todo_id != null) {
    focusTodo(n.todo_id);
    emit("go", "todos");
    return;
  }
  // 日程提醒（v0.64）：落到日历里那条日程上——切到它所在那一周并闪一下；同样不打开抽屉。
  if (n.event_id != null) {
    focusEventById(n.event_id);
    emit("go", "calendar");
    return;
  }
  // 有 task_id 就落到那一轮；没有（纯提醒）就照常打开抽屉。
  // 通知里说的那件事，点进来就该看见它——否则「打开」和「关掉」没区别。
  if (n.task_id) focusTask(n.task_id);
  openAgent();
}

// 关闭只在这层是最上面时生效：从抽屉里点铃铛，Esc 应该先收通知而不是收抽屉。
function onKey(e: KeyboardEvent) {
  if (!props.open) return;
  if (e.key !== "Escape") return;
  if (!isTopLayer("notify")) return;
  e.stopPropagation();
  e.preventDefault();
  emit("close");
}

onMounted(() => {
  window.addEventListener("keydown", onKey, true);
  if (props.open) {
    openLayer("notify");
    void load();
  }
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey, true);
  closeLayer("notify");
  window.clearTimeout(flashTimer);
});

watch(
  () => props.open,
  (v) => {
    if (v) {
      openLayer("notify");
      void load();
    } else {
      closeLayer("notify");
    }
  }
);

// 面板开着的时候到点响了一条新提醒：后台 sched 会 agent::ping → App 调 refreshNotify，
// 未读数一变这里就重新拉列表，不用关掉再开。面板没开时不用管，打开时本来就会 load()。
watch(notifyUnread, () => {
  if (props.open) void load();
});
// v0.73：新来的被挡下的 / 又攒了一条不改变未读数，但 notifyTick 每次 refreshNotify 都会 +1——
// 面板开着就重拉，被挡下列表与往日计数才能马上反映。
watch(notifyTick, () => {
  if (props.open) void load();
});
</script>
<template>
  <div v-if="props.open" class="nt-scrim" @click="emit('close')" />
  <aside v-if="props.open" class="nt" aria-label="通知">
    <header class="nt-head">
      <div>
        <b>通知</b>
        <span v-if="muted">已静音 · 到 {{ clock(state?.muted_until ?? 0) }} 自动恢复 · 仍会攒着</span>
        <span v-else>今天 {{ used }} / {{ budget }} 次 · 晨间简报不计 · 静默 {{ quietFrom }}–{{ quietTo }}</span>
      </div>
      <button class="nt-close" aria-label="关闭" @click="emit('close')">✕</button>
    </header>

    <div class="nt-budget">
      <span class="nb-l">打扰预算</span>
      <div class="nt-segs" :class="{ paused: quiet }">
        <i v-for="s in segs" :key="s.i" class="nt-seg" :class="{ on: s.on }" />
      </div>
      <span class="nb-r" :class="{ done: !rest && !quiet, quiet }">
        {{ quiet ? "已静默" : rest ? "还能主动 " + rest + " 次" : "今天的 3 次用完了 · 明天 08:30 重置" }}
      </span>
    </div>

    <div class="nt-body">
      <template v-if="today.length || held.length">
        <div class="nt-group-h"><i>今天</i><span class="gl" /></div>
        <div v-for="n in today" :key="n.id" class="nt-item" :class="{ read: n.read }" @click="read(n)">
          <span class="nt-dot" />
          <div class="nt-main">
            <div class="nt-line">
              <span class="nt-time">{{ clock(n.created_at) }}</span>
              <span v-if="n.skill" class="nt-skill">{{ skillLabel(n) }}</span>
              <span v-if="n.ritual" class="nt-ritual">固定日程 · 不计</span>
            </div>
            <div class="nt-title">{{ n.title }}</div>
            <div v-if="n.body" class="nt-body-t">{{ n.body }}</div>
            <div class="nt-acts" @click.stop>
              <button class="primary" @click="open(n)">打开</button>
              <button @click="read(n)">知道了</button>
            </div>
          </div>
        </div>

        <div v-if="held.length" class="nt-held" :class="{ open: heldOpen }">
          <button class="nt-held-h" @click="heldOpen = !heldOpen">
            <span class="nh-ico">◷</span>
            <b>被挡下的 {{ held.length }} 条</b>
            <span class="nh-n">不是丢了 · 只是没到点<template v-if="heldOldCount"> · 含 {{ heldOldCount }} 条往日</template></span>
            <span class="nh-chev">›</span>
          </button>
          <div class="nt-held-list">
            <div v-for="n in held" :key="n.id" class="nt-item held">
              <span class="nt-dot" />
              <div class="nt-main">
                <div class="nt-line">
                  <span class="nt-time">{{ clock(n.created_at) }}</span>
                  <span v-if="isOlderDay(n.created_at)" class="nt-day">{{ dayLabel(n.created_at) }}</span>
                  <span v-if="n.skill" class="nt-skill">{{ skillLabel(n) }}</span>
                  <span v-if="n.why" class="nt-why">{{ n.why }}</span>
                </div>
                <div class="nt-title">{{ n.title }}</div>
              </div>
            </div>
          </div>
        </div>
      </template>

      <div v-else class="nt-empty">
        <div class="ne-ico">🔔</div>
        <b>它今天还没开口</b>
        <span v-if="state?.next_at">下次 {{ clock(state.next_at) }} {{ state.next_name }}。<br />没有可做的事就不提醒——空着是正常的。</span>
        <span v-else>没有可做的事就不提醒——空着是正常的。</span>
      </div>
    </div>

    <div class="nt-foot">
      <b @click="readAll">全部已读</b>
      <span>·</span>
      <span>被挡下的不算一次</span>
      <button class="nf-btn" @click="toggleMute">{{ muted ? "取消静音" : "静音到 18:00" }}</button>
    </div>
    <div v-if="flash" class="nt-toast">{{ flash }}</div>
  </aside>
</template>
<style scoped>
/* 面板尺寸按 DESIGN §21：404px、贴着标题栏下沿、右侧让开窗口按钮。
   它是浮层不是侧栏，所以有圆角和投影——视觉上「可以点外面收掉」。 */
.nt-scrim { position: fixed; inset: 0; z-index: 71; }
.nt {
  position: fixed; top: 64px; right: 138px; width: 404px;
  max-width: calc(100vw - 32px); max-height: calc(100vh - 110px);
  z-index: 72; display: flex; flex-direction: column;
  background: var(--surface-2);
  border: 1px solid rgb(var(--tint-rgb) / 0.1);
  border-radius: 14px;
  box-shadow: 0 30px 80px var(--shadow-float), inset 0 1px 0 rgb(var(--tint-rgb) / 0.06);
  backdrop-filter: blur(30px);
  overflow: hidden;
  animation: nt-in 160ms ease-out;
}
@keyframes nt-in {
  from { opacity: 0; transform: translateY(-6px) scale(0.99); }
  to { opacity: 1; transform: none; }
}
.nt-head { display: flex; align-items: flex-start; gap: 10px; padding: 13px 13px 11px; border-bottom: 1px solid var(--line); }
.nt-head > div { flex: 1; min-width: 0; }
.nt-head b { display: block; font-size: 12px; font-weight: 600; }
.nt-head span { display: block; font-family: var(--mono); font-size: 7.5px; color: var(--faint); margin-top: 3px; }
.nt-close { width: 24px; height: 24px; border-radius: 6px; display: grid; place-items: center; color: var(--faint); flex: 0 0 auto; font-size: 10px; }
.nt-close:hover { background: rgb(var(--tint-rgb) / 0.06); color: var(--text); }
.nt-budget { display: flex; align-items: center; gap: 8px; padding: 9px 13px; border-bottom: 1px solid rgb(var(--tint-rgb) / 0.05); }
.nb-l { font-family: var(--mono); font-size: 7px; color: var(--faint); letter-spacing: 0.04em; flex: 0 0 auto; }
.nt-segs { display: flex; gap: 3px; flex: 0 0 auto; }
.nt-seg { width: 15px; height: 4px; border-radius: 2px; background: rgb(var(--tint-rgb) / 0.09); }
.nt-seg.on { background: var(--lime); box-shadow: 0 0 6px rgb(var(--lime-rgb) / 0.5); }
/* v0.73：静默时段里格子不再显示消耗（DESIGN §21.3），右文案写「已静默」。 */
.nt-segs.paused .nt-seg { background: rgb(var(--tint-rgb) / 0.09); box-shadow: none; }
.nt-segs.paused .nt-seg.on { background: rgb(var(--tint-rgb) / 0.24); box-shadow: none; }
.nb-r.quiet { color: var(--muted); }
.nt-day { font-family: var(--mono); font-size: 6.5px; color: var(--faint); background: rgb(var(--tint-rgb) / 0.06); padding: 1px 5px; border-radius: 4px; }
.nb-r { font-family: var(--mono); font-size: 7px; color: rgb(var(--amber-rgb) / 0.8); margin-left: auto; text-align: right; }
.nb-r.done { color: var(--ok-fg); }
.nt-body { flex: 1; min-height: 0; overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; }
.nt-body::-webkit-scrollbar { width: 7px; }
.nt-body::-webkit-scrollbar-thumb { background: rgb(var(--tint-rgb) / 0.1); border-radius: 4px; }
.nt-group-h { display: flex; align-items: center; gap: 7px; padding: 10px 13px 5px; font-family: var(--mono); font-size: 6.5px; color: var(--faint); letter-spacing: 0.08em; }
.nt-group-h i { font-style: normal; color: var(--muted); }
.gl { flex: 1; height: 1px; background: rgb(var(--tint-rgb) / 0.055); }
.nt-item { display: flex; gap: 8px; padding: 8px 13px; border-bottom: 1px solid rgb(var(--tint-rgb) / 0.04); cursor: pointer; }
.nt-item:hover { background: rgb(var(--tint-rgb) / 0.022); }
.nt-dot { width: 5px; height: 5px; border-radius: 50%; background: var(--lime); box-shadow: 0 0 7px rgb(var(--lime-rgb) / 0.7); margin-top: 5px; flex: 0 0 auto; }
.nt-item.read .nt-dot { background: rgb(var(--tint-rgb) / 0.13); box-shadow: none; }
.nt-main { flex: 1; min-width: 0; }
.nt-line { display: flex; align-items: center; gap: 6px; min-width: 0; }
.nt-time { font-family: var(--mono); font-size: 7px; color: var(--faint); flex: 0 0 auto; }
.nt-skill { font-family: var(--mono); font-size: 6.5px; color: rgb(var(--cyan-rgb) / 0.85); border: 1px solid rgb(var(--cyan-rgb) / 0.16); background: rgb(var(--cyan-rgb) / 0.04); padding: 0 3px; border-radius: 3px; flex: 0 0 auto; white-space: nowrap; }
.nt-ritual { font-family: var(--mono); font-size: 6.5px; color: rgb(var(--lime-rgb) / 0.7); border: 1px solid rgb(var(--lime-rgb) / 0.16); padding: 0 3px; border-radius: 3px; flex: 0 0 auto; white-space: nowrap; }
.nt-why { font-family: var(--mono); font-size: 6.5px; color: rgb(var(--amber-rgb) / 0.75); border: 1px solid rgb(var(--amber-rgb) / 0.16); padding: 0 3px; border-radius: 3px; flex: 0 0 auto; white-space: nowrap; }
.nt-title { font-size: 9.5px; color: var(--text); margin-top: 3px; line-height: 1.5; }
.nt-item.read .nt-title { color: var(--muted); }
.nt-body-t { font-size: 8.5px; color: var(--faint); line-height: 1.6; margin-top: 2px; }
.nt-acts { display: flex; gap: 4px; margin-top: 5px; }
.nt-acts button { font-size: 7.5px; color: var(--muted); border: 1px solid var(--line); padding: 2px 6px; border-radius: 4px; }
.nt-acts button:hover { color: var(--text); border-color: var(--line-2); }
.nt-acts button.primary { color: var(--accent-fg); border-color: rgb(var(--lime-rgb) / 0.26); background: rgb(var(--lime-rgb) / 0.05); }
.nt-acts button.primary:hover { background: rgb(var(--lime-rgb) / 0.12); }
.nt-held { border-top: 1px dashed rgb(var(--tint-rgb) / 0.07); margin-top: 2px; }
.nt-held-h { display: flex; align-items: center; gap: 7px; width: 100%; padding: 9px 13px; text-align: left; }
.nt-held-h:hover { background: rgb(var(--tint-rgb) / 0.02); }
.nh-ico { width: 16px; height: 16px; border-radius: 4px; display: grid; place-items: center; border: 1px solid var(--line); color: var(--faint); flex: 0 0 auto; font-size: 8px; }
.nt-held-h b { font-size: 8.5px; color: var(--muted); font-weight: 400; flex: 1; min-width: 0; }
.nh-n { font-family: var(--mono); font-size: 7px; color: var(--faint); }
.nh-chev { width: 10px; color: var(--faint); transition: transform 160ms; font-size: 11px; }
.nt-held.open .nh-chev { transform: rotate(90deg); }
.nt-held-list { display: none; }
.nt-held.open .nt-held-list { display: block; }
.nt-item.held { cursor: default; }
.nt-item.held .nt-dot { background: rgb(var(--amber-rgb) / 0.5); box-shadow: none; }
.nt-empty { padding: 34px 20px; text-align: center; }
.ne-ico { width: 34px; height: 34px; border-radius: 11px; border: 1px solid var(--line); display: grid; place-items: center; margin: 0 auto 10px; color: var(--faint); font-size: 14px; }
.nt-empty b { display: block; font-size: 10px; color: var(--muted); font-weight: 500; }
.nt-empty span { display: block; font-size: 8.5px; color: var(--faint); line-height: 1.7; margin-top: 5px; }
.nt-foot { display: flex; align-items: center; gap: 8px; padding: 9px 13px; border-top: 1px solid var(--line); font-family: var(--mono); font-size: 7px; color: var(--faint); }
.nt-foot b { font-weight: 400; color: var(--muted); cursor: pointer; }
.nt-foot b:hover { color: var(--text); }
.nf-btn { margin-left: auto; font-family: var(--font); font-size: 8px; color: var(--muted); border: 1px solid var(--line); padding: 3px 8px; border-radius: 5px; }
.nf-btn:hover { color: var(--text); border-color: var(--line-2); }
.nt-toast { position: absolute; left: 12px; right: 12px; bottom: 42px; padding: 6px 9px; border-radius: 6px; background: rgb(var(--lime-rgb) / 0.12); border: 1px solid rgb(var(--lime-rgb) / 0.24); color: var(--accent-fg); font-size: 8.5px; text-align: center; }
</style>