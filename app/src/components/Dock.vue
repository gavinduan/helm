<script setup lang="ts">
// 底部 dock：常驻的那一排。
//
// 为什么要它（DESIGN:186「底部 dock 是常驻」）：速达卡在栅格里，可以被拖小、
// 可以被换到别处、可以在编辑态里被隐藏；但这五六个应用是「手比脑子快」、
// 一天点几十次的东西，不该受布局影响。dock 不属于任何一张卡，它就是屏幕边缘。
//
// 数据复用速达那套：app_list 按 launch_count 排，取前 7 个；图标走 lib/appIcons
// 的共享缓存——同一个 64×64 PNG 不会为了 dock 再取一次。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { ensureIcons, iconOf, iconVersion } from "../lib/appIcons";
import { displayName } from "../lib/appDisplay";
import { appsAsk, bumpApps } from "../lib/bus";
import { invoke, type AppItem, type AppLaunch } from "../lib/ipc";
import { t } from "../lib/i18n";

const emit = defineEmits<{ openAll: []; openSettings: [] }>();

const apps = ref<AppItem[]>([]);
const busy = ref(-1);
const toast = ref("");
let toastTimer = 0;

const SLOTS = 7; // 超过 7 个，dock 就从「一排」变成「一行字」。

async function load() {
  try {
    const all = await invoke<AppItem[]>("app_list", { limit: 40 });
    // v0.97：置顶的也算常用——哪怕还没点开过，用户把它钉在停靠栏上就是想要它在。
    const used = all.filter((a) => a.launch_count > 0 || a.pinned);
    apps.value = (used.length ? used : all).slice(0, SLOTS);
    ensureIcons(apps.value.map((a) => a.id));
  } catch {
    // dock 取不到数据就整条不出现，比留一排空框好。
  }
}

function say(msg: string) {
  toast.value = msg;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => (toast.value = ""), 1800);
}

async function press(a: AppItem) {
  if (busy.value >= 0) return;
  busy.value = a.id;
  try {
    const res = await invoke<AppLaunch>("app_launch", { id: a.id });
    if (res && res.switched) {
      // v0.60：已运行 → 已切到前台，不记启动次数。
      say(t("dock.switched", { name: displayName(a) }) + (res.window_title ? "「" + res.window_title + "」" : ""));
      return;
    }
    a.launch_count += 1;
    a.last_launched_at = Date.now();
    bumpApps();
  } catch (e) {
    say(String(e));
  } finally {
    busy.value = -1;
  }
}

const top = computed(() => {
  void iconVersion.value;
  return apps.value.map((a) => ({ ...a, icon: iconOf(a.id) }));
});

onMounted(load);
// v0.97：速达里改名 / 置顶 / 隐藏 / 增删后，常驻的停靠栏要立刻重拉。
watch(appsAsk, () => void load());
// 扫描/启动之后速达卡的计数会变，回到窗口时跟上；不轮询。
onMounted(() => window.addEventListener("focus", load));
onUnmounted(() => window.removeEventListener("focus", load));

function hue(name: string) {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) % 360;
  return h;
}
function initial(name: string) {
  const t = name.trim();
  return /^[a-zA-Z]/.test(t) ? t[0].toUpperCase() : t.slice(0, 1);
}
</script>

<template>
  <nav class="dock" :class="{ busy: busy >= 0 }">
    <button
      v-for="a in top"
      :key="a.id"
      class="da"
      :title="displayName(a)"
      @click="press(a)"
    >
      <img v-if="a.icon" class="ico img" :src="a.icon" alt="" draggable="false" />
      <span v-else class="ico" :style="{ '--h': hue(a.name) }">{{ initial(displayName(a)) }}</span>
      <span class="tip">{{ displayName(a) }}</span>
    </button>

    <span class="sep" />

    <button class="da ghost" :title="t('dock.allApps')" @click="emit('openAll')">
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
        <rect x="2" y="2" width="5" height="5" rx="1.4" />
        <rect x="9" y="2" width="5" height="5" rx="1.4" />
        <rect x="2" y="9" width="5" height="5" rx="1.4" />
        <rect x="9" y="9" width="5" height="5" rx="1.4" />
      </svg>
      <span class="tip">{{ t("dock.allApps") }}</span>
    </button>

    <button class="da ghost" :title="t('dock.settings')" @click="emit('openSettings')">
      <svg viewBox="0 0 16 16" width="15" height="15" aria-hidden="true">
        <path d="M2 4.6h3.2M8.4 4.6H14M2 11.4h5.6M10.8 11.4H14" />
        <circle cx="6.8" cy="4.6" r="1.7" />
        <circle cx="9.2" cy="11.4" r="1.7" />
      </svg>
      <span class="tip">{{ t("dock.settings") }}</span>
    </button>

    <span v-if="toast" class="toast">{{ toast }}</span>
  </nav>
</template>

<style scoped>
.dock {
  position: fixed;
  left: 50%;
  bottom: 13px;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 7px 9px;
  border-radius: 17px;
  background: var(--surface);
  border: 1px solid rgb(var(--tint-rgb) / 0.09);
  backdrop-filter: blur(32px) saturate(140%);
  box-shadow: 0 20px 60px var(--shadow-float), inset 0 1px 0 rgb(var(--tint-rgb) / 0.07);
  z-index: 40;
}
.da {
  position: relative;
  width: 38px;
  height: 38px;
  border-radius: 10px;
  display: grid;
  place-items: center;
  transition: transform 160ms ease, background 160ms;
}
.da:hover {
  transform: translateY(-4px) scale(1.04);
}
.da:active {
  transform: translateY(-1px) scale(0.99);
}
.ico {
  width: 32px;
  height: 32px;
  border-radius: 9px;
  display: grid;
  place-items: center;
  font-family: var(--display);
  font-size: 13px;
  color: hsl(var(--h) 55% 82%);
  background: linear-gradient(150deg, hsl(var(--h) 45% 22%), hsl(var(--h) 40% 13%));
  border: 1px solid hsl(var(--h) 40% 30% / 0.55);
}
.ico.img {
  background: none;
  border: none;
  object-fit: contain;
  padding: 5px;
  image-rendering: -webkit-optimize-contrast;
}
.ghost {
  color: var(--muted);
}
.ghost svg {
  fill: none;
  stroke: currentColor;
  stroke-width: 1.35;
  stroke-linecap: round;
}
.ghost:hover {
  color: var(--accent-fg);
}
.sep {
  width: 1px;
  height: 20px;
  background: var(--line);
  margin: 0 3px;
}
/* 气泡：只在鼠标真的停在上面时出现，不做常驻标签。 */
.tip {
  position: absolute;
  bottom: 44px;
  left: 50%;
  transform: translateX(-50%) translateY(3px);
  font-size: 9.5px;
  color: var(--text);
  background: var(--surface);
  border: 1px solid var(--line);
  padding: 3px 7px;
  border-radius: 5px;
  white-space: nowrap;
  opacity: 0;
  pointer-events: none;
  transition: opacity 120ms, transform 120ms;
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
}
.da:hover .tip {
  opacity: 1;
  transform: translateX(-50%) translateY(0);
}
.toast {
  position: absolute;
  bottom: 52px;
  left: 50%;
  transform: translateX(-50%);
  font-family: var(--mono);
  font-size: 9px;
  color: var(--amber-fg);
  background: var(--surface);
  border: 1px solid var(--line);
  padding: 4px 8px;
  border-radius: 6px;
  white-space: nowrap;
}
</style>
