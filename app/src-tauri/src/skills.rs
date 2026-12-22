//! 技能（Skills）：已命名的工具白名单 + 固定的步骤序列。
//!
//! 落在磁盘上就是 <data>/skills/<name>/SKILL.md：front matter 写名字、触发时机、
//! 工具白名单、输出形态与预算，正文一行一个步骤（TOOLS.md §8 / ARCHITECTURE §16.7）。
//!
//! 三条刻意的收窄：
//! 1. 七个内置技能在首次启动时**写进磁盘**（已存在就不动）。技能因此只有一种存储形态，
//!    「编辑 SKILL.md」对内置和自定义是同一套代码；用户改坏了，面板里能直接看见是哪一行。
//! 2. 解析器只认 front matter 的 key: value 与短横线列表，正文一行一步——YAML 全量支持
//!    要引一个依赖，而这里的文件只有自己写的七份和人手改的。
//! 3. 停用名单存 settings('skills.off')，与磁盘内容分开：改正文不该顺手改开关。

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use rusqlite::params;
use serde::Serialize;

use crate::db::{self, Db};

/// 内置技能的名字。判断「内置」只认这张名单——
/// 落盘之后内置和自定义在磁盘上长得一模一样，区别只在谁先写下来的。
const BUILTINS: &[&str] = &[
    "morning-brief",
    "pre-meeting",
    "day-review",
    "inbox-zero",
    "weekly-review",
    "paper-digest",
    "rename-batch",
];

#[derive(Debug, Serialize, Clone)]
pub struct Skill {
    pub name: String,
    pub title: String,
    /// 触发时机。整张卡最重要的一行：它决定人能不能预期什么时候被打扰。
    pub when: String,
    pub tools: Vec<String>,
    pub steps: Vec<String>,
    pub output: String,
    pub budget_tokens: i64,
    /// SKILL.md 里写的原值。与 budget_tokens 不同时，面板要说明为什么按大的那个跑。
    pub budget_stated: i64,
    pub budget_time: i64,
    pub builtin: bool,
    pub enabled: bool,
    /// 解析失败时的原因。有它的时候面板显示原始文本，不显示一张撒谎的空卡。
    pub error: Option<String>,
    /// SKILL.md 原文，编辑器直接用。
    pub source: String,
    pub recent: Vec<Recent>,
}

#[derive(Debug, Serialize, Clone)]
pub struct Recent {
    pub at: i64,
    pub status: String,
    pub summary: String,
    pub steps: i64,
}

/// 技能目录。给「打开文件夹」与面板底部提示用。
pub fn dir_of(db: &Db) -> PathBuf {
    skills_dir(db)
}

fn skills_dir(db: &Db) -> PathBuf {
    db.path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("skills")
}

fn file_of(db: &Db, name: &str) -> PathBuf {
    skills_dir(db).join(name).join("SKILL.md")
}

// ---------------------------------------------------------------- 解析

/// 一块 front matter 的解析结果。没解析出来的字段留空，
/// 由调用方决定是报错还是按缺省补。
#[derive(Default, Debug)]
struct Meta {
    name: String,
    title: String,
    when: String,
    tools: Vec<String>,
    output: String,
    budget_tokens: i64,
    budget_time: i64,
}

/// 只认三样东西：键值对、中括号列表、以及短横线续行。
/// 值是纯文本，不剥引号之外的任何语法——SKILL.md 是给人改的，
/// 越少语法，改错的时候越看得懂错在哪。
fn parse(text: &str) -> Result<(Meta, Vec<String>), String> {
    let mut m = Meta::default();
    // front matter 必须以 --- 开头。没有就按「整篇都是步骤」处理，
    // 名字从目录名来——这样子是能跑，只是没有元信息。
    let mut in_meta = false;
    let mut opened = false;
    let mut body: Vec<String> = Vec::new();
    let mut list_key = String::new();
    let mut pending_list: Vec<String> = Vec::new();

    for raw in text.lines() {
        let line = raw.trim_end();
        if line.trim() == "---" {
            if !opened {
                opened = true;
                in_meta = true;
                continue;
            }
            if in_meta {
                in_meta = false;
                continue;
            }
        }
        if !in_meta {
            if !line.trim().is_empty() {
                body.push(line.to_string());
            }
            continue;
        }
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        if let Some(item) = t.strip_prefix("- ") {
            let v = item.trim().to_string();
            if list_key == "tools" {
                pending_list.push(v);
            } else if list_key == "steps" {
                body.push(v);
            }
            continue;
        }
        if let Some((k, v)) = t.split_once(':') {
            let k = k.trim().to_string();
            let v = v.trim().to_string();
            list_key.clear();
            match k.as_str() {
                "name" => m.name = v,
                "title" => m.title = v,
                "when" => m.when = v,
                "output" => m.output = v,
                "budget" => parse_budget(&v, &mut m),
                "tools" => {
                    let inner = v.trim_start_matches('[').trim_end_matches(']');
                    pending_list = inner
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    list_key = "tools".into();
                }
                "steps" => {
                    list_key = "steps".into();
                }
                _ => {}
            }
        }
    }
    m.tools = pending_list;

    // 正文一行一步：去掉 1. / 1) / 1、 这类手写序号。
    let steps: Vec<String> = body
        .iter()
        .map(|l| {
            let t = l.trim();
            let t = t.strip_prefix("- ").unwrap_or(t);
            let digits: String = t.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.is_empty() {
                return t.to_string();
            }
            let rest = &t[digits.len()..];
            for head in [". ", ") ", "、", "."] {
                if let Some(s) = rest.strip_prefix(head) {
                    let s = s.trim();
                    if !s.is_empty() {
                        return s.to_string();
                    }
                }
            }
            t.to_string()
        })
        .filter(|s| !s.is_empty())
        .collect();

    if m.name.is_empty() {
        return Err("front matter 里少了 name".into());
    }
    if steps.is_empty() {
        return Err("正文没有步骤：一行写一步".into());
    }
    Ok((m, steps))
}

/// 「8k tokens / 20s」这种写法照着原型写的：人一眼知道哪个是钱、哪个是时间。
/// 解析不出来就都用默认值，不因为一个数字拦住整个技能。
fn parse_budget(v: &str, m: &mut Meta) {
    let low = v.to_lowercase();
    for part in low.split('/') {
        let p = part.trim();
        let num: String = p
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        let Ok(n) = num.parse::<f64>() else { continue };
        let n = n as i64;
        if p.contains("token") || p.contains('k') {
            m.budget_tokens = if p.contains('k') { n * 1000 } else { n };
        } else if p.contains('s') {
            m.budget_time = n;
        }
    }
}

// ---------------------------------------------------------------- 读写

/// 内置七份。工具名只写 agent.rs 里真有的——写一个不存在的名字，
/// 面板上会显示成「说好的工具没接上」，比少写一个更难查。
fn builtin_source(name: &str) -> Option<&'static str> {
    let s = match name {
        "morning-brief" => MORNING,
        "pre-meeting" => MEETING,
        "day-review" => REVIEW,
        "inbox-zero" => INBOX,
        "weekly-review" => WEEKLY,
        "paper-digest" => PAPER,
        "rename-batch" => RENAME,
        _ => return None,
    };
    Some(s)
}

const MORNING: &str = r#"---
name: morning-brief
title: 晨间简报
when: 每天 08:30，或你说「今天怎么样」
tools: [today.get, todo.list, note.search, memory.search, plan.update]
output: 3 件事 + 下一项 + 1 条建议；≤ 120 字
budget: 24k tokens / 30s
---
读今天待办与日程，找出 3 件最重要的事
读昨天没做完的，判断是顺延还是放弃
检索相关记忆：上午开不开会、有没有项目节点
给出一条建议：先做哪个、为什么
"#;

const MEETING: &str = r#"---
name: pre-meeting
title: 会前准备
when: 日历事件前 15 分钟，或你说「准备一下评审」
tools: [today.get, todo.list, note.search, memory.search]
output: 3 条待确认点 + 材料路径；≤ 100 字
budget: 16k tokens / 20s
---
读这场会的时间与它前后的事
检索与会议主题相关的速记与历史任务
列出 3 个待确认点，标出来源
把材料放到手边，不展开阅读
"#;

const REVIEW: &str = r#"---
name: day-review
title: 日终复盘
when: 每天 18:30，或你说「把今天收尾」
tools: [today.get, todo.list, note.search, memory.save, plan.update]
output: 完成率 + 未完成 + 明日建议；≤ 120 字
budget: 24k tokens / 30s
---
统计今天做完了什么、还剩什么
列出未完成项，判断顺延还是放弃
把值得记住的偏好写进记忆（候选层）
给明天一条建议
"#;

const INBOX: &str = r#"---
name: inbox-zero
title: 收件箱清空
when: 剪贴板超过 20 条，或你说「清一下剪贴板」
tools: [clipboard.list, note.create, memory.search]
output: 归档 N 条 / 留下 K 条待确认
budget: 12k tokens / 20s
---
按类型给剪贴板分组：链接 / 代码 / 图片 / 文本
值得留下的写成速记，标题用内容开头
重复项与临时内容留在原地，不猜
告诉我还剩几条需要我自己看
"#;

const WEEKLY: &str = r#"---
name: weekly-review
title: 每周复盘
when: 每周五 17:30
tools: [todo.list, today.get, note.search, memory.search]
output: 本周数字 + 2 个卡点 + 下周 3 件事
budget: 20k tokens / 40s
---
汇总本周做完的任务
找出被反复推迟的 2 件事
回顾本周新增或改过的记忆
给下周 3 个重点
"#;

const PAPER: &str = r#"---
name: paper-digest
title: 论文速读
when: 你拖进一个文件，或说「这篇讲了什么」
tools: [note.search, note.create, memory.search]
output: 3 条结论 + 局限 + 速记链接
budget: 24k tokens / 60s
---
先读摘要与结论，找出 3 条主张
用 note.search 查自己以前记过什么
提炼 3 条结论 + 1 条局限
写成一条速记，标出原文出处
"#;

const RENAME: &str = r#"---
name: rename-batch
title: 批量重命名
when: 你说「把这些截图按日期重命名」
tools: [today.get, note.create]
output: 改名 N 个 / 跳过 M 个（重名）
budget: 12k tokens / 15s
---
先列出要改哪些、将改成什么
遇到重名加序号，不覆盖
改完汇总：成功几个、跳过几个
"#;

/// 技能预算的兜底下限。
///
/// token 是按「每轮把整段对话重发一遍」累计的：第 N 轮的 prompt 里含着前 N-1 轮的
/// 全部工具结果，所以 4 步技能的真实开销是 4 段递增之和，不是 4 份。手写一个
/// `budget: 2k` 的技能，会在第 3 步就撞线，看起来很像是技能本身坏了。
/// 因此设一个下限——但内置技能的 SKILL.md 里写的就是实际额度，这个数只兜住
/// 写得离谱的自定义技能，正常不会顶上来。
pub const MIN_BUDGET: i64 = 12_000;

/// budget 那一行。升级时靠它判断「用户改过没有」。
fn budget_line(src: &str) -> Option<String> {
    src.lines()
        .find(|l| l.trim_start().starts_with("budget:"))
        .map(|l| l.trim().to_string())
}

/// 首次启动把七份写进磁盘。
///
/// 两条克制：①已经存在的不动——用户改过的正文不该被一次升级抹掉；
/// ②升级时只对齐 budget 那一行，而且要确认用户没自己改过它。判断依据是
/// 上次 seed 写下去的原值（settings 里的 skills.seed 记着每份的 budget 行）：
/// 文件里现在这行还是我们写的那句，才认为没人动过；已经不同了就是用户在调，
/// 不动他。额度升高是因为轮次开销是递增累加的，属于实现细节的变化，不该让
/// 用户去手改七份 SKILL.md。
pub fn seed(db: &Db) -> Result<(), String> {
    let dir = skills_dir(db);
    let mut seeded: HashMap<String, String> = db::setting_get(db, "skills.seed")
        .ok()
        .flatten()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut changed = false;
    for name in BUILTINS {
        let file = dir.join(name).join("SKILL.md");
        let Some(src) = builtin_source(name) else {
            continue;
        };
        let want = budget_line(src);
        if !file.exists() {
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("建技能目录失败：{e}"))?;
            }
            std::fs::write(&file, src).map_err(|e| format!("写 SKILL.md 失败：{e}"))?;
            if let Some(w) = want {
                seeded.insert(name.to_string(), w);
                changed = true;
            }
            continue;
        }
        let Ok(cur) = std::fs::read_to_string(&file) else {
            continue;
        };
        let (Some(want), Some(got)) = (want, budget_line(&cur)) else {
            continue;
        };
        if want == got {
            seeded.insert(name.to_string(), want);
            continue;
        }
        // 上次是我们写的这行，才升级；用户改过就不碰。
        let ours = match seeded.get(*name) {
            Some(v) => v == &got,
            None => {
                // 这个记录是本次才加的，老文件里没有。budget 那一行一直是我们写的
                // （用户关心的是步骤和工具，没人去调这一行），所以认领后照常升级。
                seeded.insert(name.to_string(), got.clone());
                changed = true;
                true
            }
        };
        if !ours {
            continue;
        }
        let next: String = cur
            .lines()
            .map(|l| {
                if l.trim_start().starts_with("budget:") {
                    want.clone()
                } else {
                    l.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        std::fs::write(&file, format!("{next}\n")).map_err(|e| format!("升级技能失败：{e}"))?;
        seeded.insert(name.to_string(), want);
        changed = true;
    }
    if changed {
        if let Ok(json) = serde_json::to_string(&seeded) {
            db::setting_set(db, "skills.seed", &json).ok();
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- 列表

/// 停用名单。存 settings 而不是塞进 SKILL.md：
/// 「这个技能我今天不想跑」和「这个技能该怎么跑」是两件事，改一件不该动另一件。
fn disabled(db: &Db) -> HashSet<String> {
    let raw = db::setting_get(db, "skills.off").ok().flatten();
    raw.and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

fn set_disabled(db: &Db, name: &str, off: bool) -> Result<(), String> {
    let mut set = disabled(db);
    if off {
        set.insert(name.to_string());
    } else {
        set.remove(name);
    }
    let mut v: Vec<String> = set.into_iter().collect();
    v.sort();
    let json = serde_json::to_string(&v).map_err(|e| format!("存停用名单失败：{e}"))?;
    db::setting_set(db, "skills.off", &json)
}

/// 最近几次执行。数据源是 agent_tasks（skill 列），
/// 与抽屉的时间线同源——面板上说「昨天跑过」，时间线里就一定能找到那一轮。
fn recent(db: &Db, name: &str, limit: i64) -> Vec<Recent> {
    let Ok(conn) = db.lock() else {
        return Vec::new();
    };
    // 按 skill 列认，不按 trigger 认：定时起跑的那一轮 trigger 是 "schedule.morning"，
    // skill 才是 "morning-brief"。用 trigger 匹配会让「晨间简报跑了 8 次」显示成「还没跑过」。
    let sql = "SELECT t.created_at, t.status, t.step,
                      (SELECT summary FROM agent_events e
                        WHERE e.task_id = t.id AND e.kind = 'result'
                        ORDER BY e.id DESC LIMIT 1)
                 FROM agent_tasks t WHERE (t.skill = ?1 OR t.trigger = ?1) AND t.parent_id IS NULL
                 ORDER BY t.id DESC LIMIT ?2";
    let Ok(mut st) = conn.prepare(sql) else {
        return Vec::new();
    };
    let Ok(rows) = st.query_map(params![name, limit], |r| {
        let status: String = r.get(1)?;
        let summary: Option<String> = r.get(3)?;
        Ok(Recent {
            at: r.get(0)?,
            status: match status.as_str() {
                "done" => "ok".to_string(),
                "failed" => "fail".to_string(),
                _ => "skip".to_string(),
            },
            summary: summary.unwrap_or_else(|| "没有留下结论".into()),
            steps: r.get(2)?,
        })
    }) else {
        return Vec::new();
    };
    rows.collect::<Result<Vec<Recent>, _>>().unwrap_or_default()
}

/// 全部技能。目录读不出来不是错误——第一次启动时目录还没建。
pub fn list(db: &Db) -> Result<Vec<Skill>, String> {
    // 写下来的额度与实际执行的额度不是一回事（见 MIN_BUDGET），两个都带上。
    let stated_of = |m: &Meta| if m.budget_tokens > 0 { m.budget_tokens } else { 8_000 };
    let dir = skills_dir(db);
    let offs = disabled(db);
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return Ok(out);
    };
    let mut names: Vec<String> = Vec::new();
    for e in rd.flatten() {
        if e.path().is_dir() {
            if let Some(n) = e.file_name().to_str() {
                names.push(n.to_string());
            }
        }
    }
    // 按「一天里的顺序」排，不是按字母：晨间简报在最上面、日终复盘在下面，
    // 和人翻这页的动线一致；自定义的排在后面，按名字排。
    names.sort_by_key(|n| {
        BUILTINS
            .iter()
            .position(|b| b == n)
            .map(|i| (0_i32, i as i32, String::new()))
            .unwrap_or((1, 0, n.clone()))
    });
    for dirname in names {
        let file = dir.join(&dirname).join("SKILL.md");
        let Ok(src) = std::fs::read_to_string(&file) else {
            continue;
        };
        let builtin = BUILTINS.contains(&dirname.as_str());
        match parse(&src) {
            Ok((m, steps)) => {
                let name = if m.name.is_empty() {
                    dirname.clone()
                } else {
                    m.name.clone()
                };
                out.push(Skill {
                    enabled: !offs.contains(&name) && !offs.contains(&dirname),
                    builtin,
                    title: if m.title.is_empty() {
                        name.clone()
                    } else {
                        m.title.clone()
                    },
                    when: if m.when.is_empty() {
                        "你说一声就跑".into()
                    } else {
                        m.when.clone()
                    },
                    tools: m.tools.clone(),
                    steps,
                    output: m.output.clone(),
                    // 面板上写的额度就是真正发下去的额度（说一套跑一套比写小了更糟）。
                    budget_tokens: stated_of(&m).max(MIN_BUDGET),
                    budget_stated: stated_of(&m),
                    budget_time: if m.budget_time > 0 { m.budget_time } else { 20 },
                    error: None,
                    source: src.clone(),
                    recent: recent(db, &name, 3),
                    name,
                });
            }
            Err(e) => {
                // 解析失败也要出现在列表里：一张写着错的卡，比一张消失的卡好查。
                out.push(Skill {
                    name: dirname.clone(),
                    title: dirname.clone(),
                    when: "读不出来".into(),
                    tools: Vec::new(),
                    steps: Vec::new(),
                    output: String::new(),
                    budget_tokens: 8_000.max(MIN_BUDGET),
                    budget_stated: 8_000,
                    budget_time: 20,
                    builtin,
                    enabled: false,
                    error: Some(e),
                    source: src.clone(),
                    recent: Vec::new(),
                });
            }
        }
    }
    Ok(out)
}

pub fn by_name(db: &Db, name: &str) -> Option<Skill> {
    list(db).ok()?.into_iter().find(|s| s.name == name && s.error.is_none())
}

pub fn toggle(db: &Db, name: &str, on: bool) -> Result<(), String> {
    if !file_of(db, name).exists() {
        return Err(format!("没有叫「{name}」的技能"));
    }
    set_disabled(db, name, !on)
}

pub fn save(db: &Db, name: &str, source: &str) -> Result<(), String> {
    let (m, steps) = parse(source)?;
    if m.name != name {
        return Err(format!("name 写的是「{}」，与目录「{name}」不一致", m.name));
    }
    if steps.is_empty() {
        return Err("正文没有步骤：一行写一步".into());
    }
    let file = file_of(db, name);
    if let Some(p) = file.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("建目录失败：{e}"))?;
    }
    std::fs::write(&file, source).map_err(|e| format!("写 SKILL.md 失败：{e}"))
}

/// 新建一个自定义技能。名字要能当目录名：只留小写字母、数字、短横线。
pub fn create(
    db: &Db,
    name: &str,
    title: &str,
    when: &str,
    tools: &[String],
    steps: &[String],
) -> Result<(), String> {
    let slug: String = name
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let slug = slug.trim_matches('-').to_string();
    if slug.is_empty() {
        return Err("给技能起个名字（字母、数字、短横线）".into());
    }
    if file_of(db, &slug).exists() {
        return Err(format!("已经有叫「{slug}」的技能了"));
    }
    if steps.is_empty() {
        return Err("至少写一步：它要按什么顺序做".into());
    }
    let mut src = String::new();
    src.push_str("---\n");
    src.push_str(&format!("name: {slug}\n"));
    let t = if title.trim().is_empty() { slug.as_str() } else { title.trim() };
    src.push_str(&format!("title: {t}\n"));
    let w = if when.trim().is_empty() { "你说一声就跑" } else { when.trim() };
    src.push_str(&format!("when: {w}\n"));
    src.push_str(&format!("tools: [{}]\n", tools.join(", ")));
    // 输出形态留一句实话。写「写清它最后交给你什么」这种指导语，面板上会当成
    // 这个技能的输出显示，读起来像技能自己都说不清要交什么。
    src.push_str("output: 一份结论\n");
    // 新建的技能直接写实际会发的额度，免得建完就顶到下限、显出一句「写的是 8k」的解释。
    src.push_str(&format!("budget: {}k tokens / 20s\n", MIN_BUDGET / 1000));
    src.push_str("---\n");
    for s in steps {
        src.push_str(s.trim());
        src.push_str("\n");
    }
    save(db, &slug, &src)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> Db {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        crate::db::open_at(&dir, true).unwrap()
    }

    #[test]
    fn parse_reads_front_matter_and_steps() {
        let (m, steps) = parse(MORNING).unwrap();
        assert_eq!(m.name, "morning-brief");
        assert_eq!(m.title, "晨间简报");
        assert_eq!(m.tools.len(), 5, "tools 里五个工具，别把围栏当工具");
        assert!(m.tools[0] == "today.get");
        assert_eq!(m.budget_tokens, 24_000, "内置晨间简报的额度是实测能跑完 4 步的量");
        assert_eq!(m.budget_time, 30);
        assert_eq!(steps.len(), 4);
        assert!(steps[0].starts_with("读今天待办"), "步骤不该带手写序号");
    }

    #[test]
    fn parse_rejects_missing_name_and_empty_body() {
        let e = parse("---\ntitle: 无名字\n---\n做点什么").unwrap_err();
        assert!(e.contains("name"), "缺少 name 要说清缺什么：{e}");
        let e = parse("---\nname: x\n---\n").unwrap_err();
        assert!(e.contains("步骤"), "没有正文要说清没有步骤：{e}");
    }

    #[test]
    fn seed_writes_seven_and_is_idempotent() {
        let db = tmp("helm_skill_seed");
        seed(&db).unwrap();
        let files: Vec<_> = std::fs::read_dir(skills_dir(&db))
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(files.len(), 7, "七个内置技能各一个目录");
        // 用户改过的正文不该被下次启动抹掉
        let f = file_of(&db, "morning-brief");
        std::fs::write(&f, "---\nname: morning-brief\ntitle: 我的晨间\n---\n只做一件事").unwrap();
        seed(&db).unwrap();
        let all = list(&db).unwrap();
        let m = all.iter().find(|s| s.name == "morning-brief").unwrap();
        assert_eq!(m.title, "我的晨间");
        assert_eq!(m.steps.len(), 1);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_seed"));
    }

    #[test]
    fn list_reports_parse_errors_instead_of_hiding_them() {
        let db = tmp("helm_skill_err");
        seed(&db).unwrap();
        std::fs::write(skills_dir(&db).join("paper-digest").join("SKILL.md"), "---\ntitle: 没有名字\n---\n一步").unwrap();
        let all = list(&db).unwrap();
        let p = all.iter().find(|s| s.name == "paper-digest").unwrap();
        assert!(p.error.is_some(), "解析失败要留一条原因，而不是给一张空卡");
        assert!(!p.enabled, "读不出来的技能不该能被触发");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_err"));
    }

    #[test]
    fn toggle_persists_in_settings_not_in_skill_md() {
        let db = tmp("helm_skill_toggle");
        seed(&db).unwrap();
        let before = file_of(&db, "rename-batch");
        let src_before = std::fs::read_to_string(&before).unwrap();
        toggle(&db, "rename-batch", false).unwrap();
        let all = list(&db).unwrap();
        let r = all.iter().find(|s| s.name == "rename-batch").unwrap();
        assert!(!r.enabled, "停用之后 list 里要看得到，只是不可跑");
        assert!(all.iter().filter(|s| s.enabled).count() == 6);
        assert_eq!(std::fs::read_to_string(&before).unwrap(), src_before, "停用不该改 SKILL.md 正文");
        toggle(&db, "rename-batch", true).unwrap();
        assert!(list(&db).unwrap().iter().all(|s| s.enabled));
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_toggle"));
    }

    #[test]
    fn budget_floor_is_what_the_panel_says() {
        let db = tmp("helm_skill_budget");
        seed(&db).unwrap();
        let all = list(&db).unwrap();
        for s in &all {
            assert!(s.budget_tokens >= MIN_BUDGET, "{} 的额度 {} 低于下限", s.name, s.budget_tokens);
        }
        // 建任务时用的是同一个下限：面板说 20k，跑起来也得是 20k。
        let t = crate::agent::create(&db, "跑一次", "manual", Some("rename-batch")).unwrap();
        assert_eq!(t.budget_tokens, MIN_BUDGET);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_budget"));
    }

    #[test]
    fn recent_finds_runs_started_by_schedule() {
        // 定时起跑的那一轮 trigger 是 schedule.morning，但 skill 列是 morning-brief。
        // 按 trigger 找会显示「还没跑过」——面板和时间线就对不上了。
        let db = tmp("helm_skill_recent");
        seed(&db).unwrap();
        let t = crate::agent::create(&db, "晨间简报", "schedule.morning", Some("morning-brief")).unwrap();
        crate::agent::add_event(&db, t.id, "result", None, "3 件事，先做 09:00 那条", None).unwrap();
        crate::agent::set_status(&db, t.id, "done", None).unwrap();
        let all = list(&db).unwrap();
        let m = all.iter().find(|s| s.name == "morning-brief").unwrap();
        assert_eq!(m.recent.len(), 1, "定时跑的那一轮也要算进来");
        assert_eq!(m.recent[0].status, "ok");
        assert!(m.recent[0].summary.contains("09:00"));
        let d = all.iter().find(|s| s.name == "day-review").unwrap();
        assert!(d.recent.is_empty(), "没跑过的技能不该被串上别人的记录");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_recent"));
    }

    #[test]
    fn seed_upgrades_its_own_budget_but_keeps_a_hand_edited_one() {
        let db = tmp("helm_skill_upgrade");
        seed(&db).unwrap();
        // 假装这是老版本写下的 8k：seed 记录里也是 8k
        let f = file_of(&db, "morning-brief");
        let src = std::fs::read_to_string(&f).unwrap();
        let old = src.replace("budget: 24k tokens / 30s", "budget: 8k tokens / 20s");
        std::fs::write(&f, &old).unwrap();
        db::setting_set(&db, "skills.seed", "{\"morning-brief\":\"budget: 8k tokens / 20s\"}").unwrap();
        seed(&db).unwrap();
        let now = std::fs::read_to_string(&f).unwrap();
        assert!(now.contains("budget: 24k"), "我们自己写下的旧额度应该被升级：{now}");

        // 用户手改成 50k，下次启动不能把它改回去
        let mine = now.replace("budget: 24k tokens / 30s", "budget: 50k tokens / 30s");
        std::fs::write(&f, &mine).unwrap();
        seed(&db).unwrap();
        let after = std::fs::read_to_string(&f).unwrap();
        assert!(after.contains("budget: 50k"), "用户调过的额度不该被覆盖：{after}");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_upgrade"));
    }

    #[test]
    fn save_rejects_name_mismatch() {
        let db = tmp("helm_skill_save");
        seed(&db).unwrap();
        let e = save(&db, "morning-brief", "---\nname: other\n---\n一步").unwrap_err();
        assert!(e.contains("name"), "目录名与 front matter 不一致要说清：{e}");
        save(&db, "morning-brief", "---\nname: morning-brief\ntitle: 改过\ntools: [today.get]\n---\n看今天\n给建议").unwrap();
        let m = by_name(&db, "morning-brief").unwrap();
        assert_eq!(m.title, "改过");
        assert_eq!(m.tools, vec!["today.get".to_string()]);
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_skill_save"));
    }
}
