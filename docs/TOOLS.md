# Helm · Agent 工具系统 v0.15

> v0.3 的结论是「8 个不够，27 个刚好」。复盘后要修正：
> **27 个不是不够在数量，而是缺了 5 类底座能力。** 没有这些底座，工具加到 60 个也只是"能说更多"，仍然"做不完整"。
> v0.4 定 **44 个原生工具（P0 30 个）**，并把真正的问题从"给多少个"改成"**每轮只加载 9 个**"。
>
> v0.8 补了一层前置问题：**引导没做完时，工具面是什么样**（§14）。答案是——模块开关即工具开关，关掉的模块其工具组不进候选集。
>
> v0.15 补了回来时的工具面（§22）：**回来期间一个工具都没被调用**——三组数字全部由一次 `collect_away` 查出，不占轮次不耗 token；但它影响下一次 `schemas_for`（处理审批/答提问让任务从 `waiting` 回 `acting`，恢复冻结的 schema），而「全部标已读」与「好，继续」都不改 status——工具面的开关跟着 status 走，从不跟着 UI 走。被点开看过的「挡下」会投一条 `confidence=0.55` 的 Routine 候选。
>
> v0.14 补了提问的工具面（§21）：`ask_user` 从一行表格展开成真正的契约（加 `why` / `note` / `likely`）；它必须留在常驻九工具，因为需要提问的时刻永远在计划生成的那一轮；选项由模型一次生成、不查库（要真实数据就先查再问）；提问态 `schemas_for` 也返回空集；「按最可能的来」是一次工具调用的替代品，产出 `task.guessed` 加一条置信度 0.6 的记忆候选。
>
> v0.13 补了完成时的工具面（§20）：**汇报不需要工具**——终态任务的 `schemas_for` 返回空集，三行结果来自 `agent_events` 的既有事实而不是新调用；结果行的口径是「工具调用」不是「文件变更」，所以它和变更面板永远对不上数字，这是设计；handoff 后用户接手某一步不重新注入 schema（那是人的动作），只有重新下达目标才算新任务。
>
> v0.12 补了排队时的工具面：排队目标不经过 Router、不注入 schema、不花上下文；90 秒任务预算从 Promote 起算而不从 Submit 起算；审批仍然发生在轮到它、plan 出来之后，不在排队时提前问。见 §19。
>
> v0.9 补了失败分支：§7 的 `error` 只有三个字段，不够界面用。§16 把它扩成 `code / hint / retryable / partial / cause`，
> 并规定 **`retryable` 由工具声明、不由 UI 猜**——`shell.run` 超时可能已经执行了一半，不能当只读工具那样自动重试。
>
> v0.11 补的是「键不是工具」：39 条键位里没有一条绑定工具调用，键只触发界面动作；改键不改变权限（§18.2），键位表也不占 Agent 的预算与主动性（§18.4）。反过来，键盘让 ui.open / ui.focus 变得不必常用（§18.3）。
>
> v0.10 补了一条容易被做成工具的东西：**通知**（§17）。结论是投递权不在模型手里——
> 模型决定「说什么」，调度器决定「现在说不说、还剩几次」；`notify.send` 保留但语义改成「声明」（§17.5）；技能声明里加 `ritual` / `dedupe_minutes` / `quiet_ok` 三个字段，
> 返回里可带 `notify` 建议，由 Trigger 层裁决后落表，任何地方不许绕过表直接弹 UI。

---

## 0. v0.3 复盘：缺的不是数量，是底座

把 v0.3 的 27 个工具按"能不能独立完成一件事"过一遍，缺口很集中：

| 缺口 | 具体表现 | 后果 | 谁已经解决 |
|---|---|---|---|
| **感知** | 没有 screen / window / 运行中进程 | 用户说"这个报错"、"帮我点一下"，Agent 看不见 | Goose Computer Controller |
| **文件读的粒度** | 只有 file.read / search，没有 glob + grep + 分段读 | 大目录扫不动、大文件读不下、定位不到行 | Claude Code 的 Glob / Grep / Read 三件套 |
| **终端** | shell.run 一次性执行 | 装依赖、跑构建这种长任务会堵住整个 turn | Claude Code 后台 Bash、Cline run_commands |
| **执行底座** | 没有 checkpoint / undo_token / 回收站语义 | 不敢放开自主度，写操作一步一确认 | Cline checkpoints、OpenHands undo_edit |
| **编排** | 没有 plan / ask / 子 Agent / 工具发现 | 复杂目标拆不开；工具一多就塞爆 prompt | Claude TaskCreate、Cline spawn_agent、ToolSearch |
| **记忆分层** | agent_memory 一张表 + 关键词检索 | 稳定事实和零散事实混在一起，越用越糊 | Letta 的 core / archival / conversation 三层 |

**结论**：v0.4 的主线是补底座，不是堆连接器。连接器交给 MCP。

---

## 1. 五个开源产品，真实工具面长什么样

只列能在文档里核对到的（链接见文末）。

### 1.1 Claude Code（终端里的编码 Agent）

- **文件/搜索**：`Read`（带行号，也能读图/PDF/notebook）、`Write`、`Edit`（精确字符串替换）、`Glob`（按路径模式找文件）、`Grep`（按内容/正则搜）。
- **执行**：`Bash`（每条命令独立进程；支持后台任务）。
- **网页**：`WebFetch`、`WebSearch`。
- **人机**：`AskUserQuestion`（结构化提问）。
- **编排**：`TaskCreate` / `TaskUpdate`（任务拆分与依赖）、`Agent`/`Task`（子 Agent，独立 system prompt + 工具白名单）。
- **扩展**：Skills（`SKILL.md` 文件夹，启动只读 name + 一行 description，约 100 tokens，命中才加载全文）、Hooks（`PreToolUse` / `PostToolUse` / `SubagentStart` / `SubagentStop` / `Stop` / `PreCompact` 等生命周期）、MCP。
- **权限**：`allow` / `ask` / `deny` 规则可按工具+参数限定（如 `Bash(git push:*)`）；权限模式有 default / acceptEdits / plan / bypass。

**值得抄的**：读工具零摩擦、写工具要授权；`Edit` 精确替换而不是整文件重写；Skill 的"名字常驻、正文懒加载"。

### 1.2 Cline（VSCode / CLI 编码 Agent）

- **工具面**：`read_files`、`search_codebase`、`run_commands`、`fetch_web_content`、`apply_patch` 或 `editor`（二选一）、`skills`、`ask_question`、`submit_and_exit`、`spawn_agent`。
- **Plan / Act**：Plan 模式只读+搜索，不动文件；Act 模式继承同一份上下文继续做。
- **Checkpoints**：每轮工具调用后把工作区快照提交到一个**影子 git 仓库**，可随时 Compare / Restore，不影响真实 git 历史。
- **Subagents**：`spawn_agent` 开独立上下文，子 Agent 可用当前模式的内置工具，但**拿不到 MCP 工具**；批准一次 spawn 即批准其后续所有调用。

**值得抄的**：checkpoint 是"敢开 auto-approve"的前提；Plan/Act 是同一上下文的两段式，而不是两个会话。

### 1.3 Goose（Block，本地通用 Agent）

- **Developer 扩展**（默认开启）：shell、读写文件、精确编辑、目录树。
- **其他内置扩展**：Computer Controller（网页抓取、文件缓存、浏览器自动化）、Memory、Todo、Summon（子 Agent）、Skills、Chat Recall（历史检索）、Analyze、Extension Manager、Top of Mind。
- **扩展模型**：内置扩展 in-process 跑；外部能力一律走 MCP（官方 70+ 一方扩展 + 万级社区 server）。
- **Recipes**：YAML 打包 instructions + prompt + 需要的扩展 + 参数，可分享、可复用。

**值得抄的**：把"桌面控制"当成一个扩展（Computer Controller），而不是塞进主工具表；Recipe 是"技能"的另一种表达。

### 1.4 OpenHands（沙箱里的软件工程 Agent）

- **文件编辑**：`str_replace_editor`，子命令 `view` / `create` / `str_replace` / `insert` / `undo_edit`。
- **执行**：bash（沙箱内）、Python 代码执行。
- **浏览器**：`browser`（导航/点击/输入/截图）。
- **协作**：`think`、`delegate`（子 Agent）、`finish`。
- **形态**：一切动作都进事件流（Action → Observation），可回放。

**值得抄的**：一个编辑器工具的 5 个子命令 > 5 个独立工具；`undo_edit` 内建在编辑器里。

### 1.5 Letta / MemGPT（有状态 Agent）

- **记忆工具**：`core_memory_append`、`core_memory_replace`（常驻上下文的核心记忆）、`archival_memory_search`（长期归档检索）、`conversation_search`（历史会话检索）。
- **思路**：上下文窗口 = RAM，外部存储 = 磁盘，Agent 通过工具自己换页。

**值得抄的**：记忆不是一个"save/search"对，而是"常驻 / 归档 / 历史"三层；核心记忆必须**可改**，否则会越写越脏。

### 1.6 一张对照表

| | Claude Code | Cline | Goose | OpenHands | Letta | **Helm 要的** |
|---|---|---|---|---|---|---|
| 环境 | 仓库 | 仓库 | 本机 | 沙箱 | 对话 | **桌面** |
| 感知 | 文件系统 | 文件系统 | 屏幕/浏览器 | 浏览器 | 无 | **屏幕 + 窗口 + 系统** |
| 编辑 | Edit 精确替换 | apply_patch | edit_file | str_replace 5 子命令 | 无 | **file.edit 唯一匹配** |
| 撤销 | git 语义 | **checkpoint** | 无 | undo_edit | 无 | **checkpoint + undo_token** |
| 编排 | Task/子 Agent/Skill | Plan-Act/spawn | Summon/Recipe | delegate | 无 | **plan / spawn / skill** |
| 工具发现 | **ToolSearch 延迟加载** | 模式裁剪 | 扩展按需启用 | 固定小集 | 固定小集 | **tool.search + 9 个/轮** |
| 记忆 | CLAUDE.md | Memory Bank | Memory 扩展 | 无 | **三层** | **三层 + 可编辑** |

---

## 2. 六个可直接搬的模式

1. **摩擦梯度**：读 = 免打扰；写 = 一次批准；危险 = 批准 + 影响范围 + 二次确认。
   所有产品都这么分，不是审美，是因为读错一次没成本、写错一次有成本。
2. **精确编辑优于整文件重写**：`Edit` / `str_replace` / `apply_patch` 都是这个思路；失败时要回"最相似的 3 行"，否则模型会瞎猜。
3. **checkpoint 让自主度可以调高**：Cline 的影子 git 证明——用户敢开 auto-approve，不是信任模型，是信任能回滚。
4. **渐进披露**：Claude Code 的 Skill 只常驻一行描述、ToolSearch 只常驻工具名；Goose 用扩展开关。**工具数量增长必须靠"按需加载"消化，不能靠压缩描述。**
5. **子 Agent 是上下文工具，不是并行工具**：真正收益是"隔离噪声、只回摘要"；并行是顺带的。
6. **记忆要能改**：Letta 给了 replace，不是只给 append。只增不改的记忆三个月后必然自相矛盾。

---

## 3. Helm 不一样的地方（决定了不能照抄）

| | 编码 Agent | Helm |
|---|---|---|
| 用户目标 | "把这件事改对" | "把今天过顺" |
| 环境 | 一个仓库，可全文索引 | 整台 PC，不可全量索引 |
| 输入 | 用户打的字 | 字 + 屏幕 + 剪贴板 + 日程 + 事件 |
| 成功标准 | 测试通过 | 状态改变（待办完成、材料就绪、应用就位） |
| 主动性 | 被动等待 | **必须主动出现**（晨间/会前/日终） |
| 打断成本 | 低（本来就在盯着） | **高**（正在开会/写东西） |
| 危险操作 | 删错文件可 git 恢复 | 关机、发邮件、删文件**不可逆** |

由此推出三条硬约束：

- **A. 必须能看见屏幕**，否则"帮我处理这个"永远要用户复述。
- **B. 打扰是稀缺资源**：工具要能"先攒着，等一个合适的时机一起说"（`notify.send` 而不是每个动作弹一次）。
- **C. 不可逆操作要有独立通道**：`file.trash` 而不是 delete；`memory.forget` 要打字确认。

---

## 4. v0.4 工具目录（44 个，P0 30 个）

读 18 / 写 16 / 动作 10；风险 低 26 / 中 15 / 高 3。
**P0 = 第一批必须做**；其余是 P1，但 schema 和权限位现在就要留。

### A. 感知（6）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| screen.capture | 读 | 中 | ✅ | 截当前窗口/区域/全屏；可选 OCR；返回图 + 文本 + 前台应用 | Goose Computer Controller |
| system.status | 读 | 低 | ✅ | CPU/内存/电量/网络/磁盘/前台窗口 | v0.2 |
| window.list | 读 | 低 | | 可见顶层窗口：标题/PID/是否全屏/是否最小化 | Goose CC |
| window.focus | 动作 | 中 | | 切到窗口；最小化→还原绕 SetForegroundWindow 限制 | x-hub 速达 |
| app.list | 读 | 低 | | 已安装/常用/运行中 | v0.3 |
| app.launch | 动作 | 中 | ✅ | 启动 exe/lnk/URL/文件；已运行则切前台 | Goose shell + 速达 |

> 为什么 screen.capture 是 P0：v0.2 的 Agent 只能处理"结构化数据"（待办/笔记/日历），一旦用户指着屏幕说话就断了。这是 Helm 与编码 Agent 最大的差别，必须第一天就有。

### B. 时间（4）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| today.get | 读 | 低 | ✅ | 今天待办 + 日程 + 下一项 + 逾期，**一次取全**，减少轮次 | v0.2 |
| calendar.list | 读 | 低 | ✅ | 按天/周/范围；带冲突标记 | Khoj |
| calendar.create | 写 | 中 | | 新建日程；先查冲突并返回冲突项 | v0.3 |
| reminder.create | 写 | 低 | | 一次性/重复提醒（RRULE 子集） | v0.3 |

### C. 任务（3）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| todo.list | 读 | 低 | ✅ | 范围/标签/优先级/逾期 | v0.2 |
| todo.create | 写 | 中 | ✅ | 标题/截止/提醒/父任务/标签；带 idempotency_key | v0.2 |
| todo.update | 写 | 中 | ✅ | **批量**完成/改期/改优先级/移动；ids 数组 | Claude TaskUpdate |

### D. 笔记（4）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| note.search | 读 | 低 | ✅ | FTS5 全文 + 标签 + 双链；返回片段与高亮 | Claude Grep / Khoj |
| note.read | 读 | 低 | ✅ | 单篇全文；超长按 offset/limit 分页 | Claude Read |
| note.create | 写 | 中 | ✅ | 标题/正文/文件夹/标签；返回 id | v0.2 |
| note.append | 写 | 中 | | 追加到已有笔记指定标题下；保留格式 | Claude Edit |

### E. 文件（8）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| file.glob | 读 | 低 | ✅ | 路径模式找文件，按 mtime 排序，限量 200 | Claude Glob |
| file.grep | 读 | 低 | ✅ | 目录内按内容/正则搜，返回 `file:line: 片段` | Claude Grep |
| file.read | 读 | 低 | ✅ | 文本/PDF/Office/图片；带行号；超限截断并标记 | Claude Read / OH view |
| file.write | 写 | 中 | ✅ | 新建/覆盖；覆盖前自动备份到 trash | Claude Write |
| file.edit | 写 | 中 | ✅ | 唯一匹配替换；不唯一时返回相似行，不猜 | Goose edit / OH str_replace |
| file.move | 写 | 中 | | 移动/重命名；跨盘复制+校验+删除 | 原生化 shell |
| file.trash | 写 | 高 | ✅ | 进回收站而非真删；7 天可恢复 | Cline checkpoint 语义 |
| file.open | 动作 | 低 | | 默认应用打开文件/文件夹 | v0.3 |

> 关键设计：**file.write 与 file.edit 分开**。写入覆盖必须备份；编辑必须唯一匹配。合成一个工具会导致模型在长文件上"重写整篇"，既慢又容易丢内容。

### F. 终端（2）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| shell.run | 动作 | 高 | ✅ | 允许列表 + cwd + 超时 15s + 输出上限；超限截断标记 | Claude Bash / Cline run_commands |
| shell.job | 动作 | 中 | | 后台长任务：start / status / log / kill；日志增量读 | Claude 后台 Bash |

> `shell.run` 只做"15 秒内能返回"的事；npm install / 构建 / 训练一律走 `shell.job`，否则一个 turn 会被卡死。

### G. 网页（2）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| web.search | 读 | 低 | ✅ | 摘要 + URL + 发布时间；结果标 untrusted | Claude WebSearch |
| web.fetch | 读 | 低 | ✅ | 抓正文转 markdown；截断 + 引用编号 | Claude WebFetch |

### H. 剪贴板（3）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| clipboard.list | 读 | 低 | ✅ | 最近文本/图片/文件；去重；按类型筛 | v0.2 |
| clipboard.copy | 写 | 低 | ✅ | 写回剪贴板（文本/图片/文件列表） | v0.3 |
| clipboard.pin | 写 | 低 | | 固定/归档/清理；归档时自动建笔记 | v0.3 P1 |

### I. 记忆（5）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| memory.search | 读 | 低 | ✅ | 偏好/项目/人物/流程；带来源与置信度 | Letta archival |
| memory.save | 写 | 低 | ✅ | 显式记忆直写；推断类（conf < 0.6）先入候选，再命中一次进归档，不会自动进核心——要在记忆面板点「转正」（进归档）或「提到核心」才进每轮注入（v0.80） | Letta core append |
| memory.edit | 写 | 低 | | 改写/合并；解决"两条记忆互相矛盾" | Letta core replace |
| memory.forget | 写 | 高 | | 删除单条/按主题批量；需输入确认 | Letta replace |
| history.search | 读 | 低 | ✅ | 搜**过去会话与任务记录**，不是笔记 | Letta conversation_search |

> 三层记忆与工具对应：
> **core**（≤ 12 条、≤ 800 tokens，每轮注入）→ memory.search；
> **archival**（长期事实）→ memory.save / edit / forget；
> **history**（原始会话）→ history.search。
> 三者分开，才不会出现"用户随口一句被当成永久偏好"。

### J. 编排（7）

| 工具 | 读/写 | 风险 | P0 | 说明 | 参考 |
|---|---|---|---|---|---|
| plan.update | 写 | 低 | ✅ | 3–8 步计划 + 每步状态；渲染到抽屉，不用文字复述 | Claude TaskCreate |
| task.spawn | 动作 | 中 | ✅ | 子 Agent：独立上下文 + 工具白名单 + 预算；只回摘要 | Cline spawn_agent |
| tool.search | 读 | 低 | ✅ | 按意图检索未加载的工具/技能/MCP，再按名加载 | Claude ToolSearch |
| skill.run | 动作 | 中 | | 执行技能：步骤模板 + 工具白名单 + 输出格式 | Cline skills |
| ask_user | 动作 | 低 | ✅ | 结构化提问：1–4 题、2–4 选项、可多选；每题可带 why / note / likely，见 §21 | Claude AskUserQuestion |
| notify.send | 动作 | 低 | | 只声明「值得说」，投递交给 Trigger 的五道闸（v0.10，见 §17.5） | Claude Stop hook |
| revert | 动作 | 中 | ✅ | 按 undo_token / checkpoint 回滚一处或整任务 | Cline checkpoint |

**合计 44 个，其中 P0 30 个。**

### 4.1 相对 v0.3 的增删

**新增 17 个**：screen.capture、window.list、window.focus、app.list、calendar.create（从 P1 提前）、file.glob、file.grep、file.edit、file.move、file.trash、shell.job、clipboard.pin、memory.edit、memory.forget、history.search、task.spawn、tool.search、skill.run、notify.send、revert（部分为 v0.3 P1 转正）。

**合并/去掉 4 个**：
- `todo.complete` → 并入 `todo.update`（batch），少一次工具选择；
- `note.link` → 并入 `note.append` 的 `link_to` 参数；
- `file.search` → 拆成 `file.glob` + `file.grep`（按名找 vs 按内容找，模型经常混）；
- `weather.get` → 并入 `system.status` 的 `weather` 字段（它本来就是一个卡片数据源，不值得一个工具）。

---

## 5. 渐进披露：真正的难题是"每轮 9 个"

44 个全塞进 system prompt ≈ 4.5k tokens，而且模型选择困难。Helm 的做法：

### 5.1 三层加载

    常驻（9 个）：today.get / todo.list / note.search / clipboard.list /
                memory.search / plan.update / ask_user / tool.search / app.launch
    技能加载：命中技能时，把该技能白名单里的工具补进本轮（+3–5 个）
    按需加载：tool.search 命中后，命中的 schema 自动注入下一轮（不需要额外的 tool.load）

### 5.2 场景 → 加载集合

| 用户说 | 加载 | 数量 |
|---|---|---|
| "今天怎么样" | 常驻 9 | 9 |
| "把这份 PDF 的三条结论摘到笔记" | 常驻 + file.read / note.create / file.glob | 12 |
| "查一下这个方案，和我的笔记对比" | 常驻 + web.search / web.fetch / note.read | 12 |
| "把下载文件夹里上周的截图归档" | 常驻 + file.glob / file.read / file.move / file.trash | 13 |
| "把这个项目跑起来" | 常驻 + shell.run / shell.job / file.read | 12 |
| "帮我看看这个报错" | 常驻 + screen.capture / system.status / window.list | 12 |
| 晨间简报（技能） | today.get / calendar.list / todo.list / note.search / memory.search / web.search | 6 |
| 会前准备（技能） | calendar.list / note.search / note.read / todo.list / web.search | 5 |

**规则**：一轮超过 13 个工具时，优先砍 P1，再砍最早加载进来的非驻留工具，并在事件流记一条 `router.trim`；仍超就拆成两个子任务（`task.spawn`）。

### 5.3 为什么不用"全部加载 + 压缩描述"

v0.3 写过"描述不超过 120 字"。实测问题不在字数，而在**工具名互相干扰**：`file.search` 和 `note.search` 同时在场时，模型会拿错。拆成 glob/grep、按场景裁剪，比压描述有效。

---

## 6. 权限与风险

### 6.1 三档 × 风险

| 风险 | 观察 | 协助（默认） | 主动 |
|---|---|---|---|
| 低 · 读 | 自动 | 自动 | 自动 |
| 低 · 写（memory.save / clipboard.copy） | 建议 | 自动 | 自动 |
| 中 · 写（todo / note / calendar / file.write / file.edit） | 建议 | **问一次** | 自动，但进 checkpoint |
| 高 · 动作（shell.run / file.trash） | 建议 | 问 + 影响范围 | 问 + 影响范围 |
| 不可逆（memory.forget / 关机 / 发邮件） | 问 + 输入确认 | 问 + 输入确认 | 问 + 输入确认 |

### 6.2 规则语法（借鉴 Claude Code 的 allow/ask/deny）

```json
{
  "permissions": {
    "allow": ["read:*", "todo.create", "memory.save", "shell.run(git status|git diff)"],
    "ask":   ["file.write(~/Documents/**)", "shell.run(git push:*)", "window.focus"],
    "deny":  ["shell.run(rm -rf:*)", "file.read(~/.ssh/**)"]
  }
}
```

- 括号里是**参数级**匹配（命令前缀 / 路径 glob），比"整工具开关"实用得多；
- 优先级 deny > allow > ask > 默认；
- 会话级授权只存内存，退出即失效；
- 每次"总是允许"写回 settings，可在设置页看到并删除。

### 6.3 审批卡必须包含

一句话做什么 + 影响范围（几条/哪个目录/哪个应用）+ 可撤销性 + 三个动作（允许 / 跳过 / 本会话总是允许）。
危险操作红边 + 二次确认；**不允许**只说"是否允许执行 shell.run"。

---

## 7. 执行契约（v2）

```ts
interface AgentTool {
  name: string
  description: string          // 一句话：什么时候用 + 不什么时候用
  group: 'perceive' | 'time' | 'task' | 'note' | 'file' | 'shell' | 'web' | 'clipboard' | 'memory' | 'orchestrate'
  level: 'read' | 'write' | 'act'
  risk: 'low' | 'mid' | 'high'
  schema: JSONSchema
  dryRun?: (args) => Promise<DryRun>   // 写操作先算"将改什么"
  run(ctx: ToolCtx, args): Promise<ToolResult>
  undo?: (ctx, result) => Promise<void>
}

interface ToolResult {
  ok: boolean
  summary: string              // 一行人类可读，时间线直接显示
  data?: unknown               // 结构化，给模型
  citations?: { title: string; url: string }[]
  undoToken?: string           // 写操作必返
  truncated?: boolean          // 截断必须显式
  untrusted?: boolean          // 外部内容（网页/剪贴板/文件）标记
  next?: string[]              // 建议的下一步工具
  error?: { code: string; message: string; hint: string }
}
```

**硬规则**
- 写操作必返 `undoToken`；无 undo 的工具（shell.run）必须在审批卡上标明"不可撤销"。
- 外部内容 `untrusted: true`，不可直接触发 `high` 风险工具（防注入）。
- 大结果必须分页或截断，并设 `truncated`；禁止静默截断。
- 错误返回 `hint`（下一步怎么办），不返回堆栈。
- 只读工具可并行；写工具串行，且同一资源加锁。
- 幂等：写操作接受 `idempotencyKey`，重试不重复创建。
- 单次工具超时 15s；`shell.job` 除外（后台）。

---

## 8. 技能（Skills）

结构对齐 Claude Code 的 `SKILL.md`（名字+描述常驻，正文命中才加载），Helm 版多两个字段：工具白名单、输出卡片。

```yaml
name: morning-brief
title: 晨间简报
when: 每天 08:30，或用户说"今天怎么样"
tools: [today.get, calendar.list, todo.list, note.search, memory.search, web.search]
steps:
  - 读今天待办与日程，找出 3 件最重要的事
  - 读昨天未完成项，判断是否顺延
  - 检索相关记忆（上午不开会 / 项目节点）
  - 需要时补 1 条外部信息（只 1 条，不铺开）
output: 3 件事 + 下一项 + 1 条建议；≤ 120 字
budget: 8k tokens / 20s
```

内置 5 个：晨间简报、会前准备、日终复盘、收件箱清空、每周复盘。
技能的价值不在"少写 prompt"，在**固定工具集**——它顺便解决了 5.2 的裁剪问题。

**技能面板（v0.7）**：技能从文档走进界面。左侧导航「技能」或抽屉「全部 7 个 ↗」打开，
一张卡正面给三件事——触发时机、前 4 个工具 + N、预算与调用次数；展开是步骤 1..N、输出形态、最近 3 次执行，
以及「跑一次 / 编辑 SKILL.md / 停用」。停用的技能仍可见（灰显），因为"今天为什么没简报"必须可查。
运行时如何读这份 YAML（发现 / 热加载 / 白名单是硬约束 / 预算覆盖 / 与 schedule 的分层）见
[ARCHITECTURE.md §16.7](./ARCHITECTURE.md)，界面细节见 [DESIGN.md §18](./DESIGN.md)。

---

## 9. 子 Agent

`task.spawn(role, task, tools, budget)`

| 角色 | 工具白名单 | 典型任务 | 预算 |
|---|---|---|---|
| researcher | web.search / web.fetch / note.search / note.read | 多来源调研、对比 | 20k / 60s |
| file-scanner | file.glob / file.grep / file.read | 大目录里找东西、读长文档 | 15k / 45s |
| browser | browser.*（P2） | 多步网页操作 | 20k / 90s |
| reviewer | note.read / todo.list / memory.search | 复盘、检查清单 | 10k / 30s |

**规则**
- 子 Agent 不继承对话历史，任务必须自包含；
- **不继承 MCP 工具**（Cline 的做法），避免权限扩散；
- 只回摘要 + 引用，不回原始过程；
- 批准一次 spawn = 批准其内部所有调用（审批要展示子任务全貌）；
- 最多 2 层嵌套；单任务最多 4 个子 Agent 并行。

**什么时候值得**：需要读 5 个以上文件/网页，或预计中间过程 > 8k tokens。简单 CRUD 直接做更快。

---

## 10. MCP：长尾仍然交给它

v0.3 的判断不变：**原生只做桌面核心 44 个，长尾一律 MCP**。

- Client：stdio + Streamable HTTP/SSE；`tools/list` 动态发现；每 server 独立权限；懒加载（不在常驻 9 个里，靠 tool.search 命中）。
- 失败隔离：单 server 超时/崩溃不影响其他工具；连接超时 10s。
- 外部内容标记 untrusted；MCP 工具默认 `risk: mid`，除非 server 声明只读。
- Server（把 Helm 暴露给外部 Agent）：helm.today / helm.todos / helm.notes / helm.clipboard，只读优先。
- 首批：GitHub、Notion、Linear、Google Drive、Slack、Playwright、SQLite、Fetch、Filesystem。

**落地状态（v0.39）**：上面五条里前三条的 Client 已实现，落在 `src-tauri/src/mcp.rs` + `agent.rs` + 设置页「MCP」分页——
- 传输：stdio 子进程（按行 JSON-RPC，常驻复用，10s 连接超时）与 Streamable HTTP（POST JSON，回包 `application/json` 或 `text/event-stream`，带 `Mcp-Session-Id`）；`tools/list` 自动分页（最多 10 页 / 200 个工具，缓存 30s）；`tools/call` 结果拍平成文本，图片/音频只留占位，上限 20000 字。协议版本 `2025-06-18`。
- 懒加载：MCP 工具不进 `all_specs`（静态目录仍是 44 个），运行时合成 `mcp__<server>__<tool>`，只有 `tool.search` 命中过的才在下一轮进 schema，仍受每轮 13 个上限与 `router.trim` 约束；技能任务与 `task.spawn` 子 Agent 不继承。
- 权限：每 server 独立三档 `auto / ask / deny`（设置 `mcp.perms`），不覆盖时「全只读 → 自动；有一个可能改状态 → 每次询问」，不受全局 autonomy 影响。
- 结果：data 带 `untrusted: true`，触发已有的外部内容护栏（下一轮 risk ≥ 2 的动作必须审批）；`changes::record` 不认 MCP 工具，所以只进事件流、不产生撤销账本。
- 实现与设计稿的出入：非只读的 MCP 工具当前 `kind = act, risk = 1`（只读工具 `kind = read, risk = 0`），没有单独的「中风险」档；默认询问由服务器级权限矩阵保证。
- 未做：MCP Server 方向、OAuth 授权、resources / prompts、采样（sampling）。

---

## 11. 不做什么（反向清单）

| 不做 | 原因 |
|---|---|
| 浏览器全量 DOM 工具（click/type/query 十几种） | P2；先给 screenshot + 坐标点击，够 80% 场景 |
| 每个 SaaS 一个原生连接器 | 交给 MCP，原生只做桌面 |
| 工具市场 / 用户自定义工具 | P2；先让 44 个稳定 |
| `file.delete` 硬删除 | 只留 trash，减少不可逆面 |
| "万能 shell" 单工具 | 已保留 shell.run，但配 shell.job + 允许列表 |
| 每个动作一条通知 | 合并到 notify.send，按打扰预算发 |
| 让模型自己决定加载哪些工具 | 由技能白名单 + 意图路由决定，模型只做 tool.search 兜底 |

---

## 12. 落地顺序（Rust 模块 → 工具）

| 里程碑 | 交付 | 工具 |
|---|---|---|
| M0 底座 | 工具注册表 / 权限引擎 / undo 栈 / 事件流 | 框架 |
| M1 最小闭环 | 常驻 9 个 + 审批 UI + 时间线 | today.get / todo.list / note.search / clipboard.list / memory.search / plan.update / ask_user / tool.search / app.launch |
| M2 写入 | checkpoint（影子目录快照）+ trash | todo.create / todo.update / note.create / note.read / file.write / file.edit / file.trash / revert |
| M3 文件与终端 | glob/grep/read 分页、后台任务 | file.glob / file.grep / file.read / shell.run / shell.job |
| M4 感知与网页 | 截图 + OCR、搜索抓取 | screen.capture / system.status / web.search / web.fetch |
| M5 编排 | 子 Agent + 技能 | task.spawn / skill.run / notify.send |
| M6 记忆与时间 | 三层记忆、日历读写 | memory.edit / memory.forget / history.search / calendar.list / calendar.create / reminder.create |
| P1 | 窗口/应用/剪贴板归档 | window.* / app.list / clipboard.pin / file.move / file.open |

---

## 13. 验收（可测）

- [ ] 说"把今天收尾"，Agent 只加载 ≤ 13 个工具，产出 3 步计划并执行；
- [ ] 说"这个报错"，Agent 调 screen.capture 并引用截图里的关键行；
- [ ] 文件写入前有备份，撤销后内容逐字节一致（diff 为空）；
- [ ] shell 命令 15s 超时被中断，且时间线标注"已超时"；
- [ ] 网页内容不能直接触发 shell.run（注入测试用例 3 条）；
- [ ] 44 个工具下，常驻 prompt 的 schema 总量 < 2.5k tokens；
- [ ] 子 Agent 返回摘要 + 引用，主上下文增量 < 2k tokens；
- [ ] 一条记忆被改两次后，检索结果不再自相矛盾；
- [ ] 任何写操作都能在 7 天内从时间线撤销。

---

## 14. 首次启动时的工具面（v0.8）

引导做完之前，Agent 手里有哪些工具？答案是**几乎没有**——但用户仍然能点「规划今天」。

| 阶段 | 可用工具 | 理由 |
|---|---|---|
| 引导第 1 步（未填 Key） | 无 | 没有模型，就没有 tool calling |
| 引导完成 · 未连接模型 | `todo.list` / `note.search` / `today.get`（本地只读） | 即使模型挂了，「我有什么待办」也该能查到 |
| 引导完成 · 已连接 | 常驻 9 个（§5） | 正常路径 |
| 某模块被关（如剪贴板） | 对应工具组不进候选集 | 见下 |

**模块开关即工具开关。** 第 2 步勾掉的模块，其工具组在 Router 里直接不出现：

| 模块 | 影响的工具 |
|---|---|
| 剪贴板 | `clipboard.list / get / pin / clear` |
| 日历 | `calendar.today / list / create` |
| 今天（待办） | `todo.list / create / update / done` |
| 速记 | `note.write / search / read` |
| 专注 | 不关任何工具，只改主动性（专注期间不弹卡片） |
| 时钟 / Agent | 不可关 |

这样做的副作用要写清楚：关掉剪贴板之后，用户说「整理剪贴板」，Agent 会回答
「剪贴板工具没开，要去布局里打开吗」——而不是沉默、也不是报一个内部错误。
**工具不可用是一种正常状态，必须有一句人话对应它。**

`model.test` 不是 Agent 工具，是设置层的一个 command：它发一条 `max_tokens: 1` 的最小请求，
带一个假 tool schema，返回 `{ latency_ms, supports_tools, error_kind }`。
不占用工具配额，也不出现在工具面板里——它验证的是"有没有 Key 可用"，不是"能做什么事"。

---

## 16. 失败时的工具契约（v0.9）

[§7](#7-执行契约v2) 里的 `ToolResult.error` 只有三个字段：`code` / `message` / `hint`。
v0.9 把它补成一张能被 UI 直接消费的表——补的原因是：**失败的样子必须由工具声明，不能由界面猜。**

### 16.1 扩展后的 error

```ts
error?: {
  code: string          // 稳定短码，大写下划线，见 §16.2
  message: string       // 一句话，给日志与开发者
  hint: string          // 给人看的一句「接下来怎么办」，UI 原样显示（带 ↳ 前缀）
  retryable: boolean    // 决定给「再试一次」还是「换个做法」，不由 UI 推断
  partial?: unknown     // 已经拿到的部分结果；超时/空结果时尤其重要
  cause?: 'network' | 'auth' | 'parse' | 'timeout' | 'quota' | 'notfound' | 'internal'
}
```

四条硬规则：
1. `retryable` **必须由工具声明**。同一个 `code` 在不同工具里可重试性不同
   （`web.search` 超时可重试，`shell.run` 超时不可——命令可能已经执行了一半）。
2. `partial` 是一等公民。拿不到全部不代表什么都没拿到；这个字段直接变成卡片上的「已保留 N 条结果」。
3. `hint` 一句话，不超过 40 字，且**必须包含一个动作**（换源 / 改 Key / 换个词 / 缩小范围）。
4. `code` 是给统计和排查用的稳定标识，一旦发布不改名；要细分就加 `cause`。

### 16.2 code 表（与 [DESIGN.md §20.2](./DESIGN.md) 对应）

| code | 触发 | retryable | 典型 hint |
|---|---|---|---|
| `TIMEOUT` | 单次调用 > 15s | true（只读） / false（shell） | 网络抖动多半是暂时的；连续两次超时再考虑换源 |
| `NEED_APPROVAL` | 权限引擎算出 ask | — （不是失败） | 这次要写 3 个文件，允许后不再问 |
| `401` / `403` | 模型或 MCP 鉴权失败 | false | 去设置改 Key；已完成的步骤不会重跑 |
| `NO_RESULT` | 调用成功但 0 条 | false | 换个更具体的词，或从最近笔记里挑一条 |
| `BAD_INPUT` | 参数校验失败 | false | 有两个参数互斥，去掉其中一个 |
| `NOT_FOUND` | 路径/应用/笔记不存在 | false | 上次见它在 D 盘，要不要搜一遍 |
| `TRUNCATED` | 结果超上限被截断（不是错误） | false | 只看了前 200 条；缩小范围能看全 |
| `BUDGET` | token/时间预算耗尽 | false | 给你计划，剩下的你自己做 |
| `INJECTION` | 外部内容里检测到指令 | false | 这段网页在指挥我做事，我先停下 |

`TRUNCATED` 和 `NEED_APPROVAL` 都不是失败：前者是成功带保留，后者是流程节点。
放在同一张表里是因为它们都要在界面上有个位置，但**颜色与文案必须区分**。

### 16.3 工具作者要做的事

写一个新工具时，失败路径的清单：

- [x] 每种失败都返回 `code` + `hint` + `retryable`，不抛异常、不返回裸字符串；（v0.78：`agent.rs` 的 `run_tool_opt = contract_result(tool, run_tool_raw(...))` 在出口统一补全：`public_code` 归大写、`clamp_hint` ≤40 字、缺省 `retryable = tool_retryable(tool, code)`、缺省 `cause = default_cause(code)`；`file_tool` 同样提升 `FileErr.extra`。单测 `every_failure_carries_code_hint_and_retryable`）
- [x] 有 `dryRun` 的写工具，`dryRun` 失败也要给同样的结构（否则"将改什么"那一步会静默失败）；（v0.81：`agent.rs` 的 `dry_run(db, 工具名, 参数)` 在审批事件前只读推演，失败经 `dry_err` / `contract_result` 返回与真写同一套 `{code,message,hint,retryable,cause?,partial?}`，成功返回 `{ok:true,summary,data:{dry:true,lines:[…]}}`；`files.rs` 的 `dry_write / dry_edit / dry_trash / dry_move` 校验与真写同源、不落盘；审批 `payload.dry` 由前端 `lib/dryRun.ts` 的 `dryView` 渲染为「将改什么」清单或「这一处会失败」预告框；真机实测 `file.edit` 原文不唯一干跑 `BAD_INPUT` + hint，允许后真写同码进时间线、文件原样；`file.write` 越权路径干跑失败 `retryable=false`，允许后真写同码。详见 ARCHITECTURE §7.36）
- [x] 长任务在 `partial` 里放已完成的 id 列表，方便恢复时跳过；（v0.78：`partial` 已作为一等公民落地并在时间线显示 —— `shell.run` 超时带 `{cmd,cwd,stdout,stderr,duration_ms,timeout_secs,timed_out}`、`web.fetch` 空正文带 `{url,untrusted}`、`clipboard.list` 注入带 `{clips,untrusted,needle}`、`file.read` 注入带 `{path,format,excerpt,untrusted}`；「长任务已完成 id 列表」这一类尚无具体长任务工具，机制已就绪）
- [x] `shell.run` / `app.launch` 这类不可撤销的，`retryable=false`（重跑可能重复副作用）；（v0.78：`tool_retryable` 的不可撤销表含 `shell.run / app.launch / shell.job / file.* 写 / todo.* / note.* / memory.*` 等；实测 `shell.run` 超时 `retryable=false`，`app.launch` not_found `retryable=false`）
- [x] 外部内容入口（`web.*` / `clipboard.*` / `file.read`）必须能返回 `INJECTION`；（v0.78：`web.rs` 已有 `injection_err`，`files.rs` 读文件已有 `injection_err`，本轮补上 `clipboard_list` 对每条文本跑 `web::detect_injection` 命中即回 `INJECTION` + `partial.clips`；真机 Q1 实测时间线标出错 / 换做法 / 已保留 7 条结果 / ↳ hint）
- [x] 单元测试至少覆盖 `TIMEOUT` 与 `NO_RESULT` 两条路径。（v0.78：`web.rs` 有 `timeout_error_is_retryable_and_matches_code_table`、`search_empty_is_no_result`；`shell.rs` 的 `run_times_out_and_marks_timed_out` 改为断言 `TIMEOUT` 错误 + `partial`；`agent.rs` 新增 `every_failure_carries_code_hint_and_retryable`、`clipboard_injection_returns_contract_with_partial`、`shell_timeout_is_a_non_retryable_timeout_contract_through_run_tool`；`cargo test --lib` 304 passed）

### 16.4 与 §7 的关系

§7 的契约不变，本节是它的**失败分支细化**。之所以单独成节而不是改 §7：
§7 是"工具长什么样"的稳定契约，已经被 §12 的落地顺序引用；
§16 是 v0.9 才补的经验层，并在 [ARCHITECTURE.md §18](./ARCHITECTURE.md) 有对应的落库与收口实现。

---

## 17. 通知的投递权归谁（v0.10）

### 17.1 为什么投递权不在模型手里

最直观的做法是让模型说一句「现在提醒他」，然后就弹出来。
v0.10 没有这么做（形式上的细节见 §17.5），理由三条：

| 理由 | 说明 |
|---|---|
| 预算会被模型花光 | 「一天 3 次」是产品承诺；如果模型能调工具，它会在第一次任务里连发 5 条解释自己在干什么 |
| 通知必须先过时机闸 | 静音/专注/去重是**系统状态**，模型看不到也判断不准；它只能说「这件事值得说」，不能判断「现在说不合适」 |
| 通知要可追溯 | 每条通知有 `skill` / `scheduled_at` / `hold_reason`，属于调度器的账；模型产出的自由文本无法记账 |

所以职责这样分：**模型决定「说什么」，调度器决定「现在说不说、还剩几次」。**
技能执行结束时返回的可选字段 `notify`（见 §8）是「建议」，由 Trigger 层裁决，裁决结果写进
`notifications.hold_code`（[ARCHITECTURE.md §19.3](./ARCHITECTURE.md)）。

### 17.2 技能声明里的三个新字段

```json
{
  "id": "morning-brief",
  "ritual": true,            // 固定日程，不占打扰预算（AGENT §15.2）
  "dedupe_minutes": 480,     // 同技能去重窗口；不写默认 60
  "quiet_ok": false          // true = 静默时段也照发（仅 ritual 技能可为 true）
}
```

- 三个字段都属于**技能契约**，和 `tools` / `steps` / `budget` 同级，写在 `skill.json` 里。
- 缺省值必须安全：`ritual: false`、`dedupe_minutes: 60`、`quiet_ok: false`。
  一个没写声明的技能，最坏情况是「占一次预算、被静音挡住」，而不是「无限提醒」。
- `quiet_ok` 只对 `ritual: true` 生效，其余技能即使写了也按 false 处理——避免「所有技能都声明 quiet_ok」的军备竞赛。

### 17.3 技能返回里的 `notify` 字段

技能执行结束（`done` 或 `failed`）时，可以带一段：

```json
{
  "notify": {
    "title": "评审 10:30 开始，材料还差 1 页对比图",
    "body": "3 个待确认点已整理，2 份旧纪要放在手边。",
    "actions": [{ "id": "open", "label": "看这 3 个问题", "kind": "primary" }]
  }
}
```

约束（工具侧校验，不合格则丢弃并记 `router.trim`）：
- `title` ≤ 40 字符，`body` ≤ 240 字符，`actions` ≤ 2 个；
- `title` 不允许是分类名（`会议提醒`、`任务完成`）——校验方式是黑名单 + 长度下限 6 字，
  真正的约束靠技能作者自觉（[DESIGN.md §21.8](./DESIGN.md) 规则 1）；
- 同一技能在一次执行里**只能带一个 `notify`**，多个结果要合并成一条。

### 17.4 与 §8 技能、§12 落地顺序的关系

- §8 写的是技能「做什么」，这一节补的是技能「说的时候算谁的」——两者都是技能的契约，只是分属执行与呈现。
- 落地顺序（§12）里，`notifications` 表跟在 `agent_schedules` 之后、M1 结束前落；
  在那之前，所有触发都直接投递（无预算、无去重），因为「能提醒」比「提醒得克制」更早需要。
- 一旦 `notifications` 表上线，触发路径改为「技能产出 → 五道闸 → 落库 → 事件总线」，
  **不允许**任何一处绕过表直接弹 UI（否则预算数字会与界面不一致）。
### 17.5 与 §4 工具目录的关系（`notify.send` 还在，但改了语义）

§4 的 44 个工具里仍然有 `notify.send`。v0.10 没有删掉它，而是**把它从「投递」降级为「声明」**：

| | v0.9 的理解 | v0.10 的语义 |
|---|---|---|
| `notify.send` 做什么 | 调了就弹（卡片/toast/系统通知） | 只是说「这件事值得告诉用户」，返回 `{ ok: true, queued: true }` |
| 谁决定真的弹 | 工具自己 | Trigger 层的五道闸（ARCH §19.3） |
| 失败/被挡下时 | — | 写 `notifications.hold_reason`，工具侧永远返回 ok |

这样保留了 44 这个数目，也让「模型想说什么」与「系统决定说不说」各归各位：
工具签名只加一个可选 `priority: 'normal'|'high'`（high 只影响去重时谁留下，不越过预算）。
**工具永远不知道预算还剩几次**——它知道了就会开始想办法绕。

技能返回里那段 `notify`（§17.3）与直接调 `notify.send` 走同一条路径，只是前者由技能声明、后者由模型临场决定。
两条路径都进 `notifications` 表，区别只在 `source` 一列（`skill` / `model`），方便事后回看「哪一类更吵」。


## 18. 键盘与工具的关系（v0.11）

### 18.1 工具不绑定键

44 个工具没有一个是「按键触发的」。键触发的是**界面动作**（开面板、聚焦卡片、停止任务），不是工具调用。原因是工具需要参数，而键没有参数——`Ctrl .` 能停止任务，是因为当前只有一个任务在跑（单任务约束，见 §6），不是因为「停止」这个工具有默认参数。

唯一的例外是命令面板里的动作行（`>` 前缀），它们等价于「用默认参数调一次」：

| 动作 | 等价于 | 是否走审批 |
|---|---|---|
| 进入专注 | 无工具调用（纯 UI） | — |
| 键盘表 | 无工具调用 | — |
| 打开通知 | 无工具调用 | — |
| 停止任务 | `agent.cancel` | 不走（停止永远允许） |
| 打开变更 | `change.list`（只读） | 不走 |

### 18.2 键位是「入口」，不是「权限」

一个常见的设计错误是让「有没有这个键」暗示「有没有这个权限」。Helm 里两者无关：

- `G K` 打开变更面板，不代表能回滚——回滚仍要审批。
- `Ctrl .` 停止任务，不代表取消已写文件——文件已写的不会回滚（§7 的 checkpoint 语义）。
- 键位表里列出 `Ctrl ↵` 换个做法，不代表不用再审批——换个做法只是换路径，写操作还是要点头。

**权限只看 §5 的三档（auto / ask / deny），与键位完全解耦**。这样改键不会改变安全边界。

### 18.3 键盘能省掉哪些工具

反过来看，键盘让三个工具变得「不必常用」：

| 工具 | 原本用途 | 键盘之后 |
|---|---|---|
| `ui.open` | 让 Agent 打开某个面板 | 用户自己按 `G S` 更快；`ui.open` 保留给 Agent 主动跳转 |
| `ui.focus` | 让 Agent 把焦点移到某张卡 | 同上，用户按 `T`/`N` 更快 |
| `notify.send` | 通知用户 | 不变，但通知里的动作按钮可以带键位提示 |

这三条不删，因为 Agent 需要的场景和人不同（它没有手）。但它们的使用频率预期会下降，这是好事——**能用键解决的，不该占用 Agent 的预算**。

### 18.4 与 §17 的关系

§17 说「投递权不在模型手里」。本节补一句对称的：**导航权也不在模型手里**。用户可以随时按 `G H` 回到首屏，不管 Agent 正在做什么、正在哪个面板里等人。这条保证了「Agent 卡住时用户不会被劫持」——最好的答案永远是「Esc 回到首屏」。

### 18.5 落地顺序

1. M1：`Ctrl K`、`Esc`、`F` 三个硬编码键（与命令面板同期）。
2. M2：三层拦截 + `is_typing` + 序列状态机（纯前端，无 Rust 改动）。
3. M2.5：`keymap` 表 + 改键 UI（此时才有「可改」这件事）。
4. M3：系统级全局键注册 + 冲突提示。

先硬编码再可配置，是因为**可配置的键位表需要先有稳定的 39 条**；在条目还在变的时候做改键，等于让用户改一个下版本就消失的键。

## 19. 排队时的工具面（v0.12）

### 19.1 一个被忽略的问题：排队的那三个，算不算"在跑"

§4 定的规则是「每轮只加载 9 个 tool schema」。但"每轮"这个词在 v0.12 之前只有一种意思：**前台任务的一轮**。
排队目标没有"轮"——它连 plan 都还没展开。所以：

    fn schemas_for(round: &Round) -> Vec<Value>

这个签名不变，但**它只对 `status='running'` 的任务调用**。队列项（`status='queued'`）不经过 Router，不占用 schema 预算，也不产生 `router.trim` 事件。

一句话：**排队的目标不花上下文**。它的目标是字符串，它的 plan 还不存在。

### 19.2 超时从开跑算，不从提交算

§7 的执行契约写着「工具超时 15s，任务总预算 90s / 30k tokens」。这两个数在 v0.12 明确了起点：

| 计时器 | 起点 | 说明 |
|---|---|---|
| 工具超时 15s | 该工具被调用那一刻 | 与 v0.9 一致，未变 |
| 任务预算 90s / 30k | **Promote 那一刻** | 不是 Submit |
| 排队过期 24h | Submit 那一刻 | 唯一的例外，见 AGENT §17.3 ⑥ |

否则会出现一个荒唐的结果：早上排的任务，中午轮到时**一开跑就已经超时**。

### 19.3 队列项被取消时，正在写的东西怎么办

一个已经开跑的任务被"取消排队"是不可能的——取消只作用于 `queued`。所以**不需要 undo**：没动手就没 checkpoint，没 checkpoint 就没东西要撤。

这是"排队"和"中断"的界线：中断（§16）是在**执行到一半**停下，需要 checkpoint 兜底；取消排队是在**动手之前**撤销，什么都不用管。

### 19.4 高风险的排队项要不要提前问

有一个诱惑：既然要等，不如**现在**就问「这个任务会写 3 个文件，允许吗」，等轮到它时直接干。

**不这么做。** 三个理由：

1. **问得太早，用户已经忘了上下文**。十分钟前的「允许」和现在的「允许」不是一个东西——他当时脑子里是别的事。
2. **审批的意义是"看它要做什么"**，而排队时 plan 还没生成，只能给一个模糊的预估，等于让他盲签。
3. **会话级授权会被误用**。10 分钟内问三次同样的写入，用户第三次必然点「总是」，而这个「总是」是为另外两件事答的。

所以审批**仍然发生在轮到它、plan 出来之后**。代价是排队任务可能因为审批而停下——这就是 §17.4 降级块存在的原因。

### 19.5 与 §18（键盘）、§17（通知）的关系

- **键盘不越过队列**。`Ctrl .` 停的是**正在跑的那个**；对队列项，键盘没有动作（要取消得进抽屉）。这条看起来不统一，但符合"眼到才能手到"：用户在卡片上看见的是正在跑的那个。
- **排队事件不发通知**。入队、接续都是用户自己刚才的动作，弹通知等于复述他做过的事。只有两种队列事件进事件流不进通知：`queue.promote`、`queue.expired`。
- **排队不占打扰预算**（§17.5 同一条）。

### 19.6 验收

1. 前台任务在跑、队列有 3 项时，抓一次 Router 的 `schemas_for` 输入：只有前台任务出现，队列项没有 plan、没有 schema 注入。
2. 把任务预算的起点挪回 Submit：一个等待 95 秒的任务一开跑立刻超时——用这个反例确认起点确实在 Promote。
3. 取消一个排队项：`change_log` 与 checkpoint 目录都没有新增记录。
4. 一个排队目标被 Promote 后触发审批：审批卡出现在抽屉，且**不**在排队期间提前出现。


## 20. 完成时的工具面（v0.13）

### 20.1 汇报不是新工具

Reporting 阶段不注入任何工具 schema。**它不需要工具**——三行结果来自已经写进 `agent_events` 的事实，摘要来自模型对这几行的一次总结。

这有一个副作用值得写下来：如果 Reporting 时模型想再调一个工具（「我想再确认一下」），它不能——`schemas_for` 在终态返回空集，任何工具调用都会被拒。

    fn schemas_for(&self, task: &Task) -> Vec<Value> {
        if task.status.is_terminal() { return vec![]; }
        ...
    }

**为什么不做「最后一轮再给一次工具」**：那会重新打开「12 步用完了还能再动一次」的口子，而 §2 的 12 步上限是用来防止无限打转的。终态就是终态。

### 20.2 结果行的口径与 checkpoint 的关系

完成牌上的三行是「工具调用」，不是「文件变更」。这两者不一一对应：

- 一次 `file.write` 可能对应 3 个文件（`paths: [...]`），结果行写「写 3 个文件」，而变更面板里是 3 行；
- 一次 `clipboard.pin` 归档 23 条，结果行是「归档剪贴板链接 · 23 条」，变更面板里是 1 组。

所以完成牌与变更面板**永远对不上数字**，这是设计而不是 bug：**完成牌回答「它干了什么」，变更面板回答「文件变成什么样」**。
§14.1 的旧规则「一张牌只讲一件事」在这里的推论是：不让完成牌显示「可撤销 5 处」之类的变更统计——那会把两个问题混进一个牌子。

### 20.3 handoff 的步骤对工具白名单的影响

handoff 之后用户点「看完整计划」或某一步接手时，**不重新注入 schema**：那些步骤已经是人的动作（打开文件、问同事、做个决定），不是工具调用。

唯一的例外是用户在 handoff 后直接在输入框说「接着做第 3 步」——那是一次新的 Submit，走完整流程（Router 重新算 schema、新 plan），**旧的 plan 不复用，但 `handoff_from` 会作为提示词的一部分传进去**（「上次停在第 3 步」）。

这条是说清「handoff 之后接着做」不是「恢复」，而是「新任务但记得上次停在哪」。区别在于：前者要保证旧上下文可恢复（§16 的 checkpoint），后者只需要一句话。

### 20.4 「先停」不产生事件，但产生一条统计

点「先停」时只发一个 `queue.hold_next`，`agent_events` 里**不写**任何行——它取消的是一件还没发生的事，没有可记录的动作。

但 `agent_tasks` 上留一个计数：

    ALTER TABLE agent_tasks ADD COLUMN auto_next_declined INTEGER NOT NULL DEFAULT 0;

连续 3 次「先停」是一个信号：**用户不想要自动接续**。这时应该把默认值从「自动接续」改成「手动开始」（§15 的个性化调节，不是新面板）。
这个阈值定在 3，和打扰预算一样，是「连续三次才算模式」。

### 20.5 与 §19（排队）、§18（键盘）的关系

- **队列条的工具面不变**：排队项仍然不注入 schema（§19.1）。完成牌出现时前台已经是空的，但队列项**还没有被 promote**——它在等那 3 秒。
- **键盘**：完成牌出现时 `Enter` 仍是「发给 Agent」（输入框优先）；`Ctrl .` 仍是停当前任务——但当前任务已经停了，此时它等价于「收起牌」。这个映射写在这里，因为不写就会有人实现成「Ctrl . 无响应」。
- **「先停」也可以从键盘发**：`Esc` 在牌获得焦点时等价于点「先停」，但**不**冒泡到「关闭抽屉」——牌在卡片上时 Esc 不拦截，保持「Esc 关面板」的一致语义。

### 20.6 验收

1. 终态任务的 `schemas_for` 返回空集；此时构造一个工具调用会被拒并记 `error` 事件。
2. 一次 `file.write` 写 3 个文件：完成牌 1 行「写 3 个文件」，变更面板 3 行——两个数字都正确，且互不引用。
3. handoff 后点未完成的一步：不产生工具调用、不注入 schema、事件流里只有一条 `handoff.taken`（前端行为，P1 落库）。
4. handoff 后在输入框说「接着做第 3 步」：新 plan 的提示词里含「上次停在第 3 步」，旧 plan 不被复用。
5. 连续 3 次点「先停」：`auto_next_declined` 到 3，设置里出现「自动接续」开关的默认值变化。
## 21. 提问的工具面（v0.14）

### 21.1 `ask_user` 的契约，补全

§4.1 的表里它只有一行：

    ask_user | 动作 | 低 | ✅ | 结构化提问：1–4 题、2–4 选项、可多选 | Claude AskUserQuestion

v0.14 把这一行展开成真正的契约：

    {
      "questions": [
        {
          "id": "q1",                    // 任务内唯一，恢复时按它合并答案
          "question": "「评审材料」指哪个?",
          "why": "两种理解会走向不同的工具调用",   // 可选，给抽屉底部那句提示
          "multi": false,
          "options": [
            { "label": "这周三的设计评审", "note": "10:30", "likely": true },
            { "label": "上周的交互评审", "note": "已归档" },
            { "label": "两者都要" }
          ]
        }
      ],
      "allow_assume": true      // 是否允许「按最可能的来」
    }

**加了三样东西**：`why`（把判据写给用户看，省一次「为什么问我」的解释）、`note`（选项的来源线索，如时间/条数）、`likely`（标记最可能的那个，前端排在第一位并且是 guess 模式的默认选择）。

`likely` 由模型标，不由前端猜——**「最可能的」是一个判断，不是一个位置约定**。

### 21.2 为什么它必须在常驻九工具里

九工具是「每轮都给」的那批（§5）。`ask_user` 留在里面，是因为**需要提问的时刻永远在计划生成的那一轮**：

- 如果把提问放到第二轮，第一轮已经按错误理解调了工具，再问就变成了「我刚才做错了，现在问你」——返工已经发生；
- 而每轮都注入 schema 的成本，对这个工具是最低的：它没有参数体积，也没有副作用。

对比：`todo.create` 也是常驻，但它是「最常用」；`ask_user` 常驻是因为**它必须在最不可能迟到的位置**。

### 21.3 选项是谁写的

选项由模型在 Planner 里一次生成，**不查库、不调工具**。这是有意的：选项是「它心里的两种理解」，不是「数据库里的候选列表」。

需要真实数据的地方（比如「哪份文档」），它应该先调 `doc.search` 拿到 3 个候选，再把这 3 个候选作为选项提问——
**这时提问是第二步，不是第一步**。这个顺序写在这里，因为反过来（先问，再查）会产生「你说的那份不在列表里」的死路。

### 21.4 答案回到哪里

答案回填进 plan 的变量表，不是追加进对话（§23.2）。对工具层来说这意味着：

- 提问**不产生 checkpoint**（没有文件变化）；
- 提问**不消耗步数**，但每次弹出提问牌 `ask_count` 加 1，上限 2（§19.3）；
- `ask_count` 到 2 之后，同一任务再调 `ask_user` 不再弹牌：全部题目按 `Assume` 处理（`likely` 优先，否则第一项），日志留一行 `ask_decision: over_limit`——**不会出现「三题连问」**。
- `allow_assume=false` 时「按最可能的来」不成立：前端不显示该按钮，后端也拒收 `guess` 动作；只能作答或「先放着」。

### 21.5 提问态给不给工具 schema

`waiting` 不是终态，按 §20.1 的规则 `schemas_for` 仍会返回当前轮的工具集。但提问态实际上**没有下一轮模型调用**——它在等人，不在等 token。

所以规则补一句：

    fn schemas_for(&self, task: &Task) -> Vec<Value> {
        if task.status.is_terminal() { return vec![]; }
        if task.status == Status::Waiting && task.waiting_kind == Some(Kind::Ask) { return vec![]; }
        ...
    }

**为什么空集而不是留着**：留着会在日志里制造一堆「模型在有工具的情况下什么都没调」的轮次，看起来像卡住。空集让「它在等人」这件事在数据上也成立。

### 21.6 假设是一次工具调用的替代品

用户点「按最可能的来」，等价于替模型做了一次选择。这条路径**不产生工具调用**，但要产生一条事件和一条记忆候选：

    task.guessed   { qid, option, assumed: true }
    memory_candidate { kind: "preference", key: goal_norm + "/" + qid, value: option, confidence: 0.6 }

置信度 0.6 的意思是「它还没被验证过」。用户之后如果没改，下一次同一目标不再问也是 0.6；如果他改过一次，置信度掉到 0.2 并且**这道题从此每次都问**。
**这是 v0.14 里唯一的学习回路，也是最容易被写错的一处**：把 0.6 直接当 1.0 存，等于把一次猜测固化成事实。

### 21.7 与 §19（排队）、§20（完成）的关系

- **排队项不提问**：排队时它还没开始规划，问的是空气。只有 promote 之后的 Planner 才会产 ask。
- **提问与完成牌互斥**：`showAsk` 与 `showDone` 都调对方的 `hide`，同一时刻只有一块牌。
- **提问不打断预算**：`token 预算 30k / 90s` 在提问期间暂停计时——不然用户思考两分钟，任务回来就超时了。

### 21.8 验收

1. `ask_user` 的入参里带 `why` / `note` / `likely` 时，界面分别用在抽屉提示、选项元信息、选项排序。
2. 一个任务问第 3 次时：**不再弹牌**，第 3 次按 `Assume` 处理，日志里有 `ask_decision: over_limit`。
3. 提问态下日志里没有空的模型轮次（`schemas_for` 返回空集）。
4. 点「按最可能的来」后：`task.guessed` 一条、`memory_candidate` 一条、置信度 0.6。
5. 用户后来手动改掉那次假设：该记忆置信度降到 0.2，下一次同目标仍然提问。
6. 提问期间 token 计时暂停：思考 3 分钟后继续，任务不超时。

## 22. 走开与回来的工具面（v0.15）

### 22.1 回来的时候，没有一个工具被调用

和 §20（汇报）一样，这是**纯读**的场景：回来块的三组数字全部由 `collect_away` 一次查出来，不经过 Executor，不占轮次，不消耗 token。

所以有一个反直觉的结论：**回来块不需要 `schemas_for` 的任何改动**。它发生在「没有任务在跑」的时候，工具面本来就不该被注入。

### 22.2 但它会影响下一次 `schemas_for`

回来块虽然自己不调工具，却改变了下一轮的工具面——因为「要你」的那几条，处理完之后任务会从 `waiting` 回到 `acting`：

| 用户做了什么 | 任务的 status | 下一轮 `schemas_for` |
|---|---|---|
| 处理了一条审批 | `waiting(approval)` → `acting` | 恢复该任务被冻结的 schema（§20.4 的逆操作） |
| 答了一条提问 | `waiting(ask)` → `acting` | 同上，且答案已回填进 plan 参数表 |
| 点了「全部标已读」 | **不变** | **不变** |

最后一行是重点：**「标已读」不是「处理」**，它不能触发任务恢复。反过来，「好，继续」也不能——它只是关掉一块界面。
能改变任务状态的只有「处理那一条」这个动作本身。这条规则在 §21.5（提问态返回空集）与 §20.4（终态返回空集）之后形成第三例：
**工具面的开关跟着 status 走，从来不跟着 UI 走。**

### 22.3 「挡下」不产生工具调用，但会产生一次候选

被挡下的通知里，有一类其实值得沉淀成记忆：**「它想在 12:30 提醒你站会，但挪到了 12:25，因为你那时候在专注。」**

这不是一条被丢弃的通知，是一条关于用户作息的证据。

所以回来块里「挡下」每一条被用户**点开看过**（抽屉里那一行被点），投一次记忆候选：

```rust
MemoryCandidate {
  kind: MemoryKind::Routine,
  key: "focus_window",
  value: "12:00-13:00 通常在专注",
  confidence: 0.55,
  source: "notify.held",
}
```

置信度 0.55 低于直接观察（0.9）与用户明说（1.0），与 §21.6 的「按假设做」同级——都是**推断**，不是事实。
候选进 `agent_memory` 时 `pinned=0`，需要被再次命中才升到可用（`confidence >= 0.7` 才进提示词的记忆区）。

### 22.4 工具白名单不受影响

回来期间用户可能立刻点一个「答一句」——注意那是**回答提问**，不是新的目标。所以：

- 不重新注入 schema（与 §20.5「接手某一步不是新任务」同一条规则）；
- 不重置 token 预算（那笔预算属于原任务，不属于这次回来）；
- 不改 `queue_pos`（回来块不看队列，队列有自己的条）。

### 22.5 与 §20、§21 的关系

| 小节 | 回答的问题 | 触发时机 | 数据来源 |
|---|---|---|---|
| §20 完成时的工具面 | 做完了要不要调工具 | 单个任务终态 | `agent_events` |
| §21 提问的工具面 | 说不清时问谁 | 规划阶段 | `ask_history` + 模型 |
| **§22 走开与回来** | **一段时间之后从哪看起** | **用户回到屏幕前** | **`agent_tasks` + `notifications`** |

三者共享一条底线：**汇报、提问、回来都不消耗工具轮次**。它们都是「说话的界面」，不是「做事的过程」。

### 22.6 验收

- [ ] 回来块渲染期间 `schemas_for` 不被调用（无任务在跑时本就返回空集）；
- [ ] 处理一条审批后，任务的下一轮 `schemas_for` 恢复到冻结前的集合；
- [ ] 「全部标已读」与「好，继续」都不改变 `agent_tasks.status`；
- [ ] 「挡下」的某一条被点开后，`agent_memory` 多一条 `confidence=0.55`、`pinned=0` 的候选；
- [ ] 回来期间回答提问不重置 token 预算计数；
- [ ] 抽屉里点开「挡下」的行不会把它从列表里移除（看 ≠ 处理）。

---

## 15. 参考

- Claude Code 工具与权限：<https://code.claude.com/docs/en/permissions>、<https://code.claude.com/docs/en/permission-modes>
- Claude Code Skills / Hooks / Subagents：<https://code.claude.com/docs/en/skills>、<https://code.claude.com/docs/en/hooks>、<https://code.claude.com/docs/en/sub-agents>
- Claude Code ToolSearch（延迟加载，第三方实测）：<https://www.picklog.cc/blog/claude-code-tool-search>
- Cline 工具表：<https://docs.cline.bot/tools-reference/all-cline-tools>
- Cline Subagents：<https://docs.cline.bot/features/subagents>
- Cline Checkpoints：<https://docs.cline.bot/core-workflows/checkpoints>
- Goose 扩展：<https://github.com/block/goose>、<https://mintlify.com/block/goose/api/extensions/builtin>
- OpenHands：<https://github.com/All-Hands-AI/OpenHands>
- Letta / MemGPT 记忆工具：<https://github.com/letta-ai/letta>
- MCP：<https://github.com/modelcontextprotocol/servers>

