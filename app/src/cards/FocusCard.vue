<script setup lang="ts">
// 专注卡：25 分钟一轮。
//
// 环形计时用的是和原型一样的几何（r=40，周长 251.33），
// 这样卡片与全屏模式的视觉重量不会突然跳一下。
// 计时状态在 lib/focus.ts，卡片与全屏 overlay 共用同一个倒计时。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { label, meta, pct, running, left, DURATION, justFinished, loadFocus, toggle, enter, canGiveUp, giveUp } from "../lib/focus";
import FocusStats from "../components/FocusStats.vue";

const R = 40;
const C = 2 * Math.PI * R;
/** 统计面板（v0.43）：卡片内部 v-if 渲染的全屏遮罩，不占 App 的层级。 */
const statsOpen = ref(false);

// done 要能自己过期：computed 只依赖 justFinished 的话，
// 「这一轮完成」会一直挂着，直到下一次 state 变化才消失。
const tick = ref(0);
let timer = 0;
onMounted(() => {
  loadFocus();
  timer = window.setInterval(() => (tick.value = Date.now()), 1000);
});
onUnmounted(() => clearInterval(timer));

const offset = () => String(C * (1 - pct.value));
const btn = () => (running.value ? "暂停" : left.value <= 0 ? "再开始一轮" : left.value < DURATION ? "继续" : "开始专注");
// 跑完那一刻只在卡片上留 8 秒，别让它变成一个常驻状态。
const done = computed(() => justFinished.value > 0 && tick.value - justFinished.value < 8000);
</script>

<template>
  <article class="card">
    <header>
      <h3>专注</h3>
      <span v-if="done" class="flash">这一轮完成</span>
      <span class="meta" :title="meta">{{ meta }}</span>
      <span class="acts">
        <button class="full" title="专注统计 · 日 / 周 / 连续天数" @click="statsOpen = true">统计</button>
        <button class="full" title="全屏专注 · F" @click="enter">全屏</button>
      </span>
    </header>

    <div class="body">
      <div class="timer">
        <svg viewBox="0 0 92 92">
          <circle class="track" cx="46" cy="46" :r="R" fill="none" stroke-width="3" />
          <circle
            class="fill"
            cx="46"
            cy="46"
            :r="R"
            fill="none"
            stroke-width="3"
            :stroke-dasharray="C"
            :stroke-dashoffset="offset()"
          />
        </svg>
        <span class="tt">{{ label }}</span>
        <span class="tl">FOCUS</span>
      </div>
      <div class="row">
        <button class="primary" :data-focus="running ? 'pause' : 'start'" @click="toggle">{{ btn() }}</button>
        <button v-if="canGiveUp" class="ghost" data-focus="give-up" title="这一轮不要了 · 记一次放弃，回到 25:00" @click="giveUp">放弃这一轮</button>
      </div>
    </div>
    <FocusStats v-if="statsOpen" @close="statsOpen = false" />
  </article>
</template>

<style scoped>
.card {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px;
  border: 1px solid var(--line);
  border-radius: 18px;
  background: var(--panel);
  min-height: 0;
}
header {
  flex: none;
  display: flex;
  align-items: center;
  gap: 8px;
  padding-bottom: 6px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
}
.meta {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  letter-spacing: 0.4px;
  min-width: 0;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.flash {
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--accent-fg);
  letter-spacing: 0.4px;
}
.acts {
  margin-left: auto;
  flex: none;
  display: flex;
  align-items: center;
  gap: 4px;
}
.full {
  height: 20px;
  padding: 0 7px;
  border: 1px solid var(--line);
  border-radius: 6px;
  font-size: 9px;
  color: var(--faint);
}
.full:hover {
  color: var(--accent-fg);
  border-color: rgb(var(--lime-rgb) / 0.3);
}
.body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
}
.timer {
  position: relative;
  /* 卡片被拉宽/加高时环形要跟着长，否则一张 800×400 的卡中间蹲着 92px 的圈，
     剩下的全是空白。viewBox 是 92，缩放不影响几何。 */
  width: clamp(92px, 46%, 190px);
  aspect-ratio: 1;
  display: grid;
  place-items: center;
}
.timer svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  transform: rotate(-90deg);
}
.track {
  stroke: rgb(var(--tint-rgb) / 0.07);
}
.fill {
  stroke: var(--accent-line);
  stroke-linecap: round;
  transition: stroke-dashoffset 0.3s;
}
.tt {
  font-family: var(--display);
  font-size: clamp(24px, 5.4vh, 44px);
  font-weight: 300;
  letter-spacing: -1px;
  font-variant-numeric: tabular-nums;
}
.tl {
  position: absolute;
  bottom: 17%;
  font-family: var(--mono);
  font-size: 6.5px;
  letter-spacing: 0.14em;
  color: var(--faint);
}
.primary {
  height: 28px;
  padding: 0 14px;
  border-radius: 7px;
  background: var(--lime);
  color: var(--ink);
  font-size: 10px;
  font-weight: 600;
  transition: filter 0.15s, box-shadow 0.15s;
}
.primary:hover {
  filter: brightness(1.06);
  box-shadow: 0 0 18px rgb(var(--lime-rgb) / 0.2);
}
.row {
  display: flex;
  align-items: center;
  gap: 6px;
}
.ghost {
  height: 28px;
  padding: 0 10px;
  border-radius: 7px;
  border: 1px solid var(--line);
  font-size: 10px;
  color: var(--muted);
  transition: color 0.15s, border-color 0.15s;
}
.ghost:hover {
  color: var(--text);
  border-color: var(--line-2);
}
</style>
