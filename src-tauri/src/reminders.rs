use std::{thread, time::Duration};
use tauri::{AppHandle, Manager, State};

use crate::{notify, AppState};

struct Digest {
    title: String,
    body: String,
}

fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

fn now_local(conn: &rusqlite::Connection) -> Option<(String, String)> {
    conn.query_row(
        "SELECT date('now','localtime'), strftime('%H:%M','now','localtime')",
        [],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
    )
    .ok()
}

fn build_digest(conn: &rusqlite::Connection, today: &str) -> Option<Digest> {
    let mut stmt = conn
        .prepare(
            "SELECT title, due_date FROM tasks
            WHERE completed = 0 AND due_date IS NOT NULL AND due_date <= ?1
            ORDER BY due_date, id",
        )
        .ok()?;
    let rows: Vec<(String, String)> = stmt
        .query_map([today], |r| Ok((r.get(0)?, r.get(1)?)))
        .ok()?
        .filter_map(|r| r.ok())
        .collect();

    if rows.is_empty() {
        return None;
    }

    let overdue = rows.iter().filter(|(_, d)| d.as_str() < today).count();
    let due_today = rows.len() - overdue;

    let title = match (due_today, overdue) {
        (n, 0) => format!("{n} task{} due today", plural(n)),
        (0, o) => format!("{o} overdue task{}", plural(o)),
        (n, o) => format!("{n} due today, {o} overdue"),
    };

    let shown: Vec<&str> = rows.iter().take(3).map(|(t, _)| t.as_str()).collect();
    let mut body = shown.join(" • ");
    if rows.len() > 3 {
        body.push_str(&format!("  +{} more", rows.len() - 3));
    }

    Some(Digest {title, body})
}

fn check(app: &AppHandle) {
    if notify::setting(app, "reminders_enabled").as_deref() == Some("false") {
        return;
    }
    let at = notify::setting(app, "reminder_time").unwrap_or_else(|| "09:00".into());
    let last = notify::setting(app, "last_digest_date").unwrap_or_default();

    let state = app.state::<AppState>();
    let digest = {
        let Ok(conn) = state.db.lock() else {return};
        let Some((today, now)) = now_local(&conn) else {return};
        if now < at || last == today {
            return;
        }

        let _ = conn.execute(
            "INSERT INTO settings (key, value) VALUES ('last_digest_date', ?1)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [&today],
        );
        build_digest(&conn, &today)
    };

    if let Some(d) = digest {
        notify::show(app, &d.title, &d.body);
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(30));
        loop {
            check(&app);
            thread::sleep(Duration::from_secs(60));
        }
    });
}

#[tauri::command]
pub fn send_test_reminder(app: AppHandle, state: State<AppState>) -> Result<(), String> {
    let digest = {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        let (today, _) = now_local(&conn).ok_or("couldn't read the date")?;
        build_digest(&conn, &today)
    };
    match digest {
        Some(d) => notify::show(&app, &d.title, &d.body),
        None => notify::show(&app, "Nothing due today", "You're all caught up.")
    }
    Ok(())
}