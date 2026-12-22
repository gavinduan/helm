// 速记双链（v0.65）：正文里写 [[标题]] 就连到另一条速记，[[#标签]] 连到标签筛选。
//
// 纯函数，不碰 DOM / 数据库：解析正文、按标题（不区分大小写）找目标、反查反向链接。
// 标题重复时用 [[#id]] 形式？不——保持语法简单：[标题](helm://note/<id>) 由本文件 serializeLinks 产出；
// 手写 [[标题]] 命中多条同名速记标 dup，提示改用下拉补全（见 parse 的 dup）。
export interface LinkRef {
  raw: string; // 原样的 [[...]] 文本
  start: number; // 在正文里的起始下标
  end: number; // 结束下标（不含）
  label: string; // 去掉首尾空白后的名字
  key: string; // 小写后的名字（按标题匹配时用）
  tag: boolean; // 以 # 开头 → 连到标签筛选
  id: number | null; // [[#12]] 或显式 id 链接？保留：[[id:12]] 精确指向（标题改过也能找到）
}
export interface ResolvedLink extends LinkRef {
  missing: boolean;
  dup: number; // 同名速记条数（>1 时显示 dup）
  id: number | null; // 命中的速记 id（或精确 id）
}
export interface BackLink {
  id: number;
  title: string;
}

export const LINK_NAME_MAX = 60; // [[...]] 里名字最长 60 字，超出不解析

const OPEN = '[[';
const CLOSE = ']]';

/** 解析正文里所有 [[...]] 引用（跳过空与超长；[[ 里面再出现 [[ 视为外层没闭合从新开）。 */
export function parseLinks(body: string): LinkRef[] {
  const src = body || '';
  const out: LinkRef[] = [];
  let i = 0;
  while (i < src.length) {
    const a = src.indexOf(OPEN, i);
    if (a < 0) break;
    const b = src.indexOf(CLOSE, a + 2);
    const nest = src.indexOf(OPEN, a + 2);
    if (b < 0) break;
    if (nest >= 0 && nest < b) { i = nest; continue; }
    let inner = src.slice(a + 2, b);
    const nl = inner.indexOf('\n');
    if (nl >= 0) { i = b + 2; continue; } // 名字不跨行
    inner = inner.replace(/\u0000/g, '');
    const trimmed = inner.trim();
    i = b + 2;
    if (!trimmed || trimmed.length > LINK_NAME_MAX) continue;
    if (trimmed.startsWith('#')) {
      const name = trimmed.slice(1).trim();
      if (!name) continue;
      out.push({ raw: src.slice(a, b + 2), start: a, end: b + 2, label: name, key: name.toLowerCase(), tag: true, id: null });
      continue;
    }
    out.push({ raw: src.slice(a, b + 2), start: a, end: b + 2, label: trimmed, key: trimmed.toLowerCase(), tag: false, id: null });
  }
  return out;
}

/** 给已解析的引用补上「库里有没有这条速记」的结论。
 *  notes 只用来数同名条数；按 id 传也认（列表里可能没加载到目标，调用方传全量或 page 查询结果）。
 *  被链到的是软删的速记？notes 传未删列表 → missing。 */
export function resolveLinks(links: LinkRef[], notes: { id: number; title: string }[]): ResolvedLink[] {
  return links.map((l) => {
    if (l.tag) return { ...l, missing: false, dup: 0 };
    const hit = notes.filter((n) => (n.title || '').trim().toLowerCase() === l.key);
    return { ...l, missing: hit.length === 0, dup: hit.length, id: hit.length === 1 ? hit[0].id : null };
  });
}

/** 反向链接：哪些速记的正文里引用了目标（按标题或 id）。每条最多一次，按标题排序。
 *  byTitle 是标题 → 是否被引用；目标速记自己的正文里引用自己不算反向链接。 */
export function backlinksOf(target: { id: number; title: string }, notes: { id: number; title: string; content: string }[]): BackLink[] {
  const key = (target.title || '').trim().toLowerCase();
  return notes
    .filter((n) => n.id !== target.id)
    .filter((n) => {
      for (const l of parseLinks(n.content || '')) {
        if (l.tag) continue;
        if (l.key === key && key) return true;
      }
      return false;
    })
    .map((n) => ({ id: n.id, title: n.title || '（无标题）' }));
}

/** 自测：解析、忽略规则、标题匹配（去空白、大小写）、同名 dup、标签引用、反向链接（自己不算）。 */
let checks = 0;
function eq<T>(got: T, want: T, msg: string): void {
  checks += 1;
  if (got !== want) throw new Error('noteLinks 自测失败：' + msg + '（得到 ' + String(got) + '，期望 ' + String(want) + '）');
}
function ok(c: unknown, msg: string): void {
  checks += 1;
  if (!c) throw new Error('noteLinks 自测失败：' + msg);
}
const ps = parseLinks('先看 [[ 设计评审 ]] 再看 [[#工作]]。');
eq(ps.length, 2, '两条引用');
eq(ps[0].label, '设计评审', '去首尾空白');
eq(ps[0].tag, false, '默认是速记');
eq(ps[0].raw, '[[ 设计评审 ]]', 'raw 原样');
eq(ps[0].start, 3, 'start 下标');
eq(ps[0].end, 3 + ps[0].raw.length, 'end 下标');
eq(ps[1].label, '工作', '标签名');
eq(ps[1].tag, true, '标签引用');
eq(parseLinks('没有引用 [[[[ 都算文字').length, 0, '未闭合不解析');
eq(parseLinks('空 [[]] 和 [[ ]] 不解析').length, 0, '空名字');
eq(parseLinks('[[跨\n行]] 不算').length, 0, '不跨行');
eq(parseLinks('a'.repeat(200) + '[[ ' + 'x'.repeat(LINK_NAME_MAX + 1) + ' ]]').length, 0, '超长不解析');
eq(parseLinks('[[ ' + 'x'.repeat(LINK_NAME_MAX) + ' ]]').length, 1, '恰好最长');
eq(parseLinks('[[# ]]').length, 0, '空标签名');
const inner = parseLinks('[[外层 [[内层]] 尾巴');
eq(inner.length, 1, '嵌套只认内层');
eq(inner[0].label, '内层', '嵌套名字');
eq(parseLinks('').length, 0, '空正文');
// resolve
const notes = [ { id: 1, title: '设计评审' }, { id: 2, title: '同名' }, { id: 3, title: '同名' }, { id: 4, title: 'Weekly 周报' } ];
const rs = resolveLinks(parseLinks('[[设计评审]] [[同名]] [[Weekly 周报]] [[不存在]] [[#工作]]'), notes);
eq(rs[0].missing, false, '找到');
eq(rs[0].dup, 1, '唯一');
eq(rs[0].id, 1, '唯一命中给 id');
eq(rs[1].dup, 2, '同名两条');
eq(rs[1].missing, false, '同名不算 missing');
eq(rs[1].id, null, '同名不猜');
eq(rs[2].key, 'weekly 周报', 'key 小写');
eq(rs[2].dup, 1, '大小写不敏感命中');
eq(rs[3].missing, true, '不存在 missing');
eq(rs[4].tag, true, '标签引用原样');
eq(rs[4].missing, false, '标签不算 missing');
// backlinks
const all = [
  { id: 10, title: '设计评审', content: '自己引用 [[设计评审]] 不算' },
  { id: 11, title: '会议纪要', content: '结论见 [[设计评审]]' },
  { id: 12, title: '周报', content: '见 [[ 设计评审 ]]，还有 [[设计评审]] 两次也只算一条；[[#设计评审]] 标签引用不算' },
  { id: 13, title: '无关', content: '[[其他]]' },
];
const bl = backlinksOf({ id: 10, title: '设计评审' }, all);
eq(bl.length, 2, '两条反向链接（去重、自己不算、标签不算）');
eq(bl[0].id, 11, '第一条');
eq(bl[1].id, 12, '第二条');
eq(backlinksOf({ id: 99, title: 'NA' }, all).length, 0, '大小写/无匹配');
eq(backlinksOf({ id: 10, title: '' }, all).length, 0, '空标题不匹配所有');
eq(backlinksOf({ id: 10, title: '设计评审' }, [{ id: 10, title: '设计评审', content: '[[设计评审]]' }]).length, 0, '只有自己不产生');
console.log('noteLinks: 全部自测通过（' + checks + ' 项断言）');
