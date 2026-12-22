<script setup lang="ts">
// 模型状态胶囊（DESIGN §19.7 / PRODUCT §18.4 :467）。
//
// 位置约定：全局只此一处，在标题栏时钟右侧。它是「提醒」，不是「设置」——
// 点它才进设置 · Agent，不该反过来。
//
// v0.77 起只有一个说法：
//  · 没配、配了没测通、上次 401   → 琥珀 dot「未连接」
//  · 测通了                         → 安静地写模型名（降成 faint，不再是警告色）
// 为什么不再分「缺 Key / 未接模型 / 没连上 / 没测过」：
// 提示是给第一次来的人看的，要的是「模型未连接」这一个事实；到底缺哪样
// 在点开后的设置页里写得更清楚。title 里保留具体下一步，鼠标悬停可见。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { invoke, type ModelCfgState } from "../lib/ipc";
import { modelAsk } from "../lib/bus";
import { t } from "../lib/i18n";

const cfg = ref<ModelCfgState | null>(null);
const emit = defineEmits<{ open: [] }>();

type Tone = "off" | "bad" | "ok" | "unknown";
const tone = computed<Tone>(() => {
  const c = cfg.value;
  if (!c) return "unknown";
  if (!c.model || !c.base_url || !c.has_key) return "off";
  if (c.last_ok === true) return "ok";
  if (c.last_ok === false) return "bad";
  return "off";
});

/** 连上了显示模型名（DESIGN §19.7）；没连上一律「未连接」。 */
const label = computed(() => {
  const c = cfg.value;
  if (!c) return "";
  if (tone.value === "ok") return c.model;
  return t("mp.offline");
});

const tip = computed(() => {
  const c = cfg.value;
  if (!c) return "";
  if (!c.has_key) return t("mp.tip.nokey");
  if (!c.model || !c.base_url) return t("mp.tip.nocfg");
  if (c.last_ok === true) return t("mp.tip.ok", { ms: c.last_ms ?? 0 });
  if (c.last_ok === false) return t("mp.tip.bad");
  return t("mp.tip.notest");
});

let timer = 0;
async function load() {
  try {
    cfg.value = await invoke<ModelCfgState>("model_get");
  } catch {
    cfg.value = null;
  }
}
onMounted(() => {
  void load();
  // 一分钟一次：这只是一个提示，不需要秒级同步；keyring 读取有一点成本。
  timer = window.setInterval(load, 60_000);
});
onUnmounted(() => clearInterval(timer));
// 设置页里改了模型或点了测试，不用等那 60 秒的轮询。
watch(modelAsk, () => void load());
</script>

<template>
  <button
    v-if="tone !== 'unknown'"
    class="pill"
    :class="tone"
    :title="tip"
    data-model-pill
    @click.stop="emit('open')"
  >
    <span class="d" />
    <span class="t">{{ label }}</span>
  </button>
</template>

<style scoped>
.pill {
  display: flex;
  align-items: center;
  gap: 4px;
  height: 22px;
  padding: 1px 7px;
  border-radius: 5px;
  border: 1px solid rgb(var(--amber-rgb) / 0.26);
  background: rgb(var(--amber-rgb) / 0.07);
  font-family: var(--mono);
  transition: background 140ms, border-color 140ms, color 140ms;
}
.pill:hover {
  background: rgb(var(--amber-rgb) / 0.13);
  border-color: rgb(var(--amber-rgb) / 0.42);
}
.d {
  width: 4px;
  height: 4px;
  border-radius: 50%;
  background: var(--amber);
  box-shadow: 0 0 0.8px var(--amber);
}
/* 没连上时点一下更急：dot 呼吸，但 2.2s 一次——不是警报灯。 */
.pill.bad .d {
  animation: breathe 2.2s ease-in-out infinite;
}
@keyframes breathe {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.35; }
}
.t {
  font-size: 7.5px;
  letter-spacing: 0.02em;
  color: var(--amber-fg);
  max-width: 120px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* 连上之后降成 faint：只留一个安静的模型名，不抢时钟与待办的注意力。 */
.pill.ok {
  border-color: rgb(var(--lime-rgb) / 0.16);
  background: transparent;
}
.pill.ok:hover {
  background: rgb(var(--lime-rgb) / 0.05);
  border-color: rgb(var(--lime-rgb) / 0.28);
}
.pill.ok .d {
  background: var(--lime);
  box-shadow: none;
  opacity: 0.75;
}
.pill.ok .t {
  color: var(--faint);
}
</style>
