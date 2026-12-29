import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Copy, Wrench } from "lucide-react";
import { toast } from "./toast";

export default function DiagnosticsSection() {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");

  useEffect(() => {
    if (!open) return;
    const load = () =>
      invoke<string>("detection_report")
        .then(setText)
        .catch((e) => setText(String(e)));
    load();
    const timer = setInterval(load, 2000);
    return () => clearInterval(timer);
  }, [open]);

  async function copy() {
    try {
      await navigator.clipboard.writeText(text);
      toast("Copied to your clipboard", "success");
    } catch {
      toast("Couldn't copy. Select the text and press Ctrl+C instead.", "error");
    }
  }

  return (
    <section className="settings-section">
      <h3 className="section-title">Diagnostics</h3>

      <div className="setting-row">
        <div>
          <div className="setting-name">Game detection status</div>
          <div className="setting-desc">
            Shows what Lurk's detector sees right now. Handy when a session doesn't start or
            stop when you expect
          </div>
        </div>
        <div className="row">
          {open && (
            <button className="btn" onClick={copy}>
              <Copy size={16} /> Copy
            </button>
          )}
          <button className="btn" onClick={() => setOpen(!open)}>
            <Wrench size={16} /> {open ? "Hide" : "Show"}
          </button>
        </div>
      </div>

      {open && <pre className="diag">{text}</pre>}
    </section>
  );
}