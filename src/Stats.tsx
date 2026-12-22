import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { type Stats, getSetting, getStats } from "./api";

const RANGES = [
    {days: 7, label: "7 days"},
    {days: 30, label: "30 days"},
    {days: 90, label: "90 days"},
    {days: 0, label: "All time"}
];

function fmt(secs: number) {
    const h = Math.floor(secs/3600);
    const m = Math.floor((secs % 3600)/60);
    if (h > 0) return `${h}h ${String(m).padStart(2, "0")}m`;
    if (m > 0) return `${m}m`;
    return secs > 0 ? "<1m" : "0m";
}

const parse = (iso: string) => new Date(iso + "T00:00:00");
const dayLabel = (iso: string) =>
  parse(iso).toLocaleDateString([], {weekday: "short", month: "short", day: "numeric"});
const monthLabel = (iso: string) =>
  parse(iso).toLocaleDateString([], {month: "short", year: "numeric"});
const dateLabel = (iso: string) =>
  parse(iso).toLocaleDateString([], {month: "short", day: "numeric", year: "numeric"});

export default function StatsPage() {
  const [days, setDays] = useState(7);
  const [stats, setStats] = useState<Stats | null>(null);
  const [error, setError] = useState("");
  const [limitMin, setLimitMin] = useState(0);

  const load = useCallback(() => {
    getStats(days)
      .then((s) => {
        setStats(s);
        setError("");
      })
      .catch((e) => setError(String(e)));
  }, [days])

  useEffect(() => {
    load();
    const unlisten = listen("sessions-changed", load);
    const timer = setInterval(load, 30000);
    return () => {
      unlisten.then((f) => f());
      clearInterval(timer);
    };
  }, [load])

  useEffect(() => {
    const loadLimit = () =>
      getSetting("daily_limit_minutes")
        .then((v) => setLimitMin(Number(v) || 0))
        .catch(() => {});
      loadLimit();
      const unlisten = listen("settings-changed", loadLimit);
      return () => {
        unlisten.then((f) => f());
      };
  }, []);

  return (
    <div>
      <div className="stats-head">
        <h2>Stats</h2>
        <div className="segmented">
          {RANGES.map((r) => (
            <button
              key={r.days}
              className={days === r.days ? "active" : ""}
              onClick={() => setDays(r.days)}
            >
              {r.label}
            </button>
          ))}
        </div>
      </div>

      {error && <div className="setting-desc" style={{color: "var(--danger)"}}>{error}</div>}

      {stats && <StatsBody stats={stats} limitMin={limitMin} />}
    </div>
  );
}

function StatsBody({stats, limitMin}: {stats: Stats, limitMin: number}) {
  const allTime = stats.granularity === "month";
  const periodDays = stats.days.length;
  const showWeekDays = !allTime && periodDays <= 7;
  const rangeLabel = `previous ${periodDays} days`;

  const diff = stats.totalSecs - stats.prevTotalSecs;
  const max = Math.max(...stats.days.map((d) => d.secs), 1);
  const topMax = stats.top.length ? stats.top[0].secs || 1 : 1;
  const bucketLabel = (iso: string) => (allTime ? monthLabel(iso) : dayLabel(iso));

  return (
    <>
      <div className="stat-cards">
        <div className="stat-card">
          <div className="stat-label">Total time</div>
          <div className="stat-value">{fmt(stats.totalSecs)}</div>
          {allTime ? (
            <div className="stat-sub">
              {stats.since ? `Since ${dateLabel(stats.since)}` : "Nothing yet"}
            </div>
          ) : stats.totalSecs > 0 || stats.prevTotalSecs > 0 ? (
            <div className={`stat-sub ${diff > 0 ? "up" : diff < 0 ? "down" : ""}`}>
              {diff === 0
                ? `Same as ${rangeLabel}`
                : `${diff > 0 ? "▲" : "▼"} ${fmt(Math.abs(diff))} vs ${rangeLabel}`}
            </div>
          ) : (
            <div className="stat-sub">Nothing yet</div>
          )}
        </div>

        <div className="stat-card">
          <div className="stat-label">Sessions</div>
          <div className="stat-value">{stats.sessionCount}</div>
          <div className="stat-sub">
            {stats.sessionCount > 0
              ? `${fmt(Math.round(stats.totalSecs / stats.sessionCount))} average`
              : "-"}
          </div>
        </div>

        <div className="stat-card">
          <div className="stat-label">Longest session</div>
          <div className="stat-value">{fmt(stats.longestSecs)}</div>
        </div>

        <div className="stat-card">
          <div className="stat-label">Streak</div>
          <div className="stat-value">
            {stats.streakDays} {stats.streakDays === 1 ? "day" : "days"}
          </div>
          <div className="stat-sub">in a row</div>
        </div>

        {!allTime && (
          <div className="stat-card">
            <div className="stat-label">All time</div>
            <div className="stat-value">{fmt(stats.allTimeSecs)}</div>
          </div>
        )}
      </div>

      {limitMin > 0 && (
        <div className="goal-card">
          <div className="goal-head">
            <span>Today's playtime</span>
            <span>
              {fmt(stats.todayGameSecs)} of {fmt(limitMin * 60)}
            </span>
          </div>
          <div className="top-bar">
            <span
              className={stats.todayGameSecs >= limitMin * 60 ? "over" : ""}
              style={{
                width: `${Math.min(100, (stats.todayGameSecs / (limitMin * 60)) * 100)}%`,
              }}
            />
          </div>
        </div>
      )}

      {stats.totalSecs === 0 ? (
        <div className="empty">No sessions in this period yet.</div>
      ) : (
        <>
          <div className="chart-card">
            <div className={`chart ${stats.days.length > 30 ? "dense" : ""}`}>
              {stats.days.map((d, i) => (
                <div
                  key={d.date}
                  className="chart-col"
                  title={`${bucketLabel(d.date)}: ${fmt(d.secs)}`}
                >
                  <div className="chart-bar-wrap">
                    <div
                      className={`chart-bar ${i === stats.days.length - 1 ? "today" : ""}`}
                      style={{
                        height: d.secs ? `${Math.max(3, (d.secs / max) * 100)}%` : "0%",
                      }}
                    />
                  </div>
                  {showWeekDays && (
                    <div className="chart-label">
                      {parse(d.date).toLocaleDateString([], {weekday: "short"})}
                    </div>
                  )}
                </div>
              ))}
            </div>
            {!showWeekDays && (
              <div className="chart-axis">
                <span>{bucketLabel(stats.days[0].date)}</span>
                <span>{allTime ? "This month" : "Today"}</span>
              </div>
            )}
          </div>

          <h3 className="section-title">
            {allTime ? "Everything you've tracked" : "Most time"}
          </h3>
          <ul className="top-list">
            {stats.top.map((t) => (
              <li key={t.name} className="top-item">
                <div className="top-row">
                  <span className="top-name">{t.name}</span>
                  <span className="chip">{t.kind === "game" ? "Game" : "Timer"}</span>
                  <span className="top-meta">
                    {t.sessions} {t.sessions === 1 ? "session" : "sessions"}
                  </span>
                  <span className="top-time">{fmt(t.secs)}</span>
                </div>
                <div className="top-bar">
                  <span style={{width: `${(t.secs / topMax) * 100}%`}} />
                </div>
              </li>
            ))}
          </ul>
        </>
      )}
    </>
  );
}