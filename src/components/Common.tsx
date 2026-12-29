import type React from "react";
import { fmtBytes, type Progress, type Status } from "../api";
import { t, type Key } from "../i18n";

export function StatusChip({ status, installing, running }: { status?: Status; installing?: boolean; running?: boolean }) {
  if (running) return <span className="chip running"><span className="dot" />{t("status.running")}</span>;
  if (installing) return <span className="chip update"><span className="spinner" style={{ width: 10, height: 10 }} />{t("status.installing")}</span>;
  if (!status) return null;
  const cls = status === "ready" ? "ready" : status === "update" ? "update" : status === "incomplete" ? "incomplete" : "";
  return <span className={`chip ${cls}`}><span className="dot" />{t(`status.${status}` as Key)}</span>;
}

export function ProgressBar({ p }: { p?: Progress }) {
  const step = p?.step ?? 1;
  const steps = p?.steps ?? 6;
  const inStep = p && p.files_total > 0
    ? (p.bytes_total > 0 ? p.bytes_done / p.bytes_total : p.files_done / p.files_total)
    : 0;
  const pct = Math.min(100, Math.max(2, ((step - 1 + Math.min(1, inStep)) / steps) * 100));
  const phase = p ? t(`phase.${p.phase}` as Key) : t("phase.meta");
  return (
    <div className="progress">
      <div className="meta">
        <span><b>{phase}</b> · {step}/{steps}</span>
        <span>
          {p && p.files_total > 0 && t("progress.files", { a: p.files_done, b: p.files_total })}
          {p && p.bytes_total > 0 && ` · ${fmtBytes(p.bytes_done)} / ${fmtBytes(p.bytes_total)}`}
        </span>
      </div>
      <div className="bar"><div className="fill" style={{ width: `${pct}%` }} /></div>
    </div>
  );
}

export function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <div className={`toggle ${on ? "on" : ""}`} onClick={() => onChange(!on)} role="switch" aria-checked={on}>
      <span className="track" />
      <span>{label}</span>
    </div>
  );
}

/** Very small renderer for the news format: "## heading", "- point", "**bold**", paragraphs. */
export function NewsBody({ lines }: { lines: string[] }) {
  const out: React.ReactElement[] = [];
  let bullets: string[] = [];
  const bold = (s: string) => s.split("**").map((part, i) => (i % 2 ? <b key={i}>{part}</b> : part));
  const flush = () => {
    if (bullets.length) out.push(<ul key={`u${out.length}`}>{bullets.map((b, i) => <li key={i}>{bold(b)}</li>)}</ul>);
    bullets = [];
  };
  for (const raw of lines) {
    const line = raw.trimEnd();
    if (line.startsWith("## ")) { flush(); out.push(<h4 key={`h${out.length}`}>{line.slice(3)}</h4>); }
    else if (line.startsWith("- ")) bullets.push(line.slice(2));
    else if (line.trim() === "") flush();
    else { flush(); out.push(<p key={`p${out.length}`}>{bold(line)}</p>); }
  }
  flush();
  return <div className="md">{out}</div>;
}
