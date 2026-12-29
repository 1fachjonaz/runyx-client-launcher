// Home: the selected profile and one big Play button. Credits (daily reward) and news on the right, equipped
// cosmetics, servers and friends below.
import { useEffect, useRef, useState } from "react";
import { ArrowUpCircle, Check, ChevronDown, Download, Play, Square as StopIcon, Terminal, Wrench } from "lucide-react";
import { api, errText, type NewsEntry, clientBuild , LOADER_TITLE } from "../api";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { fmtPlaytime } from "../lib/pics";
import { UpdateBanner } from "../components/UpdateCenter";
import { CosmeticsStrip, FriendsCard, ServersCard } from "./HomeCards";


export type HomeTab = "play" | "news" | "servers" | "friends";

export default function Home({ tab }: { tab: HomeTab }) {
  if (tab === "news") return <NewsPage />;
  if (tab === "servers") return <div className="sub-ng"><ServersCard /></div>;
  if (tab === "friends") return <div className="sub-ng"><FriendsCard /><CosmeticsStrip /></div>;
  return (
    <div className="home-ng">
      <Stage />
      <div className="cards-ng">
        <CreditsBox />
        <NewsBox />
      </div>
    </div>
  );
}

function pct(p?: { bytes_done: number; bytes_total: number; files_done: number; files_total: number; step: number; steps: number }) {
  if (!p) return 0;
  const inner = p.bytes_total > 0 ? p.bytes_done / p.bytes_total : p.files_total > 0 ? p.files_done / p.files_total : 0;
  return Math.max(0, Math.min(100, Math.round(((p.step - 1 + inner) / Math.max(1, p.steps)) * 100)));
}

function Stage() {
  const L = useLauncher();
  const [menu, setMenu] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  // a click next to the menu or Escape closes it
  useEffect(() => {
    if (!menu) return;
    const key = (e: KeyboardEvent) => { if (e.key === "Escape") setMenu(false); };
    const click = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setMenu(false); };
    window.addEventListener("keydown", key);
    window.addEventListener("mousedown", click);
    return () => { window.removeEventListener("keydown", key); window.removeEventListener("mousedown", click); };
  }, [menu]);
  const [showLog, setShowLog] = useState(false);
  const prof = L.profiles.find((p) => p.id === L.selected);
  const id = prof?.id ?? L.defaultMc;
  const mc = prof?.minecraft ?? L.defaultMc;
  const build = clientBuild(L.catalog?.versions.find((x) => x.minecraft === mc));
  const st = prof?.status.status;
  const installing = L.installing.has(id);
  const running = L.running.has(id);
  const played = L.playtime[id] ?? 0;
  const lines = L.consoleLines[id] ?? [];
  const progress = L.progress[id];

  let action;
  if (installing) {
    action = <button className="play stop" onClick={() => L.cancel(id)}><StopIcon size={20} />{t("home.cancel")}</button>;
  } else if (running) {
    action = <button className="play" disabled><span className="spinner" />{t("home.running")}</button>;
  } else if (!build) {
    action = <button className="play" disabled>{t("status.unavailable")}</button>;
  } else if (!prof) {
    action = <button className="play" onClick={() => L.installDefault("mlb", mc)}><Download size={22} />{t("home.install")}</button>;
  } else if (st === "not_installed") {
    action = <button className="play" onClick={() => L.install(id)}><Download size={22} />{t("home.install")}</button>;
  } else if (st === "incomplete") {
    action = <button className="play" onClick={() => L.install(id, true)}><Wrench size={22} />{t("home.repair")}</button>;
  } else if (st === "update") {
    action = <button className="play" onClick={() => L.install(id)}><ArrowUpCircle size={22} />{t("home.update")}</button>;
  } else {
    action = <button className="play" onClick={() => L.play(id)}><Play size={22} fill="currentColor" />{t("ng.play")}</button>;
  }

  const dot = running ? "run" : st === "ready" ? "ok" : prof ? "warn" : "";
  const kind = prof?.loader_kind ?? "fabric";
  const hasClient = kind === "fabric" || kind === "quilt";  // the other loaders run without Runyx Client
  const stText = running ? t("home.running") : st === "ready" ? t("prof.st_ready") : st === "update" ? t("status.update")
    : st === "incomplete" ? t("status.incomplete") : t("status.not_installed");
  return (
    <section className="hero-ng">
      <UpdateBanner />
      <div className="eyebrow">
        <i className={`dot ${dot}`} />
        <span>{[stText, hasClient && build ? `Runyx Client ${build.version}` : "", prof?.pack ? prof.pack.name : LOADER_TITLE[kind]].filter(Boolean).join(" · ")}</span>
      </div>
      <h1 className="h-display">
        Minecraft {mc}<small>{t("ng.profile", { n: prof?.name ?? `Runyx Client ${mc}` })}</small></h1>
      <div className="actions">
        {action}
        <div ref={box} style={{ position: "relative" }}>
          <button className="btn" disabled={installing || running || L.profiles.length === 0} onClick={() => setMenu(!menu)} aria-expanded={menu}>
            {t("ng.switch")}<ChevronDown size={16} />
          </button>
          {menu && (
            <div className="switch-menu glass" style={{ position: "absolute", bottom: "calc(100% + 8px)", left: 0, minWidth: 290, zIndex: 5, background: "var(--glass-strong)" }}>
              {L.profiles.map((x) => (
                <button key={x.id} className={x.id === id ? "on" : ""} onClick={() => { L.selectProfile(x.id); setMenu(false); }}>
                  <span>{x.name}</span><small>{x.minecraft}{(x.loader_kind ?? "fabric") !== "fabric" ? ` ${LOADER_TITLE[x.loader_kind!]}` : ""}</small>{x.id === id && <Check size={15} />}
                </button>
              ))}
              <button onClick={() => { setMenu(false); L.setView("profiles"); }}><span>{t("ng.manage")}</span></button>
            </div>
          )}
        </div>
        {(running || lines.length > 0) && !installing && (
          <button className="btn ghost" onClick={() => setShowLog(!showLog)}><Terminal size={15} />{t("home.console")}</button>
        )}
      </div>
      {installing && (
        <div className="progress-ng" aria-live="polite">
          <div className="track"><div className="fill" style={{ width: `${pct(progress)}%` }} /></div>
          <div className="row"><span>{progress?.phase ?? t("status.installing")}</span><span className="num">{pct(progress)} %</span></div>
        </div>
      )}
      <div className="meta">
        <span>{played > 0 ? <><b>{fmtPlaytime(played)}</b> {t("ng.played_short")}</> : t("ng.never")}</span>
        <span><b>{((prof?.launch?.memory_mb ?? L.settings?.memory_mb ?? 4096) / 1024).toFixed(prof?.launch?.memory_mb ? 1 : 0)} GB</b> RAM</span>
      </div>
      {showLog && lines.length > 0 && <div className="console glass" style={{ marginTop: 14, maxHeight: 180 }}>{lines.slice(-60).join("\n")}</div>}
    </section>
  );
}

function CreditsBox() {
  const L = useLauncher();
  const [busy, setBusy] = useState(false);
  const me = L.me;
  const claim = async () => {
    setBusy(true);
    try {
      const r = await api.shopClaim();
      L.setMe({ ...me!, credits: r.credits, streak: r.streak, can_claim: false, next_claim: r.next_claim });
      L.toast({ kind: "ok", text: `+${r.reward + r.welcome} Credits` });
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(false);
    }
  };
  const time = (ms: number) => new Date(ms).toLocaleTimeString(L.settings?.language === "de" ? "de-DE" : "en-GB", { hour: "2-digit", minute: "2-digit" });
  return (
    <section className="box glass">
      <header><h2>{t("nav.credits")}</h2><button className="btn ghost small" onClick={() => L.setView("credits")}>{t("ng.all_credits")}</button></header>
      {!me ? <p className="t-muted" style={{ margin: 0 }}>{t("ng.login_credits")}</p> : (
        <>
          <div className="balance"><b className="num">{me.credits.toLocaleString(L.settings?.language === "de" ? "de-DE" : "en-GB")}</b><span>{t("ng.balance")}</span></div>
          <div className="streak" aria-label={t("ng.streak", { n: me.streak })}>
            {Array.from({ length: 6 }, (_, i) => <i key={i} className={i < Math.min(me.streak, 6) ? "on" : ""} />)}
          </div>
          {me.can_claim
            ? <button className="btn primary" style={{ width: "100%" }} disabled={busy} onClick={claim}>{t("ng.claim")}</button>
            : <p className="t-muted" style={{ margin: 0, fontSize: 13 }}>{t("ng.claimed", { d: time(me.next_claim) })}</p>}
        </>
      )}
    </section>
  );
}

function NewsBox() {
  const L = useLauncher();
  const [news, setNews] = useState<NewsEntry[] | null>(null);
  useEffect(() => { api.news().then(setNews).catch(() => setNews([])); }, [L.tick]);
  const fmt = (d: string) => { const x = new Date(d); return isNaN(+x) ? d : x.toLocaleDateString(L.settings?.language === "de" ? "de-DE" : "en-GB", { day: "numeric", month: "long", year: "numeric" }); };
  return (
    <section className="box glass">
      <header><h2>{t("ng.news")}</h2></header>
      {news && news.length === 0 && <p className="t-muted" style={{ margin: 0 }}>{t("home.no_news")}</p>}
      <div className="news-ng">
        {(news ?? []).slice(0, 3).map((n) => (
          <article key={n.version + n.title}>
            <time>{fmt(n.date)}</time>
            <b>{n.title}</b>
            <p>{n.lines.slice(0, 2).join(" · ")}</p>
          </article>
        ))}
      </div>
    </section>
  );
}

function NewsPage() {
  const L = useLauncher();
  const [news, setNews] = useState<NewsEntry[] | null>(null);
  useEffect(() => { api.news().then(setNews).catch(() => setNews([])); }, [L.tick]);
  const fmt = (d: string) => { const x = new Date(d); return isNaN(+x) ? d : x.toLocaleDateString(L.settings?.language === "de" ? "de-DE" : "en-GB", { day: "numeric", month: "long", year: "numeric" }); };
  return (
    <div className="news-page">
      {news && news.length === 0 && <div className="empty-ng glass">{t("home.no_news")}</div>}
      {(news ?? []).map((n) => (
        <article key={n.version + n.title} className="glass">
          <span className="t-faint" style={{ fontSize: 12.5 }}>{fmt(n.date)} · {n.version}</span>
          <h2>{n.title}</h2>
          <ul>{n.lines.map((l, i) => <li key={i}>{l}</li>)}</ul>
        </article>
      ))}
    </div>
  );
}
