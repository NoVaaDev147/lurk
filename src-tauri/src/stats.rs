use rusqlite::Connection;
use serde::Serialize;
use tauri::State;

use crate::AppState;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayStat {
    date: String,
    secs: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopEntry {
    name: String,
    kind: String,
    secs: i64,
    sessions: i64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    total_secs: i64,
    prev_total_secs: i64,
    session_count: i64,
    longest_secs: i64,
    streak_days: i64,
    all_time_secs: i64,
    today_game_secs: i64,
    granularity: String,
    since: Option<String>,
    days: Vec<DayStat>,
    top: Vec<TopEntry>,
}

const BASE: &str = "
    s AS (
        SELECT game_name, label,
               date(started_at, 'localtime') AS day,
               MAX(0, CAST(ROUND(
                   (julianday(COALESCE(ended_at, strftime('%Y-%m-%dT%H:%M:%fZ', 'now')))
                    - julianday(started_at)) * 86400) AS INTEGER)) AS secs
        FROM sessions
    )";

#[tauri::command]
pub fn get_stats(state: State<AppState>, days: i64) -> Result<Stats, String> {
    let days = days.clamp(0, 3650);
    let conn = state.db.lock().map_err(|e| e.to_string())?;
    compute(&conn, days).map_err(|e| e.to_string())
}

fn compute(conn: &Connection, days: i64) -> rusqlite::Result<Stats> {
    let all_time = days == 0;

    let today: String = conn.query_row("SELECT date('now','localtime')", [], |r| r.get(0))?;
    
    let first_day: Option<String> = conn.query_row(
        &format!("WITH {BASE} SELECT MIN(day) FROM s"),
        [],
        |r| r.get::<_, Option<String>>(0),
    )?;

    let from: String = if all_time {
        first_day.clone().unwrap_or_else(|| today.clone())
    } else {
        conn.query_row(
            "SELECT date('now','localtime', ?1)",
            [format!("-{} days", days - 1)],
            |r| r.get(0),
        )?
    };

    let prev_total_secs: i64 = if all_time {
        0
    } else {
        let prev_from: String = conn.query_row(
        "SELECT date('now','localtime', ?1)",
    [format!("-{} days", 2 * days - 1)],
         |r| r.get(0),
        )?;
        conn.query_row(
            &format!(
                "WITH {BASE} SELECT COALESCE(SUM(secs), 0) FROM s WHERE day >= ?1 AND day < ?2"
            ),
            [&prev_from, &from],
            |r| r.get(0),
        )?
    };

    let (granularity, day_rows): (&str, Vec<DayStat>) = if all_time {
        let sql = format!(
            "WITH RECURSIVE m(month) AS (
                SELECT strftime('%Y-%m-01', ?1)
                UNION ALL
                SELECT date(month, '+1 month') FROM m WHERE month < strftime('%Y-%m-01', ?2)
            ), {BASE}
            SELECT m.month,
                COALESCE((SELECT SUM(secs) FROM s WHERE strftime('%Y-%m-01', s.day) = m.month), 0)
            FROM m ORDER BY m.month"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([&from, &today], |r| {
                Ok(DayStat {
                    date: r.get(0)?,
                    secs: r.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        ("month", rows)
    } else {
        let sql = format!(
            "WITH RECURSIVE d(day) AS (
                SELECT ?1 UNION ALL SELECT date(day, '+1 day') FROM d WHERE day < ?2
            ), {BASE}
            SELECT d.day, COALESCE((SELECT SUM(secs) FROM s WHERE s.day = d.day), 0)
            FROM d ORDER BY d.day"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map([&from, &today], |r| {
                Ok(DayStat {
                    date: r.get(0)?,
                    secs: r.get(1)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        ("day", rows)
    };
    let total_secs: i64 = day_rows.iter().map(|d| d.secs).sum();

    let (session_count, longest_secs): (i64, i64) = conn.query_row(
        &format!("WITH {BASE} SELECT COUNT(*), COALESCE(MAX(secs), 0) FROM s WHERE day >= ?1"),
        [&from],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;

    let all_time_secs: i64 = conn.query_row(
        &format!("WITH {BASE} SELECT COALESCE(SUM(secs), 0) FROM s"),
        [],
        |r| r.get(0),
    )?;

    let today_game_secs: i64 = conn.query_row(
        &format!(
            "WITH {BASE} SELECT COALESCE(SUM(secs), 0) FROM s
            WHERE day = ?1 AND game_name IS NOT NULL"
        ),
        [&today],
        |r| r.get(0),
    )?;

    let mut stmt = conn.prepare(&format!(
        "WITH {BASE}
         SELECT COALESCE(game_name, label, 'Untitled') AS name,
                CASE WHEN MAX(game_name IS NOT NULL) = 1 THEN 'game' ELSE 'timer' END,
                SUM(secs), COUNT(*)
         FROM s WHERE day >= ?1
         GROUP BY name ORDER BY SUM(secs) DESC LIMIT 50"
    ))?;
    let top: Vec<TopEntry> = stmt
        .query_map([&from], |r| {
            Ok(TopEntry {
                name: r.get(0)?,
                kind: r.get(1)?,
                secs: r.get(2)?,
                sessions: r.get(3)?,
            })
        })?
        .collect::<Result<_, _>>()?;

    let today_j: i64 = conn.query_row(
        "SELECT CAST(julianday(date('now','localtime')) AS INTEGER)",
        [],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare(&format!(
        "WITH {BASE} SELECT DISTINCT CAST(julianday(day) AS INTEGER) AS j FROM s ORDER BY j DESC"
    ))?;
    let day_nums: Vec<i64> = stmt
        .query_map([], |r| r.get(0))?
        .collect::<Result<_, _>>()?;

    let mut streak_days = 0;
    let mut expected = match day_nums.first() {
        Some(&d) if d == today_j || d == today_j - 1 => d,
        _ => -1,
    };
    for d in day_nums {
        if d == expected {
            streak_days += 1;
            expected -= 1;
        } else {
            break;
        }
    }

    Ok(Stats {
        total_secs,
        prev_total_secs,
        session_count,
        longest_secs,
        streak_days,
        all_time_secs,
        today_game_secs,
        granularity: granularity.to_string(),
        since: first_day,
        days: day_rows,
        top,
    })
}