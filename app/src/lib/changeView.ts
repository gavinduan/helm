// 变更面板的展示口径（v0.83）：哪些行还能撤、标签怎么读、长 diff 怎么收。
//
// 这些判断原先散在 ChangePanel.vue 的模板里。抽出来有两个原因：
//   1. 真机验收要求「回滚后的行带删除线、标签变灰、按钮变已回滚」——口径得能单独测；
//   2. 一次写 800 行时 diff 全铺开会把 540px 的面板撑成一条瀑布，折叠策略写成纯函数。
//
// 注意：这里不判断「diff 空不空」——退完 diff 为空是后端口径（changes.rs 在回滚时
// 把 undo_token.diff 清空并回传），前端只如实渲染数组：空数组 = 没有差异。

export interface DiffLine {
  kind: string;
  text: string;
}

export interface ChangeLike {
  id: number;
  undoable: boolean;
  undone_at: number | null;
  diff?: DiffLine[] | null;
  summary?: string;
}

/** 面板里一行最多铺多少条 diff。超出部分收成一行「…还有 N 行」。 */
export const DIFF_MAX_LINES = 200;

/** 还能不能按「回滚这一处」。已回滚过的、不可撤销的都不行。 */
export function canUndo(c: Pick<ChangeLike, 'undoable' | 'undone_at'>): boolean {
  return !!c.undoable && c.undone_at == null;
}

export function isReverted(c: Pick<ChangeLike, 'undone_at'>): boolean {
  return c.undone_at != null;
}

/** 行尾的小章：已回滚优先于可撤销/不可撤销（§15.2 不撒谎）。 */
export function tagText(c: Pick<ChangeLike, 'undoable' | 'undone_at'>): string {
  if (isReverted(c)) return '已回滚';
  return c.undoable ? '可撤销' : '不可撤销';
}

/** 展开行 meta 右侧的动作：还能撤给按钮，退过的写「已回滚」，不可撤销的写「只留痕」。 */
export function metaAction(c: Pick<ChangeLike, 'undoable' | 'undone_at'>): 'undo' | 'did' | 'keep' {
  if (canUndo(c)) return 'undo';
  return isReverted(c) ? 'did' : 'keep';
}

/** 行首符号：增行 +、删行 −、上下文留空。符号由面板画，正文不带前缀（避免「+ + 标题」）。 */
export function signOf(kind: string): string {
  if (kind === 'add') return '+';
  if (kind === 'del') return '−';
  return ' ';
}

export interface FoldedDiff {
  lines: DiffLine[];
  /** 被收起来的行数（0 = 没收）。 */
  more: number;
  /** 整个 diff 一共几行（折叠前）。 */
  total: number;
  added: number;
  removed: number;
}

/** 纯增删计数：只数 add / del，ctx 不算。 */
export function diffStat(diff: DiffLine[]): { added: number; removed: number } {
  let added = 0;
  let removed = 0;
  for (const l of diff) {
    if (l.kind === 'add') added += 1;
    else if (l.kind === 'del') removed += 1;
  }
  return { added, removed };
}

/** 长 diff 折叠：保留前 max 行，其余计数；max 至少 1。 */
export function foldDiff(diff: DiffLine[] | null | undefined, max = DIFF_MAX_LINES): FoldedDiff {
  const all = Array.isArray(diff) ? diff : [];
  const cap = Math.max(1, Math.floor(max));
  const st = diffStat(all);
  if (all.length <= cap) return { lines: all.slice(), more: 0, total: all.length, ...st };
  return { lines: all.slice(0, cap), more: all.length - cap, total: all.length, ...st };
}

/** 回滚后 diff 为空时的占位句（不拿旧摘要冒充差异）。 */
export function emptyDiffText(c: Pick<ChangeLike, 'undone_at' | 'summary'>): string {
  return isReverted(c) ? '已还原 · 这里和改动前一模一样' : (c.summary || '');
}

export interface GroupLike extends ChangeLike { task_id: number | null }

/** 一组的可撤数：只数还能撤的（已回滚的不算，不可撤销的不算）。 */
export function groupUndoableN(rows: ChangeLike[]): number {
  return rows.reduce((n, r) => n + (canUndo(r) ? 1 : 0), 0);
}

/** 整组撤销按钮的文案：N 是这一组还站着的处数。 */
export function wholeLabel(n: number): string {
  return `整组撤销 · 退回这一轮的 ${n} 处`;
}

// ---------------------------------------------------------------- 自测
declare const process: { argv: string[] } | undefined;
if (typeof process !== "undefined" && process.argv[1] && process.argv[1].replace(/\\/g, '/').endsWith('changeView.ts')) {
  let checks = 0;
  const eq = (a: unknown, b: unknown, why: string) => {
    checks += 1;
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${why}: 期望 ${JSON.stringify(b)}，实际 ${JSON.stringify(a)}`);
  };
  const row = (o: Partial<ChangeLike>): ChangeLike => ({ id: 1, undoable: true, undone_at: null, ...o });

  eq(canUndo(row({})), true, '站着可撤');
  eq(canUndo(row({ undone_at: 5 })), false, '撤过的不能再撤');
  eq(canUndo(row({ undoable: false })), false, '不可撤销的没按钮');
  eq(canUndo(row({ undoable: false, undone_at: 1 })), false, '只留痕的不会变已回滚');
  eq(isReverted(row({})), false, '没撤过');
  eq(isReverted(row({ undone_at: 1 })), true, '撤过');
  eq(tagText(row({})), '可撤销', '可撤章');
  eq(tagText(row({ undoable: false })), '不可撤销', '不可撤章');
  eq(tagText(row({ undone_at: 1 })), '已回滚', '已回滚章优先');
  eq(tagText(row({ undoable: false, undone_at: 1 })), '已回滚', '不可撤销行被撤后也是已回滚');
  eq(metaAction(row({})), 'undo', '还能撤');
  eq(metaAction(row({ undone_at: 1 })), 'did', '退过了');
  eq(metaAction(row({ undoable: false })), 'keep', '只留痕');
  eq(signOf('add'), '+', '增');
  eq(signOf('del'), '−', '删');
  eq(signOf('ctx'), ' ', '上下文');
  eq(signOf('weird'), ' ', '未知 kind 当上下文');

  const mk = (n: number) => Array.from({ length: n }, (_, i) => ({ kind: i === 0 ? 'del' : i === 1 ? 'add' : 'ctx', text: 'L' + i }));
  eq(diffStat(mk(5)), { added: 1, removed: 1 }, '计数只认 add/del');
  eq(diffStat([]), { added: 0, removed: 0 }, '空 diff 计数 0');
  const small = foldDiff(mk(3), 5);
  eq(small.lines.length, 3, '不超上限全留');
  eq(small.more, 0, '不超上限不折叠');
  eq(small.total, 3, '总数如实');
  eq(small.added, 1, '计数保留');
  eq(small.removed, 1, '计数保留');
  const big = foldDiff(mk(10), 4);
  eq(big.lines.length, 4, '截到上限');
  eq(big.more, 6, '收起 6 行');
  eq(big.total, 10, '总数仍是 10');
  eq([big.added, big.removed], [1, 1], '折叠不影响计数');
  eq(big.lines.map((l) => l.text), ['L0', 'L1', 'L2', 'L3'], '留前几行');
  eq(foldDiff(mk(5), 5).more, 0, '刚好等于上限不折叠');
  eq(foldDiff(mk(5), 0).lines.length, 1, '上限至少 1');
  eq(foldDiff(mk(5), 0).more, 4, '上限 1 时收 4');
  eq(foldDiff(null).lines, [], 'null diff 当空');
  eq(foldDiff(undefined).more, 0, 'undefined diff 当空');
  eq(foldDiff(mk(DIFF_MAX_LINES)).more, 0, '默认上限内不折');
  eq(foldDiff(mk(DIFF_MAX_LINES + 1)).more, 1, '默认上限外收 1');
  eq(foldDiff([]).total, 0, '空数组');

  eq(emptyDiffText(row({ undone_at: 1, summary: '覆盖了 a' })), '已还原 · 这里和改动前一模一样', '回滚后不拿旧摘要冒充差异');
  eq(emptyDiffText(row({ summary: '新建了 a' })), '新建了 a', '没回滚且没 diff 时用摘要');
  eq(emptyDiffText(row({})), '', '都没有时为空串');
  eq(groupUndoableN([row({}), row({ undone_at: 1 }), row({ undoable: false }), row({}), row({ undoable: false })]), 2, '一组只数还能撤的');
  eq(groupUndoableN([]), 0, '空组 0');
  eq(wholeLabel(3), '整组撤销 · 退回这一轮的 3 处', '整组文案');
  eq(wholeLabel(1), '整组撤销 · 退回这一轮的 1 处', '整组文案单数');
  console.log(`changeView: 全部自测通过（${checks} 项断言）`);
}
