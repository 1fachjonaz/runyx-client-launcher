// Small per-computer launcher preferences (localStorage).
const AUTO_CLIENT = "mlb.autoClientUpdate";

/** Install new MLBClient builds automatically (default on). */
export function getAutoClient(): boolean {
  try {
    return localStorage.getItem(AUTO_CLIENT) !== "0";
  } catch {
    return true;
  }
}

export function setAutoClient(on: boolean) {
  try {
    localStorage.setItem(AUTO_CLIENT, on ? "1" : "0");
  } catch {
    // not remembered
  }
}
