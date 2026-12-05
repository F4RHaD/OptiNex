import type { RadarUpdate, Settings } from "./types";

declare global {
  interface Window {
    __TAURI__?: unknown;
  }
}

const hasTauri =
  typeof window !== "undefined" &&
  (window.__TAURI__ !== undefined || window.location.protocol === "tauri:" || window.location.hostname === "tauri.localhost");

type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
let invoke: Invoke | null = null;

if (hasTauri) {
  // lazy import keeps vite happy when running in a plain browser
  import("@tauri-apps/api/core")
    .then((m) => { invoke = m.invoke as Invoke; })
    .catch(() => { invoke = null; });
}

export async function getDashboard(): Promise<RadarUpdate> {
  if (invoke) return invoke("get_dashboard") as Promise<RadarUpdate>;
  throw new Error("backend not ready");
}
export async function getSettings(): Promise<Settings> {
  if (invoke) return invoke("get_settings") as Promise<Settings>;
  throw new Error("backend not ready");
}
export async function saveSettings(s: Settings): Promise<Settings> {
  if (invoke) return invoke("set_settings", { settings: s }) as Promise<Settings>;
  throw new Error("backend not ready");
}
export async function triggerRefresh(): Promise<void> {
  if (invoke) await invoke("trigger_refresh");
}
export { hasTauri };
