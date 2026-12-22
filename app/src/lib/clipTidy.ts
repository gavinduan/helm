// 剪贴板清理建议（v0.67）：从已加载的剪贴板历史里挑出「可以清掉」的条目，给出理由。
//
// 阈值来自 AGENT §8 的剪贴板堆积触发：未固定超过 20 条、或超过 7 天没动 → 建议清理。
// 其余几条是纯本地判断、不联网、不调模型：
// - 疑似敏感信息（密码 / 密钥 / 令牌 / 私钥）：清掉免得留在历史里；
// - 疑似手机号：短的纯文本里只有一个内地手机号（避免长文档里出现号码也算）；
// - 超大文本：超过 5000 字的长文本，占地方、几乎不会回头翻；
// - 堆积：未固定超过 20 条时，把排在前 20 条之外的最旧的几条列出来。
//
// 一条只归一个原因（优先级 secret > phone > stale > huge > bulk），免得同一行被算两次。
// 固定的条目是用户明确说「留着」的，不默认勾选；但疑似敏感信息的固定项仍列出来提醒。
// 纯函数，不碰 DOM / 数据库（好测：ARCHITECTURE §8 前端单测只测纯函数）。

export interface TidyClip {
  id: number;
  kind: string;
  content: string | null;
  pinned?: boolean;
  created_at: number;
}

export type TidyReason = "secret" | "phone" | "stale" | "huge" | "bulk";

export interface TidyItem {
  id: number;
  kind: string;
  preview: string;
  reason: TidyReason;
  label: string;
  pinned: boolean;
  /** 默认是否勾选：未固定的为 true，固定的为 false。 */
  selected: boolean;
  /** 文本按 UTF-8 的字节数；图片 / 文件没有正文，为 0。 */
  bytes: number;
}

export const STALE_DAYS = 7;
export const STALE_MS = STALE_DAYS * 24 * 3600 * 1000;
export const BIG_CHARS = 5000;
export const BULK_LIMIT = 20;

const REASON_ORDER: TidyReason[] = ["secret", "phone", "stale", "huge", "bulk"];

function utf8Bytes(s: string): number {
  return new TextEncoder().encode(s).length;
}

/** 一条文本像不像敏感信息。是就返回人话标签，不是返回 null。 */
export function looksSecret(text: string): string | null {
  const t = text.trim();
  if (!t || t.length > 200) return null; // 长文档不算：那更可能是正文而不是一条凭据
  if (/-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(t)) return "疑似私钥";
  if (/\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{6,}\b/.test(t)) return "疑似令牌";
  if (/\b(?:sk|pk|rk)-[A-Za-z0-9_-]{16,}\b/.test(t)) return "疑似密钥";
  if (/\b(?:ghp|gho|ghu|ghs|ghr)_[A-Za-z0-9]{20,}\b/.test(t) || /\bgithub_pat_[A-Za-z0-9_]{20,}\b/.test(t)) return "疑似令牌";
  if (/\bAKIA[0-9A-Z]{16}\b/.test(t)) return "疑似密钥";
  if (/\bBearer\s+[A-Za-z0-9._~+/-]{12,}=*/.test(t)) return "疑似令牌";
  if (/(?:^|\n)\s*(?:password|passwd|pwd|密码)\s*[:=：]\s*\S{4,}/i.test(t)) return "疑似密码";
  if (/\b(?:api[_-]?key|apikey|secret|access[_-]?token|auth[_-]?token|token)\s*[:=]\s*[A-Za-z0-9._~+/-]{12,}/i.test(t)) return "疑似密钥";
  return null;
}

/** 短文本里只有一个内地手机号（11 位、1[3-9] 开头）。长文档 / 代码里出现号码不算。 */
export function isPhone(text: string): boolean {
  const t = text.trim();
  if (!t || t.length > 32) return false;
  if (/\d[ \-]?\d/.test(t) && /1[3-9]\d[ -]?\d{4}[ -]?\d{4}/.test(t) && t.replace(/[\s\-]/g, "").length === 11 && /^1[3-9]\d{9}$/.test(t.replace(/[\s\-]/g, ""))) return true;
  return false;
}

export function fmtBytes(n: number): string {
  if (!(n > 0)) return "0 B";
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(2)} MB`;
}

/** 一行预览：空白压成一个空格，按字符截到 max（默认 56）加省略号。 */
export function clipPreview(c: TidyClip, max = 56): string {
  if (c.kind === "image") return "图片";
  const t = (c.content ?? "").replace(/\s+/g, " ").trim();
  if (!t) return "（空）";
  const chars = Array.from(t);
  return chars.length > max ? chars.slice(0, max).join("") + "…" : t;
}

const LABELS: Record<TidyReason, (it: TidyItem) => string> = {
  secret: (it) => it.label,
  phone: () => "疑似手机号",
  stale: () => `超过 ${STALE_DAYS} 天未固定`,
  huge: () => `超大文本（超过 ${BIG_CHARS} 字）`,
  bulk: () => `堆积：未固定超过 ${BULK_LIMIT} 条`,
};

/** 一条当前该不该进清理建议（给单条测试 / 自测用）。 */
export function tidyOne(c: TidyClip, now: number): { reason: TidyReason; label: string } | null {
  const pinned = !!c.pinned;
  const text = c.kind === "image" || c.kind === "file" ? "" : (c.content ?? "");
  const sec = looksSecret(text);
  if (sec) return { reason: "secret", label: sec };
  if (isPhone(text)) return { reason: "phone", label: "疑似手机号" };
  if (pinned) return null; // 以下几条只针对未固定的；固定的不算「可以清掉」
  if (now - c.created_at > STALE_MS) return { reason: "stale", label: "" };
  if (text.length > BIG_CHARS) return { reason: "huge", label: "" };
  return null;
}

export interface TidyReport {
  items: TidyItem[];
  /** 未固定的总数（判断堆积用）。 */
  unpinned: number;
  byReason: Record<TidyReason, number>;
}

/** 扫一遍历史，返回按原因排序的清理建议。固定项只以「疑似敏感」的身份出现，且默认不勾选。 */
export function tidyClips(clips: TidyClip[], now: number): TidyReport {
  const byReason: Record<TidyReason, number> = { secret: 0, phone: 0, stale: 0, huge: 0, bulk: 0 };
  const unpinned = clips.filter((c) => !c.pinned);
  // 堆积：未固定超过 20 条时，最新的 20 条留下，更旧的没有别的原因的算堆积。
  const bulkIds = new Set<number>();
  if (unpinned.length > BULK_LIMIT) {
    const desc = [...unpinned].sort((a, b) => b.created_at - a.created_at || b.id - a.id);
    for (const c of desc.slice(BULK_LIMIT)) bulkIds.add(c.id);
  }
  const items: TidyItem[] = [];
  for (const c of clips) {
    let hit = tidyOne(c, now);
    if (!hit && bulkIds.has(c.id)) hit = { reason: "bulk", label: "" };
    if (!hit) continue;
    const text = c.kind === "image" || c.kind === "file" ? "" : (c.content ?? "");
    const item: TidyItem = {
      id: c.id,
      kind: c.kind,
      preview: clipPreview(c),
      reason: hit.reason,
      label: hit.label,
      pinned: !!c.pinned,
      selected: !c.pinned,
      bytes: text ? utf8Bytes(text) : 0,
    };
    item.label = LABELS[hit.reason](item);
    byReason[hit.reason]++;
    items.push(item);
  }
  items.sort(
    (a, b) =>
      REASON_ORDER.indexOf(a.reason) - REASON_ORDER.indexOf(b.reason) ||
      Number(a.pinned) - Number(b.pinned) ||
      b.id - a.id,
  );
  return { items, unpinned: unpinned.length, byReason };
}

// ---- 自测：node helm/app/src/lib/clipTidy.ts
let checks = 0;
function eq<T>(got: T, want: T, what: string) {
  checks++;
  if (got !== want) throw new Error(what + "：得到 " + JSON.stringify(got) + "，期望 " + JSON.stringify(want));
}
const NOW = new Date(2026, 11, 19, 22, 0, 0).getTime();
const DAY = 24 * 3600 * 1000;
const mk = (id: number, over: Partial<TidyClip> = {}): TidyClip => ({ id, kind: "text", content: `文本 ${id}`, created_at: NOW - 3600_000, pinned: false, ...over });

// 1) 敏感信息识别
eq(looksSecret("password=abc12345"), "疑似密码", "password= 算密码");
eq(looksSecret("密码：hunter2"), "疑似密码", "中文密码：算密码");
eq(looksSecret("sk-1234567890abcdefXYZ"), "疑似密钥", "sk- 前缀算密钥");
eq(looksSecret("api_key: 1234567890abcdef"), "疑似密钥", "api_key: 算密钥");
eq(looksSecret("Bearer eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.abcdef123456"), "疑似令牌", "Bearer + JWT 算令牌");
eq(looksSecret("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"), "疑似令牌", "裸 JWT 算令牌");
eq(looksSecret("ghp_abcdefghijklmnopqrstuvwxyz0123456789"), "疑似令牌", "GitHub token 算令牌");
eq(looksSecret("AKIAIOSFODNN7EXAMPLE"), "疑似密钥", "AWS access key 算密钥");
eq(looksSecret("-----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBg\n-----END PRIVATE KEY-----"), "疑似私钥", "PEM 私钥");
eq(looksSecret("https://example.com/docs"), null, "普通链接不是");
eq(looksSecret("明天上午十点跟设计对齐一下导航层级"), null, "普通中文不是");
eq(looksSecret("docker pull docker.io/vllm/vllm-openai:v0.35.0"), null, "命令不是");
eq(looksSecret("password=abc12345 " + "字".repeat(200)), null, "超长正文不算（只认短凭据）");
eq(looksSecret(""), null, "空串不是");

// 2) 手机号：只有短的纯文本才算
eq(isPhone("16666555095"), true, "纯 11 位手机号");
eq(isPhone("166-6655-5095"), true, "带连字符的手机号");
eq(isPhone("166 6655 5095"), true, "带空格的手机号");
eq(isPhone("12866555095"), false, "第二位是 2 不算");
eq(isPhone("166665550951"), false, "12 位不算");
eq(isPhone("订单号 16666555095 已发货，请联系客服处理售后"), false, "句子里的号码不算");
eq(isPhone("https://example.com/16666555095"), false, "链接不算");
eq(isPhone("1666655509"), false, "10 位不算");
eq(isPhone(""), false, "空串不算");

// 3) 单条判定与优先级
eq(tidyOne(mk(1, { content: "password=abc12345" }), NOW)?.reason, "secret", "敏感优先");
eq(tidyOne(mk(1, { content: "16666555095" }), NOW)?.reason, "phone", "手机号");
eq(tidyOne(mk(1, { created_at: NOW - 8 * DAY }), NOW)?.reason, "stale", "8 天前未固定");
eq(tidyOne(mk(1, { created_at: NOW - 7 * DAY }), NOW), null, "恰好 7 天不算");
eq(tidyOne(mk(1, { created_at: NOW - 8 * DAY, content: "x".repeat(BIG_CHARS + 1) }), NOW)?.reason, "stale", "又过期又大 → 过期");
eq(tidyOne(mk(1, { content: "x".repeat(BIG_CHARS + 1) }), NOW)?.reason, "huge", "超大文本");
eq(tidyOne(mk(1, { content: "x".repeat(BIG_CHARS) }), NOW), null, "恰好 5000 字不算");
eq(tidyOne(mk(1, { created_at: NOW - 8 * DAY, pinned: true }), NOW), null, "固定的不算过期");
eq(tidyOne(mk(1, { content: "password=abc12345", pinned: true }), NOW)?.reason, "secret", "固定的敏感项仍提醒");
eq(tidyOne(mk(1, { kind: "image", content: null, created_at: NOW - 9 * DAY }), NOW)?.reason, "stale", "图片也会过期");
eq(tidyOne(mk(1, { kind: "file", content: "C:\\a\\b.txt\n" + "x".repeat(6000) }), NOW), null, "文件条目不按文本长度算");

// 4) 整表：排序、默认勾选、字节数、堆积
const many: TidyClip[] = [];
for (let i = 1; i <= 25; i++) many.push(mk(i, { created_at: NOW - i * 60_000 }));
const rp = tidyClips(many, NOW);
eq(rp.unpinned, 25, "未固定 25 条");
eq(rp.items.length, 5, "前 20 条之外最旧的 5 条算堆积");
eq(rp.items.map((x) => x.id).join(","), "25,24,23,22,21", "最旧的 5 条（缺省最新 20 条）");
eq(rp.byReason.bulk, 5, "bulk 计数");
eq(rp.items.every((x) => x.selected), true, "未固定的默认勾选");
eq(tidyClips(many.slice(0, 20), NOW).items.length, 0, "恰好 20 条不算堆积");
eq(tidyClips([...many.map((c) => ({ ...c, pinned: true }))], NOW).items.length, 0, "固定的不参与堆积");

const rr = tidyClips([
  mk(10, { content: "password=hunter22", created_at: NOW - 10 * DAY }),
  mk(11, { kind: "image", content: null }),
  mk(12, { content: "x".repeat(6000) }),
  mk(13, { content: "15168851115" }),
  mk(14, { content: "普通文本", created_at: NOW - 9 * DAY }),
  mk(15, { content: "token: abcdefghijklmnop", pinned: true }),
  mk(16, { content: "普通文本" }),
], NOW);
eq(rr.items.map((x) => x.id).join(","), "10,15,13,14,12", "按原因排序：敏感（未固定在前）> 手机号 > 过期 > 超大");
eq(rr.items[0].label, "疑似密码", "标签");
eq(rr.items[1].pinned, true, "固定项标记");
eq(rr.items[1].selected, false, "固定项默认不勾选");
eq(rr.items[2].label, "疑似手机号", "手机号标签");
eq(rr.items[3].label, "超过 7 天未固定", "过期标签");
eq(rr.items[4].label, "超大文本（超过 5000 字）", "超大标签");
eq(rr.byReason.secret, 2, "secret 计数");
eq(rr.byReason.phone, 1, "phone 计数");
eq(rr.byReason.stale, 1, "stale 计数");
eq(rr.byReason.huge, 1, "huge 计数");
eq(rr.byReason.bulk, 0, "不超 20 条无堆积");
eq(rr.items[0].bytes, utf8Bytes("password=hunter22"), "文本字节数");
eq(rr.items[2].bytes, 11, "手机号字节数");
eq(tidyClips([mk(1, { kind: "image", content: null })], NOW).items.length, 0, "未过期图片不进建议");
eq(clipPreview({ id: 1, kind: "image", content: null, created_at: NOW }), "图片", "图片预览");
eq(clipPreview({ id: 1, kind: "text", content: "  甲乙\n\t丙  ", created_at: NOW }), "甲乙 丙", "空白压成一个空格");
eq(clipPreview({ id: 1, kind: "text", content: "一".repeat(80), created_at: NOW }), "一".repeat(56) + "…", "超长截断加省略号");
eq(clipPreview(mk(1, { content: null })), "（空）", "空正文");

// 5) 字节格式
eq(fmtBytes(0), "0 B", "0");
eq(fmtBytes(999), "999 B", "999");
eq(fmtBytes(1024), "1.0 KB", "1024");
eq(fmtBytes(1536), "1.5 KB", "1536");
eq(fmtBytes(1024 * 1024 * 2.5), "2.50 MB", "MB");

console.log("clipTidy: 全部自测通过（" + checks + " 项断言）");
