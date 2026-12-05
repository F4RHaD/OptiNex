// Backend bridge: waits for the lazy-loaded invoke instead of racing it.
// Dev mock: append ?mock=1 to the page URL to render a fake RadarUpdate
// (layout/UX verification without TSETMC access). Never active by default.
import type { RadarUpdate, Settings } from "./types";
import { MOCK_SETTINGS, MOCK_UPDATE } from "./mock";

declare global {
  interface Window {
    __TAURI__?: unknown;
  }
}

const mockMode =
  typeof window !== "undefined" &&
  new URLSearchParams(window.location.search).get("mock") === "1";

const hasTauri =
  !mockMode &&
  typeof window !== "undefined" &&
  (window.__TAURI__ !== undefined || window.location.protocol === "tauri:" || window.location.hostname === "tauri.localhost");

type Invoke = (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;

// Resolved lazily but *awaited* by every call — the old version raced the dynamic
// import and calls issued during app start silently failed (blank settings panel).
let invokePromise: Promise<Invoke | null> | null = null;

function getInvoke(): Promise<Invoke | null> {
  if (!hasTauri) return Promise.resolve(null);
  if (!invokePromise) {
    invokePromise = import("@tauri-apps/api/core")
      .then((m) => m.invoke as Invoke)
      .catch(() => null);
  }
  return invokePromise;
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const invoke = await getInvoke();
  if (!invoke) throw new Error("backend not ready");
  return invoke(cmd, args) as Promise<T>;
}

export async function getDashboard(): Promise<RadarUpdate> {
  if (mockMode) return MOCK_UPDATE;
  return call<RadarUpdate>("get_dashboard");
}
export async function getSettings(): Promise<Settings> {
  if (mockMode) return MOCK_SETTINGS;
  return call<Settings>("get_settings");
}
export async function saveSettings(s: Settings): Promise<Settings> {
  if (mockMode) return s;
  return call<Settings>("set_settings", { settings: s });
}
export async function triggerRefresh(): Promise<void> {
  if (mockMode) return;
  await call<void>("trigger_refresh");
}

/// Open the Mofid (bv.emofid.com) technical chart of an instrument in the
/// system browser via the tauri opener plugin; falls back to window.open.
export async function openChart(isin: string, symbol: string): Promise<void> {
  const url = `https://bv.emofid.com/advanced-chart/${encodeURIComponent(isin)}/${encodeURIComponent(symbol)}`;
  const opener = (await import("@tauri-apps/plugin-opener").catch(() => null))?.openUrl;
  if (opener) {
    await opener(url);
  } else if (typeof window !== "undefined") {
    window.open(url, "_blank", "noopener");
  }
}

export { hasTauri, mockMode };
