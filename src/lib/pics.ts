// Menu pictures of the cosmetics (rendered by the mod's cosmetics pipeline) and small shared helpers.
import type { ShopCosmetic } from "../api";

const PICS = import.meta.glob("../assets/cosmetics/*.png", { eager: true, import: "default" }) as Record<string, string>;

export function pic(c: Pick<ShopCosmetic, "slot" | "item">): string | undefined {
  const file = c.slot === "cape" ? `icon_cape_${c.item}` : `icon_${c.item}`;
  // items published after this launcher version: menu picture from the server (cosmetics/tex)
  return PICS[`../assets/cosmetics/${file}.png`] ?? `https://mlbclient-sync.vercel.app/cosmetics/tex/${file}.png`;
}

export function fmtPlaytime(seconds: number): string {
  const m = Math.floor(seconds / 60);
  const h = Math.floor(m / 60);
  return h > 0 ? `${h} h ${m % 60} min` : `${m} min`;
}

export const RARITY_ORDER: Record<string, number> = { mythic: 4, legendary: 3, epic: 2, rare: 1 };
