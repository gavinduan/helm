// v0.87 多语言：简体中文 / English 核心界面。经 prefs.ts 间接依赖 vue（reactive）；自测脚本读 DICTS 不需要运行 vue 组件。
// 设计决定：
// 1. 语言是「偏好」不是「系统猜测」——存在 pref.v1.locale，默认 zh-CN；不跟随 Windows 显示语言。
// 2. 词条是按界面语义取键的扁平表 zh / en，不做运行时机器翻译；en 缺键由自测抓出来。
// 3. 中文是基准，默认界面逐字不变；English 覆盖外壳、命令面板与「设置 · 通用」页。
import { reactive } from "vue";

export type Locale = "zh-CN" | "en-US";
export const LOCALES: { code: Locale; label: string; sub: string }[] = [
  { code: "zh-CN", label: "简体中文", sub: "默认 · 与原型一致的中文界面" },
  { code: "en-US", label: "English", sub: "Core screens: title bar, sidebar, command palette, Settings → General" },
];
export const DEFAULT_LOCALE: Locale = "zh-CN";
/** 当前界面语言。响应式：切语言时模板里的 t() 立刻重算。 */
export const i18n = reactive<{ locale: Locale }>({ locale: DEFAULT_LOCALE });

/** 把任意输入归一化成受支持的语言；不认识的回到默认（手改坏 pref.v1 不炸界面）。 */
export function normalizeLocale(raw: unknown): Locale {
  if (raw === "en-US" || raw === "en") return "en-US";
  if (raw === "zh-CN" || raw === "zh") return "zh-CN";
  return DEFAULT_LOCALE;
}
export function setLocale(raw: unknown): Locale {
  i18n.locale = normalizeLocale(raw);
  return i18n.locale;
}
export function currentLocale(): Locale { return i18n.locale; }
export function isEn(): boolean { return i18n.locale === "en-US"; }

/** 文案里的 {name} 插值：缺的参数原样保留（自测能发现漏传）。 */
export function fill(tpl: string, vars?: Record<string, string | number>): string {
  if (!vars) return tpl;
  return tpl.replace(/\{(\w+)\}/g, (m, k: string) => (k in vars ? String(vars[k]) : m));
}

/** 词条表的紧凑写法：每行 key=文案；# 开头是注释，空行忽略；第一个 = 之后全算文案。 */
function parse(src: string): Record<string, string> {
  const out: Record<string, string> = {};
  for (const raw of src.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    const i = line.indexOf("=");
    if (i < 0) throw new Error("i18n 词条缺等号：" + line);
    const k = line.slice(0, i).trim();
    if (k in out) throw new Error("i18n 词条重复：" + k);
    out[k] = line.slice(i + 1).trim();
  }
  return out;
}

const ZH_SRC = String.raw`
# ---- 标题栏 / 模型 / 侧栏 / 底部 ----
tb.snip=截图 Ctrl+Shift+A
tb.keymap=键盘表 ?
tb.bell.show=通知
tb.bell.hide=收起通知
tb.fullscreen=全屏 F11
tb.minimize=最小化
tb.close=退出
mp.offline=未连接
mp.tip.nokey=模型未连接（还没有 API Key）· 点这里去填
mp.tip.notest=模型未连接（还没测过）· 点这里测一次
mp.tip.nocfg=模型未连接（还没填地址或模型名）· 点这里去设置
mp.tip.ok=模型已连接 · {ms} ms
mp.tip.bad=模型未连接（上次没连上）· 点这里检查
nav.home=总览
nav.notes=笔记
nav.todos=待办
nav.apps=速达
nav.clips=剪贴板
nav.calendar=日历
nav.focus=专注
nav.settings=设置
nav.changes=变更
nav.memory=记忆
nav.skills=技能
nav.extensions=扩展
nav.tasks=最近任务
nav.expand=展开
nav.collapse=收起
nav.palette=命令面板
dock.allApps=全部应用
dock.settings=设置
dock.switched=已切到 {name}
app.empty=这个视图还没有内容。
app.seq.more=再按一个：{seq}
app.seq.cancel=Esc 取消
# ---- 命令面板：外壳 ----
cp.placeholder=搜索笔记、待办、剪贴板、应用、日历、记忆…
cp.range.cmd=动作
cp.range.app=应用
cp.range.note=速记
cp.searching=搜索中
cp.hint.cmd=只找动作
cp.hint.app=只找应用
cp.hint.note=只找速记
cp.hint.quick=「加一条」加待办 · 「记一条」记速记
cp.hint.tail=首字符即范围 · Ctrl+↵ 预览
cp.sect.recent=最近搜索 · {n} 条
cp.sect.recentHint=Enter 填回输入框
cp.foot.pick=选择
cp.foot.open=打开
cp.foot.preview=预览全文
cp.foot.tab=切换范围
cp.foot.brand=Helm · 全局搜索（FTS5）
cp.peek.close=关闭预览（Esc）
cp.peek.loading=正在读取完整内容…
cp.peek.bad=这条内容打不开了
cp.peek.alt=剪贴板图片
cp.peek.empty=这条没有更多内容了。
cp.peek.foot=只读预览 · 完整内容
cp.peek.footHint=返回列表 · ↑↓ 选择 · Ctrl↵ 预览另一条
# ---- 命令面板：范围与标签 ----
cp.mode.all=全部
cp.mode.note=笔记
cp.mode.todo=待办
cp.mode.clip=剪贴板
cp.mode.event=日历
cp.mode.memory=记忆
cp.mode.app=应用
cp.mode.cmd=动作
cp.mode.ai=Agent
cp.kind.note=速记
cp.kind.todo=待办
cp.kind.clip=剪贴板
cp.kind.app=应用
cp.kind.event=日历
cp.kind.memory=记忆
cp.clip.link=链接
cp.clip.code=代码
cp.clip.image=图片
cp.clip.file=文件
cp.clip.text=文本
cp.cat.work=工作
cp.cat.personal=个人
cp.cat.reminder=提醒
cp.layer.core=核心
cp.layer.archival=归档
cp.layer.cand=候选
cp.tag.todoDone=待办 · 已完成
cp.tag.todo=待办
cp.tag.clip=剪贴板 · {kind}
cp.tag.event=日历 · {cat}
cp.tag.memory=记忆 · {layer}
cp.when.last=上次 {ago}
cp.recent.last=上次 {ago}
cp.recent.tag=最近
cp.recent.clear=清除最近搜索
cp.recent.clearSub=不再保留这 {n} 条记录
cp.actions.tag=动作
cp.ai.ask=问 Agent：{q}
cp.ai.sub=把这句话交给 Helm，它来决定怎么做
cp.more.sub=每页 {n} 条 · 按相关度接着往下
cp.empty.searching=搜索中…
cp.empty.err=搜索暂时不可用，请稍后再试
cp.empty.quick=接着写内容，或按 Enter 看提示
cp.empty.ai=输入一句话，Enter 交给 Agent
cp.empty.idle=输入关键词开始搜索
cp.empty.moreErr=加载下一页失败：{err}
cp.empty.none=没有匹配结果
cp.quick.todoEmpty=接着写要加的待办，比如「加一条 买牛奶」
cp.quick.noteEmpty=接着写要记的内容，比如「记一条 评审先给结论」
cp.quick.due=截止 {when}
cp.quick.noDue=没有截止日期
cp.quick.pri={pri}优先级
cp.pri.0=低
cp.pri.1=中
cp.pri.2=高
cp.quick.todoTitle=加一条待办…
cp.quick.noteTitle=记一条速记…
cp.quick.todoSub=在后面接着写内容，比如「加一条 明天 10:00 交设计稿 !3」
cp.quick.noteSub=在后面接着写内容，回车直接存下
cp.quick.todoExcerpt=加待办「{title}」
cp.quick.noteExcerpt=记速记「{title}」
cp.quick.todoHint={bits} · 回车直接记下
cp.quick.noteHint=存进速记并打开这一条 · 回车直接记下
cp.quick.tag=快捷录入
cp.toast.todo=已加待办「{title}」{due}{pri}
cp.toast.note=已记下速记「{title}」
cp.toast.fail=没记下：{err}
cp.ago.now=刚刚
cp.ago.min={n} 分钟前
cp.ago.hour={n} 小时前
cp.ago.yesterday=昨天
cp.date.md={m}月{d}日 {hm}
cp.more.label=加载更多（已显示 {shown}{total} 条）
cp.more.total= / 共 {total}
cp.more.loading=加载中…
# ---- 命令面板：动作 ----
cp.act.snip=截图
cp.act.snip.sub=框选屏幕 · 复制 / 贴到桌面 / 保存 · Ctrl+Shift+A
cp.act.home=回总览
cp.act.home.sub=首屏 · 1
cp.act.apps=打开速达
cp.act.apps.sub=全部应用 · 4
cp.act.notes=打开笔记
cp.act.notes.sub=全部速记 · 2
cp.act.todos=打开待办
cp.act.todos.sub=今天 / 逾期 / 之后
cp.act.clips=打开剪贴板
cp.act.clips.sub=复制过的历史 · 可回贴
cp.act.calendar=打开日历
cp.act.calendar.sub=一周七列 · 本地日程
cp.act.focus=进入专注
cp.act.focus.sub=一屏只剩时间 · 5
cp.act.settings=打开设置
cp.act.settings.sub=数据目录 / 快捷键 · 6
cp.act.memory=打开记忆
cp.act.memory.sub=它到底记住了我什么
cp.act.tools=看全部工具
cp.act.tools.sub=44 个能力 · 权限在哪改
cp.act.changes=打开变更
cp.act.changes.sub=Agent 写过的每一处 · 可回滚
cp.act.tasks=最近任务
cp.act.tasks.sub=收尾超过 24 小时 · 沉下来的记录
cp.act.skills=打开技能
cp.act.skills.sub=固定工具 + 固定步骤 · 跑一次
cp.act.keys=看键盘表
cp.act.keys.sub=每个动作的键 · 3 个可以改
cp.act.scan=扫描开始菜单
cp.act.scan.sub=把新装的应用加进速达
# ---- 设置：外壳 ----
st.title=设置
st.foot.palette=Ctrl K 打开命令面板
st.foot.esc=Esc 关闭设置
st.x=关闭 Esc
st.tab.perm=权限
st.tab.perm.sub=逐工具决定「自动 / 询问 / 禁用」，规则支持参数级匹配
st.tab.agent=Agent
st.tab.agent.sub=模型、自主程度、预算、主动触发
st.tab.mcp=MCP
st.tab.mcp.sub=接入外部 MCP 服务器：stdio 子进程或 Streamable HTTP，工具按需加载
st.tab.general=通用
st.tab.general.sub=启动、外观、快捷键
st.tab.data=数据
st.tab.data.sub=目录、占用、导出、备份
# ---- 设置 · 通用 · 启动 ----
st.g.startup=启动
st.g.autoFs=开机全屏
st.g.autoFs.sub=首帧后全屏，Esc 回到窗口
st.g.autostart=开机启动
st.g.autostart.sub=登录后自动打开 Helm（写注册表 HKCU\Run，托盘菜单也能勾）
st.g.on=开
st.g.off=关
st.g.fs=全屏
st.g.fs.sub=Esc / F11 切换 · 只管窗口，不改「开机全屏」偏好 · 现在：{now}
st.g.fs.btn=全屏
st.g.fs.win=窗口
st.g.winSaved=窗口记忆
st.g.reading=读取中…
st.g.hotkey=全局呼出
st.g.tray=托盘
st.g.tray.text=图标在 · 悬停：{tooltip} · 菜单 {n} 项
st.g.tray.gone=托盘图标不在
st.g.tray.autoOn=开机启动 ✓
st.g.tray.autoOff=开机启动 ·
st.g.others=另外两把键
st.g.others.ok=✓ {name} {key}
st.g.others.bad=✗ {name} {key}
st.g.snip=截图
st.g.paste=快速粘贴
st.g.rerun=重新跑一遍引导
st.g.rerun.sub=改模型、重挑模块、重写核心记忆
st.g.rerun.btn=重跑
st.hk.registered=已生效 · 在任何界面按一下，显示 / 收起 Helm
st.hk.notReg=没注册上：{err}
st.hk.notRegNoErr=偏好是开，但这把键此刻没注册上
st.hk.off=已关 · 按 Ctrl+Shift+Space 不会唤出（截图 / 快速粘贴不受影响）
# ---- 设置 · 通用 · 键盘 ----
st.g.kb=键盘
st.g.kb.table=键位表
st.g.kb.table.sub=9 组 39 条 · 能不能不用鼠标，看这张表
st.g.kb.open=打开
st.g.kb.pal=命令面板
st.g.kb.pal.sub=打字找东西 / 找动作 · 可改
st.g.kb.focus=专注模式
st.g.kb.focus.sub=一屏只剩时间与今天 · 可改
st.g.kb.help=这一页
st.g.kb.help.sub=键位表自己的入口 · 可改
st.g.kb.single=单键
st.g.kb.single.sub=T 今天 · N 速记 · A Agent · C 剪贴板
st.g.kb.zoom=界面缩放
st.g.kb.zoom.sub=放大 / 缩小一档 · 回到 100%
st.g.kb.views=切视图
st.g.kb.views.sub=总览 / 笔记 / 待办 / 速达 / 剪贴板 / 日历 / 专注 / 设置
# ---- 设置 · 通用 · 外观 ----
st.g.look=外观
st.g.lang=界面语言
st.g.lang.sub=现在 {now} · 中文 / English 切换立即生效，不用重启；这一版先覆盖外壳、「命令面板」与「设置 · 通用」页
st.g.zoom=界面大小
st.g.zoom.sub=现在 {zoom}% · Windows 显示缩放（125% / 150% / 175%）会自动跟随，这里再整体放大一档；Ctrl + / - 细调，Ctrl 0 回 100%
st.g.zoom.def=默认大小
st.g.theme=主题
st.g.theme.sub=现在 {now} · 跟随系统会跟着 Windows 的「应用模式」在深浅之间自动切换；深色是 Helm 的默认皮肤
st.theme.system=跟随系统
st.theme.system.sub=跟着 Windows 的应用模式自动切换
st.theme.dark=深色
st.theme.dark.sub=Helm 的默认皮肤
st.theme.light=亮色
st.theme.light.sub=暖纸底 · 适合白天与亮环境
st.theme.now.dark=深色
st.theme.now.light=亮色
st.g.motion=动效
st.g.motion.sub=面板 300ms / 脉冲 2.2s
st.g.motion.std=标准
st.g.motion.reduce=减少
# ---- 设置 · 通用 · 通知 ----
st.g.notify=通知
st.g.quiet=静默时段
st.g.quiet.sub=这段时间里非固定日程不打扰、进「被挡下」；起止写成一样等于关掉 · 现在{now}
st.g.quiet.in=正处在静默时段里
st.g.quiet.out=不在静默时段
st.g.quiet.from=静默开始
st.g.quiet.to=静默结束
st.g.quiet.save=保存
st.g.quiet.saving=保存中…
st.g.budget=打扰预算
st.g.budget.sub=超出的进「被挡下的」：不弹，但留着。固定日程（晨间简报 / 日终复盘）不占预算
st.g.budget.val={n} 次/天
st.g.held=被挡下的保留
st.g.held.sub=被静音 / 静默 / 专注 / 重复 / 预算挡下的那些，7 天内都能在铃铛面板里展开查到；过期的自动清掉
st.g.held.val={n} 天
# ---- 设置 · 通用 · 更新 ----
st.g.update=更新
st.g.upd.ver=当前版本
st.g.upd.ver.sub=拉签名清单 → 验签 → 比版本 → 下载安装包并复核 SHA-256；装的时候双击 updates 里下好的安装包
st.g.upd.latest=清单：v{ver}
st.g.upd.never=还没查过
st.g.upd.feed=清单地址
st.g.upd.feed.sub=本地路径 / file:// / http(s)；空 = 没配，检查更新会提示你先填
st.g.upd.save=保存
st.g.upd.check=检查更新
st.g.upd.checking=检查中…
st.g.upd.result=结果
st.g.upd.result.none=还没检查过 · 填好清单地址后点「检查更新」
st.g.upd.result.path=已存到 {path}（{bytes} 字节 · SHA-256 {sha}…）
# ---- 设置 · 通用 · 云同步（v0.88）----
st.g.sync=云同步
st.g.sync.title=把整份数据加密后放进同一个文件夹
st.g.sync.sub=口令在本机派生密钥后加密整份快照；换台机器填同一个目录同一个口令就能拉回来
st.g.sync.resolved=实际目录：{dir}
st.g.sync.dir=同步目录
st.g.sync.dir.sub=任意本地或已同步的文件夹（OneDrive、坚果云盘等）；留空 = 用数据目录下的 sync
st.g.sync.dir.ph=例如 D:\OneDrive\HelmSync（留空恢复默认）
st.g.sync.remote=云端快照
st.g.sync.remote.info={device} 于 {when} 上传 · {bytes} 字节 · v{ver}
st.g.sync.remote.none=目录里还没有加密快照
st.g.sync.counts=快照里：{notes} 条速记 · {todos} 条待办 · {events} 个日程 · {memory} 条记忆 · {folders} 个文件夹 · {tags} 个标签 · {apps} 个应用
st.g.sync.pass=同步口令
st.g.sync.pass.sub=只用来加解密，不会上传，也不会存进本机；至少 4 个字符
st.g.sync.pass.ph=输入口令（不保存）
st.g.sync.push=上传
st.g.sync.pushing=上传中…
st.g.sync.pull=拉取
st.g.sync.pulling=拉取中…
st.g.sync.last=最近一次同步
st.g.sync.last.push={when} 上传了 {bytes} 字节
st.g.sync.last.pull={when} 拉取了 {device} 于 {when2} 上传的快照
st.g.sync.last.none=还没同步过
st.g.sync.safety=拉取前已自动留一份安全快照：{name}
# ---- 设置 · 通用 · 手机看板 ----
st.g.mobile=手机看板
st.g.mobile.title=同一个 Wi-Fi 下，用手机扫一下看今天的安排
st.g.mobile.sub=只读快照：今天待办、接下来 3 天日程、最近速记、今日专注。写还是回电脑上
st.g.mobile.on=已开着 · 手机扫下面的码就打开
st.g.mobile.off=现在关着 · 开了以后手机才能打开
st.g.mobile.addr=扫码地址
st.g.mobile.port=端口
st.g.mobile.token=口令（换一个旧二维码立刻失效）
st.g.mobile.noqr=开了手机看板，二维码才会出现在这里
st.g.mobile.qr=用手机相机扫一下，或者浏览器打开这个地址
st.g.mobile.copy=复制地址
st.g.mobile.rotate=换个口令
st.g.mobile.local=只能在这台电脑上打开（没找到局域网地址）：{url}
st.g.mobile.hint=电脑和手机要在同一个网络；电脑睡眠或 Helm 关掉时打不开。页面每 20 秒自己刷新一次。
st.g.mobile.dir=? 需要访问权限（Windows 防火墙第一次可能会问你）
st.g.mobile.badport=端口得是 1024–65535 之间的整数（1024 以下要管理员权限）
st.t.mobOn=已打开手机看板 · 手机扫下面的二维码
st.t.mobOff=已关掉手机看板 · 端口已释放
st.t.mobRot=已换新口令 · 旧二维码失效了
st.t.mobCopy=已复制扫码地址
st.t.mobCopyFail=复制失败：{err}
# ---- 设置 · 通用 · 云同步提示语 ----
st.t.syncDirSet=同步目录已保存
st.t.syncDirDefault=已恢复默认同步目录（数据目录下的 sync）
st.t.syncPushed=已上传并加密 · {n} 字节
st.t.syncPushFail=上传失败：{err}
st.t.syncPulled=已从云端恢复 · {n} 条速记（拉取前的数据已留安全快照）
st.t.syncPullFail=拉取失败：{err}
# ---- 设置 · 通用 · 提示语（toast）----
st.t.fsFail=切换全屏失败：{err}
st.t.autoOn=开机启动已开 · 登录后自动打开 Helm（托盘里也打了勾）
st.t.autoOff=已取消开机启动
st.t.setFail=设置失败：{err}
st.t.hkOn=已打开全局呼出 · Ctrl+Shift+Space
st.t.hkOff=已关掉全局呼出 · 仍可用托盘或左键单击图标叫出 Helm
st.t.updSaved=清单地址已保存
st.t.updCleared=已清掉清单地址
st.t.saveFail=保存失败：{err}
st.t.updCheckFail=检查更新失败：{err}
st.t.updNew=有新版本
st.t.updLatest=已是最新
st.t.quietBad=时间写成 HH:MM，比如 22:00 / 08:00
st.t.quietOff=已关掉静默时段 · 随时都可能开口
st.t.quietSet=已设为 {from}–{to} 静默{now}
st.t.quietNow= · 现在就在静默里
st.t.notifyFail=读取通知设置失败：{err}
`;

const EN_SRC = String.raw`
# ---- title bar / model / sidebar / dock ----
tb.snip=Screenshot Ctrl+Shift+A
tb.keymap=Keyboard map ?
tb.bell.show=Notifications
tb.bell.hide=Hide notifications
tb.fullscreen=Fullscreen F11
tb.minimize=Minimize
tb.close=Exit
mp.offline=Not connected
mp.tip.nokey=Model not connected (no API key yet) · Click to add one
mp.tip.notest=Model not connected (not tested yet) · Click to test
mp.tip.nocfg=Model not connected (URL or model name missing) · Click to open Settings
mp.tip.ok=Model connected · {ms} ms
mp.tip.bad=Model not connected (last attempt failed) · Click to check
nav.home=Home
nav.notes=Notes
nav.todos=To-dos
nav.apps=Apps
nav.clips=Clips
nav.calendar=Calendar
nav.focus=Focus
nav.settings=Settings
nav.changes=Changes
nav.memory=Memory
nav.skills=Skills
nav.extensions=Extensions
nav.tasks=Recent tasks
nav.expand=Expand
nav.collapse=Collapse
nav.palette=Command palette
dock.allApps=All apps
dock.settings=Settings
dock.switched=Switched to {name}
app.empty=Nothing here yet.
app.seq.more=Press one more: {seq}
app.seq.cancel=Esc to cancel
# ---- command palette: shell ----
cp.placeholder=Search notes, to-dos, clips, apps, calendar, memory…
cp.range.cmd=Actions
cp.range.app=Apps
cp.range.note=Notes
cp.searching=Searching
cp.hint.cmd=actions only
cp.hint.app=apps only
cp.hint.note=notes only
cp.hint.quick=“Add …” adds a to-do · “Note …” saves a note
cp.hint.tail=First char sets scope · Ctrl+↵ preview
cp.sect.recent=Recent searches · {n}
cp.sect.recentHint=Enter refills the box
cp.foot.pick=Select
cp.foot.open=Open
cp.foot.preview=Preview full text
cp.foot.tab=Switch scope
cp.foot.brand=Helm · Global search (FTS5)
cp.peek.close=Close preview (Esc)
cp.peek.loading=Loading full content…
cp.peek.bad=This item can’t be opened
cp.peek.alt=Clipboard image
cp.peek.empty=Nothing more in this item.
cp.peek.foot=Read-only preview · full content
cp.peek.footHint=Back to list · ↑↓ select · Ctrl↵ preview another
# ---- command palette: scopes and tags ----
cp.mode.all=All
cp.mode.note=Notes
cp.mode.todo=To-dos
cp.mode.clip=Clips
cp.mode.event=Calendar
cp.mode.memory=Memory
cp.mode.app=Apps
cp.mode.cmd=Actions
cp.mode.ai=Agent
cp.kind.note=Note
cp.kind.todo=To-do
cp.kind.clip=Clip
cp.kind.app=App
cp.kind.event=Calendar
cp.kind.memory=Memory
cp.clip.link=Link
cp.clip.code=Code
cp.clip.image=Image
cp.clip.file=File
cp.clip.text=Text
cp.cat.work=Work
cp.cat.personal=Personal
cp.cat.reminder=Reminder
cp.layer.core=Core
cp.layer.archival=Archived
cp.layer.cand=Candidate
cp.tag.todoDone=To-do · Done
cp.tag.todo=To-do
cp.tag.clip=Clip · {kind}
cp.tag.event=Calendar · {cat}
cp.tag.memory=Memory · {layer}
cp.when.last=Last {ago}
cp.recent.last=Last {ago}
cp.recent.tag=Recent
cp.recent.clear=Clear recent searches
cp.recent.clearSub=Forget these {n} items
cp.actions.tag=Action
cp.ai.ask=Ask Agent: {q}
cp.ai.sub=Hand this sentence to Helm and let it decide what to do
cp.more.sub={n} per page · keep going by relevance
cp.empty.searching=Searching…
cp.empty.err=Search is unavailable right now. Try again shortly
cp.empty.quick=Keep typing, or press Enter for a hint
cp.empty.ai=Type a sentence, press Enter to hand it to Agent
cp.empty.idle=Type keywords to start searching
cp.empty.moreErr=Couldn’t load the next page: {err}
cp.empty.none=No matches
cp.quick.todoEmpty=Keep typing the to-do, e.g. “Add buy milk”
cp.quick.noteEmpty=Keep typing the note, e.g. “Note review starts with the conclusion”
cp.quick.due=Due {when}
cp.quick.noDue=No due date
cp.quick.pri={pri} priority
cp.pri.0=Low
cp.pri.1=Medium
cp.pri.2=High
cp.quick.todoTitle=Add a to-do…
cp.quick.noteTitle=Save a note…
cp.quick.todoSub=Keep typing here, e.g. “Add tomorrow 10:00 send the draft !3”
cp.quick.noteSub=Keep typing here, Enter saves it right away
cp.quick.todoExcerpt=Add to-do “{title}”
cp.quick.noteExcerpt=Save note “{title}”
cp.quick.todoHint={bits} · Enter saves it
cp.quick.noteHint=Saves to Notes and opens it · Enter saves it
cp.quick.tag=Quick add
cp.toast.todo=Added to-do “{title}”{due}{pri}
cp.toast.note=Saved note “{title}”
cp.toast.fail=Not saved: {err}
cp.ago.now=just now
cp.ago.min={n} min ago
cp.ago.hour={n} h ago
cp.ago.yesterday=yesterday
cp.date.md={m}/{d} {hm}
cp.more.label=Load more ({shown}{total} shown)
cp.more.total= of {total}
cp.more.loading=Loading…
# ---- command palette: actions ----
cp.act.snip=Screenshot
cp.act.snip.sub=Marquee the screen · copy / pin to desktop / save · Ctrl+Shift+A
cp.act.home=Go home
cp.act.home.sub=First screen · 1
cp.act.apps=Open Apps
cp.act.apps.sub=All apps · 4
cp.act.notes=Open Notes
cp.act.notes.sub=All notes · 2
cp.act.todos=Open To-dos
cp.act.todos.sub=Today / overdue / later
cp.act.clips=Open Clips
cp.act.clips.sub=Copy history · paste back
cp.act.calendar=Open Calendar
cp.act.calendar.sub=Seven-day week · local events
cp.act.focus=Enter Focus
cp.act.focus.sub=Only time on screen · 5
cp.act.settings=Open Settings
cp.act.settings.sub=Data folder / shortcuts · 6
cp.act.memory=Open Memory
cp.act.memory.sub=What it actually remembers about me
cp.act.tools=See all tools
cp.act.tools.sub=44 capabilities · where to change permissions
cp.act.changes=Open Changes
cp.act.changes.sub=Every file the Agent touched · undoable
cp.act.tasks=Recent tasks
cp.act.tasks.sub=Finished over 24 h ago · settled records
cp.act.skills=Open Skills
cp.act.skills.sub=Fixed tools + fixed steps · run once
cp.act.keys=Keyboard map
cp.act.keys.sub=Every action’s key · 3 are remappable
cp.act.scan=Scan Start menu
cp.act.scan.sub=Add newly installed apps to Apps
# ---- settings: shell ----
st.title=Settings
st.foot.palette=Ctrl K opens the command palette
st.foot.esc=Esc closes Settings
st.x=Close Esc
st.tab.perm=Permissions
st.tab.perm.sub=Per tool: Auto / Ask / Deny · parameter-level rules supported
st.tab.agent=Agent
st.tab.agent.sub=Model, autonomy, budget, proactive triggers
st.tab.mcp=MCP
st.tab.mcp.sub=External MCP servers: stdio child process or Streamable HTTP, tools loaded on demand
st.tab.general=General
st.tab.general.sub=Startup, appearance, shortcuts
st.tab.data=Data
st.tab.data.sub=Folders, storage, export, backup
# ---- settings · general · startup ----
st.g.startup=Startup
st.g.autoFs=Fullscreen on launch
st.g.autoFs.sub=Fullscreen after the first frame; Esc returns to a window
st.g.autostart=Launch at sign-in
st.g.autostart.sub=Open Helm automatically after signing in (writes HKCU\Run; the tray menu can toggle it too)
st.g.on=On
st.g.off=Off
st.g.fs=Fullscreen
st.g.fs.sub=Esc / F11 toggles · moves the window only, doesn’t change “Fullscreen on launch” · Now: {now}
st.g.fs.btn=Fullscreen
st.g.fs.win=Window
st.g.winSaved=Window memory
st.g.reading=Reading…
st.g.hotkey=Global summon
st.g.tray=Tray
st.g.tray.text=Icon present · tooltip: {tooltip} · {n} menu items
st.g.tray.gone=Tray icon is missing
st.g.tray.autoOn=Launch at sign-in ✓
st.g.tray.autoOff=Launch at sign-in ·
st.g.others=Two more shortcuts
st.g.others.ok=✓ {name} {key}
st.g.others.bad=✗ {name} {key}
st.g.snip=Screenshot
st.g.paste=Quick paste
st.g.rerun=Run the setup guide again
st.g.rerun.sub=Change the model, re-pick modules, rewrite core memories
st.g.rerun.btn=Rerun
st.hk.registered=Active · press it anywhere to show / hide Helm
st.hk.notReg=Not registered: {err}
st.hk.notRegNoErr=The preference is on, but this key isn’t registered right now
st.hk.off=Off · Ctrl+Shift+Space won’t summon Helm (screenshot / quick paste still work)
# ---- settings · general · keyboard ----
st.g.kb=Keyboard
st.g.kb.table=Keyboard map
st.g.kb.table.sub=9 groups, 39 rows · can you go mouse-free? check this table
st.g.kb.open=Open
st.g.kb.pal=Command palette
st.g.kb.pal.sub=Type to find things or actions · remappable
st.g.kb.focus=Focus mode
st.g.kb.focus.sub=Only time and today on screen · remappable
st.g.kb.help=This page
st.g.kb.help.sub=The keyboard map’s own entry · remappable
st.g.kb.single=Single keys
st.g.kb.single.sub=T today · N note · A Agent · C clips
st.g.kb.zoom=Interface zoom
st.g.kb.zoom.sub=Zoom in / out one step · back to 100%
st.g.kb.views=Switch views
st.g.kb.views.sub=Home / Notes / To-dos / Apps / Clips / Calendar / Focus / Settings
# ---- settings · general · appearance ----
st.g.look=Appearance
st.g.lang=Language
st.g.lang.sub=Now {now} · Chinese / English switches instantly, no restart; this version covers the shell, Command palette and Settings → General
st.g.zoom=Interface size
st.g.zoom.sub=Now {zoom}% · Windows display scaling (125% / 150% / 175%) is followed automatically; this zooms one more step overall. Ctrl + / - fine-tunes, Ctrl 0 returns to 100%
st.g.zoom.def=Default size
st.g.theme=Theme
st.g.theme.sub=Now {now} · Follow system tracks Windows “app mode” between dark and light; dark is Helm’s default skin
st.theme.system=Follow system
st.theme.system.sub=Tracks Windows app mode automatically
st.theme.dark=Dark
st.theme.dark.sub=Helm’s default skin
st.theme.light=Light
st.theme.light.sub=Warm paper background · for daytime and bright rooms
st.theme.now.dark=Dark
st.theme.now.light=Light
st.g.motion=Motion
st.g.motion.sub=Panels 300ms / pulse 2.2s
st.g.motion.std=Standard
st.g.motion.reduce=Reduced
# ---- settings · general · notifications ----
st.g.notify=Notifications
st.g.quiet=Quiet hours
st.g.quiet.sub=Outside fixed rituals nothing interrupts; it goes to “Held back”. Same start and end turns it off · Now {now}
st.g.quiet.in=in quiet hours
st.g.quiet.out=not in quiet hours
st.g.quiet.from=Quiet hours start
st.g.quiet.to=Quiet hours end
st.g.quiet.save=Save
st.g.quiet.saving=Saving…
st.g.budget=Interruption budget
st.g.budget.sub=Anything over it goes to “Held back”: not shown, but kept. Fixed rituals (morning brief / evening review) don’t count
st.g.budget.val={n} / day
st.g.held=Held back for
st.g.held.sub=Anything held by mute / quiet hours / focus / duplicate / budget can be expanded in the bell panel for 7 days; older ones are cleaned up
st.g.held.val={n} days
# ---- settings · general · update ----
st.g.update=Updates
st.g.upd.ver=Current version
st.g.upd.ver.sub=Fetch signed manifest → verify signature → compare versions → download installer and check SHA-256; to install, double-click the file downloaded into updates
st.g.upd.latest=Manifest: v{ver}
st.g.upd.never=Not checked yet
st.g.upd.feed=Manifest URL
st.g.upd.feed.sub=Local path / file:// / http(s); empty = not configured, Check for updates will tell you to fill it
st.g.upd.save=Save
st.g.upd.check=Check for updates
st.g.upd.checking=Checking…
st.g.upd.result=Result
st.g.upd.result.none=Not checked yet · fill in the manifest URL, then click “Check for updates”
st.g.upd.result.path=Saved to {path} ({bytes} bytes · SHA-256 {sha}…)
# ---- settings · general · cloud sync (v0.88) ----
st.g.sync=Cloud sync
st.g.sync.title=Encrypt the whole data set and keep it in one folder
st.g.sync.sub=The passphrase derives a key on this device; on another machine use the same folder and passphrase to pull it back
st.g.sync.resolved=Resolved folder: {dir}
st.g.sync.dir=Sync folder
st.g.sync.dir.sub=Any local or already-synced folder (OneDrive, Dropbox…); empty = sync under the data folder
st.g.sync.dir.ph=e.g. D:\OneDrive\HelmSync (empty restores the default)
st.g.sync.remote=Cloud snapshot
st.g.sync.remote.info=Uploaded by {device} at {when} · {bytes} bytes · v{ver}
st.g.sync.remote.none=No encrypted snapshot in this folder yet
st.g.sync.counts=In the snapshot: {notes} notes · {todos} to-dos · {events} events · {memory} memories · {folders} folders · {tags} tags · {apps} apps
st.g.sync.pass=Sync passphrase
st.g.sync.pass.sub=Only used to derive the key; never uploaded, never stored on this device; at least 4 characters
st.g.sync.pass.ph=Enter passphrase (not saved)
st.g.sync.push=Upload
st.g.sync.pushing=Uploading…
st.g.sync.pull=Pull
st.g.sync.pulling=Pulling…
st.g.sync.last=Last sync
st.g.sync.last.push=Uploaded {bytes} bytes at {when}
st.g.sync.last.pull=Pulled at {when} the snapshot uploaded by {device} at {when2}
st.g.sync.last.none=Not synced yet
st.g.sync.safety=A safety snapshot was saved before pulling: {name}
# ---- settings · general · phone board ----
st.g.mobile=Phone board
st.g.mobile.title=On the same Wi-Fi, scan with your phone to see today
st.g.mobile.sub=A read-only snapshot: today's todos, the next 3 days of events, recent notes and today's focus. Writing happens on the PC
st.g.mobile.on=On · scan the code below with your phone
st.g.mobile.off=Off · turn it on before your phone can connect
st.g.mobile.addr=Scan address
st.g.mobile.port=Port
st.g.mobile.token=Passcode (rotating it kills old QR codes at once)
st.g.mobile.noqr=The QR code appears here once the phone board is on
st.g.mobile.qr=Scan with your phone camera, or open this address in a browser
st.g.mobile.copy=Copy address
st.g.mobile.rotate=New passcode
st.g.mobile.local=Only reachable on this PC (no LAN address found): {url}
st.g.mobile.hint=The PC and phone must be on the same network; it is unreachable while the PC sleeps or Helm is closed. The page refreshes itself every 20 seconds.
st.g.mobile.dir=? Windows Firewall may ask for access the first time
st.g.mobile.badport=Port must be a whole number from 1024 to 65535 (below 1024 needs admin rights)
st.t.mobOn=Phone board is on · scan the QR code below
st.t.mobOff=Phone board is off · the port has been released
st.t.mobRot=New passcode · old QR codes no longer work
st.t.mobCopy=Scan address copied
st.t.mobCopyFail=Copy failed: {err}
# ---- settings · general · cloud sync toasts ----
st.t.syncDirSet=Sync folder saved
st.t.syncDirDefault=Back to the default sync folder (sync under the data folder)
st.t.syncPushed=Uploaded and encrypted · {n} bytes
st.t.syncPushFail=Upload failed: {err}
st.t.syncPulled=Restored from the cloud · {n} notes (the previous data was kept as a safety snapshot)
st.t.syncPullFail=Pull failed: {err}
# ---- settings · general · toasts ----
st.t.fsFail=Could not toggle fullscreen: {err}
st.t.autoOn=Launch at sign-in is on · Helm opens automatically after sign-in (the tray item is checked too)
st.t.autoOff=Launch at sign-in is off
st.t.setFail=Save failed: {err}
st.t.hkOn=Global summon is on · Ctrl+Shift+Space
st.t.hkOff=Global summon is off · you can still bring up Helm from the tray or by left-clicking its icon
st.t.updSaved=Manifest URL saved
st.t.updCleared=Manifest URL cleared
st.t.saveFail=Save failed: {err}
st.t.updCheckFail=Update check failed: {err}
st.t.updNew=A new version is available
st.t.updLatest=You are up to date
st.t.quietBad=Use HH:MM, e.g. 22:00 / 08:00
st.t.quietOff=Quiet hours are off · Helm may speak up at any time
st.t.quietSet=Quiet hours set to {from}–{to}{now}
st.t.quietNow= · currently in quiet hours
st.t.notifyFail=Could not read notification settings: {err}
`;
;


export const ZH: Record<string, string> = parse(ZH_SRC);
export const EN: Record<string, string> = parse(EN_SRC);
export const DICTS: Record<Locale, Record<string, string>> = { "zh-CN": ZH, "en-US": EN };

/** 取词条并插值。取不到时回键名本身。 */
export function t(key: string, vars?: Record<string, string | number>, locale: Locale = i18n.locale): string {
  const dict = DICTS[locale] ?? ZH;
  const tpl = dict[key] ?? ZH[key];
  if (tpl === undefined) return key;
  return fill(tpl, vars);
}
/** 仅返回某语言的模板（不经当前 locale）；自测用。 */
export function rawFor(locale: Locale, key: string): string | undefined { return DICTS[locale][key]; }

/** 「多久以前」：与 ipc.ts 的 ago 同口径，但随语言切换。 */
export function agoText(ts: number, now: number = Date.now(), locale: Locale = i18n.locale): string {
  const d = now - ts;
  if (d < 60_000) return t("cp.ago.now", undefined, locale);
  if (d < 3600_000) return t("cp.ago.min", { n: Math.floor(d / 60_000) }, locale);
  if (d < 86400_000) return t("cp.ago.hour", { n: Math.floor(d / 3600_000) }, locale);
  if (d < 172800_000) return t("cp.ago.yesterday", undefined, locale);
  const dt = new Date(ts);
  return String(dt.getMonth() + 1) + "-" + String(dt.getDate()).padStart(2, "0");
}

export interface I18nReport { total: number; missingInEn: string[]; extraInEn: string[]; badPlaceholders: string[]; leakZh: string[]; }
/** 结构自检：en 要有 zh 的每个键、占位符两边一致、en 不含汉字（供自测与验收调用）。 */
export function auditI18n(): I18nReport {
  const zk = Object.keys(ZH), ek = Object.keys(EN);
  const ph = (s: string) => (s.match(/\{\w+\}/g) || []).sort().join(",");
  return {
    total: zk.length,
    missingInEn: zk.filter((k) => !(k in EN)),
    extraInEn: ek.filter((k) => !(k in ZH)),
    badPlaceholders: zk.filter((k) => ph(ZH[k]) !== ph(EN[k] ?? "")),
    leakZh: ek.filter((k) => /[\u4e00-\u9fff]/.test(EN[k])),
  };
}

// ---- 自测（v0.87）——node helm/app/src/lib/i18n.ts ----
declare const process: { argv: string[]; exit?: (code: number) => never } | undefined;
if (typeof process !== "undefined" && process.argv[1] && /i18n\.(ts|js|mjs)$/.test(process.argv[1].replace(/\\/g, "/"))) {
  let ok = 0;
  const eq = (a: unknown, b: unknown, name: string) => {
    if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error("FAIL " + name + " → got " + JSON.stringify(a) + " want " + JSON.stringify(b));
    ok++;
  };
  eq(DEFAULT_LOCALE, "zh-CN", "默认中文");
  eq(normalizeLocale(undefined), "zh-CN", "未设置回中文");
  eq(normalizeLocale(null), "zh-CN", "null 回中文");
  eq(normalizeLocale("fr-FR"), "zh-CN", "不认识的语言回中文");
  eq(normalizeLocale("en-US"), "en-US", "en-US");
  eq(normalizeLocale("en"), "en-US", "en 归一化");
  eq(normalizeLocale("zh"), "zh-CN", "zh 归一化");
  eq(normalizeLocale(123), "zh-CN", "非字符串回中文");
  eq(currentLocale(), "zh-CN", "初始是中文");
  eq(isEn(), false, "初始不是英文");
  eq(setLocale("en-US"), "en-US", "切到英文");
  eq(currentLocale(), "en-US", "当前英文");
  eq(isEn(), true, "isEn 真");
  eq(t("nav.home"), "Home", "英文取词");
  eq(setLocale("zh-CN"), "zh-CN", "切回中文");
  eq(t("nav.home"), "总览", "中文取词");
  eq(setLocale("bogus"), "zh-CN", "setLocale 归一化");
  eq(LOCALES.map((l) => l.code), ["zh-CN", "en-US"], "设置页两种语言");
  const rep = auditI18n();
  eq(rep.missingInEn, [], "en 不缺键");
  eq(rep.extraInEn, [], "en 不多键");
  eq(rep.badPlaceholders, [], "占位符两边一致");
  eq(rep.leakZh, [], "en 不含汉字");
  eq(Object.keys(ZH).filter((k) => !ZH[k].trim()), [], "zh 无空串");
  eq(Object.keys(EN).filter((k) => !EN[k].trim()), [], "en 无空串");
  eq(rep.total > 260, true, "词条覆盖足够多（" + rep.total + "）");
  eq(fill("a {x} b {y}", { x: 1, y: "z" }), "a 1 b z", "fill 两个变量");
  eq(fill("no vars"), "no vars", "fill 无变量");
  eq(fill("{x}", {}), "{x}", "缺参原样保留");
  eq(t("st.g.budget.val", { n: 3 }), "3 次/天", "中文插值");
  eq(t("st.g.budget.val", { n: 3 }, "en-US"), "3 / day", "英文插值");
  eq(t("st.g.upd.latest", { ver: "0.88.0" }, "en-US"), "Manifest: v0.88.0", "版本插值");
  eq(t("st.g.tray.text", { tooltip: "Helm", n: 5 }, "en-US"), "Icon present · tooltip: Helm · 5 menu items", "托盘插值");
  eq(t("st.g.autostart.sub"), "登录后自动打开 Helm（写注册表 HKCU\\Run，托盘菜单也能勾）", "注册表路径反斜杠保留");
  eq(t("no.such.key"), "no.such.key", "中文缺键回键名");
  eq(t("no.such.key", undefined, "en-US"), "no.such.key", "英文缺键回键名");
  eq(rawFor("en-US", "nav.home"), "Home", "rawFor 英文");
  eq(rawFor("zh-CN", "nav.home"), "总览", "rawFor 中文");
  eq(rawFor("en-US", "no.such.key"), undefined, "rawFor 缺键 undefined");
  const now = 1_800_000_000_000;
  eq(agoText(now - 10_000, now, "zh-CN"), "刚刚", "ago 中文刚刚");
  eq(agoText(now - 10_000, now, "en-US"), "just now", "ago 英文刚刚");
  eq(agoText(now - 5 * 60_000, now, "zh-CN"), "5 分钟前", "ago 中文分钟");
  eq(agoText(now - 5 * 60_000, now, "en-US"), "5 min ago", "ago 英文分钟");
  eq(agoText(now - 3 * 3600_000, now, "zh-CN"), "3 小时前", "ago 中文小时");
  eq(agoText(now - 3 * 3600_000, now, "en-US"), "3 h ago", "ago 英文小时");
  eq(agoText(now - 30 * 3600_000, now, "zh-CN"), "昨天", "ago 中文昨天");
  eq(agoText(now - 30 * 3600_000, now, "en-US"), "yesterday", "ago 英文昨天");
  eq(agoText(new Date(2020, 2, 5, 8, 0).getTime(), new Date(2021, 0, 1).getTime(), "en-US"), "3-05", "ago 更早回日期");
  eq(setLocale("zh-CN"), "zh-CN", "自测收尾复位中文");
  console.log("i18n: 全部自测通过（" + ok + " 项断言 · " + rep.total + " 条词条）");
}
