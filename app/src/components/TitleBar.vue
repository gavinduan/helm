<script setup lang="ts">
// 自绘标题栏（decorations:false）。只有一条规则：
// 拖拽区用 data-tauri-drag-region，按钮区必须挂在它外面/里面都要 stopPropagation，
// 否则点最小化会连带拖窗。
import { computed, onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { inTauri, invoke } from "../lib/ipc";
import { startSnip } from "../lib/snip";
import ModelPill from "./ModelPill.vue";
import { notifyPanel, notifyUnread, toggleNotify, refreshNotify, toggleKeymap } from "../lib/bus";
import { i18n, t } from "../lib/i18n";
// 品牌方块 H：与托盘 / 安装包 / favicon 同一枚图标（v0.38 起用真图标替换发光圆点）。
import brandMark from "../../src-tauri/icons/128x128.png";

// 模型胶囊挂在标题栏里（DESIGN §19.7：全局只此一处，时钟左边）。
// 它自己读 model_get，不从这里接 props——标题栏不该关心模型的细节。
const emit = defineEmits<{ settings: [] }>();

const now = ref(new Date());
let timer = 0;

// 版本号从后端 app_info 读（Cargo.toml 的 CARGO_PKG_VERSION），不在模板里写死。
// 读不到（浏览器 mock 或启动瞬间）就留空，不显示「骨架」这类会过期的字。
const version = ref("");

onMounted(() => {
  void invoke<{ version: string }>("app_info").then((i) => (version.value = i.version)).catch(() => {});
  timer = window.setInterval(() => (now.value = new Date()), 1000);
  // 未读数只在启动时读一次，之后由面板自己维护——铃铛不轮询，
  // 因为通知只有后端写表那一刻才变，而那一下会 ping 到窗口。
  void refreshNotify();
});
onUnmounted(() => clearInterval(timer));

const clock = computed(() =>
  now.value.toLocaleTimeString(i18n.locale, { hour: "2-digit", minute: "2-digit", hour12: false })
);

async function win() {
  if (!inTauri) return null;
  return getCurrentWindow();
}
// v0.82：全屏切换走后端 window_set_fullscreen——它负责全屏边沿的窗口记忆与圆角（screen.rs），
// 切完 emit "win"，App 收到后同步根属性 data-workbench-max。Esc / F11 也归 App 统一裁决。
async function onFullscreen() {
  try {
    await invoke<boolean>("window_set_fullscreen");
  } catch (e) {
    console.error("切换全屏失败", e);
  }
}
async function onMinimize() {
  await (await win())?.minimize();
}
async function onClose() {
  await (await win())?.close();
}

</script>

<template>
  <header class="title" data-tauri-drag-region>
    <div class="brand" data-tauri-drag-region>
      <img class="mark" :src="brandMark" alt="" draggable="false" />
      <span class="name">HELM</span>
      <span v-if="version" class="ver">v{{ version }}</span>
    </div>
    <div class="clock" data-tauri-drag-region>{{ clock }}</div>
    <ModelPill @open="emit('settings')" />
    <button class="kbd" :title="t('tb.snip')" @click.stop="startSnip">
      <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
        <path d="M2 5.2h2.1l1-1.7h5.8l1 1.7H14a.8.8 0 0 1 .8.8v6a.8.8 0 0 1-.8.8H2a.8.8 0 0 1-.8-.8v-6a.8.8 0 0 1 .8-.8Z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round" />
        <circle cx="8" cy="8.8" r="2.3" fill="none" stroke="currentColor" stroke-width="1.2" />
      </svg>
    </button>
    <button class="kbd" :title="t('tb.keymap')" @click.stop="toggleKeymap">
      <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
        <rect x="1.6" y="3.6" width="12.8" height="8.8" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.2" />
        <path d="M4.4 6.4h1M7 6.4h1M9.6 6.4h1M4.4 9.4h6.2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" />
      </svg>
    </button>
    <button class="bell" :title="notifyPanel ? t('tb.bell.hide') : t('tb.bell.show')" @click.stop="toggleNotify">
      <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
        <path d="M8 2a3.6 3.6 0 0 0-3.6 3.6v2.2L3.4 10.4h9.2L11.6 7.8V5.6A3.6 3.6 0 0 0 8 2Z" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round" />
        <path d="M6.5 12.2a1.6 1.6 0 0 0 3 0" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round" />
      </svg>
      <span v-if="notifyUnread" class="badge">{{ notifyUnread > 9 ? "9+" : notifyUnread }}</span>
    </button>
    <div class="win">
      <button :title="t('tb.fullscreen')" @click.stop="onFullscreen">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M2 6V2h4M14 6V2h-4M2 10v4h4M14 10v4h-4" fill="none" stroke="currentColor" stroke-width="1.4" />
        </svg>
      </button>
      <button :title="t('tb.minimize')" @click.stop="onMinimize">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M3 8h10" fill="none" stroke="currentColor" stroke-width="1.4" />
        </svg>
      </button>
      <button class="close" :title="t('tb.close')" @click.stop="onClose">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.4" />
        </svg>
      </button>
    </div>
  </header>
</template>

<style scoped>
.title {
  height: 46px;
  flex: none;
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 0 10px 0 18px;
  border-bottom: 1px solid var(--line);
  background: var(--surface);
  backdrop-filter: blur(14px);
  user-select: none;
}
.brand {
  display: flex;
  align-items: center;
  gap: 8px;
}
/* 真图标：青柠圆角方块 H（DESIGN §7.5 字母 + 品牌色）。 */
.mark {
  width: 20px;
  height: 20px;
  border-radius: 6px;
  display: block;
  flex: none;
  box-shadow: 0 0 18px rgb(var(--lime-rgb) / 0.22);
  user-select: none;
  -webkit-user-drag: none;
}
.name {
  font-family: var(--display);
  font-size: 15px;
  letter-spacing: 3.5px;
  color: var(--text);
  line-height: 1;
}
.ver {
  font-family: var(--mono);
  font-size: 9.5px;
  letter-spacing: 0.8px;
  color: var(--faint);
  line-height: 1;
  align-self: flex-end;
  margin-bottom: 1px;
}
.clock {
  margin-left: auto;
  font-family: var(--mono);
  font-size: 12px;
  letter-spacing: 1.5px;
  color: var(--muted);
}
.kbd,
.bell {
  position: relative;
  width: 30px;
  height: 30px;
  display: grid;
  place-items: center;
  border-radius: 8px;
  color: var(--muted);
  transition: background 140ms, color 140ms;
}
.kbd:hover,
.bell:hover {
  background: var(--panel-2);
  color: var(--text);
}
.badge {
  position: absolute;
  top: 3px;
  right: 3px;
  min-width: 14px;
  padding: 0 3px;
  border-radius: 7px;
  font-family: var(--mono);
  font-size: 6.5px;
  line-height: 13px;
  text-align: center;
  color: var(--ink);
  background: var(--lime);
  box-shadow: 0 0 8px rgb(var(--lime-rgb) / 0.5);
}
.win {
  display: flex;
  gap: 2px;
}
.win button {
  width: 34px;
  height: 30px;
  display: grid;
  place-items: center;
  border-radius: 8px;
  color: var(--muted);
  transition: background 140ms, color 140ms;
}
.win button:hover {
  background: var(--panel-2);
  color: var(--text);
}
.win .close:hover {
  background: rgb(var(--red-rgb) / 0.16);
  color: var(--red-fg);
}
</style>
