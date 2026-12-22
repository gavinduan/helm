//! Helm 应用入口与 IPC 面。
//!
//! 分层（ARCHITECTURE §2）：本文件只做「窗口 + 插件 + 命令注册」，
//! 具体 SQL 在 db.rs，具体业务在 commands.rs。UI 永远不直接碰文件与数据库。

mod apps;
mod away;
mod changes;
mod clips;
mod commands;
mod model;
mod memory;
mod modeltest;
mod icons;
mod db;
mod events;
mod settings;
mod files;
mod shell;
mod llm;
mod agent;
mod sys;
mod sched;
mod queue;
mod skills;
mod extensions;
mod notify;
mod geo;
mod perceive;
mod web;
mod mcp;
mod paste;
mod backup;
mod search;
mod notes;
mod repeat;
mod peek;
mod snip;
mod screen;
mod hotkeys;
mod tray;
mod updates;
mod sync;
mod mobile;

use std::sync::Mutex;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{Code, Modifiers, Shortcut, ShortcutState};

pub struct AppState {
    pub db: db::Db,
}

/// 主窗是否已经完成首帧。false 时全局键只负责把它叫出来，不切全屏（避免闪一下白屏）。
#[derive(Default)]
pub struct Boot {
    pub first_paint: Mutex<bool>,
}

fn toggle_window(app: &tauri::AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let visible = win.is_visible().unwrap_or(false);
        let focused = win.is_focused().unwrap_or(false);
        if visible && focused {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // v0.84：全局呼出键 Ctrl+Shift+Space 不再用 Builder::with_shortcut 写死——它可以是关的、也可能被别的程序占用。
    // 启动时由 hotkeys::boot 按偏好注册（失败不 panic，原因显示在设置页）；另外两把固定键仍在这里注册。
    // v0.42：Ctrl+Shift+A 全屏框选截图（任何应用之上都能按）。
    let snip_sc = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyA);
    let snip_id = snip_sc.id();
    // v0.46：Ctrl+Shift+V 快速粘贴面板（原型剪贴板卡上的快捷键，这次做成真的）。
    let paste_sc = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyV);
    let paste_id = paste_sc.id();

    tauri::Builder::default()
        // 单实例必须第一个注册：第二个进程直接退出并把窗口叫到前台（§3.4）。
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.show();
                let _ = win.unminimize();
                let _ = win.set_focus();
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                // v0.84：呼出键移出 Builder，见 hotkeys::boot。
                .with_shortcut(snip_sc)
                .expect("注册 Ctrl+Shift+A 失败（可能被其它程序占用）")
                .with_shortcut(paste_sc)
                .expect("注册 Ctrl+Shift+V 失败（可能被其它程序占用）")
                .with_handler(move |app, sc, event| {
                    // 只响应按下，不响应抬起，否则一次按键切换两次。
                    if event.state() == ShortcutState::Pressed {
                        if sc.id() == snip_id {
                            if let Err(e) = crate::snip::start(app) {
                                eprintln!("[helm] 截图失败：{e}");
                            }
                        } else if sc.id() == paste_id {
                            crate::paste::toggle(app);
                        }
                        // v0.84：Ctrl+Shift+Space 有自己的 per-shortcut handler（hotkeys.rs），这里不再兜底，
                        // 否则插件会先调自己的 handler 再调全局 handler，一次按键切换两次。
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();

            // 整目录恢复（v0.47）：上次点「恢复」后暂存好的数据在这里换上——必须在开库之前，
            // 否则数据库还指着旧文件。回执（成功/失败原因）由 backup::apply_pending 写进 backups/。
            match db::data_dir(&handle) {
                Ok((dir, _)) => {
                    if let Some(note) = backup::apply_pending(&dir) {
                        eprintln!("[helm] {}", note.message);
                    }
                }
                Err(e) => eprintln!("[helm] 取数据目录失败，跳过恢复检查：{e}"),
            }

            // 数据库：失败要能看见原因，不能静默启动成一个空壳。
            let db = match db::init(&handle) {
                Ok(db) => db,
                Err(e) => {
                    eprintln!("[helm] 数据库初始化失败：{e}");
                    return Err(e.into());
                }
            };
            eprintln!(
                "[helm] 数据库：{}（便携={}）",
                db.path.display(),
                db.portable
            );
            app.manage(AppState { db });
            app.manage(Boot::default());
            // v0.84：全局呼出键的状态（最近一次注册失败原因）与启动注册。
            app.manage(hotkeys::Hotkeys::default());
            hotkeys::boot(&handle, &app.state::<AppState>().db);
            // v0.92：手机看板（局域网只读快照 HTTP 服务）。
            app.manage(mobile::Mobile::default());
            mobile::boot(&app.state::<AppState>().db, &app.state::<mobile::Mobile>());
            // sysinfo 实例必须常驻：CPU 占用率是两次采样的差值，
            // 每次新建一个 System 都会读到 0（没有上一帧可比）。
            app.manage(sys::Sys::new());
            app.manage(agent::Agent::new());
            // 截图会话（v0.42）：一次框选期间持有的冻结帧，命令 snip_* 读写它。
            app.manage(snip::Snip::default());
            // 快速粘贴面板（v0.46）：启动就建好隐藏小窗，按 Ctrl+Shift+V 只是 show，不用等 WebView 冷启动。
            app.manage(paste::Paste::default());
            if let Err(e) = paste::create(&handle) {
                eprintln!("[helm] 快速粘贴面板创建失败：{e}");
            }
            // 上次关窗前没跑完的任务要收成「交给你了」，否则它会永远占着前台，
            // 队列也就永远出不来。
            match agent::recover(&app.state::<AppState>().db) {
                Ok(0) => {}
                Ok(n) => eprintln!("[helm] 收拾了 {n} 个上次没跑完的任务"),
                Err(e) => eprintln!("[helm] 收拾中断任务失败：{e}"),
            }
            // 后台任务表：把重启前留在 jobs/ 里的任务认回来（还在跑的可继续 status/log/kill）。
            shell::restore(&app.state::<AppState>().db);
            // 剪贴板监听：消息窗跑在自己的线程上，主线程只负责 UI。
            clips::spawn_watcher(handle.clone());
            // 技能：首次启动把七份内置 SKILL.md 写到磁盘（已存在的跳过，
            // 用户改过的不被升级抹掉）。
            if let Err(e) = skills::seed(&app.state::<AppState>().db) {
                eprintln!("[helm] 内置技能写入失败：{e}");
            }
            // 定时日程：晨间 08:30 / 日终 18:30（AGENT §8）。后台线程自己看表。
            sched::spawn(handle.clone());
            // 桌面贴图（v0.42）：上次退出时钉在桌面上的截图重新建窗。
            snip::restore_stickers(&handle);

            // 首帧后才显示：visible:false 建窗 → 前端 mount 完 invoke app_ready → 这里 show。
            let win = app.get_webview_window("main").expect("main 窗口不存在");
            let w = win.clone();
            let wobs = win.clone();
            let h = handle.clone();
            let h2 = handle.clone();
            win.on_window_event(move |e| {
                // v0.82：窗口态的位置/尺寸与全屏边沿（圆角、恢复记录）都从这条事件流采样。
                if matches!(e, WindowEvent::Moved(_) | WindowEvent::Resized(_)) {
                    if let Some(fs) = crate::screen::observe(&wobs, &wobs.state::<AppState>().db) {
                        let _ = wobs.emit("win", fs);
                    }
                }
                if let WindowEvent::Destroyed = e {
                    // 关窗即退出（§3.5：不常驻后台）。v0.42 起桌面上可能还有贴图窗，
                    // 不能等「最后一个窗口关掉」——主窗没了就显式退出；
                    // 先置 EXITING，贴图窗跟着销毁时才不会把要留到下次启动的贴图记录删掉。
                    if !snip::is_exiting() {
                        snip::mark_exiting();
                        h2.exit(0);
                    }
                }
            });

            // 托盘：菜单 + 左键单击叫出窗口（§3.4、v0.84）。
            // 托盘是「收起来的 Helm」，不是第二个入口——菜单里不做功能，只做开关。
            // v0.84：加「开机启动」勾选项（CheckMenuItem），与设置页写同一份注册表值；动作统一走 tray::menu_action。
            let show_i = MenuItem::with_id(app, "show", "显示 Helm", true, None::<&str>)?;
            let hide_i = MenuItem::with_id(app, "hide", "隐藏", true, None::<&str>)?;
            let auto_on = settings::autostart_enabled();
            let auto_i = tauri::menu::CheckMenuItem::with_id(app, "autostart", "开机启动", true, auto_on, None::<&str>)?;
            let sep = tauri::menu::PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &hide_i, &sep, &auto_i, &quit_i])?;
            app.manage(tray::TrayHandles { menu: menu.clone(), autostart: auto_i.clone() });
            let mut tray = TrayIconBuilder::with_id("main")
                .tooltip(tray::tooltip(auto_on))
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| {
                    if let Err(e) = tray::menu_action(app, ev.id().as_ref()) {
                        eprintln!("[helm] 托盘菜单动作失败：{e}");
                    }
                })
                .on_tray_icon_event(|tray, ev| {
                    if let tauri::tray::TrayIconEvent::Click { button, button_state, .. } = ev {
                        if button == tauri::tray::MouseButton::Left
                            && button_state == tauri::tray::MouseButtonState::Up
                        {
                            toggle_window(tray.app_handle());
                        }
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;

            // 兜底：前端迟迟不发 ready（脚本报错）也要把窗口显示出来，
            // 否则用户看到的是一台黑屏。1500ms 是原型首帧 + 余量。
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1500));
                let boot = h.state::<Boot>();
                let mut ready = boot.first_paint.lock().unwrap();
                if !*ready {
                    eprintln!("[helm] 前端首帧信号超时，强制显示窗口");
                    *ready = true;
                    let _ = w.show();
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::sched_info,
        commands::notify_list,
        commands::notify_state,
        commands::notify_read,
        commands::notify_read_all,
        commands::notify_mute,
        commands::notify_unmute,
        commands::notify_push,
        commands::notify_quiet_set,
            commands::skill_list,
            commands::skill_toggle,
            commands::skill_save,
            commands::skill_create,
            commands::skill_run,
            commands::skill_dir,
            commands::sched_set,
            commands::agent_start,
            commands::agent_detail,
            commands::agent_recent,
            commands::agent_archive,
            commands::agent_running,
    commands::agent_approve,
    commands::agent_answer,
    commands::agent_stop,
    commands::agent_resume,
    commands::agent_resume_alt,
    commands::agent_session_allows,
    commands::agent_session_revoke,
    commands::agent_always_list,
    commands::agent_always_revoke,
    commands::agent_wait_more,
            commands::away_state,
            commands::away_touch,
            commands::away_dismiss,
            commands::away_held_seen,
            commands::queue_state,
    commands::geo_locate,
            commands::queue_cancel,
            commands::queue_jump,
            commands::queue_handle,
            commands::queue_park,
            commands::change_list,
            commands::change_undo,
            commands::change_undo_task,
            commands::change_pending,
            commands::app_ready,
            commands::window_state,
            commands::window_set_fullscreen,
            commands::ui_set_zoom,
            commands::ui_set_theme,
            commands::app_info,
            commands::note_list,
            commands::note_create,
            commands::note_update,
            commands::note_trash,
            commands::note_search,
                commands::notes_list,
                commands::notes_search,
                commands::notes_page,
                commands::notes_counts,
            commands::notes_links,
                commands::note_move,
                commands::note_pin,
                commands::note_tags_set,
                commands::folder_list,
                commands::folder_create,
                commands::folder_rename,
                commands::folder_delete,
                commands::folder_move,
                commands::tag_list,
                commands::tag_create,
                commands::tag_update,
        commands::tag_delete,
                commands::notes_deleted_list,
                commands::note_restore,
                commands::note_purge,
                commands::note_purge_all,
            commands::todo_list,
            commands::todo_create,
            commands::todo_toggle,
            commands::todo_get,
            commands::todo_update,
            commands::todo_delete,
            commands::todo_search,
            commands::setting_get,
            commands::setting_set,
            commands::sys_usage,
            commands::app_scan,
            commands::app_list,
            commands::app_search,
            commands::app_launch,
            commands::app_icons,
            commands::app_add,
            commands::app_remove,
            commands::app_import_paths,
            commands::app_update,
            commands::app_customize,
            commands::app_hidden_list,
            commands::settings_stats,
            commands::settings_export,
            commands::settings_export_last,
            commands::settings_import,
            commands::settings_reveal,
            commands::backup_list,
            commands::backup_create,
            commands::backup_restore,
            commands::settings_prefs,
            commands::autostart_get,
            commands::autostart_set,
            commands::tray_state,
            commands::tray_menu,
            commands::hotkey_state,
            commands::hotkey_set_global,
            commands::files_roots,
            commands::files_add_root,
            commands::files_remove_root,
            commands::files_suggest_roots,
            commands::files_trash_list,
            commands::files_trash_restore,
            commands::files_trash_delete,
            commands::files_trash_clear,
            commands::shell_allow_get,
            commands::shell_allow_add,
            commands::shell_allow_remove,
            commands::clip_list,
            commands::clip_search,
            commands::clip_pin,
            commands::clip_delete,
            commands::clip_delete_many,
            commands::clip_clear,
            commands::clip_copy,
            commands::clip_image,
            commands::clip_paused,
            commands::clip_set_paused,
            commands::event_list,
            commands::event_week,
            commands::event_create,
            commands::event_update,
            commands::event_delete,
            commands::model_get,
            commands::model_set,
            commands::model_set_vision,
            commands::model_record_test,
            commands::model_key,
            commands::model_test,
            commands::memory_list,
            commands::memory_put,
            commands::memory_put_core,
            commands::memory_save,
            commands::memory_update,
            commands::memory_layer,
            commands::memory_pin,
            commands::memory_usage,
            commands::memory_history,
            commands::memory_delete,
            commands::memory_clear,
            commands::mcp_list,
            commands::mcp_save,
            commands::mcp_remove,
            commands::mcp_test,
            commands::mcp_set_perm,
            commands::snip_start,
            commands::snip_frame,
            commands::snip_finish,
            commands::sticker_view,
            commands::sticker_ready,
            commands::sticker_move,
            commands::sticker_copy,
            commands::sticker_close,
            commands::paste_info,
            commands::paste_accept,
            commands::paste_hide,
            commands::search_all,
            commands::search_peek,
            commands::update_state,
            commands::update_set_feed,
            commands::update_check,
            commands::sync_state,
            commands::sync_set_dir,
            commands::sync_push,
            commands::sync_pull,
            commands::ext_list,
            commands::ext_toggle,
            commands::ext_save,
            commands::ext_create,
            commands::ext_remove,
            commands::ext_dir,
            commands::mobile_state,
            commands::mobile_set,
            commands::mobile_rotate,
        ])
        .run(tauri::generate_context!())
        .expect("Helm 启动失败");
}
