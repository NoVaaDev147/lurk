use rusqlite::{Connection, OptionalExtension};
use std::{
    collections::{HashSet, VecDeque},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime},
};
use sysinfo::{ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};

use crate::{games, idle::IdleTracker, notify, AppState};

const POLL: Duration = Duration::from_secs(5);
const MISSES_BEFORE_STOP: u32 = 2;
const LIST_REFRESH: Duration = Duration::from_secs(6 * 60 * 60);

const SLEEP_GAP_SECS: u64 = 90;
const DEFAULT_IDLE_MINUTES: u64 = 30;

const NOW: &str = "strftime('%Y-%m-%dT%H:%M:%fZ', 'now')";

static LOG: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static STATUS: Mutex<String> = Mutex::new(String::new());

fn log(stamp: &str, msg: String) {
    if let Ok(mut lines) = LOG.lock() {
        if lines.len() >= 60 {
            lines.pop_front();
        }
        lines.push_back(format!("{stamp}  {msg}"));
    }
}

#[tauri::command]
pub fn detection_report() -> String {
    let status = STATUS.lock().map(|s| s.clone()).unwrap_or_default();
    let status = if status.is_empty() {
        "The detector hasn't reported yet.".to_string()
    } else {
        status
    };
    let events = LOG
        .lock()
        .map(|l| l.iter().cloned().collect::<Vec<_>>().join("\n"))
        .unwrap_or_default();
    format!("{status}\n\n--- recent events (newest last) ---\n{events}")
}

struct Tracked {
    session_id: i64,
    name: String,
    exes: Vec<String>,
    misses: u32,
}

pub fn start(app: AppHandle) {
    let reload = Arc::new(AtomicBool::new(false));

    {
        let app = app.clone();
        let reload = reload.clone();
        thread::spawn(move || {
            let dir = match app.path().app_data_dir() {
                Ok(d) => d,
                Err(_) => return,
            };
            loop {
                match games::fetch_remote(&dir) {
                    Ok(n) => {
                        eprintln!("[games] updated list from GitHub: {n} games");
                        reload.store(true, Ordering::SeqCst);
                    }
                    Err(e) => eprintln!("[games] update skipped: {e}"),
                }
                thread::sleep(LIST_REFRESH);
            }
        });
    }

    thread::spawn(move || run(app, reload));
}

fn end_session_ago(conn: &Connection, id: i64, secs_ago: u64) {
    let modifier = format!("-{secs_ago} seconds");
    let _ = conn.execute(
        "UPDATE sessions
         SET ended_at = MAX(started_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now', ?2))
         WHERE id = ?1",
        (id, modifier),
    );
}

fn begin_auto(conn: &Connection, game: &str) -> Option<i64> {
    conn.execute(
        &format!(
            "INSERT INTO sessions (game_name, source, started_at) VALUES (?1, 'auto', {NOW})"
        ),
        [game],
    )
    .ok()?;
    Some(conn.last_insert_rowid())
}

fn session_secs(conn: &Connection, id: i64) -> i64 {
    conn.query_row(
        "SELECT CAST(ROUND((julianday(ended_at) - julianday(started_at)) * 86400) AS INTEGER)
         FROM sessions WHERE id = ?1",
        [id],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
}

fn run(app: AppHandle, reload: Arc<AtomicBool>) {
    let dir = match app.path().app_data_dir() {
        Ok(d) => d,
        Err(_) => return,
    };
    let mut games = games::load(&dir);
    eprintln!("[detect] started with {} games", games.len());
    log("--:--:--", format!("detector started with {} games", games.len()));

    let mut idle = IdleTracker::new();
    let mut tracked: Option<Tracked> = None;
    let mut suppressed: HashSet<String> = HashSet::new();
    let mut last_loop = SystemTime::now();

    loop {
        if reload.swap(false, Ordering::SeqCst) {
            games = games::load(&dir);
            eprintln!("[detect] reloaded {} games", games.len());
            log("--:--:--", format!("game list reloaded: {} games", games.len()));
        }

        let idle_minutes = notify::setting(&app, "idle_minutes")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(DEFAULT_IDLE_MINUTES);
        let idle_manual = notify::setting(&app, "idle_manual").as_deref() == Some("true");

        let now = SystemTime::now();
        let gap = now
            .duration_since(last_loop)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        last_loop = now;
        let slept = idle_minutes > 0 && gap > SLEEP_GAP_SECS;

        let idle_secs = idle.idle_secs();
        let is_idle = idle_minutes > 0 && idle_secs >= idle_minutes * 60;

        let mut sys = System::new();
        sys.refresh_processes(ProcessesToUpdate::All, true);
        let process_count = sys.processes().len();
        let running: HashSet<String> = sys
            .processes()
            .values()
            .map(|p| p.name().to_string_lossy().to_lowercase())
            .collect();

        suppressed.retain(|n| {
            games
                .iter()
                .find(|g| &g.name == n)
                .map_or(false, |g| g.exes.iter().any(|e| running.contains(e)))
        });

        let mut changed = false;
        let mut pending: Vec<(&'static str, String)> = Vec::new();
        let mut ended: Vec<(String, i64, &'static str)> = Vec::new();
        let mut stamp = String::new();
        let mut active_desc = String::from("(database busy)");

        {
            let state = app.state::<AppState>();
            if let Ok(conn) = state.db.lock() {
                stamp = conn
                    .query_row(
                        "SELECT strftime('%H:%M:%S', 'now', 'localtime')",
                        [],
                        |r| r.get::<_, String>(0),
                    )
                    .unwrap_or_default();

                let active: Option<(i64, String, Option<String>, Option<String>)> = conn
                    .query_row(
                        "SELECT id, source, game_name, label FROM sessions
                         WHERE ended_at IS NULL ORDER BY id DESC LIMIT 1",
                        [],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                    )
                    .optional()
                    .unwrap_or(None);

                active_desc = match &active {
                    Some((id, src, g, l)) => format!("#{id} ({src}) game={g:?} label={l:?}"),
                    None => "none".to_string(),
                };

                if active.is_some() {
                    let _ = conn.execute(
                        &format!(
                            "INSERT INTO settings (key, value) VALUES ('last_alive', {NOW})
                             ON CONFLICT(key) DO UPDATE SET value = excluded.value"
                        ),
                        [],
                    );
                }

                match active {
                    Some((id, source, game, _)) if source == "auto" => {
                        if tracked.as_ref().map(|t| t.session_id) != Some(id) {
                            let name = game.unwrap_or_default();
                            let exes = games
                                .iter()
                                .find(|g| g.name == name)
                                .map(|g| g.exes.clone())
                                .unwrap_or_default();
                            log(
                                &stamp,
                                format!(
                                    "tracking session #{id} for '{name}', watching: [{}]",
                                    exes.join(", ")
                                ),
                            );
                            tracked = Some(Tracked {
                                session_id: id,
                                name,
                                exes,
                                misses: 0,
                            });
                        }
                        if let Some(t) = tracked.as_mut() {
                            let game_open = t.exes.iter().any(|e| running.contains(e));

                            let stop: Option<(&'static str, u64)> = if slept {
                                Some(("away", gap))
                            } else if is_idle {
                                Some(("idle", idle_secs))
                            } else if game_open {
                                t.misses = 0;
                                None
                            } else {
                                t.misses += 1;
                                log(
                                    &stamp,
                                    format!(
                                        "'{}' is not running (miss {} of {})",
                                        t.name, t.misses, MISSES_BEFORE_STOP
                                    ),
                                );
                                if t.misses >= MISSES_BEFORE_STOP {
                                    Some(("", 0))
                                } else {
                                    None
                                }
                            };

                            if let Some((reason, ago)) = stop {
                                end_session_ago(&conn, id, ago);
                                let why = if reason.is_empty() { "game closed" } else { reason };
                                log(&stamp, format!("ended '{}' ({why})", t.name));
                                ended.push((t.name.clone(), session_secs(&conn, id), reason));
                                tracked = None;
                                changed = true;
                            }
                        }
                    }

                    Some((id, _, game, label)) => {
                        tracked = None;

                        if idle_manual && (slept || is_idle) {
                            let (reason, ago) = if slept {
                                ("away", gap)
                            } else {
                                ("idle", idle_secs)
                            };
                            let title = game
                                .clone()
                                .or(label)
                                .unwrap_or_else(|| "Session".to_string());
                            end_session_ago(&conn, id, ago);
                            log(&stamp, format!("ended manual session '{title}' ({reason})"));
                            ended.push((title, session_secs(&conn, id), reason));
                            changed = true;
                        } else if let Some(n) = game {
                            if let Some(g) = games.iter().find(|g| {
                                g.name.eq_ignore_ascii_case(&n)
                                    && g.exes.iter().any(|e| running.contains(e))
                            }) {
                                let _ = conn.execute(
                                    "UPDATE sessions SET source = 'auto', game_name = ?1 WHERE id = ?2",
                                    (&g.name, id),
                                );
                                log(
                                    &stamp,
                                    format!("manual session '{n}' handed over to auto-detection"),
                                );
                                tracked = Some(Tracked {
                                    session_id: id,
                                    name: g.name.clone(),
                                    exes: g.exes.clone(),
                                    misses: 0,
                                });
                                changed = true;
                            }
                        }
                    }

                    None => {
                        if let Some(t) = tracked.take() {
                            if t.exes.iter().any(|e| running.contains(e)) {
                                log(
                                    &stamp,
                                    format!(
                                        "'{}' was stopped by hand while open; won't restart until it closes",
                                        t.name
                                    ),
                                );
                                suppressed.insert(t.name);
                            }
                        }

                        if !is_idle && !slept {
                            let found = games.iter().find(|g| {
                                !suppressed.contains(&g.name)
                                    && g.exes.iter().any(|e| running.contains(e))
                            });

                            if let Some(g) = found {
                                if let Some(id) = begin_auto(&conn, &g.name) {
                                    log(
                                        &stamp,
                                        format!("started auto session #{id} for '{}'", g.name),
                                    );
                                    pending.push(("game-started", g.name.clone()));
                                    tracked = Some(Tracked {
                                        session_id: id,
                                        name: g.name.clone(),
                                        exes: g.exes.clone(),
                                        misses: 0,
                                    });
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }
        } 

        let watching = tracked
            .as_ref()
            .map(|t| {
                format!(
                    "'{}' watching [{}], misses {}",
                    t.name,
                    t.exes.join(", "),
                    t.misses
                )
            })
            .unwrap_or_else(|| "nothing".to_string());
        let game_procs: Vec<String> = games
            .iter()
            .filter_map(|g| {
                let hit: Vec<&str> = g
                    .exes
                    .iter()
                    .filter(|e| running.contains(*e))
                    .map(|e| e.as_str())
                    .collect();
                if hit.is_empty() {
                    None
                } else {
                    Some(format!("{} ({})", g.name, hit.join(", ")))
                }
            })
            .collect();
        if let Ok(mut s) = STATUS.lock() {
            *s = format!(
                "Detector last ran at: {stamp}\n\
                 Games in list: {}\n\
                 Processes seen: {process_count}\n\
                 Active session: {active_desc}\n\
                 Watching: {watching}\n\
                 Known games running now: {}\n\
                 Idle: {idle_secs}s (limit {idle_minutes} min, idle now: {is_idle})\n\
                 Stopped by hand, waiting for the game to close: {:?}",
                games.len(),
                if game_procs.is_empty() {
                    "none".to_string()
                } else {
                    game_procs.join("; ")
                },
                suppressed
            );
        }

        for (event, name) in pending {
            let _ = app.emit(event, name);
        }
        for (name, secs, reason) in ended {
            notify::session_ended(&app, &name, secs, reason);
        }
        if changed {
            let _ = app.emit("sessions-changed", ());
        }
        thread::sleep(POLL);
    }
}
