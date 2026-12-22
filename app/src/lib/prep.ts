// 会前准备（v0.90）：把后端已有的「事件前 15 分钟起一轮 pre-meeting 任务」表面化。
// 这里只有纯函数：首屏时钟卡的下一项/倒计时/进度、任务归因、通知章与触发文案的中文名。
// 后端 sched::meeting_due 的窗口是 (now, now+15min]；本文件 MEETING_LEAD_MIN 与它同一个数。

/** 会前多久开始准备（分钟）。与 sched.rs 的 MEETING_LEAD_MIN、skills.rs 的 pre-meeting when 同口径。 */
export const MEETING_LEAD_MIN = 15;
export const MEETING_LEAD_MS = MEETING_LEAD_MIN * 60_000;
/** 时钟卡底部进度条的前瞻窗：离开始还有一小时起条子开始长，到点长满。 */
export const NEXT_WINDOW_MS = 60 * 60_000;

export interface PrepEvent {
  id: number;
  title: string;
  start_at: number;
  end_at: number;
  all_day: boolean;
  category?: string | null;
  note?: string | null;
}

export interface PrepTask {
  id: number;
  goal: string;
  trigger?: string | null;
  skill?: string | null;
  status: string;
  created_at: number;
  end_at?: number;
  updated_at?: number;
}

function pad2(n: number): string {
  return String(n).padStart(2, "0");
}

/** 本地当天 00:00 的时间戳。 */
export function startOfLocalDay(ms: number): number {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** 首屏「下一项」的取数上限：今天与明天的末尾（本地时间）。跨过明天零点就不再展示。 */
export function nextHorizonEnd(now: number): number {
  const d = new Date(now);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + 2).getTime();
}

/** 下一场：还没开始、不是全天的日程里开始最早的那一场。events 的顺序无关。 */
export function nextEvent<T extends PrepEvent>(events: T[], now: number): T | null {
  let best: T | null = null;
  for (const e of events) {
    if (e.all_day || !(e.start_at > now)) continue;
    if (!best || e.start_at < best.start_at) best = e;
  }
  return best;
}

export function clockOf(ms: number): string {
  const d = new Date(ms);
  return pad2(d.getHours()) + ":" + pad2(d.getMinutes());
}

/** 下一项的小标题：『下一项 · 10:30』；明天的带『明天』。 */
export function nextWhenLabel(ev: PrepEvent, now: number): string {
  const tomorrow = startOfLocalDay(ev.start_at) > startOfLocalDay(now);
  return `下一项 · ${tomorrow ? "明天 " : ""}${clockOf(ev.start_at)}`;
}

const CAT_LABEL: Record<string, string> = { work: "工作", personal: "个人", reminder: "提醒" };

export function categoryLabel(c?: string | null): string {
  return CAT_LABEL[c ?? ""] ?? "日程";
}

/** 标题右边的副行：优先取备注第一行（原型里放的是地点/组织，真身的日程只有备注），没有就退到分类。 */
export function eventSub(ev: PrepEvent): string {
  const note = (ev.note ?? "")
    .split(/\r?\n/)
    .map((s) => s.trim())
    .find(Boolean) ?? "";
  if (note) return note.length > 26 ? note.slice(0, 26) + "…" : note;
  return categoryLabel(ev.category);
}

/** 倒计时：『49 分钟后』『2 小时 15 分钟后』；不足一分钟『马上开始』，到点『现在开始』。 */
export function countdownText(msLeft: number): string {
  if (msLeft <= 0) return "现在开始";
  const mins = Math.floor(msLeft / 60_000);
  if (mins < 1) return "马上开始";
  if (mins < 60) return `${mins} 分钟后`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m ? `${h} 小时 ${m} 分钟后` : `${h} 小时后`;
}

/** 进度条：离开始一小时起从 0 长到 1，到点长满。 */
export function prepProgress(startAt: number, now: number): number {
  const p = 1 - (startAt - now) / NEXT_WINDOW_MS;
  return Math.min(1, Math.max(0, p));
}

/** 是否进了会前准备窗：(0, 15min]，与 sched::meeting_due 的过滤同口径。 */
export function inPrepWindow(ev: Pick<PrepEvent, "start_at">, now: number): boolean {
  const left = ev.start_at - now;
  return left > 0 && left <= MEETING_LEAD_MS;
}

/** 后端 sched.rs 起会前任务时写的那句 goal 的开头。两边必须对得上。 */
export function prepGoalFor(title: string): string {
  return `准备一下「${title}」：`;
}

/** 从任务目标里取回会前任务的会名（『准备一下「设计评审」：…』→ 设计评审）。 */
export function parsePrepTitle(goal: string): string | null {
  const m = /^准备一下「(.+?)」：/.exec(goal.trim());
  return m ? m[1] : null;
}

/**
 * 这场会的会前准备任务：trigger 是 schedule.meeting、目标里的会名一致、且创建时间落在
 * [开始前 20 分钟, 结束] 里。标题相同的两场会靠时间窗分开；同窗口多轮取最新的一轮。
 */
export function prepTaskFor<T extends PrepTask>(tasks: T[], ev: Pick<PrepEvent, "title" | "start_at" | "end_at">): T | null {
  const from = ev.start_at - (MEETING_LEAD_MIN + 5) * 60_000;
  let best: T | null = null;
  for (const t of tasks) {
    if (t.trigger !== "schedule.meeting") continue;
    if (parsePrepTitle(t.goal) !== ev.title) continue;
    if (t.created_at < from || t.created_at > ev.end_at) continue;
    if (!best || t.created_at > best.created_at || (t.created_at === best.created_at && t.id > best.id)) best = t;
  }
  return best;
}

export type PrepPhase = "far" | "window" | "task" | "off";

export interface PrepStatus {
  phase: PrepPhase;
  /** 接在倒计时后面的那句状态；空串 = 只写倒计时。 */
  text: string;
}

/** 任务状态 → 时钟卡上的一句话。 */
export function taskPrepText(status: string): string {
  switch (status) {
    case "planning":
    case "acting":
      return "会前准备中";
    case "waiting":
      return "会前准备中 · 等你确认";
    case "done":
      return "会前准备已就绪";
    case "failed":
      return "会前准备没做完";
    case "handoff":
    case "paused":
      return "会前准备停住了";
    default:
      return "会前准备";
  }
}

/** 时钟卡底部的会前状态。只有进了 15 分钟窗（或那轮任务已经在了）才说话。 */
export function prepStatus(
  ev: Pick<PrepEvent, "start_at">,
  now: number,
  opts: { enabled: boolean; hasKey: boolean; task: PrepTask | null },
): PrepStatus {
  if (opts.task) return { phase: "task", text: taskPrepText(opts.task.status) };
  const left = ev.start_at - now;
  const inWindow = left > 0 && left <= MEETING_LEAD_MS;
  if (!opts.enabled) return { phase: "off", text: inWindow ? "会前准备已关" : "" };
  if (!inWindow) return { phase: "far", text: "" };
  if (!opts.hasKey) return { phase: "window", text: "模型未连上 · 会前准备起不来" };
  return { phase: "window", text: "会前准备即将开始" };
}

// ---------------------------------------------------------------- 人话的名字

/** 通知/任务里出现的技能与提醒器 id → 中文名。未收录的原样显示。 */
export const SKILL_NAMES: Record<string, string> = {
  "todo-reminder": "待办提醒",
  "event-reminder": "日程提醒",
  "morning-brief": "晨间简报",
  "pre-meeting": "会前准备",
  "day-review": "日终复盘",
  "inbox-zero": "收件箱清空",
  "weekly-review": "每周复盘",
  "paper-digest": "论文速读",
  "rename-batch": "批量重命名",
};

export function skillBadge(name?: string | null): string {
  if (!name) return "";
  return SKILL_NAMES[name] ?? name;
}

const TRIGGER_NAMES: Record<string, string> = {
  manual: "手动",
  queue: "排队接上",
  "schedule.morning": "晨间简报",
  "schedule.meeting": "会前准备",
  "schedule.evening": "日终复盘",
  "schedule.clip": "剪贴板堆积",
  "schedule.idle": "长时间空闲",
  // 回来块里的历史任务（v0.58 起）用的是 "away"：你不在的时候它顺手做的。
  away: "你不在时",
};

/** 任务 trigger → 人话。旧记录里的 null/空串算手动；skill.<name> 显示成『技能 · 名字』；不认识的保留原文。 */
export function triggerLabel(trigger?: string | null): string {
  const t = (trigger ?? "").trim();
  if (!t || t === "manual") return "手动";
  if (TRIGGER_NAMES[t]) return TRIGGER_NAMES[t];
  if (t.startsWith("skill.")) {
    const name = t.slice("skill.".length);
    return name ? `技能 · ${skillBadge(name)}` : "技能";
  }
  return t;
}

/** v0.90 界面拼接：时钟卡底部那行状态。phase 决定颜色语义（window=琥珀、task=青绿、off=灰、far=空）。 */
export interface PrepFoot {
  /** 倒计时那一截（『49 分钟后』）。 */
  cd: string;
  /** 状态那一截（可能为空串）。 */
  text: string;
  /** 状态那一截的语义色：ready=琥珀（即将开始/已关/没连上），run=青绿（任务在跑），done=青绿，bad=红。 */
  tone: "none" | "warm" | "cool" | "bad";
  /** 是否该让用户点进去看这一轮（已有任务时才可点）。 */
  clickable: boolean;
}

/** 把倒计时与 prepStatus 拼成时钟卡底部的一段：分隔用『 · 』，空状态不拼。 */
export function prepFoot(msLeft: number, st: PrepStatus, taskStatus?: string | null): PrepFoot {
  const cd = countdownText(msLeft);
  let tone: PrepFoot["tone"] = "none";
  if (st.phase === "task") {
    tone = taskStatus === "failed" || taskStatus === "handoff" || taskStatus === "paused" ? "bad" : "cool";
  } else if (st.phase === "window" || (st.phase === "off" && st.text)) {
    tone = "warm";
  }
  return { cd, text: st.text, tone, clickable: st.phase === "task" };
}

/** 时钟卡底部整行的人话文本（无障碍读屏与验收断言用）。 */
export function prepFootText(f: PrepFoot): string {
  return f.text ? `${f.cd} · ${f.text}` : f.cd;
}

/** 下一项标题右边副行的兜底：eventSub 永远给一个非空串（备注首行或分类）。 */
export function nextSub(ev: PrepEvent): string {
  return eventSub(ev);
}

/** 时钟卡进度条宽度百分比（0–100，一位小数）。 */
export function prepBarPct(startAt: number, now: number): number {
  return Math.round(prepProgress(startAt, now) * 1000) / 10;
}

declare const process: { argv: string[] } | undefined;
if (typeof process !== "undefined" && process.argv[1] && process.argv[1].replace(/\\/g, "/").endsWith("prep.ts")) {
  let ok = 0;
  const eq = (a: unknown, b: unknown, label: string) => {
    const same = a === b || (typeof a === "object" && typeof b === "object" && a !== null && b !== null && JSON.stringify(a) === JSON.stringify(b));
    if (!same) throw new Error(`${label}: 期望 ${JSON.stringify(b)}，得到 ${JSON.stringify(a)}`);
    ok++;
  };
  const at = (h: number, m = 0) => new Date(2026, 11, 21, h, m, 0, 0).getTime();
  const now = at(9, 40);
  const mk = (id: number, title: string, start: number, extra: Partial<PrepEvent> = {}): PrepEvent => ({
    id, title, start_at: start, end_at: start + 3600_000, all_day: false, category: "work", note: null, ...extra,
  });
  const evs = [
    mk(1, "已经开始的会", at(9, 30)),
    mk(2, "全天事项", at(0), { all_day: true }),
    mk(3, "设计评审", at(10, 30), { note: "产品组 · 会议室 A\n带上旧纪要" }),
    mk(4, "下午一对一", at(14, 0), { category: "personal" }),
  ];
  // 下一项
  eq(nextEvent(evs, now)?.id, 3, "取还没开始、非全天、最早开始的那一场");
  eq(nextEvent([mk(9, "今天最后一场", at(23, 0))], now)?.id, 9, "今天晚些时候的也算");
  eq(nextEvent([mk(9, "刚刚开始", now)], now), null, "已经开始的不是下一项");
  eq(nextEvent([mk(9, "全天", at(23), { all_day: true })], now), null, "全天日程不占下一项");
  eq(nextEvent([], now), null, "没有日程");
  // 时间窗口
  eq(nextHorizonEnd(now), new Date(2026, 11, 23, 0, 0).getTime(), "取数上限是明天结束");
  eq(startOfLocalDay(at(23, 59)), new Date(2026, 11, 21, 0, 0).getTime(), "本地零点");
  // 文案
  eq(clockOf(at(10, 5)), "10:05", "HH:MM 补零");
  eq(nextWhenLabel(mk(3, "x", at(10, 30)), now), "下一项 · 10:30", "今天的下一项");
  eq(nextWhenLabel(mk(3, "x", new Date(2026, 11, 22, 9, 5).getTime()), now), "下一项 · 明天 09:05", "明天带明天");
  eq(eventSub(mk(3, "x", at(10), { note: "产品组 · 会议室 A\n第二行" })), "产品组 · 会议室 A", "副行取备注第一行");
  eq(eventSub(mk(3, "x", at(10), { note: "\n  " })), "工作", "没备注退到分类");
  eq(eventSub(mk(3, "x", at(10), { note: "很长的备注".repeat(10) })).length, 27, "备注超长截断加省略号");
  eq(eventSub(mk(3, "x", at(10), { category: "personal" })), "个人", "个人分类");
  eq(eventSub(mk(3, "x", at(10), { category: "reminder" })), "提醒", "提醒分类");
  eq(eventSub(mk(3, "x", at(10), { category: "weird" })), "日程", "未知分类兜底");
  eq(countdownText(49 * 60_000), "49 分钟后", "分钟级倒计时");
  eq(countdownText(59 * 60_000 + 59_000), "59 分钟后", "向下取整分钟");
  eq(countdownText(59_000), "马上开始", "不足一分钟");
  eq(countdownText(0), "现在开始", "到点");
  eq(countdownText(-5), "现在开始", "已过点");
  eq(countdownText(60 * 60_000), "1 小时后", "整小时");
  eq(countdownText(2 * 3600_000 + 15 * 60_000), "2 小时 15 分钟后", "小时加分钟");
  // 进度条
  eq(prepProgress(at(10, 30), at(10, 30)), 1, "到点长满");
  eq(prepProgress(at(10, 30), at(10, 31)), 1, "过了开始时间封顶为 1");
  eq(Math.abs(prepProgress(at(10, 30), at(9, 40)) - 1 / 6) < 1e-9, true, "开始前 50 分钟：六分之一");
  eq(prepProgress(at(10, 30), at(9, 30)), 0, "整一小时前为空");
  eq(prepProgress(at(10, 30), at(10, 0)), 0.5, "半小时一半");
  eq(prepProgress(at(15, 0), now), 0, "一小时后为 0");
  // 会前窗
  eq(inPrepWindow({ start_at: now + 15 * 60_000 }, now), true, "正好 15 分钟算");
  eq(inPrepWindow({ start_at: now + 15 * 60_000 + 1 }, now), false, "超过 15 分钟不算");
  eq(inPrepWindow({ start_at: now }, now), false, "已经开始不算");
  // 会前任务归因
  const g3 = prepGoalFor("设计评审") + "2026-12-21 10:30 开始，列 3 个待确认的点";
  eq(parsePrepTitle(g3), "设计评审", "从目标取会名");
  eq(prepGoalFor("设计评审"), "准备一下「设计评审」：", "goal 前缀与后端一致");
  eq(parsePrepTitle("随手写的任务"), null, "不是会前任务");
  const task = (id: number, title: string, created: number, status = "done", trigger = "schedule.meeting"): PrepTask => ({
    id, goal: prepGoalFor(title) + "2026-12-21 10:30 开始", trigger, skill: "pre-meeting", status, created_at: created, updated_at: created,
  });
  const ev3 = evs[2];
  eq(prepTaskFor([task(10, "设计评审", at(10, 15))], ev3)?.id, 10, "窗内起的那轮归到这场会");
  eq(prepTaskFor([task(10, "设计评审", at(10, 15), "done", "skill.pre-meeting")], ev3), null, "手动跑技能不算日程起的那轮");
  eq(prepTaskFor([task(10, "设计评审", at(10, 15)), task(11, "设计评审", at(10, 18))], ev3)?.id, 11, "同窗口多轮取最新");
  eq(prepTaskFor([task(10, "设计评审", at(8, 0))], ev3), null, "太早创建的不算（前一天的）");
  eq(prepTaskFor([task(10, "另一场会", at(10, 15))], ev3), null, "别的会不算");
  eq(prepTaskFor([task(10, "设计评审", at(11, 31))], ev3), null, "晚于结束的不算");
  eq(prepTaskFor([task(10, "设计评审", at(10, 16), "failed"), task(12, "设计评审", at(10, 17), "acting")], ev3)?.status, "acting", "最近一轮的状态");
  // 状态话术
  const opts = { enabled: true, hasKey: true, task: null };
  eq(prepStatus({ start_at: now + 40 * 60_000 }, now, opts).text, "", "离得远不说话");
  eq(prepStatus({ start_at: now + 40 * 60_000 }, now, opts).phase, "far", "远态");
  eq(prepStatus({ start_at: now + 14 * 60_000 }, now, opts), { phase: "window", text: "会前准备即将开始" }, "窗内还没起跑");
  eq(prepStatus({ start_at: now + 14 * 60_000 }, now, { ...opts, enabled: false }).text, "会前准备已关", "关掉触发要说清");
  eq(prepStatus({ start_at: now + 40 * 60_000 }, now, { ...opts, enabled: false }).text, "", "关掉时离得远不啰嗦");
  eq(prepStatus({ start_at: now + 14 * 60_000 }, now, { ...opts, hasKey: false }).text, "模型未连上 · 会前准备起不来", "没 Key 要说清");
  eq(prepStatus({ start_at: now + 14 * 60_000 }, now, { ...opts, task: task(1, "设计评审", at(10, 15), "acting") }).text, "会前准备中", "跑着");
  eq(prepStatus({ start_at: now + 14 * 60_000 }, now, { ...opts, task: task(1, "设计评审", at(10, 15), "done") }).text, "会前准备已就绪", "做完");
  eq(prepStatus({ start_at: now + 14 * 60_000 }, now, { ...opts, enabled: false, hasKey: false, task: task(1, "设计评审", at(10, 15), "waiting") }).text, "会前准备中 · 等你确认", "任务在了状态优先");
  eq(taskPrepText("failed"), "会前准备没做完", "失败");
  eq(taskPrepText("handoff"), "会前准备停住了", "停住");
  eq(taskPrepText("paused"), "会前准备停住了", "v0.96 暂停态同样说停住了");
  eq(prepFoot(60000, { phase: "task", text: "x" } as never, "paused").tone, "bad", "暂停态会前条走 bad 色");
  eq(taskPrepText("whatever"), "会前准备", "未知状态兜底");
  // 名字
  eq(skillBadge("pre-meeting"), "会前准备", "会前准备的章");
  eq(skillBadge("morning-brief"), "晨间简报", "晨间简报的章");
  eq(skillBadge("todo-reminder"), "待办提醒", "待办提醒的章");
  eq(skillBadge("event-reminder"), "日程提醒", "日程提醒的章");
  eq(skillBadge("my-skill"), "my-skill", "自定义技能原样");
  eq(skillBadge(null), "", "没有技能为空");
  eq(triggerLabel("manual"), "手动", "手动");
  eq(triggerLabel(null), "手动", "旧记录空 trigger 当手动");
  eq(triggerLabel("queue"), "排队接上", "排队接上");
  eq(triggerLabel("schedule.meeting"), "会前准备", "日程会前");
  eq(triggerLabel("schedule.morning"), "晨间简报", "日程晨间");
  eq(triggerLabel("schedule.evening"), "日终复盘", "日程日终");
  eq(triggerLabel("schedule.clip"), "剪贴板堆积", "日程堆积");
  eq(triggerLabel("schedule.idle"), "长时间空闲", "日程空闲");
  eq(triggerLabel("away"), "你不在时", "离开期间顺手做的（回来块里的旧任务）");
  eq(triggerLabel("skill.pre-meeting"), "技能 · 会前准备", "技能触发的会前");
  eq(triggerLabel("skill.whatever"), "技能 · whatever", "自定义技能触发");
  eq(triggerLabel("something.else"), "something.else", "不认识的保留原文");
    // 界面拼接（v0.90 时钟卡）
  {
    const f1 = prepFoot(49 * 60_000, prepStatus({ start_at: now + 49 * 60_000 }, now, opts));
    eq(prepFootText(f1), "49 分钟后", "离得远只有倒计时");
    eq(f1.tone, "none", "离得远无色");
    eq(f1.clickable, false, "没任务不可点");
    const f2 = prepFoot(14 * 60_000, prepStatus({ start_at: now + 14 * 60_000 }, now, opts));
    eq(prepFootText(f2), "14 分钟后 · 会前准备即将开始", "窗内即将开始");
    eq(f2.tone, "warm", "窗内暖色");
    const f3 = prepFoot(5 * 60_000, prepStatus({ start_at: now + 5 * 60_000 }, now, { ...opts, task: task(1, "设计评审", at(10, 15), "acting") }), "acting");
    eq(prepFootText(f3), "5 分钟后 · 会前准备中", "跑着");
    eq(f3.tone, "cool", "跑着青绿");
    eq(f3.clickable, true, "有任务可点");
    const f4 = prepFoot(5 * 60_000, prepStatus({ start_at: now + 5 * 60_000 }, now, { ...opts, task: task(1, "设计评审", at(10, 15), "failed") }), "failed");
    eq(f4.tone, "bad", "失败红");
    eq(prepFootText(f4), "5 分钟后 · 会前准备没做完", "失败文案");
    const f5 = prepFoot(5 * 60_000, prepStatus({ start_at: now + 5 * 60_000 }, now, { ...opts, enabled: false }));
    eq(prepFootText(f5), "5 分钟后 · 会前准备已关", "关掉窗内要说");
    eq(f5.tone, "warm", "关掉窗内琥珀");
    eq(prepFoot(30_000, prepStatus({ start_at: now + 30_000 }, now, opts)).cd, "马上开始", "不足一分钟");
    eq(prepFoot(0, prepStatus({ start_at: now }, now, opts)).cd, "现在开始", "到点");
    eq(prepBarPct(at(10, 40), now), 0, "一小时后条空");
    eq(prepBarPct(at(10, 10), now), 50, "半小时 50%");
    eq(prepBarPct(at(9, 40), now), 100, "到点 100%");
    eq(prepBarPct(at(9, 55), now), 75, "一刻钟前 75%");
    eq(nextSub({ ...evs[0], note: "产品组 · 会议室 A\n带纪要" }), "产品组 · 会议室 A", "副行取备注首行");
    eq(nextSub({ ...evs[0], note: null, category: "work" }), "工作", "没备注退到分类");
  }
console.log("prep: 全部自测通过（" + ok + " 项断言）");
}
