// Typed wrappers around the launcher's Rust commands.
import { invoke } from "@tauri-apps/api/core";

export interface Settings {
  game_dir: string;
  memory_mb: number;
  java_path: string;
  width: number;
  height: number;
  fullscreen: boolean;
  auto_update_check: boolean;
  language: string;
  language_chosen?: boolean;
  selected_version: string;
  keep_open: boolean;
  /** own figure in 3D on the home page */
}

export interface ModBuild { version: string; file: string; sha256: string; size: number; url?: string | null }
export interface VersionEntry {
  minecraft: string;
  loader: string;
  fabric_api: string;
  java: number;
  mlbclient?: ModBuild | null; client?: ModBuild | null; performance?: ModBuild | null;
  note?: string | null;
}
export type Client = "mlb";
export const clientName = (_c?: string) => "Runyx Client";
export const defaultId = (_c: string, mc: string) => mc;
export interface Catalog {
  schema: number;
  news_url: string;
  update_url: string;
  links: { website: string; discord: string; bugs: string };
  versions: VersionEntry[];
  source: string;
}
export interface InstallState {
  complete: boolean; minecraft: string; loader: string; fabric_api: string; mlbclient: string; client?: string;
  java_component: string; installed_at: string;
}
export type Status = "unavailable" | "not_installed" | "incomplete" | "update" | "ready";
export interface VersionStatus { id: string; minecraft: string; client: string; status: Status; installed: InstallState | null; problems: string[] }
export type LoaderKind = "vanilla" | "fabric" | "quilt" | "forge" | "neoforge";
/** One modloader for one Minecraft version. `warning` is shown word for word. */
export interface LoaderOption {
  kind: LoaderKind; title: string; experimental: boolean; warning: string | null; client: boolean;
  version: { version: string; stable: boolean } | null; problem: string | null;
}
export const LOADER_TITLE: Record<LoaderKind, string> = { vanilla: "Vanilla", fabric: "Fabric", quilt: "Quilt", forge: "Forge", neoforge: "NeoForge" };
export interface PackInfo { name: string; version: string; format: string }
export interface Profile {
  id: string; name: string; client: Client; minecraft: string; loader?: string | null; own_fabric_api: boolean;
  loader_kind?: LoaderKind;
  pack: PackInfo | null; color: number; created: string; last_played: string | null;
  launch: LaunchOverrides;
  /** Runyx Performance: null = profile from before it existed */
  performance?: boolean | null;
}
/** Runyx Performance in one profile. */
export interface PerfStatus { state: "active" | "off" | "unavailable" | "missing" | "pending"; version: string | null; reason: string | null }
/** Own launch settings of a profile; null = launcher setting. */
export interface LaunchOverrides {
  memory_mb: number | null; java_path: string | null; width: number | null; height: number | null;
  fullscreen: boolean | null; jvm_args: string | null;
}
export type ContentKind = "resourcepack" | "shader" | "modpack";
export interface InstalledPack { file: string; title: string; icon: string; version: string; size: number; folder: boolean }
export interface World { folder: string; modified: number; size: number; icon: string }
export interface Screenshot { file: string; modified: number }
/** One change of the credit balance (server history, newest first). */
export interface CreditEntry { t: number; r: "daily" | "welcome" | "buy" | "creator" | string; a: number; b: number; i?: string; s?: number }
export interface CreatorMe {
  supporting: string | null; since: number | null; change_after: number | null;
  creator: { code: string; name: string; share: number; active: boolean; supporters: number; purchases: number; earned: number } | null;
}
export interface ProfileView extends Profile { status: VersionStatus; perf?: PerfStatus | null }
export interface ProfilesView { selected: string | null; profiles: ProfileView[] }
export interface ImportResult { profile: Profile; files: number; missing: string[] }
export interface PackProgress { phase: string; done: number; total: number; name: string }
export interface SearchPage { hits: ModHit[]; total: number }
export interface Progress {
  version: string; phase: string; step: number; steps: number;
  files_done: number; files_total: number; bytes_done: number; bytes_total: number;
}
export interface Account { uuid: string; name: string; skin: string; added_at: string }
export interface AccountList { selected: string | null; accounts: Account[] }
export interface DeviceCode { user_code: string; verification_uri: string; expires_in: number }
export interface AppInfo {
  version: string; os: string; launcher_dir: string; total_ram_mb: number; catalog_source: string; dev_offline: boolean;
}
export interface NewsEntry { version: string; date: string; title: string; lines: string[] }
export interface UpdateInfo { version: string; url: string; notes: string; newer: boolean }
export interface JavaInstall { path: string; version: string; major: number; source: string }
export interface GameLine { version: string; line: string }
export interface GameExit { version: string; code: number | null; crashed: boolean; seconds: number }

export interface ShopEmote { id: string; price: number; free: boolean; collection: string; on_sale: boolean; rarity?: string }
export interface ShopCosmetic {
  id: string; item: string; slot: string; name: string; price: number; free: boolean; collection: string; on_sale: boolean;
  rarity?: string;
}
export interface ShopCollection { name: string; free?: boolean; limited?: boolean; from?: string; until?: string }
export interface ShopInfo {
  emotes: ShopEmote[]; cosmetics: ShopCosmetic[]; collections: Record<string, ShopCollection>;
  daily: { base: number; step: number; max: number; welcome: number }; ready: boolean; now: number;
}
export interface ShopMe {
  uuid: string; name: string; credits: number; streak: number; can_claim: boolean; next_claim: number;
  first_claim: boolean; owned: string[];
  /** items of a set that belongs to this player alone (not in the shop list) */
  personal?: { id: string; item: string; slot: string; name: string; collection: string }[];
}
export interface ClaimResult { reward: number; welcome: number; credits: number; streak: number; next_claim: number }
export interface FavServer { name: string; address: string }
export interface ServerStatus { address: string; online: boolean; players: number; max: number; ping: number; motd: string; version: string; icon: string }
export interface SkinData { url: string; variant: string; data: string }
export interface Friend { uuid: string; name: string; online: boolean; state: string; version: string }
/** A world an MLBClient friend hosts on their PC and invited you to (the address is only sent to invited friends). */
export interface HostInvite { host: string; name: string; world: string; version: string; address: string; reachable: boolean; since: number }
export interface FriendList { friends: Friend[]; incoming: { uuid: string; name: string }[]; outgoing: { uuid: string; name: string }[] }
export interface ModHit { source: string; id: string; slug: string; title: string; description: string; author: string; icon: string; downloads: number; url: string }
export interface InstalledMod { file: string; title: string; source: string; id: string; icon: string; version: string; enabled: boolean; managed: boolean; dependency: boolean; size: number }
export type Looks = Partial<Record<"cape" | "head" | "back" | "wings" | "shoulder" | "aura", string>>;

export const api = {
  shopInfo: () => invoke<ShopInfo>("shop_info"),
  shopMe: () => invoke<ShopMe>("shop_me"),
  shopClaim: () => invoke<ClaimResult>("shop_claim"),
  /** the shop on the website; path = part of it, e.g. "/wings/angel" */
  openShop: (path = "") => invoke<void>("open_shop", { path }),
  appInfo: () => invoke<AppInfo>("app_info"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  catalog: () => invoke<Catalog>("get_catalog_cmd"),
  statuses: (client: Client = "mlb") => invoke<VersionStatus[]>("version_statuses", { client }),
  install: (version: string, client: Client, repair: boolean) => invoke<void>("install_version", { version, client, repair }),
  profiles: () => invoke<ProfilesView>("profiles_list"),
  profileInstall: (id: string, repair: boolean) => invoke<void>("profile_install", { id, repair }),
  profileCreate: (name: string, client: Client, minecraft: string, color: number, loader: LoaderKind = "fabric") =>
    invoke<Profile>("profile_create", { name, client, minecraft, color, loader }),
  loaderOptions: (minecraft: string) => invoke<LoaderOption[]>("loader_options", { minecraft }),
  profileUpdate: (id: string, name: string, client: Client, minecraft: string, color: number) =>
    invoke<Profile>("profile_update", { id, name, client, minecraft, color }),
  profileDelete: (id: string, files: boolean) => invoke<void>("profile_delete", { id, files }),
  profileSelect: (id: string) => invoke<void>("profile_select", { id }),
  profileFolder: (id: string) => invoke<void>("profile_folder", { id }),
  modpackImport: (path: string) => invoke<ImportResult>("modpack_import", { path }),
  cancelInstall: (version: string) => invoke<void>("cancel_install", { version }),
  uninstall: (version: string) => invoke<void>("uninstall_version", { version }),
  accounts: () => invoke<AccountList>("accounts"),
  loginStart: () => invoke<DeviceCode>("login_start"),
  loginWait: () => invoke<Account>("login_wait"),
  loginCancel: () => invoke<void>("login_cancel"),
  selectAccount: (uuid: string) => invoke<void>("account_select", { uuid }),
  logout: (uuid: string) => invoke<void>("account_logout", { uuid }),
  launch: (version: string, server?: string) => invoke<number>("launch_game", { version, server: server ?? null }),
  playtime: () => invoke<Record<string, number>>("playtime"),
  servers: () => invoke<FavServer[]>("servers_list"),
  serverAdd: (name: string, address: string) => invoke<FavServer[]>("servers_add", { name, address }),
  serverRemove: (address: string) => invoke<FavServer[]>("servers_remove", { address }),
  serversImport: () => invoke<{ servers: FavServer[]; added: number }>("servers_import"),
  serverPing: (address: string) => invoke<ServerStatus>("server_ping", { address }),
  skin: () => invoke<SkinData>("skin_get"),
  skinUpload: (path: string, variant: string) => invoke<SkinData>("skin_upload", { path, variant }),
  skinReset: () => invoke<SkinData>("skin_reset"),
  sync: <T,>(path: string, body: Record<string, unknown> = {}) => invoke<T>("sync_post", { path, body }),
  creditHistory: () => invoke<{ entries: CreditEntry[] }>("sync_post", { path: "history", body: {} }),
  creatorMe: () => invoke<CreatorMe>("sync_post", { path: "creator_me", body: {} }),
  creatorSet: (code: string) => invoke<{ ok: boolean; code: string | null; since: number | null }>("sync_post", { path: "creator_set", body: { code } }),
  contentSearch: (kind: ContentKind, query: string, minecraft: string, offset = 0) =>
    invoke<SearchPage>("content_search", { kind, query, minecraft, offset }),
  contentInstall: (profile: string, kind: ContentKind, id: string) => invoke<string[]>("content_install", { profile, kind, id }),
  contentList: (profile: string, kind: ContentKind) => invoke<InstalledPack[]>("content_list", { profile, kind }),
  contentRemove: (profile: string, kind: ContentKind, file: string) => invoke<void>("content_remove", { profile, kind, file }),
  modpackInstall: (id: string, minecraft: string) => invoke<ImportResult>("modpack_install", { id, minecraft }),
  profileWorlds: (profile: string) => invoke<World[]>("profile_worlds", { profile }),
  profileScreenshots: (profile: string) => invoke<Screenshot[]>("profile_screenshots", { profile }),
  screenshotData: (profile: string, file: string) => invoke<string>("screenshot_data", { profile, file }),
  profileOpen: (profile: string, sub: "saves" | "screenshots" | "resourcepacks" | "shaderpacks" | "mods" | "config") => invoke<void>("profile_open", { profile, sub }),
  profileSetPerformance: (id: string, on: boolean) => invoke<Profile>("profile_set_performance", { id, on }),
  profileSetLaunch: (id: string, launch: LaunchOverrides) => invoke<Profile>("profile_set_launch", { id, launch }),
  profileDuplicate: (id: string, name: string) => invoke<Profile>("profile_duplicate", { id, name }),
  running: () => invoke<string[]>("running_versions"),
  news: () => invoke<NewsEntry[]>("news"),
  checkUpdate: () => invoke<UpdateInfo | null>("check_update"),
  detectJava: () => invoke<JavaInstall[]>("detect_java"),
  javaInfo: (path: string) => invoke<JavaInstall>("java_info", { path }),
  listLogs: () => invoke<string[]>("list_logs"),
  readLog: (name: string, lines: number) => invoke<string>("read_log", { name, lines }),
  openFolder: (kind: string) => invoke<void>("open_folder", { kind }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  modsSearch: (query: string, minecraft: string, offset = 0, category = "", loader: LoaderKind = "fabric") =>
    invoke<SearchPage>("mods_search", { query, minecraft, offset, category, loader }),
  modsInstall: (profile: string, id: string) => invoke<string[]>("mods_install", { profile, id }),
  modsList: (profile: string) => invoke<InstalledMod[]>("mods_list", { profile }),
  modsRemove: (profile: string, file: string) => invoke<void>("mods_remove", { profile, file }),
  modsToggle: (profile: string, file: string, enabled: boolean) => invoke<void>("mods_toggle", { profile, file, enabled }),
  modsFolder: (profile: string) => invoke<void>("mods_folder", { profile }),
  writeReport: (input: { kind: string; text: string; include_logs: boolean }) =>
    invoke<string>("write_report", { input }),
};

export function errText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && "message" in e) return String((e as { message: unknown }).message);
  return String(e);
}

export function fmtBytes(n: number): string {
  if (n >= 1024 * 1024 * 1024) return (n / 1024 / 1024 / 1024).toFixed(2) + " GB";
  if (n >= 1024 * 1024) return (n / 1024 / 1024).toFixed(1) + " MB";
  if (n >= 1024) return (n / 1024).toFixed(0) + " KB";
  return n + " B";
}

/** The Runyx Client build of a version, under its new or old field name. */
export const clientBuild = (v?: VersionEntry | null) => v?.client ?? v?.mlbclient ?? null;
