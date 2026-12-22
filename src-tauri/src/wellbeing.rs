use std::{thread, time::Duration};
use tauri::{AppHandle, Manager};

use crate::{notify, AppState};

struct Facts {
    session_id: i64,
    name: String,
    is_game: bool,
    elapsed_secs: i64,
    today_game_secs: i64,
    today: String,
}

fn minutes(app: &AppHandle, key: &str) -> i64 {
    notify::setting(app, key)
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
}

fn gather(conn: &rusqlite::Connection) -> Option<Facts> {
    let (session_id, name, is_game, elapsed_secs) = conn
        .query_row(
            "SELECT id, COALESCE(game_name, label, 'your_session'), game_name IS NOT NULL,
                    CAST(ROUND((julianday('now') - julianday(started_at)) * 86400) AS INTEGER)
             FROM sessions WHERE ended_at IS NULL ORDER BY id DESC LIMIT 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            },
        )
        .ok()?;

    let (today, today_game_secs) = conn
        .query_row(
            "SELECT date('now','localtime'),
                    COALESCE(SUM(MAX(0, CAST(ROUND(
                        (julianday(COALESCE(ended_at, strftime('%Y-%m-%dT%H:%M:%fZ','now')))
                        - julianday(started_at)) * 86400) AS INTEGER))), 0)
            FROM sessions
            WHERE game_name IS NOT NULL
                AND date(started_at,'localtime') = date('now','localtime')",
            [],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )
        .ok()?;

    Some(Facts {
        session_id,
        name,
        is_game,
        elapsed_secs,
        today_game_secs,
        today,
    })
}

fn save(app: &AppHandle, key: &str, value: &str) {
    let state = app.state::<AppState>();
    if let Ok(conn) = state.db.lock() {
        let _ = conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        );
    };
}

fn check(app: &AppHandle, break_seen: &mut Option<(i64, i64)>) {
    let break_min = minutes(app, "break_minutes");
    let limit_min = minutes(app, "daily_limit_minutes");
    if break_min <= 0 && limit_min <= 0 {
        return;
    }

    let facts = {
        let state = app.state::<AppState>();
        let Ok(conn) = state.db.lock() else { return };
        gather(&conn)
    };

    let Some(f) = facts else {
        *break_seen = None;
        return;
    };

    if break_min > 0 {
        let interval = break_min * 60;
        let k = f.elapsed_secs / interval;
        match *break_seen {
            Some((id, last)) if id == f.session_id => {
                if k > last {
                    *break_seen = Some((id, k));
                    notify::heads_up(
                        app,
                        "Time for a break?",
                        &format!(
                            "You've been on {} for {}.",
                            f.name,
                            notify::fmt_duration(f.elapsed_secs)
                        ),
                    );
                }
            }

            _ => *break_seen = Some((f.session_id, k)),
        }
    }

    if limit_min > 0 && f.is_game {
        let limit_secs = limit_min * 60;
        let already = notify::setting(app, "limit_notified_date").unwrap_or_default();
        if f.today_game_secs >= limit_secs && already != f.today {
            save(app, "limit_notified_date", &f.today);
            notify::heads_up(
                app,
                "Daily playtime goal reached",
                &format!(
                    "You've played {} today (goal: {}).",
                    notify::fmt_duration(f.today_game_secs),
                    notify::fmt_duration(limit_secs)
                ),
            );
        }
    }
}

pub fn start(app: AppHandle) {
    thread::spawn(move || {
        let mut break_seen: Option<(i64, i64)> = None;
        thread::sleep(Duration::from_secs(20));
        loop {
            check(&app, &mut break_seen);
            thread::sleep(Duration::from_secs(20));
        }
    });
}