import { useEffect, useMemo, useState } from "react";
import { Check, ExternalLink, ShoppingBag, Sparkles, Hand } from "lucide-react";
import { useLauncher } from "../store";
import { t, type Key } from "../i18n";
import { api, errText, type Looks, type ShopCosmetic, type ShopInfo } from "../api";
import { pic, RARITY_ORDER } from "../lib/pics";

const SLOTS = ["all", "cape", "head", "back", "wings", "shoulder", "aura"] as const;
type SlotKey = Exclude<(typeof SLOTS)[number], "all">;

// The locker: every owned cosmetic, click to wear it (the server stores the look; the game takes it over on start).
export default function Cosmetics() {
  const L = useLauncher();
  const [info, setInfo] = useState<ShopInfo | null>(null);
  const [looks, setLooks] = useState<Looks>({});
  const [slot, setSlot] = useState<(typeof SLOTS)[number]>("all");
  const [saving, setSaving] = useState(false);
  const logged = !!L.accounts.selected;

  useEffect(() => {
    api.shopInfo().then(setInfo).catch((e) => L.toast({ kind: "error", text: errText(e) }));
    if (logged) {
      api.sync<{ looks: Looks }>("my_looks").then((r) => setLooks(r.looks ?? {})).catch(() => {});
      if (!L.me) L.refreshMe();
    }
  }, [logged]); // eslint-disable-line react-hooks/exhaustive-deps

  const owned = useMemo(() => new Set(L.me?.owned ?? []), [L.me]);
  const known = useMemo<ShopCosmetic[]>(() => [...(L.me?.personal ?? []).map((c) => ({ ...c, price: 0, free: false, on_sale: false })), ...(info?.cosmetics ?? [])], [info, L.me]);
  const items = useMemo(() => known
    .filter((c) => c.free || owned.has(c.id))
    .filter((c) => slot === "all" || c.slot === slot)
    .sort((a, b) => SLOTS.indexOf(a.slot as never) - SLOTS.indexOf(b.slot as never)
      || (RARITY_ORDER[b.rarity ?? ""] ?? 0) - (RARITY_ORDER[a.rarity ?? ""] ?? 0) || a.name.localeCompare(b.name)), [known, owned, slot]);

  const toggle = async (c: ShopCosmetic) => {
    const s = c.slot as SlotKey;
    const next: Looks = { ...looks, [s]: looks[s] === c.item ? "" : c.item };
    for (const k of Object.keys(next) as SlotKey[]) if (!next[k]) delete next[k];
    setLooks(next);
    setSaving(true);
    try {
      await api.sync("equip", { looks: next });
      L.toast({ kind: "ok", text: t("locker.saved") });
    } catch (e) {
      L.toast({ kind: "error", text: errText(e) });
      setLooks(looks);
    } finally {
      setSaving(false);
    }
  };

  const worn = (Object.entries(looks) as [SlotKey, string][])
    .map(([s, id]) => known.find((c) => c.slot === s && c.item === id)).filter(Boolean) as ShopCosmetic[];

  return (
    <div className="view locker">
      <h1>{t("locker.title")}</h1>
      <p className="lead">{t("locker.sub")}</p>
      {!logged && (
        <div className="glass shop-empty">
          <div>{t("home.cos_login")}</div>
          <button className="btn primary small" onClick={() => L.setAccountsOpen(true)}>{t("shop.login_btn")}</button>
        </div>
      )}
      {logged && (
        <>
          <div className="glass worn-bar">
            <div className="mini-title">{t("locker.equipped")}</div>
            <div className="worn">
              {(["cape", "head", "back", "wings", "shoulder", "aura"] as SlotKey[]).map((s) => {
                const c = worn.find((w) => w.slot === s);
                return (
                  <div key={s} className={`worn-slot ${c ? "on" : ""}`} title={c?.name ?? t(`shop.slot.${s}` as Key)}>
                    {c && pic(c) ? <img src={pic(c)} alt="" /> : <span>{t(`shop.slot.${s}` as Key)}</span>}
                  </div>
                );
              })}
            </div>
            <button className="btn small" onClick={() => L.openShop()} title={t("shop.web")}><ShoppingBag size={14} />{t("locker.shop")}<ExternalLink size={13} className="t-faint" /></button>
          </div>
          <div className="slot-chips">
            {SLOTS.map((s) => (
              <button key={s} className={`chip-btn ${slot === s ? "on" : ""}`} onClick={() => setSlot(s)}>
                {s === "all" ? t("locker.all") : t(`shop.slot.${s}` as Key)}
              </button>
            ))}
          </div>
          {items.length === 0 && <div className="glass shop-empty">{t("locker.none")}</div>}
          <div className="cos-grid">
            {items.map((c) => {
              const on = looks[c.slot as SlotKey] === c.item;
              return (
                <button key={c.id} disabled={saving} className={`cos-card glass locker-card ${on ? "worn-on" : ""} ${c.rarity ? `rar-${c.rarity}` : ""}`} onClick={() => toggle(c)}>
                  {c.rarity && <span className={`rar-tag ${c.rarity}`}>{t(`rarity.${c.rarity}` as Key)}</span>}
                  {on && <span className="worn-tag"><Check size={12} /></span>}
                  <div className="cos-pic">{pic(c) ? <img src={pic(c)} alt="" onError={(e) => { e.currentTarget.style.display = "none"; e.currentTarget.parentElement?.classList.add("noimg"); }} /> : <Sparkles size={30} />}</div>
                  <div className="emote-name">{c.name}</div>
                  <div className="cos-slot">{on ? t("locker.unequip") : t("locker.equip")}</div>
                </button>
              );
            })}
          </div>
          <p className="hint" style={{ marginTop: 16 }}><Hand size={13} style={{ verticalAlign: -2 }} /> {t("locker.emotes")}</p>
        </>
      )}
    </div>
  );
}
