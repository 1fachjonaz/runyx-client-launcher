// Automatic launcher updates (Winter Update).
//
// Uses the Tauri updater: the launcher asks https://mlbclient.vercel.app/launcher/update.json for a newer version,
// downloads the installer, checks its Ed25519 signature against the public key built into the launcher (a file that
// does not match is thrown away, never run) and installs it. On Windows the NSIS installer updates the program
// folder only - settings, accounts, profiles and worlds live in the user data folders and are never touched. On Linux
// the AppImage is replaced. If anything fails, the running launcher stays as it is and the error is shown.
import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";

export type UpdatePhase = "idle" | "checking" | "none" | "available" | "downloading" | "downloaded" | "installing" | "error";

export interface UpdateState {
  phase: UpdatePhase;
  version?: string;
  notes?: string;
  date?: string;
  downloaded: number;
  total: number;
  error?: string;
  checkedAt?: number;
}

type Listener = (s: UpdateState) => void;

let state: UpdateState = { phase: "idle", downloaded: 0, total: 0 };
let pending: Update | null = null;
const listeners = new Set<Listener>();

function set(patch: Partial<UpdateState>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l(state));
}

export function updateState(): UpdateState {
  return state;
}

export function onUpdate(l: Listener): () => void {
  listeners.add(l);
  return () => { listeners.delete(l); };
}

function message(e: unknown): string {
  const s = e instanceof Error ? e.message : String(e);
  if (/signature/i.test(s)) return "signature";
  if (/network|connect|dns|timed? ?out|error sending request|release JSON|fetch/i.test(s)) return "network";
  return s.length > 160 ? s.slice(0, 160) + "..." : s;
}

/** Looks for a newer launcher. Silent=true does not show "you are up to date" (start-up / hourly checks). */
export async function checkForUpdate(): Promise<boolean> {
  if (state.phase === "checking" || state.phase === "downloading" || state.phase === "installing") return false;
  set({ phase: "checking", error: undefined });
  try {
    const u = await check({ timeout: 15000 });
    set({ checkedAt: Date.now() });
    if (!u) {
      pending = null;
      set({ phase: "none" });
      return false;
    }
    pending = u;
    set({ phase: "available", version: u.version, notes: u.body ?? "", date: u.date ?? "" });
    return true;
  } catch (e) {
    set({ phase: "error", error: message(e), checkedAt: Date.now() });
    return false;
  }
}

/** Downloads the found update in the background; its signature is checked before it can be installed. */
export async function downloadUpdate(): Promise<boolean> {
  if (!pending || state.phase === "downloading" || state.phase === "installing") return false;
  if (state.phase === "downloaded") return true;
  const u = pending;
  set({ phase: "downloading", downloaded: 0, total: 0, error: undefined });
  try {
    let got = 0;
    await u.download((ev) => {
      if (ev.event === "Started") set({ total: ev.data.contentLength ?? 0, downloaded: 0 });
      else if (ev.event === "Progress") {
        got += ev.data.chunkLength;
        set({ downloaded: got });
      }
    });
    set({ phase: "downloaded" });
    return true;
  } catch (e) {
    set({ phase: "error", error: message(e) });
    return false;
  }
}

/** Installs the downloaded update and restarts the launcher (call only while no game runs). */
export async function applyUpdate(): Promise<void> {
  if (!pending) return;
  if (state.phase !== "downloaded" && !(await downloadUpdate())) return;
  set({ phase: "installing" });
  try {
    await pending.install();
    await relaunch();
  } catch (e) {
    set({ phase: "error", error: message(e) });
  }
}

/** Checks at start (after a short delay) and then every hour while the launcher is open. */
export function startAutoCheck(enabled: () => boolean) {
  const run = async () => {
    if (!enabled() || state.phase === "downloaded") return;
    const found = await checkForUpdate();
    if (found) await downloadUpdate();
  };
  window.setTimeout(run, 4000);
  window.setInterval(run, 60 * 60 * 1000);
}
