import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Search } from "lucide-react";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { Toggle } from "../components/Common";
import { api, errText, type JavaInstall, type Settings } from "../api";
import { getAutoClient, setAutoClient } from "../lib/prefs";
import { UpdateCard } from "../components/UpdateCenter";

export default function SettingsView() {
  const L = useLauncher();
  const [s, setS] = useState<Settings>(L.settings!);
  const [autoClient, setAutoClientState] = useState(getAutoClient());
  const [javas, setJavas] = useState<JavaInstall[] | null>(null);
  const [javaCheck, setJavaCheck] = useState<string>("");
  const totalRam = L.info?.total_ram_mb ?? 8192;
  const maxRam = Math.max(2048, Math.floor((totalRam - 1024) / 256) * 256);
  useEffect(() => setS(L.settings!), [L.settings]);
  const set = <K extends keyof Settings>(k: K, v: Settings[K]) => setS((o) => ({ ...o, [k]: v }));
  const dirty = JSON.stringify(s) !== JSON.stringify(L.settings);

  const browseDir = async () => {
    const d = await open({ directory: true, defaultPath: s.game_dir });
    if (typeof d === "string") set("game_dir", d);
  };
  const browseJava = async () => {
    const f = await open({ multiple: false, filters: [{ name: "Java", extensions: ["exe", ""] }] });
    if (typeof f === "string") { set("java_path", f); checkJava(f); }
  };
  const checkJava = async (p: string) => {
    if (!p) { setJavaCheck(""); return; }
    try { const j = await api.javaInfo(p); setJavaCheck(`Java ${j.version}`); }
    catch (e) { setJavaCheck(errText(e)); }
  };
  useEffect(() => { if (s.java_path) checkJava(s.java_path); /* eslint-disable-next-line */ }, []);

  const save = async () => { if (await L.saveSettings(s)) L.toast({ kind: "ok", text: t("settings.saved") }); };

  return (
    <div className="view">
      <h1>{t("settings.title")}</h1>
      <p className="lead">{t("settings.sub")}</p>
      <div className="settings-grid">
        <section className="card glass">
          <p className="section-title">{t("settings.game")}</p>
          <div className="row">
            <label>{t("settings.game_dir")}</label>
            <div className="inline">
              <input className="input" value={s.game_dir} onChange={(e) => set("game_dir", e.target.value)} />
              <button className="btn small" onClick={browseDir}><FolderOpen size={14} />{t("settings.browse")}</button>
            </div>
          </div>
          <div className="row">
            <label>{t("settings.memory")}: <span className="mem-value">{(s.memory_mb / 1024).toFixed(1)} GB</span></label>
            <input type="range" min={1024} max={maxRam} step={256} value={Math.min(s.memory_mb, maxRam)}
              onChange={(e) => set("memory_mb", Number(e.target.value))} />
            <span className="hint">{t("settings.memory_hint")} ({Math.round(totalRam / 1024)} GB)</span>
          </div>
          <div className="row">
            <label>{t("settings.resolution")}</label>
            <div className="inline">
              <input className="input" type="number" min={640} value={s.width} disabled={s.fullscreen} onChange={(e) => set("width", Number(e.target.value))} />
              <span className="muted">×</span>
              <input className="input" type="number" min={480} value={s.height} disabled={s.fullscreen} onChange={(e) => set("height", Number(e.target.value))} />
            </div>
          </div>
          <Toggle on={s.fullscreen} onChange={(v) => set("fullscreen", v)} label={t("settings.fullscreen")} />
          <Toggle on={s.keep_open} onChange={(v) => set("keep_open", v)} label={t("settings.keep_open")} />
        </section>

        <section className="card glass">
          <p className="section-title">{t("settings.java")}</p>
          <Toggle on={!s.java_path} onChange={(v) => { set("java_path", v ? "" : (javas?.[0]?.path ?? "")); setJavaCheck(""); }} label={t("settings.java_auto")} />
          {s.java_path !== "" && (
            <div className="row">
              <label>{t("settings.java_custom")}</label>
              <div className="inline">
                <input className="input" value={s.java_path} onChange={(e) => set("java_path", e.target.value)} onBlur={() => checkJava(s.java_path)} />
                <button className="btn small" onClick={browseJava}><FolderOpen size={14} /></button>
              </div>
              {javaCheck && <span className="hint">{javaCheck}</span>}
            </div>
          )}
          <div className="row">
            <div className="inline" style={{ justifyContent: "space-between" }}>
              <label>{t("settings.java_found")}</label>
              <button className="btn small" onClick={async () => { setJavas(null); setJavas(await api.detectJava()); }}><Search size={14} />{t("settings.java_detect")}</button>
            </div>
            {javas && javas.length === 0 && <span className="hint">{t("settings.java_none")}</span>}
            {javas && (
              <div className="java-list">
                {javas.map((j) => (
                  <div className="java-item" key={j.path}>
                    <b>Java {j.major}</b>
                    <span className="path" title={j.path}>{j.source} · {j.path}</span>
                    <button className="btn small ghost" onClick={() => { set("java_path", j.path); setJavaCheck(`Java ${j.version}`); }}>{t("settings.java_use")}</button>
                  </div>
                ))}
              </div>
            )}
          </div>
        </section>

        <section className="card glass">
          <p className="section-title">{t("settings.launcher")}</p>
          <div className="row">
            <label>{t("settings.language")}</label>
            <select className="select" value={s.language} onChange={(e) => set("language", e.target.value)}>
              <option value="en">English</option>
              <option value="de">Deutsch</option>
            </select>
          </div>
        </section>

        <section className="card glass">
          <p className="section-title">{t("upd.title")}</p>
          <UpdateCard />
          <Toggle on={s.auto_update_check} onChange={(v) => set("auto_update_check", v)} label={t("settings.updates")} />
          <Toggle on={autoClient} onChange={(v) => { setAutoClient(v); setAutoClientState(v); }} label={t("upd.auto_client")} />
        </section>

      </div>
      <div className="save-bar">
        <button className="btn ghost" disabled={!dirty} onClick={() => setS(L.settings!)}>{t("settings.reset")}</button>
        <button className="btn primary" disabled={!dirty} onClick={save}>{t("settings.save")}</button>
      </div>
    </div>
  );
}
