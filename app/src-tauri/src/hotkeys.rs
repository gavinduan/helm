//! 全局快捷键与托盘共用的口径（v0.84）。
//!
//! 为什么单独成模块：v0.84 之前 Ctrl+Shift+Space 是写死在插件 Builder 里的，
//! 启动时注册失败会直接 panic，用户也看不到它到底生没生效。现在呼出键可以
//! 在设置里关掉、状态可查，这里集中放键位定义、开关的持久化读法与给前端的文案。

use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

use crate::db::{self, Db};

/// settings 表里的开关：缺省视为开（老用户升级后呼出键照常可用）；只有显式 "0" 才是关。
pub const KEY_GLOBAL: &str = "hotkey.global";

/// 给界面看的键位文案（与设置页既有写法一致：不用 + 号，避免小字号下像连字符）。
pub const GLOBAL_LABEL: &str = "Ctrl Shift Space";
/// 给错误文案用的写法，带 + 号更像键帽。
pub const GLOBAL_LABEL_PLUS: &str = "Ctrl+Shift+Space";
pub const SNIP_LABEL: &str = "Ctrl Shift A";
pub const PASTE_LABEL: &str = "Ctrl Shift V";

pub fn global_sc() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space)
}

pub fn snip_sc() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyA)
}

pub fn paste_sc() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyV)
}

/// 呼出键现在该不该注册：读 settings["hotkey.global"]，读不到算开。
pub fn enabled(db: &Db) -> bool {
    match db::setting_get(db, KEY_GLOBAL) {
        Ok(Some(v)) => v != "0",
        _ => true,
    }
}

/// 注册呼出键失败时给用户的那句话。原始错误放在括号里，别藏起来。
pub fn occupied_msg(err: &str) -> String {
    format!("{GLOBAL_LABEL_PLUS} 没注册上——可能被别的程序占用了（{err}）")
}

/// 运行期状态：上次动态注册/取消呼出键时的错误（成功则清空）。
/// 不落库：重启后会重新尝试注册，失败会重新写进来。
#[derive(Default)]
pub struct Hotkeys {
    pub error: Mutex<Option<String>>,
}

impl Hotkeys {
    pub fn set_error(&self, msg: Option<String>) {
        if let Ok(mut g) = self.error.lock() {
            *g = msg;
        }
    }
    pub fn error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|g| g.clone())
    }
}

/// 给前端 hotkey_state 命令用的视图。
#[derive(serde::Serialize, Debug)]
pub struct HotkeyState {
    /// 这次启动时插件 table 里有没有这把键（由插件 is_registered 读真实注册表，不靠猜）。
    pub global_registered: bool,
    /// 用户偏好里开没开（settings["hotkey.global"]）。
    pub global_enabled: bool,
    /// 最近一次动态注册/取消失败的原因（成功清空）。
    pub global_error: Option<String>,
    pub global_shortcut: String,
    pub snip_registered: bool,
    pub snip_shortcut: String,
    pub paste_registered: bool,
    pub paste_shortcut: String,
    pub autostart: bool,
}

/// 读当前全局键状态。is_registered 只看本应用插件表，别的程序占用时注册会失败并记进 error。
pub fn state(app: &AppHandle) -> HotkeyState {
    let db = &app.state::<crate::AppState>().db;
    let gs = app.global_shortcut();
    let err = app.try_state::<Hotkeys>().and_then(|h| h.error());
    HotkeyState {
        global_registered: gs.is_registered(global_sc()),
        global_enabled: enabled(db),
        global_error: err,
        global_shortcut: GLOBAL_LABEL.to_string(),
        snip_registered: gs.is_registered(snip_sc()),
        snip_shortcut: SNIP_LABEL.to_string(),
        paste_registered: gs.is_registered(paste_sc()),
        paste_shortcut: PASTE_LABEL.to_string(),
        autostart: crate::settings::autostart_enabled(),
    }
}

/// 注册呼出键并把结果写进状态。失败（被别的程序占用）不改偏好——下次启动还会再试。
fn try_register(app: &AppHandle) -> Result<(), String> {
    let gs = app.global_shortcut();
    let sc = global_sc();
    if gs.is_registered(sc) {
        // 已经在表里：先撤掉再按当前 handler 重新挂，保证 handler 永远是最新的。
        let _ = gs.unregister(sc);
    }
    let res = gs.on_shortcut(sc, |app, _sc, ev| {
        if ev.state() == ShortcutState::Pressed {
            crate::toggle_window(app);
        }
    });
    let st = app.state::<Hotkeys>();
    match res {
        Ok(()) => {
            st.set_error(None);
            Ok(())
        }
        Err(e) => {
            let msg = occupied_msg(&e.to_string());
            st.set_error(Some(msg.clone()));
            Err(msg)
        }
    }
}

/// 设置页开关：写偏好，然后按 on 注册 / 取消注册。返回真实状态。
/// on=true 时若被占用返回 Err（偏好仍写成开，下次启动会再试；错误文案带原因）。
pub fn set_global(app: &AppHandle, on: bool) -> Result<HotkeyState, String> {
    let db = &app.state::<crate::AppState>().db;
    db::setting_set(db, KEY_GLOBAL, if on { "1" } else { "0" })?;
    let gs = app.global_shortcut();
    let sc = global_sc();
    if on {
        try_register(app)?;
    } else {
        let st = app.state::<Hotkeys>();
        if gs.is_registered(sc) {
            if let Err(e) = gs.unregister(sc) {
                let msg = format!("{GLOBAL_LABEL_PLUS} 没取消掉（{e}）");
                st.set_error(Some(msg.clone()));
                return Err(msg);
            }
        }
        st.set_error(None);
    }
    Ok(state(app))
}

/// 启动时按偏好挂上呼出键。成功/失败都不 panic：失败写进状态并打日志，界面能看到原因。
pub fn boot(app: &AppHandle, db: &Db) {
    if enabled(db) {
        if let Err(e) = try_register(app) {
            eprintln!("[helm] 全局呼出键注册失败：{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("helm-hotkeys-{name}-{}", db::now_ms()))
    }

    #[test]
    fn global_switch_defaults_on_and_only_zero_turns_it_off() {
        let dir = tmp("switch");
        let db = db::open_at(&dir, false).unwrap();
        assert!(enabled(&db), "新库/老用户缺省：呼出键照常开");
        db::setting_set(&db, KEY_GLOBAL, "0").unwrap();
        assert!(!enabled(&db), "显式写 0 才是关");
        db::setting_set(&db, KEY_GLOBAL, "1").unwrap();
        assert!(enabled(&db));
        db::setting_set(&db, KEY_GLOBAL, "whatever").unwrap();
        assert!(enabled(&db), "不认识的取值按缺省开处理");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hotkey_state_serialises_to_the_shape_the_settings_page_reads() {
        // 真机验收用 CDP 读 hotkey_state 的对象；这里用同名字段确认序列化后的键名不跑偏。
        let st = HotkeyState {
            global_registered: true,
            global_enabled: true,
            global_error: None,
            global_shortcut: GLOBAL_LABEL.to_string(),
            snip_registered: true,
            snip_shortcut: SNIP_LABEL.to_string(),
            paste_registered: false,
            paste_shortcut: PASTE_LABEL.to_string(),
            autostart: false,
        };
        let v = serde_json::to_value(&st).unwrap();
        for k in [
            "global_registered", "global_enabled", "global_error", "global_shortcut",
            "snip_registered", "snip_shortcut", "paste_registered", "paste_shortcut", "autostart",
        ] {
            assert!(v.get(k).is_some(), "缺少字段 {k}: {v}");
        }
        assert_eq!(v["global_shortcut"], "Ctrl Shift Space");
        assert_eq!(v["paste_registered"], false);
    }

    #[test]
    fn shortcut_ids_match_plugin_registration_and_labels_are_human() {
        // 插件按 Shortcut::id() 查表判断「注册没注册」；这里确保三把键和 v0.42/v0.46 起的键位一致。
        assert_eq!(
            global_sc().id(),
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::Space).id()
        );
        assert_eq!(
            snip_sc().id(),
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyA).id()
        );
        assert_eq!(
            paste_sc().id(),
            Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyV).id()
        );
        assert!(GLOBAL_LABEL.contains("Space") && SNIP_LABEL.contains(" A") && PASTE_LABEL.contains(" V"));
    }

    #[test]
    fn occupied_message_keeps_the_original_error_and_clears() {
        let msg = occupied_msg("already registered");
        assert!(msg.contains("Ctrl+Shift+Space"), "{msg}");
        assert!(msg.contains("没注册上"), "{msg}");
        assert!(msg.contains("already registered"), "原始错误不能丢：{msg}");
        let st = Hotkeys::default();
        assert_eq!(st.error(), None);
        st.set_error(Some(msg.clone()));
        assert_eq!(st.error().as_deref(), Some(msg.as_str()));
        st.set_error(None);
        assert_eq!(st.error(), None);
    }
}
