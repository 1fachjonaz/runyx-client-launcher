// Launcher state shared by all views: settings, versions, progress, accounts, running games, toasts.
import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  api, errText, defaultId, type AccountList, type AppInfo, type Catalog, type Client, type GameExit, type GameLine,
  type Progress, type ProfileView, type Settings, type ShopMe, type UpdateInfo, type VersionStatus, clientBuild } from "./api";
import { setLang, t } from "./i18n";
import { startAutoCheck } from "./lib/updater";
import { getAutoClient } from "./lib/prefs";

export type View = "home" | "profiles" | "credits" | "gifts" | "cosmetics" | "skins" | "settings" | "mods";
export interface Toast { id: number; kind: "error" | "ok" | "info"; text: string; action?: { label: string; run: () => void } }

interface Ctx {
  view: View; setView: (v: View) => void;
  info: AppInfo | null; settings: Settings | null; catalog: Catalog | null;
  statuses: VersionStatus[]; progress: Record<string, Progress | undefined>; installing: Set<string>;
  running: Set<string>; consoleLines: Record<string, string[]>;
  accounts: AccountList; update: UpdateInfo | null;
  toasts: Toast[]; toast: (t: Omit<Toast, "id">) => void; dismiss: (id: number) => void;
  accountsOpen: boolean; setAccountsOpen: (b: boolean) => void;
  /** selected profile id ("" = none yet) */
  selected: string;
  selectProfile: (id: string) => Promise<void>;
  profiles: ProfileView[];
  /** newest Minecraft version with an MLBClient build (first-start default) */
  defaultMc: string;
  installDefault: (client: Client, mc: string, repair?: boolean) => Promise<void>;
  /** bumps after every refresh, so views can reload their own data */
  tick: number;
  refresh: () => Promise<void>;
  refreshAccounts: () => Promise<void>;
  accountsLoaded: boolean;
  install: (v: string, repair?: boolean) => Promise<void>;
  cancel: (v: string) => void;
  play: (v: string) => Promise<void>;
  saveSettings: (s: Settings) => Promise<boolean>;
  playJoin: (v: string, server: string) => Promise<void>;
  me: ShopMe | null; refreshMe: () => Promise<void>; setMe: (m: ShopMe) => void;
  /** Opens the shop on the website, signed in; path = part of it, e.g. "/wings/angel". */
  openShop: (path?: string) => void;
  playtime: Record<string, number>;
}

const LauncherCtx = createContext<Ctx | null>(null);
export const useLauncher = () => {
  const c = useContext(LauncherCtx);
  if (!c) throw new Error("no launcher context");
  return c;
};

export function LauncherProvider({ children }: { children: ReactNode }) {
  const [view, setView] = useState<View>(() => ((window as unknown as { __MLB_PREVIEW_VIEW__?: View }).__MLB_PREVIEW_VIEW__) || "home");
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [settings, setSettings] = useState<Settings | null>(null);
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [statuses, setStatuses] = useState<VersionStatus[]>([]);
  const [profiles, setProfiles] = useState<ProfileView[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [tick, setTick] = useState(0);
  const [progress, setProgress] = useState<Record<string, Progress | undefined>>({});
  const [installing, setInstalling] = useState<Set<string>>(new Set());
  const [running, setRunning] = useState<Set<string>>(new Set());
  const [consoleLines, setConsole] = useState<Record<string, string[]>>({});
  const [accounts, setAccounts] = useState<AccountList>({ selected: null, accounts: [] });
  const [accountsLoaded, setAccountsLoaded] = useState(false);
  const [update] = useState<UpdateInfo | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [accountsOpen, setAccountsOpen] = useState(false);
  const [me, setMe] = useState<ShopMe | null>(null);
  const [playtime, setPlaytime] = useState<Record<string, number>>({});
  const meRef = useRef<ShopMe | null>(null);
  meRef.current = me;
  const shopOpened = useRef(0);
  const toastId = useRef(1);
  const profilesRef = useRef<ProfileView[]>([]);
  profilesRef.current = profiles;
  const settingsRef = useRef<Settings | null>(null);
  settingsRef.current = settings;
  const autoTried = useRef<Set<string>>(new Set());

  const dismiss = useCallback((id: number) => setToasts((l) => l.filter((x) => x.id !== id)), []);
  const toast = useCallback((tt: Omit<Toast, "id">) => {
    const id = toastId.current++;
    setToasts((l) => [...l.slice(-3), { ...tt, id }]);
    if (tt.kind !== "error") setTimeout(() => dismiss(id), 4500);
  }, [dismiss]);

  const refresh = useCallback(async () => {
    try {
      setStatuses(await api.statuses("mlb"));
      const pv = await api.profiles();
      setProfiles(pv.profiles);
      setSelectedId(pv.selected ?? "");
      setRunning(new Set(await api.running()));
      setTick((n) => n + 1);
    } catch (e) {
      toast({ kind: "error", text: errText(e) });
    }
  }, [toast]);

  const refreshAccounts = useCallback(async () => {
    try { setAccounts(await api.accounts()); } finally { setAccountsLoaded(true); }
  }, []);

  // startup
  useEffect(() => {
    (async () => {
      const s = await api.getSettings();
      setLang(s.language);
      setSettings(s);
      try {
        setInfo(await api.appInfo());
        setCatalog(await api.catalog());
      } catch (e) {
        toast({ kind: "error", text: errText(e) });
      }
      await refresh();
      await refreshAccounts();
      api.playtime().then(setPlaytime).catch(() => {});
      startAutoCheck(() => settingsRef.current?.auto_update_check ?? true);
    })();
  }, [refresh, refreshAccounts, toast]);

  // events from the backend
  useEffect(() => {
    const un = [
      listen<Progress>("install-progress", (e) => setProgress((p) => ({ ...p, [e.payload.version]: e.payload }))),
      listen<GameLine>("game-log", (e) =>
        setConsole((c) => {
          const lines = [...(c[e.payload.version] ?? []), e.payload.line];
          return { ...c, [e.payload.version]: lines.slice(-200) };
        })),
      listen<GameExit>("game-exit", (e) => {
        api.playtime().then(setPlaytime).catch(() => {});
        setRunning((r) => { const n = new Set(r); n.delete(e.payload.version); return n; });
        if (e.payload.crashed && e.payload.code !== 0) {
          toast({ kind: "error", text: t("exit.crashed", { c: String(e.payload.code ?? "?") }) });
        } else {
          toast({ kind: "info", text: t("exit.ok") });
        }
      }),
    ];
    return () => { un.forEach((p) => p.then((f) => f())); };
  }, [toast]);

  const defaultMc = useMemo(() => (catalog?.versions ?? []).find((v) => clientBuild(v))?.minecraft ?? "", [catalog]);
  // without a choice the first profile is used
  const selected = useMemo(() => {
    if (selectedId && profiles.some((p) => p.id === selectedId)) return selectedId;
    return profiles.find((p) => p.client === "mlb")?.id ?? profiles[0]?.id ?? "";
  }, [selectedId, profiles]);

  const saveSettings = useCallback(async (s: Settings) => {
    try {
      const saved = await api.saveSettings(s);
      setSettings(saved);
      setLang(saved.language);
      await refresh();
      return true;
    } catch (e) {
      toast({ kind: "error", text: errText(e) });
      return false;
    }
  }, [refresh, toast]);

  const selectProfile = useCallback(async (id: string) => {
    setSelectedId(id);
    try { await api.profileSelect(id); } catch (e) { toast({ kind: "error", text: errText(e) }); }
  }, [toast]);

  const installDefault = useCallback(async (client: Client, mc: string, repair = false) => {
    const id = defaultId(client, mc);
    setInstalling((s) => new Set(s).add(id));
    setProgress((p) => ({ ...p, [id]: undefined }));
    try {
      await api.install(mc, client, repair);
      toast({ kind: "ok", text: `Runyx Client ${mc}: ${t("status.ready")}` });
    } catch (e) {
      const text = errText(e);
      if (text !== "Cancelled") {
        toast({ kind: "error", text, action: { label: t("common.retry"), run: () => installDefault(client, mc, repair) } });
      }
    } finally {
      setInstalling((s) => { const n = new Set(s); n.delete(id); return n; });
      setProgress((p) => ({ ...p, [id]: undefined }));
      await refresh();
    }
  }, [refresh, toast]);

  const install = useCallback(async (v: string, repair = false) => {
    setInstalling((s) => new Set(s).add(v));
    setProgress((p) => ({ ...p, [v]: undefined }));
    try {
      await api.profileInstall(v, repair);
      const name = profilesRef.current.find((p) => p.id === v)?.name ?? v;
      toast({ kind: "ok", text: `${name}: ${t("status.ready")}` });
    } catch (e) {
      const text = errText(e);
      if (text !== "Cancelled") {
        toast({ kind: "error", text, action: { label: t("common.retry"), run: () => install(v, repair) } });
      }
    } finally {
      setInstalling((s) => { const n = new Set(s); n.delete(v); return n; });
      setProgress((p) => ({ ...p, [v]: undefined }));
      await refresh();
    }
  }, [refresh, toast]);

  // Automatic client updates: a profile whose MLBClient build is older than the catalog's (status
  // "update") is updated in the background - verified download first, the old jar is only removed afterwards.
  // Never while that profile runs, and at most once per profile and launcher start (an error stays visible).
  useEffect(() => {
    if (!getAutoClient()) return;
    for (const p of profiles) {
      if (p.status?.status !== "update" || running.has(p.id) || installing.has(p.id) || autoTried.current.has(p.id)) continue;
      autoTried.current.add(p.id);
      toast({ kind: "info", text: t("upd.client_auto", { n: p.name }) });
      install(p.id);
    }
  }, [profiles, running, installing, install, toast]);

  const cancel = useCallback((v: string) => { api.cancelInstall(v); }, []);

  const play = useCallback(async (v: string) => {
    if (!info?.dev_offline && !accounts.selected) {
      setAccountsOpen(true);
      return;
    }
    try {
      setConsole((c) => ({ ...c, [v]: [] }));
      await api.launch(v);
      setRunning((r) => new Set(r).add(v));
    } catch (e) {
      toast({ kind: "error", text: errText(e) });
      await refresh();
    }
  }, [accounts.selected, info, refresh, toast]);

  const playJoin = useCallback(async (v: string, server: string) => {
    if (!info?.dev_offline && !accounts.selected) {
      setAccountsOpen(true);
      return;
    }
    try {
      setConsole((c) => ({ ...c, [v]: [] }));
      await api.launch(v, server);
      setRunning((r) => new Set(r).add(v));
    } catch (e) {
      toast({ kind: "error", text: errText(e) });
      await refresh();
    }
  }, [accounts.selected, info, refresh, toast]);

  const refreshMe = useCallback(async () => {
    if (!accounts.selected) { setMe(null); return; }
    try { setMe(await api.shopMe()); } catch { /* offline: keep the last value */ }
  }, [accounts.selected]);

  const openShop = useCallback((path = "") => {
    shopOpened.current = Date.now();
    api.openShop(path).catch((e) => toast({ kind: "error", text: errText(e) }));
  }, [toast]);
  // back from the website: show the new balance and what was unlocked there; for 15 minutes also every 20 seconds, for
  // players who have browser and launcher side by side
  useEffect(() => {
    let last = 0;
    const back = async () => {
      if (!shopOpened.current || !accounts.selected || Date.now() - last < 4000) return;
      last = Date.now();
      try {
        const m = await api.shopMe(), had = meRef.current;
        setMe(m);
        const n = had && had.uuid === m.uuid ? m.owned.filter((x) => !had.owned.includes(x)).length : 0;
        if (n > 0) toast({ kind: "ok", text: t(n === 1 ? "shop.new_one" : "shop.new_many", { n }), action: { label: t("nav.cosmetics"), run: () => setView("cosmetics") } });
      } catch { /* offline: keep the last value */ }
    };
    window.addEventListener("focus", back);
    const id = setInterval(() => { if (Date.now() - shopOpened.current < 15 * 60_000) void back(); }, 20_000);
    return () => { window.removeEventListener("focus", back); clearInterval(id); };
  }, [accounts.selected, toast]);

  // credits for the account card, presence for friends ("in the launcher") every minute
  useEffect(() => {
    if (!accounts.selected) { setMe(null); return; }
    refreshMe();
    const ping = () => api.sync("presence", { state: "launcher" }).catch(() => {});
    ping();
    const id = setInterval(ping, 60_000);
    return () => clearInterval(id);
  }, [accounts.selected, refreshMe]);

  const value: Ctx = {
    view, setView, info, settings, catalog, statuses, progress, installing, running, consoleLines, accounts,
    update, toasts, toast, dismiss, accountsOpen, setAccountsOpen, selected, selectProfile, profiles,
    defaultMc, installDefault, tick,
    refresh, refreshAccounts, accountsLoaded, install, cancel, play, saveSettings, playJoin, me, refreshMe, setMe, openShop, playtime,
  };
  return <LauncherCtx.Provider value={value}>{children}</LauncherCtx.Provider>;
}
