import shopSample from "./shop-sample.json";
export {};
// Browser preview of the launcher (dev only, loaded by preview.html, never part of the app build): answers the
// Tauri commands with sample data so every screen can be looked at and screenshotted without Windows.
// ?view=<id> opens a view directly, ?empty=1 shows a player without credits history or profiles.
const q = new URLSearchParams(location.search);
const empty = q.get("empty") === "1";
const now = Date.now();
const day = 86400000;

const launch = { memory_mb: null, java_path: null, width: null, height: null, fullscreen: null, jvm_args: null };
const status = (id: string, mc: string, st: string) => ({ id, minecraft: mc, client: "mlb", status: st, installed: null, problems: [] });
const profiles = empty ? [] : [
  { id: "26.4", name: "Runyx Client 26.4", client: "mlb", minecraft: "26.4", own_fabric_api: false, pack: null, color: 0,
    created: new Date(now - 9 * day).toISOString(), last_played: new Date(now - 3600e3).toISOString(), launch, performance: true, perf: { state: "active", version: "0.1.0", reason: null }, status: status("26.4", "26.4", "ready") },
  { id: "p-1a2b3c4d", name: "Survival with friends", client: "mlb", minecraft: "26.3", own_fabric_api: false, pack: null, color: 3,
    created: new Date(now - 30 * day).toISOString(), last_played: new Date(now - 2 * day).toISOString(),
    launch: { ...launch, memory_mb: 6144 }, performance: null, perf: { state: "off", version: null, reason: null }, status: status("p-1a2b3c4d", "26.3", q.get("update") ? "update" : "ready") },
  { id: "p-9f8e7d6c", name: "Fabulously Optimized", client: "mlb", minecraft: "1.21.11", own_fabric_api: true,
    pack: { name: "Fabulously Optimized", version: "9.2", format: "modrinth" }, color: 5,
    created: new Date(now - 60 * day).toISOString(), last_played: null, launch, performance: true, perf: { state: "unavailable", version: null, reason: "" }, status: status("p-9f8e7d6c", "1.21.11", "not_installed") },
];
const build = (mc: string) => ({ version: "1.1.0", file: `mlbclient-mc${mc}-1.0.0.jar`, sha256: "", size: 4_100_000 });
const catalog = {
  schema: 1, news_url: "", update_url: "", source: "bundled",
  links: { website: "https://runyxclient.vercel.app", discord: "", bugs: "" },
  versions: ["26.4", "26.3", "26.2", "26.1.2", "1.21.11"].map((mc) => ({ minecraft: mc, loader: "0.20.1", fabric_api: "x", java: 25, mlbclient: build(mc) })),
};
const history = empty ? [] : [
  { t: now - 2 * 3600e3, r: "buy", a: -300, b: 1240, i: "victory" },
  { t: now - 5 * 3600e3, r: "creator", a: 30, b: 1540, i: "dance" },
  { t: now - 20 * 3600e3, r: "daily", a: 80, b: 1510, s: 4 },
  { t: now - 44 * 3600e3, r: "daily", a: 70, b: 1430, s: 3 },
  { t: now - 3 * day, r: "buy", a: -400, b: 1360, i: "c:infinity_wings" },
  { t: now - 3.2 * day, r: "daily", a: 60, b: 1760, s: 2 },
  { t: now - 4 * day, r: "welcome", a: 100, b: 1700 },
];
const handlers: Record<string, (a: any) => unknown> = {
  app_info: () => ({ version: "1.1.0", os: "windows", launcher_dir: "C:/Users/Player/AppData/Roaming/MLBClient Launcher", total_ram_mb: 16384, catalog_source: "bundled", dev_offline: false }),
  get_settings: () => ({ game_dir: "C:/Users/Player/AppData/Roaming/.mlbclient", memory_mb: 4096, java_path: "", width: 1280, height: 720, fullscreen: false,
    auto_update_check: true, language: q.get("lang") || "de", language_chosen: true, selected_version: "26.4", keep_open: true }),
  save_settings: (a) => a.settings,
  get_catalog_cmd: () => catalog,
  loader_options: (a) => [
    { kind: "vanilla", title: "Vanilla", experimental: false, warning: null, client: false, version: { version: "", stable: true }, problem: null },
    { kind: "fabric", title: "Fabric", experimental: false, warning: null, client: true, version: { version: "0.20.1", stable: true }, problem: null },
    { kind: "quilt", title: "Quilt", experimental: true, warning: "There might be bugs.", client: true, version: a.minecraft === "26.4" ? null : { version: "0.30.2", stable: true }, problem: null },
    { kind: "forge", title: "Forge", experimental: false, warning: null, client: false, version: { version: "67.0.8", stable: false }, problem: null },
    { kind: "neoforge", title: "NeoForge", experimental: true, warning: "There might be bugs.", client: false, version: { version: "26.4.0.11-beta", stable: false }, problem: null },
  ],
  profiles_list: () => ({ selected: profiles[0]?.id ?? null, profiles }),
  version_statuses: () => catalog.versions.map((v) => status(v.minecraft, v.minecraft, v.minecraft === "26.4" ? "ready" : "not_installed")),
  accounts: () => q.get("noacc") ? { selected: null, accounts: [] } : ({ selected: "40476d9b19a5499aa6990cdf136324eb", accounts: [{ uuid: "40476d9b19a5499aa6990cdf136324eb", name: "1fachJonaz_", skin: "", added_at: "" }] }),
  shop_me: () => ({ uuid: "40476d9b19a5499aa6990cdf136324eb", name: "1fachJonaz_", credits: empty ? 0 : 1240, streak: 4, can_claim: true,
    next_claim: now + 6 * 3600e3, first_claim: empty, personal: [["azure_wings", "wings", "Signature Wings"], ["azure_storm", "aura", "Azure Storm Aura"], ["azure_crown", "head", "Frozen Crown"], ["azure_guardian", "shoulder", "Azure Guardian"], ["azure_cosmic", "cape", "Cosmic Cape"]].map(([item, slot, name]) => ({ id: (slot === "cape" ? "cape:" : "c:") + item, item, slot, name, collection: "azure" })), owned: ["wave", "spin", "victory", "petal_dance", "c:sakura_wings", "c:infinity_wings", "c:crown_frost", "azure_signature", "c:azure_wings", "c:azure_storm", "c:azure_crown", "c:azure_guardian", "cape:azure_cosmic"] }),
  shop_info: () => ({ ...shopSample, now }),
  shop_claim: () => ({ reward: 90, welcome: 0, credits: 1330, streak: 5, next_claim: now + day }),
  playtime: () => ({ "26.4": 54000, "p-1a2b3c4d": 191000 }),
  running_versions: () => [],
  news: () => [
    { version: "1.1.0", date: "2026-12-27", title: "MLBClient is now Runyx Client", lines: ["New name, new logo and a new launcher", "Mystery Gifts: one free gift every day", "World hosting: invite friends into your world"] },
    { version: "0.2.2", date: "2026-12-05", title: "Winter Update", lines: ["Advent calendar", "Winter cosmetics"] },
  ],
  servers_list: () => [{ name: "Hypixel", address: "mc.hypixel.net" }],
  server_ping: (a) => ({ address: a.address, online: true, players: 31245, max: 200000, ping: 38, motd: "", version: "26.4", icon: "" }),
  check_update: () => null,
  mods_list: () => [
    { file: "mlbclient-mc26.4-1.0.0.jar", title: "MLBClient", source: "", id: "", icon: "", version: "1.1.0", enabled: true, managed: true, dependency: false, size: 5877125 },
    { file: "fabric-api-0.169.3+26.4.jar", title: "Fabric API", source: "", id: "", icon: "", version: "0.169.3", enabled: true, managed: true, dependency: false, size: 2400000 },
    { file: "sodium.jar", title: "Sodium", source: "modrinth", id: "AANobbMI", icon: "", version: "0.7.3", enabled: true, managed: false, dependency: false, size: 1300000 },
    { file: "appleskin.jar", title: "AppleSkin", source: "modrinth", id: "EsAfCjCV", icon: "", version: "3.0.10", enabled: false, managed: false, dependency: false, size: 176000 },
  ],
  content_list: (a) => a.kind === "shader" ? [{ file: "ComplementaryReimagined_r5.5.zip", title: "Complementary Shaders - Reimagined", icon: "", version: "r5.5", size: 3400000, folder: false }] : [{ file: "FreshAnimations.zip", title: "Fresh Animations", icon: "", version: "1.10", size: 900000, folder: false }],
  content_search: () => ({ hits: [{ source: "modrinth", id: "abc", slug: "x", title: "Faithful 32x", description: "The classic look in higher resolution.", author: "Faithful", icon: "", downloads: 4200000, url: "" }], total: 1 }),
  profile_worlds: () => [{ folder: "Survival", modified: now - 3600e3, size: 182000000, icon: "" }, { folder: "Creative Test", modified: now - 5 * day, size: 12000000, icon: "" }],
  profile_screenshots: () => [],
  mods_search: () => ({ hits: [], total: 0 }),
  profile_install: () => null,
  skin_get: () => ({ url: "", variant: "classic", data: "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAYAAACqaXHeAAABjUlEQVR4Xu3YYWrCUBBF4Wyty+ku3UpX0mpBiN+r6MRyTR5z4GCId4Y7/nRZHvDx+fX9iu47HB5U1X2Hw4Oquu9weFBV9x0OD6rqvsPhQVXddzg8qKr7DocHVXXf7rBwWvv8xel0+s1dPtfPt6mNWCitfS5cD9XrjO/XP0wZC6W1z+ZDlo2zFkprnzgW0nNkePfMd89qnzgWuueyOnb9/Kr2iWOhe56jN/r9Vm/bvAELpbXP27GgmhfzVd0n5tV8GReqeTFf1X1iXs2XcaGaF/NV3Sfm1XwZF6p5MV/VfWJezT/EBbPpvQMOzKb3Djgwm9474MBseu+AA7PpvQMOzKb3Djgwm9474MBseu+AA7PpvQMOzKb3Djgwm9474MBsem/TNE3TNE3TNE3TNM2/4x8Sal7Mq/ndYWE1L+bV/O6wsJoX82p+d1hYzYt5Nf92LJjWPnEslNY+cSyU1j5xLJTWPnEslNY+cSyU1j5xLJTWPnEslNY+cSyU1j5xLJTWPnEslNY+cSyU1j5VfgBfmGPbwxiRKgAAAABJRU5ErkJggg==" }),
  detect_java: () => [],
  sync_post: (a) => {
    if (a.path === "history") return { entries: history };
    if (a.path === "creator_me") return { supporting: empty ? null : "jonas", since: now - 3 * day, change_after: now + 11 * day, creator: null };
    if (a.path === "creator_set") {
      if (a.body.code === "nope") throw "unknown code";
      return { ok: true, code: a.body.code || null, since: now };
    }
    if (a.path === "friends") return { friends: [{ uuid: "f19b920ac4634e229676f4a4541d9de1", name: "Hans_GIG", online: true, state: "ingame", version: "26.4" }], incoming: [], outgoing: [] };
    if (a.path === "my_looks") return { looks: { wings: "maple_wings", head: "crown_royal" } };
    // Mystery Gifts: ?gift=open shows today's box, ?gift=done the opened state; opening reveals a cosmetic
    const gift = q.get("gift") || "open";
    const won = q.get("won") === "credits" ? { kind: "credits", amount: 150 }
      : { kind: "item", id: "c:phoenix", type: "cosmetic", name: "Phoenix Wings", slot: "wings", item: "phoenix", rarity: null };
    if (a.path === "gift_status") return gift === "done"
      ? { enabled: true, from: now - day, available: false, next_at: now + 9 * 3600e3 + 1234e3, last: { ...won, at: now - 3600e3 } }
      : gift === "soon" ? { enabled: false, from: now + day, available: false } : { enabled: true, from: now - day, available: true, last: null };
    if (a.path === "gift") return new Promise((res) => setTimeout(() => res({ ok: true, reward: won, credits: 1240 + (won.kind === "credits" ? 150 : 0), next_at: now + 10 * 3600e3, owned: [] }), 400));
    return { ok: true };
  },
  profile_set_launch: (a) => ({ ...profiles.find((p) => p.id === a.id), launch: a.launch }),
  profile_duplicate: (a) => ({ ...profiles.find((p) => p.id === a.id), id: "p-new", name: a.name }),
  "plugin:event|listen": () => 1,
  "plugin:event|unlisten": () => null,
};
let cb = 1;
(window as any).__TAURI_INTERNALS__ = {
  metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  transformCallback: () => cb++,
  unregisterCallback: () => {},
  invoke: async (cmd: string, args: any) => {
    const h = handlers[cmd];
    if (!h) { console.warn("preview: no mock for", cmd); return null; }
    return h(args ?? {});
  },
};
(window as any).__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => {} };
(window as any).__MLB_PREVIEW_VIEW__ = q.get("view");
