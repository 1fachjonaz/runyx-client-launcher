import { useEffect, useState } from "react";
import { Copy, ExternalLink, LogOut, Plus, ShieldCheck, X } from "lucide-react";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { Face } from "../components/Face";
import { api, errText, type DeviceCode } from "../api";

export default function Accounts() {
  const L = useLauncher();
  const [code, setCode] = useState<DeviceCode | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);

  const close = () => {
    if (code) api.loginCancel();
    L.setAccountsOpen(false);
  };
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && close();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const login = async () => {
    setError("");
    setBusy(true);
    try {
      const c = await api.loginStart();
      setCode(c);
      const acc = await api.loginWait();
      await L.refreshAccounts();
      L.toast({ kind: "ok", text: t("acc.done", { n: acc.name }) });
      setCode(null);
    } catch (e) {
      const m = errText(e);
      if (m !== "Cancelled") setError(m);
      setCode(null);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && close()}>
      <div className="modal glass">
        <div className="head">
          <h2>{t("acc.title")}</h2>
          <button className="win-btn" onClick={close}><X size={16} /></button>
        </div>
        {!code && (
          <>
            {L.accounts.accounts.length === 0 && <p className="muted" style={{ margin: 0 }}>{t("acc.none")}</p>}
            {L.accounts.accounts.map((a) => {
              const active = a.uuid === L.accounts.selected;
              return (
                <div key={a.uuid} className={`acc-row ${active ? "active" : ""}`}>
                  <Face skin={a.skin} size={34} />
                  <span className="name">{a.name}</span>
                  {active ? <span className="chip update">{t("acc.active")}</span> : (
                    <button className="btn small" onClick={async () => { await api.selectAccount(a.uuid); await L.refreshAccounts(); }}>{t("acc.use")}</button>
                  )}
                  <button className="btn small ghost danger" title={t("acc.logout")} onClick={async () => { await api.logout(a.uuid); await L.refreshAccounts(); }}><LogOut size={14} /></button>
                </div>
              );
            })}
            <button className="btn primary" disabled={busy} onClick={login} style={{ justifyContent: "center" }}>
              {busy ? <span className="spinner" /> : <Plus size={16} />}{t("acc.add")}
            </button>
          </>
        )}
        {code && (
          <>
            <p style={{ margin: 0 }}>{t("acc.step1")}</p>
            <div className="code-box">{code.user_code}</div>
            <div className="inline" style={{ justifyContent: "center" }}>
              <button className="btn primary" onClick={() => api.openUrl(code.verification_uri)}><ExternalLink size={15} />{t("acc.open")}</button>
              <button className="btn" onClick={() => { navigator.clipboard.writeText(code.user_code); setCopied(true); setTimeout(() => setCopied(false), 1500); }}>
                <Copy size={15} />{copied ? t("acc.copied") : t("acc.copy")}
              </button>
            </div>
            <div className="inline muted small" style={{ justifyContent: "center" }}><span className="spinner" />{t("acc.waiting")}</div>
            <button className="btn ghost" onClick={() => api.loginCancel()}>{t("home.cancel")}</button>
          </>
        )}
        {error && <div className="toast error glass" style={{ animation: "none" }}><span className="msg">{error}</span></div>}
        <div className="inline muted small"><ShieldCheck size={14} />{t("acc.safe")}</div>
      </div>
    </div>
  );
}
