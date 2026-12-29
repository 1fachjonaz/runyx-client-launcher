import { useCallback, useEffect, useState } from "react";
import { Download, ExternalLink, FolderOpen, Search, Trash2, Check, Package, Lock } from "lucide-react";
import { useLauncher } from "../store";
import { t, type Key } from "../i18n";
import { api, errText, fmtBytes, type InstalledMod, type ModHit } from "../api";

const CATEGORIES = ["", "optimization", "utility", "decoration", "adventure", "technology", "magic", "storage", "worldgen", "library"];

function fmtCount(n: number) {
  if (n >= 1e6) return (n / 1e6).toFixed(1) + "M";
  if (n >= 1e3) return Math.round(n / 1e3) + "K";
  return String(n);
}

export default function Mods() {
  const L = useLauncher();
  const [pid, setPid] = useState(L.selected);
  const prof = L.profiles.find((p) => p.id === pid);
  const mc = prof?.minecraft ?? "";
  const [category, setCategory] = useState("");
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<ModHit[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(false);
  const [more, setMore] = useState(false);
  const [error, setError] = useState("");
  const [installed, setInstalled] = useState<InstalledMod[]>([]);
  const [busy, setBusy] = useState<string | null>(null);

  useEffect(() => { if (!prof && L.profiles.length) setPid(L.selected || L.profiles[0].id); }, [L.profiles, L.selected, prof]);

  const loadInstalled = useCallback(async () => {
    if (!pid) return;
    try { setInstalled(await api.modsList(pid)); } catch { setInstalled([]); }
  }, [pid]);

  const search = useCallback(async (q: string) => {
    if (!mc) return;
    setLoading(true);
    setError("");
    try {
      const page = await api.modsSearch(q, mc, 0, category);
      setHits(page.hits);
      setTotal(page.total);
    } catch (e) { setHits([]); setTotal(0); setError(errText(e)); }
    setLoading(false);
  }, [mc, category]);

  const loadMore = async () => {
    setMore(true);
    try {
      const page = await api.modsSearch(query, mc, hits.length, category);
      setHits((h) => [...h, ...page.hits.filter((x) => !h.some((y) => y.id === x.id))]);
      setTotal(page.total);
    } catch (e) { L.toast({ kind: "error", text: errText(e) }); }
    setMore(false);
  };

  useEffect(() => { loadInstalled(); }, [loadInstalled]);
  useEffect(() => { search(query); /* eslint-disable-next-line react-hooks/exhaustive-deps */ }, [mc, category]);

  const builtIn = (h: ModHit) => h.id === "P7dR8mSH";
  const has = (h: ModHit) => builtIn(h) || installed.some((m) => m.source === h.source && m.id === h.id);
  const install = async (h: ModHit) => {
    setBusy(h.source + h.id);
    try {
      const titles = await api.modsInstall(pid, h.id);
      L.toast({ kind: "ok", text: t("mods.installed", { n: titles.join(", "), v: prof?.name ?? mc }) });
    } catch (e) { L.toast({ kind: "error", text: errText(e) }); }
    setBusy(null);
    loadInstalled();
  };
  const remove = async (m: InstalledMod) => {
    try { await api.modsRemove(pid, m.file); } catch (e) { L.toast({ kind: "error", text: errText(e) }); }
    loadInstalled();
  };
  const toggle = async (m: InstalledMod) => {
    try { await api.modsToggle(pid, m.file, !m.enabled); } catch (e) { L.toast({ kind: "error", text: errText(e) }); }
    loadInstalled();
  };

  return (
    <div className="view mods-view">
      <h1>{t("mods.title")}</h1>
      <p className="lead">{t("mods.sub")}</p>
      <div className="mods-bar">
        <select className="select" value={pid} onChange={(e) => { setPid(e.target.value); }} style={{ width: 230 }}>
          {L.profiles.length === 0 && <option value="">{t("mods.no_profile")}</option>}
          {L.profiles.map((p) => <option key={p.id} value={p.id}>{p.name} ({p.minecraft})</option>)}
        </select>
        <form className="mods-search" onSubmit={(e) => { e.preventDefault(); search(query); }}>
          <Search size={16} />
          <input className="input" value={query} placeholder={t("mods.search")} onChange={(e) => setQuery(e.target.value)} />
        </form>
        <button className="btn" disabled={!pid} onClick={() => api.modsFolder(pid)} title={t("mods.folder")}><FolderOpen size={16} /></button>
      </div>
      <div className="mod-cats">
        {CATEGORIES.map((c) => (
          <button key={c || "all"} className={`cat ${category === c ? "on" : ""}`} onClick={() => setCategory(c)}>
            {c ? t(`mods.cat_${c}` as Key) : t("mods.cat_all")}
          </button>
        ))}
        {!loading && total > 0 && <span className="muted small mod-total">{t("mods.total", { n: total.toLocaleString() })}</span>}
      </div>

      <div className="mods-layout">
        <section className="mods-results">
          {loading && <div className="inline muted"><span className="spinner" />{t("mods.loading")}</div>}
          {!loading && error && <div className="card glass mods-error">{error}</div>}
          {!loading && !error && hits.length === 0 && <p className="muted">{t("mods.none")}</p>}
          <div className="mod-grid">
            {hits.map((h) => {
              const on = has(h);
              const working = busy === h.source + h.id;
              return (
                <div key={h.source + h.id} className="mod-card glass">
                  <div className="mod-icon">{h.icon ? <img src={h.icon} alt="" loading="lazy" /> : <Package size={22} />}</div>
                  <div className="mod-text">
                    <div className="mod-name"><b title={h.title}>{h.title}</b></div>
                    <span className="mod-by">{h.author ? t("mods.by", { n: h.author }) : ""} · {t("mods.downloads", { n: fmtCount(h.downloads) })}</span>
                    <p>{h.description}</p>
                  </div>
                  <div className="mod-actions">
                    {on ? <span className="chip ready"><Check size={12} />{builtIn(h) ? t("mods.builtin") : t("mods.added")}</span> : (
                      <button className="btn small primary" disabled={working || !!busy} onClick={() => install(h)}>
                        {working ? <span className="spinner" /> : <Download size={14} />}{t("mods.install")}
                      </button>
                    )}
                    {h.url && <button className="btn small ghost" title={t("mods.page")} onClick={() => api.openUrl(h.url)}><ExternalLink size={14} /></button>}
                  </div>
                </div>
              );
            })}
          </div>
          {!loading && hits.length > 0 && hits.length < total && (
            <button className="btn load-more" disabled={more} onClick={loadMore}>
              {more ? <span className="spinner" /> : null}{t("mods.more", { a: hits.length, b: total.toLocaleString() })}
            </button>
          )}
        </section>

        <aside className="card glass mods-installed">
          <p className="section-title">{t("mods.yours", { v: prof?.name ?? "" })}</p>
          {installed.length === 0 && <p className="muted small">{t("mods.empty")}</p>}
          {installed.map((m) => (
            <div key={m.file} className={`inst-row ${m.enabled ? "" : "off"}`}>
              <div className="mod-icon small">{m.icon ? <img src={m.icon} alt="" /> : m.managed ? <Lock size={14} /> : <Package size={14} />}</div>
              <div className="inst-text">
                <b title={m.file}>{m.managed ? (m.file.toLowerCase().startsWith("fabric-api") ? "Fabric API" : m.file.toLowerCase().startsWith("mlbclient") ? "Runyx Client" : m.title) : m.title}</b>
                <span>{m.managed ? t("mods.managed") : [m.source === "modpack" ? t("mods.from_pack") : m.source !== "local" ? "Modrinth" : t("mods.local"), m.version, fmtBytes(m.size), m.dependency ? t("mods.dep") : ""].filter(Boolean).join(" · ")}</span>
              </div>
              {!m.managed && (
                <>
                  <button className={`switch ${m.enabled ? "on" : ""}`} onClick={() => toggle(m)} aria-label={t("mods.toggle")}><i /></button>
                  <button className="btn small ghost danger" title={t("mods.remove")} onClick={() => remove(m)}><Trash2 size={14} /></button>
                </>
              )}
            </div>
          ))}
        </aside>
      </div>
    </div>
  );
}
