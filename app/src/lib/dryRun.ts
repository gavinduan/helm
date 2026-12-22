/**
 * v0.81 干跑「将改什么」（TOOLS §16.3 ②）。
 * 审批事件 payload.dry 是 Rust agent::dry_run 的返回：
 *   成功 { ok:true, summary:"将新建 …", data:{ dry:true, lines:[…] } }
 *   失败 { ok:false, summary:"…", error:{ code:"BAD_INPUT", message, hint, retryable, cause? } }
 * 这里只做「给人看」的整形：成功时列出将发生的事，失败时说明这一处会失败、
 * 但审批仍然可以选择允许（让工具照着试一次，失败会原样进时间线）。
 */
/** 审批卡很矮（约 293px）：干跑清单最多展开几行，剩下的压成一行「还有 N 条」。 */
export const DRY_SHOWN = 4;

export interface DryView {
  /** 干跑成功：列出将要发生的事；失败：预告这一处会失败，但仍可放行。 */
  ok: boolean;
  title: string;
  lines: string[];
  summary: string;
  /** 失败时的稳定码（大写，如 BAD_INPUT / EXISTS / NOT_UNIQUE）。 */
  code: string;
  hint: string;
  retryable: boolean;
  /** 被折叠的行数（0 = 全部都在 lines 里）。 */
  more: number;
}


function str(v: unknown): string {
  return typeof v === "string" ? v.trim() : v === null || v === undefined ? "" : String(v).trim();
}

/**
 * v0.95：成功框的标题随动作性质走。写数据的工具仍然是「将改什么」；
 * 只读/启动/切换类 act 工具（shell.run、app.launch、window.focus、screen.capture、
 * task.spawn、file.open 等）说「将做什么」，因为清单里写的是它要跑/要截/要派什么，
 * 而不是要改哪一处数据。只依赖 summary + data.lines，不需要知道工具名。
 */
export const DRY_ACT_TOOLS: ReadonlySet<string> = new Set([
  "app.launch", "window.focus", "shell.run", "shell.job", "task.spawn", "screen.capture", "file.open",
]);

/** 按工具名给成功框定标题：是只读/启动类 act 工具就给「将做什么」，其余（含未知工具）保持「将改什么」。 */
export function dryTitle(tool: string): string {
  return DRY_ACT_TOOLS.has(str(tool)) ? "将做什么" : "将改什么";
}

export function dryView(raw: unknown, tool = ""): DryView | null {
  if (!raw || typeof raw !== "object") return null;
  const d = raw as Record<string, unknown>;
  const ok = d.ok === true;
  const summary = str(d.summary);
  const data = d.data && typeof d.data === "object" ? (d.data as Record<string, unknown>) : {};
  const lines = Array.isArray(data.lines)
    ? data.lines.map(str).filter((x) => x.length > 0)
    : [];
  if (ok) {
    // 没有逐条预告的工具（只给了影响说明）不额外画框，避免和上面的影响句重复。
    if (!lines.length) return null;
    const shown = lines.slice(0, DRY_SHOWN);
    return { ok: true, title: dryTitle(tool), lines: shown, summary, code: "", hint: "", retryable: false, more: lines.length - shown.length };
  }
  const e = d.error && typeof d.error === "object" ? (d.error as Record<string, unknown>) : {};
  const code = str(e.code) || "ERROR";
  const hint = str(e.hint);
  return {
    ok: false,
    title: "这一处会失败",
    lines,
    summary: str(e.message) || summary || "干跑没过：这一步按现在的参数会失败",
    code,
    hint,
    retryable: e.retryable === true,
    more: 0,
  };
}

// ---- 自测：node helm/app/src/lib/dryRun.ts ----
let checks = 0;
function eq(a: unknown, b: unknown, msg: string): void {
  checks++;
  if (a !== b) throw new Error("dryRun 自测失败：" + msg + "（实际 " + JSON.stringify(a) + "，期望 " + JSON.stringify(b) + "）");
}
function ok(c: boolean, msg: string): void {
  checks++;
  if (!c) throw new Error("dryRun 自测失败：" + msg);
}

{
  // 旧事件没有 dry：不出框。
  eq(dryView(undefined), null, "undefined → null");
  eq(dryView(null), null, "null → null");
  eq(dryView("x"), null, "字符串 → null");
  // 成功：列出每一行，去掉空行。
  const v = dryView({ ok: true, summary: "将新建 C:\\tmp\\a.md", data: { dry: true, lines: ["新建文件 C:\\tmp\\a.md", "  ", "写入 3 字节 · 2 行"] } });
  ok(v !== null, "成功有视图");
  eq(v!.ok, true, "ok");
  eq(v!.title, "将改什么", "成功标题");
  eq(v!.lines.length, 2, "空行被剔掉");
  eq(v!.lines[1], "写入 3 字节 · 2 行", "逐行原文");
  eq(v!.more, 0, "两行没有省略");
  // 成功但只有影响说明、没有逐行预告：不画框。
  eq(dryView({ ok: true, summary: "打开「记事本」", data: { dry: true, lines: [] } }), null, "没有行 → null");
  eq(dryView({ ok: true, summary: "x" }), null, "没有 data → null");
  // 紧凑版：最多显示 4 行，其余压成「还有 N 条」。
  const many = dryView({ ok: true, summary: "s", data: { lines: Array.from({ length: 12 }, (_, i) => "行" + (i + 1)) } });
  eq(many!.lines.length, 4, "最多显示 4 行");
  eq(many!.lines[3], "行4", "显示位置");
  eq(many!.more, 8, "还有 8 条");
  const six = dryView({ ok: true, summary: "s", data: { lines: ["a", "b", "c", "d", "e", "f"] } });
  eq(six!.lines.length, 4, "6 行显示 4 行");
  eq(six!.more, 2, "剩 2 条");
  const four = dryView({ ok: true, summary: "s", data: { lines: ["a", "b", "c", "d"] } });
  eq(four!.more, 0, "4 行全部显示无省略");
  eq(four!.lines.length, 4, "4 行");
  // 失败：错误码 + 人话 + 提示，retryable 透传。
  const b = dryView({ ok: false, summary: "在 a.md 里这段原文找到了 2 处", error: { code: "NOT_UNIQUE", message: "在 a.md 里这段原文找到了 2 处", hint: "把 old 写长一点，只留一处；或者传 all=true", retryable: false, cause: "notfound" } });
  ok(b !== null, "失败有视图");
  eq(b!.ok, false, "失败 ok");
  eq(b!.title, "这一处会失败", "失败标题");
  eq(b!.code, "NOT_UNIQUE", "稳定码");
  eq(b!.summary, "在 a.md 里这段原文找到了 2 处", "失败说明");
  eq(b!.hint, "把 old 写长一点，只留一处；或者传 all=true", "提示原文");
  eq(b!.retryable, false, "retryable 透传");
  const r = dryView({ ok: false, summary: "超时", error: { code: "TIMEOUT", message: "超时", hint: "再试", retryable: true } });
  eq(r!.retryable, true, "retryable=true 透传");
  // 缺 code / hint / message 时给兜底，不显示 undefined。
  const bare = dryView({ ok: false });
  eq(bare!.code, "ERROR", "缺 code 兜底");
  eq(bare!.hint, "", "缺 hint 为空");
  ok(!bare!.summary.includes("undefined"), "缺 message 不出现 undefined");
  // 数值/对象类型也不崩。
  const odd = dryView({ ok: true, summary: 5, data: { lines: [1, null, "留下"] } });
  eq(odd!.lines.join("|"), "1|留下", "非字符串行转成文字，null 变空行剔除");
  eq(odd!.more, 0, "两行无省略");

  // v0.95：读/启动类 act 工具的干跑框说「将做什么」，写数据的工具仍是「将改什么」。
  for (const t of ["app.launch", "window.focus", "shell.run", "shell.job", "task.spawn", "screen.capture", "file.open"]) {
    eq(dryView({ ok: true, summary: "s", data: { dry: true, lines: ["一行"] } }, t)!.title, "将做什么", t + " 用将做什么");
  }
  eq(dryView({ ok: true, summary: "s", data: { dry: true, lines: ["一行"] } }, "file.write")!.title, "将改什么", "file.write 仍是将改什么");
  eq(dryView({ ok: true, summary: "s", data: { dry: true, lines: ["一行"] } })!.title, "将改什么", "不给工具名保持旧标题");
  eq(dryView({ ok: false, summary: "s", error: { code: "X", message: "m", hint: "h" } }, "shell.run")!.title, "这一处会失败", "失败标题不随工具变");
  eq(dryTitle("task.spawn"), "将做什么", "dryTitle 识别");
  eq(dryTitle(""), "将改什么", "空名兜底");
  eq(dryTitle("unknown.tool"), "将改什么", "未知工具兜底");
}

console.log("dryRun: 全部自测通过（" + checks + " 项断言）");
