// Launcher look: "winter" (default in the Winter Update), "sakura" or "classic". Stored per computer; applied as <html data-theme>.
import { winterOver } from "./season";

export type Theme = "winter" | "sakura" | "classic";
const KEY = "mlb.theme";
const WINTER_SEEN = "mlb.theme.winter2026";

export function getTheme(): Theme {
  const over = winterOver();
  try {
    if (over) {
      // after Christmas the winter look is gone: a stored "winter" choice becomes "classic" once
      const v = localStorage.getItem(KEY);
      if (v !== "classic" && v !== "sakura") localStorage.setItem(KEY, "classic");
      return v === "sakura" ? "sakura" : "classic";
    }
    // the Winter Update switches everybody to the winter look once; afterwards the choice is kept
    if (!localStorage.getItem(WINTER_SEEN)) {
      localStorage.setItem(WINTER_SEEN, "1");
      localStorage.setItem(KEY, "winter");
    }
    const v = localStorage.getItem(KEY);
    return v === "classic" || v === "sakura" ? v : "winter";
  } catch {
    return over ? "classic" : "winter";
  }
}

const listeners = new Set<(t: Theme) => void>();

export function applyTheme(t: Theme = getTheme()) {
  document.documentElement.dataset.theme = t;
}

export function setTheme(t: Theme) {
  try {
    localStorage.setItem(KEY, t);
  } catch {
    // the theme just is not remembered
  }
  applyTheme(t);
  listeners.forEach((l) => l(t));
}

export function onTheme(l: (t: Theme) => void) {
  listeners.add(l);
  return () => { listeners.delete(l); };
}
