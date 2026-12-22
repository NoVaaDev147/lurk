import { useEffect, useState } from "react";
import { getSetting, setSetting } from "./api";

const IDLE_OPTIONS = [
  {value: "0", label: "Off"},
  {value: "5", label: "5 minutes"},
  {value: "10", label: "10 minutes"},
  {value: "15", label: "15 minutes"},
  {value: "30", label: "30 minutes"},
  {value: "60", label: "1 hour"},
  {value: "120", label: "2 hours"},
];

const BREAK_OPTIONS = [
  {value: "0", label: "Off"},
  {value: "30", label: "Every 30 minutes"},
  {value: "45", label: "Every 45 minutes"},
  {value: "60", label: "Every hour"},
  {value: "90", label: "Every 90 minutes"},
  {value: "120", label: "Every 2 hours"},
  {value: "180", label: "Every 3 hours"},
];

const GOAL_OPTIONS = [
  {value: "0", label: "Off"},
  {value: "60", label: "Every hour"},
  {value: "120", label: "Every 2 hours"},
  {value: "180", label: "Every 3 hours"},
  {value: "240", label: "Every 4 hours"},
  {value: "360", label: "Every 6 hours"},
  {value: "480", label: "Every 8 hours"},
];

function Select({
  value,
  options,
  onChange,
}: {
  value: string;
  options: {value: string; label: string}[];
  onChange: (v: string) => void;
}) {
  return (
    <select className="input" value={value} onChange={(e) => onChange(e.target.value)}>
      {options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

export default function SessionSettings() {
  const [idle, setIdle] = useState("30");
  const [manual, setManual] = useState(false);
  const [breaks, setBreaks] = useState("0");
  const [goal, setGoal] = useState("0");

  useEffect(() => {
    getSetting("idle_minutes").then((v) => v && setIdle(v)).catch(() => {});
    getSetting("idle_manual").then((v) => setManual(v === "true")).catch(() => {});
    getSetting("break_minutes").then((v) => v && setBreaks(v)).catch(() => {});
    getSetting("daily_limit_minutes").then((v) => v && setGoal(v)).catch(() => {});
  }, []);

  return (
    <section className="settings-section">
      <h3 className="section-title">Sessions</h3>

      <div className="setting-row">
        <div>
          <div className="setting-name">Stop sessions when idle</div>
          <div className="setting-desc">
            Counts keyboard, mouse and Xbox-style controller activity. The session ends at the
            moment you stopped, and also when your PC goes to sleep.
          </div>
        </div>
        <Select 
          value={idle}
          options={IDLE_OPTIONS}
          onChange={(v) => {
            setIdle(v);
            setSetting("idle_minutes", v);
          }}
        />
      </div>

      {idle !== "0" && (
        <div className="setting-row">
          <div>
            <div className="setting-name">Apply to manual timers too</div>
            <div className="setting-desc">
              Off by default, since you start and stop those yourself
            </div>
          </div>
          <button
            className={`switch ${manual ? "on" : ""}`}
            role="switch"
            aria-checked={manual}
            onClick={() => {
              setManual(!manual);
              setSetting("idle_manual", String(!manual));
            }}
          >
            <span />
          </button>
        </div>
      )}

      <div className="setting-row">
        <div>
          <div className="setting-name">Break reminder</div>
          <div className="setting-desc">
            A nudge while a session keeps running, repeated at each interval
          </div>
        </div>
        <Select
          value={breaks}
          options={BREAK_OPTIONS}
          onChange={(v) => {
            setBreaks(v);
            setSetting("break_minutes", v);
          }}
        />
      </div>

      <div className="setting-row">
        <div>
          <div className="setting-name">Daily playtime goal</div>
          <div className="setting-desc">
            Get a notification when your game time for the day reaches this. Shown on the Stats page too
          </div>
        </div>
        <Select 
          value={goal}
          options={GOAL_OPTIONS}
          onChange={(v) => {
            setGoal(v);
            setSetting("daily_limit_minutes", v);
          }}
        />
      </div>
    </section>
  );
}