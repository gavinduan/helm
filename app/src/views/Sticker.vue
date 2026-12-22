<script setup lang="ts">
// 桌面贴图（v0.42）：每个贴图是一个独立的透明、无边框、置顶 WebView（label sticker-<id>）。
// 后端建窗时先不显示，这里把图读回来、画好之后调 sticker_ready 才现身——
// 避免先闪一块空气。拖动走 startDragging（系统原生拖动），松手后 onMoved 防抖一下
// 再叫后端读窗口真实位置落表；关闭 = 删记录 + 删 PNG + 销毁窗口。
import { onMounted, onUnmounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "../lib/ipc";

const props = defineProps<{ id: number }>();

const src = ref("");
const err = ref("");
const gone = ref(false);
const copied = ref(false);
const closing = ref(false);
let copiedTimer = 0;
let moveTimer = 0;
let unlistenMoved: (() => void) | null = null;
let unlistenBlur: (() => void) | null = null;

async function load() {
  try {
    const v = await invoke<{ id: number; data_url: string }>("sticker_view", { id: props.id });
    src.value = v.data_url;
    await invoke("sticker_ready", { id: props.id });
  } catch (e) {
    err.value = String(e instanceof Error ? e.message : e);
    gone.value = true;
  }
}

onMounted(async () => {
  await load();
  if (gone.value) return;
  const w = getCurrentWindow();
  // 拖动中会连续来很多次 moved：停手 220ms 后再读一次真实位置（物理像素 → 后端换算逻辑坐标）。
  unlistenMoved = await w.onMoved(() => {
    window.clearTimeout(moveTimer);
    moveTimer = window.setTimeout(() => {
      void invoke("sticker_move", { id: props.id }).catch(() => {});
    }, 220);
  });
  // 失焦时把还没落表的位置补上（防抖还没到期就切走了）。
  unlistenBlur = await w.onFocusChanged(({ payload }) => {
    if (!payload) {
      window.clearTimeout(moveTimer);
      window.setTimeout(() => void invoke("sticker_move", { id: props.id }).catch(() => {}), 30);
    }
  });
});

onUnmounted(() => {
  window.clearTimeout(moveTimer);
  window.clearTimeout(copiedTimer);
  unlistenMoved?.();
  unlistenBlur?.();
});

async function drag(e: MouseEvent) {
  if (e.button !== 0 || closing.value) return;
  // 只认按在图片上的左键；工具条上的按钮自己 stopPropagation。
  const w = getCurrentWindow();
  await w.startDragging();
}

async function copy(e: MouseEvent) {
  e.stopPropagation();
  if (closing.value) return;
  try {
    await invoke("sticker_copy", { id: props.id });
    copied.value = true;
    window.clearTimeout(copiedTimer);
    copiedTimer = window.setTimeout(() => (copied.value = false), 1400);
  } catch (e) {
    err.value = String(e instanceof Error ? e.message : e);
  }
}

async function close(e: MouseEvent) {
  e.stopPropagation();
  if (closing.value) return;
  closing.value = true;
  // 先把防抖里还没写的位置落掉，再关。
  window.clearTimeout(moveTimer);
  try {
    await invoke("sticker_close", { id: props.id });
  } catch {
    // 记录已经没了也算关掉了
  }
  gone.value = true;
}
</script>

<template>
  <div class="sticker" :class="{ closing: closing || gone }" @mousedown="drag" @contextmenu.prevent>
    <img v-if="src" class="shot" :src="src" alt="桌面贴图" draggable="false" />
    <div v-else class="loading">贴图加载中…</div>
    <div v-if="!gone" class="tools" @mousedown.stop @contextmenu.prevent>
      <button class="tool" :class="{ ok: copied }" :title="copied ? '已复制图片' : '复制图片到剪贴板'" @mousedown.left.prevent.stop="copy">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <rect x="5.2" y="5.2" width="8" height="8" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.4" />
          <path d="M10.8 5.2V4.2a1.4 1.4 0 0 0-1.4-1.4H4.2a1.4 1.4 0 0 0-1.4 1.4v5.2a1.4 1.4 0 0 0 1.4 1.4h1" fill="none" stroke="currentColor" stroke-width="1.4" />
        </svg>
        <span>{{ copied ? "已复制" : "复制" }}</span>
      </button>
      <button class="tool close" title="取掉这张贴图" @mousedown.left.prevent.stop="close">
        <svg viewBox="0 0 16 16" width="12" height="12" aria-hidden="true">
          <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
        </svg>
      </button>
    </div>
    <transition name="msg">
      <div v-if="err && !gone" class="msg err">{{ err }}</div>
      <div v-else-if="copied" class="msg">已复制到剪贴板</div>
    </transition>
  </div>
</template>

<style scoped>
.sticker {
  position: relative;
  width: 100vw;
  height: 100vh;
  overflow: hidden;
  border-radius: 10px;
  background: transparent;
  cursor: grab;
  user-select: none;
  -webkit-user-select: none;
  font-family: var(--font);
  box-shadow:
    0 0 0 1px rgba(255, 255, 255, 0.16),
    0 0 0 2px rgba(0, 0, 0, 0.35) inset;
}
.sticker:active {
  cursor: grabbing;
}
.sticker.closing {
  opacity: 0.6;
}
.shot {
  width: 100%;
  height: 100%;
  display: block;
  object-fit: fill;
  border-radius: 10px;
  pointer-events: none;
  -webkit-user-drag: none;
}
.loading {
  width: 100%;
  height: 100%;
  display: grid;
  place-items: center;
  border-radius: 10px;
  background: rgba(10, 12, 18, 0.85);
  color: #9aa4b4;
  font-size: 11px;
}
.tools {
  position: absolute;
  top: 7px;
  right: 7px;
  display: flex;
  align-items: center;
  gap: 3px;
  padding: 3px;
  border-radius: 9px;
  background: rgba(10, 12, 18, 0.82);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.4);
  opacity: 0;
  transform: translateY(-2px);
  transition: opacity 130ms ease, transform 130ms ease;
  pointer-events: none;
}
.sticker:hover .tools,
.sticker:focus-within .tools {
  opacity: 1;
  transform: none;
  pointer-events: auto;
}
.tool {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 24px;
  padding: 0 7px;
  border-radius: 6px;
  color: #eef2f6;
  font: 500 11px/1 var(--font);
  cursor: pointer;
  transition: background 120ms, color 120ms;
}
.tool:hover {
  background: rgba(255, 255, 255, 0.14);
}
.tool.ok {
  color: #c9ff63;
}
.tool.close:hover {
  background: rgba(255, 107, 122, 0.85);
  color: #fff;
}
.msg {
  position: absolute;
  left: 50%;
  bottom: 10px;
  transform: translateX(-50%);
  padding: 5px 12px;
  border-radius: 999px;
  background: rgba(10, 12, 18, 0.86);
  color: #c9ff63;
  font-size: 11px;
  white-space: nowrap;
  pointer-events: none;
}
.msg.err {
  color: #ff8f99;
  max-width: 90%;
  white-space: normal;
  text-align: center;
}
.msg-enter-active,
.msg-leave-active {
  transition: opacity 180ms ease;
}
.msg-enter-from,
.msg-leave-to {
  opacity: 0;
}
</style>
