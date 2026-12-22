// 恢复窗（v0.75）：收尾（done / handoff / failed）的任务只在 24 小时内还占着「此刻」。
//
// 规格：AGENT §14.3 / PRODUCT §19.5「中断的任务在 24 小时内可以从卡片恢复，超过后出现在最近任务里」、
// ARCHITECTURE §24（archive 只认三种终态）。这里做成纯函数，卡片、抽屉、后端测试对同一套数。
//
// 约定：后端 agent::list（→ agent_recent）只回「在跑 / 等人 / 24 小时内收尾」的顶层任务；
// 超过 24 小时的终态只出现在 agent_archive（最近任务面板）里，从那儿仍可「接着做」。

/** 收尾后的恢复窗：24 小时。与后端 agent::ARCHIVE_TTL_MS 同一个数。 */
export const RESUME_TTL_MS = 24 * 3600 * 1000;
/** 用户主动叫停（卡片「停止」/ 等待中「中断」/ Ctrl+.）时后端写进最后一条 result 的那句话。 */
export const STOP_MARK = "你叫停了，就这样";
/** 关窗 / 崩溃后重启，后端 recover() 把上一轮 running 收成 paused（v0.96）时写的那句话（AGENT §14.3「重启 running 视为 paused」）。 */
export const RECOVER_MARK = "上次关窗时这一轮被打断了，停在原地。接着说一句就重新开始。";

export type ResumeStatus = "planning" | "acting" | "waiting" | "done" | "handoff" | "failed" | "paused" | "idle" | string;

/** 收尾态（v0.96 起含暂停态 paused，AGENT §14.3）：之外都算「没做完」（还在跑、等审批、等回答），无论多久都不沉。 */
export function resumeClosed(status: string): boolean {
  return status === "done" || status === "handoff" || status === "failed" || status === "paused";
}

/** 恢复窗过了没有：以任务最后一次更新（收尾那一刻）为起点，满 24 小时即过期。 */
export function resumeExpired(updatedAt: number, now: number): boolean {
  return now - updatedAt >= RESUME_TTL_MS;
}

/** 离恢复窗关上还剩多久（毫秒）。已过期或时钟回拨都按 0。 */
export function resumeLeftMs(updatedAt: number, now: number): number {
  return Math.max(0, updatedAt + RESUME_TTL_MS - now);
}

/** 该不该从卡片 / 抽屉的「此刻」沉下去：已经收尾，而且过了 24 小时。 */
export function resumeSunk(status: string, updatedAt: number, now: number): boolean {
  return resumeClosed(status) && resumeExpired(updatedAt, now);
}

/** 卡片上能不能给「接着做」：只有停住的（failed / handoff / paused）且还在 24 小时内。 */
export function canResumeOnCard(status: string, updatedAt: number, now: number): boolean {
  return (status === "failed" || status === "handoff" || status === "paused") && !resumeExpired(updatedAt, now);
}

/** 剩余时间说人话：不足 1 小时精确到分（至少 1 分钟），满 1 小时每 5 分钟一档向下取（与回来块同一套取整）。 */
export function resumeLeftText(ms: number): string {
  if (!(ms > 0)) return "0 分钟";
  const raw = Math.floor(ms / 60_000);
  const mins = raw < 60 ? Math.max(1, raw) : Math.floor(raw / 5) * 5;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  if (h === 0) return m + " 分钟";
  if (m === 0) return h + " 小时";
  return h + " 小时 " + m + " 分";
}

/** 中断的原因：用户点「停止 / 中断 / Ctrl+.」写的是 STOP_MARK；关窗 / 崩溃后 recover() 写的是 RECOVER_MARK。
 *  预算耗尽的 handoff、显式交回都不算——它们仍走完成牌「交给你了」。 */
export type ResumeCause = "stop" | "recover";
export function resumeCause(status: string, events: { kind: string; summary: string }[]): ResumeCause | null {
  if (status !== "handoff" && status !== "paused") return null;
  const results = events.filter((e) => e.kind === "result");
  const last = results[results.length - 1];
  if (!last) return null;
  if (last.summary === STOP_MARK) return "stop";
  if (last.summary === RECOVER_MARK) return "recover";
  return null;
}

/** 这一轮是不是「被叫停 / 被打断」的：停住态（handoff 交回 / paused 暂停），且最后一条 result 是叫停那句或关窗重启的 recover 那句。 */
export function wasInterrupted(status: string, events: { kind: string; summary: string }[]): boolean {
  return resumeCause(status, events) !== null;
}

/** 恢复条副行：说清停在第几步、已完成几步、还剩多久。过期后只说过期。 */
export function resumeSubline(step: number, updatedAt: number, now: number, cause: ResumeCause = "stop"): string {
  const left = resumeLeftMs(updatedAt, now);
  if (left <= 0) return "恢复窗已过 · 已沉进「最近任务」";
  const n = Math.max(0, Math.floor(step));
  const head = cause === "recover" ? "上次关窗打断了" : "你叫停了";
  return head + " · 停在第 " + (n + 1) + " 步 · 已完成 " + n + " 步，不用重来 · 还能接着做 " + resumeLeftText(left);
}

// ---- 自测（v0.75）——node helm/app/src/lib/resume.ts ----
declare const process: { argv: string[] } | undefined;
const resumeArgv = typeof process !== "undefined" && process.argv ? process.argv[1] : "";
if (resumeArgv && /resume\.(ts|js|mjs)$/.test(resumeArgv.replace(/\\/g, "/"))) {
  let ok = 0;
  const eq = (a: unknown, b: unknown, name: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error("resume 自测失败：" + name + " → 得到 " + JSON.stringify(a) + "，应为 " + JSON.stringify(b));
    ok += 1;
  };
  const H = 3600_000;
  const now = 1_800_000_000_000;
  eq(RESUME_TTL_MS, 24 * H, "恢复窗 24 小时");
  eq(resumeClosed("planning"), false, "在跑不算收尾");
  eq(resumeClosed("waiting"), false, "等人不算收尾");
  eq(resumeClosed("done") && resumeClosed("handoff") && resumeClosed("failed"), true, "三种终态");
  eq(resumeClosed("paused"), true, "v0.96：暂停态 paused 也收尾（恢复窗 24 小时）");
  eq(resumeSunk("paused", now - 24 * H, now), true, "暂停满 24 小时沉下去");
  eq(resumeSunk("paused", now - 23 * H, now), false, "刚暂停的还在");
  eq(canResumeOnCard("paused", now - H, now), true, "暂停 1 小时内卡片可接着做");
  eq(canResumeOnCard("paused", now - 24 * H, now), false, "暂停满 24 小时不再给接着做");
  eq(resumeExpired(now - 24 * H + 1, now), false, "差 1 毫秒满 24 小时还在窗内");
  eq(resumeExpired(now - 24 * H, now), true, "正好 24 小时算过期");
  eq(resumeExpired(now - 25 * H, now), true, "25 小时过期");
  eq(resumeExpired(now + 5 * H, now), false, "时钟回拨不算过期");
  eq(resumeLeftMs(now - 23 * H, now), H, "还剩 1 小时");
  eq(resumeLeftMs(now - 25 * H, now), 0, "过期剩 0");
  eq(resumeLeftMs(now - H, now), 23 * H, "收尾 1 小时后还剩 23 小时");
  eq(resumeSunk("done", now - 25 * H, now), true, "旧完成的沉下去");
  eq(resumeSunk("handoff", now - 24 * H, now), true, "旧中断的沉下去");
  eq(resumeSunk("failed", now - 24 * H, now), true, "旧失败的沉下去");
  eq(resumeSunk("done", now - 23 * H, now), false, "新完成的还在");
  eq(resumeSunk("waiting", now - 72 * H, now), false, "等回答的不沉，多久都等");
  eq(resumeSunk("planning", now - 72 * H, now), false, "在跑的不沉");
  eq(canResumeOnCard("handoff", now - H, now), true, "中断 1 小时内卡片可接着做");
  eq(canResumeOnCard("failed", now - 23 * H, now), true, "失败 23 小时内卡片可接着做");
  eq(canResumeOnCard("handoff", now - 25 * H, now), false, "超过 24 小时卡片不再给接着做");
  eq(canResumeOnCard("done", now - H, now), false, "做完的不需要接着做");
  eq(canResumeOnCard("planning", now, now), false, "还在跑不用接着做");
  eq(resumeLeftText(0), "0 分钟", "零");
  eq(resumeLeftText(-5), "0 分钟", "负数");
  eq(resumeLeftText(30_000), "1 分钟", "不足一分钟也算 1 分钟");
  eq(resumeLeftText(45 * 60_000 + 20_000), "45 分钟", "不足 1 小时精确到分");
  eq(resumeLeftText(H), "1 小时", "整小时");
  eq(resumeLeftText(H + 3 * 60_000), "1 小时", "满 1 小时按 5 分钟档向下取：1 小时 3 分 → 1 小时");
  eq(resumeLeftText(H + 7 * 60_000), "1 小时 5 分", "1 小时 7 分 → 1 小时 5 分");
  eq(resumeLeftText(23 * H + 59 * 60_000), "23 小时 55 分", "接近 24 小时");
  const ev = (id: number, kind: string, summary: string) => ({ id, kind, summary });
  {
    const evs = [ev(1, "router", "收到，开始规划"), ev(2, "approval", "待确认"), ev(3, "result", STOP_MARK)];
    eq(wasInterrupted("handoff", evs), true, "叫停的 handoff 是中断");
    eq(wasInterrupted("handoff", [ev(1, "router", "x"), ev(2, "result", "预算用完了")]), false, "预算交回不算中断");
    eq(wasInterrupted("handoff", [ev(1, "result", "做完了"), ev(2, "result", STOP_MARK)]), true, "以最后一条 result 为准");
    eq(wasInterrupted("paused", [ev(1, "result", STOP_MARK)]), true, "v0.96：paused + 叫停那句算停住了");
    eq(wasInterrupted("paused", [ev(1, "result", RECOVER_MARK)]), true, "v0.96：paused + 关窗那句算被打断");
    eq(wasInterrupted("paused", [ev(1, "result", "别的原因")]), false, "paused 但最后一句不是叫停/关窗不算");
    eq(resumeCause("paused", [ev(1, "result", STOP_MARK)]), "stop", "paused 叫停原因");
    eq(resumeCause("paused", [ev(1, "result", RECOVER_MARK)]), "recover", "paused 关窗原因");
    eq(wasInterrupted("done", [ev(1, "result", STOP_MARK)]), false, "状态不是 handoff/paused 不算");
    eq(wasInterrupted("failed", [ev(1, "result", STOP_MARK)]), false, "失败不算中断");
    eq(wasInterrupted("handoff", []), false, "没有结果不算");
    eq(wasInterrupted("handoff", [ev(1, "router", "x"), ev(2, "result", RECOVER_MARK)]), true, "关窗重启的 recover 手制动也算被打断");
    eq(wasInterrupted("handoff", [ev(1, "result", RECOVER_MARK), ev(2, "result", "别的")]), false, "仍以最后一条 result 为准");
  eq(resumeCause("handoff", [ev(1, "result", STOP_MARK)]), "stop", "叫停原因");
  eq(resumeCause("handoff", [ev(1, "result", RECOVER_MARK)]), "recover", "关窗打断原因");
  eq(resumeCause("failed", [ev(1, "result", STOP_MARK)]), null, "失败没有中断原因");
  }
  eq(resumeSubline(3, now - 2 * H, now), "你叫停了 · 停在第 4 步 · 已完成 3 步，不用重来 · 还能接着做 22 小时", "副行：停在第几步 + 已完成 + 剩余");
  eq(resumeSubline(0, now - 10 * 60_000, now, "recover"), "上次关窗打断了 · 停在第 1 步 · 已完成 0 步，不用重来 · 还能接着做 23 小时 50 分", "副行：关窗打断");
  eq(resumeSubline(0, now - 24 * H, now), "恢复窗已过 · 已沉进「最近任务」", "副行：过期");
  console.log("resume: 全部自测通过（" + ok + " 项断言）");
}
