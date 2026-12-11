import { useEffect, useState } from "react";
import { Bell } from "lucide-react";
import { getSetting, setSetting, sendTestReminder } from "./api";
import { toast } from "./toast";

function Switch({on, onChange}: {on: boolean; onChange: (v: boolean) => void}) {
  return (
    <button
      className={`switch ${on ? "on" : ""}`}
      role="switch"
      aria-checked={on}
      onClick={() => onChange(!on)}
    >
      <span />
    </button>
  );
}

export default function NotificationsSection() {
  const [daily, setDaily] = useState(true);
  const [time, setTime] = useState("09:00");
  const [summaries, setSummaries] = useState(true);

  useEffect(() => {
    getSetting("reminders_enabled")
      .then((v) => setDaily(v !== "false"))
      .catch(() => {});
    getSetting("reminder_time")
      .then((v) => {
        if (v) setTime(v);
      })
      .catch(() => {});
    getSetting("session_notifications")
      .then((v) => setSummaries(v !== "false"))
      .catch(() => {});
  }, []);

  function toggleDaily(v: boolean) {
    setDaily(v);
    setSetting("reminders_enabled", String(v));
  }

  function changeTime(v: string) {
    setTime(v);
    if (v) setSetting("reminder_time", v);
  }

  function toggleSummaries(v: boolean) {
    setSummaries(v);
    setSetting("session_notifications", String(v));
  }

  async function test() {
    try {
      await sendTestReminder();
      toast("Test reminder sent. Check your notifications.", "success");
    } catch (e) {
      toast("Couldn't send it: " + String(e), "error");
    }
  }

  return (
    <section className="settings-section">
      <h3 className="section-title">Notifications</h3>

      <div className="setting-row">
        <div>
          <div className="setting-name">Daily task reminder</div>
          <div className="setting-desc">
            One notification a day listing tasks that are due today or overdue
          </div>
        </div>
        <Switch on={daily} onChange={toggleDaily} />
      </div>

      {daily && (
        <div className="setting-row">
          <div>
            <div className="setting-name">Reminder time</div>
            <div className="setting-desc">Sent once Lurk is running after this time</div>
          </div>
          <div className="row">
            <input
              className="input"
              type="time"
              value={time}
              onChange={(e) => changeTime(e.target.value)}
            />
            <button className="btn" onClick={test}>
              <Bell size={16} /> Send a test
            </button>
          </div>
        </div>
      )}

      <div className="setting-row">
        <div>
          <div className="setting-name">Session summaries</div>
          <div className="setting-desc">
            When a game session ends while Lurk is hidden, show how long you played
          </div>
        </div>
        <Switch on={summaries} onChange={toggleSummaries} />
      </div>
    </section>
  );
}