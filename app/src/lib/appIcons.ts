// 应用图标的共享缓存。
//
// 为什么是模块级缓存而不是每个组件自己 invoke：首屏卡片 + 「全部应用」页
// 显示的是同一批应用，各拉一次就是双倍开销（每个图标 ~6KB data URL）。
// 图标从磁盘缓存读，命中时一次 IPC 只要 30ms，但冷启动第一次要从 shell 取，
// 74 个应用大约 2 秒——所以批量、异步、不阻塞首屏渲染。
import { ref } from "vue";
import { invoke } from "./ipc";

/** id → data URL。null 表示「问过了，没有图标」，用它避免重复请求。 */
const cache = new Map<number, string | null>();
/** 每次有新图标落地就 +1，模板靠它触发重渲染。 */
export const iconVersion = ref(0);

let queue: number[] = [];
let running = false;
let timer = 0;
/** 每个 id 的缓存代数：v0.62 换了启动路径后调 refreshIcons，还在路上的旧结果作废。 */
const gen = new Map<number, number>();

/** 同步读：先渲染首字母色块，图标到了再换。 */
export function iconOf(id: number): string | null {
  return cache.get(id) ?? null;
}

/** 排进队列。已经问过的不重复问。 */
export function ensureIcons(ids: number[]) {
  const fresh = ids.filter((id) => !cache.has(id) && !queue.includes(id));
  if (!fresh.length) return;
  queue.push(...fresh);
  clearTimeout(timer);
  // 攒 16ms：同一帧里几个组件一起 ensure，合成一次 IPC。
  timer = window.setTimeout(drain, 16);
}

/** v0.62：应用换了启动路径后，按 id 存的旧图标作废，排队重取。 */
export function refreshIcons(ids: number[]) {
  if (!ids.length) return;
  const set = new Set(ids);
  for (const id of set) {
    gen.set(id, (gen.get(id) ?? 0) + 1);
    cache.delete(id);
  }
  for (let i = queue.length - 1; i >= 0; i--) if (set.has(queue[i])) queue.splice(i, 1);
  iconVersion.value += 1;
  ensureIcons(ids);
}

async function drain() {
  if (running) return;
  running = true;
  try {
    while (queue.length) {
      const batch = queue.splice(0, 24);
      // 这一批出发时的缓存代数：途中被 refreshIcons 作废的 id 不写回旧图标。
      const stamp = new Map(batch.map((id) => [id, gen.get(id) ?? 0]));
      // 先占位，避免这一批还没回来时又被 ensure 一遍。
      for (const id of batch) cache.set(id, null);
      try {
        const got = await invoke<(string | null)[]>("app_icons", { ids: batch });
        batch.forEach((id, i) => {
          if ((gen.get(id) ?? 0) === stamp.get(id)) cache.set(id, got[i] ?? null);
        });
        iconVersion.value += 1;
      } catch {
        // 取不到图标不是致命错误：删掉占位，下次进入视图会再试一次。
        for (const id of batch) if ((gen.get(id) ?? 0) === stamp.get(id)) cache.delete(id);
      }
    }
  } finally {
    running = false;
  }
}
