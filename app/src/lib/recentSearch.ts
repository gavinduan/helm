// 命令面板的纯逻辑（v0.48）：最近搜索的存取、分页拼接。
// 抽出来是为了能在 node 里直接跑断言——组件只负责画画和键盘事件。

/** 设置表里存最近搜索的 key（JSON 数组，见 RecentSearch）。 */
export const RECENT_KEY = "search.recent";
/** 最多留几条。再接就挤掉最旧的那条。 */
export const RECENT_MAX = 8;
/** 每条最近搜索最长多少字符（按 Unicode 字符算，中文 1 个）。 */
export const RECENT_MAX_LEN = 80;
/** 每页大小（与后端 limit 上限 200 对齐；面板里用 20，这个给调用方做默认）。 */
export const PAGE_SIZE = 20;

/** 一条最近搜索：规范化后的词、去重用的折叠键（小写）、最后一次提交的时间（ms）。 */
export interface RecentSearch {
  q: string;
  norm: string;
  at: number;
}

/** 把用户输入整理成一条可展示、可比较的最近搜索词：折空白、去首尾、去控制字符、截断。空串返回 ""。 */
export function normalizeQuery(raw: string): string {
  const cleaned = Array.from(String(raw ?? ""))
    .map((c) => {
      const code = c.charCodeAt(0);
      if (code >= 0x20 && code !== 0x7f) return c;
      // 制表 / 换行等空白当分隔符；其它控制字符直接丢掉。
      return /\s/.test(c) ? " " : "";
    })
    .join("");
  const flat = cleaned.split(/\s+/).filter(Boolean).join(" ");
  const chars = Array.from(flat);
  return chars.length > RECENT_MAX_LEN ? chars.slice(0, RECENT_MAX_LEN).join("").trimEnd() : flat;
}

/** 去重用的折叠键：在 normalizeQuery 基础上去空格并转小写——"Rust  周刊" 与 "rust 周刊" 视为同一条。 */
export function recentNorm(q: string): string {
  return normalizeQuery(q).replace(/\s+/g, "").toLowerCase();
}

/** 解析设置里的 JSON。任何坏形状（不是数组、字段缺失、重复）都安静地丢掉，绝不抛错。 */
export function parseRecent(raw: string | null | undefined): RecentSearch[] {
  if (!raw) return [];
  let data: unknown;
  try {
    data = JSON.parse(raw);
  } catch {
    return [];
  }
  if (!Array.isArray(data)) return [];
  const seen = new Set<string>();
  const out: RecentSearch[] = [];
  for (const item of data) {
    if (!item || typeof item !== "object") continue;
    const o = item as Record<string, unknown>;
    const q = normalizeQuery(typeof o.q === "string" ? o.q : "");
    if (!q) continue;
    const norm = recentNorm(q);
    if (seen.has(norm)) continue;
    const at = typeof o.at === "number" && Number.isFinite(o.at) && o.at > 0 ? Math.floor(o.at) : 0;
    seen.add(norm);
    out.push({ q, norm, at });
    if (out.length >= RECENT_MAX) break;
  }
  return out;
}

/** 提交一条查询：空的忽略；已存在的挪到最前并刷新时间；超出上限的截掉。返回新数组，不改入参。 */
export function pushRecent(list: readonly RecentSearch[], raw: string, now: number): RecentSearch[] {
  const q = normalizeQuery(raw);
  if (!q) return list.slice();
  const norm = recentNorm(q);
  const rest = list.filter((x) => x.norm !== norm);
  return [{ q, norm, at: now }, ...rest].slice(0, RECENT_MAX);
}

/** 删掉一条（按 norm 比较）。 */
export function removeRecent(list: readonly RecentSearch[], norm: string): RecentSearch[] {
  return list.filter((x) => x.norm !== norm);
}

/** 存进设置表的就是这个字符串：带 norm / at，读回来时重算也不依赖它们。 */
export function serializeRecent(list: readonly RecentSearch[]): string {
  return JSON.stringify(list.map((x) => ({ q: x.q, at: x.at })));
}

/** 翻页时的去重合并：后端按「分数 → 时间 → key」排，翻页期间若库里有改动，已在列表里的 key 不能出现第二次。 */
export function mergePage<T extends { key: string }>(existing: readonly T[], page: readonly T[]): T[] {
  const seen = new Set(existing.map((x) => x.key));
  const out = existing.slice();
  for (const item of page) {
    if (seen.has(item.key)) continue;
    seen.add(item.key);
    out.push(item);
  }
  return out;
}

/** 这一页回来之后还能不能再翻：拿满了就认为后面可能还有（再翻一次若空，前端自然停住）；没拿满说明到底了。 */
export function hasMorePage(got: number, pageSize: number): boolean {
  return got >= pageSize && pageSize > 0;
}

/** 「已显示 N 条」的下一页提示：返回 null 表示没有下一页。 */
export function moreLabel(shown: number, total: number | null, loading: boolean): string | null {
  if (loading) return "加载中…";
  if (total !== null && shown >= total) return null;
  return `加载更多（已显示 ${shown}${total !== null ? ` / 共 ${total}` : ""} 条）`;
}
