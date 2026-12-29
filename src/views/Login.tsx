import { useState } from "react";
import { Copy, ExternalLink, LogIn, ShieldCheck } from "lucide-react";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { RunyxMark } from "../components/Logo";
import { api, errText, type DeviceCode } from "../api";

/** First screen when no account is logged in yet: Microsoft login with a device code. */
export default function Login({ onSkip }: { onSkip: () => void }) {
  const L = useLauncher();
  const [code, setCode] = useState<DeviceCode | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);

  const login = async () => {
    setError("");
    setBusy(true);
    try {
      const c = await api.loginStart();
      setCode(c);
      const acc = await api.loginWait();
      await L.refreshAccounts();
      L.toast({ kind: "ok", text: t("acc.done", { n: acc.name }) });
    } catch (e) {
      const m = errText(e);
      if (m !== "Cancelled") setError(m);
      setCode(null);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="login-screen">
      <div className="login-card">
        <RunyxMark size={72} />
        <h1 className="h-display">{t("login.welcome")}</h1>
        <p className="muted">{t("login.sub")}</p>
        {!code && (
          <button className="play" disabled={busy} onClick={login}>
            {busy ? <span className="spinner" /> : <LogIn size={18} />}{t("login.button")}
          </button>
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
        {error && <div className="login-error">{error}</div>}
        <div className="inline muted small" style={{ justifyContent: "center" }}><ShieldCheck size={14} />{t("acc.safe")}</div>
        {!code && <button className="link-btn" onClick={onSkip}>{t("login.skip")}</button>}
      </div>
    </div>
  );
}
