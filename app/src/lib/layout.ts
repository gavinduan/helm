// 首屏布局：12 列栅格，每张卡片占 2..6 列，顺序与显隐可改。
//
// 持久化落在 SQLite 的 settings 表（key = "layout"），格式与
// ARCHITECTURE §15 的 layout.json 一致：
//   { "version": 1, "cards": [{ "id": "clock", "span": 5, "hidden": false }, ...] }
// 不写 localStorage——原型用它是因为没有后端，真身必须跟数据库走，
// 否则「便携模式」拷走 exe + data 之后布局会丢。

import { invoke } from "./ipc";

export interface CardState {
  id: string;
  span: number;
  hidden: boolean;
}

export interface Layout {
  version: number;
  cards: CardState[];
}

export const CARD_META: Record<string, { name: string; min: number; max: number }> = {
  clock: { name: "时钟", min: 3, max: 6 },
  today: { name: "今天", min: 3, max: 6 },
  side: { name: "系统与天气", min: 3, max: 6 },
  notes: { name: "速记", min: 3, max: 6 },
  launcher: { name: "速达", min: 3, max: 6 },
  ai: { name: "Agent", min: 3, max: 6 },
  clipboard: { name: "剪贴板", min: 3, max: 6 },
  calendar: { name: "日历", min: 3, max: 6 },
  focus: { name: "专注", min: 3, max: 6 },
};

/** 默认布局 = 原型 PRESETS.default（三行刚好各占满 12 列）。 */
export const DEFAULT_LAYOUT: Layout = {
  version: 1,
  cards: [
    { id: "clock", span: 5, hidden: false },
    { id: "today", span: 4, hidden: false },
    { id: "side", span: 3, hidden: false },
    { id: "notes", span: 3, hidden: false },
    { id: "launcher", span: 5, hidden: false },
    { id: "ai", span: 4, hidden: false },
    { id: "clipboard", span: 3, hidden: false },
    { id: "calendar", span: 6, hidden: false },
    { id: "focus", span: 3, hidden: false },
  ],
};

export const PRESETS: { key: string; name: string; layout: Layout }[] = [
  {
    key: "default",
    name: "默认",
    layout: DEFAULT_LAYOUT,
  },
  {
    key: "work",
    name: "工作",
    layout: {
      version: 1,
      cards: [
        { id: "clock", span: 5, hidden: false },
        { id: "today", span: 4, hidden: false },
        { id: "side", span: 3, hidden: false },
        { id: "notes", span: 3, hidden: false },
        { id: "launcher", span: 5, hidden: false },
        { id: "ai", span: 4, hidden: false },
        { id: "clipboard", span: 3, hidden: false },
        { id: "calendar", span: 6, hidden: false },
        { id: "focus", span: 3, hidden: true },
      ],
    },
  },
  {
    key: "dev",
    name: "开发",
    layout: {
      version: 1,
      cards: [
        { id: "clock", span: 4, hidden: false },
        { id: "today", span: 4, hidden: false },
        { id: "side", span: 4, hidden: false },
        { id: "launcher", span: 5, hidden: false },
        { id: "ai", span: 4, hidden: false },
        { id: "notes", span: 3, hidden: false },
        { id: "clipboard", span: 3, hidden: false },
        { id: "calendar", span: 6, hidden: false },
        { id: "focus", span: 3, hidden: true },
      ],
    },
  },
  {
    key: "minimal",
    name: "极简",
    layout: {
      version: 1,
      cards: [
        { id: "clock", span: 6, hidden: false },
        { id: "today", span: 6, hidden: false },
        { id: "ai", span: 6, hidden: false },
        { id: "side", span: 3, hidden: true },
        { id: "notes", span: 3, hidden: true },
        { id: "launcher", span: 5, hidden: true },
        { id: "clipboard", span: 3, hidden: true },
        { id: "calendar", span: 6, hidden: true },
        { id: "focus", span: 3, hidden: true },
      ],
    },
  },
];

const clamp = (n: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, n));

/** 把任意来源的数据洗干净：未知 id 丢掉、缺失卡片补上、span 夹到 2..6。 */
export function normalize(raw: unknown): Layout {
  const base: Layout = { version: 1, cards: DEFAULT_LAYOUT.cards.map((c) => ({ ...c })) };
  if (!raw || typeof raw !== "object") return base;
  const cards = (raw as Layout).cards;
  if (!Array.isArray(cards)) return base;

  const seen = new Set<string>();
  const out: CardState[] = [];
  for (const c of cards) {
    if (!c || typeof c.id !== "string" || !CARD_META[c.id] || seen.has(c.id)) continue;
    seen.add(c.id);
    const meta = CARD_META[c.id];
    out.push({
      id: c.id,
      span: clamp(Number(c.span) || 3, Math.max(2, meta.min), Math.min(6, meta.max)),
      hidden: !!c.hidden,
    });
  }
  // 新版本新增的卡片（老布局里没有）追加到末尾，不能让用户升级后丢卡。
  for (const c of DEFAULT_LAYOUT.cards) {
    if (!seen.has(c.id)) out.push({ ...c });
  }
  return { version: 1, cards: out };
}

export async function loadLayout(): Promise<Layout> {
  try {
    const raw = await invoke<string | null>("setting_get", { key: "layout" });
    return raw ? normalize(JSON.parse(raw)) : normalize(null);
  } catch {
    // 读坏了不能白屏，回到默认布局并保留用户下次保存的机会。
    return normalize(null);
  }
}

export async function saveLayout(layout: Layout): Promise<void> {
  await invoke("setting_set", { key: "layout", value: JSON.stringify(layout) });
}
