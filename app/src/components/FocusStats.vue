<script setup lang="ts">
// 专注统计面板（v0.43）。不挂 App.vue：由 FocusCard 内部 v-if 渲染，点遮罩 / × / Esc 关。
//
// 三个数字格（今日 / 连续 / 近 7 天）加一张近 14 天柱状图。数据全部来自 lib/focus.ts 的
// 响应式 history（settings.focus.history，按天累计、保留 90 天）；聚合规则在 lib/focusStats.ts。
// 不写死任何颜色：深色 / 亮色两套皮肤只靠 tokens.css 的变量切换。
import { computed, onMounted, onUnmounted } from "vue";
import { breaks, history, loadFocus, todayBreaks } from "../lib/focus";
import { HISTORY_KEY, recentDays, streakOf, totalsOf, type History } from "../lib/focusStats";
import { breakTotals, BREAKS_KEY } from "../lib/focusBreaks";

const emit = defineEmits<{ close: [] }>();

const hist = computed<History>(() => history.value ?? {});
const now = new Date();
// 页脚小字：数据来源，顺带让 HISTORY_KEY 是运行时真正用到的常量。
const historyHin = "数据来自本机 settings · " + HISTORY_KEY;

onMounted(() => {
  void loadFocus();
  window.addEventListener("keydown", onKey, true);
});
onUnmounted(() => window.removeEventListener("keydown", onKey, true));

function onKey(e: KeyboardEvent) {
  if (e.key !== "Escape") return;
  // 只关自己这一层：别的面板在 window 冒泡阶段监听 Escape，不拦的话会一起关。
  e.preventDefault();
  e.stopPropagation();
  emit("close");
}

const todayStat = computed(() => hist.value[recentDays(hist.value, 1, now)[0].key] ?? { rounds: 0, minutes: 0 });
const streak = computed(() => streakOf(hist.value, now));
const week = computed(() => totalsOf(hist.value, 7, now));
const days = computed(() => recentDays(hist.value, 14, now));
/** 柱高的基准：近 14 天里最忙那天；全是 0 时用 1 避免除零。 */
const peak = computed(() => Math.max(1, ...days.value.map((d) => d.minutes)));
const isEmpty = computed(() => days.value.every((d) => d.rounds === 0 && d.minutes === 0));
const nonzero = computed(() => days.value.filter((d) => d.rounds > 0).length);
// v0.89：打断 / 放弃（settings.focus.breaks）。今日从响应式 todayBreaks 读，跨零点会跟着翻篇。
const weekBreaks = computed(() => breakTotals(breaks.value ?? {}, 7, now));
const breaksHint = "记账在 settings · " + BREAKS_KEY;

function hgt(minutes: number): string {
  if (minutes <= 0) return "0%";
  return Math.max(6, Math.round((minutes / peak.value) * 100)) + "%";
}
function span(minutes: number): string {
  if (minutes < 60) return minutes + " 分钟";
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? h + " 小时 " + m + " 分" : h + " 小时";
}
function tip(key: string): string {
  const d = hist.value[key];
  if (!d || (d.rounds <= 0 && d.minutes <= 0)) return key + " · 没有记录";
  return key + " · " + d.rounds + " 轮 · " + d.minutes + " 分钟";
}
</script>

<template>
  <div class="fs-scrim" role="dialog" aria-modal="true" aria-label="专注统计" @click.self="emit('close')">
    <section class="fs-panel" @click.stop>
      <header class="fs-h">
        <div>
          <h2>专注统计</h2>
          <p>每一轮 25 分钟 · 只记录坐满的轮次 · 保留最近 90 天</p>
        </div>
        <button class="fs-x" title="关闭 · Esc" aria-label="关闭" @click="emit('close')">×</button>
      </header>

      <div class="fs-nums">
        <div class="fs-num">
          <span class="k">今日</span>
          <b v-if="todayStat.rounds || todayStat.minutes">{{ todayStat.rounds }}<i>轮</i> · {{ todayStat.minutes }}<i>分钟</i></b>
          <b v-else class="zero">还没开始</b>
          <small>{{ todayStat.rounds || todayStat.minutes ? "今天的专注额度已经落袋" : "开始一轮，数字才会动" }}</small>
        </div>
        <div class="fs-num">
          <span class="k">连续</span>
          <b v-if="streak">{{ streak }}<i>天</i></b>
          <b v-else class="zero">0<i>天</i></b>
          <small>{{ streak ? (todayStat.rounds ? "今天也守住了" : "今天还没记录，先算到昨天") : "今天或昨天有记录，连续才开始" }}</small>
        </div>
        <div class="fs-num">
          <span class="k">近 7 天</span>
          <b v-if="week.rounds || week.minutes">{{ week.rounds }}<i>轮</i> · {{ span(week.minutes) }}</b>
          <b v-else class="zero">0<i>轮</i></b>
          <small>{{ week.activeDays ? "其中 " + week.activeDays + " 天有专注" : "这 7 天还没有记录" }}</small>
        </div>
      </div>

      <div class="fs-chart">
        <div class="fs-chart-h">
          <span class="t">近 14 天</span>
          <span class="s">{{ isEmpty ? "还没有柱子" : nonzero + " 天有专注 · 最高 " + peak + " 分钟" }}</span>
        </div>
        <div class="fs-bars" :class="{ empty: isEmpty }">
          <div v-for="d in days" :key="d.key" class="fs-col" :class="{ today: d.isToday }" :title="tip(d.key)">
            <span class="fs-mins">{{ d.minutes || "" }}</span>
            <div class="fs-bar-track">
              <div class="fs-bar" :class="{ on: d.minutes > 0 }" :style="{ height: hgt(d.minutes) }" />
            </div>
            <span class="fs-day">{{ d.day }}</span>
            <span class="fs-wk">{{ d.weekday }}</span>
          </div>
        </div>
        <p v-if="isEmpty" class="fs-empty">还没有专注记录。完成一轮 25 分钟，这里就会长出第一根柱子。</p>
      </div>

      <div class="fs-breaks" data-fs-breaks :data-today-count="todayBreaks.count" :data-today-abandoned="todayBreaks.abandoned">
        <div class="fs-breaks-h">
          <span class="t">打断与放弃</span>
          <span class="s">暂停一次记 1 次打断 · 同一轮里继续后又暂停不重复记 · 放弃记 1 轮、不算完成</span>
        </div>
        <div class="fs-breaks-row">
          <div class="fb">
            <span class="k">今天</span>
            <b v-if="todayBreaks.count || todayBreaks.abandoned"><span class="c">{{ todayBreaks.count }}</span><i>次打断</i> · <span class="a">{{ todayBreaks.abandoned }}</span><i>轮放弃</i></b>
            <b v-else class="zero">还没被打断过</b>
          </div>
          <div class="fb">
            <span class="k">近 7 天</span>
            <b v-if="weekBreaks.count || weekBreaks.abandoned"><span class="c">{{ weekBreaks.count }}</span><i>次打断</i> · <span class="a">{{ weekBreaks.abandoned }}</span><i>轮放弃</i></b>
            <b v-else class="zero">这 7 天没被打断过</b>
            <small v-if="weekBreaks.days">{{ weekBreaks.days }} 天有记录 · 完成 {{ week.rounds }} 轮</small>
          </div>
        </div>
      </div>

      <footer class="fs-f">
        <span :title="breaksHint">{{ historyHin }}</span>
        <button class="fs-ok" autofocus @click="emit('close')">知道了</button>
      </footer>
    </section>
  </div>
</template>

<style scoped>
.fs-scrim {
  position: fixed;
  inset: 0;
  z-index: 74;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px;
  background: var(--scrim);
  backdrop-filter: blur(4px);
}
.fs-panel {
  width: 560px;
  max-width: 94vw;
  max-height: 90vh;
  overflow: auto;
  padding: 22px 24px 16px;
  border: 1px solid var(--line-2);
  border-radius: 18px;
  background: var(--surface-solid);
  box-shadow: 0 24px 70px var(--shadow-float);
  color: var(--text);
  cursor: default;
}
.fs-h {
  display: flex;
  align-items: flex-start;
  gap: 12px;
}
.fs-h h2 {
  margin: 0;
  font-family: var(--display);
  font-size: 20px;
  font-weight: 400;
  letter-spacing: 0.2px;
}
.fs-h p {
  margin: 5px 0 0;
  font-size: 11px;
  color: var(--faint);
}
.fs-x {
  margin-left: auto;
  flex: none;
  width: 28px;
  height: 28px;
  border: 1px solid var(--line);
  border-radius: 8px;
  color: var(--muted);
  font-size: 16px;
  line-height: 1;
}
.fs-x:hover {
  color: var(--text);
  border-color: var(--line-2);
  background: var(--panel-2);
}
.fs-nums {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
  margin-top: 18px;
}
.fs-num {
  display: flex;
  flex-direction: column;
  gap: 7px;
  padding: 13px 14px 12px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--well);
  min-width: 0;
}
.fs-num .k {
  font-family: var(--mono);
  font-size: 9px;
  letter-spacing: 0.08em;
  color: var(--muted);
}
.fs-num b {
  font-family: var(--display);
  /* 第三格写「3 轮 · 1 小时 15 分」在 150px 宽的格子里，24px 会把后半截截掉；用 clamp 跟随格子宽度，窄屏自动缩。 */
  font-size: clamp(15px, 1.42vw, 21px);
  font-weight: 300;
  line-height: 1.05;
  color: var(--accent-fg);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}
.fs-num b.zero {
  color: var(--faint);
  font-weight: 300;
}
.fs-num b i {
  font-family: var(--mono);
  font-style: normal;
  font-size: 9.5px;
  color: var(--muted);
  font-weight: 400;
  margin: 0 0 0 1px;
  letter-spacing: 0;
}
.fs-num small {
  font-size: 9.5px;
  line-height: 1.45;
  color: var(--faint);
}
.fs-chart {
  margin-top: 18px;
  padding: 14px 14px 12px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: var(--well);
}
.fs-chart-h {
  display: flex;
  align-items: baseline;
  gap: 10px;
}
.fs-chart-h .t {
  font-size: 11.5px;
  color: var(--text);
  font-weight: 500;
}
.fs-chart-h .s {
  font-family: var(--mono);
  font-size: 9px;
  color: var(--faint);
}
.fs-bars {
  display: grid;
  grid-template-columns: repeat(14, minmax(0, 1fr));
  gap: 6px;
  margin-top: 12px;
  padding-bottom: 2px;
  border-bottom: 1px solid var(--line);
}
.fs-col {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  min-width: 0;
}
.fs-mins {
  height: 12px;
  font-family: var(--mono);
  font-size: 8px;
  line-height: 12px;
  color: var(--faint);
  font-variant-numeric: tabular-nums;
}
.fs-col.today .fs-mins {
  color: var(--accent-fg);
}
.fs-bar-track {
  width: 100%;
  height: 132px;
  display: flex;
  align-items: flex-end;
  justify-content: center;
  border-bottom: 1px solid var(--line);
}
.fs-bar {
  width: min(18px, 100%);
  border-radius: 4px 4px 2px 2px;
  background: rgb(var(--lime-rgb) / 0.38);
  transition: height 0.25s ease;
}
.fs-bar.on {
  min-height: 4px;
}
.fs-col.today .fs-bar {
  background: var(--accent-line);
  box-shadow: 0 0 14px rgb(var(--lime-rgb) / 0.28);
}
.fs-bars.empty .fs-bar {
  height: 0 !important;
}
.fs-day {
  font-family: var(--mono);
  font-size: 9px;
  line-height: 1;
  color: var(--muted);
  font-variant-numeric: tabular-nums;
}
.fs-wk {
  font-family: var(--mono);
  font-size: 8px;
  line-height: 1;
  color: var(--faint);
}
.fs-col.today .fs-day,
.fs-col.today .fs-wk {
  color: var(--accent-fg);
}
.fs-empty {
  margin: 12px 0 0;
  font-size: 11px;
  line-height: 1.6;
  color: var(--faint);
}
.fs-breaks {
  margin-top: 14px;
  padding: 11px 13px 12px;
  border: 1px solid var(--line);
  border-radius: 12px;
  background: rgb(var(--tint-rgb) / 0.02);
}
.fs-breaks-h {
  display: flex;
  align-items: baseline;
  gap: 10px;
  margin-bottom: 9px;
}
.fs-breaks-h .t {
  flex: none;
  font-size: 10.5px;
  color: var(--muted);
  letter-spacing: 0.02em;
}
.fs-breaks-h .s {
  min-width: 0;
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
  letter-spacing: 0.02em;
}
.fs-breaks-row {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
}
.fb {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding: 8px 10px;
  border-radius: 9px;
  background: var(--well);
  min-width: 0;
}
.fb .k {
  font-family: var(--mono);
  font-size: 8px;
  letter-spacing: 0.1em;
  color: var(--faint);
}
.fb b {
  font-family: var(--display);
  font-size: 14px;
  font-weight: 400;
  color: var(--text);
  white-space: nowrap;
}
.fb b.zero {
  font-size: 11px;
  color: var(--muted);
}
.fb b i {
  font-family: var(--mono);
  font-style: normal;
  font-size: 8.5px;
  color: var(--faint);
  margin: 0 2px 0 3px;
}
.fb b .c {
  color: var(--amber-fg);
}
.fb b .a {
  color: var(--red-fg);
}
.fb small {
  font-family: var(--mono);
  font-size: 8px;
  color: var(--faint);
}
.fs-f {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-top: 14px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
}
.fs-ok {
  margin-left: auto;
  height: 28px;
  padding: 0 14px;
  border-radius: 8px;
  background: var(--lime);
  color: var(--ink);
  font-size: 11px;
  font-weight: 600;
}
.fs-ok:hover {
  filter: brightness(1.06);
}
</style>
