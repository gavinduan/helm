<script setup lang="ts">
// 截图框选覆盖层（v0.42）：主窗切全屏后盖在整个界面上，画面是后端刚抓的冻结帧。
// 这里只负责「拖出一个矩形 → 算成冻结帧的物理像素 → 交给后端裁剪/落盘/建贴图窗」。
// 画面用 CSS 100% 铺在视口上，所以选区按 frame.width / innerWidth 的比例换算回物理像素——
// 界面缩放（WebView2 zoom）或 DPI 不同都不会错位。
import { computed, onMounted, onUnmounted, ref, watch } from "vue";
import { finishSnip, snipBusy, snipHasRect, type SnipFrame, type SnipRect } from "../lib/snip";

const props = defineProps<{ frame: SnipFrame }>();

interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

const root = ref<HTMLElement | null>(null);
const box = ref<Box | null>(null);
const dragging = ref(false);

const vw = () => Math.max(1, window.innerWidth);
const vh = () => Math.max(1, window.innerHeight);

function clamp(v: number, lo: number, hi: number) {
  return Math.min(hi, Math.max(lo, v));
}

/** 归一后的 CSS 像素矩形（x/y 左上角，w/h 宽高）。 */
const css = computed(() => {
  const b = box.value;
  if (!b) return null;
  const x = Math.min(b.x0, b.x1);
  const y = Math.min(b.y0, b.y1);
  return { x, y, w: Math.abs(b.x1 - b.x0), h: Math.abs(b.y1 - b.y0) };
});

/** 是否是一次有效框选（太小的抖动当点击，不留选区）。 */
const valid = computed(() => !!css.value && css.value.w >= 4 && css.value.h >= 4);

/** 换算到冻结帧物理像素的选区。这是交给后端的最终结果。 */
const phys = computed<SnipRect | null>(() => {
  const c = css.value;
  if (!c || !valid.value) return null;
  const sx = props.frame.width / vw();
  const sy = props.frame.height / vh();
  const x = clamp(Math.round(c.x * sx), 0, props.frame.width - 1);
  const y = clamp(Math.round(c.y * sy), 0, props.frame.height - 1);
  const w = clamp(Math.round(c.w * sx), 1, props.frame.width - x);
  const h = clamp(Math.round(c.h * sy), 1, props.frame.height - y);
  return { x, y, w, h };
});

watch(valid, (v) => (snipHasRect.value = v), { immediate: true });

const hint = computed(() => !box.value);

const barStyle = computed(() => {
  const c = css.value;
  if (!c) return {};
  const cx = clamp(c.x + c.w / 2, 190, vw() - 190);
  const below = c.y + c.h + 58 <= vh();
  return below ? { left: cx + "px", top: c.y + c.h + 14 + "px" } : { left: cx + "px", top: c.y - 14 + "px", transform: "translate(-50%, -100%)" };
});

const pillAbove = computed(() => (css.value ? css.value.y >= 34 : true));

function down(e: PointerEvent) {
  if (snipBusy.value) return;
  if (e.button !== 0) return;
  e.preventDefault();
  dragging.value = true;
  box.value = { x0: e.clientX, y0: e.clientY, x1: e.clientX, y1: e.clientY };
  try {
    root.value?.setPointerCapture(e.pointerId);
  } catch {
    /* 个别环境下拿不到指针捕获也不影响：move/up 仍冒泡到根节点 */
  }
}

function move(e: PointerEvent) {
  if (!dragging.value || !box.value) return;
  box.value = {
    x0: box.value.x0,
    y0: box.value.y0,
    x1: clamp(e.clientX, 0, vw()),
    y1: clamp(e.clientY, 0, vh()),
  };
}

function up(e: PointerEvent) {
  if (!dragging.value) return;
  move(e);
  dragging.value = false;
  try {
    root.value?.releasePointerCapture(e.pointerId);
  } catch {
    /* 上面没捕获成功时释放会抛，忽略 */
  }
  if (!valid.value) box.value = null;
}

function cancel() {
  if (snipBusy.value) return;
  void finishSnip("cancel");
}

function run(action: "copy" | "pin" | "save") {
  if (snipBusy.value || !phys.value) return;
  void finishSnip(action, phys.value);
}

// 键盘用捕获阶段：先于 App / TitleBar 拿到 Esc 与 Enter，别让它们顺手退出全屏或触发别的快捷键。
function onKey(e: KeyboardEvent) {
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    cancel();
  } else if (e.key === "Enter") {
    e.preventDefault();
    e.stopPropagation();
    if (valid.value) run("copy");
  } else if (e.key === "Tab") {
    // 覆盖层里只有动作条上的四个按钮，Tab 不把焦点送进背后的主界面。
    e.preventDefault();
  }
}

onMounted(() => {
  window.addEventListener("keydown", onKey, true);
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKey, true);
  snipHasRect.value = false;
});
</script>

<template>
  <Teleport to="body">
    <div
      ref="root"
      class="snip"
      :class="{ busy: snipBusy }"
      role="dialog"
      aria-label="框选截图"
      @pointerdown="down"
      @pointermove="move"
      @pointerup="up"
      @pointercancel="up"
      @contextmenu.prevent.stop="cancel"
      @dragstart.prevent
    >
      <img class="frame" :src="frame.data_url" alt="" draggable="false" />

      <!-- 外暗内亮：只亮出选区里的那一块 -->
      <div v-if="css" class="sel" :style="{ left: css.x + 'px', top: css.y + 'px', width: css.w + 'px', height: css.h + 'px' }">
        <span v-if="phys" class="size" :class="{ low: !pillAbove }">{{ phys.w }} × {{ phys.h }}</span>
      </div>
      <div v-else class="dim" />

      <div v-if="hint" class="hint">
        <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
          <path d="M2.5 5.5V2.5h3M13.5 5.5V2.5h-3M2.5 10.5v3h3M13.5 10.5v3h-3" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" />
        </svg>
        <span>拖动鼠标框选要截的区域</span>
        <span class="dot" />
        <span class="muted">Esc 或右键取消</span>
      </div>

      <transition name="pop">
        <div
          v-if="valid && !dragging && phys"
          class="bar"
          :style="barStyle"
          role="toolbar"
          aria-label="截图动作"
          @pointerdown.stop
          @pointerup.stop
          @dblclick.stop
        >
          <button class="act primary" :disabled="snipBusy" title="复制到剪贴板（Enter）" @click="run('copy')">
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <rect x="5.2" y="5.2" width="8" height="8" rx="1.8" fill="none" stroke="currentColor" stroke-width="1.4" />
              <path d="M10.8 5.2V4.2a1.4 1.4 0 0 0-1.4-1.4H4.2a1.4 1.4 0 0 0-1.4 1.4v5.2a1.4 1.4 0 0 0 1.4 1.4h1" fill="none" stroke="currentColor" stroke-width="1.4" />
            </svg>
            <span>复制</span>
            <kbd>Enter</kbd>
          </button>
          <button class="act" :disabled="snipBusy" title="钉在桌面最上层，可拖动" @click="run('pin')">
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M9.6 2.2l4.2 4.2-1.3 1.3-1-.3-2.5 2.5.4 2.4-1.1 1.1-2.6-2.6-3 3-.6-.6 3-3-2.6-2.6 1.1-1.1 2.4.4 2.5-2.5-.3-1z" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linejoin="round" />
            </svg>
            <span>贴到桌面</span>
          </button>
          <button class="act" :disabled="snipBusy" title="保存到 图片\Helm截图" @click="run('save')">
            <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true">
              <path d="M8 2.4v7.4M4.9 7l3.1 3.1L11.1 7M2.8 11.4v1.4a1 1 0 0 0 1 1h8.4a1 1 0 0 0 1-1v-1.4" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" />
            </svg>
            <span>保存</span>
          </button>
          <span class="sep" />
          <button class="act ghost" :disabled="snipBusy" title="取消（Esc）" @click="cancel">
            <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
              <path d="M4 4l8 8M12 4l-8 8" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" />
            </svg>
            <span>取消</span>
          </button>
        </div>
      </transition>

      <div v-if="snipBusy" class="working"><span class="spin" />处理中…</div>
    </div>
  </Teleport>
</template>

<style scoped>
.snip {
  position: fixed;
  inset: 0;
  z-index: 9000;
  cursor: crosshair;
  user-select: none;
  touch-action: none;
  overflow: hidden;
  background: #000;
  font-family: var(--font);
}
.frame {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  object-fit: fill;
  display: block;
  pointer-events: none;
  -webkit-user-drag: none;
}
.dim {
  position: absolute;
  inset: 0;
  background: rgba(3, 5, 10, 0.46);
  pointer-events: none;
}
.sel {
  position: absolute;
  box-shadow:
    0 0 0 1.5px var(--lime),
    0 0 0 9999px rgba(3, 5, 10, 0.5);
  pointer-events: none;
}
.size {
  position: absolute;
  left: -1.5px;
  top: -27px;
  padding: 2px 8px;
  border-radius: 6px;
  background: var(--lime);
  color: #08120a;
  font: 600 11px/1.5 var(--mono);
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.35);
}
.size.low {
  top: 6px;
  left: 6px;
}
.hint {
  position: absolute;
  top: 26px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 9px 18px 9px 14px;
  border-radius: 999px;
  background: rgba(10, 12, 18, 0.9);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 12px 34px rgba(0, 0, 0, 0.45);
  color: #eef2f6;
  font-size: 12px;
  letter-spacing: 0.02em;
  white-space: nowrap;
  pointer-events: none;
}
.hint svg {
  color: var(--lime);
}
.hint .dot {
  width: 3px;
  height: 3px;
  border-radius: 50%;
  background: rgba(255, 255, 255, 0.35);
}
.hint .muted {
  color: #9aa4b4;
}
.bar {
  position: absolute;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 5px;
  border-radius: 14px;
  background: rgba(10, 12, 18, 0.94);
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 16px 44px rgba(0, 0, 0, 0.5);
  cursor: default;
  white-space: nowrap;
  z-index: 2;
}
.act {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 30px;
  padding: 0 11px;
  border-radius: 9px;
  color: #eef2f6;
  font: 500 12px/1 var(--font);
  transition: background 120ms, color 120ms, opacity 120ms;
}
.act:hover:not(:disabled) {
  background: rgba(255, 255, 255, 0.1);
}
.act:focus-visible {
  outline: 2px solid rgba(201, 255, 99, 0.65);
  outline-offset: 1px;
  border-radius: 9px;
}
.act:disabled {
  opacity: 0.55;
  cursor: default;
}
.act.primary {
  background: var(--lime);
  color: #08120a;
  font-weight: 600;
}
.act.primary:hover:not(:disabled) {
  background: #d6ff85;
}
.act.primary kbd {
  font: 600 9px/1 var(--mono);
  padding: 3px 4px;
  border-radius: 4px;
  background: rgba(8, 18, 10, 0.14);
  color: #08120a;
  opacity: 0.8;
}
.act.ghost {
  color: #9aa4b4;
}
.act.ghost:hover:not(:disabled) {
  color: #eef2f6;
}
.sep {
  width: 1px;
  height: 18px;
  margin: 0 3px;
  background: rgba(255, 255, 255, 0.12);
}
.working {
  position: absolute;
  left: 50%;
  bottom: 36px;
  transform: translateX(-50%);
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 16px;
  border-radius: 999px;
  background: rgba(10, 12, 18, 0.92);
  border: 1px solid rgba(255, 255, 255, 0.14);
  color: #eef2f6;
  font-size: 12px;
  pointer-events: none;
}
.spin {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  border: 1.6px solid rgba(255, 255, 255, 0.25);
  border-top-color: var(--lime);
  animation: snip-spin 0.7s linear infinite;
}
@keyframes snip-spin {
  to {
    transform: rotate(360deg);
  }
}
.pop-enter-active,
.pop-leave-active {
  transition: opacity 120ms ease, transform 120ms ease;
}
.pop-enter-from,
.pop-leave-to {
  opacity: 0;
}
:global(html[data-motion="reduce"]) .spin {
  animation-duration: 2.4s;
}
</style>
