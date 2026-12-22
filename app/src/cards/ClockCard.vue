<script setup lang="ts">
// 时钟卡。v0.90：除了现在几点，还回答「接下来是哪一场、还有多久、会前准备到哪了」。
// 数据全走已有的命令：event_list（下一项）、agent_recent（会前那轮任务）、model_get（有没有 Key）、prefs（会前触发开关）。
// 刷新时机：本地时钟每秒 tick；下一项/任务状态跟着 agent 事件与每 20 秒的对表重拉；模型配置变了看 modelBumpedAt。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, onChange, type AgentTask, type CalEvent, type ModelCfgState } from "../lib/ipc";
import { focusTask, modelBumpedAt, openAgent, openDay } from "../lib/bus";
import { prefs } from "../lib/prefs";
import {
  countdownText,
  nextEvent,
  nextHorizonEnd,
  nextWhenLabel,
  nextSub,
  prepBarPct,
  prepFoot,
  prepFootText,
  prepStatus,
  prepTaskFor,
} from "../lib/prep";

const emit = defineEmits<{ open: [view: "calendar"] }>();

const now = ref(new Date());
const nowMs = computed(() => now.value.getTime());
let t = 0;
let poll = 0;
let offAgent: (() => void) | null = null;
let alive = true;

const events = ref<CalEvent[]>([]);
const tasks = ref<AgentTask[]>([]);
const hasKey = ref(true);
const loaded = ref(false);

const hh = computed(() => String(now.value.getHours()).padStart(2, "0"));
const mm = computed(() => String(now.value.getMinutes()).padStart(2, "0"));
const ss = computed(() => String(now.value.getSeconds()).padStart(2, "0"));
const date = computed(() => {
  const d = now.value;
  const wd = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"][d.getDay()];
  return `${d.getFullYear()} 年 ${d.getMonth() + 1} 月 ${d.getDate()} 日 · ${wd}`;
});
// 年度进度：一年过去多少。它比日期更让人有「现在」的感觉。
const yearPct = computed(() => {
  const d = now.value;
  const start = new Date(d.getFullYear(), 0, 1).getTime();
  const end = new Date(d.getFullYear() + 1, 0, 1).getTime();
  return (((d.getTime() - start) / (end - start)) * 100).toFixed(1);
});

/** 下一场：还没开始、不是全天的日程里开始最早的那一场（今天或明天）。 */
const next = computed(() => (loaded.value ? nextEvent(events.value, nowMs.value) : null));
const whenLabel = computed(() => (next.value ? nextWhenLabel(next.value, nowMs.value) : ""));
const countdown = computed(() => (next.value ? countdownText(next.value.start_at - nowMs.value) : ""));
const barPct = computed(() => (next.value ? prepBarPct(next.value.start_at, nowMs.value) : 0));
/** 这场会的会前准备任务（后端会在开始前 15 分钟起一轮 schedule.meeting / pre-meeting）。 */
const prepTask = computed(() => (next.value ? prepTaskFor(tasks.value, next.value) : null));
const status = computed(() =>
  next.value ? prepStatus(next.value, nowMs.value, { enabled: prefs.triggers.meeting !== false, hasKey: hasKey.value, task: prepTask.value }) : null,
);
const foot = computed(() => (next.value && status.value ? prepFoot(next.value.start_at - nowMs.value, status.value, prepTask.value?.status ?? null) : null));
const footText = computed(() => (foot.value ? prepFootText(foot.value) : ""));
/** 会前窗里：琥珀色的边与标签。 */
const warm = computed(() => foot.value?.tone === "warm");

async function loadNext(): Promise<void> {
  try {
    const n = Date.now();
    const [evs, ts, cfg] = await Promise.all([
      invoke<CalEvent[]>("event_list", { from: n, to: nextHorizonEnd(n) }),
      invoke<AgentTask[]>("agent_recent", { limit: 40 }).catch(() => [] as AgentTask[]),
      invoke<ModelCfgState>("model_get").catch(() => null),
    ]);
    if (!alive) return;
    events.value = evs ?? [];
    tasks.value = ts ?? [];
    if (cfg) hasKey.value = !!cfg.has_key;
  } catch {
    // 取不到下一项不打扰：时钟卡照常显示时间，下次对表再试。
  } finally {
    loaded.value = true;
  }
}

/** 点「下一项」打开日历并定位到这场会。 */
function openNext(): void {
  if (!next.value) return;
  openDay(next.value.start_at);
  emit("open", "calendar");
}

/** 点会前状态那一截：打开抽屉看这一轮（正在跑 / 已就绪 / 没做完）。 */
function openPrep(): void {
  const id = prepTask.value?.id;
  if (id == null) return;
  focusTask(id);
  openAgent();
}

watch(modelBumpedAt, () => void loadNext());

onMounted(() => {
  t = window.setInterval(() => (now.value = new Date()), 1000);
  poll = window.setInterval(() => void loadNext(), 20_000);
  void loadNext();
  void onChange("agent", () => void loadNext()).then((off) => {
    if (alive) offAgent = off;
    else off();
  });
});
onUnmounted(() => {
  alive = false;
  clearInterval(t);
  clearInterval(poll);
  offAgent?.();
});
</script>

<template>
  <article class="card clock" :class="{ warm }" data-clock-card>
    <div class="line">
      <span class="h">{{ hh }}<i>:</i>{{ mm }}</span>
      <span class="s">{{ ss }}</span>
    </div>
    <div class="sub">
      <span>{{ date }}</span>
      <span class="pct">今年 {{ yearPct }}%</span>
    </div>
    <div v-if="next" class="next" data-next>
      <div class="next-label" data-next-when>{{ whenLabel }}</div>
      <div class="next-title">
        <button class="next-go" data-next-go :title="`在日历里看「${next.title}」`" @click="openNext">{{ next.title }}</button>
        <span class="side" data-next-side>{{ nextSub(next) }}</span>
      </div>
      <div class="next-bar" role="progressbar" aria-label="离下一项开始还有多久" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="barPct" data-next-bar>
        <i :style="{ width: barPct + '%' }" />
      </div>
      <div class="next-meta" data-next-meta :title="footText" :data-phase="status?.phase ?? 'far'" :data-tone="foot?.tone ?? 'none'">
        <span data-next-cd>{{ countdown }}</span>
        <template v-if="foot && foot.text">
          <span class="sep">·</span>
          <button v-if="foot.clickable" class="next-prep" :class="foot.tone" data-next-prep :title="`在抽屉里看这一轮会前准备：${foot.text}`" @click="openPrep">{{ foot.text }}</button>
          <span v-else class="next-st" :class="foot.tone" data-next-st>{{ foot.text }}</span>
        </template>
      </div>
    </div>
  </article>
</template>

<style scoped>
.card {
  height: 100%;
  padding: 20px 22px;
  border: 1px solid var(--line);
  border-radius: 18px;
  background: var(--panel);
  display: flex;
  flex-direction: column;
  justify-content: center;
  overflow: hidden;
  transition: border-color 0.25s ease;
}
.card.warm {
  border-color: rgb(var(--amber-rgb) / 0.32);
}
.line {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.h {
  font-family: var(--display);
  font-size: clamp(40px, 5.2vw, 74px);
  font-weight: 200;
  letter-spacing: -1.5px;
  line-height: 0.95;
  color: var(--text);
}
.h i {
  color: var(--faint);
  font-style: normal;
  margin: 0 1px;
}
.s {
  font-family: var(--mono);
  font-size: 14px;
  color: var(--muted);
  letter-spacing: 1px;
}
.sub {
  margin-top: 12px;
  display: flex;
  align-items: baseline;
  gap: 12px;
  font-family: var(--mono);
  font-size: 10px;
  letter-spacing: 1px;
  color: var(--faint);
}
.pct {
  margin-left: auto;
  color: rgb(var(--lime-rgb) / 0.5);
}
/* 下一项（DESIGN §12 时钟脚的紧凑版）：离时钟不超过一条细线，不抢「现在几点」的主位。 */
.next {
  margin-top: 14px;
  padding-top: 11px;
  border-top: 1px solid var(--line);
  min-width: 0;
}
.next-label {
  font-family: var(--mono);
  font-size: 8.5px;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--faint);
}
.next-title {
  margin-top: 4px;
  display: flex;
  align-items: baseline;
  gap: 8px;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
}
.next-go {
  appearance: none;
  border: 0;
  padding: 0;
  background: none;
  color: var(--text);
  font: inherit;
  font-size: 14.5px;
  font-weight: 600;
  cursor: pointer;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  min-width: 0;
  flex: 0 1 auto;
}
.next-go:hover {
  color: var(--accent-fg);
}
.side {
  font-size: 10.5px;
  font-weight: 400;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
  min-width: 0;
}
.next-bar {
  height: 3px;
  border-radius: 3px;
  background: rgb(var(--tint-rgb) / 0.065);
  margin-top: 9px;
  overflow: hidden;
  max-width: 330px;
}
.next-bar i {
  display: block;
  height: 100%;
  border-radius: 3px;
  background: linear-gradient(90deg, var(--lime), rgb(var(--lime-rgb) / 0.25));
  transition: width 0.4s linear;
}
.card.warm .next-bar i {
  background: linear-gradient(90deg, var(--amber), rgb(var(--amber-rgb) / 0.25));
}
.next-meta {
  display: flex;
  align-items: baseline;
  gap: 5px;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
  margin-top: 5px;
  min-width: 0;
  white-space: nowrap;
}
.sep {
  color: var(--faint);
}
.next-st,
.next-prep {
  font-family: var(--mono);
  font-size: 9px;
  letter-spacing: 0;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}
.next-st.warm {
  color: var(--amber-fg);
}
.next-st.cool {
  color: var(--ok-fg);
}
.next-st.bad {
  color: var(--red-fg);
}
.next-prep {
  appearance: none;
  background: rgb(var(--ok-fg) / 0.08);
  border: 1px solid transparent;
  border-radius: 5px;
  padding: 1px 5px;
  color: var(--ok-fg);
  cursor: pointer;
}
.next-prep.cool {
  color: var(--ok-fg);
}
.next-prep.bad {
  color: var(--red-fg);
  background: rgb(var(--red-rgb) / 0.08);
}
.next-prep:hover {
  border-color: currentColor;
}
</style>
