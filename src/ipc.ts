import { invoke } from "@tauri-apps/api/core";

export type ModelId = "large-v3-turbo" | "small";

export interface Settings {
  shortcut: string;
  language: "tr" | "en" | "auto";
  ui_language: "tr" | "en";
  theme: "system" | "light" | "dark" | "midnight";
  autostart: boolean;
  model: ModelId;
  microphone: string | null;
  unload_when_idle: boolean;
  onboarded: boolean;
  dictionary: string;
  sounds: boolean;
  check_updates: boolean;
}

export interface UpdateStatus {
  configured: boolean;
  release: { version: string; notes: string } | null;
}

export interface HistoryEntry {
  id: number;
  text: string;
}

export interface ModelStatus {
  id: ModelId;
  bytes: number;
  downloaded: boolean;
}

export interface AppInfo {
  version: string;
  portable: boolean;
  paused: boolean;
  processor: string;
}

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (settings: Settings) => invoke<void>("set_settings", { settings }),
  suspendShortcut: (suspend: boolean) => invoke<void>("suspend_shortcut", { suspend }),
  listMicrophones: () => invoke<string[]>("list_microphones"),
  modelStatus: () => invoke<ModelStatus[]>("model_status"),
  downloadModel: (id: ModelId) => invoke<void>("download_model", { id }),
  cancelDownload: () => invoke<void>("cancel_download"),
  deleteModel: (id: ModelId) => invoke<void>("delete_model", { id }),
  micTestStart: () => invoke<void>("mic_test_start"),
  getHistory: () => invoke<HistoryEntry[]>("get_history"),
  copyHistory: (id: number) => invoke<void>("copy_history", { id }),
  clearHistory: () => invoke<void>("clear_history"),
  getUpdate: () => invoke<UpdateStatus>("get_update"),
  checkUpdate: () => invoke<void>("check_update"),
  openUpdate: () => invoke<void>("open_update"),
  takeNotice: () => invoke<string | null>("take_notice"),
  micTestStop: () => invoke<void>("mic_test_stop"),
  appInfo: () => invoke<AppInfo>("app_info"),
};
