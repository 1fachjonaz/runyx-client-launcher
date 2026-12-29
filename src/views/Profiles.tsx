// Profiles: every installation with its own mods, settings and worlds. Create, edit (incl. launch settings),
// duplicate, delete, import modpacks.
import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { ArrowUpCircle, Boxes, ChevronRight, Copy, Download, FolderOpen, Package, PackageOpen, Pencil, Play, Plus, Search, Trash2, Wrench, X } from "lucide-react";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { api, errText, type LaunchOverrides, type ModHit, type PackProgress, type ProfileView, clientBuild, LOADER_TITLE, type LoaderKind, type LoaderOption } from "../api";
import ProfileDetail from "./ProfileDetail";
import { fmtPlaytime } from "../lib/pics";

const COLORS = 8;
const NO_LAUNCH: LaunchOverrides = { memory_mb: null, java_path: null, width: null, height: null, fullscreen: null, jvm_args: null };

export default function Profiles() {
  const L = useLauncher();
  const [edit, setEdit] = useState<ProfileView | "new" | null>(null);
  const [del, setDel] = useState<ProfileView | null>(null);
  const [pack, setPack] = useState<PackProgress | null>(null);
  const [detail, setDetail] = useState<string | null>(null);
  const [packs, setPacks] = useState(false);

  useEffect(() => {
    const un = listen<PackProgress>("pack-progress", (e) => setPack(e.payload));
    return () => { un.then((f) => f()); };
  }, []);

  const importPack = async () => {
    const path = await open({ multiple: false, filters: [{ name: "Modpack", extensions: ["mrpack", "zip"] }] });
    if (!path || typeof path !== "string") return;
    setPack({ phase: "read", done: 0, total: 0, name: "" });
    try {
      const r = await api.modpackImport(path);
      await L.refresh();
      L.selectProfile(r.profile.id);
      L.toast(r.missing.length
        ? { kind: "error", text: t("prof.pack_missing", { n: r.missing.length, l: r.missing.slice(0, 4).join(", ") }) }
        : { kind: "ok", text: t("prof.pack_ok", { n: r.profile.name, f: r.files }) });
      L.install(r.profile.id);
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setPack(null);
    }
  };

  const duplicate = async (p: ProfileView) => {
    try {
      await api.profileDuplicate(p.id, t("prof.copy_of", { n: p.name }).slice(0, 40));
      await L.refresh();
      L.toast({ kind: "ok", text: t("prof.dup_done") });
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    }
  };

  const opened = L.profiles.find((x) => x.id === detail);
  const dialogs = (
    <>
      {edit && <Editor p={edit === "new" ? null : edit} onClose={() => setEdit(null)} />}
      {del && <DeleteDialog p={del} onClose={() => { setDel(null); if (!L.profiles.some((x) => x.id === del.id)) setDetail(null); }} />}
    </>
  );
  if (opened) {
    return (
      <>
        <ProfileDetail p={opened} onBack={() => setDetail(null)} onEdit={() => setEdit(opened)} onDup={() => duplicate(opened)} onDel={() => setDel(opened)} />
        {dialogs}
      </>
    );
  }
  return (
    <div>
      <div className="page-head">
        <div>
          <h1 className="h-display">{t("prof.title")}</h1>
          <p>{t("prof.lead")}</p>
        </div>
        <div style={{ display: "flex", gap: 8 }}>
          <button className="btn" onClick={() => setPacks(!packs)}><Boxes size={16} />{t("pd.modpacks")}</button>
          <button className="btn" onClick={importPack} disabled={!!pack}><PackageOpen size={16} />{t("prof.import")}</button>
          <button className="btn primary" onClick={() => setEdit("new")}><Plus size={16} />{t("prof.new")}</button>
        </div>
      </div>
      {packs && <ModpackBrowse onDone={(id) => { setPacks(false); setDetail(id); }} onClose={() => setPacks(false)} />}
      {pack && <p className="note">{t("prof.importing")} {pack.total > 0 ? `${pack.done}/${pack.total}` : ""}</p>}
      <div className="plist">
        {L.profiles.map((p) => <Row key={p.id} p={p} onOpen={() => setDetail(p.id)} onEdit={() => setEdit(p)} onDup={() => duplicate(p)} onDel={() => setDel(p)} />)}
        {L.profiles.length === 0 && (
          <div className="empty-ng glass"><b>{t("prof.empty")}</b>{t("prof.lead")}</div>
        )}
      </div>
      {dialogs}
    </div>
  );
}

function Row({ p, onOpen, onEdit, onDup, onDel }: { p: ProfileView; onOpen: () => void; onEdit: () => void; onDup: () => void; onDel: () => void }) {
  const L = useLauncher();
  const st = p.status.status;
  const busy = L.installing.has(p.id) || L.running.has(p.id);
  const played = L.playtime[p.id] ?? 0;
  const last = p.last_played ? new Date(p.last_played).toLocaleDateString(L.settings?.language === "de" ? "de-DE" : "en-GB") : t("ng.never");
  const main = st === "ready"
    ? <button className="btn white small" disabled={busy} onClick={() => { L.selectProfile(p.id); L.play(p.id); }}><Play size={14} fill="currentColor" />{t("ng.play")}</button>
    : st === "update" ? <button className="btn small" disabled={busy} onClick={() => L.install(p.id)}><ArrowUpCircle size={14} />{t("prof.st_update")}</button>
    : st === "incomplete" ? <button className="btn small" disabled={busy} onClick={() => L.install(p.id, true)}><Wrench size={14} />{t("prof.st_incomplete")}</button>
    : st === "unavailable" ? <button className="btn small" disabled>{t("prof.st_unavailable")}</button>
    : <button className="btn small" disabled={busy} onClick={() => L.install(p.id)}><Download size={14} />{t("home.install")}</button>;
  return (
    <div className="prow glass" aria-current={p.id === L.selected ? "true" : undefined}>
      <span className={`stripe c${p.color % COLORS}`} />
      <div className="name" role="button" tabIndex={0} onClick={onOpen} onKeyDown={(e) => { if (e.key === "Enter") onOpen(); }} style={{ cursor: "pointer" }}>
        <b>{p.name}</b>
        <span>{p.pack ? `${p.pack.name} ${p.pack.version}` : played > 0 ? t("ng.played", { t: fmtPlaytime(played) }) : t("ng.never")}</span>
      </div>
      <span className="ver">{p.minecraft}{(p.loader_kind ?? "fabric") !== "fabric" && <small>{LOADER_TITLE[p.loader_kind!]}</small>}</span>
      <span>
        <span className={`chip ${st}`}>{t(`prof.st_${st}` as never)}</span>
      </span>
      <span className="when">{last}</span>
      <div className="acts">
        {main}
        <button className="btn ghost small" title={t("prof.edit")} aria-label={t("prof.edit")} onClick={onEdit}><Pencil size={15} /></button>
        <button className="btn ghost small" title={t("prof.duplicate")} aria-label={t("prof.duplicate")} disabled={busy} onClick={onDup}><Copy size={15} /></button>
        <button className="btn ghost small" title={t("prof.folder")} aria-label={t("prof.folder")} onClick={() => api.profileFolder(p.id)}><FolderOpen size={15} /></button>
        <button className="btn ghost small danger" title={t("prof.delete2")} aria-label={t("prof.delete2")} disabled={busy} onClick={onDel}><Trash2 size={15} /></button>
        <button className="btn ghost small" title={t("pd.manage")} aria-label={t("pd.manage")} onClick={onOpen}><ChevronRight size={16} /></button>
      </div>
    </div>
  );
}

/** Vanilla, Fabric, Quilt, Forge or NeoForge, with the version that fits the chosen Minecraft version. */
function LoaderPicker({ mc, value, onChange, onValid }: { mc: string; value: LoaderKind; onChange: (k: LoaderKind) => void; onValid: (ok: boolean) => void }) {
  const [options, setOptions] = useState<LoaderOption[] | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    let alive = true;
    setOptions(null);
    setErr("");
    api.loaderOptions(mc).then((o) => { if (alive) setOptions(o); }).catch((e) => { if (alive) setErr(errText(e)); });
    return () => { alive = false; };
  }, [mc]);
  const chosen = options?.find((o) => o.kind === value);
  // Fabric comes with the launcher files, so it can be chosen before the servers have answered
  const ok = chosen ? !!chosen.version : value === "fabric";
  useEffect(() => { onValid(ok); }, [ok]); // eslint-disable-line react-hooks/exhaustive-deps
  const kinds = Object.keys(LOADER_TITLE) as LoaderKind[];
  return (
    <fieldset className="loader-pick">
      <legend>{t("ld.title")}</legend>
      <div className="loader-list">
        {kinds.map((k) => {
          const o = options?.find((x) => x.kind === k);
          const off = !!o && !o.version;
          return (
            <label key={k} className={`loader-row${value === k ? " on" : ""}${off ? " off" : ""}`}>
              <input type="radio" name="loader" checked={value === k} disabled={off} onChange={() => onChange(k)} />
              <b>{LOADER_TITLE[k]}</b>
              <span className="loader-ver">{o ? (o.version ? (o.version.version || mc) : t("ld.none", { mc })) : options === null && !err ? "…" : ""}</span>
              {(k === "quilt" || k === "neoforge") && <em>There might be bugs.</em>}
            </label>
          );
        })}
      </div>
      {err && <small className="t-danger">{err}</small>}
      <small>{t(value === "fabric" ? "ld.fabric" : value === "quilt" ? "ld.quilt" : value === "vanilla" ? "ld.vanilla" : "ld.noclient", { l: LOADER_TITLE[value] })}
        {chosen?.version && !chosen.version.stable ? ` ${t("ld.beta")}` : ""}</small>
    </fieldset>
  );
}

function Editor({ p, onClose }: { p: ProfileView | null; onClose: () => void }) {
  const L = useLauncher();
  const versions = (L.catalog?.versions ?? []).filter((v) => clientBuild(v)).map((v) => v.minecraft);
  const fixed = !!p && (p.id === p.minecraft || !!p.pack || (p.loader_kind ?? "fabric") !== "fabric");
  const [ownName, setName] = useState<string | null>(p?.name ?? null);
  const [mc, setMc] = useState(p?.minecraft ?? versions[0] ?? "");
  const [color, setColor] = useState(p?.color ?? 0);
  const [launch, setLaunch] = useState<LaunchOverrides>(p?.launch ?? NO_LAUNCH);
  const [loader, setLoader] = useState<LoaderKind>(p?.loader_kind ?? "fabric");
  const [loaderOk, setLoaderOk] = useState(true);
  // until the player types a name, it follows the version and the loader
  const name = ownName ?? (loader === "vanilla" ? `Minecraft ${mc}` : `${loader === "fabric" ? "Runyx Client" : LOADER_TITLE[loader]} ${mc}`);
  const [busy, setBusy] = useState(false);
  const set = (patch: Partial<LaunchOverrides>) => setLaunch((l) => ({ ...l, ...patch }));

  const save = async () => {
    setBusy(true);
    try {
      let saved = p
        ? await api.profileUpdate(p.id, name, "mlb", mc, color)
        : await api.profileCreate(name, "mlb", mc, color, loader);
      saved = await api.profileSetLaunch(saved.id, launch);
      await L.refresh();
      if (!p) L.selectProfile(saved.id);
      L.toast({ kind: "ok", text: t("prof.saved") });
      onClose();
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="overlay" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="editor glass" role="dialog" aria-modal="true" aria-labelledby="ed-title">
        <h2 id="ed-title" className="h-title">{p ? p.name : t("prof.new")}</h2>
        <div className="grid2">
          <label className="field"><span>{t("prof.f_name")}</span>
            <input className="input" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
          </label>
          <label className="field"><span>{t("prof.f_version")}</span>
            <select className="select" value={mc} disabled={fixed} onChange={(e) => setMc(e.target.value)}>
              {versions.map((v) => <option key={v} value={v}>Minecraft {v}</option>)}
            </select>
            {fixed && <small>{t("prof.fixed")}</small>}
          </label>
        </div>
        {!p && <LoaderPicker mc={mc} value={loader} onChange={setLoader} onValid={setLoaderOk} />}
        <div className="field" style={{ marginTop: 14 }}><span>{t("prof.f_color")}</span>
          <div className="swatches-ng">
            {Array.from({ length: COLORS }, (_, i) => (
              <button key={i} className={`c${i}`} aria-pressed={color === i} aria-label={`${t("prof.f_color")} ${i + 1}`} onClick={() => setColor(i)} />
            ))}
          </div>
        </div>

        <section>
          <header><h3 className="h-sub">{t("prof.launch")}</h3><span className="t-faint" style={{ fontSize: 12.5 }}>{t("prof.launch_hint")}</span></header>
          <LaunchFields launch={launch} set={set} />
        </section>

        <div className="foot">
          <button className="btn ghost" onClick={onClose}>{t("prof.cancel")}</button>
          <button className="btn primary" disabled={busy || !name.trim() || !mc || (!p && !loaderOk)} onClick={save}>{t("prof.save")}</button>
        </div>
      </div>
    </div>
  );
}

function DeleteDialog({ p, onClose }: { p: ProfileView; onClose: () => void }) {
  const L = useLauncher();
  const [files, setFiles] = useState(false);
  const go = async () => {
    try {
      await api.profileDelete(p.id, files);
      await L.refresh();
      onClose();
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    }
  };
  return (
    <div className="overlay" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="editor glass" role="alertdialog" aria-modal="true" style={{ width: 460 }}>
        <h2 className="h-title">{t("prof.confirm_del", { n: p.name })}</h2>
        <label className="check" style={{ marginTop: 14 }}><input type="checkbox" checked={files} onChange={(e) => setFiles(e.target.checked)} />{t("prof.del_files")}</label>
        <div className="foot">
          <button className="btn ghost" onClick={onClose}>{t("prof.cancel")}</button>
          <button className="btn danger" onClick={go}><Trash2 size={15} />{t("prof.delete2")}</button>
        </div>
      </div>
    </div>
  );
}

/** Memory, window size, fullscreen, Java and JVM arguments of a profile (controlled). */
function LaunchFields({ launch, set }: { launch: LaunchOverrides; set: (patch: Partial<LaunchOverrides>) => void }) {
  const L = useLauncher();
  const base = L.settings!;
  const totalMb = L.info?.total_ram_mb ?? 8192;
  return (
          <div style={{ display: "grid", gap: 16 }}>
      <div className="field">
        <label className="check"><input type="checkbox" checked={launch.memory_mb !== null}
          onChange={(e) => set({ memory_mb: e.target.checked ? base.memory_mb : null })} />{t("prof.own_mem")}</label>
        {launch.memory_mb !== null ? (
          <div className="mem">
            <input className="range" type="range" min={1024} max={Math.max(2048, Math.min(32768, totalMb - 1024))} step={512}
              value={launch.memory_mb} onChange={(e) => set({ memory_mb: Number(e.target.value) })} aria-label={t("prof.own_mem")} />
            <output className="num">{(launch.memory_mb / 1024).toFixed(1)} GB</output>
          </div>
        ) : <small>{t("prof.mem_default", { m: base.memory_mb })}</small>}
      </div>
      <div className="field">
        <label className="check"><input type="checkbox" checked={launch.width !== null}
          onChange={(e) => set(e.target.checked ? { width: base.width, height: base.height } : { width: null, height: null })} />{t("prof.res")}</label>
        {launch.width !== null && (
          <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
            <input className="input num" style={{ width: 100 }} type="number" min={640} max={7680} value={launch.width ?? ""} onChange={(e) => set({ width: Number(e.target.value) || null })} aria-label="Width" />
            <span className="t-faint">×</span>
            <input className="input num" style={{ width: 100 }} type="number" min={360} max={4320} value={launch.height ?? ""} onChange={(e) => set({ height: Number(e.target.value) || null })} aria-label="Height" />
          </div>
        )}
        <label className="check"><input type="checkbox" checked={launch.fullscreen === true}
          onChange={(e) => set({ fullscreen: e.target.checked ? true : null })} />{t("prof.full")}</label>
      </div>
      <div className="grid2">
        <label className="field"><span>{t("prof.java")}</span>
          <input className="input" placeholder={t("prof.java_ph")} value={launch.java_path ?? ""} onChange={(e) => set({ java_path: e.target.value || null })} />
        </label>
        <label className="field"><span>{t("prof.jvm")}</span>
          <input className="input" placeholder={t("prof.jvm_ph")} value={launch.jvm_args ?? ""} onChange={(e) => set({ jvm_args: e.target.value || null })} />
        </label>
      </div>
    </div>
  );
}

/** Launch settings on the profile page, with their own save button. */
export function LaunchForm({ p }: { p: ProfileView }) {
  const L = useLauncher();
  const [launch, setLaunch] = useState<LaunchOverrides>(p.launch ?? NO_LAUNCH);
  const [busy, setBusy] = useState(false);
  const changed = JSON.stringify(launch) !== JSON.stringify(p.launch ?? NO_LAUNCH);
  const save = async () => {
    setBusy(true);
    try {
      await api.profileSetLaunch(p.id, launch);
      await L.refresh();
      L.toast({ kind: "ok", text: t("prof.saved") });
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(false);
    }
  };
  return (
    <div>
      <header style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: 16, gap: 12 }}>
        <h3 className="h-sub">{t("prof.launch")}</h3><span className="t-faint" style={{ fontSize: 12.5 }}>{t("prof.launch_hint")}</span>
      </header>
      <LaunchFields launch={launch} set={(patch) => setLaunch((l) => ({ ...l, ...patch }))} />
      <div style={{ display: "flex", justifyContent: "flex-end", marginTop: 20 }}>
        <button className="btn primary" disabled={busy || !changed} onClick={save}>{t("prof.save")}</button>
      </div>
    </div>
  );
}

/** Modrinth modpacks (Fabric, chosen Minecraft version): installing one creates a new profile. */
function ModpackBrowse({ onDone, onClose }: { onDone: (id: string) => void; onClose: () => void }) {
  const L = useLauncher();
  const versions = (L.catalog?.versions ?? []).filter((v) => clientBuild(v)).map((v) => v.minecraft);
  const [mc, setMc] = useState(versions[0] ?? "");
  const [q, setQ] = useState("");
  const [hits, setHits] = useState<ModHit[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  useEffect(() => {
    let alive = true;
    const id = setTimeout(() => {
      api.contentSearch("modpack", q, mc).then((r) => alive && setHits(r.hits)).catch((e) => { if (alive) { setHits([]); L.toast({ kind: "error", text: errText(e) }); } });
    }, 300);
    return () => { alive = false; clearTimeout(id); };
  }, [q, mc]); // eslint-disable-line react-hooks/exhaustive-deps
  const install = async (h: ModHit) => {
    setBusy(h.id);
    try {
      const r = await api.modpackInstall(h.id, mc);
      await L.refresh();
      L.toast({ kind: "ok", text: t("prof.pack_ok", { n: r.profile.name, f: r.files }) });
      L.install(r.profile.id);
      onDone(r.profile.id);
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(null);
    }
  };
  return (
    <div className="browse glass" style={{ marginBottom: 16 }}>
      <div className="browse-top">
        <div className="search-ng"><Search size={16} /><input className="input" autoFocus value={q} placeholder={t("pd.search_modpack")} onChange={(e) => setQ(e.target.value)} /></div>
        <select className="select" value={mc} onChange={(e) => setMc(e.target.value)} aria-label={t("prof.f_version")}>
          {versions.map((v) => <option key={v} value={v}>Minecraft {v}</option>)}
        </select>
        <button className="btn ghost small" onClick={onClose} aria-label={t("prof.cancel")}><X size={16} /></button>
      </div>
      {hits && hits.length === 0 && <div className="empty-ng">{t("pd.nothing")}</div>}
      <div className="browse-list">
        {(hits ?? []).map((h) => (
          <div key={h.id} className="row-ng">
            {h.icon ? <img className="row-icon" src={h.icon} alt="" loading="lazy" /> : <span className="row-icon ph"><Package size={18} /></span>}
            <div className="row-main"><b>{h.title}</b><span>{h.description}</span></div>
            <span className="t-faint row-meta">{h.author} · {h.downloads.toLocaleString()} ↓</span>
            <button className="btn small white" disabled={busy !== null} onClick={() => install(h)}>
              {busy === h.id ? <span className="spinner" style={{ width: 12, height: 12 }} /> : <><Download size={14} />{t("pd.install")}</>}
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}
