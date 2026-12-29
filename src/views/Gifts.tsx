import { Coins, Gift, Sparkles, Clock, Check } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errText } from "../api";
import { pic } from "../lib/pics";
import { useLauncher } from "../store";
import { t } from "../i18n";
import boxBody from "../assets/gift-body.webp";
import boxLid from "../assets/gift-lid.webp";

// Mystery Gifts: one gift per day. The server draws and saves the reward; the launcher only shows it.
type Reward =
  | { kind: "credits"; amount: number }
  | { kind: "item"; id: string; type: "emote" | "cosmetic"; name: string; slot: string; item: string; rarity: string | null };
type Status = { enabled: boolean; from: number; available: boolean; next_at?: number; last?: (Reward & { at: number }) | null };
type OpenResult = { ok: boolean; reward: Reward; credits: number; next_at: number; owned: string[] };

function emoteName(id: string) {
  return id.split("_").map((w) => w[0].toUpperCase() + w.slice(1)).join(" ");
}
function rewardTitle(r: Reward) {
  return r.kind === "credits" ? t("gift.got_credits", { n: r.amount }) : t("gift.got_item", { n: r.type === "emote" ? emoteName(r.id) : r.name });
}
function left(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = s % 60;
  return `${h}:${String(m).padStart(2, "0")}:${String(sec).padStart(2, "0")}`;
}

function RewardArt({ r }: { r: Reward }) {
  if (r.kind === "credits") return <div className="gift-art credits"><Coins size={54} strokeWidth={1.6} /></div>;
  const src = r.type === "cosmetic" ? pic({ slot: r.slot as never, item: r.item }) : undefined;
  return (
    <div className={`gift-art item ${r.rarity ?? ""}`}>
      {src ? <img src={src} alt="" draggable={false} /> : <Sparkles size={50} strokeWidth={1.6} />}
    </div>
  );
}

export default function Gifts() {
  const L = useLauncher();
  const logged = !!L.accounts.selected;
  const [st, setSt] = useState<Status | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [phase, setPhase] = useState<"idle" | "shaking" | "burst" | "shown">("idle");
  const [won, setWon] = useState<Reward | null>(null);
  const [now, setNow] = useState(Date.now());

  const load = useCallback(async () => {
    if (!logged) return;
    try { setSt(await api.sync<Status>("gift_status")); setErr(null); } catch (e) { setErr(errText(e)); }
  }, [logged]);
  useEffect(() => { load(); }, [load]);
  useEffect(() => { const id = setInterval(() => setNow(Date.now()), 1000); return () => clearInterval(id); }, []);
  // a new day (or the start of gifts): refresh once when that moment comes. Only once per moment, so a PC clock that runs
  // ahead of the server can not make the view ask again every second.
  const asked = useRef(0);
  useEffect(() => {
    const due = st?.enabled ? st.next_at : st?.from;
    if (due && now >= due && asked.current !== due) { asked.current = due; load(); }
  }, [now, st, load]);

  const open = async () => {
    if (phase !== "idle") return;
    setErr(null);
    setPhase("shaking");
    const started = Date.now();
    try {
      const r = await api.sync<OpenResult>("gift");
      // let the box shake for at least a moment, then burst
      await new Promise((res) => setTimeout(res, Math.max(0, 1300 - (Date.now() - started))));
      setWon(r.reward);
      setPhase("burst");
      if (L.me) L.setMe({ ...L.me, credits: r.credits, owned: r.owned ?? L.me.owned });
      setTimeout(() => setPhase("shown"), 650);
      setSt((s) => (s ? { ...s, available: false, next_at: r.next_at, last: { ...r.reward, at: Date.now() } } : s));
    } catch (e) {
      setPhase("idle");
      setErr(t("gift.error", { e: errText(e) }));
      load();
    }
  };

  let stage;
  if (!logged) stage = <p className="gift-note">{t("gift.login")}</p>;
  else if (!st && !err) stage = <div className="gift-box-wrap"><span className="spinner" /></div>;
  else if (st && !st.enabled) stage = <p className="gift-note"><Clock size={16} />{t("gift.soon")}</p>;
  else if (phase === "burst" || phase === "shown" ? won : null) {
    stage = (
      <div className={`gift-reveal ${phase}`} role="status" aria-live="polite">
        <div className="gift-rays" aria-hidden="true" />
        {won && <RewardArt r={won} />}
        <h2>{won && rewardTitle(won)}</h2>
        {won?.kind === "item" && <span className="gift-kind">{won.type === "emote" ? t("gift.kind_emote") : t("gift.kind_cosmetic")}{won.rarity ? ` · ${won.rarity}` : ""}</span>}
        <p className="gift-saved"><Check size={15} />{t("gift.saved")}</p>
        {won?.kind === "item" && <p className="gift-hint">{t("gift.equip")}</p>}
        {L.me && <p className="gift-hint">{t("gift.balance", { n: L.me.credits.toLocaleString(L.settings?.language === "de" ? "de-DE" : "en-GB") })}</p>}
      </div>
    );
  } else if (st?.available) {
    stage = (
      <div className="gift-box-wrap">
        <button className={`gift-box ${phase}`} onClick={open} disabled={phase !== "idle"} aria-label={t("gift.open")}>
          <img className="body" src={boxBody} alt="" draggable={false} /><span className="beam" /><img className="lid" src={boxLid} alt="" draggable={false} />
        </button>
        <b className="gift-ready">{t("gift.ready")}</b>
        <button className="btn primary" onClick={open} disabled={phase !== "idle"}>{phase === "idle" ? t("gift.open") : t("gift.opening")}</button>
      </div>
    );
  } else if (st) {
    stage = (
      <div className="gift-box-wrap done">
        {st.last ? <RewardArt r={st.last} /> : <div className="gift-art"><Gift size={50} /></div>}
        <b className="gift-ready">{t("gift.done")}{st.last ? ` · ${rewardTitle(st.last)}` : ""}</b>
        {st.next_at ? <span className="gift-next"><Clock size={15} />{t("gift.next", { t: left(st.next_at - now) })}</span> : null}
      </div>
    );
  }

  return (
    <div className="view gifts">
      <h1>{t("gift.title")}</h1>
      <p className="lead">{t("gift.sub")}</p>
      <div className="gift-layout">
        <section className="gift-stage glass">
          {stage}
          {err && <p className="gift-err" role="alert">{err}</p>}
        </section>
        <aside className="gift-info glass">
          <h3>{t("gift.possible")}</h3>
          <ul>
            <li><Coins size={16} />{t("gift.p_credits")}</li>
            <li><Sparkles size={16} />{t("gift.p_item")}</li>
            <li><Clock size={16} />{t("gift.p_rule")}</li>
          </ul>
        </aside>
      </div>
    </div>
  );
}
