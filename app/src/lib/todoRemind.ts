// 待办提醒的纯函数（v0.45）：标签、色调、快捷延后时刻。
//
// 提醒时刻（todos.remind_at）与截止（due_at）是两件事：截止是「什么时候该做完」，
// 提醒是「什么时候叫我一声」。所以这里的标签永远带 HH:mm，不像 dueLabel 那样在 23:59 省略——
// 23:59 的提醒必须说清是 23:59。
//
// 全部是纯函数，好测（ARCHITECTURE §8：前端单测只测纯函数）。

import { dayDiff } from "./todoDate";

function clock(at: number): string {
  const d = new Date(at);
  return `${String(d.getHours()).padStart(2, "0")}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** 提醒标签：「今天 17:30」「明天 09:00」「昨天 21:00」「12-24 10:00」「2027-01-03 08:00」。空就是空。 */
export function remindLabel(at: number | null, base = Date.now()): string {
  if (at === null) return "";
  const d = new Date(at);
  const hm = clock(at);
  const diff = dayDiff(at, base);
  if (diff === 0) return `今天 ${hm}`;
  if (diff === 1) return `明天 ${hm}`;
  if (diff === -1) return `昨天 ${hm}`;
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  if (d.getFullYear() === new Date(base).getFullYear()) return `${mm}-${dd} ${hm}`;
  return `${d.getFullYear()}-${mm}-${dd} ${hm}`;
}

/** 徽标色调：已完成变暗；一小时内（或已过点）用琥珀色提醒「快到了」；其余用默认青色。 */
export function remindTone(at: number, done: boolean, base = Date.now()): "dim" | "soon" | "" {
  if (done) return "dim";
  if (at - base <= 3_600_000) return "soon";
  return "";
}

export type SnoozeKind = "hour" | "morning";

/** 快捷延后：一小时后（秒归零，免得响在一分钟中间）；或明天早上 09:00。 */
export function snoozeAt(kind: SnoozeKind, base = Date.now()): number {
  if (kind === "hour") {
    const d = new Date(base + 3_600_000);
    d.setSeconds(0, 0);
    return d.getTime();
  }
  const d = new Date(base);
  d.setDate(d.getDate() + 1);
  d.setHours(9, 0, 0, 0);
  return d.getTime();
}
