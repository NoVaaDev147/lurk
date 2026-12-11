use tauri::{AppHandle, Emitter, Manager};

pub fn toggle(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("widget") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.set_focus();
            let _ = app.emit("widget-shown", ());
        }
    }
}

#[tauri::command]
pub fn toggle_widget(app: AppHandle) {
    toggle(&app);
}

#[tauri::command]
pub fn hide_widget(window: tauri::WebviewWindow) {
    let _ = window.hide();
}