// 待办排期（v0.44）：把带截止日的未完成待办摆进日历。
//
// 纯函数，不碰 IPC / Vue：日历的周视图全天条、月视图格子、排期面板共用同一套口径，
// 也能像 todoDate / focusStats 一样用 node 直接跑断言。
//
// 口径：
// - 「排期」就是待办自己的 due_at（截止时刻），不另开一张排期表——改期 = todo_update(due_at)。
// - 只有「未完成 + 有 due_at」的待办上日历；勾完成或清除日期，它就自动从日历上消失。
// - 排到某天：保留原本本地的时:分:秒，只换年月日；原本没有日期的，按 todoDate.parseTodo 里
//   「说了日子没说钟点」的约定排到当天 23:59 截止。
// - 归到哪一天一律按本地自然日的 'YYYY-MM-DD' 键比较，不拿时间戳加减 86400000 去猜。

export interface SchedTodo {
  id: number;
  title: string;
  done: boolean;
  due_at: number | null;
  priority?: number;
}

/** 带截止时刻的待办：due_at 一定存在，可放心参与日期运算。 */
export type DatedTodo<T extends SchedTodo = SchedTodo> = T & { due_at: number };

const pad = (n: number) => String(n).padStart(2, "0");

/** 本地自然日键 'YYYY-MM-DD'（补零；和日历里 date 输入框、ymd() 同一格式）。 */
export function todoDayKey(ts: number): string {
  const d = new Date(ts);
  return d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate());
}

function byWhen<T extends SchedTodo>(a: DatedTodo<T>, b: DatedTodo<T>): number {
  return a.due_at - b.due_at || (b.priority ?? 1) - (a.priority ?? 1) || a.id - b.id;
}

/** 会出现在日历上的待办：未完成且有日期。按截止时刻 → 优先级降序 → id 升序。 */
export function scheduledOf<T extends SchedTodo>(todos: readonly T[]): DatedTodo<T>[] {
  return todos.filter((t): t is DatedTodo<T> => !t.done && t.due_at !== null).sort(byWhen);
}

/** 按本地自然日分组：键是 todoDayKey；同一天内按截止时刻 → 优先级 → id。 */
export function groupTodosByDay<T extends SchedTodo>(todos: readonly T[]): Map<string, DatedTodo<T>[]> {
  const out = new Map<string, DatedTodo<T>[]>();
  for (const t of scheduledOf(todos)) {
    const k = todoDayKey(t.due_at);
    const arr = out.get(k);
    if (arr) arr.push(t);
    else out.set(k, [t]);
  }
  return out;
}

/** 某一天该出现的待办：传这一天里的任意时间戳（本地自然日）都行。 */
export function todosOnDay<T extends SchedTodo>(todos: readonly T[], day: number): DatedTodo<T>[] {
  const k = todoDayKey(day);
  return scheduledOf(todos).filter((t) => todoDayKey(t.due_at) === k);
}

/**
 * 排期核心：把一条待办排到 day 所在的本地自然日。
 * - prevDue 非空：保留它本地的时 / 分 / 秒（毫秒清零），只换年月日；
 * - prevDue 为空：当天 23:59:00 截止（与 todoDate.parseTodo「只说日子」一致）。
 */
export function rescheduleDue(prevDue: number | null, day: number): number {
  const target = new Date(day);
  const y = target.getFullYear();
  const m = target.getMonth();
  const d = target.getDate();
  if (prevDue === null) return new Date(y, m, d, 23, 59, 0, 0).getTime();
  const prev = new Date(prevDue);
  return new Date(y, m, d, prev.getHours(), prev.getMinutes(), prev.getSeconds(), 0).getTime();
}

/** 排期选择器的顺序：未完成的里，没排期的排前面（最需要安排），再按截止时刻、优先级、id。 */
export function pickOrder<T extends SchedTodo>(todos: readonly T[]): T[] {
  return todos
    .filter((t) => !t.done)
    .slice()
    .sort(
      (a, b) =>
        Number(a.due_at !== null) - Number(b.due_at !== null) ||
        (a.due_at ?? 0) - (b.due_at ?? 0) ||
        (b.priority ?? 1) - (a.priority ?? 1) ||
        a.id - b.id,
    );
}

/** 是否已经过了截止时刻（已完成的待办不算逾期）。 */
export function isOverdue(t: SchedTodo, now = Date.now()): boolean {
  return !t.done && t.due_at !== null && t.due_at < now;
}

/** 确认文案里的短日期：'12月22日'；不在今年时带年份。 */
export function prettyDay(day: number, now = Date.now()): string {
  const d = new Date(day);
  const y = d.getFullYear() !== new Date(now).getFullYear() ? d.getFullYear() + "年" : "";
  return y + (d.getMonth() + 1) + "月" + d.getDate() + "日";
}
