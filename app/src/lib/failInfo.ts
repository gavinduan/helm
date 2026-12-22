// 「卡住了」的文案表（DESIGN §20.2 / §20.3 / §20.7）。
//
// 为什么单独一个文件：卡片和抽屉要说同一句话。同一件事在两处措辞不同，
// 人就得多读一遍才确认是同一件事——这不是省代码，是省一次翻译。
//
// 文案四条硬规矩（§20.7）：
//  · 说清已经拿到了什么（「做过的 2 步都留着」）
//  · 码要短，话要长（TIMEOUT 几个字母 + 一句人话）
//  · 等待不许写成失败（这里只有「结束了但不好」的几种；等到一半不在这张表里）
//  · 不道歉（写发生了什么、还剩什么、可以点哪个）

export interface FailAct {
  key: string;
  label: string;
  /** 第一个动作是实心红（§20.3：最多两个按钮，一眼看得见要做什么）。 */
  pri?: boolean;
}

export interface FailView {
  /** 人能认的码：TIMEOUT / 401 / BUDGET。不是堆栈。 */
  code: string;
  label: string;
  desc: string;
  acts: FailAct[];
}

export interface FailCtx {
  /** 已经走过的步数。 */
  steps: number;
  /** 这一轮的总步数（计划步数，没计划就是步数上限）。 */
  total: number;
  /** 收尾那句话的原文。认不出码时用它兜底——分类是为了换标题，不是为了藏起原因。 */
  raw: string;
}

function clip(s: string, n: number): string {
  const t = s.replace(/\s+/g, " ").trim();
  return t.length > n ? t.slice(0, n - 1) + "…" : t;
}

export function failView(code: string, c: FailCtx): FailView {
  const kept = c.steps > 0 ? "做过的 " + c.steps + " 步都留着" : "还没动到东西";
  switch (code) {
    case "TIMEOUT":
      return {
        code: "TIMEOUT",
        label: "等太久了",
        desc: "对面没回来。可能只是慢，也可能断了。" + kept + "，接着做不用重来。",
        acts: [
          { key: "retry", label: "接着做", pri: true },
          { key: "drop", label: "不用了" },
        ],
      };
    case "401":
      return {
        code: "401",
        label: "模型连不上了",
        desc: "Key 可能过期了，也可能是这个地址不认它。改完从停下的这步接着做，不用从头再来。" + kept + "。",
        acts: [
          { key: "settings", label: "去设置", pri: true },
          { key: "later", label: "稍后" },
        ],
      };
    case "NO_MODEL":
      return {
        code: "NO_MODEL",
        label: "还没接模型",
        desc: "填上 Base URL 和 Key 就能跑。之前做过的都算数，不用从头开始。",
        acts: [
          { key: "settings", label: "去设置", pri: true },
          { key: "later", label: "稍后" },
        ],
      };
    case "BUDGET":
      return {
        code: "BUDGET",
        label: "这一趟跑满了",
        desc: c.steps + " 步、这一趟的 token 额度用完了。已经做的都在「变更」里；接着做会另开一趟额度，前面几步不重跑。",
        acts: [
          { key: "retry", label: "接着做", pri: true },
          { key: "drop", label: "算了" },
        ],
      };
    case "MODEL":
      return {
        code: "MODEL",
        label: "模型那边出错了",
        desc: clip(c.raw || "它回了一句读不懂的话。换个模型，或者再试一次。", 110),
        acts: [
          { key: "retry", label: "再试一次", pri: true },
          { key: "settings", label: "去设置" },
        ],
      };
    case "STEP":
      return {
        code: "STEP",
        label: "走了太多步",
        desc: c.steps + " 步还没见结果，可能目标太大。拆小一点再叫它，已经做完的那几步不用重走。",
        acts: [
          { key: "retry", label: "接着做", pri: true },
          { key: "drop", label: "算了" },
        ],
      };
    default:
      return {
        code: code || "ERR",
        label: "这一步没成",
        desc: clip(c.raw || kept + "。可以接着做，也可以换个说法重新叫它。", 110),
        acts: [
          { key: "retry", label: "接着做", pri: true },
          { key: "drop", label: "算了" },
        ],
      };
  }
}

// ---- v0.70 失败、接着做与换个做法（AGENT §14.2）----
// 连续两次同因失败就停：第二次失败时首个按钮换成「换个做法」，不再给重复的「再试一次」。
// 纯函数，便于单测；卡片与抽屉都用这一份，避免两处措辞/行为走样。
export interface FailViewOpts {
  /** 同一任务里紧挨着的 failure 事件里，与这次同 code 的连续次数（含本次，>=1）。 */
  sameStreak?: number;
  /** 失败事件之前已经有几次「接着做」（router 事件 summary 以「从第 N 步接着做」开头）。 */
  resumed?: number;
  /** v0.76：401 / NO_MODEL 之后人已经去设置里改过模型配置（保存/测试/清 Key）。改完主按钮换成「接着做」——
   *  改 Key 回来仍是同一个任务，从停下的那一步续跑。 */
  modelFixed?: boolean;
}

/** 把 failView 的 acts 按连续同因次数调整：第二次起首按钮改为 alt（换个做法）。 */
export function failViewAfter(code: string, c: FailCtx, o: FailViewOpts = {}): FailView & { stopped: boolean; alt: boolean } {
  const base = failView(code, c);
  const streak = o.sameStreak ?? 1;
  const configErr = code === "401" || code === "NO_MODEL";
  // 改过配置：401 / NO_MODEL 的「去设置」已经做过，首按钮换成「接着做」（同一个任务从停下的步续跑）。
  if (o.modelFixed && configErr) {
    return {
      ...base,
      desc: base.desc + (streak >= 2 ? " 同一处已经连停 " + streak + " 次，这次从停下的这步接着做，前面做过的不会重跑。" : ""),
      acts: [
        { key: "retry", label: "接着做", pri: true },
        { key: "later", label: "稍后" },
      ],
      stopped: streak >= 2,
      alt: false,
    };
  }
  const alt = streak >= 2;
  if (!alt) return { ...base, stopped: false, alt: false };
  // 第二次失败：首按钮换成「换个做法」，说明里补一句已经停下来的原因。
  const firstRetry = base.acts[0]?.key === "retry";
  const acts = base.acts.map((a, i) => (i === 0 && a.key === "retry" ? { key: "retry_alt", label: "换个做法", pri: true } : a));
  const tail = firstRetry ? "换个做法再试，或者稍后从这里接着做。" : "改好配置后再从停下的这步接着做，已经做过的不会重跑。";
  const desc = base.desc + " 同一处已经连停 " + streak + " 次，先停一下——" + tail;
  return { ...base, desc, acts, stopped: true, alt: true };
}

/** 从事件流算出「同一趟里同一个 code 连着失败了几次」。
 *  一趟 = 从起手 / 接着做开始，到「换个做法」（alt）为止。两次失败之间夹着的 result、router、
 *  tool、approval 等都只是这一趟里发生的事，不打断计数；只有 alt 或另一种失败原因才重新数。 */
export function failStreak(events: { kind: string; summary?: string }[], code: string): number {
  let n = 0;
  for (let i = events.length - 1; i >= 0; i--) {
    const e = events[i];
    if (e.kind === "alt") break;
    if (e.kind === "failure") {
      if (sameCode(e.summary ?? "", code)) n++;
      else break;
    }
  }
  return Math.max(1, n);
}

export function sameCode(summary: string, code: string): boolean {
  const m = /^(?:失败\s*)?([A-Z0-9_]+)(?:\s|·|$)/.exec(summary.trim());
  return !!m && m[1] === code;
}

// ---- v0.71 时间线失败行（DESIGN §20.4 / TOOLS §16）----
// 失败在时间线里也要留一行，而且比其他行多一行「怎么办」。
// · 每个失败行的建议来自 error.hint（原样显示，带 ↳ 前缀；UI 不自己编）——
//   failure 事件的 payload.note 是模型/接口的原文，hint 是工具自己声明的那句。
// · 同一任务里紧挨着同 code 的失败（AGENT §14.4）：第二次起合并成一行 —— 行上写「第 N 次失败 · 已停」，
//   前面那些行并进这一行的 previous（抽屉里可点「前面 N 次」展开），列表只多占一行的位置。
// · 任何失败行都没有「撤销」按钮：没有成功，就没有可撤销的东西。

export interface FailLineEvent {
  id: number;
  kind: string;
  tool: string | null;
  summary: string;
  payload_json: string | null;
  created_at: number;
}

export interface FailLine {
  /** 合并了这一串里的哪些事件 id（首条在前）。不带失败的行返回空数组。 */
  ids: number[];
  /** 这一行真正显示的那条事件（同 code 连败中的最后一条）。 */
  event: FailLineEvent;
  /** 这串失败一共几次（= 第 N 次失败）。 */
  count: number;
  /** 连续同因失败 >= 2 次时已停下来：标题改「第 N 次失败 · 已停」。 */
  stopped: boolean;
  /** 人话标题：TIMEOUT → 等太久了；认不出的用事件 summary。 */
  title: string;
  /** 给工具/模型看的码（TIMEOUT / MODEL / 401…）；非 failure 行可能为空串。 */
  code: string;
  /** 工具自己声明的下一步建议（error.hint），没有就是空串。 */
  hint: string;
  /** 失败原因原文（payload.note 或 summary 去掉前缀）。 */
  why: string;
  /** 同 code 的连续上一次（去重后的上一行），供「前面 N 次」展开。 */
  previous: FailLine[];
  /** v0.78：工具错误自己声明的可重试性（error.retryable）。true=可再试一次，false=换个做法；非工具错误为 null。 */
  retryable: boolean | null;
  /** v0.78：失败时已经拿到的部分结果，变成一句「已保留 N 条结果」；没有就是空串。 */
  kept: string;
  /** v0.78：排查用的原因分类（error.cause），只给 data 属性/标题用。 */
  cause: string;
}

function asObj(payload: string | null | undefined): Record<string, unknown> {
  if (!payload) return {};
  try {
    const v = JSON.parse(payload);
    return v && typeof v === "object" ? (v as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

/** 从工具结果里取 error.hint（TOOLS §16.1）。hint 必须来自工具声明，UI 不改写、不编造。 */
export function hintOfEvent(e: FailLineEvent): string {
  if (e.kind !== "error") return "";
  const p = asObj(e.payload_json);
  const result = (p.result ?? {}) as Record<string, unknown>;
  const err = (result.error ?? {}) as Record<string, unknown>;
  const h = typeof err.hint === "string" ? err.hint.trim() : "";
  return h;
}

/** v0.78：retryable → 时间线上的短标签：true=可再试一次；false=换个做法（不是暂时性故障，原样重试还是同一个结果）。 */
export function retryLabel(retryable: boolean | null | undefined): string {
  if (retryable === true) return "可再试一次";
  if (retryable === false) return "换个做法";
  return "";
}

/** v0.78：把工具声明的 partial 变成一句人话「已保留 N 条结果」（TOOLS §16.1：partial 是一等公民）。
 *  只认结构，不猜内容：数组类（results / clips / notes / items …）数条数；命令类看 stdout / stderr 行数；
 *  摘录类看 excerpt 字数；其它非空对象只说「已保留现场」。没有 partial 返回空串，界面就不显示这一行。 */
export function keptNote(partial: unknown): string {
  if (!partial || typeof partial !== "object" || Array.isArray(partial)) return "";
  const o = partial as Record<string, unknown>;
  const keys = ["results", "clips", "notes", "items", "rows", "list", "tools", "events", "todos", "files", "lines", "ids", "entries", "messages"];
  for (const k of keys) {
    if (Array.isArray(o[k])) return "已保留 " + (o[k] as unknown[]).length + " 条结果";
  }
  if (typeof o.stdout === "string" || typeof o.stderr === "string") {
    const txt = String(o.stdout ?? "") + String(o.stderr ?? "");
    const n = txt.split(/\r?\n/).filter((x) => x.trim().length > 0).length;
    return n > 0 ? "已保留命令输出（" + n + " 行）" : "已保留命令现场（还没输出）";
  }
  if (typeof o.excerpt === "string") {
    const n = [...o.excerpt].length;
    return n > 0 ? "已保留摘录（" + n + " 字）" : "";
  }
  return Object.keys(o).length > 0 ? "已保留现场" : "";
}

/** 这一行在时间线上说什么：失败行拆出码 / 人话 / 原因 / 建议；普通行原样。 */
export function failLineOf(e: FailLineEvent): FailLine {
  const base: FailLine = { ids: [e.id], event: e, count: 0, stopped: false, title: e.summary ?? "", code: "", hint: "", why: "", previous: [], retryable: null, kept: "", cause: "" };
  if (e.kind === "failure") {
    const p = asObj(e.payload_json);
    const code = typeof p.code === "string" && p.code ? p.code : (sameCode(e.summary ?? "", "") ? "" : (/^(?:失败\s*)?([A-Z0-9_]+)(?:\s|·|$)/.exec((e.summary ?? "").trim())?.[1] ?? "")) || "ERR";
    const title = failLabelOf(code);
    const note = typeof p.note === "string" ? p.note.trim() : "";
    // v0.71：建议来自后端 record_failure 写进 payload.hint 的文案（按码给的那句）；旧事件没有就空着，不编。
    const hint = typeof p.hint === "string" ? p.hint.trim() : "";
    return { ...base, count: 1, code, title: title || (e.summary ?? ""), why: note || clipForLine(e.summary ?? ""), hint };
  }
  if (e.kind === "error") {
    const p = asObj(e.payload_json);
    const result = (p.result ?? {}) as Record<string, unknown>;
    const err = (result.error ?? {}) as Record<string, unknown>;
    const code = typeof err.code === "string" ? err.code : "";
    const hint = typeof err.hint === "string" ? err.hint.trim() : "";
    const raw = (e.summary ?? "").trim();
    // 工具错误：summary 本身就是「没成」的人话；去掉末尾重复的码不必要，原样最不丢信息。
    // v0.78：error 是工具声明的契约——retryable 决定「可再试一次」还是「换个做法」，partial 直接变成
    // 「已保留 N 条结果」放在原因行（TOOLS §16.1 / DESIGN §20.4）。
    const retryable = typeof err.retryable === "boolean" ? err.retryable : null;
    const cause = typeof err.cause === "string" ? err.cause : "";
    const kept = keptNote(err.partial);
    return { ...base, count: 1, code, title: raw, hint, why: typeof err.message === "string" ? err.message : raw, retryable, kept, cause };
  }
  return base;
}

function clipForLine(s: string): string {
  const t = s.replace(/\s+/g, " ").trim();
  return t.length > 60 ? t.slice(0, 59) + "…" : t;
}

/** 码 → 人话标题（与 Rust agent::fail_label 同一张表；前端自带一份，避免为了标题多一次 IPC）。 */
export function failLabelOf(code: string): string {
  switch (code) {
    case "TIMEOUT": return "等太久了";
    case "401": return "模型连不上了";
    case "NO_MODEL": return "还没接模型";
    case "BUDGET": return "这一趟跑满了";
    case "STEP": return "走了太多步";
    case "MODEL": return "模型那边出错了";
    default: return "";
  }
}

/** 把一串事件折成时间线要显示的行。
 *  合并规则（DESIGN §20.4 / AGENT §14.4）：同一任务里紧挨着的同 code failure 事件合并成一行——
 *  行留在这一串最后一次失败的位置，时间/原因取最后一次，count 记一共几次，previous 留前面每次供展开。
 *  中间夹着「接着做」（router）、收尾（result）或工具行都不打断（与后端 failure_streak 同一口径）；
 *  只有换个做法（alt）或换了一种失败原因才断开，重新从「第 1 次」数。
 *  工具 error 行（每次调用的报错）各自成行、不合并、也不打断失败串——它们各自带工具名与建议。 */
export function foldFailLines(events: FailLineEvent[]): FailLine[] {
  const out: FailLine[] = [];
  let run: FailLine | null = null;
  for (const e of events) {
    const line = failLineOf(e);
    if (e.kind === "failure") {
      if (run && run.code === line.code) {
        // 上一次（单条）挂进 previous，供「前面 N 次」展开——记的是它当时是第几次失败。
        const lastSingle: FailLine = { ...run, previous: [], ids: [run.event.id], event: run.event };
        run.previous.push(lastSingle);
        run.count += 1;
        run.ids.push(e.id);
        run.event = e;
        run.why = line.why;
        run.title = line.title;
        run.stopped = run.count >= 2;
        // 行挪到最新一次失败的位置，保持时间顺序；前面各次留在 previous 里。
        const at = out.indexOf(run);
        if (at >= 0) out.splice(at, 1);
        out.push(run);
        continue;
      }
      run = line;
      run.stopped = false;
      out.push(run);
      continue;
    }
    if (e.kind === "alt") {
      run = null;
      out.push(line);
      continue;
    }
    if (e.kind === "error") {
      // v0.78（AGENT §14.4）：连续两条同 code、同一个工具的 error，第二条并入上一行并标「第 N 次失败 · 已停」；
      // 换工具 / 换 code / 中间夹了别的事件就另起一行。不进上面的 failure 合并串，也不打断它。
      const prevOut = out[out.length - 1];
      if (prevOut && prevOut.event.kind === "error" && line.code && prevOut.code === line.code && (prevOut.event.tool ?? "") === (e.tool ?? "")) {
        const lastSingle: FailLine = { ...prevOut, previous: [], ids: [prevOut.event.id], event: prevOut.event };
        prevOut.previous.push(lastSingle);
        prevOut.count += 1;
        prevOut.ids.push(e.id);
        prevOut.event = e;
        prevOut.why = line.why;
        prevOut.title = line.title;
        prevOut.hint = line.hint;
        prevOut.kept = line.kept;
        prevOut.retryable = line.retryable;
        prevOut.cause = line.cause;
        prevOut.stopped = true;
        continue;
      }
      out.push(line);
      continue;
    }
    // 其它事件各自成行，原样保留。
    out.push(line);
  }
  return out;
}

/** 给一行失败的「第 N 次失败 · 已停」：只在同因连续 >=2 次时出现。 */
export function failBadge(line: FailLine): string {
  if ((line.event.kind === "failure" || line.event.kind === "error") && line.count >= 2) return "第 " + line.count + " 次失败 · 已停";
  return "";
}

// ---- v0.72 「等待中」：慢但没死（DESIGN §20.3 / AGENT §14.1）----
// 等待不许写成失败：单步超过 8 秒还没回话，界面转琥珀「等待中」+ 已等秒数 + 再等等/中断；
// 到 15 秒后端按 TIMEOUT 收尾，才轮到失败块（等太久了 · 接着做/不用了）。
export const WAIT_AFTER_MS = 8000;
export const WAIT_FIRST_MS = 15000;
export const WAIT_STEP_MS = 15000;
export const WAIT_MAX_MS = 60000;
export interface WaitView {
  code: "RUNNING";
  label: string;
  title: string;
  desc: string;
  secs: number;
  acts: FailAct[];
}
/** 正在等模型回话时那一块说什么。secs 是已经等了几秒（>=1）。 */
export function waitView(tool: string, secs: number): WaitView {
  const n = Math.max(1, Math.floor(secs));
  return {
    code: "RUNNING",
    label: "等待中",
    title: tool ? "正在等「" + tool + "」的结果" : "在等模型回话",
    desc: "这一步跑得慢。它没死，也还没出结果——先别点重试，会重复执行。",
    secs: n,
    acts: [
      { key: "waitmore", label: "再等等", pri: true },
      { key: "cancel", label: "中断" },
    ],
  };
}
/** 已经等了多久：从「这一步开始等」的 updated_at 起算；不足 1 秒按 0 算。 */
export function waitElapsed(updatedAt: number, now: number): number {
  return Math.max(0, now - updatedAt);
}
/** 界面是否切到等待态：只在 running 且已等超过 8 秒时。 */
export function waitVisible(running: boolean, updatedAt: number, now: number): boolean {
  return running && waitElapsed(updatedAt, now) >= WAIT_AFTER_MS;
}
/** 还差几秒到 15 秒的上限（给等待条的小字）：已在等待态时返回 0。 */
export function waitSecs(updatedAt: number, now: number): number {
  return Math.floor(waitElapsed(updatedAt, now) / 1000);
}
// ---- v0.86 流式回话进度（ARCH §8 / DESIGN §14.5）----
/** 后端 LiveInfo 的界面形状（agent_detail.live）。半句话不是回复：只显示收了多少字。 */
export interface StreamLive {
  elapsed_ms: number;
  content_chars: number;
  reasoning_chars: number;
  tool_chars: number;
  streamed: boolean;
  started_at: number;
}
export interface StreamView {
  /** 已经收到过至少一个字（正文 / 思考 / 工具参数）。 */
  active: boolean;
  /** 总计收到的字数。 */
  chars: number;
  /** 一行两段：章名 + 副行。 */
  label: string;
  text: string;
  /** 给等待块/卡片状态用的一行短句。 */
  short: string;
}
/** 把 live 进度翻成界面文案。live 为空（没在流式等 / 已完整回来）→ active:false。 */
export function streamView(live: StreamLive | null | undefined): StreamView {
  const off: StreamView = { active: false, chars: 0, label: "", text: "", short: "" };
  if (!live || !live.streamed) return off;
  const c = Math.max(0, live.content_chars || 0), r = Math.max(0, live.reasoning_chars || 0), t = Math.max(0, live.tool_chars || 0);
  const chars = c + r + t;
  if (chars <= 0) return off;
  // 正在拼工具调用参数时以「正在拟调用」为主（哪怕前面已有一段正文）；只有正文或思考时按内容分。
  const label = t > 0 ? "正在拟调用" : c > 0 ? "正在回话" : "正在思考";
  const parts: string[] = [];
  if (c > 0) parts.push("正文 " + c + " 字");
  if (r > 0) parts.push("思考 " + r + " 字");
  if (t > 0) parts.push("参数 " + t + " 字");
  // 半句话不是结论：只说「收到多少」，不把半句话当回复摆在时间线上。
  const text = "已收到 " + parts.join(" · ") + " · 回话完整后一次写进时间线";
  return { active: true, chars, label, text, short: label + " · 已收到 " + chars + " 字" };
}

// ---- v0.76 失败三步收口（PRODUCT §19.3 / §19.5）----
// 失败块要回答「我损失了什么」：已完成的步、这一趟做成的件数、同一原因停了几次；
// 接着做要留一条回执「已从第 N 步接着做 · 前面 N-1 步不重跑」；toast 永远只是补充。
export interface FailEvLike {
  id?: number;
  kind: string;
  tool?: string | null;
  summary?: string;
  payload_json?: string | null;
  created_at?: number;
}

function payloadOf(e: FailEvLike): Record<string, unknown> | null {
  if (!e.payload_json) return null;
  try {
    const v = JSON.parse(e.payload_json);
    return v && typeof v === "object" && !Array.isArray(v) ? (v as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}


/** 连败计数从哪开始：倒着找这一串同 code failure 的最早一条；遇 alt 或另一种 failure 停（与 Rust failure_streak 同口径，
 *  「接着做」后的 router 不断连败）。找不到返回 events.length。 */
function streakStart(events: FailEvLike[], code: string): number {
  let start = events.length;
  for (let i = events.length - 1; i >= 0; i--) {
    const e = events[i];
    if (e.kind === "alt") break;
    if (e.kind !== "failure") continue;
    if (!code || sameCode(e.summary ?? "", code)) start = i;
    else break;
  }
  return start;
}

export interface KeepInfo {
  /** 已完成（或失败时停下）的步数。 */
  steps: number;
  /** 这个任务累计成功落下的工具结果件数（接着做不清零）。 */
  kept: number;
  /** 这个任务累计用过的工具名（去重、按出现顺序）。 */
  tools: string[];
  /** 这一趟里同一失败码连续停了几次（含最后这次）。 */
  attempts: number;
}

/** 失败时「手里还攥着什么」：步数 / 做成的件数 / 同因停了几次。
 *  步数优先读最后一条 failure 事件 payload.step（后端失败瞬间的口径），旧事件退回任务当前步数；
 *  做成的件数按整趟任务累计——接着做 / 换个做法都不回滚也不重跑已完成的步，先前的工具结果都还在；
 *  同因连败与后端 failure_streak 同口径（接着做后的 router 不断，只有换个做法 alt 或另一种失败才重新数）。
 *  旧事件缺 payload 时同样从事件流里数 kind==="tool"——不编造数字。 */
export function keepInfo(events: FailEvLike[], taskStep: number, code: string): KeepInfo {
  const evs = events || [];
  let attempts = 0;
  let tools: string[] = [];
  let kept = 0;
  let payloadStep: number | null = null;
  let payloadKept: number | null = null;
  for (let i = evs.length - 1; i >= 0; i--) {
    if (evs[i].kind !== "failure") continue;
    const p = payloadOf(evs[i]);
    if (p) {
      if (typeof p.step === "number" && isFinite(p.step)) payloadStep = Math.max(0, Math.floor(p.step));
      if (typeof p.kept === "number" && isFinite(p.kept)) payloadKept = Math.max(0, Math.floor(p.kept));
    }
    break;
  }
  const streakAt = streakStart(evs, code);
  for (let i = streakAt; i < evs.length; i++) {
    const e = evs[i];
    if (e.kind === "failure" && (!code || sameCode(e.summary ?? "", code))) attempts++;
  }
  for (let i = 0; i < evs.length; i++) {
    const e = evs[i];
    if (e.kind !== "tool") continue;
    kept++;
    const t = (e.tool || "").trim();
    if (t && !tools.includes(t)) tools.push(t);
  }
  const steps = payloadStep !== null ? payloadStep : Math.max(0, Math.floor(Number(taskStep) || 0));
  return { steps, kept: Math.max(kept, payloadKept ?? 0), tools, attempts };
}

/** v0.76：这次失败之后，人是不是已经去设置里改过模型配置（保存 / 测试 / 清 Key 都会 bumpModel）。
 *  401 / NO_MODEL 的「去设置」做完了，失败块主按钮就该换成「接着做」——同一个任务从停下的那一步续跑。
 *  lastFailedAt 是最后一条 failure 事件的 created_at（毫秒）；找不到就退回任务 updated_at。 */
export function modelFixedSince(modelBumpedAt: number, lastFailedAt: number | null | undefined): boolean {
  if (!modelBumpedAt || modelBumpedAt <= 0) return false;
  if (lastFailedAt == null || !isFinite(lastFailedAt)) return true;
  return modelBumpedAt > lastFailedAt;
}


/** 失败块里的「还留着什么」行：每一步都是一句能核对的事实，不写空话。 */
export function failImpact(info: KeepInfo, total = 0): string[] {
  const out: string[] = [];
  const n = Math.max(0, Math.floor(info.steps || 0));
  const tot = Math.max(0, Math.floor(total || 0));
  if (n > 0) out.push(tot > n ? "已完成 " + n + " / " + tot + " 步 · 做过的都留着" : "已完成 " + n + " 步 · 做过的都留着");
  else out.push("还没完成一步 · 现场都留着");
  const kept = Math.max(0, Math.floor(info.kept || 0));
  if (kept > 0) {
    const names = info.tools.slice(0, 3).join("、");
    out.push("已做成 " + kept + " 件" + (names ? "（" + names + (info.tools.length > 3 ? " 等" : "") + "）" : ""));
  } else {
    out.push("还没做成事");
  }
  if (info.attempts >= 2) out.push("同一个原因已停 " + info.attempts + " 次");
  return out;
}

/** 接着做之后那条回执：从第几（1 起）步续跑、前面几步不重跑。resumedFrom = 已完成的步数。 */
export function retryNote(resumedFrom: number): string {
  const n = Math.max(0, Math.floor(Number(resumedFrom) || 0));
  return n > 0 ? "已从第 " + (n + 1) + " 步接着做 · 前面 " + n + " 步不重跑" : "从头接着做 · 还没有已完成的步";
}

export interface ResumeEcho {
  /** 1 起的续跑步号。 */
  from: number;
  /** 不重跑的已完成步数。 */
  saved: number;
  alt: boolean;
  text: string;
}

/** 任务这一趟是不是「接着做」起来的：倒着找最后一条 router，读它 summary 里的「从第 N 步接着做 · 前面 M 步不重跑」。
 *  普通起手（收到，开始规划）或没有 router 时返回 null——不显示回执。 */
export function resumeEcho(events: FailEvLike[]): ResumeEcho | null {
  const evs = events || [];
  for (let i = evs.length - 1; i >= 0; i--) {
    const e = evs[i];
    if (e.kind !== "router") continue;
    const s = e.summary ?? "";
    const mm = /从第 (\d+) 步接着做(?: · 前面 (\d+) 步不重跑)?/.exec(s);
    if (!mm) return null;
    const from = Math.max(1, Number(mm[1]) || 1);
    const saved = mm[2] !== undefined ? Math.max(0, Number(mm[2]) || 0) : Math.max(0, from - 1);
    const alt = s.startsWith("换个做法");
    const text = alt ? "换个做法 · " + retryNote(saved) : retryNote(saved);
    return { from, saved, alt, text };
  }
  return null;
}

// ---- v0.93 失败块的回滚入口（PRODUCT §13.3「回滚 UI 与失败块联动」）----
// 失败块不再只说「做过的都留着」——这一轮真正落进变更表的可撤销写操作有几处，由 change_list 说话；
// 有就长出一个「撤回这一轮的 N 处」按钮，按任务整组撤销（与变更面板同一个 change_undo_task），
// 撤完以后调用方重读 change_list 再决定按钮还在不在。纯函数只管数数，不写库。
export interface ChangeRowLike {
  id: number;
  task_id: number | null;
  tool?: string;
  undoable: boolean | number;
  undone_at: number | null;
  summary?: string;
  diff?: unknown[];
}
export interface FailWrites {
  /** 这一轮还撤得回来的写操作数（undoable 且没被撤过）。 */
  undoable: number;
  /** 这一轮全部写操作数（含不可撤销的、已撤过的）。 */
  total: number;
  /** 已经撤过的处数。 */
  undone: number;
  /** 可撤销那几处的 id（撤销后核对用）。 */
  ids: number[];
}
function truthy(v: boolean | number | undefined | null): boolean { return v === true || v === 1; }
/** 从变更表里挑出这一轮任务的写操作：可撤销且没撤过的才算「还能撤回」。 */
export function failWrites(rows: ChangeRowLike[], taskId: number | null | undefined): FailWrites {
  const out: FailWrites = { undoable: 0, total: 0, undone: 0, ids: [] };
  if (taskId == null || !Array.isArray(rows)) return out;
  for (const r of rows) {
    if (!r || r.task_id !== taskId) continue;
    out.total++;
    if (r.undone_at != null) { out.undone++; continue; }
    if (truthy(r.undoable)) { out.undoable++; out.ids.push(r.id); }
  }
  return out;
}
/** 失败块里的按钮文案：只有真的还有可撤销的写操作才给字，否则空串（界面就不显示那一行）。 */
export function failUndoLabel(info: FailWrites): string {
  const n = Math.max(0, Math.floor(info.undoable || 0));
  return n > 0 ? "撤回这一轮的 " + n + " 处" : "";
}
/** 失败块里那一行说明：把「有几处、撤了会怎样」说成一句能核对的话。 */
export function failUndoNote(info: FailWrites): string {
  const n = Math.max(0, Math.floor(info.undoable || 0));
  if (n <= 0) return "";
  const total = Math.max(n, Math.floor(info.total || 0));
  const undone = Math.max(0, Math.floor(info.undone || 0));
  const rest = total - info.undoable - info.undone;
  // v0.93 真机挑出来的口径：说「动过几处」要用这一轮的全部写操作（total），
  // 不能只报可撤回的那几处——上面失败块刚写着「已做成 3 件（todo.create、shell.run）」，
  // 这里若写「动过 2 处」就对不上账。只动过可撤回的才省掉「其中 N 处可撤回」。
  const head = "这一轮动过 " + total + " 处" + (total > n ? "，其中 " + n + " 处可撤回" : "");
  const notes: string[] = [];
  if (rest > 0) notes.push("另有 " + rest + " 处只留痕、撤不回");
  if (undone > 0) notes.push("已撤 " + undone + " 处");
  const tail = notes.length ? "（" + notes.join("；") + "）" : "";
  return head + "，撤了文件与内容回到动手前 · 步骤不作废" + tail;
}
/** 撤回之后的回执：撤了几处说几处；已经没得撤了也照实说。 */
export function failUndoToast(n: number, left = 0): string {
  const k = Math.max(0, Math.floor(Number(n) || 0));
  if (k <= 0) return "已经没有什么可撤回的了";
  return "已撤回这一轮的 " + k + " 处" + (left > 0 ? " · 还有 " + left + " 处可撤" : " · 接着做不用重来");
}

// ---- 自测（v0.70）----
{
  let ok = 0; const eq = (a: unknown, b: unknown, w: string) => { ok++; if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(w + ": got " + JSON.stringify(a) + " want " + JSON.stringify(b)); };
  const a1 = failViewAfter("TIMEOUT", { steps: 2, total: 6, raw: "" });
  eq(a1.alt, false, "首败不换做法"); eq(a1.acts[0].label, "接着做", "首败首按钮");
  const a2 = failViewAfter("TIMEOUT", { steps: 2, total: 6, raw: "" }, { sameStreak: 2 });
  eq(a2.alt, true, "二败换做法"); eq(a2.stopped, true, "二败已停"); eq(a2.acts[0].key, "retry_alt", "首按钮 key"); eq(a2.acts[0].label, "换个做法", "首按钮文案"); eq(a2.acts[1].label, "不用了", "次按钮不变");
  const m = failViewAfter("MODEL", { steps: 1, total: 6, raw: "boom" }, { sameStreak: 2 });
  eq(m.acts[0].label, "换个做法", "MODEL 二败"); eq(m.acts[1].label, "去设置", "MODEL 次按钮保留");
  eq(failStreak([{ kind: "failure", summary: "TIMEOUT · 等太久了" }, { kind: "failure", summary: "TIMEOUT · 又等太久" }], "TIMEOUT"), 2, "连两败");
  eq(failStreak([{ kind: "failure", summary: "TIMEOUT · x" }, { kind: "failure", summary: "MODEL · y" }], "MODEL"), 1, "不同因不算连败");
  eq(failStreak([{ kind: "failure", summary: "TIMEOUT · x" }, { kind: "result", summary: "等太久了" }, { kind: "router", summary: "从第 3 步接着做" }, { kind: "failure", summary: "TIMEOUT · y" }, { kind: "result", summary: "等太久了" }], "TIMEOUT"), 2, "接着做又同因停住算连败");
  eq(failStreak([{ kind: "failure", summary: "TIMEOUT · x" }, { kind: "router", summary: "x" }, { kind: "failure", summary: "TIMEOUT · y" }, { kind: "alt", summary: "换个做法：…" }, { kind: "router", summary: "换个做法 · …" }, { kind: "failure", summary: "TIMEOUT · z" }], "TIMEOUT"), 1, "换个做法之后重新计");
  eq(failStreak([{ kind: "failure", summary: "TIMEOUT · x" }, { kind: "failure", summary: "MODEL · y" }, { kind: "failure", summary: "TIMEOUT · z" }], "TIMEOUT"), 1, "中间夹别的失败原因断掉");
  // ---- v0.71 时间线失败行 ----
  const ev=(id:number,kind:string,summary:string,extra:Partial<FailLineEvent>={}):FailLineEvent=>({id,kind,tool:null,summary,payload_json:null,created_at:id*1000,...extra});
  const f1=ev(1,"failure","TIMEOUT · 等太久了",{payload_json:JSON.stringify({code:"TIMEOUT",note:"连不上模型：timed out",streak:1})});
  const f2=ev(2,"failure","TIMEOUT · 等太久了",{payload_json:JSON.stringify({code:"TIMEOUT",note:"连不上模型：又超时了",streak:2})});
  const f3=ev(3,"failure","MODEL · 模型那边出错了",{payload_json:JSON.stringify({code:"MODEL",note:"HTTP 503",streak:1})});
  const toolErr=ev(4,"error","没给标题",{tool:"todo.create",payload_json:JSON.stringify({args:{},result:{ok:false,summary:"没给标题",error:{code:"bad_args",message:"没给标题",hint:"再调一次，带上 title"}}})});
  const l1=failLineOf(f1); eq(l1.code,"TIMEOUT","码"); eq(l1.title,"等太久了","人话"); eq(l1.hint,"","失败事件本身不编建议"); eq(l1.why,"连不上模型：timed out","原文"); eq(failBadge(l1),"","首败无徽标");
  const tl=failLineOf(toolErr); eq(tl.code,"bad_args","工具错误码"); eq(tl.hint,"再调一次，带上 title","建议原样来自 error.hint"); eq(tl.title,"没给标题","工具错误标题"); eq(failBadge(tl),"","工具错误不标已停");
  eq(hintOfEvent(toolErr),"再调一次，带上 title","取建议"); eq(hintOfEvent(f1),"","失败事件不经 hintOfEvent 取建议"); eq(l1.hint,"","旧失败事件没带建议"); eq(failLineOf(ev(1,"failure","TIMEOUT · 等太久了",{payload_json:JSON.stringify({code:"TIMEOUT",note:"x",hint:"网络抖动多半是暂时的；连续两次超时再考虑换源"})})).hint,"网络抖动多半是暂时的；连续两次超时再考虑换源","失败事件带 payload.hint 原样显示"); eq(failLineOf(ev(2,"failure","TIMEOUT · 等太久了",{payload_json:JSON.stringify({code:"TIMEOUT",note:"x",hint:"  "})})).hint,"","空白建议不显示"); eq(hintOfEvent(ev(9,"error","x",{payload_json:"not json"})),"","坏 payload 不炸");
  eq(failLineOf(ev(5,"error","裸错")).hint,"","没有 payload 就没有建议"); eq(failLineOf(ev(6,"tool","加了待办")).count,0,"普通行不标失败");
  const one=foldFailLines([ev(10,"router","收到，开始规划"),f1]); eq(one.length,2,"首败不合并"); eq(one[1].count,1,"首败 count"); eq(one[1].stopped,false,"首败未停");
  const run=foldFailLines([f1,ev(11,"router","从第 1 步接着做"),f2]); eq(run.length,2,"同因二败合并成一行"); eq(run[1].count,2,"合并 count"); eq(run[1].stopped,true,"已停"); eq(failBadge(run[1]),"第 2 次失败 · 已停","徽标"); eq(run[1].event.id,2,"行上显示最新一条"); eq(run[1].why,"连不上模型：又超时了","最新原因"); eq(run[1].previous.length,1,"可展开前一次"); eq(run[1].previous[0].event.id,1,"前一次是第 1 条"); eq(run[1].ids,[1,2],"ids 含全部");
  const run3=foldFailLines([f1,ev(11,"router","x"),f2,ev(12,"result","等太久了"),ev(13,"failure","TIMEOUT · 等太久了",{payload_json:JSON.stringify({code:"TIMEOUT",note:"第三次",streak:3})})]); eq(run3.filter(l=>l.event.kind==="failure").length,1,"三连同因仍一行"); eq(run3.length,3,"三连同因 + 一条收尾 + router 共 3 行"); const r3=run3[run3.length-1]; eq(r3.count,3,"第三次"); eq(failBadge(r3),"第 3 次失败 · 已停","三连徽标"); eq(r3.previous.length,2,"可展开前面两次"); eq(r3.previous.map(p=>p.event.id),[1,2],"前两次顺序"); eq(r3.previous.map(p=>p.count),[1,2],"前两次各记到当时是第几次"); eq(run3[1].event.kind,"result","收尾行留在原处"); eq(run3[0].event.kind,"router","router 行留在原处");
  const diff=foldFailLines([f1,f3]); eq(diff.length,2,"不同因不合并"); eq(diff[1].count,1,"换因重新数"); eq(diff[1].stopped,false,"换因未停");
  const afterAlt=foldFailLines([f2,ev(20,"alt","换个做法：换条路"),ev(21,"router","换个做法 · 从第 1 步接着做"),f3]); eq(afterAlt.length,4,"换做法重新起行（失败行、换做法行、router 行、新失败行）"); eq(afterAlt[3].count,1,"换做法后不合并"); eq(afterAlt[1].event.kind,"alt","换做法行保留");
  const afterAltSame=foldFailLines([f1,f2,ev(20,"alt","换个做法"),ev(21,"failure","TIMEOUT · 等太久了",{payload_json:JSON.stringify({code:"TIMEOUT",note:"换路后",streak:1})})]); eq(afterAltSame.length,3,"换做法后同因是新行（失败行、换做法行、新失败行）"); eq(afterAltSame[2].count,1,"换做法后 count=1"); eq(afterAltSame[2].stopped,false,"换做法后未停");
  const tools=foldFailLines([f1,ev(30,"error","没给标题",{tool:"todo.create",payload_json:toolErr.payload_json}),ev(31,"error","没给 id",{tool:"todo.update",payload_json:JSON.stringify({result:{error:{code:"bad_args",hint:"先用 todo.list 拿到 id"}}})})]); eq(tools.length,3,"不同工具的工具错误各自成行不合并"); eq(tools[1].count,1,"工具错误 count=1"); eq(tools[1].ids,[30],"工具错误 ids 单条");
  // ---- v0.78：连续同 code 同工具的 error 合并为一行（AGENT §14.4） ----
  const te1=ev(50,"error","没给标题",{tool:"todo.create",payload_json:JSON.stringify({result:{error:{code:"BAD_INPUT",message:"没给标题",hint:"再调一次，带上 title",retryable:false}}})});
  const te2=ev(51,"error","没给标题（还是没带）",{tool:"todo.create",payload_json:JSON.stringify({result:{error:{code:"BAD_INPUT",message:"还是没给标题",hint:"这次记得带上 title",retryable:false}}})});
  const mrg=foldFailLines([f1,te1,te2]); eq(mrg.length,2,"同工具同 code 连错两次合并成一行"); eq(mrg[1].count,2,"error 合并 count=2"); eq(mrg[1].ids,[50,51],"error 合并 ids"); eq(mrg[1].previous.length,1,"error 合并留前一次"); eq(mrg[1].previous[0].event.id,50,"previous 是前一条"); eq(mrg[1].event.id,51,"event 取最新"); eq(mrg[1].stopped,true,"error 合并已停"); eq(failBadge(mrg[1]),"第 2 次失败 · 已停","error 合并徽标"); eq(mrg[1].hint,"这次记得带上 title","hint 取最新"); eq(mrg[1].why,"还是没给标题","why 取最新");
  const nm=foldFailLines([te1,ev(52,"tool","加了待办",{tool:"todo.create"}),te2]); eq(nm.length,3,"中间夹了别的事件不合并"); eq(nm[2].count,1,"被打断后重新数");
  const nd=foldFailLines([te1,ev(53,"error","没给标题",{tool:"todo.update",payload_json:JSON.stringify({result:{error:{code:"BAD_INPUT",message:"没给标题",hint:"先 todo.list",retryable:false}}})})]); eq(nd.length,2,"换了工具不合并"); eq(nd[1].count,1,"换工具重新数");
  const nc=foldFailLines([te1,ev(54,"error","超时",{tool:"todo.create",payload_json:JSON.stringify({result:{error:{code:"TIMEOUT",message:"超时",hint:"再试",retryable:true}}})})]); eq(nc.length,2,"同工具换了 code 不合并"); eq(nc[1].count,1,"换 code 重新数");
  const okm=foldFailLines([ev(55,"error","裸错",{tool:"todo.create"}),ev(56,"error","又裸错",{tool:"todo.create"})]); eq(okm.length,2,"旧事件没有 code 不合并");
  const unknown=foldFailLines([ev(40,"failure","WEIRD · 新码",{payload_json:JSON.stringify({code:"WEIRD",note:"x"})})]); eq(unknown[0].title,"WEIRD · 新码","不认识的码用原文");
    // ---- v0.72 等待中 ----
  const w=waitView("", 9); eq(w.code,"RUNNING","等待码"); eq(w.label,"等待中","等待标题"); eq(w.title,"在等模型回话","无工具"); eq(w.desc,"这一步跑得慢。它没死，也还没出结果——先别点重试，会重复执行。","等待说明"); eq(w.secs,9,"等了几秒"); eq(w.acts.map(a=>a.label),["再等等","中断"],"等待按钮"); eq(w.acts[0].pri,true,"首按钮实心");
  eq(waitView("todo.create", 3.9).secs,3,"秒数向下取整"); eq(waitView("todo.create", 0).secs,1,"不足一秒也算 1"); eq(waitView("todo.create", 4).title,"正在等「todo.create」的结果","显示工具名");
  eq(waitVisible(true, 1000, 8999),false,"8 秒前不转等待"); eq(waitVisible(true, 1000, 9000),true,"满 8 秒转等待"); eq(waitVisible(false, 1000, 20000),false,"不在跑不显示");
  eq(waitSecs(1000, 9500),8,"已等秒数"); eq(waitSecs(1000, 500),0,"时钟回拨按 0");
  eq(WAIT_FIRST_MS,15000,"首段 15 秒"); eq(WAIT_STEP_MS,15000,"再等等 +15 秒"); eq(WAIT_MAX_MS,60000,"封顶 60 秒");
  // ---- v0.76 失败三步收口 ----
  {
    type FE = FailEvLike;
    let nid = 600;
    const E=(kind:string, summary:string, o:{tool?:string|null;p?:Record<string,unknown>}={}):FE=>({id:++nid,kind,summary,tool:o.tool??null,payload_json:o.p?JSON.stringify(o.p):null});
    const evs=[E("router","收到，开始规划"),E("tool","加了待办",{tool:"todo.create"}),E("tool","搜了速记",{tool:"note.search"}),E("failure","401 · 模型连不上了",{p:{code:"401",note:"HTTP 401",streak:1,step:2,kept:2}})];
    const k1=keepInfo(evs,2,"401"); eq(k1.steps,2,"步数"); eq(k1.kept,2,"做成 2 件"); eq(k1.tools,["todo.create","note.search"],"工具名去重保序"); eq(k1.attempts,1,"首停 1 次");
    const l1=failImpact(k1,6); eq(l1[0],"已完成 2 / 6 步 · 做过的都留着","步数行"); eq(l1[1],"已做成 2 件（todo.create、note.search）","件数行带工具名"); eq(l1.length,2,"首停不出次数行");
    const k2=keepInfo([E("router","从第 3 步接着做 · 前面 2 步不重跑"),E("tool","加了待办",{tool:"todo.create"}),E("failure","401 · 模型连不上了",{p:{code:"401",note:"又 401",streak:2,step:3,kept:1}})],3,"401"); eq(k2.steps,3,"payload 步数优先"); eq(k2.kept,1,"整趟累计：router 之前的工具结果也算"); eq(k2.attempts,1,"本趟只有一条 failure 事件：只算 1 次");
    eq(failImpact(k2,6)[0],"已完成 3 / 6 步 · 做过的都留着","步数达到计划"); eq(failImpact({steps:0,kept:0,tools:[],attempts:0})[0],"还没完成一步 · 现场都留着","零步不丢现场"); eq(failImpact({steps:2,kept:0,tools:[],attempts:0},0)[0],"已完成 2 步 · 做过的都留着","无计划不带分母"); eq(failImpact({steps:0,kept:0,tools:[],attempts:2})[2],"同一个原因已停 2 次","连败次数行");
    eq(failImpact({steps:1,kept:4,tools:["a","b","c","d"],attempts:0})[1],"已做成 4 件（a、b、c 等）","工具名最多三个加等");
    eq(keepInfo([E("router","收到，开始规划"),E("failure","TIMEOUT · 等太久了",{p:{code:"TIMEOUT"}})],1,"TIMEOUT").steps,1,"旧事件缺 payload 退回任务步数"); eq(keepInfo([E("failure","TIMEOUT · 等太久了",{p:{code:"TIMEOUT"}}),{kind:"failure",summary:"x",payload_json:"bad"}],0,"TIMEOUT").kept,0,"坏 payload 不炸");
    eq(keepInfo([E("router","收到"),E("failure","401 · x",{p:{code:"401"}}),E("failure","401 · x",{p:{code:"401",step:1,kept:0}})],1,"401").attempts,2,"同因两连败"); eq(keepInfo([E("router","收到"),E("failure","401 · x",{p:{code:"401"}}),E("failure","TIMEOUT · y",{p:{code:"TIMEOUT"}})],1,"TIMEOUT").attempts,1,"换因断连败");
    // 真机回归（v0.76 首轮 D1）：接着做后同因二停，router 夹在两次 failure 之间，连败必须是 2 且第三行要出。
    const d1=keepInfo([E("router","收到，开始规划"),E("tool","查了待办",{tool:"todo.list"}),E("failure","MODEL · 模型那边出错了",{p:{code:"MODEL",note:"503",streak:1,step:1,kept:1}}),E("router","从第 2 步接着做 · 前面 1 步不重跑"),E("failure","MODEL · 模型那边出错了",{p:{code:"MODEL",note:"503",streak:2,step:1,kept:0}})],1,"MODEL");
    eq(d1.steps,1,"续跑二停步数取最新 payload"); eq(d1.kept,1,"接着做不清掉先前做成的那件"); eq(d1.attempts,2,"续跑二停 attempts=2");
    eq(failImpact(d1,12),["已完成 1 / 12 步 · 做过的都留着","已做成 1 件（todo.list）","同一个原因已停 2 次"],"连败影响行三行齐");
    // 401 / NO_MODEL：没改过配置时首按钮是「去设置」；改过配置（modelFixed）换成「接着做」。
    const c401=failViewAfter("401",{steps:2,total:12,raw:"HTTP 401"},{sameStreak:1}); eq(c401.acts.map(a=>a.key),["settings","later"],"401 未改配置先给去设置");
    const c401f=failViewAfter("401",{steps:2,total:12,raw:"HTTP 401"},{sameStreak:1,modelFixed:true}); eq(c401f.acts.map(a=>a.label),["接着做","稍后"],"401 改过配置给接着做"); eq(c401f.acts[0].pri,true,"接着做是主动作"); eq(c401f.alt,false,"改配置后不算换做法"); eq(c401f.stopped,false,"单次失败未停"); eq(c401f.desc.includes("连停"),false,"首败不追加连败句");
    const c401f2=failViewAfter("401",{steps:2,total:12,raw:"HTTP 401"},{sameStreak:2,modelFixed:true}); eq(c401f2.alt,false,"401 改配置后二败仍走接着做"); eq(c401f2.stopped,true,"二败已停"); eq(c401f2.desc.includes("同一处已经连停 2 次，这次从停下的这步接着做，前面做过的不会重跑。"),true,"改配置后连败说明");
    const c401nc=failViewAfter("401",{steps:2,total:12,raw:"HTTP 401"},{sameStreak:2}); eq(c401nc.acts[0].key,"settings","401 未改配置连败仍给去设置"); eq(c401nc.stopped,true,"未改配置连败也标已停"); eq(c401nc.desc.includes("改好配置后再从停下的这步接着做"),true,"未改配置连败说明");
    const cnm=failViewAfter("NO_MODEL",{steps:0,total:12,raw:""},{modelFixed:true}); eq(cnm.acts[0].label,"接着做","NO_MODEL 改过配置也给接着做");
    const cm=failViewAfter("MODEL",{steps:1,total:12,raw:"HTTP 503"},{sameStreak:2}); eq(cm.desc.includes("换个做法再试，或者稍后从这里接着做。"),true,"MODEL 连败说明"); eq(failViewAfter("MODEL",{steps:1,total:12,raw:"HTTP 503"},{sameStreak:2,modelFixed:true}).acts[0].label,"换个做法","modelFixed 不影响非配置错误");
    eq(modelFixedSince(0,1000),false,"没改过配置"); eq(modelFixedSince(2000,1000),true,"失败之后改过配置"); eq(modelFixedSince(1000,1000),false,"改配置早于这次失败不算"); eq(modelFixedSince(1000,null),true,"没有失败时间时按已有配置算改过");
    const old=keepInfo([E("router","收到"),E("tool","a",{tool:"todo.list"}),E("failure","TIMEOUT · 等太久了",{p:{code:"TIMEOUT"}})],1,"TIMEOUT"); eq(old.kept,1,"旧事件从工具事件数件数"); eq(failImpact(old,0),["已完成 1 步 · 做过的都留着","已做成 1 件（todo.list）"],"旧事件影响行两行");
    eq(keepInfo([E("failure","MODEL · x",{p:{code:"MODEL"}}),E("router","换个做法 · 从第 2 步接着做"),E("alt","换个做法：换条路"),E("failure","MODEL · x",{p:{code:"MODEL"}})],1,"MODEL").attempts,1,"换个做法（alt）之后重新数");
    eq(retryNote(0),"从头接着做 · 还没有已完成的步","零步续做"); eq(retryNote(2),"已从第 3 步接着做 · 前面 2 步不重跑","接着做回执"); eq(retryNote(-1),"从头接着做 · 还没有已完成的步","负数兜底");
    const e1=resumeEcho([E("router","收到，开始规划"),E("tool","x"),E("failure","401 · 模型连不上了",{p:{code:"401"}}),E("router","从第 3 步接着做 · 前面 2 步不重跑"),E("tool","x")]);
    eq(e1?.from,3,"回执步号"); eq(e1?.saved,2,"回执已存步数"); eq(e1?.alt,false,"非换做法"); eq(e1?.text,"已从第 3 步接着做 · 前面 2 步不重跑","回执文案");
    eq(resumeEcho([E("router","收到，开始规划")]),null,"普通起手无回执"); eq(resumeEcho([]),null,"空事件无回执");
    eq(resumeEcho([E("router","从第 1 步接着做 · 前面 0 步不重跑")])?.text,"从头接着做 · 还没有已完成的步","第 1 步续做");
    eq(resumeEcho([E("router","换个做法 · 从第 4 步接着做 · 前面 3 步不重跑")])?.text,"换个做法 · 已从第 4 步接着做 · 前面 3 步不重跑","换做法回执"); eq(resumeEcho([E("router","换个做法 · 从第 4 步接着做 · 前面 3 步不重跑")])?.alt,true,"换做法标记");
    eq(resumeEcho([E("router","从第 3 步接着做 · 前面 2 步不重跑"),E("router","收到，开始规划")]),null,"最后一条 router 是起手时不算续做");
  }
  // ---- v0.78 工具失败契约（TOOLS §16）----
  {
    eq(retryLabel(true),"可再试一次","retryable=true 给再试一次"); eq(retryLabel(false),"换个做法","retryable=false 给换个做法"); eq(retryLabel(null),"","没声明不猜");
    eq(keptNote({results:[1,2]}),"已保留 2 条结果","搜索结果数条数"); eq(keptNote({results:[]}),"已保留 0 条结果","空结果也是 0 条");
    eq(keptNote({clips:[{id:1},{id:2},{id:3}],untrusted:true,needle:"x"}),"已保留 3 条结果","剪贴板条目数条数");
    eq(keptNote({stdout:"a\r\nb\r\n",stderr:""}),"已保留命令输出（2 行）","命令输出数行"); eq(keptNote({stdout:"",stderr:"",timed_out:true}),"已保留命令现场（还没输出）","没有任何输出也留现场");
    eq(keptNote({path:"C:/a.txt",excerpt:"一二三",untrusted:true}),"已保留摘录（3 字）","摘录数字数");
    eq(keptNote({whatever:1}),"已保留现场","不认识的结构保守说已保留现场"); eq(keptNote(null),"","没有 partial 不说"); eq(keptNote([1,2]),"","数组不算 partial"); eq(keptNote({}),"","空对象不说");
    const te=ev(700,"error","命令 1 秒还没返回，已超时中断",{tool:"shell.run",payload_json:JSON.stringify({args:{},result:{ok:false,summary:"命令 1 秒还没返回，已超时中断",error:{code:"TIMEOUT",message:"命令 1 秒还没返回，已超时中断",hint:"命令可能已经执行了一半，先 shell.job 看输出再决定换做法",retryable:false,cause:"timeout",partial:{cmd:"ping -n 6 127.0.0.1",stdout:"",stderr:"",timed_out:true}}}})});
    const tline=failLineOf(te); eq(tline.code,"TIMEOUT","工具错误码原样大写"); eq(tline.retryable,false,"工具声明 retryable=false"); eq(tline.retryable===false,true,"shell.run 超时不能原样再试"); eq(retryLabel(tline.retryable),"换个做法","界面按声明给换个做法"); eq(tline.kept,"已保留命令现场（还没输出）","partial 变成已保留行"); eq(tline.cause,"timeout","cause 带出来");
    eq(tline.hint,"命令可能已经执行了一半，先 shell.job 看输出再决定换做法","hint 原样"); eq(tline.why,"命令 1 秒还没返回，已超时中断","原因原样");
    const we=ev(701,"error","「一个搜不到的词」的搜索没找到结果",{tool:"web.search",payload_json:JSON.stringify({args:{},result:{ok:false,summary:"「一个搜不到的词」的搜索没找到结果",error:{code:"NO_RESULT",message:"「一个搜不到的词」的搜索没找到结果",hint:"换个更具体的词，或去掉时间限制再试",retryable:false,cause:"notfound",partial:{query:"一个搜不到的词",results:[],untrusted:true}}}})});
    const wline=failLineOf(we); eq(wline.code,"NO_RESULT","NO_RESULT 码"); eq(wline.retryable,false,"NO_RESULT 不可重试"); eq(wline.kept,"已保留 0 条结果","NO_RESULT 的 partial 也显示"); eq(wline.hint,"换个更具体的词，或去掉时间限制再试","hint 来自工具");
    const oldErr=ev(702,"error","没给标题",{tool:"todo.create",payload_json:JSON.stringify({result:{error:{code:"bad_args",hint:"再调一次，带上 title"}}})});
    const oline=failLineOf(oldErr); eq(oline.retryable,null,"旧事件没声明 retryable 不猜"); eq(retryLabel(oline.retryable),"","旧事件不出标签"); eq(oline.kept,"","旧事件没有 partial 不出已保留行");
    const okLine=failLineOf(ev(703,"tool","加了待办",{tool:"todo.create"})); eq(okLine.retryable,null,"普通工具行没有失败声明"); eq(okLine.kept,"","普通工具行没有已保留");
  }
  // ---- v0.86 流式回话进度 ----
  {
    eq(streamView(null).active, false, "没有 live 不显示回话");
    eq(streamView({ elapsed_ms: 500, content_chars: 0, reasoning_chars: 0, tool_chars: 0, streamed: false, started_at: 0 }).active, false, "一个字都没回不算在回话");
    const sv = streamView({ elapsed_ms: 900, content_chars: 0, reasoning_chars: 12, tool_chars: 0, streamed: true, started_at: 0 });
    eq(sv.active, true, "思考也算在回话"); eq(sv.label, "正在思考", "只有思考"); eq(sv.chars, 12, "字数"); eq(sv.short, "正在思考 · 已收到 12 字", "短句");
    const sc = streamView({ elapsed_ms: 900, content_chars: 8, reasoning_chars: 3, tool_chars: 0, streamed: true, started_at: 0 });
    eq(sc.label, "正在回话", "有正文就以正文为主"); eq(sc.text, "已收到 正文 8 字 · 思考 3 字 · 回话完整后一次写进时间线", "正文+思考"); eq(sc.text.includes("\n"), false, "半句话不换行进时间线");
  eq(streamView({ elapsed_ms: 1, content_chars: 8, reasoning_chars: 0, tool_chars: 9, streamed: true, started_at: 0 }).label, "正在拟调用", "工具参数在涨时以拟调用为主");
    eq(streamView({ elapsed_ms: 1, content_chars: 0, reasoning_chars: 0, tool_chars: 20, streamed: true, started_at: 0 }).label, "正在拟调用", "只有工具参数");
    eq(streamView({ elapsed_ms: 1, content_chars: -3, reasoning_chars: 0, tool_chars: 0, streamed: true, started_at: 0 }).active, false, "负数字数按没有");
    eq(streamView({ elapsed_ms: 1, content_chars: 5, reasoning_chars: 0, tool_chars: 9, streamed: true, started_at: 0 }).text, "已收到 正文 5 字 · 参数 9 字 · 回话完整后一次写进时间线", "正文+参数");
  }
  // ---- v0.93 失败块回滚入口 ----
  {
    const rows: ChangeRowLike[] = [
      { id: 11, task_id: 5, tool: "file.write", undoable: true, undone_at: null },
      { id: 12, task_id: 5, tool: "file.edit", undoable: true, undone_at: null },
      { id: 13, task_id: 5, tool: "shell.run", undoable: false, undone_at: null },
      { id: 14, task_id: 5, tool: "todo.create", undoable: true, undone_at: 1700000000000 },
      { id: 15, task_id: 6, tool: "file.write", undoable: true, undone_at: null },
      { id: 16, task_id: null, tool: "file.edit", undoable: true, undone_at: null },
    ];
    const w = failWrites(rows, 5);
    eq(w.undoable, 2, "只数这一轮还没撤的可撤销写操作");
    eq(w.total, 4, "这一轮全部写操作含不可撤销与已撤的");
    eq(w.undone, 1, "已撤处数");
    eq(w.ids, [11, 12], "可撤销 id 列表");
    eq(failWrites(rows, 6).undoable, 1, "另一轮各算各的");
    eq(failWrites(rows, null).undoable, 0, "没有任务不算");
    eq(failWrites(rows, 99), { undoable: 0, total: 0, undone: 0, ids: [] }, "没有写操作的空态");
    eq(failWrites([{ id: 1, task_id: 3, undoable: 1, undone_at: null }], 3).undoable, 1, "后端数字 1 也认");
    eq(failUndoLabel(w), "撤回这一轮的 2 处", "按钮文案带处数");
    eq(failUndoLabel(failWrites(rows, 6)), "撤回这一轮的 1 处", "一处");
    eq(failUndoLabel(failWrites(rows, 99)), "", "没得撤就不出按钮");
    eq(failUndoNote(w).includes("这一轮动过 4 处"), true, "说明说清动过几处（含不可撤销与已撤的，账才对得上）");
    eq(failUndoNote(w).includes("其中 2 处可撤回"), true, "可撤回的处数单独说");
    eq(failUndoNote(w).includes("步骤不作废"), true, "说明说清步骤不作废");
    eq(failUndoNote(w).includes("另有 1 处只留痕、撤不回"), true, "有不可撤销的写操作时补一句");
    eq(failUndoNote(w).includes("已撤 1 处"), true, "撤过的照实说");
    eq(failUndoNote(failWrites(rows, 6)), "这一轮动过 1 处，撤了文件与内容回到动手前 · 步骤不作废", "全是可撤销时不提留痕");
    eq(failUndoNote({ undoable: 2, total: 4, undone: 2, ids: [] }).includes("另有"), false, "撤过的也算可撤的不算留痕");
    eq(failUndoNote({ undoable: 2, total: 4, undone: 2, ids: [] }).includes("已撤 2 处"), true, "撤过的照实说（二）");
    const mixed = failWrites([
      { id: 21, task_id: 9, tool: "todo.create", undoable: true, undone_at: null },
      { id: 22, task_id: 9, tool: "todo.create", undoable: true, undone_at: null },
      { id: 23, task_id: 9, tool: "shell.run", undoable: false, undone_at: null },
    ], 9);
    eq(failUndoNote(mixed), "这一轮动过 3 处，其中 2 处可撤回，撤了文件与内容回到动手前 · 步骤不作废（另有 1 处只留痕、撤不回）", "混合轮：动过 3 处含只留痕的，可撤回 2 处");
    eq(failUndoLabel(mixed), "撤回这一轮的 2 处", "混合轮按钮只报可撤回的处数");
    // 只传部分字段（旧调用方 / 测试构造只给 undoable）时不崩、按可撤回数说
    eq(failUndoNote({ undoable: 2, total: 0, undone: 0, ids: [] }), "这一轮动过 2 处，撤了文件与内容回到动手前 · 步骤不作废", "total 缺省时退回按可撤回数说");
    eq(failUndoNote(failWrites(rows, 99)), "", "没得撤说明为空");
    eq(failUndoToast(2, 0), "已撤回这一轮的 2 处 · 接着做不用重来", "撤完回执");
    eq(failUndoToast(1, 1), "已撤回这一轮的 1 处 · 还有 1 处可撤", "还有剩的回执");
    eq(failUndoToast(0), "已经没有什么可撤回的了", "空回执");
  }
  console.log("failInfo: 全部自测通过（" + ok + " 项断言）");
}