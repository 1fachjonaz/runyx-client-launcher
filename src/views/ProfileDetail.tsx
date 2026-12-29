// One profile, fully managed: header with Play and actions, tabs for mods, resource packs, shaders, worlds,
// screenshots, settings and the game output. Mods, packs and shaders are installed from Modrinth into the
// profile's own folder.
import { useCallback, useEffect, useMemo, useState } from "react";
import {
  ArrowLeft, ArrowUpCircle, ChevronDown, Copy, Download, FolderOpen, Globe, Image as ImageIcon, Package, Pencil,
  Play, Plus, Search, Trash2, Wrench, X,
} from "lucide-react";
import backdropUrl from "../assets/backdrop.webp";
import { api, errText, fmtBytes, type ContentKind, type InstalledMod, type InstalledPack, type ModHit, type ProfileView, type Screenshot, type World, LOADER_TITLE, type LoaderKind } from "../api";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { fmtPlaytime } from "../lib/pics";
import { LaunchForm } from "./Profiles";

type Tab = "mods" | "resourcepack" | "shader" | "worlds" | "screenshots" | "settings" | "console";

/** Files the launcher puts into every profile. */
const ownName = (f: string) => /^fabric-api/i.test(f) ? "Fabric API" : /^runyx-performance/i.test(f) ? "Runyx Performance" : "Runyx Client";

export default function ProfileDetail({ p, onBack, onEdit, onDup, onDel }: {
  p: ProfileView; onBack: () => void; onEdit: () => void; onDup: () => void; onDel: () => void;
}) {
  const L = useLauncher();
  const [tab, setTab] = useState<Tab>(p.loader_kind === "vanilla" ? "resourcepack" : "mods");
  const [menu, setMenu] = useState(false);
  const [modCount, setModCount] = useState<number | null>(null);
  const st = p.status.status;
  const busy = L.installing.has(p.id) || L.running.has(p.id);
  const played = L.playtime[p.id] ?? 0;
  const kind = p.loader_kind ?? "fabric";
  const loader = p.loader ?? L.catalog?.versions.find((v) => v.minecraft === p.minecraft)?.loader ?? "";

  const main = L.running.has(p.id) ? <button className="play" disabled><span className="spinner" />{t("home.running")}</button>
    : L.installing.has(p.id) ? <button className="play stop" onClick={() => L.cancel(p.id)}>{t("home.cancel")}</button>
    : st === "ready" ? <button className="play" onClick={() => { L.selectProfile(p.id); L.play(p.id); }}><Play size={20} fill="currentColor" />{t("ng.play")}</button>
    : st === "update" ? <button className="play" onClick={() => L.install(p.id)}><ArrowUpCircle size={20} />{t("home.update")}</button>
    : st === "incomplete" ? <button className="play" onClick={() => L.install(p.id, true)}><Wrench size={20} />{t("home.repair")}</button>
    : st === "unavailable" ? <button className="play" disabled>{t("prof.st_unavailable")}</button>
    : <button className="play" onClick={() => L.install(p.id)}><Download size={20} />{t("home.install")}</button>;

  const TABS_ALL: { id: Tab; label: string; count?: number | null }[] = [
    { id: "mods", label: t("pd.mods"), count: modCount },
    { id: "resourcepack", label: t("pd.packs") },
    { id: "shader", label: t("pd.shaders") },
    { id: "worlds", label: t("pd.worlds") },
    { id: "screenshots", label: t("pd.screenshots") },
    { id: "settings", label: t("pd.settings") },
    { id: "console", label: t("pd.console") },
  ];
  // Vanilla has no mods; the first tab is then the resource packs
  const TABS = TABS_ALL.filter((x) => kind !== "vanilla" || (x.id !== "mods" && x.id !== "shader"));

  return (
    <div className="pd">
      <button className="btn ghost small back" onClick={onBack}><ArrowLeft size={16} />{t("prof.title")}</button>
      <header className="pd-head glass">
        <div className="pd-bg" style={{ backgroundImage: `url(${backdropUrl})` }} aria-hidden="true" />
        <div className={`pd-icon c${p.color % 8}`}><span>{p.minecraft}</span></div>
        <div className="pd-title">
          <h1 className="h-title">{p.name}</h1>
          <p>Minecraft {p.minecraft}{kind === "vanilla" ? " · Vanilla" : loader ? ` · ${LOADER_TITLE[kind]} ${loader}` : ""} · {played > 0 ? t("ng.played", { t: fmtPlaytime(played) }) : t("ng.never")}{p.pack ? ` · ${p.pack.name} ${p.pack.version}` : ""}</p>
        </div>
        <div className="pd-actions">
          <div style={{ position: "relative" }}>
            <button className="btn" onClick={() => setMenu(!menu)} aria-expanded={menu}>{t("pd.actions")}<ChevronDown size={15} /></button>
            {menu && (
              <div className="switch-menu glass pd-menu" onMouseLeave={() => setMenu(false)}>
                <button onClick={() => { setMenu(false); onEdit(); }}><span><Pencil size={14} /> {t("prof.edit")}</span></button>
                <button disabled={busy} onClick={() => { setMenu(false); onDup(); }}><span><Copy size={14} /> {t("prof.duplicate")}</span></button>
                <button onClick={() => { setMenu(false); api.profileFolder(p.id); }}><span><FolderOpen size={14} /> {t("prof.folder")}</span></button>
                {st !== "not_installed" && <button disabled={busy} onClick={() => { setMenu(false); L.install(p.id, true); }}><span><Wrench size={14} /> {t("home.repair")}</span></button>}
                <button disabled={busy} onClick={() => { setMenu(false); onDel(); }}><span className="t-danger"><Trash2 size={14} /> {t("prof.delete2")}</span></button>
              </div>
            )}
          </div>
          {main}
        </div>
      </header>
      {(kind === "quilt" || kind === "neoforge") && <p className="note warn">{LOADER_TITLE[kind]}: There might be bugs.</p>}
      {(kind === "vanilla" || kind === "forge" || kind === "neoforge") && <p className="note">{t(kind === "vanilla" ? "ld.vanilla" : "ld.noclient", { l: LOADER_TITLE[kind] })}</p>}
      <nav className="pd-tabs glass" role="tablist">
        {TABS.map((x) => (
          <button key={x.id} role="tab" aria-selected={tab === x.id} onClick={() => setTab(x.id)}>
            {x.label}{x.count != null && <small>{x.count}</small>}
          </button>
        ))}
      </nav>
      {tab === "mods" && <ModsTab p={p} onCount={setModCount} />}
      {(tab === "resourcepack" || tab === "shader") && <PacksTab key={tab} p={p} kind={tab} />}
      {tab === "worlds" && <WorldsTab p={p} />}
      {tab === "screenshots" && <ShotsTab p={p} />}
      {tab === "settings" && <><PerformanceBox p={p} busy={busy} /><div className="glass box"><LaunchForm p={p} /></div></>}
      {tab === "console" && (
        <div className="console glass pd-console">{(L.consoleLines[p.id] ?? []).length ? (L.consoleLines[p.id] ?? []).slice(-300).join("\n") : t("pd.console_empty")}</div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------- Runyx Performance

function PerformanceBox({ p, busy }: { p: ProfileView; busy: boolean }) {
  const L = useLauncher();
  const [saving, setSaving] = useState(false);
  const s = p.perf;
  if (!s) return null;
  const on = p.performance === true;
  const toggle = async () => {
    setSaving(true);
    try {
      await api.profileSetPerformance(p.id, !on);
      await L.refresh();
      // switching on needs the file; a profile that was never installed gets it with its first installation
      if (!on && p.status.status !== "not_installed") L.install(p.id);
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setSaving(false);
    }
  };
  const text = s.state === "unavailable" ? t("perf.unavailable", { mc: p.minecraft })
    : s.state === "off" ? t(p.performance == null ? "perf.old" : "perf.off")
    : s.state === "active" ? t("perf.active", { v: s.version ?? "" })
    : s.state === "missing" ? t("perf.missing")
    : t("perf.pending");
  return (
    <div className="glass box perf-box">
      <div>
        <h3 className="h-sub">Runyx Performance</h3>
        <p className={s.state === "missing" ? "t-danger" : "t-faint"}>{text}</p>
      </div>
      <label className="switch-ng" title={on ? t("pd.disable") : t("pd.enable")}>
        <input type="checkbox" checked={on} disabled={busy || saving || (s.state === "unavailable" && !on)} onChange={toggle} aria-label="Runyx Performance" />
        <span />
      </label>
    </div>
  );
}

// ---------------------------------------------------------------- browse Modrinth

function Browse({ kind, mc, installed, onInstall, onClose, loader = "fabric" }: {
  loader?: LoaderKind;
  kind: "mod" | ContentKind; mc: string; installed: Set<string>; onInstall: (h: ModHit) => Promise<void>; onClose: () => void;
}) {
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<ModHit[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    const id = setTimeout(async () => {
      setErr("");
      try {
        const page = kind === "mod" ? await api.modsSearch(q, mc, 0, "", loader) : await api.contentSearch(kind, q, mc);
        if (alive) setHits(page.hits);
      } catch (e) {
        if (alive) { setErr(errText(e)); setHits([]); }
      }
    }, 300);
    return () => { alive = false; clearTimeout(id); };
  }, [q, kind, mc, loader]);
  return (
    <div className="browse glass">
      <div className="browse-top">
        <div className="search-ng"><Search size={16} /><input className="input" autoFocus value={q} placeholder={t(`pd.search_${kind}` as never)} onChange={(e) => setQ(e.target.value)} /></div>
        <span className="t-faint" style={{ fontSize: 12.5 }}>Modrinth · Minecraft {mc}</span>
        <button className="btn ghost small" onClick={onClose} aria-label={t("prof.cancel")}><X size={16} /></button>
      </div>
      {err && <p className="note err">{err}</p>}
      {hits && hits.length === 0 && !err && <div className="empty-ng">{t("pd.nothing")}</div>}
      <div className="browse-list">
        {(hits ?? []).map((h) => {
          const has = installed.has(h.id);
          return (
            <div key={h.id} className="row-ng">
              {h.icon ? <img className="row-icon" src={h.icon} alt="" loading="lazy" /> : <span className="row-icon ph"><Package size={18} /></span>}
              <div className="row-main"><b>{h.title}</b><span>{h.description}</span></div>
              <span className="t-faint row-meta">{h.author} · {h.downloads.toLocaleString()} ↓</span>
              <button className={`btn small ${has ? "" : "white"}`} disabled={has || busy !== null}
                onClick={async () => { setBusy(h.id); try { await onInstall(h); } finally { setBusy(null); } }}>
                {busy === h.id ? <span className="spinner" style={{ width: 12, height: 12 }} /> : has ? t("pd.installed") : <><Download size={14} />{t("pd.install")}</>}
              </button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- mods

function ModsTab({ p, onCount }: { p: ProfileView; onCount: (n: number) => void }) {
  const L = useLauncher();
  const [list, setList] = useState<InstalledMod[] | null>(null);
  const [filter, setFilter] = useState("");
  const [browse, setBrowse] = useState(false);
  const load = useCallback(async () => {
    try { const l = await api.modsList(p.id); setList(l); onCount(l.length); } catch (e) { L.toast({ kind: "error", text: errText(e) }); setList([]); }
  }, [p.id]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { load(); }, [load]);
  const shown = useMemo(() => (list ?? []).filter((m) => (m.title || m.file).toLowerCase().includes(filter.toLowerCase())), [list, filter]);
  const ids = useMemo(() => new Set((list ?? []).map((m) => m.id)), [list]);
  const running = L.running.has(p.id);

  return (
    <>
      <Toolbar filter={filter} setFilter={setFilter} count={t("pd.n_mods", { n: list?.length ?? 0 })}
        onFolder={() => api.modsFolder(p.id)} onAdd={() => setBrowse(!browse)} addLabel={t("pd.add_mods")} />
      {browse && (
        <Browse kind="mod" loader={p.loader_kind ?? "fabric"} mc={p.minecraft} installed={ids} onClose={() => setBrowse(false)} onInstall={async (h) => {
          try { const done = await api.modsInstall(p.id, h.id); L.toast({ kind: "ok", text: t("pd.done", { n: done.join(", ") }) }); load(); }
          catch (e) { L.toast({ kind: "error", text: errText(e) }); }
        }} />
      )}
      <div className="glass rows">
        {shown.length === 0 && list && <div className="empty-ng">{t("pd.no_mods")}</div>}
        {shown.map((m) => (
          <div key={m.file} className={`row-ng ${m.enabled ? "" : "off"}`}>
            {m.icon ? <img className="row-icon" src={m.icon} alt="" loading="lazy" /> : <span className="row-icon ph"><Package size={18} /></span>}
            <div className="row-main">
              <b>{m.managed ? ownName(m.file) : m.title || m.file}
                {m.managed && <i className="badge">{t("pd.managed")}</i>}{m.dependency && <i className="badge">{t("pd.dependency")}</i>}</b>
              <span>{m.version || m.file}{m.source ? ` · ${m.source === "modrinth" ? "Modrinth" : m.source}` : ""}</span>
            </div>
            <span className="t-faint row-meta">{fmtBytes(m.size)}</span>
            {!m.managed && (
              <>
                <label className="switch-ng" title={m.enabled ? t("pd.disable") : t("pd.enable")}>
                  <input type="checkbox" checked={m.enabled} disabled={running}
                    onChange={async (e) => { try { await api.modsToggle(p.id, m.file, e.target.checked); load(); } catch (er) { L.toast({ kind: "error", text: errText(er) }); } }} />
                  <span />
                </label>
                <button className="btn ghost small danger" aria-label={t("prof.delete2")} disabled={running}
                  onClick={async () => { try { await api.modsRemove(p.id, m.file); load(); } catch (e) { L.toast({ kind: "error", text: errText(e) }); } }}><Trash2 size={15} /></button>
              </>
            )}
          </div>
        ))}
      </div>
    </>
  );
}

function Toolbar({ filter, setFilter, count, onFolder, onAdd, addLabel }: {
  filter: string; setFilter: (s: string) => void; count: string; onFolder: () => void; onAdd: () => void; addLabel: string;
}) {
  return (
    <div className="pd-toolbar">
      <div className="search-ng"><Search size={16} /><input className="input" value={filter} placeholder={t("pd.search_installed")} onChange={(e) => setFilter(e.target.value)} /></div>
      <span className="t-faint" style={{ fontSize: 13 }}>{count}</span>
      <div style={{ flex: 1 }} />
      <button className="btn ghost" onClick={onFolder}><FolderOpen size={16} />{t("prof.folder")}</button>
      <button className="btn white" onClick={onAdd}><Plus size={16} />{addLabel}</button>
    </div>
  );
}

// ---------------------------------------------------------------- resource packs + shaders

function PacksTab({ p, kind }: { p: ProfileView; kind: "resourcepack" | "shader" }) {
  const L = useLauncher();
  const [list, setList] = useState<InstalledPack[] | null>(null);
  const [filter, setFilter] = useState("");
  const [browse, setBrowse] = useState(false);
  const load = useCallback(async () => {
    try { setList(await api.contentList(p.id, kind)); } catch (e) { L.toast({ kind: "error", text: errText(e) }); setList([]); }
  }, [p.id, kind]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { load(); }, [load]);
  const shown = (list ?? []).filter((x) => x.title.toLowerCase().includes(filter.toLowerCase()));
  const titles = new Set((list ?? []).map((x) => x.title));
  const isPack = kind === "resourcepack";
  return (
    <>
      <Toolbar filter={filter} setFilter={setFilter} count={t(isPack ? "pd.n_packs" : "pd.n_shaders", { n: list?.length ?? 0 })}
        onFolder={() => api.profileOpen(p.id, isPack ? "resourcepacks" : "shaderpacks")} onAdd={() => setBrowse(!browse)}
        addLabel={t(isPack ? "pd.add_packs" : "pd.add_shaders")} />
      {!isPack && <p className="note" style={{ margin: "-6px 0 12px" }}>{t("pd.shader_hint")}</p>}
      {browse && (
        <Browse kind={kind} mc={p.minecraft} installed={new Set()} onClose={() => setBrowse(false)} onInstall={async (h) => {
          if (titles.has(h.title)) return;
          try { const done = await api.contentInstall(p.id, kind, h.id); L.toast({ kind: "ok", text: t("pd.done", { n: done.join(", ") }) }); load(); }
          catch (e) { L.toast({ kind: "error", text: errText(e) }); }
        }} />
      )}
      <div className="glass rows">
        {shown.length === 0 && list && <div className="empty-ng">{t(isPack ? "pd.no_packs" : "pd.no_shaders")}</div>}
        {shown.map((x) => (
          <div key={x.file} className="row-ng">
            {x.icon ? <img className="row-icon" src={x.icon} alt="" loading="lazy" /> : <span className="row-icon ph">{isPack ? <ImageIcon size={18} /> : <Globe size={18} />}</span>}
            <div className="row-main"><b>{x.title}</b><span>{x.version || x.file}</span></div>
            <span className="t-faint row-meta">{x.folder ? t("pd.folder") : fmtBytes(x.size)}</span>
            {!x.folder && (
              <button className="btn ghost small danger" aria-label={t("prof.delete2")} disabled={L.running.has(p.id)}
                onClick={async () => { try { await api.contentRemove(p.id, kind, x.file); load(); } catch (e) { L.toast({ kind: "error", text: errText(e) }); } }}><Trash2 size={15} /></button>
            )}
          </div>
        ))}
      </div>
    </>
  );
}

// ---------------------------------------------------------------- worlds + screenshots

function WorldsTab({ p }: { p: ProfileView }) {
  const L = useLauncher();
  const [list, setList] = useState<World[] | null>(null);
  useEffect(() => { api.profileWorlds(p.id).then(setList).catch(() => setList([])); }, [p.id]);
  const loc = L.settings?.language === "de" ? "de-DE" : "en-GB";
  return (
    <>
      <div className="pd-toolbar"><span className="t-faint" style={{ fontSize: 13 }}>{t("pd.n_worlds", { n: list?.length ?? 0 })}</span><div style={{ flex: 1 }} />
        <button className="btn ghost" onClick={() => api.profileOpen(p.id, "saves")}><FolderOpen size={16} />{t("prof.folder")}</button></div>
      <div className="glass rows">
        {list && list.length === 0 && <div className="empty-ng">{t("pd.no_worlds")}</div>}
        {(list ?? []).map((w) => (
          <div key={w.folder} className="row-ng">
            {w.icon ? <img className="row-icon world" src={w.icon} alt="" /> : <span className="row-icon ph"><Globe size={18} /></span>}
            <div className="row-main"><b>{w.folder}</b><span>{w.modified ? new Date(w.modified).toLocaleString(loc, { dateStyle: "medium", timeStyle: "short" }) : ""}</span></div>
            <span className="t-faint row-meta">{fmtBytes(w.size)}</span>
          </div>
        ))}
      </div>
    </>
  );
}

function ShotsTab({ p }: { p: ProfileView }) {
  const [list, setList] = useState<Screenshot[] | null>(null);
  const [big, setBig] = useState<string | null>(null);
  useEffect(() => { api.profileScreenshots(p.id).then(setList).catch(() => setList([])); }, [p.id]);
  return (
    <>
      <div className="pd-toolbar"><span className="t-faint" style={{ fontSize: 13 }}>{t("pd.n_shots", { n: list?.length ?? 0 })}</span><div style={{ flex: 1 }} />
        <button className="btn ghost" onClick={() => api.profileOpen(p.id, "screenshots")}><FolderOpen size={16} />{t("prof.folder")}</button></div>
      {list && list.length === 0 && <div className="glass empty-ng">{t("pd.no_shots")}</div>}
      <div className="shots">
        {(list ?? []).map((s) => <Shot key={s.file} profile={p.id} file={s.file} onOpen={setBig} />)}
      </div>
      {big && <div className="overlay" onClick={() => setBig(null)}><img className="shot-big" src={big} alt="" /></div>}
    </>
  );
}

function Shot({ profile, file, onOpen }: { profile: string; file: string; onOpen: (u: string) => void }) {
  const [url, setUrl] = useState("");
  useEffect(() => { api.screenshotData(profile, file).then(setUrl).catch(() => setUrl("")); }, [profile, file]);
  return <button className="shot glass" onClick={() => url && onOpen(url)}>{url ? <img src={url} alt={file} /> : <span className="spinner" />}</button>;
}
