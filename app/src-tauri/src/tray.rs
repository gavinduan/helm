//! 托盘与开机启动（v0.84）：菜单状态、勾选项回写、设置页与托盘共用同一条开关路径。
//!
//! 为什么单独成模块：托盘菜单在 lib.rs 的 setup 里建，设置页走 autostart_set 命令，
//! 两处都能改「开机启动」。v0.84 之前托盘菜单只有 显示/隐藏/退出，开机启动只能去设置页；
//! 现在两边写同一份注册表值，并且都经 apply_autostart 回写菜单勾选、悬停提示并广播 hotkey 事件。

use tauri::menu::{CheckMenuItem, Menu, MenuItemKind};
use tauri::{AppHandle, Emitter, Manager, Wry};

/// setup 里建好的托盘菜单句柄。存进 state 后：tray_state 能读到真实的勾选状态，
/// 设置页或托盘任一处切换开机启动都能回写勾选项。
pub struct TrayHandles {
    pub menu: Menu<Wry>,
    pub autostart: CheckMenuItem<Wry>,
}

#[derive(serde::Serialize, Debug)]
pub struct TrayItem {
    pub id: String,
    pub text: String,
    /// "item" 普通项 / "check" 勾选项 / "separator" 分隔线
    pub kind: String,
    pub checked: Option<bool>,
}

#[derive(serde::Serialize, Debug)]
pub struct TrayInfo {
    pub present: bool,
    pub tooltip: String,
    pub autostart: bool,
    pub items: Vec<TrayItem>,
}

/// 悬停提示跟着开机启动走：一眼能看出下次登录会不会自己起来。
pub fn tooltip(autostart: bool) -> String {
    if autostart {
        "Helm · 开机启动已开".to_string()
    } else {
        "Helm".to_string()
    }
}

/// 读托盘现状：图标在不在、悬停提示、开机启动勾没勾、菜单按顺序有哪些项。
pub fn info(app: &AppHandle) -> Result<TrayInfo, String> {
    let present = app.tray_by_id("main").is_some();
    let auto = crate::settings::autostart_enabled();
    let mut items = Vec::new();
    if let Some(h) = app.try_state::<TrayHandles>() {
        let list = h.menu.items().map_err(|e| format!("读托盘菜单失败：{e}"))?;
        for it in list {
            match it {
                MenuItemKind::MenuItem(i) => items.push(TrayItem {
                    id: i.id().as_ref().to_string(),
                    text: i.text().unwrap_or_default(),
                    kind: "item".into(),
                    checked: None,
                }),
                MenuItemKind::Check(i) => items.push(TrayItem {
                    id: i.id().as_ref().to_string(),
                    text: i.text().unwrap_or_default(),
                    kind: "check".into(),
                    checked: Some(i.is_checked().unwrap_or(false)),
                }),
                MenuItemKind::Predefined(_) => items.push(TrayItem {
                    id: String::new(),
                    text: "—".into(),
                    kind: "separator".into(),
                    checked: None,
                }),
                _ => {}
            }
        }
    }
    Ok(TrayInfo { present, tooltip: tooltip(auto), autostart: auto, items })
}

/// 把开机启动写成 on，并同步托盘勾选 / 悬停提示 / 广播 hotkey 事件。
/// 注册表写失败时原样返回错误，托盘勾选保持原样（不骗人）。
pub fn apply_autostart(app: &AppHandle, on: bool) -> Result<bool, String> {
    let v = crate::settings::set_autostart(on)?;
    if let Some(h) = app.try_state::<TrayHandles>() {
        let _ = h.autostart.set_checked(v);
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(tooltip(v)));
    }
    let _ = app.emit("hotkey", v);
    Ok(v)
}

/// 托盘菜单里点「开机启动」：翻转当前注册表状态。
pub fn toggle_autostart(app: &AppHandle) -> Result<bool, String> {
    let cur = crate::settings::autostart_enabled();
    apply_autostart(app, !cur)
}

/// 托盘菜单项的动作：true 表示菜单事件与 tray_menu 命令走同一条路径。
/// 「退出」直接退出进程，调用方拿不到返回值。
pub fn menu_action(app: &AppHandle, id: &str) -> Result<(), String> {
    match id {
        "show" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
        "hide" => {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.hide();
            }
        }
        "autostart" => {
            toggle_autostart(app)?;
        }
        "quit" => {
            // 退出要保留贴图记录（下次启动恢复），先置位再退。
            crate::snip::mark_exiting();
            app.exit(0);
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tooltip_follows_autostart() {
        assert_eq!(tooltip(false), "Helm");
        assert_eq!(tooltip(true), "Helm · 开机启动已开");
    }
}
