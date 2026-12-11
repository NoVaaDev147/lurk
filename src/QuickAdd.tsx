import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Check, Plus } from "lucide-react";
import { useTheme } from "./theme";

export default function QuickAdd() {
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const [done, setDone] = useState(false);
  const [epoch, setEpoch] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const shownAt = useRef(0);
  useTheme(epoch);

  useEffect(() => {
    const subs = [
      listen("quickadd-shown", () => {
        shownAt.current = Date.now();
        setText("");
        setError("");
        setDone(false);
        setEpoch((e) => e + 1);
        setTimeout(() => input.current?.focus(), 30);
      }),

      getCurrentWindow().onFocusChanged(({payload: focused}) => {
        if (!focused && Date.now() - shownAt.current > 400) {
          invoke("hide_quick_add");
        } 
      }),
    ];
    return () => {
      subs.forEach((s) => s.then((f) => f()));
    };
  }, []);

  async function submit() {
    const value = text.trim();
    if (!value || done) return;
    try {
      await invoke("quick_add_task", {text: value});
      setError("");
      setDone(true);
      setTimeout(() => invoke("hide_quick_add"), 450);
    } catch (e) {
      setError(String(e));
    }
  }

  return (
    <div className="quickadd">
      <div className={`quickadd-card ${done ? "done" : ""}`}>
        <div className="quickadd-row">
          {done ? <Check size={20} /> : <Plus size={20} />}
          <input
            ref={input}
            className="quickadd-input"
            autoFocus
            value={text}
            placeholder="Add a task..."
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") submit();
              if (e.key === "Escape") invoke("hide_quick_add");
            }}
          />
        </div>
        <div className={`quickadd-hint ${error ? "error" : ""}`}>
          {done
            ? "Added ✔"
            : error || "Enter to add • Esc to close • end with @today or @tomorrow for a due date"}
        </div>
      </div>
    </div>
  );
}