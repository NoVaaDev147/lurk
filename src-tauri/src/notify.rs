use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::AppState;

pub fn setting(app: &AppHandle, key: &str) -> Option<String> {
    let state = app.state::<AppState>();
    let value = match state.db.lock() {
        Ok(conn) => conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [key],
                |r| r.get::<_, String>(0),
            )
            .ok(),
        Err(_) => None,
    };
    value
}

pub fn fmt_duration(secs: i64) -> String {
    let h = secs / 3600;
    let m = (secs % 3600) / 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m")
    } else {
        format!("{secs}s")
    }
}

pub fn show(app: &AppHandle, title: &str, body: &str) {
    let _ = app.notification().builder().title(title).body(body).show();
}

fn any_window_visible(app: &AppHandle) -> bool {
    app.webview_windows()
        .values()
        .any(|w| w.is_visible().unwrap_or(false))
}

pub fn session_ended(app: &AppHandle, name: &str, secs: i64, reason: &str) {
    let _ = app.emit(
        "game-ended",
        serde_json::json!({"name": name, "secs": secs, "reason": reason}),
    );

    let wanted = setting(app, "session_notifications").as_deref() != Some("false");
    if wanted && !any_window_visible(app) {
        let note = match reason {
            "idle" => " You went idle, so the timer stopped when you did.",
            "away" => " Your PC went to sleep, so the timer stopped when it did.",
            _ => "",
        };
        show(
            app,
            &format!("{name} session ended"),
            &format!("You played for {}.{note}", fmt_duration(secs)),
        );
    }
}

pub fn heads_up(app: &AppHandle, title: &str, body: &str) {
    let _ = app.emit(
        "heads-up",
        serde_json::json!({"title": title, "body": body}),
    );
    if !any_window_visible(app) {
        show(app, title, body);
    }
}