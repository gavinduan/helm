<script setup lang="ts">
// 还没接线"的卡片。写清它将会是什么，好过放一个空白占位框——
// M1 的验收也包括「一眼知道还剩什么没做」。
defineProps<{ name: string; id: string }>();

// 九张卡里现在只剩这一个空壳；等它上线，这个组件就可以删了。
const PLAN: Record<string, string> = {};
</script>

<template>
  <article class="card">
    <header>
      <h3>{{ name }}</h3>
      <span class="tag">{{ id }}</span>
    </header>
    <p class="plan">{{ PLAN[id] ?? "待接入" }}</p>
    <div class="lines">
      <i /><i /><i />
    </div>
    <span class="ghost">{{ name }}</span>
  </article>
</template>

<style scoped>
.card {
  height: 100%;
  display: flex;
  flex-direction: column;
  padding: 14px 16px;
  border: 1px dashed var(--line-2);
  border-radius: 18px;
  background: rgb(var(--tint-rgb) / 0.015);
  min-height: 0;
  position: relative;
  overflow: hidden;
}
header {
  display: flex;
  align-items: center;
  gap: 8px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
}
.tag {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
}
.plan {
  margin: 6px 0 0;
  font-size: 10.5px;
  color: var(--faint);
}
.lines {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.lines i {
  height: 4px;
  border-radius: 2px;
  background: rgb(var(--tint-rgb) / 0.045);
}
.lines i:nth-child(1) {
  width: 78%;
}
.lines i:nth-child(2) {
  width: 54%;
}
.lines i:nth-child(3) {
  width: 66%;
}
/* 还没接线的卡片会被拉得比较高，空着像坏了。
   放大到只剩轮廓的名字，让它读作"预留"而不是"渲染失败"。 */
.ghost {
  position: absolute;
  right: 14px;
  bottom: 6px;
  font-family: var(--display);
  font-size: clamp(28px, 3.4vw, 46px);
  font-weight: 200;
  letter-spacing: 1px;
  color: rgb(var(--tint-rgb) / 0.026);
  pointer-events: none;
  user-select: none;
  white-space: nowrap;
}
</style>
