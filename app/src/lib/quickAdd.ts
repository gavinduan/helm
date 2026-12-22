// 命令面板快捷录入（v0.66）：在命令面板里直接「加一条」待办或「记一条」速记，不用先切到那一页。
//
// 为什么放在命令面板：原型里待办空态写的就是「在命令面板输「加一条」」——命令面板是唯一一个
// 不用先想内容放在哪一页的入口。识别规则刻意做得克制：
// - 触发词必须在最前面，后面要么直接结束（只显示提示行），要么跟空白 / 冒号 / 逗号再接内容；
// - 「加一条鱼」「记笔记的方法」这种没有分隔的输入不算，照常当搜索词，免得把想搜的词吃掉。
//
// 纯函数，不碰 DOM / 数据库（好测：ARCHITECTURE §8 前端单测只测纯函数）。
// 待办的时间 / 优先级解析复用 todoDate.ts 的 parseTodo，由调用方拼上；这里只管「这是哪一种、内容是什么」。

export type QuickKind = "todo" | "note";

export interface QuickIntent {
  kind: QuickKind;
  /** 触发词后面去掉分隔符的内容（可能是空串：只输了触发词）。 */
  body: string;
}

/** 触发词 → 种类。长的在前：先认「加一条待办」再认「加一条」。 */
export const QUICK_TRIGGERS: ReadonlyArray<{ kind: QuickKind; word: string }> = [
  { kind: "todo", word: "加一条待办" },
  { kind: "todo", word: "加一条" },
  { kind: "todo", word: "加个待办" },
  { kind: "todo", word: "加待办" },
  { kind: "todo", word: "添加待办" },
  { kind: "todo", word: "新建待办" },
  { kind: "note", word: "记一条速记" },
  { kind: "note", word: "记一条笔记" },
  { kind: "note", word: "记一条" },
  { kind: "note", word: "记个速记" },
  { kind: "note", word: "记速记" },
  { kind: "note", word: "记笔记" },
  { kind: "note", word: "写速记" },
  { kind: "note", word: "新建速记" },
];

/** 触发词与内容之间允许的分隔：空白、中英文冒号、中英文逗号。 */
const SEP = /[\s:：,，]/;

/** 问一句「这句话是不是快捷录入」。不是就返回 null（照常搜索）。 */
export function parseQuick(raw: string): QuickIntent | null {
  const s = raw.trim();
  if (!s) return null;
  const sorted = [...QUICK_TRIGGERS].sort((a, b) => b.word.length - a.word.length);
  for (const t of sorted) {
    if (!s.startsWith(t.word)) continue;
    const rest = s.slice(t.word.length);
    // 触发词后面紧跟非分隔字符（「加一条鱼」）→ 不是一个触发词，继续当搜索。
    if (rest && !SEP.test(rest[0])) continue;
    const body = rest.replace(/^[\s:：,，]+/, "").trim();
    return { kind: t.kind, body };
  }
  return null;
}

/** 速记标题：和后端 note_create 的兜底一致——取正文（去掉首尾空白后）的首行前 40 个字。 */
export function noteTitle(body: string): string {
  const first = (body.trim().split(/\r?\n/)[0] ?? "").trim();
  return Array.from(first).slice(0, 40).join("");
}

/** 一行预览用：把空白压成一个空格，超长截断加省略号。空串原样返回空串。 */
export function quickExcerpt(text: string, max = 28): string {
  const s = text.replace(/\s+/g, " ").trim();
  if (!s) return "";
  if (s.length <= max) return s;
  return s.slice(0, max) + "…";
}

// 7) v0.87：英文界面下的触发词（中文触发词在英文界面也照样认）。
// 长的在前：先认 "add todo" 再认 "add"；"note" 只认整词，避免吃掉 "notebook"。
export const QUICK_TRIGGERS_EN: ReadonlyArray<{ kind: QuickKind; word: string }> = [
  { kind: "todo", word: "add a todo" },
  { kind: "todo", word: "add todo" },
  { kind: "todo", word: "add task" },
  { kind: "todo", word: "new todo" },
  { kind: "todo", word: "add" },
  { kind: "note", word: "note a note" },
  { kind: "note", word: "add note" },
  { kind: "note", word: "new note" },
  { kind: "note", word: "note" },
];
/** v0.87：parseQuick 的英文入口——只认英文触发词，大小写不敏感；中文由 parseQuick 原样处理。 */
export function parseQuickEn(raw: string): QuickIntent | null {
  const s = raw.trim();
  if (!s) return null;
  const lower = s.toLowerCase();
  const sorted = [...QUICK_TRIGGERS_EN].sort((a, b) => b.word.length - a.word.length);
  for (const t of sorted) {
    if (!lower.startsWith(t.word)) continue;
    const rest = s.slice(t.word.length);
    if (rest && !SEP.test(rest[0])) continue;
    const body = rest.replace(/^[\s:：,，]+/, "").trim();
    return { kind: t.kind, body };
  }
  return null;
}

// ---- 自测：node helm/app/src/lib/quickAdd.ts
let checks = 0;
function eq<T>(got: T, want: T, what: string) {
  checks++;
  if (got !== want) throw new Error(what + "：得到 " + JSON.stringify(got) + "，期望 " + JSON.stringify(want));
}

// 1) 待办触发词与正文
eq(parseQuick("加一条 明天 10:00 交设计稿")?.kind, "todo", "加一条 → 待办");
eq(parseQuick("加一条 明天 10:00 交设计稿")?.body, "明天 10:00 交设计稿", "正文原样保留");
eq(parseQuick("加一条")?.body, "", "只有触发词 → 空正文");
eq(parseQuick("  加一条   买菜  ")?.body, "买菜", "trim 与多空格");
eq(parseQuick("加一条：买牛奶")?.body, "买牛奶", "全角冒号分隔");
eq(parseQuick("加一条: 买牛奶")?.body, "买牛奶", "半角冒号分隔");
eq(parseQuick("加一条，买牛奶")?.body, "买牛奶", "全角逗号分隔");
eq(parseQuick("加一条, 买牛奶")?.body, "买牛奶", "半角逗号分隔");
eq(parseQuick("加待办 交房租")?.body, "交房租", "加待办");
eq(parseQuick("添加待办 交房租")?.kind, "todo", "添加待办");
eq(parseQuick("新建待办 交房租")?.body, "交房租", "新建待办");
eq(parseQuick("加个待办 交房租")?.body, "交房租", "加个待办");
eq(parseQuick("加一条待办 交房租")?.body, "交房租", "加一条待办（长触发词优先）");
eq(parseQuick("加一条！急"), null, "触发词后紧跟标点也不算");
eq(parseQuick("加一条 ！急")?.body, "！急", "分隔符之后的标点属于正文");
// 2) 速记触发词
eq(parseQuick("记一条 评审先给结论")?.kind, "note", "记一条 → 速记");
eq(parseQuick("记一条 评审先给结论")?.body, "评审先给结论", "速记正文");
eq(parseQuick("记一条")?.body, "", "只输记一条");
eq(parseQuick("记笔记 今天的决定")?.body, "今天的决定", "记笔记");
eq(parseQuick("记速记 想法")?.body, "想法", "记速记");
eq(parseQuick("记个速记 想法")?.body, "想法", "记个速记");
eq(parseQuick("记一条速记 想法")?.body, "想法", "记一条速记");
eq(parseQuick("记一条笔记 想法")?.body, "想法", "记一条笔记");
eq(parseQuick("写速记 想法")?.body, "想法", "写速记");
eq(parseQuick("新建速记 想法")?.body, "想法", "新建速记");
// 3) 不是快捷录入：照常搜索
eq(parseQuick("加一条鱼"), null, "触发词后没有分隔 → 不是");
eq(parseQuick("记笔记的方法"), null, "记笔记的方法 → 不是");
eq(parseQuick("明天 10:00 交设计稿"), null, "没有触发词");
eq(parseQuick("我要加一条 待办"), null, "触发词必须在最前面");
eq(parseQuick(""), null, "空串");
eq(parseQuick("   "), null, "纯空白");
eq(parseQuick("加一条 买牛奶 多加一条")?.body, "买牛奶 多加一条", "正文里再出现触发词不影响");
eq(parseQuick("#加一条 买牛奶"), null, "# 前缀不是触发词");
eq(parseQuick("加 一条 买牛奶"), null, "触发词中间不能有空格");
// 4) 预览截断
eq(quickExcerpt("  评审\n先给结论   再讲过程 "), "评审 先给结论 再讲过程", "空白压成单空格");
eq(quickExcerpt("一二三四五", 3), "一二三…", "超长截断加省略号");
eq(quickExcerpt("一二三", 3), "一二三", "刚好等于上限不截断");
eq(quickExcerpt("", 3), "", "空串");
eq(quickExcerpt("   "), "", "纯空白");
// 5) 速记标题：首行前 40 个字（按字符，不按 UTF-16 码元）
eq(noteTitle("评审先给结论\n再讲过程"), "评审先给结论", "取首行");
eq(noteTitle("  第一行  \n第二行"), "第一行", "首行去首尾空白");
eq(noteTitle("\n\n第二段开头"), "第二段开头", "开头空行跳过（整体 trim 后取首行）");
eq(noteTitle("一".repeat(45)).length, 40, "超过 40 字截到 40");
eq(noteTitle("短标题"), "短标题", "短标题原样");
eq(noteTitle(""), "", "空正文 → 空标题");
// 6) 触发词表里没有重复词
eq(new Set(QUICK_TRIGGERS.map((t) => t.word)).size, QUICK_TRIGGERS.length, "触发词不重复");



eq(parseQuickEn("Add buy milk")?.kind, "todo", "Add → todo");
eq(parseQuickEn("add buy milk")?.body, "buy milk", "lowercase add");
eq(parseQuickEn("ADD: buy milk")?.body, "buy milk", "uppercase + colon");
eq(parseQuickEn("Add a todo review the draft")?.body, "review the draft", "long trigger first");
eq(parseQuickEn("Note the decision")?.kind, "note", "Note → note");
eq(parseQuickEn("note")?.body, "", "bare note");
eq(parseQuickEn("Notebook plan"), null, "Notebook is not a trigger");
eq(parseQuickEn("Add buy milk tomorrow extra")?.body, "buy milk tomorrow extra", "body keeps words");
eq(parseQuickEn("加一条 买牛奶"), null, "parseQuickEn ignores Chinese");
eq(parseQuick("加一条 买牛奶")?.kind, "todo", "Chinese still works");
eq(new Set(QUICK_TRIGGERS_EN.map((t) => t.word)).size, QUICK_TRIGGERS_EN.length, "English triggers unique");

console.log("quickAdd: 全部自测通过（" + checks + " 项断言）");
