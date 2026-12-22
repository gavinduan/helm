//! 扩展（Extensions）：用户自写的模块指令，启用后跟着系统提示一起发给模型。
//!
//! 落在磁盘上就是 <data>/extensions/<name>/EXTENSION.md：front matter 写 name / title / when，
//! 正文是给模型的一段话（自由多行）。和技能的区别：技能是「按顺序跑一遍」的一次性流程，
//! 扩展是「一直挂在系统提示里」的常驻模块——像给 Helm 装了一块自己写的规矩。
//!
//! 三条刻意的收窄：
//! 1. 只有一种存储形态：磁盘上的 EXTENSION.md。面板里新建/编辑都是写这一个文件，
//!    用别的编辑器改也一样生效（下一轮对话重读）。
//! 2. 停用名单存 settings('extensions.off')，与文件内容分开——改正文不动开关。
//! 3. 不做沙箱、不做脚本执行：扩展只往系统提示里加文字，工具权限仍走全局规则。

use std::collections::HashSet;
use std::path::PathBuf;

use serde::Serialize;

use crate::db::{self, Db};

/// 扩展正文最长多少字符。太长会把系统提示撑爆、每轮都重发，所以给个上限并在面板里说清。
pub const MAX_BODY_CHARS: usize = 4000;
/// 标题最长多少字符。
pub const MAX_TITLE_CHARS: usize = 40;
/// 名字最长多少字符。
pub const MAX_NAME_CHARS: usize = 40;
/// 传给模型的扩展段开头。
pub const BLOCK_HEAD: &str = "用户启用的扩展指令（一直生效；和上面的规矩冲突时，以用户的扩展为准）：";

#[derive(Debug, Serialize, Clone)]
pub struct Extension {
    pub name: String,
    pub title: String,
    pub when: String,
    /// 正文（给模型的指令，已 trim）。
    pub body: String,
    pub enabled: bool,
    /// 正文字符数，面板上显示用。
    pub chars: usize,
    pub error: Option<String>,
    /// EXTENSION.md 原文，编辑器直接用。
    pub source: String,
}

/// 扩展目录。
pub fn dir_of(db: &Db) -> PathBuf {
    db.path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("extensions")
}

fn file_of(db: &Db, name: &str) -> PathBuf {
    dir_of(db).join(name).join("EXTENSION.md")
}

#[derive(Default, Debug)]
struct Meta {
    name: String,
    title: String,
    when: String,
}

/// front matter（--- 包起来，只认 name / title / when）+ 正文。
/// 没有 front matter 直接报错：扩展必须写清名字，不然面板里没法认。
fn parse(text: &str) -> Result<(Meta, String), String> {
    let mut m = Meta::default();
    let mut opened = false;
    let mut closed = false;
    let mut body: Vec<String> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end();
        let t = line.trim();
        if t == "---" && !closed {
            if !opened {
                opened = true;
                continue;
            }
            closed = true;
            continue;
        }
        if !opened {
            if t.is_empty() {
                continue;
            }
            return Err("第一行要写 ---，把 name / title / when 包在 front matter 里".into());
        }
        if !closed {
            if let Some((k, v)) = t.split_once(':') {
                let v = v.trim().to_string();
                match k.trim() {
                    "name" => m.name = v,
                    "title" => m.title = v,
                    "when" => m.when = v,
                    _ => {}
                }
            }
            continue;
        }
        body.push(line.to_string());
    }
    if !opened {
        return Err("第一行要写 ---，把 name / title / when 包在 front matter 里".into());
    }
    if !closed {
        return Err("front matter 少了一行收尾的 ---".into());
    }
    if m.name.trim().is_empty() {
        return Err("front matter 里少了 name".into());
    }
    let body = body.join("\n").trim().to_string();
    if body.is_empty() {
        return Err("正文是空的：写一句它要帮你做什么".into());
    }
    let chars = body.chars().count();
    if chars > MAX_BODY_CHARS {
        return Err(format!("正文最长 {MAX_BODY_CHARS} 字，现在是 {chars} 字"));
    }
    if m.title.chars().count() > MAX_TITLE_CHARS {
        return Err(format!("标题最长 {MAX_TITLE_CHARS} 字"));
    }
    Ok((m, body))
}

/// 名字要能当目录名：只留小写字母、数字、短横线、下划线（其它字符换成短横线，首尾短横线去掉）。
pub fn slug_of(raw: &str) -> Result<String, String> {
    let s: String = raw
        .trim()
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() {
        return Err("给扩展起个名字（字母、数字、短横线）".into());
    }
    if s.chars().count() > MAX_NAME_CHARS {
        return Err(format!("名字最长 {MAX_NAME_CHARS} 个字符"));
    }
    Ok(s)
}

fn disabled(db: &Db) -> HashSet<String> {
    let raw = db::setting_get(db, "extensions.off").ok().flatten();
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
    db::setting_set(db, "extensions.off", &json)
}

/// 全部扩展，按名字排。目录读不出来不是错误——第一次启动时目录还没建。
pub fn list(db: &Db) -> Result<Vec<Extension>, String> {
    let dir = dir_of(db);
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
    names.sort();
    for dirname in names {
        let file = dir.join(&dirname).join("EXTENSION.md");
        let Ok(src) = std::fs::read_to_string(&file) else {
            continue;
        };
        match parse(&src) {
            Ok((m, body)) => {
                let name = if m.name.trim().is_empty() { dirname.clone() } else { m.name.trim().to_string() };
                out.push(Extension {
                    enabled: !offs.contains(&name) && !offs.contains(&dirname),
                    title: if m.title.trim().is_empty() { name.clone() } else { m.title.trim().to_string() },
                    when: if m.when.trim().is_empty() { "一直生效".into() } else { m.when.trim().to_string() },
                    chars: body.chars().count(),
                    body,
                    error: None,
                    source: src.clone(),
                    name,
                });
            }
            Err(e) => {
                // 解析失败也要出现在列表里：一张写着错的卡，比一张消失的卡好查。
                out.push(Extension {
                    name: dirname.clone(),
                    title: dirname.clone(),
                    when: String::new(),
                    body: String::new(),
                    enabled: !offs.contains(&dirname),
                    chars: 0,
                    error: Some(e),
                    source: src,
                });
            }
        }
    }
    Ok(out)
}

pub fn by_name(db: &Db, name: &str) -> Option<Extension> {
    list(db).ok()?.into_iter().find(|x| x.name == name)
}

pub fn toggle(db: &Db, name: &str, on: bool) -> Result<(), String> {
    if !file_of(db, name).exists() {
        return Err(format!("没有叫「{name}」的扩展"));
    }
    set_disabled(db, name, !on)
}

/// 覆盖保存。名字必须与目录一致（和技能同一口径），正文不能空、不超长。
pub fn save(db: &Db, name: &str, source: &str) -> Result<(), String> {
    let (m, _body) = parse(source)?;
    if m.name.trim() != name {
        return Err(format!("name 写的是「{}」，与目录「{name}」不一致", m.name.trim()));
    }
    if slug_of(name)? != name {
        return Err(format!("目录名「{name}」只能是小写字母、数字、短横线"));
    }
    let file = file_of(db, name);
    if let Some(p) = file.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("建目录失败：{e}"))?;
    }
    std::fs::write(&file, source).map_err(|e| format!("写 EXTENSION.md 失败：{e}"))
}

/// 新建一个扩展。返回真正落盘的 slug（名字会被归一化成小写字母数字短横线）。
pub fn create(db: &Db, name: &str, title: &str, when: &str, body: &str) -> Result<String, String> {
    let slug = slug_of(name)?;
    if file_of(db, &slug).exists() {
        return Err(format!("已经有叫「{slug}」的扩展了"));
    }
    let body = body.trim();
    if body.is_empty() {
        return Err("至少写一句它要帮你做什么".into());
    }
    let chars = body.chars().count();
    if chars > MAX_BODY_CHARS {
        return Err(format!("正文最长 {MAX_BODY_CHARS} 字，现在是 {chars} 字"));
    }
    let t = if title.trim().is_empty() { slug.as_str() } else { title.trim() };
    if t.chars().count() > MAX_TITLE_CHARS {
        return Err(format!("标题最长 {MAX_TITLE_CHARS} 字"));
    }
    let w = if when.trim().is_empty() { "一直生效" } else { when.trim() };
    let mut src = String::new();
    src.push_str("---\n");
    src.push_str(&format!("name: {slug}\n"));
    src.push_str(&format!("title: {t}\n"));
    src.push_str(&format!("when: {w}\n"));
    src.push_str("---\n");
    src.push_str(body);
    src.push('\n');
    save(db, &slug, &src)?;
    Ok(slug)
}

/// 删掉一个扩展（整个目录）。停用名单里也一并清掉。
pub fn remove(db: &Db, name: &str) -> Result<(), String> {
    if slug_of(name)? != name {
        return Err(format!("没有叫「{name}」的扩展"));
    }
    let dir = dir_of(db).join(name);
    if !dir.is_dir() {
        return Err(format!("没有叫「{name}」的扩展"));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("删扩展失败：{e}"))?;
    if disabled(db).contains(name) {
        set_disabled(db, name, false)?;
    }
    Ok(())
}

/// 拼出要接在系统提示后面的扩展段。没有启用的扩展、或全都解析失败时返回空串。
pub fn prompt_block(db: &Db) -> String {
    let Ok(all) = list(db) else {
        return String::new();
    };
    let live: Vec<Extension> = all.into_iter().filter(|x| x.enabled && x.error.is_none() && !x.body.is_empty()).collect();
    if live.is_empty() {
        return String::new();
    }
    let mut s = format!("\n\n{BLOCK_HEAD}\n");
    for e in &live {
        s.push_str(&format!("### 扩展「{}」（{}）\n{}\n", e.title, e.name, e.body));
    }
    s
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
    fn parse_reads_front_matter_and_body_and_rejects_broken_files() {
        let src = "---\nname: weekly-digest\ntitle: 每周摘要\nwhen: 你说「本周总结」时\n---\n第一行指令\n第二行指令\n";
        let (m, body) = parse(src).unwrap();
        assert_eq!(m.name, "weekly-digest");
        assert_eq!(m.title, "每周摘要");
        assert_eq!(body, "第一行指令\n第二行指令");
        let e = parse("没有 front matter\n正文").unwrap_err();
        assert!(e.contains("---"), "说清缺什么：{e}");
        let e = parse("---\nname: x\ntitle: 没关\n").unwrap_err();
        assert!(e.contains("收尾"), "说清缺什么：{e}");
        let e = parse("---\ntitle: 无名\n---\n正文").unwrap_err();
        assert!(e.contains("name"), "说清缺什么：{e}");
        let e = parse("---\nname: x\n---\n   \n").unwrap_err();
        assert!(e.contains("正文是空的"), "说清缺什么：{e}");
        let big = format!("---\nname: big\n---\n{}", "字".repeat(MAX_BODY_CHARS + 1));
        let e = parse(&big).unwrap_err();
        assert!(e.contains("最长"), "超长要说清：{e}");
    }

    #[test]
    fn create_list_toggle_save_and_prompt_block() {
        let db = tmp("helm_ext_basic");
        assert_eq!(prompt_block(&db), "", "没有扩展时提示词里不出现扩展段");
        let slug = create(&db, "Weekly Digest", "每周摘要", "你说「本周总结」时", "每次都先列出本周完成的事。\n再挑三件没做完的。").unwrap();
        assert_eq!(slug, "weekly-digest");
        let slug2 = create(&db, "reading-list", "", "", "回答里提到资料时，顺手查一下记忆里有没有相关笔记。").unwrap();
        assert_eq!(slug2, "reading-list");
        let all = list(&db).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "reading-list", "列表按名字排");
        assert_eq!(all[1].name, "weekly-digest");
        assert_eq!(all[0].title, "reading-list", "标题缺省用名字");
        assert_eq!(all[0].when, "一直生效");
        assert!(all.iter().all(|x| x.enabled && x.error.is_none()));
        assert!(all[1].chars > 0);
        let block = prompt_block(&db);
        assert!(block.contains(BLOCK_HEAD));
        assert!(block.contains("### 扩展「每周摘要」（weekly-digest）"));
        assert!(block.contains("每次都先列出本周完成的事。"));
        assert!(block.contains("reading-list"));
        // 停用：从提示词里消失，但还在列表里
        toggle(&db, "weekly-digest", false).unwrap();
        let all = list(&db).unwrap();
        assert!(!all.iter().find(|x| x.name == "weekly-digest").unwrap().enabled);
        let block = prompt_block(&db);
        assert!(!block.contains("weekly-digest"), "停用的不注入：{block}");
        assert!(block.contains("reading-list"));
        assert!(db::setting_get(&db, "extensions.off").unwrap().unwrap().contains("weekly-digest"));
        // 重新启用
        toggle(&db, "weekly-digest", true).unwrap();
        assert!(prompt_block(&db).contains("weekly-digest"));
        // 编辑保存：改正文
        let old = by_name(&db, "reading-list").unwrap().source;
        let new = old.replace("顺手查一下", "先查再答，");
        save(&db, "reading-list", &new).unwrap();
        assert!(by_name(&db, "reading-list").unwrap().source.contains("先查再答"));
        assert!(prompt_block(&db).contains("先查再答"));
        // 名字与目录不一致要拒
        let bad = old.replace("name: reading-list", "name: other");
        let e = save(&db, "reading-list", &bad).unwrap_err();
        assert!(e.contains("不一致"), "{e}");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_ext_basic"));
    }

    #[test]
    fn create_validates_slug_duplicate_empty_body_and_limits() {
        let db = tmp("helm_ext_validate");
        create(&db, "tone", "", "", "回复里别提「操作成功」。").unwrap();
        let e = create(&db, "tone", "", "", "另一段").unwrap_err();
        assert!(e.contains("已经有叫「tone」"), "{e}");
        let e = create(&db, "   ", "", "", "正文").unwrap_err();
        assert!(e.contains("起个名字"), "{e}");
        let e = create(&db, "empty", "", "", "   ").unwrap_err();
        assert!(e.contains("至少写一句"), "{e}");
        let e = create(&db, "big", "", "", &"字".repeat(MAX_BODY_CHARS + 1)).unwrap_err();
        assert!(e.contains("最长"), "{e}");
        let e = create(&db, "long", &"标".repeat(MAX_TITLE_CHARS + 1), "", "正文").unwrap_err();
        assert!(e.contains("标题最长"), "{e}");
        let e = create(&db, &"a".repeat(MAX_NAME_CHARS + 1), "", "", "正文").unwrap_err();
        assert!(e.contains("名字最长"), "{e}");
        assert_eq!(slug_of("  Hello World!  ").unwrap(), "hello-world");
        let e = toggle(&db, "no-such", false).unwrap_err();
        assert!(e.contains("没有叫「no-such」"), "{e}");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_ext_validate"));
    }

    #[test]
    fn remove_deletes_dir_and_clears_disabled_and_broken_files_stay_visible() {
        let db = tmp("helm_ext_remove");
        create(&db, "tone", "", "", "正文").unwrap();
        toggle(&db, "tone", false).unwrap();
        remove(&db, "tone").unwrap();
        assert!(list(&db).unwrap().is_empty());
        let e = remove(&db, "tone").unwrap_err();
        assert!(e.contains("没有叫「tone」"), "{e}");
        assert!(disabled(&db).is_empty(), "删掉后停用名单也清掉");
        // 手写坏的文件：列表里看得见 error，提示词里不注入
        let bad = dir_of(&db).join("broken");
        std::fs::create_dir_all(&bad).unwrap();
        std::fs::write(bad.join("EXTENSION.md"), "---\nname: broken\n---\n").unwrap();
        let all = list(&db).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].name, "broken");
        assert!(all[0].error.as_deref().unwrap_or("").contains("正文是空的"));
        assert_eq!(prompt_block(&db), "");
        // 坏文件也能删
        remove(&db, "broken").unwrap();
        assert!(list(&db).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("helm_ext_remove"));
    }
}
