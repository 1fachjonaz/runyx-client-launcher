// Credits: balance, daily reward, history (from the server, never computed here) and the creator code.
import { useCallback, useEffect, useState } from "react";
import { Coins } from "lucide-react";
import { api, errText, type CreatorMe, type CreditEntry } from "../api";
import type { Key } from "../i18n";
import { useLauncher } from "../store";
import { t } from "../i18n";

export default function Credits() {
  const L = useLauncher();
  const logged = !!L.accounts.selected;
  const [hist, setHist] = useState<CreditEntry[] | null>(null);
  const [creator, setCreator] = useState<CreatorMe | null>(null);
  const [err, setErr] = useState("");
  const [names, setNames] = useState<Record<string, string>>({});
  const loc = L.settings?.language === "de" ? "de-DE" : "en-GB";

  const load = useCallback(async () => {
    if (!logged) return;
    setErr("");
    try {
      const [h, c] = await Promise.all([api.creditHistory(), api.creatorMe()]);
      setHist(h.entries);
      setCreator(c);
    } catch (e) {
      const s = errText(e);
      // the server without the Next Generation update does not know these calls yet
      setErr(/not found/i.test(s) ? t("cr.server_old") : s);
      setHist([]);
    }
  }, [logged]);
  useEffect(() => { load(); }, [load, L.tick]);
  useEffect(() => {
    api.shopInfo().then((s) => setNames(Object.fromEntries(s.cosmetics.map((c) => [c.id, c.name])))).catch(() => {});
  }, []);

  const claim = async () => {
    try {
      const r = await api.shopClaim();
      if (L.me) L.setMe({ ...L.me, credits: r.credits, streak: r.streak, can_claim: false, next_claim: r.next_claim });
      L.toast({ kind: "ok", text: `+${r.reward + r.welcome} Credits` });
      load();
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    }
  };

  if (!logged) {
    return (
      <div>
        <div className="page-head"><div><h1 className="h-display">{t("cr.title")}</h1><p>{t("cr.lead")}</p></div></div>
        <div className="empty-ng glass"><b>{t("cr.login")}</b><button className="btn primary" style={{ marginTop: 12 }} onClick={() => L.setAccountsOpen(true)}>{t("acc.add")}</button></div>
      </div>
    );
  }

  const when = (ms: number) => new Date(ms).toLocaleString(loc, { day: "numeric", month: "short", hour: "2-digit", minute: "2-digit" });
  const item = (id?: string) => {
    if (!id) return "";
    if (names[id]) return names[id];
    const emote = t(`emote.${id}` as Key);
    return emote !== `emote.${id}` ? emote : id.replace(/^c:|^cape:/, "").replace(/_/g, " ");
  };
  const what = (e: CreditEntry) =>
    e.r === "daily" ? t("cr.r_daily", { s: e.s ?? "" })
      : e.r === "welcome" ? t("cr.r_welcome")
      : e.r === "buy" ? t("cr.r_buy", { i: item(e.i) })
      : e.r === "creator" ? t("cr.r_creator", { i: item(e.i) })
      : e.r;

  return (
    <div>
      <div className="page-head"><div><h1 className="h-display">{t("cr.title")}</h1><p>{t("cr.lead")}</p></div></div>
      <div className="credits-ng">
        <section className="box glass">
          <header><h2>{t("cr.history")}</h2></header>
          {err && <p className="note err">{err}</p>}
          {hist && hist.length === 0 && !err && <div className="empty-ng"><b>{t("cr.empty")}</b>{t("cr.empty2")}</div>}
          {hist && hist.length > 0 && (
            <table className="hist">
              <thead><tr><th>{t("cr.h_when")}</th><th>{t("cr.h_what")}</th><th style={{ textAlign: "right" }}>{t("cr.h_amount")}</th><th style={{ textAlign: "right" }}>{t("cr.h_balance")}</th></tr></thead>
              <tbody>
                {hist.map((e, i) => (
                  <tr key={i}>
                    <td className="t-muted">{when(e.t)}</td>
                    <td>{what(e)}</td>
                    <td className={`amt ${e.a >= 0 ? "plus" : "minus"}`}>{e.a >= 0 ? "+" : ""}{e.a.toLocaleString(loc)}</td>
                    <td className="bal">{e.b.toLocaleString(loc)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
        <div className="side-col">
          <section className="box glass">
            <div className="balance"><Coins size={26} color="var(--gold)" /><b className="num">{(L.me?.credits ?? 0).toLocaleString(loc)}</b><span>{t("ng.balance")}</span></div>
            <div style={{ marginTop: 14 }}>
              {L.me?.can_claim
                ? <button className="btn primary" style={{ width: "100%" }} onClick={claim}>{t("ng.claim")}</button>
                : L.me && <p className="t-muted" style={{ margin: 0, fontSize: 13 }}>{t("ng.claimed", { d: new Date(L.me.next_claim).toLocaleTimeString(loc, { hour: "2-digit", minute: "2-digit" }) })}</p>}
            </div>
          </section>
          <CreatorBox me={creator} loc={loc} onChange={load} />
          <section className="box glass">
            <header><h2>{t("cr.earn")}</h2></header>
            <ul className="earn">
              <li><span>{t("cr.earn_daily")}</span><b>{t("cr.earn_daily_v")}</b></li>
              <li><span>{t("cr.earn_welcome")}</span><b>{t("cr.earn_welcome_v")}</b></li>
              <li><span>{t("cr.earn_events")}</span><b>{t("cr.earn_events_v")}</b></li>
            </ul>
          </section>
        </div>
      </div>
    </div>
  );
}

function CreatorBox({ me, loc, onChange }: { me: CreatorMe | null; loc: string; onChange: () => void }) {
  const [code, setCode] = useState("");
  const [msg, setMsg] = useState<{ kind: "ok" | "err"; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const date = (ms: number) => new Date(ms).toLocaleDateString(loc, { day: "numeric", month: "long" });
  const locked = !!(me?.change_after && me.change_after > Date.now());

  const submit = async (value: string) => {
    setBusy(true);
    setMsg(null);
    try {
      const r = await api.creatorSet(value);
      setMsg(r.code ? { kind: "ok", text: t("cr.code_ok", { c: r.code }) } : null);
      setCode("");
      onChange();
    } catch (e) {
      const s = errText(e);
      setMsg({
        kind: "err",
        text: /unknown code/.test(s) ? t("cr.code_unknown")
          : /own code/.test(s) ? t("cr.code_own")
          : /changed later/.test(s) && me?.change_after ? t("cr.code_wait", { d: date(me.change_after) })
          : s,
      });
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="box glass">
      <header><h2>{t("cr.code")}</h2></header>
      <p className="t-muted" style={{ margin: "0 0 12px", fontSize: 13 }}>{t("cr.code_lead")}</p>
      {me?.supporting && (
        <p style={{ margin: "0 0 12px", fontSize: 13.5 }}>
          {t("cr.code_now", { c: me.supporting })}{" "}
          {locked && me.change_after ? <span className="t-faint">{t("cr.code_change", { d: date(me.change_after) })}</span>
            : <button className="btn ghost small" disabled={busy} onClick={() => submit("")}>{t("cr.code_remove")}</button>}
        </p>
      )}
      {!locked && (
        <form className="code-row" onSubmit={(e) => { e.preventDefault(); if (code.trim()) submit(code.trim()); }}>
          <input className="input" value={code} maxLength={16} placeholder={t("cr.code_ph")} aria-label={t("cr.code")}
            onChange={(e) => setCode(e.target.value.replace(/[^a-zA-Z0-9]/g, ""))} />
          <button className="btn" disabled={busy || code.trim().length < 3}>{t("cr.code_set")}</button>
        </form>
      )}
      {msg && <p className={`note ${msg.kind}`} role="status">{msg.text}</p>}
    </section>
  );
}
