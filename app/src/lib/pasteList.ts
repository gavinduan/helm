// 快速粘贴面板的纯列表逻辑（v0.46）：搜索过滤、类型分类、移动选择。
// 抽出来是为了能在 node 里直接跑单测——组件只负责画画和键盘事件。
import type { Clip } from "./ipc";

export type PasteKind = "" | "text" | "link" | "code" | "image" | "file";

/** 类型筛选钮的顺序与中文名。第一项是「全部」（空串）。 */
export const KIND_TABS: { key: PasteKind; label: string }[] = [
  { key: "", label: "全部" },
  { key: "text", label: "文本" },
  { key: "link", label: "链接" },
  { key: "code", label: "代码" },
  { key: "image", label: "图片" },
  { key: "file", label: "文件" },
];

export const KIND_LABEL: Record<string, string> = {
  text: "文本",
  link: "链接",
  code: "代码",
  image: "图片",
  file: "文件",
};

/** 一条在主行里显示的文字：链接/代码/文本取第一行有效内容；文件列文件名；图片给一句说明。 */
export function pastePreview(c: Clip, width = 110): string {
  if (c.kind === "image") return c.image_path ? "图片" : "图片（文件已不在）";
  const raw = c.content ?? "";
  if (c.kind === "file") {
    const files = raw.split(/\r?\n/).map((s) => s.trim()).filter(Boolean);
    if (!files.length) return "（空文件列表）";
    const name = files[0].split(/[\\/]/).pop() ?? files[0];
    return files.length > 1 ? `${name} 等 ${files.length} 个文件` : name;
  }
  // 文本/链接/代码：把换行和连续空白压成单个空格，取第一行内容做预览。
  const line = raw.split(/\r?\n/).map((s) => s.trim()).find(Boolean) ?? "";
  if (!line) return "（空白内容）";
  return line.length > width ? line.slice(0, width) + "…" : line;
}

/** 细一点的上下文：主行下面那一行（第二行内容 / 字数 / 链接域名之类）。没有就给空串。 */
export function pasteSub(c: Clip): string {
  const raw = c.content ?? "";
  if (c.kind === "image") return "";
  if (c.kind === "file") {
    const files = raw.split(/\r?\n/).filter(Boolean);
    return files.length > 1 ? files.slice(1, 3).map((f) => f.split(/[\\/]/).pop() ?? f).join("、") : "";
  }
  const lines = raw.split(/\r?\n/);
  const rest = lines.slice(1).join(" ").trim();
  if (rest) {
    const one = rest.replace(/\s+/g, " ");
    return one.length > 70 ? one.slice(0, 70) + "…" : one;
  }
  if (raw.length > 120) return `${raw.length} 个字符`;
  return "";
}

/** 过滤：先按类型，再按不区分大小写的子串（含文件名/完整内容）。空白查询 = 不过滤。 */
export function filterClips(clips: Clip[], query: string, kind: PasteKind): Clip[] {
  const q = query.trim().toLowerCase();
  return clips.filter((c) => {
    if (kind && c.kind !== kind) return false;
    if (!q) return true;
    if (c.kind === "image" && q === "图片") return true;
    return (c.content ?? "").toLowerCase().includes(q);
  });
}

/** 选择下标移动：包死在 [0, len) 里；空列表恒为 -1。 */
export function moveIndex(cur: number, delta: number, len: number): number {
  if (len <= 0) return -1;
  if (cur < 0 || cur >= len) return delta >= 0 ? 0 : len - 1;
  return Math.min(len - 1, Math.max(0, cur + delta));
}

/** 首尾相接的循环移动：↑ 从第一条跳到末尾，↓ 从末尾回到第一条。 */
export function cycleIndex(cur: number, delta: number, len: number): number {
  if (len <= 0) return -1;
  if (cur < 0 || cur >= len) return delta >= 0 ? 0 : len - 1;
  return (cur + delta + len) % len;
}

/** 每条右下角的相对时间：刚复制 / N 分钟前 / N 小时前 / 昨天 / MM-DD。 */
export function pasteAgo(ts: number, now: number): string {
  const d = now - ts;
  if (d < 0) return "刚刚";
  if (d < 60_000) return "刚刚";
  if (d < 3600_000) return `${Math.floor(d / 60_000)} 分钟前`;
  if (d < 86400_000) return `${Math.floor(d / 3600_000)} 小时前`;
  if (d < 172800_000) return "昨天";
  const dt = new Date(ts);
  return `${String(dt.getMonth() + 1).padStart(2, "0")}-${String(dt.getDate()).padStart(2, "0")}`;
}
