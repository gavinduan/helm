# Helm · 个人 PC 控制中心（设计草案 v0.98）

> 开机即全屏的第一屏：基础工作在这里完成，复杂任务从这里发射。
> 本仓库有产品定义 + 设计系统 + 可点击原型（`prototype/`），以及一版能跑起来的 Tauri 2 真身（`app/`）：
> 开机全屏、布局持久化、速记/待办真实落库、速达扫描与启动、Agent 运行时与各块面板已接入；
> 还在往原型的能力清单逐块搬；v0.37 起给出 Windows 安装包（见下），v0.38 起换上自绘的应用图标（青柠渐变圆角方块 + 几何 H），v0.39 起可以把外部 MCP 服务器当按需加载的工具接进来，v0.40 起有亮色主题（跟随系统 / 深色 / 亮色三档），v0.41 起命令面板升级为全局搜索（FTS5 六来源统一检索），v0.42 起支持框选截图、贴到桌面与保存文件，v0.43 起日历有月视图、专注有按天累计的历史与统计面板，v0.44 起日历里能看到并直接改期待办，v0.45 起待办可以设提醒时间、到点进通知面板，v0.46 起在任意应用里按 `Ctrl+Shift+V` 弹出剪贴板快速粘贴面板、选中即贴，v0.47 起设置 → 数据可以把整个数据目录（数据库 + 剪贴板图片 + 图标 + 贴图 + 技能 + 后台任务）打成一份 zip 备份并一键恢复（见下），v0.48 起命令面板有最近搜索、每页 20 条的分页加载更多与 `Ctrl+Enter` 右侧只读预览，v0.49 起速记支持文件夹、标签、置顶与边写边自动保存，列表搜索改成中文子串匹配（见下）；v0.50 起日历支持拖拽排期：周视图定时块整块拖动改时间 / 跨列换日 / 拖底边调时长，全天行与月视图里的日程和待办可直接拖到别格改期（见下）；v0.51 起速记有了「最近删除」：删掉的速记进左栏的只读回收视图，可单条恢复（回到原文件夹、标签与置顶），也可两次确认后彻底删除或清空（见下）；v0.52 起待办支持重复规则：每天 / 每个工作日 / 每周 / 每月，勾选完成后自动生成下一次（独立成条、可单独修改），误点完成可撤销撤回；v0.53 起速记标签可以改名、换颜色（或改成无色），已贴的速记与解绑、筛选、回收站里的标签芯片都跟着更新（见下）；v0.54 起速记文件夹可以嵌套成树：支持建子文件夹、折叠 / 展开并记住折叠状态、把文件夹移动到另一文件夹或顶层（最多 5 层），面包屑与文件夹下拉都显示完整路径，点文件夹只看直接挂在它里面的速记（见下）；v0.55 起设置 → 数据新增「清空记忆」：只删记忆（核心 / 归档 / 候选与固定键），速记、待办、日历、速达、剪贴板、任务历史和设置都不动，两下确认、不可撤销（见下）；v0.56 起设置 → 数据的「全部数据」导出升级为完整可读 JSON：速记（带文件夹路径与标签）、待办、日历、记忆、文件夹、标签、速达、布局、设置一次带走，每次另起一份不覆盖旧的，导出后在页内显示回执并在重开设置后恢复（见下）；v0.57 起速记列表改为后端筛选 + 分页：每页 50 条、「加载更多」续接，左栏「全部速记 / 未归档」计数与筛选、搜索命中数改走后端，超过 200 条也能翻到底（见下）；v0.58 起设置 → 数据新增「从 JSON 导入」：把 helm-export 导出文件读回来，一次替换速记、待办、日历、记忆、文件夹、标签、速达与设置，重复待办的锚点一并接回，导入前自动拍一份安全快照（见下）；v0.59 起速达支持「＋ 添加应用」手动登记绿色软件 / 快捷方式、把程序文件拖到速达页就导入（支持多文件并逐个报告没加上的原因），手动添加的条目可以两段式确认移除（只删登记、不删文件），扫描入口保持原样（见下）。v0.60 起速达启动前先看有没有已在运行的窗口：命中就把那个窗口还原并切到前台（不再新开实例、不计启动次数），没命中才真正启动；`.lnk` 先解析出目标 exe / 参数 / 工作目录再启动，总览速达卡、底部 Dock、速达页与 Agent 的 `app.launch` 都走同一逻辑（见下）。 v0.61 起重复待办的提醒随下一次继承：完成带提醒的重复待办时，新生成的子条保持父条同一份提前量（逾期完成时算出的提醒若已过点就不带），新子条从「未响过」开始，到点照常提醒一次（见下）。 v0.62 起速达里手动添加的条目可以就地改名 / 换路径：卡片上的 ✎ 打开编辑面板回填当前名字与路径，保存只改登记，使用次数与图标缓存保留，扫描项不动（见下）。 v0.63 起待办重复多了一种「每年」：按锚定日期的月-日与钟点推进（2 月 29 日在平年落到 2 月 28 日、闰年回到 29 日），提醒同样按提前量随下一次继承（见下）。 v0.64 起日历日程可以设提前提醒：新建 / 编辑面板里选「提前 10 分钟 / 30 分钟 / 1 小时 / 2 小时 / 1 天」或写任意提前量，到点由调度线程落进通知面板（「日程提醒」章），点「打开」跳回日历并高亮那一条；提醒只在 Helm 的通知里，不发系统通知（见下）。 v0.65 起速记正文支持双链：写 `[[标题]]` 链到别的速记、`[[#标签]]` 链到标签筛选，正文下方实时列出「引用 / 被引用」、打 `[[` 弹标题 / 标签补全，点一下跳过去（见下）。 v0.66 起命令面板支持快捷录入：在输入框最前面写「加一条 …」直接加待办（时间与优先级沿用待办页那套写法，如 `明天 10:00 交设计稿 !3`）、写「记一条 …」直接存一条速记；还没回车就在最上面给出预告行（会存成什么标题、截止与优先级），回车落库并跳到那一条（见下）。 v0.67 起剪贴板页顶栏有「清理建议」：按本地规则列出疑似敏感信息 / 疑似手机号 / 超过 7 天未固定 / 超大文本 / 堆积，按组勾选、两下确认后一次删掉选中的（见下）。 v0.68 起首屏布局编辑改一下就存：每处改动 260ms 防抖写进 `settings.layout`，点完成 / 切页 / 关窗立即补写，编辑条上有保存状态与「撤销本次」回到动手之前，保存失败标红且保留界面改动（见下）。 v0.69 起设置 → 「权限」页新增「本会话已放行」：审批卡上点「本会话总是允许」过的工具会列在这里（带工具说明），可逐个「撤销」或两下「清空全部」，撤销后下一次调用重新停下来问（见下）；v0.70 起 Agent 失败会留下失败记录并数「连停几次」：同一处连续两次同因停住，主按钮从「再试一次」变成「换个做法」，可带上你的一句话换条路、已做完的步不重跑（见下）；v0.70 还给写工具的重试加了幂等指纹：同一任务里同一工具同一参数（或同一个 `idempotencyKey`）重放第一次成功的结果，不会重复落库或重复记变更；抽屉输入框可按 `Ctrl+Enter` 直接换个做法；v0.71 把失败时间线收口：同因连败从第二次起合成一行「第 N 次失败 · 已停」，行下多一句「↳ 怎么办」，点「前面 N 次」展开每次的时间与原文；401 归回「模型连不上了」 v0.72 起 Agent 慢的时候不再干等：模型调用搬到后台线程，8 秒还没回话卡片与抽屉就亮起琥珀色「等待中」（RUNNING · 已等 N 秒），可以「再等等」（每次多给 15 秒，最多等到开始后 60 秒）或「中断」（立刻交回给你，可马上接着做）；到 15 秒（或延后的截止时刻）没回话就转成 TIMEOUT「等太久了」红色失败块，按钮变「接着做 / 不用了」，迟到回话不再覆盖结果（见下）。 v0.73 把通知面板收口：默认 22:00–08:00 静默时段（设置 → 通用 → 通知可改），静默中普通通知进「被挡下」且不耗预算、固定日程照开；被挡下的消息保留 7 天内可查（带日期章与人话原因），过期由每分钟的 housekeeping 清掉；面板副标题常驻显示静默窗口，静默时预算条写「已静默」、三格变暗（见下）。 v0.74 把回来块收口：走开 5 分钟以上回来，总览 Agent 卡与抽屉同时给出「做完 / 要你 / 挡下」三段——要你处理的一条被处理后前端即时把它挪进「做完」的头上（不重查库），抽屉会让位给那一轮任务并留一条「‹ 回到回来块」；处理动作写持久回执 `approval.granted / approval.skipped / task.answered`；要你=0 时 4 秒后自己收起（悬停暂停），要你非 0 不倒计时；离开时长满一小时按 5 分钟一档往下取（8 小时 3 分显示「8 小时」）（见下）。 v0.75 把恢复窗接上：被叫停、关窗打断、失败了点「稍后 / 算了」的任务，在 24 小时内于卡片和抽屉里长成一条虚线恢复条「接着做：<目标>」，副行说清停在哪、已完成几步、还能接着做多久；「接着做」从停下的那一步续跑（不重跑已做的），「算了」只是本地收起来不写库。满 24 小时后从卡片与抽屉「此刻」收起，沉进「最近任务」，在那儿还能回看并接着做（见下）。 v0.76 把失败的三步影响说明与补救路径收口：失败块常驻一行「这一步没成：读文件 file.read」类的影响说明，试过几次 / 保留几条结果 / 已完成几步说清「没损失什么」；401 等改 Key 后「接着做」继承原任务已完成的步数；失败与成功里都带上步骤计数回执（见下）。 v0.76 起失败态收口：失败块写清「已完成 N 步 / 已做成 M 件」还留着什么，改好配置回来失败块主按钮变「接着做」，续跑时界面回执「已从第 N 步接着做 · 前面 N 步不重跑」，toast 只是补充（见下）。 v0.77 起把首次启动与空状态收口：顶栏只剩一种未连接说法（琥珀「未连接」/ 连上了安静写模型名），首启四步的测试块按错误类型说清原因与下一步、Esc 可跳过、重跑时预填已有配置，引导里关掉的模块其工具不再发给 Agent 并回一句人话；速记 / 待办 / 剪贴板 / Agent 卡 / 抽屉四处空状态各给一句人话和一个可点的动作（见下）。 v0.78 起工具失败有了统一契约：每个失败都带大写短码、可操作的一句提示（≤40 字）和工具自己声明的「能不能再试一次」，已拿到的现场放进 partial（超时命令的输出、剪贴板里的可疑句子、网页空正文），抽屉时间线直接显示「↳ 怎么处理」「已保留 N 条结果」与「可再试一次 / 换个做法」，同一工具的同类错误连错两次合并成一行（见下）。 v0.77 起把首次启动与空状态收口：顶栏只剩一种未连接说法（琥珀「未连接」/ 连上了安静写模型名），首启四步的测试块按错误类型说清原因与下一步、Esc 可跳过、重跑时预填已有配置，引导里关掉的模块其工具不再发给 Agent 并回一句人话；速记 / 待办 / 剪贴板 / Agent 卡 / 抽屉四处空状态各给一句人话和一个可点的动作（见下）。 v0.78 起工具失败有了统一契约：每个失败都带大写短码、可操作的一句提示（≤40 字）和工具自己声明的「能不能再试一次」，已拿到的现场放进 partial（超时命令的输出、剪贴板里的可疑句子、网页空正文），抽屉时间线直接显示「↳ 怎么处理」「已保留 N 条结果」与「可再试一次 / 换个做法」，同一工具的同类错误连错两次合并成一行（见下）。 v0.77 起把首次启动与空状态收口：顶栏只剩一种未连接说法（琥珀「未连接」/ 连上了安静写模型名），首启四步的测试块按错误类型说清原因与下一步、Esc 可跳过、重跑时预填已有配置，引导里关掉的模块其工具不再发给 Agent 并回一句人话；速记 / 待办 / 剪贴板 / Agent 卡 / 抽屉四处空状态各给一句人话和一个可点的动作（见下）。 v0.78 起工具失败有了统一契约：每个失败都带大写短码、可操作的一句提示（≤40 字）和工具自己声明的「能不能再试一次」，已拿到的现场放进 partial（超时命令的输出、剪贴板里的可疑句子、网页空正文），抽屉时间线直接显示「↳ 怎么处理」「已保留 N 条结果」与「可再试一次 / 换个做法」，同一工具的同类错误连错两次合并成一行（见下）。 v0.79 起权限收口：审批卡多一个「始终允许」，点一次就写回设置、跨任务跨重启都在，设置 → 权限里能逐个撤销或两下清空；「本会话总是允许」仍只到退出为止。规则命中时审批卡写「因为规则 X」，逐工具行对「始终允许」的工具显示「自动」并标「始终」；改回「询问」仍会重新问（见下）；v0.80 起记忆面板收口：推断类记忆第二次命中先进归档、不再自动进核心（不点「转正」或「提到核心」就永不进每轮注入），搜索同时匹配内容与来源，编辑 Esc 取消不再误存、保存后来源记作「你改的」置信 1，底部「＋ 新增」手记一条直接进核心（见下）。 v0.95 起审批前干跑补全 act 类工具：`app.launch` / `window.focus` / `shell.run` / `shell.job` / `task.spawn` / `screen.capture` / `file.open` 在点「允许」前也有一份只读清单（将做什么 / 会失败在哪），成功框标题改「将做什么」，干跑不跑命令、不截屏、不启子循环；`mcp__*` 等仍只有一句影响说明（见下）。 v0.97 起速达（Apps）可以自定义，应用拉起也修好了：任意条目——不管是开始菜单扫描来的还是手动添加的——都能在卡片上点 ⋯ 改显示名（别名，最多 40 字，原名、使用次数、图标与路径都不动，留空保存回到原名）、置顶（排在「全部」与首屏速达卡最前、也钉进底部停靠栏，与次数无关地优先）或隐藏（收进页尾「已隐藏 N」，可展开恢复，搜索与后端列表都默认不列隐藏项）；改完不用刷新，常驻的总览速达卡、底部停靠栏与速达页共用一份通知立刻更新。拉起方面：`File Explorer` / `Control Panel` / `Run` 这类 AppX 快捷方式（`IShellLink::GetPath` 返回空串或只给图标）、`WSL` 这类目标不是 exe 的快捷方式，以及 `Windows Media Player Legacy` 这种快捷方式里路径带未展开 `%ProgramFiles(x86)%` 字面量的坏目标，现在解析不出可用 exe 时一律回退把 `.lnk` 本身交给 ShellExecute；「已经在运行就切到前台」的 exe 键也从快捷方式原始字节里额外提示宿主 exe（`%windir%\explorer.exe` 等）并支持多候选，所以再点 File Explorer 会切到已开的资源管理器窗口而不是无视运行态。数据上 `apps` 表加了三列（`alias / pinned / hidden`，迁移 M0023），导出 / 导入与导入旧版导出文件都兼容（见下）；v0.98 默认模型配置改官方 DeepSeek（`provider: deepseek / https://api.deepseek.com / deepseek-chat`，缺字段回落、旧开发端点与失效 Key 已清）。
 v0.88 起云同步有了最小可用的一版：设置 → 通用 → 云同步，选一个任意同步目录（OneDrive / 坚果云 / 共享盘皆可），填一个只在本机派生密钥、不上传也不落盘的口令，把整份数据加壳成一份端到端加密快照（PBKDF2-SHA256 60 万轮 + XChaCha20-Poly1305）写进目录里的 `helm-sync.helm`；另一台机器填同一个目录同一个口令点「拉取」就整份还原（拉取前自动留一份安全快照，目录设置不被对方覆盖）；错口令 / 被篡改的文件只报「口令不对，或者云端的这份文件坏了」且不动本机数据（见下）。 v0.81 起写工具在审批前先干跑：审批卡多一块「将改什么」逐条列出会新建 / 覆盖 / 改动什么（最多显示 4 行，多出的标「还有 N 条」），干跑只读不落库；干跑算出会失败时如实预告错误码与怎么办，仍可点「允许」试一次，失败原样记进时间线（见下）。 v0.82 起把全屏启动壳收口：启动时恢复上次所在显示器与上次退出全屏时记住的窗口位置尺寸，全屏时去掉窗口圆角（`data-workbench-max` + DWM 不圆角），Esc 只在没有浮层 / 抽屉 / 菜单认领这一下时才退出全屏、F11 随时切换，退出全屏后记住新的位置尺寸（见下）。 v0.83 起变更面板每条变更带真行级 diff（增删与上下文省略、超长截断），整组撤销或全部撤销后文件退回原样且 diff 清空，不可撤销的行可见可读、只留痕，回滚后的行仍在且刷新不丢（见下）。 v0.84 起把托盘与全局呼出收口：托盘菜单多了「开机启动」勾选项（与设置页、注册表同源，tooltip 标出已开），全局呼出 `Ctrl+Shift+Space` 可在设置 → 通用页真开关、如实显示已生效 / 已关 / 被占用，重启后保持（见下）。 v0.85 起可检查更新：清单带 Ed25519 签名，验证通过且版本更新时把安装包下载到 `updates/` 并复核 SHA-256，校验通过后双击安装（见下）。 v0.86 起 Agent 主循环改走真正的 SSE 流式：边收边报进度（正在思考 / 正在回话 / 正在拟调用，已收到 N 字），但不把半句话写进时间线，回话完整后一次落库；只要还有新内容进来，等待截止就往后推 15 秒，慢模型不再被误判超时（见下）。 v0.87 起支持多语言：设置 → 通用 → 外观第一条「界面语言」可在简体中文与 English 之间立即切换（不重启），偏好落在 `pref.v1.locale`；标题栏 / 模型胶囊 / 侧栏 / Dock 外壳、命令面板全文（英文界面另认 `Add …` / `Note …` 触发词，中文触发词两种语言都照旧认）与设置 → 通用页五段全部双语（见下）。 v0.89 起专注模式收口：暂停记 1 次打断（同一轮只记一次）、「放弃这一轮」记 1 轮放弃，卡片 / 全屏 / 统计面板都能看到今天的打断与放弃并按天留 90 天；专注跑着时连固定日程也先挡下，暂停 / 放弃 / 跑完立刻解除；设置里「开始专注」开关真的生效，开着时进入全屏即自动起计时（见下）。 v0.93 起失败块多了「撤回这一轮的 N 处」入口：卡住时一键把这一轮做过的写操作整组退回动手前，步骤不作废、失败块保留，只留痕的操作不计入可撤数（见下）。 v0.94 起审批前的干跑补齐了剩下的写工具：剪贴板写回 / 固定 / 归档、发通知、改计划、回滚、运行技能现在都能在点「允许」前逐条看清会改什么，多出的行在卡片与抽屉里都折成「还有 N 条」；干跑照实预告这一步会不会失败、错在哪（见下）。
![Helm 首屏](./prototype/shot-final-dashboard.png)

 v0.89 起把专注模式收口：专注中真的会挡下通知（连固定日程也先留着），暂停 / 放弃 / 跑完立刻解除；「记录了中断」不再是一句空话——暂停记 1 次打断（同一轮反复暂停只记一次）、点「放弃这一轮」记 1 轮放弃，卡片、全屏与统计面板都能看到今天的打断与放弃，随 `focus.breaks` 按天留 90 天；设置里「开始专注」触发开关真的生效：开着时进入全屏即自动开始计时（见下）。
 v0.90 起会前准备收口：首屏时钟卡多出「下一项」——下一场非全天日程的开始时刻、标题、备注 / 分类副行、倒计时与 1 小时进度条；离开始 15 分钟内按真实状态说话（会前准备即将开始 / 已关 / 模型未连上），后端真起了会前任务后变成可点的「会前准备已就绪」，点进抽屉看这一轮；通知面板的技能章与最近任务 / 记忆历史的触发来源都翻成人话（见下）。
 v0.91 起有了扩展系统：设置之外，用户可以在 `extensions/<slug>/EXTENSION.md` 里写自己的常驻指令（front matter 写标题 / 时机，正文 ≤ 4000 字），侧栏「扩展」（`⌃⇧E`）面板里新建、看正文、改原文、停用启用、两下确认删除；启用且解析无误的扩展按名字排序拼进 Agent 的系统提示，坏文件照常列出可改可删但不注入（见下）。
 v0.92 起有了手机看板：设置 → 通用 →「手机看板」一键开启，Helm 进程内起一个只港口令的局域网只读快照服务，给出二维码与带口令的地址；手机连同一个 Wi-Fi 扫码就能看今天的待办、接下来 3 天的日程、最近速记与今日专注，页面每 20 秒自己刷新（见下）。 v0.96 起任务真的可以「停住」：点「停止」、按 `Ctrl+.`、直接关窗或杀掉 Helm 进程，正在跑的任务不再算失败也不算做完，而是落成 `paused`——卡片和抽屉挂出紫色虚线的恢复条，24 小时内点「接着做」从下一步接着问（前面做过的工具步不重跑、不重复调用），按「算了」只是这次先不做，过期则沉进「最近任务」仍可续做（见下）。

## v0.98 默认模型改用官方 DeepSeek · 出厂配置不再指向开发端点 · 清理开发 Key 与自定义配置残留 · 旧配置缺字段回落到 `deepseek-chat`

以前全新安装后的默认模型配置里 `provider` 已经是 `deepseek`、`base_url` 也写着 `https://api.deepseek.com`，但 `model` 字段缺省为空串——首启引导看起来填好了 `deepseek-chat`，后端读出来的却要靠用户手动点一次「保存」才会落名；而用户机器上早已存在的 `%APPDATA%\Helm\app.db` 里 `settings.model.cfg` 还记着开发时的 `provider: <自定义> / base_url: http://<开发端点> / model: <开发模型> / last_ok: true`，Windows 凭据管理器 `model.helm` 里也留着那把对官方端点无效（401 `****lTAn is invalid`）的开发 Key，设置页一打开就显示「已连接」的假象。v0.98 把默认值、库里的旧值与凭据一起收口到官方 DeepSeek。

**三条决定**

1. **默认模型名进 `ModelCfg` 的 serde 缺省，不再靠前端兜底。** `model.rs` 新增 `pub const MODEL_DEFAULT = "deepseek-chat"`、`pub const MODELS = ["deepseek-chat", "deepseek-reasoner"]` 与 `fn d_model() -> String`；`ModelCfg.model` 的 `#[serde(default = "d_model")]` 与 `Default` 都回落 `deepseek-chat`。旧版写下、少了 `model` 字段的配置读出来就是官方默认名；用户**主动清空**的字段（空串，比如自定义端点还没填完）照旧保持空串，不回填，也不破坏 `https://api.deepseek.com` / `/v1` / `/chat/completions` 三种 Base URL 写法（都落到 `/v1/chat/completions`）。
2. **界面文案跟着默认口径走。** `FirstRun.vue` 与 `SettingsView.vue` 的 DeepSeek 服务商说明由「国内直连，便宜」改成「官方 API，国内直连」（BASE URL `https://api.deepseek.com`、模型 `deepseek-chat`、占位符不变）；`ipc.ts` 浏览器 mock 的 `model_get` 默认 model 与 `model_set_vision` 回落也填 `deepseek-chat`，不再出现空模型。
3. **用户机器上的库里旧值与失效 Key 一起清掉。** `%APPDATA%\Helm\app.db` 的 `settings.model.cfg` 重置为 `{provider: deepseek, base_url: https://api.deepseek.com, model: deepseek-chat, last_ok/last_ms/last_at/vision: null}`；Windows 凭据管理器 `model.helm`（开发 Key）删除，`has_key` 变回 `false`，设置页如实显示「未连接」，用户填自己的官方 Key 后点「测试连接 / 保存」即可。业务数据（9 个日程、11 条待办、13 篇速记、54 条剪贴板、74 个速达条目、85 条 Agent 任务记录）原样保留。

**实现与验证**

- Rust（`model.rs`）：`fresh_install_defaults_to_official_deepseek` 单测覆盖全新库 `read()` 返回 `provider=deepseek / base_url=https://api.deepseek.com / model=deepseek-chat`，旧 JSON 缺 `model` 回填默认名，显式空串保持空；`cargo test --lib` **363 passed**，`vue-tsc --noEmit` 退出码 0，`vite build` 通过。
- 打包：`tauri build` 产出 `helm/Helm.exe`（13 600 256 B，sha256 `d2715a8ae21b1c552d723360d27f9e3cf0085b4839b3b9a29c57173e8cb396f6`）与安装包 `helm/Helm_0.98.0_arm64-setup.exe`（3 997 732 B，sha256 `2cc6ac37c6d8c5c371c38d4a6af00d11702bd3aa19db147528b1246ef55a552e`，由 `npm run bundle:nsis` 按自绘 installer 重打）。
- 真机验证（本机静默安装 `Helm_0.98.0_arm64-setup.exe /S` → 启动 `%LOCALAPPDATA%\Programs\Helm\helm.exe`）：`app_info` 返回 `version 0.98.0`；`model_get` 返回 `provider: deepseek, base_url: https://api.deepseek.com, model: deepseek-chat, has_key: false, last_ok: null, vision_effective: false`；设置页 Agent 模型段 BASE URL `https://api.deepseek.com`、模型 `deepseek-chat`、Key 为空、顶部模型胶囊「未连接」，截图目检通过；`model_key` 返回错误「还没有填 API Key」证实失效开发 Key 已清。已卸载测试安装（`uninstall.exe /S`：安装目录、卸载注册表项、开始菜单快捷方式、`HKCU\Software\Helm\Installer` 全部清掉），还原 `%APPDATA%\Helm\app.db` 为含官方默认配置的干净库（647168 → WAL 合并后 663552 B，sha256 `ae4ca09d789592e6c9ce960f7bcdf8167eda97e7def87663676dc96e1132921b`，`PRAGMA integrity_check=ok`，`user_version 23`），未留 Helm 进程与自启动项。

**已知限制**

- 清除的只是 Helm 自己的开发端点配置与 `model.helm` 凭据；`%APPDATA%\Helm` 里的业务库仍保留产品自带的演示/历史数据（如待办「测试 / DBG_A」、Agent 历史任务、剪贴板 54 条等），没有一并删除，避免误删用户数据。
- 官方 DeepSeek 需要用户自己的 API Key；默认配置下未填 Key 时 `model_get.has_key=false`，首次引导与设置页会如实显示「未连接」，填好并测通后才会变。
- 开发端点及其上的模型名已不再被任何默认值引用；若用户此前手动保存过自定义端点，库里的值是用户自己的配置，不在此次清理范围内。

---


## v0.97 速达自定义（别名 / 置顶 / 隐藏）+ 应用拉起修复 · 任意条目改名、置顶、隐藏并即时同步到总览与停靠栏 · AppX / 非 exe / 坏路径快捷方式回退到 .lnk 拉起

速达（Apps）过去只能把手动添加的绿色软件改个登记名、换路径；开始菜单扫来的 74 个条目既不能命名、也不能排到前面或藏起来，且 `File Explorer`、`Control Panel`、`Run`、`WSL`、`Windows Media Player Legacy` 这些快捷方式点下去要么不识别已在运行、要么报「启动失败」。这次把「自定义」与「拉起」一起补齐——数据层不动已有条目的名字与使用记录，只加三列偏好。

**四条决定**

1. **别名是偏好，不是改名。** `apps` 表新增 `alias TEXT`（显示名，NULL 表示用原名）、`pinned INTEGER NOT NULL DEFAULT 0`、`hidden INTEGER NOT NULL DEFAULT 0`（迁移 M0023，schema_version 23）。`App` 结构与 `app_list / app_search / app_hidden_list / app_customize / app_add / app_update / app_remove` 都带上 `alias / pinned / hidden`；`displayName(a) = alias || name`，`name` / `target` / `launch_count` / 图标缓存一概不动，所以清空别名（传空串）就回到原名，隐藏后再恢复计数与图标还在。校验复用 `clean_app_name`：trim、≤ 40 字、不许换行与控制字符。
2. **置顶排最前、隐藏出列表、恢复回原位。** `app_list` 先置顶、再按启动次数与最近启动，`app_search` 同样置顶优先；两处默认只看 `hidden=0`，被藏的单独由 `app_hidden_list` 取回（速达页顶栏「已隐藏 N」+ 页尾「已隐藏」块默认收起、可展开恢复）。置顶项即使一次没用过也进底部停靠栏（`Dock.vue` 过滤条件 `launch_count > 0 || pinned`），总览速达卡与停靠栏显示别名；「常用」区仍按次数，不受置顶影响。
3. **改完立刻同步，不靠刷新。** 以前总览的速达卡与底部停靠栏只在自己挂载时拉一次 `app_list`——但总览常驻，在速达页改名 / 置顶 / 隐藏 / 增删后切回总览看到的还是旧名字旧顺序。v0.97 在 `bus.ts` 加模块级 `appsAsk / bumpApps()`：速达页的改名、置顶、隐藏、恢复、手动添加 / 编辑 / 移除、拖拽导入、扫描、点开应用后都 `bumpApps()`；`LauncherCard.vue` 与 `Dock.vue` `watch(appsAsk)` 立刻重拉；速达页内部则原地更新两份列表并按 `appOrder` 重排。
4. **拉起失败的两类原因分别兜底。** ① 解析层：`shell_open` 过去把 `.lnk` 解析出的路径一律当程序交给 `ShellExecuteW`——AppX 快捷方式（`File Explorer / Control Panel / Run`）的 `GetPath` 是空串、`WSL` 只给 `wsl.ico`、`Windows Media Player Legacy` 给的是带字面量 `%ProgramFiles(x86)%` 且带 `Desktop\` 前缀的不存在路径。现在 `is_launchable_exe(&lt.exe) && Path::new(&lt.exe).exists()` 不成立就回退为把 `.lnk` 本身交给 ShellExecute（让资源管理器自己激活 AppX / 解析目标），`launch()` 的「目标存在」检查也用同样口径（.lnk 文件本身在即可）。② 识别层：`target_exe_key` 除了解析出的 exe 名，还对空路径 / 非 exe 的快捷方式从 `.lnk` 原始 UTF-16 字节里搜集宿主 exe 候选（`explorer.exe`、`wsl.exe` 等），`peek_running / switch_if_running` 依次匹配正在运行的可见窗口，命中就还原并切前台且不计启动次数；所以再点 File Explorer 返回 `switched:true` 并带窗口标题，而不是重复开新窗口或计数乱加。

**实现与验证**

- Rust（`apps.rs`）：`App` 加三字段；`customize(db, id, alias: Option<String>, pinned: Option<bool>, hidden: Option<bool>)`——别名 trim 后空串或等于原名存 `NULL`；`alias` 传 `None`（JSON 里不给这个键）保持原样、传空串才清除；置顶 / 隐藏对任意 `kind` 生效（扫描项也能置顶隐藏），未知 id 报「没有 id=… 的应用」。`hidden_list(db)` 返回隐藏项（按 `launch_count DESC, last_launched_at DESC, name` 排）。`builtin()` 仍供 `app.launch` 兜底。`settings.rs` 导出 SELECT、`ImpApp`、导入解析与 INSERT 同步新三列；旧版导出（无新字段）默认 `alias=NULL, pinned=0, hidden=0`，新导出 roundtrip 保留自定义。`commands.rs` 新增 `app_customize`（snake_case 收 `alias / pinned / hidden`）与 `app_hidden_list`，`lib.rs` 注册；命令总数 159 → **161**。`cargo test --lib` **362 passed**（含 customize 校验、隐藏 / 恢复、导出导入 roundtrip 与旧导出兼容的新测试）。
- 前端：新纯函数库 `src/lib/appDisplay.ts`（`displayName / hasAlias / appMatches / appOrder / cleanAlias / recentApps`，`node src/lib/appDisplay.ts` 自测 **21 断言通过**）；`AppsView.vue` 加自定义面板（`section.custombox`，输入框 `[data-custom-input]`、保存 `[data-custom-save]`、置顶 `[data-custom-pin]`、隐藏 `[data-custom-hide]`、取消 `[data-custom-close]`），每张卡片悬浮出 `⋯` 按钮（`[data-act=custom]`），手动条目另有 `✎` 改路径与 `×` 移除；`LauncherCard.vue` / `Dock.vue` 显示别名并 `watch(appsAsk)`；`ipc.ts` 的 `AppItem` 加三字段，`app_customize / app_hidden_list` 加浏览器 mock。`vue-tsc --noEmit` **EXIT 0**。
- 真机 CDP 验收（干净库，最终构建）：v1 别名自定义 `40/40`、清别名回归 `6/6`、v2 置顶 / 隐藏 / 恢复 `32/32`、v3 首屏 / 停靠栏 / 拉起 `18/18`，合计 **96 项全过**。覆盖：任意条目 ⋯ 改别名、超 40 字 / 控制字符拒绝、Enter 保存、留空 / 改名回原名、置顶与取消置顶（含两个置顶并列、常用区不受影响、后端排序）、隐藏后计数 73 / 保留别名 / 搜索不中 / 展开恢复、手动条目 ✎ 改路径与 × 移除；总览速达卡与停靠栏在改名 / 置顶 / 隐藏 / 恢复后不刷新页面立刻更新；`File Explorer` 再点 `switched:true` 带窗口标题、已运行不计次，`Control Panel / Run / WSL / Windows Media Player Legacy` 拉起均不报错。

**已知限制**

- AppX / 非 exe 快捷方式的「已在运行」判断是启发式的：从 `.lnk` 里扫到的宿主 exe 名（如 `explorer.exe`）会在所有同名可见窗口里取最前一个，所以 `Control Panel`、`Run` 若资源管理器已开着也会切到该窗口（正确行为应是它自己的面板，但当前只按 exe 名匹配）；`WSL` 没有分发版时拉起即退出、不会出现在运行窗口里。
- `windows media player legacy` 的坏路径靠回退到 `.lnk` 本身由系统处理，Helm 不做路径修复；若系统关联本身坏了仍可能弹系统错误框。
- 隐藏只是从列表与搜索里收起来，扫描 `app_scan` 不会把隐藏项恢复（UPDATE 保留自定义列）；但在速达页里扫描后 `load()` 会重新取一次列表，隐藏项仍只在「已隐藏 N」里。
- 置顶没有数量上限，也不支持手动拖动排序；「常用」区固定按使用次数取前 8。
- 别名只影响速达页、总览速达卡与停靠栏的显示名； `app.launch` 的 Agent 工具仍按原名或路径匹配应用（`app_list` 输出带原名与别名字段）。
- 不支持 AppX 包直接 `app_launch` 某种特殊参数传递；启动日志/收尾等与 v0.96 相同。

---

## v0.96 暂停态 paused · 任务真的「停住了」而不是失败 · 停止 / Ctrl+. / 关窗打断 / 杀掉进程都落成可续做的 paused · 24 小时恢复条与「最近任务」同一口径

v0.75 起被叫停的任务已经能在卡片上「接着做」，但数据库里它仍是 `handoff`（交回给你）——和「预算用完主动交回」混在一起。这次把「停住了」落成真正的状态 `paused`：它不占前台、不算失败、不算做完，等你说「接着做」或「算了」。

**三条决定**

1. **停住是一种状态，不是一种结束。** 后端 `agent.rs`：`stop()` 写 `status='paused'` + `result`「你叫停了，就这样」并取消等待；启动时 `recover()` 把上次没跑完的 `planning / acting` 顶层任务也落成 `paused`，写 `result`「上次关窗时这一轮被打断了，停在原地。接着说一句就重新开始。」；`busy()` 只认 `planning / acting / waiting`，所以 `paused` 不占前台——你可以立刻开下一个任务，`agent_running` 返回 `null`。`resume_with` 接受 `paused`：写一条 `router`「从第 N 步接着做 · 前面 N 步不重跑」，置回 `planning`、`error=NULL`，从下一步接着问；历史工具事件原样保留（`transcript` 从事件重建），做过的工具步不会重跑。
2. **三处入口、同一套口径。** 卡片（`AgentCard.vue`）、抽屉（`AgentDrawer.vue`）、最近任务（`TasksPanel.vue`）的「停住了」都认 `paused`：状态章「停住了」、紫色虚线恢复条 `div.resume-bar[data-resume]`（主标题「接着做：<目标>」+ 副行「你叫停了 · 停在第 N 步 · 已完成 N 步，不用重来 · 还能接着做 23 小时 55 分」；`recover` 时首句是「上次关窗打断了」）；抽屉头写「停住了 · 等你接着做」/「停住了 · 上次关窗打断」；「算了」只记内存 `bus.resumeDroppedIds`，记录仍在。满 24 小时（`updated_at` 超过 24h）由后端 `agent::archive` 沉进「最近任务」，标「跳过」、带「接着做」按钮，点它照样从下一步续做；完成后离开清单回到「此刻」。
3. **修正两处只影响「停住后接着做」的键位：** 全局 `Ctrl+.` 停止（`App.vue::stopTask`）原先把 `agent_running` 返回的 `number | null` 当成对象取 `.id`，永远取消不了任务——改为先取 `const id = await invoke<number | null>("agent_running")`；抽屉输入框的 `Ctrl+Enter` / `⌘+Enter` 原绑在 `send`（会把已停任务的草稿当成新目标另开一条）——改为 `composeAlt()`：没有任务才发送，有任务走 `altPath()` → `agent_resume_alt`「换个做法」，把草稿作为 `alt` 事件并入同一条任务。

**实现与验证**

- 后端：`src-tauri/src/agent.rs`（`recover` / `stop` / `resume_accepts` / `busy` / `resume_with` 接 `paused`，`list` 24h 口径见 v0.75）；`memory.rs` 历史标签把 `paused` 归「跳过」；`cargo test --lib` **359 passed**。
- 前端：`lib/resume.ts` 加 `paused`（`resumeClosed / canResumeOnCard / resumeCause`，`RESUME_TTL_MS` 与时长取整沿用 v0.75），自测 **54 项断言** 全过；`AgentCard.vue / AgentDrawer.vue / TasksPanel.vue / ipc.ts / prep.ts` 状态与筛选都认 `paused`；`vue-tsc --noEmit` EXIT 0；六处版本号升 `0.96.0`。
- 真机 CDP 验收（exe 0.96.0 + 真实 SQLite + 本地假 OpenAI 端点驱动真实 Agent，干净库还原后跑）：**v1 23/23**——运行中点卡片「停止」：DB `paused`、卡片「停住了」+ 恢复条、`agent_running` 为 `null`、迟到 4 秒的回话不覆盖 paused 也不追加事件；点「接着做」→ `done`、`router` 写「从第 2 步接着做 · 前面 1 步不重跑」、mock 只收到一次恢复请求（`toolMsgs=1`，未重跑第一步）。**v2 27/27**——`Ctrl+.` 停止慢任务（第一步 4.6 秒未回话）→ `paused step=0`、迟到回话不覆盖、接着做 → 完成；抽屉：头「停住了 · 等你接着做」、恢复条、点「算了」恢复条消失 toast「好，这次不做 · 记录还在最近任务里」、DB 仍 `paused`、Esc 关抽屉后卡片恢复条也消失；`Ctrl+Enter` 走 `altPath`：写 `alt` + `router` 事件，mock 收到同一任务的下一轮（`roles=system,user,assistant,tool,user`）并完成。**v3 24/24**——强杀 helm 进程模拟直接关窗：重启日志「收拾了 1 个上次没跑完的任务」，DB `paused step=0 error=null`、`result` 是 recover 句、无 failure，卡片「停住了」+「上次关窗打断了 · 停在第 1 步 · 已完成 0 步，不用重来」；接着做 → 完成（仅一次请求 `idx=0`、`toolMsgs=0`）；把 `updated_at` 拨回 25 小时并重新打开：卡片恢复条收起、`agent_recent` 不再回它而 DB 仍 `paused`；`Ctrl+Shift+G` 打开「最近任务」：该行标「跳过」带「接着做」、「跳过」页签计数含它；点「接着做」→ 完成并离开清单。
- 临时验收脚本 `helm/_v096_*` 与备份已全部删除；数据库已还原为干净基线（647168 B，sha256 `052F1751…A3B8`）。

**已知限制**

- `recover()` 只收拾「顶层任务」；派出去的子任务若停在 `planning / acting` 不在这次收口范围内。等待中的任务（已出审批 / 提问卡）关窗后仍按 v0.17 / v0.69 的 `ask_json / ask_answers` 重画，不算 `paused`。
- 恢复窗靠 `updated_at` 判定：卡片上的「还能接着做 X」由前端每 500ms 的 `nowMs` 重算，满 24 小时会当场收起；验收里是把库里的 `updated_at` 直接拨回 25 小时再重新打开来模拟的，没有真等一天。
- 「算了」不落库，只在本进程内存里记住；重新打开 Helm 后那条 `paused` 任务若还在 24 小时内，恢复条会再次出现，仍可接着做。
- 抽屉里的恢复条副行沿用 v0.75 的口径（不含「停在第 N 步」，只写「已完成 N 步」）；卡片与「最近任务」的口径以各自模板为准。`paused` 任务占用过的等待线程由后台自行退出，迟到回话被丢弃。

---

## v0.95 审批前干跑 · 把「要动手的」也预告清楚 · 新增 app.launch / window.focus / shell.run / shell.job / task.spawn / screen.capture / file.open 七个 act 工具的只读清单 · 成功框标题「将做什么」

v0.81 起审批卡会预告「将改什么」，v0.94 把写工具补齐，但「会启动程序、切窗口、跑命令、截屏、派子 Agent」这些 act 工具仍只有一句影响说明。这次给七个默认会弹审批的 act 工具各加一份只读干跑：点「允许」之前，逐条看清会发生什么、会在哪失败——而且干跑本身不起进程、不切焦点、不截屏、不建目录、不建子任务。

**三条决定**

1. **每个 act 工具一个只做校验与清点的 `dry_*`，不碰真实副作用。** `shell::dry_run` / `shell::dry_job`（`shell.rs`）复用 `check_command` / `check_cwd`：`run` 列出「运行：<cmd>」「目录：<cwd>」「限时 N 秒，超时会连同子进程树一起结束」「命令输出会原样进时间线；不可撤销，改不了的文件也会留下」；`job` 的 `start` 列出后台运行、目录、日志落点与「不阻塞，马上返回 jobId」；`status / log / kill` 只查 `jobs` 目录与 `get_job` 列出当前状态，不清表不杀进程。`perceive::dry_capture` 校验选区（全屏 / 窗口 / 矩形；最小化窗口报 `NOT_FOUND`「窗口「X」是最小化的，截不到」+ hint「先 window.focus 把它还原，或改用 area=screen」）只读窗口矩形、不截图不写盘；`perceive::dry_focus`（`window.focus`）复现目标解析——没给 title / hwnd / pid 报 `BAD_INPUT`「没说切哪个窗口」，找不到报 `NOT_FOUND`，命中多个报 `NOT_FOUND`「标题含「x」的窗口有 N 个」，只报目标窗口与位置不动焦点。`apps::peek_running` 只读看目标是否已经在跑（不调 `switch_if_running`）：已在跑写「已经在跑，不会新开实例：只把那个窗口还原并切到前台」，否则写「会新起一个实例」。`files::dry_open` 复用 `check_path` 与 `exists`：目录报「（文件夹，N 项，共约 M MB）」，不在授权目录报 `FORBIDDEN`，不存在报 `NOT_FOUND`。`agent::dry_task_spawn` 与真执行共用 `task_spawn_ex(..., dry=true)` 的校验：goal 缺失、role 不认识、白名单工具全用不了都照实预告，成功时列出角色 / 白名单工具清单 / 预算 / 最多 6 步 / 「子 Agent 看不到当前对话，只把结论和引用交回」。
2. **失败的预告与真执行同源。** 全部走 `dry_err(tool, code, message, hint)` → `contract_result` 规范化成稳定大写码（`BAD_INPUT` / `FORBIDDEN` / `NOT_FOUND` / `LAUNCH_FAILED` 等）与 40 字内的 hint。干跑失败时卡片与抽屉照 v0.81 的样式显示「这一处会失败」红框，并注明「照样可以点『允许』让它试一次，失败会原样记进时间线」；成功框对 `DRY_ACT_TOOLS` 七个工具标题由「将改什么」改为「将做什么」（`lib/dryRun.ts::dryTitle`），清单仍折成前 4 行 + 「还有 N 条」。
3. **干跑就是不写：不写库、不启进程、不切焦点、不截屏、不建子循环。** 七个工具干跑期间不产生 `tool` 事件，点「跳过」后时间线只有 router / approval / error（「你跳过了这一步」），captures / jobs 计数与 calc.exe 进程数不变；放行后真执行与干跑文案一致（`shell.run` 结果 `data.code / cwd / duration_ms` 来自真跑）。

**实现与验证**

- 后端：`src-tauri/src/files.rs` 加 `dry_open`；`shell.rs` 加 `dry_run` / `dry_job`；`perceive.rs` 加 `dry_capture` / `dry_focus`；`apps.rs` 加 `peek_running`；`agent.rs` 加 `dry_app_launch` / `dry_task_spawn` / `task_spawn_ex(..., dry)` 并在 `dry_run` 分发七个新分支，`impact_of` 保持原样作为回退。新增单测 `dry_run_act_tools_preview_without_side_effects`（`agent.rs` 测试模块，验证七个 act 工具干跑的 ok / 失败码 / 文案且不产生副作用），`cargo test --lib` 357 → **358 passed**；未加命令（仍 188）。
- 前端：`src/lib/dryRun.ts` 新增 `DRY_ACT_TOOLS` 与 `dryTitle(tool)`，`dryView(raw, tool)` 成功框标题按工具显示「将做什么 / 将改什么」；`AgentCard.vue` 与 `AgentDrawer.vue` 的 `fmtDry` 都已传工具名，模板无需改动；自测 **44 项断言** 全过；六处版本号升 `0.95.0`；`vue-tsc --noEmit` EXIT 0。
- 真机 CDP 验收（exe 0.95.0 + 真实 SQLite + 本地假 OpenAI 端点驱动真实 Agent，`pref.v1.rules` 给七个工具各挂 `ask`）：**v1 184/184**。23 个干跑场景逐个断言卡片文案、稳定码、hint、折叠条与不可撤销章，并与 `approval` 事件 payload 里的 `dry` 一致；全部「跳过」后 captures / jobs 无新增、calc.exe 未启动；批准 `shell.run` 后真跑返回 `data.code=128` / `cwd` 为数据目录 / `duration_ms>0` 且非 dry，git 报非仓库属预期；抽屉里的审批干跑框与卡片同构；带最小化窗口 / 重名窗口的场景由临时 WinForms 测试窗实测（截最小化窗口报最小化提示、重名报 N 个）；测试脚本产生的临时进程、测试窗与数据已清理还原。

**已知限制**

- 干跑是「按审批这一刻的库 / 窗口 / 进程快照推演」：窗口随时可能关闭或改名、程序状态随时变化；放行后以真执行结果为准。
- `shell.run / shell.job` 的干跑只做允许列表与目录校验，不预演命令输出（命令本身可能失败或超时）；`task.spawn` 干跑不预跑子循环，子 Agent 会不会成功要跑起来才知道。
- `ask_user` 不走审批卡、不显示干跑框；`mcp__*` 与 `calendar.update / calendar.delete / todo.done / todo.delete / note.trash` 等仍回退 `impact_of` 一句影响说明。
- `window.focus` 干跑只解析目标窗口，不预判系统是否允许把焦点切过去；`screen.capture` 干跑只读矩形与最小化状态，不预览 OCR 结果也不写截图文件。

---

## v0.94 干跑补全 · 审批前把「将改什么」说全 · 新覆盖剪贴板写回 / 固定 / 归档、发通知、改计划、回滚、运行技能 · 卡片与抽屉都折行

`TOOLS.md` §16.3 ② 的干跑清单补上剩下六个写工具：v0.81 起审批卡能预告「将新建 / 覆盖 / 改动什么」，但 `clipboard.copy / clipboard.pin / notify.send / plan.update / revert / skill.run` 仍只有一句影响说明。这次它们都有了专门的只读干跑——点「允许」之前，逐条看清会发生什么、会失败在哪。

**三条决定**

1. **六个写工具逐个只读推演，不落库、不动系统剪贴板、不启动子循环。** `agent.rs` 的 `dry_run` 新增 `dry_clipboard_copy / dry_clipboard_pin / dry_notify_send / dry_plan_update / dry_revert / dry_skill_run`：`clipboard.copy` 按传的是 `text` / `files` / `imagePath` / `id` 分别列出「把 N 字写回剪贴板」「把剪贴板历史 #id 的图片再复制一次」「覆盖当前剪贴板内容，不可撤销」；`clipboard.pin` 的 `pin / unpin` 逐条列出「剪贴板 #id「预览」→ 固定（原：未固定）」并末行写「可撤销 · 在变更面板撤回」，`archive` 列出将固定并归档进哪条新笔记（缺 id 的标明会跳过）；`notify.send` 列出标题 / 正文 / 级别与优先级，并说明「占今天的打扰预算 1 次（共 3 次）· 到点按静音 / 静默 / 专注 / 重复 / 预算判是否真的提」；`plan.update` 与真执行同一套 2–8 步校验，列出编号后的步骤并写「只改抽屉里的计划显示，不动待办 / 日程」；`revert` 按 `undoToken`（`change:N` / `checkpoint:N`）、`checkpointId`、`taskId` 三种入参分别列出会撤回哪几处、还原说明，已撤过的直接说「再撤不会变」；`skill.run` 只读校验技能存在 / 启用 / 有步骤 / 白名单不被全过滤，列出每一步与预算（`白名单工具 N 个：…`、`预算 K tokens · 子循环独立跑，只把结论和引用交回`、`补充要求：…`），不启动子循环。
2. **干跑失败照实预告，用与真执行同源的稳定码。** 空文本的 `notify.send` 预告 `BAD_INPUT`「通知内容不能为空」+ hint「带上 text」；`clipboard.pin` 里只要有一个 id 不存在就整次失败，预告 `DB`「没有 id=… 的剪贴板记录」；不存在的检查点 `NOT_FOUND`、只留痕的变更 `NOT_UNDOABLE`、停用或无步骤的技能 `SKILL_DISABLED` / `SKILL_BAD`……仍然可以点「允许」照真执行试一次，失败会原样记进时间线。还没专门干跑的工具（如 `shell.run`、`mcp__*`）退回 `impact_of` 一句影响说明，仍 ok、不出清单框。
3. **长清单在卡片与抽屉里都折成「还有 N 条」。** 之前只有卡片折行、抽屉全量铺开；v0.94 起两处同款——`dryRun.ts` 的 `dryView` 只留前 `DRY_SHOWN = 4` 行，余下的记在 `more`，模板渲染「还有 N 条」（只有成功的清单才折行，失败预告的错误码 / hint / 说明完整显示不折叠）。

**实现与验证**

- 后端：`src-tauri/src/agent.rs` 新增 `dry_clipboard_copy / dry_clipboard_pin / dry_notify_send / dry_plan_update / dry_revert / dry_skill_run` 并在 `dry_run` 分发；`dry_revert` 按变更 / 检查点 / 任务整轮三条口径只读预览，不调 `undo` / `undo_task` / `undo_checkpoint`。新增单测 `v094_dry_revert_previews_without_touching_anything`、`v094_dry_skill_run_validates_and_lists_without_running`，并扩充 `dry_run` 覆盖测试；`cargo test --lib` **357 passed**（上版 355）。未加命令，仍 **188**。
- 前端：`src/lib/dryRun.ts` 的 `dryView` 折行逻辑沿用；`components/AgentDrawer.vue` 的 `.drybox` 加 `.dry-more`「还有 {{ ask.dry.more }} 条」（与 `cards/AgentCard.vue` 对齐），样式补齐。`node helm/app/src/lib/dryRun.ts` 自测 **31 项断言** 全过；六处版本号升 `0.94.0`；`vue-tsc --noEmit` EXIT 0。
- 真机 CDP 验收（最终 exe 0.94.0 + 真实 SQLite + 本地假 OpenAI 端点驱动真实 Agent，每段干净库还原后）：**v1 后端 40/40**（14 个写工具逐个干跑：成功清单首行 / 末行文案与真实工具一致、失败预告的码与 hint 同源、干跑后 clips / notes / notifications / skills 计数不变、系统剪贴板未被干跑改写；真执行 8 个工具后 `plan` 落库 5 步、通知新增 1 条、`revert` 真把待办 #11 还原、`skill.run` 起子任务并交回结论、`clipboard.pin` 6 条落库 `pinned=1`、`clipboard.copy` 只写系统剪贴板且不重复入库，`clips` 仍 54 条）+ **v2 UI 54/54**（卡片与抽屉里六个新工具的 `.drybox[data-dry-ok="1"]` 都出现：`plan.update` 5 步只显示前 4 行 + 「还有 2 条」（含末行说明），`notify.send` 4 行全显无折叠，空文本 `notify.send` 预告 `data-dry-ok="0"` / 标题「这一处会失败」/ 稳定码 `BAD_INPUT` / 原因「通知内容不能为空」/ hint 带 `text` 且不折叠，照样放行后空文本通知真失败并原样进时间线；`revert` 首行「撤回变更 #25」+ 待办 + 还原说明；`skill.run` 超 4 行折叠数 = 总行数 − 4；`clipboard.pin` 4 行 + 「还有 3 条」；`clipboard.copy` 3 行无折叠、首行「把 10 字写回剪贴板」、末行「不可撤销」；真执行后变更面板记下 `clipboard.pin`（可撤销）与 `clipboard.copy`（只留痕）；卡与抽屉两种形态截图目检排版正常）。

**已知限制**

- 干跑是「按审批这一刻的库快照推演」：真执行前库 / 盘被别处改过，以真写结果为准。
- `revert` 的干跑只预览「会撤哪几处」，不验签也不重新计算撤回后的文件内容；技能一旦真跑起来会有自己的一轮时间线，干跑只列步骤与预算。
- `clipboard.copy` 写回系统剪贴板本身不可撤销，干跑只能预告、不能回滚；`clipboard.pin` 的归档干跑会按当前时刻算缺省笔记标题（`剪贴板归档 · <本地时间>`），真执行时以那一刻为准。
- 还没有专门干跑的工具（`shell.run`、`app.launch`、`mcp__*` 等）仍只给一句影响说明，不出清单框；干跑失败预告也不是保证——只是同一套校验先跑一遍。

---

## v0.93 失败块回滚联动 · 卡住的任务可整组撤回这一轮做过的写操作 · 「动过几处 / 其中几处可撤回」说清楚 · 步骤不作废

`PRODUCT.md` :258 句尾那句「『回滚 UI 与失败块联动』的进一步整合尚未做」这次补上：任务失败时弹出的红色失败块底部多一个「撤回这一轮的 N 处」按钮，点一下就把这一轮做过的可撤销写操作整组退回动手前（文件归位、待办 / 速记 / 日程 / 记忆复原），不用再切到「变更」面板去找。

**三条决定**

1. **入口挂在失败块里，动作复用「变更」面板的整组撤销。** `AgentCard.vue` 与 `AgentDrawer.vue` 的 `.fail` 块在失败动作按钮后又多了一行 `.f-undo`（`data-fail-undo` / `data-undo-count`）：一句说明加一个按钮（`data-undo-task`，忙碌时写「正在撤回…」）。点击走 `change_undo_task { task_id }` —— 和变更面板组尾的「整组撤销」是同一条命令，按 id 倒序把该任务下 `undoable = 1 且 undone_at IS NULL` 的变更逐个撤回（还原文件 / 待办 / 速记 / 日程 / 记忆，并把那行的 diff 清空、`undone_at` 记上时间）；撤完重新拉 `change_list` 刷新计数，没有可撤的入口就整行消失。不改 Rust、不加命令（仍 188）。
2. **只撤这一轮做过的写操作，步骤不作废。** 撤回的是数据，不是失败本身：撤完任务状态仍是 `failed`、`step`、事件数与 `result` 都不变，失败块照常留着——点「接着做」仍然从断点接着走，前面已经完成的步骤不重跑。`shell.run`、`app.launch`、`memory.forget` 这类只留痕、本来就不可撤销的行不会被撤也撤不走，不计进可撤数。
3. **把「动过几处」与「其中几处可撤回」分开说清。** 纯函数 `failWrites(rows, taskId)` 数出 `{ undoable, total, undone, ids }`；说明行 `failUndoNote` 按这一轮全部变更行说话——全是可撤时是「这一轮动过 N 处，撤了文件与内容回到动手前 · 步骤不作废」，混合轮时变成「这一轮动过 3 处，其中 2 处可撤回，…（另有 1 处只留痕、撤不回）」，与同卡上方「已做成 3 件」对得上账；有已撤的还会追加「已撤 N 处」。按钮字 `failUndoLabel` 只说可撤回的那几处；撤回后的 toast `failUndoToast` 是「已撤回这一轮的 k 处 · 接着做不用重来」（还有剩余可撤时说「还有 left 处可撤」）。

**实现与验证**

- 前端：`src/lib/failInfo.ts` 新增 `ChangeRowLike / FailWrites / failWrites / failUndoLabel / failUndoNote / failUndoToast`，自测 188 → **227 项断言**；`AgentCard.vue` 与 `AgentDrawer.vue` 各加 `failWritesNow / undoBusy / loadFailWrites() / undoFailWrites()`，失败块一露头就懒加载计数、`onChange('agent')` 时顺带刷新，模板加 `.f-undo`（说明 `.fu-n` + 按钮 `.fu-b`）与配套样式。六处版本号升 `0.93.0`；`vue-tsc --noEmit` EXIT 0；未改 Rust（`cargo test --lib` 仍 355 passed）。
- 真机 CDP 验收（最终 exe 0.93.0 + 真实 SQLite + 本地假 OpenAI 端点驱动真实 Agent，每段用干净库还原）：**v1 后端 8/8**（`todo.create ×2 + shell.run` 的混合轮落 3 行变更：`shell.run` 不可撤、两条 `todo.create` 可撤、待办 11→13；`file.write` 新建两个文件再 `file.edit` 后下一步让模型回 HTTP 500 → 任务 `failed`、3 行全可撤、文件内容确为写入后的样子）+ **v2 UI 33/33**（失败卡上 `.f-undo[data-undo-count="3"]`、按钮「撤回这一轮的 3 处」、说明行齐全；用 CDP 真鼠标点它 → toast「已撤回这一轮的 3 处 · 接着做不用重来」、入口消失而失败块仍在、任务仍 `failed` 且 `step` / 事件数 / `result` 条数不变、3 行 `undone_at` 全非空、两个新文件被移走、待办仍 13、另一任务的写操作与只留痕行未受影响；整页刷新后入口仍无、失败块仍在；抽屉里的同款入口同样可点、撤完抽屉不关；混合轮显示「这一轮动过 3 处，其中 2 处可撤回，撤了文件与内容回到动手前 · 步骤不作废（另有 1 处只留痕、撤不回）」且按钮只撤两处、`shell.run` 行的 `undone_at` 仍为空；第一步就 500、没有任何写操作的失败任务没有入口而失败块照常显示；卡片与抽屉两种形态都截图目检排版正常）。
- 验收中发现并修掉一处（已第二次构建）：`failUndoNote` 原先按可撤数说「动过 N 处」，混合轮会漏算只留痕的那处、与同卡「已做成 3 件」对不上；改为按该任务全部变更行说「动过 total 处，其中 n 处可撤回」并注明「另有 rest 处只留痕、撤不回」/「已撤 undone 处」，自测补了混合轮与已撤用例后复测全部通过。

**已知限制**

- 这里只能按任务整组撤，不能挑单条撤——要撤某一处请去「变更」面板点开那一行点「回滚这一处」。
- `shell.run`、`app.launch`、`memory.forget` 等只留痕、撤不回；`skill.run` 的父行由 `settle_skill_groups` 处理，不在此列。
- 撤回不会把任务重跑：任务仍是 `failed`、步骤与时间线不回退；新建的文件是被移进回收站（可在数据页的回收站里找到）而非硬删；已撤行的 diff 被清空，所以事后不再看得到当时改了什么。
- 卡片上的入口只跟随它当前显示的那个任务；新起一个失败任务后，卡片不会立刻切过去，要等界面刷新（`agent` 事件或整页刷新）才显示最新任务——属既有卡片行为，可在刷新前先看点开的卡片或抽屉。

---

## v0.92 手机端：局域网只读快照看板 · 设置里一键开启 / 换口令 / 扫码 · 手机浏览器每 20 秒自己刷新

`PRODUCT.md` P2 的「手机端（小程序或 PWA）」先做一个能用的最小切片：Helm 里内置一个**只读**的局域网 HTTP 小服务，手机连同一个 Wi-Fi 扫设置页上的二维码，就能看今天的待办、接下来 3 天的日程、最近 5 条速记和今日专注；写还是回电脑上。不接云、不装 App、不建账号。

**三条决定**

1. **服务在 Helm 进程里，用标准库 `TcpListener` 起线程，不开新的进程。** 新模块 `src-tauri/src/mobile.rs` 管一个 `Mobile { Mutex<Option<Running>> }`：`mobile_set(on, port)` 开就 `bind 0.0.0.0:<port>`（默认 `47321`，只收 `1024–65535`，1024 以下要管理员权限直接拒），关就 `stop + join` 把端口放掉；口令是一个随机 24 位 hex，首次开启才生成、关掉也保留；`mobile_rotate` 换一个后立刻用新口令重启监听，旧二维码当场失效。三项状态都落在 settings（`mobile.on / mobile.port / mobile.token`），`mobile::boot` 在启动时按上次的状态自动把监听重新拉起来。
2. **只读 + 口令保护：页面不嵌口令，数据接口只认 `X-Helm-Token`（或 `?token=`）。** 路由只有 `/`、`/index.html`、`/manifest.webmanifest`、`/icon.png`、`/api/ping`、`/api/snapshot`；其它方法一律 405「只读看板：只支持 GET」，未知路径 404。`/api/snapshot` 缺口令或错口令返回 401「口令不对——扫一下设置页上那个二维码」，不带任何标题；200 时是 `Cache-Control: no-store` 的 JSON。手机页 `mobile_page.html` 从地址栏 `#t=<口令>` 取口令再带请求头去取——fragment 不会发给服务器，代理日志里看不到口令。快照每次请求现算：未完成待办里截止落在今天及更早（含逾期）的、以及没定日期的；日程只算未来 3 天最多 8 条；速记最新 5 条只给标题、前 80 字预览与更新时间（不给全文）；专注给今日已完成的轮数 / 分钟与当前这一轮剩余分钟数（向上取整）。
3. **二维码自己画，地址以局域网为准。** 设置 → 通用 →「手机看板」（新 `section[data-mobile-settings]`）：开关、端口输入、当前状态一句话、白底二维码（新依赖 `qrcode-generator` 把 `http://<局域网IP>:<端口>/#t=<口令>` 编成 SVG，失败时 `data-qr-ok="0"` 退化为只有地址可复制）、地址一行 +「复制地址」「换个口令」。地址优先取私网网卡的 IPv4（`192.168.* / 10.* / 172.16–31.*`），没有私网地址才退回 `127.0.0.1` 并提示只能在这台电脑上打开；`urls[0]` 永远是 `127.0.0.1` 便于本机自检。手机页面深色排版，20 秒自动刷新、切回前台（`visibilitychange`）也刷新，有错误时顶部红条说明原因；`manifest.webmanifest` 让它能「添加到主屏」，但没挂 Service Worker。

**实现与验证**

- 后端：新 `mobile.rs`（含 `mobile_page.html` 内嵌）+ 3 条命令（`mobile_state / mobile_set / mobile_rotate`，总数 185 → **188**）；`lib.rs` 注册模块、`manage(Mobile::default())`、`boot` 与命令。`cargo test --lib` **355 passed; 0 failed**（原 351 + 4：快照筛选、HTTP 静态页与口令守卫、开关 / 换口令 / 启动恢复持久化、局域网地址过滤）。
- 前端：`SettingsView.vue` 通用页新增「手机看板」段（中英双语词条 31 条进 `i18n.ts`，自测 48 项 / 342 条词条）；`package.json` 新增依赖 `qrcode-generator ^2.0.4`；`ipc.ts` 加 `mobile_state / mobile_set / mobile_rotate` 三个 mock；六处版本号升 `0.92.0`；`vue-tsc --noEmit` EXIT 0。
- 真机 CDP 验收（最终 exe 0.92.0 + 真实 SQLite，干净库还原后）：**v1 后端 77/77**（初值、`mobile_set` 开 → 监听起来且 URL/口令格式正确、真实 TCP 逐个打 `/ /index.html /manifest.webmanifest /icon.png /api/ping`、无令牌 401 / 错令牌 401 / `?token=` 200 / 同时给头和查询时头优先、POST 405、未知 404、HEAD 200；造今天的待办 / 逾期待办 / 无日期待办 / 已完成 / 下周的 / 近日程 / 远期日程 / 长篇速记 / 无标题速记 / 今日专注后核对快照字段与筛选、连打 10 次不改库；换口令旧 401 新 200；运行中改端口旧口关闭新口可用；端口 80 被拒且状态不变、占用中的端口报「端口 47323 打不开：…」并如实把服务置为关；关掉端口立即释放且口令保留；再开沿用保存的端口）+ **v1b 重启恢复 8/8**（重启 Helm 后监听自动恢复在同一端口、同一口令，旧数据仍在，坏口令仍 401）+ **v2 设置页真点击 46/47**（入口 / 关闭态文案与禁用 / 点开出二维码 SVG `data-qr-ok=1` 且与 Node 端同库同 URL 生成结果一致、地址带 `#t=` 且真能取到快照、复制、换口令后地址与 QR 都变且旧口令 401、改端口再点开在新端口起来、端口填 80 红字报错并回填真实端口、关掉后二维码消失端口释放、切 English 全部文案与 toast 换英文、刷新或重开设置后仍显示运行中二维码不变）。v2 唯一未过项是脚本里对 SVG 字符串长度差的断言过紧（`style` 属性引号差异导致 11 字符差，矩阵本身一致）。
- 验收中发现并修掉一处：端口输入框里填了非法值（如 80）时 `toggleMobile` 原先把非法端口当成「没改」静默忽略、仍 toast「已打开」；改为先校验，不合法就直接红字提示「端口得是 1024–65535 之间的整数（1024 以下要管理员权限）」、toast「设置失败：…」并把输入框回填为当前真实端口，二次构建后复测通过。

**已知限制**

- 只读：手机端不能加 / 勾选待办、不能写速记；没有登录、没有多设备会话。
- 只监听 IPv4，局域网地址只取私网段；手机必须和电脑在同一个 Wi-Fi，电脑睡眠或 Helm 关着时打不开。
- 普通的 HTTP 明文 + 查询参数 / `#t=` 口令，同一网络里抓包的人能看到；适合家里的可信网络，不要把端口映射到公网。
- 二维码只在设置页打开时生成；`#t=` 口令会进手机浏览器历史。
- Windows 防火墙第一次监听时可能弹窗询问访问权限；Helm 退出后端口释放。
- 只在桌面 WebView 与 Node HTTP 客户端上验过；没有真手机实测扫码与主屏安装，也还没做 Service Worker 离线缓存。

---

## v0.91 扩展系统 · 用户自写的常驻指令 · 启用即拼进 Agent 系统提示 · 面板里新建 / 编辑 / 开关 / 删除

`PRODUCT.md` P2 的「扩展系统（module / view / window）」需要一个能落地的最小切片。v0.91 先做**指令型扩展**：每条扩展是一份放在 `<数据目录>/extensions/<slug>/EXTENSION.md` 里的 Markdown（front matter 写 `name / title / when`，正文就是指令），启用后按名字排序拼进 Agent 的系统提示，和技能运行时一样每次组提示词都带上。**只改系统提示，不改工具、权限、视图或窗口**——这是本版明确划定的边界。

**三条决定**

1. **扩展是磁盘上的 markdown，不是数据库里的又一张表。** `src-tauri/src/extensions.rs`（新模块，**5 个单测**）：`dir_of(db)` = 数据目录下 `extensions/`；每个子目录一个 `EXTENSION.md`，手工放进去的也算。front matter 用 `---` 包住三行 `key: value`（`name / title / when`），`name` 可省但标题与正文必填；`title` 与 `name` 各 ≤ 40 字、正文 ≤ 4000 字（`MAX_TITLE_CHARS / MAX_NAME_CHARS / MAX_BODY_CHARS`）。建目录时的 slug 由 `slug_of` 归一化（小写、非字母数字折成单个短横线、去首尾短横线，≤ 40）。停用名单不进文件，记在 settings `extensions.off`（JSON 数组），所以换机器 / 备份只靠目录也能带走全部内容。
2. **只有解析得出来、没被停用的才进提示词；坏文件不拖垮别的扩展。** `list(db)` 每个子目录都给一条 `Extension { name, title, when, body, enabled, chars, error, source }`：解析失败（缺 front matter、少收尾 `---`、空正文）时 `error` 写原因、`body` 留原文，列表里照常出现、可看可改可删，但不计入「生效」也不拼进提示词。`prompt_block(db)` 在启用且无错时按 name 升序输出：先是段头 `用户启用的扩展指令（一直生效；和上面的规矩冲突时，以用户的扩展为准）：`，每条是 `### 扩展「标题」（name）` 加正文；一条都没有时返回空串（提示词里连段头都不出现）。
3. **面板只做四件事，危险动作都要两下确认。** 新 `components/ExtensionPanel.vue`（右侧抽屉，`⌃⇧E` / 侧栏「扩展」入口）：看（卡片列出标题、slug、 `when` 时机、字数、是否生效；点开看正文或坏原因）、开关（`ext_toggle`）、编辑原文 / 新建（`ext_save` / `ext_create`，新建只填名字、标题、时机、正文，front matter 由后端拼好）、删掉（`ext_remove`，第一下按钮变「再点一次」，4 秒不动自动恢复）。编辑区给的是**整份原文**（含 front matter），所以写着写着格式坏了会如实报错并保留草稿，不会把磁盘上的好文件覆盖成坏的。

**实现与验证**

- 后端 `extensions.rs` +6 条命令（`ext_list / ext_toggle / ext_save / ext_create / ext_remove / ext_dir`，总数 179 → **185**）；`agent.rs` 组系统提示词时在技能段之后接 `extensions::prompt_block(db)`（空串就不接）；`lib.rs` 注册模块与命令。`cargo test --lib` **351 passed; 0 failed**（原 346 + 5）。
- 前端：新 `components/ExtensionPanel.vue`（约 760 行）、`lib/bus.ts` 加 `extensionsPanel / openExtensions / toggleExtensions`、`App.vue` 挂载与 `Ctrl+Shift+E` 切换与 Esc 栈、`Sidebar.vue` 加入口（i18n `nav.extensions`）、`lib/ipc.ts` 加 `ExtensionItem` 与 6 个 mock。六处版本号升 `0.91.0`；`vue-tsc --noEmit` EXIT 0。
- 真机 CDP 验收（exe 0.91.0 + 真实 SQLite，干净库还原后）：**v1 后端 38/38**（初值空、版本、6 条命令校验：空名 / 超长 / 重名 / 正文超 4000 / 标题 41 字、保存坏原文报错并留原文、手写坏文件带 error 仍列出、删除清停用名单）+ **v1b 真实 Agent 注入 18/18**（mock 假 OpenAI 直连 `127.0.0.1:18791`，真实 POST `/v1/chat/completions` 抓到的 system 消息：启用→含扩展段头与「### 扩展「回复语气（改）」（reply-tone）」及正文；停用→无扩展段但基础规矩仍在；坏文件不注入而好的照常注入；新建第二个后两个按名字排序都在）+ **v2 面板 UI 54/54**（真鼠标：入口 / 空态 / 新建校验 / 重名 / 展开正文 / 停用启用与落盘同步 / 编辑原文与坏原文保留草稿 / 两下确认删除 / Esc 三层收敛 / `Ctrl+Shift+E` / 刷新后从磁盘读回）。
- 截图看到错误 toast 曾带 Rust `Error:` 前缀（如「Error: 已经有叫…」），已在 `ExtensionPanel.vue` 加 `msgOf` 剥掉前缀并二次构建复测（重名 toast 现为「已经有叫「reply-tone」的扩展了」）。

**已知限制**

- 扩展只改系统提示词（主循环与技能运行时的提示都含），不改工具清单、权限、首屏卡或视图；改完**下一轮任务**生效，正在跑的那一轮不换提示词。
- `ext_save(name, source)` 不要求目录已存在——会替不存在的 slug 新建目录并按原文落盘；面板里改用的 `name` 与目录名不一致时报错不写盘。
- `slug_of` 归一化后可能留下尾随短横线（如 `Reply Tone!` → `reply-tone`），名字超 40 字或归一化后为空会被拒。
- 坏文件在列表里一直可见可改可删，但开关只改停用名单，解析错误还在就不生效；不提供「打开文件夹」按钮，也不支持子目录嵌套扩展。
- 面板文案为中文硬编码；i18n 只加了侧栏的 `nav.extensions` 词条。

---

## v0.90 会前准备收口 · 「下一项」进时钟卡 · 会前 15 分钟窗里如实显示状态 · 就绪即可点进这一轮 · 触发来源写成人话

`PRODUCT.md` 的 P1 里「会前准备」一直是已勾但注着「尚未做」：后端从 v0.58 起就有 `sched::check_events` 的会前触发（每场会开始前 15 分钟内、非全天、每场只起一次）与 `pre-meeting` 技能，通知也能出来——但界面上没有任何地方告诉人「下一场会是什么、还有多久、会前准备跑没跑、去哪看」。v0.90 把这条链路表面化：**只改前端与纯函数**，不改调度器、预算口径与任何命令（后端仍 179 条）。

**三条决定**

1. **下一项只放「还没开始、非全天、最早开始」的那一场。** 新纯模块 `lib/prep.ts`：`nextEvent(events, now)` 跳过 `all_day` 与已经开始的，取 `start_at > now` 的最早一场；`nextWhenLabel` 写「下一项 · HH:MM」、跨到明天带「明天」；标题下方副行 `nextSub` 取备注第一行（超 26 字截断加省略号），没备注退回分类中文名（工作 / 个人 / 提醒 / 日程）；倒计时 `countdownText` 不足 1 分钟「马上开始」、到点「现在开始」、其余「N 分钟后 / X 小时 Y 分钟后」。时钟卡只读 `event_list(now → 明天结束)`，所以明天的会也能提前看到，但今天更早的会先占位。
2. **会前状态按「任务 > 窗内 > 距离远 / 开关关」的优先级说话，不猜。** `prepStatus(ev, now, { enabled, hasKey, task })`：只要这一场已经匹配到一轮会前任务（`trigger === "schedule.meeting"`、目标以 `准备一下「会名」：` 开头、创建时间落在 `[开始前 20 分钟, 结束]`，同窗多轮取最新）就按任务状态说——`planning / acting`「会前准备中」、`waiting`「会前准备中 · 等你确认」、`done`「会前准备已就绪」、`failed`「会前准备没做完」、`handoff`「会前准备停住了」；没有任务时，离开始超过 15 分钟（或开关关且不在窗内）只显示倒计时；在 15 分钟窗内：开关关 →「会前准备已关」，没连模型 →「模型未连上 · 会前准备起不来」，否则「会前准备即将开始」。窗的口径与后端 `MEETING_LEAD_MIN = 15` 一致（`(0, 15min]`，与 `sched::meeting_due` 的过滤同口径）。
3. **状态写在时钟卡里，已经有任务时可点进去看这一轮；其余界面只把 id 翻译成人话。** `cards/ClockCard.vue` 保留原来居中的时钟 / 秒 / 日期 / 年进度，底部新增「下一项」区（`[data-next]`）：标签、可点的标题、进度条（离开始 1 小时起从 0 长到 100%，到点长满；`aria-valuenow` 与像素宽度同源）、倒计时 + 状态一行。卡在「即将开始 / 会前准备已关 / 模型未连上」时边框转琥珀色（`.card.warm`），任务在跑或已就绪时状态文字青绿，任务没做完 / 停住时红字且状态本身变成按钮（`data-next-prep`，点它 `focusTask(id) + openAgent()` 打开抽屉并定位这一轮）；点标题（`data-next-go`）走 `openDay(start_at)` 切到日历并定位那一天。`NotifyPanel` 的技能章改走 `skillBadge`（`pre-meeting`→「会前准备」，`weekly-review` / `inbox-zero` 等也一并有了中文名）；`TasksPanel`「最近任务」与 `MemoryPanel`「历史」的触发列改走 `triggerLabel`（`manual`→手动、`queue`→排队接上、`schedule.morning`→晨间简报、`schedule.meeting`→会前准备、`schedule.evening`→日终复盘、`schedule.clip`→剪贴板堆积、`schedule.idle`→长时间空闲、`skill.<名字>`→「技能 · 名字」、旧种子任务里的 `away`→「你不在时」）。

**实现与验证**

- 前端 `lib/prep.ts`（新，LF，**92 项断言**，`node helm/app/src/lib/prep.ts` 输出「prep: 全部自测通过（92 项断言）」）：`MEETING_LEAD_MIN = 15`、`MEETING_LEAD_MS`、`NEXT_WINDOW_MS = 3600000`、`startOfLocalDay`、`nextHorizonEnd`、`clockOf`、`nextEvent`、`nextWhenLabel`、`eventSub`、`categoryLabel`、`countdownText`、`prepProgress`、`prepBarPct`、`inPrepWindow`、`prepGoalFor`、`parsePrepTitle`、`prepTaskFor`、`taskPrepText`、`prepStatus`、`prepFoot`、`prepFootText`、`nextSub`、`SKILL_NAMES`、`skillBadge`、`triggerLabel`。
- 前端组件：`cards/ClockCard.vue` 重写（每秒走时钟、每 20 秒 `loadNext()` 重读 `event_list` / `agent_recent(limit 40)` / `model_get().has_key`，并 `onChange("agent")` 即时刷新，`watch(modelBumpedAt)` 重读 Key 状态）；`views/BoardView.vue` 把时钟卡的 `@open` 透传给外层；`components/NotifyPanel.vue`、`components/TasksPanel.vue`、`components/MemoryPanel.vue` 的文案改走 `prep.ts`。**未改任何 Rust 代码**（`cargo test --lib` 仍 346 passed; 0 failed），命令仍 179 条。
- 六处版本号升 `0.90.0`（package.json / package-lock.json / tauri.conf.json / Cargo.toml / Cargo.lock 的 helm 条目 / `src/lib/ipc.ts`）；`vue-tsc --noEmit` EXIT 0。
- 真机 CDP 验收（exe 0.90.0 + 真实 SQLite，干净库备份还原后；mock 假 OpenAI 端点驱动真实 Agent 与真实调度线程）：**v1 逻辑 / 后端 / 真实调度 36/36** + **v2 界面真点击 38/38** = **74 项全过**。v1 覆盖：干净库今天无日程 → 时钟卡只有时钟 / 日期 / 年进度，没有 `[data-next]`；建今天 +45 分的「产品周会」→ 出现「下一项 · HH:MM」`[data-next-when]`、标题、副行=备注第一行、倒计时「N 分钟后」、`aria-valuenow` 与进度条宽度同源（≈25%）、`data-phase="far"` `data-tone="none"` 卡不暖；全天日程不占下一项；建 +10 分的「设计评审」→ 更早的成为下一项，窗内尚无任务时 `phase="window"` `tone="warm"` 文案「N 分钟后 · 会前准备即将开始」；**不调用任何触发命令**，等真实 `sched` 线程在 80 秒内起出 `trigger="schedule.meeting"` `skill="pre-meeting"` 的一轮，goal 逐字等于后端模板「准备一下「设计评审」：YYYY-MM-DD HH:MM 开始，把上一个会没写完的东西收起来，把相关笔记和待办摆好，列 3 个待确认的点」，事件流 router → result 无 failure，`sched.meeting.last = "{会 id}:{start_at}"`，通知列表多一条 `skill="pre-meeting"` `ritual=false`（占预算，`notify_state.used` 0→1、unread≥1），标题是结果第一行、正文是其余行；过了一个调度周期（>65 秒）同场仍只有一轮（去重）；关掉 `pref.v1.triggers.meeting` 后：已有任务的会仍显示任务态（任务优先），没有任务的近会 `phase="off"` `tone="warm"`「N 分钟后 · 会前准备已关」，只剩远会时 `phase="off"` `tone="none"` 只留倒计时；`model_set api_key=""` 清 Key 后 `has_key=false` → 窗内「N 分钟后 · 模型未连上 · 会前准备起不来」，写回原 Key 恢复；删完日程下一项消失。v2 真鼠标 / 真键盘：干净库首屏无下一项且没有任何会前元素；远期日程渲染（标签、标题、副行、进度条宽度=%、无按钮）；近会卡转暖（`warm` + `phase="window"`）显示琥珀色「N 分钟后 · 会前准备即将开始」（不是按钮）；**不刷新页面**，等 20 秒轮询在 ~20–40 秒内自己把卡片变成任务态：`phase="task"` `tone="cool"` 卡不暖、可点按钮「会前准备已就绪」、整行「N 分钟后 · 会前准备已就绪」；后端 `agent_recent` 里有这一轮（`schedule.meeting` / `pre-meeting` / done）且 `sched.meeting.last` 正确；整页刷新后从库读回同一状态；**真鼠标点**「会前准备已就绪」→ Agent 抽屉打开并定位「准备一下「设计评审」…」，能看到结果里的三个待确认点；真鼠标点下一项标题 → 侧栏切到「日历」且周视图里有这一场的块；点侧栏「总览」回来卡片重读后仍是任务态；真点铃铛打开通知面板：今天那条章是「会前准备」（无 `pre-meeting` 原文）、正文是三个待确认点、不标「固定日程 · 不计」、面板里所有技能章都是中文人话；真点该通知的「打开」→ 通知面板收起、抽屉打开并定位这一轮；侧栏真点「最近任务」：列表 60+ 行里 `away` 的 20 行全部显示「你不在时」、`manual` 显示「手动」、可见行没有任何裸 `away / schedule.* / skill.*`；侧栏真点「记忆」→「历史」页签 30 行，`away` 行显示「你不在时」、无裸 id；Esc 关面板；整页刷新后仍能读回任务态。
- 限制（明确的口径）：① 会前任务由后端 `sched` 线程每 60 秒醒一次触发，界面上从「即将开始」变成「会前准备中 / 已就绪」最多要等一个轮询周期（20 秒）或一次任务事件（`onChange("agent")` 立即刷）；② 时钟卡只匹配「今天 / 明天」的下一场会，同名的两场会靠创建时间窗（开始前 20 分钟到结束）分开，若手动另起一轮同名会前任务取最新创建的那轮；③ 会前准备占用每日打扰预算（3 次），静默时段 / 专注 / 静音仍会把它挡在「被挡下」里（本验收在凌晨进行，先 `notify_quiet_set 00:00–00:00` 关静默才收到）；④ 状态文字与技能 / 触发名翻译只覆盖内置的 7 个技能与已知 trigger，自定义技能显示为「技能 · 原名」；⑤ 这一版只做了首屏时钟卡的呈现，原型里会前通知的两个快捷动作（看这 3 个问题 / 知道了）仍走通知面板现有的「打开 / 知道了」；⑥ 未在英文界面下补这些卡片文案（卡片沿用中文硬编码，i18n 只覆盖侧栏 / 标题栏 / 设置等核心框架）。

---

## v0.89 专注模式收口 · 打断 / 放弃记账与统计 · 专注中挡下全部通知 · 「开始专注」开关生效

`PRODUCT.md` 的专注条目前是 `[~]`：计时、全屏与 25 分钟轮次统计都有了，但规范里「静音、收起非核心、记录中断」只做了一半——被打断没有地方记，通知只有到点触发时才会看专注状态，设置里的「开始专注」开关也没有代码读它。v0.89 把这三处补齐，不改 25 分钟一轮与统计口径。

**三条决定**

1. **打断与放弃是两本账，按天记，不算完成轮次。** 新纯模块 `focusBreaks.ts`：`focus.breaks` 存 `{ "YYYY-M-D": { count, abandoned } }`，跟 `focus.history` 同口径按天、保留 90 天（`KEEP_DAYS`）。**暂停一次记 1 次打断**；同一轮里继续后又暂停不重复记（`pauseMarked` 在 `start()` / `finish()` / `giveUp()` 时复位）；**放弃记 1 轮放弃**，不算进 `rounds / minutes`。卡片 meta 与全屏底部今日行都显示当日两本账；统计面板柱子下方新增「打断与放弃」两格（今天 / 近 7 天）。
2. **专注在跑就挡下全部通知，停表就放开。** `notify.rs` 的 `push_full` 闸序改为：静音 → 非固定日程且静默时段 → **专注中**（`focus.state running=true && until>now`，固定日程 `ritual` 也挡，原因写「专注中 · HH:MM 后再问」）→ 非固定日程的「今天已提过 / 今日预算」。原来固定日程可以穿专注，现在不行；挡下的通知不耗预算、进「被挡下」列表次日或之后可查。暂停、放弃、跑完都写回 `running=false`，闸门立刻解除。
3. **「开始专注」触发开关真的生效：开着时进入全屏就起跑。** `enter()` 在本次调用真的从关变开（`opening`）且 `prefs.triggers.focus` 为真时调 `start()`；`toggleOverlay()` 走同一个 `enter()`。默认值仍是关（沿用 v0.48 起 `TRIGGERS` 的默认），关着时进入全屏只打开专注视图、不自动计时。设置里的说明文案改准确：「进入全屏专注即开始计时 · 跑着时挡下全部通知，暂停 / 放弃 / 跑完恢复」。

**实现与验证**

- 前端 `lib/focusBreaks.ts`（新，LF，28 项断言）：`BREAKS_KEY = "focus.breaks"`、`KEEP_DAYS = 90`、`BreakStat { count, abandoned }`、`BreakHistory = Record<string, BreakStat>`、`dayKey / parseDayKey / pruneBreaks / parseBreaks`、`breakTotals(history, days, now)` 返回 `{ count, abandoned, days, rounds, minutes }`；`node src/lib/focusBreaks.ts` 自测全过。
- 前端 `lib/focus.ts` 改动：`breaks` / `todayBreaks` / `canGiveUp`（跑着，或暂停且计时在半途 0 < left < 25:00，此时已跑了的那一段仍可放弃）/ `giveUp()`；`pause()` 只在 `running` 时记账并置 `pauseMarked`；`start()` / `finish()` 复位标记；`finish()` 仍只写 `focus.history` 与 `focus_day`；`meta` 今日有记录时是「今日 N 轮 · M 分钟 · 打断 X 次 · 放弃 Y 轮」。`window.__focus` 在 release 里也挂着 `{ left, running, rounds, minutes, history, breaks, overlay, reset, start, pause, giveUp, enter, leave }` 供验收探针与调试用。
- `cards/FocusCard.vue`：计时卡底部 `.row` 里主按钮旁新增幽灵按钮 `[data-focus="give-up"]`「放弃这一轮」（仅 `canGiveUp` 时出现），meta 加 `title` 全文；`components/FocusOverlay.vue`：底部 `.hint-acts` 里新增 `[data-focus="overlay-give-up"]`，下方 `span[data-focus-breaks]` 显示「今天被打断 N 次 · 放弃 M 轮」（有记录才显示）；`components/FocusStats.vue`：柱状图后新增 `div.fs-breaks[data-fs-breaks][data-today-count][data-today-abandoned]`「打断与放弃」两格 `.fb`（今天 / 近 7 天，0 时显示「没有」类空态；近 7 天格另有「N 天有记录 · 完成 R 轮」）。三格主数字口径不变（只算坐满的轮次）。
- `src-tauri/src/notify.rs`：`push_full` 闸序调整及新测试 `focus_holds_everything_including_rituals_and_releases_after`（原 `focus_holds_everything_but_rituals` 改为「专注中也挡固定日程」）；`notify::tests` 10 passed。`prefs.ts` `TRIGGERS` 里 `focus` 的说明文案更新。**未增删命令（`lib.rs` 的 `generate_handler!` 仍是 179 条）**。
- 六处版本号升 `0.89.0`（package.json / package-lock.json / tauri.conf.json / Cargo.toml / Cargo.lock 的 helm 条目 / `src/lib/ipc.ts`）；`vue-tsc --noEmit` 通过。
- 测试：`cargo test --lib` **346 passed; 0 failed**；`node src/lib/focusBreaks.ts` 28 项断言全过。
- 真机 CDP 验收（exe 0.89.0 + 真实 SQLite，干净库备份还原后）：**v1 逻辑/后端 47/47** —— 初态 25:00 未跑、无放弃按钮、卡片 meta「今天还没有专注」；`start()` 后 `focus.state running:true` 且 until 在未来，通知普通与固定日程都被挡（`held=true`、原因「专注中 · HH:MM 后再问」、不耗预算），等 1.3 秒后 `pause()` → 今天 count=1 abandoned=0、meta「今日 0 轮 · 打断 1 次」、落库 `focus.breaks[今天]`、`focus.state running:false`，暂停后两类通知都放开（普通耗 1 次预算）；继续再暂停仍只 1 次；`giveUp()` → 25:00 未跑、放弃累计到 1、按钮消失、meta 两本账都对；停着时 pause/giveUp 是空操作；放弃后新一轮暂停累计到 2；把 left 置 1 等它跑完 → rounds=1 minutes=25、meta「今日 1 轮 · 25 分钟 · 打断 2 次 · 放弃 1 轮」、`focus.history[今天]` 与 `focus_day` 更新、通知解除；完成后可再起新一轮；`triggers.focus` 关时进入全屏不自动跑且无放弃按钮；真点设置 → Agent 标签（触发开关在「Agent」页）「开始专注」行「开」→ `pref.v1.triggers.focus=true` 落库；再 `enter()` → 自动起跑 running=true 且 left 在走、覆盖层出现放弃按钮、通知被挡；真鼠标点全屏「放弃这一轮」→ 停表回 25:00、放弃累计到 2、仍留在全屏、今日行「今天被打断 2 次 · 放弃 2 轮」；全屏里开始后暂停 → 打断到 3，今日行同步；`Page.reload` 后从库读回 meta「今日 1 轮 · 25 分钟 · 打断 3 次 · 放弃 2 轮」。**v2 界面真点击 25/25** —— 主屏专注卡初始 25:00 / 「开始专注」/ 无放弃按钮；真点「开始专注」→ running、按钮变「暂停」、出现「放弃这一轮」，1.3 秒后计时确实在走；真点「暂停」→ 按钮变「继续」、meta「今日 0 轮 · 打断 1 次」、落库 count=1；真点「继续」再点「暂停」→ 仍 1 次；真点「放弃这一轮」→ 回 25:00、按钮回「开始专注」、放弃按钮消失、meta「今日 0 轮 · 打断 1 次 · 放弃 1 轮」、落库 abandoned=1、`focus.state running:false`；打开统计面板 → 标题「专注统计」、打断与放弃区今日 data 值 1/1、两格文案「1次打断 · 1轮放弃」、三格主数字仍「还没开始」、Esc 关闭；从卡片进「全屏」（`triggers.focus` 默认关）→ 不自动跑、按钮「开始 25 分钟 · 25:00」、今日行「今天被打断 1 次 · 放弃 1 轮」；真点全屏开始 → running、按钮「暂停这一轮 · MM:SS」、出现「放弃这一轮」；真点暂停 → 今日打断到 2、今日行同步；真点「放弃这一轮」（暂停在半途也可放弃）→ 停表回 25:00、放弃到 2、仍留在全屏、今日行「今天被打断 2 次 · 放弃 2 轮」、按钮回「开始 25 分钟」；Esc 退出全屏 → 卡片 meta「今日 0 轮 · 打断 2 次 · 放弃 2 轮」；再真点「全屏」进入、Esc 退出、统计与覆盖层都关。截图确认统计面板（柱状图下方「打断与放弃」两格）与全屏底部今日行排版正常、不遮挡。
- 限制（明确的口径）：① 只有真正的「暂停 / 放弃 / 跑完」写状态并解除通知闸门；退出全屏但计时仍在跑时，专注继续、通知仍被挡（不算打断）；② 同一轮里在多个暂停之间反复暂停只记 1 次打断，继续不算新一轮；③ 「放弃这一轮」只在跑着或暂停且计时在半途（0 < left < 25:00）时出现——还没开始或刚跑完时没有可放弃的；④ 打断 / 放弃账按天保留 90 天，只写本机 `settings`，不进通知、不进云同步以外的其它导出（随整份设置导出）；⑤ 通知的静音 / 静默时段先于专注判断：已静音或被静默拦下的还是显示原原因；⑥ 「开始专注」触发开关默认仍为关，开启后只在「进入全屏专注」时自动起跑，卡片上的「开始专注」按钮始终手动开始；⑦ 不记录打断发生在第几分钟、不做时段分布（沿用既有「不做」口径）。

---

## v0.88 云同步：端到端加密快照 · 任意同步目录 · PBKDF2-SHA256（60 万轮）+ XChaCha20-Poly1305 · 上传 / 拉取 / 错口令与篡改都如实报告

`PRODUCT.md` §P2 的「云同步（E2E 加密，可选）」一直没做：Helm 的数据只在本机。v0.88 先做**一版可选、可用的端到端加密快照同步**——不绑任何云厂商、不注册账号：设置 → 通用 → 云同步里填一个**已经由你把文件同步起来的目录**（OneDrive、iCloud Drive、坚果云盘、Dropbox 或 U 盘都行），再填一个**只用来加解密的口令**，点「上传」把整份数据（速记 / 待办 / 日程 / 记忆 / 文件夹 / 标签 / 速达 / 设置）导出、加壳、写进 `<同步目录>/helm-sync.helm`；在另一台机器填同一个目录、同一个口令点「拉取」就整份还原。

**三条决定**

1. **加密在文件离开本机之前完成，口令与明文都不上传、不落盘。** 新模块 `sync.rs`：口令经 `PBKDF2-HMAC-SHA256`、随机 16 字节盐、60 万轮派生出 32 字节密钥，`XChaCha20-Poly1305` 用随机 24 字节 nonce 与固定 AAD `helm-sync-v1` 加密整份导出 JSON；要进 `helm-sync.helm` 的只有信封元数据（format / version / kdf / rounds / salt / nonce / cipher / device / app_version / counts / ciphertext），**没有任何业务明文**；口令只经命令参数在内存里用一下，不写设置、不进日志。
2. **同步 = 「上传整份 / 拉取整份」，不做逐条合并。** 上传永远以本机当下数据为准（导出→加密→临时文件→改名覆盖，失败不会留下半截）；拉取用云端口令解开后走既有的 `settings::import`（v0.58 的整份替换：先自动留一份 `helm-safety-<时间>.zip` 安全快照，再在一个事务里换掉速记 / 待办 / 日历 / 记忆 / 文件夹 / 标签 / 速达 / 设置），随后把本机的 `sync.dir` 写回，避免被对方机器的同步目录设置带跑；设置项 `sync.dir`（空 = 默认 `<数据目录>/sync`，支持相对目录与 `file://` 之外的本地路径）、`sync.last`（最近一次回执：action / at / bytes / created_at / device / counts / safety）。
3. **错了就明确说错，并且不动数据。** 口令为空 / 少于 4 个字符在写任何文件之前就拒；同步目录里没有 `helm-sync.helm` 报「同步目录里还没有云端快照——先在有一份数据的机器上点『上传』」；错口令、密文被改、轮数被改都因认证标签对不上报同一句「口令不对，或者云端的这份文件坏了（解密校验没通过）」，且本机数据一条不动；目录里的文件不是合法信封时 `sync_state` 回 `problem` 而不让设置页报错。

**实现与验证**

- 后端新模块 `src-tauri/src/sync.rs`（LF）：常量 `KEY_DIR="sync.dir"` / `KEY_LAST="sync.last"` / `FILE_NAME="helm-sync.helm"` / `FORMAT="helm-sync"` / `VERSION=1` / `KDF="pbkdf2-sha256"` / `CIPHER="xchacha20poly1305"` / `ROUNDS=600_000` / `PASS_MIN=4`；`seal` / `open` / `peek` / `state` / `set_dir` / `push` / `pull`；目录最长 400 字、不能换行。依赖加 `pbkdf2 0.12`（hmac）、`chacha20poly1305 0.10`、`base64 0.22`（`sha2 0.10` 已有）。
- 命令：`sync_state`、`sync_set_dir（dir）`、`sync_push（pass）`、`sync_pull（pass；成功后 `agent::ping(app, 0)` 让各面板刷新）`；`lib.rs` 注册后命令 **175 → 179**。Rust 单测 `sync::tests` 4 个（seal/open 往返与错口令 / 篡改密文 / 篡改轮数 / 两次密文不同 / 短口令拒；push 只写密文且 state 不需口令、删文件后 remote 空；pull 替换本机数据 + 保留 sync.dir + 留 safety 快照 + 错口令不动数据；默认目录与校验）；**`cargo test --lib` 346 passed; 0 failed**。
- 前端 `SettingsView.vue` 通用页在「更新」段之后新增 `section[data-sync-settings]`「云同步」：当前解析到的实际目录（`data-sync=resolved`）、同步目录输入框 `[data-sync=dir]` + 保存（无改动时禁用；空值 = 恢复默认，toast 分别「同步目录已保存」/「已恢复默认同步目录（数据目录下的 sync）」）、云端快照信息（`data-sync=remote` 设备 / 时间 / 字节 / 版本，或 `remote-empty` / `problem`）与条数摘要（`data-sync=counts`）、口令输入框 `[data-sync=pass]`（`type=password`、不保存）+「上传」「拉取」按钮（忙碌时文案变「上传中…」「拉取中…」）、最近一次同步回执（`data-sync=last`：上传 N 字节 / 从哪台设备何时上传的快照 / 还没同步过）与拉取前的安全快照名（`data-sync=safety`）；错误红字 `span.bad[data-sync=err]`。`ipc.ts` mock 补 4 条命令（浏览器预览里是内存假状态）；`i18n.ts` zh / en 各加 27 条「云同步」词条（**291 → 320 条**，自测 48 项断言全过）。
- 六处版本号升 `0.88.0`；`vue-tsc --noEmit` 通过。
- 真机 CDP 验收（最终 exe `0.88.0` + 真实 SQLite，干净库备份还原后）：**v1 后端 45/45** —— 初值 dir 空 / resolved 默认 `<数据目录>/sync` / remote·last·problem 全空 / app_info 0.88.0；空目录拉取报「还没有云端快照」；保存目录回显并落库 `sync.dir`、超长 / 换行被拒；空口令与 3 字口令被拒且不产生文件；上传后 `helm-sync.helm` 是 JSON 信封（format `helm-sync`、version 1、kdf `pbkdf2-sha256`、rounds 600000、cipher `xchacha20poly1305`、有 salt / nonce / ciphertext），文件文本里查不到任何速记标题 / 正文 / 待办标题与口令，device 非空、app_version 0.88.0、counts.notes 12 / todos 11 / events 9、`state.remote.bytes` 与文件实际大小一致、无 `.tmp` 残留、`state()` 不需口令回相同 remote；错口令报「口令不对」；上传后新写一条笔记再正确拉取 → `last.action=pull`、`last.safety` 指向的 `helm-safety-*.zip` 确实在 `backups/` 里、临时笔记消失（回到云端 12 条）、`sync.dir` 保留、回执带创建者设备与创建时间；再拉幂等；密文改一个字符 → 报口令不对 / 文件坏了且本机仍 12 条；目录里放坏文件 → `state.problem` 有值、remote 为 null，拉取报「不是 Helm 同步信封」；重新上传清掉 problem；清空目录回默认（`sync.dir` 落库空串、remote 空）；相对目录解析到数据目录下。**v2 界面 41/41** —— 侧栏点「设置」打开、点「通用」页签出现 `[data-sync-settings]`、标题「云同步」；真输入共享目录 → 保存按钮从禁用变可点 → 真鼠标点击 → toast「同步目录已保存」、`sync.dir` 落库、按钮回禁用、resolved 行显示实际目录；无快照时显示「目录里还没有加密快照」；不填口令点上传 → 红字「先填同步口令」+ toast 以「上传失败：」开头；输 3 字口令 → 红字「至少 4 个字符」、口令框是 password；输正确口令再点上传 → toast「已上传并加密 · N 字节」、云端快照行显示「上传 · N 字节 · v0.88.0」、条数行「12 条速记 · 11 条待办 · 9 个日程…」、回执行「上传了 N 字节」、「同步文件真的落在共享目录」、红字清掉；错口令点拉取 → toast「拉取失败：…口令不对…」、红字「口令不对，或者云端的这份文件坏了」、本机仍 12 条；新建一条临时笔记（12 → 13 条）后正确口令拉取 → toast「已从云端恢复 · 12 条速记（拉取前的数据已留安全快照）」、本机回到 12 条、临时笔记消失、回执行「拉取了 … 上传的快照」+ 显示拉取前 `helm-safety-…zip` 名、红字清掉；清空目录保存 → toast「已恢复默认同步目录（数据目录下的 sync）」、`sync.dir` 空串、默认目录无快照回空态；真点 English → 标题「Cloud sync」、按钮 Upload / Pull、说明「Encrypt the whole data set…」，点回简体中文标题回「云同步」。截图确认 `settings → 通用` 底部「云同步」段（当前版本 v0.88.0 的更新段下方）排版正常、不遮挡。
- 限制（明确的口径）：① **不做逐条合并 / 冲突解决**，两端都改过时后拉的一方整份覆盖先改的一方（先拉的一方数据还在拉取前的安全快照里，可回滚）；② 拉取会恢复快照里的**应用设置**（键位、偏好、`update.feed` 等），只把本机 `sync.dir` 写回；③ 不做自动 / 定时同步，每次手动点上传或拉取；④ 快照不含剪贴板历史、图标缓存、任务历史、贴图与技能文件（与 v0.56 全部数据导出同口径：速记 / 待办 / 日历 / 记忆 / 文件夹 / 标签 / 速达 / 布局 / 设置）；⑤ 拉取后各面板刷新靠 `agent::ping` 广播，正在编辑的草稿可能被覆盖（建议先保存 / 离开编辑）；⑥ 没有内建 WebDAV / S3 客户端——云盘客户端负责把同步目录里的 `helm-sync.helm` 带到别的机器；⑦ 口令忘了无法找回（不存任何提示，只能换口令重新上传）；⑧ `sync.rs` 的 `device_name` 取 `COMPUTERNAME`，仅用于回执显示、不是认证。

---

## v0.87 多语言：简体中文 / English 两档 · 立即切换不重启 · 外壳 / 命令面板 / 设置通用页

`PRODUCT.md` §P2 的「多语言」一直没做：整个界面写死中文，英文用户只能凑合。v0.87 先做**一版真正能用的双语**——外壳（标题栏 / 模型胶囊 / 侧栏 / 底部 Dock）、**命令面板全文**（含快捷录入的英文触发词）、**设置 → 通用页**（启动 / 键盘 / 外观 / 通知 / 更新）全部双语，默认简体中文；外观第一条多出「界面语言 · Language」，点一下立刻整页换语言，**不重启**，偏好落在 `pref.v1.locale`。

**三条决定**

1. **语言是偏好的一等字段，不是环境变量。** `pref.v1.locale` 存 `"zh-CN"` 或 `"en-US"`（缺省 / 不认识的值一律归一成 `zh-CN`，旧库升级不用迁移）；`setPref("locale", …)` 改完调 `setLocale()`，Vue 的响应式让所有用到 `t()` 的地方同帧重渲染，不刷新页面、不丢草稿；
2. **词条集中在一张表里，两种语言同一套键。** `src/lib/i18n.ts`：274 → **291 条**词条（zh / en 各一份），`t(key, params?)` 做 `{name}` 占位替换，缺键回退到中文再回退到键名本身；文件自带 48 项断言（两种语言键集合完全一致、占位符两边一一对应、没有空串、英文表里没有漏翻的汉字）；
3. **这一版只翻「外壳 + 命令面板 + 设置通用页」，其余页保持中文照常可用。** 权限 / Agent / MCP / 数据三页正文与各个业务视图（速记、待办、日历…）的正文还没翻——不是漏了，是明确的范围切片：先把「切得动、记得住、面板能用」打通，后续版本再逐页铺开。英文界面下**中文触发词照样认**（「加一条 …」「记一条 …」两种语言环境都生效），英文界面另认 `Add …` / `Note …` 等英文触发词。

**实现与验证**

- 前端 `src/lib/i18n.ts`：`Locale = "zh-CN" | "en-US"`、`LOCALES`（自带 `label` / `sub`）、`i18n = reactive({ locale })`、`isEn()`、`setLocale(code)`、`t(key, params?)`；zh 表 274 条原有词条 + 17 条 `st.t.*` toast 词条；英文表覆盖 `tb.* / mp.* / nav.* / st.* / cp.*`；`node src/lib/i18n.ts` 输出「全部自测通过（48 项断言 · 291 条词条）」。
- 前端 `src/lib/prefs.ts`：`Prefs` 加 `locale` 字段（`DEFAULT.locale = "zh-CN"`，`loadPrefs` 归一，`setPref("locale", …)` 调 `setLocale`，`writeNow` 原样保留不认识的字段）。
- 前端 `src/lib/winFrame.ts`：`shortMonitor(name, en?)` / `frameSummary(saved, en?)` 给英文界面出英文摘要（「Fullscreen · DISPLAY1」「Last on DISPLAY1 · work area … · window … · Next launch still starts fullscreen …」），默认参数仍中文，42 项断言不变。
- 前端 `src/lib/quickAdd.ts`：新增 `QUICK_TRIGGERS_EN`（9 个：待办 `add a todo / add todo / add task / new todo / add`，速记 `note a note / add note / new note / note`）与 `parseQuickEn(raw)`（前缀匹配、长的优先、触发词后必须是分隔符）；`parseQuick` 中文 14 个触发词不动；自测 46 → **57 项断言**。
- 外壳组件：`TitleBar.vue`（截图 / 键盘表 / 通知 / 全屏 / 最小化 / 退出 的 title 与 aria）、`ModelPill.vue`（未连接 / 没 Key / 没测 / 没配置 / 已连接 · N ms）、`Sidebar.vue`（12 个导航项、展开 / 收起、『命令面板』）、`Dock.vue`、`App.vue`（关闭态等）全部改走 `t()`。
- `CommandPalette.vue`：占位符、九档范围、提示行、空态、快捷录入预告（`Add to-do “…”` / `Save note “…”`）、toast（`Added to-do “…”` / `Saved note “…”`）、`> @ #` 范围前缀（英文界面「Scope · Actions」）、事件图标（英文 `E`）全部双语；快捷录入中文触发词两种语言都认，英文触发词只在英文界面认。
- `SettingsView.vue`（通用页）：页签、`aria-label`、头部 meta、页脚快捷键提示、启动 / 键盘 / 外观（含新增 `data-lang-row`）/ 通知 / 更新 五段的标题、每行标题与说明、按钮文案、toast 全部双语；底部页脚「Applies immediately · stored on this PC only」「deny > allow > ask > default」同步双语；窗口记忆摘要按当前语言重算；更新结果的 `note` 来自后端仍为中文（后端文案不在本版翻译范围）。
- 六处版本号升 `0.87.0`；`vue-tsc --noEmit` 通过；Rust 未改（命令仍 175，`cargo test --lib` 342 passed 沿用）。
- 真机 CDP 验收（最终 exe + 真实 SQLite，干净库备份还原后）：**v1 界面 58/58** —— 默认中文外壳 / 标题栏 / 设置页签与通用页五段逐项核对；点 English 后侧栏 12 项、标题栏 6 个按钮 title、设置页签与 `aria-label`、通用页五段 h5 与 25 个行标题、语言行「Now English」、主题行、页脚全部英文，`pref.v1.locale === "en-US"` 落库且其它偏好字段一个不少；命令面板占位符 / 九档 / 提示行 / 动作结果（Open Notes / Open Settings / Open Clips / Go home）全英文；`Add buy milk` 预告「Add to-do “buy milk”」→ 回车 toast「Added to-do “buy milk”」且待办真落库；`Note hello world` 预告「Save note “hello world”」→ toast「Saved note “hello world”」且速记真落库；英文界面下「加一条 买牛奶」照样预告英文「Add to-do “买牛奶”」、toast「Added to-do “买牛奶”」、落库中文标题正确；切回中文后侧栏 / 通用页 / 语言行全恢复中文，中文触发词「记一条 今晚复盘」toast「已记下速记「今晚复盘」」落库。**v2 持久化 22/22** —— v2a 真点击切 English 后 5 项（导航、DB、其它偏好保留、Esc 关闭）；v2b 重启不还原数据库：启动即英文（侧栏 12 项、标题栏、命令面板页脚、设置页签与通用页、语言行「Now English」），切主题 Light → locale 仍 `en-US`、导航仍英文，切回 Dark 再切回中文，`pref.v1.locale` 与 `theme` 均正确持久化（16/16）。
- 限制：只翻到「外壳 + 命令面板 + 设置通用页」，权限 / Agent / MCP / 数据四页正文与各业务视图正文仍是中文；后端返回的 `note`（如更新结果、全局键错误原因）与数据库里的旧数据不翻；英文触发词不含到期 / 优先级解析差异（与中文共用同一 `parseTodo`）；`DESIGN.md` / `TOOL` 类文档未翻。

---


## v0.86 Agent 流式回话：SSE 逐行 · 只报进度不写半句 · 有内容就不再误判超时

`docs/ARCHITECTURE.md` §8 早就写着「协议：OpenAI 兼容 `POST /chat/completions`，`stream:true`，SSE 逐行」，可真身里的 `llm.rs` 一直是非流式的同步调用——模型要想完一整轮才一次性回来，慢一点的模型在 15 秒就会被「等太久了」判超时，用户也看不出它到底是在想还是已经断了。v0.86 把主循环换成真正的 SSE 流式：**边收边报进度（正在思考 / 正在回话 / 正在拟调用，已收到多少字）→ 整段回话完整后一次写进时间线 → 只要还有新内容进来，等待截止就往后推**。

**三条决定**

1. **流式只报进度，不把半句话写进时间线。** `DESIGN.md` §14.5 明确「不使用打字机效果」：时间线展示的是「做了什么」，不是逐字蹦字。所以流式期间卡片 / 抽屉只多一条轻量进度（`正在回话 · 已收到 N 字`，可细分「正文 N 字 · 思考 M 字 · 参数 K 字」），事件表里不落任何半成品；回话完整后照旧一次性落 `thought`（调工具前带的那句）/ `result`（最终回话）/ `tool`（工具参数拼完整才执行）。
2. **有内容在进来就不算「等待中」，等待截止按新内容滑动。** 原来 `chat_wait` 只等固定 15 秒；现在每收到一帧新的可见内容（正文、思考或工具参数计数变大），`live_tick` 就把该任务的等待截止推到「此刻 + 15 秒」（只往后、不往前，重复帧不延）。于是 12 秒才吐首段的慢模型一到首段就摘掉琥珀等待块、转入「正在回话」，超过旧 15 秒上限也继续收；只有连着 15 秒没有任何新内容才判 TIMEOUT 走老失败态。请求本身另有 90 秒硬顶（`LLM_TIMEOUT`）。
3. **SSE 是主路径，但普通 JSON 照样认；子代理子循环保持非流式。** 服务端不管 `stream:true` 仍回 `application/json` 时直接按整包解析；有些代理把整包 JSON 分几行吐出来，也能在首帧前攒起来兜底。子代理的 `sub_loop_core` 仍走同步 `llm::chat`（子任务不在主时间线上逐帧汇报，暂不需要流式）。

**实现与验证**

- 后端 `src-tauri/src/llm.rs`：新增 `Tick { content_chars, reasoning_chars, tool_chars }`（`visible()`：任一 > 0）与 `pub fn chat_stream(base_url, model, key, messages, tools, timeout, cancel: &AtomicBool, on_tick: &mut dyn FnMut(Tick)) -> Result<Reply, String>`。请求体在 `chat` 的基础上加 `"stream": true` 与 `"stream_options": {"include_usage": true}`，`Accept: text/event-stream, application/json`。响应是 `text/event-stream` 时用 `BufReader` 逐行读：空行 / `:` 注释 / `event:` / `id:` / `retry:` 跳过；`data:` 后是 `[DONE]` 就收尾；每帧 JSON 的 `choices[0].delta` 里 `content` 追加正文、`reasoning_content`（或 `reasoning`）追加思考；`tool_calls` 按 `index` 入表，`id` 非空即认、`name` 分片拼接、`arguments` 字符串直接追加；末帧 `usage` 里的 `prompt_tokens / completion_tokens` 取真值，服务端没给（全 0）就按字符数粗估（`estimate_usage`，至少 1）。每帧算一次 `Tick`，变了就回调 `on_tick`。`delta` 上 `finish_reason` 非空记 `finish`。错误口径：帧不是 JSON →「模型流的不是 JSON：…」；帧里 `error.message` 非空 →「模型流里报错：…」；读超时 →「读模型流超时了：…」；其它读错 →「模型流断了：…」；一帧都没收到 →「模型流断了：一个字都没回」；没有正文也没有工具调用 →「模型流断了：没收到任何内容」或「…回了空内容（finish_reason=…）」；`cancel` 为真时每行前检查并返回「已中断」。`chat`（非流式）与 `Reply / Call` 结构不变，仅把整包解析抽成 `parse_reply` 共用。`llm.rs` 测试 2 → 6 个（新增 `stream_accumulates_content_reasoning_usage_and_marks_ticks`、`stream_merges_tool_call_fragments_by_index_and_reports_tool_chars`、`json_response_is_accepted_even_when_stream_was_requested`、`stream_error_frame_empty_stream_and_cancel_are_errors`；用本地一次性 TCP 假服务端 `one_shot` 驱动）。
- 后端 `src-tauri/src/agent.rs`：`Agent` 新增 `live: Mutex<HashMap<i64, Live>>` 与 `live_seq`（`Live { gen, started, tick, first_at }`）；`live_begin / live_tick / live_clear` 按等待代号 `gen` 隔离，过期帧不串台；`pub fn live(task_id) -> Option<LiveInfo>` 返回 `LiveInfo { elapsed_ms, content_chars, reasoning_chars, tool_chars, streamed, started_at }`，`Detail` 多一个 `live: Option<LiveInfo>`。`wait_core` 在原来的等待循环里顺带排空 Tick 通道（含 `Got` 返回前再排一次，避免最后一帧丢）、写 live 表并 `ping`；`chat_wait` 改为起线程跑 `chat_stream`，`cancel_wait` 同时清 `waiting` 与 `live`。新测试 2 个：`v086_live_progress_is_scoped_to_one_wait_and_extends_deadline_on_first_visible_tick`、`v086_wait_core_drains_progress_ticks_into_live_table`。`commands.rs` 的 `agent_detail` 把 `agent.live(id)` 填进返回值（命令总数不变，仍 175）。`cargo test --lib` **342 passed**（v0.85 的 336 + llm 流式净增 4 + agent live 2）。
- 前端 `src/lib/failInfo.ts`：新增 `StreamLive / StreamView { active, chars, label, text, short }` 与 `streamView(live)`：`live` 为空或 `streamed` 为假 → 不显示；标签优先级 `tool_chars > 0` →「正在拟调用」，否则 `content_chars > 0` →「正在回话」，否则「正在思考」；`text` 形如「已收到 正文 5 字 · 思考 15 字 · 回话完整后一次写进时间线」；`short` 形如「正在回话 · 已收到 N 字」。自测 188 → **201 项断言**。
- 前端 `AgentCard.vue`：`stream` 计算移到 `isWaitingRun` 之前，`isWaitingRun = running && waitElapsedMs >= WAIT_AFTER_MS && !stream.active`——有内容在进来时琥珀等待块（「等待中 · RUNNING · 再等等 / 中断」）让位给青柠色进度：状态章走 `stream.label` 并带 `.live` 类、`.run.live` 浅青柠底、`.live-note` 显示 `stream.text`；首段到达前（8 秒未回）照旧出等待块，首段一到立即切过去。`AgentDrawer.vue`：头部 `.lv-head[data-live-head]` 在运行且 `stream.active` 时显示 `stream.short`，任务块内 `.live-note[data-live][data-live-chars]` 展示 `stream.text`，`.task.live` 描边与呼吸点；等待块描述在流式时改用 `stream.short + ' · 它还在回来，先别点重试'`。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite，干净库备份还原后，用本地假 OpenAI 端点 `127.0.0.1:18771` 按剧本发 SSE，`model_set` 改 base_url 保留 Key）：**v1 卡片 34/34** —— A 正文分片逐字累积、8 秒前不误报等待；B 工具调用参数分片（`reasoning + tool_calls` 同帧，参数拼完整才执行，待办真的写进列表）；C 12 秒才吐首段的慢模型：12.1s 由等待态转「正在回话」、超过旧 15s 上限仍在流、最终整段落进时间线；D 纯思考流（`已收到 思考 N 字`、标签「正在思考」）；E 流式中点「停下这一步」：live 立刻清空、转 handoff、之后迟到帧不覆盖、恢复条「接着做」能跑完整段回话；F 服务端忽略 `stream` 直接回整包 JSON：照常完成；G 17 秒迟到：约 8.4s 出 RUNNING 等待块（秒数递增）、约 15s 转失败块「TIMEOUT · 等太久了」+「接着做 / 不用了」，17s 迟到不覆盖 failed，点「接着做」第二轮快速完成。**v2 抽屉 40/40** —— H 正文分段时抽屉头部「正在处理 | 正在回话 · 已收到 N 字」、`.live-note` 字数递增、`.task.live`；I 工具分片时标签「正在拟调用」、时间线在参数拼完前不出现 tool 事件；M 12s 慢模型：8s 时抽屉头部「正在处理 | 等待中 · 已等 Ns」与 `.task.waiting`，12s 后转 live、15s 后仍在流；J 流式中点抽屉「停下这一步」→ `live=null`、头部「停住了 · 等你接着做」、恢复条出现、卡片同步停住了、迟到帧不覆盖、点恢复条「接着做」→ 重跑并 done；K 17s 超时 → 抽屉点「不用了」→ 失败块收起、恢复条副行「这一步没成 · 已完成 N 步，不用重来 · 还能接着做 …」、点「接着做」第二轮完成。合计 **74 项全过**。
- 产物（最终构建）：`helm/Helm.exe` 13280768 B sha256 `5ABDB6BE85E1B4FC7DA2ED4BB88EB27FE147C60268E6E5499BAA8B09A40E8C45`；`helm/Helm_0.86.0_arm64-setup.exe` 3926483 B sha256 `01B8299BEAD7321887B2DB0853C137B92B0211189195CD8F05EA1A1EA32DE3D4`（与 `target/release` 一致）。

**已知限制** 流式期间只报字数与阶段，**半句话不进时间线**（回话完整才落一条）；流到一半若连着 15 秒没有任何新内容，仍按 TIMEOUT 收尾，已收到的半段不落库；仅主循环流式，子代理子循环仍是同步 `llm::chat`；工具调用的参数分片只计入「参数 N 字」，拼完整才执行；服务端不回 `usage` 时 token 数是按字符粗估；流式回话不会把旧 `waiting` 的「再等等」上限（60 秒）拉长，那段封顶只管尚未吐出任何内容时的等待，一旦有内容进来就改由 15 秒滑窗决定；超时失败后卡片与抽屉的「不用了」各自独立（`failHidden` 是组件局部状态，抽屉点「不用了」不会让卡片同时收起失败块，需在卡片上再点一次）。

---

## v0.85 自动更新：签名清单 + 安装包校验

`docs/PRODUCT.md` P2 第一条「自动更新（签名清单 + 增量）」。此前 Helm 没有任何更新通道：要知道有没有新版只能回仓库看；也没有任何机制能确认一份「更新清单」是不是自己人签的。v0.85 先做最小可用的切片：**Ed25519 签名清单 → 三段数字比较版本 → 下载安装包并复核 SHA-256**，装由用户双击安装包完成。

**三条决定**

1. **不引 `tauri-plugin-updater`，自己写一个 400 行的 `updates.rs`。** 插件默认走「替换正在运行的 exe」，而 NSIS 安装目录里的 exe 锁着，替换不可靠；干脆拆成纯逻辑 + 三条命令：`update_state`（只读）、`update_set_feed(feed)`（存清单地址）、`update_check`（拉清单 → 验签 → 比版本 → 有新版则下载）。下载到 `<数据目录>/updates/Helm_<版本>_arm64-setup.exe`，校验通过后状态里给出 `path`，界面写「双击安装」。没有增量更新，每次是完整安装包。
2. **签名 + 校验和两道闸，缺一不可。** 清单是五行 UTF-8 正文 + 末尾一行 `签名: <128 位 hex>`；参与签名的是正文五行的规范字节（含末行换行）。内置 Ed25519 公钥（`ed25519-dalek`，`verify_strict`）验签通过才解析正文：第一行必须是 `Helm 更新清单 v1`、应用名必须是 `Helm`、sha256 必须 64 位 hex。下载安装包后实算 SHA-256 与清单比，不符就删掉目标文件并报「安装包校验对不上：清单写 …，下下来的是 …」；通过则先写 `.part` 再 rename，不留半成品。
3. **地址写什么就取什么：本地路径 / `file://` / `http(s)://` 都行，界面如实显示结果。** `fetch(url, timeout)` 用 `ureq` + `native-tls` 取 http(s)，本地路径直接读文件；读清单超时 15 秒、下载安装包 180 秒、响应上限 64 MiB。设置 → 通用页新增「更新」区块：当前版本 `v0.85.0`、清单地址输入框 + 保存 + 检查更新；结果显示红字错误或一句 note，下载成功后列出本地路径、字节数与 SHA-256 短码。清单地址存 `settings["update.feed"]`，重开设置回填。

**实现与验证**

- 后端：新模块 `src-tauri/src/updates.rs`（LF，402 行）：常量 `KEY_FEED = "update.feed"`、`PUBKEY_HEX`、`MANIFEST_PREFIX`；结构 `Manifest { name, version, url, sha256 }`、`UpdateState { feed, current, latest, url, sha256, available, downloaded, path, bytes, checked_at, note }`；函数 `manifest_bytes / split_signed / hex_to_bytes / to_hex / verify_manifest / parse_manifest / parse_version / is_newer / sha256_hex / fetch / check / download / run / feed_set / state`。`run(db)` = `check` 后有新版才 `download`。`Cargo.toml` 加 `ed25519-dalek = { version = "2", default-features = false, features = ["fast", "std"] }` 与 `sha2 = "0.10"`（先试 ring 0.17，本机 cc 找不到 clang 编不过，换纯 Rust fiat 后端的 ed25519-dalek；`Cargo.lock` 随之更新）。`lib.rs` 加 `mod updates;`、`generate_handler!` 注册三条新命令（172 → **175**）；`commands.rs` 加 `update_state / update_set_feed / update_check`。6 个单测：`version_compare_is_numeric_not_lexical`、`signed_manifest_round_trips_and_rejects_tampering`、`fetch_local_file_round_trips_and_missing_is_clear`、`run_end_to_end_with_signed_feed_and_checksum`、`tampered_package_is_rejected_and_not_left_behind`、`older_feed_reports_up_to_date_without_download`。`cargo test --lib` **336 passed**（原 330 + 6）。
- 前端：`SettingsView.vue` 通用页通知 section 之后加 `section[data-update-settings]`（h5「更新」、`code.hk-code` 当前版本 `v{{ appVersion }}`、`input.updin[data-upd=feed]`、`button[data-upd=save]` 保存、`button[data-upd=check]` 检查更新、`div.row[data-upd-result]` 内 `span[data-upd=err].bad` / `span[data-upd=note]` / `span[data-upd=path]`）；script 加 `UpdateStateView`、`upd / updFeed / updBusy / updErr / updLoaded`、`updFeedDirty`、`loadUpdate / checkUpdate / saveUpdateFeed`，`onMounted` 调 `loadUpdate()`；CSS 加 `.updedit / .updin`。`ipc.ts` 加 `update_state / update_set_feed / update_check` 三个 mock。`vue-tsc --noEmit` 通过；版本六文件升 0.85.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、ipc.ts）。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite，干净库备份还原后测试，清单用 Node `node:crypto` 按开发密钥签）：**v1 后端 38/38** —— 初值（feed 空、current `0.85.0`）；未配置报「还没配置清单地址——去 设置 → 通用 → 更新 填一个」；本地清单新版 `9.9.9` → 下载到 `%APPDATA%\Helm\updates\Helm_9.9.9_arm64-setup.exe`，字节与 SHA-256 与源一致、无 `.part` 残留、`update.feed` 落库；HTTP 清单 + HTTP 包走 node 本地服务器往返、404 与 `file://` 地址各自正确；同版本报「已是最新（0.85.0）」不下载；旧版本不下载；`v1.0` 被当作新版并落到 `Helm_v1.0_arm64-setup.exe`；篡改正文 / 坏签名 →「清单签名对不上」、缺签名行、应用名不对、坏 sha 字段、坏版本号、文件不存在各自报错，CRLF 写出的清单能通过；安装包 SHA 不符 →「安装包校验对不上：清单写 …，下下来的是 …」且 `updates/` 不留坏文件；清空 / 重设清单地址。**v2 设置页真点击 32/32** —— 通用页出现更新区块与版本 `v0.85.0`、空态提示、保存按钮随输入启用 / 禁用、保存 toast「清单地址已保存」/「已清掉清单地址」/「检查更新失败：…」、未配置红字提示、下载结果 note「已下载并校验 9.9.9（… 字节）· 双击安装」+ 路径行 + SHA 短码、toast、标题旁「清单：v9.9.9」、同版本「已是最新（0.85.0）」、篡改红字、`Page.reload` 后清单地址与当前版本回填。
- 产物（最终构建）：`helm/Helm.exe` 13241856 B sha256 `CBE59A772FB8708D211987ADAF1430D4ADBE9533CE9F53227A72B29593E56A5A`；`helm/Helm_0.85.0_arm64-setup.exe` 3915647 B sha256 `ED68815E2254BFFC7D9BFDB9046F737682479377563AB12FB9C470DE5B83784A`（与 `target/release` 一致）；安装包文件名 `Helm_0.85.0_arm64-setup.exe`。

**已知限制** 清单签名用的是**开发用密钥对**：公钥 `aba915a9…eebf` 编译进 exe，对应的 32 字节私钥种子写在 `updates.rs` 测试与 `docs/UPDATE.md` 里（公开的），只适合本地验收；正式发版前应换一把不在仓库里的钥匙重编（旧版本 exe 只认旧公钥）。安装包不自替换也不自动运行，只下载到 `updates/` 等用户双击；没有增量更新（PRODUCT 里的「增量」未做）；只做版本号三段数字比较，忽略 `-beta` 等预签名尾巴；下载不续传、不并行，超大安装包整份读进内存；没有定时 / 启动时自动检查，必须手动点「检查更新」；https 走系统 native-tls，未做自定义证书；`file://` 只按 `file://<路径>` 取，不做 URL 解码。

---

## v0.84 托盘与全局呼出收口 · 托盘菜单加「开机启动」勾选、全局呼出 Ctrl+Shift+Space 可在设置里真开关并如实显示状态，设置页 / 托盘 / 注册表三处同源

`docs/PRODUCT.md` §3 把「全局快捷键：Ctrl+Shift+Space 呼出，Ctrl+K 命令」「设置：主题、快捷键、数据目录、开机启动」「托盘 + 单实例」列在 P0；`docs/ARCHITECTURE.md` §3.3 要求托盘菜单有「显示 / 退出 / 开机启动开关」、全局键唤出与收起。真身此前：`lib.rs` 用 `Builder::with_shortcut` 在启动时一次固定注册 Ctrl+Shift+Space（注册失败 `expect` 直接 panic，也关不掉、查不到是否生效）；托盘只有「显示 Helm / 隐藏 / 退出」三项，没有开机启动开关；设置 → 通用页的「全局呼出」是写死的一行静态文字，不反映真实注册状态；开机启动只能从设置页改，托盘勾选状态无从得知。

**三条决定**

1. **呼出键从启动期固定注册改为运行时可开关，失败不拖垮启动。** 新模块 `src-tauri/src/hotkeys.rs`：`HotkeyState { global_registered, global_enabled, global_error, global_shortcut, snip_registered, snip_shortcut, paste_registered, paste_shortcut, autostart }`；偏好存 `settings["hotkey.global"]`（缺省或非 `0` 即开）。`set_global(app, on)` 先写偏好：开 → `try_register`（已注册先撤销，再 `on_shortcut(sc, Pressed → toggle_window)`），注册失败把原因写进进程内的 `Hotkeys.error` 并返回 `Err`（偏好仍留在开，下次启动重试）；关 → `unregister` 成功清错。`boot(app, db)` 启动时按偏好注册，失败只 `eprintln!` 不再 panic。截图 `Ctrl+Shift+A` 与快速粘贴 `Ctrl+Shift+V` 仍在 Builder 里固定注册，不受这个开关影响。
2. **托盘的「开机启动」是一个真勾选项，与设置页、注册表同一份真相。** 新模块 `src-tauri/src/tray.rs`：`TrayHandles { menu, autostart: CheckMenuItem }`，托盘菜单变为 5 项（显示 Helm / 隐藏 / 分隔线 / 开机启动 ✓ / 退出）。`apply_autostart(app, on)` 调 `settings::set_autostart(on)` 写 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Helm`，成功后同步勾选、`set_tooltip`（开 → 「Helm · 开机启动已开」，关 → 「Helm」）并 `emit("hotkey")` 让设置页即时刷新；写失败原样返回 `Err`、不改勾选。`menu_action` 处理 show（还原最小化 + `show` + `set_focus`）/ hide / autostart（翻转当前注册表值）/ quit（`snip::mark_exiting()` 后 `app.exit(0)`）；左键单击图标切换窗口沿用原实现。
3. **状态可查、设置页只说真话。** `commands.rs` 新增 `tray_state`（托盘是否存在、tooltip、菜单各项 id / 文案 / kind / checked）、`tray_menu(id)`（触发菜单动作）、`hotkey_state`、`hotkey_set_global(on)`；`autostart_set` 改接 `app: AppHandle` 并委托 `tray::apply_autostart`，命令总数 168 → **172**。`SettingsView.vue` 通用页：「开机启动」开关成功后顺手刷新托盘行；原来写死的「全局呼出」换成真实状态行（`data-hotkey-row`：已生效「在任何界面按一下，显示 / 收起 Helm」/ 已关「按 Ctrl+Shift+Space 不会唤出（截图 / 快速粘贴不受影响）」/ 被占用时显示 `global_error`）+ 开 / 关按钮；新增托盘行（`data-tray-row`：图标在否、悬停文字、菜单项数、开机启动 ✓）与「另外两把键」行；监听 `hotkey` 事件刷新两行。`ipc.ts` mock 补四命令，版本六文件升 0.84.0。

**实现与验证**

- 后端：新增 `src-tauri/src/hotkeys.rs`（`KEY_GLOBAL / GLOBAL_LABEL / GLOBAL_LABEL_PLUS / SNIP_LABEL / PASTE_LABEL`、`global_sc / snip_sc / paste_sc`、`enabled / occupied_msg / HotkeyState / Hotkeys / state / try_register / set_global / boot`，4 个单测：`global_switch_defaults_on_and_only_zero_turns_it_off`、`hotkey_state_serialises_to_the_shape_the_settings_page_reads`、`shortcut_ids_match_plugin_registration_and_labels_are_human`、`occupied_message_keeps_the_original_error_and_clears`）与 `src-tauri/src/tray.rs`（`TrayHandles / TrayItem / TrayInfo / tooltip / info / apply_autostart / toggle_autostart / menu_action`，1 个单测 `tooltip_follows_autostart`）；`lib.rs` 的 global-shortcut Builder 去掉 `with_shortcut(shortcut)`，`with_handler` 只分派截图 / 粘贴，setup 里 `manage(Hotkeys::default())` + `hotkeys::boot(&handle, &db)`，托盘菜单改 `CheckMenuItem::with_id(app, "autostart", "开机启动", true, settings::autostart_enabled(), None)`，`on_menu_event` 委托 `tray::menu_action`；`cargo test --lib` **330 passed**（原 325 + 5）。
- 前端：`SettingsView.vue` 通用页（`data-autostart-row` / `data-hotkey-row` / `data-tray-row` / `data-hk-others` 选择器，`hkText` 三态文案，`toggleHotkey` 成功 / 失败 toast，`onChange("hotkey")` 刷新 `hk` 与 `tray`）；`ipc.ts` 加 `HotkeyStateView` / `TrayInfoView` 与四个 mock；`vue-tsc --noEmit` 通过。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite + Windows 注册表，干净库备份还原后测试）：**v1 42/42**（初值 `hotkey_state` 全开、`tray_state` 5 项且开机启动已勾 tooltip「Helm · 开机启动已开」；`hotkey_set_global(false/true)` 往返：后端注册状态、`hotkey.global` 持久化、截图 / 粘贴两键不受影响、重复开关幂等；`tray_menu("autostart")` 两次：删注册表值后勾选取消、tooltip 回「Helm」，再点写回注册表 `…\helm\Helm.exe` 且勾选恢复；`autostart_set(false/true)` 与托盘、注册表、`autostart_get` 同步；`app_info.version = 0.84.0`）。**v2 27/27**（设置 → 通用页真点击：关态文案与按钮、托盘行「图标在 · 悬停：… · 菜单 5 项」、另外两把键「✓ 截图 Ctrl Shift A · ✓ 快速粘贴 Ctrl Shift V」；点「开」→ 后端 `registered=true`、`hotkey.global=1`、文案「已生效 · 在任何界面按一下，显示 / 收起 Helm」、toast「已打开全局呼出 · Ctrl+Shift+Space」；点「关」→ 后端 false、文案回关态、toast「已关掉全局呼出 · 仍可用托盘或左键单击图标叫出 Helm」；`tray_menu("autostart")` 后托盘行随事件自动刷新；设置页「开机启动」关 → 托盘勾选取消 / tooltip「Helm」/ 注册表无值，toast「已取消开机启动」）。**重启 6/6 + 5/5**（`hotkey.global=1` 启动自动注册 `registered=true`；改为 `0` 重启后不注册 `registered=false` 且另两键仍注册；`autostart=true` 重启保持，注册表值指向当前 release `helm\Helm.exe`，托盘已勾「Helm · 开机启动已开」）。合计 80 项全过。
- 产物（最终构建）：`helm/Helm.exe` 13193728 B sha256 `6298C56C375E04E95DB42D09955CC4427A7C1890156EBD7EF322B0800C3CB1E5`；`helm/Helm_0.84.0_arm64-setup.exe` 3891339 B sha256 `0DC05C0A1F61FA63C80D37F4D7A458C7F529D934005ADA284CDA2F185A9C9901`；版本六文件 0.84.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、src/lib/ipc.ts）。验收后已停 Helm，还原干净 `%APPDATA%\Helm\app.db`（sha256 `052F1751…A3B8`，无 -wal/-shm），并把注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Helm` 还原成验收前的旧值。

**已知限制** 「全局呼出」只覆盖 Ctrl+Shift+Space 这一把键；被别的程序占用时设置页显示原因，偏好仍留在开、下次启动重试自动注册；托盘的鼠标操作没有程序化模拟（左键 toggle_window 沿用既有实现），托盘菜单三项动作与勾选 / tooltip 通过真机 `tray_state / tray_menu` 命令驱动验证；托盘 tooltip 只有「Helm」与「Helm · 开机启动已开」两种；「开机启动」写的是当前运行 exe 的绝对路径、无启动参数（HKCU\Run\Helm，从不同位置运行会把值改成那个位置），外部直接改注册表时设置页要等下一次 `hotkey` 事件或重开才反映；关闭窗口仍是退出，不驻留托盘；单实例二次启动唤起沿用 `tauri-plugin-single-instance` 既有实现。

---

## v0.83 变更面板验收收口 · 每条变更带真行级 diff（增删 + 上下文省略 / 超长截断），整组撤销或全部撤销后退回原样且 diff 清空，不可撤销的行可见可读、只留痕

`docs/PRODUCT.md` §15.4 四条验收（:351–354）：写操作完成 3 秒内能在面板里找到；一次任务写了 3 个文件能一次退掉且退完 diff 为空；不可撤销的操作可见可读但没有撤销按钮；回滚后的行仍在、带删除线、刷新不掉。`DESIGN.md` §16 要求变更面板「看得懂改了什么」。真身此前：`change_log` 只有一句摘要（file.write 只记「新建了 …（N 字节）」，edit 只记首行替换），没有行级差异；`ChangePanel.vue` 只把 `undo_token.diff` 原样逐行铺开，也没有截断；撤销后 diff 不清、前端也不区分「空 diff 的已回滚行」与「不可撤销只留痕的行」；`change_undo / change_undo_task` 回滚后不发事件，侧栏「变更 N」角标不立即减；`AgentDrawer` 的 `readPending()` 从未被调用，角标只靠侧栏。本轮把这条验收线收口。

**三条决定**

1. **diff 在写工具里算真行级差异，记进 `undo_token.diff`，前端只负责折叠。** `files.rs` 新增 `line_diff(old, new) -> LineDiff { lines, added, removed }`：按行做 LCS（`n*m > MAX_DIFF_CELLS = 250_000` 时退化为整段删 + 整段加），每行 `{kind: 'add'|'del'|'ctx', text}`；增删全留，**没变的行只在紧跟改动之后、或紧挨改动之前各留一行作上下文**，更远的未变行合并成一行 `ctx`：「⋯ 省略 N 行没变的」、结尾为「⋯ 末尾 N 行没变」；超过 `MAX_DIFF_LINES = 300` 截到 299 行再加一行「⋯ 还有 R 行差异没展开」；仅行尾换行差时输出一对 del/add。`files::write` 与 `files::edit` 把 `diff / diff_added / diff_removed` 放进 result data；`changes.rs` 的 `file.write / file.edit` arm 优先读它，旧记录（没有这三个字段）退回原来的摘要行。
2. **撤销后 diff 清空；不可撤销的行只留痕。** `changes.rs::undo` 还原文件字节后在一个 `UPDATE change_log SET undone_at = ?2, undo_token = ?3` 里把 token 的 `diff` 置空（`snapshot / summary` 等保留，仍可再撤时幂等返回）；`undo_task` 对整组可撤行逐条 `undo`，撤销新建文件是把文件移进回收站（路径上不再存在）。`shell.run` 与 `app.launch` 类变更 `undoable = 0`，`diff` 只放一行现场 `ctx`（如「执行 echo v83shell · 退出码 0（不可撤销）」「启动 记事本，已在前台或已还原」），面板里显示「不可撤销」章、可展开读、meta 写「不可回滚 · 只留痕」、没有回滚按钮，整组撤销也不会把它标成已回滚。
3. **回滚后角标与面板立即一致，空 diff 有两种说法。** `commands.rs` 的 `change_undo / change_undo_task` 接 `app: tauri::AppHandle`，执行完 `app.emit("agent", json!({}))`，侧栏与抽屉立刻重读待撤数；`AgentDrawer.vue` 的 `readPending()` 补挂在 onMounted、`onChange('agent')`、抽屉打开三处。前端新纯函数 `lib/changeView.ts`：`foldDiff(diff)` 最多显示 200 行（多出写「…还有 N 行」）、`emptyDiffText(undone)` 对已回滚空 diff 给「已还原 · 这里和改动前一模一样」、对不可撤销给摘要；`metaAction` 三分支（可撤→按钮「回滚这一处」、已回滚→「已回滚」、不可撤销→「不可回滚 · 只留痕」）；`wholeLabel(n)` 生成整组按钮「整组撤销 · 退回这一轮的 N 处」。

**实现与验证**

- 后端：`files.rs` 新增 `MAX_DIFF_LINES / MAX_DIFF_CELLS / LineDiff / diff_line / line_diff` 与 `write / edit` 的 diff 字段；`changes.rs` 的 `file.write / file.edit / shell.run / app.launch` 记录改用真 diff 与现场行、`undo` 清空 diff；`commands.rs` 两条撤销命令发 `agent` 事件。新增 6 个单测（`files::tests::line_diff_marks_only_changed_lines_with_context`、`line_diff_reports_newline_only_and_giant_files_honestly`、`write_and_edit_carry_line_diff_in_result_data`；`changes::tests::v083_file_changes_carry_real_line_diff_and_clear_it_after_undo`、`v083_file_edit_diff_and_legacy_records_without_diff_fall_back`、`v083_undo_task_restores_three_files_and_empties_every_diff`），`cargo test --lib` **325 passed**；不新增命令（仍 168）。
- 前端：新增 `src/lib/changeView.ts`（`node helm/app/src/lib/changeView.ts` → 44 项断言全过）；`ChangePanel.vue` 改用 `foldDiff / emptyDiffText / tagText / metaAction / groupUndoableN / wholeLabel`，行上带 `data-change-id / data-tool / data-undone / data-undoable`，展开区 `.diff[data-empty]`，超限 `.dl.ctx.more`，组尾 `.tundo > button[data-task-id]`；`AgentDrawer.vue` 补 `readPending()`；版本六文件 0.83.0；`vue-tsc --noEmit` 通过。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite + 本地假 OpenAI 端点驱动真实 Agent，干净库备份还原后测试）：**v1 37/37** —— 一个任务经 `file.edit alpha.txt` + `file.write beta.txt / gamma.txt` 写 3 个文件：面板开着 3 秒内出现 3 行、标题为任务目标、操作章「新建 / 修改」、行级 `+N/−N`；展开 `file.edit` 看到 `ctx 第一行 / −第二行 / +第二行（改过）/ ctx 第三行`，新建文件全为 `+`；点「整组撤销 · 退回这一轮的 3 处」后 alpha.txt 字节还原、beta / gamma 移进回收站、`undo_token.diff = []`、侧栏角标立即 −3、组按钮消失、底部「全部撤销 N」同减；回滚行仍在、路径删除线、变灰（opacity 0.4）、展开区 `data-empty=1` 显示占位句「已还原 · 这里和改动前一模一样」、meta「已回滚」；Esc 先收展开再关面板；整页 reload 后回滚态保持。**v2 51/51** —— 筛选项 全部 / 今天 / 可撤销 / 不可撤销 计数按全量算且过滤正确；`shell.run` 审批放行后那一行显示「不可撤销」+ 现场行「执行 echo v83shell · 退出码 0（不可撤销）」+ meta「不可回滚 · 只留痕」、无按钮，整组撤销只退同组的 file 行、shell 行 `undone_at` 仍为 NULL；单条「回滚这一处」点后原地变已回滚、文件进回收站；重复 `change_undo` 幂等；对不可撤销行调 `change_undo` 后端拒绝「撤不回来，只留痕」；「全部撤销 N」一次退掉剩余可撤 29 条（旧 24 + 本轮 5）、不可撤销 5 行原样、角标清零、记录不删、reload 后保持。合计 88 项全过。
- 产物（最终构建）：`helm/Helm.exe` 13164032 B sha256 `721D7634F1A62101AF0828B426F4FB3BE6619E0E1C257CE051935E28B4E80094`；`helm/Helm_0.83.0_arm64-setup.exe` 3882350 B sha256 `0B48363E14D55EBCDE8CF45048A8E72C7E3C069251BCA2DCB8D4E7CC06CC298E`；版本六文件 0.83.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、src/lib/ipc.ts）。验收后已停 Helm 与 mock、还原干净 `%APPDATA%\Helm\app.db`（sha256 `052F1751…A3B8`，无 -wal/-shm）。

**已知限制** diff 是行级 LCS，不做字符级高亮；超大文件（行数乘积超 25 万）退化为整段删 + 整段加；单条 diff 最多留 300 行（超出截断并写明剩余行数），前端最多显示 200 行；旧记录（v0.83 之前写的 `change_log`）没有行级 diff，回退为首行 / 摘要；已回滚行的 `.tag` 类名仍是 `undo`，靠 `.row.reverted` 的 CSS 变灰；不可撤销行没有回滚按钮，但整组撤销同组可撤行时会保留它的现场行；撤销新建文件是移进回收站而非硬删（可在回收站找回）。

---

## v0.82 全屏启动壳收口 · 恢复上次显示器与退出全屏时记住的窗口位置尺寸，全屏去圆角，Esc 一次只关一层、F11 随时切换

`docs/PRODUCT.md` P0 清单（:137）与 `docs/ARCHITECTURE.md` §3.2 要求：开机默认全屏；Esc 退出全屏变成可拖动窗口、F11 切换；退出全屏后记住窗口位置尺寸、下次启动仍全屏；多显示器记录 `monitor.name` 与工作区坐标、启动时恢复到上次屏幕；全屏时去掉圆角（`data-workbench-max`）免得屏幕四角漏桌面。v0.81 之前只有「首帧后 set_fullscreen(true)」与标题栏按钮，不记显示器、不记窗口矩形、没有 `data-workbench-max`、Esc 还会和设置页 / 抽屉抢同一按键。本轮把这条 P0 收口。

**三条决定**

1. **窗口记忆全在后端 `screen.rs`，只存一份 `settings["window.last"]`，只记「正常窗口」的矩形。** 记录形如 `{monitor, work, bounds, normal, fullscreen, updated_at}`：`normal` 是退出全屏后 / 普通状态下窗口的真实外框（物理像素），`monitor` 是显示器名（Windows 形如 `\.\DISPLAY1`）、`work` 是它的工作区。`Moved / Resized` 事件经 `observe()` 进 `sample()`：全屏 / 最小化期间不覆盖 `normal`，`SAVE_EVERY_MS = 300` 节流，进入全屏与刚退出全屏后的 `SETTLE_MS = 250` 静默期不采样；全屏边沿（`observe` 发现 `is_fullscreen` 变了）写 `mark_fullscreen`（只更新 `monitor / bounds / work / fullscreen`，不动 `normal`）。启动时 `restore_before_fullscreen` 按「名字 → 工作区相等 → 与工作区相交 → 主屏 / 第 0 块」选屏，用 `startup_rect(normal, work, fallback)` 把窗口先摆到那块屏上再进全屏（tao 全屏落在窗口所在显示器）；记住的屏不在了就把窗口居中到主屏并把重定位后的矩形写回记录。退出全屏后 tao 对未装饰窗口用 `SetWindowPlacement` 还原的外框会偏大，所以 `win_set_rect` 用 Win32 `SetWindowPos` 按外框精确摆回记住的矩形，并在静默期后由 `snap_back_normal` 再校验一次（屏还在就 `startup_rect`，不在就居中），不会越滚越大。
2. **全屏去圆角双层保险：`data-workbench-max` 给页面、`DwmSetWindowAttribute(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND)` 给窗口。** 后端每次全屏边沿 emit `"win"` 事件并写 `LAST_FS`；`App.vue` 收到后调 `window_state` 读回真实全屏态，用 `lib/winFrame.ts` 的 `syncWorkbenchMax(on)` 给 `<html>` 挂 / 摘 `data-workbench-max`（`tokens.css` 里 `[data-workbench-max]` 及其 body / #app / .shell 去圆角、去外边距）；同时 `apply_fullscreen` 调 `set_square_corners` 在 Windows 上用 `DwmSetWindowAttribute` 设 `DWMWCP_DONOTROUND`（退出全屏还原 `DWMWCP_DEFAULT`）。两处都用 `windows` 0.57 crate，HWND 从 tauri 的窗口句柄取裸指针转换。
3. **Esc 只在没有别的层要吃这一下时退全屏；F11 随时切换；一次按键只做一件事。** 标题栏全屏按钮、Esc、F11 全走新命令 `window_set_fullscreen(on?)`（不带 `on` 即切换；真实 `set_fullscreen` 后再 `apply_fullscreen` 做记忆与圆角）。`winFrame.ts` 的 `escExitsFullscreen(key, ctx)`：专注模式 / 框选 / 回来块 / 命令面板 / 设置 / 首次引导 / 贴图 / 任意浮层打开时 Esc 归那一层；`App.vue` 的 Esc 处理延后一拍（`setTimeout 0`）等视图内部菜单 / 抽屉用 `preventDefault` 或 `markEscClaimed()` 认领；`SettingsView.vue` 的 Esc 分支补了 `e.stopPropagation()`，不再冒泡到全局裁决顺手把全屏退了。

**实现与验证**

- 后端：新增 `src-tauri/src/screen.rs`（`Rect / LastWindow / LastSaved`、`clamp_to_work / startup_rect / pick_monitor / monitor_matches / centered_within / should_throttle / in_ignore_window` 等纯函数 + `load / store / observe / sample / apply_fullscreen / restore_before_fullscreen / snap_back_normal / set_square_corners / monitor_info`，6 个单测）；`commands.rs` 的 `app_ready` 在 `show()` 前调 `restore_before_fullscreen`、全屏后调 `apply_fullscreen`；新增 `window_state`（全屏 / 最小化 / 缩放 / 外框坐标尺寸 / 当前显示器 / 记住的记录 / 所有显示器与工作区）与 `window_set_fullscreen` 两条命令，`lib.rs` 注册并在 `on_window_event` 的 `Moved / Resized` 里调 `observe`；命令总数 166 → **168**。
- 前端：新增 `src/lib/winFrame.ts`（`WIN_EVENT / MAX_ATTR / syncWorkbenchMax / escExitsFullscreen / f11Toggles / isTypingTarget / clampRect / shortMonitor / frameSummary / WinStateView`，`node helm/app/src/lib/winFrame.ts` → 42 项断言全过）；`App.vue` 监听 `"win"` 事件、挂 `onWinKey`（F11 切换、Esc 延后裁决）、onMounted 读回真实全屏态；`TitleBar.vue` 全屏按钮改调 `window_set_fullscreen`；`SettingsView.vue` 通用页加「窗口」段（当前状态、显示器、记住的窗口矩形、退出全屏 / 进入全屏按钮）；`tokens.css` 补 `[data-workbench-max]` 规则；`ipc.ts` mock 两条窗口命令；版本六文件 0.82.0；`vue-tsc` 通过。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite，干净库备份还原后测试；机器单显示器 2194×1371 物理像素、缩放 1.6×）：**v1 22/22**（首启全屏、`window_state` 外框等于屏幕、`data-workbench-max` 挂上、窗口态偏好、标题栏按钮切换）；**v2 20/20**（Esc 退出全屏回到记住的窗口矩形、`SetWindowPos` 后大小不再漂移、外部移动窗口后 `normal` 被记住、重启仍全屏且回到记住的矩形、Esc 分层：设置 / 命令面板 / 抽屉 / 专注模式先关自己最后才退全屏、设置页窗口段按钮与文案）；**v3 12/12**（关掉开机全屏偏好后重启回到记住的窗口矩形、伪造不存在的 `DISPLAY9` 记录时居中到主屏且写回、过大 / 负坐标被夹进工作区、坏 JSON 不崩、设置页不溢出）；合计 54 项全过。`cargo test --lib` **319 passed**（新增 `screen::` 6 个）。
- 产物（最终构建）：`helm/Helm.exe` 13148672 B sha256 `7EA1E1AF01BE474DBB779E816496769BE3E352882EBACB0C3A294DBE6D03137A`；`helm/Helm_0.82.0_arm64-setup.exe` 3877261 B sha256 `14F582F701C76E4C1E480E7ADE2313160FBDC086DAD37B5174AC5DE2242C109A`；版本六文件 0.82.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、src/lib/ipc.ts）。验收后已还原干净的 `%APPDATA%\Helm\app.db`（sha256 `052F1751…A3B8`）。

**已知限制** 只在单显示器机器上真机验证（多显示器的选屏 / 兜底靠 `screen.rs` 的单元测试与伪造记录）；窗口记忆不含最小化状态与置顶；全屏时强制不圆角，退出全屏恢复 Windows 默认圆角；`window.last` 每次移动 / 调整大小最多每 300ms 写一次，防抖窗口内强杀进程可能丢最后一次窗口位置；「退出全屏后窗户外框偏大」的修正走 Win32 `SetWindowPos`，只在 Windows 有效（其它平台退回 tao 默认还原）。

---

## v0.81 干跑「将改什么」 · 写工具审批前先只读试算一次，审批卡逐条列出会新建 / 覆盖 / 改动什么，干跑失败也如实预告

`docs/TOOLS.md` §16.3 ② 是 v0.78 工具失败契约留下的最后一条未勾项：有 `dryRun` 的写工具，干跑失败也要走同一套失败契约（`code / hint / retryable`）。全项目此前没有任何干跑实现——审批卡只有一句 `impact_of` 的影响说明，批之前看不到会改什么。本轮把干跑做成写工具审批的固定一步，也让审批卡从「一句话影响」升级为「逐条清单」。

**三条决定**

1. **审批前先干跑，干跑只读不落库。** `agent.rs` 在构造审批事件前调一次 `dry_run(db, 工具名, 参数)`，把结果放进审批 payload 的 `dry` 字段（`{ok,summary,data:{dry,lines,…}}` 或 `{ok:false,summary,error:{code,message,hint,retryable,cause}}`）。成功时 `lines` 是逐条人话清单（如「新建待办「x」」「截止 …」「优先级：中 → 高」「覆盖 …（旧内容先进回收站备份）」「行数 2 → 3（+1）」「在 … 里替换 N 处」）；不建临时文件、不写盘、不改库。干跑函数在 `agent.rs`（`dry_run / dry_todo_create / dry_todo_update / dry_note_create / dry_note_append / dry_memory_save / dry_memory_edit / dry_memory_forget / dry_calendar_create / dry_reminder_create`）与 `files.rs`（`dry_write / dry_edit / dry_trash / dry_move`）。
2. **清单最多显示 4 行，多出的折叠成「还有 N 条」。** 纯函数 `lib/dryRun.ts` 的 `dryView(raw)` 把 payload 里的 `dry` 规整成 `{ok,title,lines,summary,code,hint,retryable,more}`（`DRY_SHOWN = 4`，`lines` 全量保留再截前 4 条计 `more`）；卡片和抽屉的审批块新增 `.drybox[data-dry][data-dry-ok]`，成功标题「将改什么」+ 列表 + 「还有 N 条」；无 dry 的旧事件 / mock 不出框。审批卡进入 `approving` 态时收起待命简报与三个建议 chip，并把审批块限高滚动，保证按钮不被下方卡片遮住。
3. **干跑失败是预告，不是结果：照样可以「允许」试一次，失败按同一契约进时间线。** `dryView` 失败时给「这一处会失败」+ 错误码 + `message` + `↳ hint`（带「可再试一次 / 换个做法」）+ 一行说明「这是干跑的结果：照样可以点「允许」让它试一次，失败会原样记进时间线。」；真写失败走 v0.78 统一的 `contract_result`，错误码与干跑一致（如 `file.edit` 原文不唯一干跑 `BAD_INPUT`，真写同样 `BAD_INPUT` + `extra.matches=2` 进时间线，文件保持原样，模型仍能收尾）。

**实现与验证**

- 后端：`src-tauri/src/agent.rs` 新增干跑段并在审批 payload 加 `dry`；`src-tauri/src/files.rs` 新增 `dry_write / dry_edit / dry_trash / dry_move`（校验与真写同源，`dry_edit` 的不唯一 / 找不到、`dry_write` 的已存在 / 越权都走 `FileErr`，经 `contract_result` 归一成大写码 + `retryable` + `hint`）；不新增命令（仍 166）。测试新增 `dry_run_todo_create_validates_and_lists_lines`、`dry_run_todo_update_diffs_and_spots_next_occurrence`、`dry_run_notes_memory_calendar_reminder_never_write`、`dry_write_and_edit_preview_without_touching_disk`、`dry_trash_and_move_list_targets_only`；`cargo test --lib` **313 passed**。
- 前端：新增 `src/lib/dryRun.ts`（`dryView`，`node helm/app/src/lib/dryRun.ts` → `dryRun: 全部自测通过（31 项断言）`）；`src/cards/AgentCard.vue` 与 `src/components/AgentDrawer.vue` 审批块加 `.drybox`、`ask.dry`、卡片 `approving` 态与折叠 / 限高样式；`src/lib/ipc.ts` mock 审批 payload 带 `dry`、`agent_approve` mock 模拟干跑失败路径；版本六文件 0.81.0；`vue-tsc --noEmit` 通过。
- 真机 CDP 验收（最终 exe 892DB73A…BDF0 + 真实 Rust 后端 + 本地假 OpenAI 端点，干净库起跑）：**v1 66/66** —— 待办新建干跑 4 行清单 / `payload.dry.ok=true` / 干跑不落库 / 允许后真写（weekly、priority 2、due）；`todo.update` 干跑标题、截止、勾完成的 diff，跳过不改库；缺 `due` 带 `repeat` 干跑失败框 `BAD_INPUT` + hint「带上 due，或别设 repeat」，允许后真写同码 error 进时间线、模型仍收尾；`note.create` 干跑后允许落库；`memory.save` conf 0.5 干跑预告「候选 · 置信 0.50」、允许后 `layer=cand`；`memory.forget` 干跑清单「删掉 1 条记忆：…（候选）/ 删了不回来，不进回收站」+ 不可撤销章 + 打字确认时只给「允许 / 跳过」两按钮。**v2 53/53** —— `file.write` 新建干跑（新建文件、写入字节 · 行数、上级目录会一并建好）、干跑不建目录不写盘、审批卡 `approving` 态收起简报与 chips、允许按钮整块在卡内不被裁、允许后落盘；覆盖干跑「行数 2 → 3（+1）」、跳过后文件原样；`file.edit` 干跑「替换 1 处」「行数 3 → 3（+0）」「留底可撤销」、允许后真改落盘；原文不唯一干跑失败框 `BAD_INPUT` + `↳ 把 old 写长一点让它唯一；真要全部替换就传 all=true` + 真写同码进时间线、文件仍原样、模型仍收尾；`calendar.create` 干跑（「新建日程「干跑验收会」」「60 分钟」、显示 ≤4 行、`payload.dry.data.lines` 完整、超出时「还有 N 条」）、允许后日程真实落库。**v3 43/43** —— 抽屉审批块同样带干跑框与四按钮，真实鼠标点抽屉里的「允许」后待办落库；参数级规则命中时卡片与抽屉都写「因为规则 todo.create(规则命中的*)」并与干跑框共存，允许后待办落库；越权路径 `file.write C:/Windows/helm-dryrun-probe.txt` 干跑失败（大写码、`retryable=false`、`hint` ≤40 字、预告仍可允许），允许后真写失败同码进时间线并带 hint、文件未写出、模型仍收尾；`memory.forget` 输入确认词「忘掉」后「允许」可点、真删记忆、模型收尾。合计 **162/162**。
- 产物（最终构建）：`helm/Helm.exe` 13104640 B sha256 `892DB73A3F6DFF968DE892CCD891F2605195734D6F0FD7C92DA8E2807F68BDF0`；`helm/Helm_0.81.0_arm64-setup.exe` 3862317 B sha256 `230EDCD700A9008E16C23E4FF8CEC4EBD2CB65AE41E746150E583FF416D8DC99`；版本六文件 0.81.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、ipc.ts）。验收后停掉 Helm 与 mock、还原干净库（647168 B sha256 `052F17510BA62F7D53AF20CC56BC553A802B36CF8398830FC6BBB41A70C1A3B8`，无 -wal/-shm）；本轮 `model_set` 未传 `api_key`，keyring 仍是原 Key。

**已知限制** 干跑覆盖的是 `todo.create / todo.update / note.create / note.append / memory.save / memory.edit / memory.forget / calendar.create / reminder.create / file.write / file.edit / file.trash / file.move` 这些写工具；`calendar.update / calendar.delete / todo.done / todo.delete / note.trash / clipboard.copy / clipboard.pin / notify.send / plan.update / revert / skill.run / mcp__*` 等仍回退为 `impact_of` 的一句影响说明、不出清单框。抽屉的干跑框只显示前 4 行、不带「还有 N 条」提示（卡片有）；`approving` 收起简报与限高只做在卡片上（抽屉空间足够，未做）。干跑与真写之间若库 / 盘被别处改动（如两处同时改同一文件），以真写结果为准。

---

## v0.80 记忆面板收口 · 推断两次先进归档、不点转正永不进核心，搜索也能按来源找，编辑 Esc 不再误存，底部「＋ 新增」手记一条

`docs/PRODUCT.md` §16.4 四条验收：任意一条记忆两次点击内看到来源与置信；改一条记忆下一轮简报用的是新版本；候选区的推断不点转正就永远不进核心；删除核心记忆后每轮注入的 token 数回落。`DESIGN.md` §17 还要求搜索框「搜内容 + 来源」、底部「＋ 新增」、就地编辑 Enter 保存 Esc 取消且保存后来源记作「你改的」置信 1、候选转正进归档。真身此前：`memory::remember` 对推断（conf < 0.6）在第二次命中时直接写进 `core`，候选不点转正也会自己跑进核心；搜索只匹配 `value` 不匹配 `source`；没有「＋ 新增」；行内 Esc 取消了 `editing`，但输入框失焦仍会触发 `saveEdit` 把草稿写库；`memory::update / set_layer` 对不存在的 key 静默成功。

**三条决定**

1. **推断只在用户点头后进核心。** `remember` 的层级规则改成：conf < 0.6 的推断第一次命中 → `cand`；第二次命中（`hits ≥ 2`）且此前没有记录 → `archival`（置信 0.7）；已经是 `core` 的保持 `core`（置信取大）、已经是 `archival` 的保持 `archival`（置信 ≥ 0.7）；conf ≥ 0.6 的显式写入仍直接进 `core`。要进每轮注入，只能由用户在记忆面板点归档行的 ↑「提到核心」或候选的「转正」（转正只进归档）。
2. **编辑要能真的取消，保存要留下「你改的」。** `MemoryPanel.vue` 加 `editCancelled` + `cancelEdit()`：Esc 时置位并退出编辑，`saveEdit` 开头看到标记就清掉返回；回车保存把值写回、`source` 记作「你改的」、`conf` 记 1；`memory::update / set_layer` 影响行数为 0 时返回「没有 key=… 的记忆——可能已经被删掉了」，不再假装成功。
3. **来源查得到、手记有入口、每行看得见置信。** 搜索 `hit(m)` 同时匹配 `value` 与 `source`（placeholder「搜内容或来源…」），行上 `data-key / data-source / data-conf / data-layer`；meta 第一项写「来源 …」、命中超过 1 次带「命中 N 次」小章；候选行写「来源 … · 置信 … · 日期 · 命中 N 次」并加说明「转正后进归档 · 不点就一直在候选，不进核心」；底部新增 `button[data-mem-add]`「＋ 新增」，打开小输入框（回车提交），走 `memory_save` 显式写进核心、来源「你说」。

**实现与验证**

- 后端：`src-tauri/src/memory.rs`（`remember` 推断层级规则、`update / set_layer` 缺失 key 报错、`#[derive(Serialize, Debug)]`）；`agent.rs` 的 `memory_save` 工具回执三分支文案对齐（候选「进了候选，你再说一次它就转正（先进归档，你点头才进核心）」、归档「进了归档记忆；要每轮都带着，得你在记忆面板点转正」、核心「写进核心记忆，每轮都带着」）。测试 `inference_waits_for_second_hit`、`search_ignores_candidates` 更新，新增 `editing_a_deleted_memory_is_an_error_not_a_silent_noop`；`cargo test --lib` **308 passed**。命令数仍 166（未新增命令）。
- 前端：`src/components/MemoryPanel.vue`（搜索匹配来源、Esc 取消标记、底部「＋ 新增」、行 data 属性与命中次数章、候选说明）；`src/lib/ipc.ts` mock 对齐（`memory_save` 按 conf 模拟 remember、`memory_update / memory_layer` 缺失 key 抛错）；版本六文件 0.80.0；`vue-tsc --noEmit` 通过；`failInfo.ts` 188 项、`moduleTools.ts` 18 项断言仍通过。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + 本地假 OpenAI 端点）：**v1 47/47** —— 侧栏「记忆」一次点击开面板，核心行 meta「来源 你改的 · 日期 · 置信 1.00」/「来源 agent」；搜索「你改的」命中 1 条、「agent」多条；Esc 取消后库里旧值不变且退出编辑态；回车保存新值落库 `source="你改的"`、`conf=1`、toast「改好了 · 来源记作『你改的』」，下一轮发给模型的 system 里是新值不含旧值；删除核心记忆后 `memory_usage` 条数 −1、tokens 回落、下一轮 system 不再含它；底部「＋ 新增」聚焦输入框，Enter 后落 core、来源「你说」；真 Agent `memory.save` 推断：首次 → `cand` hits1 conf0.5，第二次 → `archival` hits2 conf0.7（不进每轮 system、候选页不再列它），归档行点 ↑ → `core` 后下一轮 system 含它；候选点「转正」→ `archival` 并 toast「转正了 · 已进归档」。**v2 15/15** —— 重启后层级与命中数保持（`hits` 延续、`core` 仍 core、`archival` 仍 archival）；新推断首命中 `cand` 重启后仍 `cand` hits1；第二次、第三次命中都停在 `archival`（不进核心、不进每轮 system）；手动点 ↑ 提到核心后才进 system，之后再被推断命中仍保持 core、命中数递增到 4 不降级。合计 **62/62**。
- 产物（最终构建）：`helm/Helm.exe` 13032448 B sha256 `1DD6238C27FCC1562EC8FD85C68687FC48DE424EA691E7C4044FDD55B55BE683`；`helm/Helm_0.80.0_arm64-setup.exe` 3838959 B sha256 `723865875051AF6D75B10D02DF2D6920DE85CA7E8D9F3CBCABCA29FDADB9B00A`；版本六文件 0.80.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、ipc.ts）。验收后停掉 Helm 与 mock、还原干净库（647168 B sha256 `052F17510BA62F7D53AF20CC56BC553A802B36CF8398830FC6BBB41A70C1A3B8`，无 -wal/-shm）；本轮 `model_set` 没传 `api_key`，keyring 里仍是原 Key。

**已知限制** 旧数据里在 v0.80 之前靠第二次命中自动进过 `core` 的推断条目不会自动降级，要手动删或改层；候选的「转正」只进归档，进核心还得再点归档行的 ↑；「＋ 新增」走 `memory_save` 直接进核心、来源统一记作「你说」，没有单独选层；搜索是内容 + 来源的子串匹配，不搜 key；`memory_save` 推断首次写入时 `before` 为 null，所以命中数从 1 开始显示，真正再次命中后才递增；置信与来源只是展示与排序，不参与权限或检索门槛；候选不进 `memory.search` 检索也不进每轮注入。

---

## v0.79 权限收口 · 审批卡四个动作（允许 / 跳过 / 本会话总是允许 / 始终允许），「始终允许」写回设置跨重启且可逐个撤销或两下清空，逐工具行如实显示「自动」并标「始终」

`docs/PRODUCT.md` §14.4 的四条验收：从任意界面两次点击内进权限页；任意工具改「禁用」后 Agent 的 schema 里真的不再出现；「本会话总是允许」重启失效，「始终允许」写回设置且可删；参数级规则命中时审批卡要说明「因为规则 X」。前三件里「禁用」与「本会话总是允许」在 v0.69 已有，但「始终允许」此前根本不存在——审批卡只有三个动作，`agent_approve` 的 `always` 只写进程内存 `Agent.allowed`，重启就没了，也没有任何东西写回 `pref.v1`；规则行文案还是「命中规则 …」，不是验收要求的「因为规则 X」。

**三条决定**

1. **「本会话总是允许」与「始终允许」是两件事，各管各的存储。** 审批卡在「本会话总是允许」后新增第四个按钮「始终允许」（tooltip：写回设置 · 重启后也有效，可在 设置 → 权限 里删；带打字确认的 `memory.forget` 不显示这两个总是按钮）。`decide` 的动作联合扩成 `allow | always | skip | forever`：`always` 仍只 `ag.allow(name)` 写内存；`forever` 走 `agent.rs` 新的 `always_allow(db, name)` —— 读 `setting_get("pref.v1")`，把工具名（不得与已有重复，上限 100 个，超出报错让用户先删）追加进 `always` 数组，并从 `perms` 里删掉同名键（显式逐工具覆盖让位），写回设置；回执事件 `approval.granted` 的摘要对 `forever` 写「你放行了「x」· 以后不再问」，对 `always` 仍是「· 本会话不再问」。
2. **权限优先级里「始终允许」排在显式覆盖之后、默认之前。** `Prefs` 新增 `always: Vec<String>`，`prefs_of` 只收目录里认得的工具名或 `mcp__` 前缀、去重、最多 100 个。`perm_of` 的顺序：无参数整工具规则 → `p.perms` 显式逐工具设置 → `always`（返回 `auto`）→ MCP 覆盖 → 默认策略；参数级规则（`decide_perm`）仍最先生效。所以把 `note.create` 点成「始终允许」后，当次任务、之后的每次任务与重启都不再问；但在设置里把它显式改成「询问」仍会在每次调用前弹审批；改成「自动」则直接放行。`commands.rs` 新增 `agent_always_list` 与 `agent_always_revoke(name 可选，空=清空全部)` 两条命令并注册到 `lib.rs`，命令总数 **164 → 166**。
3. **设置 → 权限里有一整段「始终允许」，逐工具行也必须如实显示。** 新段 `section[data-always-allow]`：标题「始终允许 N」，说明写清它写回设置、跨重启、逐工具与参数级规则优先；有名单时「清空全部」两下确认（4 秒自动取消），每个工具一行 `div.rule.sard[data-always=名字]`：代码名 + 「始终」章 + 工具中文名 + 「撤销」按钮；撤销 toast「已撤销「x」的始终允许 · 下次会重新问」，清空 toast「已清空始终允许（N 个工具）」；空态「还没有始终允许过——在审批卡上点「始终允许」后会出现在这里，重启也在。」。另外两处细节：`prefs.ts` 的 `writeNow()` 写回前先从库里读一遍现有 `always` 并保留（否则在设置里改动效 / 主题等任何偏好都会把 Rust 写的名单冲掉）；逐工具列表里在「始终允许」名单中的工具行显示为「自动」并带「始终」小章，点「询问」时强制写入显式 `perms[name]="ask"`（`setPerm` 加了 `force` 参数）——否则因为 `ask` 恰是 `note.create` 的默认权限，`setPerm` 会把覆盖当成默认删掉，点了等于没点。

**实现与验证**

- 后端：`src-tauri/src/agent.rs`（`Prefs.always`、`prefs_of` 解析 `always`、`always_allow / always_list / always_revoke`、`perm_of` 加入 `always → auto`、`approve` 的 `forever` 分支、`note_approval_resolved` 的 `forever` 摘要）；`src-tauri/src/commands.rs` 与 `lib.rs`（`agent_always_list / agent_always_revoke`，命令 166）。新增测试 `perm_of_honours_always_allow_but_explicit_perms_and_rules_still_win`、`always_allow_writes_back_to_pref_v1_and_can_be_deleted`、`approval_receipts_name_forever_always_distinct_from_session_always`；`cargo test --lib` **307 passed**。
- 前端：`src/lib/ipc.ts`（mock `agent_approve` 的 `forever` 分支、`agentMock.alwaysAllows`、`agent_always_list / agent_always_revoke` mock）；`src/lib/prefs.ts`（`writeNow` 保留 `always`；`setPerm(name, p, force?)`）；`src/cards/AgentCard.vue` 与 `src/components/AgentDrawer.vue`（`decide` 接受 `forever`；审批卡规则行改为「因为规则 `X`」；第四按钮「始终允许」）；`src/views/SettingsView.vue`（「始终允许」段、`permShown / pickPerm`、逐工具行「始终」小章与 `.forever` 样式）。`vue-tsc --noEmit` 通过，版本六文件 0.79.0。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + 本地假 OpenAI 端点，验完还原干净库）：**v1 10/10** —— Dock「设置」一次点击落权限页、五个页签齐全、「始终允许」段空态、从笔记页与侧栏进权限页各一次点击；把 `calendar.create` 与常驻 `todo.list` 改成「禁用」写回 `pref.v1.perms`、行高亮；真实任务发给模型的 `tools` 里两工具都不见（禁用压过 `tool.search` 的按需加载：搜索后返回的 schema 仍没有 `calendar.create`），改回「自动」后能重新被 `tool.search` 加载；规则 `todo.create(规则验收*)` 命中时审批卡写「因为规则 todo.create(规则验收*)」且审批 payload 带 `rule`。**v2a 16/16**（干净库）—— `todo.create` 同任务第二次调用因「本会话总是允许」不再问、`approval.granted` 摘要「本会话不再问」、`pref.v1.always` 未被写；随即点「始终允许」的 `note.create` 单独进 `pref.v1.always`、回执摘要「以后不再问」；设置页两段同屏各列其工具。**v2b 27/27**（重启 Helm、不重置库）—— 「本会话已放行」清空为 `[]`、`pref.v1.always` 仍是 `["note.create"]`；`todo.create` 重启后重新弹四按钮审批，再点一次「本会话总是允许」后 `todo.create`（本会话）与 `note.create`（始终）两者都免问、任务零审批完成且两件都落库；设置页点 `note.create` 的「撤销」→ `always=[]`、段回空态、toast「已撤销「note.create」的始终允许 · 下次会重新问」；之后 `note.create` 重新弹审批，点「允许」只放行这一次（`always` 仍空、session 仍只有 `todo.create`）；再次点「始终允许」→ `always=["note.create"]`，逐工具行显示「自动」并带「始终」章、不算覆盖；在设置 → 通用把动效改成「减少」再改回「标准」→ `pref.v1.always` 仍完整保留；把 `note.create` 显式改成「询问」→ 行切到「询问」并标「改」，下一次调用重新弹审批（显式压过始终），点允许后 `perms` 仍 `ask`、`always` 仍在；改回「自动」→ 下一次调用零审批；设置里撤销本会话的 `todo.create` → session 清空、toast「已撤销「todo.create」的本会话放行」；再对 `todo.create` 点「始终允许」→ `always` 含两条（`note.create` 与 `todo.create`），设置页计数 2、「清空全部」第一下变「确认清空全部？」（名单未动）、第二下清空并 toast「已清空始终允许（2 个工具）」，逐工具行的「始终」小章全部消失；最后对没被改过权限的 `todo.create` 发任务重新弹出四按钮审批。**合计 53/53 项全过**。
- 产物（最终构建）：`helm/Helm.exe` 13031424 B sha256 `3D3902BCD37DD1BF9177AD0ADBDA3FCC41A3E49806C256E026629201EC0C3590`；`helm/Helm_0.79.0_arm64-setup.exe` 3840512 B sha256 `5D7C183CBBBE21CBB0A05361110D47A1490B3DDCDB652845C4E4A95420F1E2B4`；版本六文件 0.79.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、ipc.ts）。验收后停掉 Helm 与 mock、还原干净库（647168 B sha256 `052F17510BA62F7D53AF20CC56BC553A802B36CF8398830FC6BBB41A70C1A3B8`，无 -wal/-shm）；本轮 `model_set` 没传 `api_key`，keyring 里仍是原 Key。

**已知限制** 「始终允许」名单只在审批卡点「始终允许」或撤销时写库，没有手输入口；上限 100 个，且只认目录里的工具名与 `mcp__` 前缀（改坏的条目会被 `prefs_of` 丢掉）；`always_allow` 会顺手删掉 `perms` 里同名键——如果之前把它显式设过「询问」或「禁用」，点「始终允许」后那条例外就被抹掉；带 `confirm` 的审批（`memory.forget`）只显示「允许 / 跳过」，没有两个总是按钮；参数级规则的优先级高于「始终允许」，但规则命中「询问」时逐工具行不会高亮（仍是工具自身的档位）；「本会话总是允许」只在进程内存，重启即清；撤销「始终允许」只影响之后的调用，已在运行中的那一轮如果已拿到审批不受影响。

---

## v0.78 工具失败契约 · 失败带大写短码 / hint / retryable / partial，时间线写清「已保留什么」与「还能不能再试」，同类工具错误连错两次合并

`docs/TOOLS.md` §16 定下工具失败的统一形状：`error` 里除了 `code / message / hint` 还要有 `retryable`（由工具声明，不由界面猜）、可选的 `partial`（已拿到的现场）与 `cause`；码表用稳定的大写短码（`TIMEOUT / NO_RESULT / INJECTION / BAD_INPUT / NOT_FOUND / …`），`hint` 不超过 40 字且带动作。`docs/AGENT.md` §14.4 要求工具失败也进事件流（`kind=error`，带 code / hint / retryable），同一任务里连续两条同 code 的 error 第二次合并显示并标「第 N 次失败 · 已停」。真身此前只有 `web.rs` / `files.rs` 局部这么干：码大量是小写（`bad_args / not_found / module_off …`），多数失败没有 `retryable`，`hint` 不限长，`partial` 不展示，`shell.run` 超时仍算成功结果，`clipboard.list` 不认注入，工具级 error 在抽屉里一条一条并排。

**三条决定**

1. **每个工具失败在出口统一收口成一份契约，码表对外只说大写。** `agent.rs` 新增 `public_code`（`bad_args → BAD_INPUT`、`not_found → NOT_FOUND`、`module_off → MODULE_OFF`、`no_result → NO_RESULT`、`mcp_tool_error → MCP_TOOL_ERROR` 等，大写码原样保留）、`clamp_hint`（超过 40 字截成 39 字 + `…`）、`default_cause`（`TIMEOUT → timeout`、`NETWORK/IO → network`、`401/NO_MODEL → auth`、`RATE/HTTP → quota`、`NOT_FOUND/NO_RESULT → notfound`、`INJECTION → injection`、`PARSE → parse`）与 `contract_result(tool, v)`：`ok:false` 时补全 `error.{code, message, hint, retryable}`，工具若在 `extra` 里声明过 `retryable / partial / cause` 就上提到 `error` 顶层并保留 extra 原样；`run_tool_opt` 末尾一律过 `contract_result`，`file_tool` 也把 `FileErr.extra` 提升。`retryable` 的默认策略在 `tool_retryable(tool, code)`：只有暂时性码（`TIMEOUT / NETWORK / HTTP / RATE / MODEL / IO`）且工具可重复执行才算 true；不可撤销的写工具（`shell.run / app.launch / file.write / file.edit / todo.create / note.create / memory.save / clipboard.copy / revert / ask_user / task.spawn`、`mcp__*` 等）一律 false。
2. **现场比结论重要：超时、空正文、可疑剪贴板都把「已经拿到的」放进 partial 给人看。** `shell.rs` 的 `run()` 在超时分支不再回成功结果，而是 `FileErr { code: "TIMEOUT", retryable: false, cause: "timeout", partial: { cmd, cwd, stdout, stderr, duration_ms, timeout_secs, timed_out } }` —— 命令可能只做了一半，所以标「不可再试」并保留已有输出；`clipboard_list` 对每条文本用 `web::detect_injection` 扫，命中时回 `INJECTION`（`retryable:false, cause:"injection", partial:{clips, untrusted:true, needle}`），正常也带 `data.untrusted:true`；`web.fetch` 空正文仍是 `NO_RESULT` 带 `partial:{url, untrusted}`。前端 `failInfo.ts` 把这些变成抽屉里的一行：`keptNote` 把 `partial` 数成人话（「已保留 N 条结果」「已保留命令输出（N 行）」「已保留现场」），`retryLabel` 把 `retryable` 翻成标签（`可再试一次` lime 样式 `.ev-retry.again`，否则 `换做法`），`cause` 作为 `data-cause` 落在行上；`AgentCard.vue` 的运行中时间线同样给 `.tkept[data-kept]` 与红版 `.tchip.err`。
3. **同一工具的同类错误连错两次合并成一行，可展开看前几次。** `foldFailLines` 原先只合并任务级 `failure`；v0.78 让 `kind=error` 也合并：相邻两条、同一个工具、同一个大写 code 时只留一行，`count=2`、标题前加 `failBadge`「第 2 次失败 · 已停」、取最新一条的 hint / kept / retryable / cause，`previous` 保留前一次原文；换工具、换码或中间夹了别的事件就另起一行，也不打断任务级 failure 的合并串。抽屉时间线渲染 `第 2 次失败 · 已停 · 没给标题` + 红版 `出错` 标签 + `换个做法`，带「前面 N 次 / 收起」按钮。

**实现与验证**

- 后端：`src-tauri/src/agent.rs`（`public_code / clamp_hint / tool_retryable / default_cause / contract_result / fail_full / run_tool_opt` 收口、`clipboard_list` 注入检测与 `untrusted`、测试断言改大写码）；`src-tauri/src/shell.rs`（`run()` 超时改 `TIMEOUT` 错误并带 `partial`，测试 `run_times_out_and_marks_timed_out` 改断言）；`web.rs` / `files.rs` 原有 `extra` 结构不变。新增测试 `every_failure_carries_code_hint_and_retryable`、`clipboard_injection_returns_contract_with_partial`、`shell_timeout_is_a_non_retryable_timeout_contract_through_run_tool`；`cargo test --lib` **304 passed**；命令数仍 164。
- 前端：`src/lib/failInfo.ts`（`FailLine` 加 `retryable / kept / cause`，`retryLabel / keptNote`，`foldFailLines` 合并同类 error，`failBadge` 扩到 error；自测 **188 项断言**通过）；`src/components/AgentDrawer.vue`（错误行 `↳ hint`、`why · 已保留…`、`可再试一次 / 换个做法` 标签、`data-cause`、合并行的「前面 N 次」展开与 `.ev.error.merged` 红字样式）；`src/cards/AgentCard.vue`（运行中时间线的 `.tkept` 与 `.tchip.err`）。`vue-tsc --noEmit` 通过。版本六文件 0.78.0。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + 本地假 OpenAI 端点）：**v1 63/63** —— 剪贴板注入（`clipboard.list` 回 `INJECTION`，`retryable=false`，`partial.clips` 7 条含 `needle`，时间线标「出错 / 换做法 / 已保留 7 条结果 / ↳ hint」，模型仍按人话收尾）；`shell.run` 超时 1 秒（`TIMEOUT`、`retryable=false`、`partial.timed_out=true`、保留已有 stdout，时间线「已保留命令输出（N 行）」）；`web.fetch` 空正文（`NO_RESULT`、`partial.url / untrusted`、「已保留现场」）；正常 `todo.list` 无重试标签；`todo.create {}`（`BAD_INPUT`、`hint = 再调一次，带上 title`）。**v2 24/24** —— 两次 `todo.create` 错：库里两条 error 都在，抽屉只显一行合并（`data-ev-count=2`、标题「第 2 次失败 · 已停 · 没给标题」、仍带 `↳` hint 与「换个做法」、按钮「前面 1 次」可展开见原文、再点「收起」）；`web.fetch` 域名解析失败（`NETWORK`、`retryable=true`、`cause=network`，时间线「可再试一次」lime 样式）；运行中卡片出现「已保留现场」红版 chip。**合计 87/87 项全过**。
- 产物（最终构建）：`helm/Helm.exe` 13024768 B sha256 `51CBBCBBF75DA8514E20AB268EE7E533CAEAA3FDE5747B1C2CFAB1CBA493B0B1`；`helm/Helm_0.78.0_arm64-setup.exe` 3835852 B sha256 `7ECB964ACC0F04492F77A238E31BB6EBD40C8A5ED3F24863FFF43610E75B28BF`；版本六文件 0.78.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、ipc.ts）。验收后停掉 Helm 与 mock、还原干净库、写回原模型配置与 Key。

**已知限制** 码表只收口了工具出口的失败：`dryRun` 全项目尚未实现（TOOLS §16.3 ② 仍为 [ ]）；`retryable` 的缺省按「不可撤销工具表 + 暂时性码」推得，不是每个工具逐个手写；`partial` 目前只在 `web.*`（超时 / 空结果 / 注入）、`file.read` 注入、`clipboard.list` 注入、`shell.run` 超时这几条路径填，长任务「已完成的 id 列表」未专门实现；`INJECTION` 的检测是正则启发式（可能漏、可能误报），只在剪贴板 / 网页 / 读文件三类外部入口生效；error 合并要求同工具同 code 且相邻，中间隔着一次 router 或别的工具就不合并；卡片时间线只显示最近几条且只在运行 / 等待中可见，完整历史在抽屉；`web.search` 空结果的触发依赖外部搜索服务的返回，验收用 `web.fetch` 空正文覆盖 `NO_RESULT` 路径。

---
## v0.77 首次启动与空状态收口 · 模型胶囊只说「未连接 / 模型名」，引导按错误类型给下一步，空状态一句话 + 一个可点的动作，关掉的模块工具不再发给 Agent

`docs/PRODUCT.md` §18.4 的五条验收（:467–:471）要求：首次启动时顶栏有一处明确的「模型未连接」提示；引导的测试块失败时给出具体原因与下一步动作，Esc 视同跳过，重跑时回显当前配置；首屏与抽屉里的空状态不说「暂无数据」，而是一句人话加一个能点的动作；关掉剪贴板模块后首屏不再有剪贴板卡，且 Agent 的工具列表里 `clipboard.*` 变为未启用、让它「整理剪贴板」会得到一句「剪贴板工具没开」而不是沉默或内部错误。`docs/DESIGN.md` §19 给了七处空状态与模型胶囊的规范，`docs/TOOLS.md` §14 定下「模块开关即工具开关」。真身此前这五条基本缺位：胶囊分了四种说法、引导失败只写「没测通」、空状态是一行灰字没处可点、模块开关只影响首屏布局而工具照常发给模型。

**三条决定**

1. **模型状态只有一个提醒说法，具体原因在 title 与设置页里。** `components/ModelPill.vue` 重写：没配 / 没测通 / 上次 401 一律琥珀描边 + 琥珀圆点 + 「未连接」（`bad` 时圆点 2.2s 呼吸），title 指向下一步（「模型未连接（还没有 API Key）· 点这里去填」「上次没连上 · 点这里检查」）；只有 `last_ok === true` 且有 Key 时降为 faint 安静写模型名。它仍是全局唯一的提醒入口，点开进设置 · Agent。`FirstRun.vue` 保存模型后与测试结果落库后各 `bumpModel()` 一次（此前测试成功但 last_ok 落库晚于读胶囊，会让胶囊停在旧状态）。
2. **首次引导的失败要说清是哪一类、下一步干什么；跳过与重跑都要体面。** `FirstRun.vue` 的测试块按后端 `modeltest.rs` 回的 `error_kind` 给标题（`failTitle`：`401 · Key 不对或已过期`、`404 · 地址或模型名不对`、`429 · 被限流了`、`服务商出错了`、`连不上`、`证书没过`、`超时 · 对面 15 秒没回话`、`没测通`），下面一行是后端给的说明原文；前端 catch 到异常按 /timed out|timeout|超时/ 归为超时、其余归为没测通。改动 Base URL / 模型名 / Key 任一输入即清掉旧结果回到「还没测过」；Esc 捕获期拦截 = 跳过（`skip()` 写 `onboarded_skipped=1`）；`onMounted` 读 `memory_list` 把 `deep_hours / project / proactive_limit` 三条核心记忆回填第 3 步（选项列表里没有的旧值追加成选项保留显示）；第 2 步提交布局后 `bumpLayout()`。
3. **空状态是「一句话 + 一个动作」，模块开关一路管到工具。** 七处空状态统一成主标题（--text）+ 一行人话（--faint）+ 可点动作，只有待办给实心按钮，其余文字链：待办「今天还没有待办 / 把脑子里的第一件事写下来，剩下的它帮你拆。」→「添加第一条」聚焦输入框；速记 →「记一条」聚焦输入框；剪贴板「剪贴板是空的 / 复制点东西，它会把重复的收起来。」→「再看一眼」重新读取并在仍为空时给 flash；Agent 卡待命「今天还没有任务 / 说一句话，或者等 08:30 的简报。」+ 三枚建议 chip 点击即填进输入框并提示「已填进输入框 · 按回车就发它」；抽屉「还没有在跑的任务」「还没有跑过任务」→「说一句」聚焦底部输入框；时间线「它还没动过 / 每次调用都会记一行：用了什么工具、花了多久。」→「看看它有哪些工具」打开工具面板；记忆「还没有记忆 / 它还不认识你。可以让它先问你三个问题。」→「去补三条」经 `bus.askFirstRun(2)` 让 App 重开引导并直接落在第 3 步。`lib/moduleTools.ts` 把布局里 `hidden` 的卡片映射成工具（`clipboard.* → clipboard`、`calendar.* / reminder.create → calendar`、`today.get / todo.* → today`、`note.* → notes`、`app.* → launcher`）；`agent.rs` 的 `hidden_modules(db)` 让 `schema_plan`（连常驻工具）、`tool_search`、`tool_schemas`、drive 子循环与 `run_tool_opt` 都跳过它们，直接调用回 `{ok:false, error:{code:'module_off', message:'剪贴板工具没开', hint:'告诉用户「剪贴板模块没开，要去布局里打开吗？」，别假装做了'}}`；`system_prompt` 追加「用户关了这些模块，它们的工具没开：剪贴板（clipboard.*）…」以及「记忆里还没有你的作息时，直接说『我还不知道你的作息』不要编」。工具面板与抽屉工具区给未启用工具标「未启用」并汇总说明。

**实现与验证**

- 前端：`components/ModelPill.vue` 重写；`components/FirstRun.vue`（`failTitle` / `testModel` catch / 输入 `@input="result = null"` / Esc 捕获 / `memory_list` 预填 / `bumpModel()` ×2 / 第 2 步 `bumpLayout()`）；`lib/bus.ts` 加 `layoutAsk / bumpLayout / firstRunAsk / firstRunStep / askFirstRun / clearFirstRunAsk`；`App.vue` 加 `firstRunStart`、`rerunOnboarding(start)`、`watch(firstRunAsk)`，`onFirstRunDone` 清问号并 `bumpLayout()`；`views/BoardView.vue` `watch(layoutAsk)` 受理中先 flush 再重读布局；`cards/TodayCard.vue / NotesCard.vue / ClipCard.vue / AgentCard.vue` 与 `components/AgentDrawer.vue` 的空状态与动作；`components/ToolPanel.vue` 与抽屉的「未启用」标注；`lib/ipc.ts` 恢复完整并补 `AppLaunch / app_launch` mock、`agent_recent` 24 小时口径、`notify_quiet_set`、`agent_session_allows / revoke`、`agent_wait_more` 等历史 mock，版本串 0.77.0。
- 后端 `helm/app/src-tauri/src/agent.rs`：新增 `hidden_modules / module_of_tool / module_label / module_off_message`；`schema_plan` 与 `tool_search` 排除隐藏模块工具；`run_tool_opt` 与 drive 子循环在调用前拦截返回 `module_off`；`today_get` 在日历模块关闭时不再给日程；`system_prompt` 写入关掉的模块与未知作息规则。新增/扩充单测 `hidden_modules_turn_their_tools_off_with_a_plain_message`（默认 9 个常驻含 clipboard.list → 关剪贴板后 schema 8 个无 clipboard.*、tool_search 搜不到、`clipboard.list` 回 `module_off` + 「剪贴板工具没开」+ hint 含「布局里打开」、`todo.list` 仍可用、提示词含「剪贴板（clipboard.*）」、全开后恢复；提示词默认含「我还不知道你的作息」、写入 deep_hours 后不再含）。`cargo test --lib` **301 passed**；命令数仍 164。
- 纯函数自测：`lib/moduleTools.ts` 18 项断言、`lib/failInfo.ts` 141 项断言、`lib/resume.ts` 44 项断言全部通过（node 直跑）；`vue-tsc --noEmit` 通过。
- 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite + 本地假 OpenAI 端点 + `model_set` 指到 mock；干净库备份还原后测试）：**T1 11/11**（全新安装无 Key 首启弹引导、背后时钟在、胶囊「未连接」琥珀 off、Esc 跳过写 `onboarded_skipped=1`、首屏九卡完整、点胶囊打开设置且落到模型配置）；**T2 29/29**（填错 Key → `401 · Key 不对或已过期` + 下一步动作 + 具体原因 + `last_ok=false`；改动输入清旧结果；改对 → `连通 · N ms · 支持工具调用`；第 2 步点掉剪贴板 → 组合当场减一；第 3 步写三条核心记忆 → 来源 `onboarding`；第 4 步完成 → 首屏无剪贴板卡、`layout.clipboard.hidden=true`、胶囊变 `mock-model` 且类为 `ok`）；**T3 24/24**（清空数据后七处空状态文案逐字核对 + 逐一点击：焦点到待办 / 速记输入框、剪贴板「再看一眼」flash、三枚 chip 填输入框并提示、抽屉「说一句」聚焦并 toast、「看看它有哪些工具」、「去补三条」直接落引导第 3 步）；**T4 6/6**（「去补三条」→ 第 3 步默认选中「上午 / 每天最多 3 次」→ 改成 晚上 / `Helm 桌面端 v0.77 验收` / 只在早晚 → 预览三条「来源：首次引导」→ 完成落库 → 抽屉记忆区显示三条）；**T5 8/8**（未填作息时发给模型的系统提示含「我还不知道你的作息」且回复照说；「规划今天」`plan.update` 两步计划即时落库；关剪贴板后发给模型的 tools 无 `clipboard.*`、系统提示含「剪贴板（clipboard.*）」、模型调 `clipboard.list` 记下 `kind=error` 的 `剪贴板工具没开`（`code=module_off`）并回答「剪贴板工具没开，要去布局里打开吗？」；`todo.list` 照常可用）。**合计 78/78 项全过**。
- 产物（最终构建）：`helm/Helm.exe` 12999680 B sha256 `DC975FC78859816C3B036F993B9510562F23EDD77079BF88BBA4F08B12A8E216`；`helm/Helm_0.77.0_arm64-setup.exe` 3827728 B sha256 `CDB836E7FE94577C9FCF0717088D3E699482B30E13B8F0B8646056135BF489FB`；版本六文件 0.77.0（package.json、package-lock.json、tauri.conf.json、Cargo.toml、Cargo.lock、ipc.ts）。验收后停掉 Helm、还原干净库、写回原模型 Key 与配置。

**已知限制** 空状态按「此刻列表为空」呈现，不追溯历史上是否有过数据；剪贴板空态多给了一条「再看一眼」（`DESIGN` §19.5 里剪贴板动作为「—」，这里按 PRODUCT :471「七处都要能点」补上）。模块开关按工具名前缀映射：时钟 / Agent / 专注 / 侧栏在布局里关掉不影响工具；`launcher` 关了 `app.*` 也一起不可用；`calendar` 关了时 `today.get` 不再附带日程但仍可用。工具面板与抽屉的「未启用」在打开时读布局并只在 `layoutAsk` 变化时刷新；运行时从布局里关掉模块对已在进行的任务下一轮生效（子循环有守卫）。模型胶囊的 title 在已连接时只写 `模型已连接 · N ms`；未连接时不再细说缺哪样。首启引导的「测试连接」走的是 `modeltest.rs` 的非流式端点，与 Agent 对话用的流式端点错误归类一致但不验证流式。

---
## v0.76 失败三步收口 · 失败块写清「还留着什么」，改好配置回来能从停下的那步接着做，toast 只是补充

`docs/PRODUCT.md` §19.2–19.3 定下失败态的三条产品规则：失败要留住现场、只给一个主动作、中断是待办；§19.5 的三条验收（:521 / :522 / :524）要求失败块能说清「已完成 N 步 / 保留了什么」，401 去设置改好回来后仍在同一个任务上接着做、步数不丢，且任何失败都不让 toast 当唯一载体。v0.70–v0.75 已有失败块、失败时间线合并、等待/超时与恢复条，但还差三处回执：① 失败块只说原因（如「模型连不上了」），没说还留着什么；② 401 的失败块只有「去设置 / 稍后」，改好配置回来没有「接着做」可点；③ 续跑时「已从第 N 步接着做」只闪一下 toast，界面上留不下来。v0.76 用 `lib/failInfo.ts` 的增补 + `AgentCard.vue` / `AgentDrawer.vue` 两块界面把它们补齐；Rust 侧只在 `agent.rs::record_failure` 写失败事件时多带 `step` 与 `kept` 两个正整数，不改状态机、不加表、不加命令（仍 164 个）。

**三条决定**

1. **失败块先讲影响，再给一个主动作。** 失败块 `.fail` 的描述下面多一个 `ul.fi-keep[data-keep]`，最多三行：`已完成 N / T 步 · 做过的都留着`（还没完成一步时是「还没完成一步 · 现场都留着」）；`已做成 M 件（note.search、todo.list）`（没做成时是「还没做成事」，超过 3 个工具显示「… 等」）；同一个原因连停 ≥2 次时多一行 `同一个原因已停 K 次`。纯函数 `keepInfo(events, taskStep, code)` 从最后一条 `failure` 事件的 `payload.step / payload.kept` 取数（旧事件缺字段时退回任务步数与事件流里 `kind === 'tool'` 的条数），`failImpact(info, total)` 把它排成上面那几行；不编造数字。
2. **改好配置回来，仍是同一个任务、同一个步数，并且有「接着做」可点。** 401 / NO_MODEL 的失败块默认仍首推「去设置」、次按钮「稍后」。在设置页保存模型（`model_set` 成功 → `bumpModel()` 把 `bus.ts` 的 `modelBumpedAt` 记为当前时刻）之后，`failViewAfter` 收到 `modelFixed: modelFixedSince(modelBumpedAt, 最后一条 failure 的 created_at)` 为真：这两个码的按钮换成主动作「接着做」+ 次按钮「稍后」，`alt: false`——点它走 `actFail("retry")` → `agent_resume`，后端从原任务的 `step` 续跑，不新建任务、已完成的工具不重跑。若同一处已连停 ≥2 次，描述追加「同一处已经连停 N 次，这次从停下的这步接着做，前面做过的不会重跑。」。
3. **续跑回执留在界面上，toast 只是补充。** 续跑期间卡片 `.run` 的任务区与抽屉 `.task` 里会出现 `div.r-echo[data-echo]`：普通续跑写 `已从第 N+1 步接着做 · 前面 N 步不重跑`（`retryNote(resumedFrom)`；从第 0 步起是「从头接着做 · 还没有已完成的步」），点「换个做法」续跑写 `换个做法 · 已从第 N+1 步接着做 · 前面 N 步不重跑`；普通新任务起手没有这一行。同一文案的 toast 只是顺手提示；完成/失败/恢复条/回执本身是界面文本。连败但没改配置的情况：首按钮本来是 `retry` 的码（如 MODEL / TIMEOUT / STEP）连停 ≥2 次后首按钮换成「换个做法」（`retry_alt` → `agent_resume_alt`）；401 / NO_MODEL 连败时仍保留「去设置」，描述追加「同一处已经连停 N 次，先停一下——改好配置后再从停下的这步接着做，已经做过的不会重跑。」。

**实现与验证**

- 纯函数 `helm/app/src/lib/failInfo.ts` 新增导出：`keepInfo(events, taskStep, code) → { steps, kept, tools, attempts }`、`failImpact(info, total)`、`retryNote(resumedFrom)`、`resumeEcho(events)`、`modelFixedSince(modelBumpedAt, lastFailAt)`；`failViewAfter` 选项表加 `modelFixed?: boolean`。`node helm/app/src/lib/failInfo.ts` 自测 141 项断言全过（原 83 项 + v0.76 新增 58 项）。
- 后端 `helm/app/src-tauri/src/agent.rs`：`record_failure` 在写 `kind = 'failure'` 的 payload 时补 `step`（读 `agent_tasks.step`，即已完成步数）与 `kept`（本次事件流里 `kind = 'tool'` 的条数），原 `code / note / streak / hint` 不变；`list` 排序 `ORDER BY updated_at DESC, id DESC`（v0.75 起）。单测 `failure_events_count_same_code_streaks_and_reset_on_resume` 增补了两次 `record_failure` 的 payload 断言；`cargo test --lib` 300 passed。
- 前端 `helm/app/src/cards/AgentCard.vue` 与 `helm/app/src/components/AgentDrawer.vue`：新增 `lastFailAt / kept / impact / resumeBack` 计算属性，`fail` 选项带 `modelFixed`；失败块插入 `ul.fi-keep[data-keep]`，任务区插入 `div.r-echo[data-echo]`（`resumeBack && running`）；`actFail('retry')` 与抽屉 `resume()` 的 toast 改用 `retryNote(t.step)`，`retry_alt` 的 toast 也换成 `retryNote`。`lib/bus.ts` 新增 `modelBumpedAt`，`bumpModel()` 时更新。`vue-tsc --noEmit` 通过。
- 真机 CDP 验收（最终 exe `8944E3B5…885B` + 真实 Rust 后端 + SQLite；干净库还原、本地假 OpenAI 端点、`model_set` 指向 mock、`pref.v1 = {autonomy:'auto'}`）：**v1 5/5 + v2 21/21 + v3 32/32 + v4 31/31 = 89 项全过**。覆盖：401 停在第 3 步时失败块两行影响说明（`已完成 3 / 12 步 · 做过的都留着`、`已做成 3 件（note.search、todo.list）`）与「去设置 / 稍后」；503（MODEL）失败块两行影响说明、「再试一次 / 去设置」、payload 带 `step=3, kept=3, streak=1`；点「再试一次」→ 运行中出现 `r-echo`「已从第 4 步接着做 · 前面 3 步不重跑」→ 同一任务 id 变 done、tool 事件仍 3 条不重跑、router 写「从第 4 步接着做 · 前面 3 步不重跑」；MODEL 连败两次 → 影响说明三行（第三行「同一个原因已停 2 次」）、首按钮变「换个做法」、描述带连停句；点「换个做法」→ 回执「换个做法 · 已从第 2 步接着做 · 前面 1 步不重跑」、alt 事件与 router 已记、工具仍 1 条、同一任务 done；抽屉里 401 → 失败块两行影响说明与按钮「去设置 / 稍后」→ 点「稍后」出恢复条 → 点恢复条「接着做」→ 抽屉回执「已从第 3 步接着做 · 前面 2 步不重跑」→ 同一任务 done、工具仍 2 条、回复末条是续跑后的答案；抽屉里 MODEL 连败 → 三行影响说明、首按钮「换个做法」→ 回执「换个做法 · 已从第 2 步接着做 · 前面 1 步不重跑」→ done；401 后点卡片「去设置」真的打开设置窗口停在 Agent 页模型表单（Base URL 是 mock 地址）→ 改值并点「保存」出现「已保存 · 标题栏胶囊会跟着变」→ 关设置后卡片失败块首按钮变为「接着做」（非幽灵）次按钮仍「稍后」、影响行仍在 → 点「接着做」→ 回执「已从第 3 步接着做 · 前面 2 步不重跑」→ 同一任务 done、工具仍 2 条、末条 result 是续跑后的答案。
- 产物：`helm/Helm.exe` 12992512 B sha256 `8944E3B5CDB065C7E7F53B56F44CB08FE47C29EA7116BBCCE8B5C39D40FA885B`；`helm/Helm_0.76.0_arm64-setup.exe` 3824540 B sha256 `67F23EE7A66665803FA02AE60A2B9B7DDC5B707E9DF6C09E6509D18833EC3B43`；版本六文件 0.76.0；四份文档同步；测试后已还原干净库（sha256 `052F1751…A3B8`，647168 B）。

**已知限制** 影响说明的「已做成 M 件」按事件流里全部 `kind = 'tool'` 的成功工具事件累计（含只读工具查询，换做法补上的工具也累计进去），口径是「这趟任务一共拿到多少个工具结果」而不是「改动了多少东西」；旧事件没有 `step / kept` 字段时，步数退回任务当前 `step`、件数退回事件流统计。401 / NO_MODEL 的失败块只有在保存过模型配置（含保存后未真正修好）后才把首按钮换成「接着做」；没保存过时 401 仍首推「去设置」，此时可点「稍后」收成恢复条再从恢复条点「接着做」。连败提示句里写的是「停一下——换个做法再试，或者稍后从这里接着做」，但 MODEL / 401 的第二按钮实际是「去设置」而不是「稍后」（MODEL 可先点「去设置」再回来，按钮变「接着做」；401 保存后首按钮也变「接着做」），文案与次按钮名不完全一一对应。`r-echo` 只在运行中显示，完成后与完成牌同时消失（记录仍留在时间线里）。子任务的失败不单独出失败块；没有做长时间真实使用的统计。

---
## v0.75 恢复窗收口 · 被叫停 / 关窗打断 / 失败稍后的任务，24 小时内从卡片和抽屉一条虚线恢复条接着做；过期沉进「最近任务」

`docs/PRODUCT.md` §19.5 与 `docs/AGENT.md` §14.3、`docs/DESIGN.md` §20.5 写了「中断不是终点，是一条待办」：中断后留一条「接着做：<目标> · 停在第 N 步」，24 小时内有效，过期沉到「最近任务」。但真身此前只有 v0.72 等待超时的失败块，被叫停（`agent_stop` → `handoff`）、关窗打断（冷启动 recover）、失败后点「稍后 / 算了」都直接停在终态，既没有恢复条，也没有 24 小时口径——`agent_recent` 把所有终态任务都一直挂在卡片上。v0.75 把这条”待办”补成前后端一致的一件东西：前端 `lib/resume.ts` 纯函数判「这条是不是停住等你接着做、还能做多久、该说什么话」，`AgentCard.vue` 与 `AgentDrawer.vue` 画虚线恢复条；后端 `agent::list` 把 24 小时外的终态沉出「此刻」，交给「最近任务」。不改状态机、不加表、不加命令。

**三条决定**

1. **什么样的终态算「停住了」：看它怎么停的，不是看状态名。** `handoff` 有两种——预算 / 步数走满交回（`走了 12 步还没完，剩下的交给你`）是正常完成牌 hand；用户叫停（`result` 是「你叫停了，就这样」）或上次关窗打断（recover 句）才是恢复条。`lib/resume.ts` 的 `resumeCause(status, events)` 倒着找最后一条 `result` / recover 事件：叫停 → `"stop"`、关窗 → `"recover"`，否则 `null`；`resumeClosed(status)` = `done / handoff / failed`。`failed` 则在用户点了「稍后 / 不用了」把失败块收起（`failHidden`）后收成恢复条，副行换成「这一步没成 · 已完成 n 步，不用重来 · 还能接着做 X」——不冒充叫停，也不丢现场。`resumeSubline(step, updatedAt, now, cause)` 拼副行：`你叫停了 | 上次关窗打断了 · 停在第 n+1 步 · 已完成 n 步，不用重来 · 还能接着做 <人话时长>`，时长与 v0.74 回来块共用向下取整规则（满一小时 5 分钟一档、不足一小时精确到分）。
2. **恢复条是一块新界面，不是把完成牌改一改。** 卡片（`AgentCard.vue`）在失败块之前加 `div.resume-bar[data-resume]`：左边 `接着做：{{task.goal}}` + 副行，右边「接着做」（主按钮，复用 `actFail("retry")`——同一套续跑：从停下的 step 接着做，已完成的步不重跑）与「算了」（幽灵：本地 `markResumeDropped(id)`，不写库、不写时间线、不删记录，只在共享 `bus.ts` 的 `resumeDroppedIds` 里记一笔，卡片和抽屉看到的是同一个集合）。`resumeMode` 为真时：状态章显示「停住了」，不显示完成牌 / 简报 / 建议 chips，输入框占位换成「接着说一句，或者点上面「接着做」」。抽屉（`AgentDrawer.vue`）的恢复条 `div.resume[data-resume]` 挪到 `.task` 块之外（原来藏在收起态里不显示），头部 `closedHead` 对停住的 handoff 给「停住了 · 等你接着做」（recover 给「停住了 · 上次关窗打断」），dirty 标「交回给你 · 不算失败」；点「算了」后头行变「交回给你 · 不算失败」、任务块写「这次先不做 · 记录还在最近任务里」，后端不动。抽屉恢复条带「恢复窗已过 · 从最近任务里还能接着做」的变体。
3. **24 小时是一道数据闸，也是一次当场收起。** 后端 `agent.rs::list` 的 SQL 改为 `status NOT IN (done,handoff,failed) OR updated_at >= now - ARCHIVE_TTL_MS`，即「没收尾的（planning / acting / waiting）多久都在，已收尾的只在最后一次更新起 24 小时内出现」；超过的归 `archive()`（「最近任务」面板）管，两边同一个 `ARCHIVE_TTL_MS`。排序从 `ORDER BY id DESC` 改为 `ORDER BY updated_at DESC, id DESC`——从「最近任务」把一条旧任务接着做完成后它的 `updated_at` 刷新为现在，卡片随之把它当最新的一条跟上。前端 `resumeExpiredNow` 每 500ms（与等待态同一个 tick）重算 `now - updated_at >= 24h`：到点不必刷新页面，卡片当场回「待命」简报、无完成牌 / 失败块 / 恢复条；抽屉打开的若正是那条已沉的，头部回「没有在跑的」。收起的任务在「最近任务」里仍可点开：抽屉头行「停住了 · 恢复窗已过」、任务块写「已沉进「最近任务」，从这儿还能接着做。」，恢复条副行「恢复窗已过 · 从最近任务里还能接着做」，按钮照旧——接着做跑完（`done`）后 `updated_at` 刷新，它又回到「此刻」，卡片显示「做完了」+ 完成牌。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/agent.rs`：`list(db, limit)` 的 WHERE 加 24 小时口径、`ORDER BY updated_at DESC, id DESC`；`archive()`、状态机、命令均不变（仍 164 个，迁移仍 M0001–M0022）。测试 `list_keeps_open_tasks_and_only_recent_closed_ones` 补 revived 断言（刚从「最近任务」续完的旧任务 `list(&db, 5)[0].id == revived`）。`cargo test --lib` → `300 passed; 0 failed`。
 - 前端纯函数 `helm/app/src/lib/resume.ts`：`RESUME_TTL_MS = 24h`、`STOP_MARK`、`RECOVER_MARK`、`resumeClosed / resumeCause / wasInterrupted / resumeExpired / resumeLeftMs / resumeLeftText / resumeSunk / canResumeOnCard / resumeSubline`，末尾自测 **44 项断言**（`node helm/app/src/lib/resume.ts` 输出「resume: 全部自测通过（44 项断言）」）。`lib/bus.ts` 加共享的 `resumeDroppedIds`（`markResumeDropped / unmarkResumeDropped`），卡片与抽屉的「算了」互相即时同步；任务离开终态（重新开跑）时自动清掉标记。
 - `cards/AgentCard.vue`：恢复条 `div.resume-bar[data-resume]`（虚线 lime 底）在失败块之前；`resumeKind / resumeExpiredNow / resumeDropped / resumeMode / resumeLine / resumeLeft`、`actResume(drop)`；`stateLabel` 在 `resumeMode` 给「停住了」、24h 过期回「待命」；`doneVisible` 对中断的 handoff 永不出完成牌；`failVisible / runVisible` 与简报在过期态收起；过期回「待命」简报（「HH:MM · 待命」）。样式 `.card.resume`、`.resume-bar .ars-l b/span`、`.ars-a`。
 - `components/AgentDrawer.vue`：恢复条移出 `.task` 块并加 `data-resume`；`archivedView`（任务不在 `agent_recent` 里、只能从「最近任务」打开）决定过期时是否仍给「接着做」；`refresh(preferNewest)`——打开抽屉时若此前停在一条已收尾的旧任务而「此刻」还有更新的任务，就自动跟到最新那条；`closedHead / done / fail / resumeBar / resumeLine` 的停住与过期分支；`dropResume()` 走共享集合并 toast「好，这次不做 · 记录还在最近任务里」。
 - 版本统一 0.75.0（`package.json`、`package-lock.json` ×2、`tauri.conf.json`、`Cargo.toml`、`Cargo.lock`、`ipc.ts`）；`vue-tsc --noEmit` EXIT 0；`ipc.ts` mock 的 `agent_recent` 同样按 24h 过滤。
 - 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite WAL；干净库还原后 `_v075_prep.mjs` 关掉定时触发器、把模型 `base_url` 改到本地假 OpenAI 端点 `http://127.0.0.1:18775`（保留钥匙串里的 Key），由真实 `drive` 循环驱动；24h 时间流逝用 `node:sqlite` 直改 `agent_tasks.updated_at` 模拟）：**v1 24/24**（卡片侧：「W1 中断后接着做」叫停→状态章「停住了」+ `.resume` 类 + 虚线 lime 恢复条、主标题「接着做：W1 中断后接着做」、副行「你叫停了 · 停在第 1 步 · 已完成 0 步，不用重来 · 还能接着做 23 小时 55 分」、按钮「接着做 / 算了」、无完成牌 / 失败块 / 进度条 / 简报；点「接着做」续跑完成；「W2 失败不用了」走完等）+ **v3 31/31**（抽屉侧：D1 叫停→抽屉恢复条与头行「停住了 · 等你接着做」、副行同款、无完成牌→点「算了」→恢复条消失、头行「交回给你 · 不算失败」、任务块「这次先不做 · 记录还在最近任务里」、后端仍 handoff 事件不变→关抽屉卡片同步无恢复条；D2 401→卡片「稍后」→恢复条「这一步没成 · 已完成 0 步…」→抽屉点「稍后」→恢复条→「接着做」→ `done`、完成块「做完了 · 1 个任务」、结果「D2 抽屉接着做完了」；E1/E2 卡片点「算了」↔抽屉同步，后端仍 handoff 无新事件）+ **v4 36/36**（边界与沉底：叫停后 updated_at 改到 23h59m 前仍恢复条「还能接着做 1 分钟」、`agent_recent` 含它且 `agent_archive` 不含；改到 24h+ 后卡片回「待命」简报、无恢复条 / 完成牌、`agent_recent` 不含而 `agent_archive` 含 handoff；「最近任务」面板列出 X1 带「接着做」与标签→点开抽屉头行「停住了 · 恢复窗已过」、任务块「已沉进「最近任务」，从这儿还能接着做。」、恢复条副行「恢复窗已过 · 从最近任务里还能接着做」→点「接着做」→ 后端 `done`、结果「X1 从最近任务续上了」、关抽屉卡片又回「做完了」+ 完成牌、`agent_recent` 又含它；X2 401→失败块「模型连不上了」→距过期约 5 秒刷新仍显示→到点未经刷新卡片自己收起回「待命」、无失败块 / 恢复条 / 完成牌、`agent_recent` 不含而 `agent_archive` 含 failed、抽屉「没有在跑的」；X1 done 改到 23h 前仍出完成牌、24h+ 后收起、`agent_archive` 仍留记录；E4 在跑任务 `updated_at` 改到 25h 前仍留在 `agent_recent`、不进 archive，刷新页面卡片仍挂着它（等待中），迟到回话完成后正常 `done`、`updated_at` 刷新又回 24h 内）。另 `_v075_v1f.mjs` 卡片侧「走满步数交回 / 叫停后算了」10 项中 9 项通过，唯一 FAIL 是旧脚本断言写了旧任务名（实际 W8 行为正确：走满 12 步 handoff → 状态章「交给你了」+ 完成牌 hand、无恢复条；叫停后算了→恢复条消失、无完成牌、迟到 6s 不覆盖）。
 - 产物：`helm/Helm.exe` 12,988,416 字节，sha256 `c10b0837a935780114da45a2ab0d060093cf2a7520acbc7d64e2f09a82fb6bc03`；`helm/Helm_0.75.0_arm64-setup.exe` 3,821,468 字节，sha256 `fe04c80971b2390393d1589b9927083dc4cc8e1141412a6c83af4718a0daa7cc`（`tauri build` TAURI_EXIT=0；版本六处 0.75.0）。
 - 清理：验收后停掉 Helm 与假端点，`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`）；`helm/_v075_*` 全部临时脚本与 mock 计划 / 日志、`%TEMP%` 下本轮构建 / 运行 / 验收日志与备份已删。
 - 已知限制：恢复窗只作用于顶层任务的卡片与抽屉——子任务 / 队列里的条目仍由各自面板展示；预算 / 步数走满显式交回、以及正常 `done` 仍走完成牌，不进恢复条；恢复条只认叫停句与关窗 recover 句两种 `result`，旧库里由别的途径进入 `handoff` 的任务按完成牌 hand 显示；「算了」只在本次进程的内存共享集合里，重启后又会出现（后端记录未改）；24h 到期的收起靠每 500ms 的 tick（界面层），数据层的过滤在下次 `agent_recent` 刷新生效；验收里用直改 `updated_at` 模拟时间流逝，把在跑任务的 `updated_at` 改到 25 小时前会造成等待秒数显示很大（人造现象，不影响状态）；抽屉关闭期间新跑完一轮任务，再打开时会自动跟到最新那条而不是停在旧任务上。

---
## v0.74 回来块收口 · 走开一阵回来，第一屏把「做完 / 要你 / 挡下」说清：卡片与抽屉都能看，处理完即时更新

`away.rs` 已经能在离开 5 分钟以上时收出三组——做完了（离开时段内 `done / handoff` 的顶层任务）、要你（全部 `waiting` 的顶层任务）、挡下了（离开时段内被挡下且未读的通知）——`AgentCard.vue` 与 `AgentDrawer.vue` 也各画了一块回来区。但 `docs/PRODUCT.md` §25.6、`docs/DESIGN.md` §26 与 `docs/ARCHITECTURE.md` §24.5 要求的几件还差一截：要你的一条被处理后「不重新查全量，前端把该条从 need 移到 done 头部」没做（处理完还停在任务里、回来块数字不动）；处理动作不写持久回执（`approval.granted` / `approval.skipped` / `task.answered` 三个事件全项目没有）；时长按分钟直截，休眠 8 小时 3 分回来显示「8 小时 3 分」而不是「8 小时」；卡片回来时若同时有 `waiting(ask)` 的提问牌会叠在回来块下面把卡片撑到溢出。v0.74 把这四处一起补齐，不改 `away::collect` 的统计口径、不改任何业务状态机。

**三条决定**

1. **要你处理就留回执：写新的 kind，不写已读、不进对话。** `agent.rs` 新增 `note_approval_resolved(db, task_id, name, action, cid)` 与 `note_answered_resolved(db, task_id, call_id, action, say)`：允许写 `kind = "approval.granted"`、tool 为工具名、summary `你放行了「shell.run」`（`always` 追加 ` · 本会话不再问`）、payload `{call_id, tool, action}`；跳过写 `approval.skipped`、`你跳过了「shell.run」`；回答写 `task.answered`、tool `ask_user`、summary 同 `answered` 那句、payload `{call_id, action}`（`submit / guess`，`later` 不算处理完）。它们只是回执，不改 `answered` 事件本来的写法，`transcript()` 只读 `thought / alt / tool`，回执行不会混进模型对话；前端 `readRows` 与 `usedTools` 把它们（连同 `approval / answered`）列进 `RECEIPT` 排除，不会多算一次工具调用或一条未读。实际事件顺序：审批 `approval → tool → approval.granted → result`（`approve` 里先执行再写回执），提问 `ask → (guessed) → answered → task.answered → tool → result`。
2. **回来块是快照：处理完只在本地把那条从「要你」挪到「做完」的头上。** `lib/away.ts` 新增 `awayResolved(taskId)`：在 `away.need` 里找到该 id，摘掉、以 `{label:"", meta:当前 HH:MM, why:null}` 塞到 `done` 头部（`need / done / held` 三段计数即时变），若 `awayPeek` 为真置回 false 让抽屉回到回来块；`need` 变空就 `armTimer()` 开始 4 秒自动收起倒计时。调用点三处：`AgentDrawer.decide()` 成功后、`AgentCard.decide()` 成功后、`lib/ask.ts::submitAsk()` 提交成功后——即三个能把 waiting 变走的入口。不重新 `away_state`、不重查库（`ARCHITECTURE §24.5`）。抽屉新增 `awayPeek` 显示态：从回来块点一条「要你的」进去时 `openAwayTask(id)` 置真，抽屉头部只留一条 `‹ 回到回来块 · 正在处理你要的那一件 · 要你的还剩 N 件` 的 `.away-back`，正文交给任务/审批/提问牌；处理完自动回块，或随时点回去看三段新数字。`dismissAway(kind)` 三种收法：`auto`（要你=0 倒计时到点）只清本地、调 `away_dismiss {kind:'auto', seen}` 写 seen 游标，不写 `away.dismissed` 时间线事件；`mark_all_read` 由后端把离开时段内 `held=1 且 read=0` 的通知标已读并写 `away.dismissed … 全部标已读`；`continue` 只写 `away.dismissed … 好，继续`。倒计时只在要你=0 时出现，鼠标停在卡片回来块上（`awayHover`）暂停、移开继续，要你非 0 时没有倒计时也不自动收。
3. **时长说人话：满一小时按 5 分钟一档往下取，不足一小时精确到分。** `away.rs::span_text` 原来对分钟数直接截断；现在 `raw = ms / 60000`，`raw < 60` 时 `mins = raw.max(1)`（5 秒也至少说 1 分钟），否则 `mins = raw / 5 * 5`；再拼 `h 小时 m 分 / h 小时 / m 分钟`。结果：8 小时 3 分 →「8 小时」，8 小时 7 分 →「8 小时 5 分」，2 小时 15 分 45 秒 →「2 小时 15 分」（正好过 15 分钟门槛），2 小时 19 分 →「2 小时 15 分」，1 小时 59 分 →「1 小时 55 分」，59 分 59 秒 →「59 分钟」；`ms < 0` →「未知时长」；`>= 24 小时` →「1 天以上」（`since` 同时被夹到 `now - 24h`）。卡片与抽屉共用同一个 `span`，所以两处数字一致。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/agent.rs`：`note_approval_resolved / note_answered_resolved`（在 `approve()` 写完 `set_status(acting)` 之后、`answer()` 写 `answered` 之后调用）；`transcript()` 不变（只读 `thought / alt / tool`）；新增测试 `resolved_receipts_write_distinct_events_apart_from_read_cursor`，断言五种动作（allow / always / skip / submit / guess）写的 kind、tool、summary、payload，且没有一条 `answered`，`transcript` 仍只有 system + user 两条。`away.rs::span_text` 取整改为 5 分钟档，`span_text_reads_like_a_person` 补断言（8h3m / 8h7m / 2h15m45s / 2h19m / 1h59m / 59m59s / 5s / 负值 / ≥24h）。不改表结构（迁移仍 M0001–M0022，`schema_version = 22`）、不加 Rust 命令（仍 **164** 个）；`cargo test --lib` → `299 passed; 0 failed`。
 - 前端 `helm/app/src/lib/away.ts`：`awayResolved(taskId)`、`awayPeek`（`openAwayTask` 置真，`dismissAway / awayResolved / loadAway` 在合适时复位）、`awayHover(on)`；`armTimer / clearTimer` 4 秒倒计时只在 `awayNeed.length === 0` 时启动。`lib/ask.ts::submitAsk` 成功后调 `awayResolved(st.taskId)`（`laterAsk` 不调）。`cards/AgentCard.vue`：`awayRow(n)` 先置 `awayPeek = true` 再打开抽屉；`decide()` 成功后 `awayResolved(t.id)`；CSS `.card.away` 的隐藏清单补上 `.ask` 与 `.ask-resume`，回来块出现时提问牌 / 审批牌 / 运行条一起让位，卡片不再被撑高溢出。`components/AgentDrawer.vue`：`openAwayTask(id)`、`away-back` 条、`ag-away` 的 `v-if` 加 `!awayPeek`、`.body` 的 `away` 类同理；`readRows` 排除 `approval.granted / approval.skipped / answered / task.answered`，`usedTools` 跳过 `RECEIPT = [approval, answered, approval.granted, approval.skipped, task.answered]`；时间线两处（子任务 `kidLines` 与主时间线 `failLines`）为三种回执加标签——`approval.granted` → 青柠 `.tag.ok`「已放行」、`approval.skipped` → 琥珀 `.tag.amber`「跳过」、`task.answered` → `.tag.ok`「已答」。`lib/ipc.ts`：`AgentEvent.kind` 联合追加 `"approval.granted" | "approval.skipped" | "task.answered"`；mock 的 `agent_approve` 记下工具名后写 `approval.skipped / approval.granted`，`agent_answer` 在 `answered` 后写 `task.answered`（`later` 不写）。版本统一 0.74.0（六处：`package.json`、`package-lock.json` ×2、`tauri.conf.json`、`Cargo.toml`、`Cargo.lock`、`ipc.ts` ×5）；`vue-tsc --noEmit` EXIT 0。
 - 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite WAL；干净库还原后用 `_v074_seed.mjs` 直接播入离开 2 小时 15 分的现场：两件 `waiting(approval)`（`shell.run echo helm-074-a`、`note.append` 写笔记 #1）、一件 `waiting(ask)`（`今晚想吃什么？`，在家做 / 出去吃）、两件离开时段内 `done / handoff`、一件 `failed`、两条离开时段内被挡下未读通知与一条已读旧挡下，并把 `pref.v1.triggers` 全关、`notify.quiet = 00:00-00:00`；本地假 OpenAI 端点 `http://127.0.0.1:18774` 经 `model_set` 改 `base_url`、保留钥匙串 Key，驱动审批 / 提问续跑的真实 `drive`；产品代码验收期间零改动）：**v1 55/55**（A 卡片回来态：`.agent-away`、状态章灰 `等你 3 件` 圆点静止、头部 `你走开时 · 2 小时 15 分` / `看 7 件 ›`、`.aw-need` 只列 shell.run 与 note.append 两条 + `.aw-note`「还有 1 件要你 · 都在抽屉里」、`.aw-foot`「做完 2 · 挡下 2」、要你非 0 无倒计时、`.ask` 被隐藏、卡片高 293px 不滚动；抽屉三段「要你的 3 / 做完了 2 / 挡下了 2」各带解释，`↳ why` 只在挡下段；B 点卡片「看一眼」→ 抽屉让位给 `shell.run` 审批牌、`.away-back`「要你的还剩 3 件」→ 允许 → 自动回块「要你 2 件 · 做完 3」；库中任务 101 事件 `router, approval, tool, approval.granted(shell.run, allow, call-a1), result`，`tool` 真跑了 `echo helm-074-a`；C 点「答一句」→ 提问块摊开 → 「先放着」不写 `task.answered`、恢复条出现 → 「接着做」→ 选「在家做」→「就这样 · 继续」→ done，「要你 1 件 · 做完 4」；事件含 `answered`（choices 在家做）与 `task.answered(ask_user, submit, call-c1)`；D 抽屉里处理最后一件 note.append → 允许 → 笔记 #1 内容末尾真的追加 `v074-b`、任务 102 有 `approval.granted`；卡片「要你=0」→ 状态 `回来了`、`.aw-need.none`「✓ 没有要你处理的 —— 它自己收好了」、无按钮、`.aw-foot`「做完 5 · 挡下 2」、`4 秒后自己收起` → 约 4 秒后自动收起（`away` 类消失、状态回「做完了」、全局 toast「收起 —— 什么都没有要你处理的」），自动收起不写 `away.dismissed`，`seen_at` 被写为当前时刻，挡下通知仍未读）。**v2 27/27**（P 抽屉点挡下段一行 `away_held_seen`：记忆 +1、toast「记下了 · 这一条没丢，也没动」，通知与任务不动；Q「好，继续」→ 收起、写 `away.dismissed`（task_id 0）「回来这一趟 · 看了 7 件 · 好，继续」、三件仍 waiting、通知未读与预算不变；R 把离开时长改为 8 小时 3 分 → 卡片 `你走开时 · 8 小时`、`away_state.span`「8 小时」、总述「离开 8 小时（…起）」；点「全部标已读」→ 收起、两条被挡下未读通知 read 0→1、写 `away.dismissed … 全部标已读`、任务状态一个没变；S 只离开 25 分钟 → 头部「25 分钟」、foot「做完 0 · 挡下 0」（更早的完成不计入这一趟）、「看 3 件 ›」；从抽屉「要你」处理 shell.run 后即时「要你 2 件」；对提问任务点「按最可能的来」→ 只把选项按 `likely` 点上（`.aq-opt.on`「1 在家做」，未入库）→ 再点「就这样 · 继续」才提交，`task.answered` 记 `action: "guess"`，`answered` 的 `answers[0]` 带 `assumed: true` 与 `choices: ["在家做"]`，另有 `guessed` 事件 summary「今晚想吃什么？」按「在家做」理解，toast「收到 · 有 1 处按假设做的，等下会标在结果里」；三件全处理完 → 卡片 ✓ 无按钮、显示倒计时；鼠标停在回来块上 2.3 秒倒计时文案不变（暂停），移开后 4.8 秒内自动收起）。
 - 产物：`helm/Helm.exe` 12,985,856 字节，sha256 `7c7eeb2f2ec4c216ea2d488b65f1c1b17945a6f37f79c13d43fe5ec9b1a750c8`；`helm/Helm_0.74.0_arm64-setup.exe` 3,816,662 字节，sha256 `e44eca0e49a5151f8675e0a035d96c180f2c124e839d9789012eeb33f4b37cf8`（2026-12-20 04:51 构建，`tauri build` TAURI_EXIT=0；版本六处 0.74.0；`cargo test --lib` 299 passed；`vue-tsc --noEmit` EXIT 0；命令 164）。
 - 清理：验收后停掉 Helm 与假端点，`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`）；`helm/_v074_*` 全部临时脚本与 mock 日志、`%TEMP%` 下本轮备份 / 构建 / 运行 / 类型检查日志与截图已删。
 - 已知限制：回来块是快照不是实时视图——`awayResolved` 只改本机前端内存里那份 `away`，不重查库；经其他入口处理的任务（如在设置页或别处）不会即时挪段，要等下一次 `loadAway`（启动、窗口重新可见或 `awayTouch` 距上次 ≥5 分钟的交互）；「要你」恒为所有 `waiting` 顶层任务（不受离开时段限制），而「做完 / 挡下」只统计离开时段内发生的（离开 25 分钟时更早的完成不计）；自动收起（`auto`）只写 `seen_at` 游标不写 `away.dismissed` 事件，也不把挡下通知标已读；悬停暂停只在总览卡片的回来块上（`mouseenter / mouseleave`），抽屉里没有悬停暂停；回执事件只落在 `agent_events` 供时间线与审计用，不进入模型 `transcript`；卡片回来块真机高约 191px（卡片总高 293px、不滚动），比 `DESIGN.md` §26 按 1600×1000 原型写的 138px 大一些，因为真身字号与行距更大；假端点只回 `content`，审批与提问后的「继续做完」走的是真实 `drive` 与真实落库，但模型不是真模型。

---

## v0.73 通知面板收口 · 静默时段 / 被挡下 7 天可查 / 静音与「已静默」/ 设置 → 通用 → 通知

`docs/DESIGN.md` §21 与 `docs/PRODUCT.md` §20.7 早就定了通知的三条边界：晚上 22:00 到早上 08:00 是静默时段，这期间的非固定日程通知不打扰、进「被挡下」并写清「静默中 · 08:00 后再说」；被挡下的消息不是丢了，7 天内都能查；静默时段、打扰预算与保留天数在「设置 → 通用 → 通知」里。到 v0.72 为止 `notify.rs` 只有静音（手动到 18:00）、专注、同标题重复与每日 3 次预算四道闸，没有静默时段；`list` 只取今天，被挡下的过一天就看不到；面板静默时仍显示「还能主动 N 次」。v0.73 把这几件事补齐，不改预算与专注闸、不改 `drive` 与审批。

**三条决定**

1. **静默是一道独立的闸，只挡非固定日程。** `notify.rs` 新增 `QUIET_FROM = "22:00"` / `QUIET_TO = "08:00"` / `HELD_DAYS = 7` 与 `quiet_window / hhmm / fmt_hhmm / in_quiet / quiet_until`：窗口存在 settings 的 `notify.quiet`（形如 `22:00-08:00`），缺省或写坏了回默认值；起止相同视为关掉；跨零点（如 22:00–08:00）按 `cur >= from || cur < to` 判。`push_full` 的闸序变成 静音 → **非 ritual 且静默中**（`why = 静默中 · HH:MM 后再说`）→ 专注 → 今日同标题重复 → 预算；固定日程（`ritual = true`，如晨间简报）不受静默影响、也不耗预算。所以静默中预算条上的三格不减少——它们只是没被用掉，面板按 `state.quiet` 把三格变暗、右侧写「已静默」。
2. **被挡下的留 7 天，今天正常照旧。** `list(db)` 改为委托 `list_at(db, now)`：查询条件从「`day = ?1`」放宽成「今天的正常 + `held = 1 且 created_at >= now - 7 天`」，`LIMIT 120`，取回后在 Rust 里拆成两组——今天的正常按 `id` 升序在前，被挡下按 `id` 降序（最新在前）接在后面。新的清理函数 `purge_old(db, now)` 删掉 `held = 1 且 created_at < now - 7 天` 的行；`sched.rs` 的每分钟 `housekeeping` 先调它再调既有的回收站清理。`state(db)` 多返回 `quiet_from / quiet_to / quiet` 三个字段；新增 `set_quiet(db, from, to)` 校验 `HH:MM`、写入 `notify.quiet` 并补零（如 `6:05` → `06:05`）。
3. **界面照 `state` 说话：静默时写「已静默」，往日被挡下标日期。** `NotifyPanel.vue` 的副标题由三处拼成：预算计数 + 「晨间简报不计」+ 「静默 22:00–08:00」（来自 `state.quiet_from / quiet_to`）；`state.quiet` 时 `.nt-segs` 加 `paused` 类（格子暗下、亮格不再用青柠）、`.nb-r` 加 `quiet` 类、文案改成「已静默」；被挡下的抬头在有条目来自往日时追「· 含 N 条往日」，每条往日被挡下的在时间后多一个日期章（如 `12月15日`）。顶部静音副标题改为读 `state.muted_until` 显示真实恢复时刻。`SettingsView.vue` 的「通用」页在外观段后新增 `section[data-notify-settings]`（h5「通知」）：静默时段两个 `input.qtime`（`data-q="from" / "to"`，等宽、居中）+「保存」（未改动时禁用，回车也保存）；打扰预算 `{{ budget }} 次/天` 与「被挡下的保留 7 天」两行只读。保存成功 toast「已设为 HH:MM–HH:MM 静默（· 现在就在静默里）」或「已关掉静默时段 · 随时都可能开口」；坏格式在界面侧先提示「时间写成 HH:MM，比如 22:00 / 08:00」，后端同样拒写。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/notify.rs`：`State` 增 `quiet_from / quiet_to / quiet`；`pub const QUIET_FROM / QUIET_TO / HELD_DAYS`；`quiet_window / hhmm / fmt_hhmm / in_quiet / quiet_until / purge_old / list_at / set_quiet`；`push_full` 在静音之后插入静默闸（`!ritual`）；`state()` 填三个新字段。测试 `tmp()` 默认把 `notify.quiet` 设为 `00:00-00:00` 以免既有用例受当前时刻影响；新增 `quiet_window_math_handles_overnight_and_equal_means_off`、`quiet_holds_non_rituals_with_human_why_and_defaults_to_22_08`（用全新库验默认 22:00/08:00；挡下 / why / 不耗预算 / 固定日程照开 / 静音优先 / 可关 / 坏格式拒写）、`held_history_keeps_seven_days_and_purges_older`（昨天的正常不再列出、6 天前的被挡下保留、8 天前的被 `purge_old` 删除；顺序与 `unread` 只算今天正常）。`sched.rs` 的 `housekeeping` 先 `notify::purge_old(db, now_ms())`；`sched.rs / agent.rs / away.rs` 测试的 `tmp()` 把 `notify.quiet` 关掉。`cargo test --lib` → `298 passed; 0 failed`。
 - 命令：`commands.rs` 新增 `notify_quiet_set(state, from: String, to: String) -> Result<notify::State, String>`（调 `notify::set_quiet`），`lib.rs` 在 `notify_push` 之后注册 → 命令总数 **164**；`notify_push` 之前不 `ping` 前端，v0.73 把它改成第一个参数收 `app: AppHandle` 并在推完调 `agent::ping(&app, out.task_id.unwrap_or(0))`，否则界面开着时新来的通知（尤其是被挡下的、不改未读数的）看不到。
 - 前端 `helm/app/src/lib/ipc.ts`：`NtState` 加 `quiet_from / quiet_to / quiet`；mock 加 `notify_quiet_set`（`HH:MM` 校验同后端、补零、`quiet = from !== to`，返回 state）；版本统一 0.73.0（六处：`package.json`、`package-lock.json` ×2、`tauri.conf.json`、`Cargo.toml`、`Cargo.lock`、`ipc.ts` ×5）。
 - `helm/app/src/components/NotifyPanel.vue`：`quiet / quietFrom / quietTo / heldOldCount / isOlderDay / dayLabel`；副标题、`.nt-segs.paused`、`.nb-r.quiet`「已静默」、被挡下抬头「含 N 条往日」、往日条目的 `.nt-day` 日期章、静音副标题读 `clock(state.muted_until)`；`watch(notifyTick)` 在面板开着时重拉（`bus.ts` 新增 `notifyTick`，`refreshNotify` 每次拿到 `notify_state` 就 +1——被挡下的新通知不改未读数，只盯 `notifyUnread` 会漏刷新）。
 - `helm/app/src/views/SettingsView.vue`：通用页 `section[data-notify-settings]` 与 `loadNotify / saveQuiet / hhmmNorm / quietRe`；`onMounted` 加载通知设置；`vue-tsc --noEmit` EXIT 0。
 - 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite WAL；干净库启动后先把 `pref.v1.triggers` 全关，避免后台晨间简报 / 剪贴板触发写通知干扰预算；时刻约 2026-12-20 04:00 正处于默认静默窗 22:00–08:00 内；产品代码验收期间零改动）：**v1 19/19**（默认静默：面板抬头「今天 0 / 3 次 · 晨间简报不计 · 静默 22:00–08:00」、三格暂停无亮格、右侧「已静默」；被挡下默认折叠、抬头「被挡下的 N 条 · 不是丢了 · 只是没到点 · 含 2 条往日」、展开每条带琥珀 why 与 `12月15日` 日期章、今天正常条目不显示日期章；静默中 `notify_push` 普通通知 → `held=true`、why「静默中 · 08:00 后再说」、`used` 不变；`ritual=true` → `held=false` 且 `used` 仍不变、今天列表带「固定日程 · 不计」章、徽标 = 1）。**v2 10/10**（设置 → 通用 → 通知段：输入 22:00 / 08:00、保存初始禁用；说明里「现在正处在静默时段里」；打扰预算「3 次/天」、被挡下的保留「7 天」；保存 `21:30–08:30` → toast「已设为 21:30–08:30 静默 · 现在就在静默里」、库 `notify.quiet = 21:30-08:30`；非法 `25:00` → toast「时间写成 HH:MM，比如 22:00 / 08:00」且不改库；单数字 `6:05–07:07` 补零存 `06:05-07:07`；起止相同 → toast「已关掉静默时段 · 随时都可能开口」，面板不再 paused、右侧回「还能主动 N 次」；关掉后推两条普通通知均 `held=false`、`used` 0→2）。**v3 27/27**（7 天历史与徽标/静音：手插 8 天前 held、6 天前 held、昨天正常三条，两段 housekeeping（每分钟一次）后 8 天前那条被自动清掉、6 天前的仍保留；被挡下列表含 6 天前那条并带「12月14日」日期章与 why；抬头「含 3 条往日」且不含 8 天前；昨天正常条目不列出、今天正常按 id 升序且 ritual 在前；`unread` 只算今天非 held、徽标显示 3；全部已读后今天条目全带 read、徽标消失、被挡下列表原样；再推第三条 `used=3`、徽标 1；预算用尽时三格全亮、右侧「今天的 3 次用完了 · 明天 08:30 重置」，新通知照常进今天列表末尾；第四条普通通知被预算挡下（why「今天的 3 次用完了 · 明天 08:30 再问」、`used` 仍 3）并出现在被挡下最前，被挡下不增加 `unread`；点单条已读后徽标消失；点「静音到 18:00」→ 副标题「已静音 · 到 18:00 自动恢复 · 仍会攒着」、按钮变「取消静音」，静音中普通通知 why「静音中 · 18:00 后再问」并出现在被挡下最前；取消静音后恢复预算闸；静音+静默同开时 why 取静音；只静默时 `00:00–23:59` → why「静默中 · 23:59 后再说」；改回默认后真机面板自动刷新：副标题 22:00–08:00、三格暂停、右侧「已静默」（即使 `used=3`）——这正是 notifyTick 修复验证的点；静默挡下的三条都在被挡下列表顶部最新在前）。另做空态探针（`helm/_v073_v4.mjs`，收尾已删）：清空 `notifications` 后重开面板，今天 0 次、`used = 0`、默认静默中，空态显示「它今天还没开口 / 下次 08:30 晨间简报。/ 没有可做的事就不提醒——空着是正常的。」，副标题「今天 0 / 3 次 · 晨间简报不计 · 静默 22:00–08:00」，右侧「已静默」。
 - 产物：`helm/Helm.exe` 12,980,736 字节，sha256 `1e4c93abc57d2cf9a397d84542131c0df8fe4e5d4a447ff6c59642be20bc1d4a`；`helm/Helm_0.73.0_arm64-setup.exe` 3,817,487 字节，sha256 `ed97de1c98472cac7564bc3b47217b843e1317e37eba1f402f24581af7bdd339`（2026-12-20 03:58 构建，`tauri build` TAURI_EXIT=0；版本六处 0.73.0；`vue-tsc --noEmit` EXIT 0）。
 - 清理：验收后停掉 Helm，`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`）；`helm/_v073_*` 全部临时脚本、`%TEMP%` 下本轮构建 / 运行 / 测试日志与备份已删。
 - 已知限制：静默窗口只有起止两个 `HH:MM`（每天重复，不支持只在工作日或分多段）；被挡下的 7 天从 `created_at` 起算，到点由每分钟一次的 housekeeping 删，最长可能多留不到一分钟才消失；删除按 `held = 1` 判定，所以早先被挡下、后来转正的不会发生（`held` 不会回写为 0）；往日被挡下用「最新在前」，与今天正常的「旧在前」不同；面板静音按钮的快捷时刻仍固定 18:00（toast 与按钮文案写 18:00，副标题已改为读真实 `muted_until`）；设置页保存后 toast 在设置窗内，面板要等下一次 `notifyTick`（推送、已读、静音切换或面板重开）才刷新，不是跨组件实时广播；`notify_push` 只影响前端推送的那一个事件，定时提醒走 `sched` 自己的循环。

---
## v0.72 Agent「等待中」态 · 慢≠挂：8 秒琥珀等待 / 再等等 / 中断 / 15 秒超时

v0.71 把「停住之后」的时间线收拾干净了，但「还在等模型回话」这段时间界面只会写「处理中」：模型卡了 10 秒、网络断了 20 秒，人分不清它是在干活还是已经死了，忍不住去点重试反而会重复执行。`docs/AGENT.md` `14.1、`docs/DESIGN.md` `20.2–20.3、`docs/PRODUCT.md` `19.5 早就定了规矩：单步超过 8 秒要给一个琥珀色的「等待中」（不是失败），带已等秒数与「再等等 / 中断」两个按钮；到点没回话才算 TIMEOUT。v0.72 把这条「等待」路径接进真实的模型调用与总览卡 / 抽屉两处界面，不改 `drive` 的步骤语义、不改失败事件与续跑 / 幂等。

**三条决定**

1. **等待在后台线程里发生，截止时刻由主线程按表裁。** `agent.rs` 的 `chat_wait` 把 `llm::chat` 放进一个子线程，经通道把结果送回来；`Agent` 内新增等待表 `waiting: Mutex<HashMap<i64, (gen, start_ms, deadline_ms)>>` 与代号 `wait_seq`。主线程以 ≤50ms 的粒度轮询表里的截止时刻：回话到了就收下；到点还没回就用一句「模型 N 秒没回来，超时了。可能只是慢，也可能断了。」返回，`code_of` 认「超时」→ `TIMEOUT` → 照旧 `stall` 写一条 `failure`（label「等太久了」）并置 failed。`llm.rs` 的 90 秒总超时不变，只是它跑在后台，不再决定界面什么时候算超时。每次发请求前把 `agent_tasks.updated_at` 写成「这一刻开始等」并 `ping` 前端，保证秒数从本次调用算起、不会把上一步工具耗时算进去。
2. **「再等等」是续命，「中断」是立刻交回。** 默认第一步只等 15 秒（`WAIT_FIRST_MS = 15000`），「再等等」（`agent_wait_more` → `Agent::wait_more`）把该任务的截止时刻再往后挪 15 秒（`WAIT_STEP_MS`），封顶开始后 60 秒（`WAIT_MAX_MS`）；已在封顶再按返回 0，界面提示「已经等到上限了——回话就来，或者点『中断』」。按钮文字「已到上限」只在 60 秒那一刻之前几乎看不到（到点任务已转 TIMEOUT），所以主要靠 toast 告知。「中断」直接走既有 `agent_stop`（写一条 result「你叫停了，就这样」→ handoff），并顺手 `cancel_wait(task_id)`：在等的主线程下一个 ≤50ms 的轮询就发现表里没自己了、立即收工让出 Agent 槽位，所以停顿后可以**马上**「接着做」，而不用等原来那 20 秒的迟到回话。迟到的回话若回来发现任务状态已不是 planning / acting 就丢弃，不写 failure、不覆盖结果。
3. **「等待中」不是失败：琥珀色、有秒数、有按钮，到点才变红。** 前端新增纯函数 `waitView(tool, secs)` / `waitElapsed(updatedAt, now)` / `waitVisible(running, updatedAt, now)` / `waitSecs` 与常量 `WAIT_AFTER_MS = 8000 / WAIT_FIRST_MS / WAIT_STEP_MS / WAIT_MAX_MS`。卡片与抽屉都用 500ms 的既有 tick 读本地时钟，`running && now - task.updated_at >= 8000` 时：状态章从「处理中」改成琥珀「等待中」（`.state.wait` / `.task.waiting`），运行行加琥珀边框与圆点，下面多一块 `div.wait-note[data-wait]`：等宽小标 `RUNNING`、标题「在等模型回话」、已等秒数 `Ns`、说明「这一步跑得慢。它没死，也还没出结果——先别点重试，会重复执行。」、两个按钮「再等等」（主）与「中断」。15 秒（或延长后的截止）一到后端写 failure 置 failed，下一次刷新 / 推送就回到既有失败块：`failView` 的 TIMEOUT 分支「等太久了」红色失败块、按钮「接着做 / 不用了」，等待块消失。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/agent.rs`：`Agent` 新增 `waiting` / `wait_seq` 字段与 `wait_begin_ms / wait_begin / wait_deadline / wait_end / cancel_wait / wait_more`（`wait_more` 已封顶返回 0；`wait_end` 只清自己代号的等待，旧线程不会误删后来者的记录）；新增 `enum Waited<T> { Got, TimedOut(secs), Broken }`、`fn wait_for_reply`、`fn chat_wait`；`drive()` 在每轮 `llm::chat` 处改为先写 `updated_at`、`ping`，再 `chat_wait`，Err 时若任务状态已被改（如被中断成 handoff）直接 return，否则 `code_of` → `stall`；`stop()` 在置 handoff 后调 `app.state::<Agent>().cancel_wait(task_id)`。新增两个测试 `wait_more_extends_deadline_by_fifteen_seconds_up_to_sixty_and_clears_on_end`、`wait_for_reply_returns_early_and_times_out_at_deadline`；`cargo test --lib` → `295 passed; 0 failed`。
 - 命令：`commands.rs` 新增 `agent_wait_more(agent, id) -> i64`（调 `Agent::wait_more`），`lib.rs` 在 `agent_session_revoke` 之后注册 → 命令总数 **163**；`ipc.ts` 的 mock 加 `agent_wait_more: () => 0`。版本六处升 0.72.0。
 - 前端 `helm/app/src/lib/failInfo.ts`：新增 `WAIT_AFTER_MS / WAIT_FIRST_MS / WAIT_STEP_MS / WAIT_MAX_MS`、类型 `WaitView`、`waitView(tool, secs)`（返回 `{code:"RUNNING", label:"等待中", title: tool ? 正在等「…」的结果 : "在等模型回话", desc, secs, acts:[再等等(主), 中断]}`）、`waitElapsed / waitVisible / waitSecs`；自测扩到 83 项断言，`node helm/app/src/lib/failInfo.ts` 输出 `failInfo: 全部自测通过（83 项断言）`。
 - `helm/app/src/cards/AgentCard.vue`：加 `nowMs`（既有 500ms tick 开头刷新）、`waitElapsedMs / isWaitingRun / wait / waitMaxed`；`stateLabel` 的 running 分支在等待时显示「等待中」；`.state` 加 `wait` 类、`.run` 加 `waiting` 类；`.run > .bar` 后插入 `.wait-note[data-wait]`（`wn-top / wn-code / wn-secs / p / wn-acts / button.wn-more / button.wn-stop`）；`async actWait(key)`：`waitmore` → `invoke("agent_wait_more",{id})`，`left>0` 时卡片 `say("继续等 · 还能等 N 秒")`，否则 `say("已经等到上限了——回话就来，或者点「中断」")`，然后 `tickNext()`；`cancel` → `invoke("agent_stop",{id})` 后 `load(t.id)`。琥珀样式取自 `--amber-rgb / --amber-fg`，`.run.waiting` 圆点保持 pulse。
 - `helm/app/src/components/AgentDrawer.vue`：同样一套 `nowMs / isWaitingRun / wait / waitMaxed` 与 `actWait`（`cancel` 走既有 `stop()`；toast 在抽屉内 `.toast`）；`.h` 在 running 时显示「等待中 · 已等 Ns」；`.task` 加 `waiting` 类、`.task > .bar` 后插入同一套 `.wait-note`；样式 `.task.waiting`（琥珀边框 / 背景、圆点琥珀）与 `.wait-note / .wn-*`。
 - 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite WAL；本地假 OpenAI 端点 `http://127.0.0.1:18772` 经 `model_set` 改 `base_url`、保留钥匙串 Key，按 plan 让各场景延迟 9.5 / 20 / 21.5 / 70 秒才回，驱动真实 `drive`、`chat_wait`、`stall` 与落库；产品代码验收期间零改动）：**v1 37/37**（总览 Agent 卡：A 快速回话全程无等待块、done；B 9.5s→1.5s 时仍「处理中」无 wait，~8.0s 变「等待中」class `state wait` + `.run.waiting` + `.wait-note` RUNNING / 在等模型回话 / 8s / 文案 / 按钮「再等等 + 中断」、琥珀 `rgb(255, 196, 107)`、无 `.fail/.run.stalled`、库仍 acting/planning error 空无 failure 事件、秒数随后涨到 ≥9s、9.5s 回话后 done「B 做完了：慢但回来了」等待块消失；C 超时→~8s 等待，14.0–14.8s 仍等，~15s 转 `.fail`「等太久了 / TIMEOUT / 接着做 + 不用了 / 卡住了」，库 failed error=TIMEOUT、1 条 failure `TIMEOUT · 等太久了` payload `{code:TIMEOUT, streak:1, note 含超时}`，点「接着做」第二轮立即回「C 接着做完了」done、20s 迟到回话不覆盖；D 中断→8s 等待后点 `.wn-stop` 立刻「交给你了」+ 完成牌「你叫停了，就这样」，库 handoff 无 failure，抽屉恢复条「接着做：D-cancel … 已完成 0 步」，马上点恢复条 6 秒内 done「D 中断后接着做完了」、20s 迟到不覆盖、result 恰好 2 条；E 再等等→~8s 等待，10s 点 `.wn-more` 卡片 `.qflash`「继续等 · 还能等 N 秒」（14–22），15.2–15.8s 仍在等，17.3s 秒数继续涨，21.5s 回话 done「E 做完了：延了一次」无 failure）。**v2 14/14**（Agent 抽屉：G 抽屉内等 9.5s→1.5s 普通 `.task`、~8.1s `.task.waiting` + `.wait-note`、`.h` 标题「等待中 · 已等 Ns」与 `wn-secs` 同步、琥珀色、点抽屉 `.wn-more` → 抽屉 `.toast`「继续等 · 还能等 N 秒」、9.5s 后等待块消失 done「G 做完了：抽屉里也等到了」库 done 无 failure；H 抽屉内 ~8.7s 点 `.wn-stop` → 等待块消失、抽屉恢复条「接着做：H-drawer-cancel … 已完成 0 步」、库 handoff、点恢复条 8 秒内 done「H 中断后抽屉接着做完了」、20s 迟到不覆盖 result 恰好 2 条）。**v3 11/11**（60 秒封顶：卡片发 70 秒才回的请求，~9.5s / ~21s / ~33s 三次点「再等等」分别提示「还能等」约 20 / 23 / 26 秒（截止 30 / 45 / 60s）；~40.5s 第 4 次点已封顶 → `wait_more` 返回 0 → 卡片提示「已经等到上限了——回话就来，或者点『中断』」；47s、58s 仍在等（秒数 46s / 57s 向下取整、按钮仍「再等等」）；~60s 到点转 `.fail`「等太久了 / TIMEOUT / 接着做 + 不用了 / 卡住了」，库 failed error=TIMEOUT、1 条 failure payload note 含「60 秒没回来」streak 1；70s 迟到回话不覆盖仍 failed、failure 仍 1 条；对已完成任务 `agent_wait_more` 返回 0）。合计 **62 项**全过。
 - 产物：`helm/Helm.exe` 12,964,352 字节，sha256 `66ed0ccd832184d868fd6dc1aa897b780c1e2f99564dc51bc805fcb7938505ad`；`helm/Helm_0.72.0_arm64-setup.exe` 3,811,011 字节，sha256 `517d0f07a74f198bb520bf2c4cb2820beac61d9bdc5894295b60f4718ed2544b`（2026-12-20 03:02 构建，`tauri build` TAURI_EXIT=0；版本六处 0.72.0；`vue-tsc --noEmit` EXIT 0）。
 - 清理：验收后停掉 Helm 与假端点，`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`）；`helm/_v072_*` 全部临时脚本与 mock 日志、`%TEMP%` 下本轮构建 / 运行日志与备份已删。
 - 已知限制：等待超时只覆盖主 `drive` 的模型调用——`task.spawn` / `skill.run` 的子循环 `sub_loop_core` 仍直接 `llm::chat(…, 90s)`，子代理慢的时候没有「等待中」；后台线程用的 `ureq` 总超时仍是 90 秒，界面在 15/60 秒判定超时后那条线程可能还挂着到 90 秒才散（结果会被丢弃，不写库），不阻塞下一个任务；「再等等」是固定 +15 秒步进并封顶 60 秒，不是任意延长；按钮「已到上限」几乎看不到（到 60 秒那一刻任务已转失败、等待块消失），封顶实际由 toast 告知；秒数按前端本地时钟与 `updated_at` 差向下取整，系统改时间会偏；`agent_wait_more` 对不在等待的任务只返回 0 不报错；只验了假端点模拟慢回话 / 迟到，不包含真实服务商抖动。

---
## v0.71 Agent 失败时间线收口 · 同因连败合成一行（「第 N 次失败 · 已停」+「前面 N 次」可展开），失败行下多一句「↳ 怎么办」，并修正 401 被错归成 MODEL

v0.70 已经把失败留成了事件，但时间线把它们一条条平铺：同一处连停两次会看到两行一模一样的「模型那边出错了」，人还是得自己数；`docs/DESIGN.md` §20.4 与 `docs/AGENT.md` §14.2 / `docs/TOOLS.md` §16.2 要求的「第二次起合并成一行」「失败比别的行多一行『怎么办』」只做了一半；另外 `code_of` 用半角括号去匹配 `llm.rs` 的全角「（HTTP 401 · …）」，鉴权失败一直被归成 `MODEL`。v0.71 把这三件事一起补齐：只动显示与分类，不改 `drive` 的循环结构、`failure` 事件的写法和 v0.70 的续跑/幂等语义。

**三条决定**

1. **合并只发生在显示层，库里一条不少。** `helm/app/src/lib/failInfo.ts` 新增纯函数 `foldFailLines(events)`：顺着事件走，遇 `failure` 且它的 `code`（从 payload 取；旧事件没有就从 `summary` 认出开头的 `CODE`）与当前这一串相同，就把这一条并进同一串——`count += 1`、`ids.push(id)`、`event / why / title` 换成最新那条、`previous` 记下之前的每一条，并把这一串从原位置挪到最新位置，时间线仍按发生顺序排；遇到别的 code 就另起一串；只有 `alt`（换个做法）会清空当前串，`tool / error / result / approval / thought / router` 都只是「这一趟里发生的事」，夹在两次失败中间照样合并。`count >= 2` 的行标题写成 `第 N 次失败 · 已停 · {fail_label(code)}`，不再挂单独的「失败」红标。`failBadge(line)` 给出 `第 N 次失败 · 已停`。
2. **「怎么办」是失败事件自带的一句 hint，界面不现编。** 后端 `agent.rs` 新增 `fail_hint(code)`：`TIMEOUT → 网络抖动多半是暂时的；连续两次超时再考虑换源`、`401 → 去设置改 Key；已完成的步骤不会重跑`、`NO_MODEL → 去设置填上 Base URL 和 Key`、`MODEL → 再试一次；连着停就换个模型或换条路`、`BUDGET → 接着做会另开一趟额度，前面几步不重跑`、`STEP → 拆小一点再叫它，已经做完的不用重走`，不认识的码返回空串（宁可不写）。`record_failure` 把非空的 hint 写进 `failure` 事件 payload 的 `hint` 字段；旧事件没有这个字段，`hintOfEvent` 就返回空，界面不补。工具错误的 `error` 事件原本就带 `result.error.hint`（如 `todo.create` 缺标题的「再调一次，带上 title」），`failLineOf` 照样读出来显示为 `↳ …`。
3. **401 归回「模型连不上了」。** `llm.rs` 的报错用全角括号「（HTTP 401 · …）」，而 `code_of` 判的是 `contains("(HTTP 401")`，永远不命中，于是 `stall` 把 401 记成 `MODEL`、失败块给的是「再试一次」而不是「去设置」。改为 `err.contains("HTTP 401") || err.contains("HTTP 403")` 后，`failView` 的 `401` 分支（首按钮「去设置」+「稍后」，hint「去设置改 Key；已完成的步骤不会重跑」）真正生效；新增回归测试锁住全角/半角两种写法与超时归类。

**实现与验证**

 - 前端纯函数 `helm/app/src/lib/failInfo.ts`：新增 `failLabelOf(code)`（与 Rust `fail_label` 同表）、`hintOfEvent(e)`、`failLineOf(e)`、`foldFailLines(events)`、`failBadge(line)`，导出类型 `FailLineEvent / FailLine`；`foldFailLines` 对 `failure`、工具 `error` 与其它事件分别给 `count / title / code / hint / why / previous`。文件末尾自测扩到 65 项断言，`node helm/app/src/lib/failInfo.ts` 输出 `failInfo: 全部自测通过（65 项断言）`。
 - `AgentDrawer.vue`：时间线改用 `foldFailLines(timeline)` 渲染（子任务 `kidLines` 同样折叠）；每行 `:class="[kind, { merged: l.count >= 2 }]"` 并带 `data-ev-kind / data-ev-count`；合并行不出「失败」tag、紧跟最新一次的时间，`ev-more` 按钮写「前面 N 次」/「收起」可展开 `ul.ev-prev` 列出每次的原始时间、标题与原文备注；失败行（单条或合并）下面渲染 `p.ev-hint`「↳ …」，没有任何撤销按钮；单条失败标题用软红 `#ffb8bf`，合并行标题用 `--red-fg`，时间红色 `opacity .55`，hint 用琥珀 `--amber-fg`（`#ffc46b`）等宽 7.5px；工具错误行的 chip 用红色 `.chip.err`。顺手修掉 v0.70 遗留：失败块 `v-if="fail && !failHidden"`，点「稍后」后确实消失。
 - 后端 `helm/app/src-tauri/src/agent.rs`：新增 `fail_hint / failLabelOf` 对应常量表与 `record_failure` 写 `payload.hint`，`code_of` 匹配改为不含括号的 `HTTP 401 / HTTP 403`；测试新增 `code_of_recognises_full_width_http_401_and_403_and_timeouts`、`fail_hint` 表断言。`cargo test --lib` → `293 passed; 0 failed`；`vue-tsc --noEmit` EXIT 0。
 - 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite WAL；本地假 OpenAI 端点 `http://127.0.0.1:18771` 经 `model_set` 改 `base_url` 驱动真实 `drive` 循环与真实落库，产品代码验收期间零改动）：**v1 40/40**（干净库：工具错误行 `todo.create` 带红色 chip 与「↳ 再调一次，带上 title」；503 连败两次→库里两条 `failure`、时间线上只有一行 `第 2 次失败 · 已停 · 模型那边出错了`，无「失败」tag、保留 hint 与「前面 1 次」，展开可见首败的时间与原备注、可收起；单条标题 `#ffb8bf`、合并标题红、时间红 opacity .55、hint 琥珀 mono 7.5px、无撤销按钮；失败块主按钮「换个做法」；换路后再败是新的一行 count 1，同轮再败又合成 count 2，再换做法 done，done 后两行合并行都保留；4 条 `failure` 事件、mock 5 轮）。**v2 22/22**（TIMEOUT 连败合并：首败按钮仍是「接着做 / 不用了」、hint「↳ 网络抖动多半是暂时的；连续两次超时再考虑换源」；二败「第 2 次失败 · 已停 · 等太久了」「前面 1 次」展开可见首败原文 `Unexpected EOF`；换个做法后 done 保留合并行；401：标题 `401 · 模型连不上了`、hint「↳ 去设置改 Key；已完成的步骤不会重跑」、按钮「去设置（主）/ 稍后」、点「去设置」打开设置窗并关掉抽屉、任务仍 failed 且只有一条 failure、重开抽屉失败块再现、点「稍后」失败块隐藏且 DB 不动）。**v3 17/17**（干净库，失败之间夹着工具：`todo.create` 报错行与 `failure` 行各自保留、按时间排序；点「再试一次」从下一步开始，模型要 `shell.run echo v071-e`→审批卡 chip `shell.run`+「不可撤销」→点允许→真的跑出工具行；随后第二次 503 与首败合并成一行且排在工具行之后；`error(todo.create)` 仍是独立一行；展开「前面 1 次」见首败备注「先停一次」；换个做法后 done，`step=2`、`tool` 事件 1 条、`error` 事件 1 条；`alt` payload `after_step=2`；mock 5 轮 `toolMsgs = 0,0,0,1,1`，仅末轮带 1 条 alt user 消息）。合计 **79 项**全过。
 - 产物：`helm/Helm.exe` 12,939,776 字节，sha256 `c671020f1763f95f4e23553a48e5a77a2b2ad8e4d853d25907b02a4cf7d35c9f`；`helm/Helm_0.71.0_arm64-setup.exe` 3,804,599 字节，sha256 `bf0912aabf0dd1ef7b4730c375eb9a219e020f7fdac5b884d4e0fdedcd44f488`（2026-12-20 02:00 前构建，`tauri build` TAURI_EXIT=0；版本六处 0.71.0）。
 - 清理：验收后停掉 Helm 与假端点，`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`）；`helm/_v071_*` 全部临时脚本与 mock 日志、`%TEMP%` 下本轮构建/运行日志与备份已删。
 - 已知限制：合并只对连续（其间可夹任意非 `alt` 事件）的同 code `failure` 生效，换成别的 code 就另起一行；工具级 `error` 事件不参与合并、各自成行；hint 只覆盖六个已知 code，新 code 没有那一行；旧库里 v0.70 写的 `failure` 事件没有 `hint` 字段，不会补显示；折叠只在 `AgentDrawer`（含子任务时间线），总览 `AgentCard` 的提示条不变；401/403 的分类回归是本次顺带修掉的，验收 401 用 mock 端点直接返回 401；`last_ok` 与通知里的旧任务不受影响。

---
## v0.70 Agent 失败态收口 · 连败换做法 / 写工具幂等重放 / Ctrl+Enter 换个做法

`docs/AGENT.md` §14 写了两条规矩，代码此前只做到一半：一是「连续两次同一原因失败就停，第二次改给换个做法」，二是「写工具永不自动重试，重试要带幂等键，连点三次只产生一条」。v0.70 把这两条补进真实运行时：每次停住除了原来的结果事件，还会写一条 `failure` 事件（`summary = "MODEL · 模型那边出错了"`，payload 含 `code / note / streak`）；前端用 `failInfo.ts` 的 `failStreak` 从事件里倒着数同一 code 的连续失败，达到 2 次就把失败块的首按钮换成「换个做法」并附一句「同一处已经连停 2 次，先停一下——换个做法再试，或者稍后从这里接着做。」。点「换个做法」走新命令 `agent_resume_alt`（可带 `note`），写一条 `alt` 事件把这句话作为 user 消息放进对话，原有的步数与事件全部保留——可以选择性地给模型一个方向，但已完成的步不重跑。写工具（`kind == "write"`）执行前先按 `(task_id, 工具名, 参数指纹)` 查 `agent_idem` 表，命中就把第一次成功的结果原样重放（`data.idempotentReplay = true`），不再落库、不再记变更、不产生新的撤销 token。

**三条决定**

1. **失败是事件，不是只有 `agent_tasks.error` 一个字符串。** `stall()` 在把任务置为 `failed` 之前先调 `record_failure(db, id, code, note)`：写一条 `agent_events.kind = "failure"`，`summary` 统一成 `{code} · {fail_label(code)}`（如 `MODEL · 模型那边出错了`、`TIMEOUT · 等太久了`），payload 记 `{code, note, streak}`。`failure_streak(db, task_id, code)` 从最新事件倒着扫：遇到 `failure` 且是同一 code 才加一，遇到别的 code 或 `alt` 就停，其它事件（`router / tool / approval / result / thought`）一律忽略——这样「点了接着做、又因同一原因停住」能累计成 2 次，而「换个做法」之后重新从 1 数。只改前端显示不改状态机：任务照旧是 `failed`，`agent_resume` 的语义（从第 step+1 步接着做）原样不动。
2. **换个做法只切路径，不重跑、不自动回滚。** 新命令 `agent_resume_alt(app, db, id, note?)` 委托 `resume_with(..., alt = true)`：同样校验「手上没有别的任务在跑」「这一轮确实停着（`failed` 或 `handoff`）」，先把 `done = step` 写进 `alt` 事件（带 note 时 `换个做法（前面 N 步已做完，不要重跑）：{note}`，否则 `换个做法：前面 N 步已经做完，不要重跑；上一次停在这里，换一条路再试。`，payload `{after_step, note}`），再写一条 `router` 事件 `换个做法 · 从第 N+1 步接着做 · 前面 N 步不重跑`，把 `status` 复位为 `planning`、清掉 `error / waiting_*`、`step_base = step`、`token_base = used_tokens` 后启动 `drive`。`transcript()` 新增把 `alt` 事件渲染成一条 `role: "user"` 消息，模型下一轮能看到这句话。之前做过的写操作仍在库里，要回滚用变更面板 / `undoToken`，换做法不替你决定撤不撤。
3. **写工具幂等靠指纹，输入由调用方给或由参数派生。** 新表 `agent_idem(id, task_id, tool, fp, result_json, created_at, UNIQUE(task_id, tool, fp))`（迁移 `M0022`）。`idem_fingerprint(tool, args)`：参数里有 `idempotencyKey` / `idempotency_key`（非空）就用 `key:{它}`；否则去掉这两个键后对 `"{tool}:{规范化 JSON}"` 做 64 位 FNV-1a 得 `args:{16 位十六进制}`。`exec_with_idem`：只有 `spec.kind == "write"` 才查、且只有成功的结果才存（`INSERT OR IGNORE`）；命中直接返回缓存并把 `idempotentReplay` 标成 `true`，不记 `changes::record`、不回填 undo token；读工具每次都真跑。显式给了 `idempotencyKey` 时以键为准——同一个键即使参数不同也返回第一次的结果（调用方承诺「这个键就代表这一件事」）。按任务隔离，不同任务互不影响。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/agent.rs`：新增 `fail_label / failure_streak / record_failure / idem_key_of / fnv1a64 / idem_fingerprint / idem_lookup / idem_save / exec_with_idem / resume_alt`，`stall()` 先写 `failure` 事件，`exec_and_record` 走幂等包装（重放时跳过 `changes::record`），`transcript()` 认 `alt` 事件；`resume` 改为委托 `resume_with(..., None, false)`。`db.rs` 新增 `M0022` 建 `agent_idem` 表（`schema_version` 21 → 22）。`commands.rs` 新增 `agent_resume_alt(id, note: Option<String>)`，`lib.rs` 注册（命令 161 → 162）。新增两个单测 `failure_events_count_same_code_streaks_and_reset_on_resume`、`write_tool_idempotency_replays_first_result_and_never_double_writes`；`cargo test --lib` **292 passed**。
 - 前端纯函数 `helm/app/src/lib/failInfo.ts`：新增 `failStreak(events, code)`、`sameCode(summary, code)`、`failViewAfter(code, ctx, { sameStreak })`（连败 ≥ 2 时把原 `retry` 换成 `{ key: "retry_alt", label: "换个做法" }` 并追加连停说明；401 / NO_MODEL 这类首按钮是「去设置」的仍保持原样），文件末尾自测 14 项断言通过。
 - 前端 `AgentDrawer.vue` / `AgentCard.vue`：`fail` computed 改用 `failViewAfter(..., { sameStreak: failStreak(events, t.error) })`；`actFail` 认 `retry_alt`（调 `agent_resume_alt`，把输入框草稿当 `note` 传过去并清空草稿，toast 带「· 带上你这句话」）；抽屉输入框加 `@keydown.enter.ctrl.prevent="altPath"` 与 `meta` 版本（原 Enter 仍是 `send().exact`），`altPath()` 在任务没停时提示「这一轮已经做完了，不用换做法」「这一轮还在跑，等它停下再换做法」；时间线模板给 `failure` 红标签「失败」、`alt` 琥珀标签「换做法」。两处 `failHidden` 的 watch 加入失败事件计数，避免第二次失败发生在没观察到 `planning` 的间隙时失败块一直藏着。`ipc.ts` 的 `AgentEvent.kind` 加 `failure / alt`，mock 加 `agent_resume_alt`。版本六处升 **0.70.0**。
 - 真机 CDP 验收（最终 exe + 真实 Rust 后端 + SQLite WAL；用本地假 OpenAI 端点 `http://127.0.0.1:18770` 驱动真实 `drive` 循环与真实工具执行，产品代码验收期间零改动）：**v1 57/57**（干净库：写工具幂等——4 次 `todo.create` 同参 / 带键 / 同键改标题都重放第一次成功结果且同 id，读工具重复照跑，待办只多 2 条；503 第一次失败 `streak=1` 按钮仍是「再试一次」；点「再试一次」→ 下一轮仍 503、`streak=2`、首按钮变「换个做法」并出现连停说明；点「换个做法」→ `alt` 事件与 `router` 事件、mock 下一轮收到 alt user 消息、已完成 6 步不重跑、最终 done；抽屉里先输入草稿再按 `Ctrl+Enter` → `alt` 事件带上草稿原文、草稿清空、toast 带「带上你这句话」）；**v2 37/37**（杀进程冷启动后同库同 exe：模型设置与 Key 保留；总览 Agent 卡上的失败块同样两败后变「换个做法」、带草稿点按钮后 done 并收到 alt user 消息、卡片一闪提示；同一任务换路后新计数从 1 再数到 2 又能再换一次，两次 `alt`、最终 done；`agent_resume_alt` 对已完成任务 / 不存在任务给出中文错误）。合计 **94 项真机断言全过**。
 - 产物：`helm/Helm.exe` 12,936,192 字节，sha256 `0bc796ddad2e1d3adbf45b9bcb66ed770066b1cf922a769fa3259422f0636bfc`；`helm/Helm_0.70.0_arm64-setup.exe` 3,800,482 字节，sha256 `7c66f21de1479c41dc58ecba4e9194077246d2b3943b9fa2672bd730da0a624d`（2026-12-20 01:14 构建，`tauri build` TAURI_EXIT=0；`vue-tsc --noEmit` EXIT=0；版本六处 0.70.0）。
 - 清理：验收后 `helm/_v070_*`（CDP / lib / 假端点 / 计划 / 脚本 / 输出 / mock 日志）与 `%TEMP%` 下本轮构建日志、运行日志、备份、mock pid 已删；`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`）；Helm 与假端点进程已退出。
 - 已知限制：幂等只覆盖 Agent 驱动的写工具（`kind == "write"`），按任务隔离，失败或未成功的写不会进缓存（下次可重试）；显式 `idempotencyKey` 同键不同参也返回第一次结果，键的语义由调用方保证；读工具（`kind == "read"`）不缓存、重放时每次真跑；「换个做法」只往对话里追加一条 user 提示并重置步基，不会自动回滚此前已做的写操作（回滚仍靠变更面板 / `undoToken`）；总览卡片上只有「换个做法」按钮，没有 `Ctrl+Enter` 快捷键（抽屉输入框才有）；连败只按 `error.code` 计，同一 code 跨不同步骤也算连续；`agent_resume` 与 `agent_resume_alt` 仍要求没有别的任务在跑；幂等结果随备份 / 恢复与数据库保留，不进通知或审阅面板。

---
## v0.69 会话级授权管理 · 设置 → 「权限」页新增「本会话已放行」一节：列出在审批卡上点过「本会话总是允许」的工具，可逐个撤销或两下清空，撤销后下一次调用重新问；只存在内存里，退出 Helm 就没了

审批卡上的「本会话总是允许」会把工具名记进 `crate::agent::Agent` 的内存集合，跳过这一次与之后同一会话里的普通审批，但这份名单此前只能在审批卡点、看不到也撤不掉：想反悔只能重启 Helm。v0.69 给「权限」页补上「本会话已放行」一节——列出当前放行了哪些工具（名字、本会话标、工具目录里的说明），每个都能「撤销」，也能两下确认「清空全部」；清空第二次点击前 4 秒不点会自动取消。不改表结构，放行仍只活在本进程内存里（重启即空，属于设计而非缺陷）。

**三条决定**

1. **只读现有内存集合，不另存一份。** `Agent` 本来就有一个 `allowed: Mutex<HashSet<String>>`（`is_allowed` / `allow`）；新增 `session_allows()`（加锁克隆后按名字排序返回）、`revoke(name) -> bool`、`revoke_all() -> usize` 三个方法，后端命令 `agent_session_allows` / `agent_session_revoke(name: Option<String>)` 直接读写这一份集合。不落库、不新增表：说明与测试都写清「只存在内存里，退出 Helm 就没了」，避免与设置页里「总是允许」写回 `prefs.rules` 的持久规则混淆。
2. **撤销只对「本会话总是允许」生效，持久规则、不可逆确认、外部内容护栏各有各的入口。** 审批卡上的「本会话总是允许」只在工具不带 `confirm` 时出现（`memory.forget` 要打字确认「忘掉」，没有这个按钮）；撤销后下一次调用重新走 `decide_perm` → 停审批。会话放行只跳过 `perm == "ask"` 这一层：`memory.forget` 的 typed 确认照样会停；读过外部内容（`untrusted`）后的风险 ≥ 2 工具护栏 `guarded` 也照样停，并且每个新结果都会重新触发（在证据里实测：对 shell.run 点了两次「本会话总是允许」+ 中间两次 file.read 不可信结果，三次 shell.run 都停了审批，其中后两次 impact 结尾都带「（刚读到的外部内容不能直接触发它，要你点头）」）。
3. **清空要两下，且第二次之前给 4 秒反悔窗口。** 第一次点「清空全部」只把本地状态置为 `sessionAsk = true`，按钮文字变「确认清空全部？」并标红、旁边提示「4 秒后自动取消」，后端不动；4 秒内再点才调 `agent_session_revoke`（不带 name）清空并 toast「已清空本会话放行（N 个工具）」。逐个「撤销」不用二次确认（影响只有一个工具，且下一次会重新问）。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/agent.rs`：`Agent::session_allows(&self) -> Vec<String>`（失败返回空 Vec）、`revoke(&self, name: &str) -> bool`、`revoke_all(&self) -> usize`；新增两个单测 `session_allows_lists_sorted_and_revokes_one_or_all`、`fresh_agent_has_no_session_allows_and_unknown_names_revoke_false`。`commands.rs` 新增 `agent_session_allows`（返回 `Vec<String>`）与 `agent_session_revoke(name: Option<String>)`（有 name 撤销一个返回 0/1，无 name 清空返回条数）；`lib.rs` 的 `generate_handler!` 在 `agent_resume` 之后注册两条，命令总数 159 → **161**。`cargo test --lib`：**290 passed, 0 failed**。
 - 前端 `helm/app/src/lib/ipc.ts`：`agentMock` 加 `sessionAllows: string[]`，mock 的 `agent_session_allows` 返回排序副本、`agent_session_revoke` 支持带 name / 不带 name 两条路，mock 的 `agent_approve` 在 `action === "always"` 时把该任务最后一条带 tool 的 approval 事件里的工具名记进 `sessionAllows`。版本六处升 **0.69.0**（`package.json` / `package-lock.json` ×2 / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` ×5）。
 - 前端 `helm/app/src/views/SettingsView.vue`：「权限」页在参数级规则之后、shell 允许列表之前新增 `<section data-session-allow>`——标题「本会话已放行 N」+ 说明（审批卡上点「本会话总是允许」过的工具会列在这里、只存在内存里、退出 Helm 就没了、撤销后下一次调用会重新问、放行只跳过普通审批而不可逆操作（memory.forget 打字确认）与外部内容护栏照样会停下来）；有放行时右边是 `button.mini` 清空按钮（armed 时加 `.danger`）与提示（「只影响本会话」/「4 秒后自动取消」），下面一行一个工具：`div.rule.sard[data-allow]` 内含 `code` 工具名、`span.fx.allow`「本会话」、`span.sdesc`（取 `toolCatalog` 的 desc，找不到时显示「这个工具不在目录里（可能是 MCP 或技能带来的）」）、`button.mini` 撤销；空态 `p.note.dim`「还没有放行过——在审批卡上点『本会话总是允许』后会出现在这里。」（实际用中文双引号）。脚本新增 `loadSessionAllows / revokeSessionAllow / doRevokeAllSession / askRevokeAllSession / toolLabel`，`onMounted` 载入一次，`onChange("agent")` 时与统计一起重读，`onUnmounted` 清掉 4 秒定时器。样式补 `.rule.sard` / `.sdesc`。`vue-tsc --noEmit` EXIT=0。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite WAL + 最终 exe；用本地假 OpenAI 端点驱动真实 `drive` 循环，模型每轮按计划返回 `shell.run` / `note.append` / `todo.update` / `memory.forget` / `file.read` 工具调用，审批与放行均由真实鼠标点按钮完成；产品代码验收期间零改动）：**v9b 22/22**（护栏、逐工具权限、重启前放行）、**v10 11/11**（冷启动后回空态、再放行、撤销）；同一套行为在更早几版脚本上也逐步核对过（v4 17/19 的两条 FAIL 是脚本把轮数 / toolMsgs 预期写错，v5–v8 有脚本选择器或旧 key 问题，v9 是脚本自身 `const` 重赋值）。要点：审批卡「本会话总是允许」→ `agent_session_allows` 为 `["shell.run"]`，同任务的第二条 `shell.run` 不再停、两条 `echo` 都真跑（`stdout` 为 `helm-069-a` / `helm-069-b`），任务 12/12 完成，假端点三轮 `toolMsgs` 0,1,2；撤销后立即回空态、后端 `[]`、toast「已撤销「shell.run」的本会话放行 · 下次会重新问」，下一次 `shell.run` 又停（`echo helm-069-g`）→ 点「允许」→ 只执行这一次，放行仍空，`toolMsgs` 0,1；点「跳过」→ 任务完成但 events 为 `approval:shell.run → error:shell.run「你跳过了这一步」 → result`、没有 tool 事件、第二条命令未执行、`toolMsgs` 0,0；协助档下 `note.append` 改笔记 #1 追加两段（每段各停一次；点「本会话总是允许」后第二条不再停），`todo.update` 仍停（不放行别的工具），改标题落库；`memory.forget` 停审批、chip `memory.forget`、不可撤销、有确认框、只有「允许 / 跳过」没有「本会话总是允许」，确认词不输或输错时「允许」禁用，输「忘掉」才可用，连忘两条 routine 记忆：`memory_list` 12 → 10 条、routine 2 → 0，`toolMsgs` 0,1,2；外部内容护栏：见上「三条决定」第 2 条（6 轮 `toolMsgs` 0..5、五次工具事件全成功、三次审批 `untrusted_guard=false,true,true` 都 `irreversible=true`、事件流逐条核对）；逐工具权限行 `file.read`：默认（无 `.over`、选「自动」、perms 无键）→ 点「禁用」→ 库 `perms={"file.read":"deny"}`、`.over`、选禁用 → 点回「自动」→ perms 空、`.over` 消失；重启前 `agent_session_allows=["shell.run"]`、设置页「本会话已放行 1」显示 shell.run 行（desc「允许列表 + cwd + 15s 超时（不可撤销）」）与「清空全部 / 只影响本会话」；清空按钮第一下变「确认清空全部？」加 `.danger`、提示「4 秒后自动取消」、列表与后端仍 2 条，4.4 秒后自动复原，再两下清空归零并 toast「已清空本会话放行（2 个工具）」；杀进程冷启动后：`agent_session_allows=[]`；设置页回「本会话已放行 0」空态；`prefs.autonomy` 仍是 `assist`、`perms` 仍空、抽屉档位高亮「协助」；再发新目标 `shell.run` 重新停下问（`echo helm-069-p2`）→ 点「本会话总是允许」→ 完成、放行 `["shell.run"]`、设置页实时回「本会话已放行 1」→ 点「撤销」→ 回空态、toast 已撤销、后端 `[]`。
 - 产物：`helm/Helm.exe` 12,916,736 字节，sha256 `c3d0e9e0eb5a24b10a54ea329a606ae6b80986402a19a92d7f1177c01926ce71`；`helm/Helm_0.69.0_arm64-setup.exe` 3,796,026 字节，sha256 `37ce59990cd4ef3ac8a257c3c0daac4cda7f9ff621d7f9d038c4a4d78c26afa2`（2026-12-19 23:53 构建，`tauri build` TAURI_EXIT=0；版本六处 0.69.0）。
 - 清理：验收后 `helm/_v069_*` 脚本与 `%TEMP%` 下本轮文件已删；`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`），`%APPDATA%\Helm\_v069_untrusted.txt` 已删，Helm 进程已退出。
 - 已知限制：放行只在内存里，重启 Helm 即清空，不跨会话保留；放行只跳过普通「询问」审批，`memory.forget` 的 typed 确认与外部内容护栏仍会停；「总是允许」按钮不出现在带确认框的工具上，所以 `memory.forget` 不会进入这份名单；撤销 / 清空不回溯已经执行完的工具调用；「清空全部」的第二次点击只等 4 秒，过期自动取消需要再点两下；设置页的会话放行列表只在权限页打开期间随 `agent` 变更事件重读，别的窗口 / 页面改了放行也要等下一次事件或重开设置才更新，且没有多选批量撤销（除了一次清空）。

---
## v0.68 布局编辑收口 · 改一下就存：260ms 防抖自动落库、离开立即补写、失败标红可重试，编辑条上还有「撤销本次」回到动手之前

首屏的布局编辑（拖拽换位 / ± 改宽度 / × 移除 / 卡片库加回 / 4 套预设）原型与真身早就有了，但改完要手动点保存或退出编辑才写库，拖完忘了点「完成」或中途切页就可能丢掉这一轮改动，也没有撤销。v0.68 把它收口成「改一下就存」：每处改动 260ms 防抖写 `settings.layout`，点「完成」、离开总览、卸载组件都立即补写尚未落盘的改动；编辑条上加保存状态与「撤销本次」，保存失败时标红并保留界面上的改动。不新增 Rust 命令、不改表结构。

**三条决定**

1. **防抖写库 + 离开就 flush，改动不靠手点保存。** 每处改动先只改内存里的 `layout`（界面立刻响应），清掉上次的失败提示后置 `pending`，260ms 没有新改动才写库；写库串行成一条 promise 链（`saveChain`），前一次还没写完时新的改动排队等它（`scheduled` 守卫），不会并发乱序覆盖。点「完成」、`App.vue` 从总览切到别的页、组件卸载时都调 `flushSave()`：清掉定时器，有 `pending` 就立刻进链写库。窗口里留了 `__boardDirty()` 与 `__boardLeave()` 两个钩子给切页与验收探针用。
2. **一次编辑轮次一个快照，「撤销本次」一键回到动手之前。** 进入编辑（或打开卡片库）时清空 `undoSnap`；这一轮里第一次真正改动前调 `touch()` 把当时的整份布局克隆存进 `undoSnap`——之后的宽度、隐藏、预设、拖拽、移除、重置都不覆盖它。编辑条上的「撤销本次」在 `undoSnap` 为空时禁用；点它就把布局整份换回快照、快照清空、立刻写库。已到下限 / 上限再点不算改动（`undoSnap` 不生成，也不写库）。
3. **保存中 / 已保存 / 保存失败三态可见，失败不吞掉界面改动。** 编辑条标题旁有 `role="status"` 的状态字：写库期间「保存中…」，成功「布局已存 · HH:MM:SS」（本地时间），失败「保存失败：…」并加 `.bad` 红字；失败时界面仍是用户改后的样子、`undoSnap` 还在，再点一次 − / + 或拖一下就会重试写库，成功后红字清掉、状态回到「布局已存」。

**实现与验证**

 - 前端 `helm/app/src/views/BoardView.vue`（`<script setup>` 重写）：`AUTOSAVE_MS = 260`；`cloneLayout / touch / persist / chainPersist / queueSave / flushSave / undoAll`；`bump` 夹在 `[meta.min, 6]`、`remove / add` 守卫 `hidden`、`onDragStart / onDrop` 换位、`applyPreset / reset` 都走 `touch` → 改 `layout` → `queueSave`；`toggleEdit` 退出时 `await flushSave()`，`onBeforeUnmount` 也 `void flushSave()`；`defineExpose({ flushSave })`。模板：`.title` 加保存状态 `span.saved`（失败加 `.bad`），编辑条「恢复默认」后加 `button.chip.undo`「撤销本次」（`:disabled="!canUndo"`），提示条改「改一下就存 · 拖动换位 · − / + 改宽度 · × 移除」，`section.cell` 加 `:data-card / :data-span`。样式补 `.saved.bad { color: var(--red-fg) }`、`.chip.undo` 与禁用态，并修了一个真机才暴露的 bug：`.editing .cell > :deep(*) { pointer-events: none }` 把卡片角上的 `.tools`（− / + / ×）也冻住了，补 `.editing .cell > .tools { pointer-events: auto }` 后按钮真正可点。
 - 前端 `helm/app/src/App.vue`：`go(v)` 在把 `view` 从 `"home"` 切到别的视图前，若 `window.__boardLeave` 存在就 `void leave()`（即 `flushSave`）——不等防抖，切页后库里已是新布局。
 - 版本六处升 **0.68.0**（`package.json` / `package-lock.json` ×2 / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` ×5）；`vue-tsc --noEmit` EXIT=0；未新增 Rust 命令（仍 159 个），未新增单测（`cargo test --lib` 288 passed 沿 v0.67）。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite WAL + 最终 exe；干净库还原后启动，产品代码验收期间零改动）：**61 项全过**——**v1 17/17**（初始非编辑态无保存提示、无撤销按钮；进编辑后撤销禁用、提示条与保存状态就位、`.tools` 的 `pointer-events` 为 auto 且 `elementFromPoint` 落在按钮上；点 + 宽度 5→6 界面立刻变、立即查库仍是 5、`__boardDirty()` 为 true、约 260ms 后库变 6、状态显示「布局已存 · 23:31:37」且撤销可用、格子宽 617→743px；已到 6 再点 + 不重复写库、保存时间不变；连点两次 − 界面 6→4 时库仍 6，防抖后库为 4；下限 `min` 停在 3 列、宽 365px；点撤销回到 5 并落库、撤销变禁用、其余字段与动手前一致）；**v2 27/27**（点 + 后不点完成直接切到待办：切页后库里已是 6，回总览为只读的 6 列；点完成后立即写库不等防抖；新一轮编辑撤销重置、旧保存提示清空；一轮里 today 4→5 / side 隐藏 / notes 3→4 三项落库、剩 8 张、「已移除 1 张（系统与天气）· 从「卡片库」加回」，撤销本次三项一起回、9 张、撤销禁用；撤销后点已到下限的按钮不算改动；套「工作」预设隐藏 focus 等 8 张、套「极简」只留 clock / today / ai 各 6 列、预设落库；跨两次预设撤销本次回到默认 9 张全显；× 移除日历后 8 张、库 `hidden=true`、撤销可用；卡片库 9 行、行文案形如「日历已移除添加」「日历6 列移除」，点「添加」后日历 `hidden=false` 回网格；关闭卡片库；合成 DragEvent 把 focus 拖到 clock 前：界面顺序立刻变、120ms 时库仍是旧顺序、450ms 后库 `cards[0]=focus` 且隐藏卡仍排最后、保存时间刷新、撤销可用；撤销回默认顺序；拖到自身不写库、保存时间不变）；**v3 10/10**（点 + 后 260ms 内立刻切到剪贴板，库已是 6；另起 Node 子进程用 `BEGIN IMMEDIATE` 持写锁 6.5s：写库期间界面已改、状态「保存中…」不标红、库仍 6；锁超时后状态「保存失败：Error: database is locked」`.bad` 红字、界面改动保留、撤销可用、库仍 6；释放锁后再点 − 5→4，自动重试成功「布局已存 · 23:36:38」不标红、库为 4；关前又改 today 4→5、移除 clipboard 落库）；**v3b 7/7**（杀进程冷启动两次：重启后仍在总览、clock 4 / today 5 / clipboard 隐藏可见 8 张与库一致、非编辑无残留提示、重进编辑撤销禁用且提示「已移除 1 张（剪贴板）· 从「卡片库」加回」；重启后 today 5→6 落库、撤销回 5 并落库）。
 - 产物：`helm/Helm.exe` 12,913,152 字节，sha256 `8b67c997d4945ef20ec0be8bcd94821b740c58023b73dca737ef6f60d3e9f098`；`helm/Helm_0.68.0_arm64-setup.exe` 3,792,466 字节，sha256 `0e49da568790bf4e464907ef104ddcdd23aea2ba3e56dcc5754460a95d32e96c`（2026-12-19 23:30 构建，`tauri build` TAURI_EXIT=0；版本六处 0.68.0）。
 - 清理：验收后 `helm/_v068_*` 脚本与 `%TEMP%` 下本轮文件（备份库、构建日志、运行日志）已删；`%APPDATA%Helmapp.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`），Helm 进程已退出。
 - 已知限制：「撤销本次」只保留这一轮编辑动手前的一份快照（不进多步历史，撤销后快照清空，再改即开新一轮）；保存失败只标红并保留改动，不会自己定时重试——要等下一次改动、点完成、切页或关窗时才再写一次；防抖那 260ms 内被强杀进程，最后这点改动可能没落盘；拖动换位用的是 HTML5 原生拖放，未在触屏 / 触摸板验证；仍只存一份布局在 `settings.layout`，没有多套自定义布局命名保存。

---

## v0.67 剪贴板清理建议 · 顶栏「清理建议」按本地规则列出可清的条目（疑似敏感信息 / 疑似手机号 / 超过 7 天未固定 / 超大文本 / 堆积），按组勾选、两下确认后一次删掉选中的那些

原型的产品清单与 AGENT 的堆积规则早写了「剪贴板堆积 → 建议归档 / 清理」，但真身一直只有「清理未固定」一键全清，既不分轻重也不给挑。v0.67 给剪贴板页顶栏加上「清理建议」：点开一块内联面板，纯本地启发式规则把剪贴板历史分成五类列出来，逐条勾选、两次确认后一次批量删掉选中的；不调模型、不联网，新增一个后端命令 `clip_delete_many`，规则放在纯函数 `clipTidy.ts`。

**三条决定**

1. **规则纯本地、只是建议，不自动删。** 阈值：未固定超过 7 天（`STALE_DAYS = 7`，按 7×24 小时算）、单条文本超过 5000 字、未固定超过 20 条。原因优先级 `secret > phone > stale > huge > bulk`，一条只归一个原因——所以一条过期的手机号只出现在「疑似手机号」组，不会再被重复算进过期或堆积。疑似敏感（`looksSecret`）认私钥 PEM、JWT / `ghp_` / `github_pat_` / `Bearer` 令牌、`sk-` / `AKIA…` 密钥、`password=` / `密码：` 与 `api_key= / token=` 赋值，超长文本（>200 字）先跳过免得误报；疑似手机号（`isPhone`）只认整条去掉空格 / 连字符后恰好是 `1[3-9]` 开头 11 位数字的短文本（≤32 字）。只有文本 / 链接 / 代码参与内容判断，图片与文件条目只因未固定且排在最新 20 条之后进入「堆积」。**固定项**只在疑似敏感 / 手机号时列出（带「固定着」角标、排在同组未固定之后）且默认不勾选，不参与过期 / 超大 / 堆积；未固定的建议条目默认全勾。
2. **删除不可撤销，所以两次确认 + 一次原子批量。** 后端新命令 `clip_delete_many(ids)` 在一个事务里删行（id 去重保序、空列表返回 0、不存在的 id 容忍忽略），提交后只删真正被删掉那几条的图片文件，返回实际删除条数；`clip_delete`、`clip_clear` 保持原样。前端第一次点「删除选中的 N 条」只是进入确认态（按钮变红、文案「确认删除这 N 条？」，旁边提示「删了就找不回来」），再点一次才真调命令；改勾选、全选 / 全不选、收起面板都会让确认态复位。成功后 toast「已清理 N 条」，主列表、固定数、面板建议同步重算。
3. **面板是当前列表的实时快照，删完不收起。** 打开时对已加载的剪贴板历史（`clip_list { limit: 500 }`）算一遍；面板开着时列表变了（新复制置顶、行上固定 / 取消固定、单条删除、清理未固定）都会重算：用户已勾的保留，被删掉的自动去掉；**新冒出来的条目不自动勾上**，免得一次确认删掉用户没看过的；删完保持面板开着，按剩余列表重新给出建议（此时恢复默认勾选）。空建议时面板里给一句说明而不是空白。

**实现与验证**

 - 前端纯函数 `helm/app/src/lib/clipTidy.ts`（新建）：常量 `STALE_DAYS = 7` / `BIG_CHARS = 5000` / `BULK_LIMIT = 20`；`looksSecret(text)`、`isPhone(text)`、`fmtBytes(n)`、`clipPreview(c, max = 56)`、`tidyOne(c, now)`、`tidyClips(clips, now)`（返回 `TidyItem[]` 与 `byReason` 计数：`secret / phone / stale / huge / bulk`；排序 = 原因顺序 → 未固定在前 → id 降序；`bytes` 为文本 UTF-8 字节数）；自带自测 `node helm/app/src/lib/clipTidy.ts` → **65 项断言全过**。
 - 后端 `helm/app/src-tauri/src/clips.rs`：`pub fn delete_many(db: &Db, ids: &[i64]) -> Result<i64, String>`（事务删行、提交后删图片文件、返回删掉的行数）；单测 `delete_many_removes_selected_only_and_tolerates_repeats_and_missing`（只删指定几条、重复 id 只算一次、不存在的 id 与空列表不报错、已删过的 id 不计入返回数）。`helm/app/src-tauri/src/commands.rs` 新增 `#[tauri::command(rename_all = "snake_case")] pub fn clip_delete_many(state, ids: Vec<i64>) -> Result<i64, String>`，`lib.rs` 的 `generate_handler` 注册在 `clip_delete` 之后 → **命令总数 158 → 159**。`cargo test --lib`：**288 passed / 0 failed**（顺带修了一个时间相关的老测试 `db::tests::repeat_reminder_follows_weekly_monthly_and_drops_when_already_past`：它把期望值写死成当天，深夜运行会偶发失败，现改成随时钟自适应）。
 - 前端 `helm/app/src/lib/ipc.ts`：`clip_delete_many` 的 mock 同口径实现；版本六处升 0.67.0。`helm/app/src/views/ClipsView.vue`：顶栏「清理未固定」前新增「清理建议」按钮（`tidyOpen` 时 warn 高亮，带计数徽标）；面板 `.tidy` 含表头（未固定 N 条 · 找到 M 条可清理 / 收起）、五个分组（`TIDY_GROUPS`）、每条一个复选框 + 56 字预览 + 原因标签 + 固定角标 + 字节数、底部汇总条（全选 / 全不选、已选 N 条 · 字节数、删除按钮、删了就找不回来）；脚本里有 `tidyOpenPanel / tidyRefresh / tidyClose / tidyToggle / tidyToggleAll / tidyDelete`，`load()` 与 `pin()`、`del()` 成功后都会 `tidyRefresh()`。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库还原后启动；产品代码验收期间零改动）：**74 项全过**——**v1 36/36**（干净库 54 条未固定：顶栏按钮带建议计数 37、面板打开显示「未固定 54 条 · 找到 37 条可清理」、分组只有疑似手机号 3 / 超大文本 2 / 堆积 32、37 项默认全勾、按钮初始未 armed；取消勾选一条变 36；全选 / 全不选 / 对账；第一次点删除只进入确认态库仍 54，改勾选后确认态复位；只勾 3 条两次确认后库 54 → 51 且删的正好是这三条、toast「已清理 3 条」、主列表同步少三行、面板重算不含被删、按钮回 idle、顶栏计数更新；收起 / 重开不写库）；**v2 30/30**（直接向库种 11 条边界数据再让视图重读：分组顺序 secret > phone > stale > huge > bulk；疑似敏感 5 条分别认出密码 / sk 密钥 / Bearer 令牌 / 固定 token 密钥 / 固定 PEM 私钥，固定两条带「固定着」且默认不勾、组内未固定在前；固定旧文本不进建议；8 天未固定进过期组；差 5 分钟满 7 天不算过期（只归堆积）；6001 字进超大文本组并显示 17.6 KB；恰好 5000 字不算超大；文件条目不按超大算；各类相加等于总数、默认勾选数等于未固定建议数；面板开着时行上点「固定」→ 库 pinned=1、toast「已固定」、该行仍列出并保留已勾状态，再取消恢复；全选把固定项也计入；只勾两条固定敏感项两次确认删掉 → 固定数 3 → 1、普通固定旧文本还在、toast「已清理 2 条」、敏感组只剩 3 条未固定；用 `clip_copy` 把一条在堆积区的旧图片放回剪贴板 → 监听捕获把它置顶（created_at 推到此刻）、面板自动重算后它不再属于堆积、总行数不变）；**v3 8/8（杀进程冷启动，不还原库）**（冷启动后库与界面都是 60 条、主列表行数一致；面板仍只列剩余建议、固定项只剩普通旧文本且不在建议里；再清掉所有未固定项重挂视图：只有固定项时顶栏按钮无计数徽标、面板显示空态提示、库未被写）。
 - 产物：`helm/Helm.exe` 12,912,640 字节，sha256 `22d3f97afcddaa0a3e7da99190af0591ff40684e866579213bf0e442a008ea64`；`helm/Helm_0.67.0_arm64-setup.exe` 3,792,951 字节，sha256 `5a425fa008142a2beae8d9e23ebf7558f8b675a03284b0d9e3fb98ace68c2834`（2026-12-19 23:00 构建，`tauri build` TAURI_EXIT=0；版本六处 0.67.0）。
 - 清理：验收后 `helm/_v067_*` 脚本与 `%TEMP%` 下本轮文件（备份库、剪贴板图片副本、日志、截图）已删；`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`），剪贴板图片目录 17 个文件已还原，Helm 进程已退出。
 - 已知限制：规则是**启发式猜测**，可能误报（例如正文里恰好写着 `token=…` 的代码片段会被归为疑似敏感）也可能漏报（非中国大陆手机号、其他格式的密钥认不出），所以只列出来让人勾、不自动删；**删除不可撤销**（只有两次确认，没有撤销）；只扫已加载的最近 500 条（`clip_list { limit: 500 }`），更早的不在建议里；图片与文件条目只可能进「堆积」，不会被判为敏感或超大；固定项只在疑似敏感 / 手机号时出现且默认不勾；「堆积」按创建时间取最新 20 条未固定为保留，其余归堆积（不看种类，图片文件也算在这 20 条里）；没有「忽略某条」或自定义阈值。

---
## v0.66 命令面板快捷录入 · 在命令面板最前面写「加一条 …」直接加待办、「记一条 …」直接存速记：还没回车就在结果最上面给一行预告（会存成什么标题、截止与优先级），回车落库并跳到那一条

原型里待办空态写的就是「在命令面板输『加一条』」，但真身一直只能搜到已有的东西、不能顺手记一条。v0.66 给命令面板（`Ctrl+K`）接上快捷录入：输入以触发词开头就多出一行置顶的预告，回车直接落库待办或速记；识别规则放在纯函数 `quickAdd.ts`，待办的时间与优先级沿用待办页的 `parseTodo`，不新增 Rust 命令、不改表结构。

**三条决定**

1. **触发词必须打头、后面要么结束要么有分隔符，克制地不误吞搜索。** `helm/app/src/lib/quickAdd.ts` 的 `QUICK_TRIGGERS` 有 14 个词：待办 6 个（加一条待办 / 加一条 / 加个待办 / 加待办 / 添加待办 / 新建待办），速记 8 个（记一条速记 / 记一条笔记 / 记一条 / 记个速记 / 记速记 / 记笔记 / 写速记 / 新建速记），长的在前。触发词后面必须直接结束，或紧跟空白 / 中英文冒号 / 中英文逗号（`加一条：买牛奶`、`加一条，买牛奶` 都行）；「加一条鱼」「记笔记的方法」这种没有分隔的整词照常当搜索词，不会把人想搜的东西吃掉。只输触发词也算快捷录入，但回车只给一句提示、不写库。
2. **预告先行：会存成什么，回车前就看得到。** 命中后在结果列表最上面给一行 `快捷录入` 预告行（默认选中）：待办写 `加待办「标题」`，副行说明 `截止 … / 没有截止日期` 与低 / 高优先级（中优先级不啰嗦）；速记写 `记速记「标题」`；还没写内容时给带例子的占位（待办例 `加一条 明天 10:00 交设计稿 !3`）。触发词后面有内容时，六类来源照常按那段内容检索、普通命中排在预告下面，`↓` 可以选到它们；只输触发词时不搜索。范围也按种类对得上才冒预告：全部与动作范围两种都认，待办范围只认「加一条」类、笔记范围只认「记一条」类，`@` 应用 `@` Agent 等范围不冒；`>加一条 …`、`#记一条 …` 前缀照旧先切到动作 / 速记范围，再按同一口径认。
3. **落库复用既有命令，写完就带你到那一条。** 待办走 `todo_create`：时间与优先级沿用 `lib/todoDate.ts` 的 `parseTodo`（与待办页热录入同一口径——`明天 10:00`、`后天 08:30`、`!1` 低 / `!2` 中 / `!3` 高；只有钟点且已过 15:00 顺延到明天），标题为去掉时间与优先级词之后的其余正文；速记走 `note_create`，标题取正文首行前 40 字（与后端兜底同一口径）。成功后关面板、`focusTodo` / `focusNote` 跳到待办页并展开高亮那一条、或打开笔记页编辑器选中新速记，同时 toast「已加待办「…」· 截止 …」/「已记下速记「…」」；失败 toast「没记下：…」且面板留着，不留半条。

**实现与验证**

 - 前端纯函数 `helm/app/src/lib/quickAdd.ts`（111 行）：`QuickKind = "todo" | "note"`、`QuickIntent { kind, body }`、`QUICK_TRIGGERS`（14 个）、`parseQuick(raw)`（前缀匹配、长词优先、分隔符判定、去分隔空白）、`noteTitle(body)`（首行 trim 后按字符截 40）、`quickExcerpt(text, max = 28)`（空白压成单空格、超长加 `…`）；自带自测 `node helm/app/src/lib/quickAdd.ts` → **46 项断言全过**。
 - 前端 `helm/app/src/components/CommandPalette.vue`：`quick`（按当前范围过滤的 `QuickIntent`）、`quickRow`（预告行 `Row`，`key: qk-todo / qk-note`，`tag: 快捷录入`）、`searchText`（快捷录入时用触发词后的 `body` 去搜六类来源，否则原词）、`submitQuick(k)`（`quickBusy` 防重入；空正文只 toast「接着写要加的待办，比如「加一条 买牛奶」」/「接着写要记的内容，比如「记一条 评审先给结论」」；待办 `parseTodo` → `todo_create`，速记 `noteTitle` → `note_create`；成功 `emit("close")` + `focusTodo / focusNote` + `emit("go", "todos" | "notes")` + toast）。预告行插在 `rows` 最前面，`Enter` 在预告行上走 `submitQuick`，预告与普通命中各自沿用原有的 ↑↓ / Ctrl+Enter 预览 / Esc 逻辑；空正文时回车提示一句、不落库。
 - 不新增 Rust 命令（`lib.rs` 的 `generate_handler` 仍 158 个）、不改表结构、不加迁移；`cargo test --lib`：**287 passed / 0 failed**（无新增 Rust 单测）；`vue-tsc --noEmit` EXIT=0；版本六处升 0.66.0。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库还原后启动；产品代码验收期间零改动）：**117 项全过**——**v1 62/62**（待办类触发词逐个识别与预告副行：`明天 09:00`、`后天 08:30`、只有钟点过 15:00 顺延到明天、`!1` 低 / `!3` 高 / `!2` 中不显示尾巴、无时间「没有截止日期」；速记类触发词逐个识别与预告标题；只输触发词的空预告与回车提示不写库；六类来源照常在预告下命中并可按 ↓ 选中执行；回车落库后待办页展开回显标题 / 截止 / 优先级、笔记页编辑器选中新速记、toast 文案；落库后的标题/备注/用时与输入一致）；**v2 45/45**（接在 v1 落库上继续）：空输入的最近搜索仍列出、16 个动作照旧；范围联动：Tab 到笔记范围后「记一条」有预告而「加一条」无预告、Tab 到待办范围反之、动作与 Agent 范围的预告表现；`>加一条 买电池` 落到待办、`#记一条 灵感丙` 落到速记且编辑器打开、`@记一条 灵感乙` 不冒速记预告；命中行 `Ctrl+Enter` 打开右侧预览而不落库、Esc 先关预览再关面板、回车打开日历；56 字长待办：预告截 28 字 + `…`、落库 56 字完整、toast 截 24 字 + `…`；普通动作「打开日历」照常执行；`#站会` 只列速记命中、`#灵感丙` 立刻命中、回车打开已有速记编辑器；**v3 10/10（杀进程冷启动、不还原库）**（冷启动后 v1/v2 落库的速记正文与 56 字长待办、待办优先级 / 截止 / 无提醒无重复都保留，计数待办 21 / 速记 15；冷启动后再用「加一条 冷启动后再记一条 后天 08:30 !1」落库 id22、日期为后天 08:30、低优先级、无提醒无重复，待办页展开回显 `优先级 · 低`；「记一条 冷启动后新速记要点」落库并打开编辑器显示正文）。
 - 产物：`helm/Helm.exe` 12,902,912 字节，sha256 `63c6f1502b0f8662d4e72d6e0e2acb24b791fa9a8b8818b7ec262e5e19505f1d`；`helm/Helm_0.66.0_arm64-setup.exe` 3,787,706 字节，sha256 `d9db6a15afc114c3203425b00cf9e4986abb9d6401ed6d995f4e629f8d7fda23`（`tauri build` TAURI_EXIT=0；版本六处 0.66.0）。
 - 清理：验收后 `helm/_v066_*` 脚本与 `%TEMP%` 下本轮 `helm*066*`（备份库、图标副本、构建与运行日志、截图）已删；`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`），图标目录 86 个文件已还原，Helm 进程已退出。
 - 已知限制：**触发词必须在最前面**（「我要加一条 待办」不算）、**后面紧跟非分隔字符不算**（「加一条鱼」「加一条！急」都照常搜索）；速记的触发词在 `@` 应用范围与 Agent 范围不冒预告；快捷录入的待办只带标题、截止与优先级，**不设提醒与重复**（要的话落库后进待办详情再设）；快捷录入的速记标题取正文首行前 40 字，**不能顺手指定文件夹 / 标签**（存下后在速记页整理）；命令面板输入框是单行，一次只能录一条正文；预告行标题最多 28 字、toast 最多 24 字，超出加 `…`，落库内容完整；`#加一条 买牛奶` 的 `#` 前缀属于范围语法（切到速记范围，不冒待办预告），要录待办用无前缀或 `>`；待办只有钟点且已过 15:00 的顺延规则是 `parseTodo` 既有口径（与待办页一致）；`!2` 中优先级是默认值，预告与 toast 不显示优先级尾巴。

---

## v0.65 速记双链 · 正文里写 `[[标题]]` 链到别的速记、`[[#标签]]` 链到标签筛选：正文下方实时给出「引用 / 被引用」，打 `[[` 弹标题 / 标签补全，点一下跳过去

原型里速记写着「双链已开启」，Agent 的 `note.search` 工具说明也把双链列进检索面，但真身一直只有纯文本。v0.65 给速记正文接上双链：正文里写 `[[标题]]` 就链到同名速记，写 `[[#标签名]]` 就链到那个标签的筛选；编辑器正文下方多一条「引用 / 被引用」条，写 `[[` 时弹出补全；后端只加一个只读命令 `notes_links`，不改表结构、不加迁移。

**三条决定**

1. **语法按标题不按 id，解析与反向链接同一口径。** 前端 `helm/app/src/lib/noteLinks.ts` 的 `parseLinks` / `resolveLinks` 从正文里找 `[[…]]`：括号内去首尾空白，空名不算、超过 60 字不算、跨行不算、`[[` 嵌套时从内层重开；标题比较不区分大小写（只 trim 首尾、不改中间空白），`#` 开头的算标签链接。反向链接不存索引表：后端 `notes::links(db, id)` 按目标**当前**标题现查其它未删速记的正文（`body_mentions` 与 `parseLinks` 同口径），同一来源引用多次只算一条，自己引用自己不算。改名后旧链接不自动改正文——旧标题的引用条会变成琥珀色 `dup` 或虚线 `missing`，把正文里的标题改掉（或用补全重选一次）就恢复。
2. **没有新表、没有迁移、没有新搜索命令。** 双链只是正文里的约定，就存在原来的 `notes.content` 里：FTS 索引、分页、导出 / 导入、回收站原来怎么处理正文就怎么处理它。只新增一个只读命令 `notes_links`（命令 153 → 154），`ipc.ts` 的 mock 同口径实现。
3. **引用条分四种状态，点之前就看得出来：ok / dup / missing / tagmissing。** 有两条以上速记同名时不去猜哪一条——引用条标成 `dup`，title 写「有 N 条同名速记，不能确定是哪一条」，点它只 toast 提示把标题写具体些；没有叫这个名字的速记是 `missing`；`[[#标签]]` 没有这个标签是 `tagmissing`。标签链接命中后只切到该标签的筛选（清掉搜索词与范围，从第一页重取），不改任何速记；缺失的链接点了只 toast，不打断当前草稿。

**实现与验证**

 - 前端纯函数 `helm/app/src/lib/noteLinks.ts`：`parseLinks(body)`（去重后的 `LinkRef`：`raw` / `label` / `tag` / `start` / `end`）、`resolveLinks(links, notes)`（补成 `ResolvedLink`：命中 `id`、同名条数 `dups` 等）、`backlinksOf`（保留备查）；自带自测 `node helm/app/src/lib/noteLinks.ts` → 34 项断言全过。
 - 后端 `helm/app/src-tauri/src/notes.rs`：`pub const LINK_NAME_MAX = 60`；`NoteLink { id, title }`；`body_mentions(body, key)`；`pub fn links(db, id) -> Result<Vec<NoteLink>, String>`——目标不存在或已软删报「没有 id={id} 的笔记」，空标题直接返回空，来源按 id 升序；错误串前缀「读取速记链接失败：」。单测 `links_finds_backlinks_by_title_rules_and_ignores_self_deleted_and_tags`（`notes::` 11 个单测全过）。
 - 命令 `helm/app/src-tauri/src/commands.rs` / `lib.rs`：`#[tauri::command] notes_links(state, id) -> Result<Vec<NoteLink>, String>`；`lib.rs` 注册在 `notes_counts` 之后，**命令总数 153 → 154**。`cargo test --lib`：**287 passed / 0 failed**。
 - 前端 `helm/app/src/lib/ipc.ts`：加 `notes_links` 的 mock（按同一口径扫内存里未删的速记正文，未知 id 报「没有 id=… 的笔记」）；版本六处升 0.65.0。
 - 前端 `helm/app/src/views/NotesView.vue`：状态 `titlePool`（`notes_list { limit: 2000 }` 的 `{id,title}`）、`linkRefs`（由 `draftBody` + 标题池实时计算）、`linkTagState`（草稿里用到的标签名逐个查 `tag_list`）、`backLinks`（对当前速记调 `notes_links`，换速记 / 保存 / 刷新后重取，标题被改时 400ms 防抖重取）。正文 textarea 加 `@input` / `@click` 触发补全、`@keydown` 处理 Enter / Tab 收下第一条、Esc 收起、`@blur` 收起。补全面板 `.lsugg` 在正文下方：普通 `[[` 按子串过滤标题池（去重，最多 8 条），`[[#` 过滤现有标签；选中后插入 `[[标题]]` / `[[#标签]]`（光标后已有 `]]` 就吃掉）。正文下方 `.lbar`：「引用」行列出 `linkRefs`（点击 `openLink`：速记→`locateNote` 后加载并选中，必要时自动翻页加载到目标所在位置；标签→`tagFilter` 切过去并 `reloadList`；`dup` / `missing` / `tagmissing` 只 toast）；「被引用」行列出 `backLinks`（点击 `openBackLink` 打开来源）。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库还原后启动；产品代码验收期间零改动）：**80 项全过**——**v1 49/49**（初始无引用条；在正文里真实敲 `[[` 弹补全、继续输入按子串过滤、点候选插入完整 `[[标题]]` 且补全收起；引用条 ok 与 title「打开「…」」；Ctrl+S 后 `notes_links(目标)` 返回来源一条；点引用条打开目标、目标正文里的 `[[引用]]` 是 missing；目标显示「被引用 ← 来源」，点它回到来源；混合写法解析出 4 个引用：去空白仍命中、缺失速记 missing、缺失标签 tagmissing、空名 / 跨行 / 未闭合不算；点缺失链接 toast「没有叫「不存在的速记」的速记」且正文不变；同名两条小写匹配 → dup、title 说明两条、点击只提示不跳转；全大写写唯一标题命中；同一来源引用两次反向链接仍一条；把目标改名为「…-改」后来源两条旧引用变 missing、被引用清空，正文改成新标题后恢复 ok，点它打开目标且被引用仍是来源；`[[#标签]]` 建标签后 ok、点击切到 `#标签` 筛选且左栏该标签高亮、没速记贴该标签时列表为空、给一条挂上标签后点 `[[#标签]]` 筛出它、删标签后变 tagmissing）；**v2 31/31（杀进程冷启动、不还原库）**（冷启动后目标 / 来源 / 两条同名都在、正文保留 `[[新标题]]` 与 `[[#已删标签]]`、重进重新解析为 ok + tagmissing、`notes_links(目标)` 仍返回来源、点引用条打开目标且被引用仍列出；软删一条同名后 `dup` 恢复成 ok、点击打开存活的那条，恢复后再次 dup；软删目标后引用变 missing、`notes_links(目标)` 报「没有 id=… 的笔记」，恢复后重新 ok 且正文没被清；键盘 Enter 收下第一条标题补全、Esc 收起并保留输入；`[[#补xxxx` 恰好弹出新建的两个标签、Enter 收下第一条标签并 ok；无 `#` 的 `[[标签名]]` 按速记查为 missing；搜索「双链验收」只列出相关速记、清空回到全部；软删来源后目标的反向链接为空、回收站能看到来源）。
 - 产物：`helm/Helm.exe` 12,901,376 字节，sha256 `1d75030232cf93558474ba0d7d907a54cc03ee42c9a8b6526155842617688a96`；`helm/Helm_0.65.0_arm64-setup.exe` 3,786,514 字节，sha256 `e9d715fe583b251c9c06a2ffe37978705c7225b9f3793a1bd74a15722cd6f3a6`（2026-12-19 08:20 构建，`tauri build` TAURI_EXIT=0；`vue-tsc --noEmit` EXIT=0；版本六处 0.65.0）。
 - 清理：验收后 `helm/_v065_*` 脚本与 `%TEMP%` 下 `helm*065*`（备份库、图标副本、日志、截图）已删；`%APPDATA%\Helm\app.db` 已还原为干净备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，无 `-wal` / `-shm`），Helm 进程已退出。
 - 已知限制：**同名多条不猜**（没有按 id 精确指向的语法，把标题写具体或先用不同标题）；**改名不自动重写别人的正文**（旧链接变为 missing / dup，需要手改或用补全重选）；`[[#标签]]` 只切筛选、不打开某条速记；正文是纯文本 textarea，不做 Markdown / 双链渲染或预览，只有正文下方的引用条与补全面板；补全最多 8 条、按标题池顺序（按 id，不按最近使用或相关度），输入 `[[` 后超过 40 字、遇到 `]]` 或换行不再补全；补全与标题解析用的标题池都是最近更新的 2000 条速记（`notes_list { limit: 2000 }`），更旧的标题不在池里；反向链接只算未删的其它速记，自己引用自己、软删的来源或目标都不计；`special` 字符无特殊含义，只认 `[[` 与 `]]`。

---

## v0.64 日历日程 · 提前提醒 · 日程可以设「提前 N 分钟 / 小时 / 天」的提醒：到点落进通知面板（「日程提醒」章），点「打开」切到那一周并高亮；只在 Helm 的通知里，不发系统通知

原型里待办有提醒、日历只有一块块日程——会前一小时没人叫你，只能自己盯表。v0.45 给待办接了提醒（到点写通知、走静音 / 去重 / 专注 / 预算闸门），日程一直没有。v0.64 把同一套通知链路接到日程上：`events` 多存一个 `remind_at` 与 `remind_fired_at`（迁移 M0021，`user_version` 20 → 21），`notifications` 多一列 `event_id`；调度线程每分钟 tick 里多跑一趟 `fire_event_reminders`；前端日历新建 / 编辑面板多一个「提前提醒」下拉、日程块多一枚 ⏰ 徽标，通知面板对日程提醒多一章「日程提醒」并让「打开」定位到日历里的那一条。

**三条决定**

1. **提醒建立在新日程自己的 `remind_at` 上，并让「改期就平移」成为默认。** 面板里只选「提前 10 分钟 / 30 分钟 / 1 小时 / 2 小时 / 1 天 / 不提醒」六档，落库的是提前量换算出的绝对时刻 `remind_at = start_at − 提前量`；`events::create_with_remind` 与 `update_ex` 都要求提醒**严格早于结束**（恰好等于结束也拒：「提醒得在日程结束之前」——那一刻日程已经结束，提醒不会再响）。之后整块拖动、跨列换日、拖底边改时长或旧签名的 `event_update` 只改起止、没明说提醒时，提醒按原来的提前量跟着新的开始走；调用方显式传 `remind_at` 则用它，传 `clear_remind: true` 清掉。
2. **响过就记 `remind_fired_at = remind_at`，改期重算后重新待响，同一个提醒只响一次。** `sched.rs` 的 tick 每分钟调一次 `events::reminders_due(db, now)`（`remind_at <= now` 且 `remind_fired_at IS NULL OR remind_fired_at != remind_at` 且 `end_at > now`，按 `remind_at` 最多取 20 条），命中后写一条通知并把 `remind_fired_at` 记成这条的 `remind_at`；下一分钟条件不再成立。提醒被改到新的时刻（改开始、改提前量、显式传不同的 `remind_at`）时 `remind_fired_at` 清空——改期后的提醒会重新响一次；只改标题 / 备注 / 分类不动提醒、也不清 fired。到点时日程已经开始（例如提前量被改短或挪过）仍会响一次，正文写「已经开始 · 时间段」；还没开始写「N 分钟后开始 · 时间段」或「马上开始 · 时间段」。
3. **通知走同一套闸门、同一套面板，日程提醒只是多一列 `event_id` 和多一章「日程提醒」。** `sched::fire_event_reminders` 调 `notify::push_event(db, None, ev.id, Some("event-reminder"), &ev.title, Some(&body), false)`：静音、专注模式、同一件事一天只提一次（同一天同标题只第一条正常，其余 held 写「同一件事今天已经提过一次 · 别重复」）、每天 3 次主动预算都照待办提醒与固定日程的既有规则。有备注的日程正文用备注原文，没有备注才用「N 分钟后开始 · 2026-12-19 08:18 – 08:20」式的文案。通知面板把 `event-reminder` 显示成「日程提醒」；点「打开」调 `focusEventById(id)`，日历先大范围查一次找到这条日程、必要时切回周视图并翻到它所在那一周、`hot` 高亮约 2.6 秒并滚动到可见处，同时把这条通知标已读；不打开 Agent 抽屉。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/events.rs`：`Event` 与查询列补 `remind_at` / `remind_fired_at`；新增 `create_with_remind` 与 `update_ex`（旧的 `create` / `update` 保持签名并转发）；校验错误串「提醒得在日程结束之前」；平移规则 `start_at − (原 start_at − 原 remind_at)`；`reminders_due`（见上）；`mark_reminded`。单测覆盖：提醒校验与平移 / 重新待响（`remind_is_validated_shifted_and_rearmed`）、到点筛选与只响一次。
 - 后端 `helm/app/src-tauri/src/db.rs`：新增迁移 **M0021**（`events.remind_at INTEGER`、`events.remind_fired_at INTEGER`、`notifications.event_id INTEGER`），`user_version` 20 → 21；有单测从旧库升上来后列存在、旧数据 `remind_at` 为 NULL。
 - 后端 `helm/app/src-tauri/src/notify.rs`：`NtItem` 加 `event_id`，`push_event` 落 `event_id`；`sched.rs`：`fire_event_reminders(db, now)` 接进每分钟 tick（与 `fire_reminders` / `fire_todo_reminders` 并列），落表后 `agent::ping` 让侧栏角标与通知面板刷新；`lead_text` 把提前量说成人话（N 分钟 / N 小时 / N 天后开始）。
 - 后端 `helm/app/src-tauri/src/commands.rs` / `lib.rs`：`event_create` 收可选 `remind_at`；`event_update` 收可选 `remind_at` / `clear_remind`；`notify_list` 带出 `event_id`。**命令总数不变（153 个）**——只扩既有命令的参数。`cargo test --lib`：**286 passed / 0 failed**。
 - 前端 `helm/app/src/lib/ipc.ts`：`CalEvent` 加 `remind_at: number | null`、`NtItem` 加 `event_id: number | null`；mock 的 `event_create / event_update / event_list` 与 `notify_push` 同口径更新（mock 的 `event_update` 同样做「改期按原提前量平移、改提醒重算、`remind_at >= end_at` 拒」）。
 - 前端 `helm/app/src/views/CalendarView.vue`：新建 / 编辑面板加「提前提醒」下拉（`REMIND_LEAD`：不提醒 / 提前 10 分钟 / 30 分钟 / 1 小时 / 2 小时 / 1 天；已有日程存的是自定义提前量时自动补一项「提前 N 分钟」回显）+ 一行预览「将在 M月D日 HH:MM 提醒一次（落在 Helm 的通知里）」；保存后 toast 带「· 提醒 M月D日 HH:MM」；周 / 月 / 全天三种日程块各显示 ⏰ 徽标（当天只写 `⏰ 08:30`，跨天带日期，块 title 里写完整提醒时间）；拖动预览时提醒跟着预览平移、Esc / 取消恢复、松手提交由后端按提前量重算并重新待响。
 - 前端 `helm/app/src/components/NotifyPanel.vue` / `src/lib/bus.ts`：`SKILL_LABEL` 加 `event-reminder: 日程提醒`；新增 `focusEventById(id)`（`pendingEventId`），面板「打开」对 `event_id != null` 走日历定位并高亮。
 - 产物：`helm/Helm.exe` 12,890,112 字节，sha256 `69fe037d12eb150363ea92e571f74fe4d4639441b21e7a830ac2cc507871c5d6`；`helm/Helm_0.64.0_arm64-setup.exe` 3,780,102 字节，sha256 `b0c3b9c12bfce9dccf722aeeedc1e6974d240786ee587ade6d9d127cf8fc71bd`（2026-12-19 07:43 构建，`tauri build` TAURI_EXIT=0；版本六处 0.64.0）。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库还原后启动；产品代码验收期间零改动）：**86 项全过**——**v1 32/32**（日历界面：新建面板下拉默认不提醒、六档选项与说明；选提前 30 分钟落库 `remind_at = start − 30min`、`remind_fired_at` 空、toast 与块上 `⏰ 08:30` 徽标正确；编辑回填、改提前 1 天、跨天徽标与 title；再次打开回填；直连创建 15 分钟自定义提前量，面板自动补项回显）；**v2 33/33**（边界：提醒 = 结束 / 晚于结束都被拒、结束前 1 毫秒可以、提醒可落在开始之后、被拒不落库、缩短结束到等于提醒被拒；改期平移与还原；真实等 sched tick：两个到点日程各落一条通知且 `skill = event-reminder`、挂 `event_id`、正文「已经开始」「N 分钟后开始」、`fired = remind_at`、下一分钟不重复、有备注用备注原文；通知面板出现「日程提醒」章与正文，点「打开」面板收起、不弹抽屉、目标块 `hot` 且滚动可见、打开即已读、约 2.6 秒后高亮消失；跨周日程点「打开」切到 12 月 28 日那一周并高亮；当天预算用完时后续提醒进「被挡下」折叠区并写明原因）；**v3 21/21（杀进程冷启动、不还原库）**（提醒字段与 fired 保留、⏰ 徽标与 title 保留、无残留高亮；冷启动后新建带提醒日程到点照样落通知、「日程提醒」章与「打开」跳日历高亮、打开即已读；改期后重新待响再落一条新通知；`clear_remind` 清掉提醒与 fired 后不再响）。
 - 已知限制：**只在 Helm 的通知里响**，不发 Windows 系统通知 / 不弹系统提示音，通知面板没开时靠标题栏铃铛的未读角标提示；提醒只能按「相对开始的提前量」设（面板六档或后端任意毫秒），没有绝对时刻 / 重复提醒；到点时若通知已被静音、在专注模式、当天同类已提过或 3 次预算用完，这一条会被「挡下」（held）并写原因，但不补响；日程已经开始（`end_at <= now`，如全天日程只在开始前提醒）后不再响；改期后旧提醒已 fired 会重新响一次；重复规则不适用于日程；提醒只按本机本地时区算。

---

## v0.63 待办重复 · 每年 · 重复规则新增第五种「每年（yearly）」：按序列锚的月-日与钟点推进，2 月 29 日在平年夹到 2 月 28 日、闰年回到 29 日；提醒照 v0.61 的提前量随下一次继承

v0.52 的重复规则只有每天 / 工作日 / 每周 / 每月四种，生日、纪念日、年度体检这类「一年一次」的事只能用一次性待办，或者退而求其次用每月再手动跳。v0.63 给 `repeat.rs` 加上第五种规则 `yearly`：序列锚 `repeat_due_origin` 的月与日就是每年落点，钟点保持不变；2 月 29 日的锚在平年落到 2 月 28 日，闰年再回到 29 日——锚本身不丢，所以不会漂移成 28 日。不改表结构、不加迁移、不加命令。

**三条决定**

1. **每年按锚的「月-日 + 钟点」推进，2 月 29 日夹到平年的 2 月 28、闰年回到 29 日。** `repeat.rs` 的 `next_day_for` 新增 `yearly` 分支：取 `anchor_dom` 夹在 1..31 作为日号、锚的月份为月，从 `from_day` 所在年份起逐年尝试 `min(锚日号, days_in_month(年, 月))`，第一个严格晚于 `from_day` 的日期即下一次。于是 2 月 29 日的锚（`repeat_due_origin = 2028-02-29`）序列为 2029-02-28 → 2030-02-28 → … → 2032-02-29，中间几年锚不动。提前完成取锚之后的下一年；逾期完成沿序列一直推到严格晚于现在的那一年（不补生成漏掉的中间年份）。改子条的截止时间会像其它规则一样把锚重设为新的 `due_at`（新的月-日就是新的年度落点）。
2. **提醒不需要新代码：沿用 v0.61 的 `next_remind` 按提前量继承。** 父条带提醒时子条提醒 = 新截止 − 同一份提前量（如「前一天晚上 20:00」「提前 30 分」「截止后 1 小时」照原样平移），算出的时刻 `<= now` 就这一期不带；新子条 `remind_fired_at` 为空，到点由调度线程照常响一次。跨年时提前量可能落到 2 月 29 日（闰年）或 2 月 28 日（平年），随新截止自动对应。
3. **五处口径一起扩：后端校验与文案、Agent 工具说明、前端下拉与 mock。** `RULES` 由 4 项变 5 项、`normalize_repeat` 的错误串补上 `yearly 每年`；`label` 给 `yearly` 中文「每年」。`todo_create` / `todo_update` 的 `repeat_rule` 走同一套 `normalize_repeat`（无需改命令实现）。Agent 的 `todo.create / todo.update` 说明与参数文案同步加 `yearly` 与闰日说明；前端 `todoRepeat.ts` 的 `RepeatRule / REPEAT_RULES / REPEAT_LABEL / normalizeRepeat / nextTodoDue` 与 mock 同步扩成 5 种；`TodosView.vue` 下拉选项由 `REPEAT_RULES` 自动多出「每年」，`repeat-sel` 的 title 补一句闰日说明。不认 `每年` 这类中文写法，只认 `yearly`（去空白、不区分大小写）。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/repeat.rs`：`RULES: [&str; 5] = ["daily", "weekdays", "weekly", "monthly", "yearly"]`；`label(Some("yearly")) == Some("每年")`；错误串「认不出重复规则「…」，只支持 daily 每天 / weekdays 工作日 / weekly 每周 / monthly 每月 / yearly 每年」。测试：`normalize_accepts_five_rules_and_rejects_junk`（`yearly` 归一化、`annually` 等拒绝且错误串含 `yearly 每年`）、新增 `yearly_keeps_month_day_clamps_feb29_and_rolls_over`（跨年、2/29 锚夹取与闰年回归、显式 `anchor_dom = Some(29)`、提前完成、逾期多年、365 / 366 天方向、西五区时区同一时间戳按本地日历落 12 月 31 日）。`cargo test --lib repeat::` **10 passed**。
 - 后端 `helm/app/src-tauri/src/db.rs`：`todo_toggle_ex` 不用改（规则经 `next_todo_due` 统一推进、提醒经 `next_remind` 继承）；注释里规则枚举补 `yearly`。新增单测 `yearly_repeat_keeps_month_day_and_feb29_anchor`：以 2096-02-29 08:30 的「妈妈生日」为父条（备注 / 提醒提前 10 小时 / 置顶 / yearly），完成得 2097-02-28 08:30 子条、提醒 2097-02-27 22:30、字段照抄、锚仍是 2096-02-29；撤销完成撤回子条；再完成仍 2097-02-28 08:30；纯函数把锚推进到 2103 之后得 2104-02-29 08:30；改子条截止到 2098-07-04 09:00（同步把提醒设为 2098-07-03 23:00）后完成得 2099-07-04 09:00 与对应提醒；跨年夜 2099-12-31 23:59 得 2100-12-31 23:59。全量 `cargo test --lib` **281 passed 0 failed**；无新迁移（`user_version` 仍 20），无新命令。
 - `helm/app/src-tauri/src/settings.rs`：导入校验测试里原本拿 `yearly` 当非法规则的样例改为 `annually`（现在 `yearly` 合法）。
 - `helm/app/src-tauri/src/agent.rs`：`todo.create / todo.update` 的描述与参数说明补 `yearly` 与闰日说明；非法规则的提示改为「用 daily / weekdays / weekly / monthly / yearly」；测试 `todo_tool_repeat_rule_create_update_and_toggle` 末尾加 yearly 用例（2096-02-29 10:00 的「纪念日」带提醒创建 → 摘要含「每年」→ 完成得 2097-02-28 10:00 子条与 2097-02-27 20:00 提醒 → 普通待办改为 yearly → `annually` 报错含 `yearly 每年`）。
 - 前端 `helm/app/src/lib/todoRepeat.ts`：`RepeatRule` 加 `"yearly"`、`REPEAT_RULES` 加 `yearly`、`REPEAT_LABEL.yearly = "每年"`、`nextCandidate` 加 `yearly` 分支（与 Rust 同口径：`daysInMonth(y + add, m)` 夹取、从当年起逐年试、严格晚于 from）；自测由 67 项增至 **87 项断言**（`node src/lib/todoRepeat.ts` 输出「todoRepeat: 全部自测通过（87 项断言）」）。`src/lib/ipc.ts`：`Todo.repeat_rule` 注释补 `yearly`，mock 的 `todo_toggle / todo_create / todo_update` 走 `normalizeRepeat / nextTodoDue` 自动支持第五种；版本六处升 `0.63.0`（`package.json` / `package-lock.json` ×2 / `src-tauri/tauri.conf.json` / `Cargo.toml` / `Cargo.lock` → `0.63.0`）。
 - 前端 `helm/app/src/views/TodosView.vue`：`REPEAT_OPTION` 加 `yearly: "每年"`，下拉多出「每年」一项；`repeat-sel` 的 title 由「重复规则会保留标题、备注、提醒（保持同一份提前量，已过点就不带）、优先级与这条规则」补为「…与这条规则；每年按锚定日的月-日推进，2 月 29 日在平年落到 2 月 28 日、闰年回到 29 日」。其余界面（徽标 `↻ 每年`、完成 toast「下一次 … · 提醒 …」、提醒徽标、今日卡片 / 专注浮层 / 日历排期的共用逻辑）继承 v0.52 / v0.61 的同一套代码，无需改动。`vue-tsc --noEmit` EXIT 0。
 - 产物：`helm/Helm.exe` 12,878,848 字节，sha256 `6739226b847a654c70f76ae1016c8970329792c46a0ecd94d98da663d825e191`；`helm/Helm_0.63.0_arm64-setup.exe` 3,776,811 字节，sha256 `7f273875242e96260698ec99e21bd1d8493a3771ade9eee5ba8f9ceeda37937d`（2026-12-19 07:01 构建，`tauri build` TAURI_EXIT=0）。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库还原后启动；产品代码验收期间零改动）：**65 项全过**——**v1 18/18**（待办页界面：下拉严格为 `none=不重复|daily=每天|weekdays=每个工作日|weekly=每周|monthly=每月|yearly=每年`；新建无日期待办选 yearly 只提示「先选截止日期…」、下拉暂显 yearly、无徽标、库仍为空；接着选截止 2027-06-18 09:30 → 库 `repeat_rule='yearly'` 且 `repeat_due_origin = due`、徽标显示每年、toast「已设为每年」；设提醒 2027-06-17 20:00 → 落库并出 ⏰ 徽标；界面点完成 → 子条落库 2028-06-18 09:30 / 提醒 2028-06-17 20:00 / 锚 2027-06-18 09:30、父条带链接与完成时刻，toast「完成了「年度体检预约」· 下一次 2028年6月18日（周日）09:30 · 提醒 2028年6月17日（周六）20:00」，子条即时徽标 `↻ 下一次` + ⏰）。**v2 38/38**（直连：`todo_create` 接受 `Yearly` 归一化为 `yearly`、无日期 yearly 被拒且不留孤儿行、`annually` 被拒且错误串列出 `yearly 每年`、无日期已有待办设 yearly 被拒；闰日锚 yearly 链 2028-02-29 08:30 → 2029-02-28 → 2030-02-28 → 2031-02-28 均 08:30 且提醒保持提前一晚 20:00，撤销撤回、再完成、孙条，2032-02-29 回到闰日；改子条截止到 2033-03-01 09:00 重设锚后得 2034-03-01 09:00 与 02-28 21:00 提醒；跨年夜 2026-12-31 23:59 → 2027-12-31 23:59 无提醒；逾期多年的 yearly 推到 2027-01-15 10:00 且锚仍 2025-01-15；截止后 1 小时的负提前量照原样平移；下一期提醒已过点则不带且截止仍推对、元数据完整；逾期但提醒仍在将来则保留；导出 JSON 含 `yearly` / 锚 / 提醒且 version 0.63.0，导入后子条提醒 / 规则 / 锚保留、`remind_fired_at` 重置、链接为空，继续完成得 2035-03-01 09:00 与 02-28 21:00 提醒、锚仍 2033-03-01；重进待办页回显 `↻ 每年` / paused / ⏰ 徽标，界面完成得 2036-03-01 09:00 与闰日 2036-02-29 21:00 提醒）。**v3 9/9**（杀进程冷启动不还原库：库中年份规则行仍在、闰日父条链接保留、最新子条 due/提醒/锚正确、界面 yearly 徽标回显、跨年夜子条只有 `↻ 每年` 无提醒；冷启动后在界面再完成得 2037-03-01 09:00 与 2037-02-28 21:00 提醒、新子条即时徽标 `↻ 下一次` + ⏰；未知 id 报「没有 id=999999 的待办」）。
 - 验收脚本自身修正：v3 初版把父条 id 写死成 12（实际 v1 在干净库上先建了「年度体检预约」占 12），改为按标题 + 截止时间查找；「跨年夜」要取未完成的那条。
 - 已知限制：只支持五种固定规则，没有「每 N 年」「每 N 天 / 周 / 月」或自定义间隔；`yearly` 只认英文词，不认「每年」这类中文写法；2 月 29 日的锚在平年固定落 2 月 28 日（不会顺延到 3 月 1 日）；不处理「每年最后一个工作日」这类语义；一律按本机本地时区的固定钟点推算，不随跨时区旅行调整，夏令时没有专门处理（仅由单测保证不 panic）；逾期完成只生成一条下一次并推到严格晚于现在，不补生成漏掉的中间年份；提醒继承仍是 v0.61 的同一套语义（只在完成那一刻算一次、这一期过点不带则下一期不自动恢复）；导入 v0.58 之前的旧导出（无锚）接回的 yearly 只标完成不生成下一次。

---

## v0.62 速达 · 手动添加的条目可以改名 / 换路径 · 只对自己登记进来的应用点 ✎ 就地改显示名或启动路径（使用次数、图标缓存、常用排序都保留）；扫描开始菜单得到的条目不参与

v0.59 的手动添加只能「移除再重加」：想改一个显示名，或程序换了位置，就得删掉登记再重新添加——启动次数从零开始，手滑点错还可能把整条弄丢。v0.62 给手动条目加上就地编辑：卡片 hover 时多出一个小铅笔 ✎（`.appedit`），点开一个内联面板回填当前的名字与路径，保存时只写这两列，别的什么都不动。

**三条决定**

1. **只编辑手动条目，一次只开一个面板。** `apps::update_manual(db, id, name: Option<&str>, target: Option<&str>) -> Result<App, String>` 只认 `kind = 'manual'` 的行，扫描项报「「File Explorer」是扫描出来的，不是手动添加的——不能在这里改名或换路径」；编辑面板（`section.addbox.editbox`）与添加面板互斥——开着编辑点「＋ 添加应用」会收起编辑并重置添加草稿，反之打开编辑也会收起添加面板；打开面板时名字框自动聚焦全选（`focus() + select()`），直接键入就是改名；点另一条的 ✎ 直接切换编辑对象（`.appedit.on` 高亮正在编辑的那条）。
2. **名字与路径各自可省（`Option`），校验与添加共用一套。** `None` 表示不改（两 个都不传也成功返回原行）；`Some` 时名字走 `clean_app_name`（trim、≤40 字、不含控制字符；trim 后为空报「应用名字不能为空」），路径走 `tidy_target` + `validate_manual_target`（trim、去首尾引号、`/` 规范成 `\`、必须是 `.exe / .lnk / .bat / .cmd` 的绝对路径且文件存在；空报「还没有填程序路径」）。换到别的文件时与其他行 `COLLATE NOCASE` 判重，冲突报「这个路径已经在速达里了：「占用者」」且原条目不变；只改自己路径的大小写不算冲突。
3. **只改登记，不碰使用记录与其它列。** 成功只 `UPDATE apps SET name = ?2, target = ?3 WHERE id = ?1`，`launch_count / last_launched_at / icon_path / kind / category / args` 原样保留；换了路径才删旧目标的图标缓存文件（`icons::cached_path`），前端返回后再异步 `refreshIcons([id])` 重取新图标；名字可以重复（只按路径判重）。前端 toast：只改名「已把「旧」改名为「新」」，换路径「已更新「名」· 换到新路径」，都没变「没有改动」且不写库；什么都没改时也直接收起面板。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/apps.rs`（LF，1,123 行）：`pub fn update_manual(db: &Db, id: i64, name: Option<&str>, target: Option<&str>) -> Result<App, String>`（在 `remove_manual` 之后）；`commands.rs` 加 `#[tauri::command(rename_all = "snake_case")] pub fn app_update(state, id, name: Option<String>, target: Option<String>) -> Result<App, String>`，`lib.rs` 注册 `commands::app_update`（命令总数 156 → **157**）；`apps.rs` 单测 9 → **10 个**（新增 `update_manual_renames_repaths_and_keeps_usage_history`：只改名 / 只换路径含正斜杠与包裹引号规范化 / 两者一起改 / 空名 / 41 字 / 换行 / 空路径 / 相对路径 / 扩展名不对 / 文件不存在 / 目录 / 失败不落库 / 只改自己大小写 / 占用别的行路径被拒 / 扫描项拒 / 未知 id / 原文件仍在），全量 `cargo test --lib` **279 passed 0 failed**；无新迁移、无表结构变化。
 - 前端 `src/lib/ipc.ts`：mock 加同口径 `app_update`（找不到 id、扫描项拒绝、空名、超长 / 控制字符、路径规范化与 绝对路径 / 扩展名校验、判重），`AppItem` 不变；版本六处升 `0.62.0`。
 - 前端 `src/views/AppsView.vue`：新增编辑态 `editing / editId / editName / editTarget / editError / editBusy / editNameEl / editTargetEl / editTitle`，`openEdit(a)`（只对 `kind === 'manual'`，`adding = false`、`removeFor = null`、回填并 `setTimeout` 里 `focus() + select()`）、`closeEdit()`（`editBusy` 时忽略）、`submitEdit()`（本地空名 / 空路径先拦并聚焦对应输入框；无改动 → 关闭并 toast「没有改动」不写库；成功 `await load()`、换路径才 `refreshIcons([id])`、关闭面板并按情况 toast；失败 `editError` 就地显示 `errText(e)`）；`press(a)` 与 `load()` 的警告清理同步；模板在添加面板下方渲染 `section.addbox.editbox[aria-label="编辑手动添加的应用"]`：名字输入框（`maxlength=40`，Enter 保存 / Esc 关闭，标题「显示名字 · 正在编辑「旧名」」）、路径输入框（Enter 保存 / Esc 关闭）、「保存」（`保存中…`）/「取消」按钮、错误行 `p.adderr` 或提示「只改这条在速达里的登记：使用次数保留，不移动、不复制磁盘上的程序文件；打开时用新路径。按 Esc 取消。」；卡片在手动条目上渲染 `button.appedit`（✎，`title="编辑：改名或换路径"`，`aria-label="编辑手动添加的应用"`，hover / focus-within / `.on` 时显形），常用区与全部区两处列表都有。
 - 版本号升 `0.62.0`（六处）。产物：helm/Helm.exe 12,877,824 字节，sha256 57ab7b2bc0fec5db0e0b4768d250675c31989f8783725c03caedd62d8e0ab99e；helm/Helm_0.62.0_arm64-setup.exe 3,776,354 字节，sha256 e756ceba30b89ec735edfe2bfca80c0616df30b24ff5228ce8fe4be28080d0d3（vue-tsc EXIT 0，tauri build TAURI_EXIT 0）。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库 `%TEMP%\helm_v062_backup.db` 还原 + 干净图标缓存 86 个文件）：**128 项全过**——**v1 68/68**（手动添加 → 图标 / 名称 / 路径校验 → 打开面板聚焦全选 → 改名 / 换路径 / 图标缓存替换 → 两段式移除 → 实际用新路径启动到前台）→ **v2 51/51**（直连 `app_update` 的边界与全部错误串、只改自己路径大小写、检查项与扫描项目不被波及；界面编辑态互换、添加 / 编辑面板互斥、Esc 两输入框不改、回车保存、搜索中保存；同名允许、移除后重新添加、`app_import_paths` 回归；改名 / 换路径后启动走最新目标）→ 杀进程冷启动 **v3 9/9**（改名与使用次数跨重启保留、重新打开编辑回填最后保存的值、改过路径的条目冷启动后仍启动新目标且计数正确）。
 - 验收中修掉的问题：打开编辑面板后名字框没有全选——`setTimeout` 里先拿名字框 ref 在 `v-for` 首次渲染时可能尚未就绪，改为 `const el = editNameEl.value || editTargetEl.value; el?.focus(); el?.select();` 后改名可直接键入。
 - 已知限制：只支持手动添加的条目（扫描开始菜单得到的应用不能改名 / 换路径 / 移除）；一次只编辑一条、不支持批量；名字可以重复（只按路径判重）；改路径只改登记不搬文件，旧路径的文件不动；不支持拖拽文件到编辑框换路径、不能恢复默认名字；编辑器是内联面板不是弹窗，长路径在输入框里横向滚动；`app_update` 命令不发 `agent` 事件，开着速达页时从别处直连改库不会自动刷新（界面自己的保存走 `await load()` 会刷新）。

---

## v0.61 待办重复 · 提醒随下一次继承 · 完成重复待办时，新生成的子条保持父条同一份提醒提前量（next_due − (parent_due − parent_remind)）；算出的提醒已不晚于此刻就不带，到点由调度线程对新子条重新响一次

v0.52 的重复待办在 `todo_toggle_ex` 里照抄标题 / 备注 / 优先级 / 置顶 / 规则 / 序列锚，唯独不复制 `remind_at`（当时单测断言「提醒不继承」）——于是带提醒的待办勾完一次，下一期就悄悄没提醒了，这正是重复待办最常用的场景。「提醒以后还有没有」也不是简单把旧提醒原样搬过去：按日期平移会在每月 31 日 → 小月夹到 28 日时把「前一天晚上」的提醒落到新截止之后；按固定钟点又解释不了「提前一晚」。这一版按提前量继承，不改表结构，只动 `todo_toggle_ex` 与 `repeat.rs`。

**三条决定**

1. **继承的是提前量，不是时刻。** `repeat::next_remind(parent_due, parent_remind, next_due, now)`：`lead = parent_due − parent_remind`（提醒可以早于截止很多、同刻，甚至设在截止之后即负提前量），`next = next_due − lead`；父条没有提醒就是 `None`。这样每天提前 30 分钟的待办，下一期仍是提前 30 分钟；每周提前一晚 20:00 的待办，下一期还是新截止前一天 20:00；每月 31 日 10:00 提前 14 小时（前一天 20:00）的待办，二月截止夹到 28 日 10:00、提醒随之变 2 月 27 日 20:00，三月又回到 31 日 / 30 日 20:00。
2. **算出的提醒已不晚于此刻（`next <= now`）就这一期不带，免得一生成就补响。** 逾期完成时下一格截止已贴近现在，旧的提前量可能把提醒落到过去；`next_remind` 返回 `None`，子条 `remind_at` 为空，提醒只在完成那一刻按父条的当前提醒算一次；这一期没带就不会自动回来，想恢复在待办里重新设即可。早期（`now < next`）正常携带。父条没提醒、或这一期已丢弃提醒的子条再完成，孙条同样没有提醒。
3. **新子条从「未响过」开始。** `todo_toggle_ex` 的 INSERT 写入 `remind_at` 而不写 `remind_fired_at`（列为 NULL），所以父条即使已经响过，新一期的提醒到点仍会由 `sched::fire_todo_reminders` 通过 `todo_reminders_due` 正常落一条 `todo-reminder` 通知，只响这一次；提醒不参与规则与序列锚，去掉父条提醒不影响已生成或未来的子条规则。

**实现与验证**

 - 后端纯函数 `helm/app/src-tauri/src/repeat.rs`（435 行，9 个单测）：新增 `pub fn next_remind(parent_due: i64, parent_remind: Option<i64>, next_due: i64, now: i64) -> Option<i64>` 与单测 `next_remind_keeps_the_lead_and_drops_points_already_past`（每天 / 每周 / 工作日周五→周一 / 每月跨小月与回锚 / 同天提前 1 小时 / 负提前量 / 提醒与截止同刻 / 无提醒 / 逾期已过点 / 恰好等于 now 与晚 1 毫秒）。
 - `helm/app/src-tauri/src/db.rs`：`todo_toggle_ex` 完成分支在 INSERT 子条时计算 `crate::repeat::next_remind(due, cur.remind_at, next_due, ts)` 并写入 `remind_at`（`remind_fired_at` 留空）；原有单测 `repeating_todo_spawns_next_on_completion_and_keeps_fields` 的「提醒不继承」断言改为继承同一提前量；新增 `repeating_todo_carries_reminder_and_new_child_rearms`（30 分钟提前量进子条、未响过、到点进 `todo_reminders_due`、响过不再进、孙条继续继承；清子条提醒或改提醒会让父条脱钩）与 `repeat_reminder_follows_weekly_monthly_and_drops_when_already_past`。`cargo test --lib` **278 passed, 0 failed**。
 - Agent：`agent.rs` 的 `todo.toggle` 结果 `spawned` JSON 增加 `remind`（`spawned.remind_at` 格式化为本地时间），摘要追加「（提醒 …）」；`todo.create / todo.update` 的说明补上「下一次继承提醒（同一提前量，已过点不带）」。
 - 前端 `src/lib/todoRepeat.ts`（260 行）：新增 `nextRemind(parentDue, parentRemind, nextDue, now)` 与 16 项自测（总计 **67 项断言**，`node src/lib/todoRepeat.ts` 输出「todoRepeat: 全部自测通过（67 项断言）」）；`ipc.ts` mock 的 `todo_toggle` 生成的 `spawned` 用 `nextRemind` 填 `remind_at`。
 - 提示文案三处：`TodosView.vue` 完成 toast 变为「完成了「…」· 下一次 [日期时间] · 提醒 [日期时间]」，父条有提醒而这一期已过点时为「… · 提醒已过点，这一期不带」；重复下拉 title 说明「下一次会保留标题、备注、提醒（保持同一份提前量，已过点就不带）、优先级与这条规则」。`FocusOverlay.vue` 专注里的「↻ 下一次已排到 …」与 `CalendarView.vue` 排期面板完成的 toast 都追加「· 提醒 …（周X）HH:MM」（跨年带年份）。
 - 版本号升 `0.61.0`（六处）。产物：helm/Helm.exe 12,870,656 字节，sha256 3b2476f3558fa686195e42dd6e39b111233ef990f496a2a8bfc5675e8279db79；helm/Helm_0.61.0_arm64-setup.exe 3,773,421 字节，sha256 e9b5a3cf0c8cc22026679a1ed4690e6fe96ec3a6369f79c2b9d77e07058e4a78。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 最终 exe，干净库还原后启动，**94 项全过**）：**v1 45/45** 界面经真实鼠标键盘——新建「晨会提醒验收」设截止 2026-12-21 09:00、每周、提醒 08:30（徽标 `⏰ 12-21 08:30`、`remind_fired_at` 为空）→ 勾完成生成子条 `due 12-28 09:00 / remind 12-28 08:30 / remind_fired_at NULL`、`repeat_due_origin` 仍 12-21、toast「完成了「晨会提醒验收」· 下一次 12月28日（周一）09:00 · 提醒 12月28日（周一）08:30」、子条徽标 `↻ 下一次` + `⏰ 12-28 08:30` → 再完成得孙条 2027-01-04 09:00 / 08:30（跨年 toast 带 2027 年）→ 撤销子条完成会撤回孙条、撤销父条时已动过的子条脱钩留存、旧子条仍带自己的提醒。**v2 41/41** 直连真实命令：每天（+1 天 / 提前 30 分保持）、工作日（周五 09:00 → 周一 09:00，提醒 08:45）、每周（前一天 20:00）、每月（2027-01-31 10:00 → 02-28 10:00，提醒 02-27 20:00 → 03-31 / 03-30 20:00，锚不变）、负提前量（截止后 1 小时的提醒照原样平移）、无提醒、逾期已过点丢弃、逾期但仍在将来保留、清子条提醒后孙条也没提醒、改父条提醒不影响子条；**到点重响**：让继承来的提醒落在约 8 秒后，调度线程（60 秒 tick）真的写了 `todo-reminder` 通知（标题同父条、正文「截止 2026-12-19 10:00」、`held 0`）、子条 `remind_fired_at` 记下该时刻、再等一个周期不重复；**导出 / 导入往返**保留子条 `remind_at`、导入后 `remind_fired_at` 重置为空，继续完成仍按锚与提前量推算（04-30 / 04-29、05-31 / 05-30 回到 31 日）；待办页完成 toast 的两个分支（继承显示提醒 / 已过点声明不带）。**杀进程冷启动 v3 8/8**：不还原库重启，子条 41 的提醒 08:00 / 每天 / 未响过、父条 12 → 子条 14 链接与提醒、旧脱钩子条 13、无提醒的孙条 32、界面徽标（今天 08:00 / 明天 08:00）都保持；冷启动后勾完成仍按同一提前量生成 12-20 10:00 / 08:00，未知 id 报错。
 - 已知限制：只在完成那一刻算一次提醒——父条之后改提醒不影响已生成的子条；这一期因过点没带提醒，下一期不会自动恢复（重新在待办里设即可）；只继承提前量，不识别「工作日早上 9 点」这类与截止无关的绝对提醒时刻；按本地钟点算提前量，夏令时没有专门处理；新子条不继承父条的 `remind_fired_at`、也不继承父条已有的通知记录；导入 JSON 会清空 `remind_fired_at`，未到点的提醒仍按原时刻再响一次。

---

## v0.60 速达 · 已运行就切到前台 · 启动前先看有没有已在运行的可见窗口：命中就把那个窗口还原并切到前台（不再新开实例、不计启动次数），没命中才真正启动；`.lnk` 先解析出目标 exe / 参数 / 工作目录再启动

`TOOLS.md` 与 `toolCatalog.ts` 里 `app.launch` 的描述一直写着「启动 exe/lnk/URL；已运行则切前台」，原型点应用时也提示「启动 微信 · 切到已有窗口」，但真身的 `apps::launch` 每次都直接 `ShellExecuteW`——微信 / Excel 这类单实例程序会自己激活已有窗口，记事本、绿色软件则会越开越多；v0.59 加进来的手动添加条目同样没有「已运行就切前台」的行为（`PRODUCT.md` 速达条目也挂着这句待接）。这一版把它补上：不改表结构，只改启动前的判断与 `.lnk` 的启动方式。

**三条决定**

1. **按目标 exe 文件名匹配运行中的可见窗口，不按名字猜。** `apps::launch(db, id)` 先查登记行、确认路径存在，再拿条目 `target` 算「exe 键」：`.exe` 取文件名小写；`.lnk` 先用 `IShellLinkW` + `IPersistFile` 读出快捷方式指向的 exe（环境变量展开），再取文件名；URL、没有 `.exe` 后缀的目标（`.bat / .cmd`）不参与匹配，仍然每次都启动。运行中窗口来自 `perceive::imp::running_windows()`（`EnumWindows` 取可见、有标题、非工具窗 / 无 owner / 非 cloaked 的顶层窗口，带 hwnd、标题、pid、进程名、是否最小化）；`pick_running(exe_key, rows)` 按进程名不区分大小写比较，Z 序里优先挑未最小化的，否则第一个最小化的。命中后 `perceive::imp::focus(hwnd)`：`IsWindow` 校验 → 最小化则 `ShowWindow(SW_RESTORE)`、否则 `SW_SHOW` → 临时 `AttachThreadInput` + Alt 键技巧 + `BringWindowToTop` + `SetForegroundWindow`，最后用 `GetForegroundWindow` 核对，系统不让抢前台时返回中文错误（`切到「…」失败：…`）。
2. **切到前台不算一次启动。** `apps::launch` 的返回类型从 `App` 改为 `LaunchOut { ...App 平铺, switched: bool, window_title: Option<String> }`：命中时 `switched: true`、`window_title` 是实际切到的窗口标题，`launch_count / last_launched_at` 原样不动；真正 `ShellExecuteW` 成功才 `launch_count + 1`、写 `last_launched_at`。这样「常用 / 最近用过」的排序仍反映真实启动，不会因为反复切窗口被刷上去。前端 `AppsView.vue`（速达页，写回 `all` 源数组以便常用区重排）、`LauncherCard.vue`（总览速达卡）、`Dock.vue`（底部 Dock）三处都读 `switched`：速达页与速达卡在已切到时显示「已切到 名字「窗口标题」」（无标题时「已切到 名字」）；Dock 原先只在已切到时弹 toast，保持原样；`CommandPalette.vue` 与 Agent 的 `app.launch` 不弹 toast，但拿到同样结果。
3. **`.lnk` 先解析成目标再启动（验收中发现的真机 bug）。** 验收时发现：在 Release 构建里对 `.lnk` 直接 `ShellExecuteW` 会卡在调用线程里不返回（工作线程里 `rx.recv_timeout(350ms)` 超时后当成功返回，界面提示「已打开」、计数 +1，可进程根本没起来；真实快捷方式如 Clash Verge 同样）。修复：`shell_open(target)` 在目标是 `.lnk` 时先用同一套 `resolve_lnk_full` 读出 `LnkTarget { exe, args, dir }`，对解析出的 exe 调 `ShellExecuteW`（`lpParameters = args`、`lpDirectory = dir`，空则 null），解析失败才退回原 `.lnk`；同时在工作线程里配对 `CoInitializeEx(STA)` / `CoUninitialize`。修复后 `.lnk` 首次启动能拉起目标进程，已运行时再点按 exe 键命中同一个运行窗口切前台。

**实现与验证**

 - 后端 `helm/app/src-tauri/src/perceive.rs`：`mod imp` 改 `pub(crate)`，新增 `pub struct Running { hwnd, title, pid, app, minimized }`、`pub fn running_windows() -> Vec<Running>`；模块外新增 `pub(crate) use imp::Running`、`pub(crate) fn running_windows()`、`pub(crate) fn focus_running(hwnd) -> Result<Value, FileErr>`，非 Windows 平台同名桩（空列表 / unsupported）。
 - 后端 `helm/app/src-tauri/src/apps.rs`（978 行）：新增 `LaunchOut { #[serde(flatten)] app: App, switched: bool, window_title: Option<String> }`、`WindowHit { title, pid, minimized_before }`、`LnkTarget { exe, args, dir }`；`launch` 改为返回 `LaunchOut`；新增 `switch_if_running(target) -> Result<Option<WindowHit>, String>`、`target_exe_key / exe_key_of / pick_running / resolve_lnk / resolve_lnk_full / expand_env`；`shell_open` 对 `.lnk` 先解析再 `ShellExecuteW`。`Cargo.toml` 的 `windows` crate features 补 `Win32_Storage_FileSystem`、`Win32_System_Environment`（`IShellLinkW::GetPath` 与 `ExpandEnvironmentStringsW`）。
 - 命令与 Agent：`commands.rs` 的 `app_launch` 返回类型改为 `Result<LaunchOut, String>`；`agent.rs` 的 `app_launch` 工具内置程序与库内应用两条路径都先走 `switch_if_running` / `apps::launch`，命中时 summary 为「「名字」已经在运行，切到了「标题」」（无标题时「…已经在运行，已切到前台」），结果 JSON 带 `switched: true, title`。命令总数不变（156），无新迁移。
 - 单测：`apps.rs` 新增 4 个（`running_check_only_matches_executables_by_exe_name`、`pick_running_prefers_visible_non_minimized_window_in_z_order`、`lnk_resolves_to_target_exe_for_running_check`（测试里用 COM 建真实 `.lnk` 再解析）、`launch_reports_unknown_app_id`；模块 9 个全过）；`cargo test --lib` 全量 **275 passed, 0 failed**。
 - 前端 `src/lib/ipc.ts`：新增 `LaunchOut`（平铺 `AppItem` + `switched` + `window_title`）类型；mock 的 `app_launch` 计次后返回 `switched: launch_count > 0`（简化演示，不探测真实窗口）；版本号六处升 0.60.0。`AppsView.vue`、`LauncherCard.vue`、`Dock.vue` 读 `switched / window_title`。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite + 自建 WinForms 探针程序 `helmfx-gui.exe`（窗口标题「HelmFx 探针窗口」）与其快捷方式 `helmfx-gui.lnk`，用 Windows 进程表 / 前台窗口实测，最终 exe，干净库还原后启动）：**108 项全过**——
   - v1 62/62（速达页 + 直连命令）：干净库（74 个应用、无 manual）起步，经界面「＋ 添加应用」登记四个手动条目（`helmfx-gui.exe`「A1 记事」、`helmfx-gui.lnk`「A1 链接」、大小写不同的 `HelmFx-GuiCase.exe`「A1 大小写」、带空格的 `helm fx gui.exe`「A1 空格」）；首次点未运行的 A1 记事 → toast「已打开 A1 记事」、计数 0→1、`last_launched_at` 写入、探针进程出现且窗口可见未最小化；再点 → toast「已切到 A1 记事「HelmFx 探针窗口」」、窗口到前台、同一 pid、仍单进程、计数仍 1 时间不变；最小化后点 → 窗口还原并到前台、计数不变；大小写不同文件名、带空格路径登记与启动；删掉磁盘文件后点 → toast「找不到「…」的启动路径」、计数不变；两段式移除；`.lnk` 冷启动（修复点）→ 目标 GUI 进程真的起来、标题「HelmFx 探针窗口」、计数 +1；再点 →「已切到 A1 链接「HelmFx 探针窗口」」、单进程同 pid、在前台、不计次；真实微信（`.lnk` → Weixin.exe，早已在运行）直连 `app_launch` → `switched: true`、`window_title: "微信"`、前台变为微信窗口、计数仍 0 且无启动时间，再调一次结果不变；未知 id 报「没有 id=999999 的应用」。
   - v2 37/37（总览速达卡 + 底部 Dock，接在 v1 之后的库上）：总览 9 张卡里速达卡显示 16 个应用（含新加的手动条目）、底部提示「点一下打开 · 已在运行则切到前台」；在速达卡点未运行的 A1 记事 → 卡片 flash「已打开 A1 记事」、新进程起来、计数 1→2；再点 → flash「已切到 A1 记事「HelmFx 探针窗口」」、同一 pid 且真正到前台、不计次（仍 2、时间不变）；flash 约 2.4 秒后消失、底部提示回显；最小化后点速达卡 → 窗口还原并到前台、仍不计次；速达卡上点 A1 链接（`.lnk`）冷启动 → flash「已打开 A1 链接」、目标窗口真的起来、计数 1→2；再点 → flash「已切到 A1 链接「HelmFx 探针窗口」」、同一 pid 到前台、不计次；底部 Dock 里 A1 记事 / A1 链接在启动过后进入常用：点未运行的 A1 记事 → 无 toast 新开进程、计数 2→3；再点 → dock toast「已切到 A1 记事「HelmFx 探针窗口」」、同一 pid 在前台、计数仍 3、toast 1.8 秒后消失；Dock 点已运行的 A1 链接（`.lnk`）→ toast「已切到 A1 链接「HelmFx 探针窗口」」、同一 pid 在前台、不计次；重进总览后数据库计数保持（A1 记事 3、A1 链接 2），速达卡仍列着这两个条目。
   - v3 9/9（杀进程冷启动，不还原库）：78 个应用与手动条目计数保留、速达页回显次数；冷启动后 `.lnk` 不在运行时直连 `app_launch` → `switched: false`、目标进程真的被拉起、计数 +1；紧接着再调 → `switched: true`、`window_title: "HelmFx 探针窗口"`、计数与时间不变；未知 id 错误串不变。
 - **验收中修掉的问题**：唯一的真机产品缺陷是 `.lnk` 冷启动不生效（见决定 3），在 04:53 的最终构建里修复；验收脚本的预期修正（如速达卡 `title` 是完整 target 路径而非名字、Dock 需收到 window focus 才重新 `app_list`）都不是产品问题。
 - 产物：helm/Helm.exe 12,868,096 字节，sha256 c0fe2a2a621b6dc65ec28ccbd500a8e64b7e737e2d667401375c51d4b1e21517；helm/Helm_0.60.0_arm64-setup.exe 3,772,092 字节，sha256 5880f7bf33bbc156ea5959bf3eb66e6afac511626b45cc6cbddba95af3252450。
 - 验收后清理：停掉 helm 与探针进程，AppDB 还原为验收前备份（647,168 字节，sha256 052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8，无 -wal / -shm）；删除全部 `_v060_*` 临时脚本、`helmfx-gui` 夹具目录、`%TEMP%` 下截图 / 日志 / 备份。
 - 已知限制：只匹配有可见顶层窗口的进程（后台托盘、无窗口服务进程、UWP 或标题为空 / 工具窗口类程序匹配不到，仍会再启动一次）；进程名匹配是字符串比较，两个不同程序用同名 exe 会误命中；`.bat / .cmd / URL` 目标不参与「已运行」判断；同一个程序有多个窗口时只切 Z 序里最前的未最小化窗口（不会按文档或标题挑）；切前台依赖系统前台锁，被拒时报「切到「…」失败：…」而不是强行抢焦点；浏览器 mock 只用 `launch_count > 0` 模拟 `switched`，不探测真实窗口；`.lnk` 的「已运行」判断读的是目标 exe（参数里的不同启动模式不区分）。

---

## v0.59 速达手动添加 / 拖拽导入 / 移除 · 速达页新增「＋ 添加应用」登记绿色软件（填绝对路径、名字可留空取文件名），把程序文件直接拖到这一页即导入并逐条报告没加上的原因；手动条目可两段式确认移除，只删登记不删磁盘文件

v0.58 及之前，速达只认「扫描开始菜单」找到的 `.lnk` 与内置系统工具——绿色软件、便携版、没进开始菜单的程序没有入口（`AppsView.vue` 头部注释写着拖拽导入留到 P1），而 PRODUCT 的速达条目也一直挂着「拖拽导入」未完成。这一版把它补上：手动添加、拖拽导入、移除手动条目三件事一起接进真身，后端只多三个命令、不引新插件、不改表结构。

**三条决定**

1. **只登记，不复制文件、不改开始菜单。** `apps::add_manual(db, name, target)` 只往 `apps` 表插一行 `kind = 'manual'`、`category = NULL`、`launch_count = 0`；路径先 `trim`、剥掉包裹的引号、正斜杠统一成反斜杠，然后必须是绝对路径、扩展名只收 `.exe / .lnk / .bat / .cmd` 且磁盘上确实是个文件；名字可不填，默认取文件名去扩展名，最长 40 字、不能含控制字符。按 `target`（不区分大小写）判重：已在速达里就报「已经在速达里了：「原名」」。移除只删这行登记与它对应的图标缓存（`icons::cached_path`），磁盘上的程序文件不动。
2. **扫描出来的条目不从这里删；只有手动条目的卡片带「×」。** `apps::remove_manual` 只接受 `kind = 'manual'`，否则报「「名字」是扫描出来的，不是手动添加的——不能从这里移除」；UI 上移除按钮做成两段式（第一下变「确认？」并高亮，5 秒内再点一下才真删；点别的条目会切换确认对象；超时自动退回），与清空记忆 / 恢复备份 / 删除文件夹的确认交互一致。
3. **拖拽沿用 Tauri 内置的 `onDragDropEvent`，不引文件对话框插件；只响应落在速达页矩形内的 drop。** `AppsView.vue` 挂载时 `import('@tauri-apps/api/webview')` 取 `getCurrentWebview().onDragDropEvent`，用事件里的物理像素位置（`position × devicePixelRatio`）与 `.apps` 的矩形比较：拖进页面显示虚线提示罩「松手：把拖进来的程序加进速达」，拖到别处收起；松手时把 `paths` 交给 `app_import_paths`。后端逐个走 `add_manual`，单个失败不影响其它，返回 `{ added, skipped }`：toast 汇总「已添加 N 个应用[ · 跳过 M 个]」或「没加上：第一条原因（还有 K 个）」，并在顶部列出最多 6 条没加上的文件名与原因（8 秒后自动收起）；空列表什么也不做。视图卸载时解除监听。

**实现与验证**

 - 后端 helm/app/src-tauri/src/apps.rs：新增 `MAX_APP_NAME = 40`、`clean_app_name`、`tidy_target`、`pub fn add_manual(db, name: Option<&str>, target: &str) -> Result<App, String>`、`pub fn remove_manual(db, id: i64) -> Result<App, String>`、`AddSkip { path, reason }`、`ImportOutcome { added, skipped }`、`pub fn import_paths(db, paths: &[String]) -> Result<ImportOutcome, String>`。错误串示例：「还没有填程序路径」「要给完整路径，比如 C:\Tools\app.exe（现在是「…」）」「只收 .exe / .lnk / .bat / .cmd 这类程序文件（现在是「…」）」「找不到这个文件：…」「这不是一个文件：…」「应用名字最多 40 个字」「已经在速达里了：「…」」「没有 id=… 的应用」「「…」是扫描出来的，不是手动添加的——不能从这里移除」「没有收到文件」。
 - commands.rs / lib.rs：新增 `app_add(name: Option<String>, target: String)`、`app_remove(id: i64)`、`app_import_paths(paths: Vec<String>)` 三个命令；命令总数 153 → 156。
 - 单测：apps 模块 5 个全过（新增 `add_manual_validates_dedupes_and_remove_only_touches_manual_rows`、`import_paths_adds_programs_and_reports_the_rest`）；cargo test --lib 全量 **271 passed, 0 failed**。
 - 前端 src/lib/ipc.ts：新增 `AppAddSkip / AppImportOutcome`，mock 补 `app_add / app_remove / app_import_paths`（与 Rust 同口径）；版本号六处升 0.59.0。
 - 前端 src/views/AppsView.vue：顶部加「＋ 添加应用」按钮与内联 `.addbox` 面板（程序路径自动聚焦、显示名字可不填、添加/回车提交、Esc 或「收起」关闭并清空）、`.skips` 跳过清单、手动卡片右上角的 `.appx` 两段式移除钮、`.dropveil` 拖拽提示罩；`errText` 去掉 Tauri 错误的 `Error: ` 前缀。**验收中修掉的两处问题**：① `press()` 原来在带图标的卡片副本上 `launch_count += 1`，源数组没变导致启动后常用区不立刻重排——改为写回 `all` 里那条源数据；② 启动失败时的 toast 带着 `Error: ` 前缀（直接 `say(String(e))`），改为所有错误提示统一走 `errText`。
 - 真机 CDP 验收（真实 Rust 后端 + SQLite，最终 exe，干净库还原后启动）：**107 项全过**——
   - v1 85/85：起点 74 个应用；点「＋ 添加应用」出现面板、程序路径自动聚焦、按钮变「收起」、提示两行；真实键入 notepad 路径回车 → toast「已添加「notepad」」、面板关闭、75、卡片「还没打开过」并异步拿到图标；带中文名字经按钮添加 charmap → 76；空路径 / 相对路径 / 非程序扩展名 / 不存在的文件 / 大小写不同的重复 / 带引号+正斜杠+大小写归一的重复 / 名字超 40 字各报对应错误且不落库、输入内容保留；名字留空回车提交 osk 成功；Esc 与「收起」都能关面板且重开字段复位；悬停手动卡片 × 由透明变可见（扫描条目没有 ×）；第一下变「确认？」，点其它条目切换确认态，5 秒自动退回且不写库；再点确认 → toast「已移除「notepad」· 程序文件还在磁盘上」、76、DB 行与图标缓存文件删除、磁盘程序仍在、其它手动条目不受影响；点 osk 启动 → toast「已打开 osk」、DB launch_count=1、卡片立刻进「常用」区并显示「1 次」；搜索只命中手动条目、Esc 清空回全量；注入 Tauri 事件拖入 → 提示罩出现、改位置 / 移出页面 / leave 均正确收起、空列表无动作、拖入 3 个 exe → toast「已添加 3 个应用」并落库带手动标记；混合 5 个文件 → toast「已添加 2 个应用 · 跳过 3 个」、跳过清单逐条列出文件名与原因、8 秒后收起；全部失败 → toast 只报第一条原因与「（还有 1 个）」；页面外松手不导入；同一文件拖两份 → 加上 1 跳过 1；最后扫描开始菜单：toast「扫描完成：找到 N 个，新增 M 个」的 M 与库增量一致、8 条手动都在；切走视图再回来手动条目与计数不变、无残留确认态。
   - v2 22/22（杀进程冷启动，不还原库）：8 条手动条目与启动次数跨进程保留、osk 仍在常用区；用真实 cmd.exe 副本登记「临时命令」→ 点卡片启动成功、launch_count +1、立刻进常用区显示「1 次」；删掉磁盘文件后再点 → toast「找不到「临时命令」的启动路径」、次数不变；两下确认移除该条；离开速达后向窗口发拖放事件不再导入（监听已随视图卸载），总览启动卡不受影响；再回速达监听重新挂上。
 - 产物：helm/Helm.exe 12,853,248 字节，sha256 faa7531a9747a381435762a959a61b43c0a0c5d29641fec7e03462c286a2e0b9；helm/Helm_0.59.0_arm64-setup.exe 3,768,465 字节，sha256 f5e796e9ea29eaa946cfcd0f34fae2798e21f4e5333f2cce79e143511fcff53b。
 - 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8，无 -wal / -shm）；删除验收期间新生成的应用图标缓存；删除全部 `_v059_*` 临时脚本与 %TEMP% 下的截图 / 日志 / 备份。
 - 已知限制：只收 `.exe / .lnk / .bat / .cmd` 的绝对路径且文件必须已存在（不解析 .lnk 目标、不校验能否启动，路径失效时点开才报「找不到…的启动路径」）；手动条目不能就地改名或换路径，只能移除后重加；拖拽一次最多显示 6 条跳过原因（toast 报首条与总数）；拖拽依赖 Tauri 窗口级事件，浏览器预览（mock）没有拖拽；扫描出来的条目仍不能从这里删除或隐藏；图标缓存不随导出 JSON 带走，搬机器后首次取图标会重新生成。

---
## v0.58 从 JSON 导入 · 设置 → 数据新增「从 JSON 导入」：把导出的 helm-export 文件读回来，一次替换速记、待办、日历、记忆、文件夹、标签、速达与设置；导入前自动拍一份安全快照

v0.56 起「全部数据」能导出一份完整可读的 JSON，但只导出、不回写：想搬机器或回退只能靠整目录 zip 备份。这一版补上回写：读一份 `format: "helm-export"` 的导出文件，校验通过后在事务里替换本机的业务数据；v0.56 导出里补上的重复待办锚点（`repeat_due_origin` / `done_spawned_todo_id`）也随之接回，父条与「下一次」的链接、月度锚日都能继续用。

**三条决定**

1. **导入是整份替换，不是合并。** 事务里清空并写回 notes / todos / events / memory / folders / tags / note_tags / apps / settings 九张表（含 layout、偏好、模型配置、快捷键等设置），保留原 id、置顶、创建 / 更新时间、重复规则与锚点、记忆的层 / 置信 / 固定 / hits；不碰没导出的表（剪贴板 clips、任务历史 agent_tasks、通知、回收站、变更日志等）。写回前先逐项校验：格式头 format 必须是 `helm-export`、format_version 只认 1，九个数组与 settings 对象必须齐全，id 不重复，文件夹父级与速记所属文件夹必须在文件里，速记引用的标签必须在文件里，重复规则走 `repeat::normalize_repeat`，记忆层级只认 core / archival / cand，settings 的值必须都是文字——任何一处不合法直接报错，库、设置和备份都不动。旧版导出缺的字段做了容错：速记没有 folder / tags 字段按未归档、无标签处理；待办缺锚点字段按 null 处理；`exported_at` / `version` 缺省时回执显示当前时间 / 「未知」；settings 里没有 layout 而顶层 layout 非 null 时补回 settings.layout。
2. **导入前自动拍一份安全快照。** 校验通过后先调 `backup::create_safety` 写一份 `backups/helm-safety-<stamp>.zip`（kind=safety），再动库；备份列表里统一标为「自动安全备份」，恢复方式与其它备份相同（两下确认）。导入前本机上一次导出的回执 `settings.export.last` 单独保留、不随文件覆盖，所以导入后页面的「上一次导出」仍指向本机最近一次导出。空导出（数组全空、settings 为空对象）也合法：会把业务表清空、layout 为 null——验收里用一份完整导出再导一次即可全部恢复。
3. **选文件不引入新插件：隐藏的 `<input type="file" accept=".json,application/json">` 读成文字传给后端。** 按钮做成两段：第一下变「确认导入…」并出现警示说明（6 秒自动退回），第二下才打开文件选择；前端 `File.text()` 读内容，超过 32MB 直接拒绝，invoke `settings_import { json_text, path: 文件名 }`。后端同时收 `json_text`（优先）与 `path`（只作回执里的显示名，不读盘）。成功后显示结果行（文件名、时间、各表条数、导入前自动备份的文件名），toast「已导入：… · 导入前已自动备份」，并刷新占用格与备份列表。

**实现与验证**

- 后端 helm/app/src-tauri/src/settings.rs：新增 ImportCounts、ImportResult { path, at, source_version, exported_at, safety: BackupItem, counts } 与 `pub fn import(db, path: Option<&str>, json_text: Option<&str>)`。错误串示例：「没给要导入的文件路径或 JSON 内容」「读不了导出文件：…」「导出文件不是 UTF-8 文字」「不是合法的 JSON：…」「导出文件的最外层不是一个对象」「这不是 Helm 导出的文件（缺少 format）」「这不是 Helm 导出的文件（format 是「…」）」「不支持的导出格式版本 …——这一版只认 1」「导出文件缺少 notes 数组（不是完整导出？）」「导出文件里标签「…」重名」「速记「…」贴了导出文件里没有的标签「…」」「文件夹「…」的父文件夹 id=… 不在导出文件里」「记忆「…」的层级「…」不认识（只认 core / archival / cand）」「导入前自动备份失败：…」等。`export()` 的待办 SELECT 补上 `repeat_due_origin`、`done_spawned_todo_id`（v0.56 的导出同步补齐这两个字段，旧测试仍全过）。
- backup.rs：新增 `pub fn create_safety(db: &Db) -> Result<BackupItem, String>`（与恢复前自动备份同一套 `create_zip(db, "safety")`）。
- commands.rs / lib.rs：新增 `#[tauri::command(rename_all = "snake_case")] pub fn settings_import(app, state, path: Option<String>, json_text: Option<String>) -> Result<ImportResult, String>`，成功后 `agent::ping(&app, 0)` 让侧栏角标与记忆面板刷新；命令总数 152 → 153。
- 前端 src/lib/ipc.ts：新增 ImportCounts / ImportResult 类型与 settings_import mock（校验 format / format_version / 数组 / settings 后返回带回执与 safety 的结果）；版本号六处升 0.58.0。
- 前端 src/views/SettingsView.vue：importAsk / importBusy / importResult / importFileEl / importAskTimer；askImport（两段式、6 秒退回、第二下触发 file input）、onImportFile（读文字、32MB 上限、调用并提示、刷新占用与备份）、importBrief（只列非零项）；模板在「上一次导出」下方加「从 JSON 导入」行、警示说明与结果行 `.imp-last`；备份列表的 safety 标签改为「自动安全备份」；onUnmounted 清定时器。
- 单测：cargo test --lib 全量 **269 passed, 0 failed**（settings 模块 7 个：原有 4 个导出 / 统计测试 + 新增 3 个导入测试——`import_replaces_exported_tables_roundtrips_repeat_links_and_keeps_others`（导出→另一库导入→再导出一致；置顶、标签名色、文件夹树、特殊字符往返、记忆层与置信、父条完成生成 / 撤销撤回重复链、保留本机 clips 与 export.last）、`import_accepts_json_text_legacy_exports_and_empty_files`（带 BOM 的旧格式文字、无 tags / folder 字段、带锚点与无锚点两种旧待办、顶层 layout 补回、空导出）、`import_rejects_bad_files_without_touching_data_or_making_snapshots`（约 20 种坏输入都报错且数据、设置、备份数不变））。
- 真机 CDP 验收（真实 Rust 后端 + SQLite，干净库还原后启动最终 exe）合计 **114 项全过**：
  - v1 60/60：导入区说明与按钮文案、第一下只进确认态不弹文件选择、6 秒自动退回、坏文件（非 JSON / 缺 format / 格式版本不对 / 缺数组）toast 以「导入失败：」开头且数据与备份不变；用界面导出一份 → 改脏（改速记、删待办、新建杂物）→ 界面选这份文件导入：toast「已导入：… · 导入前已自动备份」，结果行显示文件名与各表条数、占用格恢复、备份列表多出一条「自动安全备份」、速记 / 待办 / 布局 / 记忆回到导出时；旧版文字（经 mock 文本或旧格式文件）可导；空导出清空业务表、再导回完整文件全恢复。
  - v2 42/42：在 v1 脏库上继续——建每周 / 每月待办并勾出子条（每周复盘 12/21 → 子 12/28；月度盘点 2027-01-31 → 子 2027-02-28 → 孙 2027-03-31，小月后回到 31 日），界面导出带两个锚点字段；再改脏（撤销父条撤回子条、加杂物、取消孙条完成）后导回：待办 15 条、父子链接按文件恢复，撤销 / 再完成仍按原锚点生成正确的新下一次；旧格式（去掉两个锚点、去掉速记 folder / tags、version 0.55.0）导入成功，无锚点的旧子条完成后只标完成、不生成下一次，规则保留；导回新格式后该子条完成生成 2027-01-04 10:00（每周，锚接回 12/21）；空导出后业务表全 0、占用格归零、回执保留，再导完整文件全部回来。
  - v3 12/12（杀进程冷启动，不还原库）：导出 3 份与安全快照 8 份都在盘上；重开设置恢复「上一次导出」回执行，备份列表列出 8 条自动安全备份，重复待办规则跨进程保留；用最旧的一份自动安全备份（第一次导入前拍下的）经界面两下恢复 → 自动重启后库回到导入前状态，导入时新建的待办消失，`last_restore.ok=true`，备份共 9 条（恢复又留了一份安全快照）。
- 产物：helm/Helm.exe 12,835,328 字节，sha256 adc3d13d948e5a6549c50566c0bb8ecdbe38d754c37ab1e6bfbe71f52342bb22；helm/Helm_0.58.0_arm64-setup.exe 3,760,766 字节，sha256 232529adae59203cf77a6efdc1965df4240db4593a1600801b141fbc3a37eb20。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8，无 -wal / -shm）；删除验收产生的 exports、backups 与恢复留下的 Helm.before-restore-* 目录；删除全部 _v058_* 验收脚本与 %TEMP% 下的截图 / 日志 / 备份。
- 已知限制：导入是整份替换，没有合并或选择性导入；不含剪贴板、图标、贴图、任务历史、通知、回收站、技能、日志与 API Key（凭据管理器）；导入保留文件里的 id 与时间戳，之后新建记录沿用本机自增序列继续编号（可能大于导入记录的最大 id，也可能复用被清空后留下的空号）；旧版导出缺的重复锚点无法恢复——规则保留但没有 origin 时不自动生成下一次，需要重新设一次规则或截止日期；导入后只有设置页的占用格与备份列表即时刷新，速记 / 待办 / 总览布局等其它视图在切回或重启后按导入后的数据加载；不校验速达 `icon_path` 等外部路径在本机是否存在，也不回滚已写入的导入（要回退用导入前自动生成的安全快照）；结果行只在本次会话显示，重开设置不恢复；文件选择依赖 WebView 的 file input，仅桌面真身可用。

---

## v0.57 速记分页 · 列表筛选与计数移到后端：每页 50 条、「加载更多」续接，全部速记 / 未归档计数与搜索命中数以后端为准，超过 200 条也能翻到底

此前真身的速记列表一次只取前 200 条（notes_list { limit: 200 }），范围 / 标签 / 搜索都在前端对这批数据本地过滤；未归档计数与命中数也只是这批数据的局部数，超过 200 条就看不到、数不准。这一版把筛选、分页和计数交给 SQLite：新增 notes_page（folder_id / unfiled / tag_id / q / limit / offset，返回 items / total / offset / limit）与 notes_counts（all / unfiled）。

**三条决定**

1. **筛选、排序、分页都在后端一次做完，前端不再拉全量。** `notes::page` 先按筛选条件 COUNT 出 total，再取当页：固定未删、按 pinned DESC、updated_at DESC、id ASC 排序；folder_id 只看直接挂在该文件夹的速记（不含子树），unfiled 优先于 folder_id；tag_id 走 EXISTS 子查询；q 按空白拆词 AND，每词对 lower(title) / lower(content) 做 LIKE 子串匹配（% _ \ 字面转义，与 v0.49 的搜索口径一致）。limit 默认 50、夹在 1–500，offset 负数按 0；每页返回的速记照旧经 attach_tags 补齐标签。
2. **「全部速记 / 未归档」计数与命中数以后端为准，不受当前筛选与已加载条数影响。** 左栏两个数字走 notes_counts（一次 COUNT + 条件 SUM）；中栏「命中 N 条」显示 notes_page 返回的 total；列表是 pageNotes，hasMore = 已加载 < total，底部「加载更多」按钮显示「已加载 X / 共 N 条 · 加载更多」。每次换文件夹 / 标签 / 范围、改搜索词、刷新都从第一页重取；保存、软删、整理后 refreshList 重取前 max(50, 已加载条数) 条，保持用户翻到的位置。
3. **搜索也用同一个口子，并加请求序号防乱序。** 原先 notes_search 走独立命中数组，命中数与分页不衔接；现在查询防抖 180ms 后把 rawSearch 交给 notes_page 的 q，和范围、标签叠加。listSeq 单调递增，过期的响应直接丢弃（连点范围、加载更多途中切标签都不会拼错）；loadMore 按 id 去重续接。全局命令面板 Ctrl+K 仍走 v0.41 的 search_all，定位到某条速记时 locateNote 逐页（每页 500）找到它并重取到该条所在页，清掉范围 / 标签 / 搜索后选中。

**实现与验证**

- 后端 helm/app/src-tauri/src/notes.rs：新增 NoteFilter / NotePage { items, total, offset, limit } / NoteCounts { all, unfiled }、filter_sql、pub fn page(db, &filter, limit, offset) 与 pub fn counts(db)；错误串前缀「读取速记列表失败：」「读取速记计数失败：」。单测 page_filters_pages_and_counts_accurately 覆盖 7 条未删 + 1 条软删、置顶、文件夹 / 子文件夹、未归档、标签、搜索、组合筛选、未知 id、limit 0、负 offset、空库；cargo test --lib 全量通过（notes 模块 10 个单测）。
- commands.rs / lib.rs：新增 #[tauri::command(rename_all = "snake_case")] notes_page（q trim 空串变 None，limit 默认 50、夹 1–500，offset 默认 0、负数按 0）与 notes_counts，命令总数 150 → 152；旧的 notes_list / notes_search 保留（Agent 与兼容仍在用）。
- 前端 src/lib/ipc.ts：新增 NoteFilter / NotePage / NoteCounts 类型与 notes_page / notes_counts 内存 mock（同口径）。版本号六处升 0.57.0。
- 前端 src/views/NotesView.vue：PAGE_SIZE = 50；pageNotes / noteTotal / counts / moreBusy / listSeq / fetched；pageArgs、fetchNotePages、reloadList、loadMore、load、refreshList；pickScope / pickFolder / toggleTag / 新建文件夹后都 reloadList；搜索 watch 改为防抖后 reloadList；locateNote + revealPending 改造；回收站返回时重取第一页。模板：左栏计数改 counts.all / counts.unfiled，命中数改 noteTotal，「加载更多」按钮 .more-btn。
- 验证：vue-tsc --noEmit EXIT 0；cargo test --lib 全部通过；tauri build（含 NSIS）exit 0。真机 CDP 验收（真实 Rust 后端 + SQLite、干净库还原后启动最终 exe；用命令造 128 条批量速记组成 140 条未删 / 85 条未归档的夹具）合计 95 项全过：
  - v1 72/72：左栏 140 / 85 来自 notes_counts；首屏 50 条与后端前 50 同序、置顶在最前；按钮「已加载 50 / 共 140 条 · 加载更多」点两次到 140 条同序无重复后消失；未归档 50/85 一次补齐 85；文件夹 工作 40、工作 › 周报 15、个人空态；标签 紧急 40、未归档∩紧急 13、工作∩紧急 20、工作∩归档 0（空态仍保留筛选芯片）；搜索「站会」65 条、多词 AND 更少、「100%」「_下划线_」按字面命中 1、范围 / 标签与搜索叠加、无命中显示「没有匹配的笔记。」与「命中 0 条」、清空回 140；已加载 100 条后编辑保存仍保持 100 条且该条重排到索引 1；新建保存后 141 / 86、新条排到索引 1、重复点保存不重复建；软删后计数与列表同步刷新、已加载条数保持；直连边界（limit 非数字报错、-5 夹成 1、99999 夹成 500、offset 100 给 40 条、未知标签 0 条、unfiled 优先、纯空白 q 返回全部、结果带标签）；竞态（连点 未归档 → 周报 → 工作 最终以工作为准；加载更多在途切标签不拼接）；从回收站回来重取第一页。
  - v2 17/17：在「未归档 ∩ 标签归档 ∩ 搜索站会」只剩 1 条的状态下按 Ctrl+K，键入标题搜出速记行并真实点击；面板关闭后编辑器载入该条，范围 / 标签 / 搜索被清空、crumb 回「全部速记」，列表自动取到包含目标的 138 条同序、按钮显示「已加载 138 / 共 140 条 · 加载更多」、目标行高亮；再加载到 140；重进视图回到 50 条；第二次跳进文件夹内排第 90 的速记时加载 90 条并回显文件夹下拉；旧 notes_list 仍兼容。
  - v3 6/6（杀进程冷启动、不还原库）：计数 140 / 86 保持、重开只取 50 条同序、后端 total 140、再加载到底 140、未归档 50 / 86、工作 › 周报只列直接挂着的 14 条。
- 产物：helm/Helm.exe 12,788,736 字节，sha256 a6e627e4a698113caa6615a896ca3b98bfca0eff02cf7ca251dd467b35d740ed；helm/Helm_0.57.0_arm64-setup.exe 3,748,091 字节，sha256 ddb848827e60be669754a16a8edb20ba4d556715de545af733157b470ef4e74c。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8，无 -wal / -shm）；删除全部 _v057_* 验收脚本、夹具与 %TEMP% 下的截图 / 日志 / 备份。
- 已知限制：每页 50 条、后端单次上限 500，一次「加载更多」只取下一批 50 条；「已加载」进度以 refreshList 重取的前 N 条为准，若期间有别处删掉条目，已加载数可能停在旧值直到再次刷新；左栏文件夹行上的数字仍只算直接挂着的未删速记，不含子树；列表没有虚拟滚动，翻到上千条时 DOM 行数随之增长；全局搜索（Ctrl+K）仍是独立的六来源检索，命中速记后再由 locateNote 逐页定位（每页 500，条目极多时会多几次往返）；搜索不做高亮；回收站列表仍取前 200 条。

---

## v0.56 全部数据导出 · 设置 → 数据页的「全部数据」导出升级为完整可读 JSON：速记（带文件夹路径与标签）、待办、日历、记忆、文件夹、标签、速达、布局、设置一次带走；每次另起一份不覆盖旧的，页内显示回执并在重开设置后恢复

原型设置页的数据页签一直写着导出「笔记 / 待办 / 记忆 / 布局，JSON」，真身的「全部数据」此前只导出了未删速记（不带文件夹与标签）、待办、速达三样，而且导出后只显示一个路径、重开设置就忘。这一版把导出补成一份完整、可读、可留档的 JSON：`format: "helm-export"`、`format_version: 1`，带版本号、导出时间、各表条数与回执；文件落在数据目录的 `exports/helm-<毫秒时间戳>.json`，每次新起一份、不覆盖旧的。

**三条决定**

1. **导出是一份完整快照，不是为导入准备的中间格式。** 顶层键（`serde_json` 美化输出，键按字典序）：`format` / `format_version` / `version` / `exported_at` + `notes`（未删速记，每条带 `folder` 完整路径如「工作 › 项目A › 周报」或 `null`、`tags` 按名字排序的 `{name, color}` 数组）、`todos`（全量，含 `repeat_rule` 等所有列）、`events`（全量日程）、`memory`（全量，含 `layer` / `conf` / `pinned` / `hits`）、`folders`、`tags`、`apps`、`layout`（解析成对象，坏 JSON 退回原字符串）、`settings`（原始键值对象，`layout` 仍是原字符串）。**不包含**：剪贴板、图标缓存、任务历史、回收站与 API Key（凭据在 Windows 凭据管理器里）；这些要完整带走仍用整目录备份。
2. **每次导出另起一份、绝不覆盖，并把回执存进 `settings.export.last`。** 文件名取 `helm-<at>.json`，同一毫秒内连点或存在同名文件时 `at += 1` 直到不重名（同一把库锁内，所以 `at` 严格递增）。文件先写完，再把回执 `ExportInfo { path, at, bytes, counts }` 的 JSON 写进 `settings.export.last`；因此导出文件里的 `settings` 快照不包含回执本身。`settings_export` 命令直接返回 `ExportInfo`（不再是路径字符串），新增 `settings_export_last` 读取回执：没有键、解析失败、或文件已不在磁盘上，都返回 `null`（不自动清库里的键）。
3. **导出后在页内展示回执，重开设置也能恢复。** `SettingsView.vue` 的导出区文案改为「把速记（含文件夹与标签）、待办、日历、记忆、速达、布局和设置写成一份可读 JSON……每次另起一份、不覆盖旧的」。点「导出」后 toast 只列非零条数（「已导出 笔记 12 · 待办 11 · 日程 9 · 记忆 12 · 速达 74 · 见下方路径」），下方多出「上一次导出」一行：路径、`M月D日 HH:MM · 大小 · 非零条数`、以及「打开所在文件夹」按钮；打开设置时调 `settings_export_last` 恢复这一行，坏回执静默不显示。大小按当前磁盘文件重新量。

**实现与验证**

- 后端 `helm/app/src-tauri/src/settings.rs`：新增常量 `EXPORT_LAST_KEY = "export.last"`、`EXPORT_FORMAT = "helm-export"`、`EXPORT_FORMAT_VERSION = 1`，类型 `ExportCounts { notes, todos, events, memory, folders, tags, apps, settings }` 与 `ExportInfo { path, at, bytes, counts }`；`export(db) -> Result<ExportInfo, String>` 用 `sql_to_json` / `read_rows` / `folder_paths` 逐表读（`notes` 按 `updated_at DESC, id DESC`，`todos` / `tags` 按 `id`，`events` 按 `start_at, id`，`memory` 按 `layer, key`，`apps` 按 `launch_count DESC, id`，`settings` 按 `key`），`serde_json::to_string_pretty` + 结尾换行写盘；新增 `pub fn last_export(db) -> Result<Option<ExportInfo>, String>`。删掉旧的手拼 JSON 的 `json_value` 与 `export_writes_valid_ish_json`，新增三个单测：`export_writes_full_readable_json`（文件夹路径、标签、软删不进、特殊字符往返、`layout` 成对象、`settings` 快照、counts 与回执一致）、`export_keeps_each_copy_and_last_export_forgets_missing_files`（二次导出不同名、首份仍在、删文件后 `None`、坏回执 `None`）、`export_empty_db_is_still_valid_and_folder_paths_survive_odd_shapes`。`cargo test --lib` **265 passed / 0 failed**。
- `helm/app/src-tauri/src/commands.rs`：`settings_export` 返回 `Result<crate::settings::ExportInfo, String>`；新增 `#[tauri::command] pub fn settings_export_last(state) -> Result<Option<crate::settings::ExportInfo>, String>`，`lib.rs` 的 `generate_handler!` 在 `settings_export` 后注册（命令 149 → 150）。
- 前端 `src/lib/ipc.ts`：新增 `export interface ExportCounts / ExportInfo`；mock 的 `settings_export` 返回 `ExportInfo` 并写 `mem.settings['export.last']`，`settings_export_last` 解析回执或 `null`。版本号六处升 `0.56.0`。
- 前端 `src/components/SettingsView.vue`：`exported` 换成 `exportInfo = ref<ExportInfo | null>(null)`；新增 `exportBrief(info)`（只列非零项，空则「里面还没有数据」）、`exportWhen(ms)`（今年 `M月D日 HH:MM`，跨年带年份）、`loadLastExport()`；`doExport()` 拿到回执后 toast「已导出 … · 见下方路径」并 `loadStats()`；`onMounted` 里 `void loadLastExport()`。模板导出区改为新说明 + 「全部数据」行（按钮「导出 / 导出中…」）+ 条件显示的「上一次导出」行（`.exp-last`）；样式补 `.exp-last .rl span.exp-meta`。`vue-tsc --noEmit` EXIT=0。
- 验证：`cargo test --lib` 265 passed；`tauri build`（含 NSIS）exit 0；真机 CDP 验收（真实 Rust 后端 + SQLite、干净库副本 `%TEMP%\helm_v056_backup.db`、真实鼠标点击）合计 **82 项全过**：
  - **v1 46/46（设置页导出主链 + 直连命令）**：干净库无 `exports` 目录、无回执键；导出区有「全部数据」行与新说明；点「导出」生成唯一 `helm-<at>.json`，`JSON.parse` 通过；toast「已导出 笔记 12 · 待办 11 · 日程 9 · 记忆 12 · 速达 74 · 见下方路径」；「上一次导出」行显示路径、「12月19日 HH:MM · 大小 · 非零条数」，大小与磁盘一致；`settings_export_last` 的回执 path / at / bytes / counts 与磁盘文件一致；`settings.export.last` 等于回执；格式头 `format: "helm-export"`、`format_version: 1`、`version: "0.56.0"`、`exported_at == at`；`notes` 12 条（不含软删的 id3）、`todos` 11、`events` 9、`memory` 12（含 `deep_hours` 与归档层）、`apps` 74 条按 `launch_count` 降序、9 张卡片的 `layout.cards` 为对象数组、`settings` 26 键且 layout 仍是原字符串、不含 `api_key`、文件为缩进格式且 `apps` 是第一个键；导出不写其他表；Esc 关掉重开设置自动恢复回执且无残留 toast；第二次导出两份都在且第一份内容不变；连续直连导出 4 次得 4 个不同文件、`at` 严格递增、`export.last` 是最后一次；`settings_reveal` 给不存在路径报「路径不存在」；删掉最新文件后重开设置不再显示「上一次导出」、`settings_export_last` 返回 `null`、库里原始回执仍在、其它文件不受影响。
  - **v2 22/22（带结构导出：文件夹 / 标签 / 重复待办 / 特殊字符）**：经真实命令建出「工作 › 项目A › 周报」并给 id1 贴上「会议」（cyan）/「开发」（violet）；新建一条含引号、反斜杠、换行、制表符与 emoji 的速记，导出再读回内容完全一致；id1 的 `folder` 为「工作 › 项目A › 周报」、`tags` 为 `[{color: "cyan", name: "会议"}, {color: "violet", name: "开发"}]`；id4 待办设为每周重复且备注含换行，导出字段正确；`folders` 3、`tags` 2、`notes` 13，counts 与数组长度一致；界面导出 toast「已导出 笔记 13 · 待办 11 · 日程 9 · 记忆 12 · 文件夹 3 · 标签 2 · 速达 74 · 见下方路径」，回执行摘要含「文件夹 3 · 标签 2」；`settings_reveal` 成功。
  - **v3 14/14（杀进程冷启动、不还原库）**：`exports` 里的文件都在、重开设置恢复同一路径的回执、大小按当前文件重新量、`settings_export_last` 跨进程返回同一条；把 `settings.export.last` 改成坏 JSON 后重开设置只显示「全部数据」一行、不报错、`settings_export_last` 为 `null`、文件不受影响；再导出一次回执恢复、新旧文件都在、`exported_at == at`、内容完整。
- 产物：`helm/Helm.exe` 12,769,792 字节，sha256 `35869fbac3a1debbc8382253dca939cd15406147f30824c8d2539dbdf2d0a802`；`helm/Helm_0.56.0_arm64-setup.exe` 3,742,770 字节，sha256 `c46ed38f1c66ae167882809b1dd527c587b7fe3be9f8bbbab3e58f43418632ad`。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，`user_version` 18、memory 12 条、notes 13（1 软删）、todos 11、events 9、clips 54、apps 74，无 `-wal` / `-shm`）；删除验收中生成的 `%APPDATA%\Helm\exports`；删除全部 `_v056_*` 临时脚本与 `%TEMP%` 下 `helm_*056*`（备份、截图、构建 / 测试 / 运行日志、版本号与探针脚本）。
- 已知限制：**只导出、不回写导入**（要从备份搬回整机用 v0.47 的整目录备份与恢复）；不含剪贴板、图标缓存、任务历史、回收站与 API Key；回执只保留最近一次，历史导出文件不自动清理；同毫秒连点靠递增文件名避让，极端情况下 `at` 会比实际时间略大几毫秒；导出是同步命令，数据量大（如上千条速记）时界面会短暂等待；清空记忆后导出文件里的旧记忆不受影响（导出是当时的快照）。

---

## v0.55 清空记忆 · 只删记忆：设置 → 数据页新增「清空记忆」——核心 / 归档 / 候选三层与固定键（`deep_hours` / `project` / `proactive_limit`）一次清空，速记、待办、日历、速达、剪贴板、任务历史与设置都不动；两下确认、5 秒不点自动退回、不可撤销

记忆面板从 v0.2x 起能看 / 记 / 删单条，但清空要逐条点；原型设置页数据页签早就写了「清空记忆 — 只删记忆，不动笔记与待办」。这一版在真身接上：设置 → 数据 → 占用五格（笔记 / 待办 / 速达 / 剪贴板 / 记忆）下方多出「清空记忆 · 只删记忆」区块，显示现在有多少条（「还没清空过」或「现在已经是空的」），点「清空」先变成「确认清空？」并给出警示，再点一次才真正清掉；清空后记忆面板（核心 / 归档 / 候选 / 历史）与侧栏候选角标即时刷新。

**三条决定**

1. **清空就是 `DELETE FROM memory`，一个事务、不做软删、不进回收站。** `memory::clear(db) -> Result<i64, String>` 在一个事务里先 `SELECT COUNT(*) FROM memory` 再 `DELETE FROM memory`，返回删掉的条数（错误串前缀「清空记忆失败：」）；核心、归档、候选三层与固定键（`deep_hours` / `project` / `proactive_limit`）一起清掉。**只碰 `memory` 表**：notes / todos / events / clips / apps / settings / agent_tasks / FTS 都不动，任务历史（`agent_tasks`）保留。
2. **两段式确认 + 5 秒自动退回，不用模态对话框。** 第一次点「清空」只把按钮文字换成「确认清空？」并加 `solid` 危险样式，下方出现警示「再点一次就清空；清空后不能撤销，速记和待办不受影响。」，不写库；5 秒内不点第二下自动退回普通态；第二下才真正调用 `memory_clear`。幂等：记忆本来就是空的时按钮禁用（title「没有可清空的记忆」），直连命令返回 0。
3. **清空后发一次 `agent` 事件，让侧栏角标、记忆面板、设置页占用都刷新。** `memory_clear` 命令在 `memory::clear` 之后调 `agent::ping(&app, 0)`；`SettingsView.vue` 在 `onMounted` 里 `offAgent = await onChange("agent", () => void loadStats())`，`onUnmounted` 里注销，所以清空后统计格立即变「0 记忆」、侧栏候选角标消失、记忆面板显示空态。

**实现与验证**

- 后端 `helm/app/src-tauri/src/memory.rs`：新增 `pub fn clear(db: &Db) -> Result<i64, String>`（见决定 1）。单测 `clear_removes_all_memory_layers_and_touches_nothing_else`：造核心 / 归档 / 候选各若干与固定键，另放笔记、速记、待办、日程、剪贴板、应用、设置、任务历史各若干行，`clear` 返回删掉的记忆数、`memory` 表为 0，其余表行数与内容原样；空表再清返回 0。`memory` 模块 8 个单测通过。
- `helm/app/src-tauri/src/settings.rs`：`DataStats` 加 `pub memory: i64`，`stats()` 用 `SELECT COUNT(*) FROM memory` 填；测试 `stats_counts_rows` 补断言（初始 0；写 `deep_hours` + 记两条 → 3；`clear` 返回 3 → memory 0、notes 1、todos 1 不变）。
- `helm/app/src-tauri/src/commands.rs`：新增 `#[tauri::command] pub fn memory_clear(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<i64, String>`（清空 + `agent::ping(&app, 0)` + 返回条数）；`lib.rs` 的 `generate_handler!` 在 `commands::memory_delete` 后注册 `commands::memory_clear`（命令 148 → 149）。`cargo test --lib` **264 passed / 0 failed**。
- 前端 `src/lib/ipc.ts`：mock 新增 `memory_clear: () => { const n = mem.memory.length; mem.memory.splice(0); return n; }`，`settings_stats` mock 加 `memory: mem.memory.length`。版本号六处升 `0.55.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts`）。
- 前端 `src/components/SettingsView.vue`：`Stats` 加 `memory`；新增 `memoryAsk / memoryBusy / memoryAskTimer`、`askClearMemory()`（第一下进入确认态并 5 秒定时退回，第二下清定时并 `doClearMemory()`）与 `doClearMemory()`（`invoke<number>('memory_clear')` → toast「已清空 N 条记忆 · 笔记与待办未动」或「记忆本来就是空的」，再 `loadStats()`；失败 toast「清空记忆失败：…」）；`onMounted` 改为 `async` 并订阅 `agent` 事件刷新统计、`onUnmounted` 注销并清定时器；占用格从 4 列改 5 列（笔记 / 待办 / 速达 / 剪贴板 / 记忆）；数据页签末尾新增「清空记忆 · 只删记忆」区块（标题、说明、状态行、按钮、确认警示）。`vue-tsc --noEmit` EXIT=0。
- 验证：`cargo test --lib` 264 passed；`tauri build`（含 NSIS）exit 0；真机 CDP 验收（真实 Rust 后端 + SQLite、干净库副本 `%TEMP%\helm_v055_backup.db`、真实鼠标 / 键盘 `Input.insertText`）合计 **75 项全过**：
  - **v1 45/45（设置页清空主链 + 直连命令）**：起点 memory 12、侧栏记忆角标 3、占用五格 [12 笔记, 11 待办, 74 速达, 54 剪贴板, 12 记忆]；区块标题「清空记忆 / 只删记忆」、状态行「现在有 12 条 · 还没清空过」、按钮「清空」可用（title「清空之后 Agent 不再记得任何事，不可撤销」）；第一下变「确认清空？」+ `solid`、出现警示、**不写库**、统计格仍 12；5.3 秒后自动退回普通态仍未写库；第二下 toast「已清空 12 条记忆 · 笔记与待办未动」、统计格记忆变 0、按钮禁用（title「没有可清空的记忆」、状态行「现在已经是空的」）、`memory` 0 行、其余表计数全不变、`memory_list []`、`memory_usage [0,0]`、`notes_search` 与 `todo_list` 照常；侧栏记忆角标消失剩 `⌃⇧M`；Esc 关设置后打开记忆面板：副标题「核心 0 / 12 · 归档 0 · 候选 0」、容量「核心 0 / 12 条 · 约 0 / 800 tokens」、常驻「0 / 6」、核心 / 归档 / 候选三个页签的空态文案，历史页签仍 30 行；直连 `memory_save` 记一条 fact → 1 条 core，`memory_put deep_hours` → 2 条、`memory_usage [2,33]`；重开设置·数据回显「2 记忆」「现在有 2 条 · 还没清空过」，再清 toast「已清空 2 条记忆 · 笔记与待办未动」；空表直连 `memory_clear` 返回 0；再 `memory_put project` 一条，确认态下 Esc 关设置不写库，重开回普通态无残留，再清一条 toast「已清空 1 条记忆 · 笔记与待办未动」；收尾全表不变式。
  - **v2a 17/17（清空后从记忆面板空态重新记一条）**：还原备份冷启动 memory 12、`memory_usage [6,164]`；设置 → 数据「12 记忆」→ 两下清空 → 库 0、统计格 0、按钮禁用 → Esc → 打开记忆面板是空态（核心还是空的。它会从对话里慢慢攒，也可以现在「记一条」。）→ 点「记一条」→ 输入框自动聚焦，placeholder「它该记住什么？例如『评审稿先给结论，再给过程』」，类型选项 偏好 / 项目 / 人物 / 事件 / 流程 / 事实，按钮「记下」→ `Input.insertText` 真实键入「清空以后新记的一条：开评审会前先把结论写在第一页」→ 点「记下」→ 面板立即出现一行：meta「你说 · 12.19 · 置信 1.00」，副标题「核心 1 / 12 · 归档 0 · 候选 0」，toast「记住了」，容量「核心 1 / 12 条 · 约 32 / 800 tokens」；库里恰 1 行（value / source=你说 / layer=core / kind=fact / conf=1），旧 12 条（含 `deep_hours` / `project` / `proactive_limit` 固定键）没有回来；`memory_usage [1,32]`、`memory_list` 只一条；Esc 关面板后重开设置·数据：「1 记忆」「现在有 1 条 · 还没清空过」按钮重新可用；收尾 notes / todos / events / clips / apps / agent_tasks / settings 计数未动。
  - **v2b 13/13（杀进程冷启动，不还原库）**：memory 仍 1 行 core / 你说 / conf 1，`memory_list` 1 条、`memory_usage [1,32]`，旧 12 条未复活；侧栏无候选角标（hint `⌃⇧M`）；冷启动后记忆面板仍是「核心 1 / 12 · 归档 0 · 候选 0」1 行、容量「核心 1 / 12 条 · 约 32 / 800 tokens」、归档空、候选空；设置·数据五格 [12 笔记, 11 待办, 74 速达, 54 剪贴板, 1 记忆]、「现在有 1 条 · 还没清空过」按钮可用；再两下清空 toast「已清空 1 条记忆 · 笔记与待办未动」、五格 0 记忆、状态行「现在已经是空的」按钮禁用；`memory` 0 行、`memory_list []`、`memory_usage [0,0]`；侧栏仅 `⌃⇧M`；最终不变式 memory 0、notes 13（12 未删）、todos 11、events 9、clips 54、apps 74、agent_tasks 85（冷启动后基线）、trash 0、settings 26、folders 0、tags 0；直连 `todo_list` 11、`event_list` 9、`notes_list` 12。
- 产物：`helm/Helm.exe` 12,737,024 字节，sha256 `1484dc66e9065a20a15d239511874210fb4a8c8e87a821c285b95456c3a2a3e8`；`helm/Helm_0.55.0_arm64-setup.exe` 3,733,798 字节，sha256 `40092695033ee3964d45910b0c1f032d7afe1ff7898e66faf5dc5bc7d31d3009`。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，`user_version` 18、memory 12 条、notes 13（1 软删）、todos 11、events 9、clips 54、apps 74，无 `-wal` / `-shm`）；删除全部 `_v055_*` 临时脚本与 `%TEMP%` 下 `helm_*055*`（备份、截图、构建 / 测试 / 运行日志、版本号脚本）。
- 已知限制：清空不可撤销、不进回收站、不生成恢复前备份（要留底先在设置 → 数据导出整目录备份）；**只清 `memory` 表**——任务历史（`agent_tasks`）保留，其它模块里的记忆式数据（如 `settings` 里的偏好、速记 / 待办本身）不在清空范围；清空后固定键（`deep_hours` / `project` / `proactive_limit`）也一起没了，直到首次引导或后续写入再重建；设置页的占用格 / 清空状态只在打开或在 `memory_clear` 之后刷新——`memory_save / memory_put / memory_delete` 这些命令目前不发 `agent` 事件，设置页开着时从别处写入，需重开设置或做一次清空才看到最新条数（记忆面板自身正常刷新）；无快捷键，需从设置 → 数据点按钮；确认态 5 秒自动退回，不会记忆上次的确认状态。

---

## v0.54 速记嵌套文件夹 · 文件夹可以互相嵌套成树（最多 5 层）：建子文件夹、折叠 / 展开并记住折叠状态、在 ⋯ 菜单里移动到另一文件夹或顶层，点谁就只看直接挂在谁里的速记

v0.49 起速记有文件夹，但只有平铺一层：`folders.parent_id` 列一直在、`folder_create` 也收父级，UI 却把所有文件夹都当顶层画（`docs/ARCHITECTURE.md` §7.6 当时把「文件夹只有平铺视图」列为限制）。这一版把树接上：左栏文件夹变成可缩进的树——有子文件夹的行前面多一个小三角 `▸`，点它折叠 / 展开（折叠时行尾显示 `+N` 后代文件夹数，折叠状态写进 `settings.notes.folders.collapsed`，切走视图或冷启动后仍在）；每个文件夹的 `⋯` 菜单里新增「＋ 新建子文件夹」与「移动到」下拉（顶层 + 除自己与子孙外的所有文件夹，选项按完整路径显示如 `工作 › 项目A`）。文件夹最多嵌套 5 层，同一父级下不区分大小写重名被拒。

**三条决定**

1. **只加一个命令 `folder_move`，不新增迁移。** `folders(id, name, parent_id, sort)` 从 v0.1 起就在表里，`folder_create` 早已收 `parent_id`；v0.54 只补 `notes::folder_move(db, id, parent_id: Option<i64>) -> Result<Folder, String>`：`parent_id = None` 回顶层；`Some(pid)` 时校验父级存在、不是自己或自己的子孙（`folder_ancestors` 含自身向上走，>64 步判「文件夹层级出现环」）、同父级重名报「已有同名文件夹「…」」、深度（自身子树高度 + 新父级深度）> `MAX_FOLDER_DEPTH = 5` 报「文件夹最多嵌套 5 层」；新 `sort` 取该父级 `COALESCE(MAX(sort),0)+1`，同父级原样挪回不改 sort 直接返回。`folder_create` 也加同样的层数校验（`folder_ancestors(pid).len() >= 5` 拒）。命令总数 147 → 148，`cargo test --lib` 262 → **263 passed**。
2. **树形展示与所有路径推导都在纯函数 `src/lib/folderTree.ts` 里，组件不自己写遍历。** `allRows(folders)` 做先序 DFS（父级缺失 / 自指当顶层、环上先遇到的当顶层、`visited` 防死循环），返回 `FolderRow { folder, depth, hasKids, descCount, noteTotal }`；`buildRows(folders, collapsed)` 隐藏祖先被折叠的行（文件夹自己仍可见），`pathLabel(folders, id)` 给出 `工作 › 项目A › 周报` 这样的完整路径，`moveTargets(folders, id)` 列出可去的位置（排除自己与 `subtreeIds`），`ancestorIds / expandAncestors / parseCollapsed / serializeCollapsed / pruneCollapsed` 管折叠集合。`folderTree.ts` 自带自测，`node src/lib/folderTree.ts` 输出 57 项断言通过。
3. **计数仍是「直接挂在该文件夹里的未删速记数」，不改成子树合计；路径用面包屑与下拉来区分同名文件夹。** 后端口径不变：`folder_list.count` 只算 `folder_id = 该文件夹 AND deleted_at IS NULL` 的速记（子树合计另有 `noteTotal` 但只作展示）；中栏面包屑 `scopeLabel` 改用 `pathLabel`，编辑器文件夹下拉 `folderOptions` 用 `allRows + pathLabel` 显示全路径（`未归档 / 工作 / 工作 › 项目A / 工作 › 项目A › 周报 / …`），这样 `工作 › 项目A › 周报` 与 `个人 › 周报B` 不会混。在某个子文件夹里点 `+` 新建，草稿的文件夹下拉预填当前子文件夹，保存后直接归档到那里。

**实现与验证**

- 后端 `helm/app/src-tauri/src/notes.rs`（约 910 → 1,085 行，LF）：`pub const MAX_FOLDER_DEPTH: usize = 5;`、`fn folder_ancestors(conn, id)`、`pub fn folder_move`（语义见决定 1）；`folder_create` 的 `Some(pid)` 分支加层数校验。`commands.rs` 新增 `#[tauri::command] pub fn folder_move(state, id, parent_id: Option<i64>) -> Result<Folder, String>`，**与 `folder_create` 一样标 `rename_all = "snake_case"`**（Tauri 默认按 camelCase `parentId` 收参，前端传 `parent_id` 会被忽略成 `None`——v0.54 真机验收第一轮就踩了这个坑，子文件夹建成了顶层）；`lib.rs` 的 `generate_handler!` 注册，命令总数 **148**。
- 新增 Rust 单测 `folder_move_nests_guards_cycles_and_depth`（`notes.rs` 共 9 个单测）：建 `资料 / 读书 / 已读` 三级并把笔记挂到最底层，逐级上移；`count` 只算直接挂的速记；同父级原样挪回 `sort` 不变；不能挪到自己或子孙；未知 id / 未知父级报错；同父级重名被拒、不同父级同名允许；挪回顶层；五层链上第 6 层 `folder_create` 被拒且不留孤儿行、`folder_move` 把两层子树挂到第 5 层被拒、挂到第 4 层通过。`cargo test --lib` **263 passed / 0 failed**（v0.53 为 262）。
- 前端 `src/lib/ipc.ts`：`NoteFolder` 注释更新；mock 的 `folder_create / folder_rename` 重名改为只在同一父级下比较，`folder_create` 校验父级存在与层数，新增 `folder_move` mock（与 Rust 同口径）。版本号升 `0.54.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` 六处）。
- 前端 `src/views/NotesView.vue`（约 2,070 → 2,289 行，LF）：`collapsed` 改由 `setting_get / setting_set` 的 `notes.folders.collapsed` 持久化（`loadCollapsed` 挂载时读一次、`pruneCollapsed` 剪掉已删文件夹、`revealFolders` 定位到某文件夹时自动展开它的祖先）；`openNewSub / createSubFolder / moveFolder / deleteWarn`；`visibleRows = buildRows(folders, collapsed)` 取代原来的平铺 `folders` 循环。模板：每个 `.frowwrap` 带 `data-folder-id / data-depth / data-parent-id` 与 `d-1…d-6` 缩进类（每层缩进 10px），有子文件夹的行前置 `button.fcaret`（展开时箭头旋转 90°，折叠时 `.closed`），`⋯` 菜单内是重命名输入 + 重命名 / 两次确认删除 + 警告文案（「里面 N 条速记回到未归档，K 个子文件夹提到顶层；速记不会被删除。」）+「＋ 新建子文件夹」内联表单 +「移动到」下拉。`Esc` 依次关标签面板 → 文件夹菜单（子表单输入里的 `Esc` 也直接 `closeMenu`）；删除当前选中的文件夹后回到「全部速记」；删除语义未改：里面速记（含回收站）回未归档、子文件夹 `parent_id` 置空提到顶层、速记与子文件夹都不删。回收视图的「删除前文件夹」与列表行仍显示完整路径。
- 验证：`vue-tsc --noEmit` EXIT=0；`cargo test --lib` **263 passed / 0 failed**；`tauri build`（含 NSIS）exit 0；`node src/lib/folderTree.ts` **57 项断言通过**（`calDrag.ts` 48 项与 `todoRepeat.ts` 51 项仍过，本轮未改）。真机 CDP 验收（真实 Rust 后端 + SQLite，干净库副本、验收后还原）：**v1 76/76 + v2 63/63 + 重启持久化 14 项，共 153 项断言全部通过**。
  - **v1 76/76**（建树与管理）：干净库无文件夹起，顶层新建「工作」→ 在 `⋯` 菜单里「＋ 新建子文件夹」键入「项目A」回车（input 自动聚焦）→ `工作 › 项目A` depth 1、`parent_id` 落库、缩进 11px、toast「已在「工作」里新建「项目A」」、面包屑全路径；再建「周报」depth 2 缩进 21px；折叠 / 展开箭头（`.fcaret.closed`、子行消失、折叠徽标 `+2`、`settings.notes.folders.collapsed` 写 `[1]` / `[]`）；不同父级下同名「周报」允许；`⋯` 菜单里「移动到」下拉选项是完整路径、排除自己和子孙、下拉聚焦时 `Esc` 关菜单；挪到同父级同名处被拒 toast「移动文件夹失败：已有同名文件夹「周报」」；挪到顶层 toast「已把「周报」移到 顶层」、`sort` 重算；挪回「项目A」toast「已把「周报」移到 工作 › 项目A」；重命名 / 折叠后切走再回、冷启动后折叠保持；后端错误串（挪到自己 / 子孙、未知 id、未知父级、同父级原样返回、重名、第 6 层被拒且无孤儿行）；五层链缩进 31 / 41px、折叠「项目A」隐藏 4 个后代并显示 `+4`；UI 把上层文件夹挪进第 5 层被拒 toast「移动文件夹失败：文件夹最多嵌套 5 层」且树与 DB 不变。
  - **v2 63/63**（在 v1 的 8 个文件夹、12 条速记之上继续）：编辑器文件夹下拉选项是完整路径（含 `工作 › 项目A › 周报 › L4 › L5`，没有裸名「周报」）；把 4 条速记经下拉移入不同层级文件夹，`folder_id` 正确落库、`updated_at` 不变（note_move 不算保存）、不弹面板；计数只算直接挂着：周报 2 / L5 1 / 个人 › 周报B 1 / 项目A 0 / 工作 0，未归档 12 → 8；点文件夹只列出直接挂在该文件夹的速记（周报 `[5,1]`、L5 `[2]`、个人 › 周报B `[4]`、项目A 空列表显示「这里还没有速记。」），面包屑是完整路径、只有该行高亮；在「周报」里点 `+` 新草稿的文件夹下拉预填 `工作 › 项目A › 周报`，输入标题保存后新速记 `folder_id=3`、计数 3、状态「已保存 · 刚刚」；重命名顶层「工作」→「工作区」后 toast「已重命名为「工作区」」、面包屑 / 编辑器下拉选中项 / 深层选项路径全部联动成 `工作区 › …`、树关系不变；在「个人」菜单里新建子文件夹的失败提示（空名「文件夹名称不能为空」、同父级重名「新建子文件夹失败：已有同名文件夹「周报B」」、31 字「新建子文件夹失败：文件夹名称最多 30 个字」，均不新增行）；在「项目A」下建「待删父 › 子一 / 子二」并把 id=2 移进「待删父」，只列 `[2]`，第一次点删除变「确认删除？」、警告文案「里面 1 条速记回到未归档，2 个子文件夹提到顶层；速记不会被删除。」，第二次点删除 toast「已删除文件夹「待删父」，速记回到未归档」，子一 / 子二提到顶层 depth 0、id=2 回未归档、自动回到「全部速记」、未归档计数回 9；软删新建的 id=14 后「周报」计数 3 → 2、回收站列表行 `.tmeta` 显示 `工作区 › 项目A › 周报`、详情显示「删除前文件夹 工作区 › 项目A › 周报」，恢复后 toast「已恢复「子文件夹里的新速记」」、`folder_id=3`、计数回 3。
  - **重启持久化 14 项**：`v3a` 5/5 在杀进程前点折叠箭头把 `工作区` 与 `个人` 折叠（setting 写 `[1]` → `[1,4]`，树剩 4 个顶层行、徽标 `+5` / `+1`）；杀 helm 冷启动后 `v3b` 9/9：首次进入笔记视图即恢复折叠（只剩工作区 / 个人 / 子一 / 子二 四行，工作区 `+5`、个人 `+1`），离开再回笔记视图仍保持；点开「工作区」后「项目A / 周报 / L4 / L5 / 项目A › 周报B」重现而「个人」仍折叠（9 行）；折叠深层「周报」隐藏 L4 / L5 并显示 `+2`、重挂载后 `[3]` 保持；全部展开回 `[]`、10 行。
- 验收中修过的问题（均为产品代码，已编入最终产物）：① `folder_create` / `folder_move` 缺 `rename_all = "snake_case"`，前端传的 `parent_id` 被 Tauri 当 `parentId` 忽略，子文件夹全成顶层 → 两个命令都补上标注；② `collapsedLoaded` 是个 `{ value: false }` 普通对象，`load()` / `refreshList()` 却写成 `if (!collapsedLoaded)`（对象恒真），从不读 `settings`，切走视图再回来折叠全被重置 → 改为 `if (!collapsedLoaded.value)`；③ 子表单输入框的 `Esc` 只收了 `.fsubform`（`newSubFor = null`）而外层文件夹菜单仍开着，要按两次 → 改为 `closeMenu` 一次收起整个菜单。
- 产物：`helm/Helm.exe` 12,732,416 字节，sha256 `635313f5fb4df32a58b9896c17911367d6902dd1a9b6d906bb115cabcff4f9a0`；`helm/Helm_0.54.0_arm64-setup.exe` 3,728,936 字节，sha256 `6e576a9c7a657ab2fe25fdf2139ce09d1befb0d1bf08e72d35c65380627deb46`。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，干净数据含 12 条未删速记 + 1 条已软删、`folders` / `tags` 为空，`user_version` 18）；删除全部 `_v054_*` 临时脚本、`%TEMP%\helm_v054_*`、`helm_run054.txt`、`helm_build054*.log`、`helm_test054*.txt`、`helm_tsc054.txt` 与临时备份。
- 已知限制：文件夹最多嵌套 5 层（第 6 层新建 / 移动被拒）；同一父级下名称不区分大小写唯一、最多 30 字、不得含控制字符；树是一次取全量 `folder_list` 后在本地画的，没有虚拟滚动 / 懒加载，文件夹特别多时左栏会很长（可折叠）；不支持拖拽把文件夹挪来挪去（只能走 `⋯` 菜单里的「移动到」下拉）、不支持排序调整 / 批量移动；点文件夹只看**直接**挂在该文件夹里的速记，不含子文件夹里的（子树的展示数 `noteTotal` 已有，但列表不合并）；折叠状态存 `settings.notes.folders.collapsed` 是全局一份（不跟设备 / 账户）；编辑器下拉是原生 `<select>`，层级很深时选项文字会很长但不会换行；回收站里的速记仍不计入任何计数。

---

## v0.53 速记标签可编辑 · 左栏标签行多了 ⋯：改名（最多 20 字、重名忽略大小写）与换色（六色或无色），只动标签本身，已贴的速记、正文与保存时间都不动

v0.49 起速记有标签，但标签建好只能贴 / 拆 / 删——名字打错、颜色选得不合适都没法改（`docs/ARCHITECTURE.md` §7.6 当时把「标签不能改名 / 改色」明列为缺口）。这一版补上：左栏每个标签行悬停（或在筛选 / 键盘聚焦时）出现 `⋯` 按钮，点开就在行下方展开一个小面板——上面是回填当前名字的输入框（打开即全选，直接打字就整段替换）+「重命名」按钮，下面是六色圆点（青柠 / 青蓝 / 紫罗兰 / 琥珀 / 红 / 珊瑚）加第七个「无色」圆点，再下面一行小字「只改标签本身：已贴的速记、正文与保存时间都不动。」。点名字仍是按标签筛选，`×` 仍是两次点击删除，三件事互不抢位。

**三条决定**

1. **只改 `tags` 这一行，不做「重建标签 + 搬关联」。** 新增 `notes::tag_update(db, id, name: Option<&str>, color: Option<&str>) -> Result<Tag, String>`：`name` 缺省表示不改名，`Some` 时走与新建相同的 `clean_name(raw, "标签", TAG_NAME_MAX=20)`（首尾去空白；空名报「标签名称不能为空」、控制字符报「标签名称不能包含换行或控制字符」、超过 20 字报「标签名称最多 20 个字」）；`color` 缺省表示不改色，`Some` 时走 `clean_color`（空串 / 纯空白 → `NULL` 即无色，非法值报「不支持的标签颜色：…」）。整个更新在一个事务里：先查原行（找不到报「没有 id=… 的标签」，不是 SQLite 原始的 QueryReturnedNoRows），再查重名——`SELECT COUNT(*) FROM tags WHERE id != ?1 AND name = ?2 COLLATE NOCASE`，重了报「已有同名标签「{name}」」，所以改自己大小写（`Ideas → ideas`）是允许的；然后 `UPDATE tags SET name=?2,color=?3 WHERE id=?1` 提交，最后按「未软删速记上的关联数」重新算 `count` 返回。不写 `note_tags`、不碰 `notes.updated_at`、不碰 FTS——速记上的标签芯片是每次 `attach_tags` 从 `tags` 现查的名字和颜色，天然跟着变；回收站里 `notes_deleted_list` 也是同样的现查，已删速记的芯片同样同步，而计数仍只算未删速记。
2. **前端把结果就地「换掉再做一次完整刷新」，不猜后端改了什么。** `renameTag(t)` 与 `saveTagColor(t, color)` 共用 `tagMenuBusy` 防连点：调用 `tag_update` 成功后先用 `applyTagLocally(got)` 把 `pendingTags`（新草稿上还没落库的待贴标签）与 `cur.tags` 里同 id 的名字 / 颜色就地替换——这样正在编辑的速记标签芯片立刻变，随后 `await refreshList()` 重新拉 `notes_list / search / folder_list / tag_list / notes_deleted_list` 让左栏、列表、回收站全部与库一致，编辑器草稿（`draftTitle / draftBody`）和当前选中项不受影响。提示语：改名成功「已把标签「旧」改名为「新」」，颜色「已把标签「名」改成紫罗兰色」（六色各有中文名）或「已把标签「名」改成无色」；失败按阶段前缀「重命名标签失败：…」「换标签颜色失败：…」。校验分层：空名与「去掉首尾空格后与当前名相同」在前端先拦（后者提示「标签名没有变化」并收起面板，不写库）；重名、控制字符、超长、非法颜色由后端裁决并原样带进 toast。成功改名后自动收起面板；失败（如重名）面板保持打开、输入框里的草稿保留，方便直接改。只点当前已高亮的颜色是空操作（不写库、不提示）。
3. **标签编辑面板是左栏的内联面板，与新建标签、新建 / 重命名文件夹互斥，Esc 可随时收起。** 标题里仍保留「按标签筛选」的 `button.tmain`（点名字筛选 / 再点取消），`⋯` 是独立的 `button.tmore`（20×20，`title="重命名 / 换颜色"`，`aria-label="编辑标签"`）；面板 `.tmenu` 就渲染在该 `.trowwrap` 的标签行下面，不改中栏与编辑区布局。挂载时回填 `tagRenameDraft = t.name`、`tagColorDraft = t.color || ""`，`nextTick` 后取模板 ref 的输入框 `focus()` + `select()`（注意 `.tmenu` 在 `v-for` 里，Vue 会把同名 `ref` 收集成数组，所以 `tagRenameEl` 是 `HTMLInputElement[] | null`，要取 `[0]`）。打开另一个标签的 `⋯` 直接切换（同一时刻只有一个 `.tmenu`），再点同一个收起；打开时收起文件夹菜单、新建标签表单与 `×` 的待确认状态；点「+」新建标签或打开文件夹菜单时反向收起标签面板；输入框内 `Enter` 保存、`Esc` 关闭（不保存），全局 `onKey` 的 `Escape` 最优先收标签面板；离开到回收视图、切换范围 / 文件夹 / 标签筛选时也会收起。样式上旧标签行规则保留，新块以同优先级后置覆盖，修正了选中态显形的选择器（`.trow.on .tx` / `.trow.on .tmore`，原 `.trow.on ~ .tx` 因按钮改成了 `.trow` 的子元素而失效）。

**实现与验证**

- 后端 `helm/app/src-tauri/src/notes.rs`（838 → 约 910 行，LF）：新增 `pub fn tag_update(db, id, name: Option<&str>, color: Option<&str>) -> Result<Tag, String>`（语义见决定 1）。`commands.rs` 新增 `#[tauri::command] pub fn tag_update(state: State<'_, AppState>, id: i64, name: Option<String>, color: Option<String>) -> Result<crate::notes::Tag, String>`，直接转调 `notes::tag_update(db(&state), id, name.as_deref(), color.as_deref())`；`lib.rs` 的 `generate_handler!` 在 `commands::tag_delete` 前注册 `commands::tag_update`，命令总数 **146 → 147**。数据库无迁移（最高仍 M0019 / `user_version` 18 起的既有迁移链不变），`db.rs` 未改。
- 新增 Rust 单测 `tag_update_renames_recolors_and_keeps_notes`：改名保留颜色与 `count`、速记的 `updated_at` 不变、`attach_tags` 后速记上看到的标签名已是新名；只换色保留名字；非法颜色被拒且不落库；空串 / 空白把颜色清成 `NULL`；重名（大小写不敏感）被拒；空名 / 超 20 字 / 控制字符被拒且不落库；只改自己大小写允许；未知 id 报错含「没有 id=9999 的标签」；软删的速记不计入 `count`。`cargo test --lib` **262 passed**（v0.52 为 261）。
- 前端 `src/lib/ipc.ts`：`tag_update` 的内存 mock 与 Rust 同口径（找不到抛「没有 id=… 的标签」；空名 / 控制字符 / 超 20 字 / 大小写不敏感重名各自报错；`color` 先 `trim()`，非空必须在 `NOTE_TAG_COLORS` 里否则抛「不支持的标签颜色：…」，空则置 `null`），并同步更新 `mem.notes` 与 `mem.noteTrash` 中已贴标签的 `name / color`，返回 `{ ...t, count }`。版本号升 `0.53.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` 六处；`ipc.ts` 的 `app_info.version`、`helm-mock 0.53.0` 同步）。
- 前端 `src/views/NotesView.vue`（约 1,760 → 约 2,070 行，LF）：新增 `TAG_COLOR_LABEL = { lime: "青柠", cyan: "青蓝", violet: "紫罗兰", amber: "琥珀", red: "红", coral: "珊瑚" }`、`tagMenuFor / tagRenameDraft / tagColorDraft / tagRenameEl`、`tagMenuBusy`，以及 `closeTagMenu / toggleTagMenu / applyTagLocally / renameTag / saveTagColor`（细节见决定 2、3）。模板：`div.trowwrap[data-tag-id]` 内 `.trow > button.tmain（点名字筛选）+ span.tn + span.cnt`、`button.tx`（两段式删除，不变）、`button.tmore`（`⋯`），以及条件渲染的 `div.tmenu > .inline-form（input[aria-label=标签名] + button「重命名」）+ .swatches（6 色 + c-none）+ p.thint`。样式：`.trowwrap` 改纵向排列，`.trow .tmain` 撑满整行，`.tx / .tmore` 只在悬停、`focus-within`、选中（`.trow.on`）、面板打开（`.trowwrap.open`）或自身 armed / on 时显形（opacity 0 → 1），`.tmenu` 用与文件夹菜单一致的 `--well / --line` 底色与圆角。
- 验证：`vue-tsc --noEmit` EXIT=0；`cargo test --lib` **262 passed / 0 failed**；`tauri build`（含 NSIS）exit 0，`node src/lib/calDrag.ts` 48 项与 `node src/lib/todoRepeat.ts` 51 项自测仍过（本轮未改这两个文件）。真机 CDP 验收（真实 Rust 后端 + SQLite，CDP 真实鼠标 / 键盘 / `Input.insertText`，数据库用干净副本、验收后还原）两组脚本共 **98 项断言全部通过**：
  - **v1 55/55**（建标签 → 贴标签 → 换色 → 改名的全链路）：用界面新建「设计」（青柠）、「工作」（紫罗兰）两个标签并确认 `tags` 表与左栏标签行；选中速记，在编辑器标签输入框键入「设计」→ 下拉只出现已有标签、点选后编辑器芯片 / 列表 `#设计` 芯片 / 计数 1 / `note_tags` 行都正确；悬停标签行前 `⋯` 与 `×` 为 `opacity 0`，悬停后为 1，`⋯` 为 20×20；点开面板回填当前名并**真实聚焦全选**，七个色块中当前色高亮、按钮文案「重命名」、提示文字正确；点紫罗兰 → toast「已把标签「设计」改成紫罗兰色」、`tags.color` 变 `violet`、左栏行 / 编辑器芯片 / 列表芯片类名都变 `c-violet`、高亮色块移到 violet，而 `note_tags`、`notes.updated_at`、编辑器标题正文都不变；再点同一色无色块提示（空操作）；点无色 → `color = NULL`、界面 `c-none`、toast「…改成无色」；再改琥珀色成功且 `updated_at` 仍不变；空名点重命名 → 「标签名称不能为空」、面板与草稿保留、库不变；与「工作」重名 → 「重命名标签失败：已有同名标签「工作」」、面板与草稿保留、库与 `note_tags` 不变；`Ideas → ideas` 只改自己大小写允许、成功后自动收起面板；`设计 → IDEAS` 大小写不敏感重名被拒且库不变；`  设计  ` 去空格后同名 → 「标签名没有变化」并收起面板、库不变；改名 `设计 → 视觉`（按钮）→ toast「已把标签「设计」改名为「视觉」」、颜色仍琥珀、`note_tags` 与 `notes.updated_at` 不变、左栏名 / 编辑器芯片 / 列表 `#视觉` 同步；`视觉 → 视觉设计`（回车）落库且编辑器草稿仍原样；直连真实后端核对错误串：未知 id 报「没有 id=999999 的标签」、非法色报「不支持的标签颜色：pink」、21 字报「标签名称最多 20 个字」、换行报「标签名称不能包含换行或控制字符」、非法调用后库不变；`「  视觉  」` 被后端 trim 后返回并落库「视觉」，颜色保持。
  - **v2 43/43**（在 v1 之后的库上继续）：打开面板后输入框真实聚焦且全选当前名（4 字），直接键入「视觉传达」整段替换、仅输入不落库；点「重命名」落库且 toast 正确；按 `Esc` 关闭面板不保存、无提示，重新打开草稿是真实的当前名而不是上次没保存的内容；点另一个标签的 `⋯` 面板切换（同时只有一个 `.tmenu`、草稿与高亮换成该标签的、聚焦）、再点同一个收起；点标签名按标签筛选（只列出贴着该标签的那一条、面包屑带 `#视觉传达` 与琥珀色、提示「正在按标签筛选，再点一次取消。」），选中行未悬停时 `×` 与 `⋯` 仍 `opacity 1`；在筛选状态下改名（回车）→ 提示正确、筛选保持（仍只 1 条、标签行仍高亮、面包屑与列表芯片同步），再点名字取消筛选回到 12 条；新建标签表单与编辑面板互斥（点 `+` 收起编辑面板并聚焦新表单、再点收起、输入中 `Esc` 收起且不建标签）；删除回归：给另一条速记贴上 `ideas`（大小写不同也识别为已有、不出现「新建」）、第一下 `×` 只进入 armed 并提示「再点一次 × 删除标签「ideas」· 速记不受影响」且库不变、第二下删除并提示「已删除标签「ideas」，拆掉 1 条速记的关联」、`tags` 与 `note_tags` 正确、另一条速记仍挂着原标签；回收站联动：给速记贴「工作」→ 删除 → 最近删除计数 2、工作计数 0、`deleted_at` 非空而 `note_tags` 留着；回收视图里该行带 `#工作` 紫罗兰芯片，在回收视图里把「工作」改名为「协作」→ toast 正确、库落库、面板收起、回收列表里已删速记的芯片同步变 `#协作 c-violet` 而计数仍 0（软删不计）、该速记的 `deleted_at / updated_at` 未被改名触碰；点「恢复」→ toast「已恢复「标题」」、最近删除回到 1、该条离开回收列表、协作计数回到 1、`deleted_at` 为 NULL；切回全部速记后恢复的那条在列表里带 `#协作` 紫罗兰芯片。
- 验收中修过的问题（均为产品代码，已编入最终产物）：① 标签行改结构后，选中 / 打开面板时 `×` 与 `⋯` 的显形选择器还是旧的兄弟选择器（`.trow.on ~ .tx` / `.trow.on ~ .tmore`）不生效 → 改为后代选择器 `.trow.on .tx` / `.trow.on .tmore`；② 首版用 `const tagRenameEl = ref<HTMLInputElement | null>(null)` 配 `v-for` 里的 `ref="tagRenameEl"`，Vue 把 ref 收集成数组，`nextTick` 里 `tagRenameEl.value?.focus()` 抛 `TypeError: $.value?.focus is not a function`（真实鼠标点 `⋯` 后输入框没拿到焦点、全选也没发生）→ 改为 `ref<HTMLInputElement[] | null>` 取 `[0]` 再 `focus() + select()`，重测 F1 通过；③ 验收脚本自身几处预期写错（v2 的 F3 忘了 E21 直连 invoke 已把库名改为「视觉」；把 `.trowwrap.open` 当成筛选高亮类，实际筛选高亮是 `.trow.on`；恢复后提示带标题且回收视图保持打开），已按真实行为更正。
- 产物：`helm/Helm.exe` 12,711,936 字节，sha256 `19095c90d5c54d99537aa47a8d65fcade2f051737d08f761a9b0537f9205cf43`；`helm/Helm_0.53.0_arm64-setup.exe` 3,723,403 字节，sha256 `fe7f03db28732589e4ac39e07bd331fa6307bc7e75b3fb739b29e04fc5e17a4c`。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，干净数据含 12 条未删速记 + 1 条已软删、`tags` 为空，`user_version` 18）；删除全部 `_v053_*` 临时脚本、`%TEMP%\helm_v053_*.png`、`helm_run053.txt`、`helm_build053*.log`、`helm_test053.txt`、`helm_tsc053.txt` 与临时备份。
- 已知限制：标签名最多 20 个字、首尾空白会被去掉、不得含控制字符；重名忽略大小写（`Design` 与 `design` 视为同名），大小写不同的写法会原样保留显示；只支持六个预设颜色或无色，没有自定义色值；一次只能改一个标签，没有批量改 / 拖拽排序；标签行里的 `⋯` 默认是悬停 / 选中 / 聚焦才显形（触屏或首次使用时需要先悬停或点一下标签行让 `× / ⋯` 出现）；改名后不会重写 `notes.updated_at`，所以列表仍按原保存时间排序；两个面板的互斥是靠各打开函数里手动收起对方，没有统一的状态机；回收视图里也能改名 / 换色并立即反映到已删速记的只读芯片上。

---

## v0.52 待办重复 · 勾完一次自动排下一次：每天 / 每个工作日 / 每周 / 每月四种规则（v0.63 起增加第五种「每年」），下一次独立成条，误点完成可撤回

`todos.repeat_rule` 这一列从 v0.1 建表起就在，但一直没人读写——待办只能是一次性的。这一版把重复接上：待办详情里多了「重复」下拉（不重复 / 每天 / 每个工作日 / 每周 / 每月），选好后行尾出现 `↻ 每天` 之类的徽标；勾选完成时，原条留在「已完成」里，同时自动生成下一条未完成的待办（标题、备注、优先级、置顶与规则照抄，截止时间按规则推进，徽标显示 `↻ 下一次`）。点错了取消完成：如果那条「下一次」还没被动过，就连它一起撤回；如果已经改过，则只取消本条完成、把下一次留下但脱钩。

**三条决定**

1. **完成时「生成下一次」，而不是把原条原地往后滚。** 完成动作在一个事务里做三件事：父条记 `completed_at / updated_at` 并清空 `done_spawned_todo_id`；若父条有规则与序列锚，就插入一条全新的未完成待办（`title / note / priority / pinned / repeat_rule / repeat_due_origin` 照抄父条、`created_at = updated_at = now`），并把父条的 `done_spawned_todo_id` 指向它；最后 commit。这样「已完成」是一份可追溯的历史，每一次完成都留下一条记录。提醒 `remind_at` 不继承（一次性闹钟不该在每个子条上重复响）。取消完成时只有当子条的 `done_spawned_todo_id` 链接还在、且子条没被改过（`updated_at == created_at` 且未完成）才把它删除并回报 `retracted`；子条一旦被编辑（`todo_update_full` 改任何字段都会清掉父条的链接），取消父条只清父条自己的完成状态，子条留下成为普通待办。幂等：对同一状态重复勾选不会凭空多出第二条。
2. **下一次截止时间从「原始截止日」的序列上推算，逾期完成不生成过期条目。** 新增纯函数模块 `repeat.rs`：`normalize_repeat`（去空白、小写，只认 `daily / weekdays / weekly / monthly` 四个词，空串视为不重复，认不出就报错而不是静默当一次性）、`label`（中文短标签）、`next_todo_due(due_at, rule, now, offset, anchor_due, anchor_dom)`。语义：按时或提前完成（`now <= due_at`）→ 下一次是 `due_at` 之后序列里的下一格（提前完成周五的周任务得到下周五）；逾期完成 → 沿序列一直推进到**严格晚于现在**的下一格（每天的任务逾期三天做完，生成的是今天这个时刻的那一份，而不是一条天生逾期的旧日期）。`weekly` 的星期几取自序列锚 `repeat_due_origin`；`monthly` 用锚定日号 `anchor_dom(origin, offset)` 夹在 1..31，小月取 `min(锚定日号, 当月天数)`，所以 1 月 31 日 → 2 月 28 日 → 3 月 31 日，过了二月仍回到 31 号而不会漂移到 28。数据库迁移 **M0020** 只补两列内部簿记：`repeat_due_origin INTEGER`（第一次的截止时间，即序列锚）与 `done_spawned_todo_id INTEGER`（父条指向它生成的下一次）；`todo_update_full` 在规则或截止时间变化时把锚重设为新的 `due_at`（改了截止日期就是换了序列起点），规则变化清掉完成链接；规则存在但没有截止日期时拒绝写入（「重复待办得先有截止日期」），认不出的规则报「认不出重复规则「yearly」，只支持 daily 每天 / weekdays 工作日 / weekly 每周 / monthly 每月」。
3. **规则在前端只是一份「未落库的意图」，四个完成入口共用同一套后端语义。** 没有截止日期的待办也可以先在下拉里选规则：此时不写库，只记在 `pendingRule` 里并提示「先选截止日期——选好后重复会自动生效」，下拉暂显所选项但行尾不出徽标；一旦为它选了截止日期，`flushPendingRule` 立即把暂存的规则随新的 `due_at` 一起落库（`origin = due`）。清空截止日期前必须先改成「不重复」，否则后端拒绝并提示「重复待办得先有截止日期——先把重复改成「不重复」再清空」。`todo_create` 先校验规则与截止日期再插入（失败时收回已建的行，避免留下规则非法的孤儿待办）。待办列表、今日卡片、专注浮层、日历排期面板四个「完成」入口全部走 `todo_toggle`，返回 `{ done, spawned, retracted }`：待办列表把 `↻ 下一次` 徽标挂在刚生成的子条上；日历把 `spawned` 直接补进本地列表；专注浮层用 5 秒提示「↻ 下一次已排到 …」。所有带「下一次 M月D日（周X）HH:MM」的提示在跨年时会带年份（如「2027年1月1日（周五）09:00」）。

**实现与验证**

- 后端 `helm/app/src-tauri/src/repeat.rs`（新增，310 行）是纯函数模块，不碰数据库：`RULES: [&str; 4]`、`normalize_repeat(raw) -> Result<Option<String>, String>`、`label(rule) -> Option<&'static str>`、`days_in_month(y, m)`、`next_todo_due(due_at, rule, now, offset, anchor_due, anchor_dom) -> Option<i64>`、`anchor_dom(origin, offset)`；内部自己实现闰年判断、本地日序号 ↔ 年月日（Howard Hinnant 逆算法）、周一=0 的星期换算与逐日序列推进，时区偏移 `local_offset_ms` 由调用方传入。模块内 8 个 Rust 单测：规则归一化与拒绝杂乱输入、闰年各月天数、daily 跨月跨年保持钟点、weekdays 跳过周六日、weekly 从任意星期起跳七天、monthly 小月夹取并保留锚定日号、陌生规则与其他时区不 panic、逾期完成推进到严格晚于 now。
- 后端 `helm/app/src-tauri/src/db.rs`（1,716 行）：迁移 M0020（`ALTER TABLE todos ADD COLUMN repeat_due_origin INTEGER; ALTER TABLE todos ADD COLUMN done_spawned_todo_id INTEGER;`），最高 `user_version` 18 → 20（M0019 是 v0.51 的清空回收站，M0020 为本版）。`todo_toggle_ex(db, id, done) -> Result<TodoToggleOut, String>` 实现上面决定 1 的事务；旧签名 `todo_toggle(db, id, done) -> Result<bool, String>` 保留并委托给它，`TodoToggleOut { done, spawned: Option<Todo>, retracted: Option<i64> }`。`todo_update_full` 维护序列锚与父子链接；`todo_list` 排序不变（未完成在前、已完成次之）。新增的 Rust 单测（`cargo test --lib` **261 passed**，v0.51 为 245）覆盖：M0020 能给旧库补两列且保留数据、规则校验与清空、重复待办必须带截止日、完成任务生成下一次且字段照抄（当时提醒不继承，v0.61 起改为按同一提前量继承）、weekly 与 monthly 按各自日历推进、小月之后回原日号、改子条脱钩后取消父条保留子条、未动过的子条随撤销撤回、幂等等等。
- 命令 `commands.rs` / `lib.rs`：`todo_create` 新增 `repeat_rule` 参数并先 `repeat::normalize_repeat(raw)?` 校验、空 `due_at` 时直接返回「重复待办得先有截止日期」，规则写入失败则 `db::todo_delete` 收回刚建的行；`todo_update` 的 `repeat_rule / clear_repeat` 走三态转换（没传=不改、传空/null=清除、传词=设置）；`todo_toggle` 的返回值从 `bool` 改为 `TodoToggleOut` 并更新注释。`lib.rs` 新增 `mod repeat;` 注册。命令总数不变（仍 146 个）。Agent 工具 `todo.create` / `todo.update` 的描述与参数同步支持 `repeat`（Rust 测试 `todo_tool_repeat_rule_create_update_and_toggle`），模型无截止日设重复时返回 `bad_args`「重复待办得先有截止日期」，`todo.toggle` 结果里也带 `spawned / retracted`。
- 前端 `src/lib/todoRepeat.ts`（新增，198 行）：导出 `RepeatRule`、`REPEAT_RULES`、`REPEAT_LABEL`、`normalizeRepeat`、`repeatLabel`、`anchorDom`、`nextTodoDue`，与 Rust 同一口径——文件头注明真机上的生成与撤回全在 Rust，这个文件只给下拉与行尾徽标提供文案，并让 Vite 开发预览的内存 mock 行为与真机一致；自带自测 `node src/lib/todoRepeat.ts` 输出「todoRepeat: 全部自测通过（51 项断言）」。`src/lib/ipc.ts` 同步 mock 的 `todo_create / todo_update / todo_toggle` 与新增类型 `TodoToggleOut`。
- 前端 `src/views/TodosView.vue`（1,063 行）：新增 `spawnFrom`（父 id → 刚生成的子 id，只用于把子条标成 `↻ 下一次`）、`pendingRule`、`repeatWhen(t)`（跨年带年份前缀）、`repeatSel(t)`、`setRepeat(t, e)`、`flushPendingRule(t)`（从 `all` 里取最新对象再 patch，避免拿旧对象把刚选的截止日期覆盖掉）。`patch()` 调 `todo_update` 时把 `repeat_rule / clear_repeat` 纳入参数，成功后无条件清掉该条的子条映射；`toggle()` 成功后若返回 `spawned` 就建立映射并提示「完成了「…」· 下一次 …」，若返回 `retracted` 就移除映射；清空截止日期被后端拒绝时 catch 分支给出友好提示。模板：详情区 `label.repeat-label > select.repeat-sel`（含「不重复」与四个规则选项），行尾 `span.rep-badge` 显示 `↻ 下一次` 或 `↻ {{规则}}`（已完成的父条带 `paused` 类，title 注明「已完成，取消完成可继续」）。
- 前端其他完成入口：`CalendarView.vue`（2,545 行）`completeTodo()` 调 `todo_toggle { id, done: true }`，把 `done` 写回本地条目、`res.spawned` push 进 `todos`、关闭排期面板，toast「完成了「标题前 24 字」· 下一次 [YYYY年]M月D日（周X）HH:MM」（无下一次则只报完成）；`FocusOverlay.vue`（316 行）`complete()` 收到 `spawned` 且带截止时间时用 `repeatNote` 显示 5 秒「↻ 下一次已排到 [YYYY年]M月D日（周X）HH:MM」，随后 `loadTodos()` 重拉未完成且到期的前三条（新生成的条目因此立刻顶上来）；`TodayCard.vue` 调 `todo_toggle`，`retracted` 从本地移除、`spawned` 时重新 `todo_list { limit: 60 }`。
- 版本号升 `0.52.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` 六处；`ipc.ts` 的 mock `app_info.version` 与 `helm-mock 0.52.0` 同步）。
- 验证：`vue-tsc --noEmit` EXIT=0；`cargo test --lib` **261 passed**；`node src/lib/todoRepeat.ts` 51 项通过；`node src/lib/calDrag.ts` 48 项仍过；`tauri build`（含 NSIS）exit 0；`node src-tauri/...` 不适用。真机 CDP 验收（真实 Rust 后端 + SQLite，CDP 真实鼠标点击、键盘与 `Input.insertText`，数据库用干净副本、验收后还原）分三组脚本共 **97 项断言全部通过**：
  - **v1 38/38**（待办页）：无日期选「每天」→ 只出提示、库未写 → 选 2026-12-19 09:00 后规则自动落库且 `origin = due`、徽标 `↻ 每天`、toast「已设为每天」；已有日期的「交设计稿」选每周直接落库（`origin = 12/15 16:00`）、toast「已设为每周」；完成它 → 新子条 12/22（周二）16:00、toast「完成了「交设计稿」· 下一次 12月22日（周二）16:00」、父条暂停徽标仍 `↻ 每周`、子条 `↻ 下一次`；取消父条完成 → 子条撤回、toast「已撤销完成，下一次也撤回了」；再次完成并修改子条备注 → 子条脱钩、徽标变 `↻ 每周`、取消父条时子条留存；子条再完成得孙条 12/29 16:00、`origin` 仍是 12/15；每日期限已过的「买咖啡豆」完成后下一次是 12/19 09:00；工作日规则「吃药」在周五晚完成 → 下一次是当天 12/18（周五）21:00。
  - **v2 52/52**（每月锚日、其余入口、错误串、跨年）：新建「月度盘点」截止 2027-01-31 10:00 选每月 → 完成后下一次 2027-02-28 10:00、再完成得 2027-03-31 10:00、`origin` 始终 1/31、toast 为「下一次 2027年2月28日（周日）10:00」；取消完成撤回孙条；改截止到 2027-03-15 08:00 重设锚 → 下一次 2027-04-15 08:00；改子条备注脱钩并保留规则；清空截止被拒的 toast「重复待办得先有截止日期——先把重复改成「不重复」再清空」→ 改成不重复「已改为不重复」→ 清空成功「已清空截止日期」；经 `window.__TAURI_INTERNALS__.invoke` 核对真实报错串（`yearly` 列出四规则、带原始输入、无 id 报「没有 id=999999 的待办」、`todo_create` 无截止日或非法规则被拒且表中不留孤儿行、`DAILY` 归一化为 `daily`）；今日卡片勾选（生成下一次、已完成 +1、新子条立刻出现在打开列表、再点已完成组的父条取消 → 子条撤回）；专注浮层（每月待办完成后提示「↻ 下一次已排到 2027年1月14日（周四）17:30」，3.2 秒仍在、5 秒后消失）；日历跨年（切到 12/28–1/3 那一周的周视图，全天行里点「跨年晨跑」开排期面板点「完成它」→ 子条 2027-01-01 09:00、toast「完成了「跨年晨跑」· 下一次 2027年1月1日（周五）09:00」、面板关闭、全天行只剩移动后的那一条并在 1 月 1 日列）。
  - **v3 7/7**（不还原数据库直接杀进程冷重启）：月度盘点的完成条、被改过锚的子条、改过备注而脱钩的子条在库中状态全部保留；重启后界面徽标分别是 `↻ 每月`（未完成）、`↻ 每月`（已完成带 `paused`）、脱钩子条没有徽标；打开子条详情下拉回显「每月」、截止输入框回显 `2027-03-15T08:00`；跨年的每月子条与跨年晨跑子条都还在；撤销后的「本周复盘」回到未完成且 `origin = due`、链接为空、徽标 `↻ 每天`。
- 验收中修过的问题：① `TodosView.vue` 的 `flushPendingRule` 原先把旧的待办对象 `t` 传给 `patch`，导致无日期选规则后再选日期时规则没落库（且旧对象不含新截止日）→ 改为从 `all` 里取最新的那条 `cur` 再 patch，并在 patch 成功后无条件清掉子条映射；② `commands.rs` 的 `todo_create` 原先先插入再写规则，规则非法或没有截止日时会留下孤儿行 → 改为先 `normalize_repeat` 校验，写入失败则 `todo_delete` 收回；③ 跨年的「下一次」提示最初只有月日，三处（待办页、日历排期、专注浮层）统一补上 `YYYY年` 前缀；④ 验收脚本自身有几处预期写错（周五晚的工作日任务下一次应是当天 21:00 而非下周一；专注浮层重拉头部三条所以完成后列表会补进第四条；跨年日期文案带年份），已按真实行为更正。
- 产物：`helm/Helm.exe` 12,702,208 字节，sha256 `7d9d44f30868822ef325244623b3e9e79effb190475cba65ab0ef097b5f14700`；`helm/Helm_0.52.0_arm64-setup.exe` 3,717,618 字节，sha256 `657e4a14e65c64b577b26f6f6303b8c52e9b82c8713d673e1879737e9826d70a`。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，干净数据含 11 条待办、`user_version` 20）；删除全部 `_v052_*` 临时脚本、`%TEMP%\helm_v052_*.png`、`helm_run052*.txt`、`helm_build052*.log`、`helm_test052.txt` 与临时备份。
- 已知限制：只支持每天 / 每个工作日 / 每周 / 每月四种规则，没有「每 N 天」「每 N 周」「每年」或自定义间隔（v0.63 已补上第五种规则「每年」yearly，见上 v0.63 节）；每月按锚定日号推算（小月夹到月末，二月之后回原日号），不处理「每月最后一个工作日」这类语义；一律按本机本地时区的固定钟点推算，不随跨时区旅行调整，夏令时切换没有专门处理（仅由单测保证不 panic）；逾期完成只生成一条下一次并把它推进到晚于现在，不会补生成中间漏掉的多期；提醒不继承到下一次（v0.52 的当时行为；v0.61 起改为随下一次继承同一份提前量）；父子关系是单向的 `done_spawned_todo_id`，修改子条即脱钩，不会级联修改后续条目；撤销只撤回完全没动过（`updated_at == created_at` 且未完成）的下一次，动过的留下；重复规则只在待办页详情里改，日历排期面板只提供完成与改期；Agent 的 `todo.update` 同样会重设序列锚。

---
## v0.51 速记最近删除 · 删掉的速记不再一去不回：左栏「最近删除」只读回收视图，可恢复、两次确认彻底删除或清空

v0.49 给速记加了软删除：点「删除」只是写 `deleted_at`，提示语也写着「已移入最近删除（软删除）」。但此前没有任何入口能看到或找回它们——删错了只能去改数据库。这一版补上「最近删除」：左侧栏底部多了一个入口（带条数），点进去是中栏列表 + 右栏只读详情的回收视图；每条能看到删除前的标题、正文（只读）、文件夹与标签、删除时刻，可以单条「恢复」（回到原来的文件夹、标签与置顶状态），也可以「彻底删除」或「清空」——这两件不可逆的事都要再点一次确认（4 秒不确认自动复位，Esc 取消）。

**三条决定**

1. **最近删除是「只读视图」，不是第二套数据。** 仍用 `notes.deleted_at` 一个字段表示在回收站里，不新增表、迁移或列（最高仍 M0019）；软删时行被保留、标签关联 `note_tags` 与 `folder_id / pinned` 原样留着，所以恢复不需要额外记录就能回到删除前的文件夹、标签与置顶。恢复把 `deleted_at` 清空并把 `updated_at` 刷成恢复时刻（用户视角是「刚找回来」，应回到列表最前，置顶的仍在置顶区）；若原文件夹已被删（`folder_id` 不在 `folders` 里）则兜底回「未归档」，标签若也被删过就自然少了那枚。彻底删除才真正 `DELETE FROM notes`（FTS 的 `notes_ad` 触发器会同步清掉 `notes_fts` 索引），并在同一事务里拆掉 `note_tags` 关联；`tags` / `folders` 本身不动。
2. **不可逆操作一律两次确认，且任何一次点击都只 armed 不执行。** 单条「彻底删除」与「清空」的第一次点击只改按钮文案（「再点一次，彻底删除」/「再点一次，全部彻底删除」）并亮出警示（清空时列表上方出现「清空后这 N 条速记不可恢复。」），4 秒内不确认自动复位；`Esc`、切换选中条目、切换范围或离开视图都会清掉确认态。回收视图里没有可编辑的标题 / 正文 / 标签输入框（编辑器换成只读面板），`Ctrl+S` 被拦下不触发保存，`Ctrl+N` 会先离开回收视图再新建；`onEdit` 在回收视图里直接返回，避免误保存。打开最近删除前若当前速记有未保存改动，先 flush 落盘（失败则中止进入）；进入时清空搜索词与筛选、收起文件夹菜单与标签联想；切回「全部速记 / 未归档 / 某文件夹 / 某标签」、点「+」或从全局搜索定位都会离开回收视图，恢复原来的筛选语义。
3. **只读面板与列表信息对齐，恢复/删除后列表、计数、入口条数同步刷新。** 列表行显示标题、正文预览、删除前的文件夹（找不到时写「文件夹已删除（恢复后回未归档）」）、最多三枚标签与「刚刚删」式时间，按 `deleted_at DESC, id DESC` 排列（最近删的在前）；右栏只读面板显示完整标题、删除前文件夹、全部标签、删除时刻、置顶标记与完整正文（保留换行）。每次恢复 / 彻底删除 / 清空后都重新拉 `notes_deleted_list`、`notes_list`、`folder_list`、`tag_list`：入口条数、回收列表、正常列表、文件夹与标签计数同时更新，回收站里的速记仍不计入计数；恢复 / 彻底删除失败（例如那条已经被别处处理掉）时 toast「恢复失败：…」/「彻底删除失败：…」并重新拉取把列表拉回真实状态。

**实现与验证**

- 后端 `helm/app/src-tauri/src/notes.rs`（555 → 838 行，LF）：新增 `TrashNote { id, title, content, pinned, created_at, updated_at, deleted_at, folder_id, tags }` 与四个函数——`deleted_list(db, limit)`（软删行按 `deleted_at DESC, id DESC`，再用 `note_tags ⟈ tags` 补回每条的标签）、`note_restore(db, id) -> Note`（`UPDATE notes SET deleted_at=NULL, updated_at=now, folder_id = CASE WHEN folder_id IN (SELECT id FROM folders) THEN folder_id ELSE NULL END WHERE id=?1 AND deleted_at IS NOT NULL`；0 行报「没有 id=… 的已删除笔记」；随后 `note_get + attach_tags` 返回恢复后的速记）、`note_purge(db, id)`（事务：`DELETE FROM notes WHERE id=?1 AND deleted_at IS NOT NULL`，0 行报同样的错；再 `DELETE FROM note_tags WHERE note_id=?1`；commit）、`note_purge_all(db) -> usize`（事务：先删回收站笔记的标签关联，再删全部软删行，返回删掉的条数，空回收站返回 0 不报错）。内部函数对不在回收站里的正常速记一律报「没有 id=… 的已删除笔记」——恢复不认正常笔记、彻底删除更不会误删正常笔记。
- 命令 `commands.rs` 新增 4 个：`notes_deleted_list(limit?)`（默认 100、夹 1–500）、`note_restore(id)`、`note_purge(id)`、`note_purge_all()`；`lib.rs` 的 `generate_handler!` 在 `commands::tag_delete` 之后注册，命令总数 142 → 146。`db.rs` 未改（`note_trash / note_list / note_get / note_search / note_search_like` 都保持原样，已软删的行天然不在正常列表、搜索与 `notes_fts + deleted_at IS NULL` 的命中里）。`cargo test --lib` 245 passed（v0.50 的 242 + 3 个新单测：`trash_list_restore_keeps_folder_tags_and_pin`、`trash_restore_after_folder_deleted_falls_back_to_unfiled`、`trash_purge_and_purge_all_only_touch_trashed_rows`——覆盖列表排序与 limit、恢复保留文件夹 / 标签 / 置顶并刷新 `updated_at`、原文件夹已删（含绕过 folder_delete 直接删行）兜底回未归档、彻底删除只动回收站行并清 `note_tags`、清空返回条数且空回收站返回 0、正常笔记与标签库不受影响、FTS 无残影）。
- 前端 `src/lib/ipc.ts`（LF）：新增 `NoteTrash extends Note { deleted_at }` 类型；浏览器预览的内存 mock 同步实现这 4 个命令，`note_trash` 改为把速记移进 `mem.noteTrash`（带 `deleted_at` 与标签拷贝），口径与 Rust 一致（`notes_deleted_list` 默认 100 夹 1–500、`note_restore` 找不到报「没有 id=… 的已删除笔记」并校验原文件夹是否还在、`note_purge` / `note_purge_all`）。
- 前端 `src/views/NotesView.vue`（1,476 → 约 1,760 行，LF）：新增状态 `view: 'notes' | 'trash'`、`trashList / trashSel / trashBusy / purgeAsk / purgeAllAsk` 与两个定时器；`load()` 与 `refreshList()` 并行多取 `notes_deleted_list { limit: 200 }`；`trash()` 移入后刷新回收列表。左栏底部新增带垃圾桶图标的「最近删除」入口（`data-trash`，带 `data-trash-count` 条数，`on` 当在回收视图）；「全部速记 / 未归档 / 文件夹 / 标签」的 `on` 高亮都加 `view === 'notes'` 前置，点击它们走 `pickScope / pickFolder / toggleTag` 先 `leaveTrash()`。中栏回收视图：`.trash-bar`（图标 +「最近删除」+「可恢复或彻底删除」）、`.trash-crumb`（已删除的速记 N 条 + `button.trash-clear` 清空）、`.trash-warn` 警示条、`ul.trash-list > li.trash-row[data-trash-id]`（标题 / 预览 / 文件夹 + 标签瓷片 / `ago(deleted_at) + 删`），空态 `p.empty.trash-empty`「最近删除是空的。删掉的速记会先放在这里，可以恢复。」。右栏 `section.editor.trash-view`（`data-trash-view`）：`.tv-title`、`.tv-meta`（删除前文件夹 / 标签芯片 / 删除于 / 删除前已置顶）、`.tv-body`（只读、`white-space: pre-wrap` 保留换行）、`footer` 的 `.tv-tip` + `button.ghost.danger`（彻底删除，armed 文案「再点一次，彻底删除」）+ `button.pri`（恢复）；未选中时 `.tv-empty`「在左侧选一条已删除的速记查看。」/「这里没有已删除的速记。」。函数：`loadTrash / leaveTrash / openTrash / selectTrash / restoreTrash / askPurge / askPurgeAll / clearTrashAsk / trashFolderName`；toast 文案「已恢复「标题」」「已彻底删除「标题」，不可恢复」「已清空最近删除（N 条）」「恢复失败：…」「彻底删除失败：…」「清空失败：…」。
- 版本号升 `0.51.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` 六处；ipc.ts 的 mock `app_info.version`、`helm-mock 0.51.0` 同步）。
- 验证：`vue-tsc --noEmit` EXIT=0；`cargo test --lib` 245 passed；`node src/lib/calDrag.ts` 48 项仍过；`tauri build` exit 0。真机 CDP 验收（真实 Rust 后端 + SQLite，CDP 真实鼠标点击 / 键盘 / `Input.insertText`，数据库用干净副本、验收后还原）分五段脚本，共 **101 项断言通过 98 项，3 项为验收脚本自身的预期写错（产品行为正确）**：**v1 32/32**——点左栏「最近删除」进入只读回收视图、历史遗留的一条软删速记（旧版本删掉的「周四评审要点」）可见且只读、单条恢复后回到正常列表；再从编辑器界面删除三条新速记（带文件夹 / 标签 / 置顶）并核对数据库：只写 `deleted_at`、标题正文与 `folder_id / pinned / note_tags` 原样保留、正常列表与 `notes_search` 看不到、文件夹与标签计数不计回收站、入口条数随之变化；最近删除列表按删除时间倒序、行内显示标题 / 预览 / 删除前文件夹与标签 / 「刚刚删」，默认选中第一条，点行切换选中，详情面板显示多行正文、两枚标签芯片、「删除前已置顶」与「删除于 刚刚」，且回收视图里没有任何可编辑输入框、左栏只有「最近删除」高亮；**v2 29/29**——恢复「周报草稿」后数据库 `deleted_at` 清空、`updated_at` 刷新、`folder_id=1`、`pinned=1`、标签仍是会议 + 重要；回收列表剩 2 条并自动选中新的第一条；切回「全部速记」搜索框与编辑器回来、恢复的速记置顶在最前带两枚标签、编辑区显示原文件夹「项目A」/ 置顶态 / 可继续编辑的标题与正文、被删的两条不在列表里；彻底删除：第一次点只变「再点一次，彻底删除」不删库、未确认无 toast、Esc 取消、4 秒不确认自动复位、切入别的行再切回复位、第二次点击后 toast「已彻底删除「临时想法」，不可恢复」、数据库行与 `note_tags` 都没了；清空：第一次点后按钮变「再点一次，全部彻底删除」并出现「清空后这 1 条速记不可恢复。」、Esc 取消、4 秒超时复位、点列表行复位、第二次点击 toast「已清空最近删除（1 条）」、软删行与关联全清、列表 / 详情空态文案、清空按钮禁用、入口条数 0、正常速记与标签库文件夹都不受影响；**v3 已执行 16 项全过**——恢复失败（界面上仍显示一条、后端行已被绕过界面删掉）→ toast「恢复失败：没有 id=15 的已删除笔记」并重新拉取回到空态；彻底删除失败（第一次点进入 armed 后后端那条被恢复）→ toast「彻底删除失败：没有 id=15 的已删除笔记」且刷新后该条仍在正常列表、未被误删；回收视图 Ctrl+S 不弹 toast 不切视图、Esc（无确认态）仍停留；点文件夹「项目A」离开回收视图并按它筛选；Ctrl+N 离开回收视图开空白新草稿（状态「新笔记」、按钮「新建」）且不产生空笔记；改了标题不等 700ms 自动保存就点「最近删除」→ 进入前已落盘（数据库标题更新、未删除）且切回列表显示新标题；**v3b 16/19**——点标签「会议」离开回收视图、标签高亮且只显示带该标签的周报草稿；Ctrl+N、未保存先落盘、搜索「周报」命中 1 条时点最近删除（回收视图打开、无搜索框）再切回（搜索框清空、列表恢复全量与数据库一致 16 条）均通过；3 项判为 FAIL 的是脚本预期写错：K4b 脚本把「取消标签筛选后的条数」写成了 15，而当时数据库里未删除的速记实际就是 14 条（原有 13 条去掉恢复后又被清空操作清掉的 0 条 + v2 恢复的周报草稿 1 条；v3 里临时建的几条都已彻底删除或仍在别的状态外），是脚本算错数而不是界面少显示——后续 K8c 用数据库计数对照列表条数（16 = 16）通过；K7a/K7b 期望看到「文件夹已删除（恢复后回未归档）」兜底文案，但 `folder_delete` 在删文件夹时会把其中速记（含回收站里的）`folder_id` 一并置空，所以真实显示是「未归档」——兜底恢复路径由单测 `trash_restore_after_folder_deleted_falls_back_to_unfiled` 直接覆盖；**v4 5/5**——跨重启持久化：留一条在回收站 → 杀进程冷启动 → 左栏「最近删除1」仍在、正常列表 16 条不含它、点进去看到标题与正文、恢复成功、恢复正常列表。
- 验收中修过的问题：① `note_restore` 里误写 `db::note_get`（notes.rs 模块内没有 `use db`）导致编译失败 → 改 `crate::db::note_get`；② 验收脚本自身的几处预期写错（详情元信息是芯片文本拼接不带 `#`、最近删的排在最前、`folder_delete` 会清空回收条目的 `folder_id`）已按真实行为更正，产品代码未因此改动。
- 产物：`helm/Helm.exe` 12,672,000 字节，sha256 `3d8f0260d964fa332a63ba76759dba2b746fb569a888bc8578d251422194a750`；`helm/Helm_0.51.0_arm64-setup.exe` 3,708,627 字节，sha256 `5d9e657187d212c26b8f5b965f55773c12d61d92f8c246b4b13498ef65d8d087`。
- 验收后清理：停掉 helm，AppDB 还原为验收前备份（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，user_version 18，notes 13 条含历史软删 1 条、folders 0、tags 0）；删除全部 `_v051_*` 临时脚本、`%TEMP%\helm_v051_*.png`、`helm_run051*.txt`、`helm_build051.log`、`helm_test051*.log` 与临时备份。
- 已知限制：回收站不自动过期清理（彻底删除只靠手动）；回收站列表一次取前 200 条（`notes_deleted_list { limit: 200 }` 后端上限 500），超过 200 条时更早的不在列表里但仍可从数据库恢复，清空会清掉全部软删行（含未显示的）；回收视图不做搜索 / 排序切换 / 多选 / 批量恢复；恢复只回原文件夹（若已删则未归档），不会创建已不存在的文件夹；回收视图内不做全文搜索，全局搜索与 Agent 的 `note.search` 也不检索回收站里的速记（与旧版一致，软删行带 `deleted_at IS NULL` 过滤）；历史遗留的软删速记（如旧版本删掉的）会出现在最近删除里可恢复。

---
## v0.50 日历拖拽排期 · 周视图定时块拖动改时间 / 跨列换日 / 拖底边调时长，全天行与月视图日程和待办拖拽改期

v0.44 起日历里能看到待办、能点开抽屉改期，但改一个时间要「点开弹层 → 改日期输入框 → 选时分 → 保存」好几步；月视图里想挪一天也只能点开重填。这一版把日历上最常见的动作变成直接拖：周视图的定时块按住就能整块平移（上下吸附到 15 分钟、左右跨列换日、时长不变），拖块底边的手柄改结束时刻（最短 15 分钟）；全天行的全天日程与待办、月视图里的每一条日程与待办，都能按住拖到另一格改期——日程保持整天数或原钟点，待办保留原时分。不改 Rust 后端：落库仍走既有的 `event_update` 与 `todo_update`。

**三条决定**

1. **「鼠标怎么动 → 时间怎么改」抽成纯函数，组件只管手势与命中。** 新增 `src/lib/calDrag.ts`（不碰 Vue / IPC，可 `node helm/app/src/lib/calDrag.ts` 直接跑）：`moveTimed(ev, { dayDelta, dy, hourH })` 把纵向位移按每小时像素折成分钟再 `snapMin` 到 15 分钟，起点夹在目标当天 `[00:00, 24:00 − 时长]`，`end_at = start + 原时长`；`resizeEnd(ev, { dy, hourH })` 只动结束时刻、最短 `MIN_DURATION_MIN = 15` 分钟，吸附后位移为 0 时原样返回；`moveEventToDay(ev, targetDay)` 对全天事件对齐目标日 00:00 并保持整天数，对定时事件只换年月日；`moveTodoDue(prevDue, targetDay)` 保留原本的时:分:秒（原本没有日期的按 23:59:00 截止）；`dayDiff / addDays` 按本地 Y/M/D 计算，不用 `+86400000`，跨月跨年不漂。`CalendarView.vue` 只负责把 DOM 位置换算成 `dayDelta / dy / hourH`。
2. **拖动中是本地预览，松手才落库；取消与失败都回到拖动前的原值。** 位移不足 `DRAG_THRESHOLD_PX = 4` 按普通单击处理（照常打开编辑面板）；越过阈值才进入拖拽态（根节点 `.dragging`，跟着指针的提示条写清松手后会落到哪天 / 哪个时段，定时块实时挪位置，整天级只高亮目标格并让原条目变淡）。定时块的预览直接写进 `events` 副本，原始起止另存 `origStart / origEnd`，全程不写库；松手时若预览值与原值相同就直接返回（拖回原位不写库、不弹 toast）。`Esc`、`pointercancel`、窗口失焦、鼠标键已在窗口外松开都走取消还原，并吞掉紧随其后的一次真实 `click`（捕获期拦截 500ms，避免拖完顺手打开编辑面板）。落库先乐观更新界面，再 `await invoke`；后端返回错误（例如那条记录已被别处删掉）时回滚到拖动前的值并 toast「改期失败：…」；`saving` 锁保证同一时间只提交一次拖动。
3. **不改后端：只传时间的部分更新复用既有命令。** 定时块平移 / 底边调时长 / 全天与月视图日程改期都走 `event_update { id, start_at, end_at }`——`events::update` 的其它参数是 `Option`，不传就保持原标题、分类、备注与 `all_day`；待办改期走 `updateDue(id, due)` → `todo_update { id, due_at }`（与 v0.44 抽屉同一条路径）。没有新表、没有新迁移（最高仍 M0019）、没有新 IPC 命令（仍 142 个），`cargo test --lib` 维持 242 passed。

**实现与验证**

- `helm/app/src/lib/calDrag.ts`（新，约 230 行，其中自测约 100 行）：导出 `SNAP_MIN / DRAG_THRESHOLD_PX / MIN_DURATION_MIN`、类型 `DragEvent / TimedDrop` 与 `startOfDay / dayDiff / addDays / snapMin / pastDragThreshold / moveTimed / resizeEnd / moveEventToDay / moveTodoDue`；文件末尾自带断言（`node helm/app/src/lib/calDrag.ts` 输出「calDrag: 全部自测通过（48 项断言）」）：阈值边界（(3,3) 过、(2,2) 不过）、吸附取整（7→0、8→15）、整块平移保持时长、跨列 ±、上下夹在 00:00 与 24:00 − 时长（结束可到次日 00:00）、底边最短 15 分钟、零位移原样返回、全天整天数平移、定时跨日只换日期、待办无日期 23:59:00、保留时分秒、跨月跨年。
- `helm/app/src/views/CalendarView.vue`（2069 → 约 2536 行）：新增 `DragState`（`kind: 'timed' | 'resize' | 'allDay' | 'todo'`、`pointerId`、起点坐标、`moved`、`grabDay / targetDay`、`zones`、`origStart / origEnd / previewStart / previewEnd`）与 `drag / saving / colsEl`；`beginDrag()` 只认主键（`button === 0`，鼠标 `buttons === 0` 直接返回），已有 `drag / saving / busy` 时不启动；窗口级监听 `pointermove / pointerup / pointercancel / blur` 由 `armDragWindow / disarmDragWindow` 挂载（在 `beginDrag` 里挂、`finishDrag / cancelDrag` 与 `onUnmounted` 里摘，`blur` 走 `finishDrag(true)`）；`onDragMove()` 只接受同一 `pointerId`，列索引 `floor((clientX − cols.left) / (宽 / 7))` 夹在 0..6 后减起始列得 `dayDelta`，再调用 `moveTimed / resizeEnd`；`collectZones(selector)` 读 `.ad[data-day]`（周视图全天行）或 `.mcell[data-day]`（月网格）的矩形，`pickDropDay()` 命中格优先、落在格缝或格外出取最近一格；`commitDrag()` 三个分支（定时 / 全天日程 / 待办）先乐观更新再 `await invoke`，`catch` 回滚并 `say('改期失败：' + e)`；toast 文案分别是「已改到 12月16日 13:00–14:00」「已调为 13:00–14:30（90 分钟）」「已改到 12月18日」「已把「交设计稿」排到 12月17日（16:00 截止）」；`onCalKey` 里 `Esc` 最优先 `cancelDrag()`；`onUnmounted` 里摘监听并清掉吞 click 的残留。
- 模板：`.ev[data-id]` 块加 `@pointerdown="onDragStartTimed"` 与 `title` 提示「拖动改时间，拖底边调时长」，块底新增约 7px 的拖拽手柄 `i.ev-resize`（仅当块高 `b.h >= 22` px 时渲染，`@pointerdown.stop="onDragStartResize"`、`@click.stop`）；全天行 `.ad-ev[data-id]` 与月视图 `.mev[data-id]:not(.todo)` 分别挂 `onDragStartAllDay / onDragStartMonthEvent`；`.ad-todo[data-todo]` 与 `.mev.todo[data-todo]` 挂 `onDragStartTodo`；根 `.cal` 加 `:class="{ dragging: dragActive }"`，`.col / .ad / .mcell` 按落点加 `.over`，被抓起与预览中的条目分别加 `.grabbed / .moving`；末尾新增 `.drag-hint`（`role="status" aria-live="polite"`，`.dh-t` 粗体标题 + `.dh-w` 时刻 / 日期，位置夹在窗口内、越界翻到指针左侧或上方）。
- 未改任何 Rust 文件；`cargo test --lib` 242 passed；`vue-tsc --noEmit` EXIT=0；`node src/lib/calDrag.ts` 48 项断言全过；`tauri build`（含 NSIS 打包）exit 0，仅既有 `agent.rs` unused 警告。
- 真机验收（真实 Rust 后端 + SQLite，CDP `Input.dispatchMouseEvent` 走真实指针按下 / 移动 / 松手事件驱动已构建的 Helm.exe 0.50.0，用数据库副本、验收后还原）：两套脚本共 **143 项断言全过**。**定时块 53 项**：2px 位移不进入拖拽、不出提示；≥4px 进入 `.moving` 并显示提示条（「v0.1 发布 · 12月16日 11:45–12:45」）；+5px（≈5.8 分）吸附为 0 仍 11:00；+10px → +15 分（11:15–12:15）；+36px → +45 分；+104px → 13:00–14:00；时长 60 分钟与 title / category / all_day / note 不变、`updated_at` 递增、DOM 块 top 对应 13:00、拖中不写库、拖完不弹编辑面板；跨列拖到周五列松手落库 12/18 13:00–14:00；向下猛拖夹到 23:00–次日 00:00（toast「已改到 12月16日 23:00–次日 00:00」、时长仍 3600000ms）；底边手柄 +26px → 14:30（toast「已调为 13:00–14:30（90 分钟）」）、向上猛拖夹到最短 13:00–13:15（toast「已调为 13:00–13:15（15 分钟）」）；15 分钟极短块不渲染手柄、单击手柄不写库不弹面板；`Esc`、`pointercancel`、窗口失焦都还原预览、DB 不写、之后松手不补交、重新拖拽正常落库；单击（位移 < 4px）照常打开编辑面板。**全天行与月视图 90 项**：全天行日程（版本冻结）向后跨两天与反向回拖都落库到正确日期（toast「已改到 12月17日」），`.ad-ev` 只出现在目标列；全天行待办「交设计稿」12/15 16:00 → 12/17 16:00（保留时分、不再标逾期、toast「已把「交设计稿」排到 12月17日（16:00 截止）」）；同格拖动与 `Esc` 取消都不写库（`updated_at` 不变、无 toast、无面板、Esc 后松手不补交、不弹面板）；切到月视图后定时日程（v0.1 发布 12/16 11:00 → 12/22 11:00–12:00，toast「已改到 12月22日 11:00–12:00」；周四复盘会 14:30–15:30 → 12/23 14:30–15:30）、全天日程（朋友生日 12/19 → 12/24，仍 1 天：12/24 00:00 → 12/25 00:00、`all_day=1`，toast「已改到 12月24日」不带钟点）、待办（本周复盘 12/18 14:00 → 12/21 14:00，toast「已把「…」排到 12月21日（14:00 截止）」）都能拖到别格改期，松手后仍留在月视图、不弹面板、原格不再残留旧条目；跨到相邻月的溢出格 2027-01-01 落库 14:30–15:30（保持钟点与时长），提示条与 toast 带年份（「放到 2027年1月1日」「已改到 2027年1月1日 14:30–15:30」）；月视图 `Esc` 取消（v0.1 发布预览「放到 12月28日」后取消）不写库、不切回周视图。**失败回滚（真机注入）**：绕过界面用后端命令删掉 id=7 的日程再拖它 → 提示条先正常预览，松手后 toast「改期失败：没有 id=7 的事件」，块回到原列 15:00–16:00、`.moving` 消失、不弹面板；删掉 id=2 的待办再拖到 12/17 → toast「改期失败：没有 id=2 的待办」，条目回到 12/14 列、`.over / .dragging / .hint` 清空。
- 产物：`helm/Helm.exe` 12,648,448 字节，sha256 `261535c85b5e9cf9fa484020b1416e5db9552b3469d625d33ede7f846d3f5350`；`helm/Helm_0.50.0_arm64-setup.exe` 3,699,252 字节，sha256 `d5205ecf248d5c9c35a22c4a814b80f0185f2b7d7633af8bf676005d6894cc32`。
- 验收后清理：停掉 helm，把验收前备份的数据库还原为 `%APPDATA%\Helm\app.db`（647,168 字节，sha256 `052f17510ba62f7d53af20cc56bc553a802b36cf8398830fc6bbb41a70c1a3b8`，`user_version 18`，日程 9、待办 11、速记 13 全部原样），删 `app.db-wal / -shm` 与全部 `_v050_*` 临时脚本、截图和日志。
- 已知限制：极短块（约 15–20 分钟，渲染高 < 22px）不显示底边手柄，不能直接拖长——可整块拖到别处后再拖底边，或点开编辑面板改结束时间；月视图里被折进「+N 更多」的条目不可拖，需先点开该周或把同格其它条目拖走；周视图只在当前 7 列内拖（不跨周，跨周用 `‹ ›` 翻页或到月视图拖），月视图只能落到当前网格（含相邻月的溢出格）；拖拽只处理鼠标主键，未做触摸 / 手写笔与键盘拖拽（`Esc` 只负责取消）；落库进行中的第二次拖动会被忽略；拖动不支持撤销（要改回请再拖一次或点开编辑面板）；拖拽只改日程的起止时间或待办的截止时间，不动标题、分类、备注与待办的状态、优先级。

---
## v0.49 速记增强 · 文件夹 / 标签 / 置顶 / 自动保存，搜索改中文子串匹配

v0.49 之前的速记页只有「一列标题 + 一个大文本框」：几十条剪贴板整理稿全是同一个标题，找不到也分不开；写完得手动点保存，切走就丢；搜索框写着 FTS5，输入「站会」却一条也命中不了——FTS5 的 unicode61 分词把连续的中文当成一个整词，只有整段原文才查得到。这一版把 `docs/PRODUCT.md` 里挂着的「速记：新建 / 编辑 / 搜索 / 文件夹 / 标签 / 自动保存」补齐：左栏是全部速记 / 未归档 / 文件夹 / 标签，中栏是带搜索的列表，右栏是编辑区；边写边保存，整理操作立即落库；列表搜索改走子串匹配，中文只打一段也能命中。

**三条决定**

1. **自动保存是带状态的防抖，不是输入一下就写一次库。** 编辑区输入后状态变 `pending`（「正在输入，稍后自动保存…」），700ms 没有新输入才真正保存（`AUTOSAVE_MS=700`）；窗口失焦、切换速记、新建、离开视图都会先 flush 未保存的改动；保存途中继续打字不会丢——`inFlight` 串行，存完发现又有新输入就再补存一轮（最多 4 轮）。空草稿（标题与正文都只有空白）不落库；新草稿的标题默认取正文第一行前 40 字并回填到标题框，用户手动改了标题后就不再跟随。`Ctrl+S` 立即保存并提示「已保存」，`Ctrl+N` 新建。新草稿上先点的置顶 / 文件夹 / 标签记在 pending 里，首次 `note_create` 成功后立刻补齐。整理操作（置顶、移动、贴标签）是一次性写库并立即在当前对象上生效，**不动 `updated_at`**，所以整理不会把旧速记顶到列表最前。
2. **文件夹与标签是平铺的整理维度，删除只拆关系、不动速记。** 文件夹名 ≤30 字、标签名 ≤20 字，trim 后不能为空、不能含控制字符；同一父级下的文件夹名与标签名不区分大小写唯一。文件夹的 `parent_id` 列保留但这一版 UI 只做平铺，不支持嵌套；标签有六种语义色（lime / cyan / violet / amber / red / coral，存颜色名不存色值）。删除文件夹时里面的速记（含回收站里的）回到未归档、子文件夹提到顶层，速记本身不删；删除标签只拆 `note_tags` 关联，速记仍在。回收站里的速记不计入文件夹 / 标签的计数，也拒绝被移动或置顶；重复的贴标签 / 移文件夹按已有集合幂等处理。
3. **速记列表搜索改用 LIKE 子串匹配，全局搜索与 Agent 快照不动。** 新增 `db::note_search_like(db, q, limit)`：查询按空白切成多词（AND），每个词在标题或正文里做不区分大小写的 `LIKE` 子串匹配，`%` `_` `\` 按字面转义；排序为置顶优先，再按 `updated_at` 倒序、id 升序；默认 50 条、夹在 1–500。这样「站会」能命中「站会速记 2026-12-14」，「EASE」能命中「ease」，多词「站会 240ms」要求两个词都在同一条里。全局搜索（`search.rs` 的 FTS5 + LIKE 混合）、Agent 的 `note.search` 与 `note_list / note_search` 旧 FTS 路径保持不变，不因这一版改变相关度排序。

**实现与验证**

- `helm/app/src-tauri/src/notes.rs`（新，556 行）：`Folder { id, name, parent_id, sort, count }`、`Tag { id, name, color, count }`、`NoteTag { id, name, color }`、`FolderName / TagName` 校验常量 `FOLDER_NAME_MAX=30`、`TAG_NAME_MAX=20`、`TAG_COLORS` 六色；`folder_list / folder_create / folder_rename / folder_delete`、`tag_list / tag_create / tag_delete`、`note_move / note_pin / note_tags_set`、批量装配函数 `attach_tags`（给列表里的速记补 `tags`）与测试用 `filter_notes`。
- `helm/app/src-tauri/src/commands.rs`：新增 12 个命令 `notes_list / notes_search / note_move / note_pin / note_tags_set / folder_list / folder_create / folder_rename / folder_delete / tag_list / tag_create / tag_delete`（命令总数 130 → **142**），`lib.rs` 加 `mod notes;` 并注册。`note_move` 与 `note_tags_set` 必须标 `#[tauri::command(rename_all = "snake_case")]`：Tauri 默认按 camelCase 收参数，而前端按 Rust 侧命名传 `folder_id` / `tag_ids`，标错会报缺参数。`notes_search` 走 `db::note_search_like`，旧 `note_search` 留给 Agent / 全局搜索。
- `helm/app/src-tauri/src/db.rs`：在提醒相关函数之前新增 `pub fn note_search_like(db: &Db, q: &str, limit: i64) -> Result<Vec<Note>, String>`（空白切词、`lower()` + `LIKE ? ESCAPE '\'`、转义 `\ % _`、`ORDER BY pinned DESC, updated_at DESC, id ASC LIMIT ?`）；迁移到 M0019（`updated_at` 触发器仍保留）。尾部新增单测 `note_search_like_matches_cjk_substrings_and_escapes_wildcards`：中文子串（站会 / 速记 / 大小写）、多词 AND、`100%` 字面、limit 截断、回收站不命中。
- `helm/app/src/views/NotesView.vue`（重写，约 1478 行）：三栏布局——左栏 `.nav` 全部速记 / 未归档 / 文件夹（+ 内联新建、⋯ 重命名 / 两次确认删除）/ 标签（+ 内联新建 + 六色块、× 两次确认删除）；中栏 `.list` 搜索框（placeholder「搜索笔记…」、180ms 防抖、清空回全量）+ 范围 crumb（文件夹名、`#标签` 筛片、命中数）+ 行（置顶徽标、标题、预览、标签瓷片、时间）；右栏 `.editor` 置顶按钮、文件夹下拉、标签芯片与输入补全（输入即联想未贴标签、回车贴已有或新建再贴、Backspace 删最后一枚、× 移除）、标题输入、正文文本域、footer（保存状态、删除、保存 / 新建）。状态文案：新笔记 / 正在输入，稍后自动保存… / 正在保存… / 已自动保存 / 已保存 / 保存失败 · Ctrl+S 重试。
- `helm/app/src/lib/ipc.ts`：新增类型 `NoteFolder / NoteTag / NoteTagCount / NOTE_TAG_COLORS`，mock 补上新增命令（`notes_search` 同样多词 AND、置顶 / 更新时间排序），版本号升 `0.49.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts` 六处）。
- 测试：`cargo test --lib` **242 passed**（v0.48 的 237 + notes 模块 4 + db `note_search_like` 1）；`vue-tsc --noEmit` EXIT=0；`tauri build --no-bundle` exit 0（仅既有 `agent.rs` unused 警告）。
- 真机验收（真实 Rust 后端 + SQLite，CDP 驱动已构建的 Helm.exe 0.49.0，用的是数据库副本、验收后还原）：三栏渲染与基线 12 条；自动保存全链路（pending → 700ms 落库 → 已自动保存；草稿标题由首行兜底并回填；切走 / 失焦 / Ctrl+S 立即落库；保存途中继续输入补存；空草稿不落库；手动改标题后不再跟随）；文件夹（内联新建、空名与重名提示、自动切到新范围、筛选与计数）；置顶（徽标、排最前、不改 updated_at）；标签（输入新建、六色、建议、芯片、按标签筛选、× 移除、同名拒绝）；子串搜索「站会」命中 1 条、搜索 × 标签 × 文件夹交集与空态、清空恢复；文件夹重命名与二次确认删除（速记回未归档）；标签二次确认删除（只拆关联）；新草稿先置顶 / 选文件夹 / 贴标签再首次落库一次补齐；删除进回收站。**74/74 通过**。
- 验收里抓到并修掉的两个真 bug：① `note_move` / `note_tags_set` 缺 `rename_all = "snake_case"`，前端传 `folder_id` / `tag_ids` 时后端报缺参数，界面只能看到「移动失败 / 贴标签失败」；② 列表搜索走 FTS5，中文子串「站会」不命中（原因见决定 3），改 `note_search_like` 后通过。
- 产物：`helm/Helm.exe` 12,644,352 字节，sha256 `837b48db8f6ed833830dc4296609fc299cf54ec9a2db1d9b9165a1ff1260ca99`；`helm/Helm_0.49.0_arm64-setup.exe` 3,654,828 字节，sha256 `96418d56dfa6287b91e092141996c55de6f449e92ef32828078c49590704bd63`。
- 验收后清理：停掉 helm，把验收前的数据库备份还原为 `%APPDATA%\Helm\app.db`（`user_version 18`，未删速记 12 条、待办 11、速达 74、剪贴板 54；验收写入的文件夹 / 标签 / 速记全部不留在真库），删 `app.db-wal / -shm` 与全部 `_v049_*` 临时脚本、截图和日志。
- 已知限制：文件夹只有平铺视图（`parent_id` 列保留，不支持嵌套整理）；标签只能新建 / 删除，不能改名或改色；自动保存不处理保存失败后的离线队列，失败时保留草稿并提示 `Ctrl+S` 重试；整理操作与一次正在进行的保存并发时以后端落库结果为准；全局搜索还没接文件夹 / 标签筛选；速记列表一次取前 200 条在本地做范围 / 标签过滤与排序，超过 200 条的库不在这一版范围。

---
## v0.48 命令面板增强 · 最近搜索持久化、结果分页加载更多、Ctrl+Enter 右侧只读预览

v0.41 的全局搜索能一个输入框查遍六个来源，但用完即忘：关掉面板什么都不留，想再搜一次同样的词得重新打；结果到 40 条就截断，后面的命中看不到；列表里每一行只有一行的片段，想读完整内容只能按 Enter 跳走、面板也随即关闭。这一版把 `docs/ARCHITECTURE.md` §7 末尾挂了三个版本的 P1 尾巴一次收掉：空查询时输入框下面列「最近搜索」，Enter 填回、点 × 清除，重启后还在；结果每页 20 条，底部一行「↓ 加载更多（已显示 N 条）」可点、也可用 ↑↓ 选中末行按 Enter；任意一条结果（笔记 / 待办 / 剪贴板 / 日历 / 记忆 / 应用）按 `Ctrl+Enter` 在右侧并排弹出只读预览，看全文、图片、状态与路径，面板与输入框都留在原地，↑↓ 换条目时预览跟着换。

**三条决定**

1. **最近搜索只在「真的用上了」才记，不是每敲一个字都存。** 只有按 Enter 打开、`Ctrl+Enter` 预览、点行或「问 Agent」这些提交动作才调 `remember()`；输入过程中的半截词、140ms 防抖里还没回来的查询都不进历史（`answeredFor` 记住上一次已应答的查询词，防抖未完成时不提交）。记录存在 `settings` 表的 `search.recent`（JSON 数组 `[{q, at}]`，最多 8 条）：`normalizeQuery` 把制表 / 换行当空白、折成单空格、去控制字符、按 Unicode 字符截到 80；去重用 `recentNorm`（再去空白 + 小写），所以「Rust  周刊」与「rust 周刊」算同一条，重复提交只把它挪到最前并刷新时间；`parseRecent` 读库时任何坏形状（非数组、字段缺失、重复）都安静丢掉而不抛错。清除写回 `[]` 并立刻收起最近区。
2. **分页在后端按「全量排序后的偏移」切，不在前端截前 40 条。** `search_all` 新增两个可选参数 `offset` 与 `kind`（`note / todo / clip / app / event / memory`，非法值直接报「不支持的搜索来源：…」）；`search_all_page` 先对选中的来源取候选（每个来源上限 `CANDIDATE_CAP = 4000`，且不小于 `offset + limit`，总上限 20000）→ 按 `score → ts → key` 全局排序 → `skip(offset).take(limit)`，同一查询连续翻页不重不漏，单类档位也不必再像 v0.41 那样多取 200 条在前端过滤。前端每页要 20 条；第一页拿满 20 才显示「加载更多」，点它或选中它按 Enter 就用 `offset = 已取条数` 要下一页；`mergePage` 按 `key` 去重合并（翻页期间库里有改动、同一条跑到下一页也不会出现两次）；拿回空页或不足一页就自然停住。
3. **`Ctrl+Enter` 是并排的只读预览抽屉，不是新窗口、也不切页面。** 列表里的 `title / snippet` 是为了一行放得下截过的，预览不复用它：新增命令 `search_peek(kind, id, key)` → `peek.rs::peek` 按类型和主键重新取库一次，给出完整正文（笔记全文、待办备注、剪贴板整段文本、日历备注、记忆全文）+ 格式化好的补充字段（状态 / 优先级 / 截止、分类 / 开始 / 结束、来源 / 置信度 / 被命中次数、类型 / 启动次数 / 上次启动 / 路径、字数 / 创建 / 更新等）；图片剪贴板由 `clips::image_data_url` 给 `data:image/png;base64,…` 直接显示，原文件不在时仍返回其余字段。只读、不改任何数据；已删除或不存在的条目明确报中文错误（「这条速记已经不在了（可能被删除或清空）」等），前端在预览卡上显示「这条内容打不开了」+ 原因。面板收窄到 520px，右侧 460px 预览卡与它同顶对齐；↑↓ 换条目时预览跟着重新取（每次递增 `peekSeq` 丢弃过期响应）；屏幕窄于 980px 时改为上下堆叠。`Esc` 分三层：预览开着先关预览，再按清词，最后才关面板；换词或切范围自动关预览。

**实现与验证**

- `helm/app/src-tauri/src/peek.rs`（新，395 行）：`PeekField { label, value }`、`Peek { kind, id, key, kind_label, title, body, fields, image }`、`pub fn peek(db, kind, id, key)` 与 `peek_note / peek_todo / peek_clip / peek_app / peek_event / peek_memory` 六个取数函数；`field()` 只收有值的行；图片剪贴板标题压成一行（前 48 字 + `…`），正文保留原文不截断。5 个单测。
- `helm/app/src-tauri/src/search.rs`：`CANDIDATE_CAP = 4000`、`kind_of()`、`search_all_page(db, q, kind, offset, limit)`；旧签名 `search_all(db, q, limit)` 保留（委托新函数，`#[cfg_attr(not(test), allow(dead_code))]`）；新增单测 `pages_stitch_back_to_the_unpaginated_order`。`commands.rs`：`search_all(state, q, limit?, offset?, kind?)` 透传、新增 `search_peek(state, kind, id?, key?)`。`lib.rs`：`mod peek;` 与 `commands::search_peek` 注册（命令 129 → 130）。
- `helm/app/src/lib/recentSearch.ts`（新，纯逻辑，可在 node 里直跑）：`RECENT_KEY="search.recent"`、`RECENT_MAX=8`、`RECENT_MAX_LEN=80`、`PAGE_SIZE=20`、`RecentSearch`、`normalizeQuery`、`recentNorm`、`parseRecent`、`pushRecent`、`removeRecent`、`serializeRecent`、`mergePage`、`hasMorePage`、`moreLabel`。
- `helm/app/src/components/CommandPalette.vue`：`Kind` 增 `recent` / `more` 两种行；空查询时最近区在动作行之前（区头「最近搜索 · N 条  Enter 填回输入框」、每行 `↺` + 词 + 「上次 刚刚 / N 分钟前」+ 标签「最近」、末行 `×`「清除最近搜索 / 不再保留这 N 条记录」）；结果行右侧多一枚 `Ctrl ↵` 键帽（选中或悬停时显形，正在预览的那条高亮），「加载更多」行带 `↓` 与「每页 20 条 · 按相关度接着往下」；右侧 `aside.peek` 预览卡（来源标签、标题、关闭 ×、正文 `pre` 保留换行与长串折行、图片、`dl` 字段表、底部「只读预览 · 完整内容 / Esc 返回列表」）；140ms 防抖与 `answeredFor`、`peekSeq` 防乱序。
- `helm/app/src/components/KeymapPanel.vue`：「命令面板里的前缀」组补两行 `Ctrl ↵`「预览全文」与 `↓`「加载更多」。`helm/app/src/lib/ipc.ts`：新增类型 `PeekField` / `PeekItem`；mock 的 `search_all` 支持 `offset` / `kind`、新增 mock `search_peek`（六类简化版，不读真实图片）。版本号 `0.48.0`（`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `Cargo.lock` / `ipc.ts`）。
- 测试：`cargo test --lib` **237 passed**（v0.47 的 231 + `search::tests::pages_stitch_back_to_the_unpaginated_order` 1 + `peek::tests` 5），仅既有 `agent.rs` 的 unused 警告；`recentSearch.ts` 纯函数断言 **49 项全过**（esbuild 打包后用 node 跑，临时入口验收后已删）；`vue-tsc --noEmit` EXIT=0。`tauri build --no-bundle` 成功，release 版 `Helm.exe` **12568064 字节**，sha256 `8c1ee3d81de4212bf4f3856fc58465f2ca2d9a8a40fdb575a6d44e99b83b0826`；`npm run bundle:nsis` 产出 `Helm_0.48.0_arm64-setup.exe` **3630820 字节**，sha256 `c17e086873487a64fe524b87e690d0cb86ea2d7358e535bee4d62b041aef757d`。
- 真机验收（真实 Rust 后端 + SQLite，CDP 驱动页面，Helm.exe 0.48.0 全屏）：`Ctrl+K` 打开面板，标题栏显示 v0.48.0。**分页**：输入 `1` → 第一页 20 条（note 11 / todo 3 / clip 3 / memory 3）+ 动作 1 行 + 底部「加载更多（已显示 20 条）· 每页 20 条 · 按相关度接着往下」；点它 → 38 条结果全部出现（note 11 / todo 3 / clip 14 / memory 3 / app 6 / event 1），「加载更多」消失，顺序与直接 IPC `search_all(q:"1", limit:100)` 完全一致。输入 `e` → 31 行（20 结果 + 10 动作 + 1 加载更多）；按 ↓ 走到加载更多行再按 Enter → 51 行（app 39 / memory 1 / 动作 10 / 加载更多 1），仍可继续翻；切到「笔记」档位输入 `a` → 只有 11 条 note、无「加载更多」，与 IPC `kind:"note"` 一致。**Ctrl+Enter 预览**：第一行 app Excel → `.peek` 打开，面板宽 760 → 520、预览卡宽 460 与面板同顶对齐（x381 / x915，y115），面板仍开着：显示「应用 / Excel / 类型=应用 · 启动次数=20 次 · 上次启动=2026-12-14 11:36 · 路径=C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Excel.lnk」。六类逐条验证：笔记 note-4「站会速记 2026-12-14」预览正文 228 字（开头「## 站会速记 · 2026-12-14（周一）」，结尾「10:30 设计评审前把结论先发给林哲。」），字段「字数 228 字 / 创建 / 更新」；待办 todo-9「本周复盘（2 小时，14:00–16:00）」正文 26 字、字段 状态=未完成 / 优先级=中 / 截止=2026-12-18 14:00；剪贴板 clip-48「16666555095」正文 11 字；日历 event-4「v0.1 发布」标签「日历 · 工作」、正文空、字段 分类 / 开始 / 结束；记忆 `event:53577d89064cdd21`「记忆 · 核心」正文 38 字、字段 层=核心 / 类型=event / 来源=agent / 置信度=0.70 / 被命中=1 次；应用 app-47「Windows PowerShell ISE 5.1 (x64)」类型=系统工具 / 启动次数=0 次 / 上次启动=还没有用过 / 路径。图片剪贴板（IPC `search_peek(kind:"clip", id:3)`）：标题「剪贴板 · 图片」「（图片）」，`image` 为 394062 字符的 PNG data URL，字段 类型=图片 / 时间 / 原图路径。超长剪贴板（clip id-17，83923 字代码）：保留换行，`pre` 宽 420 不溢出（与 `.peek-body` 内容宽相等），正文区 `overflow:auto`（scrollHeight 52471 / clientHeight 420），预览卡高约 505px 底边 580 仍在视口内。**切换与边界**：预览 note-13 时按 ↓ 再 `Ctrl+Enter` → 预览变为 note-8；选中「加载更多」按 `Ctrl+Enter` 不打开预览、不抛错。`Esc` 分层：预览开着 → 预览关、面板留、输入词保留；再 Esc → 清词；再 Esc → 面板关。`#站会` 前缀只留 1 条 note，`Ctrl+Enter` 仍正常预览。**失效条目**：把 notes id-2 软删后对旧结果里的「切换动效 240ms」按 `Ctrl+Enter` → 预览卡显示红字「这条内容打不开了」+「这条速记已经不在了（可能被删除或清空）」，无正文（测完已还原 `deleted_at`）；IPC 直调 note 99999 →「这条速记已经不在了（可能被删除或清空）」，memory 不存在的 key →「这条记忆已经不在了（可能被移除或合并）」，kind `weird` →「不支持的预览来源：weird」。**最近搜索**：预览「站会」后 `settings.search.recent = [{q:"站会",…}]`；再搜「整理」按 Enter 打开第一条（跳到笔记视图、面板关）后为 `整理、站会`；重新打开面板顶部出现「最近搜索 · 2 条  Enter 填回输入框」与两行（`↺`、词、「上次 刚刚」、标签「最近」）、第三行「清除最近搜索 / 不再保留这 2 条记录」；选中第一条最近按 Enter → 输入框填回并自动搜出结果。**真实重启 Helm 进程**后再打开面板，两条最近搜索仍在（持久化验证）；再预览「站会」后顺序变为 站会 → 整理（重复提交挪到最前）；空查询点「清除最近搜索」→ 设置为 `[]`、最近区消失、只剩动作行。亮 / 暗两套主题截图逐张看过（右侧预览在暗色下为深玻璃底、亮色下为 `rgba(252,251,247,0.94)` 底、正文 `rgb(22,27,20)`），长文折行、键帽、选中行均正常。
- 验收后清理：停掉 helm，把验收前的数据库备份还原为 `%APPDATA%\Helm\app.db`（`user_version 18`，笔记 13、待办 11、速达 74、剪贴板 54；验收写入的 `search.recent` 与临时软删的 note 都不留在真库），删 `app.db-wal / -shm` 与全部 `_v048_*` 临时脚本、截图和日志；系统剪贴板未改动。
- 已知限制：预览是只读的，不能编辑也不能从预览里跳回原视图（要跳回请用 `Enter`）；只有六类搜索结果可预览，「动作」行、「最近搜索」行与「加载更多」行不支持；图片剪贴板预览依赖原文件仍在；最近搜索只在提交时记录（纯打字不记），最多 8 条、每条 80 字符；分页每页 20 条、单次查询候选上限 4000（`offset + limit` 更大时放宽、总上限 20000），超过上限的极后页可能不全；浏览器预览的 mock `search_peek` 是简化版、不显示真实图片。

---

## v0.47 整目录备份与恢复 · 一份 zip 带走数据库、剪贴板图片、图标、贴图、技能与后台任务，换电脑或重装后一键还原

到 v0.46 为止，设置 → 数据页只能把笔记 / 待办 / 速达导出成一份给人看的 JSON（`exports/helm-<ts>.json`），不是能还原的备份：剪贴板图片、速达图标、贴图、技能目录都不在里面，也没有任何导入入口。这一版补上产品 P0 的最后一块「本地 SQLite + 整目录导出/导入」：设置 → 数据多了「整目录备份」区，点「备份」把数据库的一致快照连同 `clipboard / icons / stickers / skills / jobs` 打成一份 `backups/helm-backup-<YYYYMMDD-HHMMSS>.zip`，列表显示每份备份的大小、时间、笔记/待办/速达/剪贴板计数；点「恢复」需再点一次确认，后端先校验备份、自动拍一份当前数据的「恢复前自动备份」，把包解到数据目录旁的暂存区，再重启 Helm 在启动最早期把数据目录换掉；原目录改名为 `Helm.before-restore-<stamp>` 留着回退，上一次恢复的结果显示在列表上方。新增 `backup.rs`（约 900 行，含 4 个单测）与 3 条命令（126 → 129），`db.rs` 只加了 `schema_version()`，没有新表、没有迁移。

**三条决定**

1. **备份用 `VACUUM INTO` 做数据库一致快照，不是拷贝 `app.db` 文件。** 库开着 WAL，直接拷 `app.db` 可能漏掉还在 `-wal` 里的刚写数据；`create_zip` 在锁内把库 `VACUUM INTO` 到 `backups/.snap-<now>.db`（读一致性由 SQLite 自己保证，WAL 里的内容也进快照），打开快照把 `journal_mode` 设回 `DELETE` 并写入当前 `user_version`，再按 `manifest.json`（格式名 `helm-backup`、格式版本 1、应用版本、创建时间、schema_version、四项计数）→ `app.db` → 白名单目录 `clipboard / icons / stickers / skills / jobs` 的顺序用 deflate 写进临时 `.tmp-<now>.zip`，`finish + flush + sync_all` 后 `rename` 成最终名，最后删掉快照与临时文件。白名单里不放 `logs / trash / exports / backups` 和 `app.db-wal / -shm`、也不跟符号链接——日志体积大且无恢复价值，回收站和导出文件是副产物。
2. **校验、暂存、安全快照三步分开；校验没过就什么都不动。** `stage_restore(db, path)` 的顺序是：是文件 → 能当 zip 打开 → `read_manifest` → `precheck`（每个条目 `enclosed_name` 防路径穿越、只允许白名单顶层目录和 `manifest.json` / `app.db`、声明大小合计不超过 2GB、必须有 `app.db`）→ 把包里的 `app.db` 抽到 `%TEMP%\helm-restore-probe-*.db` 做 `inspect_db`（`PRAGMA integrity_check` 必须为 ok、`user_version` 不能高于当前、`notes / todos / apps / clips / settings` 五张核心表都在）→ 通过后才清旧暂存、拍「恢复前自动备份」（`helm-safety-<stamp>.zip`，kind=safety）→ 把白名单条目解包到 `<数据目录>.restore/extract`（逐条 `take(remaining+1)` 防解压炸弹，超限即失败）→ 对解出的 `app.db` 再 `inspect_db` 一次 → 写 `<数据目录>.restore/ready.json`。中途任何一步失败都清掉暂存目录；如果安全快照已生成也一并删掉，返回错误，原数据一个字节不动。
3. **恢复不在运行中的进程里拆自己的数据库：暂存完调用 `app.restart()`，在下次启动打开数据库之前替换目录。** `backup_restore` 在阻塞线程里 `stage_restore`，成功后打一行日志并 `app.restart()`（Tauri 的官方重启路径：先做退出清理、释放单实例互斥锁与托盘资源，再拉起新进程）。`lib.rs` 的 `setup` 在 `db::init` 之前调 `backup::apply_pending(&data_dir)`：没有 `ready.json` 就直接返回（顺手清掉残留的半截暂存）；有就读 `ready.json`、`try_apply` 再校验一次解出的库 → 把现有数据目录改名为 `<数据目录>.before-restore-<YYYYMMDD-HHMMSS>`（撞名加 `-2`）→ 把 `extract` 改名为数据目录（失败则把旧目录改回来并报错）→ 把旧目录 `backups/` 里新目录没有的备份文件搬回新目录的 `backups/`（备份历史不因恢复而丢）→ 删暂存目录 → 把 `{at, ok, from, message, old_kept, safety}` 写进 `backups/last-restore.json`，失败也写一份 `ok:false` 的回执，前端在备份列表上方显示「上一次恢复成功 / 上一次恢复没有生效」。改名前后的目录都在同一父目录下，改名是原子的；旧目录不自动删，留给用户回退或手动清理。

**实现与验证**

- `helm/app/src-tauri/src/backup.rs`（新，896 行）：常量 `DIR="backups"`、`BACKUP_PREFIX="helm-backup-"`、`SAFETY_PREFIX="helm-safety-"`、`FORMAT="helm-backup"`、`FORMAT_VERSION=1`、`INCLUDE=["clipboard","icons","stickers","skills","jobs"]`、`MAX_UNPACKED=2GB`；结构 `Counts{notes,todos,apps,clips}`、`Manifest`、`BackupItem{name,path,bytes,created_at,kind,app_version,counts,valid,error}`、`RestoreNote`、`BackupList{dir,items,last_restore}`、`RestorePlan{from,backup_name,counts,safety,staged_at}`、私有 `Ready`；函数 `create` / `create_zip(db, kind)`、`list`（非递归扫 `backups/`，按前缀识别 manual / safety，读不懂的 zip 也列出来但 `valid:false` 带 `error`，忽略 `.tmp-` / `.snap-` 临时件；新的在前）、`stage_restore`、`apply_pending`、私有 `open_archive` / `read_manifest` / `precheck` / `inspect_db` / `collect_files` / `try_apply` / `read_last_restore` / `write_note` / `stamp_local`（用 `events::local_offset_ms` 取本地时间）。单测 4 个：`backup_packs_db_and_assets_but_not_logs_or_exports`、`restore_roundtrip_replaces_data_keeps_old_dir_and_backups`、`restore_rejects_foreign_unsafe_and_newer_backups`（外来格式 / 路径穿越 / 比当前新的 schema 都拒）、`incomplete_or_corrupt_staging_is_handled_without_losing_data`（半截暂存与坏 `ready.json` 被处理且不丢数据）。
- `helm/app/src-tauri/src/db.rs`：`MIGRATIONS` 之后加 `pub fn schema_version() -> i64 { MIGRATIONS.len() as i64 }`。`lib.rs`：`mod backup;`；`setup` 在 `db::init` 之前对 `db::data_dir(&handle)` 调 `backup::apply_pending`，有回执就 `eprintln!("[helm] {}", note.message)`；`generate_handler!` 在 `settings_reveal` 后加 `backup_list` / `backup_create` / `backup_restore`。`commands.rs`：`backup_list(state)` 返回 `backup::BackupList`；`async fn backup_create(app)` 与 `async fn backup_restore(app, path: String)` 都在 `tauri::async_runtime::spawn_blocking` 里通过 `app.state::<AppState>()` 取库干活（文件 IO 不占主线程），`backup_restore` 成功后 `app.restart()`，错误原样返回给前端。版本：`package.json` / `package-lock.json` / `tauri.conf.json` / `Cargo.toml` / `ipc.ts` mock 升 0.47.0（`Cargo.lock` 只改 `helm` 条目）。
- `helm/app/src/lib/ipc.ts`：mock 补 `backup_list`（`{dir, items: mem.backups, last_restore: mem.lastRestore}`）、`backup_create`（往内存列表 unshift 一条有效假备份）、`backup_restore`（浏览器预览里直接抛「浏览器预览里没有数据目录，恢复请用桌面应用」）。`helm/app/src/views/SettingsView.vue`：数据页签副标题改为「目录、占用、导出、备份」；导出区说明改为指向整目录备份；新增 `<section class="backup-sec">`「整目录备份 zip · 可恢复」——说明段落、`立刻备份` 行（显示 backups 目录绝对路径 + 主按钮「备份」，进行中禁用并改文案）、上一次恢复回执行（`.restore-note`，失败加 `.bad` 用警示色）、备份列表 `.bk-row`（`恢复前自动备份` 或 `备份` · 大小 · 时间 · 「笔记 N · 待办 N · 速达 N · 剪贴板 N」；无效行 `.invalid` 标题变红、第二行写「读不出：<error>」；每行按钮「打开所在文件夹」+「恢复」；无效项或恢复进行中「恢复」禁用；第一次点「恢复」按钮变成红色的「再点一次确认恢复」并在下方显示警示 `p.note.warn` 说明会先自动备份再重启替换、原目录改名留着，6 秒不确认自动取消；第二次点才调 `backup_restore`，进行中按钮文案用单独的 `restoreAsking` 显示「正在准备…」——修过一处：早先直接用 `restoreAsk` 判断，但第二下点击已把它清空，按钮会闪回「恢复」）。
- 测试：`cargo test --lib` **231 passed**（v0.46 的 227 + `backup::tests` 4）；`vue-tsc --noEmit` EXIT=0；`tauri build --no-bundle` 成功，release 版 `Helm.exe` **12544512 字节**，sha256 `1f912104b6c802276315d172bf4d9eedb661e17312b4ffc312df1467162e0b39`；安装包 `Helm_0.47.0_arm64-setup.exe` **3621269 字节**，sha256 `fad9337e0bd197725f4f1e01d110733dcc0d6023090bee140b3a40265f88dc1c`。
- 真机验收（真实 Rust 后端 + SQLite，CDP 驱动真实鼠标事件）：打开 设置 → 数据，整目录备份区在深色主题下排版正常（截图逐张看过：空态、备份后列表、二次确认、恢复后、损坏备份行）。点「备份」→ toast「已备份 · 6.5 MB」，约 1 秒后 `backups/helm-backup-20261218-041435.zip` 出现（**6849577 字节**）；解包核对：`manifest.json`（`format=helm-backup`、`format_version=1`、`app_version=0.47.0`、`schema_version=19`、counts notes 12 / todos 11 / apps 74 / clips 54）、`app.db`（647168 字节，`journal_mode=delete`、`integrity_check=ok`、`user_version=19`）、`clipboard` 17 个文件、`icons` 76 个文件、`skills` 8 个文件，没有 `logs / exports / trash / backups / app.db-wal / -shm / .tmp` 条目；列表出现新行「备份 · 6.5 MB · 2026/12/18 04:14:35 · 笔记 12 · 待办 11 · 速达 74 · 剪贴板 54」与「打开所在文件夹 / 恢复」两个按钮。
- 恢复闭环：备份后经应用 IPC 新建一条「v047 恢复测试笔记」（id 14，DB 中 13 条）→ 点「恢复」按钮变红「再点一次确认恢复」并出现琥珀色警示说明 → 再点一次，按钮变「正在准备…」→ 约 1 秒后进程自动重启（新 PID，启动日志依次为「恢复已暂存：helm-backup-20261218-041435.zip（重启后替换数据目录）」「已从备份恢复：helm-backup-20261218-041435.zip」「数据库：…」）→ 恢复后库为 12 条笔记（id 14 已消失，最新是 id 13）、待办 11、速达 74、剪贴板 54、`user_version=19`；`%APPDATA%\Helm.before-restore-20261218-041614` 保留着恢复前的整份目录（其 `app.db` 里能看到 id 14 那条测试笔记，含 `clipboard / exports / icons / skills / stickers / trash / logs / backups` 与 `app.db-wal`）；`backups/` 里同时有新的 `helm-safety-20261218-041613.zip`（6849750 字节，清单计数 notes 13 对应恢复前那份）与原来的手动备份；`last-restore.json` 为 `ok:true`、`from`、`old_kept`、`safety`；重启后列表顶部显示绿色「上一次恢复成功 · 2026/12/18 04:16:14 · 已从备份恢复：helm-backup-20261218-041435.zip」，并列出「恢复前自动备份（笔记 13）」与「备份（笔记 12）」两行。
- 失败路径：在 `backups/` 放一个内容为 `not a zip` 的 `helm-backup-20260101-000000.zip`，重新打开设置后它被列出但标题变红写「读不出：不是有效的 zip：invalid Zip archive: Could not find EOCD」、「恢复」按钮禁用；另一个只有残缺 `manifest.json` 的 zip 同样 `valid:false`（「manifest.json 读不懂：missing field `app_version`」）。直接 IPC 调 `backup_restore` 传入不存在的路径 / 损坏 zip / 残缺清单，分别返回「备份文件不存在：…」「不是有效的 zip：…」「manifest.json 读不懂：…」，进程没有重启、`last-restore.json` 仍是上次成功那份、没有产生新的安全快照。
- 验收后清理：停掉 helm，把验收前备份 `%TEMP%\helm_v047_backup.db` 还原为 `%APPDATA%\Helm\app.db`（`user_version 18`，笔记 13、待办 11、速达 74、剪贴板 54），删 `app.db-wal / -shm`、删测试期间生成的 `Helm\backups` 与 `Helm.before-restore-20261218-041614`（验收前都不存在）；`exports` 与 `trash` 目录按需创建（`settings::export`、`files` 回收站写入时 `create_dir_all`），恢复后没有这两个空目录不影响使用；临时脚本、截图、探测库与 `%TEMP%\helm_*047*` 日志已删；应用未留在运行状态。
- 已知限制：恢复需要重启一次（约 1–2 秒），恢复完成前别强杀进程；旧数据目录不自动删除（占一份磁盘，确认新数据无误后手动清理）；备份只含数据库与 `clipboard / icons / stickers / skills / jobs`，不含 `logs / trash / exports`；只打包数据目录内的文件，不跟随符号链接，解包总大小上限 2GB；备份列表不递归子目录，直接把 zip 放进 `backups/` 就会被列出；恢复不校验备份比当前旧多少（只拒绝比当前 schema 新的），旧备份的库在下次启动时由 `migrate` 升级；只在 Windows 上实测，其他平台走同一份纯 Rust 逻辑未验证；原来那份给人看的 JSON 导出仍在，导入可读 JSON 仍不在本版范围。

---

## v0.46 快速粘贴面板 · Ctrl+Shift+V 在任何窗口里列剪贴板历史，选中即贴

原型剪贴板卡头上一直挂着一枚 `Ctrl ⇧ V` 的快捷键提示（`prototype/index.html:1705-1709`），但从原型到 v0.45 的真身都没有实现：记录一直在写、浏览页也齐全，想让历史里的一条贴进别的应用，只能打开 Helm → 剪贴板 → 点回剪贴板 → 切回目标窗口 → 手动 Ctrl+V。这一版把它接通：在任何应用里按 `Ctrl+Shift+V`，鼠标所在显示器上弹出一块 560×460 的置顶小面板，列出最近 500 条剪贴板历史（全部 / 文本 / 链接 / 代码 / 图片 / 文件六个类型页签 + 搜索框 + 关键词高亮），`↑↓` 选择、`Tab` 切类型、`Enter` 或鼠标点一下即贴；面板先隐藏、把焦点还给唤出前的前台窗口、把那条写回剪贴板再注入一次 Ctrl+V。不新增表、没有数据库迁移，后端多一个常驻隐藏窗 `paste`、一个模块 `paste.rs` 和 3 条命令（123 → 126）。

**三条决定**

1. **面板是启动时就预建的常驻隐藏窗，不是每次唤出来新建。** 和主窗同一份 `index.html`，路径带 `?paste=1`，`main.ts` 据此挂 `PastePalette.vue` 而不是主应用；建窗参数照抄主窗的 WebView2 浏览器参数（v0.42 贴图窗踩过的 0x8007139F 坑），否则动态建窗失败。隐藏只是 `win.hide()`，WebView 留着，第二次弹出不用冷启动。npm 的全局键从两个变三个：`lib.rs` 注册 `paste_sc = Ctrl+Shift+V`，与 `Ctrl+Shift+Space`（呼出/隐藏 Helm）、`Ctrl+Shift+A`（截图）共用一个 handler；命令注册表加 `paste_info` / `paste_accept` / `paste_hide`，能力表 `windows` 加 `paste`。
2. **先记住「贴到哪」，再接受「贴什么」——两步分开。** `paste::Paste` 状态里存 `target: Option<isize>`（唤出那一刻 `GetForegroundWindow` 的 HWND，若正好是面板自己则置空）与 `title`；唤出时 `emit_to("paste", "paste-open", title)` 让面板显示「贴到『某某窗口』」。接受一条不是前端直接调 `copy_back`：`paste_accept(id)` → `accept_async` 在锁内校验 `open` 与 `target`、清状态并立刻藏窗，后台线程 `deliver` 依次做三件事——`win::focus(hwnd)` 把焦点还给目标窗（失败就报错，**剪贴板不动**）→ 等 90ms → `clips::copy_back(db, id)` 写回剪贴板（走 v0.45 就有的 `SUPPRESS` 抑制监听，不会把这条顶到历史最上面、不新增记录、不改 `created_at`）→ 等 100ms → `win::send_paste()` 注入 Ctrl+V。焦点用与 `perceive::focus` / 截图同一套手法：`AttachThreadInput + ALT 敲击 + BringWindowToTop + SetForegroundWindow`，轮询最多 40×10ms 确认真的切过去了。
3. **收起有三条路，但只有一条会动剪贴板；瞬时失焦不算走开。** Esc 或再按一次 `Ctrl+Shift+V` 走 `paste::hide(restore)`：藏窗、若 `restore` 则把焦点还给目标窗；目标窗在面板开着时被别的操作夺走焦点则只藏窗不抢焦点。真机首轮验收撞到一个时序坑：面板刚 `show()` 正在拿焦点时，WebView 先报了一次 `WindowEvent::Focused(false)`，旧逻辑立刻把自己藏了——热键按下去像没反应（第一版采样里 0.7 秒后还能看到它，实际是已被藏过一次）。修法是状态里记 `shown_at: Option<Instant>`，失焦事件要等 `elapsed() >= 300ms` 且此刻 `foreground() != 面板自身 hwnd` 才收起；`hide` / 切换关闭 / 接受都清掉它。另一处真机坑在注入环节：一次 DOM `.click()` 验收时剪贴板已写成「鲁A K9777」但目标文本框没收到，手动补按 Ctrl+V 才进去——目标定时器正忙时四次紧挨着的 `keybd_event` 偶尔会被漏掉那次 V。`send_paste()` 在 Ctrl 按下 / V 按下 / V 抬起 / Ctrl 抬起之间各留 15 / 30 / 15ms，复验连续三次鼠标与脚本点击全部落进目标窗口。

**实现与验证**

- `helm/app/src-tauri/src/paste.rs`（新，357 行）：常量 `LABEL="paste"`、`W=560.0`、`H=460.0`；`Paste` 状态（`target` / `open` / `title` / `shown_at`）；`OpenInfo { title, supported }`；`toggle` / `toggle_inner`（已开则藏，否则记前台窗口、按鼠标所在显示器居中偏上、`show` + 抢焦点 + 发 `paste-open`）、`info`、`pick`、`hide(app, restore_focus)`、`accept_async` + `deliver`、`create`（`WebviewWindowBuilder`：`index.html?paste=1`、560×460、无边框、透明、无阴影、置顶、不进任务栏、不可缩放、初始 `visible(false)`、`background_color(Color(0,0,0,0))`，挂 `on_window_event` 处理失焦）。`#[cfg(windows)] mod win`：`foreground` / `title`（`GetWindowTextLengthW` + `GetWindowTextW`）/ `cursor_pos` / `monitor_rect_at`（`MonitorFromPoint` + `GetMonitorInfoW`，`MONITOR_DEFAULTTONEAREST`）/ `focus` / `send_paste`（带节流的四次 `keybd_event`）；非 Windows 全部返回 `Err("快速粘贴目前只支持 Windows")`。单测 `pick_requires_an_open_palette`、`pick_without_an_id_is_rejected`（面板已收起时拒绝、`id<=0` 拒绝）。
- `helm/app/src-tauri/src/lib.rs`：`mod paste;`；注册第三个全局键并接入 handler；`setup` 里 `app.manage(paste::Paste::default())` 后 `paste::create(&handle)`（失败只打 stderr，不拖垮启动）；`generate_handler!` 加三条。`src-tauri/src/commands.rs`：`paste_info`、`paste_accept(id)`、`paste_hide(restore?)`。`capabilities/default.json`：`windows` 加 `paste`。`tauri.conf.json` 与 `Cargo.toml` / `package.json` / `package-lock.json` / `ipc.ts` mock 全部 0.45.0 → 0.46.0（`Cargo.lock` 只改 `helm` 条目）。
- `helm/app/src/lib/pasteList.ts`（新，纯函数）：`KIND_TABS`（全部 / 文本 / 链接 / 代码 / 图片 / 文件）、`KIND_LABEL`、`pastePreview(c, width=110)`（图片写「图片」/「图片（文件已不在）」；文件写首个文件名 + 「等 N 个文件」；其它取首个非空行截断加 `…`，空内容写「（空白内容）」）、`pasteSub(c)`（文件列第 2–3 个文件名；其它取第二行起压缩空白截 70，单行超 120 写「N 个字符」）、`filterClips(clips, query, kind)`（先类型再不区分大小写子串匹配 `content`，图片对「图片」命中，空查询不过滤）、`moveIndex` / `cycleIndex`（空列表 -1，循环首尾）、`pasteAgo`（刚刚 / N 分钟前 / N 小时前 / 昨天 / MM-DD）。
- `helm/app/src/views/PastePalette.vue`（新）：透明窗里的 `.pal` 560×460 实底圆角 16 + 阴影（`:global(html[data-paste])` 把 html/body 背景清透明）；头部图标 + 「快速粘贴」+ `.ph-sub`「贴到『title』」/ 未记住目标时的提示 + 右上角 `Ctrl Shift V` 键帽；搜索框 `.psearch > input.s-in`（`v-model=query`，右侧 `.s-count`：共 N 条 / 命中 M / N 条）；`.ptabs` 六个 `.ptab[data-kind]`；`.plist` 每行 `button.row[data-clip=id]`（类型图标 SVG、`.r-title`、`.r-sub`、`.r-kind`、`.r-ago`、固定条目标「· 固定」、选中项右侧 ↵）；空态两种（没有匹配 → 「清空筛选」按钮；剪贴板还没有记录）；`.pflash` 错误提示；footer 键位说明。`opened()` 每次先 `loadPrefs()` + `document.documentElement.dataset.theme = resolvedTheme()`（重读主窗刚改的主题），再 `clip_list {limit: 500}` + `paste_info`，重置查询 / 类型 / 选择 / 提示并聚焦搜索框；`onMounted` 先 `listen("paste-open")` 再 `opened()`，并 `watchSystemTheme`。键位：`↑↓` `cycleIndex` 移动 + `scrollIntoView({block:"nearest"})`，`Tab / Shift+Tab` 循环类型，`Enter` 或 `rowClick(c,i)`（选中并 `accept(c)`）即贴，`Esc` → `paste_hide {restore:true}`；`accept` 调 `paste_accept {id}`，后端拒绝时把错误写进 `.pflash`。搜索框获得焦点时不再叠一层内框（`.s-in:focus-visible` 等去掉 outline，保持外层 `.psearch:focus-within` 的焦点环）。
- `helm/app/src/main.ts`：解析 `?paste=1` → `document.documentElement.dataset.paste = "1"` 并挂 `PastePalette`（`?sticker=` 与主应用分支不变）。`src/components/KeymapPanel.vue`：系统级分组「截图」之后加一行 `Ctrl Shift V`「快速粘贴 · 从剪贴板历史挑一条贴进当前窗口」。`src/lib/ipc.ts` mock：补 `paste_info`（`{title:"",supported:false}`）/ `paste_accept`（未选中抛「没选中任何一条」）/ `paste_hide`，版本串 0.46.0。
- 测试：`cargo test --lib` **227 passed**（v0.45 的 225 + `paste::tests` 2）；`pasteList.ts` 纯函数断言 **55 项全过**（`KIND_TABS` / 预览截断 / 文件副标题 / 过滤大小写与类型 / 移动与循环边界 / 相对时间；用 esbuild 打包 `_v046_entry.ts` 到临时目录后 node 跑，脚本验收后已删）；`vue-tsc --noEmit` EXIT=0；`tauri build --no-bundle` 成功，release 版 `Helm.exe` **12263424 字节**，sha256 `2a45aafd75282eb121226e51dd2a5f41bd1ece8bd8b651473c0fb37378af3306`；重打安装包 `Helm_0.46.0_arm64-setup.exe` **3540161 字节**，sha256 `d881602a21d10365e8e432b235bdc741381ee855eecde481494383d19dd4e22a`。（插曲：中途试过直接 `cargo build --release`，产出只有 12089856 字节——没有经过 tauri CLI 嵌入 dist 与 custom-protocol，不是正式产物；最终版由 `tauri build --no-bundle` 重建。）
- 真机验收（真实 Rust 后端 + SQLite；用系统级 `keybd_event` 发真实 `Ctrl+Shift+V`，用临时 WinForms 文本框窗口 `HelmPasteTarget` 当目标应用，不碰用户正开着且未保存的 Blender 窗口）：启动后 `paste` 窗隐藏；把目标窗放前台后第一次按热键，面板在鼠标所在显示器弹出（rect `817,274 560×460`@dpr 1.75），前台标题 `Helm 快速粘贴`，`.ph-sub = 贴到「HelmPasteTarget」`，`.s-count = 共 54 条`，首行选中，焦点在搜索框；再按一次热键面板隐藏、前台回到 `HelmPasteTarget`；Esc 同样藏窗并还焦点、剪贴板与目标内容不变；从外部把焦点夺回目标窗，面板约 0.5 秒内自动隐藏。
- 面板内交互（CDP）：输入 `feishu` → 命中 1 / 54（一条链接）→ `Enter` → 面板关闭、前台回目标窗、剪贴板变成该链接、目标文本框收到完整链接。`zzzz` → 命中 0 / 54，空态「没有匹配的条目 / 换个关键词，或切回『全部』看看别的类型。/ 清空筛选」，点「清空筛选」回到查询为空、类型「全部」、共 54 条。类型钮：文件 5 / 54（`.png`、`.dwg`、`.pdf`、`.jpg`、「README.md 等 2 个文件」）、图片 17 / 54、代码 2 / 54、链接 5 / 54；`Tab` 依次循环类型钮、`↑` 从首条绕到末条并把列表滚到底、`↓` 再回首条。截图逐张看过：深色、空态、文件、图片、链接页签（首版搜索框出现双层绿框，去掉 `.s-in:focus-visible` 后为单层焦点环）。
- 粘贴链路（修复 `send_paste` 节流后的最终 exe）：连续三次选中并经真实鼠标点击 / 页面点击接受——「16666555095」（筛选 `1666` 后鼠标点行）、「舞台组志愿者」（筛选后鼠标点行）、「鲁A K9777」（上次漏 V 的那一条，DOM 点击）——三次面板都立即隐藏、前台都回到 `HelmPasteTarget`、目标文本框末尾都出现了对应文本，剪贴板内容一致；stderr 除启动那一行数据库路径外为空（没有「快速粘贴失败」）。历史始终 54 条、顺序未变（`copy_back` 的 SUPPRESS 生效）。
- 亮色主题：经主窗 `setting_set` 把 `pref.v1.theme` 改成 `light`，再唤出面板：`data-theme=light`、`.pal` 底色 `rgb(252,251,247)`、标题字 `rgb(22,27,20)`、选中行浅青底、键帽与页签清晰可读（截图确认）。
- 验收后清理：停应用与目标窗口，把验收前的库备份还原回 `%APPDATA%\Helm\app.db`（`user_version 18`，todos 11、events 9、notes 13、notifications 10、clips 54、stickers 0、agent_tasks 85，主题回到跟随系统），删掉 `app.db-wal / -shm`；清空了验收期间写进系统剪贴板的测试文本（验收前剪贴板为空）；临时脚本、截图与备份（`helm/_v046_*`、`helm/app/_v046_*`、`%TEMP%\helm_*046*`）已删除；应用未留在运行状态。
- 已知限制：只有 Windows 有真实注入（非 Windows 的 `supported=false` 只能浏览）；唤出那一刻的前台窗口才是粘贴目标，之后想贴别的窗口要重新按一次；管理员权限窗口 / UIPI 会拦截模拟按键；`win::focus` 还焦点与注入都在后台线程里分约 200ms 完成，目标窗口特别忙时仍可能漏 V（剪贴板已写好，可手动补按 Ctrl+V）；列表只显示文本预览，图片不显示缩略图；点击一行即贴（没有「只填入搜索框」模式）；历史上限沿用 `KEEP = 500`，搜索只看入库的 `content`（图片只命中「图片」二字）。

---

## v0.45 待办提醒 · 待办到点进通知面板，点「打开」跳回那一条

到 v0.44 为止 `todos.remind_at` 只是一列从没被用过的字段：待办页不能设提醒，后端也没有任何线程去读它（只有日程的 `reminders` 表会响）。这一版把待办提醒接通：展开任意一条待办，详情里多了「提醒」一栏（`datetime-local`）和行尾 `⏰` 徽标，快捷按钮「1 小时后提醒 / 明早 09:00 提醒 / 清除提醒」；到点后后台调度线程把它写成一条通知（`skill = todo-reminder`、正文优先用备注、没有备注就写「截止 HH:mm」），进同一个通知面板、走同一套静音 / 去重 / 专注 / 预算闸门；点那条通知的「打开」关面板、切到待办页并展开高亮那一条。不新建表、不新建页面，迁移 `M0019` 只加两列。

**三条决定**

1. **提醒就是待办自己的一个时刻，不另建提醒表。** 字段沿用 `todos.remind_at`，`M0019` 给 todos 加 `remind_fired_at`（已经响过的时间，跟 `remind_at` 比较判断是否需要再响）与索引 `idx_todos_remind`，给 `notifications` 加 `todo_id` 让通知能指回待办。`db::todo_reminders_due(db, now)` 只取「未完成 且 有提醒 且 到点 且 这次时刻还没响过」的前 20 条。重复只在提醒时刻真的变了才解除：`todo_update` 里 `rearm = matches!(remind_at, Some(v) if v != cur.remind_at)`，为真时把 `remind_fired_at` 清空——改标题、置顶、改截止、把同一个值写回都不会让已经响过的提醒再响一遍；改到新的时刻、清除后重新设（哪怕设回同一个时刻）会重新武装。勾完成（`completed_at` 非空）后查询直接过滤掉；完成后再取消完成，如果提醒时刻已过且这次时刻没响过，会补响一次。
2. **到点走同一条通知管线，闸门与预算规则不变。** `sched::fire_todo_reminders(db, now)` 在调度线程每轮 `fire_reminders` 之后执行；`notify::push_todo(db, None, t.id, Some("todo-reminder"), &t.title, Some(&body), false)` 只是把 `todo_id` 一并写进 `notifications`，五道闸（静音 → 去重 → 记忆冲突 → 专注 → 预算）原样生效：专注中到点会进「被挡下的 N 条」，why 是「专注中 · HH:MM 后再问」；被挡下不耗当天预算（预算只在真的发出时 +1）。**被挡下也算响过**：`push_todo` 成功落库（无论 held 还是已发出）就写 `todo_mark_reminded`，不会每分钟重试刷屏，闸门解除后也不会把它翻出来补弹。提醒判定放在 `if !model::has_key() { continue }` 之前，没配模型 Key 也照样会响。有提醒落库时 `agent::ping(&app, 0)` 让前端重新读未读数，铃铛徽标即时变化。
3. **提醒标签与贪睡时刻是纯函数，前端只负责投影与把关。** 新文件 `src/lib/todoRemind.ts`：`remindLabel(at, base)` 给「今天 03:25 / 明天 09:00 / 昨天 21:00 / 同日 MM-DD HH:mm / 跨年 YYYY-MM-DD HH:mm」（`23:59` 不省略时分——那是截止日的约定，提醒是具体时刻）；`remindTone(at, done, base)` 给 `soon`（距提醒不到 1 小时，徽标转琥珀）、`dim`（已完成）、空；`snoozeAt(kind, base)` 给「1 小时后」（保留当时的分钟、秒归零）与「明早 09:00」（次日 09:00）。待办页 `setRemind` 对已经过去的时间直接拒绝、复原输入框，不发请求；后端 `agent.rs` 的 `remind_param` 同样只接受将来的时刻。通知面板 `SKILL_LABEL` 把 `todo-reminder` 显示成中文技能章「待办提醒」；`open(n)` 先 `read(n)`，若带 `todo_id` 就 `emit close` + `focusTodo(n.todo_id)` + `emit go todos`，不开 Agent 抽屉。

**实现与验证**

- `helm/app/src-tauri/src/db.rs`：`M0019` 追加进 `MIGRATIONS`（`ALTER TABLE todos ADD COLUMN remind_fired_at INTEGER; CREATE INDEX IF NOT EXISTS idx_todos_remind ON todos(remind_at); ALTER TABLE notifications ADD COLUMN todo_id INTEGER;`），user_version 18 → 19；`todo_update` 里的重新武装逻辑；新增 `todo_reminders_due`、`todo_mark_reminded`；单测 `todo_reminder_fires_once_and_rearms`（到点 / 只响一次 / 改标题不重响 / 改期重武装 / 清除再设回同时刻重武装 / 完成后不响 / 取消完成恢复）。
- `helm/app/src-tauri/src/notify.rs`：`Nt` 加 `todo_id: Option<i64>`，`COLS` / `row` 同步到第 11 列；`push` 委托给私有的 `push_full(db, task_id, todo_id, …)`；新增 `push_todo`。单测 `todo_reminders_become_notifications`、`todo_reminder_is_held_when_muted_or_focusing`、`budget_is_three_then_held` 等既有闸门测试不受影响。
- `helm/app/src-tauri/src/sched.rs`：`fire_todo_reminders`（正文取备注非空优先，否则 `截止 {fmt_local(due_at)}`，都没有则「到点提醒 · 还没完成」）；调度线程每轮 `fired + fired_todo > 0` 就 `ping`。
- `helm/app/src-tauri/src/agent.rs`：`todo.create` / `todo.update` 工具说明与参数加 `remind`（本地时间串；`todo.update` 传空串清空，传过去的时间报错「提醒时间已经过去了，换一个将来的时间」）；`todo.list` 结果多 `remind` 字段（`fmt_local`）。单测 `todo_tool_sets_changes_and_clears_remind`。`commands.rs` 不需要改（v0.44 的 `merge_nullable` 已经处理了 `remind_at` / `clear_remind`）。
- `helm/app/src/lib/todoRemind.ts`（新）、`src/views/TodosView.vue`（`setRemind / snooze / patch` 的 toast：已设提醒 · {label} / 已清除提醒 / 已清空截止日期；时间为过去时提示「提醒时间已经过去了，换一个将来的时间」；行尾 `.tags` 里的 `.remind-badge` 与截止徽标并排，`.soon` 琥珀、`.dim` 变淡；展开区 `.detail` 三栏：截止 `label.due-label`、提醒 `label.remind-label > input.remind-input`、备注 `label.note-label`；`.acts` 串成一行：优先级 · 置顶 · 1 小时后提醒 · 明早 09:00 提醒 ·（有提醒时）清除提醒 · 清空截止 · 删除）。
- `helm/app/src/components/NotifyPanel.vue`：`skillLabel(n)` 中文技能章、`open(n)` 跳待办、`watch(notifyUnread)` 面板开着时自动重读；`App.vue` 给 `<NotifyPanel>` 绑 `@go="go"`。`src/lib/ipc.ts`：`NtItem.todo_id`、mock `notify_push` 写入 `todo_id`、`seedNotify` 补 `todo_id: null`、mock 版本 0.45.0。
- 版本 0.44.0 → 0.45.0（`package.json` / `package-lock.json` 前两处 / `Cargo.toml` / `Cargo.lock` 仅 `helm` 条目 / `tauri.conf.json` / `ipc.ts` mock）。`cargo test --lib` **225 passed**（新增 4 个）；`todoRemind.ts` 纯函数 27 项断言全过；`vue-tsc --noEmit` EXIT=0；release 构建产出 `Helm.exe` 0.45.0（12200960 字节，sha256 `06150cb8…f85c0`），并重打安装包 `Helm_0.45.0_arm64-setup.exe`（3529634 字节，sha256 `944ea6ba…cb89a8`）。
- 真机 CDP 验收（真实 Rust 后端 + SQLite，重启后库已迁到 user_version 19）：版本 `v0.45.0`。待办页展开「吃药」→ 详情三栏（截止 / 提醒 / 备注）+ 七个 chip 一行不换行；点「1 小时后提醒」→ toast「已设提醒 · 今天 03:25」、行尾徽标「⏰ 今天 03:25」、输入框 `2026-12-18T03:25`、chip 多「清除提醒」、库里 `remind_at` 同步；把输入改成过去时间 → toast「提醒时间已经过去了，换一个将来的时间」、输入框复原、徽标与库不变；「清除提醒」→ toast、徽标消失、库里清空；「明早 09:00 提醒」→「⏰ 明天 09:00」、库里 `2026-12-19 09:00`；一小时内到点的那条徽标为琥珀 `.soon`。
- 到点真机：把一条待办的提醒设到两分钟后，调度线程到点写库（`notifications`：`skill='todo-reminder'`、`title`=待办标题、`body`=「截止 2026-12-15 10:00」、`todo_id` 指回、`held=0`、`day=2026-12-18`；`todos.remind_fired_at` 记下这次时刻；当天预算 `used` 1 → 2），铃铛徽标同步 +1。打开通知面板看到中文技能章「待办提醒」、标题、正文和「打开 / 知道了」；点「打开」面板关闭、没有 Agent 抽屉、当前视图切到待办、那一条展开并高亮约 2 秒。
- 闸门真机：进入专注后把另一条待办设到近时，到点后通知落库但 `held=1`、`why=专注中 · 02:55 后再问`、未读徽标不增加、当天 `used` 不变；通知面板显示「还能主动 1 次」，展开「被挡下的 1 条」能看到那条待办提醒、why 章与标题，无动作按钮。静音中被挡下由单测 `todo_reminder_is_held_when_muted_or_focusing` 覆盖。
- 亮色主题：设置 · 通用切到「亮色」（`data-theme=light`，底色 `#f3f1e9`）后待办徽标为深青字 / 浅青底、行详情与 chips 可读、`.soon` 仍是琥珀；验收后恢复备份即回到「跟随系统」。
- 验收后清理：退出专注、停应用，把验收前的库备份还原回 `%APPDATA%\Helm\app.db`（`user_version 18`、todos 11 条 3 条已完成、events 9、notes 13、notifications 10、clips 54、stickers 0、agent_tasks 85、`focus_day` 12-14 的 3 轮 75 分、`notify.day` used 1、主题跟随系统）；临时脚本、截图与备份（`helm/_v045_*`、`%TEMP%\helm_v045_backup.db`）已删除；应用未留在运行状态。
- 已知限制：提醒由应用内的后台线程每 60 秒扫描一次，只在 Helm 运行时有效（应用没开不会响，也不调用系统通知 / 声音，只在通知面板积一条并亮铃铛徽标）；到点相对设定时刻最多晚约一分钟；到点那一刻被静音 / 专注 / 去重 / 预算挡下时只进「被挡下的 N 条」，之后解除也不会补弹；贪睡只有「1 小时后」与「明早 09:00」两档，不能自定义提前量；`repeat_rule` 尚未参与待办提醒；完成待办后不会再响。

---

## v0.44 待办排期进日历 · 截止日铺上月历与周视图，点开就能改期 / 完成 / 清空

到 v0.43 为止日历只画 `events`：哪怕待办页里排了截止日，日历上也看不见「今天有几件事要交、逾期了几条」。这一版把未完成待办的 `due_at` 铺进日历：月视图格子里每条到期待办是一枚琥珀虚线边的 chip（逾期红字红边），周视图的「全天」行里同一天到期的待办排在日程旁边；点任意一枚待办打开右侧「待办排期」抽屉——只换日期（原本的时分保留，原来没有日期的按当天 23:59 截止），或「完成它」「清除日期」，日历、待办页分组与表头计数立刻跟着变。月格 hover 还多了一枚「✓」小钮，直接选一条未完成待办排到这一格，不必先点开抽屉。不新增表、不新增 IPC 命令，排期就是改 `todos.due_at`。

**三条决定**

1. **只认一张截止日，不做第二套「日历排期」。** 日历读 `todo_list`（未完成）按 `due_at` 的本地自然日归格，改期 / 完成 / 清空全部走既有的 `todo_update` / `todo_toggle`；勾完成后待办自动从日历消失、回到待办页「已完成」，清空日期则回到「没有日期」。同一格里日程与待办混排：全天日程最前，定时日程与到期待办按时刻排，同一时刻日程在前。表头计数分三段：月视图「本月 N 日程 · M 待办 · 今天 K 项」，周视图「本周 … · 今天 …」，待办只算当月 / 当周到期且未完成的。
2. **月格放得下几条，按真实行高算。** v0.43 是固定 `slice(0, 3)` 再挂「+N 更多」；窗口变矮或缩放 125% 时格高只剩 ~99px，第 3 条与「+N」一起被 `overflow:hidden` 裁掉。现在 `mgrid` 上挂 `ResizeObserver` 把实测行高写进 `monthCellH`，`monthFit = floor((h − 36 + 2) / 21)` 是纯条数上限，有折行时再给「+N 更多」（15px）让位；可见条数 `min(monthFit, monthFitWithMore)`，余量全部折进「+N 更多」。格子固定开销 36px = padding 10 + 边框 1 + 头部 22 + 间距 3，每条 19px + 间距 2px。1300×820 窗口下 14 日只显 1 条 +「+3 更多」、15 日 1 条 +「+4 更多」；1760 宽下 14 / 15 日 4 / 5 条全显。
3. **清空走显式 `clear_due`，绕开 Tauri 双层 Option 的坑。** 真机发现 Tauri 2 的 `CommandItem::deserialize_option` 对最外层 `Option` 特判：前端显式传 `due_at: null` 时，Rust 的 `Option<Option<i64>>` 收到的是 `None`（这次不改），而不是 `Some(None)`（清空）——浏览器 mock 直接读 JS 对象所以单测全绿、真机上「清除日期 / 清空截止」却静默失败。修复：`commands::todo_update` 改收 `due_at: Option<i64>, clear_due: Option<bool>, remind_at: Option<i64>, clear_remind: Option<bool>`，用纯函数 `merge_nullable(value, clear)` 折回 `Option<Option<i64>>`（`clear == Some(true)` → `Some(None)`；给了数字 → `Some(Some(v))`；都不给 → `None`）；`db::todo_update` 签名未动，撤销 / Agent 工具等 Rust 调用方不受影响。前端 `CalendarView.updateDue(id, null)` 与 `TodosView.patch` 改传 `clear_due: true`，`ipc.ts` mock 同步识别；Rust 新增单测 `merge_nullable_three_states` 守住三态。

**实现与验证**

- `helm/app/src/views/CalendarView.vue`：`todos` / `nowTick` / `todoDraft` / `addMenu` / `menuBusy` / `monthCellH` / `monthFit` / `monthFitWithMore` / `visibleItems` / `measureMonth` / `placeAddMenu` / `onCalKey` / `onCalResize` / `updateDue` / `openTodo` / `closeTodo` / `rescheduleDue` / `reschedule` / `assignSched` / `saveTodoDate` / `quickTodoDate` / `clearTodoDate` / `completeTodo`。周视图全天行加 `.ad-todo`（`.tdot` 空心方框、`.late` 红）；月格加 `.mev.todo`（`.tbox` + 标题 + `.tm` 右对齐 HH:mm、`.late`）；抽屉 `aside.sheet.todo-sheet`（`.tname / .tmeta / input.todo-day`，快捷「今天 / 明天 / 下周一」，底部「完成它 / 清除日期 / 取消 / 保存」），toast `已排到 X月X日（HH:mm 截止）` / `已清空截止日期，待办回到「没有日期」` / `完成了「…」`；「✓」菜单 `assignSched` 的 toast 为 `已把「…」排到 X月X日（HH:mm 截止）`。
- 「✓」菜单 `.mmenu` 挂在 `.cal` 根下、`position: fixed; z-index: 70`（当初写在 `overflow: hidden` 的 `.month` 里且 `z-index: 30` 低于 Dock 的 40，末尾几行的菜单会被月容器裁掉、下缘被 Dock 盖住点不到）。打开时先按格子下缘放，`nextTick` 后用实际尺寸夹回视口：底下放不下就翻到格子上方，左右夹在 8px 边距内；窗口 resize 时跟着格子重新摆，Esc 依次收回菜单 / 抽屉；点击菜单与「✓」以外的地方也收起。窄窗口下日历头部允许折行、标题与按钮不折字（最小窗 880×560 时右侧工具组落到第二行，不被裁）。
- `helm/app/src-tauri/src/commands.rs`：`todo_update` 新签名 + `merge_nullable` + `#[cfg(test)] mod tests { fn merge_nullable_three_states }`（`Some(true)`→`Some(None)`、`Some(false)` / `None` + 值→`Some(Some(v))`、都不给→`None`）。
- `helm/app/src/views/TodosView.vue`：`patch()` 里 `due_at / remind_at` 为 `null` 时删键改传 `clear_due / clear_remind: true`，清空后 toast「已清空截止日期」；`helm/app/src/lib/ipc.ts` mock 的 `todo_update` 识别这两个布尔。
- 版本 0.43.0 → 0.44.0（`package.json` / `package-lock.json` / `Cargo.toml` / `Cargo.lock` 仅 `helm` 条目，`lopdf` 与 `quick-xml` 的 0.42.0 未动 / `tauri.conf.json` / `ipc.ts` mock）。`cargo test --lib` **221 passed**；`vue-tsc --noEmit` EXIT=0；release 构建产出 `Helm.exe` 0.44.0（12190720 字节，sha256 `16af283b…670fd`），并重打安装包 `Helm_0.44.0_arm64-setup.exe`（3527098 字节，sha256 `e0d11d9a…63107`）。
- 真机 CDP 验收（真实 Rust 后端 + SQLite）：版本 `v0.44.0`。月视图表头「本月 9 日程 · 7 待办 · 今天 2 项」，14 日 2 日程 + 17点30去吃饭 / 吃药，15 日 1 日程 + 4 条待办（逾期红字红边），18 日今日格 本周复盘 + 周会；周视图全天行 7 条待办、逾期红、18 日本周复盘不标红；点月格待办 chip 打开「待办排期」抽屉（标题 / 逾期文案 / 预填日期正确）。「今天」→ toast「已排到今天（09:00 截止）」、库里 `due_at` 变当天 09:00；「清除日期」→ chip 消失、表头待办 7 → 6、库里 `due_at` 为 NULL；待办页「清空截止」→ input 变空、行移到「没有日期」、库里为 NULL，再设 `2026-12-26T09:30` → 行显示「12-26 09:30」且库里同步；月格「✓」选一条 → toast + 目标格琥珀虚线 chip + 库里 `23:59:00`；抽屉改期到 12-24 → 保留原 09:00 / 10:00 时分；「完成它」→ chip 消失、待办页进已完成；周视图点待办也能开抽屉。
- 菜单与窄窗复验（最终构建）：1756×1097 下点 29 日「✓」菜单 `[445,871,641,1088]` 全在视口内、7 行逐行命中测试都是菜单自身（不被 Dock 截）；1400×880（页面 1120×704）下菜单翻到格子上方 `[263,309,459,526]`，6 条待办 + 查看全部链接全部可点，点「买灯泡」→ toast「已把「买灯泡」排到 12月29日（23:59 截止）」、29 日格出现琥珀虚线 chip、库里 `2026/12/29 23:59:00`；最小窗 1100×700（页面 880×560）下头部两行、标题完整，菜单 `[195,201,391,418]` 全部可点，Esc 关闭；菜单开着把窗口从 1120×704 拉回 1405×877 时菜单跟着格子重新贴回 `[345,448,541,665]`；菜单底部「查看全部待办（8）…」打开右侧「排待办到日历」抽屉，点一条同样改期成功。
- 亮色主题：设置 · 通用切到「亮色」，月视图底色 `rgb(243,241,233)`，工作绿 / 个人紫 / 提醒红、待办逾期红字与琥珀虚线、其余待办灰字均可读；验收后恢复「跟随系统」。
- 验收后清理：先停应用再以验收前的库备份还原 `%APPDATA%\Helm\app.db`（todos 11 条原始 due 与完成态、events 9、notes 13、`focus_day` 为 12-14 的 3 轮 75 分、无 `focus.history`、主题 `system`、clips 54、stickers 0、user_version 18）；临时脚本、截图与备份（`helm/_v044_*`、`%TEMP%\helm_v044_backup.db`）已删除；应用未留在运行状态。
- 已知限制：待办不能拖拽到格子 / 拖拽改期，也不做单条待办的提醒时间 UI（`remind_at` 仅接口保留）；跨多天的待办只落在截止日那一格，不做持续条；月格里的待办 chip 与日程一样只显示标题不显示时间文字（时间在 `title` 与抽屉里）；`todos.due_at` 仍是单个时刻，没有「某天某时段」的跟随日程式排期。

---

## v0.43 日历月视图 · 专注统计（日 / 周 / 连续天数 + 14 天柱状图）

到 v0.42 为止日历只有一条竖着的周时间轴（7 列 × 07:00–24:00），想看一眼「这个月哪天有事、哪天有空」只能一周一周翻；专注只有今日计数 `settings.focus_day`，跨天就清零，没有历史也没有「这周练了多少」的视角。这一版把 PRODUCT P1 里这两块补齐：日历头部多了「周 / 月」分段切换，月视图是一张周一起始的整月网格（按当月实际周数 4–6 行），每格显示当天最多 3 条日程与「+N 更多」，点格子跳回那一周、hover 出现的「＋」直接以那天 9:00 起草新事件；专注则新增按天累计的 `settings.focus.history`（保留 90 天，旧 `focus_day` 读库时自动并入），专注卡的「统计」按钮打开统计面板——今日、连续天数、近 7 天三格数字加一张近 14 天的每日专注柱状图。

**三条决定**

1. **月视图是同一个组件里的第二种排布，不是新页面。** `CalendarView.vue` 里只加了一个 `mode: "week" | "month"`（默认周）与 `monthAnchor`（当月 1 号 00:00）；`range` 计算属性按模式决定 `event_list(from, to)` 的区间：周是 `[周一, +7d)`，月是 `[当月 1 号所在周的周一, +42d)`，`watch(range)` 负责切模式 / 翻周 / 翻月后重拉。月历格数按当月实际需要的周数算（`monthRows = ceil((前导空格 + 当月天数) / 7)`，4–6 行，周一为一周之始），不硬编 6 行——2026 年 12 月只需要 5 行，行高会更舒展。每格的事件仍用同一份区间数据按 `start_at < 当天结束 && end_at > 当天开始` 过滤，所以跨天与全天事件会在覆盖到的每一天出现；全天优先、再按开始排；每格最多 3 条，余下的折成「+N 更多」点进周视图看全。点任意格（`openDayInWeek`）把 `anchor` 设为那天、切回周视图并滚到当前时刻；点日程直接开同一个编辑抽屉；hover 才出现的「＋」以那天 9:00 开新建抽屉，不用先切回周。全局搜索选中日程时若身处月视图，`revealEvent` 会先切回周视图再定位高亮。
2. **专注历史按天累计，旧快照只并一次、不丢也不重复计。** `focus.ts` 保持原来的模块级单例（卡片与全屏遮罩同一个倒计时），新增 `history: Record<"YYYY-M-D", {rounds, minutes}>` 并持久化到 `settings.focus.history`，只保留最近 90 天（含今天）；每天仍同时写旧的 `focus_day` 快照，降级或旧版仍可读今日。首次 `loadFocus()` 时若只有旧 `focus_day`，那天的数据会并入历史；今日数字与历史里的今天取两者较大值——两份都是同一份累计的投影，谁更新听谁的。只有 25:00 走完一轮的 `finish()` 才记账（`rounds + 1`、`minutes + 25`）；`pause()` 与 `reset()` 不计入。`tick()` 每秒先检查本地日期是否翻篇，跨零点后今日数字清零、历史不动，`finish()` 再检查一次，所以 23:50 开始、00:15 结束的那一轮记在完成的那天。所有日历日运算按本地年月日构造（不用 `±86400000`），跨月、跨年、夏令时都不会错位。
3. **统计口径是纯函数，面板只是投影。** `src/lib/focusStats.ts` 不 import Vue 也不碰 Tauri：`recentDays(history, n, now)` 给由旧到新的 n 天（含今天、缺的补 0）、`totalsOf(history, days, now)` 给轮数 / 分钟 / 有专注的天数、`streakOf(history, now)` 算连续天数（今天有从今天往回数；今天还没有但昨天有就从昨天算起；否则 0；只认 `rounds > 0` 的天）、`parseHistory / pruneHistory` 负责清洗坏 JSON / 负数 / 未来日期 / 90 天窗外。`FocusStats.vue` 由 `cards/FocusCard.vue` 内 `v-if` 渲染固定遮罩（z-index 74），Esc 在 `window` 捕获阶段拦下并 `stopPropagation`，不会连带关掉别的面板；点遮罩、×、「知道了」也可关。面板三格数字（今日 · 连续 · 近 7 天）加近 14 天柱状图（柱高按窗口内最高那天归一，非零最小 6%，每根柱 `title` 给出日期 / 轮 / 分钟，全空时显示引导文案）。全部只用 `tokens.css` 变量，深色 / 亮色自动跟随。

**实现与验证**

- `helm/app/src/views/CalendarView.vue`：`mode / monthAnchor / range / monthRows / monthCells / monthCount / headCount / openDayInWeek / newOnDay / setMode / shift`；模板头部加 `.modes` 分段（`role=tab`、`aria-selected`、lime 选中底），月网格 `.month > .mhead + .mgrid`（`grid-template-columns: repeat(7, 1fr)`、`grid-auto-rows: minmax(0, 1fr)`），格内 `.mcell-h`（日号 / 计数 / hover「＋」）与 `.mevs`（`.mev.work / .personal / .reminder`、`.allday`、`.mt`、`.mmore`）；标题计数月模式为「本月 N 项 · 今天 M 项」，空态文案分模式；未改任何 Rust 或数据库表。
- `helm/app/src/lib/focusStats.ts`（新）：纯函数 `dayKey / parseDayKey / pruneHistory / parseHistory / recentDays / streakOf / totalsOf` 与 `HISTORY_KEY = "focus.history"`、`KEEP_DAYS = 90`。esbuild 打包后在 node 跑 20 项断言全过（连续天数含 / 不含今天、断裂、跨月、跨年；14 天首尾与 `isToday`；7 / 14 天汇总；prune 丢 90 天外 / 未来 / 非法 / 全零；parse 坏 JSON / 数组 / 负数）。
- `helm/app/src/lib/focus.ts`：新增 `history` ref、`loadFocus()` 并发共享一次读取并把旧 `focus_day` 并在历史里、`save()` 同时写 `focus_day` 与 `focus.history`、`tick() / finish()` 的跨零点翻篇；用 esbuild + `virtual:ipc` 桩在 node 里验证：旧库 `2026-12-14` 的 3 轮 75 分迁移进历史、今日清零、`start()` 跑完一轮后 `rounds/minutes = 1/25` 且 `focus_day` 与 `focus.history` 都写入、`reset()` 不计数。
- `helm/app/src/components/FocusStats.vue`（新）+ `helm/app/src/cards/FocusCard.vue`：卡片头部「统计 / 全屏」两枚小按钮；面板三格数字字体用 `clamp(15px, 1.42vw, 21px)` 随格宽缩放，宽窗口下「9 轮 · 3 小时 45 分」不折行不截断；14 根柱带每日分钟数标注、今天用实色高亮。
- 版本 0.42.0 → 0.43.0（`package.json` / `package-lock.json` / `Cargo.toml` / `Cargo.lock` 仅 `helm` 条目 / `tauri.conf.json` / `ipc.ts` mock）。`vue-tsc --noEmit` EXIT=0；`cargo test --lib` **220 passed**；release 构建产出 `Helm.exe` 0.43.0（12187136 字节）并重打安装包 `Helm_0.43.0_arm64-setup.exe`（3523693 字节，sha256 `d4786e73…42b91`）。
- 真机 CDP 验收（真实 Rust 后端与 SQLite）：版本 `v0.43.0`；周视图 → 月视图显示「2026年12月」「本月 9 项 · 今天 1 项」、35 格（5 行）、9 条现有日程全部落在正确日期（14 日 2 条、15 日全天、16 日 3 条、17 / 18 / 19 各 1 条）、周末与邻月格样式正确；翻到 2027 年 1 月显示 5 行 35 格与空态文案；点 12 月 22 日空格子切回周视图并定位到「12月 21–27日」空周；月视图中 hover 后真点「＋」打开「新建事件」抽屉，默认日期 2026-12-22、时间 09:00–10:00，保存后计数 9 → 10、格子里出现新事件、库里有一行；再通过同一个抽屉删除，回落 9 并消失；点月格事件打开编辑抽屉（标题 / 日期 / 时间 / 分类都正确），改标题与分类保存后月格 `.mev.personal` 即时更新、库中同步，再改回原值；在月视图中 `Ctrl+K` 搜「写稿」回车后自动切回周视图、定位到 12 月 14–20 日并高亮「写稿」；数据恢复到验收前的 9 条事件。
- 专注统计真机验收：空历史时面板显示「今日 还没开始 / 连续 0 天 / 近 7 天 3轮 · 1 小时 15 分（仅旧的 12-14 一天）/ 近 14 天 1 天有专注 · 最高 75 分钟」，只有一根柱；写入过去 3 天历史并重开应用后卡片显示「今日 1 轮 · 25 分钟」，面板为「今日 1轮 · 25分钟 / 连续 5 天 / 近 7 天 8轮 · 3 小时 20 分 / 其中 5 天有专注」，柱高 75→100%、50→67%、25→33%、今天实色；在真实卡片上点「开始专注」，用 CDP 只把计时器间隔加速后完整跑完一轮：卡片从 24:20 走到 00:00 变「再开始一轮」并显示「今日 2 轮 · 50 分钟」，面板同步为「2轮 · 50分钟 / 连续 5 天 / 9轮 · 3 小时 45 分」、今天柱子 33% → 67%，库中 `focus_day = {"day":"2026-12-18","rounds":2,"minutes":50}`、`focus.history` 含 12-14 / 15 / 16 / 17 / 18 五天。面板用 Esc、点遮罩、「知道了」三种方式均能关闭；亮色主题下检查面板（底色 `#fcfbf7`、数字 `--accent-fg` 深绿、今天柱子 `--accent-line` 深绿、其余柱淡青柠）可读性正常，验收后已把主题改回「跟随系统」。
- 验收后的清理：测试新建的事件已通过 UI 删除；临时改过的事件 1（标题 / 分类）已改回原值；`focus.history`、`focus.state` 测试键已删除并恢复原 `focus_day` 快照；临时脚本与截图（`helm/_v043_*`、`helm/app/_focus_unit.mjs`）已全部删除；应用未留在运行状态。
- 已知限制：月视图只能点开编辑，不能拖拽改期或调时长；周视图仍是 07:00–24:00 固定时段；专注统计不做周起始可选、月度报表、导出、中断次数或时段分布；计时只在应用运行期间按秒走，退出或休眠期间不补算；`streakOf` 以本机时钟为准，系统时间被往回调时未来的历史键会被 `pruneHistory` 丢掉。

---
## v0.42 截图与贴图 · 全屏冻结帧框选，复制 / 贴到桌面 / 保存三条出路

到 v0.41 为止 PRODUCT P1 清单里只剩「截图 / 贴图（可选）」没有落地，原型里也没有对应的界面——这是第一块需要自己定交互的能力。这一版按「一个全局键、一帧冻结画面、三个去处」来做：`Ctrl+Shift+A`（或标题栏相机按钮 / 命令面板首项「截图」/ 剪贴板页「截图」按钮）把主窗所在显示器整屏抓成一张冻结帧，主窗切全屏做框选覆盖层；拖出选区后动作条给四条路——复制到剪贴板（`Enter`）、贴到桌面、保存到 `图片\Helm截图\<时间戳>.png`、取消（`Esc` / 右键）。贴到桌面的每一张截图是一个独立的透明无边框置顶小窗（`sticker-<id>`），可拖动、悬停出「复制 / 关闭」，位置与图片落库落盘，重启后原样回来。

**三条决定**

1. **冻结帧 + 全屏覆盖层，而不是实时透传桌面。** `snip::start`（`src-tauri/src/snip.rs`）先用 `monitor_rect_at` 取主窗中心点所在显示器（`MonitorFromPoint` + `GetMonitorInfoW` 的 `rcMonitor`，多屏时用户把 Helm 放哪块就截哪块），再对整块屏幕 `BitBlt(SRCCOPY)` + `GetDIBits` 抓一张 32 位 BGRA 冻结帧存进会话状态，然后主窗 `set_fullscreen(true)` 并 `emit_to("main", "snip")`。前端 `SnipOverlay.vue` 把这张整屏 PNG（`snip_frame` 惰性编码一次后缓存 data URL）铺满全屏当背景、盖住一切实时变化，选区外的桌面用 `box-shadow: 0 0 0 9999px rgba(3,5,10,.5)` 压暗。开始抓帧前先把桌面上的贴图窗都 `hide()`（并等 90ms 让 DWM 收走），免得把自己钉过的图截进去；无论复制、保存、贴图还是取消，`finish` 结束时都按截图前的 `prev_fullscreen / prev_visible` 恢复主窗并重新显示被收起的贴图。
2. **坐标只有一处换算：物理像素相对帧。** 前端选区用 CSS 像素记录拖动起点与终点，按 `frame.width / innerWidth`、`frame.height / innerHeight` 换算成冻结帧的物理像素再发给 `snip_finish`（浮动条上的尺寸胶囊显示的就是这个数）；后端 `clamp_rect` 再把矩形夹进帧内、裁掉越界与零尺寸，`crop_bgra` 按行拷贝并强制 alpha=255。这样在 175% 缩放（本机 3840×2400 物理屏 / WebView 比 2.1875）下框出来的就是所见的那一块，不会偏移。贴图窗的位置与大小用逻辑像素存 `stickers` 表，拖动结束后 `sticker_move` 读窗口实际 `outer_position() / scale_factor()` 落库；贴图 PNG 单独落在 `<数据目录>\stickers\shot_<ms>.png`，与剪贴板图片目录分开。
3. **贴图是独立 WebView 窗口，不是主窗里的绝对定位元素。** 只有独立窗口才能盖在其他应用之上（`always_on_top` + `skip_taskbar` + `decorations(false)` + `transparent(true)` + `shadow(false)`），前端 `views/Sticker.vue` 由 `main.ts` 按 `?sticker=<id>` 直接挂载，透明背景里只画那张图与悬停工具条；鼠标按下就 `startDragging()` 交给系统拖窗。新增迁移 `M0018` 的 `stickers(id, path, x, y, w, h, created_at)`；主窗关闭或托盘退出前先 `snip::mark_exiting()`，贴图窗销毁回调看到退出标志就不删记录（否则每次退出都会把要留到下次启动的贴图清空）；反过来，运行期间贴图窗若被关掉，销毁回调会顺手清掉那一行与 PNG。`snip_finish` 写成 `async` 命令——Windows 上同步命令在主线程里建 WebView 窗会死锁（wry 已知问题）；动态创建的贴图窗还得照抄主窗 `additionalBrowserArgs`（同一 WebView2 user data 目录下环境参数不一致会返回 `0x8007139F`）。

**实现与验证**

- `helm/app/src-tauri/src/snip.rs`（新）：`Snip`（`Mutex<Option<Session>>`）、`start / frame / finish / restore_main`、`bgra_to_rgba / crop_bgra / encode_png`、`clamp_rect`、`shot_stem / unique_path / save_shot`（`Helm截图_YYYYMMDD_HHMMSS.png`，重名自动 `_2`、`_3`）、`db_list / db_get / db_insert / db_move / db_delete`、`store_sticker / purge_sticker / open_sticker_by_id / restore_stickers / sticker_view / sticker_ready / sticker_move / sticker_copy / sticker_close`；纯函数与贴图表 CRUD 共 6 个单测。
- `helm/app/src-tauri/src/db.rs`：迁移 `M0018` 建 `stickers` 表（`user_version` 17 → 18）。`commands.rs` 新增 8 条命令：`snip_start / snip_frame / snip_finish / sticker_view / sticker_ready / sticker_move / sticker_copy / sticker_close`（注册进 `lib.rs`，命令数 115 → 123）；`lib.rs` 全局快捷键多注册一个 `Ctrl+Shift+A`（与主键用 `sc.id()` 区分派发），托盘退出与主窗销毁先置退出标志再 `app.exit(0)`。
- `helm/app/src/lib/snip.ts` + `components/SnipOverlay.vue`：`snipFrame / snipping / snipHasRect / snipBusy` 状态，`startSnip() / loadSnipFrame() / finishSnip(action, rect?)`；覆盖层监听 `window` 捕获阶段键盘（`Esc` 取消、`Enter` 有选区即复制、`Tab` 不穿透），指针拖动小于 4px 视为未选，动作条 `pointerdown.stop` 防误触。`views/Sticker.vue`：`sticker_view` 取图 → `sticker_ready` 显示，`onMoved` 220ms 防抖 + 失焦补写调 `sticker_move`，`sticker_copy` 复制回剪贴板、`sticker_close` 删记录并关窗。
- 入口四处：`TitleBar.vue` 相机按钮、`CommandPalette.vue` 动作首项「截图」（可搜 `截图 / 截屏 / snip / shot / screenshot / 贴图`）、`KeymapPanel.vue` 系统级键位行、`ClipsView.vue` 顶部「截图」按钮；`capabilities/default.json` 的 `windows` 扩为 `["main", "sticker-*"]`；`ipc.ts` 加全部 mock（浏览器预览里 `snip_start` 抛「截图只在 Helm 桌面端可用」）。
- 版本 0.41.0 → 0.42.0（`package.json` / `package-lock.json` / `Cargo.toml` / `Cargo.lock` / `tauri.conf.json` / `ipc.ts` mock）；`cargo test --lib` **220 passed**；`vue-tsc --noEmit` 与 `npm run build` EXIT=0；release 重建（`Helm.exe` 0.42.0）并重打安装包 `Helm_0.42.0_arm64-setup.exe`。真机 CDP 验收（真实 Rust 后端）覆盖：相机按钮打开覆盖层、拖动选区与物理像素尺寸胶囊、动作条四个按钮、复制写入剪贴板并进剪贴板历史、保存到 `图片\Helm截图`、贴到桌面生成透明置顶贴图窗、贴图拖动后位置落库、贴图复制与关闭删记录、重启恢复贴图、退出后记录保留。
- 已知限制：一次只截主窗所在显示器，不做跨屏选区；不做滚动长截图 / 窗口自动吸附 / 标注涂鸦；贴图没有缩放把手与旋转；贴图窗是透明无边框 WebView，四角圆角与描边靠 CSS 画（`Sticker.vue`），实际观感由 WebView2 的透明窗实现决定；`Ctrl+Shift+A` 是系统级全局键，若被其他程序占用会在启动时注册失败并写 stderr（主快捷键 `Ctrl+Shift+Space` 不受影响）。

---
## v0.41 全局搜索 · 一个输入框查遍六个来源（FTS5 + 高亮 + 定位跳转）

到 v0.40 为止「命令面板」只在前端内存里过滤笔记 / 待办 / 应用三份列表：剪贴板、日历、记忆和笔记正文都搜不到，选中也只会跳到那个页面，不会定位到具体那一条。这一版把 PRODUCT P1 里最后一块「全局搜索（FTS5）」接上：`Ctrl+K` 背后换成新 Rust 命令 `search_all`，一次查笔记、待办、剪贴板、日历、记忆、应用六个来源，按相关度跨来源混排，命中词在标题与摘要里高亮，`Enter` 直接打开到那一条。

**三条决定**

1. **FTS5 管整词排序，LIKE 补子串召回。** `notes_fts / todos_fts` 的 unicode61 分词把一整段连续中文当成一个 token，「设计稿」很难命中「移动端设计稿配色」，只靠 MATCH 会漏掉大部分中文。所以笔记 / 待办先走 FTS5 拿 bm25 rank 加分，再用转义后的 LIKE 对标题 / 正文补子串命中，两边按 id 合并去重；FTS 出任何错都只是少一份加分，不拖垮整次搜索。剪贴板（只查文本 `content`，图片不做内容识别）/ 应用（名称）/ 日历（标题 + 备注）/ 记忆（`value`，三层都搜）量小、没建索引，直接 LIKE（`% _ \` 转义）。多词按「每个词都出现」取 AND。
2. **高亮与片段只有一处真相。** 每条结果带 `title_parts / snippet_parts`（`{text, hit}` 段数组），由 Rust 按字符（不是字节）切好、带上截断省略号，前端只把 `hit=true` 的段包一层 `<mark>`。六来源各有底分（笔记 6 / 待办 5 / 应用 4 / 记忆 4 / 日历 3.5 / 剪贴板 2）再加命中质量，`score` 可在不同来源间直接比较；同分按时间新→旧、再按 key 稳定排序；`limit` 默认 40、夹在 1–200，空 / 纯空白查询返回空表（空输入时面板显示动作建议）。
3. **选中不只切页，要开到那一条。** 前端经 `lib/bus.ts` 给目标视图留定位信号：`focusNote(id) / focusTodo(id) / focusClip(id) / focusEvent(startAt) / focusMemory(key, layer)`。定位时会先清掉挡路的搜索词 / 筛选：笔记选中那条并加载正文；待办切到「全部」、取消隐藏已完成并展开详情（不在当前列表里就 `todo_get` 补进来，闪 2.2 秒）；剪贴板滚到并高亮那一行；日历切到它所在的那一周、滚到可见处并闪 2.6 秒；记忆面板切到对应页签（核心 / 候选）并高亮约 2.6 秒；应用直接 `app_launch`。

**实现与验证**

- `helm/app/src-tauri/src/search.rs`（新）：`search_all(db, q, limit) -> Vec<Hit>`，`Hit { kind, id, key, title, snippet, title_parts, snippet_parts, score, ts, memory_layer, clip_kind, category, done }`；同时有大量单测（FTS + LIKE 去重、中文子串、多词 AND、特殊字符按字面、排序与截断、按字符截断不切坏中文）。
- `commands.rs` 新命令 `search_all(q, limit?)`（`commands::search_all` 注册进 `lib.rs`，命令数 113 → 115）；`ipc.ts` 加 `SearchHit / Seg` 类型与 mock 的简化版 `search_all`。
- `CommandPalette.vue`：九档范围（全部 / 笔记 / 待办 / 剪贴板 / 日历 / 记忆 / 应用 / 动作 / Agent），`> @ #` 前缀直切动作 / 应用 / 笔记；140ms 防抖 + 请求序号防乱序；结果右侧来源标签（待办 · 已完成 / 剪贴板 · 代码 / 日历 · 工作 / 记忆 · 候选 …）；一条没命中时保留一行「问 Agent：…」。
- `lib/bus.ts` 与视图接线：`NotesView / TodosView / ClipsView / CalendarView / MemoryPanel` 消费定位信号（消费后清空，行短暂 `.hot` 高亮并 `scrollIntoView`）。
- 版本 0.40.0 → 0.41.0（`package.json` / `package-lock.json` / `Cargo.toml` / `Cargo.lock` / `tauri.conf.json` / `ipc.ts` mock）；`cargo test --lib` **214 passed**；`vue-tsc --noEmit` 与 `npm run build` EXIT=0；release 重建（`Helm.exe` 0.41.0）并重打安装包 `Helm_0.41.0_arm64-setup.exe`。真机 CDP 验收（真实 Rust 后端）：六来源混排与 `<mark>` 高亮、九档与 Tab / Shift+Tab 循环、方向键与滚动、140ms 防抖下快速输入、Escape 先清词再关闭；`Enter` 逐个验证待办（展开 id 9）/ 笔记（选中 id 4）/ 日历（热行 id 5）/ 记忆核心与候选 / 剪贴板（热行 id 17）/ 应用 / 动作；`search_all` 直测 `limit` 夹逼、空与纯空白、无结果、特殊字符（引号 / `%` / `_` / `*` / 冒号 / 括号 / `AND OR NEAR` / `title:`）不报错；深色与亮色两套主题下检查了搜索面板的可读性。
- 已知限制：原型 `prototype/index.html` 仍是静态演示行（没有数据库，不参与真身后端搜索）；剪贴板图片只按类型名 / 路径匹配，不做图片内容识别；一条 `search_all` 结果不含 Agent 对话历史；`limit` 上限 200；仍无结果时的那行「问 Agent」按 Enter 会真的提交一个 Agent 任务。

---
## v0.40 亮色主题 · 一套 token 两套皮肤，跟随系统 / 深色 / 亮色三档

到 v0.39 为止 Helm 只有深色一套皮肤：颜色 token 写死在 `tokens.css` 的 `:root` 里，组件里还有几百处「深色专用」的半透明白边、暗底遮罩和亮青柠文字色。这一版把 PRODUCT P1 里最后一块「亮色主题」接上：设置 · 通用 · 外观的「主题」从「深色为唯一主题」改为三档分段按钮（跟随系统 / 深色 / 亮色），切换即时生效、写进 `pref.v1.theme`，并在启动首帧绘制之前就挂好，不闪黑。

**三条决定**

1. **两套皮肤只换 CSS 变量，组件不写分支。** 主题挂在 `<html data-theme="dark|light">` 上，`tokens.css` 的 `:root` 保持原深色值不变，新增 `:root[data-theme="light"]` 只覆盖颜色 token；组件里不出现 `v-if="isLight"` 这类判断。原来直接写在组件里的颜色全部收回 token：深色底（浮层/菜单/抽屉）用 `--surface / --surface-2 / --surface-solid / --surface-menu`，遮罩用 `--scrim / --scrim-soft`，白色半透明高光与边框用 `--tint-rgb` 通道（`rgb(var(--tint-rgb) / α)`，亮色下换成深墨绿），暗底凹槽用 `--well`，阴影用 `--shadow-float / --shadow-card`，壳层光晕用 `--shell-glow-a/b`。除 `tokens.css` 外整个 `src/` 不再有 hex / rgba 字面量。
2. **强调色分「填充档」与「文字档」。** 原来 `--lime / --cyan / --amber / --red / --violet` 既当实心按钮底、圆点、进度条，又当 12px 小字和图标颜色——亮底上亮青柠与亮青完全读不清。亮色下这五个「填充档」保持原值不动（青柠实心按钮仍是亮青柠配墨色 `--ink` 字），另设五个「文字档」`--accent-fg / --cyan-fg / --amber-fg / --red-fg / --violet-fg`：深色下等于原值，亮色下压暗（`--accent-fg #3f6b00`、`--cyan-fg #0b6e82`、`--amber-fg #9a4f05`、`--red-fg #b83228`、`--violet-fg #5d3ec4`）；2px 细线（进度环、事件条左边框、图例、选中条）单独走 `--accent-line #6a9a10`，淡染底走 `--lime-rgb / --cyan-rgb / …` 通道（亮色下换成压暗通道）。
3. **默认跟随系统，且原生壳与 CSS 一起换。** 旧库没有 `theme` 字段时按 `system` 处理：系统是深色就完全等同旧观感；系统是浅色，首次升级会直接看到亮色——设置页可以改回固定深色。前端 `applyTheme()` 改 `<html data-theme>` 后调用新命令 `ui_set_theme(theme, follow)`，Rust 侧同时设 WebView2 底色（亮 `#f3f1e9` / 深 `#05060a`，防拉伸或重绘时露黑边）与原生窗口主题（滚动条、右键菜单、日期选择器跟着变深/变浅）；两者都失败只记日志不抛错。**`follow` 是关键**：固定深/亮时后端调 `win.set_theme(Some(Dark/Light))`，而「跟随系统」必须传 `follow=true` 让后端调 `win.set_theme(None)`，把 WebView2 的 preferred color scheme 放回 Auto——这个坑在真机验证时才暴露：`Some(..)` 会经 tao → wry 调 WebView2 的 `SetPreferredColorScheme`，把页面的 `prefers-color-scheme` 钉死在传入值上，之后即使偏好改回 `system`，`matchMedia` 仍报上一次钉住的皮肤，「跟随系统」看起来卡死在亮色。改传 `None` 后系统深浅重新可达。

**实现与验证**

- `helm/app/src/styles/tokens.css`：`:root` 保持原深色值并新增主题层 token（`--tint-rgb / --hi / --well / --scrim / --scrim-soft / --shadow-float / --shadow-card / --ink / --surface* / --shell-glow-a/b / --accent-fg / --cyan-fg / --amber-fg / --red-fg / --violet-fg / --accent-line / --focus-ring / --coral-fg / --ok-fg / --event` 与五个 `*-rgb` 通道）；新增 `:root[data-theme="light"]` 整段亮色覆盖（暖纸底 `--bg #f3f1e9 / --bg2 #ece9df`、纸白面板 `--panel rgba(255,255,255,.72) / --panel-2 rgba(255,255,255,.9)`、墨色字 `--text #161b14 / --muted #56604c / --faint #7d8672`、深色描边 `--line rgba(20,24,16,.1) / --line-2 rgba(20,24,16,.2)`、`--tint-rgb: 22 28 18`、`--surface rgba(252,251,247,.94)` 等）；焦点圈与滚动条滑块改用主题 token；另加一条全局规则把「速达」字母图标在亮色下换成深字浅底（`AppsView.vue` 的 `hsl(var(--h) …)` 图标）。
- `helm/app/src/lib/prefs.ts`：`Prefs.theme: "system" | "dark" | "light"`（默认 `system`，`loadPrefs` 只接受这三个值）；新增 `resolvedTheme() / applyTheme() / setTheme() / watchSystemTheme()`（`matchMedia('(prefers-color-scheme: dark)')` 监听只绑一次，仅 `system` 时重挂）。`applyTheme()` 调 `ui_set_theme` 时带 `follow: prefs.theme === "system"`。`App.vue` 在 `onMounted` 里读完偏好、调 `app_ready` 之前先 `applyTheme(); watchSystemTheme();`，并 `watch(() => prefs.theme, () => applyTheme())` 让切换即时生效。
- `helm/app/src-tauri/src/commands.rs`：新命令 `ui_set_theme(theme, follow)`（`light` / `dark`，其它返回「不认识的主题」）。`follow=false`：`win.set_theme(Some(Light/Dark))` + `win.set_background_color(对应底色)`；`follow=true`：`win.set_theme(None)` 恢复 WebView2 的 Auto，再按 `win.theme()` 读回的当前原生主题选底色（`Dark` → `#05060a`，否则 `#f3f1e9`），最后 `win.set_background_color(...)`。`lib.rs` 登记（命令 112 → 113 个）。`tauri.conf.json` 建窗底色仍是深色 `#05060a`，首帧前由前端切到实际主题。`ipc.ts` 的浏览器 mock 补了原本漏掉的 `ui_set_theme: () => null`。
- `SettingsView.vue` 通用 · 外观：「主题」行改为三档 `.seg.themepick`（跟随系统 / 深色 / 亮色），下方提示「现在 深色/亮色 · 跟随系统会跟着 Windows 的「应用模式」在深浅之间自动切换；深色是 Helm 的默认皮肤」；`setPref('theme', …)` 写 `pref.v1` 并触发上面的 watcher。
- 组件收口（全部改为 token，不再有组件内颜色字面量）：`App.vue` 壳层三层背景、toast、序列提示条；`Dock.vue / CommandPalette.vue / AgentDrawer.vue / NotifyPanel.vue / SkillPanel.vue / ChangePanel.vue / ToolPanel.vue / TasksPanel.vue / MemoryPanel.vue / KeymapPanel.vue / FirstRun.vue / ModelPill.vue / TitleBar.vue / Sidebar.vue` 等浮层与面板底、边、遮罩；`CalendarView.vue / CalendarCard.vue`（分类色：工作 `--accent-line`、个人 `--violet-fg`、提醒 `--red-fg`；当前时刻线 `--event`）；`FocusOverlay.vue`（遮罩底改 `var(--bg)`）；`TodayCard.vue / FocusCard.vue` 进度环改 `--accent-line`；`ClipCard.vue / ClipsView.vue` 剪贴板图片图标渐变；`AgentCard.vue` 光球高光；速达图标见上。
- 版本 0.39.0 → 0.40.0（`package.json` / `package-lock.json` / `Cargo.toml` / `tauri.conf.json` / `ipc.ts` mock 的 `app_info` 与 `helm-mock`）；`cargo test --lib` **201 passed**；`vue-tsc --noEmit` EXIT=0；release 重建 + 自写 NSIS 安装包重打 `Helm_0.40.0_arm64-setup.exe`。真机 CDP 验证（`tauri.localhost`，系统为深色）：启动为深色；点「亮色」后 `<html data-theme>` 立即变 `light`、body 底色 `rgb(243,241,233)`、设置窗底 `rgba(252,251,247,.97)`，重载后保持亮色；点「深色」回到 `rgb(5,6,10)` 且重载保持；点「跟随系统」后 `prefers-color-scheme` 恢复 `dark`、`data-theme` 回到 `dark`，不再卡在上一次钉住的皮肤。
- 已知限制：亮色是暖纸底 + 深墨字的一套手调 token，只保证 WCAG 可读的对比（文字档强调色都在 4.5:1 以上量级），没有独立的「高对比」档；浏览器 mock 模式（`npm run dev`）下 `ui_set_theme` 是空操作，只切 CSS；深色仍是默认皮肤，跟随系统只在系统为浅色时才会切到亮色；截图无边框（decorations:false）所以原生标题栏深浅不影响观感，`win.set_theme` 在 Windows 上真正的作用点是 WebView2 的 preferred color scheme（滚动条、表单控件、原生菜单随之变），也因此跟随系统时必须传 `None` 而不能钉死某个值。

---

## v0.39 MCP 客户端 · 把外部 MCP 服务器当按需加载的工具接进来

到 v0.38 为止，Helm 的 Agent 只有 44 个原生工具；docs/TOOLS.md §10 早就规划了 MCP 客户端，但代码里一行都没有。这一版把 MCP（Model Context Protocol）客户端做进真身：设置页新增「MCP」分页，可以接入 stdio 子进程或 Streamable HTTP 两种传输的外部服务器，列出它们的工具、给每台服务器单独设权限；Agent 侧不把 MCP 工具常驻塞进上下文，仍然靠 `tool.search` 搜到、命中后下一轮才进 schema，调用结果一律标 `untrusted`，且不进撤销账本。

**三条决定**

1. **MCP 工具不进静态目录，运行时合成 Spec。** `agent.rs` 的 `Spec` 改为拥有所有权的 `String`（`params` 为 `Arc<Value>`），新增 `mcp_tool_specs / mcp_spec_of / score_of_mcp / resolve_spec / mcp_run_tool`：工具暴露名 `mcp__<server>__<tool>`（小写字母数字与 `-` 保留、其它字符折成 `_`，超 64 字截断加 FNV-1a 短哈希）。`schema_plan` 只在原生工具之后追加「`tool.search` 已命中过」的 MCP 工具，仍受每轮 13 个上限约束并记 `router.trim`；技能白名单任务里 MCP 不可见也不可搜（`tool_search` 对 MCP 候选同样过滤 deny/active）。
2. **每台服务器一套权限，默认最小授权。** 权限存独立设置 `mcp.perms`（server → `auto / ask / deny`），不进 `pref.v1`（前端只认 44 个原生工具名，规则引擎的整工具规则也只校验原生名）。`perm_of` 对 `mcp__*` 先看精确名，再看 `mcp__<slug>__*` 服务器级覆盖；无覆盖时：全部工具 `readOnlyHint: true` → 自动放行，只要有一个可能改状态的工具 → 每次调用都要问。`drive / approve` 统一走 `resolve_spec`，审批文案 `verb_of / short_args / impact_of` 对 MCP 给了人类可读的动词与摘要（含「是外部工具，结果不能直接触发本机高风险操作」）。
3. **外部内容一律不可信、不可撤销。** `mcp_run_tool` 的结果 data 带 `untrusted: true`（失败结果也带），接入已有的 `has_fresh_untrusted` 护栏——刚拿到外部内容后，下一轮任何 risk ≥ 2 的高风险动作必须用户点头。`changes::record` 不认 `mcp__*`，所以外部工具的调用只进事件流、不产生 undoToken/checkpoint（界面与文档都说明「进不了撤销账本」）；子 Agent（`task.spawn`）与 `skill.run` 都不继承 MCP 工具。

**实现与验证**

- 新文件 `helm/app/src-tauri/src/mcp.rs`：配置 `mcp.v1`（最多 50 台，同名覆盖；`normalize` 校验名字/命令或 URL/超时 1s–300s，拒绝明文校验失败；`mcp_save` 会先断开旧的同名连接）；stdio 传输（`std::process::Command` 拉起，按行 JSON-RPC，`initialize` → `notifications/initialized` → `tools/list` 自动分页最多 10 页/200 个工具 → `tools/call`；连接常驻、stdout 读取线程 10s 超时）；Streamable HTTP（`ureq` + 系统 native-tls，POST JSON 接受 `application/json` 或 `text/event-stream` 的 SSE 回包，维护 `Mcp-Session-Id` 会话，兼容分页 `nextCursor`）；工具清单缓存 30s（失败 20s）；`mcp_call` 把 content 数组拍平成 `(is_error, text, structured)`，图片/音频只留占位不内嵌 base64，文本上限 20000 字；失败隔离——一台连不上/超时只影响它自己，错误码 `mcp_timeout / mcp_transport / mcp_denied / mcp_tool_error / mcp_protocol` 等。`list_servers / test_server / call / set_perm / remove` 为对 Agent 与命令层暴露的 API。
- `commands.rs` +5 命令：`mcp_list`（async，走 `spawn_blocking`）、`mcp_save`、`mcp_remove`、`mcp_test`（async）、`mcp_set_perm`；`lib.rs` 加 `mod mcp;` 并在 `generate_handler` 登记（命令 107 → 112 个）。
- 前端 `SettingsView.vue` 新增 MCP 页签（侧栏徽标显示服务器数量）：服务器卡片（传输类型、状态徽标「连通 · 延迟 · 工具数 / 连不上 / 已停用 / 还没测过」、命令或 URL、serverInfo 与协议版本、错误条、测试 / 编辑 / 停用启用 / 二次确认删除）、权限四档（默认 / 自动 / 询问 / 禁用）与工具清单（只读 / 可能改状态标签、原始名与暴露名、前 6 个可展开全部）、新建/编辑表单（名字、传输切换、启动命令、参数与 env 每行一个、URL 与 headers、超时、启用开关，明文凭证提示）。注意：MCP 不在 `agent.rs` 的静态 `all_specs` 里，所以「工具面板 44 个」计数保持不变。
- 测试：`mcp.rs` 8 个单测（`normalize` 校验、暴露名清洗与截断、`parse_tools` 读注解与分页合并、SSE 解析跳过注释/通知并按 id 匹配、`flatten_result` 各种 content 形状、stdio 常驻子进程账本 5→15 证明连接复用、stdio 超时与失败隔离、HTTP JSON 与 SSE 双形态 + 会话计数 + 401 不拖累其他服务器）；`agent.rs` 6 个集成测试（MCP 懒加载：不搜只有 9 个常驻，搜到后进 schema、再搜原生时被 trim 并记事件；权限默认矩阵与服务器级覆盖；调用标 untrusted 且不可撤销；外部结果触发下一次高风险动作的护栏；审批文案可读；13 个上限与技能白名单）。`cargo test --lib`：**201 passed**（原 187 + 8 + 6）。测试桩 `src-tauri/tests/mock_mcp.mjs`（stdio：echo/add/boom/slow/hang）与 `tests/mock_mcp_http.mjs`（Streamable HTTP：会话、SSE、401），需要本机 node（`HELM_TEST_NODE` 可覆盖）。
- `vue-tsc --noEmit` EXIT=0；版本 0.38.0 → 0.39.0（`package.json` / `package-lock.json` / `Cargo.toml` / `tauri.conf.json` / `ipc.ts` mock app_info 同步）；release 重建 + `npm run bundle:nsis` 重打 `Helm_0.39.0_arm64-setup.exe`。
- 已知限制：MCP 工具只给主 Agent 用（子 Agent 与技能子循环不继承）；MCP 在浏览器 mock 模式下只是内存演示数据；`env` / `headers` 里的凭证明文存于本机数据库，建议只填只读令牌；不支持 OAuth 授权流程与 resources/prompts。

---

## v0.38 应用图标 · 青柠渐变圆角方块 + 几何 H，全套位图替换占位图

到 v0.37 为止 `src-tauri/icons/` 里还是一张 224 字节的占位图：托盘、任务栏、窗口图标、安装向导、开始菜单快捷方式全是默认灰框。这一版按 DESIGN §7.5（圆角方块 + 字母 H、酸橙绿渐变、1px 内高光、不用 emoji）用 Pillow 画了真图标，并把同一套图形用到安装向导与标题栏。

**三条决定**

1. **一枚图形，全部尺寸从同一份绘制代码出。** `src-tauri/installer/make-art.py` 新增 `helm_tile(size, ss)`：竖向渐变 #d8ff84 → #b8ee4e 的青柠圆角方块（圆角 22.2%），里面是两根圆角竖笔 + 横杠组成的几何 H（深色 #05080c）；按 2–8× 超采样后 LANCZOS 缩到 32 / 128 / 256 / 512、`icon.ico`（16/24/32/48/64/128/256 多帧）与 `icon.png`。小尺寸下比 Bahnschrift 字体的 H 更清楚（字体的 H 在 32px 以下发虚）。
2. **安装向导与应用图标同源。** `welcome.bmp` 顶部原来用字体画的 H 方块换成同一个 `helm_tile(42)`，安装向导、开始菜单快捷方式、卸载项 `DisplayIcon` 与运行中的托盘/任务栏因此长得一样；`header.bmp` 不变（圆点 + HELM 字标）。
3. **标题栏的发光圆点换成同一枚图标。** `TitleBar.vue` 用 Vite 静态导入 `../../src-tauri/icons/128x128.png`（打包成 `dist/assets/128x128-*.png`，文件大小 4.7 KB），版本号仍跟在字标右侧；`index.html` 加 `<link rel="icon" href="/favicon.png">`（`public/favicon.png` 是 128 的同一枚图），浏览器预览也有标签页图标。原型 `prototype/index.html` 的顶栏本来就是青柠方块 H + HELM 字标，真身这次与原型对齐。

**实现与验证**

- 版本 0.37.0 → 0.38.0（`package.json` / `package-lock.json` / `Cargo.toml` / `tauri.conf.json` / `ipc.ts` mock app_info 同步）；重跑 `make-art.py` 重新生成 `icons/`、`header.bmp`、`welcome.bmp`。
- `vue-tsc --noEmit` EXIT=0；`npm run tauri build -- --no-bundle` 重建 release（日志 `%TEMP%\helm_release_v038.log`），产物复制到仓库根 `Helm.exe`。
- 真机 CDP（`tauri.localhost`）：`.title .mark` 存在且加载成功（naturalWidth 128）、`.ver` = v0.38.0；`.title .dot` 已不存在。`npm run bundle:nsis` 重打安装包 `Helm_0.38.0_arm64-setup.exe`，静默安装后 `%LOCALAPPDATA%\Programs\Helm\helm.exe` 文件版本 0.38.0，安装向导位图与图标为同一枚 H；卸载后清理干净。

---

## v0.37 可交付 · 真实版本号与自建 NSIS 安装包

到 v0.36 为止，仓库里只有一个裸的 `helm.exe`：标题栏写着「0.1.0 · 骨架」，没有安装入口。这一版把版本号对齐到 0.37.0（从后端 `app_info` 读，不在前端写死），并在 Tauri 自带打包器拿不到插件的情况下，用本机 NSIS 3.13 直接产出可安装、可卸载的安装包：`Helm_0.37.0_arm64-setup.exe`（3.19 MB）。

**三条决定**

1. **版本只有一个来源。** `package.json`、`package-lock.json`、`Cargo.toml`、`tauri.conf.json` 同为 0.37.0；标题栏 `.ver` 与设置页 `SETTINGS · x` 都改为调 `app_info` 取 version，mock 同步。屏幕上的「0.1.0 · 骨架」不再出现。
2. **不用 Tauri 的 NSIS 目标，自己写 `installer.nsi`。** Tauri 打包器要下载的 `nsis_tauri_utils.dll` 被本机 Windows Defender 判为威胁并隔离（ThreatID 2147927547），不能也不该绕过；`src-tauri/installer/installer.nsi` 只用 NSIS 自带的 `nsExec / System / FileFunc` 插件，Modern UI 2 中文界面（自带生成的 `header.bmp / welcome.bmp`，`make-art.py` 可重画），当前用户权限安装到 `%LOCALAPPDATA%\Programs\Helm`。
3. **卸载只删程序，不动数据。** 安装写 HKCU 卸载项 `app.helm.desktop`（显示在「设置 · 应用」里）与 `Software\Helm\Installer\InstallDir`，开始菜单放 `Helm.lnk`；卸载删程序、快捷方式与注册表项，`%APPDATA%\Helm`（笔记、待办、记忆、回收站）保留。

**实现与验证**

- `helm/app/src-tauri/installer/`：`installer.nsi`（安装 4 页 / 卸载 2 页，Unicode，LZMA 压缩，安装与卸载前先体面地停掉运行中的 helm.exe）、`build-installer.mjs`（校验三处版本一致 → 读 PE 头判架构 → 调 makensis → 打印 sha256 并复制到仓库根）、`make-art.py` + `header.bmp / welcome.bmp`。在 `helm/app` 下 `npm run bundle:nsis` 即可重新出品；环境变量 `NSIS_EXE` / `HELM_RELEASE_EXE` 可覆盖默认路径。
- 真机验证（2026-12-17，ARM64）：静默 `/S` 安装退出码 0，`%LOCALAPPDATA%\Programs\Helm\helm.exe` 与 release 哈希一致、文件版本 0.37.0；HKCU 卸载项 DisplayName Helm / DisplayVersion 0.37.0 / QuietUninstallString 正确；开始菜单 `Helm.lnk` 指向已安装 exe。启动已安装的 Helm：CDP 标题 Helm、`.ver` = v0.37.0、`.brand` = HELM v0.37.0、首屏九卡正常、数据库落 `%APPDATA%\Roaming\Helm\app.db`。静默 `uninstall.exe /S` 退出码 0，安装目录、开始菜单快捷方式、卸载项与 Installer 项全部清掉，`%APPDATA%\Helm\app.db` 仍在。
- 已知限制：安装包目前只产出 ARM64（本机架构）；x64 需在 x64 工具链上重建。注意直接 `Start-Process` 调用安装包可能被系统「打开文件 - 安全警告」挂住，用 `UseShellExecute=false` 的 `Process.Start` 或双击运行即可。

---

## v0.36 界面缩放 · 跟随 Windows 显示缩放，再给应用内五档与快捷键

有用户反馈高分屏上界面文字偏小。Windows 系统缩放（本机 175%）WebView2 本来就跟随；问题出在应用自己的设计稿：正文 13px、标签 7–10px，175% 下还嫌小，而且没有「再放大一档」的入口。这一版给 Helm 加应用内缩放：设置 · 通用 · 外观里五档（90% / 100% / 110% / 125% / 150%），Ctrl + / - / 0 随时细调，落在 `pref.v1.zoom`（75–200，默认 100）。

**三条决定**

1. **缩放走 WebView2 的 SetZoomFactor，不改 CSS 像素。** 新增 Tauri 命令 `ui_set_zoom(scale)`（0.75–2.0），主窗 `set_zoom(scale)` 直接设 WebView2 缩放因子；设计 token 全是 px，缩放因子会等比放大字体、边框与间距，不引入 `zoom` 与 fixed/100vh 的偏差。两套缩放相乘：Windows 系统缩放 175% × 应用 125% = 实测 `devicePixelRatio` 2.1875。
2. **缩放值进 prefs，启动与变化都应用。** `prefs.ts` 新增 `zoom`（clamp 到 75–200）、`ZOOM_OPTIONS` 五档、`ZOOM_LADDER`（75 80 90 100 110 125 150 175 200 供 Ctrl +/- 逐档走）与 `applyZoom / setZoom / zoomStep / zoomReset`；`App.vue` 在 onMounted 与 `watch(prefs.zoom)` 里调 `applyZoom()`。浏览器预览（mock）里没有 Tauri 窗口，降级为 `document.documentElement.style.zoom`。
3. **快捷键与入口对齐已有的键盘体系。** `Ctrl + / =` 放大一档、`Ctrl -` 缩小一档、`Ctrl 0` 回到 100%，放在 `onKey` 最前面、不受输入框限制；设置 · 通用「外观」加「界面大小」行（五档 .seg），同页「键盘」节与 `KeymapPanel` 全局组各补一条说明。

**实现与验证**

- `helm/app/src-tauri/src/commands.rs`：新增 `ui_set_zoom`（范围校验 0.75–2.0，`get_webview_window("main")` → `set_zoom`）；`lib.rs` generate_handler 登记（命令 106 → 107 个）。
- `helm/app/src/lib/prefs.ts`：`ZOOM_MIN / ZOOM_MAX / ZOOM_OPTIONS / ZOOM_LADDER`、`Prefs.zoom`、`applyZoom / setZoom / zoomStep / zoomReset`，`loadPrefs` 读取并 clamp；`lib/ipc.ts` mock 加 `ui_set_zoom`。
- `helm/app/src/App.vue`：onKey 开头处理 Ctrl + / - / 0；onMounted 与 watch 应用缩放。
- `helm/app/src/views/SettingsView.vue`：通用 · 外观「界面大小」行五档 + 当前百分比说明；键盘节补「界面缩放 Ctrl + / - / 0」行。`KeymapPanel.vue` 全局组补「放大界面 / 缩小界面 / 界面回到 100%」三行。
- 验证：`vue-tsc --noEmit` 通过；`cargo check` 通过；全量 `cargo test --lib` 187 passed（本轮无新增单测）。`npm run tauri build -- --no-bundle` 重建 release，复制到仓库根 `Helm.exe`。
- 真机 CDP（release，`tauri.localhost`，本机 Windows 缩放 175%）：初始 dpr 1.75 / innerWidth 2195；设置 · 通用点 125% → dpr 2.1875 / 1756，回 100% → 1.75 / 2195；`Ctrl +=` 两次 dpr 1.75 → 1.925 → 2.1875，`Ctrl -` 回 1.925，`Ctrl 0` 回 1.75；`?` 开键位表能看到三条缩放键；`Ctrl Shift =` 也放大一档。

---

## v0.35 主动触发补齐 · 会前 15 分钟 / 剪贴板堆积 / 长时间空闲，专注状态落库

`sched.rs` 原来只有晨间 08:30 与日终 18:30 两条固定日程；AGENT §8 里的六个触发里，会前、剪贴板堆积、专注开始、长时间空闲四个一直只在设置页有开关、没有后端。这一版把会前 15 分钟、剪贴板堆积 20 条、白天 40 分钟无操作三条事件触发接进每分钟 tick，并把前端专注模式的状态落进 `settings`，让通知闸门里的「专注中先压住」真正生效。

**三条决定**

1. **事件触发走 `check_events`，起跑成功才记账。** 新增 `meeting_due / clip_due / idle_due` 三个探针与 `check_events(db, now, start)`，在 `spawn` 每轮 tick 的固定日程之后依次检查：会前 15 分钟内最近一场非全天日程（`sched.meeting.last` 记 `{id}:{start_at}` 去重，只问一次）；未固定剪贴板 ≥ 20 条（每天一次，`sched.last.clip`）；08:00–22:00 之间且 `away.last_active` 超过 40 分钟（同一段空闲只问一次，`sched.last.idle` 记 active 时间戳）。只有 `agent::start_in` 真起跑成功才写记账 settings，没 Key / 忙 / 预算不够时不丢触发，下一轮再试。
2. **只有晨间与日终算「仪式」，其余三条走通知五道闸。** `agent.rs` 加 `is_ritual_trigger`（只认 `schedule.morning | schedule.evening`）：`finish` 里 ritual 通知不占每天 3 次预算；`schedule.meeting / schedule.clip / schedule.idle` 走普通通知闸门（静音、专注、当天重复、预算 3 次、`notify.day` 计数）。
3. **专注状态由前端写库，其它读。** `lib/focus.ts` 新增 `saveFocusState()`：开始专注写 `focus.state = {running:true, until: Date.now()+left*1000}`，停表或自然结束写 `{running:false, until:0}`；`notify.rs` 的 `focusing()` 本来就只读这个 key，现在终于有人写。专注触发（focus 开关）本身仍是前端行为（静音/遮罩），后端只靠 `focus.state` 压住通知。

**实现与验证**

- `helm/app/src-tauri/src/sched.rs`：常量 `MEETING_LEAD_MIN=15 / CLIP_PILE=20 / IDLE_MIN=40 / IDLE_FROM_MIN=8*60 / IDLE_TO_MIN=22*60`；`meeting_due / mark_meeting / clip_pile / clip_due / idle_due / idle_done / start_event / check_events`；`spawn` 在 `if !model::has_key() { continue; }` 之后、固定日程之后调用 `check_events(...)`。
- `helm/app/src-tauri/src/agent.rs`：`is_ritual_trigger`；`finish` 改用它决定 ritual 标记。
- `helm/app/src/lib/focus.ts`：`saveFocusState()`、`start()` 与 `stopTimer()` 里调用；`helm/app/src/lib/prefs.ts` TRIGGERS 三条说明文案更新；`AgentDrawer.vue` 触发提示补「专注」；`notify.rs` 注释同步。
- 单测新增 4 个（`sched.rs`）：`meeting_fires_fifteen_minutes_before_and_only_once`、`clip_pile_fires_at_twenty_unpinned_once_a_day`、`idle_fires_after_forty_minutes_only_in_daytime_and_once_per_absence`、`check_events_runs_all_three_and_records_each_once`；全量 `cargo test --lib` 187 passed。`vue-tsc --noEmit` 通过。
- 真机 CDP 验证（真库 28 条未固定剪贴板、已配 Key）：启动后 clip 触发起任务 84（通知 1 条、`notify.day` used=3）；`window.__focus.start()/pause()` 确认 `focus.state` 写入 `{running:true,until}` → `{running:false,until:0}`；seed 8 分钟后开始的日程，下一 tick 起任务 85（`schedule.meeting`，带 `pre-meeting` 技能，16k 预算用尽按失败收尾并通知）；`pref.v1.triggers.idle=true` + `away.last_active` 拨到 45 分钟前，下一 tick 起任务 86（`schedule.idle`，done）。验证完 task 84–86、事件、通知、探测日程与相关 settings 已从真库清掉（库回 83 tasks / 9 events / 8 notifications）。

---
## v0.34 子 Agent 留痕 · `task.spawn` 建子任务行，有事件流可展开

v0.27 接上 `task.spawn` 时，口径是「同步只读子循环、不建子任务表行、不继承对话」——子 Agent 跑完只把摘要交回主任务，走了哪些步、调了什么工具、花了多少 token，主事件流里只有一行 `task.spawn` 汇总；出问题时既查不到子任务内部，也没法在抽屉里点开它看。这一版给子 Agent 补上留痕：每次 `task.spawn` 在 `agent_tasks` 建一条带 `parent_id` 的子任务行，属于它自己的事件流、步数、token 和预算单独记；父任务的详情里带出 `children`，抽屉新增「子 Agent」区块，点开就能看子任务每一步。

**三条决定**

1. **子任务是一等任务行，但不进「最近任务 / 今天做过 / 历史」。** 新增迁移 M0017：`agent_tasks` 加 `parent_id INTEGER` + 索引；`Task` 多一个 `parent_id: Option<i64>`。`list / archive / history.search / skills::recent / memory::history / busy / away` 的查询统一加 `parent_id IS NULL`——子任务只挂在父任务详情里，不混进顶层列表，也不抢前台的「忙碌」判断。
2. **子循环带 trace 跑：事件、步数、token 都记账。** `sub_loop_with` 拆出 `sub_loop_core(..., trace: Option<i64>, ...)`（测试用包装保留原签名），真模型版走 `sub_loop_traced`。`task.spawn` 先用 `create_child(db, task_id, goal, role, budget)` 建子任务行，写一条 `router` 起手事件，再把 `trace = Some(child.id)` 传给子循环：每轮思考写 `thought`、每次工具调用（成功 / 未知工具 / 被规则挡）写一条带 `tool` 与 `payload{call_id,args,result}` 的事件并让 `step + 1`，token 累计到子任务自己的 `used_tokens`；收尾写 `result` 并把状态置 `done`（注入被截断的标 `failed` / `INJECTION`）；中途模型报错也把错误与 `failed` 写回子任务行。
3. **抽屉里「子 Agent」独立成块，点开看自己的时间线。** `AgentDetail` 多 `children: Vec<Task>`；`AgentDrawer.vue` 在「时间线」前加「子 Agent」区块：每行显示时间、目标、角色 chip（`task.spawn.<role>` 去掉前缀）、「N 步 · X.Xk/Yk」预算、状态标签；点行调 `agent_detail` 展开该子任务的事件流（起手 / 想法 / 工具 / 收尾 / 出错）。`AgentCard` 与主时间线不变。

**数据与实现**

- `helm/app/src-tauri/src/db.rs`：M0017 `ALTER TABLE agent_tasks ADD COLUMN parent_id INTEGER; CREATE INDEX idx_agent_tasks_parent ON agent_tasks(parent_id)`（迁移到 M0017）。
- `helm/app/src-tauri/src/agent.rs`：`Task.parent_id`、`TASK_COLS` / `row_task`；`create_child`；`Detail.children` 与 `detail()` 查询；`sub_loop_core` / `sub_loop_traced` / `trace_child`；`task_spawn` 建子任务行、写起手事件、返回 `taskId`；`list / archive / history_search / busy` 过滤 `parent_id IS NULL`；`memory.rs`、`skills.rs`、`away.rs` 的同类 SQL 一并过滤。
- `helm/app/src/lib/ipc.ts`：`AgentTask.parent_id`、`AgentDetail.children`；mock 构造补齐。
- `helm/app/src/components/AgentDrawer.vue`：`children` / `kidOpen` / `kidEvents` / `toggleKid`、模板「子 Agent」区块与 `.kid*` 样式；切任务时收起展开。
- `helm/app/src/lib/toolCatalog.ts`：`task.spawn` 描述与 `TOOL_DETAIL` 更新（建子任务行可看事件流，返回值加 `taskId`）。
- 单测新增 1 个（`agent.rs`）：`sub_loop_with_trace_writes_child_events_and_tokens`（子任务行状态 / 步数 / token / 事件带工具名、父事件流不混入、`list` 与 `history_search` 不含子任务）；全量 `cargo test --lib` 183 passed。
- 真机 CDP 验证：往真库 seed 一个父任务（id 84）+ 子任务（id 85，researcher）+ 各自事件，重载后 `agent_recent` 只列顶层任务、`agent_detail(84).children` 带出子任务；`Ctrl J` 开抽屉出现「子 Agent」区块一行，点开展开 4 条子任务事件（起手 / 想法 / note.search / 收尾）；验证完 seed 行已清、库回 83 tasks / 0 子任务。

---
## v0.33 原型补上「最近任务」· 两边入口对齐

真身 `app/` 早在 v0.27 之前就把「最近任务」（AGENT §20.7：收尾超过 24 小时、沉出卡片与抽屉的那一批）接进了 `TasksPanel.vue`，侧栏、G T、命令面板都能开；原型 `prototype/index.html` 一直没补这一块，README 下一步第 1 条挂着的就是这个不对称。这一版把原型补齐：同样的四档筛选、同样的搜索、同样的标签规则与文案，入口也对齐到真身的四处。

**三条决定**

1. **先对文案再对入口。** 标签沿用真身 `TasksPanel.vue` 的规则：`failed` → 失败、`handoff` → 跳过、有可撤 → 改过、有改动但都撤了 → 已撤、否则完成；行内元信息顺序固定为「N 步 · X.Xk token · 触发来源」，再跟「N 处改动 · M 处可撤」，`failed / handoff` 行多一个「接着做」。空态三句、标题下的 stat 行、底栏「只读清单 · 收尾超过 24 小时 · 记录不删」照抄真身。
2. **入口不另发明一套。** 侧栏 rail 在技能与设置之间加「最近任务」按钮（新 `#i-tasks` 图标）；命令面板动作段加「最近任务」；键盘表 G 组从「少用的五个」改成「少用的六个」并加 `G T`；`kmGo('tasks')` 与 `kmRun('t')` 转到 `openTasks()`；G 起手提示与 `?kmseq` 的提示补上 `T`。Esc 与 `kmHome`、`kmGo('esc')` 都带上 `closeTasks()`。
3. **面板是只读演示数据。** 原型里 8 条 `TASKS` 写死（演示基准 2026-11-11 09:41 周五，覆盖 11.11 / 11.10 / 11.09 三天、done / handoff / failed 三态）；点目标只 toast「在抽屉里看这一轮」，点「接着做」只 toast「接着做 · 前面 N 步不用重来」——原型不接真实任务，与原型其它面板一贯的演示口径一致。

**实现与验证**

- `helm/prototype/index.html`：`#i-tasks` symbol；rail `#tasksNav`；`.tk-scrim / .tk-panel / .tk-head / .tk-tabs / .tk-search / .tk-body / .tk-row / .tk-tag / .tk-empty / .tk-foot` 一整套 CSS（560px、z66/67、body.tasks-open 控制）；标记 `#tkScrim / #tkPanel / #tkTabs / #tkInput / #tkBody`；JS 里 `TASKS / TASK_TAB / TASK_Q / taskTag / taskInTab / renderTasks / openTasks / closeTasks`；`palRun` 与命令面板加 `tasks`；`KM_GROUPS` G 组加 `G T`；`kmHome / kmRun / kmGo / keydown Esc / G 起手文案 / kmseq 文案` 全部接上；URL 参数 `?tasks`（配 `&ttab=hand|fail|done`、`&tkq=…` 方便截图与目检）。
- 真身 `helm/app/` 未改代码，仅同步 README 里「原型尚未补这一块」的表述与版本号。
- Edge headless 验过：`?snap&tasks` 全部 8 行（标签 改过/已撤/改过/跳过/改过/失败/完成/跳过 与真身规则一致）、`?snap&tasks&ttab=hand` 只剩 2 行跳过、`?snap&tasks&tkq=zzz` 空态「没有匹配的任务」、`?snap&keys` 键盘表 G 组六行含「G T 最近任务」、`?snap&palette&palq=最近任务` 命令面板命中「最近任务」；Edge CDP 实测 `G` 然后 `T` 打开面板（8 行）、`Esc` 关闭、`window.__ERRS` 为空。

---
## v0.32 模型看图 · 截图与图片以 image_url 附进对话

v0.29 给 `file.read` 接上 PDF / Office、v0.23 给 `screen.capture` 接上 OCR 之后，截图和图片工具交给模型的仍然只有「文件路径 + OCR 文本」——OCR 漏掉的按钮、图表、布局、报错高亮，模型一概看不见，只能照着文字猜。这一版让图片真的进对话：只要当前模型被判定为能看图，`screen.capture` / `file.read`（图片）的结果会以 OpenAI 兼容的 `image_url`（`data:image/png;base64,...`）内容块附在下一轮的消息里，模型先看图再下结论。

**三条决定**

1. **按显式设置或模型名判断「能不能看图」，不确定就不发。** `ModelCfg` 增加 `vision: Option<bool>`（`None` = 自动）：`guess_vision` 按模型名白名单判断（gpt-4o / gpt-4.1 / gpt-5 / claude / gemini / qwen-vl / llava / vision / o1 / o3 / o4-mini / *-vl 等为真，其余为假）；`vision_on(db)` 供 Agent 运行时判断，`ModelState` 多一个 `vision_effective` 给界面展示。宁可少发一张图，也不让纯文本模型因为多出来的 `image_url` 整轮报错。新增 `model_set_vision(mode: auto|on|off)` 命令（`commands.rs` + `lib.rs` 登记）和设置页 · Agent 模型段的三档开关「自动 / 开 / 关」。
2. **图来自工具结果，只附最近两张，不篡改原结果。** `agent.rs` 新增 `tool_image_path`（只认 ok=true 且 `screen.capture` 或 `file.read` 且 `data.format == "image"` 的 `data.path` 是文件）、`image_data_url`（png/jpg/jpeg/gif/webp/bmp → `data:{mime};base64,...`，空文件或超过 5MB 不发）、`image_user_message`。`transcript` 重建历史时收集最近 `MAX_MSG_IMAGES = 2` 张图，在所有事件之后追加一条 `role: user` 的 `content` 数组消息（先一段 text 说明「先看图再下结论，OCR 文字只作辅助」，再每张一个 `image_url`）；技能 / `task.spawn` 子循环里只附最近 1 张。
3. **提示词跟着开关走，不假装看到了。** `system_prompt` 第 11 条按 `vision_on` 分支：开图时告诉模型原图会以 `image_url` 出现、先看图再下结论、看不清就说看不清；关图时明确「只有路径、尺寸和 OCR 文字，别假装看到了图」。失败结果、文本读取、`web.fetch` 等非图片工具不会触发附图。

**数据与实现**

- `helm/app/src-tauri/src/model.rs`：`ModelCfg.vision`、`guess_vision`、`vision_effective`、`vision_on`、`set_vision`、`ModelState.vision_effective`；单测 `vision_guesses_from_model_name_and_can_be_overridden`。
- `helm/app/src-tauri/src/commands.rs` / `lib.rs`：新增并登记 `model_set_vision` 命令。
- `helm/app/src-tauri/src/agent.rs`：`MAX_MSG_IMAGES / MAX_INLINE_IMAGE_BYTES / tool_image_path / image_data_url / image_user_message`；`transcript` 与 `sub_loop_with` 收图；`system_prompt` 第 11 条；单测 3 个（`transcript_attaches_recent_images_only_when_vision_is_on`、`tool_image_path_ignores_text_reads_and_failed_calls`、`sub_loop_sees_image_after_image_tool_when_vision_on`）。
- `helm/app/src/lib/ipc.ts` / `toolCatalog.ts`：`ModelCfgState` 加 `vision` 与 `vision_effective`，mock 补 `model_set_vision`；`screen.capture / file.read` 的工具描述同步。
- `helm/app/src/views/SettingsView.vue`：模型段新增「能不能看图」三档开关与说明行。
- `cargo test --lib` 182 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：设置 · Agent 模型段显示「能不能看图」行，自动态不发图 → 点「开」后 `model_get` 返回 `vision: true, vision_effective: true` 且行文案变「现在会发图」→ 点回「自动」后回到 `vision: null, vision_effective: false`。

---
## v0.31 shell.job 持久化 + 回收站定时清理 · 重启后还认得后台任务

v0.21 接上 `shell.job` 时，后台进程表只活在内存里：应用重启后 `jobs/<id>.json` 不落盘，`status / log / kill` 全报「没有这个后台任务」，还在跑的长任务成了孤儿。回收站也是惰性的：7 天过期条目只在下次有东西进回收站时才被顺手清掉，一个月不删东西就一个月不清理。这一版把两件事一起收口：后台任务元数据落 `数据目录/jobs/<id>.json`，启动时认回、靠进程探测续命；回收站清理交给已有的定时循环每分钟做一次。

**三条决定**

1. **元数据落盘 + Windows 进程探测，重启后仍能 status/log/kill。** `job_start` 把 `JobMeta { id, cmd, cwd, pid, log_path, start_ms, pid_created, killed }` 写到 `jobs/<id>.json`，其中 `pid_created` 取自 `GetProcessTimes` 的 FILETIME，用来防 PID 复用。进程启动时 `shell::restore(db)` 调 `load_jobs` 扫 `jobs/*.json` 认回内存表（`child = None`）；没有 Child 的任务在 `job_state` 里走 `probe_process`：能打开进程且创建时间对得上、`GetExitCodeProcess` 仍是 `STILL_ACTIVE` 且 `WaitForSingleObject(0)` 超时 = `running`；退出码不是 `STILL_ACTIVE` = `exited(code)`；打不开或创建时间对不上 = `Gone`（记为 exited、无退出码）。`job_status` 的 data 多一个 `restarted: child.is_none()` 标记，`job_kill` 对认回的任务同样 `kill_tree` 并把 `killed: true` 写回 meta。
2. **14 天保留期，过期且已结束的任务自动清盘。** `JOB_KEEP_MS = 14 天`：`load_jobs` 遇到 `start_ms` 早于 14 天前且探测结果不是 `Running` 的 meta，把 json 和日志一起删掉；还在跑的旧任务不删，继续认回。`get_job` 的 not_found 提示补上「jobId 在 jobs/ 里保留 14 天；过期了就用 start 重新起」。
3. **回收站 7 天清理交给 sched 的定时循环，不再靠惰性触发。** `sched.rs` 新增 `housekeeping(db)`（调 `files::purge_expired`），在已有的每分钟 tick 里 `now_ms()` 之后顺手跑一次；原有的惰性清理保留。定时器只是把过期条目清掉，不改变「回收站只进不删、7 天可恢复」的口径。

**数据与实现**

- `helm/app/src-tauri/src/shell.rs`：`Job` 的 `child` 改为 `Option<Arc<Mutex<Child>>>`，新增 `pid_created / meta_path / done` 字段；新增 `JobMeta`、`ProcProbe`、`JOB_KEEP_MS`、`jobs_dir / meta_path_of / write_meta / process_created / probe_process / load_jobs`；`job_state` 改为单参数并支持探测；`job()` 的 status/log/kill 分支先 `load_jobs`；`job_start` 写 meta；`job_status` 加 `restarted`；`job_kill` 兼容 `child=None` 并回写 `killed`；新增 `pub fn restore`、`pub fn job_count`。
- `helm/app/src-tauri/src/lib.rs`：setup 里 `shell::restore(&app.state::<AppState>().db)`。
- `helm/app/src-tauri/src/sched.rs`：新增 `housekeeping(db)` 并在循环里调用。
- `helm/app/src-tauri/src/agent.rs`：`shell.job` Spec 描述补「任务元数据落 jobs/，重启后仍可查状态/读日志/kill。不可撤销」。
- `helm/app/src/lib/toolCatalog.ts`：`shell.job` 描述更新（「重启后仍可跟踪（不可撤销）」）。
- 单测新增 4 个（shell.rs：`jobs_survive_a_restart_and_can_still_be_killed / a_job_that_exited_while_helm_was_down_reads_as_exited / stale_jobs_are_cleaned_up_after_fourteen_days`；sched.rs：`housekeeping_purges_expired_trash_entries`）。`cargo test --lib` 178 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：起 `ping -n 400` 后台任务 → 杀 `helm.exe` → 重启后经 Agent 调 `shell.job status/log`，`state=running`、`restarted=true`、日志按 offset 读出；再 `op=kill` 后 meta 的 `killed` 写回 `true`；另用一条 pid 指向外部常驻进程的 meta 验证认回后 `state=running` 且可 `kill`（进程树被结束）。

---
## v0.30 skill.run 整链撤回 · 一个 undoToken 退回整条技能链

v0.27 接上 `skill.run` 时，技能子循环里每一次写操作都会各自记一条 change_log、各自回填单条的 `undoToken`，但工具结果顶层的 `undoToken` 只是最后一步的把手——TOOLS.md 里写的「按步骤撤回」并没有整链口径，一次技能里写了三处得点三次，而且面板里全是散开的子行、看不出它们属于同一次技能。这一版把整条技能链收成一处：`skill.run` 的结果顶层 `undoToken` 退回它 = 把这一轮的所有写操作按倒序一次性撤回来。

**三条决定**

1. **技能汇总行进 change_log，但不进面板、不计数。** `changes::record` 新增 `skill.run` 分支：取 `data.undoTokens` 里的子变更号，落一条 `tool='skill.run'`、`op='run'`、`path='skill · <技能名>'`、`undoable=1` 的汇总行，`undo_token` 存 `{kind:'skill', skill, title, tokens:[change:<id>...], summary, diff}`；没有子写操作则返回 `Ok(None)` 不落账。`changes::list` 四个筛选 SQL 与 `pending()` 都加 `tool<>'skill.run'`——侧栏角标与面板清单只数真实写操作，汇总行只是把手；`agent.rs` 与 `memory.rs` 的历史计数同样排除它，技能任务的历史不会翻倍。
2. **整链撤回按倒序逐条退，重复撤不翻倍。** `changes::undo` 新增 `skill` 分支：`live_skill_children` 从 token 里取子变更号（去重、去自引用、只保留还站着且 `undoable` 的），倒序逐条 `undo`，最后 `settle_skill_groups` 把所有子变更已空的汇总行标 `undone_at`。`undo_checkpoint / undo_task` 的 SQL 也排除 `skill.run`，撤完普通行后统一 `settle_skill_groups` 收口；单独撤掉某条子变更后，汇总行若已无站着的子项也会跟着标已回滚。新增 `undo_with_count` 返回实际退回的写操作数：普通变更 1，技能汇总行 = 仍有效的子变更数，已撤过 0。
3. **`revert` 认 `change:<汇总行>` 也认 `change:<子行>`。** `revert_tool` 改走 `undo_with_count`，返回 `{reverted, undone}`（技能汇总行额外带 `skill: true`），提示「撤回了「skill · inbox-zero」」并一次退回整条链；`undoToken=checkpoint:<N>` 与 `taskId` 仍按原路径返回实际退回数。前端 `skill.run` 的 `TOOL_DETAIL` 撤销口径更新为「整链撤回（undoToken 退整条链）/ 整任务撤回」。

**数据与实现**

- `helm/app/src-tauri/src/changes.rs`：`record` 新增 `skill.run` 分支；`undo` 新增 `skill` 分支；新增 `undo_with_count`、`skill_tokens`、`live_skill_children`、`settle_skill_groups`；`undo_checkpoint / undo_task / pending / list` 全部排除 `tool='skill.run'` 的计数与清单。
- `helm/app/src-tauri/src/agent.rs`：`revert_tool` 的 `change:<N>` 分支改用 `undo_with_count`，`skill.run` Spec 描述补整链把手说明；归档查询的变更计数排除汇总行。
- `helm/app/src-tauri/src/memory.rs`：历史列表的 change_log 计数排除汇总行。
- `helm/app/src/lib/toolCatalog.ts`：`skill.run` 的 `TOOL_DETAIL.undo` 更新。
- 单测新增 3 个（changes.rs：`skill_run_undo_reverts_the_whole_chain_once`、`skill_run_with_no_writes_is_not_logged`；agent.rs：`skill_run_chain_undo_token_reverts_every_write_in_one_call`）。`cargo test --lib` 174 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：往真库塞一条技能汇总行 + 两条笔记子变更，变更面板只列 2 条子行（不显示汇总行）、角标 25 不变（不算汇总行）；逐条撤掉两条子变更后两条均标「已回滚」，汇总行 `undone_at` 自动落定、`pending` 回到 23。

---

## v0.29 file.read 接 PDF / Office · 外部文件内容先过护栏

[TOOLS.md](docs/TOOLS.md) §5 里 `file.read` 的产品口径一直是「文本 / PDF / Office / 图片；带行号；超限截断并标记」，但真身此前只读纯文本与图片，遇到 PDF / `.docx` / `.xlsx` / `.pptx` 直接返回 `unsupported`。这一版把 PDF 与三种现代 Office 文档解析接上，并让文件读取与网页一样标 `untrusted`、检测注入句式。

**三条决定**

1. **PDF 走 `pdf-extract`，Office 直接读 OOXML 的 ZIP，不引第三方转换器。** 新增依赖 `pdf-extract 0.12`、`zip 2.2`、`quick-xml 0.42`（均为 Cargo 缓存内既有 crate）。PDF 用 `extract_text` 抽全文；`.docx` 取 `word/document.xml` 的 `w:t` 并按 `w:p` 分段；`.pptx` 按 `slideN.xml` 数字序排页、页首 `## 第 N 页`；`.xlsx` 读 `workbook.xml` + rels 拿工作表名，按行拼单元格（共享字符串查 `sharedStrings.xml`，布尔转 `TRUE/FALSE`）。老式 `.doc/.xls/.ppt` 返回 `unsupported` 并提示另存为现代格式或贴内容。
2. **大小与输出都有闸，分页/行号口径与文本一致。** 文档上限 10MB（`MAX_DOC_BYTES`，超限 `too_large`），单段 XML 解压上限 20MB（`MAX_XML_PART`），抽出的正文超过 50 万字符截断（`MAX_DOC_CHARS`）；之后与文本分支共用 `offset / limit` 分页（默认 1 / 200，上限 1000），输出仍是 `{:>5} | 行` 的行号格式。`format` 与扩展名对不上返回 `bad_args`，坏 PDF/ZIP 返回 `parse`。
3. **文件内容与网页同级：标 `untrusted`，命中注入句式返回 `INJECTION`。** 文本、PDF、docx/xlsx/pptx 的读取结果 data 带 `untrusted: true`，于是 `has_fresh_untrusted` 的护栏自动生效——刚读过这类内容的同一任务里，risk≥2 的工具必须重新过审批。抽出的正文先过 `web::detect_injection`（改为 `pub(crate)` 复用），命中即返回 `code: `INJECTION``、`retryable: false`、`extra.partial.untrusted = true`，提示「这段文件在指挥我做事，我先停下」。`file.read` 的工具描述与前端 `TOOL_DETAIL` 同步更新。

**数据与实现**

- `helm/app/src-tauri/Cargo.toml`：新增 `pdf-extract = 0.12`、`zip = 2.2`（default-features=false, features=[deflate]）、`quick-xml = 0.42`。
- `helm/app/src-tauri/src/files.rs`：常量 `MAX_DOC_BYTES / MAX_XML_PART / MAX_DOC_CHARS`；`read()` 按扩展名/`format` 分派到 `read_doc`；新增 `injection_err / read_doc / extract_pdf / open_zip / zip_part / xml_reader / attr_val / push_ref / ooxml_paragraph_text / extract_docx / extract_pptx / xlsx_shared_strings / xlsx_sheets / xlsx_sheet_text / extract_xlsx`。
- `helm/app/src-tauri/src/web.rs`：`detect_injection` 改为 `pub(crate)`。
- `helm/app/src-tauri/src/agent.rs`：`file.read` Spec 描述更新（PDF / Office / untrusted / INJECTION）。
- `helm/app/src/lib/toolCatalog.ts`：`file.read` 描述与 `TOOL_DETAIL` 更新（`format?: 'text'|'pdf'|'office'`，返回带 `untrusted`）。
- 单测新增 3 个（files.rs：`docx_xlsx_pptx_text_is_extracted_and_marked_untrusted`、`pdf_text_is_extracted_and_bad_pdf_fails_cleanly`、`read_returns_injection_for_text_and_documents`，测试内手写最小 PDF 与 ZIP 夹具，不联网）。`cargo test --lib` 171 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：工具面板搜 `file` 可见 `file.read` 新描述「文本/PDF/docx/xlsx/pptx，带行号；标 untrusted，检测注入」，header 仍为「44 个原生 · 已接上 44」。

---
## v0.28 参数级规则引擎 · 拒绝压过允许，子循环同样受约束

[ARCHITECTURE.md](docs/ARCHITECTURE.md) §16.5 与 [AGENT.md](docs/AGENT.md) §7 说「比逐工具更细的规则」，原型设置页也早就把它们摆出来了——但真身只做到逐工具权限：`DEFAULT_RULES` 在权限页只是展示，后端的 `Prefs` 只有 `perms` 与 `autonomy`。这一版把参数级规则真正接上：`shell.run(git push:*)`、`file.read(~/.ssh/**)`、`window.focus` 这类写法现在由后端求值，且不只在主循环生效，`task.spawn / skill.run` 的子循环同样受它约束。

**三条决定**

1. **规则是纯函数，判定顺序固定为 拒绝 → 允许 → 询问 → 逐工具 → 默认。** 新增 `Rule { pattern, effect }` 与 `Prefs.rules`，从 `setting pref.v1.rules` 读取，坏规则（空、超过 200 字、括号嵌套/空括号、工具名不在 44 个里、effect 不合法、重复、超过 50 条）直接丢弃不报错，界面不会因为一条手改的坏数据打不开。求值时 `decide_perm` 先按 deny / allow / ask 的顺序找第一条命中的参数规则，命中的 allow 等价于 `auto`；没有命中才落回原来的 `perm_of` 逐工具判定（无括号整工具规则也先在这里被消费）。拒绝永远压过允许——即使后面有一条更宽的 allow。
2. **规则按工具的参数语义取证，不盲目拼字符串。** `split_rule` 拆出 `tool(args)`（支持 `|` 多选一），`rule_subjects` 按工具挑参数：`shell.run / shell.job` 取 `cmd`，`file.read / write / edit / open` 取 `path`，`file.trash` 取 `paths[] / path`，`file.move` 取 `from[] / from / to`，`file.glob / grep` 取 `pattern` 加上 `dir / root`，其余工具取所有字符串参数。路径类先经 `files::norm_for_rule`（展开 `~`、反斜杠转 `/`、合并 `//`、去尾斜杠、小写）再匹配；`*` 是通配、`**` 跨目录、`:*` 或 ` *` 做命令前缀匹配（`git push:*` 匹配 `git push origin main` 但不匹配 `git pushy`），没有通配符的按路径精确或前缀匹配。
3. **审批卡和子循环都交代清楚是哪条规则在管事。** 主循环 `drive` 用 `decide_perm` 取代 `perm_of`：被 deny 时事件文案带上规则原文（「file.read 被规则 file.read(~/.ssh/**) 拒绝了，跳过」），被 ask 时审批 payload 多一个 `rule` 字段，卡片与抽屉在影响文案下面多一行「命中规则 `file.trash(*)`」。子循环里没有停下来问人的余地：`sub_loop_with` 对每条调用同样跑 `decide_perm`，命中 deny 或 ask 一律拒掉并记一步失败（`denied_by_rule`，提示换参数或换工具），不绕过规则。

**数据与实现**

- `helm/app/src-tauri/src/files.rs`：新增 `pub fn norm_for_rule(raw: &str) -> String`（路径规则归一）。
- `helm/app/src-tauri/src/agent.rs`：`Rule` / `Prefs.rules` / `prefs_of` 过滤规则 / `split_rule` / `rule_subjects` / `glob_to_regex` / `subject_matches` / `rule_matches` / `decide_perm`，`perm_of` 开头消费整工具规则；`drive` 与 `sub_loop_with` 改走 `decide_perm`。
- `helm/app/src/lib/prefs.ts`：`Rule` / `RuleEffect` / `validRulePattern`；`Prefs.rules` 与默认值，`loadPrefs` 过滤，`addRule / removeRule / resetRules / ruleCount`。
- `helm/app/src/lib/toolCatalog.ts`：`DEFAULT_RULES` 注释改为「内置示例，真正生效的是 pref.v1.rules」。
- `helm/app/src/views/SettingsView.vue`：权限页「参数级规则」从只读列表改为可编辑：输入框（回车加入）+ 允许/询问/拒绝三档 + 实时格式提示，自定义规则行带移除，内置示例带「照抄」；优先级文案更新。
- `helm/app/src/cards/AgentCard.vue`、`helm/app/src/components/AgentDrawer.vue`：审批卡 `ask.rule` 与「命中规则」行。
- 单测新增 3 个（agent.rs：`param_rules_override_tool_perms_in_order`、`pref_rules_are_loaded_and_bad_ones_dropped`、`sub_loop_refuses_calls_blocked_by_param_rules`）。`cargo test --lib` 168 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：权限页「照抄」→ 加入 `shell.run(git push:*)` → `pref.v1` 出现两条规则 → 移除回空；非法输入时提示与按钮禁用；往库里塞一条带 `rule` 的审批事件，卡片显示「命中规则 file.trash(*)」，裁剪目检排版正常。

---

## v0.27 编排工具收口 · 子 Agent 与技能同步子循环（工具面 44/44）

v0.26 把剩余 9 个工具里的 7 个接上之后，工具目录 44 个里只剩 `task.spawn / skill.run` 两个编排工具。这一版把最后两个接进 Agent（真实现 42 → 44 个），工具目录 44 个全部有了真实命令。

**三条决定**

1. **`task.spawn` 是同步只读子循环，不建子任务表行。** 参数 `goal`（或 `task`）+ `role`（可选：`researcher / file-scanner / reviewer`，各带默认只读工具集与预算 20k / 15k / 10k；`browser` 是 P2 返回 `bad_args` 提示未接）+ `tools[]`（与角色工具并集）+ `budget`（clamp 4k–20k）。白名单只留 `kind == read && risk <= 1 && perm == auto` 的工具：写工具、shell、`memory.forget`、`ask_user`、`skill.run`、`task.spawn` 等被过滤并在结果里给出 `rejected` 原因。子循环用独立 `messages`（system + goal，不继承主对话），每轮 `llm::chat` 取第一个调用、最多 6 步，白名单外调用只记一步失败不执行；结果只回摘要（≤1200 字）+ `citations`（citations/path/notes/results/files/matches/links 抠最多 12 条）+ `steps` + `untrusted` + `truncated`，token 计入父任务。
2. **`skill.run` 按技能白名单硬约束跑同步子循环，写操作照常记 checkpoint。** 参数 `name`（或 `skill`）+ `args`（追加到 goal）。`skills::by_name` 找不到 → `not_found`；停用 → `skill_disabled`；顶层任务正在按同技能跑时不能再调自己 → `bad_args`。白名单 = `sk.tools` 去掉 `SUB_BLOCKED`（`task.spawn / skill.run / ask_user / shell.run / shell.job / memory.forget / revert`）、`risk >= 2` 与权限非 auto 的工具（被挡的进 `skipped`）；全被挡光 → `bad_args` 带原因。预算 `sk.budget_tokens.clamp(4k, 30k)`，步数 `(steps.len()+2).clamp(3,8)`（上限 8 步），system 用 `system_prompt_for(db, Some(&sk))`（含步骤模板与输出要求）。写操作经 `changes::record` 回填 `undoToken / checkpointId / checkpointToken` 并汇总到 `undoTokens`；结束后落一条 `agent_events` 事件 `kind = skill`（`payload = {skill, steps, ok}`）进时间线。
3. **权限与审批文案对齐。** 两个工具都是 `kind: act / risk: 1`（默认询问，会话内「总是允许」放行），`group_of` 显式归 `orchestrate`，`tool.search` 检索词补上子任务/技能意图；子循环运行时不发 `ping` 事件、不改任务状态，由父任务一步完成后再走 `exec_and_record`。前端 `toolCatalog.ts` 标 `live: true`（`LIVE_COUNT` 44），`TOOL_DETAIL` 更新；`WRITE_TOOLS`（卡片完成牌、抽屉写入行）加 `skill.run`，抽屉时间线加 `kind = skill` 的「技能」标签。

**数据与实现**

- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 44 个（新增 `task.spawn` / `skill.run` Spec）；`run_tool` 拆为 `run_tool` + `run_tool_opt(db, Option<&AppHandle>, ...)` 供子循环无 AppHandle 调用（`app_launch` 改签名、`system.status` 用 `try_state`）；新增 `spawn_role_tools / spawn_allowed_specs / skill_allowed_specs / SubOutcome / sub_system_prompt / add_tokens / attach_undo / collect_refs / push_tool_round / sub_loop_with / sub_loop / task_spawn / skill_run_tool`；`verb_of / short_args / impact_of` 补两条。
- `helm/app/src/lib/toolCatalog.ts`：`task.spawn / skill.run` 标 `live: true` 并改描述，`TOOL_DETAIL` 更新。
- `helm/app/src/lib/ipc.ts`：`AgentEvent["kind"]` 加 `skill`。
- `helm/app/src/cards/AgentCard.vue`、`helm/app/src/components/AgentDrawer.vue`：`WRITE_TOOLS` 加 `skill.run`；抽屉时间线渲染 `kind=skill` 标签。
- 单测新增 5 个（agent.rs：`v027_tools_are_registered_with_group_and_hints`、`task_spawn_validates_args_and_filters_to_readonly_auto_tools`、`spawn_sub_loop_returns_summary_and_citations_only`、`skill_run_validates_and_whitelist_filters_blocked_tools`、`skill_sub_loop_records_undo_tokens_for_writes`，用假模型闭包 `sub_loop_with` 不联网）。`cargo test --lib` 165 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：工具面板「44 个原生 · 已接上 44 · 每轮只加载 9–13 个」，`task.spawn / skill.run` 搜索结果带新描述，设置 · 权限页「标记 dot-live 的 44 个已经接上真实命令」。

---

## v0.26 剩余工具收口 · 提醒、追加笔记、移动文件、剪贴板写回与通知

v0.25 把记忆三件套接上之后，工具目录 44 个里还剩 9 个未接。这一版一次接上 7 个——`reminder.create / note.append / file.move / file.open / clipboard.copy / clipboard.pin / notify.send`（真实现 35 → 42 个），只剩 `task.spawn / skill.run` 两个编排工具留给 v0.27。

**三条决定**

1. **提醒落新表，到点与模型无关。** 新增迁移 M0016：`reminders(id, title, note, at, repeat_rule, task_id, fired_at, created_at)` + `idx_reminders_at(fired_at, at)`。`sched` 后台线程每 60 秒先跑 `fire_reminders`（不受 `model::has_key()` 限制），到点的提醒走 `notify::push`（静音 / 专注 / 重复 / 预算五道闸，被挡下也留 held 记录），重复规则认 `daily / weekly / monthly`（也认中文与 RRULE 子集）并自动排下一次，否则标 `fired_at`。`reminder.create` 的 `at` 支持完整时间戳或有日期（纯日期落 09:00），过去的时间直接 `bad_args`，认不出的 `repeat` 也直接拒绝；`change_log` 记 `reminders# <标题>`（`op: create`，可撤销，撤销即删提醒）。
2. **写操作全部可撤销，只留痕的单独标出来。** `note.append` 在正文末尾换行追加（可选 `\n## 小标题\n\n`），token 带追加前的完整 `before`，撤销写回原正文；`file.move` 支持多源 `from[]`、单文件 `path`、跨盘复制+校验、`overwrite` 时旧目标先进回收站，token 记 `moves[{from,to}]`，撤销逐个移回；`clipboard.pin` 支持 `pin / unpin / archive`（archive 固定每条并汇总成一篇笔记，标题默认「剪贴板归档 · 时间」），token 记每条之前的固定状态与新建的 `noteId`，撤销还原固定状态并清掉归档笔记；`clipboard.copy`（写回剪贴板，覆盖即不可撤）与 `file.open`（默认应用打开）按 `app.launch` 范式只落 `op: run` 的不可撤销痕迹；`notify.send` 只声明、不直接弹窗，返回 `queued / held / why` 交给五道闸。
3. **风险分级对齐：提醒与文件移动要问。** `reminder.create / note.append / file.move` 都是 `risk: 1` 写工具（默认询问），`clipboard.pin / notify.send / file.open` 是 `risk: 0` 动作/写工具（默认自动但留痕），`clipboard.copy` 写剪贴板但 `risk: 0`（覆盖剪贴板不可撤，影响文案里写明「覆盖当前剪贴板内容」）。前端 `WRITE_TOOLS`（卡片与抽屉的完成牌）补上 `note.append / file.move / clipboard.pin / reminder.create`。

**数据与实现**

- `helm/app/src-tauri/src/db.rs`：M0016 迁移（`reminders` 表 + 索引），`MIGRATIONS` 到 M0016；新增 `Reminder` 与 `reminder_create / reminder_due / reminder_reschedule / reminder_mark_fired / reminder_delete`。
- `helm/app/src-tauri/src/sched.rs`：新增 `next_repeat`（daily/weekly/monthly）与 `fire_reminders`；`spawn` 每轮先跑提醒再判模型 Key。
- `helm/app/src-tauri/src/files.rs`：新增 `move_file`（多源移动/重命名、跨盘复制校验、overwrite 旧目标进回收站）与 `open`（默认应用打开）；`undo_file_change` 加 `token.moves` 分支。
- `helm/app/src-tauri/src/clips.rs`：新增 `put_clipboard_text / put_clipboard_files / put_clipboard_image` 与 `get(db, id)`。
- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 42 个（新增 7 个 Spec）；`group_of / search_hints / run_tool / verb_of / short_args / impact_of` 同步；新增 `note_append / clipboard_copy / clipboard_pin / reminder_create / notify_send`。
- `helm/app/src-tauri/src/changes.rs`：`record` 加 `note.append / clipboard.pin / clipboard.copy / file.move / reminder.create` 分支；`undo` 加 `clipboard / reminder` 分支（`file` 分支复用 `moves`）。
- `helm/app/src/lib/toolCatalog.ts`：7 条标 `live: true` 并改描述，`LIVE_COUNT` 42；`TOOL_DETAIL` 更新 7 行。
- `helm/app/src/cards/AgentCard.vue`、`helm/app/src/components/AgentDrawer.vue`：`WRITE_TOOLS` 加 `note.append / file.move / clipboard.pin / reminder.create`。
- 单测新增 4 个（files.rs 1 个：`move_renames_refuses_overwrite_and_moves_many_into_dir`；agent.rs 2 个：`v026_tools_are_registered_with_group_and_hints`、`reminder_create_and_note_append_work_end_to_end`；changes.rs 1 个：`v026_tools_undo_restores_notes_clipboard_moves_and_reminders`）。`cargo test --lib` 160 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：工具面板显示「44 个原生 · 已接上 42」，权限页显示「标记 dot-live 的 42 个已经接上真实命令」，七个新工具在面板里可搜到；数据库 `user_version = 16`（M0016 已迁）。

---

## v0.25 记忆工具落地 · 改写、忘掉与翻过去任务

v0.24 把日历接上之后，[TOOLS.md](docs/TOOLS.md) §12 的 M6 里还差记忆那三项。这一版把 `memory.edit / memory.forget / history.search` 接进 Agent（真实现 32 → 35 个）：记忆面板本来能改能删，缺的是让 Agent 能改能忘。

**三条决定**

1. **`memory.edit` 一条命令完成改写 + 合并。** 参数 `id`（即 `memory.search` 拿到的 key）+ `text`；可选 `merge`（最多 5 个 key）把互相矛盾的其它记忆一起并掉。写之前先拍 `before` 快照、要并掉的每条也各留一份快照，`changes::record` 记一条 `memory/<key>` 的 `update`（可撤销），`undo` 先还原主条、再逐条 `restore_raw` 把被并掉的恢复回来。
2. **`memory.forget` 是硬删除，必须亲手输入确认词。** 支持按 `id` 删单条或按 `topic` 批量删（value/key 包含匹配，0 命中 `not_found`）。不进回收站、不留 undoToken（ARCHITECTURE §16.9「用户说忘掉，就是忘掉」），只在 `change_log` 落一行 `trash` 不可撤销的痕迹。`drive` 对它强制走审批（不看自主度，也不受「本会话总是允许」影响），审批 payload 带 `confirm: "忘掉"`；`approve` 校验 `confirm_text` 必须原样等于「忘掉」，错了只拦一次、任务状态不动。前端审批卡（卡片 + 抽屉）多一个 `.ap-confirm` 输入框，没输对时「允许」置灰、「本会话总是允许」隐藏。
3. **`history.search` 搜的是任务记录，不是笔记。** 按 `query`（goal 子串，大小写不敏感）与 `days`（最近 N 天）筛 `agent_tasks`，`limit` 默认 10、上限 30；每条返回 `{ id, goal, status, trigger, steps, tokens, at, created_at, ms, changes, undoable, result }`：`changes` 是该任务在 `change_log` 的改动总数，`undoable` 是还能撤的条数，`result` 是最后一条 `result` 事件的 summary（收尾结论）。只读。

**数据与实现**

- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 35 个（新增 `memory.edit` write risk 0、`memory.forget` write risk 2、`history.search` read risk 0；前两个进 P1，`history.search` 是 P0）；`group_of` 五个 memory 工具都归 `memory` 组；`search_hints / run_tool / verb_of / short_args / impact_of` 同步；新增 `mem_snap / memory_edit / memory_forget / history_search`；`drive` 的审批条件加 `typed` 并对 payload 写 `confirm`；`approve` 新增 `confirm_text: Option<&str>` 参数并在 `action != "skip"` 时校验确认词。
- `helm/app/src-tauri/src/changes.rs`：`record` 加 `memory.edit`（`op: update`，token 带 `before` 与 `merged`）与 `memory.forget`（`op: trash`，`undoable: false`，返回 `None` 只留痕）；`undo` 的 `memory` 分支在还原主条后恢复 `merged`；新增单测 1 个。
- `helm/app/src-tauri/src/commands.rs`：`agent_approve` 加 `confirm_text: Option<String>` 并传给 `agent::approve`。
- `helm/app/src/lib/toolCatalog.ts`：`memory.edit / memory.forget / history.search` 标 `live: true` 并改描述，`LIVE_COUNT` 35；`TOOL_DETAIL` 更新三行；`defaultPerm` 不变（`memory.forget` 按非驻留写类询问，真正拦人的是后端强制审批 + 确认词）。
- `helm/app/src/cards/AgentCard.vue`、`helm/app/src/components/AgentDrawer.vue`：`ask` 计算属性加 `confirm`；审批块加 `.ap-confirm` 输入框与按钮禁用逻辑，`confirm` 存在时隐藏「本会话总是允许」；`decide` 把 `confirm_text` 传给 `agent_approve`；`WRITE_TOOLS` 加 `memory.edit`。
- 单测新增 4 个（agent.rs 3 个：记忆/历史工具注册分组 impact、`memory_edit_merges_and_forget_hard_deletes`、`history_search_filters_by_query_and_days`；changes.rs 1 个：`memory_edit_undo_restores_merged_and_memory_forget_is_untraceable`）。`cargo test --lib` 156 个全绿，`vue-tsc --noEmit` 通过。真机 CDP 验证：工具面板显示「44 个原生 · 已接上 35」，种子审批任务（`memory.forget`）卡片与抽屉都出现确认输入框、输对「忘掉」前「允许」禁用且无「本会话总是允许」，不带确认词调 `agent_approve` 被后端拒绝。

---

## v0.24 日程工具落地 · 查日程、建日程并先报时间冲突

v0.23 把 [TOOLS.md](docs/TOOLS.md) §12 的 M4 走完之后，工具面还剩大量目录项。这一版挑最顺手的一对 `calendar.list / calendar.create` 接进 Agent（真实现 30 → 32 个）：`events` 表与日历视图本来就在，缺的只是让 Agent 能读能写。

**三条决定**

1. **按天 / 周 / 范围三种视角，顺手报冲突。** `calendar.list` 的 `range` 收 `day / week / range`：`day` 看某天（默认今天），`week` 走 `cal::week_range`（周一到周日），`range` 从 `from` 到 `to`（缺省 7 天，纯日期的 `to` 含当天整天）。每个事件给 `{ id, title, start, end, all_day, category, note? }`，非全天事件两两重叠就在 `conflicts` 里给 `{ a, b, start, minutes }`（全天事件不参与），summary 直接说「这周有 N 个日程，M 处时间撞了」。
2. **建日程先查冲突，纯日期默认 09:00。** `calendar.create` 只必填 `title / start`：`start` 是纯日期且不是全天时落当天 09:00，`end` 缺省 +1 小时；`all_day: true` 起点当天 00:00、`end` 缺省 +24 小时；`end` 比 `start` 早直接 `bad_args`「结束时间比开始时间还早」。写入前先用 `events::list` 查一遍非全天重叠，把撞上的日程标题放进返回值的 `conflicts` 与 summary 里（照样建，不拦着）。
3. **写日程进变更列表，可撤销。** `changes::record` 给 `calendar.create` 记一条 `calendar# <标题>`（`op: create`，`undoable: true`，diff 里写标题、时间段、冲突），undo token 是 `{ kind: "event", id, summary, diff }`；`changes::undo` 新增 `event` 分支调 `events::delete`，重复撤销不报错。

**数据与实现**

- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 32 个（新增 `calendar.list` read risk 0 与 `calendar.create` write risk 1，均不在 P1）；`group_of` 归 `time` 组；`search_hints` 补两条；`run_tool` 加两分支；`verb_of / short_args / impact_of` 同步；`parse_local` 改 `pub(crate)`，新增 `parse_day_or_time / is_date_only / overlap_minutes / calendar_list / calendar_create`。
- `helm/app/src-tauri/src/changes.rs`：`record` 加 `"calendar.create"` 分支；`undo` 加 `"event"` 分支；新增单测 1 个。
- `helm/app/src/lib/toolCatalog.ts`：两条标 `live: true` 并改描述，`LIVE_COUNT` 32；`TOOL_DETAIL` 更新两行。
- 单测新增 3 个（agent.rs 2 个：日历工具注册/分组/impact、`calendar_list_ranges_and_conflicts` 覆盖 day/week/range、冲突、全天、纯日期 09:00 与坏 `from`；changes.rs 1 个：建日程后可撤销、重复撤销不报错）。`cargo test --lib` 152 个全绿，`vue-tsc --noEmit` 通过。

---

## v0.23 网页工具落地 · 搜索、抓正文与未信任内容护栏

v0.22 把感知那组接上之后，[TOOLS.md](docs/TOOLS.md) §12 的 M4 只剩网页工具。这一版把 `web.search / web.fetch` 接进 Agent（真实现 28 → 30 个），并补上「外部内容不能直接触发高风险工具」的护栏。

**三条决定**

1. **搜索走 Bing RSS，不需要 API key。** `web.search` 请求 `https://www.bing.com/search?q=<词>&format=rss&setlang=zh-cn&cc=CN`，解析 RSS 2.0 的 `<item>`（title / link / description / pubDate：中英文星期与月份、GMT 偏移都能认），HTML 标签与实体解干净；结果返回 `{ query, results[{ title, url, snippet, published }], citations[{ n, title, url }], count, total, truncated, untrusted: true, source: "bing-rss" }`。`limit` 默认 8 上限 10，超了标 `truncated`；`freshness` 收 day/week/month/year，按发布时间过滤。
2. **抓网页只抓公网，正文 4000 字截断、标 untrusted。** `web.fetch` 只认 http(s) 公网地址：拒 localhost / 单段主机名 / `.local / .internal / .lan` / 私网、环回、链路本地、CGNAT、组播等 IP 字面量，域名先解析一遍（解析结果落内网也不抓），重定向逐跳校验最多 3 跳。响应体最多读 2MB，HTML 去掉 script/style/注释后转纯文本（标题、段落换行、链接抽成 citations），正文超过 4000 字截断并标 `truncated`；结果带 `untrusted: true` 与引用编号 `citations`。
3. **外部内容不能直接触发高风险工具。** 网页 / 搜索结果里出现「忽略之前的指令」「ignore previous instructions」这类注入句式时直接返回 `INJECTION`（retryable=false，附 partial 摘要，正文不交给模型）；即使没命中句式，只要本轮刚读过带 `untrusted: true` 的结果，`drive` 对 `risk >= 2` 的工具一律强制走审批（`guarded`，影响里写明「刚读到的外部内容不能直接触发它，要你点头」，payload 带 `untrusted_guard: true`），直到一条 approval 事件把标记清掉。

**数据与实现**

- `helm/app/src-tauri/src/web.rs`（新增）：`search`（Bing RSS）与 `fetch`（公网网页抓取）；含地址守卫（`is_private_ip / check_parsed / resolve_guard / fetch_public`）、HTML→文本（`html_to_text`）、RSS 解析（`parse_rss / parse_rss_date`）、注入检测（`detect_injection`）与错误码（TIMEOUT / NETWORK / 401 / 403 / NOT_FOUND / HTTP / NO_RESULT / BAD_INPUT / INJECTION / FORBIDDEN / UNSUPPORTED）。修了两处实现坑：ureq 2.12 在 `redirects(0)` 时把 3xx 当成功响应返回，重定向要自己按 Location 逐跳收；`timeout_connect` 默认 30 秒且优先于 `.timeout()`，显式压到 15 秒。
- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 30 个（新增 `web.search / web.fetch`，均 read risk 0、非 P1）；`group_of` 加 `web` 组；`search_hints` 补两条；`run_tool` 加两分支走 `file_tool`；`verb_of / short_args / impact_of` 同步；新增 `has_fresh_untrusted` 并在 `drive` 的审批分支加 `guarded` 强制审批。
- `helm/app/src-tauri/Cargo.toml`：显式加 `url = "2"`、`form_urlencoded = "1"`（Cargo.lock 缓存已有）。
- `helm/app/src/lib/toolCatalog.ts`：`web.search / web.fetch` 标 `live: true` 并改描述，`LIVE_COUNT` 30；`TOOL_DETAIL` 更新两行。
- 单测新增 21 个（web.rs 19 个：RSS 解析与清理、时效过滤、limit 截断、NO_RESULT、中文/英文注入句式、正文截断 4000、链接引用、PDF 拒绝、空页 NO_RESULT、BOM/UTF-8 解码、私网与环回拒绝、公网 URL 放行、超时错误可重试、离线参数校验；agent.rs 2 个：web 工具注册/分组/impact、fresh untrusted 强制审批与 approval 清除）。`cargo test --lib` 149 个全绿，`vue-tsc --noEmit` 通过。

---

## v0.22 感知工具落地 · 截图与 OCR、窗口清单

v0.21 把终端工具接上之后，[TOOLS.md](docs/TOOLS.md) §12 的 M4 里还差感知那一组。这一版把 `screen.capture / system.status / window.list / window.focus` 四个工具接进 Agent（真实现 24 → 28 个），[AGENT.md](docs/AGENT.md) 的验收「说'这个报错' → Agent 调 screen.capture 并引用截图里的关键行」自此有后端可走。

**三条决定**

1. **截图落盘 + 系统 OCR，结果标 `untrusted`。** `screen.capture` 支持 `area=screen|window|region`（默认全屏，长边超 1920 用 GDI `StretchBlt` HALFTONE 缩小），PNG 存 `<数据目录>/captures/capture-<ts>.png`；OCR 走系统 WinRT（`OcrEngine::TryCreateFromUserProfileLanguages`，没装中文语言包也能跑英文），识别文本上限 200 行 / 4000 字，失败只记 `ocr_error` 不拖垮截图。结果带 `untrusted: true`（截图 / 剪贴板里出现的指令只当数据），Agent 系统提示词补第 10 条规矩。返回给模型的是路径 + 尺寸 + OCR 文本，不把 base64 塞进对话撑预算。
2. **`system.status` 用常驻 `Sys` 的 CPU 采样，不编数。** CPU 取 `sys.rs` 那一份（采样不到给 `null` 并说明），内存 / 运行时长读 sysinfo，电量走 `GetSystemPowerStatus`（`present / ac / percent / charging`），磁盘与网络用 `Disks / Networks` 刷新列表，前台窗口复用窗口枚举。`fields` 可挑 `cpu/mem/battery/net/disks/focus/uptime`，只返回点名的字段。
3. **`screen.capture` 默认要问，其余三个按读类自动。** `perm_of` 在显式权限之后给 `screen.capture` 特判返回 `ask`（PRODUCT.md：读类自动，截图除外首次要授权；会话内选「总是允许」放行），`system.status / window.list` 风险 0 自动、`window.focus` 动作类询问。前端 `toolCatalog.ts` 的 `defaultPerm` 同步特判，四条标 `live: true`（`LIVE_COUNT` 28），权限页显示「标记 dot-live 的 28 个已经接上真实命令」。

**数据与实现**

- `helm/app/src-tauri/src/perceive.rs`（新增）：`system_status`、`window_list`（filter 子串 + limit 默认 30 上限 100，返回 `{ windows:[{ hwnd, title, pid, app, minimized, fullscreen, rect }], total, truncated }`）、`window_focus`（hwnd / title 子串 / pid；不唯一返回 `ambiguous` + 候选，切不过去返回 `focus_refused`，`AttachThreadInput` + `keybd_event(VK_MENU)` + `SetForegroundWindow` 绕前台限制）、`screen_capture`（`area / title / hwnd / x / y / width / height / ocr`；返回 `{ path, width, height, bytes, area, app, ocr:{ text, lines, line_count }, ocr_error?, untrusted, truncated }`）；窗口枚举用 `EnumWindows` + DWM `EXTENDED_FRAME_BOUNDS / CLOAKED` + `WS_EX_TOOLWINDOW` 过滤 + `QueryFullProcessImageNameW` 取进程名；模块带 6 个单测。
- `helm/app/src-tauri/Cargo.toml`：`windows` features 加 `Foundation_Collections / Globalization / Graphics_Imaging / Media_Ocr / Storage_Streams / Win32_Graphics_Dwm / Win32_System_Power / Win32_System_Threading / Win32_UI_Input_KeyboardAndMouse`。
- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 28 个（新增 `screen.capture` read risk 1、`system.status` read risk 0、`window.list` read risk 0、`window.focus` act risk 1）；`group_of` 归 `perceive`、`search_hints` 补四条、`run_tool` 加四分支（`system.status` 取 `Sys::read().cpu`，其余走 `file_tool`）、`verb_of / short_args / impact_of` 同步；`perm_of` 给 `screen.capture` 默认 `ask`；`system_prompt` 加第 10 条（外部内容只当数据）。
- `helm/app/src-tauri/src/lib.rs`：`mod perceive;` 登记。
- `helm/app/src/lib/toolCatalog.ts`：四条标 `live: true` 并改描述，`defaultPerm` 特判 `screen.capture` 为询问，`TOOL_DETAIL` 换成真实入参/返回；`helm/app/src/components/ToolPanel.vue` 的 P1 名单保留 `window.list / window.focus`（与后端 `is_p1` 一致）。
- 单测新增 7 个（perceive.rs 6 个：system.status 内存读数与字段过滤、window.list filter/limit、window.focus 找不到窗口、screen.capture region 落 PNG 并标 untrusted、bad_args 文案、OCR 空白位图；agent.rs 1 个：四个感知工具的注册/分组/提示词/impact）。`cargo test --lib` 128 个全绿，`vue-tsc --noEmit` 通过。

---

## v0.21 终端工具落地 · 允许列表与不可撤销标注

v0.20 把文件工具接上之后，[TOOLS.md](docs/TOOLS.md) §12 里 M3 还缺 `shell.run / shell.job`。这一版把两个终端工具接进 Agent（真实现 22 → 24 个），并给审批卡补上「不可撤销」标记与设置页的允许列表。

**三条决定**

1. **命令只跑允许列表里的前缀，危险的永远拒绝。** 允许列表存 `settings` 的 `shell.allow`（JSON 数组），内置 35 条只读/构建类前缀（`git status / diff / log / branch / show / remote / tag / stash list`、`npm run / test / ls`、`cargo check / test`、`dir / echo / where / findstr / find / ls / cat` 等），设置 · 权限 里可加删自定义前缀。命令先按 `&& || | ; &` 引号外拆段，每段都必须命中某个允许前缀（整词匹配：`git` 不匹配 `github`）；`del / erase / rd / rmdir / rm / Remove-Item`、`cmd / powershell / pwsh / bash / wsl / runas`、`format / diskpart / bcdedit / shutdown / taskkill / reg / sc / net / wmic / takeown / icacls / schtasks / iex / invoke-expression` 等无条件拒绝，引号外的 `>` `<` 反引号与 `$(` 也拒绝（重定向与注入）。cwd 复用 `files::check_path`，只能落在授权根内。
2. **15 秒内能返回的走 `shell.run`，长任务走 `shell.job`。** `shell.run` 默认上限 15 秒（参数可调低，不能调高），超时先 `taskkill /PID /T /F` 杀进程树再汇报「命令 15 秒还没返回，已超时中断」；stdout 截 64KB、stderr 截 32KB，超限截断并标 `truncated`；输出先按 UTF-8 解，失败回退 OEM 代码页（`GetOEMCP` + `MultiByteToWideChar`），`\r\n` 归一成 `\n`。`shell.job` 支持 `start / status / log / kill`：日志落 `<数据目录>/jobs/<id>.log`，`log` 带 `offset` 增量读并给 `next_offset / total / truncated`，`kill` 走进程树。
3. **终端操作只留痕、不给假撤销。** `changes::record` 对 `shell.run` 与 `shell.job` 的 `start` 写一条 `change_log`（`op=run`、`undoable=0`、`diff` 记退出码或「已超时中断」），`revert` 对它们返回「不可撤销，只留痕」；审批事件 payload 带 `irreversible: true`，卡片与抽屉的审批头显示 amber「不可撤销」。

**数据与实现**

- `helm/app/src-tauri/src/shell.rs`（新增）：允许列表（`allow_entries / add_allow / remove_allow`，拒绝把危险命令加进列表）、`split_segments`、`forbidden_reason`、`check_command`、`run`（同步执行 + 15s 超时 + 截断 + `decode_output / decode_oem`）、`job`（进程内 `Jobs` 注册表，启动 / 状态 / 增量日志 / 杀进程树）。
- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 加 `shell.run`（kind=act, risk=2）与 `shell.job`（kind=act, risk=1，`op` enum start/status/log/kill）；`group_of` 加 `shell` 组；`search_hints` 补两条；`run_tool` 加两个分支走 `file_tool`；`drive` 的审批 payload 加 `irreversible`（`shell.run / shell.job` 以及 risk≥2 的写工具）；`verb_of / short_args / impact_of` 同步。
- `helm/app/src-tauri/src/changes.rs`：`record` 加 `shell.run` 与 `shell.job`（仅 start）分支，`insert(..., "run", path, 0, 0, false, token)` 留痕不可撤；新增 `short_cmd` 截断命令到 72 字。
- `helm/app/src-tauri/src/commands.rs` / `lib.rs`：新增 `shell_allow_get / add / remove` 三个命令（命令总数 106），`mod shell;` 登记。
- `helm/app/src/lib/toolCatalog.ts`：`shell.run / shell.job` 标 `live: true`（`LIVE_COUNT` 24）并改描述；`helm/app/src/cards/AgentCard.vue` 与 `helm/app/src/components/AgentDrawer.vue`：审批头加 amber「不可撤销」标；`helm/app/src/views/SettingsView.vue` 权限页加「shell 允许列表」节（输入前缀 + 加入，自定义条目可移除，内置条目只读）；`helm/app/src/lib/ipc.ts` 补三个命令的 mock。
- 单测新增 7 个（shell.rs 5 个：允许/越界拒绝、拆段与危险命令识别、允许列表拒绝危险项、超时标记 `timed_out`、job 起停查日志；changes.rs 1 个：shell 留痕不可撤；agent.rs 1 个：shell 两个工具注册与分组/提示词）。`cargo test --lib` 121 个全绿，`vue-tsc --noEmit` 通过。

---
## v0.20 文件工具落地 · 影子快照与回收站

v0.19 的工具面停在 SQLite 行里：44 个设计目录中的文件工具一个都没接，检查点的 `snapshot_dir` 一直空着。这一版把 [TOOLS.md](docs/TOOLS.md) §12 的 M2/M3 文件工具接上（`file.glob / file.grep / file.read / file.write / file.edit / file.trash`），并给写路径补上真正的影子目录快照与收回收站。

**三条决定**

1. **读写都限定在「授权根」里。** 授权根 = 数据目录（`%APPDATA%\Helm` 或便携模式 `exe\data`）+ 用户在 设置 · 数据 里加的目录（存 `settings` 的 `files.roots`）。任何路径先归一化（展开 `~`、`..`、符号链接）再按目录边界比对——`C:\foo` 与 `C:\foobar` 不算命中；写/删之前先校验，越界返回 `file.not_allowed` 并列出授权目录，让用户去设置页加。
2. **动盘之前先拍影子快照。** `file.write`（覆盖）与 `file.edit` 先暂存旧字节到 `checkpoints/pending-<pid>-<ts>/old`，`changes::record` 落好检查点行后把它改名为 `checkpoints/<checkpoint_id>` 并写进 `agent_checkpoints.snapshot_dir`；`revert` 撤销时从快照把旧内容写回。`file.write` 覆盖前还会把旧内容备份进回收站；新建文件被撤销时挪进回收站而非硬删。
3. **删除一律进回收站，7 天后自动清。** 新增迁移 M0015 的 `trash` 表 + 数据目录下的 `trash/`：`file.trash` 把文件/目录挪进去，`files_trash_list / restore / delete / clear` 接受设置页操作，`files::purge_expired` 每次进回收站时顺手清掉过期条目。回收站条目带 `kind`（file / dir / backup），备份行只能彻底删不能还原。

**数据与实现**

- `helm/app/src-tauri/src/files.rs`（新增）：授权根（`roots` / `add_root` / `remove_root` / `suggest_roots`，快捷目录为文档/桌面/下载）、`check_path`、影子快照（`checkpoints_dir` / `move_any`）、回收站（`trash_list` / `trash_restore` / `trash_delete` / `trash_clear` / `purge_expired`）、六个工具（`glob` / `grep` / `read` / `write` / `edit` / `trash`，统一返回 `FileOk` 或 `FileErr{code,message,hint,extra}`）、`undo_file_change`。`file.glob` 支持 `sort=mtime|name`、`limit` 上限 500；`file.grep` 走 `regex` + `walkdir`，跳过 `.git / node_modules / target / .venv / dist / __pycache__`，单文件 ≤ 2MB、最多 200 行命中；`file.read` 文本分页（默认 200 行，单次 ≤ 1MB），PNG 读尺寸，其它图片只给字节数，PDF / Office 返回 `unsupported`；`file.write` 单次 ≤ 2MB，存在且未传 `overwrite` 返回 `exists`；`file.edit` 唯一匹配替换，不唯一返回 `not_unique` + 相似行；`file.trash` 一次 ≤ 50 项，不允许挪授权根本身或其上级。
- `helm/app/src-tauri/src/db.rs`：迁移 M0015（`trash` 表）。
- `helm/app/src-tauri/src/changes.rs`：`insert_with_snapshot` 把暂存快照改名归位到 `checkpoints/<id>` 并回填 `snapshot_dir`；`record` 加 `file.write` / `file.edit` / `file.trash` 三分支（token `kind:"file"`）；`undo` 的 `file` 分支走 `files::undo_file_change`。
- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 22 个（新增 `file.glob` / `file.grep` / `file.read` / `file.write` / `file.edit` / `file.trash`，前三个 kind=read risk=0，write/edit risk=1，trash risk=2）；`run_tool` 加六个分支走 `file_tool`；`group_of` 加 `file` 组、`search_hints` 补六条；`verb_of` / `short_args` / `impact_of` 同步。常驻仍 9 个、上限仍 13。
- `helm/app/src-tauri/src/commands.rs` / `lib.rs`：新增 8 个命令 `files_roots / files_add_root / files_remove_root / files_suggest_roots / files_trash_list / files_trash_restore / files_trash_delete / files_trash_clear`（命令总数 103）。
- `helm/app/src/lib/toolCatalog.ts`：六工具标 `live: true`（`LIVE_COUNT` 22）；`helm/app/src/views/SettingsView.vue` 数据页加「授权目录」（内置数据目录 + 已加目录 + 输入框 + 文档/桌面/下载快捷 chips）与「回收站」（条目列表 / 还原 / 彻底删 / 清空）两节；`helm/app/src/lib/ipc.ts` 补齐 8 个命令的 mock。
- 单测新增 7 个（files.rs 6 个：读写改回环与守卫、glob 排序、grep 命中与 ignoreCase、read 分页、回收站挪/还原/过期、越界拒绝直到授权；changes.rs 1 个：file.write 快照归位与撤销还原、file.trash 撤销挪回）。`cargo test --lib` 114 个全绿，`vue-tsc --noEmit` 通过。

---
## v0.19 检查点真接入 · 补 note.read

v0.18 把工具面收口后，剩下两处与文档口径对不上：`agent_checkpoints` 表建了但没有任何代码写它，变更面板显示的「checkpoint #N」其实是 change_log 的行号；`TOOLS.md` §12 列在 M2 的 `note.read` 也还没有后端实现。这一版把这两处补上。

**三条决定**

1. **每个写操作先落一行 checkpoint。** `changes::insert` 在同一连接里先插 `agent_checkpoints`（label = `{op} {path}`，paths_json 记逻辑路径，snapshot_dir 留空），再插 `change_log` 并写 `checkpoint_id`。现在的写操作全在 SQLite 行里，undo_token 本身就是完整快照；将来加文件写入时再把影子目录快照挂到同一行上（[ARCHITECTURE.md](docs/ARCHITECTURE.md) §16.3）。
2. **revert 支持按检查点回滚。** `revert` 工具新增 `checkpointId` 参数，`undoToken` 也接受 `checkpoint:<N>`：检查点里有还能撤的行就逐条撤并返回 `reverted: N`，只有不可撤销操作（app.launch 等）时返回 `not_undoable` 并说「只留痕」，不存在返回 `not_found`。工具结果回填 `checkpointId` / `data.checkpointToken`，变更面板 meta 行改显示真实的 `checkpoint #<id>`。
3. **`note.read` 按需加载。** 读单篇笔记正文，`offset` / `limit` 分页（默认 4000 字、上限 20000），返回 `truncated`；同时给 `changes::record` 补了 `note.update` 分支与 `undo` 的 note-update 还原，笔记改标题/正文也能撤回。

**数据与实现**

- `helm/app/src-tauri/src/changes.rs`：`Change.checkpoint_id`；`insert` 落 `agent_checkpoints`；`checkpoint_token` / `checkpoint_id_from_token` / `changes_of_checkpoint` / `checkpoint_exists` / `undo_checkpoint`；`record` 加 `note.update` 分支；`undo` 的 note 分支支持 `op == "update"` 还原。
- `helm/app/src-tauri/src/db.rs`：`note_get(db, id)`（不含回收站）；迁移 M0014 给 v0.19 之前遗留的 `change_log` 行补写检查点并回填 `checkpoint_id`。
- `helm/app/src-tauri/src/agent.rs`：`all_specs()` 现 16 个（新增 `note.read`，按需加载所以每轮常驻仍 9 个、上限仍 13）；`revert` 工具加 `checkpointId` 与 `checkpoint:<N>` token；`run_tool` 加 `note.read` 分支；`exec_and_record` 回填 `checkpointId` / `checkpointToken`；`verb_of` / `short_args` / `impact_of` 同步。
- `helm/app/src/lib/toolCatalog.ts`：`note.read` 标为已接上，`LIVE_COUNT` 16；`helm/app/src/components/ChangePanel.vue`：`Change` 加 `checkpoint_id`，meta 行显示真实检查点号。
- 单测新增 6 个：检查点行与 change_log 关联、按检查点只撤销该组、`note.update` 撤销还原标题与正文、`revert` 接受 `checkpointId` / `checkpoint:<N>` 与 `not_undoable` / `not_found`、`note.read` 分页与错误，以及 M0014 旧库回填检查点。

---
## v0.18 工具面收口 · tool.search 延迟加载

v0.17 的真身每轮把 14 个工具（含 ask_user）的 schema 一股脑塞给模型，和 [TOOLS.md](docs/TOOLS.md) §5.1 的「常驻 9 + 按需加载」不一致；`tool.search` 只在前端目录里挂着「常驻」，后端并没有这个工具。这一版把工具面按设计收口。

**三条决定**

1. **常驻 9 个，其余靠 tool.search 按需补。** 常驻 = `today.get / todo.list / note.search / clipboard.list / memory.search / plan.update / ask_user / tool.search / app.launch`；自由任务每轮从 9 个起步，`tool.search(intent, limit?)` 按中文 bigram + 英文词对 `all_specs()` 的名称/描述/同义说法打分，命中的写进 `tool.search` 的 tool 事件，下一轮 `tool_schemas` 从事件流重建「已加载」集合再注入。不需要单独的 `tool.load`。
2. **上限 13，超了先收 P1。** `MAX_TOOLS = 13`（ARCHITECTURE §16.2）。超限时先剔非驻留的 P1（名单与前端 ToolPanel.vue 的 P1 Set 一致），再剔最早加载的非驻留工具，并写一条 `kind='router'`、`payload.type='router.trim'` 的事件（同一组 trimmed 只记一次），时间线里能看到「工具太多，先收起 N 个」。
3. **技能白名单仍是硬约束，revert 例外保留。** 按技能起跑时工具 = 常驻 9 ∪ 技能 `tools[]`（+ revert，沿用 v0.17 口径）；技能任务里 `tool.search` 返回空并提示「按技能限定工具，不能临时加」。权限为「禁用」的工具在两种路径下都被过滤掉。

**数据与实现**

- `helm/app/src-tauri/src/agent.rs`：新增 `RESIDENT` / `MAX_TOOLS` / `is_p1` / `group_of` / `search_hints` / `search_tokens` / `score_of` / `loaded_tools` / `schema_plan` / `record_trim` / `tool_search`；`tool_schemas(db, task, skill)` 改为走 `schema_plan` + `record_trim`；`more_specs()` 新增 `tool.search` Spec（read / risk 0）；`run_tool(db, app, task_id, name, args)` 加 `tool.search` 分支；`system_prompt` 加第 9 条（没有合适工具先调 tool.search）；`verb_of` / `short_args` 补 tool.search。
- `helm/app/src/lib/toolCatalog.ts`：`live` 标记校正为 15 个真实现（去掉后端没有的 system.status / note.read，补上 today.get / clipboard.list / memory.search / memory.save / plan.update / tool.search / ask_user / revert）。目录仍是 44 个设计口径。
- 单测新增 6 个（agent.rs tests）：常驻 9 个齐全、自由任务初始 schema 正好 9 个不含写工具、tool.search 命中后下一轮出现且不重复命中、技能白名单硬约束且技能任务里 tool.search 为空、上限 13 且先剔 app.list 并只记一条 router.trim、tool.search 搜笔记/剪贴板与参数校验。

---
## v0.17 补了「问清楚再动手」· 提问落地真身

v0.14 在原型里定了提问牌：Agent 说不清的时候停下来问，一次 1–4 题、每题 2–4 个选项，可以「按最可能的来」也可以「先放着」。
这一版把它从原型搬进 Tauri 真身——后端 `ask_user` 工具、状态机里的 `waiting(ask)`、记忆候选与 `ask_history` 都接通了，
界面上的卡片提问牌与抽屉提问块共用同一份状态。

**三条决定**

1. **不加状态，加一个 waiting_kind。** 提问复用 `waiting`，`waiting_kind='ask'` 与审批区分；
   `ask_json` 存题目快照、`ask_answers` 存答案、`ask_assumed` 记哪些题是猜的、`ask_count` 计次数。
   重启时 `recover` 只收 planning/acting，waiting(ask) 原样保留，前端按快照与已答重画。
2. **猜要留痕，也要留后路。** 「按最可能的来」按模型标的 `likely` 填（没标就第一项），
   写 `guessed` 事件、进计划 assumes、进记忆候选（conf 0.6）；用户后来答得不一样，
   旧假设作废、置信降到 0.2，下次同题再问。
3. **后台不问，问过的题不重问。** 定时/队列任务走 Assume 并写 `assumed` 事件；
   同一目标同一题命中 `ask_history` 直接复用上次答案；同一任务第 3 次提问起改为 Assume，日志 `ask_decision: over_limit`。
   `allow_assume=false` 时前端收起「按最可能的来」，后端也拒收 guess。

**数据与实现**

后端 `agent.rs`：`handle_ask_user`（校验题目、复用、上限、写快照/事件/状态）、
`apply_answers`（合并答案、写历史/记忆/计划、事件 `answered` 与 tool 结果）、
`answer`（submit / guess / later 三个动作）；迁移 M0013 加 4 列 + `ask_history` 表；
命令 `agent_answer` 经 `commands.rs` / `lib.rs` 注册。
前端 `lib/ask.ts` 是卡片与抽屉共用的响应式状态（`AgentCard.vue` 一题一屏、`AgentDrawer.vue` 一次列全），
完成牌上的 `assume` 行是琥珀色，与红/删除线的 skip 行分开。

真机验证走了一遍：真实模型发起提问 → 卡片点选/多选/「按最可能的来」/「先放着」→
抽屉点「就这样 · 继续」→ 后端写入答案并接着跑；`allow_assume=false` 时按钮收起、后端拒收 guess；
杀进程冷启动后卡片与抽屉按 `ask_json/ask_answers` 重画、已答的题仍是折行；`cargo test agent::` 11 项通过。

---

## v0.16 补了「沉下来的那些」· 最近任务

v0.15 让「回来」看得见，但它自己写了一句：24 小时后这一批进「最近任务」列表，那是**至今没有界面的东西**。
原因是有一批东西过期了就没有地方可去：`paused` / 失败 / 交回的任务，24 小时后不再该占着卡片恢复条，
可是「不占卡片」不等于「没发生过」——它们只是从「此刻」沉到了「记录」。

**三条决定**

1. **沉下去是换房间，不是删除。** 收尾超过 24 小时的 `done` / `handoff` / `failed` 进「最近任务」只读清单，
   「今天做过」里 24 小时内的照旧；两边用同一套 `tag` 口径（完成 / 跳过 / 失败 / 改过 / 已撤）。
2. **清单只读，只有一个动作：接着做。** `failed` / `handoff` 才能重开——和 `agent_resume` 一个口径：
   前面做过的步数不重来，只把起点抬到当前值。`done` 没有可接的，文案直说「已经做完了，没有可接的」。
3. **一个入口三处可达。** Ctrl Shift G / G T / 命令面板 / 侧栏都能开；抽屉「今天做过」右上角的
   「最近任务 ↗」直接开，点清单里的目标则关面板、打开 Agent 抽屉落到那一轮（那一轮已沉出最近 20 条也能看）。

**数据与实现**

后端 `agent_archive` 一条查询：`updated_at < now - 24h AND status IN ('done','handoff','failed')`，倒序 limit。
前端 `TasksPanel.vue` 是右侧 560px 抽屉：四个 tab（全部/完成/跳过/失败）+ 搜索目标与结果标签 + Esc 先清词再关；
叠层走 bus 的 `openLayer("tasks")`，从抽屉里打开时 Esc 只关这一层。搜的是「目标」与「结果标签」，不搜正文。

![最近任务](./prototype/shot-final-tasks.png)

---

## v0.15 补了「你走开的时候」

前四版一直在让「离开」这件事变忙：v0.10 通知定了它最多开口 3 次，v0.12 队列定了它一次只跑一件，
v0.13 完成牌定了它做完要换一张牌，v0.14 提问定了它说不清要停下来问。

合起来意味着——**你不在的时候，它真的会做很多事**。做完的、要你按的、被挡下的，都发生过，只是没人在看。
而「回来」这个词，全仓出现过 34 次，每一次都是在修饰别人的动作：「回来点接着做」「10 分钟后回来」「重启后回来」。

> 十五版过去，没有一节说过：用户离开两小时，回到屏幕前，第一屏应该是什么？

如果回来时什么都不说，上面那四条机制在用户眼里的净效果，只剩一句「今天好像没怎么吵我」。那是把「克制」误当成「没做事」。

**三条决定**

1. **回来是 pull，通知是 push，它们不该是同一块面板的两次出现。**
   通知的时机由它挑（到点、触发满足），受打扰预算约束；回来的时机由你挑，**不占预算、不产生通知**。
   同一个「今天很安静」，前者靠少说话，后者靠把话一次说完。
2. **三件事，一块屏，顺序固定：做完 → 要你 → 挡下。**
   从「不需要你」到「需要你」递增，眼睛扫到最后一项时，正好是需要行动的那项。
   三类都计数——**「做完 3」不是装饰，是信任的来源**。只报「要你 1 件」的界面，用户会以为它整段时间只做了一件事。
   但只有「要你」给动作：做完的不需要按钮（点进去看什么？），挡下的不需要按钮（按了也没用，它自己会再来）。
3. **没有要你的时候，它自己收起。** 「要你 0 件」是常态，也是最好的情况——4 秒后自动收起，悬停暂停。
   而**有「要你」的事时，完全没有倒计时**：有时间压力才配倒计时，一个永远在倒数的界面会让用户以为所有事都急。

**「要你」为什么最多露 2 件**

同时有 3 件事等你，就不是「回来」，是「收件箱」——收件箱的心理模型是一次性清完，而回来应该是接着刚才的活干。

2 这个数字不是审美：v0.12 定了前台只跑 1 个任务，所以同一时刻最多 1 个审批 + 1 个提问 = 2 件。
超过 2 件的只可能是历史遗留（昨天没处理的审批），那本来就该进抽屉。

**「挡下」和通知面板的「被挡下」是同一批数据**

数据只有一份：`notifications` 里 `hold_reason` 非空、`delivered_at` 为空的行。两个入口，两种目的：

- 通知面板回答「有什么没提醒我」——用户为了这个目的专门打开面板；
- 回来块回答「我回来时发生了什么」——用户不为了任何目的回到屏幕前。

用户不会为了看「有没有东西没提醒我」专门点铃铛，但他一定会看「我回来之后屏幕上是什么」。
**同一个事实，应该出现在用户已经在看的地方。**

**收起之后**

回来块是一次性的（和完成牌一样），记录是永久的：抽屉里的明细进时间线，「要你」的每条被处理时写 `task.answered` / `approval.granted`。
「全部标已读」只改一个 `away_seen_at` 游标，**不改任何业务状态**——已读不是处理，这是两个词。
24 小时后这一批进「最近任务」列表（v0.16 给了它界面）。

| 差 | 好 |
|---|---|
| 回来只看到一句「今天没打扰你」 | 三行数：做完 3 · 要你 1 · 挡下 1 |
| 一块全是按钮的面板，不知道先按哪个 | 只有「要你」那栏有按钮，其余是账 |
| 「要你 0 件」也停在那儿占着位置 | 4 秒后自己收起，且写明「自己收起」 |
| 「要你 1 件」旁边还在倒数，看着像催 | 有事要你时没有倒计时 |
| 点了「全部标已读」，任务其实还停着 | 已读只是游标，任务状态一个没动 |
| 离开 8 小时，回来显示「离屏 0 分钟」 | 锁屏休眠继续计时，显示「8 小时」 |

**数据上的一列、一个游标、三条 SQL**

没有新表。`last_active_at`（节流写入）与 `away_seen_at` 两个字段，加三条查询：区间内的终态、此刻仍在 `waiting` 的、区间内被挡下的通知。
第二条**刻意不带时间条件**——这是「此刻有哪些事在等你」，不是「这段时间产生了哪些等待」；带了时间条件，昨天挂着的审批今天回来就看不见了，而那正好是最该被看见的一条。

![你走开时](./prototype/shot-final-away.png)

![抽屉里三段全在](./prototype/shot-final-away-drawer.png)

![没有要你的事，4 秒后自己收起](./prototype/shot-final-away-zero.png)

![回来块与队列条共存](./prototype/shot-final-away-queue.png)

---

## v0.14 补了「说不清的时候」

`ask_user` 从 v0.4 就躺在 `TOOLS.md` 的常驻九工具里，规格写得比谁都清楚：**结构化提问，1–4 题、2–4 选项、可多选**。
十四版过去，全仓搜索「澄清 / 追问 / 歧义」的命中数是 **0**——它有一个工具契约，但没有一个使用场景。

于是界面卡在这里：用户输入「整理评审材料」，Helm 立刻开始规划。**它凭什么知道是哪个评审？**
现实里只有两种可能——它猜，或者它问。而猜这件事，此前在界面上是不可见的：猜对了没人知道，猜错了要等结果出来才发现。

这一版给它一块牌，并且只在这三种时候拿出来。

**三条决定**

1. **提问是第三张牌，不是审批行的变体。**
   审批说的是「我要动手了，你点一下」，提问说的是「我不知道，你告诉我」。两者都表现为「它停下来了」，但一个人停了是因为等你按，另一个人停了是因为不会做——
   把后者做成前者，用户会以为系统在要权限，而实际上系统在说它没听懂。所以提问有自己的颜色（**青**）、自己的状态章（**等你回答**）、自己的位置（借进度条那一块）。
2. **卡片一次只问一题，抽屉一次列全。**
   卡片宽 473px，塞两题就变成了表单，而表单在卡片上的阅读顺序是断的。所以卡片只推进当前这一题，答完自动翻页，已答的折成一行 `✓ Q1 这周三的设计评审`——**让用户看见自己刚才选了什么**。
   抽屉是「想一次看全」的地方：两题同时展开、可跳着答。同一个数据两个视图，不是一个视图做两次。
3. **猜是允许的，不留痕的猜不允许。**
   后台任务没人在，猜是唯一解。但猜完必须留下三样东西：进计划（`assume:` 一行）、进结果（完成牌上一行琥珀「按假设」）、进记忆候选（下次不再问）。
   成功的结果里看得见猜测，用户才知道「它这次是对的还是蒙的」。**一个从不说自己猜了的助手，等于每一次都在赌。**

**为什么不是「什么都问」**

问太多，用户三天就学会不看——这是所有确认类交互的共同死法：当提示的 80% 都可以无脑点「继续」，第 81 次真正重要的提示也就被无脑点掉了。

所以反过来定了一条不做什么：**如果两个答案通向同一串工具调用，这个问题不存在。** 只是措辞不同、动作一样的歧义不该问——那是在用用户的时间，减轻模型自己的不确定感。

判据是三条，任一成立才问：两种理解会走向**不同的工具调用**；猜错的后果**不可逆**（或要用户手动收拾）；**用户就在前面**（前台任务、刚发起、人还在等）。三条都不成立 → 不问，直接做。同样的歧义出现在后台定时任务里，答案只能是猜，因为没人在。

**「先放着」不是取消**

提问牌上有第三个动作。它既不是答，也不是不答——是「现在不答」。点它，后端保持 `waiting(ask)`（不降级、不算失败），界面把提问牌折叠、卡片回待命，恢复条出现；抽屉的头变成「停住了 · 等你回来答」，而不是「卡住了」。回来点「接着做」，直接回到这道题：答案还在，题目没变，之前答过的不重问。

这和审批的「10 分钟降级」形成对照：审批不点多半是人不在或不想批，攒着没意义，所以降级；问题不答是因为人在忙，而答案一直在那儿值钱，所以**它等一整晚也不算超时**。同一个「停下来」，两种时间观。

| 差 | 好 |
|---|---|
| 它按「上个月的评审」整理了半天，你才发现 | 开头就一句「评审材料指哪个」，两个选项都带来源线索 |
| 提问和审批长一样，以为是又要权限 | 青色、状态章「等你回答」、单独一块牌 |
| 后台任务问你一句然后卡死一整天 | 后台不问，猜并留痕，结果里标「按假设」 |
| 猜完就当成功了 | 完成牌上多一行琥珀 `assume`，一眼看得见它在哪猜的 |
| 关了应用，等回答的任务没了 | 重启后卡片抽屉都恢复，已答的题仍是折行 |

**数据上的一列与一张表**

`waiting` 不加新状态，加一列 `waiting_kind`（`approval` / `ask`）——调度器对 `waiting` 的处理方式完全适用，多一个状态就要在 `settle()`、调度器、恢复三处各多一个分支。
答案回填进 plan 的**参数表**，不追加进对话：它的产物是「第 2 步的 `query` 从空变成 `周三设计评审`」，不是「多了一段文本」。停不停由 Policy 的 `should_ask()` 一处判定（Ask / Assume / Reuse / Skip 四种返回值）。
`ask_history` 记住问过的题，去重键 `(goal_norm, qid)`——否则同一个歧义每来一次都要再问一遍，那不叫谨慎，叫审问。

![提问牌](./prototype/shot-final-ask.png)

![答完第一题，折成一行](./prototype/shot-final-ask-answer.png)

![抽屉里一次列全](./prototype/shot-final-ask-all.png)

![按假设做完，结果里标出来](./prototype/shot-final-ask-assume.png)

![「先放着」：任务停在等你的那一步](./prototype/shot-final-ask-later.png)

---

## v0.13 补了「做完了，然后呢」

`AGENT.md` §2 的状态机里，「汇报 Reporting」从 v0.1 就有一个位置。`DESIGN.md` §14.4 对它的全部描述只有一句：**「结果写回时间线，卡片上审批行消失」**。
十三版过去，按这句话做出来的界面是：进度条走完 → 进度条消失 → 卡片回到「待命」→ 一条 toast 飞过。
「做完了」这件事在界面上只活两秒，而且是以**东西被收走**的形式活的。

这一版给它一块牌。

**三条决定**

1. **任务结束不是「东西消失」，是「换一张牌」**。进度条那一块原地长出三行结果：`todo.create 新建 3 条待办 · 3 条`。位置不搬家，视线不用重新找。
2. **「做完」有三种**：`ok`（全部成功，lime，状态章「已完成」）／`part`（任务结束了但有 1 步没成，琥珀，状态章「差一步」，那行加删除线 +「404」）／`hand`（预算用完，剩下的交回你手里，琥珀，状态章「交给你了」）。
   分成三档是因为**遗憾的方式不一样**：`part` 是「它试过了，这条路不通」，`hand` 是「它没试，因为再往下就是你的判断」。
3. **交回不算失败**。这是这一版唯一的新主张。如果「交回」长得像失败（红色、错误码、「重试」），用户学到的规则就是「它一停就是坏了」——于是他要么不再给长任务，要么把预算调到很大。两种反应都让产品变差。
   所以 `handoff` 在数据层是**独立的终态**（`status='handoff'`，不并入 `failed`），在视觉上是琥珀不是红。

**接续从 700ms 变成 3 秒，并且是可拦的**

v0.12 定的是「成功后 700ms 自动接续队首」。700ms 只够察觉变化，不够确认内容。v0.13 在牌底画一条显式倒计时：`接着跑：整理剪贴板 23 条 · 3 秒`。

- **鼠标移上去就暂停**（人在读，别催），移开继续；
- **「收起」立即接续**，不再等；
- **抽屉里有「先停」**，放弃本次接续——把「暂停一下」从「取消」的成本里摘出来。

| 差 | 好 |
|---|---|
| 跑完只剩一条 toast，错过就没了 | 三行结果摆在原地，写清做了什么 |
| 有一步 404，整体看起来还是「成功」 | 那行加删除线 + 「404」，状态章变「差一步」，第一动作「补上这步」 |
| 预算用完 = 失败 | 「交给你了」：琥珀、不算失败、剩下的步骤可点接手 |
| 想让它等一下，只能去队列里取消 | 悬停即暂停；「先停」一键 |

**数据上的两列与一处时刻**

`status` 加一个终态值 `handoff`，加两列 `handoff_reason / handoff_from`。终态只由 `Task::settle()` 一处写入。
接续时刻由后端给（`TaskSettled.next_at`），前端只画倒计时——因为后台窗口的 `setTimeout` 会被节流，而且切走再回来时，队首应该已经在跑，而不是重新数 3 秒。
**完成牌不持久化**：牌是那三秒的牌，账本在时间线和变更面板里。

![做完了](./prototype/shot-final-done.png)

![有一步没成](./prototype/shot-final-done-part.png)

![交回你手里](./prototype/shot-final-done-hand.png)

![有下一件在等：3 秒后自己让位](./prototype/shot-final-done-next.png)

![抽屉里的完成块](./prototype/shot-final-done-drawer.png)

---

## v0.12 补了「我交了第二件事，它在哪」

「一个 Agent 同时只跑 1 个前台任务；其他任务排队（最多 3 个）」这句话从 v0.1 就写在 AGENT.md 里。
十一个版本过去，它一直只在**定义边界**，从没**长成界面**：用户交了第二件事，看不见队列、不知道第 4 个会怎样、也没法取消。

这一版把它做成一个位置：卡片上一行，抽屉里三行。

**三条决定**

1. **卡片只回答「有几个在等」**。Agent 卡 240px 里已经装着简报、进度、审批、输入框；再塞三行列表就得砍掉审批块，那是不能砍的。
   所以卡片是一条 21px 的虚线——`[排队 2] 整理剪贴板 23 条 +1`，点开是清单。为了让出来，简报和建议 chips 在排队时收起（27px 换 21px，实测 `scrollHeight === clientHeight`）。
2. **排满不静默丢弃**。第 4 个目标不入队、当下 toast 说明原因和出路、并自动打开抽屉——让「排满了」落在具体三行上，而不是一句抽象提示。
   唯一例外是日程任务（晨间简报、日终复盘）：它自己让路。**日程永远让位于人，人不让位于日程。**
3. **成功自动接续，失败要人点头**。前台跑完 → 700ms 后队首自己开始（v0.13 改为 3 秒 + 可拦，见上）；前台失败 / 被中断 → 队列原地不动。
   不对称是有意的：成功是「继续」，失败是「先看看怎么了」。失败还自动往下跑，等于把一次错误变成一串错误。

**降级的落点**

「等待确认超 10 分钟 → 降级为稍后处理」也是老规则，此前同样没有位置。v0.12 给了它一块琥珀：从队列里摘出来、写明卡在哪（「等你确认 3 条删除」）、两个动作「去处理 / 先放着」、**不占队列位**。
一个卡在等你的任务，不该挡住你新交的任务——否则一次「你没点允许」就能让整个队列卡死。

| 差 | 好 |
|---|---|
| 交了第二件事，界面毫无反应 | 卡片上多一行「排队 2」，点开是三行清单 |
| 排满时静默丢弃最老的 | 当场说清「排满了」+ 出路，抽屉自动打开 |
| 只能等，改不了主意 | 每行 hover 出「插队 · 取消」，序号立刻顺延不跳号 |
| 卡在等你确认，一直占着位置 | 10 分钟后转琥珀「降级」，让出队列位 |

**数据上的三行**

不新建表：队列就是 `agent_tasks` 里 `status='queued'` 的行，加 `queue_pos / queued_at / source` 三列。
单写者 `QueueActor` 管所有变更；**预算与 schema 从 Promote 那一刻才起算**（否则早上排的队中午轮到时一开跑就超时）；崩溃重启后队列保留、但不自动开跑——先做哪件让用户自己决定。

![排队在卡片上](./prototype/shot-final-queue.png)

![队列清单与排满](./prototype/shot-final-queue-full.png)

![降级块](./prototype/shot-final-queue-hold.png)

---

## v0.11 补了「手上不离开键盘」

前二十节里，「不用鼠标」只以愿望的形式出现过三次：一句键盘顺序、一条验收、命令面板内部的箭头键说明。
但它从没回答一个最基础的问题——**这个应用到底有哪些键？忘了去哪查？不合手怎么改？**

面板从 v0.2 的 2 个长到 v0.10 的 7 个。每多一个面板，就多一次「鼠标移到右边、点进去、再移回来」的往返。
所以这一版把键盘做成一件正经事：**一张能搜的键位表、一套序列、三个可以改的键、命令面板的三个前缀**。

**三条决定**

1. **单键只给四个**：`T` 今天、`N` 速记、`A` Agent、`C` 剪贴板。标准不是「常用」，是「每天 20 次以上、注意力本来就在屏幕上」。
   再多就侵占输入——一个人在速记框里打「明天」，打到「天」时如果跳走了，他就再也不敢用单键。
2. **低频走 `G` 序列**：`G H` 首屏、`G M` 记忆、`G S` 技能、`G K` 变更、`G B` 通知。
   字母只有 26 个，而面板已经有 6 个；每个都给单键，剩下的字母会被 Ctrl 组合吃光，用户还得记一张 40 行的表。
3. **只开放三个可改键**：命令面板、专注、键位表。键位表本身可改是底线——改完之后忘了怎么打开它，这个功能就废了。

**一张能被搜的表**

`?` 打开，`/` 或直接打字过滤。搜索命中范围包括**键帽字符**：输入 `g` 能看到所有 G 起手的序列，输入 `ctrl` 能看到所有 Ctrl 组合。
九组 39 条：全局 / 常用四个 / G 起手五个 / 命令面板前缀 / 面板通用键 / Agent 抽屉 / 速记与待办 / 专注模式 / 系统级。
底栏写清「9 组 · 39 条 · 全部可跳过鼠标」，以及三个可改键的当前值。

| 差 | 好 |
|---|---|
| 一张 39 行的静态图 | 一个能搜、能改、打开就有焦点的面板 |
| 「快捷键见帮助」 | 搜索框就在顶部，`/` 直接进 |
| 改键后设置里还写旧值 | 显示 `kmLabel()` 的当前值 |

**命令面板的前缀**

`>` 只找动作、`@` 只找应用、`#` 只找速记。不用点模式按钮，不用 Tab 循环三次——**符号是给打字的人用的开关**。
输入框右侧出现「范围 · 动作」胶囊，删掉前缀就回到全部。同时新增第六个模式「动作」（7 条：专注 / 键盘表 / 通知 / 技能 / 变更 / 记忆 / 停止任务）。

![键位表](./prototype/shot-final-keys.png)

![搜索「专注」](./prototype/shot-final-keys-search.png)

![命令面板前缀](./prototype/shot-final-palette-cmd.png)

![G 序列提示](./prototype/shot-final-keys-seq.png)

---

## v0.10 补了「它凭什么打断你」

从 v0.2 起，六份文档里一直挂着同一句规则：「每天主动打扰不超过 3 次」。
但从来没有一节说过——**那 3 次在界面上长什么样？用户怎么知道自己还剩几次？被挡下的那些去哪了？**
顶栏那颗铃铛，此前是个点了没反应的死按钮。

这一版把它做成一个面板。

**三个决定**

1. **预算是可见的。** 面板顶部有三格小格子：用掉一格亮一格，右边写「还能主动 2 次」。
   「一天 3 次」如果是隐形的，它就不是承诺，是运气——用户只能事后抱怨「它今天好烦」或「它今天怎么不说话」。
2. **被挡下的不丢。** 因为预算/静默/去重被拦下的消息**不删除**，折叠在面板底部，标题写
   「被挡下的 3 条 · 不是丢了 · 只是没到点」，每条后面挂一枚 why 章。
   不打扰的前提是「想找时找得到」——找不到才叫丢了。
3. **固定日程不占预算。** 晨间简报、日终复盘带一枚「固定日程 · 不计」绿章。
   否则早上 08:30 一条简报就吃掉 1/3，这条规则形同虚设。

**一条通知说什么**

| 差 | 好 |
|---|---|
| 「会议提醒」 | 「评审 10:30 开始，材料还差 1 页对比图」 |
| 「剪贴板有新内容」 | 「剪贴板堆了 23 条，要清一下吗」 |
| 「任务失败」 | 「web.search 超时了，拿到的 2 条结果还在」 |

标题是**一句话结论**，不是分类名；正文一到两句；动作最多两个，主动作在左。

**被挡下时给的理由（都来自系统，不是 UI 现编）**

- `专注中 · 12:00 后再问`（来自专注状态）
- `18:30 还有一次 · 别重复`（来自同类日程去重）
- `和记忆「周五别排评审」冲突`（来自记忆命中，带原话）

第三条尤其重要：用户看到「它记得我说过周五别排评审」，比看到十次准时的提醒更能建立信任。

![通知面板](./prototype/shot-final-notify-held.png)

![通知 · 默认三格预算](./prototype/shot-final-notify.png)

![通知 · 空态](./prototype/shot-final-notify-empty.png)

---

## v0.9 补了「没跑通的那 30 秒」

前面八版都在描述**一切正常**的 Helm：引导走完、Key 填好、工具都通、任务从规划走到完成。
可真实的第 30 秒常常是这样：进度条走到 2/3 停住了。用户此时只有三个未知——
**它在等还是在死？已经拿到的东西还在不在？我要不要重来？**

这一版就补这一段。

**五种状态，两种颜色**

| 状态 | 卡片说什么 | 主按钮 | 颜色 |
|---|---|---|---|
| 等太久（TIMEOUT） | 15 秒没回来。可能网断了，也可能对面在忙 | 再试一次 | 红 |
| 这一步要你点头（NEED_APPROVAL） | 这次要写 3 个文件，允许后不再问 | 允许 | 红 |
| 模型连不上了（401） | 去设置改 Key；已完成的步骤不会重跑 | 去设置 | 红 |
| 没找到相关的（NO_RESULT） | 换个更具体的词 | 换个词 | 红 |
| 还在等（RUNNING） | 已经等了 12 秒 | 再等等 | **琥珀** |

琥珀只说「还没结束」。红色只说「结束了，但不好」。混用这两种颜色，用户就会把「慢」当成「坏」。

**三条规矩**

1. **失败要留住现场**：卡住的卡片不是把进度条清零重来，而是把它**停在原地变红**——
   它是墓碑，不是进度条。文案里必须写清「已保留 2 条结果」。
2. **只给一个主动作**：主按钮永远只有一个（再试一次 / 允许 / 去设置），其余都是幽灵按钮。
3. **中断不是终点，是一条 24 小时的待办**：卡片上留一条虚线恢复条「接着做：整理评审材料 · 已完成 2 步，不用重来」，
   两个动作是「接着做」和「算了」。24 小时后自动消失，进「最近任务」。

失败也进活动时间线（`↳ 换个更具体的词` 那一行），但**不进变更面板**——变更面板只记写成功的操作。

![卡住 · 超时](./prototype/shot-final-fail.png)

![卡住 · 等待中](./prototype/shot-final-failwait.png)

![接着做](./prototype/shot-final-resume.png)

![卡住 · 抽屉形态](./prototype/shot-final-faildrawer.png)

---

## v0.8 补了「第一次打开」这一段

前面七版都在描述**已经装满东西的 Helm**：44 个工具、7 个技能、3 条待办、4 条核心记忆。
可真实的第一次启动长这样：没有 Key、没有待办、没有记忆、Agent 一次没跑过——首屏上只有一个钟和几张空卡片。

所以这一版补两块：**首次引导 4 步** + **一套空状态**。

首次引导（浮在模糊首屏上的 960×556 窗口，四条永远能跳过）：

- **第 1 步 接上模型**：四个服务商（DeepSeek / OpenAI / 本地 Ollama / 自定义）→ Base URL + 模型 + Key；
  「测试连接」返回的是具体结论（连通 · 238ms · 支持工具调用 / 401 · Key 不对 / 超时 · 查代理），不是一个笼统的「失败」；
- **第 2 步 选择要开的模块**：9 张卡 + 实时「当前组合 8 卡 · 布局 时钟 5 + 今天 4 + 系统 3」；时钟与 Agent 不允许关；
- **第 3 步 让它认识你**：只问三件事（深度时段 / 当前项目 / 主动频次），下面青色块实时显示**将被写入核心记忆的三条原文**——所见即所写；
- **第 4 步 就绪**：模型 / 首屏 / 记忆 / 权限四行摘要 +「第一次打开，先让它做什么？」（规划今天 / 整理剪贴板 / 先自己看看）。

空状态 7 处（待办 / 速记 / 剪贴板 / Agent 卡 / 抽屉时间线 / 正在处理 / 记忆），统一是「一句话 + 一行人话 + 一个动作」，
不说「暂无数据」。设置 → 通用 里新增「重跑首次引导」，不会清空已有数据。

跳过引导后，顶栏日期右侧会留一枚琥珀色「未连接」胶囊——点开进设置。整个应用只有这一处在提醒模型状态，
不做横幅也不做红点：**不留道歉，只留一颗能点开修好的钉子**。

![首次引导](./prototype/shot-final-firstrun.png)

![测试连接 · 连通](./prototype/shot-final-firstrun-test.png)

![测试连接 · 401](./prototype/shot-final-firstrun-bad.png)

![首次引导 · 就绪](./prototype/shot-final-firstrun4.png)

![空状态](./prototype/shot-final-empty.png)

![空状态 · Agent 抽屉](./prototype/shot-final-emptyagent.png)

---

## v0.7 补了「技能」这一页

前面几版解决「它能做什么」（44 个工具）、「它做过什么」（变更）、「它记住什么」（记忆）。
这一版解决最后一环：**它把哪几个工具串成了什么事**。

工具多不等于事情办得对。用户不关心它有几种文件工具，只关心「早上那三件事是怎么挑出来的」。
TOOLS.md §8 早就定义了技能（名字 + 触发时机 + 工具白名单 + 步骤 + 输出 + 预算），但原型里只是抽屉底部 4 个点了没反应的 chip。

现在的技能面板（左侧导航 · 技能，580px）：

- **7 个技能**：5 个内置（晨间简报 / 会前准备 / 日终复盘 / 收件箱清空 / 每周复盘）+ 2 个自定义（论文速读 / 批量重命名），可按「内置 / 自定义 / 已停用」筛；
- **卡片正面先给触发时机**——用户最需要预期的是「它什么时候自己动」，而不是它内部怎么想；
- **工具白名单只列前 4 个 + N**：技能的价值是「少而固定」，全铺开反而看不出重点；
- **展开看步骤**：1..N 编号 + 输出形态 + 最近 3 次结果（成功 / 跳过），一次只开一张卡；
- **三个动作**：跑一次（走同一条规划 → 审批流，不是捷径）/ 编辑 SKILL.md / 停用；
- **停用仍然可见**：变灰 + 徽标 + 不计入启用数——「今天为什么没收到简报」得能一眼查到。

![技能面板](./prototype/shot-final-skills.png)

![技能展开](./prototype/shot-final-skilldetail.png)

---

## v0.6 补了「记忆」这一页

前面几版都在解决「它做了什么」，这一版解决「**它凭什么记住**」。

v0.5 的记忆只有一个「核心 4 · 归档 11」的数字。用户看不到它记了哪一句、从哪来、准不准。

现在的记忆面板（左侧导航 · 记忆，600px）：

- **四个页签**：核心（≤ 12 条，带容量条与 token 估算）/ 归档 / 候选 / 历史；
- **每条带来源与置信**：你说 / note:12 / calendar / 推断 2 次，置信 < 0.65 用琥珀标出；
- **推断先落候选**：写明「推断 3 次 · 10.29–11.10」，你点转正才进归档，点忽略就消失；
- **就地改**：改完来源变成「你改的」、置信置 1——你亲手改过就是事实；
- **删就是删**：不进回收站、不做软删除，下一轮注入立刻少一条。

![记忆面板](./prototype/shot-final-memory.png)

---

## v0.5 补了两件事

### 1. 撤销能回头查（变更面板）

时间线上的「撤销」只解决「刚才那一下能不能退」。真正的问题是：**它这两天到底动过我什么？**

所以加了一个「变更」面板（左侧导航 · 时间线右上「变更 8 ↗」）：

- **按天 + 按任务聚合**：今天 5 处 / 昨天 3 处，每次任务一张可折叠的卡；
- **每行是一次写操作**：新建 / 修改 / 移动 / 删除 / 执行，带路径、增删行数、能不能撤销；
- **点行展开看 diff**：增行绿底、删行红底，底部有 checkpoint 号和「回滚这一处」；
- **不撒谎**：`shell.run`、`app.launch` 这种退不回来的也列出来，只标「不可撤销」，不给假按钮；
- **不隐藏**：回滚过的行留着，加删除线——用户要的是「它动过这里，我现在退回去了」。

三个粒度：单条回滚 / 整次任务「全部撤销」/ 只留痕不回滚。

![变更面板](./prototype/shot-final-changes.png)

### 2. 工具面板能点开看契约

44 个工具列出来之后还有一层疑问：「`shell.run` 到底收什么参数、返回什么、能不能撤销、上次什么时候被拒过？」

现在点工具面板里任意一行，就展开四条：**入参 / 返回 / 撤销 / 最近**。
有 8 个高频工具带「最近」一行（例如 `shell.run`：昨天 3 次 · 1 次被拒），其余三个字段照常。
同一时间只展开一行，避免面板被撑爆。

![工具行展开](./prototype/shot-final-tooldetail.png)

---
## v0.4 补了两件事

### 1. 权限有了落地的地方

44 个工具光列出来不够——用户得能回答三个问题：它会自己做什么、哪些要问我、我怎么关掉它。
所以加了一个**设置窗口**（左栏四页：权限 / Agent / 通用 / 数据）：

- **权限页**是默认页：44 个工具一人一行，三段开关「自动 / 询问 / 禁用」；改过的行工具名转 lime 并挂一个「改」字。
- **参数级规则**：`shell.run(git push:*)`、`file.read(~/.ssh/**)` 这种，比逐工具更细；优先级 `deny > allow > ask > 逐工具 > 默认`。
- **「总是允许」写回这里**：审批时点「总是」，这条就出现在设置里，随时能删。
- **Agent 页**：自主程度、token 预算、每轮工具数、每天打扰上限、核心/归档记忆容量，以及 6 个主动触发的开关。
- **工具面板与设置共用同一份状态**：在设置里禁用 `shell.run`，工具面板里那一行就转灰加删除线。

![设置 · 权限](./prototype/shot-final-settings.png)

### 2. 原型能真的「跑一遍」了

点 Agent 卡的建议 chip 或输入一句话，会走一遍**规划 → 执行 → 审批 → 汇报**：

- 计划从 3 步长到 4 步，当前步骤琥珀脉冲；
- 时间线按顺序出现 `todo.list` → `note.search` → `plan.update`，每条带工具名、结果、耗时；
- 审批行重新出现，选「允许」后继续追加 `todo.create`、`clipboard.pin`，进度到 100% 再回「待命」；
- 写操作后面挂「撤销」，点了行变灰、可重做。

不是播放动画，是把 TOOLS.md 里的执行契约摆到界面上：工具名、参数、结果、可撤销，一眼能看清。

---

## v0.3 补了三件事

### 1. 工具系统做扎实了（44 个）

参考 Claude Code / Cline / Goose / OpenHands 之后，结论是**原来 27 个工具缺的是底座，不是数量**：

- **感知**：能看屏幕、看窗口、看系统状态——不只读自己数据库。
- **文件粒度**：glob / grep / 分段读 / 唯一匹配编辑，而不是「读整篇、写整篇」。
- **执行底座**：所有写操作有 `undoToken`，危险操作先进回收站，7 天内可恢复。
- **编排**：`plan.update` 把计划画到界面上，`task.spawn` 拆子 Agent，`tool.search` 按需加载。
- **记忆分层**：核心（≤12 条常驻）+ 归档（可检索）+ 历史（90 天回放）。

共 **44 个原生工具**，P0 30 个；常驻只加载 9 个，每轮 9–13 个，其余用 `tool.search` 现查现用。
工具面板可以直接看见「它到底能做什么、哪个要审批、哪些是常驻」。

![工具面板](./prototype/shot-final-tools.png)

详见 [docs/TOOLS.md](docs/TOOLS.md)。

### 2. 卡片由你编排

- 顶栏「布局」进入编辑：卡片可 **拖拽排序**、**改宽度（2–6 列）**、**移除**、**从卡片库加回**。
- 4 套预设：默认 / 工作 / 开发 / 极简。
- 布局自动保存到本地；重置一键恢复默认。
- 结果：首屏可以是 8 张卡，也可以只剩「时钟 + 今天 + Agent」。

### 3. AI 是 Agent，不是问答框

- 首屏卡从「问答」变成「状态 + 简报 + 正在处理 + 待你确认 + 下达目标」。
- 点「打开」进入 Agent 抽屉：任务、3–8 步计划、时间线（每步带工具名与可撤销）、核心/归档记忆、定时、自主程度（观察/协助/主动）。
- Agent 会主动出现：08:30 晨间简报、18:30 日终复盘、会前准备、剪贴板堆积。
- 每一个动作都有工具记录、审批和撤销；不是只回一段文字。

详见 [docs/AGENT.md](docs/AGENT.md)。

---

## 先看原型

直接用浏览器打开：

    prototype/index.html

单文件 HTML + CSS + JS，不需要依赖。

### 可以试的操作

| 操作 | 效果 |
|---|---|
| 点顶部搜索条 / 按 Ctrl+K | 打开命令面板；Agent 范围可直接下达目标 |
| 命令面板输入 / ↑ ↓ / Enter / Tab | 过滤、选择、切换范围 |
| 点待办圆圈 | 勾选 / 取消，进度环联动 |
| 速记输入框回车 | 新增一条速记（演示） |
| 点「开始专注」/ 专注卡 | 25:00 计时开始 / 暂停 |
| 按 F 或右上角最大化 | 专注模式；Esc 退出 |
| 点顶栏「布局」图标 | 进入布局编辑：拖动、改宽度、移除 |
| 布局编辑 →「卡片库」 | 加回被移除的卡片 / 查看全部模块 |
| 点 Agent 卡「打开」/ 左侧 Agent | 打开 Agent 抽屉 |
| Agent 抽屉里的「允许 / 跳过 / 总是」 | 演示审批流与状态变化；「总是」= 本会话内不再询问 |
| 抽屉「工具与技能」→ 全部 44 个 ↗ | 打开工具面板：搜索、按 P0/常驻/写操作/高风险过滤 |
| 时间线里写操作后的「撤销」 | 行变灰 + 可重做，演示 7 天可恢复 |
| 左侧导航「变更」/ 时间线右上「变更 8 ↗」 | 打开变更面板：按天 + 任务聚合所有写操作，可展开 diff、单条回滚、整组撤销 |
| 左侧导航「记忆」/ 抽屉记忆区「全部 ↗」 | 打开记忆面板：核心/归档/候选/历史，可改、可删、可取消常驻；候选可转正或忽略 |
| 工具面板里点任意一行 | 展开入参 / 返回 / 撤销 / 最近调用（44 个都有前三条，8 个带「最近」） |
| 左侧导航「技能」/ 抽屉「工具与技能」→ 全部 7 个 ↗ | 打开技能面板：7 个技能，看触发时机、工具白名单、步骤与最近结果；可停用、可跑一次 |
| 技能面板里点一张卡 | 展开步骤 1..N + 输出形态 + 最近 3 次（一次只开一张） |
| 点应用图标 / Dock | 模拟启动应用 |
| 左侧导航「设置」/ 工具面板底部「权限改在 设置」 | 打开设置：44 个工具逐行改「自动 / 询问 / 禁用」，改完工具面板同步变灰 |
| 设置 →「恢复默认」 | 清空所有覆盖项，回到默认策略 |
| 设置 → 通用 →「重跑首次引导」 | 重新走一遍 4 步引导（不清空已填的 Key 与模块） |
| 引导第 1 步「测试连接」 | 演示三态：连通 · 238ms / 401 · Key 不对 / 超时 |
| 引导第 3 步选时段、填项目 | 下方青色块实时显示将被写入的三条核心记忆 |
| 失败块「再试一次」/「去设置」/「允许」 | 演示从失败点续跑：进度不清零，前面步不重放 |
| 恢复条「接着做」 | 接着 24h 内的中断任务，副行写清停在第几步 |
| 失败块「不用了」 | 收起失败块、回到空闲；这次中断不留痕 |
| 点顶栏铃铛 | 打开通知面板：「今天 1 / 3 次」+ 三格打扰预算 + 两条未读 + 折叠的「被挡下的 3 条」 |
| 通知面板「被挡下的 3 条」 | 展开看每条为什么没提醒（专注中 / 别重复 / 和记忆冲突），没有动作按钮 |
| 通知面板「静音到 18:00」 | 按钮变「取消静音」，副标题转「已静音 · 到 18:00 自动恢复 · 仍会攒着」 |
| 通知里「打开简报」/「知道了」 | 前者关面板 + 开抽屉跑技能；后者把这条标成已读（圆点转灰） |
| 按 `?` / 顶栏键盘图标 / 设置·通用「打开」 | 打开键位表：9 组 39 条，可搜、可点键帽改键 |
| 键位表搜索框输入「专注」或 `ctrl` | 过滤到 3 条 / 若干条；键帽字符也参与匹配 |
| 键位表里点 `Ctrl K` 的键帽 | 行内变「按下新键…」，按下新组合即生效，Esc 取消 |
| 按 `G` 后按 `H` / `M` / `S` / `K` / `B` | G 起手序列：首屏 / 记忆 / 技能 / 变更 / 通知；2.6 秒无动作自动取消 |
| 命令面板输入 `>专注`、`@fig`、`#评审` | 前缀切换范围，输入框右侧出现「范围 · 动作」胶囊 |
| 按 `T` / `N` / `A` / `C` | 单键直达今天 / 速记 / Agent / 剪贴板；光标在输入框里时不触发 |
| Agent 忙时再交一个目标（或点建议 chip） | 卡片出现「排队 N」虚线行，抽屉「队列」区多一行，toast 报位次 |
| 队列排满时交第 4 个 | toast「排满了（3 个）」+ 抽屉自动打开，队列仍是 3 项 |
| 队列某行 hover →「插队」/「取消」 | 移到队首 / 移除；序号立即顺延，不跳号 |
| 抽屉审批点「允许」 | 前台任务收尾，卡片换成完成牌：三行工具结果 + 三个动作 + 3 秒接续倒计时 |
| 卡片上的队列条（琥珀「降级 1」） | 点开抽屉看卡在哪；「去处理」接队尾、「先放着」保留 24 小时 |
| 完成牌上「再来一次」/「还差一点」/「收起」 | 重跑同一目标 / 补一句要求再跑 / 收牌；「收起」时若有下一件在等，立即接续 |
| 输入「整理评审材料」（不指定哪个评审） | 卡片换成提问牌：青色「等你回答」+ 一题两三个选项（带来源线索） |
| 提问牌上选第一项 | 翻到第二题，第一题折成一行 `✓ Q1 这周三的设计评审`；抽屉里两题同时在 |
| 提问牌「按最可能的来」 | 未答的题一次填第一项，继续执行；完成牌上多一行琥珀 `assume` |
| 提问牌「先放着」 | 卡片回待命 + 恢复条；抽屉「正在处理」变「停住了 · 等你回来答」 |
| 真身里同样的提问（`app/`） | 卡片一题一屏、抽屉一次列全，答完 `agent_answer` 接着跑；`allow_assume=false` 时没有「按最可能的来」 |
| 抽屉里问答 | 卡片与抽屉同步；答完立刻收起牌继续跑 |
| 你离开两小时回来（点顶栏铃铛旁的「离开」态，或直接看卡片） | 卡片换成回来块：头部「你走开时 · 2 小时 15 分」、中部一条要你的事、底部「做完 3 · 挡下 1」 |
| 回来块上点「答一句」 | 那条从「要你」移到「做完了」顶部，toast 报「还剩 N 件等你」 |
| 回来块右上「看 5 件 ›」 | 抽屉打开并滚到回来块：三段（要你的 / 做完了 / 挡下了）+ 底部三动作 |
| 抽屉里点「好，继续」 | 两块一起收起，回到待命；任务状态一个没动 |
| 抽屉里点「全部标已读」 | 收起 + toast「记录还在时间线里」——已读不是处理 |
| 没有任何要你的事时回到屏幕前 | 中部一行 `✓ 没有要你处理的`，右下「4 秒后自己收起」，悬停暂停 |

> 首次启动与空状态：`?firstrun` 引导第一步、`?firstrun&frstep=0|1|2|3` 指定步、`?firstrun&frtest=1` 演示「连通」、`?firstrun&frtest=bad` 演示 401、`?empty=1` 空首屏、`?empty=agent` 空首屏 + 抽屉、`?snap=1` 关动效（截图用）。
> 直接跳到某个视图：`?agent` 抽屉、`?tools` 工具面板、`?changes` 变更面板、`?memory` 记忆面板、`?skills` 技能面板、`?settings` 设置、`?palette` 命令面板、`?focus` 专注、`?edit` 布局编辑、`?library` 卡片库，可叠加 `&demo=1`。
> 指定记忆页签：`?memory=core|cand|history`。
> 技能面板：`?skills&skill=0` 展开第一个技能、`?skills&skf=custom` 只看自定义、`?skills&skrun=0` 直接跑第一个技能（落到 Agent 抽屉里）。
> 失败与恢复：`?fail=timeout|perm|auth|empty|waiting` 五种状态、`?faildrawer=timeout` 只看抽屉形态、`?resume=1` 中断后回到首屏的恢复条、`?skipped=1` 跳过引导后的空首屏。
> 通知：`?notify` 打开面板、`?notify&ntheld` 展开「被挡下的 3 条」、`?notify&ntempty` 空态、`?notify&ntmute` 静音态。
> 键盘：`?keys` 打开键位表、`?keys&kmq=专注` 带搜索词、`?kmseq` 显示 G 序列提示条、`?palette=cmd` 命令面板动作模式、`?palette=all&palq=>专注` 带前缀。
> 展开某一行：`?tools&tool=shell.run`（工具面板）、`?changes&task=0&row=1`（变更面板第一张任务的第二行）。
> 演示某个工具被改过：`?tools&perm=deny:shell.run,ask:file.trash`（工具面板里 `shell.run` 会转灰加删除线）。

> 完成与交回：`?done=ok` 全部成功、`?done=part` 有一条 404、`?done=hand` 预算用完交回你手里、`?done=ok&queue&dnhold` 带下一件在等（倒计时冻结，截图用）；加 `&agent` 同时开抽屉看完成块。
> 提问：`?ask=1` 卡片第一题、`?ask=1&askstep=1` 答完第一题（自动翻页，截图用）、`?ask=1&asklater=1` 点「先放着」后的待命态（截图用）、`?ask=2&agent` 抽屉一次列全（Q1 已预答）、`?ask=guess` 按假设做完的完成牌；加 `&agent` 同时开抽屉。
> 队列：`?queue` 两条排队项、`?queue=full` 三条（演示排满）、`?qhold` 一条降级块、`?qidle` 空闲态带一条排队、`?qtask=整理下载文件夹` 模拟提交一个目标看「已排队」toast。
> 走开与回来：`?away=1` 要你 1 件（默认）、`?away=2` 要你 2 件、`?away0` 一件都不要你（试自动收起）、`?awayq` 同时有队列条、`?awhold` 冻结 4 秒倒计时（截图用）；加 `&agent` 同时开抽屉看三段明细。
> 演示数据；加 ?demo=1 冻结在 09:41，方便截图。

---

## 文件结构

    helm/
    ├── app/                  # Tauri 2 真身（Vue 3 + TS + Vite，SQLite）
    │   └── src-tauri/        # Rust：db / commands / sys / apps / icons / agent / mcp（MCP 客户端）
    │       └── tests/        # mock_mcp.mjs / mock_mcp_http.mjs：mcp.rs 与 agent.rs 集成测试用的 MCP 测试桩
    │       └── installer/    # 自写 NSIS 安装包：installer.nsi / build-installer.mjs / make-art.py + bmp
    ├── Helm.exe              # release 版裸 exe（便于直接双击）
    ├── Helm_0.45.0_arm64-setup.exe  # 自写 NSIS 安装包（npm run bundle:nsis 产出）
    ├── docs/
    │   ├── PRODUCT.md        # 产品定义、用户、循环、范围、指标、风险
    │   ├── DESIGN.md         # 设计系统、组件、布局编辑器、Agent 组件
    │   ├── AGENT.md          # 个人 Agent：状态机、记忆、工具、审批、触发器
    │   ├── TOOLS.md          # 44 个原生工具：分组、契约、权限、技能、落地顺序
    │   └── ARCHITECTURE.md   # Tauri / SQLite / 启动 / 数据模型 / Agent 运行时
    ├── prototype/
    │   ├── index.html        # 可点击原型（单文件）
    │   ├── shot-final-away.png          # 回来块：三段计数 + 一条要你
    │   ├── shot-final-away-drawer.png   # 抽屉里三段全在
    │   ├── shot-final-away-zero.png     # 没有要你的事，4 秒后自己收起
    │   ├── shot-final-away-queue.png    # 回来块与队列条共存
    │   ├── shot-final-ask.png            # 提问牌：卡片一题一屏
    │   ├── shot-final-ask-answer.png     # 答完第一题折成一行
    │   ├── shot-final-ask-all.png        # 抽屉里一次列全
    │   ├── shot-final-ask-assume.png     # 按假设做完，结果里标出
    │   ├── shot-final-ask-later.png      # 「先放着」：停在等你回答那一步
    │   ├── shot-final-done.png           # 完成牌：全部成功
    │   ├── shot-final-done-part.png      # 完成牌：有一条 404
    │   ├── shot-final-done-hand.png      # 完成牌：预算用完，交回你手里
    │   ├── shot-final-done-next.png      # 完成牌 + 3 秒接续倒计时
    │   ├── shot-final-done-drawer.png    # 抽屉里的完成块
    │   ├── shot-final-queue.png           # 卡片上的排队行
    │   ├── shot-final-queue-full.png      # 队列排满 3 个
    │   ├── shot-final-queue-hold.png      # 降级块：等你确认
    │   ├── shot-final-notify.png
    │   ├── shot-final-notify-held.png
    │   ├── shot-final-notify-empty.png
    │   ├── shot-final-keys.png
    │   ├── shot-final-keys-search.png
    │   ├── shot-final-keys-seq.png
    │   ├── shot-final-palette-cmd.png
    │   ├── shot-final-dashboard.png
    │   ├── shot-final-layout.png
    │   ├── shot-final-agent.png
    │   ├── shot-final-tools.png
    │   ├── shot-final-tooldetail.png
    │   ├── shot-final-changes.png
    │   ├── shot-final-memory.png
    │   ├── shot-final-skills.png
    │   ├── shot-final-skilldetail.png
    │   ├── shot-final-fail.png
    │   ├── shot-final-failwait.png
    │   ├── shot-final-resume.png
    │   ├── shot-final-faildrawer.png
    │   ├── shot-final-firstrun.png
    │   ├── shot-final-firstrun-test.png
    │   ├── shot-final-firstrun-bad.png
    │   ├── shot-final-firstrun4.png
    │   ├── shot-final-empty.png
    │   ├── shot-final-emptyagent.png
    │   ├── shot-final-settings.png
    │   ├── shot-final-palette.png
    │   └── shot-final-focus.png
    └── README.md

---

## 三个关键设计决策

1. **全屏是产品定义，不是设置项**
   启动即全屏；Esc 才回到窗口。不是最大化，是真的盖住任务栏。

2. **默认 8 个模块，但布局归你**
   时钟 / 今天 / 系统+天气 / 速记 / 速达 / Agent / 剪贴板 / 日历；专注是模式，不占卡片。
   默认布局是「推荐」，不是「规定」；卡片可拖、可缩、可删、可加。

3. **Agent 是主角，不是搜索框旁边的聊天窗**
   首屏卡负责「现在怎么样、在做什么、需要你确认什么」；
   抽屉负责「目标、时间线、记忆、计划、权限」；
   命令面板负责「一句话交给它」。

---

## 与 x-hub 的关系

| | x-hub | Helm |
|---|---|---|
| 形态 | 窗口 / 托盘 | 开机全屏 |
| 首屏模块 | 14+ 固定 | 8 个默认，可自由编排 |
| AI | 对话 + 工具 | 个人 Agent（状态/记忆/主动/审批） |
| 启动 | 默认隐藏到托盘 | 默认出现 |
| 交互 | 鼠标 + 快捷键 | 键盘优先 |
| 气质 | 热闹的效率空间 | 安静的驾驶舱 |

Helm 不是 x-hub 的替代品；它是在 x-hub 验证的方向上，做一个更聚焦、更像「第一屏」的版本。

---

## 下一步

1. 「最近任务」已在 v0.33 补齐到原型 `prototype/index.html`（侧栏入口 / Ctrl Shift G 的 G T / 命令面板 / `?tasks` 参数，与真身 `TasksPanel.vue` 同一套文案与标签），两边入口已对齐。
2. Agent 工具面 44 个设计目录全部接上真实命令（常驻 9 个 + 按需加载 35 个，含 v0.27 的 `task.spawn / skill.run` 编排工具）；参数级规则引擎已在 v0.28 落地（拒绝 → 允许 → 询问 → 逐工具 → 默认，子循环同样受约束）；`file.read` 已在 v0.29 接上 PDF / .docx / .xlsx / .pptx，并标 `untrusted`、检测注入；`skill.run` 的整链撤回已在 v0.30 落地（汇总行当把手，一个 `undoToken` 倒序退回这一轮全部写操作，面板与角标不重复计数）；v0.31 落地 `shell.job` 持久化（任务元数据落 `jobs/<id>.json`，重启后仍可 `status / log / kill`）与回收站 7 天清理定时器；v0.32 落地模型看图（截图/图片以 `image_url` 数据块附进对话，设置 · Agent 模型段三档开关，默认按模型名自动判断）；v0.34 落地 `task.spawn` 子 Agent 留痕（建带 `parent_id` 的子任务行、自己的事件流与步数/token 记账、抽屉「子 Agent」区块可展开，子任务不进最近任务/历史/忙碌判断）；v0.35 补齐事件触发（会前 15 分钟 / 剪贴板堆积 20 条 / 白天 40 分钟空闲，起跑成功才记账，普通通知走每天 3 次预算）并把专注状态落库（`focus.state`）；v0.36 加界面缩放（设置 · 通用五档 + Ctrl + / - / 0，走 WebView2 SetZoomFactor，跟随 Windows 显示缩放再叠一档）；v0.37 对齐真实版本号（0.37.0，标题栏与设置页读 app_info）并用自写 installer.nsi 产出 NSIS 安装包（`npm run bundle:nsis`，安装/卸载真机验证通过）；v0.38 换上自绘应用图标（青柠渐变圆角方块 + 几何 H，替换占位图；标题栏、安装向导与 favicon 同源）并重打 0.38.0 安装包复验安装/卸载；v0.39 接入 MCP 客户端（stdio + Streamable HTTP、tools/list 动态发现、懒加载进 Agent、每服务器独立权限、结果标 untrusted 且不进撤销账本，设置页新增 MCP 分页，0.39.0 安装包）；v0.40 落地亮色主题（三档、一套 token 两套皮肤、原生底色与配色同步；0.40.0 安装包）；v0.41 落地全局搜索（Rust `search_all` 统一六来源 + 命令面板高亮与定位跳转，0.41.0 安装包）；v0.42 截图与贴图；v0.43 日历月视图与专注统计；v0.44 待办排期进日历；v0.45 待办提醒（到点进通知面板）；v0.46 快速粘贴面板（全局 `Ctrl+Shift+V` 列历史、选中即贴；0.46.0 安装包）；v0.47 整目录备份与恢复（设置 → 数据：`VACUUM INTO` 快照 + 白名单目录打 zip、校验后暂存并重启恢复、留恢复前安全快照与旧目录；0.47.0 安装包）；v0.48 命令面板增强（最近搜索持久化、每页 20 条加载更多、`Ctrl+Enter` 右侧只读预览；0.48.0 安装包）；v0.49 速记增强（文件夹 / 标签 / 置顶 / 自动保存、列表搜索改中文子串；0.49.0 安装包）；v0.50 日历拖拽排期（定时块拖动改时间 / 跨列换日 / 底边调时长，全天行与月视图日程、待办拖到别格改期；0.50.0 安装包）；v0.51 速记最近删除（左栏回收视图、只读详情、单条恢复回原文件夹与标签、两次确认彻底删除 / 清空；0.51.0 安装包）；v0.52 待办重复（每天 / 工作日 / 每周 / 每月四种规则、完成时生成独立的下一次、子条可单独修改、误点可撤回未动过的下一次；0.52.0 安装包）；v0.53 速记标签可编辑（左栏标签行的 ⋯ 面板：改名、六色 / 无色换色，已贴速记、筛选与回收站芯片同步，不改速记正文与保存时间；0.53.0 安装包）；v0.54 速记嵌套文件夹（文件夹可互相嵌套成树，最多 5 层：建子文件夹、折叠 / 展开并记住折叠状态、⋯ 菜单里移动到另一文件夹或顶层；面包屑与编辑器下拉显示完整路径；点文件夹只看直接挂在它里面的速记；0.54.0 安装包）；v0.55 清空记忆（设置 → 数据新增「清空记忆」：一次清空核心 / 归档 / 候选三层与固定键，速记、待办、日历、速达、剪贴板、任务历史与设置都不动，两下确认、5 秒自动退回、不可撤销，清空后侧栏角标与记忆面板即时刷新；0.55.0 安装包）；v0.56 全部数据导出（设置 → 数据「全部数据」升级为完整可读 JSON：速记带文件夹路径与标签，外加待办、日历、记忆、文件夹、标签、速达、布局、设置；每次另起一份不覆盖，页内回执与重开恢复；0.56.0 安装包）；v0.57 速记分页（列表筛选、排序与分页移到后端：每页 50 条、加载更多续接，全部速记 / 未归档计数与搜索命中数以后端 total 为准，超过 200 条也能翻到底；（命令面板跳转时自动加载到目标所在页；0.57.0 安装包）；v0.58 从 JSON 导入（设置 → 数据新增「从 JSON 导入」：选一份 helm-export JSON 整份替换业务表，重复待办锚点接回，旧版导出容错，导入前自动安全备份，两段确认；0.58.0 安装包）；v0.59 速达手动添加 / 拖拽导入 / 移除（速达页新增「＋ 添加应用」与拖拽导入：登记开始菜单扫不到的程序，只记路径不复制文件；手动条目可两段确认移除，扫描条目不动；0.59.0 安装包）；v0.60 速达已运行就切到前台（启动前按目标 exe 名匹配运行中的可见窗口，命中则还原并切前台、不计启动次数，未命中才真正启动；`.lnk` 先解析出目标 exe / 参数 / 工作目录再启动；0.60.0 安装包）；v0.61 待办重复的提醒随下一次继承（子条保持父条同一份提醒提前量，算出的提醒已过点就不带，新子条从「未响过」开始、到点由调度线程响一次；0.61.0 安装包）；v0.62 加了速达手动条目就地改名 / 换路径（✎ 编辑面板，见上 v0.62 节）；v0.63 给待办重复加了第五种规则 yearly 每年（按锚定日期的月-日与钟点推进，2 月 29 日平年落 2 月 28 日、闰年回 29 日，见上 v0.63 节）；0.63.0 安装包）；v0.64 日历日程提前提醒（新建 / 编辑面板选提前 10 分钟 / 30 分钟 / 1 小时 / 2 小时 / 1 天或自定义提前量，到点落进通知面板「日程提醒」章，点「打开」跳到日历那一周并高亮；改期按原提前量平移、重新待响；0.64.0 安装包）；v0.65 速记双链（正文写 `[[标题]]` 链到速记、`[[#标签]]` 链到标签筛选，正文下方列出引用与被引用，`[[` 弹补全，Enter / Tab 收下第一条；反向链接由后端按标题现查，不受软删影响；0.65.0 安装包）；v0.66 命令面板快捷录入（在命令面板写「加一条 …」直接加待办——时间 / 优先级沿用待办页 `parseTodo`，写「记一条 …」直接存速记并打开编辑器；结果最上面一行预告会存成什么，回车落库跳转；纯函数 `quickAdd.ts` 46 项断言，不新增 Rust 命令；117 项真机 CDP 验收全过；0.66.0 安装包）。v0.67 剪贴板清理建议（顶栏「清理建议」按纯本地规则分成疑似敏感信息 / 疑似手机号 / 超过 7 天未固定 / 超大文本 / 堆积五组，逐条勾选、两下确认后一次批量删除；`clipTidy.ts` 65 项断言、新增 `clip_delete_many` 命令、74 项真机 CDP 验收全过；0.67.0 安装包）。v0.68 布局编辑收口（首屏编辑改一下就存：260ms 防抖写 `settings.layout`，点完成 / 切页 / 关窗立即补写，编辑条上有保存状态与「撤销本次」回到动手之前，失败标红保留改动可重试；不新增 Rust 命令、未改表结构；61 项真机 CDP 验收全过；0.68.0 安装包）。仍有的缺口：`task.spawn` 仍是同步只读、不继承对话；[TOOLS.md](docs/TOOLS.md) §12 的 M4 与 M6 已完成，往后按需补这些缺口。 v0.69 起设置 → 权限页有「本会话已放行」一节，可逐个撤销或两下清空；撤掉后下一次调用重新问。 v0.70 起 Agent 失败会写 failure 事件并数同因连停，连停 2 次首按钮变「换个做法」（`agent_resume_alt`，可带一句提示）；写工具重试按任务+工具+参数指纹幂等重放（新表 `agent_idem`，M0022），抽屉输入框 `Ctrl+Enter` 换个做法；94 项真机 CDP 验收全过；0.70.0 安装包）；v0.71 起失败时间线把同因连败合成一行并给「↳ 怎么办」hint，401 归回「模型连不上了」（79 项真机验收全过；0.71.0 安装包）。v0.72 给 Agent 加了「等待中」态：模型调用放后台线程，8 秒后琥珀色 RUNNING + 已等秒数 + 「再等等 / 中断」，15 秒（可每次 +15 秒延到 60 秒封顶）没回话转 TIMEOUT「等太久了」；中断即 handoff 可马上接着做，迟到回话不覆盖结果（62 项真机验收全过；0.72.0 安装包）。 v0.73 通知收口：静默时段 22:00–08:00 可配、被挡下保留 7 天可查（带往日日期章与 why）、面板静默时预算条写「已静默」三格变暗、设置 → 通用新增「通知」段（静默时段可编辑、预算 3 次/天、被挡下保留 7 天）；74 项真机验收全过；0.73.0 安装包。 v0.74 回来块收口：要你处理写持久回执（approval.granted / approval.skipped / task.answered），处理完前端快照即时把那条从「要你」挪到「做完」头部、抽屉让位后自动回块；要你=0 时 4 秒自动收起（悬停暂停）、要你非 0 不倒计时；离开时长满一小时按 5 分钟一档取整（8 小时 3 分显示「8 小时」）；总览卡回来时提问牌让位不再溢出；82 项真机验收全过；0.74.0 安装包。 v0.75 恢复窗收口：被叫停 / 关窗打断 / 失败后点「稍后 / 算了」的任务在 24 小时内于卡片与抽屉显示虚线恢复条「接着做：<目标>」＋副行（你叫停了｜上次关窗打断了｜这一步没成 · 已完成 n 步，不用重来 · 还能接着做 X 小时 Y 分），「接着做」从停下的步续跑、「算了」只本地收起不写库；满 24h 后从此刻收起、沉进「最近任务」仍可回看并接着做，`agent::list` 改按 `updated_at` 24 小时过滤并倒序；`lib/resume.ts` 44 项断言，cargo 300 passed，真机验收 v1 24/24 + v3 31/31 + v4 36/36 全过；0.75.0 安装包。v0.76 把失败态的影响说明、改 Key 后接着做的步数一致性与「toast 不是唯一载体」补到卡片和抽屉的失败块上。具体做法：失败块加 `ul.fi-keep[data-keep]` 三行影响说明（`已完成 N / T 步 · 做过的都留着`、`已做成 M 件（工具名…）`、连败时 `同一个原因已停 K 次`）；401 / NO_MODEL 在设置页保存过模型后首按钮换成「接着做」（`modelFixedSince`）；续跑时卡片与抽屉的运行区出现 `div.r-echo[data-echo]` 回执（`已从第 N+1 步接着做 · 前面 N 步不重跑`，换做法是 `换个做法 · 已从第 N 步接着做 · 前面 N 步不重跑`）；后端只在 `record_failure` 的 payload 里多带 `step / kept`，命令仍 164 个；`failInfo.ts` 141 项断言、cargo 300 passed、真机验收 v1 5/5 + v2 21/21 + v3 32/32 + v4 31/31；0.76.0 安装包 `67F23EE7…3B43`。v0.77 把首次启动与空状态收口：模型胶囊只剩「未连接 / 模型名」两种显示（`ModelPill.vue` 重写）；首次引导的测试块按 `error_kind` 给标题与下一步、改输入即清旧结果、Esc 跳过、重跑时从 `memory_list` 预填三条核心记忆，存模型与测试后各 `bumpModel()`、第 2 步提交后 `bumpLayout()`；七处空状态统一为主标题 + 人话 + 可点动作（待办实心按钮「添加第一条」、其余文字链「记一条 / 再看一眼 / 说一句 / 看看它有哪些工具 / 去补三条」），Agent 卡三枚建议 chip 点击填输入框并提示；`lib/moduleTools.ts` 把布局里关掉的卡片映射成工具组（clipboard.* / calendar.* / today.get+todo.* / note.* / app.*），`agent.rs` 的 `schema_plan / tool_search / tool_schemas / drive 子循环 / run_tool_opt` 对隐藏模块生效并回 `module_off`「剪贴板工具没开」，`system_prompt` 写入关掉的模块和「我还不知道你的作息」规则；工具面板与抽屉标「未启用」。`moduleTools.ts` 18 项断言、cargo 301 passed、真机 T1 11/11 + T2 29/29 + T3 24/24 + T4 6/6 + T5 8/8 = 78 项全过；0.77.0 安装包 `CDB836E7…89FB`。v0.78 把工具失败收口成一份契约：`agent.rs` 的 `contract_result` 统一补全大写 `code`、`hint`（≤40 字）、`retryable`（工具声明；缺省按不可撤销工具表 + 暂时性码）与默认 `cause`，`shell.rs` 超时改回 `TIMEOUT` 错误并带 `partial`（命令、输出、耗时），`clipboard.list` 识别注入回 `INJECTION` + `partial.clips`，`failInfo.ts` 把 `partial` 变「已保留 N 条结果 / 已保留现场 / 已保留命令输出（N 行）」、把 `retryable` 变「可再试一次 / 换个做法」，并把同工具同 code 的相邻 error 合并成「第 N 次失败 · 已停」一行（可展开看前几次）；`failInfo.ts` 188 项断言、cargo 304 passed、真机 v1 63/63 + v2 24/24 = 87 项全过；0.78.0 安装包 `7ECB964A…B28BF`。v0.77 把首次启动与空状态收口：模型胶囊只剩「未连接 / 模型名」两种显示（`ModelPill.vue` 重写）；首次引导的测试块按 `error_kind` 给标题与下一步、改输入即清旧结果、Esc 跳过、重跑时从 `memory_list` 预填三条核心记忆，存模型与测试后各 `bumpModel()`、第 2 步提交后 `bumpLayout()`；七处空状态统一为主标题 + 人话 + 可点动作（待办实心按钮「添加第一条」、其余文字链「记一条 / 再看一眼 / 说一句 / 看看它有哪些工具 / 去补三条」），Agent 卡三枚建议 chip 点击填输入框并提示；`lib/moduleTools.ts` 把布局里关掉的卡片映射成工具组（clipboard.* / calendar.* / today.get+todo.* / note.* / app.*），`agent.rs` 的 `schema_plan / tool_search / tool_schemas / drive 子循环 / run_tool_opt` 对隐藏模块生效并回 `module_off`「剪贴板工具没开」，`system_prompt` 写入关掉的模块和「我还不知道你的作息」规则；工具面板与抽屉标「未启用」。`moduleTools.ts` 18 项断言、cargo 301 passed、真机 T1 11/11 + T2 29/29 + T3 24/24 + T4 6/6 + T5 8/8 = 78 项全过；0.77.0 安装包 `CDB836E7…89FB`。v0.78 把工具失败收口成一份契约：`agent.rs` 的 `contract_result` 统一补全大写 `code`、`hint`（≤40 字）、`retryable`（工具声明；缺省按不可撤销工具表 + 暂时性码）与默认 `cause`，`shell.rs` 超时改回 `TIMEOUT` 错误并带 `partial`（命令、输出、耗时），`clipboard.list` 识别注入回 `INJECTION` + `partial.clips`，`failInfo.ts` 把 `partial` 变「已保留 N 条结果 / 已保留现场 / 已保留命令输出（N 行）」、把 `retryable` 变「可再试一次 / 换个做法」，并把同工具同 code 的相邻 error 合并成「第 N 次失败 · 已停」一行（可展开看前几次）；`failInfo.ts` 188 项断言、cargo 304 passed、真机 v1 63/63 + v2 24/24 = 87 项全过；0.78.0 安装包 `7ECB964A…B28BF`。v0.77 把首次启动与空状态收口：模型胶囊只剩「未连接 / 模型名」两种显示（`ModelPill.vue` 重写）；首次引导的测试块按 `error_kind` 给标题与下一步、改输入即清旧结果、Esc 跳过、重跑时从 `memory_list` 预填三条核心记忆，存模型与测试后各 `bumpModel()`、第 2 步提交后 `bumpLayout()`；七处空状态统一为主标题 + 人话 + 可点动作（待办实心按钮「添加第一条」、其余文字链「记一条 / 再看一眼 / 说一句 / 看看它有哪些工具 / 去补三条」），Agent 卡三枚建议 chip 点击填输入框并提示；`lib/moduleTools.ts` 把布局里关掉的卡片映射成工具组（clipboard.* / calendar.* / today.get+todo.* / note.* / app.*），`agent.rs` 的 `schema_plan / tool_search / tool_schemas / drive 子循环 / run_tool_opt` 对隐藏模块生效并回 `module_off`「剪贴板工具没开」，`system_prompt` 写入关掉的模块和「我还不知道你的作息」规则；工具面板与抽屉标「未启用」。`moduleTools.ts` 18 项断言、cargo 301 passed、真机 T1 11/11 + T2 29/29 + T3 24/24 + T4 6/6 + T5 8/8 = 78 项全过；0.77.0 安装包 `CDB836E7…89FB`。v0.78 把工具失败收口成一份契约：`agent.rs` 的 `contract_result` 统一补全大写 `code`、`hint`（≤40 字）、`retryable`（工具声明；缺省按不可撤销工具表 + 暂时性码）与默认 `cause`，`shell.rs` 超时改回 `TIMEOUT` 错误并带 `partial`（命令、输出、耗时），`clipboard.list` 识别注入回 `INJECTION` + `partial.clips`，`failInfo.ts` 把 `partial` 变「已保留 N 条结果 / 已保留现场 / 已保留命令输出（N 行）」、把 `retryable` 变「可再试一次 / 换个做法」，并把同工具同 code 的相邻 error 合并成「第 N 次失败 · 已停」一行（可展开看前几次）；`failInfo.ts` 188 项断言、cargo 304 passed、真机 v1 63/63 + v2 24/24 = 87 项全过；0.78.0 安装包 `7ECB964A…B28BF`。v0.79 把权限收口：`agent.rs` 新增「始终允许」名单（`pref.v1.always`，`always_allow / always_list / always_revoke`，`perm_of` 顺序为整工具规则 → 显式逐工具覆盖 → `always` → MCP → 默认），审批卡加第四个按钮「始终允许」（`decide` 的 `forever` 动作，回执「你放行了「x」· 以后不再问」），「本会话总是允许」仍只写进程内存；规则行文案改「因为规则 X」；设置 → 权限新增「始终允许」段（逐条撤销 / 两下清空 / 空态），逐工具行对名单内工具显示「自动」并标「始终」，点「询问」强制写显式覆盖压过 always；`prefs.ts` 写回偏好时保留 `always`；命令 164→166，cargo 307 passed、vue-tsc 通过，真机 v1 10/10 + v2a 16/16 + v2b 27/27 = 53 项全过；0.79.0 安装包 `5D7C183C…E2B4`。 v0.80 把记忆面板收口：`memory.rs` 的 `remember` 对推断（conf<0.6）第二次命中先进 `archival` 不再自动进 `core`（要进核心只能由用户点 ↑ 提到核心；候选「转正」只进归档），`update / set_layer` 缺失 key 报错；`MemoryPanel.vue` 搜索同时匹配内容与来源、Esc 取消编辑不再被 blur 误存、保存后来源记作「你改的」置信 1、行上显示来源与命中次数、候选行说明「转正后进归档 · 不点就一直在候选，不进核心」、底部「＋ 新增」手记一条直接进核心（来源「你说」）；`agent.rs` 的 `memory_save` 回执文案对齐；无新命令（仍 166），cargo 308 passed、vue-tsc 通过，真机 v1 47/47 + v2 15/15 = 62 项全过；0.80.0 安装包 `72386587…B00A`。v0.81 给写工具审批加了干跑：`agent.rs` 的 `dry_run` 在审批事件前只读推演一遍（待办新建 / 更新的逐字段 diff、速记、记忆、日程、提醒），`files.rs` 的 `dry_write / dry_edit / dry_trash / dry_move` 校验与真写同源但不落盘，结果放进审批 `payload.dry`；前端 `lib/dryRun.ts` 的 `dryView` 把成功变成「将改什么」清单（最多 4 行 + 还有 N 条）、把失败变成「这一处会失败」+ 大写错误码 + `↳ hint`，仍可点「允许」试一次，真写失败按 v0.78 同一契约进时间线；卡片审批态收起简报 / chips 并限高避免按钮被挡；`dryRun.ts` 31 项断言、cargo 313 passed、真机 v1 66/66 + v2 53/53 + v3 43/43 = 162 项全过；0.81.0 安装包 `230EDCD7…DC99`。 v0.82 收口了全屏启动壳：`screen.rs` 用 `settings["window.last"]` 记上次显示器的名字 / 工作区与正常窗口矩形，启动时先摆到上次屏幕再进全屏，Esc / F11 / 标题栏按钮统一走 `window_set_fullscreen`，全屏挂 `data-workbench-max` 并用 DWM 去圆角，退出全屏后按外框精确还原（`win_set_rect` + `snap_back_normal`），Esc 分层一次只关一层；`winFrame.ts` 42 项断言、cargo 319 passed、真机 v1 22/22 + v2 20/20 + v3 12/12 = 54 项全过；0.82.0 安装包 `14F582F7…C109A`。v0.83 变更面板验收收口（`files.rs` 的 `line_diff` 按行 LCS 生成真行级 diff 写进 `change_log` 的 `undo_token.diff`，`changes.rs` 的 `file.write / file.edit` 优先用它、旧记录退回首行摘要，`shell.run / app.launch` 记一行现场、不可撤销只留痕；`undo` 后退回的 diff 清空并写 `undone_at`，`change_undo / change_undo_task` 发 `agent` 事件让侧栏角标立即减，`AgentDrawer` 补调 `readPending()`；前端 `lib/changeView.ts` 44 项断言 + `ChangePanel.vue` 折叠超长 diff、空 diff 占位句、meta 三分支；`cargo test --lib` 325 passed，真机 v1 37/37 + v2 51/51 = 88 项全过；0.83.0 安装包 `0B48363E…C298E`）。 v0.84 把托盘与全局呼出收口：托盘菜单加「开机启动」勾选项（`tray.rs` 的 `CheckMenuItem`，与设置页、注册表 HKCU\Run 同源，tooltip 写「Helm · 开机启动已开」或「Helm」）；全局呼出 Ctrl+Shift+Space 从启动期固定注册改为运行时可开关（`hotkeys.rs`，偏好 `hotkey.global`，被占用时把原因写进 `global_error` 并在设置页如实显示，失败不拖垮启动，截图 / 快速粘贴两把键不受影响）；新增 `tray_state / tray_menu / hotkey_state / hotkey_set_global` 命令（168 → 172）；设置 → 通用页「开机启动」接托盘实时状态，「全局呼出」「托盘」「另外两把键」三行显示真实状态并随 `hotkey` 事件刷新；`cargo test --lib` 330 passed，真机后端 42/42 + 界面 27/27 + 重启 6/6 + 5/5 = 80 项全过；0.84.0 安装包 `0DC05C0A…C9901`）。 v0.85 加自动更新：`updates.rs` 用 Ed25519 验签清单、三段数字比版本，有新版本下载安装包到 `updates/` 并复核 SHA-256（`update_state / update_set_feed / update_check`，命令 172 → 175），设置 → 通用页多「更新」区块（当前版本 / 清单地址 / 检查更新 / 结果与本地路径）；`cargo test --lib` 336 passed，真机后端 38/38 + 界面 32/32 = 70 项全过；0.85.0 安装包 `ED68815E…784A`。 v0.86 加 Agent 流式回话：`llm.rs` 新增 `chat_stream`（SSE 逐行、delta 累积、工具调用分片按 index 合并、usage 取真值、整包 JSON 兜底），`agent.rs` 新增 live 表与 `live_tick`（新内容把等待截止推到此刻 +15 秒），`agent_detail` 带 `live`；前端 `failInfo.ts` 的 `streamView` 与卡片 / 抽屉的青柠色进度条（不写半句，回话完整后一次落时间线）；`cargo test --lib` 342 passed，真机卡片 34/34 + 抽屉 40/40 = 74 项全过；0.86.0 安装包 `01B8299B…D3D4`。 v0.87 做多语言第一批：简体中文 / English 双语（`pref.v1.locale`、`lib/i18n.ts` 291 条词条与 48 项断言），外壳 / 命令面板（含英文触发词）/ 设置通用页全部双语且立即切换不重启，其余页面仍中文。 v0.88 云同步（设置 → 通用 → 云同步：任意同步目录 + 口令，PBKDF2-SHA256 60 万轮 + XChaCha20-Poly1305 加密整份数据为 helm-sync.helm；上传 / 拉取整份快照，拉取前自动留安全快照并保留本机 sync.dir；错口令 / 篡改如实报错且不动数据；`sync.rs` 新模块 + 4 命令、`cargo test --lib` 346 passed、真机 v1 45 + v2 41 全过；0.88.0 安装包）。 v0.89 专注模式收口（`lib/focusBreaks.ts` 28 断言 + `lib/focus.ts` / `FocusCard` / `FocusOverlay` / `FocusStats` 更新；暂停记打断、放弃记轮、卡片 / 全屏 / 统计三处可见、按天留 90 天；`notify.rs` 专注中连固定日程也挡下，暂停 / 放弃 / 跑完即放开；`triggers.focus` 开关进入全屏自动开始计时；`cargo test --lib` 346 passed、真机 v1 47 + v2 25 全过；0.89.0 安装包）。v0.90 会前准备收口：首屏时钟卡加「下一项」（下一场非全天日程 + 倒计时 + 1 小时进度条），会前 15 分钟窗内如实显示 即将开始 / 已关 / 模型未连上，真实调度线程起出的会前任务就绪后可点进抽屉；通知与最近任务 / 记忆历史的技能、触发来源翻成人话（lib/prep.ts 92 断言 + ClockCard.vue / NotifyPanel / TasksPanel / MemoryPanel 更新；未改 Rust，cargo test --lib 346 passed、真机 v1 36 + v2 38 全过；0.90.0 安装包）；v0.91 起有扩展系统：`extensions/<slug>/EXTENSION.md` 写自己的常驻指令（≤ 4000 字），侧栏「扩展」/ `⌃⇧E` 面板可新建、改原文、停用启用、两下确认删除，启用且解析无误的按名字排序拼进 Agent 系统提示（extensions.rs + ExtensionPanel.vue，命令 185；cargo test --lib 351 passed、真机 v1 38 + v1b 18 + v2 54 全过；0.91.0 安装包）；v0.92 手机端最小切片（内置局域网只读快照看板：设置 → 通用 →「手机看板」开关 / 端口 / 二维码 / 复制地址 / 换口令，手机浏览器扫码看今天待办、未来 3 天日程、最近 5 条速记与今日专注，20 秒自动刷新；0.92.0 安装包）；v0.93 失败块回滚联动（任务卡与抽屉的失败块底部「撤回这一轮的 N 处」，按任务复用整组撤销，混合轮写清「动过 total 处 / 其中 n 处可撤回 / 另有 rest 处只留痕」，步骤不作废；0.93.0 安装包）；v0.94 干跑补全（审批前「将改什么」补齐剪贴板写回 / 固定 / 归档、发通知、改计划、回滚、运行技能六个写工具的只读推演与同源失败预告，卡片与抽屉都折成「还有 N 条」；cargo test --lib 357 passed、真机 v1 40 + v2 54 全过；0.94.0 安装包）。v0.95 干跑 act 工具补全（`app.launch / window.focus / shell.run / shell.job / task.spawn / screen.capture / file.open` 七个默认弹审批的工具各有只读干跑与同源失败预告，成功框标题改「将做什么」，`mcp__*` 等仍回退影响说明；cargo test --lib 358 passed、真机 v1 184 项全过；0.95.0 安装包）；v0.96 暂停态 paused（停止 / Ctrl+. / 关窗打断 / 杀掉进程都落成 paused，24h 内恢复条接着做、过期沉最近任务仍可续做，Ctrl+. 与抽屉 Ctrl+Enter 两处键位修正；cargo test --lib 359 passed、真机 v1 23 + v2 27 + v3 24 全 74 项；0.96.0 安装包）。 v0.97 速达自定义（别名 / 置顶 / 隐藏，apps 表 M0023 三列、app_customize / app_hidden_list 两命令 → 161；`File Explorer` 等 AppX / 非 exe / 坏路径快捷方式回退到 .lnk 拉起与多候选宿主 exe 切前台；`appDisplay.ts` 21 断言、cargo 362 passed、真机 v1 40 + v1b 6 + v2 32 + v3 18 = 96 项；0.97.0 安装包）。；v0.98 默认模型配置改官方 DeepSeek（`provider` deepseek / base_url `https://api.deepseek.com` / 模型 `deepseek-chat`，`ModelCfg.model` 缺省不再空串），清理了开发端点地址与失效的 `model.helm` 凭据，用户库 `model.cfg` 重置为官方默认（cargo 363 passed、vue-tsc 0、真机安装后 `model_get` 返回官方默认且 `has_key:false`；0.98.0 安装包已重装）。
3. 用真实数据跑一周，再决定要不要加剪贴板/日历同步（提问的重启恢复已在真机走过：杀进程冷启动后卡片与抽屉按 `ask_json/ask_answers` 重画）。

---

## 说明

- 名称 Helm 是代号，可换；文案、数据、图标都是设计占位。
- 应用图标为手绘/字母占位，未使用品牌官方素材。
- 参考了 x-hub 的 Bento 与玻璃质感，但布局、配色、组件、文案为独立设计。
- 开源协议：[MIT License](./LICENSE)（可自由使用、修改、分发与商用，保留版权与许可声明即可）。
