// 速记嵌套文件夹的树形工具（v0.54）：把「parent_id 的平铺列表」变成可折叠的树、路径与移动目标。
//
// 纯函数、不碰 IPC / Vue，口径与 notes.rs 的 folder_move 对齐（最多 5 层），
// 可以用 node 直接跑断言（node helm/app/src/lib/folderTree.ts）。
//
// 口径：
// - 显示顺序：同一父级下按 (sort, id) 升序；顶层在前。
// - 父级缺失或指向自己时把该文件夹当作顶层显示（不丢行）；出现环（A→B→A）时环上的节点也按顶层兜底，
//   且遍历带 visited，保证不会死循环、每个文件夹最多出现一次。
// - 计数：count 只算直接挂在该文件夹里的速记（后端口径）；行的 noteTotal = 自己 + 所有后代之和，仅作展示。
// - 折叠状态只存文件夹 id 的数组（JSON），加载时过滤掉不存在的 id。

export interface FolderLike {
  id: number;
  name: string;
  parent_id: number | null;
  sort: number;
  count: number;
}

/** 与 notes.rs 的 MAX_FOLDER_DEPTH 一致：根是第 1 层。 */
export const MAX_FOLDER_DEPTH = 5;
export const PATH_SEP = ' › ';
/** setting 表里保存折叠数组的键。 */
export const COLLAPSED_KEY = 'notes.folders.collapsed';

export interface FolderRow<T extends FolderLike = FolderLike> {
  folder: T;
  /** 0 = 顶层，1 = 顶层的孩子…… */
  depth: number;
  /** 是否有直接子文件夹 */
  hasKids: boolean;
  /** 后代文件夹总数（不含自己） */
  descCount: number;
  /** 自己 + 后代的速记数之和 */
  noteTotal: number;
}

function order<T extends FolderLike>(folders: readonly T[]): T[] {
  return [...folders].sort((a, b) => a.sort - b.sort || a.id - b.id);
}

interface Kids<T extends FolderLike> {
  ids: Set<number>;
  kids: Map<number | null, T[]>;
}

function group<T extends FolderLike>(folders: readonly T[]): Kids<T> {
  const ids = new Set(folders.map((f) => f.id));
  const kids = new Map<number | null, T[]>();
  for (const f of order(folders)) {
    const raw = f.parent_id;
    const pid = raw != null && raw !== f.id && ids.has(raw) ? raw : null;
    const arr = kids.get(pid);
    if (arr) arr.push(f);
    else kids.set(pid, [f]);
  }
  return { ids, kids };
}

function subtreeOf<T extends FolderLike>(kids: Map<number | null, T[]>, id: number): T[] {
  const out: T[] = [];
  const seen = new Set<number>();
  const walk = (fid: number) => {
    const list = kids.get(fid);
    if (!list) return;
    for (const c of list) {
      if (seen.has(c.id)) continue;
      seen.add(c.id);
      out.push(c);
      walk(c.id);
    }
  };
  walk(id);
  return out;
}

/** 从根开始深度优先排出所有文件夹（不受折叠影响），每个文件夹恰好出现一次。 */
export function allRows<T extends FolderLike>(folders: readonly T[]): FolderRow<T>[] {
  const { ids, kids } = group(folders);
  const rows: FolderRow<T>[] = [];
  const visited = new Set<number>();
  const visit = (f: T, depth: number) => {
    if (visited.has(f.id)) return;
    visited.add(f.id);
    const direct = kids.get(f.id) ?? [];
    const subs = subtreeOf(kids, f.id);
    rows.push({
      folder: f,
      depth,
      hasKids: direct.length > 0,
      descCount: subs.length,
      noteTotal: f.count + subs.reduce((s, c) => s + c.count, 0),
    });
    for (const c of direct) visit(c, depth + 1);
  };
  const roots = kids.get(null) ?? [];
  for (const f of roots) visit(f, 0);
  // 兜底：环上的节点（谁的 parent 都在 ids 里，永远走不到 null）也按顶层显示。
  for (const f of order(folders)) {
    if (!visited.has(f.id) && ids.has(f.id)) visit(f, 0);
  }
  return rows;
}

/** 当前可见的行（折叠的文件夹不展开其孩子；文件夹自己仍可见）。 */
export function buildRows<T extends FolderLike>(folders: readonly T[], collapsed: readonly number[]): FolderRow<T>[] {
  const col = new Set(collapsed);
  const out: FolderRow<T>[] = [];
  const { kids } = group(folders);
  const all = allRows(folders);
  // allRows 已经是父在子前的先序；只要判断每个节点的任一祖先是否折叠即可。
  const parentOf = new Map<number, number | null>();
  for (const f of folders) {
    const raw = f.parent_id;
    parentOf.set(f.id, raw != null && raw !== f.id && folders.some((x) => x.id === raw) ? raw : null);
  }
  for (const r of all) {
    let hidden = false;
    let cur = parentOf.get(r.folder.id) ?? null;
    let guard = 0;
    while (cur != null && guard++ < 1024) {
      if (col.has(cur)) {
        hidden = true;
        break;
      }
      cur = parentOf.get(cur) ?? null;
    }
    if (!hidden) out.push(r);
  }
  void kids;
  return out;
}

/** 祖先 id（直接父级往上，不含自己；遇到环会停）。 */
export function ancestorIds(folders: readonly FolderLike[], id: number): number[] {
  const byId = new Map(folders.map((f) => [f.id, f]));
  const out: number[] = [];
  const seen = new Set<number>([id]);
  let cur = byId.get(id)?.parent_id ?? null;
  while (cur != null && !seen.has(cur)) {
    const p = byId.get(cur);
    if (!p) break;
    seen.add(cur);
    out.push(cur);
    cur = p.parent_id;
  }
  return out;
}

/** 从根到自己的路径（文件夹对象数组）；不存在的 id 返回空数组。 */
export function pathOf<T extends FolderLike>(folders: readonly T[], id: number): T[] {
  const byId = new Map(folders.map((f) => [f.id, f]));
  const me = byId.get(id);
  if (!me) return [];
  const anc = ancestorIds(folders, id).reverse();
  return [...anc.map((a) => byId.get(a)!), me];
}

/** 路径文字：工作 › 项目 › 周报；未知 id 返回空串。 */
export function pathLabel(folders: readonly FolderLike[], id: number): string {
  return pathOf(folders, id)
    .map((f) => f.name)
    .join(PATH_SEP);
}

/** 自己 + 所有后代的 id（遇到环会停）。 */
export function subtreeIds(folders: readonly FolderLike[], id: number): Set<number> {
  const out = new Set<number>([id]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const f of folders) {
      if (f.parent_id != null && out.has(f.parent_id) && !out.has(f.id)) {
        out.add(f.id);
        grew = true;
      }
    }
  }
  return out;
}

export interface MoveTarget {
  /** 新父级 id；null = 顶层。 */
  value: number | null;
  label: string;
  /** 是不是当前就在这个父级下 */
  current: boolean;
}

/** 「移动到…」下拉的选项：顶层 + 除自己与子孙外的所有文件夹（按树的先序，带路径）。 */
export function moveTargets(folders: readonly FolderLike[], id: number): MoveTarget[] {
  const me = folders.find((f) => f.id === id);
  if (!me) return [];
  const sub = subtreeIds(folders, id);
  const cur = me.parent_id ?? null;
  const out: MoveTarget[] = [{ value: null, label: '顶层（最外层）', current: cur === null }];
  for (const r of allRows(folders)) {
    if (sub.has(r.folder.id)) continue;
    out.push({ value: r.folder.id, label: pathLabel(folders, r.folder.id), current: cur === r.folder.id });
  }
  return out;
}

/** 解析存起来的折叠数组：宽松容错，只保留正整数 id（去重）。 */
export function parseCollapsed(raw: string | null | undefined): number[] {
  if (!raw) return [];
  try {
    const v = JSON.parse(raw);
    if (!Array.isArray(v)) return [];
    const out: number[] = [];
    for (const x of v) {
      if (typeof x === 'number' && Number.isInteger(x) && x > 0 && !out.includes(x)) out.push(x);
    }
    return out;
  } catch {
    return [];
  }
}

export function serializeCollapsed(ids: readonly number[]): string {
  const out: number[] = [];
  for (const x of ids) if (Number.isInteger(x) && x > 0 && !out.includes(x)) out.push(x);
  return JSON.stringify(out);
}

/** 折叠 / 展开一个文件夹（返回新数组，不改入参）。 */
export function toggleCollapsed(list: readonly number[], id: number): number[] {
  return list.includes(id) ? list.filter((x) => x !== id) : [...list, id];
}

/** 把某文件夹的所有祖先从折叠集合里去掉（新建子文件夹、移动后确保新位置可见）。 */
export function expandAncestors(folders: readonly FolderLike[], id: number, collapsed: readonly number[]): number[] {
  const anc = new Set(ancestorIds(folders, id));
  return collapsed.filter((x) => !anc.has(x));
}

/** 删掉不存在的文件夹 id（加载后清理折叠状态）。 */
export function pruneCollapsed(folders: readonly FolderLike[], collapsed: readonly number[]): number[] {
  const ids = new Set(folders.map((f) => f.id));
  return collapsed.filter((x) => ids.has(x));
}

// ── 自测（node helm/app/src/lib/folderTree.ts 直接跑；不依赖任何测试框架）───────────────
let checks = 0;
function assert(cond: unknown, msg: string): void {
  checks += 1;
  if (!cond) throw new Error('folderTree 自测失败：' + msg);
}
function eq<T>(got: T, want: T, msg: string): void {
  checks += 1;
  if (got !== want) throw new Error('folderTree 自测失败：' + msg + '（得到 ' + String(got) + '，期望 ' + String(want) + '）');
}
type F = FolderLike;
const F = (id: number, name: string, parent_id: number | null, sort: number, count = 0): F => ({ id, name, parent_id, sort, count });

{
  // 工作 > 项目A > 周报；工作 > 会议；个人 > 周报（不同父级同名）；资料
  const fs: F[] = [
    F(1, '工作', null, 1, 1),
    F(2, '项目A', 1, 1, 0),
    F(3, '周报', 2, 1, 2),
    F(4, '会议', 1, 2, 1),
    F(5, '个人', null, 2, 0),
    F(6, '周报', 5, 1, 3),
    F(7, '资料', null, 3, 0),
  ];
  const names = (rows: FolderRow<F>[]) => rows.map((r) => r.folder.id + ':' + r.depth).join(',');
  eq(names(allRows(fs)), '1:0,2:1,3:2,4:1,5:0,6:1,7:0', '全部行是父在前的先序');
  eq(names(buildRows(fs, [])), names(allRows(fs)), '没折叠时与全部行一致');
  eq(names(buildRows(fs, [1])), '1:0,5:0,6:1,7:0', '折叠工作隐藏整棵子树');
  eq(names(buildRows(fs, [2])), '1:0,2:1,4:1,5:0,6:1,7:0', '折叠项目A只隐藏周报');
  eq(names(buildRows(fs, [1, 5])), '1:0,5:0,7:0', '多级同时折叠');
  eq(names(buildRows(fs, [3])), names(allRows(fs)), '叶子没有孩子，折叠它不影响可见行');
  const rows = allRows(fs);
  const work = rows.find((r) => r.folder.id === 1)!;
  eq(work.hasKids, true, '工作有孩子');
  eq(work.descCount, 3, '工作有 3 个后代文件夹');
  eq(work.noteTotal, 4, '工作子树速记合计 = 自己 1 + 周报 2 + 会议 1');
  eq(rows.find((r) => r.folder.id === 5)!.noteTotal, 3, '个人合计只算自己的子树');
  eq(rows.find((r) => r.folder.id === 3)!.hasKids, false, '周报没有孩子');
  eq(rows.find((r) => r.folder.id === 2)!.noteTotal, 2, '项目A合计 = 周报 2');
  // 顺序按 sort 再 id，与输入顺序无关
  const shuffled = [...fs].reverse();
  eq(names(allRows(shuffled)), names(rows), '输入乱序不影响显示顺序');
}
{
  // 路径
  const fs: F[] = [F(1, '工作', null, 1), F(2, '项目A', 1, 1), F(3, '周报', 2, 1), F(5, '个人', null, 2), F(6, '周报', 5, 1)];
  eq(pathLabel(fs, 3), '工作 › 项目A › 周报', '三层路径');
  eq(pathLabel(fs, 6), '个人 › 周报', '同名文件夹按各自路径区分');
  eq(pathLabel(fs, 1), '工作', '顶层就是自己的名字');
  eq(pathLabel(fs, 999), '', '未知 id 返回空串');
  assert(pathOf(fs, 999).length === 0, '未知 id 路径为空');
  eq(pathOf(fs, 3).map((f) => f.id).join('>'), '1>2>3', 'pathOf 从根到自己');
}
{
  // 父级缺失 / 自指 / 环都按顶层兜底，且不死循环、每行只出现一次
  const fs: F[] = [F(1, '孤儿', 999, 1), F(2, '自指', 2, 2), F(3, 'A', 4, 3), F(4, 'B', 3, 4), F(5, '正常', null, 5)];
  const rows = allRows(fs);
  eq(rows.length, 5, '五个文件夹都出现一次');
  eq(rows.filter((r) => r.depth === 0).length, 4, '孤儿/自指按顶层显示，环上第一个节点兜底为顶层、另一个挂在它下面');
  eq(rows.find((r) => r.folder.id === 3)!.depth, 0, '环上的 A 兜底为顶层');
  eq(rows.find((r) => r.folder.id === 4)!.depth, 1, '环上的 B 作为 A 的孩子显示');
  eq(new Set(rows.map((r) => r.folder.id)).size, 5, '无重复行');
  eq(pathLabel(fs, 3), 'B › A', '环里的路径按祖先链走到重复为止');
  assert(subtreeIds(fs, 3).size >= 2, '环里的子树计算会停');
  eq(ancestorIds(fs, 2).length, 0, '自指不算自己的祖先');
  eq(names2(buildRows(fs, [1])), '1:0,2:0,5:0,3:0,4:1', '折叠孤儿不影响别人');
}
function names2(rows: FolderRow<F>[]): string {
  return rows.map((r) => r.folder.id + ':' + r.depth).join(',');
}
{
  // 移动目标：排除自己与子孙，标出当前位置，带路径
  const fs: F[] = [F(1, '工作', null, 1), F(2, '项目A', 1, 1), F(3, '周报', 2, 1), F(4, '会议', 1, 2), F(5, '个人', null, 2), F(6, '周报', 5, 1), F(7, '资料', null, 3)];
  const t1 = moveTargets(fs, 1);
  eq(t1.map((t) => String(t.value)).join(','), 'null,5,6,7', '工作的可选父级：顶层 + 非子孙的文件夹');
  eq(t1[0].label, '顶层（最外层）', '顶层选项文案');
  eq(t1[0].current, true, '工作现在就在顶层');
  eq(t1.find((t) => t.value === 5)!.current, false, '非当前父级不标 current');
  eq(t1.find((t) => t.value === 5)!.label, '个人', '选项带路径');
  eq(t1.find((t) => t.value === 6)!.label, '个人 › 周报', '深层选项用完整路径');
  const t3 = moveTargets(fs, 3);
  eq(t3.map((t) => String(t.value)).join(','), 'null,1,2,4,5,6,7', '叶子可移到任何别的文件夹或顶层');
  eq(t3.find((t) => t.value === 2)!.current, true, '周报现在的父级是 项目A');
  eq(t3[0].current, false, '周报不在顶层');
  eq(t3.filter((t) => t.current).length, 1, '只有一个当前位置');
  eq(moveTargets(fs, 999).length, 0, '未知文件夹没有选项');
  const t5 = moveTargets(fs, 5);
  eq(t5[0].current, true, '个人已在顶层');
  assert(!t5.some((t) => t.value === 5 || t.value === 6), '备选里没有自己和子孙');
  // 展开
  eq(expandAncestors(fs, 3, [1, 2, 5]).join(','), '5', '展开 周报 的所有祖先');
  eq(expandAncestors(fs, 1, [1, 2]).join(','), '1,2', '顶层没有祖先要展开');
  eq(expandAncestors(fs, 6, [5]).join(','), '', '展开 个人 会去掉 5');
}
{
  // 折叠状态的读写与容错
  eq(parseCollapsed(null).length, 0, 'null → 空');
  eq(parseCollapsed('').length, 0, '空串 → 空');
  eq(parseCollapsed('not json').length, 0, '坏 JSON → 空');
  eq(parseCollapsed('{"a":1}').length, 0, '不是数组 → 空');
  eq(parseCollapsed('[1,"2",-3,2,2,null,1.5,0]').join(','), '1,2', '只保留正整数并去重');
  eq(serializeCollapsed([2, 2, 1, -1, 0]), '[2,1]', '序列化去重保序');
  eq(parseCollapsed(serializeCollapsed([4, 2])).join(','), '4,2', '往返一致');
  eq(toggleCollapsed([1, 2], 1).join(','), '2', '折叠再点一次展开');
  eq(toggleCollapsed([2], 1).join(','), '2,1', '展开的文件夹加入折叠集合');
  eq(pruneCollapsed([F(1, 'a', null, 1)], [1, 2, 3]).join(','), '1', '清掉不存在的 id');
}
{
  // 层数：与后端 MAX_FOLDER_DEPTH 一致，第 5 层 depth=4
  const chain: F[] = [];
  for (let i = 1; i <= MAX_FOLDER_DEPTH; i++) chain.push(F(i, 'L' + i, i === 1 ? null : i - 1, 1));
  const rows = allRows(chain);
  eq(rows.map((r) => r.depth).join(','), '0,1,2,3,4', '五层链的深度');
  eq(rows[0].descCount, MAX_FOLDER_DEPTH - 1, '根的子树大小');
  eq(MAX_FOLDER_DEPTH, 5, '与 notes.rs 的层数上限一致');
}

console.log('folderTree: 全部自测通过（' + checks + ' 项断言）');
