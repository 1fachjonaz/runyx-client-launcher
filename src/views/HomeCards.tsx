import {
  Check, ChevronRight, Download as ImportIcon, Play, Plus, RefreshCw,
  Server as ServerIcon, Trash2, UserPlus, Users, X, Signal,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useLauncher } from "../store";
import { t } from "../i18n";
import { api, errText, type FavServer, type FriendList, type HostInvite, type Looks, type ServerStatus, type ShopCosmetic } from "../api";
import { pic } from "../lib/pics";

// ---------------------------------------------------------------- equipped cosmetics

export function CosmeticsStrip() {
  const L = useLauncher();
  const [items, setItems] = useState<ShopCosmetic[] | null>(null);
  const logged = !!L.accounts.selected;
  useEffect(() => {
    if (!logged) { setItems(null); return; }
    let alive = true;
    (async () => {
      try {
        const [info, mine] = await Promise.all([api.shopInfo(), api.sync<{ looks: Looks }>("my_looks")]);
        if (!alive) return;
        const out: ShopCosmetic[] = [];
        for (const [slot, id] of Object.entries(mine.looks ?? {})) {
          const own = L.me?.personal?.find((x) => x.slot === slot && x.item === id);
          const c = info.cosmetics.find((x) => x.slot === slot && x.item === id) ?? (own && { ...own, price: 0, free: false, on_sale: false });
          if (c) out.push(c);
        }
        setItems(out);
      } catch {
        if (alive) setItems([]);
      }
    })();
    return () => { alive = false; };
  }, [logged, L.view, L.me]);
  return (
    <div className="glass cos-strip">
      <div className="pics">
        {(items ?? []).slice(0, 6).map((c) => (
          <div key={c.id} className="pic" title={c.name}>{pic(c) ? <img src={pic(c)} alt="" /> : null}</div>
        ))}
        {(items ?? []).length === 0 && <div className="pic empty"><Plus size={18} /></div>}
      </div>
      <div className="txt">
        <b>{t("home.cos_title")}</b>
        <span>{!logged ? t("home.cos_login") : items && items.length ? items.map((c) => c.name).join(" · ") : t("home.cos_none")}</span>
      </div>
      <button className="btn" onClick={() => L.setView("cosmetics")}><ChevronRight size={16} />{t("home.cos_open")}</button>
    </div>
  );
}

// ---------------------------------------------------------------- favourite servers

export function ServersCard() {
  const L = useLauncher();
  const [list, setList] = useState<FavServer[]>([]);
  const [status, setStatus] = useState<Record<string, ServerStatus | "loading">>({});
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [addr, setAddr] = useState("");
  const pingAll = useCallback((servers: FavServer[]) => {
    for (const s of servers) {
      setStatus((m) => ({ ...m, [s.address]: "loading" }));
      api.serverPing(s.address).then((r) => setStatus((m) => ({ ...m, [s.address]: r }))).catch(() => {});
    }
  }, []);
  useEffect(() => {
    api.servers().then((s) => { setList(s); pingAll(s); }).catch(() => {});
  }, [pingAll]);
  const add = async () => {
    try {
      const s = await api.serverAdd(name, addr);
      setList(s);
      setAdding(false);
      setName(""); setAddr("");
      pingAll(s.slice(-1));
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    }
  };
  const importGame = async () => {
    try {
      const r = await api.serversImport();
      setList(r.servers);
      L.toast({ kind: "ok", text: t("srv.imported", { n: r.added }) });
      pingAll(r.servers);
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    }
  };
  const remove = async (a: string) => setList(await api.serverRemove(a));
  const busy = L.running.has(L.selected) || L.installing.has(L.selected);
  return (
    <div className="glass home-card">
      <div className="card-head">
        <ServerIcon size={18} /><b>{t("srv.title")}</b>
        <div className="grow" />
        <button className="btn ghost small" onClick={importGame}><ImportIcon size={14} />{t("srv.import")}</button>
        <button className="btn ghost small icon" title={t("srv.refresh")} onClick={() => pingAll(list)}><RefreshCw size={14} /></button>
        <button className="btn small" onClick={() => setAdding(!adding)}><Plus size={14} />{t("srv.add")}</button>
      </div>
      {adding && (
        <div className="add-row">
          <input className="input" placeholder={t("srv.address")} value={addr} onChange={(e) => setAddr(e.target.value)} onKeyDown={(e) => e.key === "Enter" && add()} autoFocus />
          <input className="input" placeholder={t("srv.name")} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && add()} />
          <button className="btn primary small" disabled={!addr.trim()} onClick={add}>{t("srv.save")}</button>
        </div>
      )}
      <div className="card-list">
        {list.length === 0 && <div className="empty-box"><ServerIcon size={26} /><span>{t("srv.empty")}</span></div>}
        {list.map((s) => {
          const st = status[s.address];
          const ok = st && st !== "loading" && st.online;
          return (
            <div key={s.address} className="srv-row">
              <div className="srv-icon">{ok && st.icon ? <img src={st.icon} alt="" /> : <ServerIcon size={18} />}</div>
              <div className="srv-txt">
                <b>{s.name}</b>
                <span>{st === "loading" ? "..." : ok ? (st.motd || s.address) : `${s.address} · ${t("srv.offline")}`}</span>
              </div>
              {ok && <span className="srv-meta"><Users size={12} />{t("srv.players", { n: st.players, m: st.max })}<Signal size={12} />{st.ping} ms</span>}
              <button className="btn small" disabled={busy || !ok || !L.selected} onClick={() => L.playJoin(L.selected, s.address)}><Play size={13} fill="currentColor" />{t("srv.join")}</button>
              <button className="btn ghost small icon" title={t("srv.remove")} onClick={() => remove(s.address)}><Trash2 size={14} /></button>
            </div>
          );
        })}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- friends

export function FriendsCard() {
  const L = useLauncher();
  const [data, setData] = useState<FriendList | null>(null);
  const [invites, setInvites] = useState<HostInvite[]>([]);
  const [adding, setAdding] = useState(false);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const logged = !!L.accounts.selected;
  const timer = useRef<number | null>(null);
  const load = useCallback(async () => {
    if (!logged) return;
    try { setData(await api.sync<FriendList>("friends")); } catch { /* offline */ }
    try { setInvites((await api.sync<{ invites: HostInvite[] }>("host_invites")).invites ?? []); } catch { /* offline or older server */ }
  }, [logged]);
  // a profile that can join the world: the selected one if its Minecraft version fits, else the first that fits
  const profileFor = (version: string) => {
    const fits = L.profiles.filter((p) => p.minecraft === version && p.client === "mlb");
    return fits.find((p) => p.id === L.selected) ?? fits[0] ?? null;
  };
  useEffect(() => {
    load();
    timer.current = window.setInterval(load, 30_000);
    return () => { if (timer.current) window.clearInterval(timer.current); };
  }, [load]);
  const add = async (who: { name?: string; uuid?: string }) => {
    setBusy(true);
    try {
      const r = await api.sync<{ status: string }>("friend_add", who);
      L.toast({ kind: "ok", text: t(r.status === "friends" ? "fr.now" : "fr.sent", { n: who.name ?? "" }) });
      setName(""); setAdding(false);
      await load();
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
    } finally {
      setBusy(false);
    }
  };
  const remove = async (uuid: string) => {
    try { await api.sync("friend_remove", { uuid }); await load(); } catch (e) { L.toast({ kind: "error", text: errText(e) }); }
  };
  return (
    <div className="glass home-card friends">
      <div className="card-head">
        <Users size={18} /><b>{t("fr.title")}</b>
        <div className="grow" />
        {logged && <button className="btn small" onClick={() => setAdding(!adding)}><UserPlus size={14} />{t("fr.add")}</button>}
      </div>
      {adding && (
        <div className="add-row">
          <input className="input" placeholder={t("fr.name")} value={name} maxLength={16} onChange={(e) => setName(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && name.trim() && add({ name: name.trim() })} autoFocus />
          <button className="btn primary small" disabled={busy || !name.trim()} onClick={() => add({ name: name.trim() })}>{t("fr.send")}</button>
        </div>
      )}
      <div className="card-list">
        {!logged && <div className="empty-box"><Users size={26} /><span>{t("fr.login")}</span></div>}
        {logged && invites.length > 0 && (
          <>
            <div className="mini-title">{t("fr.worlds")}</div>
            {invites.map((w) => {
              const prof = profileFor(w.version);
              return (
                <div key={w.host + w.since} className="fr-row">
                  <img className="fr-face" src={`https://mc-heads.net/avatar/${w.host}/32`} alt="" />
                  <div className="fr-txt">
                    <b>{w.world}</b>
                    <span className={w.reachable ? "on" : ""}><i className={`dot ${w.reachable ? "game" : ""}`} />
                      {t("fr.hosted_by", { n: w.name })} · {w.version}{w.reachable ? "" : ` · ${t("fr.unreachable")}`}</span>
                  </div>
                  <div className="grow" />
                  <button className="btn primary small" disabled={!prof || L.running.has(prof.id)} title={prof ? "" : t("fr.need_profile", { v: w.version })}
                    onClick={() => prof && L.playJoin(prof.id, w.address)}><Play size={13} fill="currentColor" />{t("fr.join")}</button>
                </div>
              );
            })}
          </>
        )}
        {logged && data && data.incoming.length > 0 && (
          <>
            <div className="mini-title">{t("fr.requests")}</div>
            {data.incoming.map((r) => (
              <div key={r.uuid} className="fr-row">
                <img className="fr-face" src={`https://mc-heads.net/avatar/${r.uuid}/32`} alt="" />
                <b>{r.name}</b>
                <div className="grow" />
                <button className="btn primary small" onClick={() => add({ uuid: r.uuid, name: r.name })}><Check size={13} />{t("fr.accept")}</button>
                <button className="btn ghost small icon" title={t("fr.decline")} onClick={() => remove(r.uuid)}><X size={14} /></button>
              </div>
            ))}
          </>
        )}
        {logged && data && data.friends.length === 0 && data.incoming.length === 0 && (
          <div className="empty-box"><Users size={26} /><span>{t("fr.empty")}</span></div>
        )}
        {logged && data?.friends.map((f) => (
          <div key={f.uuid} className="fr-row">
            <img className="fr-face" src={`https://mc-heads.net/avatar/${f.uuid}/32`} alt="" />
            <div className="fr-txt">
              <b>{f.name}</b>
              <span className={f.online ? "on" : ""}><i className={`dot ${f.online ? (f.state === "ingame" ? "game" : "ok") : ""}`} />
                {f.online ? (f.state === "ingame" ? `${t("fr.ingame")}${f.version ? ` · ${f.version}` : ""}` : t("fr.launcher")) : t("fr.offline")}</span>
            </div>
            <div className="grow" />
            <button className="btn ghost small icon" title={t("fr.remove")} onClick={() => remove(f.uuid)}><X size={14} /></button>
          </div>
        ))}
        {logged && data && data.outgoing.length > 0 && data.outgoing.map((o) => (
          <div key={o.uuid} className="fr-row pending">
            <img className="fr-face" src={`https://mc-heads.net/avatar/${o.uuid}/32`} alt="" />
            <b>{o.name}</b>
            <span className="small muted">{t("fr.pending")}</span>
            <div className="grow" />
            <button className="btn ghost small icon" onClick={() => remove(o.uuid)}><X size={14} /></button>
          </div>
        ))}
      </div>
    </div>
  );
}
