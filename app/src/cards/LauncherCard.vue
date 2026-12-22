<script setup lang="ts">
// 速达：首屏那一格「发射台」。
//
// 三件事：列出最常用的几个（按 launch_count 排）、点一下打开、没有数据时
// 直接给一个「扫描」入口而不是空框——新装用户的第一屏必须能自己长出来。
//
// 图标走 lib/appIcons：Rust 侧用 IShellItemImageFactory 抠 64×64 PNG 并缓存，
// 拿不到时退回首字母色块——色块是兜底，不是设计。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { ensureIcons, iconOf, iconVersion } from "../lib/appIcons";
import { displayName } from "../lib/appDisplay";
import { appsAsk, bumpApps } from "../lib/bus";
import { invoke, type AppItem, type AppLaunch } from "../lib/ipc";

const emit = defineEmits<{ (e: "open-all"): void }>();

const apps = ref<AppItem[]>([]);
const loaded = ref(false);
const busy = ref(false);
const scanning = ref(false);
const flash = ref("");
let flashTimer = 0;

function say(msg: string) {
  flash.value = msg;
  clearTimeout(flashTimer);
  flashTimer = window.setTimeout(() => (flash.value = ""), 2400);
}

async function load() {
  try {
    apps.value = await invoke<AppItem[]>("app_list", { limit: 16 });
    ensureIcons(apps.value.map((a) => a.id));
  } catch (e) {
    say(String(e));
  } finally {
    loaded.value = true;
  }
}
onMounted(load);
// v0.97：速达里改名 / 置顶 / 隐藏 / 增删后，常驻的首屏速达卡要立刻重拉。
watch(appsAsk, () => void load());

async function scan() {
  if (scanning.value) return;
  scanning.value = true;
  try {
    const [found, added] = await invoke<[number, number]>("app_scan");
    await load();
    say(found === 0 ? "开始菜单里没找到快捷方式" : `找到 ${found} 个 · 新增 ${added}`);
  } catch (e) {
    say(`扫描失败：${e}`);
  } finally {
    scanning.value = false;
  }
}

async function press(a: AppItem) {
  if (busy.value) return;
  busy.value = true;
  try {
    const res = await invoke<AppLaunch>("app_launch", { id: a.id });
    if (res && res.switched) {
      // v0.60：已经在运行 → 已切到前台，不新开实例、不计启动次数。
      say("已切到 " + displayName(a) + (res.window_title ? "「" + res.window_title + "」" : ""));
      return;
    }
    say(`已打开 ${displayName(a)}`);
    // 本地先把计数加上，不必为了排序回一次数据库；load() 会在下次进入时校准。
    a.launch_count += 1;
    a.last_launched_at = Date.now();
    bumpApps();
  } catch (e) {
    say(String(e));
  } finally {
    busy.value = false;
  }
}

// 一格能放几个，取决于这张卡此刻多大：布局里它可能被拖成 3 列也可能 6 列，
// 写死 4×3 就会在窄卡上溢出、在高卡上留一大片空。用 ResizeObserver 量出来再算。
const boxEl = ref<HTMLElement | null>(null);
const cols = ref(4);
const rows = ref(3);
let ro: ResizeObserver | null = null;

// 注意这里用 watch(boxEl) 而不是 onMounted：网格是 v-else 分支，
// 首次挂载时 apps 还没读到，元素根本不存在，onMounted 里拿到的是 null。
watch(boxEl, (el) => {
  ro?.disconnect();
  if (!el || typeof ResizeObserver === "undefined") return;
  ro = new ResizeObserver(([entry]) => {
    const { width, height } = entry.contentRect;
    // 一格 68px 宽、66px 高：再小图标就挤成一团，再大就浪费。
    cols.value = Math.max(2, Math.min(8, Math.floor(width / 68)));
    rows.value = Math.max(1, Math.min(6, Math.floor(height / 66)));
  });
  ro.observe(el);
});
onUnmounted(() => ro?.disconnect());

/** 放得下几个就放几个——不为了凑数把第三行压扁。 */
const capacity = computed(() => cols.value * rows.value);

const top = computed(() => {
  // 读一下 iconVersion：图标是异步到的，靠它触发重算。不读就是死数据。
  void iconVersion.value;
  return apps.value.slice(0, capacity.value).map((a) => ({ ...a, icon: iconOf(a.id) }));
});

/** 名字 → 稳定的色相。同一个应用每次都是同一个颜色。 */
function hue(name: string) {
  let h = 0;
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) % 360;
  return h;
}
function initial(name: string) {
  const t = name.trim();
  // 英文取首字母（VS Code → V），中文取第一个字（微信 → 微）。
  return /^[a-zA-Z]/.test(t) ? t[0].toUpperCase() : t.slice(0, 1);
}
</script>

<template>
  <article class="card">
    <header>
      <h3>速达</h3>
      <span class="count">{{ apps.length }}</span>
      <button class="more" @click="emit('open-all')">全部应用 →</button>
    </header>

    <div v-if="!loaded" class="grid" />

    <div v-else-if="!apps.length" class="empty">
      <p>还没有应用。扫描开始菜单，之后的用法就是点一下就开。</p>
      <button class="scan" :disabled="scanning" @click="scan">
        {{ scanning ? "扫描中…" : "扫描开始菜单" }}
      </button>
    </div>

    <div v-else ref="boxEl" class="grid" :style="{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }">
      <button v-for="a in top" :key="a.id" class="app" :data-app="a.id" :title="a.target" @click="press(a)">
        <img v-if="a.icon" class="ico img" :src="a.icon" alt="" draggable="false" />
        <span v-else class="ico" :style="{ '--h': hue(a.name) }">{{ initial(displayName(a)) }}</span>
        <span class="nm">{{ displayName(a) }}</span>
      </button>
    </div>

    <p v-if="flash" class="flash">{{ flash }}</p>
    <p v-else class="foot">点一下打开 · 已在运行则切到前台</p>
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
  padding-bottom: 10px;
}
h3 {
  margin: 0;
  font-size: 11.5px;
  font-weight: 500;
  color: var(--muted);
  letter-spacing: 0.5px;
}
.count {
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

.grid {
  flex: 1;
  min-height: 0;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 2px 4px;
  align-content: start;
}
.app {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 7px 2px 5px;
  border-radius: 11px;
  min-width: 0;
  transition: background 160ms, transform 160ms;
}
.app:hover {
  background: rgb(var(--tint-rgb) / 0.04);
  transform: translateY(-2px);
}
.ico {
  width: 38px;
  height: 38px;
  border-radius: 11px;
  display: grid;
  place-items: center;
  flex: none;
  font-family: var(--display);
  font-size: 15px;
  font-weight: 500;
  color: hsl(var(--h) 55% 82%);
  background: linear-gradient(150deg, hsl(var(--h) 45% 22%), hsl(var(--h) 40% 13%));
  border: 1px solid hsl(var(--h) 40% 30% / 0.55);
  box-shadow:  var(--shadow-card), inset 0 1px 0 rgb(var(--tint-rgb) / 0.09);
}
.ico.img {
  background: none;
  border: none;
  box-shadow: none;
  object-fit: contain;
  padding: 3px;
  image-rendering: -webkit-optimize-contrast;
}
.nm {
  font-size: 9.5px;
  color: var(--muted);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 10px;
}
.empty p {
  margin: 0;
  font-size: 10.5px;
  line-height: 1.7;
  color: var(--faint);
  max-width: 30ch;
}
.scan {
  align-self: flex-start;
  height: 26px;
  padding: 0 12px;
  border-radius: 8px;
  font-size: 11px;
  color: var(--ink);
  background: var(--lime);
  font-weight: 600;
}
.scan:disabled {
  opacity: 0.55;
}
.foot {
  flex: none;
  margin: auto 0 0;
  padding-top: 8px;
  font-family: var(--mono);
  font-size: 8.5px;
  color: var(--faint);
  opacity: 0.55;
}
.flash {
  flex: none;
  margin: 8px 0 0;
  font-family: var(--mono);
  font-size: 9px;
  color: var(--accent-fg);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
