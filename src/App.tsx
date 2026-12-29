import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  Home as HomeIcon, LayoutGrid, ShoppingBag, Shirt, Coins, UserSquare2, Puzzle, Settings as Cog, Minus, Square, X,
  CheckCircle2, AlertTriangle, Info, ChevronsUpDown, Gift, ExternalLink,
} from "lucide-react";
import { useState } from "react";
import backdropUrl from "./assets/backdrop.webp";
import { useLauncher, type View } from "./store";
import { t, type Key } from "./i18n";
import { RunyxMark } from "./components/Logo";
import { Face } from "./components/Face";
import Home from "./views/Home";
import Profiles from "./views/Profiles";
import Credits from "./views/Credits";
import SettingsView from "./views/Settings";
import Accounts from "./views/Accounts";
import Cosmetics from "./views/Cosmetics";
import Skins from "./views/Skins";
import Mods from "./views/Mods";
import Login from "./views/Login";
import Gifts from "./views/Gifts";
import { ErrorBoundary } from "./components/ErrorBoundary";
import type { HomeTab } from "./views/Home";

const HOME_TABS: { id: HomeTab; key: Key }[] = [
  { id: "play", key: "ng.play" }, { id: "news", key: "ng.news" }, { id: "servers", key: "ng.servers" }, { id: "friends", key: "ng.friends" },
];

/** "shop" is no page: it opens the shop on the website. */
type NavItem = { id: View | "shop"; icon: typeof HomeIcon; key: Key } | "sep";
const NAV: NavItem[] = [
  { id: "home", icon: HomeIcon, key: "nav.home" },
  { id: "profiles", icon: LayoutGrid, key: "nav.profiles" },
  "sep",
  { id: "shop", icon: ShoppingBag, key: "nav.shop" },
  { id: "cosmetics", icon: Shirt, key: "nav.cosmetics" },
  { id: "credits", icon: Coins, key: "nav.credits" },
  { id: "gifts", icon: Gift, key: "nav.gifts" },
  "sep",
  { id: "skins", icon: UserSquare2, key: "nav.skins" },
  { id: "mods", icon: Puzzle, key: "nav.mods" },
  { id: "settings", icon: Cog, key: "nav.settings" },
];

function WindowButtons() {
  const win = getCurrentWindow();
  return (
    <>
      <button className="win" onClick={() => win.minimize()} aria-label="Minimize"><Minus size={16} /></button>
      <button className="win" onClick={() => win.toggleMaximize()} aria-label="Maximize"><Square size={13} /></button>
      <button className="win close" onClick={() => win.close()} aria-label="Close"><X size={17} /></button>
    </>
  );
}

function Toasts() {
  const L = useLauncher();
  return (
    <div className="toasts" role="status">
      {L.toasts.map((x) => (
        <div key={x.id} className={`toast ${x.kind}`}>
          {x.kind === "error" ? <AlertTriangle size={17} color="var(--danger)" /> : x.kind === "ok" ? <CheckCircle2 size={17} color="var(--good)" /> : <Info size={17} color="var(--petal)" />}
          <div className="msg">{x.text}</div>
          {x.action && <button className="btn small" onClick={() => { L.dismiss(x.id); x.action!.run(); }}>{x.action.label}</button>}
          <button className="win" style={{ width: 26, height: 26 }} onClick={() => L.dismiss(x.id)} aria-label="Close"><X size={14} /></button>
        </div>
      ))}
    </div>
  );
}

export default function App() {
  const L = useLauncher();
  const active = L.accounts.accounts.find((a) => a.uuid === L.accounts.selected);
  const [homeTab, setHomeTab] = useState<HomeTab>("play");
  const [skipped, setSkipped] = useState(() => { try { return sessionStorage.getItem("mlb-login-skip") === "1"; } catch { return false; } });
  if (!L.settings) return <div className="app ng" />;

  if (L.accountsLoaded && L.accounts.accounts.length === 0 && !skipped) {
    return (
      <div className="app ng login-ng" data-view="login">
        <div className="backdrop" style={{ backgroundImage: `url(${backdropUrl})` }} aria-hidden="true" />
        <header className="bar login-bar" data-tauri-drag-region>
          <div className="drag" data-tauri-drag-region />
          <WindowButtons />
        </header>
        <Login onSkip={() => { try { sessionStorage.setItem("mlb-login-skip", "1"); } catch { /* ignore */ } setSkipped(true); }} />
        <Toasts />
      </div>
    );
  }

  const current = NAV.find((n): n is Exclude<NavItem, "sep"> => n !== "sep" && n.id === L.view);
  const loc = L.settings.language === "de" ? "de-DE" : "en-GB";
  return (
    <div className="app ng" data-view={L.view} data-sub={L.view === "home" ? homeTab : undefined}>
      <div className="backdrop" style={{ backgroundImage: `url(${backdropUrl})` }} aria-hidden="true" />
      <nav className="rail" aria-label="Runyx Client">
        <div className="logo" data-tauri-drag-region><RunyxMark size={44} /></div>
        {NAV.map((n, i) => n === "sep" ? <div key={`s${i}`} className="sep" /> : (
          <button key={n.id} aria-current={L.view === n.id ? "page" : undefined} aria-label={n.id === "shop" ? t("shop.web") : t(n.key)} onClick={() => n.id === "shop" ? L.openShop() : L.setView(n.id)}>
            <n.icon size={20} strokeWidth={1.8} />{n.id === "shop" && <ExternalLink size={10} className="out" />}
            <span className="tip">{n.id === "shop" ? t("shop.web") : t(n.key)}</span>
          </button>
        ))}
        <div className="grow" />
      </nav>
      <div className="main">
        <header className="bar" data-tauri-drag-region>
          {L.view === "home" ? (
            <div className="tabs" role="tablist">
              {HOME_TABS.map((x) => (
                <button key={x.id} role="tab" aria-selected={homeTab === x.id} onClick={() => setHomeTab(x.id)}>{t(x.key)}</button>
              ))}
            </div>
          ) : <span className="title" data-tauri-drag-region>{current ? t(current.key) : ""}</span>}
          <div className="drag" data-tauri-drag-region />
          {active && L.me && <button className="pill" onClick={() => L.setView("credits")}><Coins size={15} /><b className="num">{L.me.credits.toLocaleString(loc)}</b></button>}
          <button className="pill" onClick={() => L.setAccountsOpen(true)}>
            <span className="face"><Face skin={active?.skin ?? ""} size={20} /></span>{active?.name ?? t("acc.add")}<ChevronsUpDown size={14} className="t-faint" />
          </button>
          <WindowButtons />
        </header>
        <main className="content">
          <ErrorBoundary resetKey={L.view}>
          {L.view === "home" && <Home tab={homeTab} />}
          {L.view === "profiles" && <Profiles />}
          {L.view === "credits" && <Credits />}
          {L.view === "gifts" && <Gifts />}
          {L.view === "cosmetics" && <Cosmetics />}
          {L.view === "skins" && <Skins />}
          {L.view === "settings" && <SettingsView />}
          {L.view === "mods" && <Mods />}
          </ErrorBoundary>
        </main>
      </div>
      {L.accountsOpen && <Accounts />}
      <Toasts />
    </div>
  );
}
