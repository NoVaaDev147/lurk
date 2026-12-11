use tauri::{AppHandle, Emitter, Manager, State};

use crate::{tasks, AppState};

pub fn toggle(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("quickadd") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.hide();
        } else {
            let _ = win.center();
            let _ = win.show();
            let _ = win.set_focus();
            let _ = app.emit("quickadd-shown", ());
        }
    }
}

#[tauri::command]
pub fn hide_quick_add(app: AppHandle) {
    if let Some(win) = app.get_webview_window("quickadd") {
        let _ = win.hide();
    }
}

fn looks_like_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10
        && b.iter().enumerate().all(|(i, c)| {
            if i == 4 || i == 7 {
                *c == b'-'
            } else {
                c.is_ascii_digit()
            }
        })
}

fn parse(text: &str, today: &str, tomorrow: &str) -> (String, Option<String>) {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    let mut due: Option<String> = None;

    if let Some(last) = words.last() {
        let token = last.to_lowercase();
        due = match token.as_str() {
            "@today" => Some(today.to_string()),
            "@tomorrow" => Some(tomorrow.to_string()),
            t if t.starts_with('@') && looks_like_date(&t[1..]) => Some(t[1..].to_string()),
            _ => None,
        };
    }
    if due.is_some() {
        words.pop();
    }
    (words.join(" "), due)
}

#[tauri::command]
pub fn quick_add_task(
    app: AppHandle,
    state: State<AppState>,
    text: String,
) -> Result<tasks::Task, String> {
    let (title, due) = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let (today, tomorrow): (String, String) = conn
            .query_row(
                "SELECT date ('now','localtime'), date('now','localtime','+1 day')",
                [],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .map_err(|e| e.to_string())?;

        let (title, due) = parse(&text, &today, &tomorrow);

        if let Some(d) = &due {
            let valid: Option<String> = conn
                .query_row("SELECT date(?1)", [d.as_str()], |r| {
                    r.get::<_, Option<String>>(0)
                })
                .map_err(|e| e.to_string())?;
            if valid.as_deref() != Some(d.as_str()) {
                return Err(format!("{d} isn't a valid date"));
            }
        }
        (title, due)
    };

    let task = tasks::add_task(state, title, due)?;
    let _ = app.emit("tasks-changed", ());
    Ok(task)
}