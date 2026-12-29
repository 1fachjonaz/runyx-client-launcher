import { BUILD } from "../build";
import { useEffect, useState } from "react";
import { AlertTriangle, ArrowUpCircle, CheckCircle2, Download, RefreshCw, RotateCw, ShieldCheck } from "lucide-react";
import { applyUpdate, checkForUpdate, downloadUpdate, onUpdate, updateState, type UpdateState } from "../lib/updater";
import { useLauncher } from "../store";
import { t } from "../i18n";

export function useUpdate(): UpdateState {
  const [s, setS] = useState(updateState());
  useEffect(() => onUpdate(setS), []);
  return s;
}

function mb(n: number) {
  return (n / 1048576).toFixed(1);
}

export function errorText(e?: string) {
  if (e === "network") return t("upd.err_network");
  if (e === "signature") return t("upd.err_signature");
  return t("upd.err_other", { e: e ?? "?" });
}

/** Banner on the home screen while a launcher update is found, downloading or ready. */
export function UpdateBanner() {
  const s = useUpdate();
  const L = useLauncher();
  const busyGame = L.running.size > 0;
  if (s.phase === "available" || s.phase === "downloading") {
    const pct = s.total > 0 ? Math.round((s.downloaded / s.total) * 100) : 0;
    return (
      <div className="banner hero2-update upd-banner">
        <Download size={18} color="var(--accent)" />
        <div className="grow">
          <b>{t("upd.found", { v: s.version ?? "" })}</b>
          {s.phase === "downloading" && (
            <div className="upd-bar"><i style={{ width: `${pct}%` }} /><span>{s.total ? `${mb(s.downloaded)} / ${mb(s.total)} MB` : t("upd.starting")}</span></div>
          )}
        </div>
        {s.phase === "available" && <button className="btn small" onClick={() => downloadUpdate()}>{t("upd.download")}</button>}
      </div>
    );
  }
  if (s.phase === "downloaded" || s.phase === "installing") {
    return (
      <div className="banner hero2-update upd-banner ready">
        <ShieldCheck size={18} color="var(--good)" />
        <div className="grow"><b>{t("upd.ready", { v: s.version ?? "" })}</b><small>{busyGame ? t("upd.after_game") : t("upd.ready_sub")}</small></div>
        <button className="btn small primary" disabled={busyGame || s.phase === "installing"} onClick={() => applyUpdate()}>
          {s.phase === "installing" ? <span className="spinner" /> : <RotateCw size={14} />}{t("upd.restart")}
        </button>
      </div>
    );
  }
  if (s.phase === "error" && s.version) {
    return (
      <div className="banner hero2-update upd-banner err">
        <AlertTriangle size={18} color="var(--danger)" />
        <div className="grow"><b>{t("upd.failed")}</b><small>{errorText(s.error)}</small></div>
        <button className="btn small" onClick={() => checkForUpdate().then((f) => f && downloadUpdate())}>{t("common.retry")}</button>
      </div>
    );
  }
  return null;
}

/** "Updates" card of the settings: version, last check, manual check, progress and restart. */
export function UpdateCard() {
  const s = useUpdate();
  const L = useLauncher();
  const pct = s.total > 0 ? Math.round((s.downloaded / s.total) * 100) : 0;
  let status: React.ReactNode;
  switch (s.phase) {
    case "checking": status = <><span className="spinner" />{t("upd.checking")}</>; break;
    case "none": status = <><CheckCircle2 size={15} color="var(--good)" />{t("upd.none")}</>; break;
    case "available": status = <><ArrowUpCircle size={15} color="var(--accent)" />{t("upd.found", { v: s.version ?? "" })}</>; break;
    case "downloading": status = <><Download size={15} color="var(--accent)" />{t("upd.downloading", { p: String(pct) })}</>; break;
    case "downloaded": status = <><ShieldCheck size={15} color="var(--good)" />{t("upd.ready", { v: s.version ?? "" })}</>; break;
    case "installing": status = <><span className="spinner" />{t("upd.installing")}</>; break;
    case "error": status = <><AlertTriangle size={15} color="var(--danger)" />{errorText(s.error)}</>; break;
    default: status = <>{t("upd.idle")}</>;
  }
  return (
    <div className="upd-card">
      <div className="upd-row">
        <div className="upd-ver"><span>{t("upd.current")}</span><b>v{L.info?.version ?? "?"} · Build {BUILD}</b></div>
        <div className="upd-status">{status}</div>
      </div>
      {s.phase === "downloading" && <div className="upd-bar big"><i style={{ width: `${pct}%` }} /></div>}
      {s.notes && (s.phase === "available" || s.phase === "downloaded" || s.phase === "downloading") && (
        <pre className="upd-notes">{s.notes}</pre>
      )}
      <div className="upd-actions">
        <button className="btn small" disabled={s.phase === "checking" || s.phase === "downloading" || s.phase === "installing"}
          onClick={() => checkForUpdate().then((f) => f && downloadUpdate())}>
          <RefreshCw size={14} />{t("upd.check_now")}
        </button>
        {s.phase === "downloaded" && (
          <button className="btn small primary" disabled={L.running.size > 0} onClick={() => applyUpdate()}><RotateCw size={14} />{t("upd.restart")}</button>
        )}
        {s.checkedAt && <small className="upd-when">{t("upd.checked", { t: new Date(s.checkedAt).toLocaleTimeString() })}</small>}
      </div>
    </div>
  );
}
