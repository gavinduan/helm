// 键盘：三个可改的键 + G 起手的序列（DESIGN §22）。
//
// 为什么只有三个键可改：39 条里大部分是「面板内键」（↑↓↵Esc）和系统键，改了
// 没有意义；序列键改了会破坏「G 是一个命名空间」的记忆。放开三个，是把可定制
// 控制在不产生新学习成本的范围内（§22.6）。
//
// 存在 settings.keymap：改键是偏好，不是缓存，换机器/重装要跟着走。
import { reactive, ref } from "vue";
import { invoke } from "./ipc";

export interface Bind {
  ctrl: boolean;
  key: string;
}
export type BindName = "palette" | "focus" | "help";

export const DEFAULT_BIND: Record<BindName, Bind> = {
  palette: { ctrl: true, key: "k" },
  focus: { ctrl: false, key: "f" },
  help: { ctrl: false, key: "?" },
};

export const binds = reactive<Record<BindName, Bind>>({
  palette: { ...DEFAULT_BIND.palette },
  focus: { ...DEFAULT_BIND.focus },
  help: { ...DEFAULT_BIND.help },
});

const SETTING_KEY = "keymap.v1";

/** 读回一次。只认认识的三条与合法形状——目录会变，旧键不该残留。 */
export async function loadKeymap(): Promise<void> {
  try {
    const raw = await invoke<string | null>("setting_get", { key: SETTING_KEY });
    if (!raw) return;
    const v = JSON.parse(raw) as Partial<Record<BindName, Bind>>;
    (Object.keys(DEFAULT_BIND) as BindName[]).forEach((k) => {
      const b = v[k];
      if (b && typeof b.key === "string" && b.key) {
        binds[k] = { ctrl: !!b.ctrl, key: b.key.toLowerCase() };
      }
    });
  } catch {
    /* 浏览器预览里 mock 也给了这条，读不到就用默认 */
  }
}

/** 写库 fire-and-forget：改键要立刻生效，失败也不该把人拦在「按下新键」那一步。 */
export function saveKeymap(): void {
  void invoke("setting_set", { key: SETTING_KEY, value: JSON.stringify(binds) }).catch(() => {});
}

export function setBind(name: BindName, b: Bind): void {
  binds[name] = b;
  saveKeymap();
}

export function resetBinds(): void {
  (Object.keys(DEFAULT_BIND) as BindName[]).forEach((k) => {
    binds[k] = { ...DEFAULT_BIND[k] };
  });
  saveKeymap();
}

export function isDirty(): boolean {
  return (Object.keys(DEFAULT_BIND) as BindName[]).some(
    (k) => binds[k].ctrl !== DEFAULT_BIND[k].ctrl || binds[k].key !== DEFAULT_BIND[k].key,
  );
}

/** 键帽文字。说键，不说组合（§22.7 文案规则一）。 */
export function kmLabel(b: Bind): string {
  const k = b.key === "?" ? "?" : b.key.toUpperCase();
  return (b.ctrl ? "Ctrl " : "") + k;
}

/** 这个键事件是不是这条绑定。带 ctrl 的绑定必须真按着 ctrl：
 *  否则改了键之后 Ctrl 松开状态也会触发，比不改还糟。 */
export function matchBind(e: KeyboardEvent, b: Bind): boolean {
  if (b.ctrl !== (e.ctrlKey || e.metaKey)) return false;
  if (b.key === "?") return e.key === "?";
  return e.key.toLowerCase() === b.key;
}

// ---- G 序列 ----
// 位置在 dock 之上、2.6 秒内有效、任何非序列键都算取消（§22.4）：
// 不做「按错就卡住」的状态，那样比不按还烦。
export const SEQ_MS = 2600;
export const SEQ_MAP: Record<string, { go: string; label: string }> = {
  h: { go: "home", label: "首屏" },
  m: { go: "memory", label: "记忆" },
  s: { go: "skills", label: "技能" },
  k: { go: "changes", label: "变更" },
  b: { go: "notify", label: "通知" },
  t: { go: "tasks", label: "最近任务" },
};

export const seqOn = ref(false);
let seqTimer = 0;

export function seqStart(): void {
  seqOn.value = true;
  window.clearTimeout(seqTimer);
  seqTimer = window.setTimeout(seqEnd, SEQ_MS);
}

export function seqEnd(): void {
  seqOn.value = false;
  window.clearTimeout(seqTimer);
}
