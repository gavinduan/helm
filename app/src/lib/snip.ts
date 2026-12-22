// 截图（v0.42）：全局只有一份「正在框选」的状态。
//
// 流程：任何入口调 startSnip() → 后端 snip_start 抓当前显示器的冻结帧并把主窗切全屏 →
// 后端 emit "snip" → App 收到后 snip_frame 取回整帧 PNG → 挂上 SnipOverlay →
// 用户拖出选区再点「复制 / 贴到桌面 / 保存」→ snip_finish → 后端裁切、落盘 / 写剪贴板 / 建贴图窗。
import { ref, shallowRef } from "vue";
import { invoke } from "./ipc";
import { showToast } from "./away";

export interface SnipFrame {
  width: number;
  height: number;
  data_url: string;
}

export interface SnipDone {
  action: string;
  message: string;
  path: string | null;
}

export interface SnipRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** 冻结帧（整屏 PNG）。非空 = 覆盖层正在屏上。 */
export const snipFrame = shallowRef<SnipFrame | null>(null);
/** 正在截图的整个过程（含后端抓帧、全屏切换的间隙）：防止重复触发和快捷键误穿透。 */
export const snipping = ref(false);
/** 覆盖层自己维护的状态：是否已经拖出了一个有效选区。Enter 复制只在有选区时才认。 */
export const snipHasRect = ref(false);
/** 覆盖层正在提交一个动作（防连点）。 */
export const snipBusy = ref(false);

export async function loadSnipFrame(): Promise<void> {
  try {
    const f = await invoke<SnipFrame>("snip_frame");
    snipFrame.value = f;
  } catch (e) {
    snipping.value = false;
    snipFrame.value = null;
    showToast(String(e instanceof Error ? e.message : e));
  }
}

/** 统一入口：标题栏相机 / 命令面板 / 剪贴板页「截图」/ Ctrl+Shift+A（全局键走后端）。 */
export async function startSnip(): Promise<void> {
  if (snipping.value) return;
  snipping.value = true;
  try {
    await invoke("snip_start");
  } catch (e) {
    snipping.value = false;
    showToast(String(e instanceof Error ? e.message : e));
  }
}

/** 提交一次框选。rect 是相对冻结帧左上角的物理像素（不是 CSS 像素）。 */
export async function finishSnip(action: "copy" | "pin" | "save" | "cancel", rect?: SnipRect | null): Promise<void> {
  if (snipBusy.value) return;
  snipBusy.value = true;
  try {
    const args: Record<string, unknown> = { action };
    if (action !== "cancel" && rect) {
      args.x = rect.x;
      args.y = rect.y;
      args.w = rect.w;
      args.h = rect.h;
    }
    const done = await invoke<SnipDone>("snip_finish", args);
    if (done.message) showToast(done.message);
  } catch (e) {
    showToast(String(e instanceof Error ? e.message : e));
  } finally {
    snipBusy.value = false;
    snipHasRect.value = false;
    snipFrame.value = null;
    snipping.value = false;
  }
}
