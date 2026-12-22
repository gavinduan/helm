<script setup lang="ts">
// 本周日历：首屏那一格「这周还剩什么」。
//
// 用时间轴而不是列表：这一格高 400px，如果事件全堆在顶上，
// 下面就是一大片空白；按时间摆开之后，空白本身也读得懂——
// 哪天下午是空的，一眼就能看见。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "../lib/ipc";
import { openDay } from "../lib/bus";

interface Ev {
  id: number;
  title: string;
  start_at: number;
  end_at: number;
  all_day: boolean;
  category: string;
}

const emit = defineEmits<{ (e: "open-all"): void }>();

const events = ref<Ev[]>([]);
const loaded = ref(false);

const DAY = 86400000;
/** 时间轴范围：07:00–24:00。凌晨的事不占地方——真要看，日历视图里有全周 24 小时。 */
const H0 = 7;
const H1 = 24;
const DOW = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
// 分类色在卡片里只做事件条的左边框（2px 细线）→ 用细线档 token，亮色下才看得见。
const CAT: Record<string, string> = { work: "var(--accent-line)", personal: "var(--violet-fg)", reminder: "var(--red-fg)" };

function startOfDay(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

/** 本周一 00:00。周一为一周之首（与 Rust 侧 week_range 一致）。 */
function mondayOf(ts: number): number {
  const d = new Date(startOfDay(ts));
  return d.getTime() - ((d.getDay() + 6) % 7) * DAY;
}

function hhmm(ts: number): string {
  const d = new Date(ts);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

const todayStart = ref(startOfDay(Date.now()));
const weekStart = computed(() => mondayOf(todayStart.value));

const days = computed(() => {
  const base = weekStart.value;
  return DOW.map((label, i) => {
    const start = base + i * DAY;
    const mine = events.value.filter((e) => e.start_at < start + DAY && e.end_at > start);
    const allDay = mine.filter((e) => e.all_day);
    const timed = mine.filter((e) => !e.all_day).sort((a, b) => a.start_at - b.start_at);
    // 重叠的事件并排放：先按开始时间扫一遍，能复用上一组的列就复用。
    const lanes: number[] = [];
    const blocks = timed.map((e) => {
      const s = Math.max(e.start_at, start);
      const t = Math.min(e.end_at, start + DAY);
      let lane = lanes.findIndex((end) => end <= s);
      if (lane < 0) {
        lane = lanes.length;
        lanes.push(t);
      } else {
        lanes[lane] = t;
      }
      const raw = (s - start) / 3600000;
      const top = Math.max(0, ((raw - H0) / (H1 - H0)) * 100);
      const h = Math.max(2.2, ((t - s) / 3600000 / (H1 - H0)) * 100);
      return { ev: e, top, h: Math.min(h, 100 - top), lane };
    });
    return { label, date: new Date(start).getDate(), start, isToday: start === todayStart.value, allDay, blocks, lanes: Math.max(1, lanes.length) };
  });
});

/** 每三小时一条线：太密会盖过事件，太疏又没有「时间感」。 */
const hourLines = computed(() => {
  const out: { top: number; label: string }[] = [];
  for (let h = H0; h <= H1; h += 3) {
    out.push({ top: ((h - H0) / (H1 - H0)) * 100, label: h === 24 ? "" : String(h).padStart(2, "0") });
  }
  return out;
});

const nowPos = computed(() => {
  const now = new Date();
  const h = now.getHours() + now.getMinutes() / 60;
  if (h < H0 || h > H1) return -1;
  return ((h - H0) / (H1 - H0)) * 100;
});

const rangeLabel = computed(() => {
  const a = new Date(weekStart.value);
  const b = new Date(weekStart.value + 6 * DAY);
  if (a.getMonth() === b.getMonth()) return a.getMonth() + 1 + "月 " + a.getDate() + "–" + b.getDate() + "日";
  return a.getMonth() + 1 + "月" + a.getDate() + "日–" + (b.getMonth() + 1) + "月" + b.getDate() + "日";
});

const todayCount = computed(
  () => events.value.filter((e) => e.start_at < todayStart.value + DAY && e.end_at > todayStart.value).length,
);

const summary = computed(() => {
  if (!loaded.value) return "读取中…";
  const n = events.value.length;
  if (!n) return "这周还没有安排";
  return todayCount.value ? "今天 " + todayCount.value + " 项 · 本周 " + n + " 项" : "本周 " + n + " 项";
});

async function load() {
  try {
    todayStart.value = startOfDay(Date.now());
    events.value = await invoke<Ev[]>("event_week", { base: todayStart.value });
  } catch {
    // 读不到就当这周没安排：首屏不该因为一格内容报错而变红。
  } finally {
    loaded.value = true;
  }
}
onMounted(load);

// 跨天要重新对齐「本周」「今天」，否则放着不动一整夜，卡片还停在上一周。
const timer = window.setInterval(() => {
  if (startOfDay(Date.now()) !== todayStart.value) void load();
}, 60000);
onUnmounted(() => clearInterval(timer));

function go(day: number) {
  openDay(day);
  emit("open-all");
}
</script>
<template>
  <article class="card">
    <header>
      <h3>本周</h3>
      <span class="range">{{ rangeLabel }}</span>
      <button class="more" @click="emit('open-all')">日历 →</button>
    </header>

    <div class="week">
      <div class="rail">
        <span v-for="h in hourLines" :key="h.label + h.top" class="rl" :style="{ top: h.top + '%' }">{{ h.label }}</span>
      </div>
      <div class="cols">
        <button
          v-for="d in days"
          :key="d.start"
          class="day"
          :class="{ today: d.isToday }"
          :title="d.label + (d.allDay.length + d.blocks.length ? ' · ' + (d.allDay.length + d.blocks.length) + ' 项' : ' · 空')"
          @click="go(d.start)"
        >
          <span class="dh">
            <span class="dow">{{ d.label }}</span>
            <span class="num">{{ d.date }}</span>
          </span>
          <span v-for="e in d.allDay" :key="e.id" class="ad" :style="{ '--c': CAT[e.category] ?? 'var(--faint)' }">{{ e.title }}</span>
          <span class="tl">
            <i v-for="h in hourLines" :key="h.top" class="ln" :style="{ top: h.top + '%' }" />
            <span
              v-for="b in d.blocks"
              :key="b.ev.id"
              class="ev"
              :style="{
                '--c': CAT[b.ev.category] ?? 'var(--faint)',
                top: b.top + '%',
                height: b.h + '%',
                left: (b.lane / d.lanes) * 100 + '%',
                width: 100 / d.lanes - 1.5 + '%',
              }"
            >
              <b>{{ b.ev.title }}</b>
              <em>{{ hhmm(b.ev.start_at) }}</em>
            </span>
            <span v-if="d.isToday && nowPos >= 0" class="now" :style="{ top: nowPos + '%' }" />
          </span>
        </button>
      </div>
    </div>

    <div class="foot">
      <span>{{ summary }}</span>
      <span class="legend">
        <span><i class="c-work" />工作</span>
        <span><i class="c-personal" />个人</span>
        <span><i class="c-reminder" />提醒</span>
      </span>
    </div>
  </article>
</template>
<style scoped>
.card {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px 12px;
  border: 1px solid var(--line);
  border-radius: 18px;
  background: var(--panel);
  min-height: 0;
  overflow: hidden;
}
header {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 9px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.5px;
}
.range {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.more {
  margin-left: auto;
  font-size: 10px;
  color: var(--faint);
}
.more:hover {
  color: var(--accent-fg);
}

/* 时间轴：左边一列刻度，右边七等分。高度全靠百分比，卡片怎么变都合身。 */
.week {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: 22px minmax(0, 1fr);
  gap: 4px;
}
.rail {
  position: relative;
  margin-top: 34px;
}
.rl {
  position: absolute;
  right: 0;
  font-family: var(--mono);
  font-size: 7px;
  color: rgb(var(--tint-rgb) / 0.2);
  transform: translateY(-3.5px);
  line-height: 1;
}
.cols {
  min-width: 0;
  display: grid;
  grid-template-columns: repeat(7, minmax(0, 1fr));
  gap: 5px;
}
.day {
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 0;
  text-align: left;
  overflow: hidden;
  border-radius: 9px;
}
.dh {
  flex: none;
  display: flex;
  align-items: baseline;
  gap: 5px;
  height: 30px;
  padding: 0 4px;
}
.dow {
  font-family: var(--mono);
  font-size: 7.5px;
  color: var(--faint);
  letter-spacing: 0.04em;
}
.num {
  font-family: var(--display);
  font-size: 15px;
  font-weight: 400;
  line-height: 1;
  letter-spacing: -0.02em;
  color: var(--muted);
}
.day.today .num {
  color: var(--accent-fg);
}
.day.today .dow {
  color: rgb(var(--lime-rgb) / 0.72);
}
.ad {
  flex: none;
  margin: 0 3px 3px;
  padding: 2px 5px;
  border-radius: 3px;
  border-left: 2px solid var(--c, var(--accent-line));
  background: rgb(var(--tint-rgb) / 0.045);
  font-size: 8px;
  line-height: 1.5;
  color: var(--muted);
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.tl {
  position: relative;
  flex: 1;
  min-height: 0;
  border-radius: 8px;
  background: rgb(var(--tint-rgb) / 0.016);
  transition: background 130ms;
}
.day:hover .tl {
  background: rgb(var(--tint-rgb) / 0.045);
}
.day.today .tl {
  background: rgb(var(--lime-rgb) / 0.05);
}
.ln {
  position: absolute;
  left: 0;
  right: 0;
  height: 1px;
  background: rgb(var(--tint-rgb) / 0.028);
  pointer-events: none;
}
.ln:last-of-type {
  background: transparent;
}
.ev {
  position: absolute;
  display: flex;
  flex-direction: column;
  padding: 1px 3px;
  border-radius: 3px;
  border-left: 2px solid var(--c, var(--accent-line));
  background: rgb(var(--tint-rgb) / 0.055);
  overflow: hidden;
}
.ev b {
  font-size: 7.5px;
  font-weight: 400;
  line-height: 1.25;
  color: var(--muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.ev em {
  font-style: normal;
  font-family: var(--mono);
  font-size: 6.5px;
  color: var(--faint);
  line-height: 1.15;
}
.now {
  position: absolute;
  left: 0;
  right: 0;
  height: 1px;
  background: var(--amber);
  pointer-events: none;
}
.now::before {
  content: "";
  position: absolute;
  left: -2px;
  top: -2px;
  width: 5px;
  height: 5px;
  border-radius: 50%;
  background: var(--amber);
}
.foot {
  flex: none;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  margin-top: 8px;
  padding-top: 7px;
  border-top: 1px solid rgb(var(--tint-rgb) / 0.04);
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.legend {
  display: flex;
  gap: 9px;
}
.legend span {
  display: flex;
  align-items: center;
  gap: 3px;
}
.legend i {
  width: 5px;
  height: 5px;
  border-radius: 1px;
}
/* 图例小方块与事件条、日历页分类色同一套「细线档」颜色。 */
.legend i.c-work {
  background: var(--accent-line);
}
.legend i.c-personal {
  background: var(--violet-fg);
}
.legend i.c-reminder {
  background: var(--red-fg);
}
</style>