use tauri::{AppHandle, Emitter, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

use crate::{notify, quickadd, widget, AppState};

const WIDGET: (&str, &str) = ("hotkey", "F9");
const QUICK_ADD: (&str, &str) = ("quick_add_hotkey", "Ctrl+Shift+Space");

fn action_for(key: &str) -> fn(&AppHandle) {
    if key == WIDGET.0 {
        widget::toggle as fn(&AppHandle)
    } else {
        quickadd::toggle as fn(&AppHandle)
    }
}

fn register(app: &AppHandle, accelerator: &str, action: fn(&AppHandle)) -> Result<(), String> {
    let shortcut: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("invalid hotkey '{accelerator}': {e:?}"))?;

    app.global_shortcut()
        .on_shortcut(shortcut, move |app, _shortcut, event| {
            if event.state() == ShortcutState::Pressed {
                action(app);
            }
        })
        .map_err(|e| e.to_string())
}

pub fn register_all(app: &AppHandle) {
    for (key, default) in [WIDGET, QUICK_ADD] {
        let combo = notify::setting(app, key).unwrap_or_else(|| default.to_string());
        if let Err(e) = register(app, &combo, action_for(key)) {
            eprintln!("Could not register {key}: {e}");
        }
    }
}

#[tauri::command]
pub fn set_hotkey(
    app: AppHandle,
    state: State<AppState>,
    setting: String,
    accelerator: String,
) -> Result<(), String> {
    let (key, default, other) = match setting.as_str() {
        "hotkey" => (WIDGET.0, WIDGET.1, QUICK_ADD),
        "quick_add_hotkey" => (QUICK_ADD.0, QUICK_ADD.1, WIDGET),
        _ => return Err("Unknown hotkey".into()),
    };

    let new: Shortcut = accelerator
        .parse()
        .map_err(|e| format!("Invalid hotkey: {e:?}"))?;

    let other_text = notify::setting(&app, other.0).unwrap_or_else(|| other.1.to_string());
    if other_text.parse::<Shortcut>().map(|s| s == new).unwrap_or(false) {
        return Err("That combo is already used by the other shortcut".into());
    }

    let old_text = notify::setting(&app, key).unwrap_or_else(|| default.to_string());
    let old: Option<Shortcut> = old_text.parse().ok();
    if let Some(o) = old {
        if o == new {
            return Ok(());
        }
        let _ = app.global_shortcut().unregister(o);
    }

    let action = action_for(key);
    if let Err(e) = register(&app, &accelerator, action) {
        let _ = register(&app, &old_text, action);
        return Err(format!("Couldn't use {accelerator}: {e}"));
    }

    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, &accelerator),
        )
        .map_err(|e| e.to_string())?;
    }
    let _ = app.emit("setting-changed", ());
    Ok(())
}