mod db;
mod detect;
mod games;
mod hotkeys;
mod idle;
mod notes;
mod notify;
mod quickadd;
mod reminders;
mod sessions;
mod settings;
mod startup;
mod stats;
mod system;
mod tasks;
mod updater;
mod wellbeing;
mod widget;

use rusqlite::Connection;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Listener, Manager,
};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};

pub struct AppState {
    pub db: Mutex<Connection>,
}

#[tauri::command]
fn db_version(state: tauri::State<AppState>) -> Result<i64, String> {
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    conn.pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())
}

pub fn state_flags() -> StateFlags {
    StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn end_running_sessions(app: &AppHandle) {
    let state = app.state::<AppState>();
    if let Ok(conn) = state.db.lock() {
        let _ = conn.execute(
            "UPDATE sessions SET ended_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            WHERE ended_at IS NULL",
            [],
        );
    };
}

fn quit_app(app: &AppHandle) {
    end_running_sessions(app);
    let _ = app.remove_tray_by_id("lurk-tray");
    app.exit(0);
}

fn toggle_session(app: &AppHandle) {
    let running = sessions::get_active_session(app.state::<AppState>())
        .ok()
        .flatten()
        .is_some();
    let result = if running {
        sessions::stop_session(app.clone(), app.state::<AppState>()).map(|_| ())
    } else {
        sessions::start_session(app.clone(), app.state::<AppState>(), None, None, false)
            .map(|_| ())
    };
    if let Err(e) = result {
        eprintln!("[tray] session toggle failed: {e}");
    }
}

fn refresh_session_item(app: &AppHandle, item: &MenuItem<tauri::Wry>) {
    let state = app.state::<AppState>();
    let active = match state.db.lock() {
        Ok(conn) => conn
            .query_row(
                "SELECT 1 FROM sessions WHERE ended_at IS NULL LIMIT 1",
                [],
                |_| Ok(()),
            )
            .is_ok(),
        Err(_) => false,
    };
    let _ = item.set_text(if active {"Stop session"} else {"Start session"});
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Lurk", true, None::<&str>)?;
    let widget = MenuItem::with_id(app, "widget", "Toggle widget", true, None::<&str>)?;
    let session = MenuItem::with_id(app, "session", "Start session", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &widget, &session, &quit])?;

    TrayIconBuilder::with_id("lurk-tray")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Lurk")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "widget" => widget::toggle(app),
            "session" => toggle_session(app),
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;

    let handle = app.handle().clone();
    refresh_session_item(&handle, &session);
    let item = session.clone();
    app.handle().listen("sessions-changed", move |_| {
        let handle = handle.clone();
        let item = item.clone();
        std::thread::spawn(move || refresh_session_item(&handle, &item));
    });

    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(state_flags())
                .with_denylist(&["splash", "quickadd"])
                .build(),
        )
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let conn = db::open(dir.join("lurk.db"))?;

            sessions::recover_after_restart(&conn, &dir.join("lurk.db"));
            app.manage(AppState { db: Mutex::new(conn) });

            hotkeys::register_all(app.handle());

            detect::start(app.handle().clone());
            reminders::start(app.handle().clone());
            wellbeing::start(app.handle().clone());
            updater::start_background_check(app.handle().clone());
            startup::start_watchdog(app.handle().clone());
            setup_tray(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                match window.label() {
                    "widget" | "quickadd" => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    
                    "main" => {
                        let app = window.app_handle();
                        let state = app.state::<AppState>();
                        let raw: Option<String> = match state.db.lock() {
                            Ok(conn) => conn
                                .query_row(
                                    "SELECT value FROM settings WHERE key = 'close_to_tray'",
                                    [],
                                    |r| r.get::<_, String>(0),
                                )
                                .ok(),
                            Err(_) => None,
                        };
                        let to_tray = raw.as_deref() != Some("false");
                        if to_tray {
                            let _ = app.save_window_state(state_flags());
                            api.prevent_close();
                            let _ = window.hide();
                        } else {
                            quit_app(&app);
                        }
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            db_version,
            detect::detection_report,
            settings::get_setting,
            settings::set_setting,
            system::get_autostart,
            system::set_autostart,
            tasks::list_tasks,
            tasks::add_task,
            tasks::update_task,
            tasks::set_task_completed,
            tasks::delete_task,
            notes::list_notes,
            notes::create_note,
            notes::update_note,
            notes::delete_note,
            sessions::get_active_session,
            sessions::list_sessions,
            sessions::start_session,
            sessions::stop_session,
            sessions::delete_session,
            widget::toggle_widget,
            widget::hide_widget,
            hotkeys::set_hotkey,
            quickadd::quick_add_task,
            quickadd::hide_quick_add,
            startup::app_ready,
            updater::check_for_update,
            updater::get_pending_update,
            updater::install_update,
            reminders::send_test_reminder,
            stats::get_stats,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Lurk");
}
